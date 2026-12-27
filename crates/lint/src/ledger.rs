//! What of an effect's settings is accounted for (M174). The measure in `cue` reads the settings that say how much a
//! player sees. Every other setting is one of three things, and this file is the list:
//!
//! - **harmless**: whatever it is set to, as much shows as before. The reason stands beside each group.
//! - **harmless within a range**: a setting that hides nothing at the values an effect uses, and everything at others.
//! - **anything else**: a hole in the measure, said with a mark of what it is set to. One that Valve's own effect has
//!   with the same setting cancels out (`cue::compare`), and so does one on a layer nobody needs.
//!
//! So a setting no one has thought of is a hole too, never a pass: the lists say what is known, not what is feared.

use resource::kv3::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Settings of any renderer that change no more than how a picture looks, whatever they are set to.
const LOOKS: &[&str] = &[
    // colour: what it is, not how much. On an additive layer some of these are its light (`added`)
    "m_nColorBlendType", "m_bGammaCorrectVertexColors", "m_bSaturateColorPreAlphaBlend", "m_bTintByGlobalLight", "m_nFogType", "m_bSuppressTint",
    // how one frame of a sheet goes to the next, and whether the empty edge of a frame is drawn with it. Which frames
    // are shown is measured (`frames`)
    "m_bBlendFramesSeq0", "m_bMaxLuminanceBlendingSequence0", "m_nCropTextureOverride",
    // how it is turned: a flat picture is seen from all sides but its edge
    "m_nOrientationType", "m_nOrientationControlPoint", "m_bUseYawWithNormalAligned", "m_flRollScale", "m_flBumpStrength", "m_nVectorFieldForOrientation", "m_bFlipUVBasedOnPitchYaw", "m_bGenerateNormals",
    // the order its own particles are drawn in
    "m_nSortMethod", "m_bSortBySegmentID", "m_bReverseOrder",
    // how a picture bends what is behind it: said with the mark of these where it does (`cue::renderer`)
    "m_flRefractAmount", "m_nRefractBlurRadius", "m_nRefractBlurType", "m_bRefractSolid", "m_bCannotBeRefracted",
    // how a rope is cut and lit, and whether its ends meet
    "m_bClosedLoop", "m_nMinTesselation", "m_bDrawCableCaps", "m_LightingTransform",
    // the least it is on screen: it can only make it larger
    "m_flMinSize", "m_bEnableFadingAndClamping",
    // drawn through walls is M176's
    "m_bDisableZBuffering",
];

/// Where along a rope or trail its texture lies. One that is the same all along shows as much anywhere; of any other,
/// these say which part is seen (`along`).
const ALONG: &[&str] = &[
    "m_flTextureVWorldSize", "m_flTextureVScrollRate", "m_flTextureVOffset", "m_nTextureVParamsCP", "m_flScaleVSizeByControlPointDistance", "m_flScaleVScrollByControlPointDistance", "m_flScaleVOffsetByControlPointDistance", "m_nScaleCP1", "m_nScaleCP2",
    "m_bUseScalarForTextureCoordinate", "m_nScalarFieldForTextureCoordinate", "m_flScalarAttributeTextureCoordScale", "m_bClampV", "m_flTextureRepeatsCircumference", "m_flTextureRepeatsPerSegment",
];

/// Settings of a model an effect draws that change no more than how it looks, whatever they are set to. Its skin and its
/// level of detail are measured (`shape`).
const MODEL_LOOKS: &[&str] = &[
    // what else is drawn on or by it: decals, shadows
    "m_bAcceptsDecals", "m_bDisableShadows", "m_bDisableDepthPrepass", "m_bDisableClothGroundCollision",
    // how it is turned
    "m_bIgnoreNormal", "m_bOrientZ", "m_bLocalScale", "m_vecLocalRotation", "m_bCenterOffset",
];

/// What moves a model: its animation, how that is chosen, and its cloth. An animation can carry it off or draw it in to
/// nothing, and is not read (`models`).
const MOVES: &[&str] = &[
    "m_SequenceName", "m_bAnimated", "m_bForceLoopingAnimation", "m_bManualAnimFrame", "m_bScaleAnimationRate", "m_nAnimationField", "m_nAnimationScaleField", "m_nManualFrameField", "m_flAnimationRate", "m_nAnimationType", "m_ClothEffectName", "m_bEnableClothSimulation",
];

/// Settings of a light that shape how it falls. How strong and how far are measured.
const LIGHT_LOOKS: &[&str] = &["m_bCastShadows", "m_bFog", "m_flFogScale", "m_bRenderSpecular", "m_flFogContribution", "m_nFogLightingMode"];

