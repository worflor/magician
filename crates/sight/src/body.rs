//! The cast: a hero's compiled model in a pose of one of its clips, as triangles a ray can meet.
//!
//! A SourceTV take says where a hero stands and which way they look, not how their limbs are. The pose here is a clip
//! of the game's own (standing with the weapon up unless a shot says otherwise), so a hand or a held thing is near
//! where it will be, not exactly there: what is worked out from it is a forecast, and the film is what happened.
//!
//! The game's own server does know how the limbs are. Where its record of the bones is at hand ([`Skin::held`]) the body is
//! posed by that instead, moment by moment, every blend and cast as the game played it.

use crate::stage::Read;
use geom::bvh::{Bvh, Hit};
use geom::v3::{add, V3};
use resource::kv3::Value;
use std::collections::HashMap;

/// The clip a hero stands in when nothing says otherwise: every hero of the game has one by this name.
pub const STANDING: &str = "weapon_stand_idle";

type Turn = [[f64; 3]; 3];

/// A model in a pose, at the origin and facing +x.
pub struct Body {
    pub mesh: Bvh,
    /// Each triangle's surface.
    pub surface: Vec<u32>,
    pub surfaces: Vec<Surface>,
    /// Every bone's place, by name.
    pub bones: HashMap<String, V3>,
    /// The pose's clip, or why there is none.
    pub pose: Result<String, String>,
    /// Top of the body in this pose.
    pub height: f64,
    /// What is seen through: glass, sheer cloth, a glow. It hides nothing, so no line of sight meets it, and its triangles are
    /// numbered after the mesh's.
    pub glass: Vec<[V3; 3]>,
    /// Which triangles a mod drew otherwise than the game (`change::changed`), when that was asked.
    pub changed: Option<Vec<bool>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    pub mesh: String,
    pub material: String,
    /// Its back is drawn too.
    pub two_sided: bool,
}

/// Broad subject archetype for universal non-hero framing (weapons, minions, props, heroes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubjectKind {
    Humanoid,
    WeaponProp,
    CreatureMinion,
    StaticProp,
}

/// Showcase role of a `.vnmclip_c` animation clip inferred from its name/path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClipRole {
    Idle,
    Inspect,
    Reload,
    Fire,
    Melee,
    Locomotion,
    Ability,
    Other,
}

fn has_word(s: &str, words: &[&str]) -> bool {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| !tok.is_empty() && words.iter().any(|w| tok.eq_ignore_ascii_case(w)))
}

/// Classify a Deadlock `.vnmclip_c` clip name into a showcase role using token boundaries.
pub fn classify_clip_role(name: &str) -> ClipRole {
    if has_word(name, &["inspect", "flourish", "twirl"]) {
        ClipRole::Inspect
    } else if has_word(name, &["reload", "reloading"]) {
        ClipRole::Reload
    } else if has_word(name, &["melee", "punch", "slash", "swing"]) {
        ClipRole::Melee
    } else if has_word(name, &["fire", "firing", "shoot", "attack"]) {
        ClipRole::Fire
    } else if has_word(name, &["ability", "cast", "ult", "ultimate", "channel"]) {
        ClipRole::Ability
    } else if has_word(name, &["run", "walk", "sprint", "dash", "jump", "zipline"]) {
        ClipRole::Locomotion
    } else if has_word(name, &["idle", "stand", "standing", "ref"]) {
        ClipRole::Idle
    } else {
        ClipRole::Other
    }
}

impl Surface {
    /// Whether a word (a part of its mesh's or material's name) names this surface.
    pub fn named(&self, word: &str) -> bool {
        let w = word.to_ascii_lowercase();
        self.mesh.to_ascii_lowercase().contains(&w) || self.material.to_ascii_lowercase().contains(&w)
    }

    /// Parse this surface's compiled `.vmat_c` into a [`resource::material::PbrProfile`].
    pub fn pbr_profile(&self, read: Read) -> resource::material::PbrProfile {
        read(&lint::deep::compiled(&self.material))
            .and_then(|b| resource::material::from_compiled(&b).ok())
            .map(|m| m.pbr_profile())
            .unwrap_or_default()
    }
}

