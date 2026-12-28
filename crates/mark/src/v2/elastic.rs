//! Tier-3e: Non-Rigid Elastic / Liquify Flow-Field Recovery via Associative Ornstein-Uhlenbeck
//! Markov-Field Smoothing (ported from Luma's `spatial_field.py` closed-form Gaussian interval join).
//!
//! Recovers smooth non-rigid warps (Photoshop Liquify, StirMark random bending, UV stretching) up to
//! `±24 px` where global `PGL(3, R)` projective/affine/radial models break down:
//! 1. Partitions the image into an overlapping `6 × 6` grid of local tiles and measures each tile's
//!    local shift `(dx, dy)` + correlation precision `p = (z - 3.0)^2 for z >= 3.5` against the aperiodic
//!    sync pilot at its canonical origin via `64 × 64` local FFT cross-correlation.
//! 2. Runs a separable 2-pass exact **Associative Ornstein-Uhlenbeck (OU) Markov-Field Smoother**
//!    (row-wise then column-wise) using closed-form Gaussian interval composition. High-precision
//!    surviving tiles automatically anchor occluded/flat/noisy tiles with exact posterior variance.
//! 3. Bilinearly interpolates the smooth posterior displacement field `(dx(x, y), dy(x, y))` and
//!    unwarps in a single crisp bilinear pass back to the canonical lattice.

use crate::image::Image;
use crate::v2::carrier::CarrierMode;
use crate::v2::crypto::KEY_LEN;
use crate::v2::fft::{fft_2d, C64};
use crate::v2::oklab::OklabImage;
use crate::v2::sync::{build_downsampled_sync_pilot_at, downsample_box, prepare_sync_highpass};

/// Local FFT window size (in downsampled pixels) per tile.
const LOCAL_FFT: usize = 64;
/// Grid resolution (`6 × 6` overlapping tiles across the texture).
const GRID_N: usize = 6;

/// Exact 1D Gaussian / Ornstein-Uhlenbeck Markov-Field interval (`luma/spatial_field.py`).
/// Represents a left-endpoint likelihood `(precision, info)` plus linear-Gaussian transition
/// `x_r ~ N(slope * x_l + offset, variance)`.
#[derive(Debug, Clone, Copy)]
struct OuInterval {
    precision: f64,
    info: f64,
    slope: f64,
    offset: f64,
    variance: f64,
}

impl OuInterval {
    #[inline]
    fn identity() -> Self {
        Self {
            precision: 0.0,
            info: 0.0,
            slope: 1.0,
            offset: 0.0,
            variance: 0.0,
        }
    }

    #[inline]
    fn observation(value: f64, precision: f64) -> Self {
        let p = precision.max(0.0);
        Self {
            precision: p,
            info: p * value,
            slope: 1.0,
            offset: 0.0,
            variance: 0.0,
        }
    }

    /// Exact Ornstein-Uhlenbeck prior transition over step distance `dist` with correlation length `ell`.
    #[inline]
    fn ou_gap(dist: f64, ell: f64) -> Self {
        let s = (-dist / ell.max(1e-6)).exp();
        let v = (1.0 - s * s).max(1e-9);
        Self {
            precision: 0.0,
            info: 0.0,
            slope: s,
            offset: 0.0,
            variance: v,
        }
    }

    /// Closed-form associative Gaussian elimination of the shared boundary variable (`luma/spatial_field.py`).
    #[inline]
    fn join(l: Self, r: Self) -> Self {
        let d = (1.0 + l.variance * r.precision).max(1e-12);
        let inv_d = 1.0 / d;
        Self {
            precision: l.precision + (l.slope * l.slope * r.precision) * inv_d,
            info: l.info + l.slope * (r.info - r.precision * l.offset) * inv_d,
            slope: (r.slope * l.slope) * inv_d,
            offset: r.offset + r.slope * (l.offset + l.variance * r.info) * inv_d,
            variance: r.variance + (r.slope * r.slope * l.variance) * inv_d,
        }
    }

