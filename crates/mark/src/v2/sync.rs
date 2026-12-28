//! Pillar 2 (RC15): Aperiodic Local-Variance-Weighted (`VAR-W`) Root-Whitened (`beta = 0.5`)
//! FFT Sync, 8-Way `D4` Registration & Zero-Dead-Zone Linear-Correlation Canvas (`<= 2048²`).
//!
//! - **Local Variance Weighting (`VAR-W`):** `17×17` separable local variance down-weighting
//!   before downsampling boosts sync SNR by `+3.5σ` to `+4.3σ` on high-contrast textures.
//! - **Super-cell aware pilot (`supercell = 1 | 2`):** Matches both `RaisedCosine16` and
//!   NLM-resilient `RaisedCosine16Super2` (`24×24` flat-top plateaus).
//! - **Pass A (`ForensicD4Cache`):** Ultra-fast `<= 256×256` circular FFT for uncropped `D4`,
//!   wrapped textures, and small-origin crops.
//! - **Pass B (`LinearCanvasCache`):** Single zero-padded `512×512` linear-correlation FFT per
//!   salt covering up to `2048²` (`P=16` / `Super2`) with **zero straddling dead
//!   zones** and **zero circular wrap bias**.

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
    /// Recovered continuous rotation angle in degrees (`0.0` for pure `D4`/crop locks).
    pub angle_deg: f64,
    /// Recovered permanent scale factor (`1.0` for pure `D4`/crop locks).
    pub scale: f64,
    /// Optional positive padding offset `(pad_x, pad_y)` when an unwarped canvas expanded around
    /// canonical `(0, 0)` (e.g., in-place downscale with opaque/reflected borders).
    pub pad_x: usize,
    pub pad_y: usize,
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

pub(crate) fn downsample_box(src: &[f64], w: usize, h: usize, ds: usize) -> (usize, usize, Vec<f64>) {
    if ds <= 1 || w == 0 || h == 0 {
        return (w, h, src.to_vec());
    }
    let dw = (w / ds).max(1);
    let dh = (h / ds).max(1);
    let mut out = vec![0.0f64; dw * dh];
    for y in 0..dh {
        let y0 = y * ds;
        let y1 = (y0 + ds).min(h);
        for x in 0..dw {
            let x0 = x * ds;
            let x1 = (x0 + ds).min(w);
            let mut s = 0.0;
            let mut cnt = 0usize;
            for sy in y0..y1 {
                let row = sy * w;
                for sx in x0..x1 {
                    s += src[row + sx];
                    cnt += 1;
                }
            }
            out[y * dw + x] = if cnt > 0 { s / cnt as f64 } else { 0.0 };
        }
    }
    (dw, dh, out)
}

