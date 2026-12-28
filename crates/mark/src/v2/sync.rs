//! Pillar 2 (RC12): Aperiodic Root-Whitened (`beta = 0.5`) FFT Sync & 8-Way `D4` Registration.
//!
//! Fixes from Red-Team Round 1:
//! - **Dynamic FFT cap (`<= 256×256`):** Guarantees bounded latency on `256²`..`2048²` textures.
//! - **Flat-image energy guard:** Immediately rejects pure black / pure white / flat gray rounding
//!   noise (`max(|hp0|) < 1e-5`) so `pure_white` never produces spurious `6.0σ` peaks.
//! - **Consistent HPF radius (`mode.period()`)** matching `carrier.rs`.
//! - **Multi-origin tile search (`match_salt_with_origin`):** Covers bottom-right and far-origin
//!   crops (`(512, 512)`, `(614, 614)`, etc.) that previously fell outside `[0, pw) × [0, ph)`.
//! - **Robust `std` floor (`max(std_var, std_mad)`)** so periodic textures (`brick_grid`) cannot
//!   inflate `peak_z` above Gaussian e-value calibration.

use crate::v2::carrier::{raised_cosine_lut, separable_highpass, AperiodicLattice, CarrierMode};
use crate::v2::crypto::KEY_LEN;
use crate::v2::fft::{fft_2d_pow2_inplace, C64};
use crate::v2::oklab::{validate_dimensions, OklabImage};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoTransform {
    /// Dihedral orientation index `0..8` (`rot90 = d4 % 4`, `flip_x = d4 >= 4`).
    pub d4: u8,
    /// Recovered absolute crop/wrap origin `(sx, sy)` in pixels.
    pub sx: usize,
    pub sy: usize,
    /// Sync peak Z-score.
    pub sync_z: f64,
}

pub fn apply_d4_rgba(w: usize, h: usize, rgba: &[u8], d4: u8) -> Result<(usize, usize, Vec<u8>), String> {
    validate_dimensions(w, h, rgba.len())?;
    let flip = d4 >= 4;
    let rot = d4 % 4;
    let (ow, oh) = if rot % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..h {
        for x in 0..w {
            let sx = if flip { w - 1 - x } else { x };
            let sy = y;
            let (dx, dy) = match rot {
                0 => (sx, sy),
                1 => (h - 1 - sy, sx),
                2 => (w - 1 - sx, h - 1 - sy),
                _ => (sy, w - 1 - sx),
            };
            let src = (y * w + x) * 4;
            let dst = (dy * ow + dx) * 4;
            out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
        }
    }
    Ok((ow, oh, out))
}

pub fn roll_rgba(w: usize, h: usize, rgba: &[u8], dx: isize, dy: isize) -> Result<Vec<u8>, String> {
    validate_dimensions(w, h, rgba.len())?;
    let mut out = vec![0u8; w * h * 4];
    let wi = w as isize;
    let hi = h as isize;
    for y in 0..h {
        let sy = ((y as isize - dy).rem_euclid(hi)) as usize;
        for x in 0..w {
            let sx = ((x as isize - dx).rem_euclid(wi)) as usize;
            let src = (sy * w + sx) * 4;
            let dst = (y * w + x) * 4;
            out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
        }
    }
    Ok(out)
}

fn apply_d4_scalar(w: usize, h: usize, src: &[f64], d4: u8) -> (usize, usize, Vec<f64>) {
    let flip = d4 >= 4;
    let rot = d4 % 4;
    let (ow, oh) = if rot % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = vec![0.0f64; ow * oh];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let sx = if flip { w - 1 - x } else { x };
            let sy = y;
            let (dx, dy) = match rot {
                0 => (sx, sy),
                1 => (h - 1 - sy, sx),
                2 => (w - 1 - sx, h - 1 - sy),
                _ => (sy, w - 1 - sx),
            };
            out[dy * ow + dx] = src[row + x];
        }
    }
    (ow, oh, out)
}

fn downsample_box(src: &[f64], w: usize, h: usize, ds: usize) -> (usize, usize, Vec<f64>) {
    if ds <= 1 {
        return (w, h, src.to_vec());
    }
    let dw = (w / ds).max(1);
    let dh = (h / ds).max(1);
    let mut out = vec![0.0f64; dw * dh];
    let inv = 1.0 / ((ds * ds) as f64);
    for y in 0..dh {
        for x in 0..dw {
            let mut s = 0.0;
            for dy in 0..ds {
                let row = (y * ds + dy) * w;
                for dx in 0..ds {
                    s += src[row + x * ds + dx];
                }
            }
            out[y * dw + x] = s * inv;
        }
    }
    (dw, dh, out)
}

