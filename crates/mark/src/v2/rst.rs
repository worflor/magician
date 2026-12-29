//! Pillar 2b (RC15.3): Keyed Log-Polar Fourier-Mellin RST (Rotation + Scale + Translation +
//! Reflection Handedness) & 2D Anisotropic Scale Sync Pilot.
//!
//! Pure-Rust, zero-third-party-dependency, `#![forbid(unsafe_code)]`.
//! - Embeds `K = 16` keyed tones in `[0.12, 0.30]` cyc/px (avoiding DC-cross axes) using `13%` of
//!   the watermark's MSE power budget inside `42.2 dB` Stealth.
//! - Recovers continuous rotation (`[-90°, +90°)` + `D4` `180°` resolution), horizontal reflection
//!   and continuous rotation (`flip_x + rot α`), and permanent non-round-trip scaling (`0.64×..1.55×`)
//!   via tiled `256×256` Hann FFT → `7×7` 2D CFAR log-magnitude whitening → per-radius-ring
//!   normalized `64×128` Log-Polar FFT cross-correlation (both handednesses) + parabolic sub-bin
//!   refinement → bilinear affine unwarp with automatic transparent-border trimming.
//! - Also recovers 2D anisotropic scaling `(scale_x, scale_y) ∈ [0.82, 1.18]²` directly from the
//!   hoisted `256×256` CFAR-whitened spectrum in `< 1.5 ms` across all 32 salts.
//! - **Security:** `z_rst` and `z_aniso` are strictly pose-proposal triggers; final attribution
//!   remains gated by post-unwarp spatial `sync_z`, `pilot_z`, `z_par`, and the 24-bit role-bound
//!   BLAKE3 MAC.

use std::f64::consts::PI;

use crate::image::Image;
use crate::v2::carrier::separable_highpass;
use crate::v2::crypto::{blake3_keyed, KeyedRng, KEY_LEN};
use crate::v2::fft::{fft_2d_pow2_inplace, C64};
use crate::v2::oklab::OklabImage;

pub const RST_FFT_SIZE: usize = 256;
pub const RST_LP_H: usize = 64;
pub const RST_LP_W: usize = 128;
pub const RST_F_MIN: f64 = 0.12;
pub const RST_F_MAX: f64 = 0.30;
pub const RST_R_MIN: f64 = 0.06;
pub const RST_R_MAX: f64 = 0.45;
pub const RST_NUM_TONES: usize = 16;
pub const RST_POWER_FRACTION: f64 = 0.13;
pub const RST_MAX_DY: isize = 14;

#[inline]
pub fn dlnr() -> f64 {
    (RST_R_MAX / RST_R_MIN).ln() / (RST_LP_H as f64)
}

#[derive(Debug, Clone, Copy)]
pub struct RstTone {
    pub freq: f64,
    pub theta: f64,
    pub phi: f64,
    pub ux: f64,
    pub vy: f64,
}

#[derive(Debug, Clone)]
pub struct RstPilot {
    pub tones: Vec<RstTone>,
}

impl RstPilot {
    pub fn from_key(k_tex: &[u8; KEY_LEN], num_tones: usize) -> Self {
        let k_rst = blake3_keyed(k_tex, b"rst-pilot-v1\0");
        let mut rng = KeyedRng::new(&k_rst, b"tones\0");
        let step_r = dlnr();
        let ln_f_min = RST_F_MIN.ln();
        let ln_f_max = RST_F_MAX.ln();
        let ln_r_min = RST_R_MIN.ln();
        let axis_guard = 7.0 * PI / 180.0;

        let mut tones: Vec<RstTone> = Vec::with_capacity(num_tones);
        let mut attempts = 0usize;
        while tones.len() < num_tones && attempts < num_tones * 200 {
            attempts += 1;
            let u_r = (rng.next_u64() as f64) / (u64::MAX as f64);
            let u_t = (rng.next_u64() as f64) / (u64::MAX as f64);
            let u_p = (rng.next_u64() as f64) / (u64::MAX as f64);

            let freq = (ln_f_min + u_r * (ln_f_max - ln_f_min)).exp();
            let theta = u_t * PI;

            if theta < axis_guard
                || (PI - theta) < axis_guard
                || (theta - PI * 0.5).abs() < axis_guard
            {
                continue;
            }

            let ry = (freq.ln() - ln_r_min) / step_r;
            let tx = theta * (RST_LP_W as f64) / PI;
            let too_close = tones.iter().any(|t| {
                let try_ = (t.freq.ln() - ln_r_min) / step_r;
                let ttx = t.theta * (RST_LP_W as f64) / PI;
                let dr = ry - try_;
                let mut dt = (tx - ttx).abs();
                if dt > (RST_LP_W as f64) * 0.5 {
                    dt = (RST_LP_W as f64) - dt;
                }
                dr * dr + dt * dt < 9.0
            });
            if too_close {
                continue;
            }

            let phi = u_p * 2.0 * PI;
            tones.push(RstTone {
                freq,
                theta,
                phi,
                ux: freq * theta.cos(),
                vy: freq * theta.sin(),
            });
        }

        Self { tones }
    }

    /// Synthesize unit-RMS spatial pilot field `w × h` (100% resolution- and crop-invariant).
    pub fn synthesize_field(&self, w: usize, h: usize) -> Vec<f64> {
        let mut field = vec![0.0f64; w * h];
        let k = self.tones.len();
        if k == 0 {
            return field;
        }
        let norm = (2.0 / (k as f64)).sqrt();
        let mut cos_x = vec![0.0f64; k * w];
        let mut sin_x = vec![0.0f64; k * w];
        for (ti, t) in self.tones.iter().enumerate() {
            let off = ti * w;
            let w_u = 2.0 * PI * t.ux;
            for x in 0..w {
                let a = w_u * (x as f64) + t.phi;
                cos_x[off + x] = a.cos();
                sin_x[off + x] = a.sin();
            }
        }
        resource::par::rows(&mut field, w, |y, row| {
            let yf = y as f64;
            for (ti, t) in self.tones.iter().enumerate() {
                let a_y = 2.0 * PI * t.vy * yf;
                let cy = a_y.cos() * norm;
                let sy = a_y.sin() * norm;
                let off = ti * w;
                for (o, (c, s)) in row.iter_mut().zip(cos_x[off..off + w].iter().zip(&sin_x[off..off + w])) {
                    *o += c * cy - s * sy;
                }
            }
        });
        field
    }

