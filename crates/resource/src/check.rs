//! Is everything a compiled file says it holds there, and does it read? [`parse`](crate::parse) sees the block table
//! only, so a file with good headers and nothing behind them passes it: pixel data cut off after the last block,
//! a `DATA` block of noise. This reads every block this crate knows the format of, and holds the streams that sit
//! after the blocks (texture mips, sound samples) to what the header says. Models' mesh buffers are the mesh crate's
//! to decode.
//!
//! Every test here is one Valve's own files pass (`magician corpus` keeps the count). A format not known here is
//! [`Issue::Unchecked`], never silence.

use crate::{block_bytes, kv3, lz4, texture, Resource};

/// One thing wrong with a file, or one part of it nothing here can check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    /// The game cannot use this.
    Broken(String),
    /// Not a format read here: said, not passed.
    Unchecked(String),
}

/// Blocks that are KV3 wherever they appear.
const KV3_TAGS: [&[u8; 4]; 13] = [b"RED2", b"CTRL", b"MDAT", b"PHYS", b"ANIM", b"AGRP", b"ASEQ", b"MRPH", b"DSTF", b"INSG", b"LaCo", b"SrMa", b"STAT"];

/// The types whose `DATA` block is KV3.
const KV3_DATA: [&str; 17] = ["vpcf_c", "vmat_c", "vnmclip_c", "vnmgraph_c", "vnmskel_c", "vcd_c", "vsmart_c", "vsndevts_c", "vsnap_c", "vrr_c", "vdata_c", "vsndstck_c", "vnmvar_c", "vmix_c", "vpost_c", "vpulse_c", "vsurf_c"];

/// Panorama's text types: `DATA` is a CRC-32, a count of named entries, those entries, then the text. In an image or
/// a layout the CRC is the text's own; a style sheet's is not (221 of Valve's 223 with no entries, 6965), so there
/// the text only has to be text.
const PANORAMA: [&str; 4] = ["vsvg_c", "vcss_c", "vxml_c", "vjs_c"];

/// Raw blocks whose content is checked elsewhere (the dependency list by `parse`, mesh buffers by the mesh crate) or
/// holds nothing the game plays (edit info and introspection of old compilers, the tools' own vertex buffer).
const CHECKED_ELSEWHERE: [&[u8; 4]; 7] = [b"RERL", b"NTRO", b"REDI", b"MVTX", b"MIDX", b"MBUF", b"TBUF"];

/// Everything wrong with `data`, a compiled file of extension `ext` (`vtex_c`) that [`parse`](crate::parse) read as `r`.
pub fn check(ext: &str, data: &[u8], r: &Resource) -> Vec<Issue> {
    let mut out = Vec::new();
    let said = r.file_size as usize;
    if said > data.len() {
        out.push(Issue::Broken(format!("its header says {said} bytes and the file has {}: it is cut short", data.len())));
        return out;
    }
    // files of older compilers describe their own layout, so their binary blocks are not noise
    let old = r.block(b"NTRO").is_some();
    let mut raw: Vec<String> = Vec::new();
    for b in &r.blocks {
        let bytes = block_bytes(data, b);
        let tag = b.tag_str();
        let wants_kv3 = KV3_TAGS.contains(&&b.tag) || (&b.tag == b"DATA" && KV3_DATA.contains(&ext)) || (&b.tag == b"DATA" && ext == "vmdl_c");
        if bytes.len() >= 4 && &bytes[1..4] == b"3VK" {
            if !kv3::is_kv3(bytes) {
                out.push(Issue::Unchecked(format!("its {tag} block is KV3 version {}, which Magician does not read", bytes[0])));
            } else if let Err(e) = kv3::decode(bytes) {
                out.push(Issue::Broken(format!("its {tag} block does not decode ({e})")));
            }
        } else if wants_kv3 {
            if bytes.starts_with(b"VKV\x03") || old {
                out.push(Issue::Unchecked(format!("its {tag} block is in an older compiler's form, which Magician does not read")));
            } else {
                out.push(Issue::Broken(format!("its {tag} block ({} bytes) is not data the game can read", bytes.len())));
            }
        } else if &b.tag == b"DATA" && (PANORAMA.contains(&ext) || ext == "vtex_c" || ext == "vsnd_c" || ext == "vts_c") {
            // judged below, or a sound's empty block
        } else if !CHECKED_ELSEWHERE.contains(&&b.tag) && !bytes.is_empty() && !raw.contains(&tag) {
            raw.push(tag);
        }
    }
    let data_block = r.block(b"DATA").map(|b| block_bytes(data, b));
    let needs_data = KV3_DATA.contains(&ext) || PANORAMA.contains(&ext) || ext == "vtex_c" || ext == "vmdl_c";
    // a file that is nothing but a dependency list is what test fixtures are made of: a compiler writes edit info too,
    // so a real file that has lost a block still has others
    let bare = r.blocks.iter().all(|b| &b.tag == b"RERL");
    if needs_data && data_block.is_none() && !bare {
        out.push(Issue::Broken("it has no DATA block".into()));
    }
    if let Some(d) = data_block {
        if ext == "vtex_c" {
            out.extend(texture_stream(data, r, d));
        } else if PANORAMA.contains(&ext) {
            out.extend(panorama_text(d, matches!(ext, "vsvg_c" | "vxml_c")));
        }
    }
    if ext == "vsnd_c" && !bare {
        out.extend(sound_stream(data, r));
    }
    if !raw.is_empty() {
        out.push(Issue::Unchecked(format!("Magician does not read the content of its {} block(s)", raw.join(", "))));
    }
    out
}

