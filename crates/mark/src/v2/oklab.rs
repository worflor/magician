//! Perceptual Oklab color space transforms (Björn Ottosson, 2020), cached 256-entry sRGB LUT,
//! HDR `[0.1%, 99.9%]` Winsorization, dark-luminance JND damping, and 64-bit checked bounds.

use std::sync::OnceLock;

/// Maximum image pixel count accepted by Mark v2 (64M pixels = 8192×8192).
pub const MAX_PIXELS: usize = 64 * 1024 * 1024;

static SRGB_TO_LINEAR_LUT: OnceLock<[f64; 256]> = OnceLock::new();

fn srgb_lut() -> &'static [f64; 256] {
    SRGB_TO_LINEAR_LUT.get_or_init(|| {
        let mut lut = [0.0f64; 256];
        for i in 0..256 {
            let c = (i as f64) / 255.0;
            lut[i] = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
        }
        lut
    })
}

/// Validate image dimensions with checked 64-bit arithmetic to prevent allocation overflows.
pub fn validate_dimensions(w: usize, h: usize, rgba_len: usize) -> Result<usize, String> {
    if w == 0 || h == 0 {
        return Err("image dimensions must be non-zero".into());
    }
    let pixels = w
        .checked_mul(h)
        .ok_or_else(|| format!("image dimensions {w}x{h} overflow usize"))?;
    if pixels > MAX_PIXELS {
        return Err(format!("image pixel count {pixels} exceeds limit {MAX_PIXELS}"));
    }
    let expected = pixels
        .checked_mul(4)
        .ok_or_else(|| "RGBA buffer length overflows usize".to_string())?;
    if rgba_len != expected {
        return Err(format!("RGBA length {rgba_len} does not match {w}x{h}x4 ({expected})"));
    }
    Ok(pixels)
}

#[inline]
pub fn srgb_u8_to_linear(v: u8) -> f64 {
    srgb_lut()[v as usize]
}

#[inline]
pub fn linear_to_srgb_f64(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Convert linear sRGB `[0, 1]^3` to Oklab `(L, a, b)`.
#[inline]
pub fn linear_srgb_to_oklab(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;

    let l_ = l.max(0.0).cbrt();
    let m_ = m.max(0.0).cbrt();
    let s_ = s.max(0.0).cbrt();

    let ok_l = 0.210_454_255_3 * l_ + 0.793_617_785_0 * m_ - 0.004_072_046_8 * s_;
    let ok_a = 1.977_998_495_1 * l_ - 2.428_592_205_0 * m_ + 0.450_593_709_9 * s_;
    let ok_b = 0.025_904_037_1 * l_ + 0.782_771_766_2 * m_ - 0.808_675_766_0 * s_;
    (ok_l, ok_a, ok_b)
}

/// Convert Oklab `(L, a, b)` back to linear sRGB `(r, g, b)`.
#[inline]
pub fn oklab_to_linear_srgb(ok_l: f64, ok_a: f64, ok_b: f64) -> (f64, f64, f64) {
    let l_ = ok_l + 0.396_337_777_4 * ok_a + 0.215_803_757_3 * ok_b;
    let m_ = ok_l - 0.105_561_345_8 * ok_a - 0.063_854_172_8 * ok_b;
    let s_ = ok_l - 0.089_484_177_5 * ok_a - 1.291_485_548_0 * ok_b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s;
    let g = -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s;
    (r, g, b)
}

/// Planar Oklab representation of an RGBA8 image (alpha preserved separately).
pub struct OklabImage {
    pub w: usize,
    pub h: usize,
    pub l: Vec<f64>,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
}

impl OklabImage {
    pub fn from_rgba8(w: usize, h: usize, rgba: &[u8]) -> Result<Self, String> {
        let n = validate_dimensions(w, h, rgba.len())?;
        let lut = srgb_lut();
        let mut px = vec![(0.0, 0.0, 0.0); n];
        resource::par::rows(&mut px, w, |y, row| {
            for (o, p) in row.iter_mut().zip(rgba[y * w * 4..].as_chunks::<4>().0) {
                *o = linear_srgb_to_oklab(lut[p[0] as usize], lut[p[1] as usize], lut[p[2] as usize]);
            }
        });
        let l = px.iter().map(|p| p.0).collect();
        let a = px.iter().map(|p| p.1).collect();
        let b = px.iter().map(|p| p.2).collect();
        Ok(Self { w, h, l, a, b })
    }
}

/// Sanitize and Winsorize floating-point HDR RGB buffers to `[0.1%, 99.9%]` finite percentiles
/// in `O(n)` via `select_nth_unstable_by`, mapping non-finite values to `0.0` without skewing percentiles.
pub fn sanitize_hdr_rgb(rgb: &[f64]) -> Vec<f64> {
    if rgb.is_empty() {
        return Vec::new();
    }
    let mut finite_only: Vec<f64> = rgb.iter().copied().filter(|v| v.is_finite()).collect();
    if finite_only.is_empty() {
        return vec![0.0; rgb.len()];
    }
    let n = finite_only.len();
    let lo_idx = (n as f64 * 0.001) as usize;
    let hi_idx = ((n as f64 * 0.999) as usize).min(n - 1);
    let (_, lo_val, _) = finite_only.select_nth_unstable_by(lo_idx, |x, y| x.total_cmp(y));
    let lo = *lo_val;
    let (_, hi_val, _) = finite_only.select_nth_unstable_by(hi_idx, |x, y| x.total_cmp(y));
    let hi = *hi_val;
    let span = (hi - lo).max(1e-12);
    rgb.iter()
        .map(|&v| {
            if v.is_finite() {
                ((v - lo) / span).clamp(0.0, 1.0)
            } else {
                0.0
            }
        })
        .collect()
}

/// Dark-luminance JND damping factor in `[0.0, 1.0]`.
#[inline]
pub fn dark_luminance_gain(ok_l: f64) -> f64 {
    if !ok_l.is_finite() || ok_l <= 0.04 {
        0.0
    } else if ok_l >= 0.16 {
        1.0
    } else {
        (ok_l - 0.04) / 0.12
    }
}

/// Compute `ΔE_ok` (scaled by 100 so `~1.0` ≈ 1 JND) summary `(mean, p99, max)` between two
/// equal-length RGBA8 buffers using `O(n)` selection for `p99`.
pub fn delta_e_ok_stats(a: &[u8], b: &[u8]) -> (f64, f64, f64) {
    if a.len() != b.len() || !a.len().is_multiple_of(4) || a.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let lut = srgb_lut();
    let n = a.len() / 4;
    let mut diffs = Vec::with_capacity(n);
    let mut sum = 0.0;
    let mut max_de = 0.0f64;
    for i in 0..n {
        let base = i * 4;
        let (l1, a1, b1) = linear_srgb_to_oklab(
            lut[a[base] as usize],
            lut[a[base + 1] as usize],
            lut[a[base + 2] as usize],
        );
        let (l2, a2, b2) = linear_srgb_to_oklab(
            lut[b[base] as usize],
            lut[b[base + 1] as usize],
            lut[b[base + 2] as usize],
        );
        let de = ((l1 - l2).powi(2) + (a1 - a2).powi(2) + (b1 - b2).powi(2)).sqrt() * 100.0;
        sum += de;
        if de > max_de {
            max_de = de;
        }
        diffs.push(de);
    }
    let p99_idx = ((n as f64 * 0.99) as usize).min(n - 1);
    let (_, p99_val, _) = diffs.select_nth_unstable_by(p99_idx, |x, y| x.total_cmp(y));
    (sum / (n as f64), *p99_val, max_de)
}
