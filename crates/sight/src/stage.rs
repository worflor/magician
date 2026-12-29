//! The set: what a map's own files say is standing where, read from the compiled map.
//!
//! What is *seen* is the render geometry (`worldnodes/*.vwnod_c`: every model of the map with its place, and the
//! merged ones with a transform for each piece, and the props of its entities). What a camera is *stopped by* is the
//! collision geometry (`world_physics.vmdl_c`). The two differ: a window blocks a camera and hides nothing, a banner
//! hides and blocks nothing.

use geom::bvh::Bvh;
use geom::v3::{Aabb, V3};
use resource::kv3::Value;
use std::collections::HashMap;

/// Reads a file of the game by its compiled path.
pub type Read<'a> = &'a (dyn Fn(&str) -> Option<Vec<u8>> + Sync);

/// A row-major 3x4 placement.
pub type Place = [f64; 12];

pub const HERE: Place = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];

pub fn put(m: &Place, p: V3) -> V3 {
    [
        m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3],
        m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7],
        m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11],
    ]
}

/// The game's angles (pitch, yaw, roll in degrees) at a place, with a scale.
pub fn placed(o: V3, angles: V3, s: V3) -> Place {
    let (sp, cp) = angles[0].to_radians().sin_cos();
    let (sy, cy) = angles[1].to_radians().sin_cos();
    let (sr, cr) = angles[2].to_radians().sin_cos();
    let r = [
        [cp * cy, sr * sp * cy - cr * sy, cr * sp * cy + sr * sy],
        [cp * sy, sr * sp * sy + cr * cy, cr * sp * sy - sr * cy],
        [-sp, sr * cp, cr * cp],
    ];
    [
        r[0][0] * s[0], r[0][1] * s[1], r[0][2] * s[2], o[0], //
        r[1][0] * s[0], r[1][1] * s[1], r[1][2] * s[2], o[1], //
        r[2][0] * s[0], r[2][1] * s[1], r[2][2] * s[2], o[2],
    ]
}

/// What a material does to a line of sight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// Hides what is behind it.
    Solid,
    /// Seen through: glass, a glow, a decal, a tool texture.
    Clear,
}

/// A material as a line of sight meets it: whether it hides what is behind it, and whether its back is drawn too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surfacing {
    pub pass: Pass,
    pub two_sided: bool,
}

/// Whether a compiled material hides what is behind it. An unknown one does (a missing shot is worse than a warning).
pub fn surfacing(path: &str, vmat: Option<&[u8]>) -> Surfacing {
    let one = |pass| Surfacing { pass, two_sided: false };
    let p = path.to_ascii_lowercase();
    if p.starts_with("materials/tools/") || p.starts_with("materials/dev/") && p.contains("trigger") {
        return one(Pass::Clear);
    }
    match vmat.and_then(lint::mesh::mat_info) {
        Some(m) => {
            let shader = m.shader.to_ascii_lowercase();
            let clear = m.translucent
                || m.additive
                || m.flags.iter().any(|f| matches!(f.as_str(), "F_OVERLAY" | "F_GLASS" | "F_REFRACT" | "F_BLEND_MODE"))
                || ["overlay", "decal", "glass", "sky", "water", "effects"].iter().any(|w| shader.contains(w));
            Surfacing { pass: if clear { Pass::Clear } else { Pass::Solid }, two_sided: m.two_sided }
        }
        None => one(Pass::Solid),
    }
}

/// The set around the action.
pub struct Stage {
    pub map: String,
    /// What is seen, and each triangle's material.
    pub seen: Bvh,
    pub material: Vec<u32>,
    pub materials: Vec<String>,
    /// Materials whose backs are drawn: the back of any other is not there.
    pub two_sided: Vec<bool>,
    /// What stops a camera.
    pub walls: Bvh,
    /// What stops a hero: the same without what only a camera meets, and with the walls nobody but a player runs into.
    pub stops: Bvh,
    /// The parts of the map that were read: nothing is known outside them.
    pub bounds: Vec<Aabb>,
    /// What could not be read, never silent.
    pub notes: Vec<String>,
}

