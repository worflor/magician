//! Dependence-Aware E-Value Aggregation (Vovk & Wang, 2021) and Formal e-BH Collusion Attribution
//! (Wang & Ramdas, 2022).
//!
//! **Critical statistical invariant:**
//! - Perceptual deduplication does **NOT** establish statistical independence across textures
//!   (recolors, animation frames, and shared UV/BC7 artifacts still correlate under shared keys).
//! - Therefore, the **default** mod-level pooling mode is **fixed-weight arithmetic mean**
//!   `E_mod = sum_i w_i * E_i` (`sum w_i = 1`), which is **mathematically valid under arbitrary
//!   dependence** (Vovk & Wang, 2021).
//! - An optional **block-valid salt-bucket mode** computes the arithmetic mean inside each
//!   occupied `salt_index` bucket (`0..32`), and multiplies **only** across distinct occupied
//!   salts (conditionally valid under `H_0` because distinct salt keys are independently derived).

use std::collections::BTreeMap;

/// Calibrated Gaussian-mixture log E-value for a one-sided Z-score `z` (mixes `lam in {1, 2, 3, 4}`
/// so `E[E(Z)] <= 1` under `Z ~ N(0, 1)` for all `z`).
pub fn z_to_log_evalue(z: f64, penalty_nats: f64) -> f64 {
    if !z.is_finite() {
        return 0.0;
    }
    let lambdas = [1.0f64, 2.0, 3.0, 4.0];
    let mut terms = [0.0f64; 4];
    let mut max_t = f64::NEG_INFINITY;
    for (i, &lam) in lambdas.iter().enumerate() {
        let t = lam * z - 0.5 * lam * lam;
        terms[i] = t;
        if t > max_t {
            max_t = t;
        }
    }
    let sum_exp: f64 = terms.iter().map(|&t| (t - max_t).exp()).sum();
    let log_e = max_t + (sum_exp / (lambdas.len() as f64)).ln();
    log_e - penalty_nats
}

/// Numerically stable `log(mean(exp(log_es)))` (Vovk & Wang arithmetic mean of e-values).
///
/// **Valid under arbitrary dependence** among the input e-values.
pub fn combine_arbitrary_dependence_log_e(log_es: &[f64]) -> f64 {
    if log_es.is_empty() {
        return 0.0;
    }
    let max_l = log_es
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    if max_l.is_nan() {
        return f64::NEG_INFINITY;
    }
    if max_l == f64::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    if max_l == f64::INFINITY {
        return f64::INFINITY;
    }
    let sum: f64 = log_es.iter().map(|&x| (x - max_l).exp()).sum();
    max_l + (sum / (log_es.len() as f64)).ln()
}

/// Block-valid salt-bucket pooling:
/// 1. Group `(salt_index, log_e)` by `salt_index`.
/// 2. Inside each salt bucket, take the **arithmetic mean** (valid under arbitrary cross-texture
///    dependence for all textures sharing that salt).
/// 3. Multiply **only** across distinct occupied salts (sum of bucket `log_e`s).
///
/// Valid under `H_0` conditioned on fixed images when distinct salt keys `K_s` are independent.
pub fn combine_salt_bucket_log_e(entries: &[(u8, f64)]) -> f64 {
    if entries.is_empty() {
        return 0.0;
    }
    let mut buckets: BTreeMap<u8, Vec<f64>> = BTreeMap::new();
    for &(salt, log_e) in entries {
        buckets.entry(salt).or_default().push(log_e);
    }
    buckets
        .values()
        .map(|vals| combine_arbitrary_dependence_log_e(vals))
        .sum()
}

/// Formal e-BH procedure (Wang & Ramdas, 2022) for collusion attribution across `K` candidate
/// recipients at target FDR level `q` (valid under arbitrary dependence among e-values).
///
/// Returns indices of rejected (accused) recipients.
pub fn e_bh_discoveries(log_es: &[f64], q: f64) -> Vec<usize> {
    let k = log_es.len();
    if k == 0 || !q.is_finite() || q <= 0.0 {
        return Vec::new();
    }
    let mut indexed: Vec<(usize, f64)> = log_es.iter().copied().enumerate().collect();
    // Sort descending by log_e
    indexed.sort_by(|a, b| b.1.total_cmp(&a.1));

    let log_k_over_q = (k as f64 / q).ln();
    let mut k_star = 0usize;
    for (rank_0, &(_, log_e)) in indexed.iter().enumerate() {
        let rank = rank_0 + 1;
        // Threshold: E_(rank) >= K / (q * rank)  <=>  log_e >= ln(K/q) - ln(rank)
        let thresh = log_k_over_q - (rank as f64).ln();
        if log_e >= thresh {
            k_star = rank;
        }
    }
    let mut out: Vec<usize> = indexed[..k_star].iter().map(|&(idx, _)| idx).collect();
    out.sort_unstable();
    out
}

/// Simple 64-bit average perceptual hash (aHash) over RGBA8 luminance for diagnostic grouping
/// (NOTE: informational only — never used to justify naive e-value multiplication).
pub fn ahash64(w: usize, h: usize, rgba: &[u8]) -> u64 {
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return 0;
    }
    let mut grid = [0.0f64; 64];
    for gy in 0..8 {
        let y0 = gy * h / 8;
        let y1 = ((gy + 1) * h / 8).max(y0 + 1).min(h);
        for gx in 0..8 {
            let x0 = gx * w / 8;
            let x1 = ((gx + 1) * w / 8).max(x0 + 1).min(w);
            let mut s = 0.0;
            let mut c = 0.0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let b = (y * w + x) * 4;
                    s += 0.299 * rgba[b] as f64 + 0.587 * rgba[b + 1] as f64 + 0.114 * rgba[b + 2] as f64;
                    c += 1.0;
                }
            }
            grid[gy * 8 + gx] = if c > 0.0 { s / c } else { 0.0 };
        }
    }
    let mean = grid.iter().sum::<f64>() / 64.0;
    let mut hash = 0u64;
    for (i, &v) in grid.iter().enumerate() {
        if v >= mean {
            hash |= 1u64 << i;
        }
    }
    hash
}
