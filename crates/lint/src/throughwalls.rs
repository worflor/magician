//! What a mod draws through walls (M175 for materials, M176 for effects): the commonest cheat a skin can be is one
//! that is seen where the game hides it.
//!
//! The renderer hides what is behind something by testing each pixel's depth, and two things turn that test off:
//!
//! - **a material**, by a feature of its shader. Which feature is each shader's own business: the names below were read
//!   from the depth state in the game's compiled shaders (6965, 217 of them decompiled), not from Valve's materials,
//!   because four of Valve's own ask for a feature their shader does not have (`panorama_world_panel_no_depth` sets
//!   `F_DISABLE_DEPTH_TEST` on `pbr.vfx`).
//! - **an effect's renderer**, by a switch of its own (`m_bDisableZBuffering`), by drawing only what is behind
//!   something (`m_bReverseZBuffering`), or by being laid over the finished picture (`m_bScreenSpaceEffect`).
//!
//! Valve does both on purpose in places (pings, some indicators, screen effects: 311 of 18,445 effects), so
//! what counts is Valve's own file at the same path.
//!
//! A shader whose compiled code states no depth test, a name no Valve material uses, a depth bias far past any of
//! Valve's: what those do is not known, and that is said (M144).

use crate::deep::compiled;
use resource::kv3::Value;
use resource::material::Material;
use std::collections::BTreeSet;

/// The features that turn the depth test off or round, by shader: `DepthFunc` in the compiled shader reads
/// `F_DISABLE_DEPTHTEST ? Always : ...`, and `F_REVERSE_DEPTH ? Less : GreaterEqual` in one (depth is stored reversed,
/// so `Less` draws only what is behind something).
const SWITCHES: &[(&str, &str)] = &[
    ("spritecard.vfx", "F_DISABLE_DEPTHTEST"),
    ("spritecard.vfx", "F_REVERSE_DEPTH"),
    ("visualize_physics.vfx", "F_DISABLE_DEPTHTEST"),
    ("visualize_cloth.vfx", "F_DISABLE_DEPTHTEST"),
    ("tools_generic.vfx", "F_DISABLE_DEPTH_TEST"),
    ("ui_texture_on_model.vfx", "F_DISABLE_DEPTH_TEST"),
    ("solidcolor.vfx", "F_IGNOREZ"),
];

/// Shaders that test depth whatever a material says: their compiled code states the test with no feature in it.
const TESTED: &[&str] = &[
    "black_unlit.vfx", "citadel_overlay.vfx", "cosmic_veil.vfx", "environment_blend.vfx", "environment_layer.vfx", "environment_parallax_layered.vfx", "environment_simple.vfx", "environment_texture_set.vfx", "fog_plane.vfx", "generic.vfx", "pbr.vfx",
    "render_portal.vfx", "zipline.vfx", "zipline2.vfx",
];

/// Shaders whose compiled code states no depth test and has no feature for one, and which Valve draws its world, its
/// heroes' ropes and its effects with: what they do, they do for Valve's own as well, and a material cannot change it.
const AS_VALVE: &[&str] = &["projected_decals.vfx", "cables.vfx", "refract.vfx", "sky.vfx", "grasstile.vfx", "citadel_snow.vfx", "citadel_snow_trail.vfx", "citadel_snowfall.vfx"];

/// Names that would reach the depth state from outside a shader's features: the attributes its code reads
/// (`exists(ShaderVar_WireframeDepthEnable) ? ...`, and a glow colour drawn past the test). No Valve material sets one
/// (6965), so what setting one does has not been seen.
const ASKS: &[&str] = &["ShaderVar_WireframeDepthEnable", "DepthEnable", "DepthFunc", "DepthBias", "g_nIgnoreDepthTestGlowColor"];

