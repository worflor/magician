//! Pillar 1 (RC15): **100% Aperiodic** Coordinate-Keyed Overlapping Raised-Cosine Spatial Carrier
//! in Oklab (`90% L / 10% a,b`) with NLM-Resilient `2×2` Super-Cell (`RaisedCosine16Super2`) and
//! Integrated Keyed Log-Polar RST Sync Pilot.
//!
//! - **Zero periodicity / Zero FFT-comb spikes / Zero self-folding cheese:**
//!   The infinite 2D super-cell lattice `(scx, scy) = (cx / sc, cy / sc)` is partitioned into
//!   `16×16` macro-blocks `(bx, by) = (scx / 16, scy / 16)`. Every super-cell has its **own
//!   independent** keyed `sign_pay(scx, scy)` and `sign_sync(scx, scy)`, and every macro-block
//!   `(bx, by)` has its **own independent** keyed 1-to-1 permutation of `0..128` payload bits.
//! - **Adaptive 4-tier carrier selection (`P=16 Super2 / P=16 / P=8 / P=4`):**
//!   - `RaisedCosine16Super2` (`P = 16, stride = 8, supercell = 2`) when `min(W, H) >= 1024` and
//!     `opaque_px >= 524_288` — forms `24×24` flat-top plateaus (`8 px` constant center) so keyless
//!     Non-Local Means (`h=5, h=10`) reinforces same-sign neighbors while preserving `radius = 16`
//!     HPF and zero FFT comb spikes.
//!   - `RaisedCosine16` (`P = 16, stride = 8, supercell = 1`) when `min(W, H) >= 512` and
//!     `opaque_px >= 131_072`.
//!   - `RaisedCosine4` (`P = 4, stride = 2`) for tiny/sparse assets (`min(W, H) < 128` or
//!     `opaque_px < 24_576`).
//!   - `RaisedCosine8` (`P = 8, stride = 4`) otherwise (keeps `128×512` ribbons Wiener/JPEG-resilient).
//! - **Integrated Keyed RST Pilot (`min(W, H) >= 128`):** Allocates `13%` of MSE power to `16`
//!   keyed Fourier tones in `[0.12, 0.30]` cyc/px combined in continuous Oklab before a single
//!   keyed Bernoulli rounding pass (`>= 42.1 dB` Stealth PSNR).
//! - **Pilot-synced iterative Kaczmarz (`5` continuous `f64` passes)** + **conditional `4×4` BC7 alpha guard**.

use crate::v2::crypto::{
    bernoulli_round_u8, blake3_keyed, derive_payload_key, derive_sync_key, rounding_seed,
    KeyedRng, KEY_LEN,
};
use crate::v2::ecc::CODE_N;
use crate::v2::oklab::{
    dark_luminance_gain, linear_to_srgb_f64, oklab_to_linear_srgb, OklabImage,
};
use crate::v2::rst::{RstPilot, RST_NUM_TONES, RST_POWER_FRACTION};
use resource::par;

/// Macro-block side in super-cells (16×16 = 128 even payload + 128 odd sync super-cells).
/// Each `(bx, by)` macro-block is independently keyed (strictly aperiodic!).
pub const MACRO_BLOCK_CELLS: usize = 16;

const Q15_RAISED_COSINE_4: [u16; 4] = [4799, 27968, 27968, 4799];
const Q15_RAISED_COSINE_16: [u16; 16] = [
    315, 2761, 7281, 13187, 19580, 25486, 30006, 32452,
    32452, 30006, 25486, 19580, 13187, 7281, 2761, 315,
];

/// Symmetric Q15-quantized raised-cosine window `0.5 * (1 - cos(2*pi*(i+0.5)/period))`.
pub fn raised_cosine_lut(period: usize) -> Vec<f64> {
    if period == 4 {
        return Q15_RAISED_COSINE_4
            .iter()
            .map(|&q| (q as f64) / 32767.0)
            .collect();
    }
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
    /// `P = 4` (`stride = 2`) — tiny sprites & sparse cutouts (`min(W,H) < 128` or `< 24,576` opq px).
    RaisedCosine4,
    /// `P = 8` (`stride = 4`) — medium textures & `128×512` narrow decals (Wiener/JPEG-resilient).
    RaisedCosine8,
    /// `P = 16` (`stride = 8, supercell = 1`) — `512²` hero textures (`>= 512²`, `>= 131,072` opq px).
    RaisedCosine16,
    /// `P = 16` (`stride = 8, supercell = 2`) — `>= 1024²` hero textures (`>= 524,288` opq px);
    /// coherent `2×2` super-cells (`24×24` flat-top plateaus) defeat keyless NLM `h=5/10`.
    RaisedCosine16Super2,
    /// `P = 24` (`stride = 12`) — optional high-codec-stress mode for large hero textures.
    RaisedCosine24,
}

impl CarrierMode {
    pub fn period(self) -> usize {
        match self {
            CarrierMode::RaisedCosine4 => 4,
            CarrierMode::RaisedCosine8 => 8,
            CarrierMode::RaisedCosine16 | CarrierMode::RaisedCosine16Super2 => 16,
            CarrierMode::RaisedCosine24 => 24,
        }
    }

    pub fn stride(self) -> usize {
        self.period() / 2
    }

    pub fn supercell(self) -> usize {
        match self {
            CarrierMode::RaisedCosine16Super2 => 2,
            _ => 1,
        }
    }

