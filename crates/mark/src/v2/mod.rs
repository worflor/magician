//! Mark v2 (RC10) — Open-source (Kerckhoffs-hardened), pure-Rust, zero-dependency invisible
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
use crate::v2::binding::{
    cosine_similarity, dqft_albedo_normal_signature, normal_holonomy_chirality,
};
use crate::v2::carrier::{embed_spatial_carrier_from_oklab, PooledCells};
use crate::v2::oklab::OklabImage;
use crate::v2::sync::{apply_d4_rgba, ForensicD4Cache};

#[derive(Debug, Clone)]
pub struct EmbedOptions {
    pub mod_id: u32,
    pub role: String,
    pub texture_name: String,
    pub profile: MarkProfile,
    /// Optional explicit carrier mode; `None` uses 3-tier adaptive selection (`P=16 / P=8 / P=4`).
    pub carrier_override: Option<CarrierMode>,
    /// Optional explicit salt in `0..32`; `None` selects deterministically from `(k_author, mod_id, texture_name)`.
    pub salt_override: Option<u8>,
    /// When `true` (default), returns the image untouched (`0 px` drift) if it already decodes
    /// cleanly to `(mod_id, role, salt, mode)`. Set `false` when explicitly upgrading `Stealth -> Fortress`.
    pub skip_if_already_marked: bool,
}

