//! Mark v2 (RC27) — Open-source (Kerckhoffs-hardened), pure-Rust, zero-dependency invisible
//! texture provenance & authorship watermarking system.
//!
//! Decouples [`AttributionResult`] (who signed the texture, decoded `mod_id`, `z_par`, calibrated
//! log E-value) from [`BindingIntegrity`] (optional PBR normal-map DQFT / `SU(2)` chirality and
//! `SE(3)` mesh binding).
//!
//! RC15 architectural pillars:
//! - **NLM-Proof `2×2` Super-Cell (`RaisedCosine16Super2`):** `24×24` flat-top plateaus on
//!   `>= 1024²` textures survive keyless Non-Local Means (`h=5, h=10`) with zero FFT comb spikes.
//! - **Zero-Dead-Zone `LinearCanvasCache` + `VAR-W`:** `17×17` local variance weighting plus
//!   zero-padded `512×512` linear-correlation FFT eliminates straddling dead zones and recovers
//!   arbitrary far-origin crops up to `2048²` (`P=16` / `Super2`).
//! - **Keyed Log-Polar Fourier-Mellin RST Sync (`rst.rs`):** Recovers continuous rotation
//!   (`[-90°, +90°)` + `D4` `180°` resolution) and permanent non-round-trip scaling (`0.60×..1.66×`).

pub mod binding;
pub mod carrier;
pub mod crypto;
pub mod ecc;
pub mod elastic;
pub mod fft;
pub mod oklab;
pub mod rst;
pub mod stats;
pub mod sync;

#[cfg(test)]
mod tests;

pub use binding::{
    cosine_similarity, dqft_albedo_normal_signature, dqft_albedo_normal_signature_encoded,
    mesh_binding_hamming_errors, mesh_se3_plucker_bits, normal_holonomy_chirality,
    normal_holonomy_chirality_encoded, BindingIntegrity, NormalEncoding,
};
pub use carrier::{Canvas, CarrierMode, MarkProfile, Room};
pub use crypto::{
    derive_author_key, derive_texture_key, mod_id_26, pack_mac128, payload_mac24, select_salt,
    KEY_LEN,
    MAX_MOD_ID_26, SALT_PALETTE_SIZE,
};
pub use ecc::{Ebch128_50, Z_PAR_FAST_GATE, Z_PAR_FORENSIC_GATE};
pub use rst::RstEstimate;
pub use stats::{
    combine_arbitrary_dependence_log_e, combine_salt_bucket_log_e, e_bh_discoveries,
    z_to_log_evalue,
};
pub use sync::GeoTransform;

use crate::image::Image;
use crate::v2::carrier::{embed_spatial_carrier, separable_highpass, PooledCells};
use crate::v2::oklab::OklabImage;
use crate::v2::rst::{
    compute_quadrant_spectra, compute_rst_spectrum, match_aniso_scale, match_rst_pilot_handed,
    refine_affine_2x2, refine_projective_6dof, refine_radial_k1, unwarp_affine_bilinear,
    unwarp_aniso_bilinear, unwarp_projective_bilinear, unwarp_radial_bilinear, unwarp_rst_bilinear,
    RstPilot, RST_NUM_TONES,
};
use crate::v2::sync::{apply_d4_rgba, roll_rgba, ForensicD4Cache, LinearCanvasCache};