/// The settings of a texture a renderer draws that `cue` measures or that only say how it lies on the picture.
const TEXTURE: &[&str] = &["m_hTexture", "m_nTextureType", "m_nTextureChannels", "m_nTextureBlendMode", "m_flTextureBlend", "m_bReplaceTextureWithGradient", "m_Gradient", "m_bEnabled", "m_TextureControls"];
const CONTROLS: &[&str] = &[
    // measured: which part of it is seen
    "m_bClampUVs", "m_flFinalTextureOffsetU", "m_flFinalTextureOffsetV", "m_flFinalTextureScaleU", "m_flFinalTextureScaleV", "m_flZoomScale",
    // how it is turned, where on it a particle starts, and how another texture stirs it
    "m_flFinalTextureUVRotation", "m_bRandomizeOffsets", "m_flDistortion", "m_nPerParticleBlend", "m_nPerParticleDistortion", "m_nPerParticleOffsetU", "m_nPerParticleOffsetV", "m_nPerParticleRotation", "m_nPerParticleScale", "m_nPerParticleZoom",
];

/// What `cue` measures of a renderer.
const MEASURED: &[&str] = &[
    "m_flRadiusScale", "m_flAlphaScale", "m_flOverbrightFactor", "m_vecColorScale", "m_vecTexturesInput", "m_nOutputBlendMode", "m_flMaxSize", "m_flStartFadeSize", "m_flEndFadeSize", "m_bRefract", "m_flSelfIllumAmount", "m_flDiffuseAmount", "m_flRadiusTaper",
    "m_flRadiusHeadTaper", "m_flHeadAlphaScale", "m_flTailAlphaScale", "m_vecHeadColorScale", "m_vecTailColorScale", "m_flCenterXOffset", "m_flCenterYOffset", "m_ModelList", "m_vecComponentScale", "m_vecLocalOffset", "m_bIgnoreRadius", "m_hOverrideMaterial", "m_vecProjectedMaterials",
    // which frames of a sheet, and which skin and level of detail of a model
    "m_flAnimationRate", "m_nAnimationType", "m_bAnimateInFPS", "m_nSequenceOverride", "m_nSkin", "m_nLOD",
    "m_bEnableProjectedDepthControls", "m_flMinProjectionDepth", "m_flMaxProjectionDepth", "m_flBrightnessLumens", "m_flBrightnessLumensPerMeter", "m_flIntensity", "m_hLightCookie", "m_flRange", "m_flRadiusMultiplier", "m_vColorBlend", "m_renderRadius",
];

/// Settings that hide nothing within a range, and past it might: the range is Valve's own use of them, rounded out.
const RANGES: &[(&str, f64, f64, &str)] = &[
    // units a picture is pushed towards the camera (up) or away from it in depth: far enough away, all is before it
    ("m_flDepthBias", -100.0, 1e4, "where it draws"),
    // units from a surface within which a picture fades into it
    ("m_flFeatheringMinDist", 0.0, 64.0, "how solid it is"),
    ("m_flFeatheringMaxDist", 0.0, 64.0, "how solid it is"),
    ("m_flFeatheringFilter", 0.0, 1.0, "how solid it is"),
    // a trail's length in units, seconds of its speed, and seconds it takes to grow
    ("m_flMaxLength", 5.0, f64::INFINITY, "how large it is"),
    ("m_flMinLength", 0.0, f64::INFINITY, "how large it is"),
    ("m_flLengthScale", 0.02, f64::INFINITY, "how large it is"),
    ("m_flLengthFadeInTime", 0.0, 1.0, "how large it is"),
    // how finely a rope is cut
    ("m_nMaxTesselation", 1.0, f64::INFINITY, "how large it is"),
    // how wide a cone a light fills
    ("m_flInnerConeAngle", 0.0, 180.0, "how large it is"),
    ("m_flOuterConeAngle", 20.0, 180.0, "how large it is"),
    ("m_flConstrainRadiusToLengthRatio", 0.05, f64::INFINITY, "how large it is"),
    // how much of its colour is taken out, how much of its picture is added to itself
    ("m_flDesaturation", 0.0, 1.0, "how bright it is"),
    ("m_flAddSelfAmount", 0.0, f64::INFINITY, "how bright it is"),
    // how far along itself a trail is put, in its own lengths
    ("m_flForwardShift", -1.0, 1.0, "where it draws"),
    // how finely a rope or cable is cut, and how many sides a cable has
    ("m_flTessScale", 0.1, f64::INFINITY, "how large it is"),
    ("m_nRoundness", 1.0, f64::INFINITY, "how large it is"),
    // how far from the edge of a light it starts to fall, in shares of its range
    ("m_flSkirt", 0.0, 1.0, "how bright it is"),
    // how much wider the box is that a model is culled by
    ("m_nSizeCullBloat", 0.0, f64::INFINITY, "when it draws"),
];