impl Stage {
    /// An empty stage: a bare floor at `z` and nothing else, for a set that is not a map (and for tests).
    pub fn bare(z: f64) -> Stage {
        let r = 1e5;
        let floor = vec![[[-r, -r, z], [r, -r, z], [r, r, z]], [[-r, -r, z], [r, r, z], [-r, r, z]]];
        Stage::of(floor.clone(), floor)
    }

    /// A stage of given triangles.
    pub fn of(seen: Vec<[V3; 3]>, walls: Vec<[V3; 3]>) -> Stage {
        let n = seen.len();
        Stage {
            map: String::new(),
            seen: Bvh::new(seen),
            material: vec![0; n],
            materials: vec!["the set".into()],
            two_sided: vec![true],
            stops: Bvh::new(walls.clone()),
            walls: Bvh::new(walls),
            bounds: vec![Aabb { min: [-1e6; 3], max: [1e6; 3] }],
            notes: Vec::new(),
        }
    }

    /// What a hit on a triangle is called: its material's file name.
    pub fn name_of(&self, tri: u32) -> &str {
        let m = self.material.get(tri as usize).and_then(|&m| self.materials.get(m as usize)).map_or("the set", String::as_str);
        m.rsplit('/').next().unwrap_or(m).trim_end_matches(".vmat")
    }
}

fn numbers(v: Option<&Value>) -> Vec<f64> {
    v.map(Value::numbers).unwrap_or_default()
}

/// A placement written as twelve numbers, or as three rows of four.
fn place_of(v: &Value) -> Option<Place> {
    let flat = v.numbers();
    let n: Vec<f64> = if flat.len() >= 12 { flat } else { v.as_array().iter().flat_map(Value::numbers).collect() };
    <Place>::try_from(n.get(..12)?).ok()
}

fn vec3(v: Option<&Value>) -> Option<V3> {
    let n = numbers(v);
    Some([*n.first()?, *n.get(1)?, *n.get(2)?])
}

/// `path.vmdl` as the file the game ships.
fn compiled(p: &str) -> String {
    let p = p.replace('\\', "/").to_ascii_lowercase();
    if p.ends_with("_c") {
        p
    } else {
        p + "_c"
    }
}

/// One model of the set and where its draw calls stand: every draw at every place, or (a merged model) draw by draw.
struct Piece {
    model: String,
    everywhere: Vec<Place>,
    by_draw: Vec<(usize, Place)>,
}

/// The pieces a world node lists.
fn pieces(node: &Value) -> Vec<Piece> {
    let model = |o: &Value| o.get("m_renderableModel").and_then(Value::as_str).filter(|s| !s.is_empty()).map(compiled);
    let list = |k: &str| node.get(k).map(Value::as_array).unwrap_or(&[]);
    let mut out = Vec::new();
    for o in list("m_sceneObjects") {
        if let Some(m) = model(o) {
            out.push(Piece { model: m, everywhere: vec![o.get("m_vTransform").and_then(place_of).unwrap_or(HERE)], by_draw: Vec::new() });
        }
    }
    for o in list("m_aggregateSceneObjects") {
        let Some(m) = model(o) else { continue };
        let places: Vec<Place> = o.get("m_fragmentTransforms").map(Value::as_array).unwrap_or(&[]).iter().filter_map(place_of).collect();
        let mut next = places.into_iter();
        let mut by_draw = Vec::new();
        for a in o.get("m_aggregateMeshes").map(Value::as_array).unwrap_or(&[]) {
            let n = |k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            // the transforms are listed for the pieces that have one, in their order
            let place = if a.get("m_bHasTransform").and_then(Value::as_bool).unwrap_or(false) { next.next().unwrap_or(HERE) } else { HERE };
            let lod = n("m_nLODGroupMask") as u64;
            if lod == 0 || lod & 1 == 1 {
                by_draw.push((n("m_nDrawCallIndex") as usize, place));
            }
        }
        out.push(Piece { model: m, everywhere: Vec::new(), by_draw });
    }
    out
}