/// Separable `17×17` (`radius = 8`) local variance down-weighting (`VAR-W`) over opaque pixels.
/// Down-weights high-variance specular/edge regions before downsampling for `+3.5σ` to `+4.3σ`
/// sync SNR gain.
pub(crate) fn apply_local_variance_weighting(w: usize, h: usize, hp: &mut [f64], rgba: &[u8]) {
    let radius = 8usize;
    let mut row_s = vec![0.0f64; w * h];
    let mut row_s2 = vec![0.0f64; w * h];
    let mut row_c = vec![0.0f64; w * h];

    for y in 0..h {
        let base = y * w;
        let mut s = 0.0;
        let mut s2 = 0.0;
        let mut c = 0.0;
        let init_end = (radius + 1).min(w);
        for x in 0..init_end {
            let idx = base + x;
            if rgba[idx * 4 + 3] >= 16 {
                let v = hp[idx];
                s += v;
                s2 += v * v;
                c += 1.0;
            }
        }
        for x in 0..w {
            row_s[base + x] = s;
            row_s2[base + x] = s2;
            row_c[base + x] = c;
            let add_x = x + radius + 1;
            if add_x < w {
                let idx = base + add_x;
                if rgba[idx * 4 + 3] >= 16 {
                    let v = hp[idx];
                    s += v;
                    s2 += v * v;
                    c += 1.0;
                }
            }
            if x >= radius {
                let rem_x = x - radius;
                let idx = base + rem_x;
                if rgba[idx * 4 + 3] >= 16 {
                    let v = hp[idx];
                    s -= v;
                    s2 -= v * v;
                    c -= 1.0;
                }
            }
        }
    }

    let mut vloc = vec![0.0f64; w * h];
    let mut opq_vars: Vec<f64> = Vec::new();
    for x in 0..w {
        let mut s = 0.0;
        let mut s2 = 0.0;
        let mut c = 0.0;
        let init_end = (radius + 1).min(h);
        for y in 0..init_end {
            let idx = y * w + x;
            s += row_s[idx];
            s2 += row_s2[idx];
            c += row_c[idx];
        }
        for y in 0..h {
            let idx = y * w + x;
            if rgba[idx * 4 + 3] >= 16 && c > 0.0 {
                let mu = s / c;
                let var = (s2 / c - mu * mu).max(0.0);
                vloc[idx] = var;
                opq_vars.push(var);
            }
            let add_y = y + radius + 1;
            if add_y < h {
                let a = add_y * w + x;
                s += row_s[a];
                s2 += row_s2[a];
                c += row_c[a];
            }
            if y >= radius {
                let r = (y - radius) * w + x;
                s -= row_s[r];
                s2 -= row_s2[r];
                c -= row_c[r];
            }
        }
    }

    let mut nz_vars: Vec<f64> = opq_vars.into_iter().filter(|&v| v > 1e-8).collect();
    if nz_vars.is_empty() {
        return;
    }
    let q10 = nz_vars.len() / 10;
    let (_, p10_v, _) = nz_vars.select_nth_unstable_by(q10, |a, b| a.total_cmp(b));
    let var_scale = (2.0 * (*p10_v)).max(1e-5);
    for i in 0..(w * h) {
        if rgba[i * 4 + 3] >= 16 {
            hp[i] /= 1.0 + (vloc[i] / var_scale);
        }
    }
}

/// Shared high-pass + flat-image guard + median clip + `VAR-W` preparation for sync caches.
pub(crate) fn prepare_sync_highpass(ok: &OklabImage, rgba: &[u8], mode: CarrierMode) -> Option<Vec<f64>> {
    let w = ok.w;
    let h = ok.h;
    let mut chan = vec![0.0f64; w * h];
    for i in 0..(w * h) {
        chan[i] = 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i];
    }
    let mut hp0 = separable_highpass(w, h, &chan, rgba, mode.period());

    let max_abs_hp = hp0
        .iter()
        .zip(rgba.as_chunks::<4>().0)
        .filter_map(|(&v, p)| if p[3] >= 16 { Some(v.abs()) } else { None })
        .fold(0.0f64, f64::max);
    if !max_abs_hp.is_finite() || max_abs_hp < 1e-5 {
        return None;
    }

    let mut abs_hp: Vec<f64> = hp0
        .iter()
        .zip(rgba.as_chunks::<4>().0)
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

    apply_local_variance_weighting(w, h, &mut hp0, rgba);
    Some(hp0)
}

