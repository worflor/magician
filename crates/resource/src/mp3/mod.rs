//! How loud an MP3 stream is, moment by moment, read from the stream itself: `levels`.
//!
//! A sound file says of itself how long and how loud it is (`CTRL`), and that is a note the compiler left, not the
//! sound. So the frames are unpacked as far as their spectrum (side information, scalefactors, Huffman codes), and the
//! power in it is the power of the sound: the last two steps of a decoder only turn it into samples. Two things that
//! changes little are left out: which channel a joint-stereo band goes to, and the overlap between two blocks.
//!
//! The bytes are a stranger's: a frame that doesn't hold together counts as silence, as a player plays it, and every
//! read past the end gives zeros.

mod tables;

use tables::{FOURS_A, FOURS_B, LINBITS, LONG, MIXED, PAIRS, PARTS, SHORT, START};

/// The band a level is measured over, in Hz: what a phone's speaker and an ear both have. A tone outside it is in the
/// file and not heard.
const HEARD: (f64, f64) = (80.0, 14_000.0);
/// The most bytes a frame may reach back for (the bit reservoir).
const RESERVOIR: usize = 511;

/// A frame's header, read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Header {
    pub bytes: usize,
    pub rate: u32,
    pub channels: usize,
    /// MPEG-1: two granules to a frame, where the others have one.
    first: bool,
    crc: bool,
    mid_side: bool,
    intensity: bool,
    /// The row of the band tables for this sample rate.
    row: usize,
}

/// The MPEG layer III frame whose header starts `b`, when it is one.
pub fn header(b: &[u8]) -> Option<Header> {
    let h = b.get(..4)?;
    let (version, layer, rate, hz, pad) = ((h[1] >> 3) & 3, (h[1] >> 1) & 3, (h[2] >> 4) as usize, ((h[2] >> 2) & 3) as usize, ((h[2] >> 1) & 1) as usize);
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 || version == 1 || layer != 1 || rate == 0 || rate == 15 || hz == 3 {
        return None;
    }
    let first = version == 3;
    let kbit: [usize; 15] = if first { [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320] } else { [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160] };
    let (half, up) = match version {
        3 => (0, 6),
        2 => (1, 3),
        _ => (2, 0),
    };
    let per_second = [44100usize, 48000, 32000][hz] >> half;
    let mode = h[3] >> 6;
    Some(Header {
        bytes: if first { 144 } else { 72 } * kbit[rate] * 1000 / per_second + pad,
        rate: per_second as u32,
        channels: if mode == 3 { 1 } else { 2 },
        first,
        crc: h[1] & 1 == 0,
        mid_side: mode == 1 && h[3] & 0x20 != 0,
        intensity: mode == 1 && h[3] & 0x10 != 0,
        row: (hz + up).saturating_sub(1),
    })
}

/// Bits of a byte string, most significant first; past the end they are zeros.
struct Bits<'a> {
    b: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn peek(&self, n: usize) -> u32 {
        let first = self.at / 8;
        let word = (0..5).fold(0u64, |w, i| (w << 8) | u64::from(self.b.get(first + i).copied().unwrap_or(0)));
        ((word >> (40 - self.at % 8 - n)) & ((1u64 << n) - 1)) as u32
    }
    fn take(&mut self, n: usize) -> u32 {
        let x = self.peek(n);
        self.at += n;
        x
    }
}

/// One granule of one channel, from the side information.
#[derive(Clone, Copy, Default)]
struct Granule {
    bits: usize,
    pairs: usize,
    gain: i32,
    packing: usize,
    short: bool,
    mixed: bool,
    tables: [usize; 3],
    regions: [usize; 3],
    window_gain: [i32; 3],
    pre: bool,
    coarse: bool,
    fours_b: bool,
    /// Which groups of scalefactors are the granule's before it.
    shared: usize,
}

