//! Mark v2 (RC9.1) — Open-source (Kerckhoffs-hardened), pure-Rust, zero-dependency invisible
//! texture provenance & authorship watermarking system.
//!
//! Decouples [`AttributionResult`] (who signed the texture, decoded `mod_id`, `z_par`, calibrated
//! log E-value) from [`BindingIntegrity`] (optional PBR normal-map DQFT / `SU(2)` chirality and
//! `SE(3)` mesh binding).

pub mod binding;
pub mod carrier;
pub mod crypto;
pub mod ecc;
pub mod fft;
pub mod oklab;
pub mod spectral;
pub mod stats;
pub mod sync;

#[cfg(test)]
mod tests;

pub use binding::BindingIntegrity;
pub use carrier::{CarrierMode, MarkProfile};
pub use crypto::{
    derive_author_key, derive_texture_key, pack_mac128, payload_mac24, select_salt, KEY_LEN,
    MAX_MOD_ID_26, SALT_PALETTE_SIZE,
};
pub use ecc::{Ebch128_50, Z_PAR_FAST_GATE, Z_PAR_FORENSIC_GATE};
pub use stats::{
    combine_arbitrary_dependence_log_e, combine_salt_bucket_log_e, e_bh_discoveries,
    z_to_log_evalue,
};
pub use sync::GeoTransform;

use crate::image::Image;
use crate::v2::carrier::{embed_spatial_carrier, PooledCells};
use crate::v2::sync::ForensicD4Cache;

#[derive(Debug, Clone)]
pub struct EmbedOptions {
    pub mod_id: u32,
    pub role: String,
    pub texture_name: String,
    pub profile: MarkProfile,
    /// Optional explicit carrier mode; `None` uses adaptive selection (`P=16` vs `P=8`).
    pub carrier_override: Option<CarrierMode>,
    /// Optional explicit salt in `0..32`; `None` selects deterministically from `(k_author, mod_id, texture_name)`.
    pub salt_override: Option<u8>,
}

#[derive(Debug, Clone)]
pub struct DetectOptions {
    pub role: String,
    /// Optional explicit carrier mode; `None` uses adaptive selection with automatic alternate-mode
    /// fallback (handles minor crops crossing the `512px` threshold).
    pub carrier_override: Option<CarrierMode>,
    /// If true, runs Tier-2 bounded forensic search (hoisted `D4` 8-way + FFT translation sync)
    /// when fast-path does not decode, using `Z_PAR_FORENSIC_GATE`.
    pub forensic: bool,
}