/// Settings of a system that change nothing a player sees of it.
const SYSTEM: &[&str] = &[
    // the lists and constants `cue` measures
    "m_Children", "m_Emitters", "m_Renderers", "m_Initializers", "m_Operators", "m_PreEmissionOperators", "m_ForceGenerators", "m_Constraints", "m_ConstantColor", "m_flConstantLifespan", "m_flConstantRadius", "m_nMaxParticles", "m_nInitialParticles", "m_flMaxDrawDistance",
    "m_nSkipRenderControlPoint", "m_nMinCPULevel", "m_nMinGPULevel", "m_flMaxCreationDistance",
    // the editor's preview, and how the file was written
    "m_controlPointConfigurations", "m_Notes", "m_nGroupID",
    // which frame of a sheet a new particle starts on, which `frames` measures
    "m_nConstantSequenceNumber", "m_nConstantSequenceNumber1",
    // how a new particle is turned
    "m_flConstantRotation", "m_flConstantRotationSpeed",
    // the order it is drawn in among other effects, and what it is drawn together with
    "m_bShouldBatch", "m_bShouldSort", "m_flDepthSortBias", "m_nSortOverridePositionCP",
    // names for values: what uses one says so where it does
    "m_NamedValueLocals", "m_NamedValueDomain", "m_bEnableNamedValues", "m_bShouldHitboxesFallbackToRenderBounds", "m_nMinimumFrames", "m_bInfiniteBounds",
    // through walls is M176's
    "m_bScreenSpaceEffect",
];

/// Settings of a system that hide nothing within a range.
const SYSTEM_RANGES: &[(&str, f64, f64, &str)] = &[
    // the longest and shortest step of time it moves by: a longest one shorter than a frame slows it down
    ("m_flMaximumTimeStep", 0.03, f64::INFINITY, "how fast it plays"),
    ("m_flMinimumTimeStep", 0.0, 0.1, "how fast it plays"),
    ("m_flMaximumSimTime", 0.03, f64::INFINITY, "how fast it plays"),
    ("m_flMinimumSimTime", 0.0, 0.1, "how fast it plays"),
    // it sleeps when it has not been drawn for this long
    ("m_flNoDrawTimeToGoToSleep", 0.1, f64::INFINITY, "when it draws"),
    // seconds of it that have gone by when it starts
    ("m_flPreSimulationTime", 0.0, 1.0, "how long it lasts"),
    // where it starts to fade with distance, below zero counted back from where it is no longer drawn
    ("m_flStartFadeDistance", -1000.0, 0.0, "from how far it is seen"),
    ("m_flCullRadius", -1.0, 0.0, "when it draws"),
    // the rules of the engine's own past it runs by: Valve's oldest and up
    ("m_nBehaviorVersion", 5.0, f64::INFINITY, "how fast it plays"),
    // how near to another of its kind it joins that one in place of starting its own
    ("m_flAggregateRadius", -1.0, 2048.0, "when it draws"),
    ("m_nAggregationMinAvailableParticles", 0.0, 128.0, "when it draws"),
];

/// Settings of every function: who wrote it, what of its randomness, and what `cue::runs` reads.
const ANY: &[&str] = &["_class", "m_nOpEndCapState", "m_bDisableOperator", "m_Notes", "m_nOpTimeOffsetSeed", "m_nOpTimeScaleSeed", "m_nToolsState"];

/// A short mark of a function's or value's settings. It goes with what is said to be unmeasured, so that Valve's own
/// settings cancel out in a comparison and other settings of the same function do not. It is taken from what the settings
/// say and not from how they are written: a tool that saves an effect again leaves out what an input doesn't use.
pub fn mark(v: &Value) -> String {
    let mut text = String::new();
    essence(v, &mut text);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("#{h:016x}")
}