    /// Build the zero-mean `64 × 128` log-polar reference template `T`.
    pub fn build_log_polar_template(&self, sigma_bins: f64) -> Vec<f64> {
        let mut tpl = vec![0.0f64; RST_LP_H * RST_LP_W];
        let step_r = dlnr();
        let ln_r_min = RST_R_MIN.ln();
        let inv_2s2 = 0.5 / (sigma_bins * sigma_bins);
        let rad = (sigma_bins * 3.0).ceil() as isize;

        for t in &self.tones {
            let ry_f = (t.freq.ln() - ln_r_min) / step_r;
            let tx_f = t.theta * (RST_LP_W as f64) / PI;
            let ry_c = ry_f.round() as isize;
            let tx_c = tx_f.round() as isize;
            for dy in -rad..=rad {
                let ry = ry_c + dy;
                if ry < 0 || ry >= RST_LP_H as isize {
                    continue;
                }
                let dr = (ry as f64) - ry_f;
                for dx in -rad..=rad {
                    let tx_i = tx_c + dx;
                    let dt = (tx_i as f64) - tx_f;
                    let tx = tx_i.rem_euclid(RST_LP_W as isize) as usize;
                    let w = (-(dr * dr + dt * dt) * inv_2s2).exp();
                    tpl[(ry as usize) * RST_LP_W + tx] += w;
                }
            }
        }
        let n = tpl.len() as f64;
        let mean = tpl.iter().sum::<f64>() / n;
        for v in &mut tpl {
            *v -= mean;
        }
        tpl
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RstEstimate {
    /// Recovered rotation angle in degrees (`[-90, +90)` due to FFT magnitude pi-symmetry).
    pub angle_deg: f64,
    /// Recovered scale factor `s` (`0.95` means image was shrunk to 95% of original size).
    pub scale: f64,
    /// True when the image was horizontally reflected (`flip_x`) in addition to continuous rotation.
    pub flip_x: bool,
    /// Peak Z-score in the `64 × 128` Log-Polar FFT cross-correlation map.
    pub z_rst: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnisoEstimate {
    pub scale_x: f64,
    pub scale_y: f64,
    pub z_aniso: f64,
}

/// Hoisted per-image RST Fourier representation (computed once across all 32 salts).
pub struct RstSpectrum {
    /// Centered, locally CFAR-whitened `256 × 256` log-magnitude spectrum.
    pub whitened: Vec<f64>,
    /// `64 × 128` Log-Polar FFT (direct handedness).
    pub lp_fft: Vec<C64>,
    /// `64 × 128` Log-Polar FFT (θ-mirrored handedness for `flip_x + rot α`).
    pub lp_fft_flip: Vec<C64>,
}

/// Compute the hoisted [`RstSpectrum`] (`whitened`, `lp_fft`, and θ-mirrored `lp_fft_flip`).
/// Returns `None` on flat/blank images.
pub fn compute_rst_spectrum(
    ok: &OklabImage,
    rgba: &[u8],
    max_patches: usize,
) -> Option<RstSpectrum> {
    let w = ok.w;
    let h = ok.h;
    let n = RST_FFT_SIZE;
    let mut chan = vec![0.0f64; w * h];
    for i in 0..(w * h) {
        chan[i] = 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i];
    }
    let mut hp = separable_highpass(w, h, &chan, rgba, 16);

    let max_abs_hp = hp
        .iter()
        .zip(rgba.as_chunks::<4>().0)
        .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
        .fold(0.0f64, f64::max);
    if !max_abs_hp.is_finite() || max_abs_hp < 1e-5 {
        return None;
    }

    // Robust median clip suppresses razor-sharp metallic/specular edges that otherwise flood
    // the mid-frequency Fourier annulus with broadband noise.
    let mut abs_hp: Vec<f64> = hp
        .iter()
        .zip(rgba.as_chunks::<4>().0)
        .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
        .collect();
    if !abs_hp.is_empty() {
        let mid = abs_hp.len() / 2;
        let (_, med, _) = abs_hp.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
        let clip = (*med * 3.0).max(1e-4);
        for v in &mut hp {
            *v = v.clamp(-clip, clip);
        }
    }
    crate::v2::sync::apply_local_variance_weighting(w, h, &mut hp, rgba);

    let cw = n.min(w);
    let ch = n.min(h);
    let mut hann_x = vec![0.0f64; cw];
    for i in 0..cw {
        hann_x[i] = 0.5 * (1.0 - (2.0 * PI * (i as f64 + 0.5) / (cw as f64)).cos());
    }
    let mut hann_y = vec![0.0f64; ch];
    for i in 0..ch {
        hann_y[i] = 0.5 * (1.0 - (2.0 * PI * (i as f64 + 0.5) / (ch as f64)).cos());
    }

    let mut origins: Vec<(usize, usize)> = Vec::new();
    if (w <= n && h <= n) || max_patches <= 1 {
        origins.push((0, 0));
    } else {
        let max_side = ((max_patches as f64).sqrt().floor() as usize).clamp(1, 4);
        let side_x = if w >= n * 2 {
            (w / n).clamp(2, max_side)
        } else if w >= n + 32 {
            2
        } else {
            1
        };
        let side_y = if h >= n * 2 {
            (h / n).clamp(2, max_side)
        } else if h >= n + 32 {
            2
        } else {
            1
        };
        for gy in 0..side_y {
            for gx in 0..side_x {
                let ox = if side_x > 1 {
                    gx * w.saturating_sub(cw) / (side_x - 1)
                } else {
                    w.saturating_sub(cw) / 2
                };
                let oy = if side_y > 1 {
                    gy * h.saturating_sub(ch) / (side_y - 1)
                } else {
                    h.saturating_sub(ch) / 2
                };
                let mut valid = 0usize;
                let mut sample_total = 0usize;
                for dy in (0..ch).step_by(8) {
                    let row = (oy + dy) * w + ox;
                    for dx in (0..cw).step_by(8) {
                        sample_total += 1;
                        if rgba[(row + dx) * 4 + 3] >= 16 {
                            valid += 1;
                        }
                    }
                }
                if valid * 10 >= sample_total * 7 {
                    origins.push((ox, oy));
                }
            }
        }
        if origins.is_empty() {
            origins.push((w.saturating_sub(n) / 2, h.saturating_sub(n) / 2));
        }
    }

    let mut power = vec![0.0f64; n * n];
    let mut buf = vec![C64::default(); n * n];
    let mut scratch = vec![C64::default(); n];
    let pw_cnt = origins.len() as f64;

    for &(ox, oy) in &origins {
        let mut sum = 0.0f64;
        let mut cnt = 0.0f64;
        for y in 0..ch {
            let row = (oy + y) * w + ox;
            for x in 0..cw {
                if rgba[(row + x) * 4 + 3] >= 16 {
                    sum += hp[row + x];
                    cnt += 1.0;
                }
            }
        }
        let mean = if cnt > 0.0 { sum / cnt } else { 0.0 };

        for y in 0..n {
            let wy = if y < ch { hann_y[y] } else { 0.0 };
            for x in 0..n {
                let val = if y < ch && x < cw {
                    let idx = (oy + y) * w + (ox + x);
                    if rgba[idx * 4 + 3] >= 16 {
                        (hp[idx] - mean) * wy * hann_x[x]
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                buf[y * n + x] = C64::new(val, 0.0);
            }
        }

        fft_2d_pow2_inplace(&mut buf, n, n, &mut scratch, false);
        for i in 0..(n * n) {
            power[i] += buf[i].norm_sq();
        }
    }

    let half = n / 2;
    let mut log_mag = vec![0.0f64; n * n];
    for y in 0..n {
        let sy = (y + half) % n;
        for x in 0..n {
            let sx = (x + half) % n;
            log_mag[sy * n + sx] = 0.5 * (power[y * n + x] / pw_cnt + 1e-12).ln();
        }
    }

    // 2D local-mean + local-std CFAR whitening (7x7 box, r_w = 3)
    let r_w = 3usize;
    let mut row_s = vec![0.0f64; n * n];
    let mut row_s2 = vec![0.0f64; n * n];
    let mut row_c = vec![0.0f64; n * n];
    for y in 0..n {
        let base = y * n;
        let mut s = 0.0;
        let mut s2 = 0.0;
        let mut c = 0.0;
        for x in 0..(r_w + 1).min(n) {
            let v = log_mag[base + x];
            s += v;
            s2 += v * v;
            c += 1.0;
        }
        for x in 0..n {
            row_s[base + x] = s;
            row_s2[base + x] = s2;
            row_c[base + x] = c;
            if x + r_w + 1 < n {
                let v = log_mag[base + x + r_w + 1];
                s += v;
                s2 += v * v;
                c += 1.0;
            }
            if x >= r_w {
                let v = log_mag[base + x - r_w];
                s -= v;
                s2 -= v * v;
                c -= 1.0;
            }
        }
    }

    let mut whitened = vec![0.0f64; n * n];
    for x in 0..n {
        let mut s = 0.0;
        let mut s2 = 0.0;
        let mut c = 0.0;
        for y in 0..(r_w + 1).min(n) {
            let idx = y * n + x;
            s += row_s[idx];
            s2 += row_s2[idx];
            c += row_c[idx];
        }
        for y in 0..n {
            let idx = y * n + x;
            let local_mean = if c > 0.0 { s / c } else { 0.0 };
            let local_var = if c > 0.0 {
                (s2 / c - local_mean * local_mean).max(1e-4)
            } else {
                1.0
            };
            whitened[idx] = (log_mag[idx] - local_mean) / local_var.sqrt();
            if y + r_w + 1 < n {
                let a = (y + r_w + 1) * n + x;
                s += row_s[a];
                s2 += row_s2[a];
                c += row_c[a];
            }
            if y >= r_w {
                let r = (y - r_w) * n + x;
                s -= row_s[r];
                s2 -= row_s2[r];
                c -= row_c[r];
            }
        }
    }

    let mut abs_vals: Vec<f64> = Vec::with_capacity(n * n);
    let r_lo_px = (RST_R_MIN * (n as f64)).floor() as i32;
    let r_hi_px = (RST_R_MAX * (n as f64)).ceil() as i32;
    for y in 0..n {
        let dy = y as i32 - half as i32;
        for x in 0..n {
            let dx = x as i32 - half as i32;
            let idx = y * n + x;
            if dx.abs() <= 2 || dy.abs() <= 2 {
                whitened[idx] = 0.0;
                continue;
            }
            let r2 = dx * dx + dy * dy;
            if r2 >= r_lo_px * r_lo_px && r2 <= r_hi_px * r_hi_px {
                abs_vals.push(whitened[idx].abs());
            }
        }
    }
    let clip = if !abs_vals.is_empty() {
        let mid = abs_vals.len() / 2;
        let (_, med, _) = abs_vals.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
        (*med * 1.4826 * 2.5).max(1e-4)
    } else {
        1.0
    };
    for v in &mut whitened {
        *v = v.clamp(-clip, clip);
    }

    // Bilinear resample onto 64 × 128 Log-Polar grid (theta in [0, pi))
    let step_r = dlnr();
    let ln_r_min = RST_R_MIN.ln();
    let mut lp = vec![0.0f64; RST_LP_H * RST_LP_W];
    let center = half as f64;
    let max_idx = (n - 2) as f64;

    for ry in 0..RST_LP_H {
        let r_cyc = (ln_r_min + (ry as f64) * step_r).exp();
        let r_px = r_cyc * (n as f64);
        for tx in 0..RST_LP_W {
            let theta = (tx as f64) * PI / (RST_LP_W as f64);
            let fx = (center + r_px * theta.cos()).clamp(0.0, max_idx);
            let fy = (center + r_px * theta.sin()).clamp(0.0, max_idx);
            let x0 = fx.floor() as usize;
            let y0 = fy.floor() as usize;
            let wx = fx - x0 as f64;
            let wy = fy - y0 as f64;
            let v00 = whitened[y0 * n + x0];
            let v10 = whitened[y0 * n + x0 + 1];
            let v01 = whitened[(y0 + 1) * n + x0];
            let v11 = whitened[(y0 + 1) * n + x0 + 1];
            let v0 = v00 + (v10 - v00) * wx;
            let v1 = v01 + (v11 - v01) * wx;
            lp[ry * RST_LP_W + tx] = v0 + (v1 - v0) * wy;
        }
    }

    // Per-radius-ring zero-mean / unit-std normalization
    let wf = RST_LP_W as f64;
    let mut any_valid_row = false;
    for ry in 0..RST_LP_H {
        let row = &mut lp[ry * RST_LP_W..(ry + 1) * RST_LP_W];
        let rmean = row.iter().sum::<f64>() / wf;
        let rvar = row.iter().map(|&v| (v - rmean) * (v - rmean)).sum::<f64>() / wf;
        if rvar > 1e-18 && rvar.is_finite() {
            let inv_rstd = 1.0 / rvar.sqrt();
            for v in row.iter_mut() {
                *v = (*v - rmean) * inv_rstd;
            }
            any_valid_row = true;
        } else {
            for v in row.iter_mut() {
                *v = 0.0;
            }
        }
    }
    if !any_valid_row {
        return None;
    }

    // Direct handedness FFT
    let mut lp_fft: Vec<C64> = lp.iter().map(|&v| C64::new(v, 0.0)).collect();
    let mut lp_scratch = vec![C64::default(); RST_LP_H];
    fft_2d_pow2_inplace(&mut lp_fft, RST_LP_W, RST_LP_H, &mut lp_scratch, false);

    // Mirrored θ handedness (`tx -> (W - tx) % W`) for `flip_x + rot α`
    let mut lp_fft_flip = vec![C64::default(); RST_LP_H * RST_LP_W];
    for ry in 0..RST_LP_H {
        let row = ry * RST_LP_W;
        for tx in 0..RST_LP_W {
            let src_tx = (RST_LP_W - tx) % RST_LP_W;
            lp_fft_flip[row + tx] = C64::new(lp[row + src_tx], 0.0);
        }
    }
    fft_2d_pow2_inplace(&mut lp_fft_flip, RST_LP_W, RST_LP_H, &mut lp_scratch, false);

    Some(RstSpectrum {
        whitened,
        lp_fft,
        lp_fft_flip,
    })
}

/// Compatibility helper returning only the direct-handedness `64 × 128` Log-Polar FFT.
pub fn compute_log_polar_fft(ok: &OklabImage, rgba: &[u8], max_patches: usize) -> Vec<C64> {
    compute_rst_spectrum(ok, rgba, max_patches)
        .map(|s| s.lp_fft)
        .unwrap_or_default()
}

fn match_lp_fft_with_tpl(lp_fft: &[C64], f_tpl: &[C64], flip_x: bool) -> RstEstimate {
    let len = RST_LP_H * RST_LP_W;
    if lp_fft.len() != len || f_tpl.len() != len {
        return RstEstimate {
            angle_deg: 0.0,
            scale: 1.0,
            flip_x,
            z_rst: 0.0,
        };
    }
    let mut scratch = vec![C64::default(); RST_LP_H];
    let mut cc = vec![C64::default(); len];
    for i in 0..len {
        cc[i] = lp_fft[i].c_mul(f_tpl[i].conj());
    }
    fft_2d_pow2_inplace(&mut cc, RST_LP_W, RST_LP_H, &mut scratch, true);

    let mut vals = Vec::with_capacity(((2 * RST_MAX_DY + 1) as usize) * RST_LP_W);
    let mut best_dx = 0isize;
    let mut best_dy = 0isize;
    let mut best_val = f64::NEG_INFINITY;
    let mut sum = 0.0f64;

    for dy in -RST_MAX_DY..=RST_MAX_DY {
        let ry = dy.rem_euclid(RST_LP_H as isize) as usize;
        let row = ry * RST_LP_W;
        for tx in 0..RST_LP_W {
            let v = cc[row + tx].re;
            vals.push(v);
            sum += v;
            if v > best_val {
                best_val = v;
                best_dx = if tx > RST_LP_W / 2 {
                    tx as isize - RST_LP_W as isize
                } else {
                    tx as isize
                };
                best_dy = dy;
            }
        }
    }
    let nf = vals.len() as f64;
    let mean = sum / nf;
    let var = vals.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / nf;
    let std_var = var.max(1e-18).sqrt();
    let mut abs_dev: Vec<f64> = vals.iter().map(|&v| (v - mean).abs()).collect();
    let mid = abs_dev.len() / 2;
    let (_, mad, _) = abs_dev.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    let std_mad = (*mad) * 1.4826;
    let z_rst = (best_val - mean) / std_var.max(std_mad).max(1e-18);

    // 3-point parabolic sub-bin refinement
    let rx = best_dx.rem_euclid(RST_LP_W as isize);
    let ry = best_dy.rem_euclid(RST_LP_H as isize);
    let at = |y: isize, x: isize| -> f64 {
        let yy = y.rem_euclid(RST_LP_H as isize) as usize;
        let xx = x.rem_euclid(RST_LP_W as isize) as usize;
        cc[yy * RST_LP_W + xx].re
    };
    let cx_m = at(ry, rx - 1);
    let cx_0 = at(ry, rx);
    let cx_p = at(ry, rx + 1);
    let denom_x = cx_m - 2.0 * cx_0 + cx_p;
    let sub_x = if denom_x.abs() > 1e-12 {
        (0.5 * (cx_m - cx_p) / denom_x).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let cy_m = at(ry - 1, rx);
    let cy_0 = at(ry, rx);
    let cy_p = at(ry + 1, rx);
    let denom_y = cy_m - 2.0 * cy_0 + cy_p;
    let sub_y = if denom_y.abs() > 1e-12 {
        (0.5 * (cy_m - cy_p) / denom_y).clamp(-0.5, 0.5)
    } else {
        0.0
    };

    let dx_sub = best_dx as f64 + sub_x;
    let dy_sub = best_dy as f64 + sub_y;
    let angle_deg = dx_sub * (180.0 / RST_LP_W as f64);
    let scale = (-dy_sub * dlnr()).exp();

    RstEstimate {
        angle_deg,
        scale,
        flip_x,
        z_rst,
    }
}

/// Cross-correlate a hoisted `64 × 128` direct-handedness log-polar FFT against a keyed `RstPilot`.
pub fn match_rst_pilot(lp_fft: &[C64], pilot: &RstPilot) -> RstEstimate {
    let tpl = pilot.build_log_polar_template(0.65);
    let mut f_tpl: Vec<C64> = tpl.into_iter().map(|v| C64::new(v, 0.0)).collect();
    let mut scratch = vec![C64::default(); RST_LP_H];
    fft_2d_pow2_inplace(&mut f_tpl, RST_LP_W, RST_LP_H, &mut scratch, false);
    match_lp_fft_with_tpl(lp_fft, &f_tpl, false)
}

/// Cross-correlate both direct and θ-mirrored handednesses against a keyed `RstPilot`, returning
/// the stronger lock (recovers `rot α + scale s` AND `flip_x + rot α + scale s`).
pub fn match_rst_pilot_handed(spec: &RstSpectrum, pilot: &RstPilot) -> RstEstimate {
    let tpl = pilot.build_log_polar_template(0.65);
    let mut f_tpl: Vec<C64> = tpl.into_iter().map(|v| C64::new(v, 0.0)).collect();
    let mut scratch = vec![C64::default(); RST_LP_H];
    fft_2d_pow2_inplace(&mut f_tpl, RST_LP_W, RST_LP_H, &mut scratch, false);

    let est_dir = match_lp_fft_with_tpl(&spec.lp_fft, &f_tpl, false);
    let est_flip = match_lp_fft_with_tpl(&spec.lp_fft_flip, &f_tpl, true);
    if est_flip.z_rst > est_dir.z_rst {
        est_flip
    } else {
        est_dir
    }
}

/// Bilinear lookup into the centered `256 × 256` CFAR-whitened spectrum for 2D anisotropic
/// scale scoring (`(ux / sx, vy / sy)`).
#[inline]
fn sample_whitened(whitened: &[f64], fx: f64, fy: f64) -> f64 {
    let n = RST_FFT_SIZE;
    let max_idx = (n - 2) as f64;
    if fx < 0.0 || fy < 0.0 || fx > max_idx || fy > max_idx {
        return 0.0;
    }
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let wx = fx - x0 as f64;
    let wy = fy - y0 as f64;
    let v00 = whitened[y0 * n + x0];
    let v10 = whitened[y0 * n + x0 + 1];
    let v01 = whitened[(y0 + 1) * n + x0];
    let v11 = whitened[(y0 + 1) * n + x0 + 1];
    let v0 = v00 + (v10 - v00) * wx;
    let v1 = v01 + (v11 - v01) * wx;
    v0 + (v1 - v0) * wy
}

#[inline]
fn score_aniso_at(whitened: &[f64], pilot: &RstPilot, sx: f64, sy: f64) -> f64 {
    let nf = RST_FFT_SIZE as f64;
    let center = nf * 0.5;
    let inv_sx = nf / sx;
    let inv_sy = nf / sy;
    let mut sum = 0.0f64;
    for t in &pilot.tones {
        let fx = center + t.ux * inv_sx;
        let fy = center + t.vy * inv_sy;
        sum += sample_whitened(whitened, fx, fy);
    }
    sum
}

/// Sub-millisecond 2D anisotropic scale estimator `(scale_x, scale_y) ∈ [0.82, 1.18]²` from the
/// hoisted `256 × 256` CFAR-whitened spectrum (`~0.03 ms` per salt).
pub fn match_aniso_scale(spec: &RstSpectrum, pilot: &RstPilot) -> AnisoEstimate {
    if spec.whitened.len() != RST_FFT_SIZE * RST_FFT_SIZE || pilot.tones.is_empty() {
        return AnisoEstimate {
            scale_x: 1.0,
            scale_y: 1.0,
            z_aniso: 0.0,
        };
    }

    // Coarse 19×19 grid over [0.82, 1.18]² (step 0.02 -> ~0.35% frequency tolerance)
    let mut scores = Vec::with_capacity(19 * 19);
    let mut best_val = f64::NEG_INFINITY;
    let mut best_sx = 1.0f64;
    let mut best_sy = 1.0f64;
    let mut sum = 0.0f64;

    for iy in 0..19 {
        let sy = 0.82 + (iy as f64) * 0.02;
        for ix in 0..19 {
            let sx = 0.82 + (ix as f64) * 0.02;
            let v = score_aniso_at(&spec.whitened, pilot, sx, sy);
            scores.push(v);
            sum += v;
            if v > best_val {
                best_val = v;
                best_sx = sx;
                best_sy = sy;
            }
        }
    }
    let nf = scores.len() as f64;
    let mean = sum / nf;
    let var = scores.iter().map(|&v| (v - mean) * (v - mean)).sum::<f64>() / nf;
    let std = var.max(1e-18).sqrt();

    // 2-stage local refinement: ±0.02 step 0.004, then ±0.004 step 0.001
    for &(half_w, step) in &[(0.02f64, 0.004f64), (0.004f64, 0.001f64)] {
        let cx = best_sx;
        let cy = best_sy;
        let mut sy = (cy - half_w).max(0.75);
        while sy <= (cy + half_w).min(1.25) + 1e-9 {
            let mut sx = (cx - half_w).max(0.75);
            while sx <= (cx + half_w).min(1.25) + 1e-9 {
                let v = score_aniso_at(&spec.whitened, pilot, sx, sy);
                if v > best_val {
                    best_val = v;
                    best_sx = sx;
                    best_sy = sy;
                }
                sx += step;
            }
            sy += step;
        }
    }

    AnisoEstimate {
        scale_x: best_sx,
        scale_y: best_sy,
        z_aniso: (best_val - mean) / std,
    }
}

fn trim_transparent_border(ow: usize, oh: usize, out: Vec<u8>) -> Image {
    let mut min_x = ow;
    let mut min_y = oh;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    for y in 0..oh {
        let row = y * ow;
        for x in 0..ow {
            if out[(row + x) * 4 + 3] >= 16 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if min_x <= max_x
        && min_y <= max_y
        && (min_x > 2 || min_y > 2 || max_x + 3 < ow || max_y + 3 < oh)
    {
        let tw = max_x - min_x + 1;
        let th = max_y - min_y + 1;
        if tw >= 16 && th >= 16 {
            let mut trimmed = vec![0u8; tw * th * 4];
            for y in 0..th {
                let src_off = ((min_y + y) * ow + min_x) * 4;
                let dst_off = y * tw * 4;
                trimmed[dst_off..dst_off + tw * 4]
                    .copy_from_slice(&out[src_off..src_off + tw * 4]);
            }
            return Image::new(tw, th, trimmed);
        }
    }
    Image::new(ow, oh, out)
}

/// Bilinear inverse affine unwarp back to canonical orientation, handedness, and scale.
pub fn unwarp_rst_bilinear(img: &Image, est: RstEstimate) -> Image {
    if img.w == 0 || img.h == 0 || !est.angle_deg.is_finite() || !est.scale.is_finite() || est.scale <= 0.0 {
        return img.clone();
    }
    let iw = img.w as f64;
    let ih = img.h as f64;
    let s = est.scale.clamp(0.5, 2.0);
    let max_dim = (img.w.max(img.h).saturating_mul(2)).clamp(16, 2048);
    let ow = ((iw / s).round() as usize).clamp(16, max_dim);
    let oh = ((ih / s).round() as usize).clamp(16, max_dim);
    let cx_in = (iw - 1.0) * 0.5;
    let cy_in = (ih - 1.0) * 0.5;
    let cx_out = (ow as f64 - 1.0) * 0.5;
    let cy_out = (oh as f64 - 1.0) * 0.5;
    let rad = est.angle_deg * PI / 180.0;
    let cos_a = rad.cos();
    let sin_a = rad.sin();

    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        let dy = (y as f64) - cy_out;
        for x in 0..ow {
            let dx = (x as f64) - cx_out;
            let mut sx = s * (dx * cos_a - dy * sin_a) + cx_in;
            let sy = s * (dx * sin_a + dy * cos_a) + cy_in;
            if est.flip_x {
                sx = (iw - 1.0) - sx;
            }
            if !(0.0..=(iw - 1.0)).contains(&sx) || !(0.0..=(ih - 1.0)).contains(&sy) {
                continue;
            }
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(img.w - 1);
            let y1 = (y0 + 1).min(img.h - 1);
            let wx = sx - x0 as f64;
            let wy = sy - y0 as f64;
            let dst = (y * ow + x) * 4;
            for c in 0..4 {
                let p00 = img.rgba[(y0 * img.w + x0) * 4 + c] as f64;
                let p10 = img.rgba[(y0 * img.w + x1) * 4 + c] as f64;
                let p01 = img.rgba[(y1 * img.w + x0) * 4 + c] as f64;
                let p11 = img.rgba[(y1 * img.w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    trim_transparent_border(ow, oh, out)
}

/// Bilinear inverse anisotropic scale unwarp back to canonical `(W / sx, H / sy)`.
pub fn unwarp_aniso_bilinear(img: &Image, scale_x: f64, scale_y: f64) -> Image {
    if img.w == 0 || img.h == 0 || !scale_x.is_finite() || !scale_y.is_finite() || scale_x <= 0.0 || scale_y <= 0.0 {
        return img.clone();
    }
    let iw = img.w as f64;
    let ih = img.h as f64;
    let sx_f = scale_x.clamp(0.5, 2.0);
    let sy_f = scale_y.clamp(0.5, 2.0);
    let max_dim = (img.w.max(img.h).saturating_mul(2)).clamp(16, 2048);
    let ow = ((iw / sx_f).round() as usize).clamp(16, max_dim);
    let oh = ((ih / sy_f).round() as usize).clamp(16, max_dim);
    let cx_in = (iw - 1.0) * 0.5;
    let cy_in = (ih - 1.0) * 0.5;
    let cx_out = (ow as f64 - 1.0) * 0.5;
    let cy_out = (oh as f64 - 1.0) * 0.5;

    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        let sy = sy_f * ((y as f64) - cy_out) + cy_in;
        if !(0.0..=(ih - 1.0)).contains(&sy) {
            continue;
        }
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(img.h - 1);
        let wy = sy - y0 as f64;
        for x in 0..ow {
            let sx = sx_f * ((x as f64) - cx_out) + cx_in;
            if !(0.0..=(iw - 1.0)).contains(&sx) {
                continue;
            }
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(img.w - 1);
            let wx = sx - x0 as f64;
            let dst = (y * ow + x) * 4;
            for c in 0..4 {
                let p00 = img.rgba[(y0 * img.w + x0) * 4 + c] as f64;
                let p10 = img.rgba[(y0 * img.w + x1) * 4 + c] as f64;
                let p01 = img.rgba[(y1 * img.w + x0) * 4 + c] as f64;
                let p11 = img.rgba[(y1 * img.w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    trim_transparent_border(ow, oh, out)
}

/// 4-DOF General Affine (`GL(2, R)`) frequency-domain matrix `M = A^{-T}` (`[m00, m01, m10, m11]`)
/// unifying continuous rotation, isotropic/anisotropic scale, and horizontal/vertical shear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AffineEstimate {
    pub m: [f64; 4],
    pub flip_x: bool,
    pub score_base: f64,
    pub score_refined: f64,
}

#[inline]
fn score_affine_at(whitened: &[f64], pilot: &RstPilot, m: [f64; 4], flip_x: bool) -> f64 {
    let nf = RST_FFT_SIZE as f64;
    let center = nf * 0.5;
    let mut sum = 0.0f64;
    for t in &pilot.tones {
        let u = m[0] * t.ux + m[1] * t.vy;
        let v = m[2] * t.ux + m[3] * t.vy;
        let fx = if flip_x {
            center - u * nf
        } else {
            center + u * nf
        };
        let fy = center + v * nf;
        sum += sample_whitened(whitened, fx, fy);
    }
    sum
}

/// 4-DOF coordinate-ascent refinement of `M = A^{-T}` starting from an isotropic `(angle_deg, scale)`
/// estimate directly on the hoisted `256 × 256` CFAR-whitened spectrum (`~25 µs` per candidate).
/// Recovers combined `rot + anisotropic scale`, horizontal/vertical shear (`2%..6%+`), and exact
/// sub-pixel affine parameters.
pub fn refine_affine_2x2(
    spec: &RstSpectrum,
    pilot: &RstPilot,
    est: RstEstimate,
) -> AffineEstimate {
    let s = est.scale.clamp(0.5, 2.0);
    let inv_s = 1.0 / s;
    let rad = est.angle_deg * PI / 180.0;
    let c = rad.cos();
    let sn = rad.sin();
    // Forward A = s * [[c, -sn], [sn, c]] -> M = A^{-T} = (1/s) * [[c, -sn], [sn, c]]
    let mut m = [inv_s * c, -inv_s * sn, inv_s * sn, inv_s * c];
    let score_base = score_affine_at(&spec.whitened, pilot, m, est.flip_x);
    let mut best_score = score_base;

    for &step in &[0.04f64, 0.015, 0.005, 0.0015] {
        for _iter in 0..3 {
            let mut any_improved = false;
            for k in 0..4 {
                let orig = m[k];
                let mut best_k = orig;
                for &dir in &[-1.0f64, 1.0f64] {
                    m[k] = orig + dir * step;
                    let det = m[0] * m[3] - m[1] * m[2];
                    if !(0.35..=2.5).contains(&det) {
                        continue;
                    }
                    let sc = score_affine_at(&spec.whitened, pilot, m, est.flip_x);
                    if sc > best_score + 1e-9 {
                        best_score = sc;
                        best_k = m[k];
                        any_improved = true;
                    }
                }
                m[k] = best_k;
            }
            if !any_improved {
                break;
            }
        }
    }

    AffineEstimate {
        m,
        flip_x: est.flip_x,
        score_base,
        score_refined: best_score,
    }
}

/// Bilinear inverse 4-DOF affine unwarp (`x' = A * x = M^{-T} * x`) back to canonical lattice.
pub fn unwarp_affine_bilinear(img: &Image, aff: AffineEstimate) -> Image {
    if img.w == 0 || img.h == 0 || aff.m.iter().any(|v| !v.is_finite()) {
        return img.clone();
    }
    let [m00, m01, m10, m11] = aff.m;
    let det = m00 * m11 - m01 * m10;
    if !det.is_finite() || det.abs() < 0.2 {
        return img.clone();
    }
    // A = M^{-T} = (1/det) * [[m11, -m10], [-m01, m00]]
    let a00 = m11 / det;
    let a01 = -m10 / det;
    let a10 = -m01 / det;
    let a11 = m00 / det;

    let iw = img.w as f64;
    let ih = img.h as f64;
    let sx_est = (a00 * a00 + a10 * a10).sqrt().clamp(0.5, 2.0);
    let sy_est = (a01 * a01 + a11 * a11).sqrt().clamp(0.5, 2.0);
    let max_dim = (img.w.max(img.h).saturating_mul(2)).clamp(16, 2048);
    let ow = ((iw / sx_est).round() as usize).clamp(16, max_dim);
    let oh = ((ih / sy_est).round() as usize).clamp(16, max_dim);
    let cx_in = (iw - 1.0) * 0.5;
    let cy_in = (ih - 1.0) * 0.5;
    let cx_out = (ow as f64 - 1.0) * 0.5;
    let cy_out = (oh as f64 - 1.0) * 0.5;

    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        let dy = (y as f64) - cy_out;
        for x in 0..ow {
            let dx = (x as f64) - cx_out;
            let mut sx = a00 * dx + a01 * dy + cx_in;
            let sy = a10 * dx + a11 * dy + cy_in;
            if aff.flip_x {
                sx = (iw - 1.0) - sx;
            }
            if !(0.0..=(iw - 1.0)).contains(&sx) || !(0.0..=(ih - 1.0)).contains(&sy) {
                continue;
            }
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(img.w - 1);
            let y1 = (y0 + 1).min(img.h - 1);
            let wx = sx - x0 as f64;
            let wy = sy - y0 as f64;
            let dst = (y * ow + x) * 4;
            for c in 0..4 {
                let p00 = img.rgba[(y0 * img.w + x0) * 4 + c] as f64;
                let p10 = img.rgba[(y0 * img.w + x1) * 4 + c] as f64;
                let p01 = img.rgba[(y1 * img.w + x0) * 4 + c] as f64;
                let p11 = img.rgba[(y1 * img.w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    trim_transparent_border(ow, oh, out)
}

/// 6-DOF projective-linear parameters `(a00, a01, a10, a11, px_norm, py_norm)` for forward
/// homography `x' = (a00*dx + a01*dy) / (1 + px*dx + py*dy)`, `y' = (a10*dx + a11*dy) / (1 + px*dx + py*dy)`
/// (translation `(tx, ty)` is recovered by `ForensicD4Cache` after projective unwarp, completing
/// full 8-DOF `PGL(3, R)` homography recovery).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectiveEstimate {
    pub a: [f64; 4],
    pub px_norm: f64,
    pub py_norm: f64,
    pub flip_x: bool,
    pub score_affine: f64,
    pub score_proj: f64,
}

/// 4 quadrant `256 × 256` CFAR-whitened spectra + their centers `(dx_q, dy_q)` in pixels from
/// image center, used for sub-millisecond 8-DOF `PGL(3, R)` homography estimation.
pub struct QuadrantSpectra {
    pub w: usize,
    pub h: usize,
    /// `(dx_center_px, dy_center_px, whitened_256x256)` for each of the 4 quadrants.
    pub quads: Vec<(f64, f64, Vec<f64>)>,
}

/// Helper: compute a `256 × 256` CFAR-whitened log-magnitude spectrum averaged over a quadrant
/// region `[rx0..rx0+rw) × [ry0..ry0+rh)` (1 patch on `512²`, `2×2` averaged patches on `>= 1024²`).
#[allow(clippy::too_many_arguments)]
fn compute_region_whitened(
    w: usize,
    hp: &[f64],
    rgba: &[u8],
    rx0: usize,
    ry0: usize,
    rw: usize,
    rh: usize,
    hann: &[f64],
) -> Vec<f64> {
    let n = RST_FFT_SIZE;
    let sx_cnt = if rw >= n * 2 { 2usize } else { 1 };
    let sy_cnt = if rh >= n * 2 { 2usize } else { 1 };
    let mut power = vec![0.0f64; n * n];
    let mut buf = vec![C64::default(); n * n];
    let mut scratch = vec![C64::default(); n];
    let mut patches = 0.0f64;

    for gy in 0..sy_cnt {
        let oy = ry0 + if sy_cnt > 1 { gy * (rh - n) } else { (rh - n) / 2 };
        for gx in 0..sx_cnt {
            let ox = rx0 + if sx_cnt > 1 { gx * (rw - n) } else { (rw - n) / 2 };
            let mut sum = 0.0f64;
            let mut cnt = 0.0f64;
            for y in 0..n {
                let row = (oy + y) * w + ox;
                for x in 0..n {
                    if rgba[(row + x) * 4 + 3] >= 16 {
                        sum += hp[row + x];
                        cnt += 1.0;
                    }
                }
            }
            let mean = if cnt > 0.0 { sum / cnt } else { 0.0 };
            for y in 0..n {
                let wy = hann[y];
                let row = (oy + y) * w + ox;
                for x in 0..n {
                    let idx = row + x;
                    let v = if rgba[idx * 4 + 3] >= 16 {
                        (hp[idx] - mean) * wy * hann[x]
                    } else {
                        0.0
                    };
                    buf[y * n + x] = C64::new(v, 0.0);
                }
            }
            fft_2d_pow2_inplace(&mut buf, n, n, &mut scratch, false);
            for i in 0..(n * n) {
                power[i] += buf[i].norm_sq();
            }
            patches += 1.0;
        }
    }

    let half = n / 2;
    let mut log_mag = vec![0.0f64; n * n];
    for y in 0..n {
        let sy = (y + half) % n;
        for x in 0..n {
            let sx = (x + half) % n;
            log_mag[sy * n + sx] = 0.5 * (power[y * n + x] / patches.max(1.0) + 1e-12).ln();
        }
    }

    let r_w = 3usize;
    let mut row_s = vec![0.0f64; n * n];
    let mut row_s2 = vec![0.0f64; n * n];
    let mut row_c = vec![0.0f64; n * n];
    for y in 0..n {
        let base = y * n;
        let mut s = 0.0;
        let mut s2 = 0.0;
        let mut c = 0.0;
        for x in 0..(r_w + 1).min(n) {
            let v = log_mag[base + x];
            s += v;
            s2 += v * v;
            c += 1.0;
        }
        for x in 0..n {
            row_s[base + x] = s;
            row_s2[base + x] = s2;
            row_c[base + x] = c;
            if x + r_w + 1 < n {
                let v = log_mag[base + x + r_w + 1];
                s += v;
                s2 += v * v;
                c += 1.0;
            }
            if x >= r_w {
                let v = log_mag[base + x - r_w];
                s -= v;
                s2 -= v * v;
                c -= 1.0;
            }
        }
    }

    let mut whitened = vec![0.0f64; n * n];
    for x in 0..n {
        let mut s = 0.0;
        let mut s2 = 0.0;
        let mut c = 0.0;
        for y in 0..(r_w + 1).min(n) {
            let idx = y * n + x;
            s += row_s[idx];
            s2 += row_s2[idx];
            c += row_c[idx];
        }
        for y in 0..n {
            let idx = y * n + x;
            let lm = if c > 0.0 { s / c } else { 0.0 };
            let lv = if c > 0.0 {
                (s2 / c - lm * lm).max(1e-4)
            } else {
                1.0
            };
            whitened[idx] = (log_mag[idx] - lm) / lv.sqrt();
            if y + r_w + 1 < n {
                let a = (y + r_w + 1) * n + x;
                s += row_s[a];
                s2 += row_s2[a];
                c += row_c[a];
            }
            if y >= r_w {
                let r = (y - r_w) * n + x;
                s -= row_s[r];
                s2 -= row_s2[r];
                c -= row_c[r];
            }
        }
    }

    let mut abs_vals: Vec<f64> = Vec::with_capacity(n * n);
    let r_lo_px = (RST_R_MIN * (n as f64)).floor() as i32;
    let r_hi_px = (RST_R_MAX * (n as f64)).ceil() as i32;
    for y in 0..n {
        let dy = y as i32 - half as i32;
        for x in 0..n {
            let dx = x as i32 - half as i32;
            let idx = y * n + x;
            if dx.abs() <= 2 || dy.abs() <= 2 {
                whitened[idx] = 0.0;
                continue;
            }
            let r2 = dx * dx + dy * dy;
            if r2 >= r_lo_px * r_lo_px && r2 <= r_hi_px * r_hi_px {
                abs_vals.push(whitened[idx].abs());
            }
        }
    }
    if !abs_vals.is_empty() {
        let mid = abs_vals.len() / 2;
        let (_, med, _) = abs_vals.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
        let clip = (*med * 1.4826 * 2.5).max(1e-4);
        for v in &mut whitened {
            *v = v.clamp(-clip, clip);
        }
    }
    whitened
}

/// Compute 4 quadrant `256 × 256` CFAR-whitened spectra for projective (`PGL(3, R)`) refinement.
/// Requires `w >= 512 && h >= 512` (costs `~6 ms` once per image).
pub fn compute_quadrant_spectra(ok: &OklabImage, rgba: &[u8]) -> Option<QuadrantSpectra> {
    let w = ok.w;
    let h = ok.h;
    let n = RST_FFT_SIZE;
    if w < n * 2 || h < n * 2 {
        return None;
    }
    let mut chan = vec![0.0f64; w * h];
    for i in 0..(w * h) {
        chan[i] = 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i];
    }
    let mut hp = separable_highpass(w, h, &chan, rgba, 16);
    let max_abs_hp = hp
        .iter()
        .zip(rgba.as_chunks::<4>().0)
        .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
        .fold(0.0f64, f64::max);
    if !max_abs_hp.is_finite() || max_abs_hp < 1e-5 {
        return None;
    }
    let mut abs_hp: Vec<f64> = hp
        .iter()
        .zip(rgba.as_chunks::<4>().0)
        .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
        .collect();
    if abs_hp.is_empty() {
        return None;
    }
    let mid = abs_hp.len() / 2;
    let (_, med, _) = abs_hp.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    let clip = (*med * 3.0).max(1e-4);
    for v in &mut hp {
        *v = v.clamp(-clip, clip);
    }
    crate::v2::sync::apply_local_variance_weighting(w, h, &mut hp, rgba);

    let mut hann = vec![0.0f64; n];
    for i in 0..n {
        hann[i] = 0.5 * (1.0 - (2.0 * PI * (i as f64 + 0.5) / (n as f64)).cos());
    }

    let qw = w / 2;
    let qh = h / 2;
    let cx = (w as f64 - 1.0) * 0.5;
    let cy = (h as f64 - 1.0) * 0.5;

    let mut quads = Vec::with_capacity(4);
    for &(rx0, ry0) in &[(0, 0), (w - qw, 0), (0, h - qh), (w - qw, h - qh)] {
        let qdx = (rx0 as f64 + (qw as f64 - 1.0) * 0.5) - cx;
        let qdy = (ry0 as f64 + (qh as f64 - 1.0) * 0.5) - cy;
        let wh = compute_region_whitened(w, &hp, rgba, rx0, ry0, qw, qh, &hann);
        quads.push((qdx, qdy, wh));
    }

    Some(QuadrantSpectra { w, h, quads })
}

#[inline]
fn score_projective_at(
    qs: &QuadrantSpectra,
    pilot: &RstPilot,
    a: [f64; 4],
    px_norm: f64,
    py_norm: f64,
    flip_x: bool,
) -> f64 {
    let half_w = (qs.w as f64) * 0.5;
    let half_h = (qs.h as f64) * 0.5;
    let px = px_norm / half_w;
    let py = py_norm / half_h;
    let [a00, a01, a10, a11] = a;
    let mut total = 0.0f64;

    for &(qdx_raw, qdy, ref wh) in &qs.quads {
        let qdx = if flip_x { -qdx_raw } else { qdx_raw };
        // Invert homography at quadrant center (qdx, qdy) -> canonical (dx, dy)
        let b00 = a00 - px * qdx;
        let b01 = a01 - py * qdx;
        let b10 = a10 - px * qdy;
        let b11 = a11 - py * qdy;
        let bdet = b00 * b11 - b01 * b10;
        if bdet.abs() < 1e-6 {
            return f64::NEG_INFINITY;
        }
        let dx = (b11 * qdx - b01 * qdy) / bdet;
        let dy = (-b10 * qdx + b00 * qdy) / bdet;

        let d = 1.0 + px * dx + py * dy;
        if !(0.5..=2.0).contains(&d) {
            return f64::NEG_INFINITY;
        }
        let nx = a00 * dx + a01 * dy;
        let ny = a10 * dx + a11 * dy;
        let inv_d2 = 1.0 / (d * d);
        // Exact analytical 2x2 local Jacobian J = d(x', y') / d(x, y)
        let j00 = (a00 * d - px * nx) * inv_d2;
        let j01 = (a01 * d - py * nx) * inv_d2;
        let j10 = (a10 * d - px * ny) * inv_d2;
        let j11 = (a11 * d - py * ny) * inv_d2;
        let jdet = j00 * j11 - j01 * j10;
        if jdet.abs() < 0.2 {
            return f64::NEG_INFINITY;
        }
        // M_q = J^{-T} = (1/jdet) * [[j11, -j10], [-j01, j00]]
        let m = [j11 / jdet, -j10 / jdet, -j01 / jdet, j00 / jdet];
        total += score_affine_at(wh, pilot, m, flip_x);
    }
    total
}

/// 6-DOF projective coordinate-ascent solver (`~0.2 ms` per candidate) over `(a00, a01, a10, a11, px, py)`
/// using the 4 quadrant CFAR-whitened spectra. Recovers `2%–6%+` perspective / keystone tilts!
pub fn refine_projective_6dof(
    qs: &QuadrantSpectra,
    pilot: &RstPilot,
    init_aff: AffineEstimate,
) -> ProjectiveEstimate {
    let [m00, m01, m10, m11] = init_aff.m;
    let mdet = m00 * m11 - m01 * m10;
    let mut a = if mdet.abs() > 0.2 {
        [m11 / mdet, -m10 / mdet, -m01 / mdet, m00 / mdet]
    } else {
        [1.0, 0.0, 0.0, 1.0]
    };
    let mut px_norm = 0.0f64;
    let mut py_norm = 0.0f64;
    let score_affine = score_projective_at(qs, pilot, a, 0.0, 0.0, init_aff.flip_x);
    let mut best_score = score_affine;

    // Coarse 7x7 seed search on (px_norm, py_norm) in [-0.12, +0.12]² to escape local flat spots
    for iy in -3i32..=3 {
        let py_c = (iy as f64) * 0.04;
        for ix in -3i32..=3 {
            let px_c = (ix as f64) * 0.04;
            let sc = score_projective_at(qs, pilot, a, px_c, py_c, init_aff.flip_x);
            if sc > best_score + 1e-9 {
                best_score = sc;
                px_norm = px_c;
                py_norm = py_c;
            }
        }
    }

    // 4-stage coordinate ascent on all 6 parameters (a00, a01, a10, a11, px_norm, py_norm)
    for &(step_a, step_p) in &[
        (0.03f64, 0.03f64),
        (0.012, 0.012),
        (0.004, 0.004),
        (0.0015, 0.0015),
        (0.0005, 0.0005),
    ] {
        for _iter in 0..3 {
            let mut any_imp = false;
            for k in 0..4 {
                let orig = a[k];
                let mut best_k = orig;
                for &dir in &[-1.0f64, 1.0f64] {
                    a[k] = orig + dir * step_a;
                    let det = a[0] * a[3] - a[1] * a[2];
                    if !(0.35..=2.5).contains(&det) {
                        continue;
                    }
                    let sc = score_projective_at(qs, pilot, a, px_norm, py_norm, init_aff.flip_x);
                    if sc > best_score + 1e-9 {
                        best_score = sc;
                        best_k = a[k];
                        any_imp = true;
                    }
                }
                a[k] = best_k;
            }
            // Optimize px_norm
            let orig_px = px_norm;
            let mut best_px = orig_px;
            for &dir in &[-1.0f64, 1.0f64] {
                let cand = (orig_px + dir * step_p).clamp(-0.20, 0.20);
                let sc = score_projective_at(qs, pilot, a, cand, py_norm, init_aff.flip_x);
                if sc > best_score + 1e-9 {
                    best_score = sc;
                    best_px = cand;
                    any_imp = true;
                }
            }
            px_norm = best_px;
            // Optimize py_norm
            let orig_py = py_norm;
            let mut best_py = orig_py;
            for &dir in &[-1.0f64, 1.0f64] {
                let cand = (orig_py + dir * step_p).clamp(-0.20, 0.20);
                let sc = score_projective_at(qs, pilot, a, px_norm, cand, init_aff.flip_x);
                if sc > best_score + 1e-9 {
                    best_score = sc;
                    best_py = cand;
                    any_imp = true;
                }
            }
            py_norm = best_py;

            if !any_imp {
                break;
            }
        }
    }

    ProjectiveEstimate {
        a,
        px_norm,
        py_norm,
        flip_x: init_aff.flip_x,
        score_affine,
        score_proj: best_score,
    }
}

/// Bilinear inverse projective (`PGL(3, R)`) unwarp back to canonical rectangular lattice.
pub fn unwarp_projective_bilinear(img: &Image, proj: ProjectiveEstimate) -> Image {
    if img.w == 0 || img.h == 0 || proj.a.iter().any(|v| !v.is_finite()) || !proj.px_norm.is_finite() || !proj.py_norm.is_finite() {
        return img.clone();
    }
    let [a00, a01, a10, a11] = proj.a;
    let det = a00 * a11 - a01 * a10;
    if !det.is_finite() || det.abs() < 0.2 {
        return img.clone();
    }
    let iw = img.w as f64;
    let ih = img.h as f64;
    let sx_est = (a00 * a00 + a10 * a10).sqrt().clamp(0.5, 2.0);
    let sy_est = (a01 * a01 + a11 * a11).sqrt().clamp(0.5, 2.0);
    let max_dim = (img.w.max(img.h).saturating_mul(2)).clamp(16, 2048);
    let ow = ((iw / sx_est).round() as usize).clamp(16, max_dim);
    let oh = ((ih / sy_est).round() as usize).clamp(16, max_dim);
    let cx_in = (iw - 1.0) * 0.5;
    let cy_in = (ih - 1.0) * 0.5;
    let cx_out = (ow as f64 - 1.0) * 0.5;
    let cy_out = (oh as f64 - 1.0) * 0.5;
    let px = proj.px_norm / (iw * 0.5);
    let py = proj.py_norm / (ih * 0.5);

    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        let dy = (y as f64) - cy_out;
        for x in 0..ow {
            let dx = (x as f64) - cx_out;
            let d = 1.0 + px * dx + py * dy;
            if d < 0.25 {
                continue;
            }
            let mut sx = (a00 * dx + a01 * dy) / d + cx_in;
            let sy = (a10 * dx + a11 * dy) / d + cy_in;
            if proj.flip_x {
                sx = (iw - 1.0) - sx;
            }
            if !(0.0..=(iw - 1.0)).contains(&sx) || !(0.0..=(ih - 1.0)).contains(&sy) {
                continue;
            }
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(img.w - 1);
            let y1 = (y0 + 1).min(img.h - 1);
            let wx = sx - x0 as f64;
            let wy = sy - y0 as f64;
            let dst = (y * ow + x) * 4;
            for c in 0..4 {
                let p00 = img.rgba[(y0 * img.w + x0) * 4 + c] as f64;
                let p10 = img.rgba[(y0 * img.w + x1) * 4 + c] as f64;
                let p01 = img.rgba[(y1 * img.w + x0) * 4 + c] as f64;
                let p11 = img.rgba[(y1 * img.w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    trim_transparent_border(ow, oh, out)
}

/// 1-DOF radial lens distortion (`barrel / pincushion`: `x_att = x_can * (1 + k1 * r^2)`) estimate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialEstimate {
    pub k1: f64,
    pub score_base: f64,
    pub score_radial: f64,
}

#[inline]
fn score_radial_at(qs: &QuadrantSpectra, pilot: &RstPilot, k1: f64) -> f64 {
    let half_w = (qs.w as f64) * 0.5;
    let half_h = (qs.h as f64) * 0.5;
    let mut total = 0.0f64;
    for &(qdx, qdy, ref wh) in &qs.quads {
        // Forward map from canonical -> attacked is x_att = x_can * (1 + k1 * r_can^2).
        // Invert at quadrant center (qdx, qdy) via Newton steps to find canonical (hx, hy).
        let xn = qdx / half_w;
        let yn = qdy / half_h;
        let rp = (xn * xn + yn * yn).sqrt();
        let mut r = rp;
        for _ in 0..4 {
            let f = r * (1.0 + k1 * r * r) - rp;
            let df = 1.0 + 3.0 * k1 * r * r;
            if df.abs() > 1e-6 {
                r -= f / df;
            }
        }
        let scale = if rp > 1e-9 { r / rp } else { 1.0 };
        let hx = xn * scale;
        let hy = yn * scale;
        let r2 = hx * hx + hy * hy;
        // Exact analytical 2x2 local Jacobian J = d(x_att)/d(x_can)
        let base = 1.0 + k1 * r2;
        let j00 = base + 2.0 * k1 * hx * hx;
        let j01 = 2.0 * k1 * hx * hy * (half_w / half_h);
        let j10 = 2.0 * k1 * hx * hy * (half_h / half_w);
        let j11 = base + 2.0 * k1 * hy * hy;
        let jdet = j00 * j11 - j01 * j10;
        if jdet.abs() < 0.2 {
            return f64::NEG_INFINITY;
        }
        let m = [j11 / jdet, -j10 / jdet, -j01 / jdet, j00 / jdet];
        total += score_affine_at(wh, pilot, m, false);
    }
    total
}

/// Sub-millisecond radial lens distortion (`k1 ∈ [-0.14, +0.14]`) estimator using hoisted
/// [`QuadrantSpectra`] (`~0.04 ms` per salt). Recovers barrel/pincushion warps (`k1 = ±0.03..±0.10`).
pub fn refine_radial_k1(qs: &QuadrantSpectra, pilot: &RstPilot) -> RadialEstimate {
    let score_base = score_radial_at(qs, pilot, 0.0);
    let mut best_k1 = 0.0f64;
    let mut best_score = score_base;
    // Fine 0.01 coarse scan over [-0.14, +0.14] avoids skipping narrow high-frequency radial peaks
    for i in -14i32..=14 {
        let k1 = (i as f64) * 0.01;
        let sc = score_radial_at(qs, pilot, k1);
        if sc > best_score + 1e-9 {
            best_score = sc;
            best_k1 = k1;
        }
    }
    for &step in &[0.004f64, 0.0015, 0.0005] {
        let c = best_k1;
        for &dir in &[-1.0f64, 1.0f64] {
            let k1 = (c + dir * step).clamp(-0.15, 0.15);
            let sc = score_radial_at(qs, pilot, k1);
            if sc > best_score + 1e-9 {
                best_score = sc;
                best_k1 = k1;
            }
        }
    }
    RadialEstimate {
        k1: best_k1,
        score_base,
        score_radial: best_score,
    }
}

/// Bilinear inverse radial lens unwarp (`x' = x * (1 + k1 * r^2)`).
pub fn unwarp_radial_bilinear(img: &Image, k1: f64) -> Image {
    if img.w == 0 || img.h == 0 || !k1.is_finite() {
        return img.clone();
    }
    let w = img.w;
    let h = img.h;
    let cx = (w as f64 - 1.0) * 0.5;
    let cy = (h as f64 - 1.0) * 0.5;
    let half_w = (w as f64) * 0.5;
    let half_h = (h as f64) * 0.5;
    let mut out = vec![0u8; w * h * 4];

    for y in 0..h {
        let dy = (y as f64) - cy;
        let yn = dy / half_h;
        for x in 0..w {
            let dx = (x as f64) - cx;
            let xn = dx / half_w;
            let r2 = xn * xn + yn * yn;
            let fac = 1.0 + k1 * r2;
            let sx = dx * fac + cx;
            let sy = dy * fac + cy;
            if !(0.0..=((w - 1) as f64)).contains(&sx) || !(0.0..=((h - 1) as f64)).contains(&sy) {
                continue;
            }
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(w - 1);
            let y1 = (y0 + 1).min(h - 1);
            let wx = sx - x0 as f64;
            let wy = sy - y0 as f64;
            let dst = (y * w + x) * 4;
            for c in 0..4 {
                let p00 = img.rgba[(y0 * w + x0) * 4 + c] as f64;
                let p10 = img.rgba[(y0 * w + x1) * 4 + c] as f64;
                let p01 = img.rgba[(y1 * w + x0) * 4 + c] as f64;
                let p11 = img.rgba[(y1 * w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Image::new(w, h, out)
}
