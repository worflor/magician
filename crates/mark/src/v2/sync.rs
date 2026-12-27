//! Pillar 2: Sub-Second Modular-Fold Root-Whitened (`beta = 0.5`) GCC Sync & 8-Way `D4`
//! Registration for Arbitrary Crops, UV Wraps, and Non-Square Textures.
//!
//! Computes Oklab + separable high-pass **once** on `d4 = 0`, Huber-clips at `3.5 * median(|hp|)`,
//! applies `D4` only to the scalar plane (zero full-res RGBA clones), folds modularly into a
//! power-of-two `T × T` tile (`128×128`, `64×64`, or `32×32`) with bin-count normalization,
//! and correlates all `32 × 8` `(salt, D4)` hypotheses via zero-alloc `fft_2d_pow2_inplace`.

use crate::v2::carrier::{raised_cosine_lut, separable_highpass, CarrierMode, TileParams, TILE_CELLS};
use crate::v2::crypto::KEY_LEN;
use crate::v2::fft::{fft_2d, fft_2d_pow2_inplace, C64};
use crate::v2::oklab::{validate_dimensions, OklabImage};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeoTransform {
    /// Dihedral orientation index `0..8` (`rot90 = d4 % 4`, `flip_x = d4 >= 4`).
    pub d4: u8,
    /// Recovered modular crop/wrap phase `(sx, sy)` in `0..T` pixels (`tile[sy, sx]` aligns to `(0,0)`).
    pub sx: usize,
    pub sy: usize,
    /// Sync peak Z-score.
    pub sync_z: f64,
}

/// Apply one of the 8 dihedral `D4` transforms (`rot90` in `0..4`, optional horizontal flip)
/// to an RGBA8 image.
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

/// Cyclically shift an RGBA8 image by `(dx, dy)` pixels (helper for UV-wrap testing).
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

/// Build the wrapped `T × T` sample-split sync pilot tile (`(tx + ty) % 2 == 1`).
pub fn build_sync_pilot_tile(k_tex: &[u8; KEY_LEN], mode: CarrierMode) -> Vec<f64> {
    let tile = TileParams::new(k_tex);
    let p = mode.period();
    let stride = mode.stride();
    let t_px = mode.tile_px();
    let lut = raised_cosine_lut(p);
    let mut field = vec![0.0f64; t_px * t_px];

    for ty in 0..TILE_CELLS {
        let y0 = ty * stride;
        for tx in 0..TILE_CELLS {
            if (tx + ty) % 2 == 0 {
                continue;
            }
            let x0 = tx * stride;
            let s = tile.sign_sync[ty][tx];
            for dy in 0..p {
                let yy = (y0 + dy) % t_px;
                let wy = lut[dy] * s;
                let row = yy * t_px;
                for dx in 0..p {
                    let xx = (x0 + dx) % t_px;
                    field[row + xx] += wy * lut[dx];
                }
            }
        }
    }
    field
}

/// Apply `d4` directly to a scalar plane `(w × h)` and modular-fold into `t_px × t_px` with
/// per-bin hit-count normalization (zero RGBA copies, zero edge-step artifacts on odd crops).
fn fold_d4_scalar(w: usize, h: usize, hp: &[f64], d4: u8, t_px: usize) -> Vec<C64> {
    let flip = d4 >= 4;
    let rot = d4 % 4;
    let n_tile = t_px * t_px;
    let mut f_val = vec![0.0f64; n_tile];
    let mut f_cnt = vec![0u32; n_tile];

    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let v = hp[row + x];
            let sx = if flip { w - 1 - x } else { x };
            let sy = y;
            let (dx, dy) = match rot {
                0 => (sx, sy),
                1 => (h - 1 - sy, sx),
                2 => (w - 1 - sx, h - 1 - sy),
                _ => (sy, w - 1 - sx),
            };
            let tidx = (dy % t_px) * t_px + (dx % t_px);
            f_val[tidx] += v;
            f_cnt[tidx] += 1;
        }
    }

    let mut mean = 0.0f64;
    let mut used = 0usize;
    for i in 0..n_tile {
        if f_cnt[i] > 0 {
            f_val[i] /= f_cnt[i] as f64;
            mean += f_val[i];
            used += 1;
        }
    }
    if used > 0 {
        mean /= used as f64;
    }
    let mut out = vec![C64::default(); n_tile];
    for i in 0..n_tile {
        if f_cnt[i] > 0 {
            out[i] = C64::new(f_val[i] - mean, 0.0);
        }
    }
    out
}

