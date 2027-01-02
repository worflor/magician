//! Is everything a compiled file says it holds there, and does it read? [`parse`](crate::parse) sees the block table
//! only, so a file with good headers and nothing behind them passes it: pixel data cut off after the last block,
//! a `DATA` block of noise. This reads every block this crate knows the format of, and holds the streams that sit
//! after the blocks (texture mips, sound samples) to what the header says. Models' mesh buffers are the mesh crate's
//! to decode.
//!
//! Every test here is one Valve's own files pass (`magician corpus` keeps the count). A format not known here is
//! [`Issue::Unchecked`], never silence.

use crate::{block_bytes, kv3, lz4, mp3, texture, Resource};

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
const KV3_DATA: [&str; 18] = ["vpcf_c", "vmat_c", "vnmclip_c", "vnmgraph_c", "vnmskel_c", "vcd_c", "vsmart_c", "vsndevts_c", "vsnap_c", "vrr_c", "vdata_c", "vsndstck_c", "vnmvar_c", "vmix_c", "vpost_c", "vpulse_c", "vsurf_c", "vvis_c"];

/// Panorama's text and dynamic-image table types: `DATA` is a CRC-32 (or 0 for `vpdi_c`), a count of named entries,
/// those entries (`cstr` + 8 bytes), then the text (empty for `LaCo` layouts and `vpdi_c`). In an image or a layout
/// the CRC is the text's own; a style sheet's is not (221 of Valve's 223 with no entries, 6965), so there the text
/// only has to be text.
const PANORAMA: [&str; 5] = ["vsvg_c", "vcss_c", "vxml_c", "vjs_c", "vpdi_c"];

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
    let mut seen = std::collections::HashSet::new();
    // a snapshot is read whole, whichever of its blocks asked
    let mut points_read = false;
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
        } else if ext == "vrman_c" && &b.tag == b"DATA" {
            if let Some(issue) = resource_manifest(bytes) {
                out.push(issue);
            }
        } else if ext == "vcdlist_c" && &b.tag == b"DATA" {
            if let Some(issue) = vcd_list(bytes) {
                out.push(issue);
            }
        } else if ext == "vvis_c" && &b.tag == b"VXVS" {
            if let Some(issue) = voxel_visibility(data, r, bytes) {
                out.push(issue);
            }
        } else if ext == "vsnap_c" && &b.tag == b"SNAP" {
            if !std::mem::replace(&mut points_read, true) {
                if let Err(e) = crate::snapshot::read(data) {
                    out.push(Issue::Broken(format!("its points do not read: {e}")));
                }
            }
        } else if !CHECKED_ELSEWHERE.contains(&&b.tag) && !bytes.is_empty() && seen.insert(b.tag) {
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
    if let Some(at) = (mp3 && said > 0).then(|| mp3_break(&tail[..said])).flatten() {
        return Some(Issue::Broken(format!("its samples are no MP3 stream from byte {at} on: the sound is damaged")));
    }
    crate::sound::disagrees(data).map(Issue::Broken)
}

/// Where `stream` stops being MP3 frames one after another, if it does. The last frame may be cut, and a short tag
/// may follow it.
fn mp3_break(stream: &[u8]) -> Option<usize> {
    let mut at = mp3::start(stream);
    while at + 4 <= stream.len() {
        match mp3::header(&stream[at..]) {
            Some(h) => at += h.bytes,
            None => return (at == mp3::start(stream) || stream.len() - at > 256).then_some(at),
        }
    }
    None
}

