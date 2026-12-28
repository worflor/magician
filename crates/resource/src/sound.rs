//! What a compiled sound (`.vsnd_c`) plays, read from its samples: `heard`.
//!
//! The file says of itself how long and how loud it is, in `CTRL`. The game plays the samples that follow the blocks,
//! so those are what is measured here, and `disagrees` says where the two are not about the same sound.

use crate::kv3::{self, Value};
use crate::mp3;

/// A sound measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// How long its samples are, in seconds.
    pub seconds: f64,
    /// How loud its loudest moment is, as the root mean square over about 13 ms: 1 is full scale. The band an ear and a
    /// speaker have; `whole` is with everything outside it.
    pub peak: f64,
    pub whole: f64,
    /// The same over its loudest tenth of a second, which is about as long as an ear takes to tell how loud a thing is.
    pub loud: f64,
    /// `loud` as an ear weighs it (`a_weight`): a meter reads a 150 Hz thud and a 3.5 kHz shriek of the same size alike,
    /// and an ear does not.
    pub ear: f64,
    /// Seconds from its start until it is within 20 dB of that.
    pub begins: f64,
    /// Seconds of it that are within 30 dB of that.
    pub sounding: f64,
    /// It starts over at its end until the game stops it.
    pub loops: bool,
    /// A number two sounds share when their samples are the same bytes.
    pub mark: u64,
}

/// The poles of A-weighting (IEC 61672), in hertz, and the gain that puts 1,000 Hz at 0 dB.
const A_POLES: [f64; 4] = [20.598_997, 107.652_65, 737.862_23, 12_194.217];
const A_GAIN_DB: f64 = 1.999_7;

/// How much of the power at a pitch counts to an ear: A-weighting, 1 at 1,000 Hz.
pub fn a_weight(hz: f64) -> f64 {
    let [a, b, c, d] = A_POLES.map(|p| p * p);
    let f = hz * hz;
    let r = d * f * f / ((f + a) * ((f + b) * (f + c)).sqrt() * (f + d));
    r * r * 10f64.powf(A_GAIN_DB / 10.0)
}

/// A level below this is silence: 60 dB under full scale, under the noise of any recording Valve ships.
pub const SILENCE: f64 = 1e-3;

/// How many samples one level is taken over.
const STEP: usize = 576;

/// The sound's `CTRL` block and the bytes of samples behind the blocks.
fn parts(data: &[u8]) -> Result<(Value, &[u8]), String> {
    let r = crate::parse(data).map_err(|e| format!("it does not read as a compiled file: {e}"))?;
    let ctrl = crate::kv3_block(data, b"CTRL").ok_or("it has no CTRL block")?.map_err(|e| format!("its CTRL block does not decode: {e}"))?;
    let tail = data.get(r.file_size as usize..).unwrap_or(&[]);
    let said = ctrl.at("m_vSound.m_nStreamingSize").and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as usize;
    Ok((ctrl, &tail[..said.min(tail.len())]))
}

/// The bytes a compiled sound plays, as they lie behind its blocks: none for a file that does not read as one.
pub fn samples(data: &[u8]) -> &[u8] {
    parts(data).map(|p| p.1).unwrap_or(&[])
}

/// Measure what a compiled sound plays. An error says why it can't be told.
pub fn heard(data: &[u8]) -> Result<Heard, String> {
    let (ctrl, stream) = parts(data)?;
    measure(ctrl.get("m_vSound").ok_or("its CTRL block holds no sound")?, stream)
}

fn number_at(sound: &Value, k: &str) -> Option<f64> {
    sound.get(k).and_then(Value::as_f64)
}

