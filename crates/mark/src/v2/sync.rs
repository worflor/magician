//! Pillar 2: Sample-Split FFT Synchronization, Blind Translation/UV-Wrap, 8-Way D4 Symmetry,
//! and Bounded Tier-2 Forensic Coarse-to-Fine Registration.
//!
//! **Hoisted D4 Spectrum Cache:** Precomputes the 8 dihedral `D4` orientations, Oklab conversion,
//! integral-image high-pass whitening, and forward 2D FFT **once** per image (downsampled to
//! `<= 256` max dimension for coarse D4/shift screening), eliminating redundant `32 × 8 = 256`
//! full-res FFTs across the salt palette.

use crate::v2::carrier::{raised_cosine_lut, CarrierMode};
use crate::v2::crypto::{derive_sync_key, KeyedRng, KEY_LEN};
use crate::v2::fft::{fft_2d, register_subpixel_mmdft, C64};
use crate::v2::oklab::OklabImage;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoTransform {
    /// Dihedral orientation index `0..8` (`rot90 = d4 % 4`, `flip_x = d4 >= 4`).
    pub d4: u8,
    /// Cyclic / crop translation `(dx, dy)` in pixels.
    pub dx: f64,
    pub dy: f64,
    /// Sync peak Z-score.
    pub sync_z: f64,
}

/// Apply one of the 8 dihedral `D4` transforms (`rot90` in `0..4`, optional horizontal flip)
/// to an RGBA8 image.
pub fn apply_d4_rgba(w: usize, h: usize, rgba: &[u8], d4: u8) -> (usize, usize, Vec<u8>) {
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
    (ow, oh, out)
}

/// Cyclically shift an RGBA8 image by `(dx, dy)` pixels (used to invert UV wrap or crop offset).
pub fn roll_rgba(w: usize, h: usize, rgba: &[u8], dx: isize, dy: isize) -> Vec<u8> {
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
    out
}

/// Build the reference sample-split sync pilot field (`odd` cells `(cx + cy) % 2 == 1`)
/// for FFT phase-correlation registration.
pub fn build_sync_pilot_field(w: usize, h: usize, k_tex: &[u8; KEY_LEN], mode: CarrierMode) -> Vec<f64> {
    let p = mode.period();
    let stride = mode.stride();
    let mut field = vec![0.0f64; w * h];
    if w < p || h < p {
        return field;
    }
    let nx = (w - p) / stride + 1;
    let ny = (h - p) / stride + 1;
    let lut = raised_cosine_lut(p);
    let k_sync = derive_sync_key(k_tex);
    let mut rng_sync = KeyedRng::new(&k_sync, b"cell-sync-pilot\0");

    for cy in 0..ny {
        let y0 = cy * stride;
        for cx in 0..nx {
            let x0 = cx * stride;
            let sign_sync = rng_sync.next_sign();
            if (cx + cy) % 2 == 0 {
                continue;
            }
            for dy in 0..p {
                let wy = lut[dy] * sign_sync;
                let row = (y0 + dy) * w;
                for dx in 0..p {
                    field[row + x0 + dx] += wy * lut[dx];
                }
            }
        }
    }
    field
}

/// High-pass whiten Oklab `L` using an O(1) integral-image smooth mean subtraction (radius = `p`)
/// matching `carrier.rs` (far cleaner than a 3×3 box for `P=8/16` raised-cosine pilots).
fn highpass_oklab_l(w: usize, h: usize, ok: &OklabImage, p: usize) -> Vec<f64> {
    let iw = w + 1;
    let mut sat = vec![0.0f64; (h + 1) * iw];
    for y in 0..h {
        let mut row_s = 0.0;
        for x in 0..w {
            row_s += ok.l[y * w + x];
            sat[(y + 1) * iw + (x + 1)] = sat[y * iw + (x + 1)] + row_s;
        }
    }
    let mut hp = vec![0.0f64; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(p);
        let y1 = (y + p + 1).min(h);
        for x in 0..w {
            let x0 = x.saturating_sub(p);
            let x1 = (x + p + 1).min(w);
            let area = ((y1 - y0) * (x1 - x0)) as f64;
            let sum = sat[y1 * iw + x1] - sat[y0 * iw + x1] - sat[y1 * iw + x0] + sat[y0 * iw + x0];
            hp[y * w + x] = ok.l[y * w + x] - (sum / area.max(1.0));
        }
    }
    hp
}

/// Downsample a 2D `f64` plane by integer factor `ds` (`1, 2, 4, ...`) via box averaging.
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

/// Precomputed D4 orientation spectra hoisted outside the `S = 32` salt loop.
///
/// Computes Oklab + high-pass + downsampled 2D FFT **once** per orientation (8 total instead of 256).
pub struct ForensicD4Cache {
    pub ds: usize,
    pub mode: CarrierMode,
    /// Per `d4 in 0..8`: `(orig_w, orig_h, orig_rgba, ds_w, ds_h, ds_fft)`
    entries: Vec<(usize, usize, Vec<u8>, usize, usize, Vec<C64>)>,
}