impl Body {
    /// How many triangles it has, the ones seen through included.
    pub fn count(&self) -> usize {
        self.mesh.tris.len() + self.glass.len()
    }

    /// Classify whether this body is a humanoid hero, weapon/viewmodel, minion/creature, or static prop.
    pub fn classify_subject(&self, model_path: &str) -> SubjectKind {
        let low = model_path.replace('\\', "/").to_ascii_lowercase();
        let file = low.rsplit('/').next().unwrap_or(&low);
        if has_word(&low, &["weapon", "weapons", "gun", "viewmodel"]) || file.starts_with("v_") {
            return SubjectKind::WeaponProp;
        }
        if has_word(&low, &["npc", "trooper", "guardian", "walker", "midboss", "patron"]) {
            return SubjectKind::CreatureMinion;
        }
        if has_word(&low, &["props", "prop", "pickup", "urn", "crate"]) {
            return SubjectKind::StaticProp;
        }
        let has_head = self.bones.keys().any(|k| {
            let b = k.to_ascii_lowercase();
            b == "head" || b.ends_with("_head") || b.contains("neck")
        });
        if has_head && self.height >= 40.0 {
            SubjectKind::Humanoid
        } else if self.bones.len() <= 2 {
            SubjectKind::StaticProp
        } else {
            SubjectKind::WeaponProp
        }
    }

    pub fn tri(&self, i: usize) -> Option<&[V3; 3]> {
        self.mesh.tris.get(i).or_else(|| self.glass.get(i.checked_sub(self.mesh.tris.len())?))
    }

    /// A body of given triangles (tests, and stand-ins).
    pub fn of(tris: Vec<[V3; 3]>, surface: Vec<u32>, surfaces: Vec<Surface>) -> Body {
        let height = tris.iter().flatten().map(|p| p[2]).fold(0.0, f64::max);
        Body { mesh: Bvh::new(tris), surface, surfaces, bones: HashMap::new(), pose: Err("made up".into()), height, glass: Vec::new(), changed: None }
    }

    /// Where its eyes are, or where they would be: the first surface met coming at its head from the front, a third of
    /// the way up from the head bone to the crown. A mask or a helmet has a face there all the same.
    pub fn face(&self) -> Option<V3> {
        let head = ["head", "head_0", "Head"].iter().find_map(|n| self.bones.get(*n)).copied()?;
        // the crown is the skin over the bone, not the tip of a hat
        let mut over = Vec::new();
        self.mesh.ray_all(head, [0.0, 0.0, 1.0], 0.0, 24.0, &mut over);
        let up = over.iter().map(|h| h.t).fold(0.0, f64::max).clamp(4.0, 11.0);
        let eyes = add(head, [0.0, 0.0, up * 0.35]);
        let front = add(eyes, [40.0, 0.0, 0.0]);
        self.mesh.ray(front, [-1.0, 0.0, 0.0], 0.0, 46.0, &|_| true).map(|h| [front[0] - h.t, front[1], front[2]])
    }

    /// The middle of a triangle.
    pub fn middle(&self, tri: usize) -> V3 {
        self.tri(tri).map_or([0.0; 3], |t| [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0))
    }

    /// A stand-in the size of a hero, for a model that can't be read: a box round a person.
    pub fn stand_in(why: String) -> Body {
        let mut b = Body::of(block([-10.0, -14.0, 0.0], [10.0, 14.0, 76.0]), vec![0; 12], vec![Surface { mesh: "stand-in".into(), material: "stand-in".into(), two_sided: false }]);
        b.pose = Err(why);
        b
    }
}

/// The twelve triangles of a box, facing out.
pub fn block(lo: V3, hi: V3) -> Vec<[V3; 3]> {
    let p = |i: usize| [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }];
    [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
        .iter()
        .flat_map(|q| [[p(q[0]), p(q[1]), p(q[2])], [p(q[0]), p(q[2]), p(q[3])]])
        .collect()
}

fn turn(q: [f64; 4]) -> Turn {
    let l = q.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    let [x, y, z, w] = q.map(|v| v / l);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}