fn essence(v: &Value, out: &mut String) {
    let Value::Object(m) = v else {
        match (v, v.as_f64()) {
            // a whole number and the same one with a point, zero of either sign, and a number as a text with six decimals
            // holds it, which is how an effect comes out of a decompiler
            (_, Some(x)) => out.push_str(&if x.abs() < 1.0 { format!("{:.4},", x + 0.0) } else { format!("{x:.4e},") }.replace("-0.0000,", "0.0000,")),
            (Value::Array(a), _) => {
                out.push('[');
                a.iter().for_each(|x| essence(x, out));
                out.push(']');
            }
            _ => out.push_str(&v.to_text()),
        }
        return;
    };
    let kind = v.get("m_nType").and_then(Value::as_str);
    let map = v.get("m_nMapType").and_then(Value::as_str).unwrap_or("PF_MAP_TYPE_DIRECT");
    // what an input of this type reads of its own settings: every one holds all of them, used or not
    let used: Option<Vec<&str>> = match kind {
        Some("PF_TYPE_LITERAL") => Some(vec!["m_flLiteralValue"]),
        Some("PF_TYPE_RANDOM_UNIFORM") => Some(vec!["m_flRandomMin", "m_flRandomMax", "m_bHasRandomSignFlip"]),
        Some("PF_TYPE_RANDOM_BIASED") => Some(vec!["m_flRandomMin", "m_flRandomMax", "m_bHasRandomSignFlip", "m_nBiasType", "m_flBiasParameter"]),
        Some(k) if k.starts_with("PF_TYPE_") => {
            let mut keys: Vec<&str> = match map {
                "PF_MAP_TYPE_DIRECT" => vec![],
                "PF_MAP_TYPE_MULT" => vec!["m_flMultFactor"],
                "PF_MAP_TYPE_CURVE" => vec!["m_Curve", "m_nInputMode"],
                "PF_MAP_TYPE_REMAP" => vec!["m_flInput0", "m_flInput1", "m_flOutput0", "m_flOutput1", "m_nInputMode"],
                _ => vec![],
            };
            let known = map != "PF_MAP_TYPE_REMAP_BIASED" && map != "PF_MAP_TYPE_NOTCHED";
            keys.push("m_nMapType");
            match k {
                "PF_TYPE_CONTROL_POINT_COMPONENT" => keys.extend(["m_nControlPoint", "m_nVectorComponent"]),
                "PF_TYPE_PARTICLE_FLOAT" => keys.push("m_nScalarAttribute"),
                _ => {}
            }
            let plain = ["PF_TYPE_CONTROL_POINT_COMPONENT", "PF_TYPE_PARTICLE_FLOAT", "PF_TYPE_COLLECTION_AGE", "PF_TYPE_PARTICLE_AGE", "PF_TYPE_PARTICLE_AGE_NORMALIZED", "PF_TYPE_PARTICLE_NUMBER", "PF_TYPE_PARTICLE_NUMBER_NORMALIZED"].contains(&k);
            (known && plain).then_some(keys)
        }
        Some("PVEC_TYPE_LITERAL") => Some(vec!["m_vLiteralValue"]),
        Some("PVEC_TYPE_LITERAL_COLOR") => Some(vec!["m_LiteralColor"]),
        Some("PVEC_TYPE_FLOAT_COMPONENTS") => Some(vec!["m_FloatComponentX", "m_FloatComponentY", "m_FloatComponentZ"]),
        Some("PVEC_TYPE_RANDOM_UNIFORM") => Some(vec!["m_vRandomMin", "m_vRandomMax"]),
        Some("PVEC_TYPE_CP_VALUE") => Some(vec!["m_nControlPoint", "m_vCPValueScale"]),
        _ => None,
    };
    let mut keys: Vec<&(String, Value)> = m.iter().filter(|(k, _)| k != "m_Notes" && used.as_ref().is_none_or(|u| k == "m_nType" || u.contains(&k.as_str()))).collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    out.push('{');
    for (k, x) in keys {
        // a setting at zero, off or empty is most often one left out
        if x.as_f64() == Some(0.0) || x.as_bool() == Some(false) || x.as_str() == Some("") || x.as_str() == Some("PF_MAP_TYPE_DIRECT") || x.as_str() == Some("PF_INPUT_MODE_CLAMPED") {
            continue;
        }
        out.push_str(k);
        out.push('=');
        essence(x, out);
        out.push(';');
    }
    out.push('}');
}

/// The least and the most a value can be, when the file says: a number, or a float input that takes nothing from the
/// game. An empty list or a value from the game is None.
pub fn range(v: &Value) -> Option<(f64, f64)> {
    if let Some(x) = v.as_f64() {
        return Some((x, x));
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
    let span = |a: f64, b: f64| Some((a.min(b), a.max(b)));
    match v.get("m_nType").and_then(Value::as_str)? {
        "PF_TYPE_LITERAL" => Some((f("m_flLiteralValue", 0.0), f("m_flLiteralValue", 0.0))),
        "PF_TYPE_RANDOM_UNIFORM" | "PF_TYPE_RANDOM_BIASED" => {
            let (a, b) = (f("m_flRandomMin", 0.0), f("m_flRandomMax", 1.0));
            if v.get("m_bHasRandomSignFlip").and_then(Value::as_bool) == Some(true) { span(-a.abs().max(b.abs()), a.abs().max(b.abs())) } else { span(a, b) }
        }
        _ => match v.get("m_nMapType").and_then(Value::as_str) {
            Some("PF_MAP_TYPE_CURVE") => {
                let ys = || v.at("m_Curve.m_spline").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|p| p.get("y").and_then(Value::as_f64));
                ys().next()?;
                Some((ys().fold(f64::MAX, f64::min), ys().fold(f64::MIN, f64::max)))
            }
            Some("PF_MAP_TYPE_REMAP" | "PF_MAP_TYPE_REMAP_BIASED") => span(f("m_flOutput0", 0.0), f("m_flOutput1", 1.0)),
            _ => None,
        },
    }
}

