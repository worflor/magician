//! A material as data: a `.vmat` source (KeyValues 1, `"Layer0" { ... }`, or KV3 text) or a compiled `.vmat_c`
//! (its `DATA` block, and from its `RED2` edit info the source images it was compiled from), read into one shape so
//! two can be compared, a setup carried to another project, and a compile held to its source.
//!
//! Names on the two sides differ. A source names its inputs `Texture<Role><layer>` (`TextureColor1`) and the compiler
//! packs them into the shader's texture slots (`g_tColor`), several inputs to one slot: `ROUTES` is that packing for
//! Deadlock's `pbr.vfx`, as measured on CSDK 13 against probe materials (docs/reference/engine.md, Materials).
//! Parameters (`g_fl*`, `g_v*`, `g_n*`, `g_b*`) and features (`F_*`) keep their names. The compiler keeps every
//! parameter and feature it is given, known to the shader or not, so a compiled material does not say which ones
//! the shader reads.

use crate::kv3::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Material {
    /// The material's own path (`materials/x/y.vmat`), when the file says it.
    pub name: String,
    pub shader: String,
    /// Features (`F_*`) and integer parameters, by name.
    pub ints: Vec<(String, i64)>,
    pub floats: Vec<(String, f64)>,
    pub vectors: Vec<(String, [f64; 4])>,
    /// Compiled: slot (`g_tColor`) to texture (`...vtex`). Source: input (`TextureColor1`) to image or `.vtex`.
    pub textures: Vec<(String, String)>,
    /// Source inputs given as a colour instead of an image (`"TextureRoughness1" "[1 1 1 0]"`).
    pub constants: Vec<(String, [f64; 4])>,
    /// Dynamic parameters, each with its expression (a compiled one read back, `expression::text`).
    pub dynamic: Vec<(String, String)>,
    /// Compiled only: the dynamic parameters whose expression didn't read, which `dynamic` holds the reason of.
    pub unread: Vec<String>,
    /// Compiled only: the source images the compile read (`RED2` image arguments), Valve's defaults left out.
    pub inputs: Vec<String>,
    /// Compiled only: the render attributes a dynamic expression reads (`$ent_abs_velocity`).
    pub render_attributes: Vec<String>,
    /// Source keys that are none of the above.
    pub other: Vec<(String, String)>,
    pub compiled: bool,
}

/// One input of Deadlock's `pbr.vfx` and where the compiler puts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    /// The source input without its layer digit (`TextureColor`).
    pub input: &'static str,
    /// The slot it lands in, and the channels of that slot it fills (`rgb`, `a`, `r`...).
    pub slot: &'static str,
    pub channels: &'static str,
    /// The features that send it elsewhere, when any does: under one the input is in `alt_slot`.`alt_channels`.
    pub unless: &'static [&'static str],
    /// The features it takes to be in `slot` at all: without one it is in `alt_slot`, or, with none, the shader does not
    /// read the input and the compiler drops its image without a word.
    pub with: &'static [&'static str],
    pub alt_slot: &'static str,
    pub alt_channels: &'static str,
    /// What the channel means to the shader.
    pub meaning: &'static str,
    /// The layer a source writes after the name (`TextureColor1`); a few inputs have none (`TextureDetail`), and
    /// written with one they are not read.
    pub layer: &'static str,
}

const fn r(input: &'static str, slot: &'static str, channels: &'static str, meaning: &'static str) -> Route {
    Route { input, slot, channels, unless: &[], with: &[], alt_slot: "", alt_channels: "", meaning, layer: "1" }
}

const NPR: &[&str] = &["F_USE_NPR_LIGHTING"];
const ALT: &[&str] = &["F_USE_STATUS_EFFECTS_PROXY", "F_USE_NPR_LIGHTING"];

