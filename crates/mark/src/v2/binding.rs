//! Optional Binding Integrity (decoupled from attribution in `MarkReport::binding_integrity`):
//! - **Left-DQFT Cross-Spectrum**: Albedo ↔ Normal map PBR material binding.
//! - **`SU(2)` Plaquette Holonomy Chirality**: `chi(square) = Im(q_square) · n_0` (global `SO(3)`
//!   invariant; flips sign cleanly under DirectX/OpenGL normal-green inversion or 2D mirror).
//! - **`SE(3)` Plücker-Line Mesh Binding**: Hamming-error check against `BCH(127, 50)` codeword
//!   for a known `expected_msg50` (`n_err <= 6` pass gate).

use crate::v2::ecc::Ebch128_50;
use crate::v2::fft::{fft_2d, C64};
use crate::v2::oklab::validate_dimensions;

#[derive(Debug, Clone, Default)]
pub struct BindingIntegrity {
    /// Cosine similarity of Left-DQFT cross-spectrum between albedo and normal map (when reference provided).
    pub normal_dqft_cosine: Option<f64>,
    /// Mean `SU(2)` plaquette holonomy chirality sign (`+1`, `-1`, or `0` if flat).
    pub normal_chirality_sign: Option<i8>,
    /// Mean raw `SU(2)` plaquette chirality scalar.
    pub normal_chirality_value: Option<f64>,
    /// Hamming bit errors against `BCH(127, 50)` codeword for a known message (pass gate: `<= 6`).
    pub mesh_bch_errors: Option<u8>,
}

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

    /// Shortest-arc `SU(2)` rotation quaternion mapping unit vector `a` to unit vector `b`,
    /// with a proper orthogonal-axis fallback when `a` and `b` are antiparallel.
    fn from_unit_vecs(a: [f64; 3], b: [f64; 3]) -> Self {
        let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0);
        let cx = a[1] * b[2] - a[2] * b[1];
        let cy = a[2] * b[0] - a[0] * b[2];
        let cz = a[0] * b[1] - a[1] * b[0];
        let w = 1.0 + dot;
        let norm = (w * w + cx * cx + cy * cy + cz * cz).sqrt();
        if norm < 1e-12 {
            // Pick an axis strictly orthogonal to `a`
            let ref_axis = if a[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let ox = a[1] * ref_axis[2] - a[2] * ref_axis[1];
            let oy = a[2] * ref_axis[0] - a[0] * ref_axis[2];
            let oz = a[0] * ref_axis[1] - a[1] * ref_axis[0];
            let olen = (ox * ox + oy * oy + oz * oz).sqrt().max(1e-12);
            Self(0.0, ox / olen, oy / olen, oz / olen)
        } else {
            Self(w / norm, cx / norm, cy / norm, cz / norm)
        }
    }
}

/// Normal-map channel encoding: standard RGB tangent-space vs Source 2 compiled
/// `g_tNormalRoughness` (hemi-octahedral `RG`, with roughness packed in `B`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NormalEncoding {
    #[default]
    TangentRgb,
    HemiOctahedralRg,
}

#[inline]
fn decode_normal_pixel(rgba: &[u8], idx: usize, enc: NormalEncoding) -> [f64; 3] {
    let base = idx * 4;
    match enc {
        NormalEncoding::TangentRgb => {
            let nx = (rgba[base] as f64) / 127.5 - 1.0;
            let ny = (rgba[base + 1] as f64) / 127.5 - 1.0;
            let nz = (rgba[base + 2] as f64) / 127.5 - 1.0;
            let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-12);
            [nx / len, ny / len, nz / len]
        }
        NormalEncoding::HemiOctahedralRg => {
            // Source 2 pbr.vfx hemi-octahedral RG normal encoding (B holds roughness, ignored here)
            let u = (rgba[base] as f64) / 127.5 - 1.0;
            let v = (rgba[base + 1] as f64) / 127.5 - 1.0;
            let nx = (u + v) * 0.5;
            let ny = (u - v) * 0.5;
            let nz = (1.0 - nx.abs() - ny.abs()).max(0.0);
            let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-12);
            [nx / len, ny / len, nz / len]
        }
    }
}

pub fn normal_holonomy_chirality(w: usize, h: usize, normal_rgba: &[u8]) -> Result<(f64, i8), String> {
    normal_holonomy_chirality_encoded(w, h, normal_rgba, NormalEncoding::TangentRgb)
}