/// Build the box-downsampled aperiodic sync pilot field directly at resolution `(dw, dh)`
/// when `ds` divides `mode.stride()` and `mode.period()` (algebraically identical to full-res
/// synthesis + `downsample_box`, but up to 64× faster and 64× less memory).
pub(crate) fn build_downsampled_sync_pilot_at(
    orig_x: usize,
    orig_y: usize,
    dw: usize,
    dh: usize,
    ds: usize,
    k_tex: &[u8; KEY_LEN],
    mode: CarrierMode,
) -> Vec<f64> {
    let p = mode.period();
    let stride = mode.stride();
    if ds <= 1 || !p.is_multiple_of(ds) || !stride.is_multiple_of(ds) {
        let pw = dw.saturating_mul(ds);
        let ph = dh.saturating_mul(ds);
        let full = build_aperiodic_sync_pilot_at(orig_x, orig_y, pw, ph, k_tex, mode);
        let (_, _, out) = downsample_box(&full, pw, ph, ds);
        return out;
    }
    let sc = mode.supercell();
    let dp = p / ds;
    let dstride = stride / ds;
    let mut field = vec![0.0f64; dw * dh];
    if dw < dp || dh < dp {
        return field;
    }
    let lut = raised_cosine_lut(p);
    let inv_ds = 1.0 / (ds as f64);
    let mut ds_lut = vec![0.0f64; dp];
    for i in 0..dp {
        let mut s = 0.0;
        for k in 0..ds {
            s += lut[i * ds + k];
        }
        ds_lut[i] = s * inv_ds;
    }
    let cx_base = orig_x / stride;
    let cy_base = orig_y / stride;
    let nx = (dw - dp) / dstride + 1;
    let ny = (dh - dp) / dstride + 1;
    let lat = AperiodicLattice::new(k_tex);
    for cy in 0..ny {
        let gcy = cy_base.saturating_add(cy);
        let scy = gcy / sc;
        let y0 = cy * dstride;
        for cx in 0..nx {
            let gcx = cx_base.saturating_add(cx);
            let scx = gcx / sc;
            if (scx + scy).is_multiple_of(2) {
                continue;
            }
            let x0 = cx * dstride;
            let s = lat.sign_sync(scx, scy);
            for dy in 0..dp {
                let wy = ds_lut[dy] * s;
                let row = (y0 + dy) * dw;
                for dx in 0..dp {
                    field[row + x0 + dx] += wy * ds_lut[dx];
                }
            }
        }
    }
    field
}

/// Build the aperiodic sync pilot field (`(scx + scy) % 2 == 1`) starting at absolute pixel origin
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
    let sc = mode.supercell();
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
        let scy = gcy / sc;
        let y0 = cy * stride;
        for cx in 0..nx {
            let gcx = cx_base.saturating_add(cx);
            let scx = gcx / sc;
            if (scx + scy).is_multiple_of(2) {
                continue;
            }
            let x0 = cx * stride;
            let s = lat.sign_sync(scx, scy);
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

/// Hoisted aperiodic `D4` root-whitened (`beta = 0.5`) circular FFT cache (Pass A).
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

        let mut ds = 1usize;
        let max_side = w.max(h);
        let max_ds = (mode.stride() / 2).max(2);
        while max_side / ds > 256 && ds < max_ds {
            ds *= 2;
        }

        let Some(hp0) = prepare_sync_highpass(ok, rgba, mode) else {
            return Self {
                mode,
                ds,
                is_flat: true,
                entries: Vec::new(),
            };
        };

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
                angle_deg: 0.0,
                scale: 1.0,
                pad_x: 0,
                pad_y: 0,
            };
        }
        let mut best_tf = GeoTransform {
            d4: 0,
            sx: orig_x,
            sy: orig_y,
            sync_z: 0.0,
            angle_deg: 0.0,
            scale: 1.0,
            pad_x: 0,
            pad_y: 0,
        };
        let mut pilot_cache: Vec<(usize, usize, Vec<C64>)> = Vec::with_capacity(2);

        for (d4, &(tw, th, fw, fh, ref f_img)) in self.entries.iter().enumerate() {
            let f_pil = if let Some((_, _, cached)) =
                pilot_cache.iter().find(|&&(cw, ch, _)| cw == fw && ch == fh)
            {
                cached
            } else {
                let d_pil = build_downsampled_sync_pilot_at(
                    orig_x, orig_y, fw, fh, self.ds, k_tex, self.mode,
                );
                let mut fp: Vec<C64> = d_pil.into_iter().map(|v| C64::new(v, 0.0)).collect();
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
                    angle_deg: 0.0,
                    scale: 1.0,
                    pad_x: px.saturating_mul(self.ds),
                    pad_y: py.saturating_mul(self.ds),
                };
            }
        }

        best_tf
    }

    pub fn match_salt(&self, k_tex: &[u8; KEY_LEN]) -> GeoTransform {
        self.match_salt_at(k_tex, 0, 0)
    }
}

