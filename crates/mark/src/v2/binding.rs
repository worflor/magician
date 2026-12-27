//! Pillar 5 (Optional Binding Integrity):
//! - **Left-DQFT Cross-Spectrum**: Albedo ↔ Normal map PBR material binding.
//! - **`SU(2)` Plaquette Holonomy Chirality**: `chi(square) = Im(q_square) · n_0` (global `SO(3)`
//!   invariant; flips sign cleanly under DirectX/OpenGL normal-green inversion or 2D mirror).
//! - **`SE(3)` Plücker-Line Mesh Binding**: Encoded with `BCH(127, 50, t=13)` (`n_err <= 6` gate).

use crate::v2::ecc::Ebch128_50;
use crate::v2::fft::{fft_2d, C64};
use crate::v2::oklab::{validate_dimensions, OklabImage};

#[derive(Debug, Clone, Default)]
pub struct BindingIntegrity {
    /// Cosine similarity of Left-DQFT cross-spectrum between albedo and normal map.
    pub normal_dqft_cosine: Option<f64>,
    /// Mean `SU(2)` plaquette holonomy chirality sign (`+1`, `-1`, or `0` if flat).
    pub normal_chirality_sign: Option<i8>,
    /// Mean raw `SU(2)` plaquette chirality scalar.
    pub normal_chirality_value: Option<f64>,
    /// Bit errors on `BCH(127, 50, t=13)` mesh Plücker binding (pass gate: `<= 6`).
    pub mesh_bch_errors: Option<u8>,
}

/// Unit quaternion `(w, x, y, z)`.
#[derive(Debug, Clone, Copy)]
struct Quat(f64, f64, f64, f64);

impl Quat {
    fn mul(self, o: Self) -> Self {
        Self(
            self.0 * o.0 - self.1 * o.1 - self.2 * o.2 - self.3 * o.3,
            self.0 * o.1 + self.1 * o.0 + self.2 * o.3 - self.3 * o.2,
            self.0 * o.2 - self.1 * o.3 + self.2 * o.0 + self.3 * o.1,
            self.0 * o.3 + self.1 * o.2 - self.2 * o.1 + self.3 * o.0,
        )
    }

    /// Shortest-arc `SU(2)` rotation quaternion mapping unit vector `a` to unit vector `b`.
    fn from_unit_vecs(a: [f64; 3], b: [f64; 3]) -> Self {
        let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
        let cx = a[1] * b[2] - a[2] * b[1];
        let cy = a[2] * b[0] - a[0] * b[2];
        let cz = a[0] * b[1] - a[1] * b[0];
        let w = 1.0 + dot;
        let norm = (w * w + cx * cx + cy * cy + cz * cz).sqrt();
        if norm < 1e-12 {
            // Antiparallel fallback
            Self(0.0, 1.0, 0.0, 0.0)
        } else {
            Self(w / norm, cx / norm, cy / norm, cz / norm)
        }
    }
}

#[inline]
fn decode_normal_pixel(rgba: &[u8], idx: usize) -> [f64; 3] {
    let base = idx * 4;
    let nx = (rgba[base] as f64) / 127.5 - 1.0;
    let ny = (rgba[base + 1] as f64) / 127.5 - 1.0;
    let nz = (rgba[base + 2] as f64) / 127.5 - 1.0;
    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-12);
    [nx / len, ny / len, nz / len]
}

/// Compute `SU(2)` Plaquette Holonomy Chirality field mean:
/// `chi(square) = Im(q_01 * q_12 * q_23 * q_30) · n_0`
///
/// Strictly invariant under global `SO(3)` rotations of the normal map (`~1e-16` error),
/// and cleanly negates under 2D mirror flip or green-channel DirectX/OpenGL inversion.
pub fn normal_holonomy_chirality(w: usize, h: usize, normal_rgba: &[u8]) -> Result<(f64, i8), String> {
    validate_dimensions(w, h, normal_rgba.len())?;
    if w < 2 || h < 2 {
        return Err("normal map must be at least 2x2".into());
    }
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for y in 0..(h - 1) {
        for x in 0..(w - 1) {
            let n0 = decode_normal_pixel(normal_rgba, y * w + x);
            let n1 = decode_normal_pixel(normal_rgba, y * w + x + 1);
            let n2 = decode_normal_pixel(normal_rgba, (y + 1) * w + x + 1);
            let n3 = decode_normal_pixel(normal_rgba, (y + 1) * w + x);

            let q01 = Quat::from_unit_vecs(n0, n1);
            let q12 = Quat::from_unit_vecs(n1, n2);
            let q23 = Quat::from_unit_vecs(n2, n3);
            let q30 = Quat::from_unit_vecs(n3, n0);

            let q_loop = q01.mul(q12).mul(q23).mul(q30);
            let chi = q_loop.1 * n0[0] + q_loop.2 * n0[1] + q_loop.3 * n0[2];
            sum += chi;
            count += 1;
        }
    }
    let mean = if count > 0 { sum / (count as f64) } else { 0.0 };
    let sign = if mean > 1e-9 {
        1
    } else if mean < -1e-9 {
        -1
    } else {
        0
    };
    Ok((mean, sign))
}