impl Default for DetectOptions {
    fn default() -> Self {
        Self {
            role: "color".to_string(),
            carrier_override: None,
            forensic: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AttributionResult {
    pub detected: bool,
    pub mod_id: Option<u32>,
    pub salt_index: Option<u8>,
    pub carrier_mode: CarrierMode,
    pub pilot_z: f64,
    pub z_par: f64,
    /// Multiplicity-adjusted log E-value (for decoded results, conditioned on passing the
    /// 24-bit role-bound BLAKE3 MAC + `z_par` gate).
    pub ln_e_value: f64,
    pub n_valid_llr: usize,
    pub geometric_lock: Option<GeoTransform>,
}

#[derive(Debug, Clone)]
pub struct MarkReport {
    pub attribution: AttributionResult,
    pub binding_integrity: BindingIntegrity,
}

/// Embed Mark v2 (RC9.1) into an RGBA8 [`Image`].
///
/// - **Idempotent (Pass-2..∞ `0 px` drift):** If the input image already decodes cleanly to
///   `(opts.mod_id, salt)` with `z_par >= Z_PAR_FAST_GATE + 0.5`, returns the image untouched.
/// - Strictly preserves source alpha (`max|dA_src| == 0`).
pub fn embed(
    img: &Image,
    k_author: &[u8; KEY_LEN],
    opts: &EmbedOptions,
) -> Result<(Image, u8, CarrierMode), String> {
    if opts.mod_id > MAX_MOD_ID_26 {
        return Err(format!(
            "mod_id {} exceeds 26-bit limit {MAX_MOD_ID_26}",
            opts.mod_id
        ));
    }
    let salt = match opts.salt_override {
        Some(s) if s < SALT_PALETTE_SIZE => s,
        Some(s) => return Err(format!("salt {s} out of range 0..{SALT_PALETTE_SIZE}")),
        None => select_salt(k_author, opts.mod_id, &opts.texture_name),
    };
    let mode = opts
        .carrier_override
        .unwrap_or_else(|| CarrierMode::select_adaptive(img.w, img.h, &img.rgba));
    let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
    let ebch = Ebch128_50::new();

    // Idempotency check: if already cleanly embedded with the same (mod_id, role, salt, mode),
    // return untouched (0 px drift, no PSNR stacking on repeated `magician mark sign` runs).
    let existing = PooledCells::extract(img.w, img.h, &img.rgba, mode)?;
    let (llrs, _, _) = existing.extract_llrs_and_pilot(&k_tex);
    if let Some(dec) =
        ebch.decode_osd(&llrs, k_author, &opts.role, salt, Z_PAR_FAST_GATE + 0.5)
    {
        if dec.mod_id == opts.mod_id {
            return Ok((img.clone(), salt, mode));
        }
    }

    let cw = ebch.encode_payload(k_author, opts.mod_id, &opts.role, salt)?;
    let out_rgba =
        embed_spatial_carrier(img.w, img.h, &img.rgba, &k_tex, cw, mode, opts.profile)?;
    Ok((Image::new(img.w, img.h, out_rgba), salt, mode))
}

fn fast_detect_mode(
    img: &Image,
    k_author: &[u8; KEY_LEN],
    role: &str,
    mode: CarrierMode,
    ebch: &Ebch128_50,
    extra_penalty: f64,
) -> Result<(Option<AttributionResult>, u8, f64, usize), String> {
    let pooled = PooledCells::extract(img.w, img.h, &img.rgba, mode)?;
    let mut salt_scores: Vec<(u8, f64, [f64; 128], usize)> =
        Vec::with_capacity(SALT_PALETTE_SIZE as usize);
    for salt in 0..SALT_PALETTE_SIZE {
        let k_tex = derive_texture_key(k_author, role, salt)?;
        let (llrs, pilot_z, n_valid) = pooled.extract_llrs_and_pilot(&k_tex);
        salt_scores.push((salt, pilot_z, llrs, n_valid));
    }
    salt_scores.sort_by(|a, b| b.1.total_cmp(&a.1));

    // Penalty accounts for 32 salts + top-3 OSD probes + any alternate-mode penalty
    let penalty = (SALT_PALETTE_SIZE as f64).ln() + 3.0f64.ln() + extra_penalty;

    for &(salt, pilot_z, ref llrs, n_valid) in salt_scores.iter().take(3) {
        if let Some(dec) = ebch.decode_osd(llrs, k_author, role, salt, Z_PAR_FAST_GATE) {
            let ln_e = z_to_log_evalue(dec.z_par, penalty);
            return Ok((
                Some(AttributionResult {
                    detected: true,
                    mod_id: Some(dec.mod_id),
                    salt_index: Some(salt),
                    carrier_mode: mode,
                    pilot_z,
                    z_par: dec.z_par,
                    ln_e_value: ln_e,
                    n_valid_llr: n_valid,
                    geometric_lock: None,
                }),
                salt,
                pilot_z,
                n_valid,
            ));
        }
    }

    let &(best_salt, best_pilot_z, _, best_n_valid) = &salt_scores[0];
    Ok((None, best_salt, best_pilot_z, best_n_valid))
}

/// Blindly detect Mark v2 (RC9.1) on an RGBA8 [`Image`].
///
/// - **Tier-1 fast path:** Single Oklab + raised-cosine pooling pass, scans all `S = 32` salts,
///   runs `eBCH(128, 50)` OSD-2/3(16) on top-3 pilot salts. When `carrier_override` is `None`
///   and the primary mode misses, also checks the alternate adaptive mode (`P=16 <-> P=8`,
///   charging `+ln(2)` multiplicity penalty) so minor crops crossing `512px` still decode.
/// - **Tier-2 bounded forensic path (`opts.forensic == true`):** Hoists the 8 `D4` image FFTs
///   outside the `S = 32` salt loop (downsampled to `<= 256px` for coarse screening), then runs
///   `eBCH(128, 50)` OSD with `Z_PAR_FORENSIC_GATE`.
pub fn detect(
    img: &Image,
    k_author: &[u8; KEY_LEN],
    opts: &DetectOptions,
) -> Result<MarkReport, String> {
    let primary_mode = opts
        .carrier_override
        .unwrap_or_else(|| CarrierMode::select_adaptive(img.w, img.h, &img.rgba));
    let ebch = Ebch128_50::new();

    let modes_to_try: Vec<CarrierMode> = if opts.carrier_override.is_some() {
        vec![primary_mode]
    } else {
        vec![primary_mode, primary_mode.alternate()]
    };
    let mode_penalty = (modes_to_try.len() as f64).ln();

    // Tier-1 fast path
    let mut best_miss = (primary_mode, 0u8, f64::NEG_INFINITY, 0usize);
    for &mode in &modes_to_try {
        let (hit, salt, pz, n_valid) =
            fast_detect_mode(img, k_author, &opts.role, mode, &ebch, mode_penalty)?;
        if let Some(attr) = hit {
            return Ok(MarkReport {
                attribution: attr,
                binding_integrity: BindingIntegrity::default(),
            });
        }
        if pz > best_miss.2 {
            best_miss = (mode, salt, pz, n_valid);
        }
    }

    // Tier-2 bounded forensic path (hoisted D4 spectra, single pass across S=32 salts)
    if opts.forensic {
        let shift_branches = ((img.w * img.h) as f64).max(1.0);
        let penalty_forensic =
            (SALT_PALETTE_SIZE as f64 * 8.0 * modes_to_try.len() as f64 * shift_branches).ln();
        let mut best_forensic: Option<AttributionResult> = None;

        for &mode in &modes_to_try {
            if img.w < mode.period() || img.h < mode.period() {
                continue;
            }
            let cache = ForensicD4Cache::build(img.w, img.h, &img.rgba, mode)?;
            for salt in 0..SALT_PALETTE_SIZE {
                let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                let (tf, aw, ah, aligned) = cache.match_salt(&k_tex);
                if tf.sync_z < 3.5 {
                    continue;
                }
                let apooled = PooledCells::extract(aw, ah, &aligned, mode)?;
                let (llrs, pilot_z, n_valid) = apooled.extract_llrs_and_pilot(&k_tex);
                if let Some(dec) =
                    ebch.decode_osd(&llrs, k_author, &opts.role, salt, Z_PAR_FORENSIC_GATE)
                {
                    let ln_e = z_to_log_evalue(dec.z_par, penalty_forensic);
                    let cand = AttributionResult {
                        detected: true,
                        mod_id: Some(dec.mod_id),
                        salt_index: Some(salt),
                        carrier_mode: mode,
                        pilot_z,
                        z_par: dec.z_par,
                        ln_e_value: ln_e,
                        n_valid_llr: n_valid,
                        geometric_lock: Some(tf),
                    };
                    if best_forensic
                        .as_ref()
                        .is_none_or(|b| cand.z_par > b.z_par)
                    {
                        best_forensic = Some(cand);
                    }
                }
            }
            if best_forensic.is_some() {
                break;
            }
        }

        if let Some(attr) = best_forensic {
            return Ok(MarkReport {
                attribution: attr,
                binding_integrity: BindingIntegrity::default(),
            });
        }

        // Fallback report uses forensic multiplicity penalty when forensic search ran
        let ln_e = z_to_log_evalue(best_miss.2, penalty_forensic);
        return Ok(MarkReport {
            attribution: AttributionResult {
                detected: false,
                mod_id: None,
                salt_index: Some(best_miss.1),
                carrier_mode: best_miss.0,
                pilot_z: best_miss.2,
                z_par: 0.0,
                ln_e_value: ln_e,
                n_valid_llr: best_miss.3,
                geometric_lock: None,
            },
            binding_integrity: BindingIntegrity::default(),
        });
    }

    // Presence-only / non-decode Tier-1 result
    let penalty_fast = (SALT_PALETTE_SIZE as f64).ln() + mode_penalty;
    let ln_e = z_to_log_evalue(best_miss.2, penalty_fast);
    Ok(MarkReport {
        attribution: AttributionResult {
            detected: false,
            mod_id: None,
            salt_index: Some(best_miss.1),
            carrier_mode: best_miss.0,
            pilot_z: best_miss.2,
            z_par: 0.0,
            ln_e_value: ln_e,
            n_valid_llr: best_miss.3,
            geometric_lock: None,
        },
        binding_integrity: BindingIntegrity::default(),
    })
}

/// Pool per-texture reports across a mod pack using **fixed-weight arithmetic mean**
/// (default: mathematically valid under arbitrary cross-texture dependence).
pub fn pool_mod_arbitrary_dependence(reports: &[MarkReport]) -> f64 {
    let log_es: Vec<f64> = reports.iter().map(|r| r.attribution.ln_e_value).collect();
    combine_arbitrary_dependence_log_e(&log_es)
}

/// Pool per-texture reports using **block-valid salt-bucket aggregation** (arithmetic mean
/// within each `salt_index` bucket, multiplying only across distinct occupied salts).
pub fn pool_mod_salt_buckets(reports: &[MarkReport]) -> f64 {
    let entries: Vec<(u8, f64)> = reports
        .iter()
        .filter_map(|r| {
            r.attribution
                .salt_index
                .map(|s| (s, r.attribution.ln_e_value))
        })
        .collect();
    combine_salt_bucket_log_e(&entries)
}