/// Props of the map's entities: what has a model of the game's (a brush's is the map's own, and mostly a trigger).
///
/// A breakable names a kind instead of a model (`kinds`: `scripts/misc.vdata`), which says what it looks like. It may
/// be broken by the time of the shot; it is taken to stand.
fn props(lump: &Value, kinds: Option<&Value>) -> Vec<Piece> {
    let mut out = Vec::new();
    for e in lump.get("m_entityKeyValues").map(Value::as_array).unwrap_or(&[]) {
        let Some(v) = e.get("keyValues3Data").and_then(|k| k.get("values")) else { continue };
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
        let class = text("classname");
        let kind = kinds.and_then(|k| k.get(text("subclass_name"))).and_then(|k| k.get("m_hModel")).and_then(Value::as_str);
        let model = Some(text("model")).filter(|m| !m.is_empty()).or(kind).unwrap_or("");
        let drawn = class.starts_with("prop_") || class.contains("prop") || class == "destroyable_building" || class.starts_with("npc_");
        if !drawn || !model.starts_with("models/") {
            continue;
        }
        let o = vec3(v.get("origin")).unwrap_or([0.0; 3]);
        let a = vec3(v.get("angles")).unwrap_or([0.0; 3]);
        let s = vec3(v.get("scales")).unwrap_or([1.0; 3]);
        out.push(Piece { model: compiled(model), everywhere: vec![placed(o, a, s)], by_draw: Vec::new() });
    }
    out
}

fn touches(t: &[V3; 3], keep: &[Aabb]) -> bool {
    let mut x = Aabb::empty();
    t.iter().for_each(|p| x.grow(*p));
    keep.iter().any(|b| x.overlaps(b, 0.0))
}

/// Read a map (`maps/<name>`) as far as the boxes of `keep` reach. `read` answers for the map's own pak and the game's.
pub fn load(map: &str, read: Read, keep: &[Aabb]) -> Result<Stage, String> {
    let base = format!("maps/{map}");
    let data = |p: &str, tag: &[u8; 4]| read(p).and_then(|b| resource::kv3_block(&b, tag)).and_then(Result::ok);
    let world = data(&format!("{base}/world.vwrld_c"), b"DATA").ok_or_else(|| format!("{base}/world.vwrld_c can't be read"))?;
    let mut notes = Vec::new();
    let mut all = Vec::new();
    for n in world.get("m_worldNodes").map(Value::as_array).unwrap_or(&[]) {
        let Some(prefix) = n.get("m_worldNodePrefix").and_then(Value::as_str) else { continue };
        let path = prefix.replace('\\', "/") + ".vwnod_c";
        match data(&path, b"DATA") {
            Some(v) => all.extend(pieces(&v)),
            None => notes.push(format!("{path} can't be read: what it holds is not on this stage")),
        }
    }
    let kinds = data("scripts/misc.vdata_c", b"DATA");
    for l in world.get("m_entityLumps").map(Value::as_array).unwrap_or(&[]) {
        let Some(p) = l.as_str().map(compiled) else { continue };
        match data(&p, b"DATA") {
            Some(v) => all.extend(props(&v, kinds.as_ref())),
            None => notes.push(format!("{p} can't be read: the map's props are not on this stage")),
        }
    }
    let parts = lint::par::map(&all, |p| -> Result<Vec<([V3; 3], String)>, String> {
        let bytes = read(&p.model).ok_or_else(|| format!("{} is missing", p.model))?;
        let m = mesh::model::parse(&bytes).map_err(|e| format!("{}: {e}", p.model))?;
        let (surfaces, bad) = m.surfaces(0);
        let mut out = Vec::new();
        for (i, s) in surfaces.iter().enumerate() {
            let every = p.everywhere.iter();
            let own = p.by_draw.iter().filter(|(d, _)| *d == i).map(|(_, t)| t);
            for place in every.chain(own) {
                let at: Vec<V3> = s.positions.iter().map(|v| put(place, v.map(f64::from))).collect();
                for t in &s.tris {
                    let t = t.map(|k| at.get(k as usize).copied().unwrap_or([f64::NAN; 3]));
                    if t.iter().flatten().all(|x| x.is_finite()) && touches(&t, keep) {
                        out.push((t, s.material.clone()));
                    }
                }
            }
        }
        match bad.first() {
            Some(b) if out.is_empty() => Err(format!("{}: {b}", p.model)),
            _ => Ok(out),
        }
    });
    let mut pass: HashMap<String, (u32, Surfacing)> = HashMap::new();
    let (mut tris, mut material, mut materials, mut two_sided) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for part in parts {
        match part {
            Ok(p) => {
                for (t, m) in p {
                    let &mut (id, how) = pass.entry(m).or_insert_with_key(|m| {
                        let how = surfacing(m, read(&compiled(m)).as_deref());
                        materials.push(m.clone());
                        two_sided.push(how.two_sided);
                        (materials.len() as u32 - 1, how)
                    });
                    if how.pass == Pass::Solid {
                        tris.push(t);
                        material.push(id);
                    }
                }
            }
            Err(e) => notes.push(e),
        }
    }
    let (walls, stops) = match read(&format!("{base}/world_physics.vmdl_c")).and_then(|b| resource::kv3_block(&b, b"PHYS")).and_then(Result::ok) {
        Some(p) => (collision(&p, keep, &["solid", "Citadel_BlockCamera", "window"]), collision(&p, keep, &["solid", "window", "playerclip", "player"])),
        None => {
            notes.push(format!("{base}/world_physics.vmdl_c can't be read: a camera may be told to stand in a wall"));
            (Vec::new(), Vec::new())
        }
    };
    Ok(Stage { map: map.into(), seen: Bvh::new(tris), material, materials, two_sided, walls: Bvh::new(walls), stops: Bvh::new(stops), bounds: keep.to_vec(), notes })
}

