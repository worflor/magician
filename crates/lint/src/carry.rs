//! What a model and the hero's animation hang on each bone, for M062's lost and reparented bones.
//!
//! A model's bone carries what its files put on it: vertices weighted to it (any mesh, any LOD, any body-group
//! choice), hitboxes, attachments, cloth (the FeModel's control nodes) and ragdoll parts (`PHYS`'s bones). These are the
//! uses the compiler itself marks on each bone (`m_nFlag`), and on Valve's 107 hero models of 6875 (17,500 bones) the two agree on
//! every bone for hitboxes, attachments, cloth and ragdoll parts (the compiler's mesh mark is wider: every bone a mesh
//! lists, weighted or not). A bone none of those name, with nothing lost below it that they name, is a helper or a
//! leftover: nothing a player sees hangs on it.
//!
//! How a hero moves comes from its animation skeleton (`m_vecNmSkeletonRefs`, a `.vnmskel`) and the clips its anim
//! graphs play, not from the model. A model bone takes the model-space pose of the animation bone of the same name
//! (case aside), and one the animation skeleton lacks follows its model parent at its bind offset. Valve's own files
//! hold that: on 6875 Valve's heroes ship models whose hierarchy is not their animation skeleton's (a hero's
//! `weaponHand_L` under `weapon` where the animation holds it under `root_motion`, a hose under `hand_R` where the
//! animation holds it under `weapon_hand_R`), and those heroes play. Source 2 Viewer retargets a clip the same way
//! (`SkeletonRetargeter`). So a reparented bone the animation skeleton has moves as Valve's whatever its parent; one it
//! lacks moves as its new parent does. Seen in Valve's files and its heroes playing, not on a reparented mod in game:
//! UNVERIFIED there.

use crate::mesh::views::VIEW_UNIT;
use resource::kv3::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

type V = [f64; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn norm(a: V) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// What one bone of a model carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Load {
    /// Vertices with a weight on the bone, over every mesh, LOD and body-group choice.
    pub vertices: usize,
    pub hitboxes: Vec<String>,
    pub attachments: Vec<String>,
    /// A control node of the model's cloth.
    pub cloth: bool,
    /// A part of the model's ragdoll.
    pub ragdoll: bool,
    /// How far from the bone at bind the furthest thing it carries lies (a vertex, an attachment's offset, a
    /// hitbox's corner): the lever a turn of the bone moves it by.
    pub reach: f64,
    /// The same for its weighted vertices alone.
    pub skin: f64,
}

impl Load {
    pub fn is_empty(&self) -> bool {
        self.vertices == 0 && self.hitboxes.is_empty() && self.attachments.is_empty() && !self.cloth && !self.ragdoll
    }

    /// What it carries, as a person reads it: `412 vertices, hitbox 'default/head', attachments 'eye_L' and 'eye_R'`.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if self.vertices > 0 {
            parts.push(format!("{} {}", self.vertices, if self.vertices == 1 { "vertex" } else { "vertices" }));
        }
        parts.extend(named("hitbox", &self.hitboxes));
        parts.extend(named("attachment", &self.attachments));
        if self.cloth {
            parts.push("cloth".into());
        }
        if self.ragdoll {
            parts.push("a ragdoll part".into());
        }
        match parts.len() {
            0 | 1 => parts.join(""),
            n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
        }
    }

    fn add(&mut self, o: &Load) {
        self.vertices += o.vertices;
        for h in &o.hitboxes {
            if !self.hitboxes.contains(h) {
                self.hitboxes.push(h.clone());
            }
        }
        for a in &o.attachments {
            if !self.attachments.contains(a) {
                self.attachments.push(a.clone());
            }
        }
        self.cloth |= o.cloth;
        self.ragdoll |= o.ragdoll;
        self.reach = self.reach.max(o.reach);
        self.skin = self.skin.max(o.skin);
    }
}

/// `kind 'a'`, `kinds 'a', 'b' and 'c'`, or `9 kinds ('a', 'b', 'c' and 6 more)`.
fn named(kind: &str, list: &[String]) -> Option<String> {
    let q: Vec<String> = list.iter().map(|n| format!("'{n}'")).collect();
    match q.len() {
        0 => None,
        1 => Some(format!("{kind} {}", q[0])),
        n if n <= 4 => Some(format!("{kind}s {} and {}", q[..n - 1].join(", "), q[n - 1])),
        n => Some(format!("{n} {kind}s ({} and {} more)", q[..3].join(", "), n - 3)),
    }
}

/// A model's skeleton with what each bone carries.
#[derive(Debug, Clone, Default)]
pub struct Rig {
    pub names: Vec<String>,
    pub parents: Vec<i32>,
    /// Model-space bind transform of each bone (rotation row-major, translation).
    pub world: Vec<([[f32; 3]; 3], [f32; 3])>,
    pub load: Vec<Load>,
    /// Every bone name the model itself names, in lowercase, with what names it: an attachment's influence, a hitbox,
    /// a physics part, a cloth node, a mesh's bone list. A name here that the skeleton lacks is a reference to nothing.
    pub named: BTreeMap<String, BTreeSet<String>>,
    /// The model's attachment names, in lowercase.
    pub attachment_names: BTreeSet<String>,
}

impl Rig {
    pub fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    pub fn parent(&self, i: usize) -> Option<usize> {
        self.parents.get(i).and_then(|&p| usize::try_from(p).ok()).filter(|&p| p < self.names.len() && p != i)
    }

    /// Every bone below `i`.
    pub fn below(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut todo = vec![i];
        while let Some(b) = todo.pop() {
            for c in (0..self.names.len()).filter(|&c| self.parent(c) == Some(b)) {
                if c != i && !out.contains(&c) {
                    out.push(c);
                    todo.push(c);
                }
            }
        }
        out
    }

    fn at(&self, i: usize) -> V {
        self.world.get(i).map_or([0.0; 3], |(_, t)| t.map(f64::from))
    }
}

/// What a compiled model hangs on each of its bones.
pub fn rig(data: &[u8]) -> Result<Rig, String> {
    let m = ::mesh::parse(data)?;
    if m.skeleton.names.is_empty() {
        return Err("the model has no skeleton".into());
    }
    let n = m.skeleton.names.len();
    let mut r = Rig { names: m.skeleton.names.clone(), parents: m.skeleton.parents.clone(), world: m.skeleton.world(), load: vec![Load::default(); n], ..Default::default() };
    let name = |r: &mut Rig, bone: &str, what: String| {
        r.named.entry(bone.to_ascii_lowercase()).or_default().insert(what);
    };
    for me in &m.meshes {
        for b in &me.bones {
            name(&mut r, &b.name, "its mesh's bone list (vertices are bound to it)".into());
        }
    }
    for h in &m.hitboxes {
        name(&mut r, &h.bone, format!("hitbox '{}/{}'", h.set, h.name));
    }
    let at: Vec<V> = (0..n).map(|i| r.at(i)).collect();
    let (surfaces, _) = m.every_surface();
    for s in &surfaces {
        for ((j, w), p) in s.joints.iter().zip(&s.weights).zip(&s.positions) {
            let mut seen: Vec<usize> = Vec::with_capacity(8);
            for (&b, &x) in j.iter().zip(w) {
                let b = b as usize;
                if b < n && x > 0.0 && !seen.contains(&b) {
                    seen.push(b);
                    let l = &mut r.load[b];
                    l.vertices += 1;
                    let d = norm(sub(p.map(f64::from), at[b]));
                    l.reach = l.reach.max(d);
                    l.skin = l.skin.max(d);
                }
            }
        }
    }
    for h in &m.hitboxes {
        if let Some(i) = r.index(&h.bone) {
            let name = format!("{}/{}", h.set, h.name);
            let corner = |c: [f32; 3]| norm(c.map(f64::from));
            let reach = corner(h.min).max(corner(h.max)) + h.radius as f64;
            let l = &mut r.load[i];
            if !l.hitboxes.contains(&name) {
                l.hitboxes.push(name);
            }
            l.reach = l.reach.max(reach);
        }
    }
    let res = resource::parse(data).map_err(|e| e.to_string())?;
    for b in res.blocks_tagged(b"MDAT") {
        let bytes = resource::block_bytes(data, b);
        if !resource::kv3::is_kv3(bytes) {
            continue;
        }
        let Ok(md) = resource::kv3::decode(bytes) else { continue };
        for a in md.get("m_attachments").map(Value::as_array).unwrap_or(&[]) {
            let v = a.get("value").unwrap_or(a);
            let name = v.get("m_name").and_then(Value::as_str).unwrap_or("").to_string();
            let infl: Vec<&str> = v.get("m_influenceNames").map(|x| x.as_array().iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            let weights = v.get("m_influenceWeights").map(Value::numbers).unwrap_or_default();
            let offsets: Vec<Vec<f64>> = v.get("m_vInfluenceOffsets").map(|x| x.as_array().iter().map(Value::numbers).collect()).unwrap_or_default();
            let used = v.get("m_nInfluences").and_then(Value::as_f64).map(|x| x.max(1.0) as usize).unwrap_or(infl.len());
            if !name.is_empty() {
                r.attachment_names.insert(name.to_ascii_lowercase());
            }
            for bone in infl.iter().take(used.min(3)) {
                r.named.entry(bone.to_ascii_lowercase()).or_default().insert(format!("attachment '{name}'"));
            }
            for (k, bone) in infl.iter().enumerate().take(used.min(3)) {
                // a lone influence holds the attachment whatever weight it is written with (Valve writes 0 for some,
                // and the compiler still marks the bone as used by an attachment)
                let w = weights.get(k).copied().unwrap_or(if k == 0 { 1.0 } else { 0.0 });
                if let (Some(i), true) = (r.index(bone), w > 0.0 || used == 1) {
                    let o = offsets.get(k).map_or(0.0, |o| o.iter().take(3).map(|x| x * x).sum::<f64>().sqrt());
                    let l = &mut r.load[i];
                    if !l.attachments.contains(&name) {
                        l.attachments.push(name.clone());
                    }
                    l.reach = l.reach.max(o);
                }
            }
        }
    }
    if let Some(Ok(phys)) = resource::kv3_block(data, b"PHYS") {
        for bone in phys.get("m_boneNames").map(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_str) {
            r.named.entry(bone.to_ascii_lowercase()).or_default().insert("a physics part".into());
            if let Some(i) = r.index(bone) {
                r.load[i].ragdoll = true;
            }
        }
        if let Some(c) = ::mesh::cloth::from_value(&phys) {
            for name in &c.names {
                r.named.entry(name.to_ascii_lowercase()).or_default().insert("a cloth node".into());
                if let Some(i) = r.index(name) {
                    r.load[i].cloth = true;
                }
            }
        }
    }
    Ok(r)
}

/// How far the hero's clips take one bone of the animation skeleton from its reference pose, relative to its parent:
/// the most any frame of any clip turns it (degrees), shifts it (units) and scales it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Moved {
    pub degrees: f64,
    pub units: f64,
    pub scale: f64,
}

