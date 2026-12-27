//! The frame sheet of a compiled texture: a texture that holds many pictures says in its extra data which rectangles
//! they are, as sequences of frames. An effect shows one frame at a time, never the whole.
//!
//! The header's last two fields say where the extra data is and how many parts it has; each part is its kind, where it
//! lies and how long it is. Kind 2 is the sheet: a version, how many sequences, and for each its number, four switches,
//! its frames, its speed, its name and its settings. Every place is counted from the field that names it.

/// A rectangle in shares of the texture: left, top, right, bottom.
pub type Rect = [f32; 4];

/// One picture of a frame: the part of the texture that holds something, and the whole of the frame around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Image {
    pub cropped: Rect,
    pub whole: Rect,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    /// How long it is shown, beside the others of its sequence.
    pub time: f32,
    pub images: Vec<Image>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sequence {
    /// The number an effect asks for it by.
    pub id: u32,
    /// It ends at its last frame, where the others start over.
    pub clamp: bool,
    /// It holds an alpha alone, or a colour alone.
    pub no_color: bool,
    pub no_alpha: bool,
    pub frames: Vec<Frame>,
    pub speed: f32,
}

/// More frames than any texture of Valve's has: what a damaged count is held to.
const MOST: usize = 1 << 16;

fn u32_at(b: &[u8], p: usize) -> Option<u32> {
    b.get(p..p.checked_add(4)?).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn f32_at(b: &[u8], p: usize) -> Option<f32> {
    u32_at(b, p).map(f32::from_bits)
}

/// Where the field at `p` points to.
fn there(b: &[u8], p: usize) -> Option<usize> {
    p.checked_add(u32_at(b, p)? as usize)
}

/// The sheet of a compiled texture: `Ok(None)` for one that has none, an error for one that does not read.
pub fn sheet(data: &[u8]) -> Result<Option<Vec<Sequence>>, String> {
    let r = crate::parse(data).map_err(|e| e.to_string())?;
    let Some(b) = r.block(b"DATA") else { return Ok(None) };
    let d = crate::block_bytes(data, b);
    let Some(parts) = u32_at(d, 36).filter(|n| *n > 0) else { return Ok(None) };
    let first = there(d, 32).ok_or("its extra data lies past its end")?;
    // a texture of Valve's has three at most
    if parts > 64 {
        return Err(format!("it says it has {parts} parts of extra data"));
    }
    let mut found = None;
    for i in 0..parts as usize {
        let at = first + i * 12;
        let kind = u32_at(d, at).ok_or("its extra data is cut short")?;
        if kind == 2 {
            let from = there(d, at + 4).ok_or("its frame sheet lies past its end")?;
            let size = u32_at(d, at + 8).unwrap_or(0) as usize;
            let s = from.checked_add(size).and_then(|end| d.get(from..end)).ok_or("its frame sheet lies past its end")?;
            // which of two the engine takes has not been seen
            if found.is_some() {
                return Err("it has more than one frame sheet".into());
            }
            found = Some(sequences(s).ok_or("its frame sheet is cut short or not in the form that is read")?);
        }
    }
    Ok(found)
}

fn sequences(s: &[u8]) -> Option<Vec<Sequence>> {
    if u32_at(s, 0)? != 8 {
        return None;
    }
    let mut out = Vec::new();
    let mut frames = 0usize;
    for i in 0..u32_at(s, 4)? as usize {
        // number, four switches, frames, how many, speed, name, settings, how many: 32 bytes
        let p = 8 + i * 32;
        let mut q = Sequence { id: u32_at(s, p)?, clamp: *s.get(p + 4)? != 0, no_color: *s.get(p + 6)? != 0, no_alpha: *s.get(p + 7)? != 0, speed: f32_at(s, p + 16)?, frames: Vec::new() };
        let from = there(s, p + 8)?;
        for f in 0..u32_at(s, p + 12)? as usize {
            // how long, images, how many
            let p = from.checked_add(f * 12)?;
            let mut frame = Frame { time: f32_at(s, p)?, images: Vec::new() };
            let images = there(s, p + 4)?;
            for k in 0..u32_at(s, p + 8)? as usize {
                frames += 1;
                if frames > MOST {
                    return None;
                }
                let at = images.checked_add(k * 32)?;
                let n = |j: usize| f32_at(s, at + j * 4);
                frame.images.push(Image { cropped: [n(0)?, n(1)?, n(2)?, n(3)?], whole: [n(4)?, n(5)?, n(6)?, n(7)?] });
            }
            frames += 1;
            if frames > MOST {
                return None;
            }
            q.frames.push(frame);
        }
        out.push(q);
    }
    Some(out)
}

/// The `DATA` block of a texture with one mip and this sheet, for fixtures.
pub fn synth(width: u16, height: u16, format: u8, sheet: &[Sequence]) -> Vec<u8> {
    let mut s: Vec<u8> = [8u32, sheet.len() as u32].iter().flat_map(|x| x.to_le_bytes()).collect();
    s.resize(8 + sheet.len() * 32, 0);
    let put = |s: &mut Vec<u8>, at: usize, x: u32| s[at..at + 4].copy_from_slice(&x.to_le_bytes());
    for (i, q) in sheet.iter().enumerate() {
        let p = 8 + i * 32;
        let frames = s.len();
        put(&mut s, p, q.id);
        s[p + 4] = q.clamp.into();
        s[p + 6] = q.no_color.into();
        s[p + 7] = q.no_alpha.into();
        put(&mut s, p + 8, (frames - (p + 8)) as u32);
        put(&mut s, p + 12, q.frames.len() as u32);
        put(&mut s, p + 16, q.speed.to_bits());
        s.resize(frames + q.frames.len() * 12, 0);
        for (k, f) in q.frames.iter().enumerate() {
            let (p, images) = (frames + k * 12, s.len());
            put(&mut s, p, f.time.to_bits());
            put(&mut s, p + 4, (images - (p + 4)) as u32);
            put(&mut s, p + 8, f.images.len() as u32);
            s.extend(f.images.iter().flat_map(|i| i.cropped.into_iter().chain(i.whole)).flat_map(f32::to_le_bytes));
        }
    }
    let mut d = crate::texture::synth_header(width, height, format);
    d.truncate(32);
    // where the one part is and how many there are; its kind, where it lies and how long it is
    d.extend([8u32, 1, 2, 8, s.len() as u32].iter().flat_map(|x| x.to_le_bytes()));
    d.extend(s);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(r: Rect) -> Frame {
        Frame { time: 1.0, images: vec![Image { cropped: r, whole: r }] }
    }

    #[test]
    fn a_sheet_reads_back() {
        let q = |id: u32, frames: Vec<Frame>| Sequence { id, clamp: id == 1, speed: 3.0, frames, ..Default::default() };
        let mut two = whole([0.0, 0.0, 0.5, 0.5]);
        two.images.push(Image { cropped: [0.1, 0.1, 0.2, 0.2], whole: [0.0, 0.0, 0.5, 0.5] });
        let sheet = vec![q(0, vec![two, whole([0.5, 0.0, 1.0, 0.5])]), Sequence { no_alpha: true, ..q(1, vec![whole([0.0, 0.5, 1.0, 1.0])]) }, q(2, vec![])];
        let of = |d: Vec<u8>| super::sheet(&crate::synth_with(&[], &[(*b"DATA", d)]));
        let d = synth(8, 8, 28, &sheet);
        assert_eq!(of(d.clone()), Ok(Some(sheet)));
        // the header reads as it does without one, and a texture without one has none
        let t = crate::texture::info(&crate::synth_with(&[], &[(*b"DATA", d.clone())])).unwrap();
        assert_eq!((t.width, t.format, t.mips), (8, 28, 1));
        assert_eq!(of(crate::texture::synth_header(8, 8, 28)), Ok(None));
        // cut short anywhere it is an error, never a sheet with less in it
        for n in 40..d.len() {
            assert!(of(d[..n].to_vec()).is_err(), "{n}");
        }
        // counts and places of its own that say more than it holds, and a form that is not read
        for (at, x) in [(56, u32::MAX), (56, 4), (72, u32::MAX), (72, 1 << 20), (68, u32::MAX), (52, 7), (48, u32::MAX)] {
            let mut d = d.clone();
            d[at..at + 4].copy_from_slice(&x.to_le_bytes());
            assert!(of(d).is_err(), "{at}");
        }
    }
}