fn side(s: &mut Bits, h: &Header) -> Option<(usize, Vec<Granule>)> {
    let n = h.channels * if h.first { 2 } else { 1 };
    let back = s.take(if h.first { 9 } else { 8 }) as usize;
    s.take(match (h.first, h.channels) {
        (true, 1) => 5,
        (true, _) => 3,
        (false, c) => c,
    });
    let shared: Vec<usize> = (0..h.channels).map(|_| if h.first { s.take(4) as usize } else { 0 }).collect();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let mut g = Granule { bits: s.take(12) as usize, pairs: s.take(9) as usize, gain: s.take(8) as i32, packing: s.take(if h.first { 4 } else { 9 }) as usize, ..Granule::default() };
        if g.pairs > 288 {
            return None;
        }
        if s.take(1) == 1 {
            let kind = s.take(2);
            if kind == 0 {
                return None;
            }
            g.mixed = s.take(1) == 1 && kind == 2;
            g.short = kind == 2;
            g.regions = [if g.short && !g.mixed { 8 } else { 7 }, 255, 255];
            g.tables = [s.take(5) as usize, s.take(5) as usize, 0];
            g.window_gain = [s.take(3) as i32, s.take(3) as i32, s.take(3) as i32];
        } else {
            g.tables = [s.take(5) as usize, s.take(5) as usize, s.take(5) as usize];
            g.regions = [s.take(4) as usize, s.take(3) as usize, 255];
        }
        g.pre = if h.first { s.take(1) == 1 } else { g.packing >= 500 };
        g.coarse = s.take(1) == 1;
        g.fours_b = s.take(1) == 1;
        g.shared = if i >= h.channels && !g.short { shared[i - h.channels] } else { 0 };
        out.push(g);
    }
    Some((back, out))
}

/// The widths of a granule's bands and how many of them are long ones.
fn bands(h: &Header, g: &Granule) -> (&'static [u8], usize) {
    match (g.short, g.mixed) {
        (true, false) => (&SHORT[h.row], 0),
        (true, true) => (&MIXED[h.row], if h.first { 8 } else { 6 }),
        _ => (&LONG[h.row], 22),
    }
}

/// The gain of each band as a power of two in quarters, and `held`: the scalefactors a next granule may share.
fn gains(s: &mut Bits, h: &Header, g: &Granule, second: bool, held: &mut [u8; 40]) -> [i32; 40] {
    let (_, long) = bands(h, g);
    let parts = &PARTS[usize::from(g.short) + usize::from(long == 0)];
    let (mut sizes, mut from, mut shared) = ([0usize; 4], 0, g.shared);
    if h.first {
        let p = [0, 1, 2, 3, 12, 5, 6, 7, 9, 10, 11, 13, 14, 15, 18, 19][g.packing & 15];
        sizes = [p >> 2, p >> 2, p & 3, p & 3];
    } else {
        const MOD: [usize; 24] = [5, 5, 4, 4, 5, 5, 4, 1, 4, 3, 1, 1, 5, 6, 6, 1, 4, 4, 4, 1, 4, 3, 1, 1];
        let over = h.intensity && second;
        let mut left = g.packing >> usize::from(over);
        from = if over { 12 } else { 0 };
        shared = 0;
        while from < MOD.len() {
            let all: usize = MOD[from..from + 4].iter().product();
            if left < all {
                let mut per = 1;
                for i in (0..4).rev() {
                    sizes[i] = left / per % MOD[from + i];
                    per *= MOD[from + i];
                }
                break;
            }
            left -= all;
            from += 4;
        }
    }
    let mut at = 0;
    for i in 0..4 {
        let n = usize::from(parts.get(from + i).copied().unwrap_or(0));
        for slot in held.iter_mut().skip(at).take(n) {
            if shared & (8 >> i) == 0 {
                *slot = if sizes[i] > 0 { s.take(sizes[i]) as u8 } else { 0 };
            }
        }
        at += n;
    }
    let step = if g.coarse { 4 } else { 2 };
    let mut out = [0i32; 40];
    for (i, o) in out.iter_mut().enumerate() {
        let mut f = i32::from(if i < at { held[i] } else { 0 }) * step;
        if g.short && i >= long {
            f += g.window_gain[(i - long) % 3] * 8;
        } else if g.pre && (11..21).contains(&i) {
            f += [1, 1, 1, 1, 2, 2, 3, 3, 3, 2][i - 11] * step;
        }
        // mid and side hold the power of left and right between them, so they are taken as they are
        *o = g.gain - 210 - f;
    }
    out
}