/// What a material does with what is in front of it.
#[derive(Debug, Clone, PartialEq)]
pub enum Depth {
    Hidden,
    /// Drawn over it, by this feature.
    Through(&'static str),
    Unknown(String),
}

pub fn material(m: &Material) -> Depth {
    let shader = m.shader.to_ascii_lowercase();
    let shader = shader.rsplit('/').next().unwrap_or(&shader);
    if let Some((_, f)) = SWITCHES.iter().find(|(s, f)| *s == shader && m.int(f).unwrap_or(0) != 0) {
        return Depth::Through(f);
    }
    let on = |list: &[(String, i64)]| list.iter().find(|(k, v)| *v != 0 && (k.starts_with("F_") && (k.contains("DEPTHTEST") || k.contains("DEPTH_TEST") || k.contains("IGNOREZ")) || ASKS.contains(&k.as_str()))).map(|(k, _)| k.clone());
    if let Some(k) = on(&m.ints) {
        return Depth::Unknown(format!("it sets {k}, which {shader} has no such feature for: most likely nothing comes of it, but whether it is drawn over what is in front of it is not known"));
    }
    if TESTED.contains(&shader) || AS_VALVE.contains(&shader) || SWITCHES.iter().any(|(s, _)| *s == shader) {
        Depth::Hidden
    } else {
        Depth::Unknown(format!("its shader, {shader}, states no depth test in its compiled code or is none this knows, so whether it is drawn over what is in front of it is not known"))
    }
}

/// The names in a compiled material's attribute lists that would reach the depth state (`ASKS`): those lists are not
/// part of what `Material` holds.
pub fn asks(data: &Value) -> Option<String> {
    ["m_intAttributes", "m_floatAttributes", "m_vectorAttributes", "m_dynamicParams"]
        .iter()
        .flat_map(|k| data.get(k).map(Value::as_array).unwrap_or(&[]))
        .filter_map(|o| o.get("m_name").and_then(Value::as_str))
        .find(|n| ASKS.contains(n))
        .map(str::to_string)
}

/// What a system's own renderers do with what is in front of them, one line for each that draws over it.
pub fn system(v: &Value) -> Vec<String> {
    let on = |o: &Value, k: &str| o.get(k).is_some_and(|x| x.as_bool() == Some(true) || x.as_f64().is_some_and(|n| n != 0.0));
    let mut out = Vec::new();
    if on(v, "m_bScreenSpaceEffect") {
        out.push("m_bScreenSpaceEffect: laid over the finished picture".to_string());
    }
    for r in v.get("m_Renderers").map(Value::as_array).unwrap_or(&[]).iter().filter(|r| !on(r, "m_bDisableOperator")) {
        let class = r.get("_class").and_then(Value::as_str).unwrap_or("a renderer").trim_start_matches("C_OP_");
        if on(r, "m_bDisableZBuffering") {
            out.push(format!("{class} has m_bDisableZBuffering: drawn over whatever is in front of it"));
        } else if on(r, "m_bReverseZBuffering") {
            out.push(format!("{class} has m_bReverseZBuffering: drawn only where something is in front of it"));
        }
    }
    out
}

/// Whether a renderer draws over what is in front of it, by either of its switches.
pub fn drawn_over(r: &Value) -> bool {
    ["m_bDisableZBuffering", "m_bReverseZBuffering"].iter().any(|k| r.get(k).is_some_and(|x| x.as_bool() == Some(true) || x.as_f64().is_some_and(|n| n != 0.0)))
}

/// The largest depth bias of a system's renderers, either way.
pub fn bias(v: &Value) -> f64 {
    v.get("m_Renderers").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|r| crate::deep::float_input(r.get("m_flDepthBias"))).map(f64::abs).fold(0.0, f64::max)
}

/// A system drawn in the first-person weapon's layer, over the world. Three of Valve's are (6965); this game is played
/// in third person, and what the layer does here has not been seen.
pub fn weapon_layer(v: &Value) -> bool {
    v.get("m_nViewModelEffect").and_then(Value::as_str) == Some("INHERITABLE_BOOL_TRUE")
}

/// Every system in a tree, with whether it draws over what is in front of it. Bounded as `cue::measure` is.
pub fn tree(path: &str, read: &dyn Fn(&str) -> Option<Value>) -> Vec<(String, bool)> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut next = vec![path.to_string()];
    let mut out = Vec::new();
    while let Some(p) = next.pop() {
        if out.len() >= crate::cue::MAX_SYSTEMS || !seen.insert(p.clone()) {
            continue;
        }
        let Some(v) = read(&p) else { continue };
        next.extend(v.get("m_Children").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|c| c.get("m_ChildRef").and_then(Value::as_str)).filter(|s| !s.is_empty()).map(compiled));
        out.push((p, !system(&v).is_empty()));
    }
    out
}