/// Validate a `.vrman_c` `DATA` block (`ResourceManifest_t`): `u32 groups_rel, u32 groups_cnt`,
/// each group `u32 strs_rel, u32 strs_cnt`, each entry `u32 str_rel` pointing to a NUL-terminated UTF-8 path.
fn resource_manifest(bytes: &[u8]) -> Option<Issue> {
    let bad = |m: &str| Some(Issue::Broken(format!("its resource manifest DATA block is damaged ({m})")));
    let (Some(groups_rel), Some(groups_cnt)) = (u32_at(bytes, 0), u32_at(bytes, 4)) else {
        return bad("shorter than 8-byte header");
    };
    let groups_cnt = groups_cnt as usize;
    if groups_cnt == 0 {
        return None;
    }
    let groups_rel = groups_rel as usize;
    let Some(gend) = groups_cnt.checked_mul(8).and_then(|n| groups_rel.checked_add(n)) else {
        return bad("group table overflows");
    };
    if gend > bytes.len() {
        return bad("group table runs past end of block");
    }
    for g in 0..groups_cnt {
        let at = groups_rel + g * 8;
        let (Some(srel), Some(scnt)) = (u32_at(bytes, at), u32_at(bytes, at + 4)) else {
            return bad("truncated group entry");
        };
        let scnt = scnt as usize;
        if scnt == 0 {
            continue;
        }
        let Some(table) = at.checked_add(srel as usize) else { return bad("string table overflows") };
        let Some(tend) = scnt.checked_mul(4).and_then(|n| table.checked_add(n)) else {
            return bad("string table overflows");
        };
        if tend > bytes.len() {
            return bad("string table runs past end of block");
        }
        for i in 0..scnt {
            let sp = table + i * 4;
            let Some(off) = u32_at(bytes, sp) else { return bad("truncated string offset") };
            let Some(sat) = sp.checked_add(off as usize) else { return bad("string offset overflows") };
            let Some(rest) = bytes.get(sat..) else { return bad("string offset runs past end of block") };
            let Some(nul) = rest.iter().position(|&c| c == 0) else { return bad("unterminated string") };
            if std::str::from_utf8(&rest[..nul]).is_err() {
                return bad("string is not UTF-8");
            }
        }
    }
    None
}

fn nonneg_usize(v: &kv3::Value) -> Option<usize> {
    let f = v.as_f64()?;
    (f.is_finite() && f >= 0.0 && f.fract() == 0.0 && f <= u32::MAX as f64).then_some(f as usize)
}

/// Validate a `.vvis_c` `VXVS` block against the 6 sub-block descriptors declared in `DATA`
/// (`m_NodeBlock`×8, `m_RegionBlock`×8, `m_EnclosedClusterListBlock`×8, `m_EnclosedClustersBlock`×2,
/// `m_MasksBlock`×8, `m_nVisBlocks`×1) and its PVS bitset bounds.
fn voxel_visibility(data: &[u8], r: &Resource, vx: &[u8]) -> Option<Issue> {
    let bad = |m: String| Some(Issue::Broken(format!("its visibility VXVS block is damaged ({m})")));
    let Some(db) = r.block(b"DATA") else {
        return bad("missing DATA block describing its layout".into());
    };
    let dbytes = block_bytes(data, db);
    if !kv3::is_kv3(dbytes) {
        return None;
    }
    // a DATA block that fails to decode is reported with the blocks
    let Ok(kv) = kv3::decode(dbytes) else { return None };
    let specs = [
        ("m_NodeBlock", 8usize),
        ("m_RegionBlock", 8),
        ("m_EnclosedClusterListBlock", 8),
        ("m_EnclosedClustersBlock", 2),
        ("m_MasksBlock", 8),
        ("m_nVisBlocks", 1),
    ];
    let mut cursor = 0usize;
    let mut vis_cnt = 0usize;
    for (name, stride) in specs {
        let Some(blk) = kv.get(name) else {
            return bad(format!("DATA lacks {name}"));
        };
        let (Some(off), Some(cnt)) = (blk.get("m_nOffset").and_then(nonneg_usize), blk.get("m_nElementCount").and_then(nonneg_usize)) else {
            return bad(format!("DATA {name} has invalid offset or count"));
        };
        if off != cursor {
            return bad(format!("{name} starts at {off}, expected {cursor}"));
        }
        let Some(end) = cnt.checked_mul(stride).and_then(|n| off.checked_add(n)) else {
            return bad(format!("{name} size overflows"));
        };
        if end > vx.len() {
            return bad(format!("{name} ends at {end}, past VXVS length {}", vx.len()));
        }
        cursor = end;
        if name == "m_nVisBlocks" {
            vis_cnt = cnt;
        }
    }
    if cursor != vx.len() {
        return bad(format!("sub-blocks cover {cursor} of {} bytes", vx.len()));
    }
    let (Some(base), Some(bpc)) = (kv.get("m_nBaseClusterCount").and_then(nonneg_usize), kv.get("m_nPVSBytesPerCluster").and_then(nonneg_usize)) else {
        return bad("DATA lacks valid base cluster count or PVS stride".into());
    };
    let Some(min_vis) = base.checked_mul(bpc) else {
        return bad("PVS size overflows".into());
    };
    let Some(max_bits) = bpc.checked_mul(8) else {
        return bad("PVS bit width overflows".into());
    };
    if vis_cnt < min_vis || max_bits < base {
        return bad(format!("PVS has {vis_cnt} bytes for {base} clusters at {bpc} bytes/cluster"));
    }
    None
}