fn within(v: &Value, lo: f64, hi: f64) -> bool {
    range(v).is_some_and(|(a, b)| a >= lo && b <= hi)
}

fn name(class: &str) -> &str {
    ["C_OP_Render", "C_OP_", "C_INIT_"].iter().find_map(|p| class.strip_prefix(p)).unwrap_or(class)
}

fn hole(out: &mut BTreeSet<String>, what: &str, whose: &str, key: &str, v: &Value) {
    out.insert(format!("{what} ({whose}'s {key}{})", mark(v)));
}

/// What is not accounted for in a setting every function has: how strongly it acts and when. Nothing, for one at full
/// strength from start to end.
fn acting(op: &Value, whose: &str, key: &str, v: &Value, out: &mut BTreeSet<String>) -> bool {
    match key {
        k if ANY.contains(&k) => {}
        "m_flOpStrength" => {
            if !within(v, 1.0, 1.0) {
                hole(out, "how much of a function applies", whose, key, v);
            }
        }
        "m_flOpStartFadeInTime" | "m_flOpEndFadeInTime" | "m_flOpStartFadeOutTime" | "m_flOpEndFadeOutTime" | "m_flOpFadeOscillatePeriod" => {
            if !within(v, 0.0, 0.0) {
                // the four go together, so the mark is the whole function's
                hole(out, "when a function applies", whose, key, op);
            }
        }
        // a random shift of those four alone
        "m_flOpTimeOffsetMin" | "m_flOpTimeOffsetMax" | "m_flOpTimeScaleMin" | "m_flOpTimeScaleMax" => {}
        _ => return false,
    }
    true
}

/// A function whose settings `reads` are measured: what else is set on it.
pub fn function(op: &Value, reads: &[&str], out: &mut BTreeSet<String>) {
    let whose = name(op.get("_class").and_then(Value::as_str).unwrap_or(""));
    for (k, v) in op.members() {
        if !acting(op, whose, k, v, out) && !reads.contains(&k.as_str()) {
            hole(out, "a setting that is not read", whose, k, v);
        }
    }
}

/// The settings of a renderer.
pub fn renderer(r: &Value, out: &mut BTreeSet<String>) {
    let class = r.get("_class").and_then(Value::as_str).unwrap_or("");
    let whose = name(class);
    let light = whose.contains("Light");
    for (k, v) in r.members() {
        let key = k.as_str();
        if acting(r, whose, key, v, out) || MEASURED.contains(&key) || LOOKS.contains(&key) || (whose == "Models" && (MODEL_LOOKS.contains(&key) || MOVES.contains(&key))) || (light && LIGHT_LOOKS.contains(&key)) {
            continue;
        }
        if let Some((_, lo, hi, what)) = RANGES.iter().find(|(n, ..)| *n == key) {
            if !within(v, *lo, *hi) {
                hole(out, what, whose, key, v);
            }
            continue;
        }
        match key {
            // fading into what it touches hides nothing by itself: the distances above do
            "m_nFeatheringMode" => {}
            // hidden by what is before one point of it instead of pixel by pixel
            "VisibilityInputs" => {
                let on = v.get("m_nCPin").and_then(Value::as_f64).is_some_and(|x| x >= 0.0);
                if on {
                    hole(out, "when it draws", whose, "visibility", v);
                }
            }
            // lists the compiler writes empty
            _ if matches!(v, Value::Array(a) if a.is_empty()) => {}
            // said where a picture is drawn (`along`, `added`)
            "m_nHSVShiftControlPoint" | "m_bIgnoreDT" | "m_bReverseZBuffering" => {}
            _ if ALONG.contains(&key) => {}
            "m_bOnlyRenderInEffectsBloomPass" | "m_bStencilTestExclude" | "m_bTintByFOW" if v.as_bool() == Some(false) => {}
            "m_bOnlyRenderInEffectsBloomPass" => hole(out, "how bright it is", whose, "glow alone", v),
            _ => hole(out, "a setting that is not read", whose, key, v),
        }
    }
}