/// Deadlock `pbr.vfx`'s packing, measured on CSDK 13 (probe materials with one pattern per input, every compiled
/// channel matched against every input channel; docs/reference/engine.md, Materials).
pub const ROUTES: &[Route] = &[
    r("TextureColor", "g_tColor", "rgb", "albedo (sRGB)"),
    Route { unless: &["F_TRANSLUCENT", "F_ALPHA_TEST"], alt_slot: "g_tMetalness", alt_channels: "r", ..r("TextureMetalness", "g_tColor", "a", "metalness") },
    r("TextureTranslucency", "g_tColor", "a", "coverage (alpha)"),
    r("TextureNormal", "g_tNormalRoughness", "rg", "normal, hemi-octahedral"),
    r("TextureRoughness", "g_tNormalRoughness", "b", "roughness (mips filtered by the normal's variance)"),
    Route { with: &["F_SHEEN"], ..r("TextureSheenColor", "g_tSheen", "rgb", "sheen colour") },
    Route { with: &["F_SHEEN"], ..r("TextureSheenRoughness", "g_tSheen", "a", "sheen roughness") },
    Route { with: NPR, alt_slot: "g_tTintMask", alt_channels: "r", ..r("TextureTintMask", "g_tTintMaskRimLightMask", "r", "colour-tint mask") },
    Route { with: NPR, ..r("TextureRimLightMask", "g_tTintMaskRimLightMask", "g", "rim-light mask (the rim's strength is the scene's)") },
    r("TextureSelfIllumMask", "g_tSelfIllumMask", "r", "self-illumination mask"),
    r("TextureAmbientOcclusion", "g_tAmbientOcclusion", "r", "ambient occlusion"),
    Route { with: NPR, ..r("TextureNprOutlineMask", "g_tNprOutlineMask", "r", "outline mask") },
    Route { with: NPR, ..r("TextureNprTramsissiveColor", "g_tNprTransmissiveColor", "rgb", "NPR transmissive colour (Valve's spelling)") },
    Route { with: ALT, ..r("TextureAltColor", "g_tAltColor_Reveal", "rgb", "second albedo (sRGB), shown by g_flAltTextureAmount") },
    Route { with: ALT, layer: "", ..r("TextureAltTextureReveal", "g_tAltColor_Reveal", "a", "the order the second albedo comes in") },
    Route { with: &["F_ADVANCED_TRANSLUCENCY"], ..r("TextureAltTranslucency", "g_tAltTranslucency", "r", "second coverage") },
    Route { with: &["F_JITTER_VERTICES"], layer: "", ..r("TextureJitterMask", "g_tJitterMask", "r", "how far the jitter moves each vertex") },
    Route { with: &["F_DETAIL"], layer: "", ..r("TextureDetail", "g_tDetail", "rgb", "detail colour") },
    Route { with: &["F_DETAIL"], layer: "", ..r("TextureDetailMask", "g_tMasks1", "r", "detail mask") },
    Route { with: &["F_GLASS"], ..r("TextureGlassMask", "g_tGlass", "r", "glass mask") },
];

impl Route {
    /// The slot and channels under the material's features.
    pub fn place(&self, m: &Material) -> (&'static str, &'static str) {
        if self.unless.iter().any(|f| m.int(f).unwrap_or(0) != 0) || !self.alt_slot.is_empty() && self.missing(m).is_some() {
            (self.alt_slot, self.alt_channels)
        } else {
            (self.slot, self.channels)
        }
    }

    /// A feature the input needs to be read into `slot`, and the material does not set.
    pub fn missing(&self, m: &Material) -> Option<&'static str> {
        self.with.iter().find(|f| m.int(f).unwrap_or(0) == 0).copied()
    }

    /// The input as a source names it on the first layer: `TextureColor1`, `TextureDetail`.
    pub fn key(&self) -> String {
        format!("{}{}", self.input, self.layer)
    }
}

/// A source input's name without its layer digits: `TextureColor1` is `TextureColor`.
pub fn input_role(key: &str) -> &str {
    key.trim_end_matches(|c: char| c.is_ascii_digit())
}

pub fn route_of(key: &str) -> Option<&'static Route> {
    let role = input_role(key);
    ROUTES.iter().find(|r| r.input.eq_ignore_ascii_case(role))
}

impl Material {
    pub fn int(&self, k: &str) -> Option<i64> {
        self.ints.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| *v)
    }
    pub fn float(&self, k: &str) -> Option<f64> {
        self.floats.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| *v)
    }
    pub fn vector(&self, k: &str) -> Option<[f64; 4]> {
        self.vectors.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| *v)
    }
    pub fn texture(&self, k: &str) -> Option<&str> {
        self.textures.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
    /// The features (`F_*`) set to anything but 0.
    pub fn features(&self) -> Vec<(&str, i64)> {
        self.ints.iter().filter(|(n, v)| n.starts_with("F_") && *v != 0).map(|(n, v)| (n.as_str(), *v)).collect()
    }
    fn sort(&mut self) {
        self.ints.sort_by(|a, b| a.0.cmp(&b.0));
        self.floats.sort_by(|a, b| a.0.cmp(&b.0));
        self.vectors.sort_by(|a, b| a.0.cmp(&b.0));
        self.textures.sort_by(|a, b| a.0.cmp(&b.0));
        self.constants.sort_by(|a, b| a.0.cmp(&b.0));
        self.dynamic.sort_by(|a, b| a.0.cmp(&b.0));
        self.other.sort_by(|a, b| a.0.cmp(&b.0));
        self.inputs.sort();
        self.inputs.dedup();
    }
}