impl ForensicD4Cache {
    pub fn build(w: usize, h: usize, rgba: &[u8], mode: CarrierMode) -> Result<Self, String> {
        // Choose integer downsample factor so max FFT side <= 256 (keeps 1024^2 forensic fast!)
        let max_side = w.max(h);
        let ds = if max_side > 512 {
            4
        } else if max_side > 256 {
            2
        } else {
            1
        };
        let mut entries = Vec::with_capacity(8);
        for d4 in 0..8u8 {
            let (tw, th, t_rgba) = if d4 == 0 {
                (w, h, rgba.to_vec())
            } else {
                apply_d4_rgba(w, h, rgba, d4)
            };
            let ok = OklabImage::from_rgba8(tw, th, &t_rgba)?;
            let hp = highpass_oklab_l(tw, th, &ok, mode.period());
            let (dw, dh, d_hp) = downsample_box(&hp, tw, th, ds);
            let f_img = fft_2d(
                &d_hp.iter().map(|&v| C64::new(v, 0.0)).collect::<Vec<_>>(),
                dw,
                dh,
                false,
            );
            entries.push((tw, th, t_rgba, dw, dh, f_img));
        }
        Ok(Self { ds, mode, entries })
    }

    /// Match a single salt's sync pilot against all 8 hoisted D4 image spectra, returning
    /// the best `(GeoTransform, aligned_w, aligned_h, aligned_rgba)`.
    pub fn match_salt(&self, k_tex: &[u8; KEY_LEN]) -> (GeoTransform, usize, usize, Vec<u8>) {
        let mut best_tf = GeoTransform {
            d4: 0,
            dx: 0.0,
            dy: 0.0,
            sync_z: f64::NEG_INFINITY,
        };
        let mut best_d4 = 0usize;

        // Build pilot spectrum only once per unique (tw, th) pair (at most 2 for non-square!)
        let mut pilot_cache: Vec<(usize, usize, Vec<C64>)> = Vec::with_capacity(2);

        for (d4, &(tw, th, _, dw, dh, ref f_img)) in self.entries.iter().enumerate() {
            let f_pil = if let Some((_, _, cached)) =
                pilot_cache.iter().find(|&&(cw, ch, _)| cw == tw && ch == th)
            {
                cached
            } else {
                let pilot = build_sync_pilot_field(tw, th, k_tex, self.mode);
                let (pdw, pdh, d_pil) = downsample_box(&pilot, tw, th, self.ds);
                debug_assert_eq!((pdw, pdh), (dw, dh));
                let fp = fft_2d(
                    &d_pil.iter().map(|&v| C64::new(v, 0.0)).collect::<Vec<_>>(),
                    dw,
                    dh,
                    false,
                );
                pilot_cache.push((tw, th, fp));
                &pilot_cache.last().unwrap().2
            };

            let mut cps = vec![C64::default(); dw * dh];
            for i in 0..(dw * dh) {
                cps[i] = f_img[i].c_mul(f_pil[i].conj());
            }
            let cc = fft_2d(&cps, dw, dh, true);

            let mut best_idx = 0usize;
            let mut best_val = f64::NEG_INFINITY;
            let mut sum = 0.0;
            let mut sum_sq = 0.0;
            for (i, c) in cc.iter().enumerate() {
                let v = c.re;
                sum += v;
                sum_sq += v * v;
                if v > best_val {
                    best_val = v;
                    best_idx = i;
                }
            }
            let n = (dw * dh) as f64;
            let mean = sum / n;
            let std = ((sum_sq / n) - mean * mean).max(1e-18).sqrt();
            let peak_z = (best_val - mean) / std;

            if peak_z > best_tf.sync_z {
                let mut dy = (best_idx / dw) as f64;
                let mut dx = (best_idx % dw) as f64;
                if dy > (dh as f64) / 2.0 {
                    dy -= dh as f64;
                }
                if dx > (dw as f64) / 2.0 {
                    dx -= dw as f64;
                }
                best_tf = GeoTransform {
                    d4: d4 as u8,
                    dx: dx * (self.ds as f64),
                    dy: dy * (self.ds as f64),
                    sync_z: peak_z,
                };
                best_d4 = d4;
            }
        }

        let (tw, th, ref t_rgba, _, _, _) = self.entries[best_d4];
        let unrolled = roll_rgba(
            tw,
            th,
            t_rgba,
            -(best_tf.dx.round() as isize),
            -(best_tf.dy.round() as isize),
        );
        (best_tf, tw, th, unrolled)
    }
}

/// Estimate cyclic/translation shift `(dx, dy, sync_z)` via sample-split FFT cross-correlation
/// with optional MM-DFT subpixel refinement (`kappa = 1` for integer shift, `kappa = 64` for forensic).
pub fn estimate_shift_fft(
    w: usize,
    h: usize,
    rgba: &[u8],
    k_tex: &[u8; KEY_LEN],
    mode: CarrierMode,
    kappa: usize,
) -> Result<(f64, f64, f64), String> {
    let ok = OklabImage::from_rgba8(w, h, rgba)?;
    let hp = highpass_oklab_l(w, h, &ok, mode.period());
    let pilot = build_sync_pilot_field(w, h, k_tex, mode);
    Ok(register_subpixel_mmdft(&pilot, &hp, w, h, kappa))
}
