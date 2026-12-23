//! A zip writer that can give a member any name, any stated kind and any date it is told. Every member is plain:
//! stored or deflated, its size and checksum true.

use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug)]
pub struct Member {
    /// The name's bytes as the zip holds them.
    pub name: Vec<u8>,
    /// Whether the zip says the name is UTF-8 (general flag bit 11).
    pub utf8: bool,
    pub data: Vec<u8>,
    /// The Unix mode, for a member that says it is something other than a file.
    pub unix_mode: Option<u32>,
    /// What is in it, when it is a zip of its own.
    pub inner: Option<Vec<Member>>,
    /// Its data deflated, once somebody asked, for this and every copy of it. `None` when that saves nothing.
    pub(crate) deflated: Arc<OnceLock<Option<Vec<u8>>>>,
    /// The password it is encrypted with, in the zip format's own old cipher.
    pub password: Option<&'static str>,
}

impl Member {
    pub fn new(name: &str, data: Vec<u8>) -> Member {
        Member { name: name.as_bytes().to_vec(), utf8: true, data, unix_mode: None, inner: None, password: None, deflated: Default::default() }
    }

    /// Other bytes under the same name.
    pub fn with(&self, data: Vec<u8>) -> Member {
        Member { data, deflated: Default::default(), ..self.clone() }
    }

    fn deflated(&self) -> Option<&[u8]> {
        // a picture or a zip is packed already
        let name = self.text().to_ascii_lowercase();
        if [".jpg", ".jpeg", ".png", ".webp", ".zip"].iter().any(|e| name.ends_with(e)) {
            return None;
        }
        self.deflated.get_or_init(|| Some(mark::zlib::deflate(&self.data)).filter(|d| d.len() < self.data.len())).as_deref()
    }

    /// A zip inside the zip.
    pub fn zip(name: &str, members: Vec<Member>) -> Member {
        Member { inner: Some(members.clone()), ..Member::new(name, bytes(&members)) }
    }

    /// The name as text: a byte that is not UTF-8 shows as `\u{FFFD}`.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.name).into_owned()
    }
}

/// 2026-01-01 00:00, for every member of every zip: a zip's bytes never depend on the day it was made.
const DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

/// PKWARE's old stream cipher ("ZipCrypto"), which every zip tool reads. Its twelve leading bytes are meant to be
/// random; here they are zero, but for the last, which readers check the password with: the set's bytes never change.
fn encrypt(plain: &[u8], password: &str, crc: u32) -> Vec<u8> {
    let table: Vec<u32> = (0..256u32).map(|n| (0..8).fold(n, |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 })).collect();
    let step = |crc: u32, b: u8| table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    let mut k = [0x1234_5678u32, 0x2345_6789, 0x3456_7890];
    let feed = |b: u8, k: &mut [u32; 3]| {
        k[0] = step(k[0], b);
        k[1] = k[1].wrapping_add(k[0] & 0xFF).wrapping_mul(134_775_813).wrapping_add(1);
        k[2] = step(k[2], (k[1] >> 24) as u8);
    };
    password.bytes().for_each(|b| feed(b, &mut k));
    let head = [0u8; 11].into_iter().chain([(crc >> 24) as u8]);
    head.chain(plain.iter().copied())
        .map(|b| {
            let t = (k[2] | 2) & 0xFFFF;
            let out = b ^ (t.wrapping_mul(t ^ 1) >> 8) as u8;
            feed(b, &mut k);
            out
        })
        .collect()
}

pub fn bytes(members: &[Member]) -> Vec<u8> {
    let (mut body, mut dir) = (Vec::new(), Vec::new());
    for m in members {
        let (method, packed) = m.deflated().map_or_else(|| (0u16, m.data.clone()), |d| (8, d.to_vec()));
        let packed = match m.password {
            Some(p) => encrypt(&packed, p, vpk::crc32(&m.data)),
            None => packed,
        };
        let at = body.len() as u32;
        // what the local header and the directory say alike
        let mut both = Vec::new();
        both.extend(20u16.to_le_bytes());
        both.extend((if m.utf8 { 0x800u16 } else { 0 } | u16::from(m.password.is_some())).to_le_bytes());
        both.extend(method.to_le_bytes());
        both.extend(0u16.to_le_bytes());
        both.extend(DATE.to_le_bytes());
        both.extend(vpk::crc32(&m.data).to_le_bytes());
        both.extend((packed.len() as u32).to_le_bytes());
        both.extend((m.data.len() as u32).to_le_bytes());
        both.extend((m.name.len() as u16).to_le_bytes());
        both.extend(0u16.to_le_bytes());

        body.extend(0x0403_4b50u32.to_le_bytes());
        body.extend(&both);
        body.extend(&m.name);
        body.extend(&packed);

        let unix = 3u16 << 8;
        dir.extend(0x0201_4b50u32.to_le_bytes());
        dir.extend((20 | if m.unix_mode.is_some() { unix } else { 0 }).to_le_bytes());
        dir.extend(&both);
        dir.extend([0u8; 6]); // comment length, disk, internal attributes
        dir.extend((m.unix_mode.unwrap_or(0) << 16).to_le_bytes());
        dir.extend(at.to_le_bytes());
        dir.extend(&m.name);
    }
    let (at, len, n) = (body.len() as u32, dir.len() as u32, members.len() as u16);
    body.extend(dir);
    body.extend(0x0605_4b50u32.to_le_bytes());
    body.extend([0u8; 4]);
    body.extend(n.to_le_bytes());
    body.extend(n.to_le_bytes());
    body.extend(len.to_le_bytes());
    body.extend(at.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body
}