impl Moved {
    /// Whether the clips leave it at rest, within the clip format's own rounding (`mesh::rules::BONE_STILL_*`).
    pub fn still(&self) -> bool {
        use crate::mesh::rules::{BONE_STILL_DEGREES, BONE_STILL_UNITS};
        self.degrees <= BONE_STILL_DEGREES && self.units <= BONE_STILL_UNITS && self.scale <= BONE_STILL_UNITS
    }

    /// The most it can carry a point `lever` units from it: its shift, and the arc of its turn and scale at the lever.
    pub fn sweep(&self, lever: f64) -> f64 {
        self.units + lever * (self.degrees.to_radians().min(std::f64::consts::PI) + self.scale)
    }

    /// `turns up to 35.0 degrees and shifts 4.8 units`, or `never moves`.
    pub fn describe(&self) -> String {
        if self.still() {
            return "never moves".into();
        }
        let mut p = Vec::new();
        if self.degrees > crate::mesh::rules::BONE_STILL_DEGREES {
            p.push(format!("turns up to {:.1} degrees", self.degrees));
        }
        if self.units > crate::mesh::rules::BONE_STILL_UNITS {
            p.push(format!("shifts {:.1} units", self.units));
        }
        if self.scale > crate::mesh::rules::BONE_STILL_UNITS {
            p.push(format!("scales by {:.2}", self.scale));
        }
        p.join(" and ")
    }
}

/// The hero's animation, read from the files the model names.
#[derive(Debug, Clone, Default)]
pub struct Motion {
    /// The animation skeleton (`.vnmskel`) the model names.
    pub skeleton: String,
    pub names: Vec<String>,
    pub parents: Vec<i32>,
    /// Model-space position and rotation (x, y, z, w) of each animation bone in its reference pose.
    pub at: Vec<V>,
    pub rot: Vec<[f64; 4]>,
    pub moved: Vec<Moved>,
    /// Clips of that skeleton read, and clips that could not be.
    pub clips: usize,
    pub unread: Vec<String>,
    /// Where the bounded walk over the graphs stopped, when it did.
    pub stopped: Option<String>,
    /// The anim graphs read on the way (compiled paths).
    pub graphs: BTreeSet<String>,
}

/// The most anim graphs and clips `motion` reads for one model. A hero's graphs reach about 300 clips (6875).
pub const MOTION_FILES: usize = 4000;

impl Motion {
    /// The animation bone a model bone takes its pose from: the one of its name, case aside, as the game's names are
    /// (a hero's model has `pelvis` where its animation skeleton has `Pelvis`).
    pub fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name).or_else(|| self.names.iter().position(|n| n.eq_ignore_ascii_case(name)))
    }

    fn parent(&self, i: usize) -> Option<usize> {
        self.parents.get(i).and_then(|&p| usize::try_from(p).ok()).filter(|&p| p < self.names.len() && p != i)
    }

    /// Why the clips read cannot say how the hero moves, if they cannot: none of the skeleton's was found, the walk
    /// stopped, or a clip in the game did not decode (a clip the game does not have cannot play, and is not counted).
    pub fn incomplete(&self) -> Option<String> {
        let broken = self.unread.iter().filter(|u| !u.ends_with(": not in the game")).count();
        if self.clips == 0 {
            Some("no clip of its animation skeleton was found through its graphs".into())
        } else if let Some(s) = &self.stopped {
            Some(format!("the walk over its graphs stopped {s}"))
        } else if broken > 0 {
            Some(format!("{broken} of its clips could not be decoded"))
        } else {
            None
        }
    }

    /// The animation bones that move `a` against `b` (`None` is the model's origin, which no clip moves: root motion
    /// is kept apart from the pose), with the most each carries a point at `point` (model space, at rest): every bone
    /// from each up to their common ancestor, the ancestor itself left out, that the clips do not leave still.
    pub fn between(&self, a: Option<usize>, b: Option<usize>, point: V) -> Vec<(usize, f64)> {
        let up = |i: Option<usize>| {
            let mut path = Vec::new();
            let mut at = i;
            while let Some(x) = at {
                if path.contains(&x) {
                    break;
                }
                path.push(x);
                at = self.parent(x);
            }
            path
        };
        let (pa, pb) = (up(a), up(b));
        let common = pa.iter().find(|x| pb.contains(x)).copied();
        let side = |p: &[usize]| p.iter().take_while(|&&x| Some(x) != common).copied().collect::<Vec<_>>();
        side(&pa)
            .into_iter()
            .chain(side(&pb))
            .filter_map(|x| {
                let m = self.moved.get(x)?;
                let lever = norm(sub(point, self.at.get(x).copied().unwrap_or([0.0; 3])));
                (!m.still()).then(|| (x, m.sweep(lever)))
            })
            .collect()
    }
}

/// Read the hero's animation for a model: the animation skeleton it names, and every clip of that skeleton its anim
/// graphs reach (graphs through their references, bounded by `MOTION_FILES`). `read` returns a game file's bytes by
/// its compiled path. `Err` when the model names no animation skeleton or the skeleton cannot be read.
pub fn motion(model: &[u8], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Motion, String> {
    let d = match resource::kv3_block(model, b"DATA") {
        Some(Ok(d)) => d,
        _ => return Err("the model's data block could not be read".into()),
    };
    let skeleton = d.get("m_vecNmSkeletonRefs").map(Value::as_array).unwrap_or(&[]).iter().find_map(Value::as_str).map(str::to_string);
    let Some(skeleton) = skeleton else { return Err("the model names no animation skeleton".into()) };
    let compiled = |p: &str| {
        let p = p.to_ascii_lowercase().replace('\\', "/");
        if p.ends_with("_c") { p } else { format!("{p}_c") }
    };
    let sk_bytes = read(&compiled(&skeleton)).ok_or_else(|| format!("its animation skeleton {skeleton} is not in the game"))?;
    let sk = match resource::kv3_block(&sk_bytes, b"DATA") {
        Some(Ok(v)) => v,
        _ => return Err(format!("its animation skeleton {skeleton} could not be decoded")),
    };
    let names: Vec<String> = sk.get("m_boneIDs").map(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_str).map(str::to_string).collect();
    let parents: Vec<i32> = sk.get("m_parentIndices").map(Value::numbers).unwrap_or_default().iter().map(|&x| x as i32).collect();
    // each reference transform is position (3), scale, rotation (x, y, z, w)
    let reference: Vec<Pose> = sk.get("m_parentSpaceReferencePose").map(Value::as_array).unwrap_or(&[]).iter().map(|t| Pose::from_reference(&t.numbers())).collect();
    if names.is_empty() {
        return Err(format!("its animation skeleton {skeleton} has no bones"));
    }
    let mut m = Motion { skeleton: skeleton.clone(), moved: vec![Moved::default(); names.len()], names, parents, ..Default::default() };
    // model-space reference positions, parents first (a parent always comes before its children)
    let mut world: Vec<([f64; 4], V, f64)> = Vec::with_capacity(m.names.len());
    for i in 0..m.names.len() {
        let p = reference.get(i).copied().unwrap_or(Pose::IDENTITY);
        let w = match m.parent(i).filter(|&q| q < world.len()) {
            Some(q) => {
                let (qr, qt, qs) = world[q];
                (qmul(qr, p.rot), add(qt, rotate(qr, p.pos.map(|x| x * qs))), qs * p.scale)
            }
            None => (p.rot, p.pos, p.scale),
        };
        world.push(w);
    }
    m.at = world.iter().map(|w| w.1).collect();
    m.rot = world.iter().map(|w| w.0).collect();
    let mut queue: Vec<String> = d.get("m_animGraph2Refs").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|g| g.get("m_hGraph").and_then(Value::as_str)).map(compiled).collect();
    let mut seen: BTreeSet<String> = queue.iter().cloned().collect();
    let mut walked = 0usize;
    while let Some(path) = queue.pop() {
        if walked >= MOTION_FILES {
            m.stopped = Some(format!("after {MOTION_FILES} anim graphs and clips, with {} more unread", queue.len() + 1));
            break;
        }
        walked += 1;
        let Some(bytes) = read(&path) else {
            if path.ends_with(".vnmclip_c") {
                m.unread.push(format!("{path}: not in the game"));
            }
            continue;
        };
        if path.ends_with(".vnmclip_c") {
            match clip(&bytes, &skeleton, &reference) {
                Ok(Some(per_bone)) => {
                    m.clips += 1;
                    for (acc, x) in m.moved.iter_mut().zip(per_bone) {
                        acc.degrees = acc.degrees.max(x.degrees);
                        acc.units = acc.units.max(x.units);
                        acc.scale = acc.scale.max(x.scale);
                    }
                }
                Ok(None) => {}
                Err(e) => m.unread.push(format!("{path}: {e}")),
            }
            continue;
        }
        m.graphs.insert(path.clone());
        let Ok(r) = resource::parse(&bytes) else { continue };
        for e in &r.ext_refs {
            let p = e.compiled_path();
            if (p.ends_with(".vnmgraph_c") || p.ends_with(".vnmclip_c")) && seen.insert(p.clone()) {
                queue.push(p);
            }
        }
    }
    Ok(m)
}

