//! Reading memory that may not be there.
//!
//! The engine's objects are read through this and never through a reference: every read says whether it worked, so a
//! layout a game update moved is a value that is missing, not a crash. A test stands a made-up memory in its place.

pub trait Memory {
    /// Copy `buf.len()` bytes from an address. False when they can't be read.
    fn read(&self, at: usize, buf: &mut [u8]) -> bool;

    fn u8(&self, at: usize) -> Option<u8> {
        let mut b = [0; 1];
        self.read(at, &mut b).then(|| u8::from_le_bytes(b))
    }
    fn u16(&self, at: usize) -> Option<u16> {
        let mut b = [0; 2];
        self.read(at, &mut b).then(|| u16::from_le_bytes(b))
    }
    fn u32(&self, at: usize) -> Option<u32> {
        let mut b = [0; 4];
        self.read(at, &mut b).then(|| u32::from_le_bytes(b))
    }
    fn u64(&self, at: usize) -> Option<u64> {
        let mut b = [0; 8];
        self.read(at, &mut b).then(|| u64::from_le_bytes(b))
    }
    fn f32(&self, at: usize) -> Option<f32> {
        let mut b = [0; 4];
        self.read(at, &mut b).then(|| f32::from_le_bytes(b))
    }
    /// A pointer that isn't null.
    fn ptr(&self, at: usize) -> Option<usize> {
        self.u64(at).map(|v| v as usize).filter(|v| *v != 0)
    }
    /// The text at an address, up to its end or `max` bytes. `None` when it can't be read or isn't plain ASCII.
    fn text(&self, at: usize, max: usize) -> Option<String> {
        let mut out = Vec::new();
        while out.len() < max {
            // up to the end of the page, so that a string near the end of its memory is still read
            let here = at.checked_add(out.len())?;
            let n = (max - out.len()).min(64).min(4096 - here % 4096);
            let mut b = [0u8; 64];
            if !self.read(here, &mut b[..n]) {
                return None;
            }
            if let Some(i) = b[..n].iter().position(|c| *c == 0) {
                out.extend_from_slice(&b[..i]);
                break;
            }
            out.extend_from_slice(&b[..n]);
        }
        out.iter().all(|c| (32..127).contains(c)).then(|| String::from_utf8_lossy(&out).into_owned())
    }
}

/// A made-up memory for tests: one block at an address, with a cursor to lay things out in it.
#[cfg(test)]
pub struct Block {
    pub base: usize,
    pub data: Vec<u8>,
}

#[cfg(test)]
impl Block {
    pub fn new(base: usize, len: usize) -> Block {
        Block { base, data: vec![0; len] }
    }
    pub fn put(&mut self, at: usize, bytes: &[u8]) {
        let o = at - self.base;
        self.data[o..o + bytes.len()].copy_from_slice(bytes);
    }
    pub fn put_u64(&mut self, at: usize, v: usize) {
        self.put(at, &(v as u64).to_le_bytes());
    }
    pub fn put_u32(&mut self, at: usize, v: u32) {
        self.put(at, &v.to_le_bytes());
    }
}

#[cfg(test)]
impl Memory for Block {
    fn read(&self, at: usize, buf: &mut [u8]) -> bool {
        let Some(o) = at.checked_sub(self.base) else { return false };
        let Some(s) = o.checked_add(buf.len()).and_then(|e| self.data.get(o..e)) else { return false };
        buf.copy_from_slice(s);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_ends_at_its_zero_and_a_read_past_the_end_fails() {
        let mut b = Block::new(0x1000, 0x2000);
        b.put(0x1FF8, b"hero_inferno\0");
        assert_eq!(b.text(0x1FF8, 100).as_deref(), Some("hero_inferno"), "across a page");
        assert_eq!(b.text(0x1FF8, 4).as_deref(), Some("hero"));
        b.put(0x1100, &[0xFF, 0]);
        assert_eq!(b.text(0x1100, 9), None, "not text");
        assert_eq!(b.u32(0x2FFE), None);
        assert_eq!((b.u64(usize::MAX - 3), b.u64(0)), (None, None));
        assert_eq!(b.ptr(0x1000), None, "a null pointer is none");
    }
}
