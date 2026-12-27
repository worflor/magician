//! Pillar 1: Adaptive Overlapping Raised-Cosine Spatial Carrier in Oklab (`90% L / 10% a,b`).
//!
//! - Uses a symmetric 16-entry `Q15` fixed-point raised-cosine LUT (`beta = 1`, zero periodic
//!   delta-comb FFT spikes, `99.8%` energy `<= 0.06 cyc/px` at `P=16`).
//! - **Adaptive period selection** (validated on unseen Deadlock small/narrow/sparse holdout):
//!   - `P = 16` when `min(W, H) >= 512` and `opaque_pixels >= 131_072` (`>= 15` payload cells/bit).
//!   - `P = 8` automatically for medium/narrow/sparse textures (`256x256`, `128x512`, alpha cutouts).
//! - **Single-pass feature extraction**: Oklab conversion and raised-cosine cell pooling run
//!   **once** per image, allowing `S = 32` salt scans via fast dot products.
//! - **Alpha preservation**: `max|dA_src| = 0` strictly guaranteed in the embedder (post-BC7
//!   alpha drift is a separate codec property, mitigated by alpha-edge damping).

use crate::v2::crypto::{
    bernoulli_round_u8, derive_payload_key, derive_sync_key, rounding_seed, KeyedRng, KEY_LEN,
};
use crate::v2::ecc::CODE_N;
use crate::v2::oklab::{
    dark_luminance_gain, linear_to_srgb_f64, oklab_to_linear_srgb, OklabImage,
};

/// Exact symmetric 16-entry Q15 fixed-point raised-cosine window:
/// `round(32767 * 0.5 * (1 - cos(2*pi*(i + 0.5) / 16)))` for `i = 0..16`.
pub const Q15_RAISED_COSINE_16: [u16; 16] = [
    315, 2761, 7281, 13187, 19580, 25486, 30006, 32452,
    32452, 30006, 25486, 19580, 13187, 7281, 2761, 315,
];