/// The anim graphs and clips the game can play on a model: its AnimGraph 2 graphs (`m_animGraph2Refs`) and every graph
/// and clip they reach through their references, as compiled paths. Only graphs are read; at most `MOTION_FILES` of
/// them. Empty when the model names no graph.
pub fn played(model: &[u8], read: &dyn Fn(&str) -> Option<Vec<u8>>) -> BTreeSet<String> {
    let compiled = |p: &str| {
        let p = p.to_ascii_lowercase().replace('\\', "/");
        if p.ends_with("_c") { p } else { format!("{p}_c") }
    };
    let Some(Ok(d)) = resource::kv3_block(model, b"DATA") else { return BTreeSet::new() };
    let mut queue: Vec<String> = d.get("m_animGraph2Refs").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|g| g.get("m_hGraph").and_then(Value::as_str)).map(compiled).collect();
    let mut seen: BTreeSet<String> = queue.iter().cloned().collect();
    let mut walked = 0usize;
    while let Some(path) = queue.pop() {
        if walked >= MOTION_FILES || path.ends_with(".vnmclip_c") {
            continue;
        }
        walked += 1;
        let Some(r) = read(&path).and_then(|b| resource::parse(&b).ok()) else { continue };
        for e in &r.ext_refs {
            let p = e.compiled_path();
            if (p.ends_with(".vnmgraph_c") || p.ends_with(".vnmclip_c")) && seen.insert(p.clone()) {
                queue.push(p);
            }
        }
    }
    seen
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The Hamilton product of two quaternions written x, y, z, w.
fn qmul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz]
}

/// `v` turned by the unit quaternion `q`.
fn rotate(q: [f64; 4], v: V) -> V {
    let r = qmul(qmul(q, [v[0], v[1], v[2], 0.0]), [-q[0], -q[1], -q[2], q[3]]);
    [r[0], r[1], r[2]]
}

/// A local transform: position, rotation (x, y, z, w), uniform scale.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    pos: V,
    rot: [f64; 4],
    scale: f64,
}

impl Pose {
    const IDENTITY: Pose = Pose { pos: [0.0; 3], rot: [0.0, 0.0, 0.0, 1.0], scale: 1.0 };

    fn from_reference(n: &[f64]) -> Pose {
        let g = |i: usize, d: f64| n.get(i).copied().unwrap_or(d);
        Pose { pos: [g(0, 0.0), g(1, 0.0), g(2, 0.0)], scale: g(3, 1.0), rot: [g(4, 0.0), g(5, 0.0), g(6, 0.0), g(7, 1.0)] }
    }

    /// How far `self` is from `to`: the angle between the rotations, the distance between the positions, the
    /// difference of the scales.
    fn from(&self, to: &Pose) -> Moved {
        let len = |q: &[f64; 4]| q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
        let dot = self.rot.iter().zip(&to.rot).map(|(a, b)| a * b).sum::<f64>() / (len(&self.rot) * len(&to.rot));
        Moved { degrees: 2.0 * dot.abs().min(1.0).acos().to_degrees(), units: norm(sub(self.pos, to.pos)), scale: (self.scale - to.scale).abs() }
    }
}

/// How far one clip takes each bone of `skeleton` from its reference pose (`reference`), the most over its frames.
/// An additive clip is a change laid over another pose, so it is measured from no change, and its scale track (a
/// change of scale, written as 0 for none) is not read as a scale. `Ok(None)` for a clip of another skeleton.
fn clip(bytes: &[u8], skeleton: &str, reference: &[Pose]) -> Result<Option<Vec<Moved>>, String> {
    let d = match resource::kv3_block(bytes, b"DATA") {
        Some(Ok(d)) => d,
        _ => return Err("its data could not be decoded".into()),
    };
    if !d.get("m_skeleton").and_then(Value::as_str).is_some_and(|s| s.eq_ignore_ascii_case(skeleton)) {
        return Ok(None);
    }
    let additive = d.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false);
    let mut out = Vec::<Moved>::new();
    visit_clip_poses(&d, |_, i, p| {
        let base = if additive { Pose::IDENTITY } else { reference.get(i).copied().unwrap_or(Pose::IDENTITY) };
        let x = p.from(&base);
        if i == out.len() {
            out.push(Moved::default());
        }
        let acc = &mut out[i];
        acc.degrees = acc.degrees.max(x.degrees);
        acc.units = acc.units.max(x.units);
        if !additive {
            acc.scale = acc.scale.max(x.scale);
        }
    })?;
    Ok(Some(out))
}

/// One moment of an animation clip: each bone's place against its parent, in its skeleton's order.
pub struct ClipPose {
    pub skeleton: String,
    /// Laid over another pose: not one by itself.
    pub additive: bool,
    /// (position, rotation x y z w, scale); the bones' names are in the skeleton's own file.
    pub bones: Vec<([f64; 3], [f64; 4], f64)>,
}

/// A clip's pose `seconds` in, held at its ends. `None` for a file that is not a readable clip.
pub fn clip_pose(clip: &[u8], seconds: f64) -> Option<ClipPose> {
    let d = resource::kv3_block(clip, b"DATA")?.ok()?;
    let length = d.get("m_flDuration").and_then(Value::as_f64).unwrap_or(0.0);
    let frames = d.get("m_compressedPoseOffsets").map(Value::numbers).unwrap_or_default().len().max(1);
    let want = if length > 0.0 { ((seconds / length).clamp(0.0, 1.0) * (frames - 1) as f64).round() as usize } else { 0 };
    let mut bones = Vec::new();
    visit_clip_poses(&d, |frame, _, p| {
        if frame == want {
            bones.push((p.pos, p.rot, p.scale));
        }
    })
    .ok()?;
    Some(ClipPose {
        skeleton: d.get("m_skeleton").and_then(Value::as_str).unwrap_or("").to_string(),
        additive: d.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false),
        bones,
    })
}

/// The most poses (bones times frames) `clip_moves` holds: Valve's longest clips are far under it, and a file's own
/// counts must not decide it.
const MOST_POSES: usize = 4_000_000;

/// What a clip moves that Valve's at the same path does not: for each bone the largest turn in degrees and the largest
/// shift in units between the two against its parent, by its place in the skeleton, largest turn first. A clip of
/// another number of frames is held to Valve's at the same share of its length. Bones under `turn` and `shift` are left
/// out. `Err` when the two cannot be laid side by side.
pub fn clip_moves(ours: &Value, valve: &Value, turn: f64, shift: f64) -> Result<Vec<(usize, f64, f64)>, String> {
    Ok(clip_moves_full(ours, valve, turn, shift, f64::INFINITY)?.into_iter().map(|(i, d, u, _)| (i, d, u)).collect())
}

/// Like [`clip_moves`], also reporting each bone's largest scale difference (for non-additive clips).
pub fn clip_moves_full(ours: &Value, valve: &Value, turn: f64, shift: f64, scale: f64) -> Result<Vec<(usize, f64, f64, f64)>, String> {
    let text = |d: &Value| d.get("m_skeleton").and_then(Value::as_str).unwrap_or("").to_string();
    if text(ours) != text(valve) {
        return Err("the two are for different skeletons".into());
    }
    let additive = ours.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false)
        || valve.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false);
    let size = |d: &Value| (d.get("m_trackCompressionSettings").map(|t| t.as_array().len()).unwrap_or(0), d.get("m_compressedPoseOffsets").map(|t| t.numbers().len()).unwrap_or(0).max(1));
    let ((bones, frames), (theirs, last)) = (size(ours), size(valve));
    if bones != theirs {
        return Err(format!("it moves {bones} bones, Valve's {theirs}"));
    }
    if bones.saturating_mul(frames.max(last)) > MOST_POSES {
        return Err("it has more poses than this compares".into());
    }
    let mut stock: Vec<Pose> = Vec::new();
    visit_clip_poses(valve, |_, _, p| stock.push(p))?;
    let mut out = vec![(0.0f64, 0.0f64, 0.0f64); bones];
    visit_clip_poses(ours, |frame, i, p| {
        let at = if frames > 1 { (frame as f64 / (frames - 1) as f64 * (last - 1) as f64).round() as usize } else { 0 };
        if let (Some(v), Some(o)) = (stock.get(at * bones + i), out.get_mut(i)) {
            let x = p.from(v);
            *o = (o.0.max(x.degrees), o.1.max(x.units), o.2.max(if additive { 0.0 } else { x.scale }));
        }
    })?;
    let mut out: Vec<(usize, f64, f64, f64)> = out
        .into_iter()
        .enumerate()
        .map(|(i, (d, u, s))| (i, d, u, s))
        .filter(|x| x.1 >= turn || x.2 >= shift || x.3 >= scale)
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| b.2.total_cmp(&a.2)).then_with(|| b.3.total_cmp(&a.3)));
    Ok(out)
}

/// The names of a skeleton file's bones, in the order a clip's tracks have.
pub fn bone_names(skeleton: &[u8]) -> Vec<String> {
    resource::kv3_block(skeleton, b"DATA").and_then(Result::ok).and_then(|d| d.get("m_boneIDs").map(|b| b.as_array().iter().map(|n| n.as_str().unwrap_or("").to_string()).collect())).unwrap_or_default()
}

