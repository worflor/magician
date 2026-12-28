//! Dependence-Aware E-Value Aggregation (Vovk & Wang, 2021) and Formal e-BH Collusion Attribution
//! (Wang & Ramdas, 2022).
//!
//! - Default mod-level pooling is **fixed-weight arithmetic mean** (`combine_arbitrary_dependence_log_e`),
//!   which is mathematically valid under arbitrary cross-texture dependence.
//! - Optional **block-valid salt-bucket pooling** (`combine_salt_bucket_log_e`) averages inside
//!   each occupied salt bucket and multiplies only across distinct occupied salts.

use std::collections::BTreeMap;

/// Calibrated Gaussian-mixture log E-value for a one-sided Z-score `z` (`E[E(Z)] <= 1` under `N(0,1)`).
/// Non-finite `z` returns `f64::NEG_INFINITY` (`E = 0.0`).
pub fn z_to_log_evalue(z: f64, penalty_nats: f64) -> f64 {
    if !z.is_finite() || !penalty_nats.is_finite() {
        return f64::NEG_INFINITY;
    }
    let lambdas = [1.0f64, 2.0, 3.0, 4.0, 6.0, 8.0];
    let mut terms = [0.0f64; 6];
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
    log_e - penalty_nats.max(0.0)
}

/// Numerically stable `log(mean(exp(log_es)))` (Vovk & Wang arithmetic mean of e-values).
/// Valid under arbitrary dependence among the input e-values.
pub fn combine_arbitrary_dependence_log_e(log_es: &[f64]) -> f64 {
    if log_es.is_empty() {
        return 0.0;
    }
    if log_es.iter().any(|x| x.is_nan()) {
        return f64::NEG_INFINITY;
    }
    let max_l = log_es
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    if max_l == f64::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    if max_l == f64::INFINITY {
        return f64::INFINITY;
    }
    let sum: f64 = log_es.iter().map(|&x| (x - max_l).exp()).sum();
    max_l + (sum / (log_es.len() as f64)).ln()
}

/// Block-valid salt-bucket pooling: arithmetic mean within each `salt_index` bucket, multiplying
/// only across distinct occupied salts.
pub fn combine_salt_bucket_log_e(entries: &[(u8, f64)]) -> f64 {
    if entries.is_empty() {
        return 0.0;
    }
    let mut buckets: BTreeMap<u8, Vec<f64>> = BTreeMap::new();
    for &(salt, log_e) in entries {
        buckets.entry(salt).or_default().push(log_e);
    }
    let mut total = 0.0f64;
    for vals in buckets.values() {
        let b = combine_arbitrary_dependence_log_e(vals);
        if b.is_nan() || b == f64::NEG_INFINITY {
            return f64::NEG_INFINITY;
        }
        total += b;
    }
    total
}

/// Formal e-BH procedure (Wang & Ramdas, 2022) for collusion attribution across `K` candidates
/// at target FDR level `q` (valid under arbitrary dependence). Sanitizes `NaN` entries to `-inf`
/// so they can never poison ranking.
pub fn e_bh_discoveries(log_es: &[f64], q: f64) -> Vec<usize> {
    let k = log_es.len();
    if k == 0 || !q.is_finite() || q <= 0.0 {
        return Vec::new();
    }
    let mut indexed: Vec<(usize, f64)> = log_es
        .iter()
        .copied()
        .enumerate()
        .map(|(i, v)| (i, if v.is_nan() { f64::NEG_INFINITY } else { v }))
        .collect();
    indexed.sort_by(|a, b| b.1.total_cmp(&a.1));

    let log_k_over_q = (k as f64 / q).ln();
    let mut k_star = 0usize;
    for (rank_0, &(_, log_e)) in indexed.iter().enumerate() {
        let rank = rank_0 + 1;
        let thresh = log_k_over_q - (rank as f64).ln();
        if log_e >= thresh {
            k_star = rank;
        }
    }
    let mut out: Vec<usize> = indexed[..k_star].iter().map(|&(idx, _)| idx).collect();
    out.sort_unstable();
    out
}