/// The settings of a system itself. `lasts` is how long what it draws is there.
pub fn system(s: &Value, lasts: f64, out: &mut BTreeSet<String>) {
    for (k, v) in s.members() {
        let key = k.as_str();
        if SYSTEM.contains(&key) || key == "_class" {
            continue;
        }
        if let Some((_, lo, hi, what)) = SYSTEM_RANGES.iter().find(|(n, ..)| *n == key) {
            if !within(v, *lo, *hi) {
                hole(out, what, "the system", key, v);
            }
            continue;
        }
        match key {
            // the box it is drawn from inside of: one that holds the effect's own place is only too small or too large
            "m_BoundingBoxMin" if v.numbers().iter().all(|x| *x <= 1.0) => {}
            "m_BoundingBoxMax" if v.numbers().iter().all(|x| *x >= -1.0) => {}
            "m_BoundingBoxMin" | "m_BoundingBoxMax" => hole(out, "from where it is seen", "the system", key, v),
            "m_flStopSimulationAfterTime" if v.as_f64().is_some_and(|x| x >= lasts.min(10.0)) => {}
            // what takes its place when there are too many, or for a player who has set low violence: nothing named
            "m_hFallback" | "m_hLowViolenceDef" | "m_hSnapshot" | "m_nCullReplacementName" if v.as_str() == Some("") => {}
            // the way a picture faces that is laid flat on it: none, and it has no side to be seen from
            "m_ConstantNormal" if v.numbers().iter().map(|x| x * x).sum::<f64>() > 0.01 => {}
            "m_ConstantNormal" => hole(out, "how large it is", "the system", key, v),
            // said below, set or not
            "m_nSnapshotControlPoint" => {}
            "m_flCullFillCost" | "m_nCullControlPoint" if s.get("m_flCullRadius").and_then(Value::as_f64).unwrap_or(0.0) <= 0.0 => {}
            "m_nFallbackMaxCount" if v.as_f64().is_some_and(|x| x < 0.0) => {}
            "m_nViewModelEffect" if v.as_str() == Some("INHERITABLE_BOOL_INHERIT") => {}
            _ if matches!(v, Value::Array(a) if a.is_empty()) => {}
            _ => hole(out, "a setting that is not read", "the system", key, v),
        }
    }
    // an effect that starts from a snapshot takes it from this control point, and from another it may find none
    let starts = |k: &str| s.get(k).map(Value::as_array).unwrap_or(&[]).iter().any(|op| op.get("_class").and_then(Value::as_str).is_some_and(|c| c.contains("Snapshot")) || op.get("m_nSnapshotControlPoint").is_some());
    if starts("m_Initializers") || starts("m_Emitters") || starts("m_Operators") {
        hole(out, "how many it draws", "the system", "m_nSnapshotControlPoint", s.get("m_nSnapshotControlPoint").unwrap_or(&Value::Null));
    }
}

/// Where along a rope or trail its texture lies: a mark of all that says so, or none for one that says nothing.
pub fn along(r: &Value) -> Option<String> {
    let clamp = r.get("m_bClampV").and_then(Value::as_bool) == Some(true);
    // one that runs along it shows all of itself in time, unless it is not repeated
    let set: Vec<(String, Value)> = r.members().iter().filter(|(k, _)| ALONG.contains(&k.as_str()) && (clamp || k != "m_flTextureVScrollRate")).cloned().collect();
    (!set.is_empty()).then(|| mark(&Value::Object(set)))
}

/// What of a picture's colour is its light: one that is laid over the world shows in any colour, and one that is added
/// to it shows by how bright that is.
pub fn added(r: &Value, adds: bool, out: &mut BTreeSet<String>) {
    let whose = name(r.get("_class").and_then(Value::as_str).unwrap_or(""));
    for k in ["m_nColorBlendType", "m_bTintByGlobalLight"].iter().filter(|_| adds) {
        if let Some(v) = r.get(k) {
            hole(out, "how bright it is", whose, k, v);
        }
    }
    // a colour turned by a control point: how bright that leaves it is the point's to say. Valve's are all turned by
    // point 62, which the game sets for the colours of a team
    if let Some(v) = r.get("m_nHSVShiftControlPoint").filter(|v| v.as_f64().is_some_and(|x| x >= 0.0)) {
        if adds || v.as_f64() != Some(62.0) {
            hole(out, "its colour", whose, "m_nHSVShiftControlPoint", v);
        }
    }
    // drawn only where something is before it: not where a player looks at it
    if r.get("m_bReverseZBuffering").and_then(Value::as_bool) == Some(true) {
        hole(out, "when it draws", whose, "m_bReverseZBuffering", &Value::Bool(true));
    }
    // whether a trail is as long as its speed or as the way it goes in a frame, which is sixty times less. Said for
    // both, so that leaving it out is seen as well
    if whose == "Trails" {
        hole(out, "how large it is", whose, "m_bIgnoreDT", &Value::Bool(r.get("m_bIgnoreDT").and_then(Value::as_bool) == Some(true)));
    }
}