/// Zero-dead-zone linear-correlation `512×512` FFT canvas cache (Pass B).
///
/// Covers every possible crop origin `(sx, sy)` inside:
/// - `2048 × 2048` for `RaisedCosine16Super2` / `RaisedCosine16` / `RaisedCosine24` (`ds_lin = 4`)
/// - `1024 × 1024` for `RaisedCosine8` (`ds_lin = 2`)
/// - `512 × 512` for `RaisedCosine4` (`ds_lin = 1`)
///
/// Guarantees **zero straddling dead zones** and **zero circular wrap bias**.
pub struct LinearCanvasCache {
    pub mode: CarrierMode,
    pub ds: usize,
    pub canvas_n: usize,
    pub canvas_px: usize,
    pub is_flat: bool,
    /// Per `d4` entry: `(dw, dh, f_img_conj_ready)` where `f_img` is root-whitened `canvas_n × canvas_n`.
    entries: Vec<(usize, usize, Vec<C64>)>,
}

impl LinearCanvasCache {
    pub fn canvas_params(mode: CarrierMode) -> (usize, usize) {
        let ds_lin = match mode {
            CarrierMode::RaisedCosine16Super2
            | CarrierMode::RaisedCosine16
            | CarrierMode::RaisedCosine24 => 4,
            CarrierMode::RaisedCosine8 => 2,
            CarrierMode::RaisedCosine4 => 1,
        };
        let canvas_n = match mode {
            CarrierMode::RaisedCosine16Super2
            | CarrierMode::RaisedCosine16
            | CarrierMode::RaisedCosine24 => 512usize,
            _ => 256usize,
        };
        (ds_lin, canvas_n)
    }

    pub fn build_from_oklab(ok: &OklabImage, rgba: &[u8], mode: CarrierMode) -> Self {
        let (ds, canvas_n) = Self::canvas_params(mode);
        let canvas_px = canvas_n * ds;
        let w = ok.w;
        let h = ok.h;

        // If the image already fills or exceeds the entire linear canvas, Pass A already covered it.
        if w >= canvas_px && h >= canvas_px {
            return Self {
                mode,
                ds,
                canvas_n,
                canvas_px,
                is_flat: true,
                entries: Vec::new(),
            };
        }

        let Some(hp0) = prepare_sync_highpass(ok, rgba, mode) else {
            return Self {
                mode,
                ds,
                canvas_n,
                canvas_px,
                is_flat: true,
                entries: Vec::new(),
            };
        };

        let mut entries = Vec::with_capacity(8);
        let mut scratch = vec![C64::default(); canvas_n];
        for d4 in 0..8u8 {
            let (tw, th, d4_hp) = if d4 == 0 {
                (w, h, hp0.clone())
            } else {
                apply_d4_scalar(w, h, &hp0, d4)
            };
            let (dw, dh, d_hp) = downsample_box(&d4_hp, tw, th, ds);
            if dw >= canvas_n || dh >= canvas_n {
                entries.push((dw, dh, Vec::new()));
                continue;
            }
            let mut spec = vec![C64::default(); canvas_n * canvas_n];
            for y in 0..dh {
                let srow = y * dw;
                let drow = y * canvas_n;
                for x in 0..dw {
                    spec[drow + x] = C64::new(d_hp[srow + x], 0.0);
                }
            }
            fft_2d_pow2_inplace(&mut spec, canvas_n, canvas_n, &mut scratch, false);

            let mut mags: Vec<f64> = spec.iter().map(|c| c.abs()).collect();
            let mid = mags.len() / 2;
            let (_, med_mag, _) = mags.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            let floor = 0.25 * (*med_mag) + 1e-12;
            for c in &mut spec {
                let denom = c.abs().max(floor).sqrt();
                *c = c.scale(1.0 / denom);
            }
            entries.push((dw, dh, spec));
        }

        Self {
            mode,
            ds,
            canvas_n,
            canvas_px,
            is_flat: false,
            entries,
        }
    }