    /// Forward-push `(p, h)` through transition `(s, o, v)` to obtain the right-endpoint message.
    #[inline]
    fn push_right(self) -> (f64, f64) {
        if self.precision <= 1e-12 {
            return (0.0, 0.0);
        }
        let var_in = 1.0 / self.precision;
        let mean_in = self.info * var_in;
        let var_out = self.slope * self.slope * var_in + self.variance;
        if var_out <= 1e-12 {
            return (0.0, 0.0);
        }
        let p_out = 1.0 / var_out;
        let mean_out = self.slope * mean_in + self.offset;
        (p_out, p_out * mean_out)
    }
}

/// Exact two-pass $O(N)$ Associative Ornstein-Uhlenbeck 1D smoother (`bank()` from `luma/spatial_field.py`).
/// Returns `(posterior_mean, posterior_precision)` at every site, with weak zero-mean prior `prior_p`.
fn ou_smooth_1d(vals: &[f64], precs: &[f64], ell: f64, prior_p: f64) -> (Vec<f64>, Vec<f64>) {
    let n = vals.len();
    if n == 0 {
        return (Vec::new(), Vec::new());
    }
    let gap = OuInterval::ou_gap(1.0, ell);

    // Forward prefix scan (left-to-right)
    let mut fwd_p = vec![0.0f64; n];
    let mut fwd_h = vec![0.0f64; n];
    let mut acc = OuInterval::identity();
    for i in 0..n {
        if i > 0 {
            acc = OuInterval::join(acc, gap);
        }
        let (pr, hr) = acc.push_right();
        fwd_p[i] = pr;
        fwd_h[i] = hr;
        acc = OuInterval::join(acc, OuInterval::observation(vals[i], precs[i]));
    }

    // Backward suffix scan (right-to-left)
    let mut out_m = vec![0.0f64; n];
    let mut out_p = vec![0.0f64; n];
    let mut bwd = OuInterval::identity();
    for i in (0..n).rev() {
        let total_p = prior_p + precs[i] + fwd_p[i] + bwd.precision;
        let total_h = precs[i] * vals[i] + fwd_h[i] + bwd.info;
        out_p[i] = total_p;
        out_m[i] = if total_p > 1e-12 {
            total_h / total_p
        } else {
            0.0
        };
        if i > 0 {
            let obs_i = OuInterval::observation(vals[i], precs[i]);
            bwd = OuInterval::join(gap, OuInterval::join(obs_i, bwd));
        }
    }
    (out_m, out_p)
}

/// Separable 2D Associative Ornstein-Uhlenbeck Markov-Field smoother (rows then columns).
fn ou_smooth_2d(
    vals: &[f64],
    precs: &[f64],
    gn: usize,
    ell: f64,
    prior_p: f64,
) -> (Vec<f64>, Vec<f64>) {
    let mut row_m = vec![0.0f64; gn * gn];
    let mut row_p = vec![0.0f64; gn * gn];
    for r in 0..gn {
        let base = r * gn;
        let (m, p) = ou_smooth_1d(&vals[base..base + gn], &precs[base..base + gn], ell, 0.0);
        row_m[base..base + gn].copy_from_slice(&m);
        row_p[base..base + gn].copy_from_slice(&p);
    }
    let mut out_m = vec![0.0f64; gn * gn];
    let mut out_p = vec![0.0f64; gn * gn];
    let mut col_v = vec![0.0f64; gn];
    let mut col_p = vec![0.0f64; gn];
    for c in 0..gn {
        for r in 0..gn {
            col_v[r] = row_m[r * gn + c];
            col_p[r] = row_p[r * gn + c];
        }
        let (m, p) = ou_smooth_1d(&col_v, &col_p, ell, prior_p);
        for r in 0..gn {
            out_m[r * gn + c] = m[r];
            out_p[r * gn + c] = p[r];
        }
    }
    (out_m, out_p)
}

/// Precomputed `6 × 6` local tile FFTs for fast 32-salt elastic flow estimation.
pub struct ElasticFlowCache {
    pub w: usize,
    pub h: usize,
    pub ds: usize,
    pub mode: CarrierMode,
    pub tile_origins: Vec<(usize, usize)>, // (orig_x, orig_y) in full-res pixels (multiple of stride)
    pub tile_centers: Vec<(f64, f64)>,     // center (cx, cy) in full-res pixels
    pub tile_ffts: Vec<Vec<C64>>,          // 64x64 FFT of each tile's whitened highpass
    pub tile_valid: Vec<bool>,
}