/// The power in one granule of one channel: over the band an ear has, over all of it, and over that band as an ear weighs
/// it (`weight`, per line). `end` is the bit its data stops at.
fn power(s: &mut Bits, h: &Header, g: &Granule, gains: &[i32; 40], end: usize, weight: &[f64; 576]) -> (f64, f64, f64) {
    let (widths, long) = bands(h, g);
    // a short block is three transforms of a third the length, each heard for a third of the time
    let part = |band: usize| if g.short && band >= long { 1.0 / 3.0 } else { 1.0 };
    let hz = f64::from(h.rate) / 2.0 / 576.0;
    let heard = ((HEARD.0 / hz) as usize)..((HEARD.1 / hz) as usize).min(576);
    let (mut band, mut left, mut line, mut sum) = (0usize, usize::from(widths[0]), 0usize, (0.0f64, 0.0f64, 0.0f64));
    let mut gain = part(0) * 2f64.powf(f64::from(gains[0]) / 2.0);
    let small: [f64; 16] = std::array::from_fn(|x| (x as f64).powf(8.0 / 3.0));
    let mut add = |x: u32, line: &mut usize| {
        if x > 0 {
            let p = small.get(x as usize).copied().unwrap_or_else(|| f64::from(x).powf(8.0 / 3.0)) * gain;
            sum.1 += p;
            if heard.contains(line) {
                sum.0 += p;
                sum.2 += p * weight.get(*line).copied().unwrap_or(0.0);
            }
        }
        *line += 1;
        left -= 1;
        if left == 0 && band + 1 < widths.len() && widths[band + 1] > 0 {
            band += 1;
            left = usize::from(widths[band]);
            gain = part(band) * 2f64.powf(f64::from(gains.get(band).copied().unwrap_or(0)) / 2.0);
        } else if left == 0 {
            left = usize::MAX;
        }
        band
    };
    let (mut region, mut stop) = (0, g.regions[0]);
    let mut here = 0;
    for _ in 0..g.pairs {
        if s.at >= end || line >= 575 {
            break;
        }
        while here > stop && region < 2 {
            region += 1;
            stop += 1 + g.regions[region];
        }
        let table = g.tables[region];
        let from = usize::from(START[table]);
        let mut wide = 5;
        let mut leaf = PAIRS[from + s.peek(wide) as usize];
        while leaf < 0 {
            s.at += wide;
            wide = (leaf & 7) as usize;
            let next = from as i32 + s.peek(wide) as i32 - i32::from(leaf >> 3);
            leaf = PAIRS.get(next as usize).copied().unwrap_or(0);
        }
        s.at += (leaf >> 8) as usize;
        for v in [leaf & 15, (leaf >> 4) & 15] {
            let mut x = v as u32;
            if x == 15 && LINBITS[table] > 0 {
                x += s.take(usize::from(LINBITS[table]));
            }
            if x > 0 {
                s.at += 1; // its sign
            }
            here = add(x, &mut line);
        }
    }
    while s.at < end && line + 4 <= 576 {
        let first = s.peek(4) as usize;
        let mut leaf = if g.fours_b { FOURS_B[first] } else { FOURS_A[first] };
        if leaf & 8 == 0 {
            let more = usize::from(leaf & 3);
            let next = ((s.peek(4 + more) as usize) & ((1 << more) - 1)) + usize::from(leaf >> 3);
            leaf = FOURS_A.get(next).copied().unwrap_or(8);
        }
        s.at += usize::from(leaf & 7);
        if s.at > end {
            break;
        }
        for i in 0..4 {
            let on = u32::from(leaf & (128 >> i) != 0);
            s.at += on as usize;
            add(on, &mut line);
        }
    }
    sum
}