fn vec4(v: &[f64]) -> [f64; 4] {
    let g = |i: usize| v.get(i).copied().unwrap_or(0.0);
    [g(0), g(1), g(2), g(3)]
}

/// A compiled `.vmat_c`.
pub fn from_compiled(data: &[u8]) -> Result<Material, String> {
    let d = crate::kv3_block(data, b"DATA").ok_or("no DATA block: not a compiled material")??;
    if d.get("m_shaderName").is_none() {
        return Err("DATA holds no m_shaderName: not a compiled material".into());
    }
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let mut m = Material { name: s(&d, "m_materialName"), shader: s(&d, "m_shaderName"), compiled: true, ..Material::default() };
    for p in d.get("m_intParams").map(Value::as_array).unwrap_or(&[]) {
        m.ints.push((s(p, "m_name"), p.get("m_nValue").and_then(Value::as_f64).unwrap_or(0.0) as i64));
    }
    for p in d.get("m_floatParams").map(Value::as_array).unwrap_or(&[]) {
        m.floats.push((s(p, "m_name"), p.get("m_flValue").and_then(Value::as_f64).unwrap_or(0.0)));
    }
    for p in d.get("m_vectorParams").map(Value::as_array).unwrap_or(&[]) {
        m.vectors.push((s(p, "m_name"), vec4(&p.get("m_value").map(Value::numbers).unwrap_or_default())));
    }
    for p in d.get("m_textureParams").map(Value::as_array).unwrap_or(&[]) {
        m.textures.push((s(p, "m_name"), s(p, "m_pValue")));
    }
    m.render_attributes = d.get("m_renderAttributesUsed").map(|v| v.strings().iter().map(|x| x.to_string()).collect()).unwrap_or_default();
    for p in ["m_dynamicParams", "m_dynamicTextureParams"].iter().flat_map(|l| d.get(l).map(Value::as_array).unwrap_or(&[])) {
        let code: &[u8] = match p.get("m_value") {
            Some(Value::Blob(b)) => b,
            _ => &[],
        };
        match crate::expression::text(code, &m.render_attributes) {
            Ok(t) => m.dynamic.push((s(p, "m_name"), t)),
            Err(e) => {
                m.unread.push(s(p, "m_name"));
                m.dynamic.push((s(p, "m_name"), format!("{} compiled bytes that don't read: {e}", code.len())));
            }
        }
    }
    if let Some(Ok(red)) = crate::kv3_block(data, b"RED2") {
        for a in red.get("m_ArgumentDependencies").map(Value::as_array).unwrap_or(&[]) {
            let name = s(a, "m_ParameterName");
            if s(a, "m_ParameterType") == "ImageArg" && !name.starts_with("materials/default/") {
                m.inputs.push(name);
            }
        }
    }
    m.sort();
    Ok(m)
}

/// Structured PBR / shader-feature summary of a Deadlock material for framing, lighting, and diffing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PbrProfile {
    pub has_metalness: bool,
    pub has_normal_roughness: bool,
    pub has_self_illum: bool,
    pub self_illum_scale: f32,
    pub has_sheen: bool,
    pub has_alt_reveal: bool,
    pub has_dynamic_params: bool,
    pub is_npr: bool,
    pub is_translucent: bool,
    pub is_glass: bool,
    pub roughness_scale: f32,
    pub color_tint: [f32; 3],
}

impl Default for PbrProfile {
    fn default() -> Self {
        Self {
            has_metalness: false,
            has_normal_roughness: false,
            has_self_illum: false,
            self_illum_scale: 0.0,
            has_sheen: false,
            has_alt_reveal: false,
            has_dynamic_params: false,
            is_npr: false,
            is_translucent: false,
            is_glass: false,
            roughness_scale: 1.0,
            color_tint: [1.0, 1.0, 1.0],
        }
    }
}