/// The triangles of the collision meshes and hulls on any of these layers. What stops a camera is solid or made for
/// cameras: a clip brush for players or troopers stops neither the eye nor the camera, and does stop a hero.
fn collision(phys: &Value, keep: &[Aabb], on: &[&str]) -> Vec<[V3; 3]> {
    let layers: Vec<bool> = phys
        .get("m_collisionAttributes")
        .map(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|a| {
            let names: Vec<&str> = a.get("m_InteractAsStrings").map(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_str).collect();
            let has = |w: &str| names.iter().any(|n| n.eq_ignore_ascii_case(w));
            let group = a.get("m_CollisionGroupString").and_then(Value::as_str).unwrap_or("");
            on.iter().any(|w| has(w)) || names.is_empty() && group.eq_ignore_ascii_case("default")
        })
        .collect();
    let stops = |s: &Value| {
        let i = s.get("m_nCollisionAttributeIndex").and_then(Value::as_f64).unwrap_or(0.0) as usize;
        layers.get(i).copied().unwrap_or(true)
    };
    let mut out = Vec::new();
    for part in phys.get("m_parts").map(Value::as_array).unwrap_or(&[]) {
        let Some(shape) = part.get("m_rnShape") else { continue };
        for list in ["m_hulls", "m_meshes", "m_compounds"] {
            for s in shape.get(list).map(Value::as_array).unwrap_or(&[]).iter().filter(|s| stops(s)) {
                faces(s, &mut |t| {
                    if touches(&t, keep) {
                        out.push(t);
                    }
                });
            }
        }
    }
    out
}

/// Every triangle of a collision shape, however deep it is packed: a mesh's own, a hull's faces from its planes.
fn faces(s: &Value, add: &mut dyn FnMut([V3; 3])) {
    let corner = |v: &[f64], k: usize| -> Option<V3> { Some([*v.get(k * 3)?, *v.get(k * 3 + 1)?, *v.get(k * 3 + 2)?]) };
    if s.get("m_Vertices").is_some() && s.get("m_Triangles").is_some() {
        let v = floats(s.get("m_Vertices"));
        for t in ints(s.get("m_Triangles")).as_chunks::<3>().0 {
            if let (Some(a), Some(b), Some(c)) = (corner(&v, t[0] as usize), corner(&v, t[1] as usize), corner(&v, t[2] as usize)) {
                add([a, b, c]);
            }
        }
        return;
    }
    if s.get("m_VertexPositions").is_some() && s.get("m_Planes").is_some() {
        let v = floats(s.get("m_VertexPositions"));
        let points: Vec<V3> = (0..v.len() / 3).filter_map(|k| corner(&v, k)).collect();
        for p in floats(s.get("m_Planes")).as_chunks::<4>().0 {
            hull_face(&points, [p[0], p[1], p[2]], p[3], add);
        }
        return;
    }
    match s {
        Value::Array(a) => a.iter().for_each(|x| faces(x, add)),
        Value::Object(m) => m.iter().for_each(|(_, x)| faces(x, add)),
        _ => {}
    }
}

