//! Universal `SubjectSpec` -> `ShotBrief` contract unifying hero parts, weapon/prop skins,
//! VFX phases, Panorama crosshairs/HUD overlays, and audio cues into one cinematography schema.

use crate::body::SubjectKind;
use crate::hud::CrosshairState;
use crate::plan::{wish_for_vfx, VfxFraming, Wish};
use resource::material::PbrProfile;

/// High-level Deadlock asset domain inferred from a VPK path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssetDomain {
    HeroModel,
    WeaponModel,
    PropOrNpcModel,
    MaterialOrTexture,
    VfxParticle,
    HudOrCrosshair,
    Audio,
    Other,
}

/// Classify any Deadlock game/VPK path into its cinematography asset domain.
pub fn classify_mod_path(path: &str) -> AssetDomain {
    let low = path.replace('\\', "/").to_ascii_lowercase();
    if low.ends_with(".vpcf_c") || low.ends_with(".vpcf") || low.starts_with("particles/") {
        AssetDomain::VfxParticle
    } else if low.ends_with(".vsvg_c")
        || low.ends_with(".svg")
        || low.ends_with(".vxml_c")
        || low.ends_with(".vcss_c")
        || low.starts_with("panorama/")
    {
        AssetDomain::HudOrCrosshair
    } else if low.ends_with(".vsnd_c") || low.ends_with(".vsndevts_c") || low.starts_with("sounds/") || low.starts_with("soundevents/") {
        AssetDomain::Audio
    } else if low.ends_with(".vmdl_c") || low.ends_with(".vmdl") {
        if low.contains("models/heroes") && !low.contains("weapon") && !low.contains("viewmodel") {
            AssetDomain::HeroModel
        } else if low.contains("weapon") || low.contains("viewmodel") || low.contains("/guns/") || low.contains("/gun_") {
            AssetDomain::WeaponModel
        } else if low.contains("models/heroes") {
            AssetDomain::HeroModel
        } else {
            AssetDomain::PropOrNpcModel
        }
    } else if low.ends_with(".vmat_c") || low.ends_with(".vmat") || low.ends_with(".vtex_c") {
        AssetDomain::MaterialOrTexture
    } else {
        AssetDomain::Other
    }
}

/// Universal subject specification that any mod diff can compile into a [`ShotBrief`].
#[derive(Debug, Clone, PartialEq)]
pub enum SubjectSpec {
    HeroPart {
        hero: String,
        selector: String,
        pbr: PbrProfile,
    },
    WeaponOrProp {
        model: String,
        kind: SubjectKind,
        attachment: Option<String>,
        pbr: PbrProfile,
    },
    VfxPhase {
        vpcf: String,
        framing: VfxFraming,
        t_start: f64,
        t_peak: f64,
        t_end: f64,
        span: f64,
    },
    HudOverlay {
        path: String,
        is_crosshair: bool,
        states: Vec<CrosshairState>,
    },
    AudioCue {
        event: String,
        vsnd: String,
        duration_s: f64,
    },
}

/// Camera / capture execution strategy recommended by a [`ShotBrief`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraStrategy {
    OfflineStill,
    OfflineCover,
    LiveCueT(cuet::DirectorialMode),
    HudMatrix,
}

/// Unified cinematography & QA brief derived from a [`SubjectSpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct ShotBrief {
    pub label: String,
    pub strategy: CameraStrategy,
    pub wish: Option<Wish>,
    pub focus_window: (f64, f64, f64),
    pub wants_grazing_angle: bool,
    pub wants_dark_check: bool,
    pub qa_checks: Vec<&'static str>,
}

