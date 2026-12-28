//! What of a hero a mod drew otherwise: its shape, or what is painted on it. `see = changed` aims at it.

use crate::body::Body;
use crate::stage::Read;
use geom::v3::V3;
use resource::kv3::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// How far off the game's own surface a point still lies on it, in units: a compile rounds places to a few hundredths,
/// and a model that went through Blender comes back within a tenth.
const SAME: f64 = 0.4;

/// What a file holds, whatever it is called and whenever it was compiled: a texture's header and pixels.
fn holds(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    match resource::parse(bytes) {
        Ok(r) => {
            r.contents(bytes).for_each(|(_, b)| b.hash(&mut h));
            r.after(bytes).hash(&mut h);
        }
        Err(_) => bytes.hash(&mut h),
    }
    h.finish()
}

/// How a material looks, as a number: its shader and every parameter, with each texture as what it holds. Its own name and
/// its textures' are left out, so a copy under another name looks the same.
fn look(material: &str, read: Read) -> u64 {
    fn go(v: &Value, read: Read, h: &mut DefaultHasher) {
        match v {
            Value::Object(m) => m.iter().filter(|(k, _)| k != "m_materialName").for_each(|(k, v)| {
                k.hash(h);
                go(v, read, h);
            }),
            Value::Array(a) => {
                a.len().hash(h);
                a.iter().for_each(|v| go(v, read, h));
            }
            Value::Str(s) if s.ends_with(".vtex") => match read(&lint::deep::compiled(s)) {
                Some(b) => holds(&b).hash(h),
                None => s.hash(h),
            },
            v => format!("{v:?}").hash(h),
        }
    }
    let mut h = DefaultHasher::new();
    match read(&lint::deep::compiled(material)) {
        Some(b) => match resource::kv3_block(&b, b"DATA") {
            Some(Ok(v)) => go(&v, read, &mut h),
            _ => holds(&b).hash(&mut h),
        },
        None => material.hash(&mut h),
    }
    h.finish()
}

fn looks(b: &Body, read: Read) -> Vec<u64> {
    let mut known: HashMap<&str, u64> = HashMap::new();
    b.surfaces.iter().map(|s| *known.entry(&s.material).or_insert_with(|| look(&s.material, read))).collect()
}

/// Which of a mod's triangles aren't the game's: true for one that lies off the game's own surface, or on a part of it that
/// looks otherwise. Both bodies are in the same pose.
pub fn changed(ours: &Body, read: Read, valve: &Body, valves: Read) -> Vec<bool> {
    let (mine, theirs) = (looks(ours, read), looks(valve, valves));
    let which: Vec<usize> = (0..ours.count()).collect();
    let game = geom::bvh::Bvh::new(valve.mesh.tris.iter().chain(&valve.glass).copied().collect());
    lint::par::map(&which, |&i| {
        let look = ours.surface.get(i).and_then(|s| mine.get(*s as usize));
        let alike = |t: u32| valve.surface.get(t as usize).and_then(|s| theirs.get(*s as usize)) == look;
        let on = |p: V3| game.nearest(p, SAME, &alike).is_some();
        !(on(ours.middle(i)) && ours.tri(i).is_some_and(|t| t.iter().all(|p| on(*p))))
    })
}

/// Semantic change bitflags for a triangle or surface between modded and Valve assets.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChangeMask(pub u16);

impl ChangeMask {
    pub const NONE: u16 = 0;
    pub const GEOMETRY: u16 = 1 << 0;
    pub const MATERIAL_PARAMS: u16 = 1 << 1;
    pub const TEXTURE_ALBEDO: u16 = 1 << 2;
    pub const TEXTURE_NORMAL_ROUGH: u16 = 1 << 3;
    pub const TEXTURE_METAL: u16 = 1 << 4;
    pub const TEXTURE_EMISSIVE: u16 = 1 << 5;
    pub const SHADER_FEATURE: u16 = 1 << 6;