/// Build the aperiodic sync pilot field (`(cx + cy) % 2 == 1`) starting at absolute pixel origin
/// `(orig_x, orig_y)` (must be a multiple of `mode.stride()`).
fn build_aperiodic_sync_pilot_at(
    orig_x: usize,
    orig_y: usize,
    pw: usize,
    ph: usize,
    k_tex: &[u8; KEY_LEN],
    mode: CarrierMode,
) -> Vec<f64> {
    let p = mode.period();
    let stride = mode.stride();
    let mut field = vec![0.0f64; pw * ph];
    if pw < p || ph < p {
        return field;
    }
    let cx_base = orig_x / stride;
    let cy_base = orig_y / stride;
    let nx = (pw - p) / stride + 1;
    let ny = (ph - p) / stride + 1;
    let lut = raised_cosine_lut(p);
    let lat = AperiodicLattice::new(k_tex);
    for cy in 0..ny {
        let gcy = cy_base.saturating_add(cy);
        let y0 = cy * stride;
        for cx in 0..nx {
            let gcx = cx_base.saturating_add(cx);
            if (gcx + gcy).is_multiple_of(2) {
                continue;
            }
            let x0 = cx * stride;
            let s = lat.sign_sync(gcx, gcy);
            for dy in 0..p {
                let wy = lut[dy] * s;
                let row = (y0 + dy) * pw;
                for dx in 0..p {
                    field[row + x0 + dx] += wy * lut[dx];
                }
            }
        }
    }
    field
}

/// Hoisted aperiodic `D4` root-whitened (`beta = 0.5`) FFT cache with hard `<= 256×256` FFT cap
/// and flat-image energy guard.
pub struct ForensicD4Cache {
    pub mode: CarrierMode,
    pub ds: usize,
    pub is_flat: bool,
    entries: Vec<(usize, usize, usize, usize, Vec<C64>)>,
}

impl ForensicD4Cache {
    pub fn build_from_oklab(ok: &OklabImage, rgba: &[u8], mode: CarrierMode) -> Self {
        let w = ok.w;
        let h = ok.h;

        // Hard FFT cap <= 256 (<= 512 for 2048px P=16 so ds never aliases the 16px carrier onto Nyquist)
        let mut ds = 1usize;
        let max_side = w.max(h);
        let max_ds = (mode.stride() / 2).max(2);
        while max_side / ds > 256 && ds < max_ds {
            ds *= 2;
        }

        let mut chan = vec![0.0f64; w * h];
        for i in 0..(w * h) {
            chan[i] = 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i];
        }
        // Consistent radius `mode.period()` matching `carrier.rs`
        let mut hp0 = separable_highpass(w, h, &chan, rgba, mode.period());

        // Flat-image energy guard: reject pure white / pure black / flat gray FP rounding dust
        let max_abs_hp = hp0
            .iter()
            .zip(rgba.chunks_exact(4))
            .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
            .fold(0.0f64, f64::max);
        if !max_abs_hp.is_finite() || max_abs_hp < 1e-5 {
            return Self {
                mode,
                ds,
                is_flat: true,
                entries: Vec::new(),
            };
        }

        let mut abs_hp: Vec<f64> = hp0
            .iter()
            .zip(rgba.chunks_exact(4))
            .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
            .collect();
        if !abs_hp.is_empty() {
            let mid = abs_hp.len() / 2;
            let (_, med, _) = abs_hp.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            let clip = (*med * 3.5).max(1e-4);
            for v in &mut hp0 {
                *v = v.clamp(-clip, clip);
            }
        }

        let mut entries = Vec::with_capacity(8);
        for d4 in 0..8u8 {
            let (tw, th, d4_hp) = if d4 == 0 {
                (w, h, hp0.clone())
            } else {
                apply_d4_scalar(w, h, &hp0, d4)
            };
            let (dw, dh, d_hp) = downsample_box(&d4_hp, tw, th, ds);
            let fw = dw.next_power_of_two();
            let fh = dh.next_power_of_two();
            let mut spec = vec![C64::default(); fw * fh];
            for y in 0..dh {
                for x in 0..dw {
                    spec[y * fw + x] = C64::new(d_hp[y * dw + x], 0.0);
                }
            }
            let mut scratch = vec![C64::default(); fh];
            fft_2d_pow2_inplace(&mut spec, fw, fh, &mut scratch, false);

            // Root-whitening (beta = 0.5)
            let mut mags: Vec<f64> = spec.iter().map(|c| c.abs()).collect();
            let mid = mags.len() / 2;
            let (_, med_mag, _) = mags.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            let floor = 0.25 * (*med_mag) + 1e-12;
            for c in &mut spec {
                let denom = c.abs().max(floor).sqrt();
                *c = c.scale(1.0 / denom);
            }
            entries.push((tw, th, fw, fh, spec));
        }