impl ShotBrief {
    /// Compile any [`SubjectSpec`] into a concrete [`ShotBrief`] for `sight::plan`, `LiveDirector`, or `sight::hud`.
    pub fn from_subject(spec: &SubjectSpec) -> Self {
        match spec {
            SubjectSpec::HeroPart { hero, selector, pbr } => {
                let mut checks = vec!["visibility", "silhouette", "headroom"];
                if pbr.wants_grazing_angle() {
                    checks.push("pbr_grazing_specular");
                }
                if pbr.wants_dark_check() {
                    checks.push("emissive_dark_region");
                }
                Self {
                    label: format!("{hero}:{selector}"),
                    strategy: CameraStrategy::OfflineCover,
                    wish: Some(Wish::default()),
                    focus_window: (0.0, 0.5, 1.5),
                    wants_grazing_angle: pbr.wants_grazing_angle(),
                    wants_dark_check: pbr.wants_dark_check(),
                    qa_checks: checks,
                }
            }
            SubjectSpec::WeaponOrProp { model, kind, attachment, pbr } => {
                let mut checks = vec!["visibility", "silhouette"];
                if pbr.wants_grazing_angle() {
                    checks.push("pbr_grazing_specular");
                }
                if pbr.wants_dark_check() {
                    checks.push("emissive_dark_region");
                }
                let wish = match kind {
                    SubjectKind::WeaponProp => Wish { heights: vec![55.0, 80.0], from: (25.0, 65.0), up: (-15.0, 45.0), count: 3, moves: false },
                    SubjectKind::StaticProp => Wish { heights: vec![90.0, 140.0], from: (0.0, 180.0), up: (10.0, 50.0), count: 3, moves: false },
                    _ => Wish::default(),
                };
                let label = match attachment {
                    Some(a) => format!("{model}@{a}"),
                    None => model.clone(),
                };
                Self {
                    label,
                    strategy: CameraStrategy::OfflineCover,
                    wish: Some(wish),
                    focus_window: (0.0, 0.5, 1.5),
                    wants_grazing_angle: pbr.wants_grazing_angle(),
                    wants_dark_check: pbr.wants_dark_check(),
                    qa_checks: checks,
                }
            }
            SubjectSpec::VfxPhase { vpcf, framing, t_start, t_peak, t_end, span } => {
                let mode = match framing {
                    VfxFraming::GroundAoE | VfxFraming::Beam => cuet::DirectorialMode::TacticalMacro,
                    VfxFraming::MuzzleFlash | VfxFraming::ImpactBurst => cuet::DirectorialMode::CinematicDrama,
                    VfxFraming::CastWindup => cuet::DirectorialMode::IndividualSkill,
                    VfxFraming::ProjectileTrail | VfxFraming::LingeringSmokeSparks => cuet::DirectorialMode::ContinuityClarity,
                };
                let strategy = if matches!(framing, VfxFraming::ProjectileTrail | VfxFraming::LingeringSmokeSparks) {
                    CameraStrategy::LiveCueT(mode)
                } else {
                    CameraStrategy::OfflineStill
                };
                Self {
                    label: format!("{vpcf}#{framing:?}"),
                    strategy,
                    wish: Some(wish_for_vfx(*framing, *span, None)),
                    focus_window: {
                        let s = if t_start.is_finite() { t_start.max(0.0) } else { 0.0 };
                        let e = if t_end.is_finite() { t_end.max(s) } else { s };
                        let p = if t_peak.is_finite() { t_peak.clamp(s, e) } else { 0.5 * (s + e) };
                        (s, p, e)
                    },
                    wants_grazing_angle: false,
                    wants_dark_check: matches!(framing, VfxFraming::MuzzleFlash | VfxFraming::ImpactBurst | VfxFraming::Beam),
                    qa_checks: vec!["vfx_contrast", "vfx_bloom_clip", "silhouette_retention"],
                }
            }
            SubjectSpec::HudOverlay { path, is_crosshair, .. } => Self {
                label: path.clone(),
                strategy: CameraStrategy::HudMatrix,
                wish: None,
                focus_window: (0.0, 0.0, 0.0),
                wants_grazing_angle: false,
                wants_dark_check: true,
                qa_checks: if *is_crosshair {
                    vec!["wcag_contrast", "center_parity", "head_obscuration", "multi_state"]
                } else {
                    vec!["wcag_contrast", "layout_safe_zone"]
                },
            },
            SubjectSpec::AudioCue { event, duration_s, .. } => {
                let dur = if duration_s.is_finite() && *duration_s > 0.0 { *duration_s } else { 1.0 };
                Self {
                    label: event.clone(),
                    strategy: CameraStrategy::LiveCueT(cuet::DirectorialMode::ContinuityClarity),
                    wish: None,
                    focus_window: (0.0, dur * 0.25, dur),
                    wants_grazing_angle: false,
                    wants_dark_check: false,
                    qa_checks: vec!["audio_trigger_sync"],
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_mod_domains_and_builds_tailored_shot_briefs() {
        assert_eq!(classify_mod_path("particles/abilities/seven_ult.vpcf_c"), AssetDomain::VfxParticle);
        assert_eq!(classify_mod_path("panorama/images/hud/crosshair.vsvg_c"), AssetDomain::HudOrCrosshair);
        assert_eq!(classify_mod_path("models/weapons/haze_smg.vmdl_c"), AssetDomain::WeaponModel);
        assert_eq!(classify_mod_path("models/heroes/viscous/viscous.vmdl_c"), AssetDomain::HeroModel);
        assert_eq!(classify_mod_path("models/npc/trooper.vmdl_c"), AssetDomain::PropOrNpcModel);
        assert_eq!(classify_mod_path("soundevents/hero/haze.vsndevts_c"), AssetDomain::Audio);

        let vfx_brief = ShotBrief::from_subject(&SubjectSpec::VfxPhase {
            vpcf: "particles/seven/ult.vpcf_c".into(),
            framing: VfxFraming::GroundAoE,
            t_start: 0.2,
            t_peak: 1.0,
            t_end: 3.0,
            span: 220.0,
        });
        assert!(vfx_brief.wish.as_ref().unwrap().up.0 >= 50.0);
        assert!(vfx_brief.qa_checks.contains(&"vfx_contrast"));

        let hud_brief = ShotBrief::from_subject(&SubjectSpec::HudOverlay {
            path: "panorama/images/hud/reticle.vsvg_c".into(),
            is_crosshair: true,
            states: vec![CrosshairState::Idle, CrosshairState::Spread(6.0)],
        });
        assert_eq!(hud_brief.strategy, CameraStrategy::HudMatrix);
        assert!(hud_brief.qa_checks.contains(&"center_parity"));
    }
}