fn u16_at(b: &[u8], p: usize) -> Option<u16> {
    b.get(p..p.checked_add(2)?).map(|s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_at(b: &[u8], p: usize) -> Option<u32> {
    b.get(p..p.checked_add(4)?).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn panorama_text(d: &[u8], summed: bool) -> Option<Issue> {
    // text with no header in front is not what a compiler writes, and is not noise either
    if !d.is_empty() && !d.contains(&0) && std::str::from_utf8(d).is_ok() {
        return Some(Issue::Unchecked("its DATA block is bare text, not in the compiler's form".into()));
    }
    let short = || Some(Issue::Broken(format!("its DATA block ({} bytes) is too short to hold its text", d.len())));
    let (Some(said), Some(names)) = (u32_at(d, 0), u16_at(d, 4)) else { return short() };
    let mut at = 6usize;
    for _ in 0..names {
        let Some(end) = d.get(at..).and_then(|rest| rest.iter().position(|&c| c == 0)) else { return short() };
        at += end + 1 + 8;
    }
    let Some(text) = d.get(at..) else { return short() };
    // a layout compiled into a `LaCo` block keeps no text here
    if text.is_empty() {
        return None;
    }
    if summed {
        return (crc32(text) != said).then(|| Issue::Broken("its DATA block's text does not match the checksum stored with it: the block is damaged".into()));
    }
    (std::str::from_utf8(text).is_err() || text.contains(&0)).then(|| Issue::Broken("its DATA block holds no readable text: the block is damaged".into()))
}

/// The CRC-32 Panorama stores (IEEE, the one of zip).
fn crc32(b: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &x in b {
        c ^= x as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
        }
    }
    !c
}

/// Bytes of one level of one slice in `format`: `(block side, bytes per block)`.
fn block_layout(format: u8) -> Option<(usize, usize)> {
    Some(match format {
        1 | 23 | 25 | 27 => (4, 8),
        2 | 19 | 20 | 21 | 24 | 26 => (4, 16),
        3 => (1, 1),
        5 | 8 | 22 => (1, 2),
        4 | 6 | 9 | 11 | 28 => (1, 4),
        7 | 10 | 12 => (1, 8),
        13 => (1, 12),
        14 => (1, 16),
        _ => return None,
    })
}

const CUBE: u16 = 0x10;
const VOLUME: u16 = 0x20;

/// The sizes of the mips compressed one by one, largest first, when the header carries them: `None` when the mips are
/// stored plain.
fn compressed_mips(d: &[u8]) -> Result<Option<Vec<u32>>, ()> {
    let (Some(rel), Some(count)) = (u32_at(d, 32), u32_at(d, 36)) else { return Ok(None) };
    let table = 32 + rel as usize;
    for i in 0..(count as usize).min(64) {
        let entry = table + i * 12;
        let (kind, offset) = (u32_at(d, entry).ok_or(())?, u32_at(d, entry + 4).ok_or(())?);
        if kind != 4 {
            continue;
        }
        let at = entry + 4 + offset as usize;
        let (packed, sizes, n) = (u32_at(d, at).ok_or(())?, u32_at(d, at + 4).ok_or(())?, u32_at(d, at + 8).ok_or(())?);
        if packed != 1 {
            return Ok(None);
        }
        let first = at + 4 + sizes as usize;
        return (0..(n as usize).min(64)).map(|m| u32_at(d, first + m * 4).ok_or(())).collect::<Result<_, _>>().map(Some);
    }
    Ok(None)
}

/// A texture's mips sit after its blocks, smallest first: they have to be as long as the header says, and each one
/// compressed on its own has to open to its size.
fn texture_stream(data: &[u8], r: &Resource, d: &[u8]) -> Option<Issue> {
    if d.len() < 28 {
        return Some(Issue::Broken(format!("its DATA block ({} bytes) is too short for a texture header", d.len())));
    }
    let word = |p: usize| u16_at(d, p).unwrap_or(0);
    let (flags, width, height, depth, format, mips) = (word(2), word(20) as usize, word(22) as usize, word(24).max(1) as usize, d[26], d[27].max(1) as usize);
    if width == 0 || height == 0 || mips > 17 {
        return Some(Issue::Broken(format!("its header says {width}x{height} with {mips} mips, which is no texture")));
    }
    let tail = &data[(r.file_size as usize).min(data.len())..];
    // PNG and JPEG formats keep the picture whole
    if matches!(format, 15..=18) {
        let png = tail.starts_with(b"\x89PNG\r\n\x1a\n") && tail.windows(4).rev().take(64).any(|w| w == b"IEND");
        let jpeg = tail.starts_with(&[0xFF, 0xD8]) && tail.windows(2).rev().take(64).any(|w| w == [0xFF, 0xD9]);
        return (!png && !jpeg).then(|| Issue::Broken(format!("its header says a {} picture, and no whole one follows it", texture::format_name(format))));
    }
    let Some((side, bytes)) = block_layout(format) else {
        return Some(Issue::Unchecked(format!("texture format {format}: Magician does not know how long its pixel data is")));
    };
    let level = |m: usize| {
        let (w, h) = ((width >> m).max(1), (height >> m).max(1));
        let slices = if flags & VOLUME != 0 { (depth >> m).max(1) } else { depth };
        let faces = if flags & CUBE != 0 { 6 } else { 1 };
        w.div_ceil(side) * h.div_ceil(side) * bytes * slices * faces
    };
    let Ok(packed) = compressed_mips(d) else {
        return Some(Issue::Broken("its header points outside itself for the sizes of its mips".into()));
    };
    if packed.as_ref().is_some_and(|p| p.len() < mips) {
        return Some(Issue::Broken(format!("its header says {mips} mips and lists the size of fewer")));
    }
    let stored = |m: usize| packed.as_ref().map_or(level(m), |p| p[m] as usize);
    let need: usize = (0..mips).map(stored).sum();
    if tail.len() < need {
        return Some(Issue::Broken(format!(
            "its header says {width}x{height} {} with {mips} mip(s), {need} bytes of pixels, and {} follow it: the pixel data is cut short",
            texture::format_name(format),
            tail.len()
        )));
    }
    if packed.is_some() {
        let mut at = 0;
        for m in (0..mips).rev() {
            let (len, full) = (stored(m), level(m));
            // a mip that would not get smaller is stored as it is
            if len < full && lz4::decompress(&tail[at..at + len], full).is_err() {
                return Some(Issue::Broken(format!("mip {m} of its pixel data does not decompress")));
            }
            at += len;
        }
    }
    None
}

/// A sound's samples sit after its blocks, as many bytes as `CTRL` says.
fn sound_stream(data: &[u8], r: &Resource) -> Option<Issue> {
    let Some(ctrl) = r.block(b"CTRL") else {
        let old = r.block(b"DATA").is_some_and(|b| b.size > 0);
        return Some(match old {
            true => Issue::Unchecked("a sound in an older compiler's form, which Magician does not read".into()),
            false => Issue::Broken("it has no CTRL block: nothing says what the sound is".into()),
        });
    };
    let bytes = block_bytes(data, ctrl);
    // a block that does not decode is reported with the blocks
    let Ok(v) = kv3::decode(bytes) else { return None };
    let sound = v.get("m_vSound")?;
    let number = |k: &str| sound.get(k).and_then(kv3::Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
    let said = number("m_nStreamingSize");
    let tail = &data[(r.file_size as usize).min(data.len())..];
    if tail.len() < said {
        return Some(Issue::Broken(format!("it says {said} bytes of samples follow it and {} do: the sound is cut short", tail.len())));
    }
    let mp3 = sound.get("m_nFormat").and_then(kv3::Value::as_str) == Some("MP3");
    (mp3 && said > 0).then(|| mp3_break(&tail[..said])).flatten().map(|at| Issue::Broken(format!("its samples are no MP3 stream from byte {at} on: the sound is damaged")))
}

/// The length of the MPEG layer III frame whose header starts `b`, when it is one.
fn mp3_frame(b: &[u8]) -> Option<usize> {
    let h = b.get(..4)?;
    let (version, layer, rate, hz, pad) = ((h[1] >> 3) & 3, (h[1] >> 1) & 3, (h[2] >> 4) as usize, ((h[2] >> 2) & 3) as usize, ((h[2] >> 1) & 1) as usize);
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 || version == 1 || layer != 1 || rate == 0 || rate == 15 || hz == 3 {
        return None;
    }
    let one = version == 3;
    let kbit: [usize; 15] = if one { [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320] } else { [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160] };
    let hz = [44100usize, 48000, 32000][hz] >> match version {
        3 => 0,
        2 => 1,
        _ => 2,
    };
    Some(if one { 144 } else { 72 } * kbit[rate] * 1000 / hz + pad)
}

/// Where `stream` stops being MP3 frames one after another, if it does. The last frame may be cut, and a short tag
/// may follow it.
fn mp3_break(stream: &[u8]) -> Option<usize> {
    let mut at = 0;
    // an ID3v2 tag in front: its size is four bytes of seven bits
    if stream.starts_with(b"ID3") {
        let n = stream.get(6..10)?.iter().fold(0usize, |n, &b| (n << 7) | (b & 0x7F) as usize);
        at = 10 + n;
    }
    while at + 4 <= stream.len() {
        match mp3_frame(&stream[at..]) {
            Some(n) => at += n,
            None => return (at == 0 || stream.len() - at > 256).then_some(at),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stored_text_checksum_is_the_common_crc32() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