/// Recovered smooth non-rigid elastic displacement field on a `GRID_N × GRID_N` control lattice.
#[derive(Debug, Clone)]
pub struct ElasticFlowEstimate {
    pub grid_n: usize,
    pub centers_x: Vec<f64>,
    pub centers_y: Vec<f64>,
    /// Posterior mean displacement `(dx, dy)` in full-res pixels such that canonical pixel `(x, y)`
    /// samples attacked pixel `(x + dx, y + dy)` during inverse bilinear unwarping.
    pub dx: Vec<f64>,
    pub dy: Vec<f64>,
    pub mean_z: f64,
    pub max_disp_px: f64,
    pub n_locked: usize,
}

impl ElasticFlowCache {
    /// Build `6 × 6` overlapping local `64 × 64` FFT tile cache (`~4 ms` on `1024²`).
    /// Returns `None` if image is flat or smaller than `256 × 256`.
    pub fn build_from_oklab(ok: &OklabImage, rgba: &[u8], mode: CarrierMode) -> Option<Self> {
        let w = ok.w;
        let h = ok.h;
        if w < 256 || h < 256 {
            return None;
        }
        let hp0 = prepare_sync_highpass(ok, rgba, mode)?;
        let stride = mode.stride();
        let max_ds = (stride / 2).max(2);
        let mut ds = 2usize.min(max_ds);
        while (w / ds) > 256 || (h / ds) > 256 {
            if ds * 2 <= max_ds {
                ds *= 2;
            } else {
                break;
            }
        }
        let (dw, dh, hp_ds) = downsample_box(&hp0, w, h, ds);
        if dw < LOCAL_FFT || dh < LOCAL_FFT {
            return None;
        }

        let mut tile_origins = Vec::with_capacity(GRID_N * GRID_N);
        let mut tile_centers = Vec::with_capacity(GRID_N * GRID_N);
        let mut tile_ffts = Vec::with_capacity(GRID_N * GRID_N);
        let mut tile_valid = Vec::with_capacity(GRID_N * GRID_N);

        let max_x = dw - LOCAL_FFT;
        let max_y = dh - LOCAL_FFT;
        let step_stride = (stride / ds).max(1);

        // Precompute 2D Gaussian local aperture (sigma = 16 ds-px) so each tile tracks local
        // non-rigid flow even when a 16-24px Liquify wave curves sharply across the frame.
        let mut win = vec![0.0f64; LOCAL_FFT];
        let half = (LOCAL_FFT as f64 - 1.0) * 0.5;
        let inv_2sig2 = 1.0 / (2.0 * 16.0 * 16.0);
        for i in 0..LOCAL_FFT {
            let d = i as f64 - half;
            win[i] = (-d * d * inv_2sig2).exp();
        }

        for gy in 0..GRID_N {
            let ty_raw = (gy * max_y) / (GRID_N - 1);
            let ty = (ty_raw / step_stride) * step_stride;
            let orig_y = ty * ds;
            let cy = orig_y as f64 + (LOCAL_FFT * ds) as f64 * 0.5;
            for gx in 0..GRID_N {
                let tx_raw = (gx * max_x) / (GRID_N - 1);
                let tx = (tx_raw / step_stride) * step_stride;
                let orig_x = tx * ds;
                let cx = orig_x as f64 + (LOCAL_FFT * ds) as f64 * 0.5;

                let mut buf = vec![C64::new(0.0, 0.0); LOCAL_FFT * LOCAL_FFT];
                let mut e2 = 0.0f64;
                for ly in 0..LOCAL_FFT {
                    let wy = win[ly];
                    let srow = (ty + ly) * dw + tx;
                    let drow = ly * LOCAL_FFT;
                    for lx in 0..LOCAL_FFT {
                        let v = hp_ds[srow + lx] * wy * win[lx];
                        buf[drow + lx] = C64::new(v, 0.0);
                        e2 += v * v;
                    }
                }
                let valid = e2 > 1e-10;
                let fft = if valid {
                    fft_2d(&buf, LOCAL_FFT, LOCAL_FFT, false)
                } else {
                    Vec::new()
                };
                tile_origins.push((orig_x, orig_y));
                tile_centers.push((cx, cy));
                tile_ffts.push(fft);
                tile_valid.push(valid);
            }
        }

        Some(Self {
            w,
            h,
            ds,
            mode,
            tile_origins,
            tile_centers,
            tile_ffts,
            tile_valid,
        })
    }