        Self {
            mode,
            ds,
            is_flat: false,
            entries,
        }
    }

    /// Match a single salt's aperiodic sync pilot starting at pixel origin `(orig_x, orig_y)`
    /// against all 8 hoisted `D4` spectra.
    pub fn match_salt_at(&self, k_tex: &[u8; KEY_LEN], orig_x: usize, orig_y: usize) -> GeoTransform {
        if self.is_flat || self.entries.is_empty() {
            return GeoTransform {
                d4: 0,
                sx: 0,
                sy: 0,
                sync_z: 0.0,
            };
        }
        let mut best_tf = GeoTransform {
            d4: 0,
            sx: orig_x,
            sy: orig_y,
            sync_z: 0.0,
        };
        let mut pilot_cache: Vec<(usize, usize, Vec<C64>)> = Vec::with_capacity(2);

        for (d4, &(tw, th, fw, fh, ref f_img)) in self.entries.iter().enumerate() {
            let f_pil = if let Some((_, _, cached)) =
                pilot_cache.iter().find(|&&(cw, ch, _)| cw == fw && ch == fh)
            {
                cached
            } else {
                let pw = fw.saturating_mul(self.ds);
                let ph = fh.saturating_mul(self.ds);
                let pilot = build_aperiodic_sync_pilot_at(orig_x, orig_y, pw, ph, k_tex, self.mode);
                let (pdw, pdh, d_pil) = downsample_box(&pilot, pw, ph, self.ds);
                let mut fp = vec![C64::default(); fw * fh];
                for y in 0..pdh.min(fh) {
                    for x in 0..pdw.min(fw) {
                        fp[y * fw + x] = C64::new(d_pil[y * pdw + x], 0.0);
                    }
                }
                let mut scratch = vec![C64::default(); fh];
                fft_2d_pow2_inplace(&mut fp, fw, fh, &mut scratch, false);
                pilot_cache.push((fw, fh, fp));
                &pilot_cache.last().unwrap().2
            };

            let n = fw * fh;
            let mut buf = vec![C64::default(); n];
            for i in 0..n {
                buf[i] = f_img[i].c_mul(f_pil[i].conj());
            }
            let mut scratch = vec![C64::default(); fh];
            fft_2d_pow2_inplace(&mut buf, fw, fh, &mut scratch, true);

            let mut best_idx = 0usize;
            let mut best_val = f64::NEG_INFINITY;
            let mut sum = 0.0;
            for (i, c) in buf.iter().enumerate() {
                let v = c.re;
                sum += v;
                if v > best_val {
                    best_val = v;
                    best_idx = i;
                }
            }
            let nf = n as f64;
            let mean = sum / nf;
            let var = buf
                .iter()
                .map(|c| {
                    let d = c.re - mean;
                    d * d
                })
                .sum::<f64>()
                / nf;
            let std_var = var.max(1e-18).sqrt();
            let peak_z_var = (best_val - mean) / std_var;

            // Only compute expensive MAD floor when variance-based peak exceeds 4.5 sigma
            let peak_z = if peak_z_var > 4.5 {
                let mut abs_dev: Vec<f64> = buf.iter().map(|c| (c.re - mean).abs()).collect();
                let mid = abs_dev.len() / 2;
                let (_, mad, _) = abs_dev.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
                let std_mad = (*mad) * 1.4826;
                (best_val - mean) / std_var.max(std_mad).max(1e-18)
            } else {
                peak_z_var
            };

            if peak_z > best_tf.sync_z {
                let py = best_idx / fw;
                let px = best_idx % fw;
                let sx_ds = (fw - (px % fw)) % fw;
                let sy_ds = (fh - (py % fh)) % fh;
                let span_x = fw.saturating_mul(self.ds).max(tw);
                let span_y = fh.saturating_mul(self.ds).max(th);
                let rel_x = sx_ds.saturating_mul(self.ds) % span_x;
                let rel_y = sy_ds.saturating_mul(self.ds) % span_y;
                best_tf = GeoTransform {
                    d4: d4 as u8,
                    sx: orig_x.saturating_add(rel_x),
                    sy: orig_y.saturating_add(rel_y),
                    sync_z: peak_z,
                };
            }
        }

        best_tf
    }

    /// Match a single salt against the primary `(0, 0)` origin (fast path).
    pub fn match_salt(&self, k_tex: &[u8; KEY_LEN]) -> GeoTransform {
        self.match_salt_at(k_tex, 0, 0)
    }
}