impl PbrProfile {
    /// True when the surface relies on specular/grazing cues (metal, sheen, normal/roughness, or glass)
    /// that read best from oblique angles rather than flat front-on clay framing.
    #[inline]
    pub fn wants_grazing_angle(&self) -> bool {
        self.has_metalness || self.has_sheen || self.is_glass || (self.has_normal_roughness && self.roughness_scale < 0.7)
    }

    /// True when the surface emits light strongly enough to warrant dark-region / bloom verification.
    #[inline]
    pub fn wants_dark_check(&self) -> bool {
        self.has_self_illum && self.self_illum_scale > 0.15
    }
}

impl Material {
    /// Summarize PBR channels and shader features from this material's parameters.
    pub fn pbr_profile(&self) -> PbrProfile {
        let non_default_tex = |slot: &str| {
            self.texture(slot).is_some_and(|p| {
                let low = p.to_ascii_lowercase();
                !low.is_empty() && !low.starts_with("materials/default/")
            })
        };
        let flag = |k: &str| self.int(k).unwrap_or(0) != 0;
        let is_translucent = flag("F_TRANSLUCENT") || flag("F_ALPHA_TEST") || flag("F_ADVANCED_TRANSLUCENCY");
        let is_glass = flag("F_GLASS") || non_default_tex("g_tGlass");
        let is_npr = flag("F_USE_NPR_LIGHTING");
        let has_sheen = flag("F_SHEEN") || non_default_tex("g_tSheen");
        let has_alt_reveal = flag("F_USE_STATUS_EFFECTS_PROXY") || non_default_tex("g_tAltColor_Reveal");
        let has_normal_roughness = non_default_tex("g_tNormalRoughness") || non_default_tex("TextureNormal1");
        let has_metalness = non_default_tex("g_tMetalness")
            || non_default_tex("TextureMetalness1")
            || self.inputs.iter().any(|k| k.to_ascii_lowercase().contains("metalness"))
            || (!is_translucent && self.floats.iter().any(|(k, v)| k.to_ascii_lowercase().contains("metalness") && v.is_finite() && *v > 0.15));
        let mut explicit_si: Option<f32> = None;
        for (k, v) in &self.floats {
            let low = k.to_ascii_lowercase();
            if low.contains("selfillum") && (low.contains("scale") || low.contains("bright") || low.contains("amount")) && v.is_finite() {
                let clamped = (*v as f32).clamp(0.0, 100.0);
                explicit_si = Some(explicit_si.map_or(clamped, |prev| prev.max(clamped)));
            }
        }
        let has_self_illum = flag("F_SELF_ILLUM")
            || non_default_tex("g_tSelfIllumMask")
            || non_default_tex("TextureSelfIllumMask1")
            || explicit_si.is_some_and(|v| v > 0.0)
            || self.shader.to_ascii_lowercase().contains("emissive");
        let self_illum_scale = match explicit_si {
            Some(v) => v,
            None => if has_self_illum { 1.0 } else { 0.0 },
        };
        let roughness_scale = self
            .floats
            .iter()
            .find(|(k, _)| {
                let low = k.to_ascii_lowercase();
                low == "g_flroughnessscalefactor" || low == "g_flroughness"
            })
            .or_else(|| self.floats.iter().find(|(k, _)| k.to_ascii_lowercase().contains("roughness")))
            .map(|(_, v)| if v.is_finite() { (*v as f32).clamp(0.0, 2.0) } else { 1.0 })
            .unwrap_or(1.0);
        let color_tint = self
            .vectors
            .iter()
            .find(|(k, _)| {
                let low = k.to_ascii_lowercase();
                low == "g_vcolortint" || low == "g_vtint" || low.starts_with("g_vcolortint")
            })
            .map(|(_, v)| {
                let c = |x: f64| if x.is_finite() { (x as f32).clamp(0.0, 4.0) } else { 1.0 };
                [c(v[0]), c(v[1]), c(v[2])]
            })
            .unwrap_or([1.0, 1.0, 1.0]);

        PbrProfile {
            has_metalness,
            has_normal_roughness,
            has_self_illum,
            self_illum_scale,
            has_sheen,
            has_alt_reveal,
            has_dynamic_params: !self.dynamic.is_empty(),
            is_npr,
            is_translucent,
            is_glass,
            roughness_scale,
            color_tint,
        }
    }
}