/// Symmetric Q15-quantized raised-cosine window `0.5 * (1 - cos(2*pi*(i+0.5)/period))`.
pub fn raised_cosine_lut(period: usize) -> Vec<f64> {
    if period == 16 {
        return Q15_RAISED_COSINE_16
            .iter()
            .map(|&q| (q as f64) / 32767.0)
            .collect();
    }
    let mut lut = vec![0.0f64; period];
    for i in 0..period {
        let phase = 2.0 * std::f64::consts::PI * (i as f64 + 0.5) / (period as f64);
        let q15 = ((0.5 * (1.0 - phase.cos())) * 32767.0).round() as u16;
        lut[i] = (q15 as f64) / 32767.0;
    }
    lut
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkProfile {
    /// Target ~42.2 dB PSNR (default).
    Stealth,
    /// Target ~40.0 dB PSNR (extra margin for heavy re-encode/collusion).
    Fortress,
}

impl MarkProfile {
    pub fn target_rms_u8(self) -> f64 {
        match self {
            MarkProfile::Stealth => 1.98,
            MarkProfile::Fortress => 2.55,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarrierMode {
    /// `P = 16` overlapping raised-cosine (stride 8) — default for `>= 512x512` & `>= 131,072` opaque px.
    RaisedCosine16,
    /// `P = 8` overlapping raised-cosine (stride 4) — automatic fallback for medium/narrow/sparse textures.
    RaisedCosine8,
    /// `P = 24` overlapping raised-cosine (stride 12) — optional high-codec-stress mode for large hero textures.
    RaisedCosine24,
}

impl CarrierMode {
    pub fn period(self) -> usize {
        match self {
            CarrierMode::RaisedCosine8 => 8,
            CarrierMode::RaisedCosine16 => 16,
            CarrierMode::RaisedCosine24 => 24,
        }
    }

    pub fn stride(self) -> usize {
        self.period() / 2
    }

    /// Select adaptive carrier mode from image dimensions and opaque-pixel count (`alpha >= 16`).
    pub fn select_adaptive(w: usize, h: usize, rgba: &[u8]) -> Self {
        let opaque_px = rgba.chunks_exact(4).filter(|p| p[3] >= 16).count();
        if w.min(h) >= 512 && opaque_px >= 131_072 {
            CarrierMode::RaisedCosine16
        } else {
            CarrierMode::RaisedCosine8
        }
    }

    /// Alternate mode to probe on minor crops crossing the adaptive threshold.
    pub fn alternate(self) -> Self {
        match self {
            CarrierMode::RaisedCosine16 => CarrierMode::RaisedCosine8,
            CarrierMode::RaisedCosine8 => CarrierMode::RaisedCosine16,
            CarrierMode::RaisedCosine24 => CarrierMode::RaisedCosine16,
        }
    }
}

/// Generate a balanced keyed bit-index schedule of length `n_cells` cycling through
/// independently shuffled permutations of `0..CODE_N` (prevents bit starvation on small/medium grids).
fn balanced_bit_schedule(rng: &mut KeyedRng, n_cells: usize) -> Vec<usize> {
    let mut out = Vec::with_capacity(n_cells);
    let mut perm: [usize; CODE_N] = [0; CODE_N];
    while out.len() < n_cells {
        for i in 0..CODE_N {
            perm[i] = i;
        }
        for i in (1..CODE_N).rev() {
            let j = rng.next_usize(i + 1);
            perm.swap(i, j);
        }
        let take = (n_cells - out.len()).min(CODE_N);
        out.extend_from_slice(&perm[..take]);
    }
    out
}

/// Precomputed raised-cosine cell residuals for a single image, reusable across all `S = 32` salts.
pub struct PooledCells {
    pub mode: CarrierMode,
    pub nx: usize,
    pub ny: usize,
    /// High-pass cell residual in Oklab `0.90 L + 0.05 a + 0.05 b`.
    pub residuals: Vec<f64>,
    /// Per-cell validity flag (true if sufficient opaque pixels and non-zero local variance).
    pub valid: Vec<bool>,
    /// Per-cell local variance (enforces flat-cell gating `var > 1e-8`).
    pub variance: Vec<f64>,
    pub valid_count: usize,
}

impl PooledCells {
    /// Extract overlapping raised-cosine cell residuals once for an RGBA8 image.
    pub fn extract(w: usize, h: usize, rgba: &[u8], mode: CarrierMode) -> Result<Self, String> {
        let ok = OklabImage::from_rgba8(w, h, rgba)?;
        let p = mode.period();
        let stride = mode.stride();
        if w < p || h < p {
            return Ok(Self {
                mode,
                nx: 0,
                ny: 0,
                residuals: Vec::new(),
                valid: Vec::new(),
                variance: Vec::new(),
                valid_count: 0,
            });
        }
        let nx = (w - p) / stride + 1;
        let ny = (h - p) / stride + 1;
        let lut = raised_cosine_lut(p);

        // Weighted Oklab scalar channel: 90% L + 5% a + 5% b, with O(1) integral-image
        // smooth local mean removal (radius = P) so slow shading is removed without 4-neighbor
        // cross-bit self-interference.
        let mut chan = vec![0.0f64; w * h];
        for i in 0..(w * h) {
            chan[i] = 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i];
        }
        let iw = w + 1;
        let mut sat_val = vec![0.0f64; (h + 1) * iw];
        let mut sat_cnt = vec![0.0f64; (h + 1) * iw];
        for y in 0..h {
            let mut row_v = 0.0;
            let mut row_c = 0.0;
            for x in 0..w {
                let idx = y * w + x;
                if rgba[idx * 4 + 3] >= 16 {
                    row_v += chan[idx];
                    row_c += 1.0;
                }
                let up = y * iw + (x + 1);
                let cur = (y + 1) * iw + (x + 1);
                sat_val[cur] = sat_val[up] + row_v;
                sat_cnt[cur] = sat_cnt[up] + row_c;
            }
        }
        let mut hp = vec![0.0f64; w * h];
        for y in 0..h {
            let y0 = y.saturating_sub(p);
            let y1 = (y + p + 1).min(h);
            for x in 0..w {
                let idx = y * w + x;
                if rgba[idx * 4 + 3] < 16 {
                    continue;
                }
                let x0 = x.saturating_sub(p);
                let x1 = (x + p + 1).min(w);
                let sum_v = sat_val[y1 * iw + x1]
                    - sat_val[y0 * iw + x1]
                    - sat_val[y1 * iw + x0]
                    + sat_val[y0 * iw + x0];
                let sum_c = sat_cnt[y1 * iw + x1]
                    - sat_cnt[y0 * iw + x1]
                    - sat_cnt[y1 * iw + x0]
                    + sat_cnt[y0 * iw + x0];
                let bg = if sum_c > 0.0 { sum_v / sum_c } else { chan[idx] };
                hp[idx] = chan[idx] - bg;
            }
        }

        let mut residuals = vec![0.0f64; nx * ny];
        let mut variance = vec![0.0f64; nx * ny];
        let mut valid = vec![false; nx * ny];
        let mut valid_count = 0usize;

        for cy in 0..ny {
            let y0 = cy * stride;
            for cx in 0..nx {
                let x0 = cx * stride;
                let mut w_sum = 0.0;
                let mut val_sum = 0.0;
                let mut sq_sum = 0.0;
                let mut opq = 0usize;

                for dy in 0..p {
                    let wy = lut[dy];
                    let row = (y0 + dy) * w;
                    for dx in 0..p {
                        let idx = row + x0 + dx;
                        if rgba[idx * 4 + 3] < 16 {
                            continue;
                        }
                        let weight = wy * lut[dx];
                        let v = hp[idx];
                        w_sum += weight;
                        val_sum += weight * v;
                        sq_sum += weight * v * v;
                        opq += 1;
                    }
                }
                let cell_idx = cy * nx + cx;
                if opq >= (p * p) / 4 && w_sum > 1e-9 {
                    let m = val_sum / w_sum;
                    let var = (sq_sum / w_sum - m * m).max(0.0);
                    residuals[cell_idx] = m;
                    variance[cell_idx] = var;
                    // Enforce flat-cell variance floor: completely uniform cells contribute 0
                    if var > 1e-8 {
                        valid[cell_idx] = true;
                        valid_count += 1;
                    }
                }
            }
        }

        Ok(Self {
            mode,
            nx,
            ny,
            residuals,
            valid,
            variance,
            valid_count,
        })
    }

    /// Extract 128 soft LLRs and presence pilot Z-score for a given `k_tex` using strictly
    /// sample-split cells: even parity `(cx + cy) % 2 == 0` for payload, odd parity for sync pilot.
    pub fn extract_llrs_and_pilot(&self, k_tex: &[u8; KEY_LEN]) -> ([f64; CODE_N], f64, usize) {
        let mut llrs = [0.0f64; CODE_N];
        let mut bit_counts = [0usize; CODE_N];
        let mut bit_sq = [0.0f64; CODE_N];

        let k_pay = derive_payload_key(k_tex);
        let k_sync = derive_sync_key(k_tex);
        let mut rng_pay = KeyedRng::new(&k_pay, b"cell-payload-map\0");
        let mut rng_sync = KeyedRng::new(&k_sync, b"cell-sync-pilot\0");
        let mut rng_sched = KeyedRng::new(&k_pay, b"cell-bit-schedule\0");
        let n_pay_cells = (self.nx * self.ny).div_ceil(2);
        let bit_sched = balanced_bit_schedule(&mut rng_sched, n_pay_cells);
        let mut pay_cursor = 0usize;

        let mut pilot_dot = 0.0f64;
        let mut pilot_sq = 0.0f64;

        // Robust Huber-like residual clipping at 3.5× median |residual| (prevents UV island edges
        // from swamping bit LLRs on real game textures like `loops_gun_color` & `ribbon_rouge`).
        let mut abs_res: Vec<f64> = self
            .residuals
            .iter()
            .zip(self.valid.iter())
            .filter_map(|(&r, &v)| if v { Some(r.abs()) } else { None })
            .collect();
        let clip = if abs_res.is_empty() {
            1.0
        } else {
            abs_res.sort_by(|a, b| a.total_cmp(b));
            let med = abs_res[abs_res.len() / 2];
            (med * 3.5).max(1e-4)
        };

        for cy in 0..self.ny {
            for cx in 0..self.nx {
                let idx = cy * self.nx + cx;
                let sign_pay = rng_pay.next_sign();
                let sign_sync = rng_sync.next_sign();
                let is_pay = (cx + cy) % 2 == 0;
                let bit_idx = if is_pay {
                    let b = bit_sched[pay_cursor];
                    pay_cursor += 1;
                    b
                } else {
                    0
                };

                if !self.valid[idx] {
                    continue;
                }
                // Inverse-variance soft weighting damps high-contrast UV edges naturally
                let w_cell = 1.0 / (1.0 + (self.variance[idx] / 1e-3).min(9.0));
                let r = self.residuals[idx].clamp(-clip, clip) * w_cell;
                if is_pay {
                    llrs[bit_idx] += sign_pay * r;
                    bit_sq[bit_idx] += r * r;
                    bit_counts[bit_idx] += 1;
                } else {
                    pilot_dot += sign_sync * r;
                    pilot_sq += r * r;
                }
            }
        }

        let mut n_valid_llr = 0usize;
        for b in 0..CODE_N {
            if bit_counts[b] > 0 && bit_sq[b] > 1e-12 {
                llrs[b] /= bit_sq[b].sqrt();
                n_valid_llr += 1;
            } else {
                llrs[b] = 0.0;
            }
        }

        let pilot_z = if pilot_sq > 1e-12 {
            pilot_dot / pilot_sq.sqrt()
        } else {
            0.0
        };

        (llrs, pilot_z, n_valid_llr)
    }
}

/// Embed a 128-bit `eBCH(128, 50)` codeword + sample-split sync pilot into an RGBA8 image.
///
/// - Preserves source alpha strictly (`max|dA_src| == 0`).
/// - Applies dark-luminance JND damping (`L < 0.16`) to avoid near-black `ΔE_ok` spikes.
/// - Performs informed per-bit Kaczmarz host-interference cancellation before continuous `float64`
///   RMS calibration so high-contrast real game textures (`loops_gun`, `ribbon_rouge`, cutouts)
///   decode reliably on Pass 1 at `~42 dB PSNR`.
pub fn embed_spatial_carrier(
    w: usize,
    h: usize,
    rgba: &[u8],
    k_tex: &[u8; KEY_LEN],
    codeword: u128,
    mode: CarrierMode,
    profile: MarkProfile,
) -> Result<Vec<u8>, String> {
    let ok = OklabImage::from_rgba8(w, h, rgba)?;
    let p = mode.period();
    let stride = mode.stride();
    if w < p || h < p {
        return Ok(rgba.to_vec());
    }
    let nx = (w - p) / stride + 1;
    let ny = (h - p) / stride + 1;
    let lut = raised_cosine_lut(p);

    let k_pay = derive_payload_key(k_tex);
    let k_sync = derive_sync_key(k_tex);
    let mut rng_pay = KeyedRng::new(&k_pay, b"cell-payload-map\0");
    let mut rng_sync = KeyedRng::new(&k_sync, b"cell-sync-pilot\0");
    let mut rng_sched = KeyedRng::new(&k_pay, b"cell-bit-schedule\0");
    let n_pay_cells = (nx * ny).div_ceil(2);
    let bit_sched = balanced_bit_schedule(&mut rng_sched, n_pay_cells);

    // Precompute host cell residuals for informed Kaczmarz host-interference cancellation
    let host_cells = PooledCells::extract(w, h, rgba, mode)?;
    let mut abs_res: Vec<f64> = host_cells
        .residuals
        .iter()
        .zip(host_cells.valid.iter())
        .filter_map(|(&r, &v)| if v { Some(r.abs()) } else { None })
        .collect();
    let host_clip = if abs_res.is_empty() {
        0.01
    } else {
        abs_res.sort_by(|a, b| a.total_cmp(b));
        (abs_res[abs_res.len() / 2] * 3.5).max(1e-4)
    };

    let mut bit_host_proj = [0.0f64; CODE_N];
    let mut bit_weight_sum = [0.0f64; CODE_N];
    let mut cell_signs = vec![0.0f64; nx * ny];
    let mut cell_bits = vec![0usize; nx * ny];
    let mut pay_cursor = 0usize;

    for cy in 0..ny {
        for cx in 0..nx {
            let idx = cy * nx + cx;
            let sign_pay = rng_pay.next_sign();
            let sign_sync = rng_sync.next_sign();
            if (cx + cy) % 2 == 0 {
                let bit_idx = bit_sched[pay_cursor];
                pay_cursor += 1;
                cell_bits[idx] = bit_idx;
                let bit_sign = if (codeword >> bit_idx) & 1 == 0 { 1.0 } else { -1.0 };
                let desired = sign_pay * bit_sign;
                cell_signs[idx] = desired;
                if host_cells.valid[idx] {
                    let w_cell = 1.0 / (1.0 + (host_cells.variance[idx] / 1e-3).min(9.0));
                    let r = host_cells.residuals[idx].clamp(-host_clip, host_clip) * w_cell;
                    bit_host_proj[bit_idx] += desired * r;
                    bit_weight_sum[bit_idx] += w_cell;
                }
            } else {
                cell_signs[idx] = sign_sync;
            }
        }
    }

    // Per-bit Kaczmarz gain: counteracts opposing host residual without blowing up local distortion
    let est_mark_ok = profile.target_rms_u8() * 0.0038;
    let mut bit_gain = [1.0f64; CODE_N];
    for b in 0..CODE_N {
        if bit_weight_sum[b] > 1e-9 && bit_host_proj[b] < 0.0 {
            let mean_oppose = -bit_host_proj[b] / bit_weight_sum[b];
            bit_gain[b] = (1.0 + 1.35 * (mean_oppose / est_mark_ok.max(1e-4))).clamp(1.0, 2.8);
        }
    }

    // Accumulate raised-cosine modulation field `m[y, x]`
    let mut field = vec![0.0f64; w * h];
    for cy in 0..ny {
        let y0 = cy * stride;
        for cx in 0..nx {
            let x0 = cx * stride;
            let idx = cy * nx + cx;
            let cell_amp = if (cx + cy) % 2 == 0 {
                cell_signs[idx] * bit_gain[cell_bits[idx]]
            } else {
                // Slightly smaller sync pilot share so payload gets strong margin
                cell_signs[idx] * 0.85
            };

            for dy in 0..p {
                let wy = lut[dy] * cell_amp;
                let row = (y0 + dy) * w;
                for dx in 0..p {
                    field[row + x0 + dx] += wy * lut[dx];
                }
            }
        }
    }

    // Apply alpha mask + dark-luminance JND clamp
    let mut active_sq = 0.0f64;
    let mut active_cnt = 0usize;
    for i in 0..(w * h) {
        let a = rgba[i * 4 + 3];
        if a < 16 {
            field[i] = 0.0;
            continue;
        }
        let alpha_gain = if a >= 240 { 1.0 } else { ((a - 16) as f64) / 224.0 };
        let dark_gain = dark_luminance_gain(ok.l[i]);
        let g = alpha_gain * dark_gain;
        field[i] *= g;
        if g > 0.0 {
            active_sq += field[i] * field[i];
            active_cnt += 1;
        }
    }

    if active_cnt == 0 || active_sq <= 1e-12 {
        return Ok(rgba.to_vec());
    }

    let target_rms = profile.target_rms_u8();
    let field_rms = (active_sq / (active_cnt as f64)).sqrt();
    let mut alpha_ok = (target_rms * 0.0038) / field_rms.max(1e-9);

    for _ in 0..2 {
        let mut sq_err = 0.0f64;
        for i in 0..(w * h) {
            let f = field[i];
            if f == 0.0 {
                continue;
            }
            let d = alpha_ok * f;
            let (lr, lg, lb) = oklab_to_linear_srgb(
                (ok.l[i] + 0.90 * d).clamp(0.0, 1.0),
                ok.a[i] + 0.05 * d,
                ok.b[i] + 0.05 * d,
            );
            let base = i * 4;
            let dr = linear_to_srgb_f64(lr) * 255.0 - (rgba[base] as f64);
            let dg = linear_to_srgb_f64(lg) * 255.0 - (rgba[base + 1] as f64);
            let db = linear_to_srgb_f64(lb) * 255.0 - (rgba[base + 2] as f64);
            sq_err += (dr * dr + dg * dg + db * db) / 3.0;
        }
        let cur_rms = (sq_err / (active_cnt as f64)).sqrt();
        if cur_rms > 1e-6 {
            let ratio = (target_rms / cur_rms).clamp(0.25, 4.0);
            alpha_ok *= ratio;
        }
    }

    // Single coordinate-keyed delta-only Bernoulli rounding pass (`max|dA_src| == 0`)
    let seed = rounding_seed(k_tex);
    let mut out = rgba.to_vec();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let f = field[i];
            if f == 0.0 {
                continue;
            }
            let d = alpha_ok * f;
            let (lr, lg, lb) = oklab_to_linear_srgb(
                (ok.l[i] + 0.90 * d).clamp(0.0, 1.0),
                ok.a[i] + 0.05 * d,
                ok.b[i] + 0.05 * d,
            );
            let base = i * 4;
            let dr = linear_to_srgb_f64(lr) * 255.0 - (rgba[base] as f64);
            let dg = linear_to_srgb_f64(lg) * 255.0 - (rgba[base + 1] as f64);
            let db = linear_to_srgb_f64(lb) * 255.0 - (rgba[base + 2] as f64);

            out[base] = bernoulli_round_u8(rgba[base], dr, seed, x, y, 0);
            out[base + 1] = bernoulli_round_u8(rgba[base + 1], dg, seed, x, y, 1);
            out[base + 2] = bernoulli_round_u8(rgba[base + 2], db, seed, x, y, 2);
        }
    }

    Ok(out)
}