/// What is not accounted for in a texture a renderer draws.
pub fn texture(t: &Value, out: &mut BTreeSet<String>) {
    let controls = t.get("m_TextureControls").map(Value::members).unwrap_or(&[]).iter().filter(|(k, _)| !CONTROLS.contains(&k.as_str()));
    for (k, v) in t.members().iter().filter(|(k, _)| !TEXTURE.contains(&k.as_str())).chain(controls) {
        hole(out, "a setting that is not read", "a texture", k, v);
    }
}

/// What is not accounted for in a model a renderer draws: how it moves, and what the list of them says besides.
pub fn models(r: &Value, frames: &crate::frames::Choice, out: &mut BTreeSet<String>) {
    let set: Vec<(String, Value)> = r.members().iter().filter(|(k, _)| MOVES.contains(&k.as_str())).cloned().collect();
    let chosen = frames.of_model();
    if !set.is_empty() {
        out.insert(format!("how large it is (how the model moves{}{chosen})", mark(&Value::Object(set))));
    }
    for (k, v) in r.get("m_ModelList").map(Value::as_array).unwrap_or(&[]).iter().flat_map(Value::members) {
        if !["m_model", "m_flRelativeProbabilityOfSpawn"].contains(&k.as_str()) {
            hole(out, "a setting that is not read", "a model", k, v);
        }
    }
}

/// The settings of a child's entry.
pub fn child(c: &Value, out: &mut BTreeSet<String>) {
    for (k, v) in c.members() {
        if !["m_ChildRef", "m_bEndCap", "m_bDisableChild", "m_nDetailLevel", "m_flDelay"].contains(&k.as_str()) {
            hole(out, "a setting that is not read", "the child", k, v);
        }
    }
}

/// How far a function that only moves particles can carry one that lives `life` seconds: the largest length it holds,
/// a speed counted over that time and a push over half its square. What it holds from the game is where Valve's effect
/// is put as well, and no length. `kills` says it can also take particles away.
pub struct Moves {
    pub units: f64,
    pub kills: bool,
}

pub fn moves(op: &Value, life: f64) -> Moves {
    let class = op.get("_class").and_then(Value::as_str).unwrap_or("");
    let t = if life.is_finite() { life } else { 1.0 };
    let mut out = Moves { units: 0.0, kills: false };
    for (k, v) in op.members() {
        if ANY.contains(&k.as_str()) || k.starts_with("m_flOp") {
            continue;
        }
        if (k.contains("Kill") || k.contains("Cull")) && v.as_bool() != Some(false) {
            out.kills = true;
        }
        // a place in the world and not beside the effect: wherever that is, it is not where the game put the effect
        if k.contains("World") && v.as_bool() == Some(true) {
            out.units = f64::INFINITY;
        }
        let has = |words: &[&str]| words.iter().any(|w| k.contains(w));
        let length = has(&["Offset", "Pos", "Dist", "Radius", "Speed", "Velocity", "Force", "Accel", "Gravity"]);
        // numbers that are no length: a flag, which point, bone or attribute, an angle, a time, a share of its life, how a
        // noise is cut, how it slows down
        if k.starts_with("m_b") || k.starts_with("m_n") || !length && has(&["Time", "Angle", "Rot", "Yaw", "Pitch", "Roll", "Noise", "Exp", "Threshold", "Drag", "Weight", "Tolerance", "Normal", "Axis", "Density", "Orient", "Lerp", "Interp", "Dampen", "PerOrbit", "Percent", "Color"]) {
            continue;
        }
        // a factor of what another function gave
        if has(&["Scale"]) && !has(&["Radius"]) {
            if largest(v) > 10.0 {
                out.units = f64::INFINITY;
            }
            continue;
        }
        let most = largest(v);
        let far = if class.contains("Force") || k.contains("Force") || k.contains("Accel") || k.contains("Gravity") {
            most * t * t / 2.0
        } else if k.contains("Speed") || k.contains("Velocity") || class.contains("Velocity") {
            most * t
        } else {
            most
        };
        out.units = out.units.max(far);
    }
    out
}