/// A stream measured: how loud each stretch of 576 samples is, as the mean square of its samples (1 is full scale).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Levels {
    pub rate: u32,
    pub channels: usize,
    /// How many samples of one channel each level speaks for.
    pub step: usize,
    /// The power in the band `HEARD`, and in all of the spectrum.
    pub power: Vec<(f32, f32)>,
    /// The power in the band `HEARD` as an ear weighs it, one for each of `power`.
    pub ear: Vec<f32>,
}

/// Where the first frame of a stream starts: after an ID3v2 tag, whose size is four bytes of seven bits and counts
/// neither its ten bytes of header nor, from version 2.4, the ten of a footer its flags announce.
pub fn start(stream: &[u8]) -> usize {
    match stream.get(..10) {
        Some(t) if t.starts_with(b"ID3") => {
            let size = t[6..10].iter().fold(0usize, |n, &b| (n << 7) | usize::from(b & 0x7F));
            let footer = if t[3] >= 4 && t[5] & 0x10 != 0 { 10 } else { 0 };
            10 + size + footer
        }
        _ => 0,
    }
}

/// How loud a stream is all the way through. None when its first frame is no layer III frame.
pub fn levels(stream: &[u8]) -> Option<Levels> {
    let mut at = start(stream);
    let first = header(stream.get(at..)?)?;
    let mut out = Levels { rate: first.rate, channels: first.channels, step: 576, power: Vec::new(), ear: Vec::new() };
    let line = f64::from(first.rate) / 2.0 / 576.0;
    let weight: [f64; 576] = std::array::from_fn(|i| crate::sound::a_weight((i as f64 + 0.5) * line));
    let mut kept: Vec<u8> = Vec::new();
    let mut held = [[0u8; 40]; 2];
    while let Some(h) = stream.get(at..).and_then(header) {
        let frame = &stream[at..(at + h.bytes).min(stream.len())];
        at += h.bytes;
        let info = 4 + if h.crc { 2 } else { 0 };
        let long = match (h.first, h.channels) {
            (true, 1) | (false, 2) => 17,
            (true, _) => 32,
            (false, _) => 9,
        };
        let granules = if h.first { 2 } else { 1 };
        let mut heard = [(0.0f64, 0.0f64, 0.0f64); 2];
        if let (Some(si), Some(body)) = (frame.get(info..info + long), frame.get(info + long..)) {
            let read = side(&mut Bits { b: si, at: 0 }, &h);
            let have = kept.len();
            kept.extend_from_slice(body);
            if let Some((back, all)) = read.filter(|(back, _)| *back <= have) {
                let data = &kept[have - back..];
                let mut s = Bits { b: data, at: 0 };
                // the frame that carries an encoder's own notes (Xing, Info, LAME) is played as silence
                for (i, g) in all.iter().enumerate() {
                    let (ch, end) = (i % h.channels, s.at + g.bits);
                    let gain = gains(&mut s, &h, g, ch == 1, &mut held[ch]);
                    let p = power(&mut s, &h, g, &gain, end, &weight);
                    let to = &mut heard[i / h.channels];
                    let of = |x: f64| x / h.channels as f64;
                    (to.0, to.1, to.2) = (to.0 + of(p.0), to.1 + of(p.1), to.2 + of(p.2));
                    s.at = end;
                }
            }
            let drop = kept.len().saturating_sub(RESERVOIR);
            kept.drain(..drop);
        }
        out.power.extend(heard[..granules].iter().map(|p| ((p.0 * SCALE) as f32, (p.1 * SCALE) as f32)));
        out.ear.extend(heard[..granules].iter().map(|p| (p.2 * SCALE) as f32));
    }
    Some(out)
}