/// One token of KeyValues 1 text.
#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Open,
    Close,
}

fn kv1_tokens(src: &str) -> Result<Vec<Tok>, String> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b.get(i).copied().unwrap_or(0);
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b.get(i) != Some(&b'\n') {
                i += 1;
            }
        } else if c == b'{' {
            out.push(Tok::Open);
            i += 1;
        } else if c == b'}' {
            out.push(Tok::Close);
            i += 1;
        } else if c == b'"' {
            let mut v = Vec::new();
            i += 1;
            loop {
                match b.get(i) {
                    None => return Err("kv1: unterminated string".into()),
                    Some(b'"') => break,
                    Some(b'\\') => {
                        match b.get(i + 1) {
                            Some(b'n') => v.push(b'\n'),
                            Some(b't') => v.push(b'\t'),
                            Some(&x) => v.push(x),
                            None => return Err("kv1: unterminated string".into()),
                        }
                        i += 1;
                    }
                    Some(&x) => v.push(x),
                }
                i += 1;
            }
            i += 1;
            out.push(Tok::Str(String::from_utf8_lossy(&v).into_owned()));
        } else {
            let start = i;
            while i < b.len() && !b.get(i).is_some_and(|x| x.is_ascii_whitespace() || *x == b'{' || *x == b'}' || *x == b'"') {
                i += 1;
            }
            out.push(Tok::Str(String::from_utf8_lossy(b.get(start..i).unwrap_or(&[])).into_owned()));
        }
    }
    Ok(out)
}

/// KeyValues 1 text as nested objects (a repeated key keeps every occurrence, in order).
pub fn parse_kv1(src: &str) -> Result<Value, String> {
    let toks = kv1_tokens(src.trim_start_matches('\u{feff}'))?;
    let mut pos = 0;
    fn object(t: &[Tok], pos: &mut usize, depth: usize) -> Result<Value, String> {
        if depth > 64 {
            return Err("kv1: nested too deep".into());
        }
        let mut m = Vec::new();
        loop {
            match t.get(*pos) {
                None => return Ok(Value::Object(m)),
                Some(Tok::Close) => {
                    *pos += 1;
                    return Ok(Value::Object(m));
                }
                Some(Tok::Open) => return Err("kv1: a block with no key".into()),
                Some(Tok::Str(k)) => {
                    *pos += 1;
                    match t.get(*pos) {
                        Some(Tok::Str(v)) => {
                            *pos += 1;
                            m.push((k.clone(), Value::Str(v.clone())));
                        }
                        Some(Tok::Open) => {
                            *pos += 1;
                            m.push((k.clone(), object(t, pos, depth + 1)?));
                        }
                        _ => return Err(format!("kv1: key {k:?} has no value")),
                    }
                }
            }
        }
    }
    object(&toks, &mut pos, 0)
}

/// The pieces of a number or of a `[...]` list of them.
fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| c.is_ascii_whitespace() || matches!(c, ',' | '[' | ']')).filter(|x| !x.is_empty())
}

/// `[1 0.5 0 1]` or `[1, 0.5, 0, 1]` as numbers, None when it is not a bracketed list of them.
pub fn parse_vector(s: &str) -> Option<[f64; 4]> {
    let t = s.trim();
    let inner = t.strip_prefix('[')?.strip_suffix(']')?;
    let n: Vec<f64> = inner.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|x| !x.is_empty()).map(|x| x.parse::<f64>()).collect::<Result<_, _>>().ok()?;
    if n.is_empty() || n.len() > 4 || !n.iter().all(|x| x.is_finite()) {
        return None;
    }
    Some(vec4(&n))
}

fn scalar_text(v: &Value) -> Option<String> {
    Some(match v {
        Value::Str(s) => s.clone(),
        Value::Int(i) => i.to_string(),
        Value::UInt(u) => u.to_string(),
        Value::Double(d) => d.to_string(),
        Value::Bool(b) => (*b as u8).to_string(),
        Value::Array(a) => format!("[{}]", a.iter().filter_map(Value::as_f64).map(|x| x.to_string()).collect::<Vec<_>>().join(" ")),
        _ => return None,
    })
}