/// Walk the primary tracks in skeleton order and report the stored frame number and local transform.
fn visit_clip_poses(d: &Value, mut visit: impl FnMut(usize, usize, Pose)) -> Result<(), String> {
    let range = |t: &Value, k: &str| {
        let r = t.get(k);
        (r.and_then(|r| r.get("m_flRangeStart")).and_then(Value::as_f64).unwrap_or(0.0), r.and_then(|r| r.get("m_flRangeLength")).and_then(Value::as_f64).unwrap_or(0.0))
    };
    struct Track {
        x: (f64, f64),
        y: (f64, f64),
        z: (f64, f64),
        s: (f64, f64),
        rot: [f64; 4],
        rot_static: bool,
        pos_static: bool,
        scale_static: bool,
    }
    let tracks: Vec<Track> = d
        .get("m_trackCompressionSettings")
        .map(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .map(|t| {
            let q = t.get("m_constantRotation").map(Value::numbers).unwrap_or_default();
            let flag = |k: &str| t.get(k).and_then(Value::as_bool).unwrap_or(true);
            Track {
                x: range(t, "m_translationRangeX"),
                y: range(t, "m_translationRangeY"),
                z: range(t, "m_translationRangeZ"),
                s: range(t, "m_scaleRange"),
                rot: [q.first().copied().unwrap_or(0.0), q.get(1).copied().unwrap_or(0.0), q.get(2).copied().unwrap_or(0.0), q.get(3).copied().unwrap_or(1.0)],
                rot_static: flag("m_bIsRotationStatic"),
                pos_static: flag("m_bIsTranslationStatic"),
                scale_static: flag("m_bIsScaleStatic"),
            }
        })
        .collect();
    let bytes_of = |v: &Value| -> Vec<u8> {
        match v {
            Value::Blob(b) => b.clone(),
            other => other.numbers().iter().map(|&x| x as u8).collect(),
        }
    };
    let raw = d.get("m_compressedPoseData").map(bytes_of).unwrap_or_default();
    let words: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let offsets: Vec<usize> = d.get("m_compressedPoseOffsets").map(Value::numbers).unwrap_or_default().iter().map(|&x| x.max(0.0) as usize).collect();
    let unorm = |u: u16, (start, len): (f64, f64)| start + len * (u as f64 / 65535.0);
    // A fully static clip stores one pose regardless of its timeline length.
    let frames = if offsets.is_empty() { vec![0] } else { offsets };
    for (frame, at) in frames.into_iter().enumerate() {
        let mut cursor = at;
        let mut take = |k: usize| -> Result<&[u16], String> {
            let end = cursor.checked_add(k).ok_or("its frame offset is out of range")?;
            let s = words.get(cursor..end).ok_or("its pose data ends inside a frame")?;
            cursor = end;
            Ok(s)
        };
        for (i, t) in tracks.iter().enumerate() {
            let mut p = Pose { pos: [t.x.0, t.y.0, t.z.0], rot: t.rot, scale: t.s.0 };
            if !t.rot_static {
                p.rot = quaternion(take(3)?);
            }
            if !t.pos_static {
                let v = take(3)?;
                p.pos = [unorm(v[0], t.x), unorm(v[1], t.y), unorm(v[2], t.z)];
            }
            if !t.scale_static {
                p.scale = unorm(take(1)?[0], t.s);
            }
            visit(frame, i, p);
        }
    }
    Ok(())
}

/// Shortest rotation from the bind orientation, written as a local axis times degrees.
/// q and -q encode the same orientation.
fn rotation_delta(bind: Pose, pose: Pose) -> V {
    let [x, y, z, w] = bind.rot;
    let q = qmul([-x, -y, -z, w], pose.rot);
    let axis = [q[0], q[1], q[2]];
    let length = norm(axis);
    let degrees = 2.0 * length.atan2(q[3].abs()).to_degrees();
    axis.map(|v| v * degrees.copysign(q[3]) / length.max(f64::EPSILON))
}

/// Compare the middle hinges of fingers with flexion actually observed in the stock clip.
/// A modest stock curl is needed to infer the bend direction. Additive clips have no absolute pose.
pub(super) fn finger_backbends(ours: &Value, stock: &Value, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<String> {
    // Screening thresholds, in degrees. Require enough movement to identify a flexion direction
    // and leave room for a different pose past the stock clip's greatest extension.
    const MIN_STOCK_FLEXION: f64 = 20.0;
    const EXTENSION_MARGIN: f64 = 10.0;

    let analyze = || -> Option<Vec<String>> {
        let skeleton = ours.get("m_skeleton")?.as_str()?;
        if stock.get("m_skeleton")?.as_str()? != skeleton
            || [ours, stock].iter().any(|clip| clip.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false))
        {
            return None;
        }
        let skel = read(&super::deep::compiled(skeleton))?;
        let data = resource::kv3_block(&skel, b"DATA")?.ok()?;
        let names = data.get("m_boneIDs")?.as_array();
        let bind = data.get("m_parentSpaceReferencePose")?.as_array();
        if names.len() != bind.len() || [ours, stock].iter().any(|clip| clip.get("m_trackCompressionSettings").map(Value::as_array).unwrap_or(&[]).len() != names.len()) {
            return None;
        }
        let mut hinges: Vec<_> = names.iter().zip(bind).map(|(name, transform)| {
            let name = name.as_str()?;
            let mut parts = name.split('_');
            if parts.next()? != "finger" || !matches!(parts.next()?, "index" | "middle" | "ring" | "pinky")
                || parts.next()? != "1" || !matches!(parts.next()?, "L" | "R" | "l" | "r") || parts.next().is_some()
            {
                return None;
            }
            let transform = transform.numbers();
            (transform.len() == 8).then(|| (name, Pose::from_reference(&transform), Vec::<V>::new()))
        }).collect();
        visit_clip_poses(stock, |_, i, pose| {
            if let Some(Some((_, bind, samples))) = hinges.get_mut(i) {
                samples.push(rotation_delta(*bind, pose));
            }
        }).ok()?;
        // The flexion axis from the hand's own shape where the skeleton has one: a finger closes toward the palm,
        // and the palm is on the thumb's side of the knuckles. A stock clip that only opens a finger (a trigger
        // finger laid along a gun's frame) would otherwise teach the opening as the flexion and call a curl a backbend.
        let parents: Vec<i64> = data.get("m_parentIndices").map(Value::numbers).unwrap_or_default().iter().map(|&x| x as i64).collect();
        let reference: Vec<Pose> = bind.iter().map(|t| Pose::from_reference(&t.numbers())).collect();
        let names_s: Vec<&str> = names.iter().map(|n| n.as_str().unwrap_or("")).collect();
        let shaped = |name: &str| -> Option<V> {
            if parents.len() != reference.len() {
                return None;
            }
            let model = model_reference(&parents, &reference);
            let side = name.rsplit('_').next()?;
            let finger = name.split('_').nth(1)?;
            let at = |n: String| names_s.iter().position(|x| x.eq_ignore_ascii_case(&n)).and_then(|i| model[i]);
            let (jq, jp) = at(format!("finger_{finger}_1_{side}"))?;
            let (_, tip) = at(format!("finger_{finger}_2_{side}"))?;
            let palm = palm_side(&|n: &str| at(n.to_string()).map(|m| m.1), side)?;
            let seg = sub(tip, jp);
            let k = cross3(seg, palm);
            let l = norm(k);
            (l > 1e-9).then(|| rotate([-jq[0], -jq[1], -jq[2], jq[3]], k.map(|x| x / l)))
        };
        let mut limits: Vec<_> = hinges.iter().map(|hinge| {
            let (name, bind, samples) = hinge.as_ref()?;
            if let Some(axis) = shaped(name) {
                let lower = samples.iter().map(|v| project(*v, axis)).fold(0.0, f64::min);
                return Some((*name, *bind, axis, lower, None::<(usize, f64)>));
            }
            let peak = samples.iter().max_by(|a, b| norm(**a).total_cmp(&norm(**b)))?;
            let extent = norm(*peak);
            if extent < MIN_STOCK_FLEXION {
                return None;
            }
            let axis = peak.map(|v| v / extent);
            let lower = samples.iter().map(|v| project(*v, axis)).fold(0.0, f64::min);
            (lower > -extent / 3.0).then_some((*name, *bind, axis, lower, None::<(usize, f64)>))
        }).collect();
        visit_clip_poses(ours, |frame, i, pose| {
            if let Some(Some((_, bind, axis, floor, worst))) = limits.get_mut(i) {
                let degrees = project(rotation_delta(*bind, pose), *axis);
                if degrees < *floor - EXTENSION_MARGIN && worst.is_none_or(|(_, prev)| degrees < prev) {
                    *worst = Some((frame, degrees));
                }
            }
        }).ok()?;
        Some(limits.into_iter().flatten().filter_map(|(name, _, _, floor, worst)| {
            let (frame, degrees) = worst?;
            Some(format!("'{name}' extends {:.1} degrees beyond the stock clip's range at frame {frame} (zero-based); check for a backward bend", floor - degrees))
        }).collect())
    };
    analyze().unwrap_or_default()
}

/// M172: the wrists, elbows and knees of a replacement clip, against what a body does and what the stock clip at the
/// same path already does. A hand placed in the world by IK takes whatever turn is left over at the wrist, and a
/// shortest-arc IK leaves the elbow twisted off its hinge; nothing in the compiler stops either.
///
/// An elbow or knee (`arm_lower_*`, `leg_lower_*`) turns about one axis: the axis of its reference rotation (Valve's
/// bind pose bends both about it), or the stock clip's largest turn when the reference is nearly straight. Turning off
/// that axis is the joint twisting or bending sideways. A wrist (`hand_*`) is read in the hand's own frame, taken from
/// the reference pose of its fingers' first joints: its length toward the middle finger, the knuckle line from the
/// little finger to the index, and the palm on the thumb's side. Flexion is about the knuckle line, deviation about
/// the palm's normal (toward the index, radial) and the forearm's turn about the hand's length. Each is reported
/// past the larger of a relaxed body's reach and the stock clip's own at that frame, by a margin.
pub(super) fn joint_strains(ours: &Value, stock: &Value, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<String> {
    // degrees: what a relaxed wrist reaches (a little inside a clinic's active range), and how far an elbow or knee
    // may turn off its hinge; MARGIN beyond the larger of these and the stock clip before a warning
    const FLEXION: f64 = 75.0;
    const EXTENSION: f64 = 65.0;
    const RADIAL: f64 = 22.0;
    const ULNAR: f64 = 35.0;
    const TURN: f64 = 90.0;
    const OFF_HINGE: f64 = 3.0;
    const MARGIN: f64 = 10.0;
    const MIN_HINGE: f64 = 10.0;

    let analyze = || -> Option<Vec<String>> {
        let skeleton = ours.get("m_skeleton")?.as_str()?;
        if stock.get("m_skeleton")?.as_str()? != skeleton
            || [ours, stock].iter().any(|clip| clip.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false))
        {
            return None;
        }
        let skel = read(&super::deep::compiled(skeleton))?;
        let data = resource::kv3_block(&skel, b"DATA")?.ok()?;
        let names: Vec<String> = data.get("m_boneIDs")?.as_array().iter().map(|n| n.as_str().unwrap_or("").to_string()).collect();
        let parents: Vec<i64> = data.get("m_parentIndices")?.numbers().iter().map(|&x| x as i64).collect();
        let bind: Vec<Pose> = data.get("m_parentSpaceReferencePose")?.as_array().iter().map(|t| Pose::from_reference(&t.numbers())).collect();
        if names.len() != bind.len() || parents.len() != bind.len()
            || [ours, stock].iter().any(|clip| clip.get("m_trackCompressionSettings").map(Value::as_array).unwrap_or(&[]).len() != names.len())
        {
            return None;
        }
        let model = model_reference(&parents, &bind);
        let index = |n: &str| names.iter().position(|x| x.eq_ignore_ascii_case(n));
        let unit = |v: V| { let l = norm(v).max(1e-12); v.map(|x| x / l) };
        let cross = |a: V, b: V| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        enum Joint { Hinge(V), Wrist { length: V, flex: V, radial: V } }
        // a hinge's axis: its reference turn, or where the reference is nearly straight the stock clip's largest turn
        let hinges: Vec<(usize, String)> = ["L", "R"].iter().flat_map(|side| ["arm_lower", "leg_lower"].map(|k| format!("{k}_{side}")))
            .filter_map(|n| index(&n).map(|i| (i, n))).collect();
        let mut peak: HashMap<usize, V> = HashMap::new();
        visit_clip_poses(stock, |_, i, pose| {
            if hinges.iter().any(|(h, _)| *h == i) {
                let d = rotation_delta(bind[i], pose);
                let e = peak.entry(i).or_insert([0.0; 3]);
                if norm(d) > norm(*e) {
                    *e = d;
                }
            }
        }).ok()?;
        let mut joints: Vec<(usize, String, Joint)> = Vec::new();
        for (i, name) in hinges {
            let axis = rotation_delta(Pose::IDENTITY, bind[i]);
            let stock_turn = peak.get(&i).copied().unwrap_or([0.0; 3]);
            if norm(axis) >= MIN_HINGE {
                joints.push((i, name, Joint::Hinge(unit(axis))));
            } else if norm(stock_turn) >= 2.0 * MIN_HINGE {
                joints.push((i, name, Joint::Hinge(unit(stock_turn))));
            }
        }
        for side in ["L", "R"] {
            let finger = |f: &str| index(&format!("finger_{f}_0_{side}"));
            if let (Some(h), Some(m), Some(ix), Some(px), Some(th)) = (index(&format!("hand_{side}")), finger("middle"), finger("index"), finger("pinky"), finger("thumb")) {
                let (hq, hp) = model[h]?;
                let inv = [-hq[0], -hq[1], -hq[2], hq[3]];
                let local = |j: usize| model[j].map(|(_, p)| rotate(inv, sub(p, hp)));
                let length = unit(local(m)?);
                let across = sub(local(ix)?, local(px)?);
                let across = unit(sub(across, length.map(|x| x * dot(across, length))));
                let mut palm = cross(length, across);
                if dot(local(th)?, palm) < 0.0 {
                    palm = palm.map(|x| -x);
                }
                // flexion turns the fingers toward the palm, radial deviation toward the index
                joints.push((h, format!("hand_{side}"), Joint::Wrist { length, flex: cross(length, palm), radial: cross(length, across) }));
            }
        }
        if joints.is_empty() {
            return None;
        }
        // (off the hinge) or (flexion, radial, turn) of a local rotation
        let measure = |j: &Joint, bind: Pose, pose: Pose| -> [f64; 3] {
            let [x, y, z, w] = bind.rot;
            match j {
                Joint::Hinge(axis) => {
                    // the bind turn is about the hinge too, so what is off it is off in either frame
                    let (_, swing) = swing_twist(qmul([-x, -y, -z, w], pose.rot), *axis);
                    [norm(swing), 0.0, 0.0]
                }
                Joint::Wrist { length, flex, radial } => {
                    let (twist, swing) = swing_twist(qmul([-x, -y, -z, w], pose.rot), *length);
                    [dot(swing, *flex), dot(swing, *radial), twist]
                }
            }
        };
        let mut stock_at: HashMap<(usize, usize), [f64; 3]> = HashMap::new();
        let wanted: HashMap<usize, usize> = joints.iter().enumerate().map(|(k, (i, _, _))| (*i, k)).collect();
        visit_clip_poses(stock, |frame, i, pose| {
            if let Some(&k) = wanted.get(&i) {
                stock_at.insert((k, frame), measure(&joints[k].2, bind[i], pose));
            }
        }).ok()?;
        // the stock clip's furthest, for a replacement of another number of frames: which of its moments is which of the
        // stock clip's is not known (it may be slower, or play it twice), so it is held to the furthest it ever goes
        let frames = |d: &Value| d.get("m_compressedPoseOffsets").map(|t| t.numbers().len()).unwrap_or(0).max(1);
        let same_length = frames(ours) == frames(stock);
        let mut stock_max: HashMap<usize, [f64; 6]> = HashMap::new();
        for ((k, _), m) in &stock_at {
            let e = stock_max.entry(*k).or_insert([0.0; 6]);
            for (a, v) in m.iter().enumerate() {
                e[2 * a] = e[2 * a].max(*v);
                e[2 * a + 1] = e[2 * a + 1].max(-*v);
            }
        }
        // per joint and measure, the worst: (over, degrees, stock, frame)
        let mut worst: BTreeMap<(usize, &'static str), (f64, f64, f64, usize)> = BTreeMap::new();
        visit_clip_poses(ours, |frame, i, pose| {
            let Some(&k) = wanted.get(&i) else { return };
            let m = measure(&joints[k].2, bind[i], pose);
            let s = stock_at.get(&(k, frame)).copied().filter(|_| same_length);
            let sm = stock_max.get(&k).copied().unwrap_or([0.0; 6]);
            let stock_of = |a: usize, sign: f64| s.map_or(if sign > 0.0 { sm[2 * a] } else { sm[2 * a + 1] }, |s| sign * s[a]).max(0.0);
            let checks: &[(&'static str, usize, f64, f64)] = match joints[k].2 {
                Joint::Hinge(_) => &[("off its hinge", 0, 1.0, OFF_HINGE)],
                Joint::Wrist { .. } => &[("flexed", 0, 1.0, FLEXION), ("bent back", 0, -1.0, EXTENSION), ("bent toward the thumb", 1, 1.0, RADIAL),
                                         ("bent toward the little finger", 1, -1.0, ULNAR), ("turned", 2, 1.0, TURN), ("turned", 2, -1.0, TURN)],
            };
            for &(what, a, sign, limit) in checks {
                let deg = sign * m[a];
                let st = stock_of(a, sign);
                let over = deg - limit.max(st) - MARGIN;
                if over > 0.0 && worst.get(&(k, what)).is_none_or(|w| over > w.0) {
                    worst.insert((k, what), (over, deg, st, frame));
                }
            }
        }).ok()?;
        Some(worst.into_iter().map(|((k, what), (_, deg, st, frame))| {
            let name = &joints[k].1;
            match joints[k].2 {
                Joint::Hinge(_) => format!("'{name}' turns {deg:.0} degrees off its hinge at frame {frame} (zero-based; the stock clip {st:.0}): the joint twists or bends sideways"),
                Joint::Wrist { .. } => format!("'{name}' is {what} {deg:.0} degrees at frame {frame} (zero-based; the stock clip {st:.0}): past what a wrist does"),
            }
        }).collect())
    };
    analyze().unwrap_or_default()
}

/// M181: a replacement clip that rises or sinks other than the stock clip at the same path does.
///
/// A clip that climbs (a mantle, a jump, a rope, the wait on a zipline's tether) keeps the climb in its root motion,
/// one model-space transform a frame, and the body against the root. A decompiled clip has the body right and the root
/// at rest, and the compiler takes only the horizontal travel back from it. So the climb is lost, or a tool that puts
/// it back takes it off the body as well and the hero sinks by all of it. Read as how much of the stock clip's rise
/// the hips are off by, over the whole clip: a pose that is merely different does not follow the rise.
pub(super) fn lost_climb(ours: &Value, stock: &Value, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<String> {
    // units: less than this is a pose, not travel; and how closely the hips must follow the rise to be called it
    const RISE: f64 = 3.0;
    const FOLLOWS: f64 = 0.5;
    const LEFT_OVER: f64 = 0.2;

    let skeleton = ours.get("m_skeleton")?.as_str()?;
    if stock.get("m_skeleton")?.as_str()? != skeleton
        || [ours, stock].iter().any(|clip| clip.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false))
    {
        return None;
    }
    let climb = |clip: &Value| -> Vec<f64> {
        clip.get("m_rootMotion").and_then(|r| r.get("m_transforms")).map(Value::as_array).unwrap_or(&[]).iter().map(|t| t.numbers().get(2).copied().unwrap_or(0.0)).collect()
    };
    let rise = climb(stock);
    let (at, &most) = rise.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    if most.abs() < RISE {
        return None;
    }
    // how much of the rise `off` is: 1 all of it, -1 all of it the other way; None when it does not follow the rise
    let share = |off: &[f64]| -> Option<f64> {
        let pairs = || off.iter().zip(&rise);
        let k = pairs().map(|(o, r)| o * r).sum::<f64>() / pairs().map(|(_, r)| r * r).sum::<f64>().max(1e-12);
        let left: f64 = pairs().map(|(o, r)| (o - k * r).powi(2)).sum();
        (k.abs() > FOLLOWS && left < LEFT_OVER * pairs().map(|(_, r)| (k * r).powi(2)).sum::<f64>()).then_some(k)
    };
    // a clip with other frames than the stock one is another clip's timing: nothing to hold it to frame by frame
    let frames = |clip: &Value| clip.get("m_nNumFrames").and_then(Value::as_f64).unwrap_or(0.0) as usize;
    if frames(ours) != frames(stock) || rise.len() != frames(stock) {
        return None;
    }
    let mut mine = climb(ours);
    if mine.len() <= 1 {
        mine = vec![mine.first().copied().unwrap_or(0.0); rise.len()];       // a still root is stored once
    }
    let missing: Vec<f64> = mine.iter().zip(&rise).map(|(m, r)| m - r).collect();
    if share(&missing).is_some() {
        return Some(format!("its root travels {:.0} units up or down by frame {at} (zero-based) where the stock clip's travels {:.0}: the hero does not go where the game takes the clip", mine.get(at)?, most));
    }

    let data = resource::kv3_block(&read(&super::deep::compiled(skeleton))?, b"DATA")?.ok()?;
    let names: Vec<String> = data.get("m_boneIDs")?.as_array().iter().map(|n| n.as_str().unwrap_or("").to_string()).collect();
    let parents: Vec<i64> = data.get("m_parentIndices")?.numbers().iter().map(|&x| x as i64).collect();
    if [ours, stock].iter().any(|clip| clip.get("m_trackCompressionSettings").map(Value::as_array).unwrap_or(&[]).len() != names.len()) {
        return None;
    }
    let hips = names.iter().position(|n| n.eq_ignore_ascii_case("pelvis"))?;
    let root = usize::try_from(*parents.get(hips)?).ok()?;
    if *parents.get(root)? >= 0 {
        return None;
    }
    let height = |clip: &Value| -> Option<Vec<f64>> {
        let (mut roots, mut out) = (Vec::new(), Vec::new());
        visit_clip_poses(clip, |_, i, pose| {
            if i == root {
                roots.push(pose);
            }
            if i == hips {
                out.push(pose.pos);
            }
        }).ok()?;
        let mut out: Vec<f64> = out.into_iter().zip(&roots).map(|(p, r)| add(r.pos, rotate(r.rot, p))[2]).collect();
        if out.len() == 1 {
            out = vec![out[0]; rise.len()];                                    // a still clip stores one pose
        }
        (out.len() == rise.len()).then_some(out)
    };
    let off: Vec<f64> = height(ours)?.iter().zip(height(stock)?).map(|(o, s)| o - s).collect();
    let k = share(&off)?;
    Some(format!("the hips are {:.0} units {} the stock clip's at frame {at} (zero-based), and follow its rise of {:.0} all through: the climb is {} the body as well as in the root motion, so the hero {} by it",
        off[at].abs(), if off[at] < 0.0 { "below" } else { "above" }, most.abs(), if k < 0.0 { "taken off" } else { "added to" }, if off[at] < 0.0 { "sinks" } else { "floats up" }))
}

/// M185: a bone thrown hundreds or thousands of units from its bind position while scaled near zero (either on its own
/// track or via a scaled-down ancestor). When animation blending scales the bone back up before its position returns,
/// geometry weighted to it stretches across the screen for a frame (seen on 6965: Rem's Naptime balloon offset thrown
/// 16,866 units off under a 0.0001-scaled parent; none of the other 13,020 Valve clips does this).
pub(super) fn thrown_hidden_bones(clip: &Value, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<String> {
    const THROW_DIST: f64 = 500.0;
    const HIDDEN_SCALE: f64 = 0.05;

    let analyze = || -> Option<Vec<String>> {
        if clip.get("m_bIsAdditive").and_then(Value::as_bool).unwrap_or(false) {
            return None;
        }
        let skeleton = clip.get("m_skeleton")?.as_str()?;
        let tracks = clip.get("m_trackCompressionSettings")?.as_array();
        // Fast reject: skip reading the skeleton unless some track's translation bounds reach past THROW_DIST / 2.
        let range_far = |t: &Value, k: &str| {
            let r = t.get(k)?;
            let start = r.get("m_flRangeStart").and_then(Value::as_f64).unwrap_or(0.0);
            let len = r.get("m_flRangeLength").and_then(Value::as_f64).unwrap_or(0.0);
            Some(start.abs().max((start + len).abs()) > 250.0)
        };
        if !tracks.iter().any(|t| ["m_translationRangeX", "m_translationRangeY", "m_translationRangeZ"].iter().any(|k| range_far(t, k).unwrap_or(false))) {
            return Some(Vec::new());
        }
        let skel = read(&super::deep::compiled(skeleton))?;
        let data = resource::kv3_block(&skel, b"DATA")?.ok()?;
        let names: Vec<String> = data.get("m_boneIDs")?.as_array().iter().map(|n| n.as_str().unwrap_or("").to_string()).collect();
        let parents: Vec<i64> = data.get("m_parentIndices")?.numbers().iter().map(|&x| x as i64).collect();
        let bind: Vec<Pose> = data.get("m_parentSpaceReferencePose")?.as_array().iter().map(|t| Pose::from_reference(&t.numbers())).collect();
        let n = names.len();
        if n == 0 || parents.len() != n || bind.len() != n || tracks.len() != n {
            return None;
        }
        // Group decoded poses per frame to compute ancestor-accumulated scale.
        let mut by_frame: Vec<Vec<(V, f64)>> = Vec::new();
        visit_clip_poses(clip, |frame, i, pose| {
            if frame >= by_frame.len() {
                by_frame.resize_with(frame + 1, || vec![([0.0; 3], 1.0); n]);
            }
            if i < n {
                by_frame[frame][i] = (pose.pos, pose.scale);
            }
        }).ok()?;

        struct Acc {
            max_dist: f64,
            min_scale: f64,
            frames: Vec<usize>,
        }
        let mut hits: Vec<Option<Acc>> = (0..n).map(|_| None).collect();
        for (frame, row) in by_frame.iter().enumerate() {
            for i in 0..n {
                let d = norm(sub(row[i].0, bind[i].pos));
                if d <= THROW_DIST {
                    continue;
                }
                let mut eff = row[i].1;
                let mut p = parents[i];
                let mut guard = 0;
                while p >= 0 && (p as usize) < n && guard < n {
                    eff *= row[p as usize].1;
                    p = parents[p as usize];
                    guard += 1;
                }
                if eff < HIDDEN_SCALE {
                    let e = hits[i].get_or_insert(Acc { max_dist: 0.0, min_scale: f64::INFINITY, frames: Vec::new() });
                    e.max_dist = e.max_dist.max(d);
                    e.min_scale = e.min_scale.min(eff);
                    e.frames.push(frame);
                }
            }
        }
        let mut out = Vec::new();
        for (i, acc) in hits.into_iter().enumerate() {
            let Some(acc) = acc else { continue };
            out.push(format!(
                "bone '{}' sits up to {:.0} units from bind while scaled to {:.4} ({}): when scale blends back in before the bone returns, vertices on it stretch across the screen; keep the bone near its parent while scaled down",
                names[i],
                acc.max_dist,
                acc.min_scale,
                format_frame_runs(&acc.frames),
            ));
        }
        Some(out)
    };
    analyze().unwrap_or_default()
}

fn format_frame_runs(frames: &[usize]) -> String {
    if frames.is_empty() {
        return String::new();
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &f in frames {
        match runs.last_mut() {
            Some((_, end)) if f == *end + 1 => *end = f,
            _ => runs.push((f, f)),
        }
    }
    let parts: Vec<String> = runs.iter().take(4).map(|(a, b)| if a == b { format!("{a}") } else { format!("{a}..{b}") }).collect();
    let more = if runs.len() > 4 { format!(" (+{} more)", runs.len() - 4) } else { String::new() };
    let label = if frames.len() == 1 { "frame" } else { "frames" };
    format!("{label} {}{more}", parts.join(", "))
}

/// Split a rotation into its turn about `axis` (degrees) and the swing left over (a rotation vector, degrees).
fn swing_twist(q: [f64; 4], axis: V) -> (f64, V) {
    let q = if q[3] < 0.0 { q.map(|x| -x) } else { q };
    let along = q[0] * axis[0] + q[1] * axis[1] + q[2] * axis[2];
    let t = [axis[0] * along, axis[1] * along, axis[2] * along, q[3]];
    let tl = t.iter().map(|x| x * x).sum::<f64>().sqrt();
    let t = if tl > 1e-12 { t.map(|x| x / tl) } else { [0.0, 0.0, 0.0, 1.0] };
    let mut s = qmul(q, [-t[0], -t[1], -t[2], t[3]]);
    if s[3] < 0.0 {
        s = s.map(|x| -x);
    }
    let sv = [s[0], s[1], s[2]];
    let sl = norm(sv);
    let ang = 2.0 * sl.atan2(s[3]).to_degrees();
    let twist = 2.0 * (t[0] * axis[0] + t[1] * axis[1] + t[2] * axis[2]).atan2(t[3]).to_degrees();
    (twist, if sl > 1e-12 { sv.map(|x| x / sl * ang) } else { [0.0; 3] })
}

/// Every bone's reference pose in model space (rotation, position); `None` where a parent chain is broken.
fn model_reference(parents: &[i64], bind: &[Pose]) -> Vec<Option<([f64; 4], V)>> {
    let mut model: Vec<Option<([f64; 4], V)>> = vec![None; bind.len()];
    for start in 0..bind.len() {
        let mut chain = vec![start];
        while let Some(&i) = chain.last() {
            match parents.get(i) {
                Some(&j) if j >= 0 && (j as usize) < bind.len() && model[j as usize].is_none() && chain.len() < bind.len() => chain.push(j as usize),
                _ => break,
            }
        }
        for &i in chain.iter().rev() {
            if model[i].is_some() {
                continue;
            }
            let p = bind[i];
            model[i] = match parents.get(i) {
                Some(&j) if j >= 0 && (j as usize) < bind.len() => model[j as usize].map(|(q, o)| (qmul(q, p.rot), add(o, rotate(q, p.pos)))),
                _ => Some((p.rot, p.pos)),
            };
        }
    }
    model
}

fn cross3(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The palm's normal in model space, out of the palm (the side the thumb's base sits on), from the reference
/// positions of a hand and its fingers' first joints: `pos` gives a bone's model-space position by name.
fn palm_side(pos: &dyn Fn(&str) -> Option<V>, side: &str) -> Option<V> {
    let hand = pos(&format!("hand_{side}"))?;
    let length = sub(pos(&format!("finger_middle_0_{side}"))?, hand);
    let across = sub(pos(&format!("finger_index_0_{side}"))?, pos(&format!("finger_pinky_0_{side}"))?);
    let thumb = sub(pos(&format!("finger_thumb_0_{side}"))?, hand);
    let n = cross3(length, across);
    let l = norm(n);
    if l < 1e-9 {
        return None;
    }
    let n = n.map(|x| x / l);
    Some(if n[0] * thumb[0] + n[1] * thumb[1] + n[2] * thumb[2] < 0.0 { n.map(|x| -x) } else { n })
}

fn project(delta: V, axis: V) -> f64 {
    delta.iter().zip(axis).map(|(d, a)| d * a).sum()
}

/// A quaternion stored in three 16-bit words: the three smaller components in 15 bits over ±1/√2, the index of the
/// largest (rebuilt from the unit length) in the top bits of the first two words. Source 2 Viewer's `AnimationClip`
/// decodes it the same way.
fn quaternion(w: &[u16]) -> [f64; 4] {
    let (lo, len) = (-std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::SQRT_2);
    let g = |i: usize| w.get(i).copied().unwrap_or(0);
    let v = [(g(0) & 0x7fff) as f64, (g(1) & 0x7fff) as f64, g(2) as f64].map(|x| lo + x * len / 32767.0);
    let rest = (1.0 - v.iter().map(|x| x * x).sum::<f64>()).max(0.0).sqrt();
    match ((g(0) >> 14) & 2) | (g(1) >> 15) {
        0 => [rest, v[0], v[1], v[2]],
        1 => [v[0], rest, v[1], v[2]],
        2 => [v[0], v[1], rest, v[2]],
        _ => [v[0], v[1], v[2], rest],
    }
}

// ------------------------------------------------------------------------------- who outside the model names a bone

/// The bone users of a build (`magician index` writes them beside the users index, `bone_users.tsv`): every name a
/// file outside a model names as a bone, with the kind of file (`graph`, `clip`, `particle`, `vdata`, or `code` for
/// a string the game's client library holds), the key it sits under and the file. Names are lowercase: the engine
/// finds a bone by name, case aside.
///
/// What the index found on 6880: only the anim graphs name bones (`m_boneID`, `m_effectorBoneID`,
/// `m_followTargetBone`, `m_bone`, `m_endEffectorBoneID`: IK targets, follow targets, root motion); particles, vdata
/// and clips name attachments and hitbox sets, never a bone. A graph poses the animation skeleton (`.vnmskel`), not
/// the model: Valve's own hero models lack bones their graphs name (`weaponHand_L` and `weaponHand_R` on most heroes,
/// leg IK targets on one) and those heroes play. The client code holds 154 of the names on Valve's hero models, and
/// Valve's models carry 153 of them (the other is an attachment's name on an effect model).
#[derive(Debug, Clone, Default)]
pub struct BoneUsers {
    pub by_name: HashMap<String, Vec<(String, String, String)>>,
    /// Whether the client library was read when the file was written (`code=yes`): without it, whether the code names
    /// a bone is unknown.
    pub code_read: bool,
}

/// The bone users file's format; one written in another is not read.
pub const BONE_USERS_REV: u32 = 1;

impl BoneUsers {
    /// Read `bone_users.tsv`: `None` when it is not one, or is in another format.
    pub fn parse(text: &str) -> Option<BoneUsers> {
        let head = text.lines().next()?;
        if !head.starts_with("# magician bone users ") || !head.split_whitespace().any(|w| w == format!("rev={BONE_USERS_REV}")) {
            return None;
        }
        let mut u = BoneUsers { code_read: head.split_whitespace().any(|w| w == "code=yes"), ..Default::default() };
        for l in text.lines().skip(1) {
            let p: Vec<&str> = l.split('\t').collect();
            if let [name, kind, key, path] = p[..] {
                u.by_name.entry(name.to_string()).or_default().push((kind.to_string(), key.to_string(), path.to_string()));
            }
        }
        Some(u)
    }

    fn of(&self, name: &str) -> &[(String, String, String)] {
        self.by_name.get(&name.to_ascii_lowercase()).map(Vec::as_slice).unwrap_or(&[])
    }
}

// ------------------------------------------------------------------------------- the judgement

/// Said of a lost or reparented bone whose loss or new parent changes nothing a player sees: the mark of an M062 finding
/// that is a warning (`deep::contract_severity`).
pub const NOTHING_CHANGES: &str = "nothing a player sees changes";

/// The bones a model bone's motion comes from, in one rig: itself when the animation skeleton has it, else the
/// nearest model ancestor it has (`None`: the model's origin). Bones between follow at their bind offsets.
fn anchor(r: &Rig, m: &Motion, i: usize) -> Option<usize> {
    let mut at = Some(i);
    let mut guard = 0;
    while let Some(x) = at {
        if let Some(a) = m.index(&r.names[x]) {
            return Some(a);
        }
        guard += 1;
        if guard > r.names.len() {
            break;
        }
        at = r.parent(x);
    }
    None
}

/// Bone `i` of a rig and every bone below it that follows it: one the animation skeleton lacks, reached through
/// others it lacks.
fn following(r: &Rig, m: &Motion, i: usize) -> Vec<usize> {
    let mut out = vec![i];
    let mut todo = vec![i];
    while let Some(b) = todo.pop() {
        for c in (0..r.names.len()).filter(|&c| r.parent(c) == Some(b)) {
            if m.index(&r.names[c]).is_none() && !out.contains(&c) {
                out.push(c);
                todo.push(c);
            }
        }
    }
    out
}

fn rot_angle(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> f64 {
    let tr: f64 = (0..3).map(|i| (0..3).map(|k| a[k][i] as f64 * b[k][i] as f64).sum::<f64>()).sum();
    ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees()
}

/// A bone Valve's model has and ours lacks, judged by who still names it: a full skin brings its own mesh, cloth and
/// ragdoll, so what Valve's model hung on the bone is not in the mod, and what can break is something that looks the
/// bone up by name. That is this model itself (an attachment riding it, a hitbox, a physics part or cloth node, a
/// mesh's bone list: each a reference to a bone the skeleton no longer has), or the game's client code, which holds
/// the name as a string (what it looks up by it is UNVERIFIED), unless the model has an attachment of that name for
/// the lookup to find. Either is an error that names what. The hero's anim graphs name bones too, but they pose the
/// animation skeleton, which the model does not change, and Valve's own models lack bones their graphs name: said,
/// never an error. With no bone users index, who names the bone is unknown, and unknown is not clean: an error that
/// says so.
fn lost_bone(msg: &str, name: &str, ours: Option<&Rig>, v: &Rig, vi: usize, motion: &Result<Motion, String>, users: Option<&BoneUsers>) -> String {
    let clips = |m: &Motion| format!("its {} animation {}", m.clips, if m.clips == 1 { "clip" } else { "clips" });
    let lower = name.to_ascii_lowercase();
    let anim = match motion {
        Ok(m) => match (m.index(name), m.incomplete()) {
            (None, _) => "its animation skeleton has no such bone".into(),
            (Some(_), Some(why)) => format!("how its clips move it is not known: {why}"),
            (Some(a), None) => format!("in {} it {}", clips(m), m.moved[a].describe()),
        },
        Err(e) => format!("its animation could not be read: {e}"),
    };
    let hung = &v.load[vi];
    let valve_had = if hung.is_empty() {
        "Valve's model hangs nothing on it".to_string()
    } else {
        let mut why = Vec::new();
        if hung.vertices > 0 || hung.cloth || hung.ragdoll {
            why.push("its mesh, cloth and ragdoll are the mod's own now");
        }
        if !hung.attachments.is_empty() {
            why.push("an attachment is judged on its own");
        }
        if !hung.hitboxes.is_empty() {
            why.push("the hitboxes are compared on their own, as fair play");
        }
        format!("Valve's model hangs {} on it ({})", hung.describe(), why.join("; "))
    };
    // what in this model still names it: a reference to a bone its skeleton lacks
    let inner: Vec<String> = ours.and_then(|o| o.named.get(&lower)).map(|s| s.iter().cloned().collect()).unwrap_or_default();
    let Some(users) = users else {
        let also = if inner.is_empty() { String::new() } else { format!("; this model still names it in {}", list(&inner)) };
        return format!(
            "{msg}: {valve_had}, and who outside the model names it could not be checked: there is no bone users index for this build (`magician index` builds it){also}; {anim}"
        );
    };
    let named = users.of(name);
    let attachment_here = ours.is_some_and(|o| o.attachment_names.contains(&lower));
    let code = named.iter().any(|(k, _, _)| k == "code") && !attachment_here;
    let in_play = |p: &str| motion.as_ref().map_or(true, |m| m.graphs.contains(p));
    let mut graph_keys: Vec<String> = named.iter().filter(|(k, _, p)| k == "graph" && in_play(p)).map(|(_, key, _)| key.clone()).collect();
    graph_keys.sort();
    graph_keys.dedup();
    let graphs = if graph_keys.is_empty() {
        String::new()
    } else {
        format!(
            "; the hero's anim graphs name it ({}), but they pose the animation skeleton, which the model does not change, and Valve's own models lack bones their graphs name and play",
            graph_keys.join(", ")
        )
    };
    let mut who = Vec::new();
    if !inner.is_empty() {
        who.push(format!("this model itself ({})", list(&inner)));
    }
    if code {
        who.push("the game's client code (it holds the name as a string and may look the bone up by it: UNVERIFIED)".to_string());
    }
    if who.is_empty() && !users.code_read {
        return format!(
            "{msg}: {valve_had}, and whether the game's client code names it could not be checked: the bone users index was written without the client library; {anim}"
        );
    }
    if who.is_empty() {
        return format!("{msg}: nothing outside the model looks it up as a bone, and the model names it nowhere; {valve_had}{graphs}; {anim}; {NOTHING_CHANGES}");
    }
    format!(
        "{msg}, and {} still name{} it: what is placed by it has no bone to follow and goes to the model's origin or is not found (UNVERIFIED in game); {}; {valve_had}{graphs}; {anim}",
        who.join(", and "),
        if who.len() == 1 { "s" } else { "" },
        if inner.is_empty() { "put the bone back under Valve's name" } else { "put the bone back under Valve's name, or move what names it onto a bone the model has" }
    )
}

/// `a`, `a and b`, `a, b and c`.
fn list(v: &[String]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        n => format!("{} and {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

/// M062's bone breaches judged by what hangs on the bone: `ours` and `valve` are the two models' bytes, `read` the
/// game's files (for the hero's animation). A lost bone that Valve's model hangs nothing on, with nothing it hangs
/// anything on lost below it, says so and is a warning; one that carries something says what, and stays an error. A
/// reparented bone is judged by what this model hangs on it and on the bones that follow it: one the animation poses
/// by name moves as Valve's whatever its parent, so only vertices bound to it at another place than Valve's bone can
/// land elsewhere; one it does not pose follows its parent, so what hangs on it moves differently when the new parent
/// and Valve's move apart in the clips or it sits elsewhere at bind. Within a fair-play pixel, or with nothing on it,
/// it is a warning; past that, an error that says how far and what. A mod that ships the animation skeleton itself
/// (`ships`, a path in the mod) moves the bone its own way, which Valve's files cannot judge: its reparented bones stay
/// errors that say so. Every other breach is returned as it is.
pub fn judge(breaches: Vec<String>, ours: &[u8], valve: &[u8], read: &dyn Fn(&str) -> Option<Vec<u8>>, ships: &dyn Fn(&str) -> bool, users: Option<&BoneUsers>) -> Vec<String> {
    let bone = |m: &str| m.strip_prefix("bone '").and_then(|r| r.split_once('\'')).map(|(n, rest)| (n.to_string(), rest.starts_with(" missing")));
    if !breaches.iter().any(|m| bone(m).is_some()) {
        return breaches;
    }
    let (or, vr) = (rig(ours), rig(valve));
    let motion = motion(valve, read);
    let clips = |m: &Motion| format!("its {} animation {}", m.clips, if m.clips == 1 { "clip" } else { "clips" });
    breaches
        .into_iter()
        .map(|msg| {
            let Some((name, lost)) = bone(&msg) else { return msg };
            // a lost bone is judged by Valve's model alone; a reparented one by both
            let unread = match (&or, &vr) {
                (_, Err(e)) => Some(format!("Valve's model: {e}")),
                (Err(e), _) if !lost => Some(format!("our model: {e}")),
                _ => None,
            };
            if let Some(why) = unread {
                return format!("{msg}; what hangs on it could not be read ({why})");
            }
            let Ok(v) = &vr else { return msg };
            let Some(vi) = v.index(&name) else { return msg };
            if lost {
                return lost_bone(&msg, &name, or.as_ref().ok(), v, vi, &motion, users);
            }
// reparented: judged by what this model hangs on it, since that is what can move differently
            let Ok(o) = &or else { return msg };
            let Some(oi) = o.index(&name) else { return msg };
            let by = norm(sub(o.at(oi), v.at(vi)));
            let turn = match (o.world.get(oi), v.world.get(vi)) {
                (Some(a), Some(b)) => rot_angle(&a.0, &b.0),
                _ => 0.0,
            };
            let bind = format!("at bind it sits {by:.2} units and {turn:.1} degrees from Valve's");
            let m = match &motion {
                Ok(m) => m,
                Err(e) => return format!("{msg}; {bind}, and whether it moves as Valve's could not be measured: its animation could not be read ({e})"),
            };
            let own_skeleton = format!("{}_c", m.skeleton.to_ascii_lowercase());
            if ships(&own_skeleton) {
                return format!("{msg}; {bind}, and the mod ships its own animation skeleton ({own_skeleton}), so how the bone moves is the mod's, which Valve's files cannot judge");
            }
            let bones = following(o, m, oi);
            let mut mine = Load::default();
            for &b in &bones {
                mine.add(&o.load[b]);
            }
            let lever = |skin: bool| {
                bones
                    .iter()
                    .filter(|&&b| if skin { o.load[b].vertices > 0 } else { !o.load[b].is_empty() })
                    .map(|&b| norm(sub(o.at(b), o.at(oi))) + if skin { o.load[b].skin } else { o.load[b].reach })
                    .fold(0.0, f64::max)
            };
            if m.index(&name).is_some() {
                // posed by name in model space: only the vertices bound to it here can land elsewhere, by the
                // difference of the two binds
                let how = "its animation poses it by name, as Valve's, whatever its parent";
                let sweep = by + lever(true) * turn.to_radians();
                return if mine.vertices > 0 && sweep > VIEW_UNIT {
                    format!("{msg}; {bind}, and {how}: the {} vertices this model weights to it were bound where it sits here, and land up to {sweep:.1} units from there", mine.vertices)
                } else if mine.vertices > 0 {
                    format!("{msg}; {bind}, and {how}, so the {} vertices this model weights to it land within a fair-play pixel of where they were made; {NOTHING_CHANGES}", mine.vertices)
                } else {
                    format!("{msg}; {bind}, and {how}; this model weights no vertex to it, so {NOTHING_CHANGES}")
                };
            }
            // the animation skeleton lacks it: it follows its parent, so it moves as Valve's while the two anchors
            // move as one and it sits where Valve's does
            if let Some(why) = m.incomplete() {
                return if mine.is_empty() {
                    format!("{msg}; {bind}, and how its clips move it is not known ({why}); this model hangs nothing on it or on a bone that follows it, so {NOTHING_CHANGES}")
                } else {
                    format!("{msg}; {bind}, and whether it moves as Valve's could not be measured: {why}")
                };
            }
            let (ao, av) = (anchor(o, m, oi), anchor(v, m, vi));
            let side = |a: Option<usize>| a.map_or("the model's origin".to_string(), |a| format!("'{}'", m.names[a]));
            let mv = m.between(ao, av, v.at(vi));
            let apart: f64 = mv.iter().map(|(_, s)| s).sum();
            let how = if apart <= VIEW_UNIT {
                format!("it follows {} and Valve's {}, which move as one in {}", side(ao), side(av), clips(m))
            } else {
                let shown: Vec<String> = mv.iter().take(3).map(|&(x, _)| format!("'{}' {}", m.names[x], m.moved[x].describe())).collect();
                format!("it follows {} where Valve's follows {}, and in {} they move apart ({})", side(ao), side(av), clips(m), shown.join(", "))
            };
            let sweep = (by + lever(false) * turn.to_radians()).max(if apart <= VIEW_UNIT { 0.0 } else { apart });
            if mine.is_empty() {
                format!("{msg}; {bind}, and {how}; this model hangs nothing on it or on a bone that follows it, so {NOTHING_CHANGES}")
            } else if sweep <= VIEW_UNIT {
                format!("{msg}; {bind}, and {how}, so what this model hangs on it ({}) moves as Valve's within a fair-play pixel; {NOTHING_CHANGES}", mine.describe())
            } else {
                format!("{msg}; {bind}, and {how}: what this model hangs on it ({}) moves up to {sweep:.1} units from where Valve's would", mine.describe())
            }
        })        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::mesh::synth;
    use std::collections::HashMap;

    #[test]
    fn a_clip_quaternion_reads_back_whichever_component_is_largest() {
        for q in [[0.9f32, 0.1, -0.3, 0.3], [0.1, -0.95, 0.2, 0.2], [0.2, 0.1, 0.97, -0.1], [0.0, 0.0, 0.258_819, 0.965_926], [-0.5, -0.5, -0.5, 0.5]] {
            let q = q.map(f64::from);
            let n = q.iter().map(|x| x * x).sum::<f64>().sqrt();
            let back = quaternion(&synth::nm_quaternion(q.map(|x| (x / n) as f32)));
            let dot: f64 = q.iter().zip(&back).map(|(a, b)| a * b).sum::<f64>() / n;
            assert!(2.0 * dot.abs().min(1.0).acos().to_degrees() < 0.01, "{q:?} read back as {back:?}");
        }
    }

    #[test]
    fn motion_reads_how_far_every_clip_takes_each_bone() {
        let bones: Vec<synth::NmBone> = vec![("root_motion", -1, [0.0; 3], [0.0, 0.0, 0.0, 1.0]), ("Pelvis", 0, [0.0, 0.0, 40.0], [0.0, 0.0, 0.0, 1.0]), ("ik", 0, [0.0, 10.0, 0.0], [0.0, 0.0, 0.0, 1.0])];
        let rest: Vec<([f32; 4], [f32; 3])> = bones.iter().map(|b| (b.3, b.2)).collect();
        let h = 15f32.to_radians();
        let mut turned = rest.clone();
        turned[1].0 = [h.sin(), 0.0, 0.0, h.cos()];
        turned[2].1 = [0.0, 10.0, 12.5];
        // an additive clip of no change, and one of a skeleton the model does not name, move nothing
        let still = vec![([0.0, 0.0, 0.0, 1.0], [0.0; 3]); 3];
        let files: HashMap<String, Vec<u8>> = HashMap::from([
            ("a/h.vnmskel_c".to_string(), synth::nm_skeleton("a/h.vnmskel", &bones)),
            ("g/top.vnmgraph_c".to_string(), synth::nm_graph(&["g/sub.vnmgraph", "c/run.vnmclip"])),
            ("g/sub.vnmgraph_c".to_string(), synth::nm_graph(&["c/add.vnmclip", "c/other.vnmclip", "c/gone.vnmclip"])),
            ("c/run.vnmclip_c".to_string(), synth::nm_clip("a/h.vnmskel", &[rest.clone(), turned, rest.clone()], false)),
            ("c/add.vnmclip_c".to_string(), synth::nm_clip("a/h.vnmskel", &[still.clone(), still], true)),
            ("c/other.vnmclip_c".to_string(), synth::nm_clip("b/other.vnmskel", &[rest.clone(), rest.iter().map(|(_, p)| ([1.0, 0.0, 0.0, 0.0], *p)).collect()], false)),
        ]);
        let model = synth::model(&synth::SynthModel { nm_skeleton: "a/h.vnmskel".into(), anim_graphs: vec!["g/top.vnmgraph".into()], ..Default::default() });
        let m = motion(&model, &|p: &str| files.get(p).cloned()).unwrap();
        assert_eq!((m.clips, m.unread.len()), (2, 1), "{:?}", m.unread);
        assert!(m.unread[0].starts_with("c/gone.vnmclip_c"));
        let p = m.index("pelvis").unwrap();
        assert_eq!(m.names[p], "Pelvis", "a model's bone takes the pose of its name, case aside");
        assert!((m.moved[p].degrees - 30.0).abs() < 0.01 && m.moved[p].units < 1e-6, "{:?}", m.moved[p]);
        let ik = m.index("ik").unwrap();
        assert!((m.moved[ik].units - 12.5).abs() < 0.01 && m.moved[ik].degrees < 1e-6, "{:?}", m.moved[ik]);
        assert!(m.moved[0].still() && !m.moved[p].still());
        assert_eq!(m.at[p], [0.0, 0.0, 40.0]);
        // the pelvis carries a point 10 units off it by its turn; the IK target moves nothing between root and pelvis
        let mv = m.between(Some(p), None, [0.0, 10.0, 40.0]);
        assert!(mv.len() == 1 && mv[0].0 == p && (mv[0].1 - 10.0 * 30f64.to_radians()).abs() < 0.01, "{mv:?}");
        assert!(m.between(Some(0), None, [0.0; 3]).is_empty());
        // no animation skeleton named, or one not in the game: said, never a quiet "still"
        assert!(motion(&synth::model(&synth::SynthModel::default()), &|_: &str| None).unwrap_err().contains("names no animation skeleton"));
        assert!(motion(&model, &|_: &str| None).unwrap_err().contains("is not in the game"));
    }
}

#[cfg(test)]
#[path = "motion_research.rs"]
mod motion_research;
