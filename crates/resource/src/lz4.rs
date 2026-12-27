//! LZ4 block decompression (the raw block format, no frame header). KV3 blocks in compiled resources use
//! it for their main buffers and, chained in fixed-size frames, for their binary blobs.

/// Decompress one LZ4 block, appending to `out`. Matches may reach back into bytes already in `out`, which
/// is what a chained ("continue") decoder needs: decoding consecutive frames into one buffer gives each
/// frame the previous ones as its dictionary.
pub fn decompress_into(src: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
    decompress_within(src, out, usize::MAX)
}

/// The same, refusing before `out` grows past `max` bytes: a block can name 255 times its own size.
pub fn decompress_within(src: &[u8], out: &mut Vec<u8>, max: usize) -> Result<(), String> {
    let mut i = 0usize;
    let err = |what: &str| Err(format!("lz4: {what}"));
    while i < src.len() {
        let token = src[i];
        i += 1;
        let mut lit = (token >> 4) as usize;
        if lit == 15 {
            loop {
                let Some(&b) = src.get(i) else { return err("truncated literal length") };
                i += 1;
                lit += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        let Some(lits) = src.get(i..i + lit) else { return err("literals past end of input") };
        if lits.len() > max.saturating_sub(out.len()) {
            return err(&format!("decodes to more than the {max} bytes it may"));
        }
        out.extend_from_slice(lits);
        i += lit;
        if i >= src.len() {
            break; // the last sequence carries literals only
        }
        let Some(off) = src.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize) else {
            return err("truncated match offset");
        };
        i += 2;
        if off == 0 || off > out.len() {
            return err("match offset outside the output");
        }
        let mut len = (token & 15) as usize;
        if len == 15 {
            loop {
                let Some(&b) = src.get(i) else { return err("truncated match length") };
                i += 1;
                len += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        len += 4;
        if len > max.saturating_sub(out.len()) {
            return err(&format!("decodes to more than the {max} bytes it may"));
        }
        let start = out.len() - off;
        if off >= len {
            out.extend_from_within(start..start + len);
        } else {
            for k in 0..len {
                let b = out[start + k];
                out.push(b);
            }
        }
    }
    Ok(())
}

/// Decompress one LZ4 block that must decode to `expected` bytes. `expected` comes from the file, so it only sizes
/// the buffer as far as the input could fill it: LZ4 expands at most 255 times, plus a sequence's slack.
pub fn decompress(src: &[u8], expected: usize) -> Result<Vec<u8>, String> {
    let max = expected.min(crate::MAX_DECODED);
    let mut out = Vec::with_capacity(max.min(src.len().saturating_mul(255).saturating_add(16)));
    decompress_within(src, &mut out, max)?;
    if out.len() != expected {
        return Err(format!("lz4: decoded {} bytes, expected {expected}", out.len()));
    }
    Ok(out)
}

/// `b` as one LZ4 block: every run of four bytes or more that was there before is written as a step back to it. The
/// same bytes always give the same block.
pub fn compress(b: &[u8]) -> Vec<u8> {
    fn length(o: &mut Vec<u8>, mut left: usize) {
        while left >= 255 {
            o.push(255);
            left -= 255;
        }
        o.push(left as u8);
    }
    /// Literals, then a copy of `n` bytes from `back` bytes ago (0: none, the block's end).
    fn step(o: &mut Vec<u8>, literals: &[u8], back: usize, n: usize) {
        let (l, m) = (literals.len(), n.saturating_sub(4));
        o.push((l.min(15) as u8) << 4 | m.min(15) as u8);
        if l >= 15 {
            length(o, l - 15);
        }
        o.extend_from_slice(literals);
        if back > 0 {
            o.extend_from_slice(&(back as u16).to_le_bytes());
            if m >= 15 {
                length(o, m - 15);
            }
        }
    }
    let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut last = vec![usize::MAX; 1 << 14];
    let (mut o, mut from, mut i) = (Vec::with_capacity(b.len()), 0, 0);
    // the format's own rules: no copy starts in the last 12 bytes, and the last 5 are literals
    while i + 12 < b.len() {
        let slot = (word(i).wrapping_mul(2_654_435_761) >> 18) as usize;
        let was = std::mem::replace(&mut last[slot], i);
        if was == usize::MAX || i - was > 0xFFFF || word(was) != word(i) {
            i += 1;
            continue;
        }
        let n = 4 + (4..b.len() - 5 - i).take_while(|&k| b[was + k] == b[i + k]).count();
        step(&mut o, &b[from..i], i - was, n);
        i += n;
        from = i;
    }
    step(&mut o, &b[from..], 0, 0);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_block_is_smaller_and_opens_to_the_same_bytes() {
        let repeats: Vec<u8> = (0..4000u32).flat_map(|i| [(i % 7) as u8, 1, 2, (i / 900) as u8]).collect();
        let mut noise = 1u32;
        let noisy: Vec<u8> = (0..70_000).map(|_| { noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345); (noise >> 16) as u8 }).collect();
        for b in [vec![], vec![7], vec![0; 13], vec![5; 5000], repeats.clone(), noisy.clone(), [repeats.clone(), noisy, repeats.clone()].concat()] {
            assert_eq!(decompress(&compress(&b), b.len()).unwrap(), b);
        }
        assert!(compress(&repeats).len() < repeats.len() / 10);
    }

    #[test]
    fn literals_and_overlapping_match() {
        // "abc" then a match of length 9 at offset 3 (overlapping): "abcabcabcabc".
        let block = [0x35, b'a', b'b', b'c', 3, 0];
        assert_eq!(decompress(&block, 12).unwrap(), b"abcabcabcabc");
    }

    #[test]
    fn rejects_bad_offsets() {
        assert!(decompress(&[0x10, b'a', 9, 0], 5).is_err());
    }

    #[test]
    fn long_literal_run() {
        let mut block = vec![0xF0, 5];
        block.extend(std::iter::repeat_n(b'x', 20));
        assert_eq!(decompress(&block, 20).unwrap(), vec![b'x'; 20]);
    }
}