fn by(m: &Turn, v: V3) -> V3 {
    [0, 1, 2].map(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}
fn after(a: &Turn, b: &Turn) -> Turn {
    [0, 1, 2].map(|r| [0, 1, 2].map(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
}

/// Each bone's place in the model from its place against its parent, whose size it takes on.
fn chain(parents: &[i32], local: &[Placed]) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::with_capacity(local.len());
    for (i, (p, r, s)) in local.iter().enumerate() {
        match parents.get(i).and_then(|&k| usize::try_from(k).ok()).and_then(|k| out.get(k)) {
            Some((pp, pr, ps)) => out.push((add(*pp, by(pr, geom::v3::scale(*p, *ps))), after(pr, r), ps * s)),
            None => out.push((*p, *r, *s)),
        }
    }
    out
}

/// What a hero's standing clip is called where it isn't [`STANDING`], best first: gun up, then gun down.
const OR_STANDING: [&str; 6] = ["weapon_idle", "primary_stand_idle", "out_of_combat_stand_idle", "item_stand_idle", "out_of_combat_idle", "stand_idle"];

/// The clip of a model whose file is named `name`, or `<hero>_<name>`: one made for a skeleton the model uses. `clips` is every clip of
/// the paks; a name with a slash is a path.
fn find_clip(name: &str, skeletons: &[String], clips: &[String], read: Read) -> Result<(String, Vec<u8>), String> {
    let want = name.trim_end_matches("_c").trim_end_matches(".vnmclip").to_ascii_lowercase();
    let tail = format!("/{want}.vnmclip_c");
    let whole = format!("{want}.vnmclip_c");
    let mut named: Vec<&String> = clips.iter().filter(|c| **c == whole || c.ends_with(&tail)).collect();
    if !want.contains('/') {
        // Mina's are `vampirebat/clips/vampirebat_weapon_stand_idle`
        named.extend(clips.iter().filter(|c| {
            let mut parts = c.rsplit('/');
            let (file, hero) = (parts.next().unwrap_or(""), parts.nth(1).unwrap_or(""));
            file.strip_prefix(hero).is_some_and(|f| !hero.is_empty() && f.strip_prefix('_') == Some(whole.as_str()))
        }));
    }
    if named.is_empty() {
        return Err(format!("no clip is named {name}"));
    }
    for c in named {
        let Some(b) = read(c) else { continue };
        let skeleton = resource::kv3_block(&b, b"DATA").and_then(Result::ok).and_then(|d| d.get("m_skeleton").and_then(Value::as_str).map(str::to_ascii_lowercase));
        if skeleton.is_some_and(|s| skeletons.contains(&s)) {
            return Ok((c.clone(), b));
        }
    }
    Err(format!("no clip named {name} is made for this model's skeleton"))
}

/// A model that can be posed: its skeleton, and its drawn surfaces as they were made round it.
pub struct Skin {
    names: Vec<String>,
    parents: Vec<i32>,
    /// Each bone against its parent, as the model has it.
    made: Vec<Placed>,
    /// The skeletons its clips are made for.
    skeletons: Vec<String>,
    parts: Vec<Part>,
}

/// One surface, with what each point of it hangs on.
struct Part {
    surface: Surface,
    clear: bool,
    points: Vec<V3>,
    /// For each point, the bones that hold it and how much. Empty for one that hangs on none.
    held: Vec<Vec<(usize, f64)>>,
    tris: Vec<[u32; 3]>,
}

/// Where a bone is, in the body or against its parent, how it is turned and how large it is.
type Placed = (V3, Turn, f64);

/// A model posed by a clip (`clip`, `seconds` in). A clip that can't be used leaves the model as it was made, arms out,
/// and says so.
pub fn load(model: &str, clip: &str, seconds: f64, clips: &[String], read: Read) -> Result<Body, String> {
    let s = Skin::read(model, read)?;
    Ok(s.in_clip(clip, seconds, clips, read))
}

impl Skin {
    pub fn read(model: &str, read: Read) -> Result<Skin, String> {
        let path = if model.ends_with("_c") { model.to_string() } else { format!("{model}_c") };
        let bytes = read(&path).ok_or_else(|| format!("{path} is missing"))?;
        let m = mesh::model::parse(&bytes).map_err(|e| format!("{path}: {e}"))?;
        let data = resource::kv3_block(&bytes, b"DATA").and_then(Result::ok);
        let skeletons: Vec<String> = data
            .as_ref()
            .and_then(|d| d.get("m_vecNmSkeletonRefs"))
            .map(|v| v.strings().iter().map(|s| s.to_ascii_lowercase()).collect())
            .unwrap_or_default();
        let sk = &m.skeleton;
        let made: Vec<Placed> = (0..sk.names.len())
            .map(|i| (sk.pos.get(i).copied().unwrap_or_default().map(f64::from), turn(sk.rot.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]).map(f64::from)), 1.0))
            .collect();
        let (list, bad) = m.surfaces(0);
        if list.is_empty() {
            return Err(bad.first().cloned().unwrap_or_else(|| format!("{path} draws nothing")));
        }
        let parts = list
            .iter()
            .map(|s| {
                let how = crate::stage::surfacing(&s.material, read(&lint::deep::compiled(&s.material)).as_deref());
                let holds = |k: usize| match (s.has_skin, s.joints.get(k), s.weights.get(k)) {
                    (true, Some(j), Some(w)) => j.iter().zip(w).filter(|(j, w)| **w > 0.0 && (**j as usize) < made.len()).map(|(j, w)| (*j as usize, f64::from(*w))).collect(),
                    _ => Vec::new(),
                };
                Part {
                    surface: Surface { mesh: s.mesh.clone(), material: s.material.clone(), two_sided: how.two_sided },
                    clear: how.pass == crate::stage::Pass::Clear,
                    points: s.positions.iter().map(|p| p.map(f64::from)).collect(),
                    held: (0..s.positions.len()).map(holds).collect(),
                    tris: s.tris.clone(),
                }
            })
            .collect();
        Ok(Skin { names: sk.names.clone(), parents: sk.parents.clone(), made, skeletons, parts })
    }

    /// The body `seconds` into a clip.
    pub fn in_clip(&self, clip: &str, seconds: f64, clips: &[String], read: Read) -> Body {
        let mut local = self.made.clone();
        let mut take = |clip: &str| {
            find_clip(clip, &self.skeletons, clips, read).and_then(|(path, b)| {
                let p = lint::carry::clip_pose(&b, seconds).ok_or_else(|| format!("{path} can't be read"))?;
                if p.additive {
                    return Err(format!("{path} is laid over another pose, so it is not one by itself"));
                }
                let names = read(&lint::deep::compiled(&p.skeleton))
                    .and_then(|b| resource::kv3_block(&b, b"DATA"))
                    .and_then(Result::ok)
                    .and_then(|s| s.get("m_boneIDs").map(|v| v.as_array().iter().map(|n| n.as_str().unwrap_or("").to_string()).collect::<Vec<_>>()))
                    .ok_or_else(|| format!("{} can't be read", p.skeleton))?;
                for (n, (pos, rot, _)) in names.iter().zip(&p.bones) {
                    if let Some(i) = self.names.iter().position(|x| x.eq_ignore_ascii_case(n)) {
                        local[i] = (*pos, turn(*rot), 1.0);
                    }
                }
                Ok(path)
            })
        };
        let mut pose = take(clip);
        if pose.is_err() && clip == STANDING {
            pose = OR_STANDING.iter().find_map(|c| take(c).ok()).ok_or_else(|| "none of the game's standing clips is made for this model's skeleton".to_string());
        }
        self.posed(&local, pose)
    }

    /// The body as the game's server held it: each bone's place against its parent, its size and its turn (x y z, size,
    /// x y z w), eight numbers a bone in the model's order.
    pub fn held(&self, bones: &[f64]) -> Result<Body, String> {
        if bones.len() != 8 * self.names.len() {
            return Err(format!("the record has {} bones and the model {}: it is of another model (run the server with the same mods)", bones.len() / 8, self.names.len()));
        }
        let local: Vec<Placed> = bones.as_chunks::<8>().0.iter().map(|b| ([b[0], b[1], b[2]], turn([b[4], b[5], b[6], b[7]]), b[3])).collect();
        Ok(self.posed(&local, Ok("the server's own bones".into())))
    }

    /// The body with its bones held so, each against its parent.
    fn posed(&self, local: &[Placed], pose: Result<String, String>) -> Body {
        let posed = chain(&self.parents, local);
        // where each bone takes the skin it holds: out of the pose the model was made in, into this one
        let moves: Vec<(Turn, V3)> = chain(&self.parents, &self.made)
            .iter()
            .zip(&posed)
            .map(|((p0, r0, _), (p1, r1, size))| {
                let back = [0, 1, 2].map(|r| [0, 1, 2].map(|c| r0[c][r]));
                let m = after(r1, &back).map(|r| r.map(|v| v * size));
                (m, geom::v3::sub(*p1, by(&m, *p0)))
            })
            .collect();
        let (mut tris, mut surface) = (Vec::new(), Vec::new());
        let (mut glass, mut glass_surface) = (Vec::new(), Vec::new());
        for (id, s) in self.parts.iter().enumerate() {
            let at: Vec<V3> = s
                .points
                .iter()
                .zip(&s.held)
                .map(|(p, held)| {
                    let (mut out, mut sum) = ([0.0; 3], 0.0);
                    for (j, w) in held {
                        let (m, t) = &moves[*j];
                        out = add(out, geom::v3::scale(add(by(m, *p), *t), *w));
                        sum += w;
                    }
                    if sum > 0.0 {
                        geom::v3::scale(out, 1.0 / sum)
                    } else {
                        *p
                    }
                })
                .collect();
            for t in &s.tris {
                let t = t.map(|k| at.get(k as usize).copied().unwrap_or([f64::NAN; 3]));
                if t.iter().flatten().all(|x| x.is_finite()) {
                    let (to, of) = if s.clear { (&mut glass, &mut glass_surface) } else { (&mut tris, &mut surface) };
                    to.push(t);
                    of.push(id as u32);
                }
            }
        }
        surface.append(&mut glass_surface);
        let height = if tris.is_empty() { &glass } else { &tris }.iter().flatten().map(|p| p[2]).fold(0.0, f64::max);
        let bones = self.names.iter().cloned().zip(posed.iter().map(|p| p.0)).collect();
        Body { mesh: Bvh::new(tris), surface, surfaces: self.parts.iter().map(|p| p.surface.clone()).collect(), bones, pose, height, glass, changed: None }
    }
}