/// Exact `SU(2)` holonomy chirality with explicit normal encoding (`TangentRgb` or `HemiOctahedralRg`).
pub fn normal_holonomy_chirality_encoded(
    w: usize,
    h: usize,
    normal_rgba: &[u8],
    enc: NormalEncoding,
) -> Result<(f64, i8), String> {
    validate_dimensions(w, h, normal_rgba.len())?;
    if w < 2 || h < 2 {
        return Err("normal map must be at least 2x2".into());
    }
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for y in 0..(h - 1) {
        for x in 0..(w - 1) {
            let n0 = decode_normal_pixel(normal_rgba, y * w + x, enc);
            let n1 = decode_normal_pixel(normal_rgba, y * w + x + 1, enc);
            let n2 = decode_normal_pixel(normal_rgba, (y + 1) * w + x + 1, enc);
            let n3 = decode_normal_pixel(normal_rgba, (y + 1) * w + x, enc);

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

/// Resolution-agnostic Complex Cross-Power Spectrum Magnitude between albedo luminance and
/// tangent-plane normal `(nx, ny)` (with box-averaged anti-aliased downsampling for mismatched
/// dimensions such as `2048²` albedo paired with `1024²` `g_tNormalRoughness`).
pub fn dqft_albedo_normal_signature_encoded(
    aw: usize,
    ah: usize,
    albedo_rgba: &[u8],
    nw: usize,
    nh: usize,
    normal_rgba: &[u8],
    enc: NormalEncoding,
) -> Result<Vec<f64>, String> {
    validate_dimensions(aw, ah, albedo_rgba.len())?;
    validate_dimensions(nw, nh, normal_rgba.len())?;
    if aw < 2 || ah < 2 || nw < 2 || nh < 2 {
        return Err("images must be at least 2x2 for DQFT signature".into());
    }
    let sz = aw.min(ah).min(nw).min(nh).min(128);
    let mut f_l = vec![C64::new(0.0, 0.0); sz * sz];
    let mut f_n = vec![C64::new(0.0, 0.0); sz * sz];
    for y in 0..sz {
        let ay0 = (y * ah) / sz;
        let ay1 = (((y + 1) * ah) / sz).max(ay0 + 1).min(ah);
        let ny0 = (y * nh) / sz;
        let ny1 = (((y + 1) * nh) / sz).max(ny0 + 1).min(nh);
        for x in 0..sz {
            let ax0 = (x * aw) / sz;
            let ax1 = (((x + 1) * aw) / sz).max(ax0 + 1).min(aw);
            let nx0 = (x * nw) / sz;
            let nx1 = (((x + 1) * nw) / sz).max(nx0 + 1).min(nw);

            let mut lsum = 0.0f64;
            let mut lcnt = 0usize;
            for sy in ay0..ay1 {
                for sx in ax0..ax1 {
                    let ai = (sy * aw + sx) * 4;
                    lsum += 0.2126 * (albedo_rgba[ai] as f64)
                        + 0.7152 * (albedo_rgba[ai + 1] as f64)
                        + 0.0722 * (albedo_rgba[ai + 2] as f64);
                    lcnt += 1;
                }
            }
            let mut nx_sum = 0.0f64;
            let mut ny_sum = 0.0f64;
            let mut ncnt = 0usize;
            for sy in ny0..ny1 {
                for sx in nx0..nx1 {
                    let n = decode_normal_pixel(normal_rgba, sy * nw + sx, enc);
                    nx_sum += n[0];
                    ny_sum += n[1];
                    ncnt += 1;
                }
            }
            f_l[y * sz + x] = C64::new(lsum / (255.0 * lcnt.max(1) as f64), 0.0);
            f_n[y * sz + x] = C64::new(nx_sum / ncnt.max(1) as f64, ny_sum / ncnt.max(1) as f64);
        }
    }
    let fl_fft = fft_2d(&f_l, sz, sz, false);
    let fn_fft = fft_2d(&f_n, sz, sz, false);
    let mut sig = Vec::with_capacity(sz * sz);
    for i in 1..(sz * sz) {
        let cross = fl_fft[i].c_mul(fn_fft[i].conj());
        sig.push((cross.re * cross.re + cross.im * cross.im).sqrt());
    }
    let norm = sig.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
    for v in &mut sig {
        *v /= norm;
    }
    Ok(sig)
}

pub fn dqft_albedo_normal_signature(
    w: usize,
    h: usize,
    albedo_rgba: &[u8],
    normal_rgba: &[u8],
) -> Result<Vec<f64>, String> {
    dqft_albedo_normal_signature_encoded(w, h, albedo_rgba, w, h, normal_rgba, NormalEncoding::TangentRgb)
}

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

pub fn mesh_se3_plucker_bits(vertices: &[[f64; 3]], triangles: &[[usize; 3]]) -> u128 {
    if vertices.is_empty() || triangles.is_empty() {
        return 0;
    }
    if vertices
        .iter()
        .any(|v| !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite())
    {
        return 0;
    }
    // Area-weighted centroid (invariant to local tessellation density)
    let mut centroid = [0.0f64; 3];
    let mut total_area = 0.0f64;
    let mut seen_edges = std::collections::BTreeSet::new();
    for tri in triangles {
        if tri[0] >= vertices.len() || tri[1] >= vertices.len() || tri[2] >= vertices.len() {
            continue;
        }
        let (v0, v1, v2) = (vertices[tri[0]], vertices[tri[1]], vertices[tri[2]]);
        let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
        let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
        let cx = e1[1] * e2[2] - e1[2] * e2[1];
        let cy = e1[2] * e2[0] - e1[0] * e2[2];
        let cz = e1[0] * e2[1] - e1[1] * e2[0];
        let area = 0.5 * (cx * cx + cy * cy + cz * cz).sqrt();
        if area > 0.0 {
            centroid[0] += area * (v0[0] + v1[0] + v2[0]) / 3.0;
            centroid[1] += area * (v0[1] + v1[1] + v2[1]) / 3.0;
            centroid[2] += area * (v0[2] + v1[2] + v2[2]) / 3.0;
            total_area += area;
        }
        for e in 0..3 {
            let i = tri[e];
            let j = tri[(e + 1) % 3];
            seen_edges.insert((i.min(j), i.max(j)));
        }
    }
    if total_area > 1e-18 {
        centroid[0] /= total_area;
        centroid[1] /= total_area;
        centroid[2] /= total_area;
    } else {
        let nv = vertices.len() as f64;
        for v in vertices {
            centroid[0] += v[0];
            centroid[1] += v[1];
            centroid[2] += v[2];
        }
        centroid[0] /= nv;
        centroid[1] /= nv;
        centroid[2] /= nv;
    }

    let mut invs = Vec::with_capacity(seen_edges.len());
    for (i, j) in seen_edges {
        let a = vertices[i];
        let b = vertices[j];
        let p = [a[0] - centroid[0], a[1] - centroid[1], a[2] - centroid[2]];
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let d_len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if d_len < 1e-12 {
            continue;
        }
        let mx = p[1] * d[2] - p[2] * d[1];
        let my = p[2] * d[0] - p[0] * d[2];
        let mz = p[0] * d[1] - p[1] * d[0];
        let perp_dist = (mx * mx + my * my + mz * mz).sqrt() / d_len;
        invs.push((perp_dist, d_len));
    }
    if invs.is_empty() {
        return 0;
    }
    let mut dists: Vec<f64> = invs.iter().map(|&(p, _)| p).collect();
    dists.sort_by(|a, b| a.total_cmp(b));
    let scale = dists[dists.len() / 2].max(1e-9);

    // Linear soft-binning eliminates discontinuous bit flips on tiny vertex perturbations
    let mut hist = [0.0f64; 127];
    for &(p, d_len) in &invs {
        if d_len < 1e-9 * scale {
            continue;
        }
        let pos = ((p / scale).clamp(0.0, 2.5) / 2.5) * 126.0;
        let b0 = (pos.floor() as usize).min(126);
        let b1 = (b0 + 1).min(126);
        let frac = pos - b0 as f64;
        hist[b0] += d_len * (1.0 - frac);
        hist[b1] += d_len * frac;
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

/// Compute Hamming bit errors between the observed `SE(3)` Plücker mesh digest (unmasked by
/// `helper_mask`) and the `BCH(127, 50)` codeword of a known `expected_msg50` (pass gate: `<= 6`).
pub fn mesh_binding_hamming_errors(
    expected_msg50: u64,
    helper_mask: u128,
    vertices: &[[f64; 3]],
    triangles: &[[usize; 3]],
) -> u8 {
    let bch = Ebch128_50::global();
    let expected_cw = bch.encode_bits(expected_msg50) & ((1u128 << 127) - 1);
    let obs_bits = mesh_se3_plucker_bits(vertices, triangles);
    let recovered = (obs_bits ^ helper_mask) & ((1u128 << 127) - 1);
    (recovered ^ expected_cw).count_ones() as u8
}