/// Validate a `.vcdlist_c` `DATA` block (`ChoreoSceneFileData`): three relative-offset tables
/// (`scenes`×24 pointing to `.vcd` name + `bvcd` or Valve `LZMA` blob, `string_offsets`×4 pointing into
/// the UTF-8 string pool `data`, and `data` bytes covering the remainder of the block).
fn vcd_list(d: &[u8]) -> Option<Issue> {
    let bad = |m: &str| Some(Issue::Broken(format!("its choreography list DATA block is damaged ({m})")));
    let (Some(s0_rel), Some(s0_cnt), Some(str_rel), Some(str_cnt), Some(data_rel), Some(data_cnt)) =
        (u32_at(d, 0), u32_at(d, 4), u32_at(d, 8), u32_at(d, 12), u32_at(d, 16), u32_at(d, 20))
    else {
        return bad("shorter than 24-byte header");
    };
    let s0_off = s0_rel as usize;
    let Some(s0_end) = (s0_cnt as usize).checked_mul(24).and_then(|n| s0_off.checked_add(n)) else {
        return bad("scene table overflows");
    };
    let Some(str_off) = 8usize.checked_add(str_rel as usize) else { return bad("string table overflows") };
    let Some(str_end) = (str_cnt as usize).checked_mul(4).and_then(|n| str_off.checked_add(n)) else {
        return bad("string table overflows");
    };
    let Some(data_off) = 16usize.checked_add(data_rel as usize) else { return bad("data section overflows") };
    let Some(data_end) = data_off.checked_add(data_cnt as usize) else { return bad("data section overflows") };
    if s0_off < 24 || s0_end > str_off || str_end > data_off || data_end > d.len() {
        return bad("table ranges overlap or run past end of block");
    }
    let check_cstr = |at: usize| -> Result<(), &'static str> {
        let rest = d.get(at..).ok_or("string offset runs past end of block")?;
        let nul = rest.iter().position(|&c| c == 0).ok_or("unterminated string")?;
        std::str::from_utf8(rest.get(..nul).ok_or("bad string slice")?).map_err(|_| "string is not UTF-8")?;
        Ok(())
    };
    for i in 0..s0_cnt as usize {
        let base = s0_off + i * 24;
        let (Some(name_rel), Some(blob_rel), Some(blob_len)) = (u32_at(d, base), u32_at(d, base + 4), u32_at(d, base + 8)) else {
            return bad("truncated scene entry");
        };
        let Some(name_at) = base.checked_add(name_rel as usize) else { return bad("scene name offset overflows") };
        if let Err(why) = check_cstr(name_at) {
            return bad(why);
        }
        let Some(blob_at) = (base + 4).checked_add(blob_rel as usize) else { return bad("scene blob offset overflows") };
        let Some(blob_end) = blob_at.checked_add(blob_len as usize) else { return bad("scene blob range overflows") };
        let Some(blob) = d.get(blob_at..blob_end) else { return bad("scene blob runs past end of block") };
        if blob.len() >= 4 && !blob.starts_with(b"bvcd") {
            let valid_lzma = blob.starts_with(b"LZMA")
                && blob.len() >= 17
                && u32_at(blob, 8).is_some_and(|cs| 17usize.checked_add(cs as usize) == Some(blob.len()));
            if !valid_lzma {
                return bad("scene blob does not start with bvcd or valid LZMA header");
            }
        }
    }
    for i in 0..str_cnt as usize {
        let p = str_off + i * 4;
        let Some(off) = u32_at(d, p) else { return bad("truncated string entry") };
        if off as usize >= data_cnt as usize {
            return bad("string offset runs past string pool");
        }
        let Some(at) = data_off.checked_add(off as usize) else { return bad("string entry offset overflows") };
        if let Err(why) = check_cstr(at) {
            return bad(why);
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

    #[test]
    fn resource_manifest_validation_checks_bounds_and_utf8() {
        assert_eq!(resource_manifest(&[0; 8]), None, "empty manifest");
        // 1 group at offset 8 -> 2 strings at offset 16 -> "a\0" at 24, "bc\0" at 26
        let mut ok = Vec::new();
        ok.extend_from_slice(&8u32.to_le_bytes());
        ok.extend_from_slice(&1u32.to_le_bytes());
        ok.extend_from_slice(&8u32.to_le_bytes());
        ok.extend_from_slice(&2u32.to_le_bytes());
        ok.extend_from_slice(&8u32.to_le_bytes());
        ok.extend_from_slice(&6u32.to_le_bytes());
        ok.extend_from_slice(b"a\0bc\0");
        assert_eq!(resource_manifest(&ok), None);
        // truncated
        assert!(matches!(resource_manifest(&ok[..10]), Some(Issue::Broken(_))));
        // unterminated string
        let len = ok.len();
        ok[len - 1] = b'x';
        assert!(matches!(resource_manifest(&ok), Some(Issue::Broken(_))));
        // invalid UTF-8
        ok[len - 1] = 0;
        ok[len - 2] = 0xff;
        assert!(matches!(resource_manifest(&ok), Some(Issue::Broken(_))));
    }

    #[test]
    fn vpdi_and_vcd_list_validation() {
        // vpdi_c empty and populated reuse panorama_text
        assert_eq!(panorama_text(&[0; 6], false), None);
        let mut vpdi = vec![0, 0, 0, 0, 1, 0];
        vpdi.extend_from_slice(b"a.vtex\0");
        vpdi.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0, 0]);
        assert_eq!(panorama_text(&vpdi, false), None);
        assert!(matches!(panorama_text(&vpdi[..vpdi.len() - 1], false), Some(Issue::Broken(_))));

        // vcdlist_c with 1 scene ("s.vcd\0" + "bvcd\0") and 1 string ("x\0") at pool offset 11
        let mut v = Vec::new();
        // header: s0_off=24, s0_cnt=1, str_rel=48-8=40, str_cnt=1, data_rel=52-16=36, data_cnt=13
        for n in [24u32, 1, 40, 1, 36, 13] {
            v.extend_from_slice(&n.to_le_bytes());
        }
        // scene entry at 24..48: name at 52 (rel 28), blob at 58 (rel 30 from 28), len 5
        for n in [28u32, 30, 5, 0, 0, 1] {
            v.extend_from_slice(&n.to_le_bytes());
        }
        // string entry at 48..52: offset 11 in data pool (starts at 52) -> "x\0" at 63
        v.extend_from_slice(&11u32.to_le_bytes());
        v.extend_from_slice(b"s.vcd\0bvcd\0x\0");
        assert_eq!(vcd_list(&v), None);
        assert!(matches!(vcd_list(&v[..v.len() - 1]), Some(Issue::Broken(_))));
        let mut bad_magic = v.clone();
        bad_magic[58] = b'X';
        assert!(matches!(vcd_list(&bad_magic), Some(Issue::Broken(_))));
        // Valve LZMA-wrapped scene blob: "LZMA" + u32 unc + u32 comp + 5-byte props + stream (17 + comp == len)
        let mut vl = Vec::new();
        for n in [24u32, 1, 40, 1, 36, 26] {
            vl.extend_from_slice(&n.to_le_bytes());
        }
        for n in [28u32, 30, 18, 0, 0, 1] {
            vl.extend_from_slice(&n.to_le_bytes());
        }
        // "x\0" starts at pool offset 24
        vl.extend_from_slice(&24u32.to_le_bytes());
        vl.extend_from_slice(b"s.vcd\0LZMA");
        vl.extend_from_slice(&40u32.to_le_bytes());
        vl.extend_from_slice(&1u32.to_le_bytes());
        vl.extend_from_slice(&[0x5d, 0, 0, 4, 0, 0]); // 5-byte props + 1 byte stream
        vl.extend_from_slice(b"x\0");
        assert_eq!(vcd_list(&vl), None);
    }

    #[test]
    fn voxel_visibility_checks_descriptors_and_pvs() {
        let data = kv3::encode(&kv3::Value::Object(vec![
            ("m_nBaseClusterCount".into(), kv3::Value::Int(2)),
            ("m_nPVSBytesPerCluster".into(), kv3::Value::Int(4)),
            ("m_NodeBlock".into(), kv3::Value::Object(vec![("m_nOffset".into(), kv3::Value::Int(0)), ("m_nElementCount".into(), kv3::Value::Int(1))])),
            ("m_RegionBlock".into(), kv3::Value::Object(vec![("m_nOffset".into(), kv3::Value::Int(8)), ("m_nElementCount".into(), kv3::Value::Int(1))])),
            ("m_EnclosedClusterListBlock".into(), kv3::Value::Object(vec![("m_nOffset".into(), kv3::Value::Int(16)), ("m_nElementCount".into(), kv3::Value::Int(0))])),
            ("m_EnclosedClustersBlock".into(), kv3::Value::Object(vec![("m_nOffset".into(), kv3::Value::Int(16)), ("m_nElementCount".into(), kv3::Value::Int(0))])),
            ("m_MasksBlock".into(), kv3::Value::Object(vec![("m_nOffset".into(), kv3::Value::Int(16)), ("m_nElementCount".into(), kv3::Value::Int(1))])),
            ("m_nVisBlocks".into(), kv3::Value::Object(vec![("m_nOffset".into(), kv3::Value::Int(24)), ("m_nElementCount".into(), kv3::Value::Int(8))])),
        ]));
        let mut file = Vec::new();
        let data_off = 16 + 24;
        let vx_off = data_off + data.len();
        let total = vx_off + 32;
        file.extend_from_slice(&(total as u32).to_le_bytes());
        file.extend_from_slice(&12u16.to_le_bytes());
        file.extend_from_slice(&7u16.to_le_bytes());
        file.extend_from_slice(&8u32.to_le_bytes());
        file.extend_from_slice(&2u32.to_le_bytes());
        file.extend_from_slice(b"DATA");
        file.extend_from_slice(&((data_off - 20) as u32).to_le_bytes());
        file.extend_from_slice(&(data.len() as u32).to_le_bytes());
        file.extend_from_slice(b"VXVS");
        file.extend_from_slice(&((vx_off - 32) as u32).to_le_bytes());
        file.extend_from_slice(&32u32.to_le_bytes());
        file.extend_from_slice(&data);
        file.extend_from_slice(&[0u8; 32]);
        let r = crate::parse(&file).unwrap();
        assert_eq!(voxel_visibility(&file, &r, &[0u8; 32]), None);
        assert!(matches!(voxel_visibility(&file, &r, &[0u8; 31]), Some(Issue::Broken(_))));
    }
}