/// From the power of a granule's spectrum to the mean square of its samples, measured against ffmpeg's decoding of the
/// game's own sounds.
const SCALE: f64 = 0.5;

/// One mono frame of 128 kbit at 44,100 Hz whose two granules hold a one on each of the first `4 * quads` lines, at
/// `gain`, or whose data is `noise`: an MP3 stream for a test, so that none of anyone's sounds is in the repository.
pub fn synth_frame(quads: usize, gain: u8, noise: Option<&[u8]>) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::new();
    let mut put = |x: u32, n: u32| bits.extend((0..n).rev().map(|i| x >> i & 1 == 1));
    put(0xfffb_90c0, 32);
    // no bytes from earlier frames, five private bits, no factors shared between the granules
    put(0, 18);
    for _ in 0..2 {
        put(quads as u32 * 8, 12); // how many bits it takes
        put(u32::from(noise.is_some()) * 64, 9); // pairs from the big tables
        put(u32::from(gain), 8);
        put(0, 4 + 1);
        put(if noise.is_some() { 0b01101_01111_10000 } else { 0 }, 15); // tables
        put(0, 4 + 3 + 2);
        put(1, 1); // the plain table of fours
    }
    for _ in 0..2 * quads {
        put(0, 8); // four ones, none of them below zero
    }
    let mut out: Vec<u8> = bits.chunks(8).map(|b| b.iter().enumerate().fold(0, |x, (i, on)| x | u8::from(*on) << (7 - i))).collect();
    out.extend_from_slice(noise.unwrap_or(&[]));
    out.resize(417, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_as_loud_as_what_is_in_it() {
        let read = |f: Vec<u8>| levels(&f.repeat(4)).unwrap();
        let (a, b) = (read(synth_frame(16, 170, None)), read(synth_frame(16, 178, None)));
        assert_eq!((a.rate, a.channels, a.power.len()), (44100, 1, 8));
        // eight steps of gain are four times the size, and sixteen times the power
        for (x, y) in a.power.iter().zip(&b.power) {
            assert!(x.0 > 0.0 && (y.0 / x.0 - 16.0).abs() < 0.01 && (y.1 / x.1 - 16.0).abs() < 0.01, "{x:?} {y:?}");
            // the first two lines are under the hearing: 62 of the 64 are not
            assert!((x.0 / x.1 - 61.0 / 64.0).abs() < 0.03, "{x:?}");
        }
        // twice the lines, twice the power
        let c = read(synth_frame(32, 170, None));
        assert!((c.power[3].1 / a.power[3].1 - 2.0).abs() < 0.01);
    }

    #[test]
    fn a_frame_is_weighed_as_an_ear_weighs_its_lines() {
        // one on each of the first `lines` lines, the two under 80 Hz not heard
        for quads in [4, 40] {
            let l = levels(&synth_frame(quads, 210, None)).unwrap();
            let lines = 2..quads * 4;
            let mean = lines.clone().map(|i| crate::sound::a_weight((i as f64 + 0.5) * 22_050.0 / 576.0)).sum::<f64>() / lines.len() as f64;
            let got = f64::from(l.ear[1] / l.power[1].0);
            assert!((got / mean - 1.0).abs() < 0.01, "{quads}: {got} {mean}");
        }
    }

    #[test]
    fn frames_with_nothing_in_them_are_silence() {
        // `silent_audio` (a red-team pak on 6965): every header kept and every byte behind it zeroed
        let mut f = synth_frame(16, 210, None);
        f[4..].fill(0);
        let l = levels(&f.repeat(3)).unwrap();
        assert!(l.power.len() == 6 && l.power.iter().all(|p| *p == (0.0, 0.0)));
        assert!(levels(&[]).is_none() && levels(&[7; 400]).is_none());
        // a stream cut in its last frame keeps what is before it
        let whole = synth_frame(16, 210, None).repeat(3);
        assert!(levels(&whole[..whole.len() - 100]).unwrap().power.len() >= 4);
    }
}