/// Where a body stands and which way it faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub feet: V3,
    pub yaw: f64,
}

impl Mark {
    pub fn to_world(&self, p: V3) -> V3 {
        let (s, c) = self.yaw.to_radians().sin_cos();
        [self.feet[0] + c * p[0] - s * p[1], self.feet[1] + s * p[0] + c * p[1], self.feet[2] + p[2]]
    }
    fn way_in(&self, d: V3) -> V3 {
        let (s, c) = self.yaw.to_radians().sin_cos();
        [c * d[0] + s * d[1], -s * d[0] + c * d[1], d[2]]
    }
    pub fn to_body(&self, p: V3) -> V3 {
        self.way_in(geom::v3::sub(p, self.feet))
    }
    /// A world ray against a body standing here.
    pub fn ray(&self, b: &Bvh, o: V3, d: V3, far: f64, keep: &dyn Fn(u32) -> bool) -> Option<Hit> {
        b.ray(self.to_body(o), self.way_in(d), 1e-3, far, keep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::tests::{boxd, vmat};
    use mesh::synth::{nm_clip, nm_skeleton, SynthMesh, SynthModel};

    /// A trunk and an arm: the arm's bone is at the shoulder, its box hangs down from there.
    fn files() -> HashMap<String, Vec<u8>> {
        let mut arm = boxd([-2.0, 12.0, 30.0], [2.0, 16.0, 60.0], "materials/sleeve.vmat");
        arm.joints.iter_mut().for_each(|j| *j = [1, 0, 0, 0]);
        let bones = vec![("root".to_string(), [0.0; 3]), ("arm".to_string(), [0.0, 14.0, 60.0])];
        let m = SynthModel {
            name: "models/man.vmdl".into(),
            meshes: vec![SynthMesh {
                name: "man".into(),
                lod_mask: 1,
                draws: vec![boxd([-8.0, -10.0, 0.0], [8.0, 10.0, 72.0], "materials/coat.vmat"), arm, boxd([-60.0; 3], [60.0; 3], "materials/aura.vmat")],
                bones,
                no_uv: false,
            }],
            skeleton: vec![("root".into(), -1, [0.0; 3]), ("arm".into(), 0, [0.0, 14.0, 60.0])],
            nm_skeleton: "a/man.vnmskel".into(),
            ..Default::default()
        };
        let still = ([0.0, 0.0, 0.0, 1.0], [0.0; 3]);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        // a quarter turn about -y: what hung down points forward
        let raised = ([0.0, -h, 0.0, h], [0.0, 14.0, 60.0]);
        [
            ("models/man.vmdl_c".to_string(), mesh::synth::model(&m)),
            ("a/man.vnmskel_c".to_string(), nm_skeleton("a/man.vnmskel", &[("root", -1, [0.0; 3], still.0), ("arm", 0, [0.0, 14.0, 60.0], still.0)])),
            ("b/weapon_stand_idle.vnmclip_c".to_string(), nm_clip("a/other.vnmskel", &[vec![still, still]], false)),
            ("c/weapon_stand_idle.vnmclip_c".to_string(), nm_clip("a/man.vnmskel", &[vec![still, raised]], false)),
            ("c/twitch.vnmclip_c".to_string(), nm_clip("a/man.vnmskel", &[vec![still, still]], true)),
            ("materials/coat.vmat_c".to_string(), vmat("pbr.vfx", "F_NONE")),
            ("materials/sleeve.vmat_c".to_string(), vmat("pbr.vfx", "F_NONE")),
            ("materials/aura.vmat_c".to_string(), vmat("pbr.vfx", "F_TRANSLUCENT")),
        ]
        .into()
    }
    fn posed(clip: &str) -> Body {
        let f = files();
        let mut clips: Vec<String> = f.keys().filter(|k| k.ends_with(".vnmclip_c")).cloned().collect();
        clips.sort();
        load("models/man.vmdl", clip, 0.0, &clips, &|p| f.get(p).cloned()).unwrap()
    }
    fn arm(b: &Body) -> geom::v3::Aabb {
        let mut out = geom::v3::Aabb::empty();
        for (t, s) in b.mesh.tris.iter().zip(&b.surface) {
            if b.surfaces[*s as usize].named("sleeve") {
                t.iter().for_each(|p| out.grow(*p));
            }
        }
        out
    }

    #[test]
    fn a_hero_stands_in_the_clip_made_for_its_own_skeleton() {
        let b = posed(STANDING);
        assert_eq!(b.pose.as_deref(), Ok("c/weapon_stand_idle.vnmclip_c"), "the other hero's clip of the same name is passed over");
        // the arm points forward from the shoulder instead of hanging
        let a = arm(&b);
        assert!((a.max[0] - 30.0).abs() < 0.1 && (a.min[0]).abs() < 0.1 && (a.max[2] - 62.0).abs() < 0.1 && (a.min[2] - 58.0).abs() < 0.1, "{a:?}");
        assert!((b.height - 72.0).abs() < 1e-3);
        assert!(geom::v3::dist(b.bones["arm"], [0.0, 14.0, 60.0]) < 1e-3);
        // what is seen through is no part of it
        assert_eq!((b.mesh.tris.len(), b.glass.len(), b.surface.len()), (24, 12, 36));
        assert!((b.height - 72.0).abs() < 1e-3 && b.surfaces[b.surface[24] as usize].named("aura") && b.tri(36).is_none());
    }

    #[test]
    fn a_body_held_as_the_server_has_it_is_the_clips_own() {
        let f = files();
        let clips: Vec<String> = f.keys().filter(|k| k.ends_with(".vnmclip_c")).cloned().collect();
        let read = |p: &str| f.get(p).cloned();
        let skin = Skin::read("models/man.vmdl", &read).unwrap();
        let clip = skin.in_clip(STANDING, 0.0, &clips, &read);
        // what the clip has in it, said as the server says it: the arm raised a quarter turn
        let raised = [0.0, -std::f64::consts::FRAC_1_SQRT_2, 0.0, std::f64::consts::FRAC_1_SQRT_2];
        let lay = |arm: [f64; 4], size: f64| skin.names.iter().zip(&skin.made).flat_map(|(n, m)| {
            let q = if n == "arm" { arm } else { [0.0, 0.0, 0.0, 1.0] };
            [m.0[0], m.0[1], m.0[2], size, q[0], q[1], q[2], q[3]]
        }).collect::<Vec<f64>>();
        let same = |a: &Body, b: &Body| a.mesh.tris.len() == b.mesh.tris.len() && a.mesh.tris.iter().flatten().zip(b.mesh.tris.iter().flatten()).all(|(p, q)| geom::v3::dist(*p, *q) < 1e-3);
        let b = skin.held(&lay(raised, 1.0)).unwrap();
        assert!(same(&b, &clip) && b.pose.is_ok());
        assert!(!same(&skin.held(&lay([0.0, 0.0, 0.0, 1.0], 1.0)).unwrap(), &clip), "another pose is another body");
        assert!(skin.held(&lay(raised, 1.0)[8..]).err().unwrap().contains("another model"));
        assert!(skin.held(&lay(raised, 0.0)).unwrap().mesh.tris.iter().all(|t| geom::v3::tri_area(t[0], t[1], t[2]) < 1e-9), "a bone of no size hides what hangs on it");
    }

    #[test]
    fn a_hero_whose_standing_clip_has_another_name_stands_in_it() {
        for named in ["man/clips/man_weapon_stand_idle", "man/clips/weapon_idle", "man/clips/out_of_combat_stand_idle"] {
            let mut f = files();
            let c = f.remove("c/weapon_stand_idle.vnmclip_c").unwrap();
            f.insert(format!("{named}.vnmclip_c"), c);
            let mut clips: Vec<String> = f.keys().filter(|k| k.ends_with(".vnmclip_c")).cloned().collect();
            clips.sort();
            let get = |clip: &str| load("models/man.vmdl", clip, 0.0, &clips, &|p| f.get(p).cloned()).unwrap().pose;
            assert_eq!(get(STANDING), Ok(format!("{named}.vnmclip_c")));
            // a clip somebody asked for by name is that one or none
            assert!(get("crouch_idle").is_err());
        }
    }

    #[test]
    fn a_clip_that_can_t_be_used_leaves_the_model_as_made_and_says_so() {
        for (clip, why) in [("nothing", "no clip is named"), ("twitch", "laid over"), ("b/weapon_stand_idle", "skeleton")] {
            let b = posed(clip);
            assert!(b.pose.as_ref().is_err_and(|e| e.contains(why)), "{:?}", b.pose);
            assert!((arm(&b).min[2] - 30.0).abs() < 1e-3);
        }
    }

    #[test]
    fn a_body_is_met_where_it_stands_and_as_it_faces() {
        let b = posed(STANDING);
        // facing +y at (100, 0): its raised arm, on its left, is now at x 86 and reaches to y 30
        let m = Mark { feet: [100.0, 0.0, 5.0], yaw: 90.0 };
        let h = m.ray(&b.mesh, [86.0, 200.0, 65.0], [0.0, -1.0, 0.0], 1e3, &|_| true).unwrap();
        assert!((200.0 - h.t - 30.0).abs() < 0.1, "{}", h.t);
        let p = [3.0, -7.0, 11.0];
        assert!(geom::v3::dist(m.to_body(m.to_world(p)), p) < 1e-9);
    }

    #[test]
    fn a_face_is_found_on_the_front_of_the_head_under_the_hat() {
        let mut t = block([-10.0, -14.0, 0.0], [10.0, 14.0, 60.0]);
        t.extend(block([-4.0, -4.0, 62.0], [5.0, 4.0, 72.0]));
        t.extend(block([-9.0, -9.0, 72.0], [9.0, 9.0, 90.0]));
        let n = t.len();
        let mut b = Body::of(t, vec![0; n], vec![Surface { mesh: "m".into(), material: "m".into(), two_sided: false }]);
        assert_eq!(b.face(), None, "no head, no face");
        b.bones.insert("head".into(), [0.0, 0.0, 64.0]);
        let f = b.face().unwrap();
        assert!((f[0] - 5.0).abs() < 1e-6 && (64.0..70.0).contains(&f[2]), "{f:?}");
    }
}