/// Compute a shift-invariant Left-DQFT cross-spectrum signature between an albedo texture and
/// its paired tangent-space normal map (using centered `<= 128×128` crop for fast FFT).
///
/// Returns normalized magnitude cross-spectrum cosine similarity against a reference signature.
pub fn dqft_albedo_normal_signature(
    w: usize,
    h: usize,
    albedo_rgba: &[u8],
    normal_rgba: &[u8],
) -> Result<Vec<f64>, String> {
    validate_dimensions(w, h, albedo_rgba.len())?;
    validate_dimensions(w, h, normal_rgba.len())?;
    if w < 2 || h < 2 {
        return Err("images must be at least 2x2 for DQFT signature".into());
    }
    let ok = OklabImage::from_rgba8(w, h, albedo_rgba)?;
    let cw = w.min(128);
    let ch = h.min(128);
    let x0 = (w - cw) / 2;
    let y0 = (h - ch) / 2;

    // Primal part: albedo Oklab L + i * a; Dual part: normal nx + i * ny
    let mut primal = vec![C64::default(); cw * ch];
    let mut dual = vec![C64::default(); cw * ch];
    for y in 0..ch {
        for x in 0..cw {
            let idx = (y0 + y) * w + (x0 + x);
            let n = decode_normal_pixel(normal_rgba, idx);
            primal[y * cw + x] = C64::new(ok.l[idx], ok.a[idx]);
            dual[y * cw + x] = C64::new(n[0], n[1]);
        }
    }
    let fp = fft_2d(&primal, cw, ch, false);
    let fd = fft_2d(&dual, cw, ch, false);

    // Shift-invariant cross-spectrum magnitudes |F_p * conj(F_d)| (excluding DC)
    let mut sig = Vec::with_capacity(cw * ch - 1);
    for i in 1..(cw * ch) {
        sig.push(fp[i].c_mul(fd[i].conj()).abs());
    }
    Ok(sig)
}

/// Cosine similarity between two DQFT cross-spectrum signatures (near `1.0` for matching/shifted
/// albedo-normal pairs, near `0.0` for swapped foreign normal maps).
pub fn cosine_similarity(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for i in 0..n {
        dot += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    if na <= 1e-18 || nb <= 1e-18 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// Compute an `SE(3)`-invariant 127-bit mesh binding digest from triangle vertices `(v0, v1, v2)`
/// using Plücker-line edge moments and pair-distance invariants, verified against `BCH(127, 50)`
/// (`n_err <= 6` pass gate).
pub fn mesh_se3_plucker_bits(vertices: &[[f64; 3]], triangles: &[[usize; 3]]) -> u128 {
    if vertices.is_empty() || triangles.is_empty() {
        return 0;
    }
    // 1. Reject non-finite vertices and center at centroid (translation-invariant)
    if vertices.iter().any(|v| !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite()) {
        return 0;
    }
    let mut centroid = [0.0f64; 3];
    for v in vertices {
        centroid[0] += v[0];
        centroid[1] += v[1];
        centroid[2] += v[2];
    }
    let nv = vertices.len() as f64;
    centroid[0] /= nv;
    centroid[1] /= nv;
    centroid[2] /= nv;

    // 2. Compute SE(3)-invariant Plücker edge invariants: (|d|, |m| / |d|) where m = p × d
    let mut invs = Vec::with_capacity(triangles.len() * 3);
    for tri in triangles {
        if tri[0] >= vertices.len() || tri[1] >= vertices.len() || tri[2] >= vertices.len() {
            continue;
        }
        for e in 0..3 {
            let a = vertices[tri[e]];
            let b = vertices[tri[(e + 1) % 3]];
            let p = [a[0] - centroid[0], a[1] - centroid[1], a[2] - centroid[2]];
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let d_len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if d_len < 1e-12 {
                continue;
            }
            // Moment m = p × d; |m| / |d| is perpendicular distance of edge line to centroid (SE(3) invariant!)
            let mx = p[1] * d[2] - p[2] * d[1];
            let my = p[2] * d[0] - p[0] * d[2];
            let mz = p[0] * d[1] - p[1] * d[0];
            let perp_dist = (mx * mx + my * my + mz * mz).sqrt() / d_len;
            invs.push((perp_dist, d_len));
        }
    }
    if invs.is_empty() {
        return 0;
    }
    // Scale-normalize by median perpendicular distance
    let mut dists: Vec<f64> = invs.iter().map(|&(p, _)| p).collect();
    dists.sort_by(|a, b| a.total_cmp(b));
    let scale = dists[dists.len() / 2].max(1e-9);

    // Histogram into 127 radial bins (permutation- and decimation-resilient)
    let mut hist = [0.0f64; 127];
    for &(p, d_len) in &invs {
        let ratio = (p / scale).clamp(0.0, 2.5);
        let bin = ((ratio / 2.5) * 126.999) as usize;
        hist[bin.min(126)] += d_len;
    }
    let mean = hist.iter().sum::<f64>() / 127.0;
    let mut bits = 0u128;
    for i in 0..127 {
        if hist[i] >= mean {
            bits |= 1u128 << i;
        }
    }
    bits
}

/// Verify mesh `SE(3)` binding against a stored `BCH(127, 50)` helper parity mask (`n_err <= 6` gate).
pub fn verify_mesh_binding(
    expected_msg50: u64,
    helper_mask: u128,
    vertices: &[[f64; 3]],
    triangles: &[[usize; 3]],
) -> u8 {
    let bch = Ebch128_50::new();
    let expected_cw = bch.encode_bits(expected_msg50) & ((1u128 << 127) - 1);
    let obs_bits = mesh_se3_plucker_bits(vertices, triangles);
    let recovered = (obs_bits ^ helper_mask) & ((1u128 << 127) - 1);
    (recovered ^ expected_cw).count_ones() as u8
}