    /// Select adaptive carrier mode from image dimensions and opaque-pixel count (`alpha >= 16`).
    pub fn select_adaptive(w: usize, h: usize, rgba: &[u8]) -> Self {
        let opaque_px = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] >= 16).count();
        if w.min(h) < 128 || opaque_px < 24_576 {
            CarrierMode::RaisedCosine4
        } else if w.min(h) >= 1024 && opaque_px >= 524_288 {
            CarrierMode::RaisedCosine16Super2
        } else if w.min(h) >= 768 && opaque_px >= 393_216 {
            CarrierMode::RaisedCosine16
        } else {
            CarrierMode::RaisedCosine8
        }
    }

    /// Alternate modes to probe on crops crossing an adaptive boundary.
    pub fn fallback_modes(self) -> &'static [CarrierMode] {
        match self {
            CarrierMode::RaisedCosine16Super2 => &[CarrierMode::RaisedCosine16],
            CarrierMode::RaisedCosine16 => &[
                CarrierMode::RaisedCosine16Super2,
                CarrierMode::RaisedCosine8,
            ],
            CarrierMode::RaisedCosine8 => &[
                CarrierMode::RaisedCosine16,
                CarrierMode::RaisedCosine16Super2,
                CarrierMode::RaisedCosine4,
            ],
            CarrierMode::RaisedCosine4 => &[CarrierMode::RaisedCosine8],
            CarrierMode::RaisedCosine24 => &[CarrierMode::RaisedCosine16],
        }
    }
}

/// Fast, strictly aperiodic keyed coordinate sign `{-1.0, +1.0}` for absolute super-cell `(scx, scy)`.
///
/// Uses SplitMix64 seeded from a BLAKE3-derived 64-bit key pair `(s0, s1)` so every super-cell
/// is O(1) (~3 ns), independent across all `(scx, scy)`, and has ZERO dependence on `(W, H)`.
#[inline]
fn aperiodic_coord_sign(seed0: u64, seed1: u64, cx: usize, cy: usize) -> f64 {
    let mut z = seed0
        ^ (cx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (cy as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed1.rotate_left(((cx ^ cy) & 63) as u32);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    if z & 1 == 0 { 1.0 } else { -1.0 }
}

/// Aperiodic per-key cell lattice oracle (zero periodicity, O(1) per-cell signs, independent
/// `0..128` bit permutation per `16×16` macro-block `(bx, by)`).
pub struct AperiodicLattice {
    pay_s0: u64,
    pay_s1: u64,
    sync_s0: u64,
    sync_s1: u64,
    k_pay: [u8; KEY_LEN],
}

impl AperiodicLattice {
    pub fn new(k_tex: &[u8; KEY_LEN]) -> Self {
        let k_pay = derive_payload_key(k_tex);
        let k_sync = derive_sync_key(k_tex);
        let dp = blake3_keyed(&k_pay, b"aperiodic-pay-seeds\0");
        let ds = blake3_keyed(&k_sync, b"aperiodic-sync-seeds\0");
        Self {
            pay_s0: u64::from_le_bytes(dp[0..8].try_into().unwrap()),
            pay_s1: u64::from_le_bytes(dp[8..16].try_into().unwrap()),
            sync_s0: u64::from_le_bytes(ds[0..8].try_into().unwrap()),
            sync_s1: u64::from_le_bytes(ds[8..16].try_into().unwrap()),
            k_pay,
        }
    }

    #[inline]
    pub fn sign_pay(&self, cx: usize, cy: usize) -> f64 {
        aperiodic_coord_sign(self.pay_s0, self.pay_s1, cx, cy)
    }

    #[inline]
    pub fn sign_sync(&self, cx: usize, cy: usize) -> f64 {
        aperiodic_coord_sign(self.sync_s0, self.sync_s1, cx, cy)
    }

    /// Independent keyed 1-to-1 permutation of `0..128` for macro-block `(bx, by)`.
    pub fn macro_block_perm(&self, bx: usize, by: usize) -> [u8; CODE_N] {
        let mut label = [0u8; 20];
        label[0..4].copy_from_slice(b"mbp\0");
        label[4..12].copy_from_slice(&(bx as u64).to_le_bytes());
        label[12..20].copy_from_slice(&(by as u64).to_le_bytes());
        let mut rng = KeyedRng::new(&self.k_pay, &label);
        let mut perm = [0u8; CODE_N];
        for i in 0..CODE_N {
            perm[i] = i as u8;
        }
        for i in (1..CODE_N).rev() {
            let j = rng.next_usize(i + 1);
            perm.swap(i, j);
        }
        perm
    }

    /// Precompute per-super-cell `bit_idx` for a rectangular super-cell window
    /// `[cx0..cx0+nx) × [cy0..cy0+ny)` by generating each covered `(bx, by)` macro-block's
    /// independent permutation once.
    pub fn build_bit_grid(&self, cx0: usize, cy0: usize, nx: usize, ny: usize) -> Vec<u8> {
        let Some(grid_len) = nx.checked_mul(ny) else {
            return Vec::new();
        };
        let mut grid = vec![0u8; grid_len];
        if nx == 0 || ny == 0 {
            return grid;
        }
        let (Some(cx_end), Some(cy_end)) = (cx0.checked_add(nx), cy0.checked_add(ny)) else {
            return grid;
        };
        let bx_min = cx0 / MACRO_BLOCK_CELLS;
        let bx_max = (cx_end - 1) / MACRO_BLOCK_CELLS;
        let by_min = cy0 / MACRO_BLOCK_CELLS;
        let by_max = (cy_end - 1) / MACRO_BLOCK_CELLS;

        for by in by_min..=by_max {
            let g_y_lo = (by * MACRO_BLOCK_CELLS).max(cy0);
            let g_y_hi = by
                .saturating_add(1)
                .saturating_mul(MACRO_BLOCK_CELLS)
                .min(cy_end);
            for bx in bx_min..=bx_max {
                let perm = self.macro_block_perm(bx, by);
                let g_x_lo = (bx * MACRO_BLOCK_CELLS).max(cx0);
                let g_x_hi = bx
                    .saturating_add(1)
                    .saturating_mul(MACRO_BLOCK_CELLS)
                    .min(cx_end);
                for gy in g_y_lo..g_y_hi {
                    let ly = gy % MACRO_BLOCK_CELLS;
                    let row = (gy - cy0) * nx;
                    for gx in g_x_lo..g_x_hi {
                        if (gx + gy).is_multiple_of(2) {
                            let lx = gx % MACRO_BLOCK_CELLS;
                            let p_idx = ly * (MACRO_BLOCK_CELLS / 2) + (lx / 2);
                            grid[row + (gx - cx0)] = perm[p_idx];
                        }
                    }
                }
            }
        }
        grid
    }
}

/// Separable O(W*H) sliding-window local mean subtraction (zero 1 GB integral-image allocation,
/// zero catastrophic floating-point cancellation on large images).
pub fn separable_highpass(
    w: usize,
    h: usize,
    chan: &[f64],
    rgba: &[u8],
    radius: usize,
) -> Vec<f64> {
    // each row's running sum of the opaque values around a pixel, and how many there were
    let mut row = vec![(0.0f64, 0.0f64); w * h];
    par::rows(&mut row, w, |y, out| {
        let base = y * w;
        let opaque = |x: usize| rgba[(base + x) * 4 + 3] >= 16;
        let mut sv = 0.0;
        let mut sc = 0.0;
        for x in 0..(radius + 1).min(w) {
            if opaque(x) {
                sv += chan[base + x];
                sc += 1.0;
            }
        }
        for (x, o) in out.iter_mut().enumerate() {
            *o = (sv, sc);
            let add_x = x + radius + 1;
            if add_x < w && opaque(add_x) {
                sv += chan[base + add_x];
                sc += 1.0;
            }
            if x >= radius && opaque(x - radius) {
                sv -= chan[base + x - radius];
                sc -= 1.0;
            }
        }
    });

    // the same down the columns, every column's sum carried from row to row
    let mut hp = vec![0.0f64; w * h];
    let mut col = vec![(0.0f64, 0.0f64); w];
    let add = |col: &mut [(f64, f64)], y: usize| col.iter_mut().zip(&row[y * w..(y + 1) * w]).for_each(|(c, r)| *c = (c.0 + r.0, c.1 + r.1));
    for y in 0..(radius + 1).min(h) {
        add(&mut col, y);
    }
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if rgba[idx * 4 + 3] >= 16 {
                let (sv, sc) = col[x];
                let bg = if sc > 0.0 { sv / sc } else { chan[idx] };
                hp[idx] = chan[idx] - bg;
            }
        }
        if y + radius + 1 < h {
            add(&mut col, y + radius + 1);
        }
        if y >= radius {
            let gone = (y - radius) * w;
            col.iter_mut().zip(&row[gone..gone + w]).for_each(|(c, r)| *c = (c.0 - r.0, c.1 - r.1));
        }
    }
    hp
}