/// Precomputed root-whitened (`beta = 0.5`) `D4` tile spectra hoisted outside the `S = 32` salt loop.
///
/// Memory footprint at `P = 16` (`T = 128`): `8 × 128 × 128 × 16 B = 2 MB` (independent of input resolution!).
pub struct ForensicD4Cache {
    pub mode: CarrierMode,
    pub t_px: usize,
    d4_spectra: Vec<Vec<C64>>,
}

impl ForensicD4Cache {
    pub fn build_from_oklab(ok: &OklabImage, rgba: &[u8], mode: CarrierMode) -> Self {
        let w = ok.w;
        let h = ok.h;
        let t_px = mode.tile_px();

        // Single Oklab scalar channel + radius p/2 high-pass + Huber 3.5×MAD clip
        let mut chan = vec![0.0f64; w * h];
        for i in 0..(w * h) {
            chan[i] = 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i];
        }
        let mut hp = separable_highpass(w, h, &chan, rgba, (mode.period() / 2).max(2));
        let mut abs_hp: Vec<f64> = hp
            .iter()
            .zip(rgba.chunks_exact(4))
            .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
            .collect();
        if !abs_hp.is_empty() {
            let mid = abs_hp.len() / 2;
            let (_, med, _) = abs_hp.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            let clip = (*med * 3.5).max(1e-4);
            for v in &mut hp {
                *v = v.clamp(-clip, clip);
            }
        }

        let is_pow2 = t_px.is_power_of_two();
        let mut scratch = vec![C64::default(); t_px];
        let mut d4_spectra = Vec::with_capacity(8);

        for d4 in 0..8u8 {
            let mut spec = fold_d4_scalar(w, h, &hp, d4, t_px);
            if is_pow2 {
                fft_2d_pow2_inplace(&mut spec, t_px, t_px, &mut scratch, false);
            } else {
                spec = fft_2d(&spec, t_px, t_px, false);
            }
            // Root-whitening (beta = 0.5): flattens 1/f texture PSD without amplifying out-of-band zeros
            let mut mags: Vec<f64> = spec.iter().map(|c| c.abs()).collect();
            let mid = mags.len() / 2;
            let (_, med_mag, _) = mags.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            let floor = 0.25 * (*med_mag) + 1e-12;
            for c in &mut spec {
                let denom = c.abs().max(floor).sqrt();
                *c = c.scale(1.0 / denom);
            }
            d4_spectra.push(spec);
        }

        Self {
            mode,
            t_px,
            d4_spectra,
        }
    }

    /// Match a single salt's `T × T` sync pilot against all 8 hoisted `D4` spectra.
    /// Zero heap churn via reusable buffers; returns exact 1-px `(d4, sx, sy, sync_z)`.
    pub fn match_salt(&self, k_tex: &[u8; KEY_LEN]) -> GeoTransform {
        let t_px = self.t_px;
        let n = t_px * t_px;
        let is_pow2 = t_px.is_power_of_two();
        let mut scratch = vec![C64::default(); t_px];

        let pilot = build_sync_pilot_tile(k_tex, self.mode);
        let mut f_pil: Vec<C64> = pilot.into_iter().map(|v| C64::new(v, 0.0)).collect();
        if is_pow2 {
            fft_2d_pow2_inplace(&mut f_pil, t_px, t_px, &mut scratch, false);
        } else {
            f_pil = fft_2d(&f_pil, t_px, t_px, false);
        }

        let mut best_tf = GeoTransform {
            d4: 0,
            sx: 0,
            sy: 0,
            sync_z: f64::NEG_INFINITY,
        };
        let mut buf = vec![C64::default(); n];

        for (d4, f_img) in self.d4_spectra.iter().enumerate() {
            for i in 0..n {
                buf[i] = f_img[i].c_mul(f_pil[i].conj());
            }
            if is_pow2 {
                fft_2d_pow2_inplace(&mut buf, t_px, t_px, &mut scratch, true);
            } else {
                buf = fft_2d(&buf, t_px, t_px, true);
            }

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
            let std = var.max(1e-18).sqrt();
            let peak_z = (best_val - mean) / std;

            if peak_z > best_tf.sync_z {
                let py = best_idx / t_px;
                let px = best_idx % t_px;
                let sx = (t_px - (px % t_px)) % t_px;
                let sy = (t_px - (py % t_px)) % t_px;
                best_tf = GeoTransform {
                    d4: d4 as u8,
                    sx,
                    sy,
                    sync_z: peak_z,
                };
            }
        }

        best_tf
    }
}