impl EmbedOptions {
    pub fn new(mod_id: u32, role: impl Into<String>, texture_name: impl Into<String>) -> Self {
        Self {
            mod_id,
            role: role.into(),
            texture_name: texture_name.into(),
            profile: MarkProfile::Stealth,
            carrier_override: None,
            salt_override: None,
            skip_if_already_marked: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetectOptions {
    pub role: String,
    /// Optional explicit carrier mode; `None` uses adaptive selection + automatic fallback modes.
    pub carrier_override: Option<CarrierMode>,
    /// If true, runs Tier-2 modular-fold `D4` + crop-phase forensic search when fast-path misses.
    pub forensic: bool,
    /// Optional paired tangent-space normal map (`RGBA8`, same dimensions) to populate `BindingIntegrity`.
    pub normal_map: Option<Image>,
    /// Optional reference Left-DQFT cross-spectrum signature for normal-swap verification.
    pub reference_dqft_signature: Option<Vec<f64>>,
}

impl Default for DetectOptions {
    fn default() -> Self {
        Self {
            role: "color".to_string(),
            carrier_override: None,
            forensic: false,
            normal_map: None,
            reference_dqft_signature: None,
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

fn compute_binding_integrity(img: &Image, opts: &DetectOptions) -> BindingIntegrity {
    let Some(ref norm) = opts.normal_map else {
        return BindingIntegrity::default();
    };
    let mut bi = BindingIntegrity::default();
    if let Ok((val, sign)) = normal_holonomy_chirality(norm.w, norm.h, &norm.rgba) {
        bi.normal_chirality_value = Some(val);
        bi.normal_chirality_sign = Some(sign);
    }
    if norm.w == img.w && norm.h == img.h {
        if let (Some(ref_sig), Ok(cur_sig)) = (
            opts.reference_dqft_signature.as_deref(),
            dqft_albedo_normal_signature(img.w, img.h, &img.rgba, &norm.rgba),
        ) {
            bi.normal_dqft_cosine = Some(cosine_similarity(ref_sig, &cur_sig));
        }
    }
    bi
}

/// Embed Mark v2 (RC10) into an RGBA8 [`Image`].
///
/// Computes [`OklabImage`] **once**, enforces `0 px` Pass-2 idempotency when
/// `opts.skip_if_already_marked == true`, and strictly preserves source alpha (`max|dA_src| == 0`).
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
    let ebch = Ebch128_50::global();
    let ok = OklabImage::from_rgba8(img.w, img.h, &img.rgba)?;

    if opts.skip_if_already_marked {
        let existing = PooledCells::extract_from_oklab(&ok, &img.rgba, mode, 0, 0);
        let (llrs, _, _) = existing.extract_llrs_and_pilot(&k_tex);
        if let Some(dec) =
            ebch.decode_osd(&llrs, k_author, &opts.role, salt, Z_PAR_FAST_GATE + 0.5)
        {
            if dec.mod_id == opts.mod_id {
                return Ok((img.clone(), salt, mode));
            }
        }
    }

    let cw = ebch.encode_payload(k_author, opts.mod_id, &opts.role, salt)?;
    let out_rgba =
        embed_spatial_carrier_from_oklab(&ok, &img.rgba, &k_tex, cw, mode, opts.profile)?;
    Ok((Image::new(img.w, img.h, out_rgba), salt, mode))
}

fn fast_detect_mode(
    ok: &OklabImage,
    rgba: &[u8],
    k_author: &[u8; KEY_LEN],
    role: &str,
    mode: CarrierMode,
    ebch: &Ebch128_50,
    extra_penalty: f64,
) -> Result<(Option<AttributionResult>, u8, f64, usize), String> {
    let pooled = PooledCells::extract_from_oklab(ok, rgba, mode, 0, 0);
    let mut salt_scores: Vec<(u8, f64, [f64; 128], usize)> =
        Vec::with_capacity(SALT_PALETTE_SIZE as usize);
    for salt in 0..SALT_PALETTE_SIZE {
        let k_tex = derive_texture_key(k_author, role, salt)?;
        let (llrs, pilot_z, n_valid) = pooled.extract_llrs_and_pilot(&k_tex);
        salt_scores.push((salt, pilot_z, llrs, n_valid));
    }
    salt_scores.sort_by(|a, b| b.1.total_cmp(&a.1));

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

/// Blindly detect Mark v2 (RC10) on an RGBA8 [`Image`].
pub fn detect(
    img: &Image,
    k_author: &[u8; KEY_LEN],
    opts: &DetectOptions,
) -> Result<MarkReport, String> {
    let ok = OklabImage::from_rgba8(img.w, img.h, &img.rgba)?;
    let binding_integrity = compute_binding_integrity(img, opts);
    let primary_mode = opts
        .carrier_override
        .unwrap_or_else(|| CarrierMode::select_adaptive(img.w, img.h, &img.rgba));
    let ebch = Ebch128_50::global();

    let mut modes_to_try = vec![primary_mode];
    if opts.carrier_override.is_none() {
        modes_to_try.extend_from_slice(primary_mode.fallback_modes());
    }
    let mode_penalty = (modes_to_try.len() as f64).ln();

    // Tier-1 fast path (reuses single OklabImage across all candidate modes)
    let mut best_miss = (primary_mode, 0u8, f64::NEG_INFINITY, 0usize);
    for &mode in &modes_to_try {
        let (hit, salt, pz, n_valid) =
            fast_detect_mode(&ok, &img.rgba, k_author, &opts.role, mode, ebch, mode_penalty)?;
        if let Some(attr) = hit {
            return Ok(MarkReport {
                attribution: attr,
                binding_integrity,
            });
        }
        if pz > best_miss.2 {
            best_miss = (mode, salt, pz, n_valid);
        }
    }

    // Tier-2 sub-second modular-fold forensic path (handles arbitrary crops, UV wraps, and D4)
    if opts.forensic {
        let mut best_forensic: Option<AttributionResult> = None;
        let mut best_sync_z = f64::NEG_INFINITY;
        let mut best_for_salt = best_miss.1;
        let mut best_for_mode = best_miss.0;
        let mut total_branches = 0.0f64;

        for &mode in &modes_to_try {
            if img.w < mode.period() || img.h < mode.period() {
                continue;
            }
            let img_area = (img.w.saturating_mul(img.h) as f64).max(1.0);
            total_branches += (SALT_PALETTE_SIZE as f64) * 8.0 * img_area;
            let cache = ForensicD4Cache::build_from_oklab(&ok, &img.rgba, mode);

            // Rank all 32 salts by modular-fold sync peak Z, then run OSD on top-4 peaks >= 4.2
            let mut salt_peaks: Vec<(u8, GeoTransform)> =
                Vec::with_capacity(SALT_PALETTE_SIZE as usize);
            for salt in 0..SALT_PALETTE_SIZE {
                let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                let tf = cache.match_salt(&k_tex);
                if tf.sync_z > best_sync_z {
                    best_sync_z = tf.sync_z;
                    best_for_salt = salt;
                    best_for_mode = mode;
                }
                salt_peaks.push((salt, tf));
            }
            salt_peaks.sort_by(|a, b| b.1.sync_z.total_cmp(&a.1.sync_z));

            let penalty_forensic = total_branches.max(1.0).ln();
            for &(salt, tf) in salt_peaks.iter().take(4) {
                if tf.sync_z < 4.2 {
                    break;
                }
                let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                let (aw, ah, aligned_rgba) = if tf.d4 == 0 {
                    (img.w, img.h, img.rgba.clone())
                } else {
                    apply_d4_rgba(img.w, img.h, &img.rgba, tf.d4)?
                };
                let a_ok = OklabImage::from_rgba8(aw, ah, &aligned_rgba)?;
                // When forensic sync downsampled by `cache.ds > 1`, refine `(sx, sy)` over the
                // local `±(ds-1)` pixel window using fast `pilot_z` to recover exact 1-px crop phase!
                let mut best_sx = tf.sx;
                let mut best_sy = tf.sy;
                let mut best_llrs = [0.0f64; 128];
                let mut best_pz = f64::NEG_INFINITY;
                let mut best_nvalid = 0usize;
                let r_fine = if cache.ds > 1 { (cache.ds as isize) - 1 } else { 0 };
                for dy_f in -r_fine..=r_fine {
                    let cand_sy = (tf.sy as isize + dy_f).max(0) as usize;
                    for dx_f in -r_fine..=r_fine {
                        let cand_sx = (tf.sx as isize + dx_f).max(0) as usize;
                        let ap = PooledCells::extract_from_oklab(&a_ok, &aligned_rgba, mode, cand_sx, cand_sy);
                        let (l, pz, nv) = ap.extract_llrs_and_pilot(&k_tex);
                        if pz > best_pz {
                            best_pz = pz;
                            best_sx = cand_sx;
                            best_sy = cand_sy;
                            best_llrs = l;
                            best_nvalid = nv;
                        }
                    }
                }
                let tf_refined = GeoTransform { d4: tf.d4, sx: best_sx, sy: best_sy, sync_z: tf.sync_z };
                let (llrs, pilot_z, n_valid) = (best_llrs, best_pz, best_nvalid);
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
                        geometric_lock: Some(tf_refined),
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
                binding_integrity,
            });
        }

        let penalty_forensic = total_branches.max(1.0).ln();
        let ln_e = z_to_log_evalue(best_sync_z, penalty_forensic);
        return Ok(MarkReport {
            attribution: AttributionResult {
                detected: false,
                mod_id: None,
                salt_index: Some(best_for_salt),
                carrier_mode: best_for_mode,
                pilot_z: best_sync_z,
                z_par: 0.0,
                ln_e_value: ln_e,
                n_valid_llr: best_miss.3,
                geometric_lock: None,
            },
            binding_integrity,
        });
    }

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
        binding_integrity,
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