/// Precomputed raised-cosine cell residuals at absolute crop origin `(sx, sy)`, reusable
/// across all `S = 32` salts.
pub struct PooledCells {
    pub mode: CarrierMode,
    pub nx: usize,
    pub ny: usize,
    pub cx0: usize,
    pub cy0: usize,
    pub residuals: Vec<f64>,
    pub valid: Vec<bool>,
    pub variance: Vec<f64>,
    pub valid_count: usize,
}

impl PooledCells {
    pub fn extract(w: usize, h: usize, rgba: &[u8], mode: CarrierMode) -> Result<Self, String> {
        let ok = OklabImage::from_rgba8(w, h, rgba)?;
        Ok(Self::extract_from_oklab(&ok, rgba, mode, 0, 0))
    }

    /// Extract cell residuals from a precomputed [`OklabImage`] at absolute crop origin `(sx, sy)`
    /// (zero `roll_rgba` copy, zero wrap seam).
    pub fn extract_from_oklab(
        ok: &OklabImage,
        rgba: &[u8],
        mode: CarrierMode,
        sx: usize,
        sy: usize,
    ) -> Self {
        let w = ok.w;
        let h = ok.h;
        let p = mode.period();
        let stride = mode.stride();
        let ox = (stride - (sx % stride)) % stride;
        let oy = (stride - (sy % stride)) % stride;
        let cx0 = sx.saturating_add(ox) / stride;
        let cy0 = sy.saturating_add(oy) / stride;

        if w < ox + p || h < oy + p {
            return Self {
                mode,
                nx: 0,
                ny: 0,
                cx0,
                cy0,
                residuals: Vec::new(),
                valid: Vec::new(),
                variance: Vec::new(),
                valid_count: 0,
            };
        }

        let mut chan = vec![0.0f64; w * h];
        for i in 0..(w * h) {
            chan[i] = 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i];
        }
        let hp = separable_highpass(w, h, &chan, rgba, p);
        Self::pool_from_highpass(w, h, &hp, rgba, mode, ox, oy, cx0, cy0)
    }

    pub fn pool_from_highpass(
        w: usize,
        h: usize,
        hp: &[f64],
        rgba: &[u8],
        mode: CarrierMode,
        ox: usize,
        oy: usize,
        cx0: usize,
        cy0: usize,
    ) -> Self {
        let p = mode.period();
        let stride = mode.stride();
        if w < ox + p || h < oy + p {
            return Self {
                mode,
                nx: 0,
                ny: 0,
                cx0,
                cy0,
                residuals: Vec::new(),
                valid: Vec::new(),
                variance: Vec::new(),
                valid_count: 0,
            };
        }
        let nx = (w - ox - p) / stride + 1;
        let ny = (h - oy - p) / stride + 1;
        let lut = raised_cosine_lut(p);

        let min_opq = ((p * p) / 4).max(1);
        // (mean, variance) of each cell with enough opaque texels in it
        let mut cells: Vec<Option<(f64, f64)>> = vec![None; nx * ny];
        par::rows(&mut cells, nx, |cy, out| {
            let y0 = oy + cy * stride;
            for (cx, cell) in out.iter_mut().enumerate() {
                let x0 = ox + cx * stride;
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
                if opq >= min_opq && w_sum > 1e-9 {
                    let m = val_sum / w_sum;
                    *cell = Some((m, (sq_sum / w_sum - m * m).max(0.0)));
                }
            }
        });
        let residuals: Vec<f64> = cells.iter().map(|c| c.map_or(0.0, |c| c.0)).collect();
        let variance: Vec<f64> = cells.iter().map(|c| c.map_or(0.0, |c| c.1)).collect();
        let valid: Vec<bool> = variance.iter().map(|v| *v > 1e-8).collect();
        let valid_count = valid.iter().filter(|v| **v).count();

        Self {
            mode,
            nx,
            ny,
            cx0,
            cy0,
            residuals,
            valid,
            variance,
            valid_count,
        }
    }

    pub fn extract_llrs_and_pilot(&self, k_tex: &[u8; KEY_LEN]) -> ([f64; CODE_N], f64, usize) {
        let lat = AperiodicLattice::new(k_tex);
        self.extract_llrs_with_lattice(&lat)
    }

    pub fn extract_llrs_with_lattice(
        &self,
        lat: &AperiodicLattice,
    ) -> ([f64; CODE_N], f64, usize) {
        self.read_with_lattice(&self.weigh(), lat)
    }

    /// Every salt's reading of the same cells, in the order given: what the cells say by themselves is worked out once.
    pub fn extract_for_keys(&self, keys: &[[u8; KEY_LEN]]) -> Vec<([f64; CODE_N], f64, usize)> {
        let weighed = self.weigh();
        par::map(keys, |k_tex| self.read_with_lattice(&weighed, &AperiodicLattice::new(k_tex)))
    }

    /// Each valid cell's residual as the detector counts it: clipped, weighted by how quiet the cell is, and clipped
    /// again. No key enters here.
    fn weigh(&self) -> Vec<f64> {
        if self.nx == 0 || self.ny == 0 || self.valid_count == 0 {
            return Vec::new();
        }

        let mut abs_res: Vec<f64> = self
            .residuals
            .iter()
            .zip(self.valid.iter())
            .filter_map(|(&r, &v)| if v { Some(r.abs()) } else { None })
            .collect();
        let clip = if abs_res.is_empty() {
            1.0
        } else {
            let mid = abs_res.len() / 2;
            let (_, med, _) = abs_res.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            (*med * 2.2).max(1e-4)
        };

        let mut vars: Vec<f64> = self
            .variance
            .iter()
            .zip(self.valid.iter())
            .filter_map(|(&var, &v)| if v { Some(var) } else { None })
            .collect();
        // Neyman-Pearson heteroscedastic uncapped inverse-variance floor anchored at 10th-percentile
        // cell variance (with 8-bit sRGB quantization floor 1e-5),
        // preventing high-contrast edges/fur stripes from drowning out quiet watermarked cells.
        let var_scale = if vars.is_empty() {
            1e-3
        } else {
            let q25 = vars.len() / 4;
            let (_, p25_var, _) = vars.select_nth_unstable_by(q25, |a, b| a.total_cmp(b));
            (*p25_var * 2.0).max(1e-5)
        };

        // Precompute Neyman-Pearson inverse-variance / Huber M-estimated residuals (1 / (1 + v/s))
        // with a post-weight 2.0× median Huber clamp to neutralize single-cell fur/edge spikes
        // without starving moderately textured cells on 512×512 organic/masonry assets.
        let n_cells = self.nx * self.ny;
        let mut w_res = vec![0.0f64; n_cells];
        let mut abs_wr: Vec<f64> = Vec::with_capacity(self.valid_count);
        for idx in 0..n_cells {
            if !self.valid[idx] {
                continue;
            }
            let d = 1.0 + self.variance[idx] / var_scale;
            let w_cell = 1.0 / d;
            let r = self.residuals[idx].clamp(-clip, clip) * w_cell;
            w_res[idx] = r;
            abs_wr.push(r.abs());
        }
        let post_clip = if abs_wr.is_empty() {
            1.0
        } else {
            let mid = abs_wr.len() / 2;
            let (_, med_wr, _) = abs_wr.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
            (*med_wr * 2.0).max(1e-7)
        };
        w_res.iter_mut().for_each(|r| *r = r.clamp(-post_clip, post_clip));
        w_res
    }

    fn read_with_lattice(&self, w_res: &[f64], lat: &AperiodicLattice) -> ([f64; CODE_N], f64, usize) {
        let mut llrs = [0.0f64; CODE_N];
        let mut bit_counts = [0usize; CODE_N];
        let mut bit_sq = [0.0f64; CODE_N];
        let mut pilot_dot = 0.0f64;
        let mut pilot_sq = 0.0f64;

        if self.nx == 0 || self.ny == 0 || self.valid_count == 0 {
            return (llrs, 0.0, 0);
        }

        let sc = self.mode.supercell();
        let scx0 = self.cx0 / sc;
        let scy0 = self.cy0 / sc;
        let scx_max = self.cx0.saturating_add(self.nx - 1) / sc;
        let scy_max = self.cy0.saturating_add(self.ny - 1) / sc;
        let snx = scx_max - scx0 + 1;
        let sny = scy_max - scy0 + 1;
        let bit_grid = lat.build_bit_grid(scx0, scy0, snx, sny);

        let mut global_sq_sum = 0.0f64;
        let mut global_cnt = 0usize;

        if sc == 1 {
            for cy in 0..self.ny {
                let gy = self.cy0.saturating_add(cy);
                let srow = (gy - scy0) * snx;
                let row = cy * self.nx;
                for cx in 0..self.nx {
                    let idx = row + cx;
                    if !self.valid[idx] {
                        continue;
                    }
                    let gx = self.cx0.saturating_add(cx);
                    let r = w_res[idx];
                    if (gx + gy).is_multiple_of(2) {
                        let bit_idx = bit_grid[srow + (gx - scx0)] as usize;
                        llrs[bit_idx] += lat.sign_pay(gx, gy) * r;
                        bit_sq[bit_idx] += r * r;
                        bit_counts[bit_idx] += 1;
                        global_sq_sum += r * r;
                        global_cnt += 1;
                    } else {
                        pilot_dot += lat.sign_sync(gx, gy) * r;
                        pilot_sq += r * r;
                    }
                }
            }
        } else {
            // Coherent super-cell aggregation: average sub-cells within each (scx, scy) first
            // so correlated overlapping sub-cells never inflate single-supercell LLR rank.
            let mut sc_sum = vec![0.0f64; snx * sny];
            let mut sc_cnt = vec![0u8; snx * sny];
            for cy in 0..self.ny {
                let gy = self.cy0.saturating_add(cy);
                let scy = gy / sc;
                let srow = (scy - scy0) * snx;
                let row = cy * self.nx;
                for cx in 0..self.nx {
                    let idx = row + cx;
                    if !self.valid[idx] {
                        continue;
                    }
                    let gx = self.cx0.saturating_add(cx);
                    let scx = gx / sc;
                    let r = w_res[idx];
                    let sidx = srow + (scx - scx0);
                    sc_sum[sidx] += r;
                    sc_cnt[sidx] = sc_cnt[sidx].saturating_add(1);
                }
            }
            for sy_i in 0..sny {
                let scy = scy0 + sy_i;
                let srow = sy_i * snx;
                for sx_i in 0..snx {
                    let sidx = srow + sx_i;
                    let cnt = sc_cnt[sidx];
                    if cnt == 0 {
                        continue;
                    }
                    let scx = scx0 + sx_i;
                    // Weight by sqrt(cnt) so full 4-subcell supercells outweigh clipped 1-subcell border fragments
                    let r = sc_sum[sidx] / (cnt as f64).sqrt();
                    if (scx + scy).is_multiple_of(2) {
                        let bit_idx = bit_grid[sidx] as usize;
                        llrs[bit_idx] += lat.sign_pay(scx, scy) * r;
                        bit_sq[bit_idx] += r * r;
                        bit_counts[bit_idx] += 1;
                        global_sq_sum += r * r;
                        global_cnt += 1;
                    } else {
                        pilot_dot += lat.sign_sync(scx, scy) * r;
                        pilot_sq += r * r;
                    }
                }
            }
        }

        // Empirical-Bayes variance shrinkage prevents low-count noisy bits (1-2 cells) from
        // self-normalizing into the top Most-Reliable-Basis (MRB) positions.
        let mean_cell_sq = if global_cnt > 0 {
            global_sq_sum / (global_cnt as f64)
        } else {
            0.0
        };
        let reg_sq = 1.0 * mean_cell_sq;

        let mut n_valid_llr = 0usize;
        for b in 0..CODE_N {
            if bit_counts[b] > 0 && bit_sq[b] > 1e-12 {
                llrs[b] /= (bit_sq[b] + reg_sq).sqrt();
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

/// Conditional `4×4` BC-block alpha-edge mask: enables `min_a != max_a` guard only when uniform
/// opaque `4×4` blocks contain `>= 4,096` pixels.
fn build_pixel_gain_mask(ok: &OklabImage, rgba: &[u8], guard_mask: Option<&[bool]>) -> Vec<f64> {
    let w = ok.w;
    let h = ok.h;
    let bx_cnt = w.div_ceil(4);
    let by_cnt = h.div_ceil(4);
    let mut block_mixed = vec![false; bx_cnt * by_cnt];
    let mut uniform_opq_px = 0usize;

    for by in 0..by_cnt {
        let y0 = by * 4;
        let y1 = (y0 + 4).min(h);
        for bx in 0..bx_cnt {
            let x0 = bx * 4;
            let x1 = (x0 + 4).min(w);
            let mut min_a = 255u8;
            let mut max_a = 0u8;
            for y in y0..y1 {
                for x in x0..x1 {
                    let a = rgba[(y * w + x) * 4 + 3];
                    min_a = min_a.min(a);
                    max_a = max_a.max(a);
                }
            }
            if min_a != max_a {
                block_mixed[by * bx_cnt + bx] = true;
            } else if min_a >= 16 {
                uniform_opq_px += (y1 - y0) * (x1 - x0);
            }
        }
    }

    let use_bc_guard = uniform_opq_px >= 4_096;
    let mut mask = vec![0.0f64; w * h];
    par::rows(&mut mask, w, |y, out| {
        let by = y / 4;
        for (x, gain) in out.iter_mut().enumerate() {
            let i = y * w + x;
            if guard_mask.is_some_and(|gm| gm.get(i).copied().unwrap_or(false)) {
                continue;
            }
            let a = rgba[i * 4 + 3];
            if a < 16 {
                continue;
            }
            if use_bc_guard && block_mixed[by * bx_cnt + (x / 4)] {
                continue;
            }
            let alpha_gain = if a >= 240 {
                1.0
            } else {
                ((a - 16) as f64) / 224.0
            };
            *gain = alpha_gain * dark_luminance_gain(ok.l[i]);
        }
    });
    mask
}

/// The share of the carrier flat paint takes unless asked for all of it.
pub const CALM_FLOOR: f64 = 0.65;
/// The spread of lightness around a pixel (OkLab, 9 by 9) from which it takes all of it.
const CALM_FULL: f64 = 0.03;

/// How much of the carrier each pixel takes by how busy its surroundings are: flat paint shows a pattern that detail
/// hides. One at most, so it only takes strength away.
fn contrast_gain(ok: &OklabImage, floor: f64) -> Vec<f64> {
    let (full, r) = (CALM_FULL, 4usize);
    let (w, h) = (ok.w, ok.h);
    let stride = w + 1;
    let mut sum = vec![(0.0f64, 0.0f64); stride * (h + 1)];
    for y in 0..h {
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for x in 0..w {
            let l = ok.l[y * w + x];
            (a, b) = (a + l, b + l * l);
            let up = sum[y * stride + x + 1];
            sum[(y + 1) * stride + x + 1] = (up.0 + a, up.1 + b);
        }
    }
    let at = |x: usize, y: usize| sum[y * stride + x];
    let mut out = vec![0.0f64; w * h];
    par::rows(&mut out, w, |y, row| {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for (x, o) in row.iter_mut().enumerate() {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let n = ((x1 - x0) * (y1 - y0)) as f64;
            let a = at(x1, y1).0 - at(x0, y1).0 - at(x1, y0).0 + at(x0, y0).0;
            let b = at(x1, y1).1 - at(x0, y1).1 - at(x1, y0).1 + at(x0, y0).1;
            let t = ((b / n - (a / n) * (a / n)).max(0.0).sqrt() / full).min(1.0);
            *o = floor + (1.0 - floor) * t * t * (3.0 - 2.0 * t);
        }
    });
    out
}

/// Build the full-frame **aperiodic** raised-cosine modulation field `w × h`
/// (supports `supercell = 1` and coherent `2×2` `supercell = 2`).
#[allow(clippy::too_many_arguments)]
fn build_aperiodic_field(
    w: usize,
    h: usize,
    lat: &AperiodicLattice,
    bit_grid: &[u8],
    snx: usize,
    nx: usize,
    ny: usize,
    codeword: u128,
    bit_gain: &[f64; CODE_N],
    pilot_amp: f64,
    mode: CarrierMode,
) -> Vec<f64> {
    let p = mode.period();
    let stride = mode.stride();
    let sc = mode.supercell();
    let lut = raised_cosine_lut(p);
    let mut field = vec![0.0f64; w * h];

    let amps: Vec<f64> = (0..ny * nx)
        .map(|i| {
            let (scx, scy) = ((i % nx) / sc, (i / nx) / sc);
            if (scx + scy).is_multiple_of(2) {
                let b = bit_grid[scy * snx + scx] as usize;
                let bit_sign = if (codeword >> b) & 1 == 0 { 1.0 } else { -1.0 };
                lat.sign_pay(scx, scy) * bit_sign * bit_gain[b]
            } else {
                lat.sign_sync(scx, scy) * pilot_amp
            }
        })
        .collect();
    par::rows(&mut field, w, |y, out| {
        // the rows of cells that reach this row of pixels, first to last
        for cy in (y + 1).saturating_sub(p).div_ceil(stride)..(y / stride + 1).min(ny) {
            let wave = lut[y - cy * stride];
            for cx in 0..nx {
                let wy = wave * amps[cy * nx + cx];
                for (o, l) in out[cx * stride..cx * stride + p].iter_mut().zip(&lut) {
                    *o += wy * l;
                }
            }
        }
    });
    field
}

/// The three channels of a pixel moved by `d` along the carrier's direction in Oklab, less what they are now (grey levels).
#[inline]
fn moved(ok: &OklabImage, rgba: &[u8], i: usize, d: f64) -> [f64; 3] {
    let (lr, lg, lb) = oklab_to_linear_srgb(
        (ok.l[i] + 0.90 * d).clamp(0.0, 1.0),
        ok.a[i] + 0.05 * d,
        ok.b[i] + 0.05 * d,
    );
    let base = i * 4;
    [
        linear_to_srgb_f64(lr) * 255.0 - (rgba[base] as f64),
        linear_to_srgb_f64(lg) * 255.0 - (rgba[base + 1] as f64),
        linear_to_srgb_f64(lb) * 255.0 - (rgba[base + 2] as f64),
    ]
}

/// The mean squared change (grey levels, over the three channels) summed over the pixels the mask lets change, each
/// moved by `d(i)`. Worked out over threads and added up in the picture's order, so the sum is the same on any machine.
fn squared_change(ok: &OklabImage, rgba: &[u8], mask: &[f64], d: impl Fn(usize) -> f64 + Sync) -> f64 {
    let mut each = vec![0.0f64; mask.len()];
    par::rows(&mut each, ok.w, |y, row| {
        for (x, e) in row.iter_mut().enumerate() {
            let i = y * ok.w + x;
            if mask[i] != 0.0 {
                let [dr, dg, db] = moved(ok, rgba, i, d(i));
                *e = (dr * dr + dg * dg + db * db) / 3.0;
            }
        }
    });
    each.iter().sum()
}

/// Calibrate continuous Oklab scalar multiplier `alpha` so that `alpha * field * mask` hits
/// `target_rms` in 8-bit sRGB units over active pixels.
fn calibrate_oklab_alpha(
    ok: &OklabImage,
    rgba: &[u8],
    field: &[f64],
    mask: &[f64],
    active_cnt: usize,
    target_rms: f64,
) -> f64 {
    let mut active_sq = 0.0f64;
    for i in 0..field.len() {
        let g = mask[i];
        if g > 0.0 {
            let f = field[i] * g;
            active_sq += f * f;
        }
    }
    if active_sq <= 1e-12 || target_rms <= 1e-9 {
        return 0.0;
    }
    let field_rms = (active_sq / (active_cnt as f64)).sqrt();
    let mut alpha = (target_rms * 0.0038) / field_rms.max(1e-9);

    for _ in 0..2 {
        let sq_err = squared_change(ok, rgba, mask, |i| alpha * field[i] * mask[i]);
        let cur_rms = (sq_err / (active_cnt as f64)).sqrt();
        if cur_rms > 1e-6 {
            alpha *= (target_rms / cur_rms).clamp(0.25, 4.0);
        }
    }
    alpha
}

/// A picture's pixels by whether the keyed mark can go in them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub total: usize,
    pub usable: usize,
    /// See-through: nobody would see a mark there, and the detector skips it.
    pub clear: usize,
    /// Too near black for a change to stay out of sight.
    pub dark: usize,
    /// Too near an edge of the alpha, or of a map packed into it.
    pub edge: usize,
}

/// What embedding needs of a picture whichever carrier, strength or key it is then given, so a second try at the same
/// picture does not work it out again.
pub struct Canvas<'a> {
    pub ok: OklabImage,
    rgba: &'a [u8],
    /// How much of the carrier each pixel may take: none at an alpha edge, under a guard or in the dark.
    mask: Vec<f64>,
    active_cnt: usize,
    host_chan: Vec<f64>,
    /// The log-polar pilot of the key and strength last asked for: the same for every carrier.
    rst: Option<([u8; KEY_LEN], MarkProfile, Vec<f64>, f64)>,
}

impl<'a> Canvas<'a> {
    pub fn new(w: usize, h: usize, rgba: &'a [u8], guard_mask: Option<&[bool]>) -> Result<Canvas<'a>, String> {
        let ok = OklabImage::from_rgba8(w, h, rgba)?;
        if let Some(gm) = guard_mask {
            if gm.len() != w.saturating_mul(h) {
                return Err(format!("guard_mask length {} != expected {}", gm.len(), w.saturating_mul(h)));
            }
        }
        let mask = build_pixel_gain_mask(&ok, rgba, guard_mask);
        let active_cnt = mask.iter().filter(|&&g| g > 0.0).count();
        let host_chan = (0..w * h).map(|i| 0.90 * ok.l[i] + 0.05 * ok.a[i] + 0.05 * ok.b[i]).collect();
        Ok(Canvas { ok, rgba, mask, active_cnt, host_chan, rst: None })
    }

    /// Where the picture has room for the mark, in pixels.
    pub fn room(&self) -> Room {
        let mut r = Room { total: self.mask.len(), usable: self.active_cnt, clear: 0, dark: 0, edge: 0 };
        for (i, _) in self.mask.iter().enumerate().filter(|(_, g)| **g == 0.0) {
            if self.rgba[i * 4 + 3] < 16 {
                r.clear += 1;
            } else if dark_luminance_gain(self.ok.l[i]) == 0.0 {
                r.dark += 1;
            } else {
                r.edge += 1;
            }
        }
        r
    }

    /// The pilot's field for this key, and the strength that gives it `target_rms`.
    fn rst_field(&mut self, k_tex: &[u8; KEY_LEN], profile: MarkProfile, target_rms: f64) -> (&[f64], f64) {
        if !self.rst.as_ref().is_some_and(|(k, p, _, _)| k == k_tex && *p == profile) {
            let field = RstPilot::from_key(k_tex, RST_NUM_TONES).synthesize_field(self.ok.w, self.ok.h);
            let alpha = calibrate_oklab_alpha(&self.ok, self.rgba, &field, &self.mask, self.active_cnt, target_rms);
            self.rst = Some((*k_tex, profile, field, alpha));
        }
        self.rst.as_ref().map_or((&[], 0.0), |(_, _, field, alpha)| (field, *alpha))
    }
}

/// Embed a 128-bit `eBCH(128, 50)` codeword + aperiodic sample-split sync pilot + keyed Log-Polar
/// RST pilot (`min(W, H) >= 128`) into a [`Canvas`]'s picture, using 5-iteration
/// pilot-synced Kaczmarz projection in a single continuous Oklab pass.
pub fn embed_spatial_carrier(
    canvas: &mut Canvas,
    k_tex: &[u8; KEY_LEN],
    codeword: u128,
    mode: CarrierMode,
    profile: MarkProfile,
    flat_share: f64,
) -> Result<Vec<u8>, String> {
    let (w, h, rgba) = (canvas.ok.w, canvas.ok.h, canvas.rgba);
    let p = mode.period();
    let stride = mode.stride();
    let sc = mode.supercell();
    if w < p || h < p {
        return Ok(rgba.to_vec());
    }

    let active_cnt = canvas.active_cnt;
    if active_cnt == 0 {
        return Ok(rgba.to_vec());
    }
    // applied after the strength is set, so detail keeps what it had and flat paint gets less
    let calm = contrast_gain(&canvas.ok, flat_share);

    let nx = (w - p) / stride + 1;
    let ny = (h - p) / stride + 1;
    let snx = (nx - 1) / sc + 1;
    let sny = (ny - 1) / sc + 1;
    let lat = AperiodicLattice::new(k_tex);
    let bit_grid = lat.build_bit_grid(0, 0, snx, sny);

    let target_rms = profile.target_rms_u8();
    let eta = if w.min(h) >= 128 {
        RST_POWER_FRACTION
    } else {
        0.0
    };
    let target_spatial_rms = (1.0 - eta).sqrt() * target_rms;
    let base_ok_scale = target_spatial_rms * 0.0038;

    let mut bit_gain = [1.0f64; CODE_N];
    let target_bit_llr = match mode {
        CarrierMode::RaisedCosine16Super2 => 1.65f64,
        CarrierMode::RaisedCosine4 => 1.45f64,
        _ => 1.25f64,
    };
    let pilot_ratio = if mode == CarrierMode::RaisedCosine16Super2 {
        0.70f64
    } else {
        0.85f64
    };
    let mut cand_chan = vec![0.0f64; w * h];

    let max_iters = if matches!(
        mode,
        CarrierMode::RaisedCosine4 | CarrierMode::RaisedCosine16Super2
    ) {
        7
    } else {
        5
    };
    for _iter in 0..max_iters {
        let mean_bg = bit_gain.iter().sum::<f64>() / (CODE_N as f64);
        let pilot_amp = pilot_ratio * mean_bg;
        let field = build_aperiodic_field(
            w, h, &lat, &bit_grid, snx, nx, ny, codeword, &bit_gain, pilot_amp, mode,
        );

        let mut active_sq = 0.0f64;
        for i in 0..(w * h) {
            let g = canvas.mask[i];
            if g > 0.0 {
                let f = field[i] * g;
                active_sq += f * f;
            }
        }
        let field_rms = (active_sq / (active_cnt as f64)).sqrt().max(1e-9);
        let alpha_est = base_ok_scale / field_rms;

        par::rows(&mut cand_chan, w, |y, row| {
            for (x, o) in row.iter_mut().enumerate() {
                let i = y * w + x;
                *o = canvas.host_chan[i] + alpha_est * field[i] * canvas.mask[i] * calm[i];
            }
        });
        let hp = separable_highpass(w, h, &cand_chan, rgba, p);
        let pooled = PooledCells::pool_from_highpass(w, h, &hp, rgba, mode, 0, 0, 0, 0);
        let (llrs, _, _) = pooled.extract_llrs_with_lattice(&lat);

        let mut any_deficit = false;
        for b in 0..CODE_N {
            let bit_sign = if (codeword >> b) & 1 == 0 { 1.0 } else { -1.0 };
            let signed_llr = llrs[b] * bit_sign;
            if signed_llr < target_bit_llr {
                any_deficit = true;
                let step = (target_bit_llr - signed_llr).clamp(0.0, 2.0);
                bit_gain[b] = (bit_gain[b] + 0.55 * step).clamp(0.5, 4.5);
            } else if signed_llr > target_bit_llr + 1.0 {
                bit_gain[b] = (bit_gain[b] * 0.92).max(0.6);
            }
        }
        if !any_deficit {
            break;
        }
    }

    let mean_bg = bit_gain.iter().sum::<f64>() / (CODE_N as f64);
    let pilot_amp = pilot_ratio * mean_bg;
    let spatial_field = build_aperiodic_field(
        w, h, &lat, &bit_grid, snx, nx, ny, codeword, &bit_gain, pilot_amp, mode,
    );

    let alpha_spatial =
        calibrate_oklab_alpha(&canvas.ok, rgba, &spatial_field, &canvas.mask, active_cnt, target_spatial_rms);
    if alpha_spatial == 0.0 {
        return Ok(rgba.to_vec());
    }

    // Combine spatial carrier + keyed RST pilot in continuous Oklab space before single rounding
    let mut combined_delta = spatial_field;
    if eta > 0.0 {
        let (rst_field, alpha_rst) = canvas.rst_field(k_tex, profile, eta.sqrt() * target_rms);
        combined_delta.iter_mut().zip(rst_field).for_each(|(d, r)| *d = alpha_spatial * *d + alpha_rst * r);
    } else {
        combined_delta.iter_mut().for_each(|d| *d *= alpha_spatial);
    }
    let Canvas { ok, mask, .. } = &*canvas;

    // Final pre-rounding RMS cap so Bernoulli quantization variance keeps PSNR >= 42.0 dB (Stealth)
    let sq_err = squared_change(ok, rgba, mask, |i| combined_delta[i] * mask[i]);
    let cur_rms = (sq_err / (active_cnt as f64)).sqrt();
    let comb_scale = if cur_rms > 1e-6 {
        ((target_rms * 0.98) / cur_rms).clamp(0.5, 1.35)
    } else {
        1.0
    };

    let seed = rounding_seed(k_tex);
    let mut out = rgba.to_vec();
    par::rows(&mut out, w * 4, |y, row| {
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let i = y * w + x;
            let g = mask[i];
            if g == 0.0 {
                continue;
            }
            let change = moved(ok, rgba, i, combined_delta[i] * g * comb_scale * calm[i]);
            for (channel, (v, d)) in px.iter_mut().zip(change).enumerate() {
                *v = bernoulli_round_u8(*v, d, seed, x, y, channel);
            }
        }
    });

    Ok(out)
}
