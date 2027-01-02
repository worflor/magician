//! M143 pbr-combo-invalid: a `pbr.vfx` material whose static combo breaks the shader's own rules.
//!
//! The material compiler accepts any combination (exit 0, flags kept) and then silently drops the inputs of
//! the feature the rules forbid: F_SHEEN with F_DETAIL compiles and loses `g_tDetail` (proven here, CSDK 13,
//! `tools/fabric_lab.py`). The game has no shader variant for a forbidden pair, so the dropped feature never
//! shows.
//!
//! SOURCE OF THE TABLE (the rules are encoded here, not parsed from the shader at lint time): the compiled
//! shader `shaders/vfx/pbr_pc_50_features.vcs` in `shaders_pc_dir.vpk` (and verified identical to
//! `pbr_vulkan_60_features.vcs`), read with Source 2 Viewer, build 6969 (2027-01-02): the static combo's
//! `FeatureRule` `Allow1` exclusivity groups and `Requires` rules. Five `pbr_pc_50.vfx` rules are kept in
//! [`PRECEDENT_RULES`] as advisory (`Info`) metadata rather than errors because Valve's own build 6969
//! materials ship with them set:
//! - `Requires(F_WRITE_DEPTH_BEFORE_ALPHA_BLENDING, F_TRANSLUCENT)` (306 Valve materials)
//! - `Allow1(F_UNLIT, F_SELF_ILLUM)` (75 Valve materials)
//! - `Allow1(F_SOLID_COLOR_OUTLINE, F_OVERRIDE_NPR_OUTLINE)` (10 Valve materials)
//! - `Allow1(F_UNLIT, F_PAINT_VERTEX_COLORS)` (3 Valve materials)
//! - `Allow1(F_CLOAK, F_DETAIL)` (1 Valve material)
//!
//! Every rule encoded below fires 0 times on all 3,276 Valve `pbr.vfx` materials in build 6969.
//! Parsing the .vcs at lint time was judged out of scope; when a build changes the shader, re-read it and
//! update `EXCLUDES` / `REQUIRES` (the date above is the check).

use resource::kv3::Value;

/// Pairs that may not both be on.
pub const EXCLUDES: &[(&str, &[&str])] = &[
    ("F_TRANSLUCENT", &["F_ALPHA_TEST"]),
    ("F_VERTEX_COLOR", &["F_PAINT_VERTEX_COLORS"]),
    ("F_DISABLE_NPR_OUTLINE", &["F_OVERRIDE_NPR_OUTLINE"]),
    ("F_OVERRIDE_BLOOM_AMOUNT", &["F_TRANSLUCENT"]),
    ("F_SHEEN", &["F_GLASS", "F_CLOAK", "F_PAINT_VERTEX_COLORS", "F_TRANSLUCENT", "F_ADVANCED_TRANSLUCENCY", "F_DETAIL", "F_UNLIT"]),
    ("F_GLASS", &["F_CLOAK", "F_PAINT_VERTEX_COLORS", "F_TRANSLUCENT", "F_ADVANCED_TRANSLUCENCY", "F_DETAIL", "F_UNLIT"]),
    ("F_CLOAK", &["F_PAINT_VERTEX_COLORS", "F_TRANSLUCENT", "F_ADVANCED_TRANSLUCENCY", "F_UNLIT", "F_USE_STATUS_EFFECTS_PROXY"]),
    ("F_DETAIL", &["F_UNLIT", "F_PAINT_VERTEX_COLORS"]),
    ("F_UNLIT", &["F_USE_NPR_LIGHTING"]),
];

/// A flag that needs every `all` and at least one of `any` (empty: no such requirement).
pub struct Requires {
    pub flag: &'static str,
    pub all: &'static [&'static str],
    pub any: &'static [&'static str],
}

pub const REQUIRES: &[Requires] = &[
    Requires { flag: "F_ADDITIVE_BLEND", all: &["F_TRANSLUCENT"], any: &[] },
    Requires { flag: "F_ADVANCED_TRANSLUCENCY", all: &[], any: &["F_TRANSLUCENT", "F_ALPHA_TEST"] },
    Requires { flag: "F_NO_SPECULAR_AT_FULL_ROUGHNESS", all: &["F_USE_NPR_LIGHTING"], any: &[] },
    Requires { flag: "F_OVERRIDE_NPR_OUTLINE", all: &["F_USE_NPR_LIGHTING"], any: &[] },
    Requires { flag: "F_DISABLE_NPR_OUTLINE", all: &["F_USE_NPR_LIGHTING"], any: &[] },
    Requires { flag: "F_SOLID_COLOR_OUTLINE", all: &["F_USE_NPR_LIGHTING"], any: &[] },
    Requires { flag: "F_USE_FRONT_FACE_NORMALS_FOR_BACK_FACES", all: &["F_ALPHA_TEST", "F_RENDER_BACKFACES"], any: &[] },
    Requires { flag: "F_USE_STATUS_EFFECTS_PROXY", all: &[], any: &["F_USE_NPR_LIGHTING", "F_UNLIT", "F_SELF_ILLUM"] },
];