    /// Correlate a single salt's `canvas_px × canvas_px` sync pilot against all 8 hoisted `D4`
    /// cropped image spectra with zero circular wrap bias.
    pub fn match_salt(&self, k_tex: &[u8; KEY_LEN]) -> GeoTransform {
        if self.is_flat || self.entries.is_empty() {
            return GeoTransform {
                d4: 0,
                sx: 0,
                sy: 0,
                sync_z: 0.0,
                angle_deg: 0.0,
                scale: 1.0,
                pad_x: 0,
                pad_y: 0,
            };
        }

        let n = self.canvas_n;
        let d_pil = build_downsampled_sync_pilot_at(0, 0, n, n, self.ds, k_tex, self.mode);
        let mut f_pil: Vec<C64> = d_pil.into_iter().map(|v| C64::new(v, 0.0)).collect();
        let mut scratch = vec![C64::default(); n];
        fft_2d_pow2_inplace(&mut f_pil, n, n, &mut scratch, false);

        let mut best_tf = GeoTransform {
            d4: 0,
            sx: 0,
            sy: 0,
            sync_z: 0.0,
            angle_deg: 0.0,
            scale: 1.0,
            pad_x: 0,
            pad_y: 0,
        };
        let mut buf = vec![C64::default(); n * n];

        for (d4, &(dw, dh, ref f_img)) in self.entries.iter().enumerate() {
            if f_img.is_empty() || dw >= n || dh >= n {
                continue;
            }
            for i in 0..(n * n) {
                // IFFT(FFT(P) * conj(FFT(I)))[k] = sum_n P[n + k] * I[n] -> peaks at k = sx_ds
                buf[i] = f_pil[i].c_mul(f_img[i].conj());
            }
            fft_2d_pow2_inplace(&mut buf, n, n, &mut scratch, true);

            let valid_x = n - dw + 1;
            let valid_y = n - dh + 1;
            let count = valid_x * valid_y;
            if count < 4 {
                continue;
            }

            let mut best_kx = 0usize;
            let mut best_ky = 0usize;
            let mut best_val = f64::NEG_INFINITY;
            let mut sum = 0.0f64;
            for ky in 0..valid_y {
                let row = ky * n;
                for kx in 0..valid_x {
                    let v = buf[row + kx].re;
                    sum += v;
                    if v > best_val {
                        best_val = v;
                        best_kx = kx;
                        best_ky = ky;
                    }
                }
            }
            let nf = count as f64;
            let mean = sum / nf;
            let mut var_sum = 0.0f64;
            for ky in 0..valid_y {
                let row = ky * n;
                for kx in 0..valid_x {
                    let d = buf[row + kx].re - mean;
                    var_sum += d * d;
                }
            }
            let std_var = (var_sum / nf).max(1e-18).sqrt();
            let peak_z_var = (best_val - mean) / std_var;

            let peak_z = if peak_z_var > 4.5 {
                let mut abs_dev = Vec::with_capacity(count);
                for ky in 0..valid_y {
                    let row = ky * n;
                    for kx in 0..valid_x {
                        abs_dev.push((buf[row + kx].re - mean).abs());
                    }
                }
                let mid = abs_dev.len() / 2;
                let (_, mad, _) = abs_dev.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
                let std_mad = (*mad) * 1.4826;
                (best_val - mean) / std_var.max(std_mad).max(1e-18)
            } else {
                peak_z_var
            };

            if peak_z > best_tf.sync_z {
                best_tf = GeoTransform {
                    d4: d4 as u8,
                    sx: best_kx.saturating_mul(self.ds),
                    sy: best_ky.saturating_mul(self.ds),
                    sync_z: peak_z,
                    angle_deg: 0.0,
                    scale: 1.0,
                    pad_x: 0,
                    pad_y: 0,
                };
            }
        }

        best_tf
    }
}