/// One face of a hull: the points on its plane, in order round it.
fn hull_face(points: &[V3], n: V3, d: f64, add: &mut dyn FnMut([V3; 3])) {
    let on: Vec<V3> = points.iter().filter(|p| (geom::v3::dot(**p, n) - d).abs() < 0.05).copied().collect();
    if on.len() < 3 {
        return;
    }
    let mid = geom::v3::scale(on.iter().fold([0.0; 3], |a, p| geom::v3::add(a, *p)), 1.0 / on.len() as f64);
    let u = geom::v3::norm(geom::v3::sub(on[0], mid));
    let v = geom::v3::cross(n, u);
    let mut round: Vec<(f64, V3)> = on
        .iter()
        .map(|p| {
            let q = geom::v3::sub(*p, mid);
            (geom::v3::dot(q, v).atan2(geom::v3::dot(q, u)), *p)
        })
        .collect();
    round.sort_by(|a, b| a.0.total_cmp(&b.0));
    for k in 1..round.len() - 1 {
        add([round[0].1, round[k].1, round[k + 1].1]);
    }
}

/// A list of 32-bit floats, written as numbers or as a blob of them.
fn floats(v: Option<&Value>) -> Vec<f64> {
    match v {
        Some(Value::Blob(b)) => b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c) as f64).collect(),
        Some(v) if v.as_array().first().is_some_and(|x| !x.as_array().is_empty()) => v.as_array().iter().flat_map(Value::numbers).collect(),
        Some(v) => v.numbers(),
        None => Vec::new(),
    }
}
fn ints(v: Option<&Value>) -> Vec<u32> {
    match v {
        Some(Value::Blob(b)) => b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect(),
        Some(v) if v.as_array().first().is_some_and(|x| x.get("m_nIndex").is_some()) => {
            v.as_array().iter().flat_map(|t| t.get("m_nIndex").map(Value::numbers).unwrap_or_default()).map(|x| x as u32).collect()
        }
        Some(v) => v.numbers().iter().map(|&x| x as u32).collect(),
        None => Vec::new(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mesh::synth::{SynthDraw, SynthMesh, SynthModel};
    use resource::kv3::parse_text;

    fn file(tag: &[u8; 4], text: &str) -> Vec<u8> {
        resource::synth_with(&[], &[(*tag, resource::kv3::encode(&parse_text(text).unwrap()))])
    }

    /// A box of a material, each face with corners of its own, facing out.
    pub fn boxd(lo: [f32; 3], hi: [f32; 3], material: &str) -> SynthDraw {
        let mut d = SynthDraw { material: material.into(), ..Default::default() };
        for t in crate::body::block(lo.map(f64::from), hi.map(f64::from)) {
            let b = d.positions.len() as u32;
            d.positions.extend(t.map(|p| p.map(|v| v as f32)));
            d.normals.extend([[0.0, 0.0, 1.0]; 3]);
            d.uvs.extend([[0.0; 2]; 3]);
            d.joints.extend([[0; 4]; 3]);
            d.weights.extend([[1.0, 0.0, 0.0, 0.0]; 3]);
            d.tris.push([b, b + 1, b + 2]);
        }
        d
    }
    pub fn thing(draws: Vec<SynthDraw>) -> Vec<u8> {
        mesh::synth::model(&SynthModel { name: "m".into(), meshes: vec![SynthMesh { name: "m".into(), lod_mask: 1, draws, ..Default::default() }], skeleton: vec![("root".into(), -1, [0.0; 3])], ..Default::default() })
    }
    pub fn vmat(shader: &str, flag: &str) -> Vec<u8> {
        file(b"DATA", &format!("{{ m_shaderName = \"{shader}\" m_intParams = [ {{ m_name = \"{flag}\" m_nValue = 1 }} ] }}"))
    }

    /// A map with a wall box, a window, a merged model whose second piece is moved, a crate and a breakable that names
    /// its kind; and collision that is a floor mesh, a hull and a player clip.
    fn map() -> HashMap<String, Vec<u8>> {
        let mut f = HashMap::new();
        let base = "maps/town";
        f.insert(format!("{base}/world.vwrld_c"), file(b"DATA", r#"{ m_worldNodes = [ { m_worldNodePrefix = "maps/town/worldnodes/n0" } ] m_entityLumps = [ "maps/town/entities/ents.vents" ] }"#));
        f.insert(
            format!("{base}/worldnodes/n0.vwnod_c"),
            file(
                b"DATA",
                r#"{ m_sceneObjects = [
                    { m_vTransform = [ [1.0, 0.0, 0.0, 100.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0] ] m_renderableModel = "models/wall.vmdl" },
                    { m_vTransform = [ [1.0, 0.0, 0.0, 50.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0] ] m_renderableModel = "models/window.vmdl" } ]
                  m_aggregateSceneObjects = [ { m_renderableModel = "models/merged.vmdl"
                    m_aggregateMeshes = [ { m_nDrawCallIndex = 0 m_bHasTransform = false m_nLODGroupMask = 1 }, { m_nDrawCallIndex = 1 m_bHasTransform = true m_nLODGroupMask = 1 },
                        { m_nDrawCallIndex = 0 m_bHasTransform = true m_nLODGroupMask = 2 } ]
                    m_fragmentTransforms = [ [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 300.0, 0.0, 0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -900.0, 0.0, 0.0, 1.0, 0.0] ] } ] }"#,
            ),
        );
        f.insert(
            format!("{base}/entities/ents.vents_c"),
            file(
                b"DATA",
                r#"{ m_entityKeyValues = [
                    { keyValues3Data = { values = { classname = "prop_dynamic" model = "models/wall.vmdl" origin = [0.0, 0.0, 500.0] angles = [0.0, 90.0, 0.0] scales = [2.0, 1.0, 1.0] } } },
                    { keyValues3Data = { values = { classname = "citadel_breakable_prop" subclass_name = "urn" origin = [0.0, -200.0, 0.0] angles = [0.0, 0.0, 0.0] } } },
                    { keyValues3Data = { values = { classname = "trigger_hurt" model = "models/wall.vmdl" origin = [0.0, 0.0, 0.0] } } } ] }"#,
            ),
        );
        f.insert("scripts/misc.vdata_c".into(), file(b"DATA", r#"{ urn = { m_hModel = "models/wall.vmdl" } }"#));
        f.insert(
            format!("{base}/world_physics.vmdl_c"),
            file(
                b"PHYS",
                r#"{ m_collisionAttributes = [ { m_InteractAsStrings = [ "solid" ] m_CollisionGroupString = "default" }, { m_InteractAsStrings = [ "playerclip" ] m_CollisionGroupString = "default" } ]
                  m_parts = [ { m_rnShape = { m_hulls = [
                        { m_nCollisionAttributeIndex = 0 m_Hull = { m_VertexPositions = [ 0.0,0.0,0.0, 10.0,0.0,0.0, 0.0,10.0,0.0, 10.0,10.0,0.0, 0.0,0.0,10.0, 10.0,0.0,10.0, 0.0,10.0,10.0, 10.0,10.0,10.0 ]
                            m_Planes = [ -1.0,0.0,0.0,0.0, 1.0,0.0,0.0,10.0, 0.0,-1.0,0.0,0.0, 0.0,1.0,0.0,10.0, 0.0,0.0,-1.0,0.0, 0.0,0.0,1.0,10.0 ] } } ]
                      m_meshes = [ { m_nCollisionAttributeIndex = 0 m_Mesh = { m_Vertices = [ -500.0,-500.0,0.0, 500.0,-500.0,0.0, 0.0,500.0,0.0 ] m_Triangles = [ 0, 1, 2 ] } },
                        { m_nCollisionAttributeIndex = 1 m_Mesh = { m_Vertices = [ -5.0,-5.0,90.0, 5.0,-5.0,90.0, 0.0,5.0,90.0 ] m_Triangles = [ 0, 1, 2 ] } } ] } } ] }"#,
            ),
        );
        let b = |m: &str| boxd([-5.0, -20.0, 0.0], [5.0, 20.0, 80.0], m);
        f.insert("models/wall.vmdl_c".into(), thing(vec![b("materials/brick.vmat")]));
        f.insert("models/window.vmdl_c".into(), thing(vec![b("materials/pane.vmat")]));
        f.insert("models/merged.vmdl_c".into(), thing(vec![b("materials/brick.vmat"), b("materials/tile.vmat")]));
        f.insert("materials/brick.vmat_c".into(), vmat("pbr.vfx", "F_NONE"));
        f.insert("materials/tile.vmat_c".into(), vmat("pbr.vfx", "F_RENDER_BACKFACES"));
        f.insert("materials/pane.vmat_c".into(), vmat("pbr.vfx", "F_TRANSLUCENT"));
        f
    }
    fn all() -> Aabb {
        Aabb { min: [-2000.0; 3], max: [2000.0; 3] }
    }
    /// The first thing met going along +x at y, z.
    fn along(s: &Stage, y: f64, z: f64) -> Option<(String, f64)> {
        s.seen.ray([-1000.0, y, z], [1.0, 0.0, 0.0], 0.0, 1e4, &|_| true).map(|h| (s.name_of(h.tri).to_string(), h.t - 1000.0))
    }

    #[test]
    fn a_map_is_where_its_files_put_it() {
        let f = map();
        let s = load("town", &|p| f.get(p).cloned(), &[all()]).unwrap();
        assert!(s.notes.is_empty(), "{:?}", s.notes);
        let near = |got: Option<(String, f64)>, name: &str, x: f64| {
            let (n, at) = got.unwrap();
            assert!(n == name && (at - x).abs() < 1e-3, "{n} at {at}, not {name} at {x}");
        };
        // the merged model's first piece stays, its second takes the first transform, its low-detail one is not drawn
        near(along(&s, 0.0, 40.0), "brick", -5.0);
        near(along(&s, 300.0, 40.0), "tile", -5.0);
        assert!(along(&s, -900.0, 40.0).is_none());
        // turned a quarter and twice as wide: 20 along x now, 10 along y
        near(along(&s, 8.0, 540.0), "brick", -20.0);
        assert!(along(&s, 12.0, 540.0).is_none());
        near(along(&s, -200.0, 40.0), "brick", -5.0);
        // the window is seen through and the wall behind it is not
        assert_eq!(s.seen.tris.iter().filter(|t| t[0][0] > 40.0 && t[0][0] < 60.0).count(), 0);
        assert!(s.two_sided[s.materials.iter().position(|m| m.contains("tile")).unwrap()]);
    }

    #[test]
    fn a_camera_is_stopped_by_what_is_solid_and_not_by_a_player_clip() {
        let f = map();
        let s = load("town", &|p| f.get(p).cloned(), &[all()]).unwrap();
        // one floor triangle and the hull's six faces, two triangles each; the clip stops a hero
        assert_eq!((s.walls.tris.len(), s.stops.tris.len()), (13, 14));
        let down = s.walls.ray([5.0, 5.0, 100.0], [0.0, 0.0, -1.0], 0.0, 1e3, &|_| true).unwrap();
        assert!((down.t - 90.0).abs() < 1e-6 && down.facing > 0.0, "the hull's top, facing out: {down:?}");
    }

    #[test]
    fn what_can_t_be_read_is_said() {
        let mut f = map();
        f.remove("models/merged.vmdl_c");
        f.remove("maps/town/world_physics.vmdl_c");
        let s = load("town", &|p| f.get(p).cloned(), &[all()]).unwrap();
        assert!(s.notes.iter().any(|n| n.contains("merged")) && s.notes.iter().any(|n| n.contains("world_physics")), "{:?}", s.notes);
        assert!(load("nowhere", &|p| f.get(p).cloned(), &[all()]).is_err());
    }

    #[test]
    fn only_the_part_asked_for_is_read() {
        let f = map();
        let s = load("town", &|p| f.get(p).cloned(), &[Aabb { min: [-50.0, 250.0, -50.0], max: [50.0, 350.0, 200.0] }]).unwrap();
        assert_eq!((s.seen.tris.len(), s.materials.len()), (12, 1));
    }
}