fn measure(sound: &Value, stream: &[u8]) -> Result<Heard, String> {
    let number = |k: &str| number_at(sound, k).unwrap_or(0.0);
    let format = sound.get("m_nFormat").and_then(Value::as_str).unwrap_or("none");
    if stream.is_empty() {
        return Ok(Heard { seconds: 0.0, peak: 0.0, whole: 0.0, loud: 0.0, ear: 0.0, begins: 0.0, sounding: 0.0, loops: false, mark: 0 });
    }
    // how long it is, and how loud each stretch of it is
    let (rate, seconds, levels) = match format {
        "MP3" => {
            let l = mp3::levels(stream).ok_or("its samples are no MP3 stream")?;
            let levels = l.power.iter().zip(&l.ear).map(|(p, ear)| (p.0, p.1, *ear)).collect();
            (f64::from(l.rate), (l.power.len() * STEP) as f64 / f64::from(l.rate), levels)
        }
        "PCM16" => {
            let rate = number("m_nRate");
            let rate = if (1000.0..=400_000.0).contains(&rate) { rate } else { 44_100.0 };
            let channels = (number("m_nChannels") as usize).clamp(1, 8);
            (rate, (stream.len() / (2 * channels)) as f64 / rate, pcm(stream, channels, rate))
        }
        other => return Err(format!("its samples are in a format that is not read here ({other})")),
    };
    let step = STEP as f64 / rate;
    let most = |f: fn(&(f32, f32, f32)) -> f32| f64::from(levels.iter().map(f).fold(0.0, f32::max));
    let (peak, whole) = (most(|p| p.0), most(|p| p.1));
    let floor = |db: f64| (peak * 10f64.powf(-db / 10.0)).max(SILENCE * SILENCE) as f32;
    let begins = levels.iter().position(|p| p.0 >= floor(20.0)).unwrap_or(0) as f64 * step;
    let sounding = levels.iter().filter(|p| p.0 >= floor(30.0)).count() as f64 * step;
    let window = ((0.1 / step).round() as usize).max(1);
    let loudest = |f: fn(&(f32, f32, f32)) -> f32| {
        let sum = |w: &[(f32, f32, f32)]| w.iter().map(|p| f64::from(f(p))).sum::<f64>();
        match levels.len() {
            0 => 0.0,
            // a sound shorter than that is as loud as it would be with silence behind it
            n if n < window => sum(&levels) / window as f64,
            _ => levels.windows(window).map(sum).fold(0.0, f64::max) / window as f64,
        }
    };
    let (loud, ear) = (loudest(|p| p.0), loudest(|p| p.2));
    let mark = stream.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    let loops = number_at(sound, "m_nLoopStart").is_some_and(|x| x >= 0.0);
    Ok(Heard { seconds, peak: peak.sqrt(), whole: whole.sqrt(), loud: loud.sqrt(), ear: ear.sqrt(), begins, sounding, loops, mark })
}

/// The power of 16-bit samples, over each stretch of `STEP`: without what is under the hearing (a constant above all),
/// with it, and as an ear weighs it.
fn pcm(stream: &[u8], channels: usize, rate: f64) -> Vec<(f32, f32, f32)> {
    let keep = 1.0 / (1.0 + std::f64::consts::TAU * 80.0 / rate);
    let mut state = vec![(0.0f64, 0.0f64); channels];
    // A-weighting as six first-order filters: (b0, b1, a1) of each, four that take the lows off and two the highs
    let c = 2.0 * rate;
    let pole = |hz: f64| if hz < 0.45 * rate { c * (std::f64::consts::PI * hz / rate).tan() } else { std::f64::consts::TAU * hz };
    let high = |hz: f64| (c / (c + pole(hz)), -c / (c + pole(hz)), (c - pole(hz)) / (c + pole(hz)));
    let low = |hz: f64| (pole(hz) / (c + pole(hz)), pole(hz) / (c + pole(hz)), (c - pole(hz)) / (c + pole(hz)));
    let filters = [high(A_POLES[0]), high(A_POLES[0]), high(A_POLES[1]), high(A_POLES[2]), low(A_POLES[3]), low(A_POLES[3])];
    let gain = 10f64.powf(A_GAIN_DB / 20.0);
    let mut held = vec![[(0.0f64, 0.0f64); 6]; channels];
    stream
        .chunks(2 * channels * STEP)
        .map(|block| {
            let (mut heard, mut whole, mut ear, mut n) = (0.0f64, 0.0f64, 0.0f64, 0usize);
            for (i, b) in block.as_chunks::<2>().0.iter().enumerate() {
                let x = f64::from(i16::from_le_bytes(*b)) / 32768.0;
                let (was, out) = &mut state[i % channels];
                *out = keep * (*out + x - *was);
                *was = x;
                heard += *out * *out;
                whole += x * x;
                let weighed = filters.iter().zip(&mut held[i % channels]).fold(x, |x, (&(b0, b1, a1), (was, out))| {
                    *out = b0 * x + b1 * *was + a1 * *out;
                    *was = x;
                    *out
                });
                ear += (gain * weighed) * (gain * weighed);
                n += 1;
            }
            let mean = |sum: f64| (sum / n.max(1) as f64) as f32;
            (mean(heard), mean(whole), mean(ear))
        })
        .collect()
}