    #[inline]
    pub fn is_changed(self) -> bool {
        self.0 != 0
    }

    #[inline]
    pub fn has(self, bit: u16) -> bool {
        (self.0 & bit) != 0
    }
}

/// Structured semantic diff between a modded body and Valve's stock body.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct DiffReport {
    pub masks: Vec<ChangeMask>,
    pub changed_bounds: Option<geom::v3::Aabb>,
    pub geometry_tris: usize,
    pub material_tris: usize,
    pub albedo_tris: usize,
    pub normal_rough_tris: usize,
    pub metal_tris: usize,
    pub emissive_tris: usize,
    pub shader_tris: usize,
}

impl DiffReport {
    /// Boolean mask of triangles matching any of the requested `ChangeMask` bits.
    pub fn changed_by(&self, bits: u16) -> Vec<bool> {
        self.masks.iter().map(|m| (m.0 & bits) != 0).collect()
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct MaterialSlotsHash {
    parsed: bool,
    all: u64,
    albedo: u64,
    normal_rough: u64,
    metal: u64,
    emissive: u64,
    shader_ints: u64,
    scalar_params: u64,
}

fn hash_tex_value(t: &str, read: Read, h: &mut DefaultHasher) {
    if t.is_empty() {
        return;
    }
    match read(&lint::deep::compiled(t)) {
        Some(b) => {
            1u8.hash(h);
            holds(&b).hash(h);
        }
        None => {
            0u8.hash(h);
            t.hash(h);
        }
    }
}

fn material_slots_hash(material: &str, read: Read) -> MaterialSlotsHash {
    let all = look(material, read);
    let Some(bytes) = read(&lint::deep::compiled(material)) else {
        return MaterialSlotsHash { all, ..Default::default() };
    };
    let Ok(m) = resource::material::from_compiled(&bytes) else {
        return MaterialSlotsHash { all, ..Default::default() };
    };
    let (mut h_alb, mut h_nr, mut h_met, mut h_em, mut h_sh, mut h_sc) = (
        DefaultHasher::new(),
        DefaultHasher::new(),
        DefaultHasher::new(),
        DefaultHasher::new(),
        DefaultHasher::new(),
        DefaultHasher::new(),
    );
    m.shader.hash(&mut h_sh);
    for (k, v) in &m.ints {
        if k.starts_with("F_") {
            k.hash(&mut h_sh);
            v.hash(&mut h_sh);
        } else {
            k.hash(&mut h_sc);
            v.hash(&mut h_sc);
        }
    }
    for (k, v) in &m.floats {
        k.hash(&mut h_sc);
        v.to_bits().hash(&mut h_sc);
    }
    for (k, v) in &m.vectors {
        k.hash(&mut h_sc);
        for x in v {
            x.to_bits().hash(&mut h_sc);
        }
    }
    for (slot, tex) in &m.textures {
        let low = slot.to_ascii_lowercase();
        if low.contains("selfillum") || low.contains("emissive") {
            slot.hash(&mut h_em);
            hash_tex_value(tex, read, &mut h_em);
        } else if low.contains("metal") {
            slot.hash(&mut h_met);
            hash_tex_value(tex, read, &mut h_met);
        } else if low.contains("normal") || low.contains("rough") {
            slot.hash(&mut h_nr);
            hash_tex_value(tex, read, &mut h_nr);
        } else {
            slot.hash(&mut h_alb);
            hash_tex_value(tex, read, &mut h_alb);
        }
    }
    MaterialSlotsHash {
        parsed: true,
        all,
        albedo: h_alb.finish(),
        normal_rough: h_nr.finish(),
        metal: h_met.finish(),
        emissive: h_em.finish(),
        shader_ints: h_sh.finish(),
        scalar_params: h_sc.finish(),
    }
}

/// Compute a semantic [`DiffReport`] distinguishing geometry moves from albedo, normal/roughness,
/// metalness, emissive, shader-feature, and scalar material-parameter changes.
pub fn diff_report(ours: &Body, read: Read, valve: &Body, valves: Read) -> DiffReport {
    let mut cache_ours: HashMap<&str, MaterialSlotsHash> = HashMap::new();
    let mine: Vec<MaterialSlotsHash> = ours
        .surfaces
        .iter()
        .map(|s| *cache_ours.entry(&s.material).or_insert_with(|| material_slots_hash(&s.material, read)))
        .collect();
    let mut cache_valve: HashMap<&str, MaterialSlotsHash> = HashMap::new();
    let theirs: Vec<MaterialSlotsHash> = valve
        .surfaces
        .iter()
        .map(|s| *cache_valve.entry(&s.material).or_insert_with(|| material_slots_hash(&s.material, valves)))
        .collect();

    let game = geom::bvh::Bvh::new(valve.mesh.tris.iter().chain(&valve.glass).copied().collect());
    let which: Vec<usize> = (0..ours.count()).collect();
    let masks: Vec<ChangeMask> = lint::par::map(&which, |&i| {
        let ms = ours.surface.get(i).and_then(|s| mine.get(*s as usize)).copied().unwrap_or_default();
        let alike = |t: u32| valve.surface.get(t as usize).and_then(|s| theirs.get(*s as usize)).is_some_and(|vs| vs.all == ms.all);
        let on_same = |p: V3| game.nearest(p, SAME, &alike);
        let on_any = |p: V3| game.nearest(p, SAME, &|_| true);
        let mid_same = on_same(ours.middle(i));
        if mid_same.is_some() && ours.tri(i).is_some_and(|t| t.iter().all(|p| on_same(*p).is_some())) {
            return ChangeMask(ChangeMask::NONE);
        }
        let Some((near_tri, _, _)) = mid_same.or_else(|| on_any(ours.middle(i))) else {
            return ChangeMask(ChangeMask::GEOMETRY);
        };
        let all_verts_on = ours.tri(i).is_some_and(|t| t.iter().all(|p| on_any(*p).is_some()));
        let mut bits = if all_verts_on { ChangeMask::NONE } else { ChangeMask::GEOMETRY };
        let vs = valve.surface.get(near_tri as usize).and_then(|s| theirs.get(*s as usize)).copied().unwrap_or_default();
        if ms.all != vs.all {
            if !ms.parsed || !vs.parsed {
                bits |= ChangeMask::MATERIAL_PARAMS;
            } else {
            if ms.albedo != vs.albedo {
                bits |= ChangeMask::TEXTURE_ALBEDO;
            }
            if ms.normal_rough != vs.normal_rough {
                bits |= ChangeMask::TEXTURE_NORMAL_ROUGH;
            }
            if ms.metal != vs.metal {
                bits |= ChangeMask::TEXTURE_METAL;
            }
            if ms.emissive != vs.emissive {
                bits |= ChangeMask::TEXTURE_EMISSIVE;
            }
            if ms.shader_ints != vs.shader_ints {
                bits |= ChangeMask::SHADER_FEATURE;
            }
            if ms.scalar_params != vs.scalar_params || (bits & !ChangeMask::GEOMETRY) == 0 {
                bits |= ChangeMask::MATERIAL_PARAMS;
            }
            }
        }
        ChangeMask(bits)
    });

    let mut report = DiffReport { masks, ..Default::default() };
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any_changed = false;
    for (i, m) in report.masks.iter().enumerate() {
        if !m.is_changed() {
            continue;
        }
        any_changed = true;
        if m.has(ChangeMask::GEOMETRY) { report.geometry_tris += 1; }
        if m.has(ChangeMask::MATERIAL_PARAMS) { report.material_tris += 1; }
        if m.has(ChangeMask::TEXTURE_ALBEDO) { report.albedo_tris += 1; }
        if m.has(ChangeMask::TEXTURE_NORMAL_ROUGH) { report.normal_rough_tris += 1; }
        if m.has(ChangeMask::TEXTURE_METAL) { report.metal_tris += 1; }
        if m.has(ChangeMask::TEXTURE_EMISSIVE) { report.emissive_tris += 1; }
        if m.has(ChangeMask::SHADER_FEATURE) { report.shader_tris += 1; }
        if let Some(tri) = ours.tri(i) {
            for p in tri {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    if any_changed && lo.iter().all(|v| v.is_finite()) && hi.iter().all(|v| v.is_finite()) {
        report.changed_bounds = Some(geom::v3::Aabb { min: lo, max: hi });
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{block, Surface};

    fn material(name: &str, texture: &str, gloss: f64) -> Vec<u8> {
        let s = |v: &str| Value::Str(v.into());
        let of = |k: &str, v: Value| Value::Object(vec![("m_name".into(), s(k)), ("m_value".into(), v)]);
        let data = Value::Object(vec![
            ("m_materialName".into(), s(name)),
            ("m_shaderName".into(), s("pbr.vfx")),
            ("m_floatParams".into(), Value::Array(vec![of("g_flGloss", Value::Double(gloss))])),
            ("m_textureParams".into(), Value::Array(vec![of("g_tColor", s(texture))])),
        ]);
        resource::synth_with(&[texture], &[(*b"DATA", resource::kv3::encode(&data))])
    }
    fn texture(pixels: &[u8], version: i64) -> Vec<u8> {
        let mut b = resource::synth_with(&[], &[(*b"DATA", vec![7; 32]), resource::red2_block(&[("Texture Compiler Version", version)])]);
        b.extend_from_slice(pixels);
        b
    }
    /// A body in a coat, with an arm of another material whose far end is at `reach`.
    fn man(coat: &str, reach: f64) -> Body {
        let mut t = block([-8.0, -10.0, 0.0], [8.0, 10.0, 72.0]);
        t.extend(block([8.0, -2.0, 50.0], [reach, 2.0, 54.0]));
        let s = (0..t.len()).map(|i| u32::from(i >= 12)).collect();
        let of = |m: &str| Surface { mesh: "man".into(), material: m.into(), two_sided: false };
        Body::of(t, s, vec![of(coat), of("materials/arm.vmat")])
    }

    #[test]
    fn what_a_mod_changed_is_its_shape_and_its_paint_and_nothing_else() {
        let game: HashMap<String, Vec<u8>> = [
            ("materials/coat.vmat_c", material("coat", "materials/coat.vtex", 0.5)),
            ("materials/arm.vmat_c", material("arm", "materials/arm.vtex", 0.5)),
            ("materials/coat.vtex_c", texture(&[1, 2, 3], 1)),
            ("materials/arm.vtex_c", texture(&[4, 5, 6], 1)),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .into();
        let valve = man("materials/coat.vmat", 20.0);
        // (the coat, the arm): how many of each one's twelve triangles are said to be changed
        let says = |body: &Body, files: &[(&str, Vec<u8>)]| {
            let own: HashMap<String, Vec<u8>> = files.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
            let c = changed(body, &|p| own.get(p).or_else(|| game.get(p)).cloned(), &valve, &|p| game.get(p).cloned());
            (c[..12].iter().filter(|x| **x).count(), c[12..].iter().filter(|x| **x).count())
        };
        assert_eq!(says(&valve, &[]), (0, 0));
        // compiled again, by a newer compiler: the same picture
        assert_eq!(says(&valve, &[("materials/coat.vtex_c", texture(&[1, 2, 3], 2))]), (0, 0));
        // the same coat under a name of the mod's own
        let copy = [("materials/mine.vmat_c", material("mine", "materials/mine.vtex", 0.5)), ("materials/mine.vtex_c", texture(&[1, 2, 3], 2))];
        assert_eq!(says(&man("materials/mine.vmat", 20.0), &copy), (0, 0));
        // painted again under the game's name, or only glossier
        assert_eq!(says(&valve, &[("materials/coat.vtex_c", texture(&[1, 2, 9], 1))]), (12, 0));
        assert_eq!(says(&valve, &[("materials/arm.vmat_c", material("arm", "materials/arm.vtex", 0.9))]), (0, 12));
        // a longer arm: all of it but the two triangles of the end that joins the body
        assert_eq!(says(&man("materials/coat.vmat", 26.0), &[]), (0, 10));
    }
}

#[cfg(test)]
mod semantic_diff_tests {
    use super::*;
    use crate::body::{block, classify_clip_role, ClipRole, SubjectKind, Surface};

    #[test]
    fn semantic_diff_separates_geometry_from_emissive_and_albedo_edits() {
        let mk_mat = |name: &str, col: &str, em: &str| {
            let s = |v: &str| Value::Str(v.into());
            let tex = |k: &str, v: &str| Value::Object(vec![("m_name".into(), s(k)), ("m_pValue".into(), s(v))]);
            let data = Value::Object(vec![
                ("m_materialName".into(), s(name)),
                ("m_shaderName".into(), s("pbr.vfx")),
                ("m_textureParams".into(), Value::Array(vec![tex("g_tColor", col), tex("g_tSelfIllumMask", em)])),
            ]);
            resource::synth_with(&[col, em], &[(*b"DATA", resource::kv3::encode(&data))])
        };
        let mk_tex = |px: &[u8]| {
            let mut b = resource::synth_with(&[], &[(*b"DATA", vec![7; 32])]);
            b.extend_from_slice(px);
            b
        };
        let t = block([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        let s = vec![0u32; t.len()];
        let surf = vec![Surface { mesh: "gun".into(), material: "materials/gun.vmat".into(), two_sided: false }];
        let valve = Body::of(t.clone(), s.clone(), surf.clone());
        let ours = Body::of(t, s, surf);

        let vfiles: HashMap<String, Vec<u8>> = [
            ("materials/gun.vmat_c", mk_mat("gun", "materials/gun_c.vtex", "materials/gun_e.vtex")),
            ("materials/gun_c.vtex_c", mk_tex(&[1, 2, 3])),
            ("materials/gun_e.vtex_c", mk_tex(&[10, 10, 10])),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .into();
        let ofiles: HashMap<String, Vec<u8>> = [
            ("materials/gun.vmat_c", mk_mat("gun", "materials/gun_c.vtex", "materials/gun_e.vtex")),
            ("materials/gun_c.vtex_c", mk_tex(&[1, 2, 3])),
            ("materials/gun_e.vtex_c", mk_tex(&[250, 250, 250])),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .into();

        let rep = diff_report(&ours, &|p| ofiles.get(p).cloned(), &valve, &|p| vfiles.get(p).cloned());
        assert_eq!(rep.geometry_tris, 0);
        assert_eq!(rep.albedo_tris, 0);
        assert_eq!(rep.emissive_tris, ours.count());
        assert!(rep.changed_bounds.is_some());
        assert!(rep.changed_by(ChangeMask::TEXTURE_EMISSIVE).iter().all(|&b| b));

        assert_eq!(ours.classify_subject("models/weapons/rifle.vmdl_c"), SubjectKind::WeaponProp);
        assert_eq!(ours.classify_subject("models/npc/trooper.vmdl_c"), SubjectKind::CreatureMinion);
        assert_eq!(ours.classify_subject("models/props/soul_urn.vmdl_c"), SubjectKind::StaticProp);
        assert_eq!(classify_clip_role("weapon_reload_empty"), ClipRole::Reload);
        assert_eq!(classify_clip_role("weapon_inspect_flourish"), ClipRole::Inspect);
    }
}