/// A declared `pbr_pc_50.vfx` `FeatureRule` that Valve's own build 6969 materials ship violating.
/// Kept as structured advisory metadata (`Info`) rather than discarded: stock usage shows precedent,
/// not necessarily that the flag is meaningful or harmless in every context.
pub struct PrecedentRule {
    pub lhs: &'static str,
    pub rhs: &'static str,
    pub requires: bool,
    pub valve_6969_hits: usize,
}

pub const PRECEDENT_RULES: &[PrecedentRule] = &[
    PrecedentRule { lhs: "F_WRITE_DEPTH_BEFORE_ALPHA_BLENDING", rhs: "F_TRANSLUCENT", requires: true, valve_6969_hits: 306 },
    PrecedentRule { lhs: "F_UNLIT", rhs: "F_SELF_ILLUM", requires: false, valve_6969_hits: 75 },
    PrecedentRule { lhs: "F_SOLID_COLOR_OUTLINE", rhs: "F_OVERRIDE_NPR_OUTLINE", requires: false, valve_6969_hits: 10 },
    PrecedentRule { lhs: "F_UNLIT", rhs: "F_PAINT_VERTEX_COLORS", requires: false, valve_6969_hits: 3 },
    PrecedentRule { lhs: "F_CLOAK", rhs: "F_DETAIL", requires: false, valve_6969_hits: 1 },
];

/// Whether `REQUIRES` already enforces `lhs => rhs` as an `M143` error on `pbr.vfx`.
pub fn covers_pair(lhs: &str, rhs: &str) -> bool {
    REQUIRES.iter().any(|r| r.flag == lhs && r.all.contains(&rhs))
}

fn active_pbr_flags(vmat: &[u8]) -> Option<Vec<String>> {
    let d = resource::kv3_block(vmat, b"DATA")?.ok()?;
    if !d.get("m_shaderName").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("pbr.vfx")) {
        return None;
    }
    Some(
        d.get("m_intParams")
            .map(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .filter(|p| p.get("m_nValue").and_then(Value::as_f64).unwrap_or(0.0) != 0.0)
            .filter_map(|p| p.get("m_name").and_then(Value::as_str).map(str::to_string))
            .collect(),
    )
}

/// Advisory notes for the five `pbr_pc_50.vfx` rules that Valve's own build 6969 materials also break.
pub fn advisories(vmat: &[u8]) -> Vec<String> {
    let Some(on) = active_pbr_flags(vmat) else { return Vec::new() };
    let is_on = |f: &str| on.iter().any(|x| x == f);
    let mut out = Vec::new();
    for r in PRECEDENT_RULES {
        let hit = if r.requires { is_on(r.lhs) && !is_on(r.rhs) } else { is_on(r.lhs) && is_on(r.rhs) };
        if hit {
            let clause = if r.requires {
                format!("{} is on without {}", r.lhs, r.rhs)
            } else {
                format!("{} is on together with {}", r.lhs, r.rhs)
            };
            out.push(format!(
                "{clause}: pbr.vfx declares this rule, though {} Valve material(s) in build 6969 ship with it (likely a stale or ignored flag)",
                r.valve_6969_hits
            ));
        }
    }
    out
}

const DETAIL_LOST: &str = ": the compiler exits 0 but drops g_tDetail from the compiled material, so the detail layer never shows";
const GENERIC: &str = ": the compiler exits 0 but silently drops the inputs of one of the features, and the game has no shader variant for it, so the material does not render as authored";

/// The problems of one compiled material, `[]` when it is not a pbr material or its combo is legal.
pub fn problems(vmat: &[u8]) -> Vec<String> {
    let Some(Ok(d)) = resource::kv3_block(vmat, b"DATA") else { return Vec::new() };
    if !d.get("m_shaderName").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case("pbr.vfx")) {
        return Vec::new();
    }
    let on: Vec<&str> = d
        .get("m_intParams")
        .map(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter(|p| p.get("m_nValue").and_then(Value::as_f64).unwrap_or(0.0) != 0.0)
        .filter_map(|p| p.get("m_name").and_then(Value::as_str))
        .collect();
    let is_on = |f: &str| on.contains(&f);
    let mut out = Vec::new();
    for (a, bs) in EXCLUDES {
        if !is_on(a) {
            continue;
        }
        for b in bs.iter().filter(|b| is_on(b)) {
            out.push(format!("{a} together with {b} is not a combination the shader allows (at most one of them)"));
        }
    }
    for r in REQUIRES {
        if !is_on(r.flag) {
            continue;
        }
        let lacking: Vec<&str> = r.all.iter().copied().filter(|f| !is_on(f)).collect();
        if !lacking.is_empty() {
            out.push(format!("{} needs {} on", r.flag, lacking.join(" and ")));
        }
        if !r.any.is_empty() && !r.any.iter().any(|f| is_on(f)) {
            out.push(format!("{} needs one of {} on", r.flag, r.any.join(", ")));
        }
    }
    out.into_iter().map(|m| format!("{m}{}", if m.starts_with("F_SHEEN together with F_DETAIL") { DETAIL_LOST } else { GENERIC })).collect()
}