/// The largest number of a value that the file itself holds. An input holds many it does not use, so only the ones its
/// type names count.
fn largest(v: &Value) -> f64 {
    if let Some((a, b)) = range(v) {
        return a.abs().max(b.abs());
    }
    let ns = |v: Option<&Value>| v.map(Value::numbers).unwrap_or_default().iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    match (v, v.get("m_nType").and_then(Value::as_str)) {
        (Value::Array(a), _) => a.iter().map(largest).fold(0.0, f64::max),
        (Value::Object(_), Some("PVEC_TYPE_LITERAL" | "PVEC_TYPE_LITERAL_COLOR")) => ns(v.get("m_vLiteralValue")),
        (Value::Object(_), Some("PVEC_TYPE_RANDOM_UNIFORM" | "PVEC_TYPE_RANDOM_UNIFORM_OFFSET")) => ns(v.get("m_vRandomMin")).max(ns(v.get("m_vRandomMax"))),
        (Value::Object(_), Some("PVEC_TYPE_FLOAT_COMPONENTS")) => ["m_FloatComponentX", "m_FloatComponentY", "m_FloatComponentZ"].iter().filter_map(|k| v.get(k)).map(largest).fold(0.0, f64::max),
        (Value::Object(_), Some("PVEC_TYPE_CP_RELATIVE_POSITION")) => ns(v.get("m_vCPRelativePosition")),
        (Value::Object(_), Some("PVEC_TYPE_FLOAT_INTERP_CLAMPED" | "PVEC_TYPE_FLOAT_INTERP_OPEN")) => ns(v.get("m_vInterpOutput0")).max(ns(v.get("m_vInterpOutput1"))),
        // a group of settings, such as the two ends of a path
        (Value::Object(m), None) => m.iter().filter(|(k, _)| ["Offset", "Pos", "Dist", "Radius"].iter().any(|w| k.contains(w))).map(|(_, x)| largest(x)).fold(0.0, f64::max),
        _ => 0.0,
    }
}

/// Every control point a system sets for itself, with a mark of what sets it.
pub fn sets(ops: &mut dyn Iterator<Item = &Value>) -> BTreeMap<i64, String> {
    let mut out = BTreeMap::new();
    for op in ops {
        let class = op.get("_class").and_then(Value::as_str).unwrap_or("");
        if !(class.contains("ControlPoint") || class.contains("CP")) {
            continue;
        }
        let n = |k: &str| op.get(k).and_then(Value::as_f64).map(|x| x as i64);
        if class.ends_with("SetControlPointPositions") {
            out.extend([("m_nCP1", 1), ("m_nCP2", 2), ("m_nCP3", 3), ("m_nCP4", 4)].iter().map(|(k, d)| (n(k).unwrap_or(*d), mark(op))));
        } else if let Some(first) = n("m_nFirstControlPoint") {
            let many = n("m_nNumControlPoints").unwrap_or(1).clamp(1, 64);
            out.extend((first..first.saturating_add(many)).map(|i| (i, mark(op))));
        } else if let Some(cp) = ["m_nOutputCP", "m_nOutputControlPoint", "m_nOutControlPointNumber", "m_nCPOut", "m_nCPOutput"].iter().find_map(|k| n(k)).or_else(|| class.contains("_Set").then(|| n("m_nCP1").or_else(|| n("m_nCP")).unwrap_or(1))) {
            out.insert(cp, mark(op));
        }
    }
    out
}

/// What a system takes from the game: whole control points, by number, and single numbers of one, by its part.
pub fn takes(v: &Value, whole: &mut BTreeSet<i64>, parts: &mut BTreeSet<(i64, i64)>) {
    crate::cue::control_points(v, whole);
    single(v, parts);
}

fn single(v: &Value, parts: &mut BTreeSet<(i64, i64)>) {
    match v {
        Value::Object(m) => {
            if v.get("m_nType").and_then(Value::as_str) == Some("PF_TYPE_CONTROL_POINT_COMPONENT") {
                let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
                parts.insert((n("m_nControlPoint"), n("m_nVectorComponent")));
            }
            // a number that only chooses between colours as bright as each other changes nothing of how much shows
            let colours = v.get("m_nType").and_then(Value::as_str) == Some("PVEC_TYPE_FLOAT_INTERP_GRADIENT") && crate::cue::gradient(v.get("m_Gradient"), crate::cue::brightest).is_some_and(|(least, most)| least >= most * 0.25);
            m.iter().filter(|(k, _)| k != "m_controlPointConfigurations" && !(colours && k == "m_FloatInterp")).for_each(|(_, x)| single(x, parts));
        }
        Value::Array(a) => a.iter().for_each(|x| single(x, parts)),
        _ => {}
    }
}