#[derive(Debug, Clone)]
pub struct EmbedOptions {
    pub mod_id: u32,
    pub role: String,
    pub texture_name: String,
    pub profile: MarkProfile,
    /// Optional explicit carrier mode; `None` uses 4-tier adaptive selection (`Super2 / P=16 / P=8 / P=4`).
    pub carrier_override: Option<CarrierMode>,
    /// Optional explicit salt in `0..32`; `None` selects deterministically from `(k_author, mod_id, texture_name)`.
    pub salt_override: Option<u8>,
    /// When `true` (default), returns the image untouched (`0 px` drift) if it already decodes
    /// cleanly to `(mod_id, role, salt, mode)`. Set `false` when explicitly upgrading `Stealth -> Fortress`.
    pub skip_if_already_marked: bool,
    /// Optional per-pixel protection mask (`true` = zero delta, e.g. 32 px translucency/metalness edge guard).
    pub guard_mask: Option<Vec<bool>>,
    /// How much of the carrier flat paint takes, from 0 to 1; detail always takes all of it.
    pub flat_share: f64,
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
            guard_mask: None,
            flat_share: carrier::CALM_FLOOR,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetectOptions {
    pub role: String,
    /// Optional explicit carrier mode; `None` uses adaptive selection + automatic fallback modes.
    pub carrier_override: Option<CarrierMode>,
    /// If true, runs Tier-2 (`D4` + zero-dead-zone linear canvas crop) and Tier-3 (Log-Polar RST)
    /// forensic recovery when fast-path misses.
    pub forensic: bool,
    /// Optional paired tangent-space normal map (`RGBA8`, same dimensions) to populate `BindingIntegrity`.
    pub normal_map: Option<Image>,
    pub normal_encoding: NormalEncoding,
    /// Optional reference Left-DQFT cross-spectrum signature for normal-swap verification.
    pub reference_dqft_signature: Option<Vec<f64>>,
}

impl DetectOptions {
    /// Construct detection options for a given texture role and forensic tier setting.
    pub fn new(role: impl Into<String>, forensic: bool) -> Self {
        Self { role: role.into(), forensic, ..Self::default() }
    }
}

impl Default for DetectOptions {
    fn default() -> Self {
        Self {
            role: "color".to_string(),
            carrier_override: None,
            forensic: false,
            normal_map: None,
            normal_encoding: NormalEncoding::TangentRgb,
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
    if let Ok((val, sign)) =
        normal_holonomy_chirality_encoded(norm.w, norm.h, &norm.rgba, opts.normal_encoding)
    {
        bi.normal_chirality_value = Some(val);
        bi.normal_chirality_sign = Some(sign);
    }
    if let (Some(ref_sig), Ok(cur_sig)) = (
        opts.reference_dqft_signature.as_deref(),
        dqft_albedo_normal_signature_encoded(
            img.w,
            img.h,
            &img.rgba,
            norm.w,
            norm.h,
            &norm.rgba,
            opts.normal_encoding,
        ),
    ) {
        bi.normal_dqft_cosine = Some(cosine_similarity(ref_sig, &cur_sig));
    }
    bi
}

pub fn embed(
    img: &Image,
    k_author: &[u8; KEY_LEN],
    opts: &EmbedOptions,
) -> Result<(Image, u8, CarrierMode), String> {
    embed_on(&mut Canvas::new(img.w, img.h, &img.rgba, opts.guard_mask.as_deref())?, img, k_author, opts)
}

/// As [`embed`], on a canvas made of `img` and the options' guard mask: for several tries at one picture.
pub fn embed_on(
    canvas: &mut Canvas,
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

    if opts.skip_if_already_marked {
        let existing = PooledCells::extract_from_oklab(&canvas.ok, &img.rgba, mode, 0, 0);
        let (llrs, _, _) = existing.extract_llrs_and_pilot(&k_tex);
        if let Some(dec) =
            ebch.decode_osd(&llrs, k_author, &opts.role, salt, Z_PAR_FAST_GATE)
        {
            if dec.mod_id == opts.mod_id {
                return Ok((img.clone(), salt, mode));
            }
        }
    }

    let cw = ebch.encode_payload(k_author, opts.mod_id, &opts.role, salt)?;
    let out_rgba = embed_spatial_carrier(canvas, &k_tex, cw, mode, opts.profile, opts.flat_share)?;
    Ok((Image::new(img.w, img.h, out_rgba), salt, mode))
}

/// How strongly `img` holds the very mark [`embed_on`] laid in it with these options, on the scale of the detector's
/// `z_par`, whether or not the detector can decode it.
pub fn held(img: &Image, k_author: &[u8; KEY_LEN], opts: &EmbedOptions, salt: u8, mode: CarrierMode) -> Result<f64, String> {
    let ebch = Ebch128_50::global();
    let cells = PooledCells::extract(img.w, img.h, &img.rgba, mode)?;
    let (llrs, _, _) = cells.extract_llrs_and_pilot(&derive_texture_key(k_author, &opts.role, salt)?);
    Ok(ebch.parity_z(&llrs, ebch.encode_payload(k_author, opts.mod_id, &opts.role, salt)?))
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
    let keys = (0..SALT_PALETTE_SIZE).map(|salt| derive_texture_key(k_author, role, salt)).collect::<Result<Vec<_>, _>>()?;
    let mut salt_scores: Vec<(u8, f64, [f64; 128], usize)> = pooled
        .extract_for_keys(&keys)
        .into_iter()
        .zip(0..SALT_PALETTE_SIZE)
        .map(|((llrs, pilot_z, n_valid), salt)| (salt, pilot_z, llrs, n_valid))
        .collect();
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

/// Evaluate a candidate forensic `(salt, tf)` lock with hoisted `hp` (zero redundant highpass work!)
/// and condition `z_par` gate on independent sample-split sync lock strength.
#[allow(clippy::too_many_arguments)]
fn try_forensic_candidate(
    img: &Image,
    k_author: &[u8; KEY_LEN],
    role: &str,
    mode: CarrierMode,
    salt: u8,
    tf: GeoTransform,
    ds: usize,
    ebch: &Ebch128_50,
    penalty_forensic: f64,
) -> Result<Option<AttributionResult>, String> {
    let k_tex = derive_texture_key(k_author, role, salt)?;
    let (aw, ah, aligned_rgba) = if tf.d4 == 0 {
        (img.w, img.h, img.rgba.clone())
    } else {
        apply_d4_rgba(img.w, img.h, &img.rgba, tf.d4)?
    };
    let a_ok = OklabImage::from_rgba8(aw, ah, &aligned_rgba)?;
    let mut chan = vec![0.0f64; aw * ah];
    for i in 0..(aw * ah) {
        chan[i] = 0.90 * a_ok.l[i] + 0.05 * a_ok.a[i] + 0.05 * a_ok.b[i];
    }
    let hp = separable_highpass(aw, ah, &chan, &aligned_rgba, mode.period());
    let stride = mode.stride();

    let mut best_sx = tf.sx;
    let mut best_sy = tf.sy;
    let mut best_llrs = [0.0f64; 128];
    let mut best_pz = f64::NEG_INFINITY;
    let mut best_nvalid = 0usize;
    let r_fine = if ds > 1 {
        ((ds as isize) - 1).min(7)
    } else {
        0
    };

    // Fast 2-step coarse-to-fine neighborhood search (step 2, then ±1 around best)
    let mut c_sx = tf.sx;
    let mut c_sy = tf.sy;
    let step_c: isize = if r_fine >= 2 { 2 } else { 1 };
    let mut dy_f = -r_fine;
    while dy_f <= r_fine {
        let cand_sy = (tf.sy as isize + dy_f).max(0) as usize;
        let oy = (stride - (cand_sy % stride)) % stride;
        let cy0 = cand_sy.saturating_add(oy) / stride;
        let mut dx_f = -r_fine;
        while dx_f <= r_fine {
            let cand_sx = (tf.sx as isize + dx_f).max(0) as usize;
            let ox = (stride - (cand_sx % stride)) % stride;
            let cx0 = cand_sx.saturating_add(ox) / stride;
            let ap =
                PooledCells::pool_from_highpass(aw, ah, &hp, &aligned_rgba, mode, ox, oy, cx0, cy0);
            let (l, pz, nv) = ap.extract_llrs_and_pilot(&k_tex);
            if pz > best_pz {
                best_pz = pz;
                c_sx = cand_sx;
                c_sy = cand_sy;
                best_sx = cand_sx;
                best_sy = cand_sy;
                best_llrs = l;
                best_nvalid = nv;
            }
            dx_f += step_c;
        }
        dy_f += step_c;
    }
    if step_c == 2 {
        for dy2 in -1isize..=1 {
            let cand_sy = (c_sy as isize + dy2).max(0) as usize;
            let oy = (stride - (cand_sy % stride)) % stride;
            let cy0 = cand_sy.saturating_add(oy) / stride;
            for dx2 in -1isize..=1 {
                if dx2 == 0 && dy2 == 0 {
                    continue;
                }
                let cand_sx = (c_sx as isize + dx2).max(0) as usize;
                let ox = (stride - (cand_sx % stride)) % stride;
                let cx0 = cand_sx.saturating_add(ox) / stride;
                let ap = PooledCells::pool_from_highpass(
                    aw,
                    ah,
                    &hp,
                    &aligned_rgba,
                    mode,
                    ox,
                    oy,
                    cx0,
                    cy0,
                );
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
    }

    // Both `tf.sync_z` and `best_pz` are computed strictly on odd-cell sync pilots (sample-split
    // independent of even-cell payload `z_par`), and every hit is gated by a 24-bit role-bound MAC.
    let pz_thresh = if mode == CarrierMode::RaisedCosine16Super2 { 6.0 } else { 7.5 };
    let z_gate = if tf.sync_z >= 9.0 && best_pz >= 7.0 {
        4.75
    } else if tf.sync_z >= 8.0 || best_pz >= pz_thresh {
        Z_PAR_FAST_GATE
    } else {
        Z_PAR_FORENSIC_GATE
    };
    if let Some(dec) = ebch.decode_osd(&best_llrs, k_author, role, salt, z_gate) {
        let tf_refined = GeoTransform {
            d4: tf.d4,
            sx: best_sx,
            sy: best_sy,
            sync_z: tf.sync_z,
            angle_deg: tf.angle_deg,
            scale: tf.scale,
            pad_x: 0,
            pad_y: 0,
        };
        let ln_e = z_to_log_evalue(dec.z_par, penalty_forensic);
        return Ok(Some(AttributionResult {
            detected: true,
            mod_id: Some(dec.mod_id),
            salt_index: Some(salt),
            carrier_mode: mode,
            pilot_z: best_pz,
            z_par: dec.z_par,
            ln_e_value: ln_e,
            n_valid_llr: best_nvalid,
            geometric_lock: Some(tf_refined),
        }));
    }

    // Per-axis signed-origin fallback: handles all 4 sign combinations (+x/+y, +x/-y, -x/+y, -x/-y)
    // produced by in-place downscales, affine warps, and 8-DOF projective/keystone unwarps.
    let use_pad_x = tf.pad_x > 0 && tf.pad_x < aw / 2;
    let use_pad_y = tf.pad_y > 0 && tf.pad_y < ah / 2;
    if use_pad_x || use_pad_y {
        let base_x = if use_pad_x { tf.pad_x } else { tf.sx };
        let base_y = if use_pad_y { tf.pad_y } else { tf.sy };
        let axis_params = |val: usize, is_pad: bool| -> (usize, usize) {
            if is_pad {
                (val, 0)
            } else {
                let o = (stride - (val % stride)) % stride;
                (o, val.saturating_add(o) / stride)
            }
        };
        let mut p_best_pz = f64::NEG_INFINITY;
        let mut p_best_ox = base_x;
        let mut p_best_oy = base_y;
        let mut p_best_llrs = [0.0f64; 128];
        let mut p_best_nv = 0usize;
        let mut c_ox = base_x;
        let mut c_oy = base_y;

        let mut dy_f = -r_fine;
        while dy_f <= r_fine {
            let cy_v = (base_y as isize + dy_f).max(0) as usize;
            let (oy, cy0) = axis_params(cy_v, use_pad_y);
            let mut dx_f = -r_fine;
            while dx_f <= r_fine {
                let cx_v = (base_x as isize + dx_f).max(0) as usize;
                let (ox, cx0) = axis_params(cx_v, use_pad_x);
                let ap = PooledCells::pool_from_highpass(
                    aw,
                    ah,
                    &hp,
                    &aligned_rgba,
                    mode,
                    ox,
                    oy,
                    cx0,
                    cy0,
                );
                let (l, pz, nv) = ap.extract_llrs_and_pilot(&k_tex);
                if pz > p_best_pz {
                    p_best_pz = pz;
                    c_ox = cx_v;
                    c_oy = cy_v;
                    p_best_ox = cx_v;
                    p_best_oy = cy_v;
                    p_best_llrs = l;
                    p_best_nv = nv;
                }
                dx_f += step_c;
            }
            dy_f += step_c;
        }
        if step_c == 2 {
            for dy2 in -1isize..=1 {
                let cy_v = (c_oy as isize + dy2).max(0) as usize;
                let (oy, cy0) = axis_params(cy_v, use_pad_y);
                for dx2 in -1isize..=1 {
                    if dx2 == 0 && dy2 == 0 {
                        continue;
                    }
                    let cx_v = (c_ox as isize + dx2).max(0) as usize;
                    let (ox, cx0) = axis_params(cx_v, use_pad_x);
                    let ap = PooledCells::pool_from_highpass(
                        aw,
                        ah,
                        &hp,
                        &aligned_rgba,
                        mode,
                        ox,
                        oy,
                        cx0,
                        cy0,
                    );
                    let (l, pz, nv) = ap.extract_llrs_and_pilot(&k_tex);
                    if pz > p_best_pz {
                        p_best_pz = pz;
                        p_best_ox = cx_v;
                        p_best_oy = cy_v;
                        p_best_llrs = l;
                        p_best_nv = nv;
                    }
                }
            }
        }

        let z_gate_pad = if tf.sync_z >= 8.0 || p_best_pz >= pz_thresh {
            Z_PAR_FAST_GATE
        } else {
            Z_PAR_FORENSIC_GATE
        };
        if let Some(dec) = ebch.decode_osd(&p_best_llrs, k_author, role, salt, z_gate_pad) {
            let tf_refined = GeoTransform {
                d4: tf.d4,
                sx: 0,
                sy: 0,
                sync_z: tf.sync_z,
                angle_deg: tf.angle_deg,
                scale: tf.scale,
                pad_x: p_best_ox,
                pad_y: p_best_oy,
            };
            let ln_e = z_to_log_evalue(dec.z_par, penalty_forensic);
            return Ok(Some(AttributionResult {
                detected: true,
                mod_id: Some(dec.mod_id),
                salt_index: Some(salt),
                carrier_mode: mode,
                pilot_z: p_best_pz,
                z_par: dec.z_par,
                ln_e_value: ln_e,
                n_valid_llr: p_best_nv,
                geometric_lock: Some(tf_refined),
            }));
        }
    }

    // Toroidal UV-wrap reassembly fallback: when a texture was toroidally rolled AND then
    // rotated/scaled (e.g. roll(137, 291) + rot 5°), rolling the unwarped image back by
    // (-pad_x, -pad_y) reassembles all 4 wrapped tiles simultaneously to canonical (0, 0).
    if (tf.pad_x > 0 || tf.pad_y > 0) && tf.sync_z >= 5.5 {
        if let Ok(rolled) = roll_rgba(
            aw,
            ah,
            &aligned_rgba,
            -(tf.pad_x as isize) + r_fine,
            -(tf.pad_y as isize) + r_fine,
        ) {
            if let Ok(r_ok) = OklabImage::from_rgba8(aw, ah, &rolled) {
                let mut r_chan = vec![0.0f64; aw * ah];
                for i in 0..(aw * ah) {
                    r_chan[i] = 0.90 * r_ok.l[i] + 0.05 * r_ok.a[i] + 0.05 * r_ok.b[i];
                }
                let r_hp = separable_highpass(aw, ah, &r_chan, &rolled, mode.period());
                let mut r_best_pz = f64::NEG_INFINITY;
                let mut r_best_llrs = [0.0f64; 128];
                let mut r_best_nv = 0usize;
                let mut dy_f = -r_fine;
                while dy_f <= r_fine {
                    let oy = (dy_f + r_fine) as usize;
                    let mut dx_f = -r_fine;
                    while dx_f <= r_fine {
                        let ox = (dx_f + r_fine) as usize;
                        let ap = PooledCells::pool_from_highpass(
                            aw, ah, &r_hp, &rolled, mode, ox, oy, 0, 0,
                        );
                        let (l, pz, nv) = ap.extract_llrs_and_pilot(&k_tex);
                        if pz > r_best_pz {
                            r_best_pz = pz;
                            r_best_llrs = l;
                            r_best_nv = nv;
                        }
                        dx_f += step_c;
                    }
                    dy_f += step_c;
                }
                let z_gate_roll = if tf.sync_z >= 8.0 || r_best_pz >= pz_thresh {
                    Z_PAR_FAST_GATE
                } else {
                    Z_PAR_FORENSIC_GATE
                };
                if let Some(dec) = ebch.decode_osd(&r_best_llrs, k_author, role, salt, z_gate_roll) {
                    let tf_refined = GeoTransform {
                        d4: tf.d4,
                        sx: 0,
                        sy: 0,
                        sync_z: tf.sync_z,
                        angle_deg: tf.angle_deg,
                        scale: tf.scale,
                        pad_x: tf.pad_x,
                        pad_y: tf.pad_y,
                    };
                    let ln_e = z_to_log_evalue(dec.z_par, penalty_forensic);
                    return Ok(Some(AttributionResult {
                        detected: true,
                        mod_id: Some(dec.mod_id),
                        salt_index: Some(salt),
                        carrier_mode: mode,
                        pilot_z: r_best_pz,
                        z_par: dec.z_par,
                        ln_e_value: ln_e,
                        n_valid_llr: r_best_nv,
                        geometric_lock: Some(tf_refined),
                    }));
                }
            }
        }
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn try_unwarped_modes(
    unw: &Image,
    u_ok: &OklabImage,
    k_author: &[u8; KEY_LEN],
    opts: &DetectOptions,
    primary_mode: CarrierMode,
    salt: u8,
    k_tex: &[u8; KEY_LEN],
    ebch: &Ebch128_50,
    penalty_rst: f64,
    angle_deg: f64,
    scale: f64,
) -> Result<Option<AttributionResult>, String> {
    let u_sel = opts
        .carrier_override
        .unwrap_or_else(|| CarrierMode::select_adaptive(unw.w, unw.h, &unw.rgba));
    let mut cmodes = Vec::with_capacity(2);
    cmodes.push(u_sel);
    if opts.carrier_override.is_none() && primary_mode != u_sel {
        // When trim_transparent_border shaves a few pixels off a 1024^2 Super2 image
        // (e.g. 1024 -> 1013), preserve the original image's primary_mode as well.
        cmodes.push(primary_mode);
    }
    for cm in cmodes {
        if unw.w >= cm.period() && unw.h >= cm.period() {
            let cache = ForensicD4Cache::build_from_oklab(u_ok, &unw.rgba, cm);
            if !cache.is_flat {
                let mut tf = cache.match_salt_at(k_tex, 0, 0);
                if angle_deg != 0.0 || scale != 1.0 {
                    tf.angle_deg = angle_deg;
                    tf.scale = scale;
                }
                if tf.sync_z >= 4.4 {
                    if let Some(attr) = try_forensic_candidate(
                        unw,
                        k_author,
                        &opts.role,
                        cm,
                        salt,
                        tf,
                        cache.ds,
                        ebch,
                        penalty_rst,
                    )? {
                        return Ok(Some(attr));
                    }
                }
            }
        }
    }
    Ok(None)
}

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

    // Tier-1 fast path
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

    // Tier-2 + Tier-3 bounded aperiodic forensic search
    if opts.forensic {
        let eligible_modes: Vec<CarrierMode> = modes_to_try
            .iter()
            .copied()
            .filter(|&m| img.w >= m.period() && img.h >= m.period())
            .collect();

        if !eligible_modes.is_empty() {
            // Sample-split multiplicity: odd-cell sync/RST pose proposals are independent of
            // even-cell payload `z_par`, so payload multiplicity is bounded by tested (salt, d4, mode, cand)
            // hypotheses (with 24-bit role-bound BLAKE3 MAC gating every hit).
            let total_branches =
                (SALT_PALETTE_SIZE as f64) * 8.0 * (eligible_modes.len() as f64) * 4.0;
            let penalty_forensic = total_branches.max(1.0).ln();

            let mut best_sync_z = 0.0f64;
            let mut best_for_salt = best_miss.1;
            let mut best_for_mode = best_miss.0;

            // Tier-2 Pass A: Fast primary (0, 0) circular D4 search across all eligible modes
            for &mode in &eligible_modes {
                if opts.carrier_override.is_none()
                    && mode == CarrierMode::RaisedCosine16
                    && img.w >= 1024
                    && img.h >= 1024
                {
                    continue;
                }
                let cache = ForensicD4Cache::build_from_oklab(&ok, &img.rgba, mode);
                if cache.is_flat {
                    continue;
                }

                let mut salt_peaks: Vec<(u8, GeoTransform)> =
                    Vec::with_capacity(SALT_PALETTE_SIZE as usize);
                for salt in 0..SALT_PALETTE_SIZE {
                    let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                    let tf = cache.match_salt_at(&k_tex, 0, 0);
                    if tf.sync_z > best_sync_z {
                        best_sync_z = tf.sync_z;
                        best_for_salt = salt;
                        best_for_mode = mode;
                    }
                    salt_peaks.push((salt, tf));
                }
                salt_peaks.sort_by(|a, b| b.1.sync_z.total_cmp(&a.1.sync_z));
                let sync_med = salt_peaks[salt_peaks.len() / 2].1.sync_z;
                let sync_floor = (sync_med + 0.45).clamp(5.2, 5.8);

                for &(salt, tf) in salt_peaks.iter().take(4) {
                    if tf.sync_z < sync_floor {
                        break;
                    }
                    if let Some(attr) = try_forensic_candidate(
                        img,
                        k_author,
                        &opts.role,
                        mode,
                        salt,
                        tf,
                        cache.ds,
                        ebch,
                        penalty_forensic,
                    )? {
                        return Ok(MarkReport {
                            attribution: attr,
                            binding_integrity,
                        });
                    }
                }
            }

            // Tier-3: Keyed Log-Polar RST + 4-DOF Affine + 8-DOF Projective + Radial Distortion
            if img.w.min(img.h) >= 128 {
                if let Some(rst_spec) = compute_rst_spectrum(&ok, &img.rgba, 16) {
                    let mut all_rst_z = Vec::with_capacity(SALT_PALETTE_SIZE as usize);
                    let mut rst_cands: Vec<(u8, RstEstimate)> = Vec::new();
                    let mut aniso_cands: Vec<(u8, crate::v2::rst::AnisoEstimate)> = Vec::new();
                    for salt in 0..SALT_PALETTE_SIZE {
                        let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                        let pilot = RstPilot::from_key(&k_tex, RST_NUM_TONES);
                        let est = match_rst_pilot_handed(&rst_spec, &pilot);
                        all_rst_z.push(est.z_rst);
                        if est.z_rst >= 3.8 {
                            rst_cands.push((salt, est));
                        }
                        let aest = match_aniso_scale(&rst_spec, &pilot);
                        if aest.z_aniso >= 4.2 && (aest.scale_x - aest.scale_y).abs() >= 0.015 {
                            aniso_cands.push((salt, aest));
                        }
                    }
                    all_rst_z.sort_by(|a, b| a.total_cmp(b));
                    let rst_med = all_rst_z[all_rst_z.len() / 2];
                    rst_cands.sort_by(|a, b| b.1.z_rst.total_cmp(&a.1.z_rst));
                    aniso_cands.sort_by(|a, b| b.1.z_aniso.total_cmp(&a.1.z_aniso));

                    // Sample-split multiplicity: Fourier pose proposals are independent of
                    // even-cell payload `z_par`; conservatively penalize up to 24 evaluated Tier-3 proposals.
                    let penalty_rst = penalty_forensic + 24.0f64.ln();

                    // Excess-peak gate: on unmarked H0 textures all 32 salts cluster tightly around
                    // rst_med (~4.0-4.6), so cap to 2 cheap probes instead of flooding 8+ unwarps.
                    let has_strong_rst = rst_cands
                        .first()
                        .is_some_and(|c| c.1.z_rst >= 5.2 || c.1.z_rst >= rst_med + 0.75);
                    let rst_take = if has_strong_rst {
                        4
                    } else if rst_cands.first().is_some_and(|c| c.1.z_rst >= 4.5) {
                        1
                    } else {
                        0
                    };

                    for (cand_idx, &(salt, est)) in rst_cands.iter().take(rst_take).enumerate() {
                        let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                        let unwarped = unwarp_rst_bilinear(img, est);
                        let u_ok = OklabImage::from_rgba8(unwarped.w, unwarped.h, &unwarped.rgba)?;

                        let u_primary = opts.carrier_override.unwrap_or_else(|| {
                            CarrierMode::select_adaptive(unwarped.w, unwarped.h, &unwarped.rgba)
                        });
                        let mut u_modes = vec![u_primary];
                        if opts.carrier_override.is_none() {
                            if primary_mode != u_primary {
                                u_modes.push(primary_mode);
                            }
                            if est.z_rst >= 5.0 {
                                if let Some(&fb) = u_primary.fallback_modes().first() {
                                    if !u_modes.contains(&fb) {
                                        u_modes.push(fb);
                                    }
                                }
                            }
                        }
                        u_modes.retain(|&m| unwarped.w >= m.period() && unwarped.h >= m.period());

                        for &mode in &u_modes {
                            let u_cache =
                                ForensicD4Cache::build_from_oklab(&u_ok, &unwarped.rgba, mode);
                            if !u_cache.is_flat {
                                let mut tf = u_cache.match_salt_at(&k_tex, 0, 0);
                                tf.angle_deg = est.angle_deg;
                                tf.scale = est.scale;
                                let sz_gate = if est.z_rst >= 6.5 { 4.4 } else { 5.2 };
                                if tf.sync_z >= sz_gate {
                                    if let Some(attr) = try_forensic_candidate(
                                        &unwarped,
                                        k_author,
                                        &opts.role,
                                        mode,
                                        salt,
                                        tf,
                                        u_cache.ds,
                                        ebch,
                                        penalty_rst,
                                    )? {
                                        return Ok(MarkReport {
                                            attribution: attr,
                                            binding_integrity,
                                        });
                                    }
                                }
                            }

                            if est.z_rst >= 5.0
                                && unwarped.w.max(unwarped.h) <= 1024
                                && matches!(
                                    mode,
                                    CarrierMode::RaisedCosine16Super2
                                        | CarrierMode::RaisedCosine16
                                )
                            {
                                let u_lin = LinearCanvasCache::build_from_oklab(
                                    &u_ok,
                                    &unwarped.rgba,
                                    mode,
                                );
                                if !u_lin.is_flat {
                                    let mut tf = u_lin.match_salt(&k_tex);
                                    tf.angle_deg = est.angle_deg;
                                    tf.scale = est.scale;
                                    if tf.sync_z >= 5.5 {
                                        if let Some(attr) = try_forensic_candidate(
                                            &unwarped,
                                            k_author,
                                            &opts.role,
                                            mode,
                                            salt,
                                            tf,
                                            u_lin.ds,
                                            ebch,
                                            penalty_rst,
                                        )? {
                                            return Ok(MarkReport {
                                                attribution: attr,
                                                binding_integrity,
                                            });
                                        }
                                    }
                                }
                            }
                        }

                        // 4-DOF General Affine refinement (only on top-2 strong candidates!)
                        if cand_idx < 2 && has_strong_rst {
                            let pilot = RstPilot::from_key(&k_tex, RST_NUM_TONES);
                            let aff = refine_affine_2x2(&rst_spec, &pilot, est);
                            if aff.score_refined > aff.score_base * 1.15 + 1.0 {
                                let aff_unw = unwarp_affine_bilinear(img, aff);
                                let a_ok =
                                    OklabImage::from_rgba8(aff_unw.w, aff_unw.h, &aff_unw.rgba)?;
                                let a_primary = opts.carrier_override.unwrap_or_else(|| {
                                    CarrierMode::select_adaptive(aff_unw.w, aff_unw.h, &aff_unw.rgba)
                                });
                                let mut a_modes = vec![a_primary];
                                if opts.carrier_override.is_none() {
                                    if primary_mode != a_primary {
                                        a_modes.push(primary_mode);
                                    }
                                    if let Some(&fb) = a_primary.fallback_modes().first() {
                                        if !a_modes.contains(&fb) {
                                            a_modes.push(fb);
                                        }
                                    }
                                }
                                a_modes.retain(|&m| {
                                    aff_unw.w >= m.period() && aff_unw.h >= m.period()
                                });
                                for &mode in &a_modes {
                                    let a_cache = ForensicD4Cache::build_from_oklab(
                                        &a_ok,
                                        &aff_unw.rgba,
                                        mode,
                                    );
                                    if !a_cache.is_flat {
                                        let mut tf = a_cache.match_salt_at(&k_tex, 0, 0);
                                        tf.angle_deg = est.angle_deg;
                                        tf.scale = est.scale;
                                        if tf.sync_z >= 5.2 {
                                            if let Some(attr) = try_forensic_candidate(
                                                &aff_unw,
                                                k_author,
                                                &opts.role,
                                                mode,
                                                salt,
                                                tf,
                                                a_cache.ds,
                                                ebch,
                                                penalty_rst,
                                            )? {
                                                return Ok(MarkReport {
                                                    attribution: attr,
                                                    binding_integrity,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Tier-3b: Sub-millisecond 2D Anisotropic Scale Recovery (`scale_x != scale_y`)
                    for &(salt, aest) in aniso_cands.iter().take(2) {
                        let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                        let unwarped = unwarp_aniso_bilinear(img, aest.scale_x, aest.scale_y);
                        let u_ok = OklabImage::from_rgba8(unwarped.w, unwarped.h, &unwarped.rgba)?;
                        if let Some(attr) = try_unwarped_modes(
                            &unwarped,
                            &u_ok,
                            k_author,
                            opts,
                            primary_mode,
                            salt,
                            &k_tex,
                            ebch,
                            penalty_rst,
                            0.0,
                            0.5 * (aest.scale_x + aest.scale_y),
                        )? {
                            return Ok(MarkReport {
                                attribution: attr,
                                binding_integrity,
                            });
                        }
                    }

                    // Tier-3c & 3d: 8-DOF PGL(3, R) Projective + Radial Lens Distortion (`w,h >= 512`).
                    // Uses strict 32-salt excess-peak ratio (>= 1.35× median) so unmarked H0 images
                    // trigger ZERO projective/radial unwarps!
                    if img.w >= 512 && img.h >= 512 {
                        if let Some(qs) = compute_quadrant_spectra(&ok, &img.rgba) {
                            let mut all_aff: Vec<(u8, crate::v2::rst::AffineEstimate, f64)> =
                                Vec::with_capacity(SALT_PALETTE_SIZE as usize);
                            let mut all_proj: Vec<(u8, crate::v2::rst::ProjectiveEstimate)> =
                                Vec::with_capacity(SALT_PALETTE_SIZE as usize);
                            let mut all_rad: Vec<(u8, crate::v2::rst::RadialEstimate)> =
                                Vec::with_capacity(SALT_PALETTE_SIZE as usize);
                            for salt in 0..SALT_PALETTE_SIZE {
                                let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                                let pilot = RstPilot::from_key(&k_tex, RST_NUM_TONES);
                                let init_est = rst_cands
                                    .iter()
                                    .find(|&&(s, _)| s == salt)
                                    .map(|&(_, e)| e)
                                    .unwrap_or(RstEstimate {
                                        angle_deg: 0.0,
                                        scale: 1.0,
                                        flip_x: false,
                                        z_rst: 0.0,
                                    });
                                let aff = refine_affine_2x2(&rst_spec, &pilot, init_est);
                                let proj = refine_projective_6dof(&qs, &pilot, aff);
                                all_aff.push((salt, aff, proj.score_affine));
                                all_proj.push((salt, proj));
                                let rad = refine_radial_k1(&qs, &pilot);
                                all_rad.push((salt, rad));
                            }

                            // Try top all-32-salt 4-DOF affine lock (catches rot+aniso when isotropic RST was rank > 2!)
                            let mut a_scores: Vec<f64> = all_aff.iter().map(|a| a.2).collect();
                            a_scores.sort_by(|a, b| a.total_cmp(b));
                            let aff_med = a_scores[a_scores.len() / 2].max(1.0);
                            all_aff.sort_by(|a, b| b.2.total_cmp(&a.2));
                            for &(salt, aff, q_score) in all_aff.iter().take(2) {
                                if q_score < aff_med * 1.45 {
                                    break;
                                }
                                let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                                let a_unw = unwarp_affine_bilinear(img, aff);
                                let a_ok = OklabImage::from_rgba8(a_unw.w, a_unw.h, &a_unw.rgba)?;
                                if let Some(attr) = try_unwarped_modes(
                                    &a_unw,
                                    &a_ok,
                                    k_author,
                                    opts,
                                    primary_mode,
                                    salt,
                                    &k_tex,
                                    ebch,
                                    penalty_rst,
                                    0.0,
                                    1.0,
                                )? {
                                    return Ok(MarkReport {
                                        attribution: attr,
                                        binding_integrity,
                                    });
                                }
                            }

                            let mut p_scores: Vec<f64> =
                                all_proj.iter().map(|p| p.1.score_proj).collect();
                            p_scores.sort_by(|a, b| a.total_cmp(b));
                            let proj_med = p_scores[p_scores.len() / 2].max(1.0);
                            all_proj.sort_by(|a, b| b.1.score_proj.total_cmp(&a.1.score_proj));

                            for &(salt, proj) in all_proj.iter().take(2) {
                                if proj.score_proj < (proj_med * 1.35).max(proj.score_affine + 3.0)
                                    || (proj.px_norm.abs() + proj.py_norm.abs()) < 0.008
                                {
                                    break;
                                }
                                let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                                let p_unw = unwarp_projective_bilinear(img, proj);
                                let p_ok =
                                    OklabImage::from_rgba8(p_unw.w, p_unw.h, &p_unw.rgba)?;
                                if let Some(attr) = try_unwarped_modes(
                                    &p_unw,
                                    &p_ok,
                                    k_author,
                                    opts,
                                    primary_mode,
                                    salt,
                                    &k_tex,
                                    ebch,
                                    penalty_rst,
                                    0.0,
                                    1.0,
                                )? {
                                    return Ok(MarkReport {
                                        attribution: attr,
                                        binding_integrity,
                                    });
                                }
                                // 2nd-pass PGL(3, R) residual affine composition: after removing non-linear
                                // perspective tilt, the global spectrum is sharp and catches any ~1-2% residual
                                // linear scale/shear bias, composed algebraically for a single crisp unwarp.
                                if let Some(p_spec) = compute_rst_spectrum(&p_ok, &p_unw.rgba, 512) {
                                    let pilot = RstPilot::from_key(&k_tex, RST_NUM_TONES);
                                    let p_aff = refine_affine_2x2(
                                        &p_spec,
                                        &pilot,
                                        RstEstimate {
                                            angle_deg: 0.0,
                                            scale: 1.0,
                                            flip_x: false,
                                            z_rst: 0.0,
                                        },
                                    );
                                    let [m00, m01, m10, m11] = p_aff.m;
                                    let mdet = m00 * m11 - m01 * m10;
                                    if p_aff.score_refined > p_aff.score_base + 0.5
                                        && mdet.is_finite()
                                        && mdet.abs() > 0.2
                                    {
                                        // A_res = M_res^{-T}
                                        let r00 = m11 / mdet;
                                        let r01 = -m10 / mdet;
                                        let r10 = -m01 / mdet;
                                        let r11 = m00 / mdet;
                                        let [a00, a01, a10, a11] = proj.a;
                                        let iw = img.w as f64;
                                        let ih = img.h as f64;
                                        let mut proj2 = proj;
                                        proj2.a = [
                                            a00 * r00 + a01 * r10,
                                            a00 * r01 + a01 * r11,
                                            a10 * r00 + a11 * r10,
                                            a10 * r01 + a11 * r11,
                                        ];
                                        proj2.px_norm = (r00 * proj.px_norm
                                            + r10 * proj.py_norm * (iw / ih))
                                            .clamp(-0.22, 0.22);
                                        proj2.py_norm = (r01 * proj.px_norm * (ih / iw)
                                            + r11 * proj.py_norm)
                                            .clamp(-0.22, 0.22);
                                        let p_unw2 = unwarp_projective_bilinear(img, proj2);
                                        let p_ok2 = OklabImage::from_rgba8(
                                            p_unw2.w,
                                            p_unw2.h,
                                            &p_unw2.rgba,
                                        )?;
                                        if let Some(attr) = try_unwarped_modes(
                                            &p_unw2,
                                            &p_ok2,
                                            k_author,
                                            opts,
                                            primary_mode,
                                            salt,
                                            &k_tex,
                                            ebch,
                                            penalty_rst,
                                            0.0,
                                            1.0,
                                        )? {
                                            return Ok(MarkReport {
                                                attribution: attr,
                                                binding_integrity,
                                            });
                                        }
                                    }
                                }
                            }

                            let mut r_scores: Vec<f64> =
                                all_rad.iter().map(|r| r.1.score_radial).collect();
                            r_scores.sort_by(|a, b| a.total_cmp(b));
                            let rad_med = r_scores[r_scores.len() / 2].max(1.0);
                            all_rad.sort_by(|a, b| b.1.score_radial.total_cmp(&a.1.score_radial));

                            for &(salt, rad) in all_rad.iter().take(2) {
                                let min_k1 = if rad.score_radial >= rad_med * 2.0 {
                                    0.004
                                } else {
                                    0.012
                                };
                                if rad.score_radial < (rad_med * 1.35).max(rad.score_base + 4.0)
                                    || rad.k1.abs() < min_k1
                                {
                                    break;
                                }
                                let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                                // Probe estimated k1, 2*k1, 3.5*k1, and 4.5*k1 (compensates for quadrant-averaged radial Jacobian damping)
                                let k1_probes: Vec<f64> = if rad.score_radial >= rad_med * 2.0 {
                                    vec![
                                        rad.k1,
                                        (rad.k1 * 2.0).clamp(-0.16, 0.16),
                                        (rad.k1 * 3.5).clamp(-0.16, 0.16),
                                        (rad.k1 * 4.5).clamp(-0.16, 0.16),
                                    ]
                                } else {
                                    vec![rad.k1]
                                };
                                for &k1_try in &k1_probes {
                                    let r_unw = unwarp_radial_bilinear(img, k1_try);
                                    let r_ok =
                                        OklabImage::from_rgba8(r_unw.w, r_unw.h, &r_unw.rgba)?;
                                    if let Some(attr) = try_unwarped_modes(
                                        &r_unw,
                                        &r_ok,
                                        k_author,
                                        opts,
                                        primary_mode,
                                        salt,
                                        &k_tex,
                                        ebch,
                                        penalty_rst,
                                        0.0,
                                        1.0,
                                    )? {
                                        return Ok(MarkReport {
                                            attribution: attr,
                                            binding_integrity,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Tier-3e: Non-Rigid Elastic / Liquify Flow-Field Recovery via Luma's Associative
            // Ornstein-Uhlenbeck Markov-Field Smoother (`v2/elastic.rs`) with up to 4-step anchored
            // fixed-point refinement (output-space halting when residual max_disp < 0.75 px).
            if img.w >= 256 && img.h >= 256 && img.w.max(img.h) <= 1024 {
                if let Some(el_cache) =
                    crate::v2::elastic::ElasticFlowCache::build_from_oklab(&ok, &img.rgba, primary_mode)
                {
                    let mut el_cands: Vec<(u8, crate::v2::elastic::ElasticFlowEstimate)> =
                        Vec::with_capacity(SALT_PALETTE_SIZE as usize);
                    for salt in 0..SALT_PALETTE_SIZE {
                        let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                        let flow = el_cache.estimate_flow(&k_tex);
                        el_cands.push((salt, flow));
                    }
                    let mut el_zs: Vec<f64> = el_cands.iter().map(|c| c.1.mean_z).collect();
                    el_zs.sort_by(|a, b| a.total_cmp(b));
                    let el_med = el_zs[el_zs.len() / 2];
                    el_cands.sort_by(|a, b| b.1.mean_z.total_cmp(&a.1.mean_z));
                    let penalty_elastic = penalty_forensic + 24.0f64.ln();

                    for (salt, flow) in el_cands.into_iter().take(2) {
                        if flow.mean_z < el_med + 0.22
                            || flow.n_locked < 4
                            || flow.max_disp_px < 1.5
                        {
                            break;
                        }
                        let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                        let mut cur_flow = flow;
                        // Up to 4 anchored fixed-point OU refinement steps (each unwarping once
                        // from the original `img` to avoid compounding bilinear blur) with Luma
                        // output-space halting when residual max_disp < 0.75 px.
                        for step in 0..4usize {
                            let el_unw = crate::v2::elastic::unwarp_elastic_bilinear(img, &cur_flow);
                            let el_ok = OklabImage::from_rgba8(el_unw.w, el_unw.h, &el_unw.rgba)?;
                            let pooled = PooledCells::extract_from_oklab(
                                &el_ok,
                                &el_unw.rgba,
                                primary_mode,
                                0,
                                0,
                            );
                            let (llrs, pz, nv) = pooled.extract_llrs_and_pilot(&k_tex);
                            if let Some(dec) =
                                ebch.decode_osd(&llrs, k_author, &opts.role, salt, Z_PAR_FAST_GATE)
                            {
                                let ln_e = z_to_log_evalue(dec.z_par, penalty_elastic);
                                return Ok(MarkReport {
                                    attribution: AttributionResult {
                                        detected: true,
                                        mod_id: Some(dec.mod_id),
                                        salt_index: Some(salt),
                                        carrier_mode: primary_mode,
                                        pilot_z: pz,
                                        z_par: dec.z_par,
                                        ln_e_value: ln_e,
                                        n_valid_llr: nv,
                                        geometric_lock: None,
                                    },
                                    binding_integrity,
                                });
                            }
                            if step == 3 {
                                break;
                            }
                            if let Some(res_cache) =
                                crate::v2::elastic::ElasticFlowCache::build_from_oklab(
                                    &el_ok,
                                    &el_unw.rgba,
                                    primary_mode,
                                )
                            {
                                let res_flow = res_cache.estimate_flow(&k_tex);
                                if res_flow.n_locked < 4
                                    || res_flow.max_disp_px < 0.75
                                    || res_flow.dx.len() != cur_flow.dx.len()
                                {
                                    break;
                                }
                                for i in 0..cur_flow.dx.len() {
                                    cur_flow.dx[i] =
                                        (cur_flow.dx[i] + res_flow.dx[i]).clamp(-48.0, 48.0);
                                    cur_flow.dy[i] =
                                        (cur_flow.dy[i] + res_flow.dy[i]).clamp(-48.0, 48.0);
                                }
                            } else {
                                break;
                            }
                        }
                    }
                }
            }

            // Tier-2 Pass B: Zero-dead-zone Linear-Correlation Canvas (covers up to 2048² for P=16,
            // 4096² for Super2, 1024² for P=8 — zero straddling dead zones, zero wrap bias).
            for &mode in &eligible_modes {
                if !matches!(
                    mode,
                    CarrierMode::RaisedCosine16Super2
                        | CarrierMode::RaisedCosine16
                        | CarrierMode::RaisedCosine8
                ) {
                    continue;
                }
                // Skip impossible / DoS crop-source modes to keep forensic H0 latency bounded:
                // - < 128px side cannot hold 128-bit P=8/P=16/Super2 crops (prevents 7.5s DoS on 15x17),
                // - >= 512² is never a crop of P=8 (< 512²) or P=16 (since >= 1024² embeds as Super2).
                if img.w.min(img.h) < 128
                    || img.w.max(img.h) > 1024
                    || (mode == CarrierMode::RaisedCosine8 && img.w >= 512 && img.h >= 512)
                    || (mode == CarrierMode::RaisedCosine16 && img.w >= 512 && img.h >= 512)
                {
                    continue;
                }
                let lin_cache = LinearCanvasCache::build_from_oklab(&ok, &img.rgba, mode);
                if lin_cache.is_flat {
                    continue;
                }
                let lin_penalty = penalty_forensic + 2.0f64.ln();

                let mut lin_all: Vec<(u8, GeoTransform)> =
                    Vec::with_capacity(SALT_PALETTE_SIZE as usize);
                for salt in 0..SALT_PALETTE_SIZE {
                    let k_tex = derive_texture_key(k_author, &opts.role, salt)?;
                    let tf = lin_cache.match_salt(&k_tex);
                    if tf.sync_z > best_sync_z {
                        best_sync_z = tf.sync_z;
                        best_for_salt = salt;
                        best_for_mode = mode;
                    }
                    lin_all.push((salt, tf));
                }
                lin_all.sort_by(|a, b| b.1.sync_z.total_cmp(&a.1.sync_z));
                let lin_med = lin_all[lin_all.len() / 2].1.sync_z;
                let lin_floor = (lin_med + 0.45).clamp(5.5, 6.0);

                for &(salt, tf) in lin_all.iter().take(3) {
                    if tf.sync_z < lin_floor {
                        break;
                    }
                    if let Some(attr) = try_forensic_candidate(
                        img,
                        k_author,
                        &opts.role,
                        mode,
                        salt,
                        tf,
                        lin_cache.ds,
                        ebch,
                        lin_penalty,
                    )? {
                        return Ok(MarkReport {
                            attribution: attr,
                            binding_integrity,
                        });
                    }
                }
            }

            let fallback_z = if best_sync_z.is_finite() {
                best_sync_z
            } else {
                0.0
            };
            // Cap unverified pilot-only miss e-value at 0.0 (E <= 1.0) so misses never outrank verified MAC decodes
            let ln_e = z_to_log_evalue(fallback_z, penalty_forensic + 2.0).min(0.0);
            return Ok(MarkReport {
                attribution: AttributionResult {
                    detected: false,
                    mod_id: None,
                    salt_index: Some(best_for_salt),
                    carrier_mode: best_for_mode,
                    pilot_z: fallback_z,
                    z_par: 0.0,
                    ln_e_value: ln_e,
                    n_valid_llr: best_miss.3,
                    geometric_lock: None,
                },
                binding_integrity,
            });
        }
    }

    let penalty_fast = (SALT_PALETTE_SIZE as f64).ln() + mode_penalty;
    let fallback_pz = if best_miss.2.is_finite() {
        best_miss.2
    } else {
        0.0
    };
    // Cap unverified pilot-only miss e-value at 0.0 (E <= 1.0) so misses never outrank verified MAC decodes
    let ln_e = z_to_log_evalue(fallback_pz, penalty_fast).min(0.0);
    Ok(MarkReport {
        attribution: AttributionResult {
            detected: false,
            mod_id: None,
            salt_index: Some(best_miss.1),
            carrier_mode: best_miss.0,
            pilot_z: fallback_pz,
            z_par: 0.0,
            ln_e_value: ln_e,
            n_valid_llr: best_miss.3,
            geometric_lock: None,
        },
        binding_integrity,
    })
}

pub fn pool_mod_arbitrary_dependence(reports: &[MarkReport]) -> f64 {
    let log_es: Vec<f64> = reports.iter().map(|r| r.attribution.ln_e_value).collect();
    combine_arbitrary_dependence_log_e(&log_es)
}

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