/// Where a sound's samples are not the sound its `CTRL` block tells of: no samples at all, another length, or far
/// quieter than its envelope. Every number has a slack that all of the game's own sounds are well inside of
/// (`magician corpus`).
pub fn disagrees(data: &[u8]) -> Option<String> {
    let (ctrl, stream) = parts(data).ok()?;
    let sound = ctrl.get("m_vSound")?;
    let says = sound.get("m_flDuration").and_then(Value::as_f64).unwrap_or(0.0);
    if stream.is_empty() {
        return (says > 0.0).then(|| format!("it says it is {says:.2} s long and no samples follow it: the game has nothing to play"));
    }
    let h = measure(sound, stream).ok()?;
    if (h.seconds - says).abs() > 0.2 + says * 0.05 {
        return Some(format!("it says it is {says:.2} s long and its samples are {:.2} s", h.seconds));
    }
    let peak = ctrl.at("m_pEnvelopeAnalyzer.m_curve.m_spline").map(kv3::Value::as_array).unwrap_or(&[]).iter().filter_map(|p| p.get("y").and_then(Value::as_f64)).fold(0.0, f64::max);
    let db = |x: f64| 20.0 * x.max(1e-9).log10();
    // an envelope this low is silence in both
    (peak > 0.01 && h.whole < peak * QUIETER).then(|| if h.whole < SILENCE { format!("its envelope peaks at {:.0} dB and its samples are silent", db(peak)) } else { format!("its envelope peaks at {:.0} dB and its samples at {:.0} dB", db(peak), db(h.whole)) })
}

/// How far under the envelope's peak the samples may be: 12 dB, where Valve's are within 6.
const QUIETER: f64 = 0.25;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ear_weighs_a_tone_by_its_pitch() {
        // IEC 61672's own table
        for (hz, db) in [(100.0, -19.1), (1000.0, 0.0), (4000.0, 1.0), (10_000.0, -2.5)] {
            assert!((10.0 * a_weight(hz).log10() - db).abs() < 0.15, "{hz}: {}", 10.0 * a_weight(hz).log10());
        }
        // and the filter that does the same to samples agrees with it
        for (rate, hz, near) in [(22_050.0, 100.0, 0.3), (44_100.0, 1000.0, 0.3), (44_100.0, 4000.0, 0.5), (48_000.0, 10_000.0, 1.5)] {
            let stream: Vec<u8> = (0..rate as usize).flat_map(|i| ((16_000.0 * (i as f64 / rate * hz * std::f64::consts::TAU).sin()) as i16).to_le_bytes()).collect();
            let settled = &pcm(&stream, 1, rate)[8..24];
            let of = |f: fn(&(f32, f32, f32)) -> f32| settled.iter().map(|p| f64::from(f(p))).sum::<f64>();
            let db = 10.0 * (of(|p| p.2) / of(|p| p.1)).log10();
            assert!((db - 10.0 * a_weight(hz).log10()).abs() < near, "{hz} Hz at {rate}: {db}");
        }
    }
}