    /// Estimate the smooth non-rigid elastic displacement field for a single candidate `k_tex`
    /// using local `±28 px` FFT correlation + Luma's 2-pass Associative OU Markov-Field smoother.
    pub fn estimate_flow(&self, k_tex: &[u8; KEY_LEN]) -> ElasticFlowEstimate {
        let n_tiles = GRID_N * GRID_N;
        let mut raw_dx = vec![0.0f64; n_tiles];
        let mut raw_dy = vec![0.0f64; n_tiles];
        let mut precs = vec![0.0f64; n_tiles];
        let mut z_sum = 0.0f64;
        let mut z_cnt = 0usize;
        let mut n_locked = 0usize;

        // Maximum local displacement search radius in downsampled pixels (~28 px full-res)
        let max_shift_ds = (36usize / self.ds).clamp(4, LOCAL_FFT / 2 - 2) as isize;
        let inv_n = 1.0 / ((LOCAL_FFT * LOCAL_FFT) as f64);

        for t in 0..n_tiles {
            if !self.tile_valid[t] {
                continue;
            }
            let (ox, oy) = self.tile_origins[t];
            let pilot_ds = build_downsampled_sync_pilot_at(
                ox,
                oy,
                LOCAL_FFT,
                LOCAL_FFT,
                self.ds,
                k_tex,
                self.mode,
            );
            let mut pbuf = vec![C64::new(0.0, 0.0); LOCAL_FFT * LOCAL_FFT];
            for i in 0..(LOCAL_FFT * LOCAL_FFT) {
                pbuf[i] = C64::new(pilot_ds[i], 0.0);
            }
            let pfft = fft_2d(&pbuf, LOCAL_FFT, LOCAL_FFT, false);
            let mut prod = vec![C64::new(0.0, 0.0); LOCAL_FFT * LOCAL_FFT];
            let tfft = &self.tile_ffts[t];
            for i in 0..(LOCAL_FFT * LOCAL_FFT) {
                // corr(dy, dx) = sum_u tile(u + d) * pilot(u) -> IFFT(FFT(tile) * conj(FFT(pilot)))
                // Peak at (dx, dy) means canonical pilot pixel u lives at attacked pixel u + (dx, dy)!
                prod[i] = tfft[i].c_mul(pfft[i].conj());
            }
            let corr = fft_2d(&prod, LOCAL_FFT, LOCAL_FFT, true);

            // Compute noise std over all shifts in the search box + find peak
            let mut best_v = f64::NEG_INFINITY;
            let mut best_dx = 0isize;
            let mut best_dy = 0isize;
            let mut sum = 0.0f64;
            let mut sum2 = 0.0f64;
            let mut cnt = 0usize;
            for sy in -max_shift_ds..=max_shift_ds {
                let iy = (sy.rem_euclid(LOCAL_FFT as isize)) as usize;
                let row = iy * LOCAL_FFT;
                for sx in -max_shift_ds..=max_shift_ds {
                    let ix = (sx.rem_euclid(LOCAL_FFT as isize)) as usize;
                    let v = corr[row + ix].re * inv_n;
                    sum += v;
                    sum2 += v * v;
                    cnt += 1;
                    if v > best_v {
                        best_v = v;
                        best_dx = sx;
                        best_dy = sy;
                    }
                }
            }
            if cnt < 4 {
                continue;
            }
            let mu = sum / (cnt as f64);
            let var = (sum2 / (cnt as f64) - mu * mu).max(1e-18);
            let z = (best_v - mu) / var.sqrt();
            z_sum += z;
            z_cnt += 1;

            // Sub-pixel parabolic refinement around peak
            let sample_c = |sx: isize, sy: isize| -> f64 {
                let ix = (sx.rem_euclid(LOCAL_FFT as isize)) as usize;
                let iy = (sy.rem_euclid(LOCAL_FFT as isize)) as usize;
                corr[iy * LOCAL_FFT + ix].re * inv_n
            };
            let cx_m = sample_c(best_dx - 1, best_dy);
            let cx_p = sample_c(best_dx + 1, best_dy);
            let denom_x = cx_m - 2.0 * best_v + cx_p;
            let sub_x = if denom_x.abs() > 1e-12 {
                (0.5 * (cx_m - cx_p) / denom_x).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            let cy_m = sample_c(best_dx, best_dy - 1);
            let cy_p = sample_c(best_dx, best_dy + 1);
            let denom_y = cy_m - 2.0 * best_v + cy_p;
            let sub_y = if denom_y.abs() > 1e-12 {
                (0.5 * (cy_m - cy_p) / denom_y).clamp(-0.5, 0.5)
            } else {
                0.0
            };

            let dx_px = (best_dx as f64 + sub_x) * (self.ds as f64);
            let dy_px = (best_dy as f64 + sub_y) * (self.ds as f64);
            raw_dx[t] = dx_px;
            raw_dy[t] = dy_px;

            if z >= 3.5 {
                let excess = z - 3.0;
                precs[t] = excess * excess;
                n_locked += 1;
            }
        }

        // Smooth with Luma's 2-pass Associative OU Markov-Field Smoother (ell = 1.8 grid cells, weak zero prior)
        let (smooth_dx, _) = ou_smooth_2d(&raw_dx, &precs, GRID_N, 1.8, 0.04);
        let (smooth_dy, _) = ou_smooth_2d(&raw_dy, &precs, GRID_N, 1.8, 0.04);

        let mut max_disp = 0.0f64;
        for i in 0..n_tiles {
            let mag = (smooth_dx[i] * smooth_dx[i] + smooth_dy[i] * smooth_dy[i]).sqrt();
            if mag > max_disp {
                max_disp = mag;
            }
        }

        let centers_x: Vec<f64> = (0..GRID_N).map(|gx| self.tile_centers[gx].0).collect();
        let centers_y: Vec<f64> = (0..GRID_N).map(|gy| self.tile_centers[gy * GRID_N].1).collect();

        ElasticFlowEstimate {
            grid_n: GRID_N,
            centers_x,
            centers_y,
            dx: smooth_dx,
            dy: smooth_dy,
            mean_z: if z_cnt > 0 { z_sum / (z_cnt as f64) } else { 0.0 },
            max_disp_px: max_disp,
            n_locked,
        }
    }
}

/// Bilinearly unwarp an image using the recovered smooth `GRID_N × GRID_N` OU elastic flow field.
/// Canonical pixel `(x, y)` samples attacked pixel `(x + dx(x, y), y + dy(x, y))`.
/// Returns an exact clone on empty images or any non-finite flow parameter.
pub fn unwarp_elastic_bilinear(img: &Image, flow: &ElasticFlowEstimate) -> Image {
    let gn = flow.grid_n;
    if img.w == 0
        || img.h == 0
        || gn < 2
        || flow.centers_x.len() != gn
        || flow.centers_y.len() != gn
        || flow.dx.len() != gn * gn
        || flow.dy.len() != gn * gn
        || flow.dx.iter().any(|v| !v.is_finite())
        || flow.dy.iter().any(|v| !v.is_finite())
        || flow.centers_x.iter().any(|v| !v.is_finite())
        || flow.centers_y.iter().any(|v| !v.is_finite())
    {
        return img.clone();
    }

    // Enforce positive-Jacobian monotonicity across adjacent grid nodes so displacement
    // interpolation never folds or inverts coordinates on small (e.g. 256x256) textures.
    let mut safe_dx = flow.dx.clone();
    let mut safe_dy = flow.dy.clone();
    for _ in 0..3 {
        for r in 0..gn {
            for c in 0..(gn - 1) {
                let step_x = (flow.centers_x[c + 1] - flow.centers_x[c]).abs().max(1.0);
                let lim = 0.70 * step_x;
                let a = r * gn + c;
                let b = a + 1;
                let diff = safe_dx[b] - safe_dx[a];
                if diff < -lim {
                    let mid = 0.5 * (safe_dx[a] + safe_dx[b]);
                    safe_dx[a] = mid + 0.5 * lim;
                    safe_dx[b] = mid - 0.5 * lim;
                }
            }
        }
        for c in 0..gn {
            for r in 0..(gn - 1) {
                let step_y = (flow.centers_y[r + 1] - flow.centers_y[r]).abs().max(1.0);
                let lim = 0.70 * step_y;
                let a = r * gn + c;
                let b = (r + 1) * gn + c;
                let diff = safe_dy[b] - safe_dy[a];
                if diff < -lim {
                    let mid = 0.5 * (safe_dy[a] + safe_dy[b]);
                    safe_dy[a] = mid + 0.5 * lim;
                    safe_dy[b] = mid - 0.5 * lim;
                }
            }
        }
    }

    let (w, h) = (img.w, img.h);
    let iw = w as f64;
    let ih = h as f64;
    let mut out = vec![0u8; w * h * 4];

    // Precompute x-interpolation indices & weights
    let mut x_idx = vec![(0usize, 0usize, 0.0f64); w];
    for x in 0..w {
        let xf = x as f64;
        if xf <= flow.centers_x[0] {
            x_idx[x] = (0, 0, 0.0);
        } else if xf >= flow.centers_x[gn - 1] {
            x_idx[x] = (gn - 1, gn - 1, 0.0);
        } else {
            let mut k = 0usize;
            while k + 1 < gn && flow.centers_x[k + 1] < xf {
                k += 1;
            }
            let span = (flow.centers_x[k + 1] - flow.centers_x[k]).max(1e-6);
            let t = ((xf - flow.centers_x[k]) / span).clamp(0.0, 1.0);
            x_idx[x] = (k, k + 1, t);
        }
    }

    for y in 0..h {
        let yf = y as f64;
        let (y0, y1, ty) = if yf <= flow.centers_y[0] {
            (0, 0, 0.0)
        } else if yf >= flow.centers_y[gn - 1] {
            (gn - 1, gn - 1, 0.0)
        } else {
            let mut k = 0usize;
            while k + 1 < gn && flow.centers_y[k + 1] < yf {
                k += 1;
            }
            let span = (flow.centers_y[k + 1] - flow.centers_y[k]).max(1e-6);
            let t = ((yf - flow.centers_y[k]) / span).clamp(0.0, 1.0);
            (k, k + 1, t)
        };

        for x in 0..w {
            let (x0, x1, tx) = x_idx[x];
            let i00 = y0 * gn + x0;
            let i10 = y0 * gn + x1;
            let i01 = y1 * gn + x0;
            let i11 = y1 * gn + x1;

            let dx0 = safe_dx[i00] + (safe_dx[i10] - safe_dx[i00]) * tx;
            let dx1 = safe_dx[i01] + (safe_dx[i11] - safe_dx[i01]) * tx;
            let dx = (dx0 + (dx1 - dx0) * ty).clamp(-48.0, 48.0);

            let dy0 = safe_dy[i00] + (safe_dy[i10] - safe_dy[i00]) * tx;
            let dy1 = safe_dy[i01] + (safe_dy[i11] - safe_dy[i01]) * tx;
            let dy = (dy0 + (dy1 - dy0) * ty).clamp(-48.0, 48.0);

            let sx = x as f64 + dx;
            let sy = y as f64 + dy;
            if !(0.0..=(iw - 1.0)).contains(&sx) || !(0.0..=(ih - 1.0)).contains(&sy) {
                continue;
            }
            let sx0 = sx.floor() as usize;
            let sy0 = sy.floor() as usize;
            let sx1 = (sx0 + 1).min(w - 1);
            let sy1 = (sy0 + 1).min(h - 1);
            let wx = sx - sx0 as f64;
            let wy = sy - sy0 as f64;
            let dst = (y * w + x) * 4;
            for c in 0..4 {
                let p00 = img.rgba[(sy0 * w + sx0) * 4 + c] as f64;
                let p10 = img.rgba[(sy0 * w + sx1) * 4 + c] as f64;
                let p01 = img.rgba[(sy1 * w + sx0) * 4 + c] as f64;
                let p11 = img.rgba[(sy1 * w + sx1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Image::new(w, h, out)
}
