//! A particle snapshot (`.vsnap_c`): points an effect starts its particles from. `DATA` says how many there are and
//! where each of their attributes lies in the `SNAP` block, which Valve packs in its own block compression.

use crate::kv3::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    pub points: usize,
    /// The attributes made of floats (`position`, `normal`, `radius`), by name: how many floats a point has, and them.
    pub floats: BTreeMap<String, (usize, Vec<f32>)>,
    /// The others, as they are (`skinning`).
    pub others: BTreeMap<String, Vec<u8>>,
    /// The names `skinning` speaks of.
    pub strings: Vec<String>,
}

/// Read a compiled snapshot. An error says what of it can't be read.
pub fn read(data: &[u8]) -> Result<Snapshot, String> {
    let kv = crate::kv3_block(data, b"DATA").ok_or("it has no DATA block")?.map_err(|e| format!("its DATA block does not decode: {e}"))?;
    let points = kv.get("num_particles").and_then(Value::as_f64).ok_or("it does not say how many points it has")?.max(0.0) as usize;
    let r = crate::parse(data).map_err(|e| e.to_string())?;
    let bytes = match r.block(b"SNAP") {
        Some(b) => unpack(crate::block_bytes(data, b)).ok_or("its SNAP block does not unpack")?,
        None => Vec::new(),
    };
    let mut out = Snapshot { points, strings: kv.get("string_list").map(Value::strings).unwrap_or_default().into_iter().map(String::from).collect(), ..Default::default() };
    // each attribute has its own stretch of the data: many that name one stretch would copy it for each
    let mut left = bytes.len().saturating_mul(2);
    for a in kv.get("attributes").map(Value::as_array).unwrap_or(&[]) {
        let name = a.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let at = |k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
        let (from, size) = (at("data_offset"), at("data_size"));
        let part = from.checked_add(size).and_then(|end| bytes.get(from..end)).ok_or_else(|| format!("its {name} reaches past the end of its data"))?;
        left = left.checked_sub(part.len()).ok_or("its attributes lie over one another")?;
        let each = match a.get("type").and_then(Value::as_str) {
            Some("float") => 1,
            Some("float2") => 2,
            Some("float3") => 3,
            Some("float4") => 4,
            _ => {
                out.others.insert(name, part.to_vec());
                continue;
            }
        };
        if points.checked_mul(each * 4).is_none_or(|n| n > part.len()) {
            return Err(format!("its {name} holds fewer than its {points} points"));
        }
        out.floats.insert(name, (each, part[..points * each * 4].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()));
    }
    Ok(out)
}

/// Valve's block compression: the size it unpacks to, its highest bit saying the bytes follow as they are; else 16 bits
/// that tell of the next 16 items whether each is a byte or two that name a stretch already out (12 bits of how far back,
/// 4 of how long). A stretch is 18 bytes at most, so what comes out is bounded by what goes in.
fn unpack(b: &[u8]) -> Option<Vec<u8>> {
    let (head, mut b) = b.split_first_chunk::<4>()?;
    let head = u32::from_le_bytes(*head);
    let size = (head & 0x7fff_ffff) as usize;
    if head >> 31 == 1 {
        return b.get(..size).map(<[u8]>::to_vec);
    }
    let mut out = Vec::new();
    while out.len() < size {
        let (mask, rest) = b.split_first_chunk::<2>()?;
        b = rest;
        let mask = u16::from_le_bytes(*mask);
        for i in 0..16 {
            if out.len() >= size {
                break;
            }
            if mask >> i & 1 == 0 {
                let (x, rest) = b.split_first()?;
                b = rest;
                out.push(*x);
            } else {
                let (x, rest) = b.split_first_chunk::<2>()?;
                b = rest;
                let x = usize::from(u16::from_le_bytes(*x));
                let from = out.len().checked_sub((x >> 4) + 1)?;
                for k in 0..(x & 15) + 3 {
                    let y = *out.get(from + k)?;
                    out.push(y);
                }
            }
        }
    }
    out.truncate(size);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_bytes_come_out() {
        assert_eq!(unpack(&[3, 0, 0, 0x80, 7, 8, 9]), Some(vec![7, 8, 9]));
        // a zero, three more of it, then 5 and the four bytes before it twice
        assert_eq!(unpack(&[13, 0, 0, 0, 0b1010, 0, 0, 0, 0, 5, 0x45, 0]), Some(vec![0, 0, 0, 0, 5, 0, 0, 0, 0, 5, 0, 0, 0]));
        // a size that is not there, a stretch from before the start, a cut end
        assert_eq!(unpack(&[255, 255, 255, 0x7f, 0, 0, 1]), None);
        assert_eq!(unpack(&[9, 0, 0, 0, 1, 0, 0x10, 0]), None);
        assert_eq!(unpack(&[9, 0, 0, 0x80, 1]), None);
    }

    #[test]
    fn points_that_are_not_there_are_said() {
        let kv = |n: i64| {
            let a = |k: &str, v: Value| (k.to_string(), v);
            Value::Object(vec![
                a("num_particles", Value::Int(n)),
                a("attributes", Value::Array(vec![Value::Object(vec![a("name", Value::Str("position".into())), a("type", Value::Str("float3".into())), a("data_offset", Value::Int(0)), a("data_size", Value::Int(12))])])),
            ])
        };
        let mut snap = vec![12, 0, 0, 0x80];
        [1.0f32, 2.0, 3.0].iter().for_each(|x| snap.extend(x.to_le_bytes()));
        let file = |n: i64| crate::synth_with(&[], &[(*b"DATA", crate::kv3::encode(&kv(n))), (*b"SNAP", snap.clone())]);
        assert_eq!(read(&file(1)).unwrap().floats["position"], (3, vec![1.0, 2.0, 3.0]));
        assert!(read(&file(2)).unwrap_err().contains("fewer than its 2 points"));
        assert!(read(&file(i64::MAX)).is_err());
    }
}
