//! Pillar 4: Keyed Spectral Band Sentinel (`12-of-24` radial frequency bands across `[0.05, 0.34]`).
//!
//! Even though the full `[0.05, 0.34]` frequency range is public in the open-source repository,
//! the active 12-band subset and per-bin phase signs are keyed by `K_tex`, providing an
//! independent spectral confirmation channel under spatial warps and color grading.

use crate::v2::crypto::{KeyedRng, KEY_LEN};
use crate::v2::fft::{fft_2d, C64};
use crate::v2::oklab::OklabImage;

pub const TOTAL_BANDS: usize = 24;
pub const ACTIVE_BANDS: usize = 12;
pub const FREQ_MIN: f64 = 0.05;
pub const FREQ_MAX: f64 = 0.34;

/// Select a keyed `12-of-24` subset of radial bands and their signs in `{-1.0, +1.0}`.
pub fn select_keyed_bands(k_tex: &[u8; KEY_LEN]) -> ([bool; TOTAL_BANDS], [f64; TOTAL_BANDS]) {
    let mut rng = KeyedRng::new(k_tex, b"pillar4-spectral-bands\0");
    let mut idxs: [usize; TOTAL_BANDS] = [0; TOTAL_BANDS];
    for i in 0..TOTAL_BANDS {
        idxs[i] = i;
    }
    // Fisher-Yates shuffle
    for i in (1..TOTAL_BANDS).rev() {
        let j = rng.next_usize(i + 1);
        idxs.swap(i, j);
    }
    let mut active = [false; TOTAL_BANDS];
    for &idx in &idxs[..ACTIVE_BANDS] {
        active[idx] = true;
    }
    let mut signs = [0.0f64; TOTAL_BANDS];
    for i in 0..TOTAL_BANDS {
        signs[i] = rng.next_sign();
    }
    (active, signs)
}

/// Measure Pillar 4 keyed spectral band sentinel Z-score on an RGBA8 image (uses centered crop
/// up to `256×256` for fast, bounded FFT latency).
pub fn detect_spectral_z(w: usize, h: usize, rgba: &[u8], k_tex: &[u8; KEY_LEN]) -> Result<f64, String> {
    let ok = OklabImage::from_rgba8(w, h, rgba)?;
    let cw = w.min(256);
    let ch = h.min(256);
    if cw < 32 || ch < 32 {
        return Ok(0.0);
    }
    let x0 = (w - cw) / 2;
    let y0 = (h - ch) / 2;
    let mut grid = vec![C64::default(); cw * ch];
    for y in 0..ch {
        for x in 0..cw {
            grid[y * cw + x] = C64::new(ok.l[(y0 + y) * w + (x0 + x)], 0.0);
        }
    }
    let spec = fft_2d(&grid, cw, ch, false);
    let (active, signs) = select_keyed_bands(k_tex);
    let mut rng = KeyedRng::new(k_tex, b"pillar4-bin-signs\0");

    let mut dot = 0.0f64;
    let mut sq = 0.0f64;
    let band_width = (FREQ_MAX - FREQ_MIN) / (TOTAL_BANDS as f64);

    // Inspect upper half-plane (excluding DC) to avoid conjugate duplication
    for v in 0..=(ch / 2) {
        let fv = (v as f64) / (ch as f64);
        for u in 0..cw {
            if v == 0 && u == 0 {
                continue;
            }
            let fu = if u <= cw / 2 {
                (u as f64) / (cw as f64)
            } else {
                ((u as f64) - (cw as f64)) / (cw as f64)
            };
            let rho = (fu * fu + fv * fv).sqrt();
            if !(FREQ_MIN..FREQ_MAX).contains(&rho) {
                continue;
            }
            let b = (((rho - FREQ_MIN) / band_width) as usize).min(TOTAL_BANDS - 1);
            let bin_sign = rng.next_sign();
            if !active[b] {
                continue;
            }
            let val = spec[v * cw + u].re;
            dot += signs[b] * bin_sign * val;
            sq += val * val;
        }
    }
    if sq <= 1e-18 {
        Ok(0.0)
    } else {
        Ok(dot / sq.sqrt())
    }
}