/// A `.vmat` source: KeyValues 1 (`"Layer0" { "shader" "pbr.vfx" ... }`) or KV3 text (`{ Layer0 = { ... } }`).
pub fn from_source(text: &str) -> Result<Material, String> {
    let t = text.trim_start_matches('\u{feff}').trim_start();
    let root = if t.starts_with("<!--") { crate::kv3::parse_text(t)? } else { parse_kv1(t)? };
    // the first layer block: `Layer0` at the root, or the root itself when it already holds the shader
    let layer = root
        .members()
        .iter()
        .find(|(k, v)| k.to_ascii_lowercase().starts_with("layer") && matches!(v, Value::Object(_)))
        .map(|(_, v)| v)
        .or_else(|| root.get("shader").map(|_| &root))
        .ok_or("no Layer0 block and no shader: not a material source")?;
    let mut m = Material::default();
    for (k, v) in layer.members() {
        if k.eq_ignore_ascii_case("DynamicParams") || k.eq_ignore_ascii_case("DynamicTextureParams") {
            for (dk, dv) in v.members() {
                m.dynamic.push((dk.clone(), scalar_text(dv).unwrap_or_default()));
            }
            continue;
        }
        let Some(val) = scalar_text(v) else {
            m.other.push((k.clone(), "{...}".into()));
            continue;
        };
        let lk = k.to_ascii_lowercase();
        // `nan`, `inf` and `1e999` all parse, and are no value of anything a shader takes
        let numeric = k.starts_with("F_") || lk.starts_with("g_") || lk.starts_with("texture") && val.trim().starts_with('[');
        if numeric && words(&val).any(|w| w.parse::<f64>().is_ok_and(|x| !x.is_finite())) {
            return Err(format!("{k} is {val:?}: not a finite number"));
        }
        if lk == "shader" {
            m.shader = val;
        } else if k.starts_with("F_") {
            let x = val.trim().parse::<f64>().map_err(|_| format!("{k} is {val:?}: a feature is a number"))?;
            m.ints.push((k.clone(), x as i64));
        } else if lk.starts_with("texture") {
            match parse_vector(&val) {
                Some(c) => m.constants.push((k.clone(), c)),
                None => m.textures.push((k.clone(), val.replace('\\', "/"))),
            }
        } else if lk.starts_with("g_v") {
            match parse_vector(&val) {
                Some(c) => m.vectors.push((k.clone(), c)),
                None => m.other.push((k.clone(), val)),
            }
        } else if lk.starts_with("g_fl") || lk.starts_with("g_f") {
            match val.trim().parse::<f64>() {
                Ok(x) => m.floats.push((k.clone(), x)),
                Err(_) => m.other.push((k.clone(), val)),
            }
        } else if lk.starts_with("g_n") || lk.starts_with("g_b") || lk.starts_with("g_i") {
            match val.trim().parse::<f64>() {
                Ok(x) => m.ints.push((k.clone(), x as i64)),
                Err(_) => m.other.push((k.clone(), val)),
            }
        } else {
            m.other.push((k.clone(), val));
        }
    }
    if m.shader.is_empty() {
        return Err("the material names no shader".into());
    }
    m.sort();
    Ok(m)
}

/// The compiled slot a source input should land in, under the source's features, and its channels.
/// None for an input ROUTES does not know, and for every input of a shader other than `pbr.vfx` (the routes are its).
pub fn expected_slot(src: &Material, input_key: &str) -> Option<(&'static str, &'static str, &'static Route)> {
    if !src.shader.eq_ignore_ascii_case("pbr.vfx") {
        return None;
    }
    let r = route_of(input_key)?;
    let (s, c) = r.place(src);
    Some((s, c, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAID: &str = "// a comment\n\"Layer0\"\n{\n\t\"shader\"\t\"pbr.vfx\"\n\t\"F_SHEEN\"\t\"1\"\n\t\"TextureColor1\"\t\"materials/x/a_color.png\"\n\t\"TextureMetalness1\"\t\"materials/x/a_metal.png\"\n\t\"TextureNprTramsissiveColor1\"\t\"[0.000000 0.5 0.000000 0.000000]\"\n\t\"g_flSelfIllumScale1\"\t\"1.000\"\n\t\"g_vSheenColorTint1\"\t\"[1 1 1 0]\"\n\t\"DynamicParams\"\n\t{\n\t\t\"g_vSheenColorTint1\"\t\"return float3(1,1,1);\"\n\t}\n}\n";

    #[test]
    fn a_kv1_source_reads_into_its_parts() {
        let m = from_source(MAID).unwrap();
        assert_eq!(m.shader, "pbr.vfx");
        assert_eq!(m.features(), [("F_SHEEN", 1)]);
        assert_eq!(m.textures.len(), 2);
        assert_eq!(m.constants, [("TextureNprTramsissiveColor1".to_string(), [0.0, 0.5, 0.0, 0.0])]);
        assert_eq!(m.float("g_flselfillumscale1"), Some(1.0));
        assert_eq!(m.vector("g_vSheenColorTint1"), Some([1.0, 1.0, 1.0, 0.0]));
        assert_eq!(m.dynamic, [("g_vSheenColorTint1".to_string(), "return float3(1,1,1);".to_string())]);
        assert!(!m.compiled);
    }

    #[test]
    fn a_kv3_source_reads_the_same() {
        let t = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\tLayer0 = \n\t{\n\t\tshader = \"pbr.vfx\"\n\t\tF_SHEEN = 1\n\t\tTextureColor1 = \"materials/x/a_color.png\"\n\t\tg_flSelfIllumScale1 = 1.0\n\t}\n}\n";
        let m = from_source(t).unwrap();
        assert_eq!((m.shader.as_str(), m.features().len(), m.textures.len(), m.float("g_flSelfIllumScale1")), ("pbr.vfx", 1, 1, Some(1.0)));
    }

    #[test]
    fn routes_follow_the_features() {
        let mut m = from_source(MAID).unwrap();
        assert_eq!(expected_slot(&m, "TextureMetalness1").map(|x| (x.0, x.1)), Some(("g_tColor", "a")));
        m.ints.push(("F_TRANSLUCENT".into(), 1));
        assert_eq!(expected_slot(&m, "TextureMetalness1").map(|x| (x.0, x.1)), Some(("g_tMetalness", "r")));
        assert_eq!(expected_slot(&m, "TextureTranslucency1").map(|x| x.0), Some("g_tColor"));
        // alpha test frees the colour's alpha for coverage too; the tint mask is with the rim light exactly when the
        // shader draws one (probed on CSDK 13, and so in all 419 of Valve's hero and prop materials on 6965)
        let mut cut = from_source(MAID).unwrap();
        cut.ints.push(("F_ALPHA_TEST".into(), 1));
        assert_eq!(expected_slot(&cut, "TextureMetalness1").map(|x| (x.0, x.1)), Some(("g_tMetalness", "r")));
        assert_eq!(expected_slot(&cut, "TextureTintMask1").map(|x| x.0), Some("g_tTintMask"));
        cut.ints.push(("F_USE_NPR_LIGHTING".into(), 1));
        cut.ints.push(("F_TRANSLUCENT".into(), 1));
        assert_eq!(expected_slot(&cut, "TextureTintMask1").map(|x| x.0), Some("g_tTintMaskRimLightMask"));
        // the second albedo and its reveal share a slot; only the first is named with its layer
        let (alt, reveal) = (route_of("TextureAltColor1").unwrap(), route_of("TextureAltTextureReveal").unwrap());
        assert_eq!((alt.place(&cut), reveal.place(&cut)), (("g_tAltColor_Reveal", "rgb"), ("g_tAltColor_Reveal", "a")));
        assert_eq!((alt.key(), reveal.key()), ("TextureAltColor1".to_string(), "TextureAltTextureReveal".to_string()));
        assert_eq!(alt.missing(&cut), Some("F_USE_STATUS_EFFECTS_PROXY"));
        assert!(expected_slot(&m, "TextureMagic1").is_none());
        assert_eq!(input_role("TextureColor12"), "TextureColor");
    }

    #[test]
    fn a_compiled_material_reads_its_slots_and_inputs() {
        let data = Value::Object(vec![
            ("m_materialName".into(), Value::Str("materials/x/a.vmat".into())),
            ("m_shaderName".into(), Value::Str("pbr.vfx".into())),
            ("m_intParams".into(), Value::Array(vec![Value::Object(vec![("m_name".into(), Value::Str("F_SHEEN".into())), ("m_nValue".into(), Value::Int(1))])])),
            ("m_vectorParams".into(), Value::Array(vec![Value::Object(vec![("m_name".into(), Value::Str("g_vTint".into())), ("m_value".into(), Value::Array(vec![Value::Double(1.0), Value::Double(0.5), Value::Double(0.0), Value::Double(0.0)]))])])),
            ("m_textureParams".into(), Value::Array(vec![Value::Object(vec![("m_name".into(), Value::Str("g_tColor".into())), ("m_pValue".into(), Value::Str("materials/x/a_color_png_1.vtex".into()))])])),
        ]);
        let red = Value::Object(vec![(
            "m_ArgumentDependencies".into(),
            Value::Array(vec![
                Value::Object(vec![("m_ParameterName".into(), Value::Str("materials/x/a_color.png".into())), ("m_ParameterType".into(), Value::Str("ImageArg".into()))]),
                Value::Object(vec![("m_ParameterName".into(), Value::Str("materials/default/default_color.tga".into())), ("m_ParameterType".into(), Value::Str("ImageArg".into()))]),
            ]),
        )]);
        let b = crate::synth_with(&[], &[(*b"RED2", crate::kv3::encode(&red)), (*b"DATA", crate::kv3::encode(&data))]);
        let m = from_compiled(&b).unwrap();
        assert!(m.compiled);
        assert_eq!(m.texture("g_tColor"), Some("materials/x/a_color_png_1.vtex"));
        assert_eq!(m.vector("g_vTint"), Some([1.0, 0.5, 0.0, 0.0]));
        assert_eq!(m.inputs, ["materials/x/a_color.png"], "Valve's defaults are left out");
        assert!(from_compiled(&crate::synth_with(&[], &[(*b"DATA", crate::kv3::encode(&Value::Object(vec![])))])).is_err());
    }

    #[test]
    fn a_value_that_is_no_finite_number_is_an_error_not_zero() {
        let source = |k: &str, v: &str| from_source(&format!("\"Layer0\" {{ \"shader\" \"pbr.vfx\" \"{k}\" \"{v}\" }}"));
        for (k, v) in [("F_SHEEN", "nan"), ("F_SHEEN", "inf"), ("F_SHEEN", "yes"), ("F_SHEEN", ""), ("g_flX", "inf"), ("g_flX", "1e999"), ("g_nX", "NaN"), ("g_vX", "[1 nan 0 0]"), ("TextureColor1", "[inf 0 0 0]")] {
            let why = source(k, v).unwrap_err();
            assert!(why.contains(k), "{k} {v}: {why}");
        }
        assert_eq!(source("F_SHEEN", " 1.0 ").unwrap().int("F_SHEEN"), Some(1));
        assert_eq!(source("TextureColor1", "materials/nan/inf.png").unwrap().textures.len(), 1);
        assert_eq!(parse_vector("[1 nan]"), None);
    }

    #[test]
    fn broken_text_is_an_error_not_a_panic() {
        for t in ["\"Layer0\" { \"shader\" ", "\"Layer0\" {", "{", "}", "\"a\"", "\"Layer0\" { \"x\" \"1\" }", ""] {
            let _ = from_source(t);
        }
        assert!(from_source("\"Layer0\" { \"x\" \"1\" }").is_err());
        assert_eq!(parse_vector("[1, 2,3]"), Some([1.0, 2.0, 3.0, 0.0]));
        assert_eq!(parse_vector("1 2"), None);
    }

    #[test]
    fn pbr_profile_detects_metal_sheen_emissive_and_grazing_intent() {
        let mut m = Material { shader: "pbr.vfx".into(), compiled: true, ..Material::default() };
        m.ints.push(("F_SHEEN".into(), 1));
        m.ints.push(("F_USE_NPR_LIGHTING".into(), 1));
        m.floats.push(("g_flSelfIllumScale".into(), 2.5));
        m.floats.push(("g_flRoughnessScaleFactor".into(), 0.35));
        m.textures.push(("g_tNormalRoughness".into(), "materials/x/gun_nr.vtex".into()));
        m.textures.push(("g_tSelfIllumMask".into(), "materials/x/gun_emissive.vtex".into()));
        m.vectors.push(("g_vColorTint".into(), [0.9, 0.7, 0.2, 1.0]));
        m.sort();

        let p = m.pbr_profile();
        assert!(p.has_sheen && p.is_npr && p.has_normal_roughness && p.has_self_illum);
        assert!((p.self_illum_scale - 2.5).abs() < 1e-5);
        assert!((p.roughness_scale - 0.35).abs() < 1e-5);
        assert!(p.wants_grazing_angle());
        assert!(p.wants_dark_check());
    }
}
