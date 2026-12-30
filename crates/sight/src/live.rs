//! Causal live camera director bridging `magician-cuet` to real `sight::Stage` map geometry.
//!
//! `plan::still()` plans offline with the whole take in hand; `LiveDirector` is the causal live
//! counterpart that only sees what has happened so far, queries real `Stage` BVH triangles via
//! `cuet::CueT::step_with_clearance`, and produces a Source 2 `lens::Camera` (`cuet` itself is zero-allocation; this bridge also avoids
//! `see::walled`'s `String` formatting allocations, though `geom::Bvh` currently allocates a small
//! traversal stack per query).

pub use cuet;

use crate::body::Mark;
use crate::lens::{Camera, HALF_HEIGHT};
use crate::stage::Stage;
use geom::v3::{norm, tri_normal, V3};

const PROBE_MARGIN: f64 = 64.0;

/// Seven non-coplanar rays used for zero-allocation inside-solid backface parity checks.
const INSIDE_DIRS: [V3; 7] = [
    [0.993_808, 0.099_381, 0.049_690],
    [-0.991_454, 0.128_889, 0.019_829],
    [0.069_797, 0.997_106, 0.029_913],
    [0.108_916, -0.990_148, 0.089_113],
    [0.609_208, 0.609_208, 0.507_673],
    [-0.609_208, -0.507_673, 0.609_208],
    [0.049_928, 0.019_971, 0.998_553],
];

/// String-free inside-solid parity check against `stage.walls` (avoids `see::walled`'s `String` alloc).
#[inline]
fn point_inside_walls(stage: &Stage, p: V3) -> bool {
    let mut hits = 0u8;
    let mut backs = 0u8;
    for &d in &INSIDE_DIRS {
        if let Some(h) = stage.walls.ray(p, d, 1e-4, 1e5, &|_| true) {
            hits += 1;
            if h.facing < 0.0 {
                backs += 1;
            }
        }
    }
    hits >= 4 && backs * 2 > hits
}

/// Pluggable clearance query against real `Stage` BVH triangles for `CueT::step_with_clearance`.
///
/// - When `a == b`: returns signed wall clearance at camera point `a` (`>= cuet::ROOM` is valid,
///   `< 0.0` means outside map bounds or inside solid geometry).
/// - When `a != b`: returns signed sightline clearance along segment `[a, b]` against both
///   `stage.walls` and `stage.seen` (`< 0.0` occluded, `> 0.0` clear).
#[inline]
pub fn stage_clearance(stage: &Stage, a: cuet::Vec3, b: cuet::Vec3) -> f32 {
    if !a.is_finite() || !b.is_finite() {
        return f32::NEG_INFINITY;
    }
    let pa: V3 = [a.x as f64, a.y as f64, a.z as f64];
    let pb: V3 = [b.x as f64, b.y as f64, b.z as f64];
    let d = a.sub(b);
    if d.norm_sq() <= 1e-8 {
        if !stage.bounds.is_empty()
            && !stage
                .bounds
                .iter()
                .any(|bb| (0..3).all(|k| pa[k] >= bb.min[k] && pa[k] <= bb.max[k]))
        {
            return f32::NEG_INFINITY;
        }
        if point_inside_walls(stage, pa) {
            return -1.0;
        }
        // Enforce the `cuet::ROOM * 0.4` (4.8 u) floor clearance on all surfaces first, then
        // query non-floor geometry up to `PROBE_MARGIN` so a nearby floor never masks a vertical wall.
        let floor_min = (cuet::ROOM as f64) * 0.4;
        if let Some((_, _, dist)) = stage.walls.nearest(pa, floor_min, &|_| true) {
            return dist as f32;
        }
        if let Some((_, _, dist)) = stage.walls.nearest(pa, PROBE_MARGIN, &|tri| {
            let t = &stage.walls.tris[tri as usize];
            norm(tri_normal(t[0], t[1], t[2]))[2] <= 0.7
        }) {
            return dist as f32;
        }
        PROBE_MARGIN as f32
    } else {
        let dx = pb[0] - pa[0];
        let dy = pb[1] - pa[1];
        let dz = pb[2] - pa[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        if len <= 1e-6 {
            return PROBE_MARGIN as f32;
        }
        let inv = 1.0 / len;
        let dir = [dx * inv, dy * inv, dz * inv];
        let tmax = (len - 1.0_f64.min(len * 0.1)).max(1e-4);
        let tmin = 1e-4_f64.min(tmax * 0.5);
        if let Some(h) = stage.walls.ray(pa, dir, tmin, tmax, &|_| true) {
            return -((len - h.t).max(1.0)) as f32;
        }
        if let Some(h) = stage.seen.ray(pa, dir, tmin, tmax, &|_| true) {
            return -((len - h.t).max(1.0)) as f32;
        }
        PROBE_MARGIN as f32
    }
}

/// Convert `cuet::CameraPoseSource2` directly into a `sight::lens::Camera` (including vertical FOV -> `zoom`).
#[inline]
pub fn pose_to_camera(pose: cuet::CameraPoseSource2) -> Camera {
    let pos: V3 = if pose.pos.is_finite() {
        [pose.pos.x as f64, pose.pos.y as f64, pose.pos.z as f64]
    } else {
        [0.0, 0.0, 0.0]
    };
    let pitch = if pose.pitch_deg.is_finite() {
        (pose.pitch_deg as f64).clamp(-89.0, 89.0)
    } else {
        0.0
    };
    let yaw = if pose.yaw_deg.is_finite() {
        pose.yaw_deg as f64
    } else {
        0.0
    };
    let fov_deg = if pose.fov_deg.is_finite() {
        (pose.fov_deg as f64).clamp(35.0, 120.0)
    } else {
        73.74
    };
    let half_h = (0.5 * fov_deg.to_radians()).tan().max(1e-3);
    let zoom = (HALF_HEIGHT / half_h).clamp(0.35, 3.0);
    Camera {
        pos,
        pitch,
        yaw,
        zoom,
    }
}

impl From<cuet::CameraPoseSource2> for Camera {
    #[inline]
    fn from(pose: cuet::CameraPoseSource2) -> Self {
        pose_to_camera(pose)
    }
}

/// Causal live camera director backed by `cuet::CueT` and real `sight::Stage` triangle geometry.
pub struct LiveDirector {
    pub cuet: cuet::CueT,
}

impl Default for LiveDirector {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveDirector {
    pub const fn new() -> Self {
        Self {
            cuet: cuet::CueT::new(),
        }
    }

    /// Reset dynamic state on map change, replay seek, or round restart.
    pub fn reset(&mut self) {
        self.cuet.reset();
    }

    /// Hard-cut cleanly to `(pos, look_at)` in Source 2 coordinates (`V3`) with zero residual velocity.
    pub fn snap_to_pose(&mut self, pos: V3, look_at: V3) {
        self.cuet.snap_to_pose(
            cuet::Vec3::new(pos[0] as f32, pos[1] as f32, pos[2] as f32),
            cuet::Vec3::new(look_at[0] as f32, look_at[1] as f32, look_at[2] as f32),
        );
    }

    /// Current Source 2 `sight::lens::Camera`.
    #[inline]
    pub fn camera(&self) -> Camera {
        pose_to_camera(self.cuet.to_source2_pose())
    }

    /// [`step`](Self::step), among these bodies as well as on the map: the camera keeps its room from them, and a body
    /// that lingers directly on a sightline is avoided while brief crossings pass (`POST`, `PASSES`).
    pub fn step_among(&mut self, stage: &Stage, bodies: &[cuet::Obstacle], input: &cuet::StepInput) -> (Camera, cuet::StepOutput) {
        let out = self.cuet.step_with_clearance(input, |a, b| {
            let walls = stage_clearance(stage, a, b);
            if a.sub(b).norm_sq() <= 1e-8 {
                bodies.iter().fold(walls, |least, body| least.min(cuet::point_sdf(a, body)))
            } else {
                bodies.iter().fold(walls, |least, body| least.min(cuet::obstacle_clearance(a, b, body)))
            }
        });
        (pose_to_camera(out.to_source2_pose()), out)
    }

    /// Advance one tick against real `Stage` map triangles (`stage.walls` + `stage.seen`).
    pub fn step(&mut self, stage: &Stage, input: &cuet::StepInput) -> (Camera, cuet::StepOutput) {
        let out = self
            .cuet
            .step_with_clearance(input, |a, b| stage_clearance(stage, a, b));
        let cam = pose_to_camera(out.to_source2_pose());
        (cam, out)
    }

    /// Graceful fallback when no `Stage` map geometry is loaded (uses `input.obstacles` / corridor only).
    pub fn step_free(&mut self, input: &cuet::StepInput) -> (Camera, cuet::StepOutput) {
        let out = self.cuet.step(input);
        let cam = pose_to_camera(out.to_source2_pose());
        (cam, out)
    }
}

/// Ticks a second the director is stepped at.
const RATE: f64 = 64.0;
/// The room another body takes: a hero, or about one.
const BODY_TALL: f32 = 80.0;
const BODY_ROUND: f32 = 18.0;
/// What somebody the subject can't see counts for in their fight.
const UNSEEN: f32 = 0.35;
/// Faster than any run, dash or zipline: somebody who moved quicker than this was put somewhere else.
const LEAP: f64 = 3000.0;

/// The editorial mode by the name a shot or a command line gives it.
pub fn mode(name: &str) -> Option<cuet::DirectorialMode> {
    use cuet::DirectorialMode as M;
    Some(match name {
        "universal" => M::Universal,
        "skill" => M::IndividualSkill,
        "tactical" => M::TacticalMacro,
        "drama" => M::CinematicDrama,
        "continuity" => M::ContinuityClarity,
        _ => return None,
    })
}

/// How fast somebody was going at moment `k`, from it and the one before.
fn velocity(t: &[f64], cast: &[Vec<Option<Mark>>], k: usize, who: usize) -> V3 {
    let at = |k: usize| cast[k].get(who).copied().flatten();
    let (Some(a), Some(b)) = (k.checked_sub(1).and_then(at), at(k)) else { return [0.0; 3] };
    let dt = (t[k] - t[k - 1]).max(1.0 / RATE);
    let v = geom::v3::sub(b.feet, a.feet).map(|d| d / dt);
    if geom::v3::dot(v, v) > LEAP * LEAP {
        [0.0; 3]
    } else {
        v
    }
}

fn point(p: V3) -> cuet::Vec3 {
    cuet::Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
}

/// Who a live camera is of, and how they are to be shown.
#[derive(Debug, Clone, Copy)]
pub struct Wanted {
    pub mode: cuet::DirectorialMode,
    /// How high the subject's eyes are.
    pub eye: f64,
    /// What of them is shown: from how high above their feet to how high, and how far out from the middle of them.
    pub low: f64,
    pub high: f64,
    pub reach: f64,
    /// The side they are watched from, degrees left of the way they face.
    pub from: f64,
    /// How far off the camera stands, when somebody has said how large they want them.
    pub far: Option<f64>,
}

impl Wanted {
    /// From behind, as a player sees them.
    pub fn behind(mode: cuet::DirectorialMode, eye: f64, tall: f64, reach: f64) -> Wanted {
        Wanted { mode, eye, low: 0.0, high: tall, reach, from: 180.0, far: None }
    }
}

/// The camera a live director has at each moment, from what had happened by then: `t` the moments' seconds and `cast`
/// where everyone stood at each (the subject first), of whom `friends` are on the subject's side. Between two moments
/// everyone goes on at the pace of the last two, never reading ahead, and the director is stepped [`RATE`] times a
/// second against the map. Everybody is in the way of the lens; only those who aren't friends are who the subject fights.
pub fn follow(stage: &Stage, t: &[f64], cast: &[Vec<Option<Mark>>], friends: &[bool], want: &Wanted) -> Followed {
    follow_with(&mut LiveDirector::new(), stage, t, cast, friends, want)
}

/// The cameras of a followed shot, and the moments at which it was cut to another place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Followed {
    pub cameras: Vec<Camera>,
    pub cuts: Vec<usize>,
}

/// [`follow`], with a director of the caller's.
pub fn follow_with(director: &mut LiveDirector, stage: &Stage, t: &[f64], cast: &[Vec<Option<Mark>>], friends: &[bool], want: &Wanted) -> Followed {
    let mut out = Followed::default();
    let mut done = 0u64;
    // who could be seen from where the subject stands, asked a few times a second
    let mut sees = [1.0f32; cuet::MAX_ENTITIES];
    for k in 0..t.len() {
        let due = ((t[k] - t[0]) * RATE).round().max(0.0) as u64;
        // the first moment is one tick of its own; then every tick up to this one
        let mut ticks = if k == 0 { vec![(0usize, t[0])] } else { Vec::new() };
        while done < due {
            done += 1;
            // only the tick that is this moment knows it: the ones before go on from the last
            ticks.push((if done == due { k } else { k - 1 }, t[0] + done as f64 / RATE));
        }
        let mut cut = false;
        for (n, (from, now)) in ticks.into_iter().enumerate() {
            let Some(me) = cast[from].first().copied().flatten() else { continue };
            let going = |who: usize, m: Mark| {
                let v = velocity(t, cast, from, who);
                let gone = (now - t[from]).max(0.0);
                (std::array::from_fn::<f64, 3, _>(|i| m.feet[i] + v[i] * gone), v)
            };
            let (feet, pace) = going(0, me);
            let head = [feet[0], feet[1], feet[2] + want.eye];
            let facing = [me.yaw.to_radians().cos(), me.yaw.to_radians().sin(), 0.0];
            let mut bodies: Vec<cuet::Obstacle> = Vec::new();
            let mut others = 0;
            for (who, m) in cast[from].iter().enumerate().skip(1) {
                let Some((at, v)) = m.map(|m| going(who, m)) else { continue };
                bodies.push(cuet::Obstacle::vertical_cylinder((at[0] as f32, at[1] as f32), at[2] as f32, at[2] as f32 + BODY_TALL, BODY_ROUND));
                if friends.get(who).copied().unwrap_or(false) || who > cuet::MAX_ENTITIES {
                    continue;
                }
                if n == 0 && k % 2 == 0 {
                    let near = geom::v3::dist(at, feet) < f64::from(cuet::FIGHT_FAR_U);
                    sees[who - 1] = if near && stage_clearance(stage, point(head), point([at[0], at[1], at[2] + 50.0])) >= 0.0 { 1.0 } else { UNSEEN };
                }
                // an arena slot is a person's for the whole shot: who the shot is with is kept by it
                director.cuet.arena.entities[who - 1] = cuet::Entity { active: true, pos: point(at), vel: point(v), threat: 0.5, priority: 0.5, visibility: sees[who - 1], ..Default::default() };
                others = others.max(who);
            }
            for (i, e) in director.cuet.arena.entities.iter_mut().enumerate() {
                e.active &= cast[from].get(i + 1).is_some_and(Option::is_some);
            }
            director.cuet.arena.count = others;
            let input = cuet::StepInput {
                hero_pos: point(feet),
                hero_vel: point(pace),
                hero_forward: point(facing),
                hero_eye_height: want.eye as f32,
                frame: cuet::Frame { low: want.low as f32, high: want.high as f32, reach: want.reach as f32, whole: want.far.is_none() },
                watch_from_deg: want.from as f32,
                stand_off: want.far.map(|f| f as f32),
                dt: (1.0 / RATE) as f32,
                mode: want.mode,
                ..Default::default()
            };
            cut |= director.step_among(stage, &bodies, &input).1.cut_recommended;
        }
        if cut {
            out.cuts.push(k);
        }
        // no wider than the game's own lens: a film can crop it, not widen it, and what is judged is what gets filmed
        let c = director.camera();
        out.cameras.push(Camera { zoom: c.zoom.max(1.0), ..c });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(n: usize, at: impl Fn(usize) -> V3) -> (Vec<f64>, Vec<Vec<Option<Mark>>>) {
        ((0..n).map(|k| k as f64 / 8.0).collect(), (0..n).map(|k| vec![Some(Mark { feet: at(k), yaw: 0.0 })]).collect())
    }

    /// The camera at a moment is made from what had happened by then, and from nothing after it.
    #[test]
    fn a_live_camera_never_reads_ahead() {
        let stage = Stage::bare(0.0);
        let (t, cast) = run(24, |k| [k as f64 * 37.0, 0.0, 0.0]);
        let (_, turned) = run(24, |k| if k < 12 { [k as f64 * 37.0, 0.0, 0.0] } else { [11.0 * 37.0, (k - 11) as f64 * 37.0, 0.0] });
        let of = |c: &[Vec<Option<Mark>>]| follow(&stage, &t, c, &[], &Wanted::behind(cuet::DirectorialMode::Universal, 64.0, 80.0, 16.0)).cameras;
        let (a, b) = (of(&cast), of(&turned));
        assert_eq!(a.len(), 24);
        assert!((0..12).all(|k| a[k].pos == b[k].pos && a[k].yaw == b[k].yaw), "what came later moved an earlier camera");
        assert!(a[23].pos != b[23].pos);
        for (k, c) in a.iter().enumerate() {
            assert!(c.eye(16.0 / 9.0).project([k as f64 * 37.0, 0.0, 64.0]).is_some(), "moment {k}: the runner is behind the camera");
        }
    }

    #[test]
    fn somebody_put_elsewhere_is_cut_to() {
        let (t, cast) = run(16, |k| if k < 8 { [0.0; 3] } else { [5000.0, -3000.0, 200.0] });
        let shot = follow(&Stage::bare(0.0), &t, &cast, &[], &Wanted::behind(cuet::DirectorialMode::Universal, 64.0, 80.0, 16.0));
        assert!(geom::v3::dist(shot.cameras[8].pos, [5000.0, -3000.0, 260.0]) < 300.0, "{:?}", shot.cameras[8]);
        assert!(shot.cuts.contains(&8), "expected cut at teleport moment 8, got {:?}", shot.cuts);
    }

    /// Short or tall, near or far, and from the first moment: feet and crown are in the picture.
    #[test]
    fn a_hero_of_any_size_is_whole_in_the_picture() {
        use cuet::DirectorialMode as M;
        for mode in [M::Universal, M::IndividualSkill, M::TacticalMacro, M::CinematicDrama, M::ContinuityClarity] {
            for (eye, tall, reach) in [(34.0, 58.0, 20.0), (45.0, 82.0, 34.0), (64.0, 80.0, 16.0), (90.0, 130.0, 45.0)] {
                // stands for a second, then runs, then stands
                let (t, cast) = run(32, |k| [(k.clamp(8, 20) - 8) as f64 * 37.0, 0.0, 0.0]);
                for (k, c) in follow(&Stage::bare(0.0), &t, &cast, &[], &Wanted::behind(mode, eye, tall, reach)).cameras.iter().enumerate() {
                    let feet = cast[k][0].unwrap().feet;
                    // while they stand, all of them; as they run past, the length of them
                    let round = if (8..=22).contains(&k) { 0.0 } else { reach };
                    for (z, a) in [0.0, tall].into_iter().flat_map(|z| (0..8).map(move |a| (z, f64::from(a) * 45.0f64.to_radians()))) {
                        let at = c.eye(16.0 / 9.0).project([feet[0] + a.cos() * round, feet[1] + a.sin() * round, feet[2] + z]);
                        assert!(at.is_some_and(|(x, y, _)| x.abs() <= 1.0 && y.abs() <= 1.0), "{mode:?}, {tall} tall, moment {k}: {z} above the feet is at {at:?}");
                    }
                }
            }
        }
    }

    /// Nobody moves, so neither does the camera: it opens where it means to be.
    #[test]
    fn a_shot_opens_at_rest() {
        let (t, cast) = run(16, |_| [40.0, -10.0, 0.0]);
        for from in [180.0, 0.0, 90.0] {
            let c = follow(&Stage::bare(0.0), &t, &cast, &[], &Wanted { from, ..Wanted::behind(cuet::DirectorialMode::Universal, 45.0, 70.0, 20.0) }).cameras;
            let gone = c.iter().map(|x| geom::v3::dist(x.pos, c[0].pos)).fold(0.0, f64::max);
            assert!(gone < 2.0, "from {from}: it went {gone:.1} units though nobody moved");
        }
    }

    /// The side and the size somebody asks for are the ones they get.
    #[test]
    fn a_live_camera_keeps_to_the_side_and_the_size_asked_for() {
        let (t, cast) = run(24, |k| [k as f64 * 12.0, 0.0, 0.0]);
        let of = |from: f64, far: Option<f64>| follow(&Stage::bare(0.0), &t, &cast, &[], &Wanted { from, far, ..Wanted::behind(cuet::DirectorialMode::Universal, 64.0, 80.0, 16.0) }).cameras;
        for from in [0.0, 90.0, -90.0, 180.0] {
            for (k, c) in of(from, None).iter().enumerate() {
                let feet = cast[k][0].unwrap().feet;
                let side = (c.pos[1] - feet[1]).atan2(c.pos[0] - feet[0]).to_degrees();
                let off = (side - from + 540.0).rem_euclid(360.0) - 180.0;
                assert!(off.abs() < 50.0, "asked for {from}, moment {k} is from {side:.0}");
            }
        }
        let far = |c: &[Camera]| geom::v3::dist(c[0].pos, [0.0, 0.0, 64.0]);
        let (near, wide) = (far(&of(180.0, Some(75.0))), far(&of(180.0, Some(220.0))));
        assert!(near < 130.0 && wide > 1.8 * near, "{near:.0} and {wide:.0}");
    }

    /// Teammates stay out of the fight framing, while opponents draw the camera into a two-shot.
    #[test]
    fn friends_do_not_draw_the_framing_like_opponents() {
        let stage = Stage::bare(0.0);
        let t: Vec<f64> = (0..24).map(|k| k as f64 / 8.0).collect();
        let cast: Vec<Vec<Option<Mark>>> = (0..24)
            .map(|_| vec![Some(Mark { feet: [0.0, 0.0, 0.0], yaw: 0.0 }), Some(Mark { feet: [0.0, 350.0, 0.0], yaw: 180.0 })])
            .collect();
        let want = Wanted::behind(cuet::DirectorialMode::Universal, 64.0, 80.0, 16.0);
        let alone = follow(&stage, &t, &cast.iter().map(|m| vec![m[0]]).collect::<Vec<_>>(), &[true], &want).cameras;
        let friend = follow(&stage, &t, &cast, &[true, true], &want).cameras;
        let foe = follow(&stage, &t, &cast, &[true, false], &want).cameras;
        assert!(geom::v3::dist(friend[23].pos, alone[23].pos) < 1.0, "a teammate shifted the camera: {:?} vs {:?}", friend[23].pos, alone[23].pos);
        assert!(geom::v3::dist(foe[23].pos, alone[23].pos) > 30.0, "an opponent did not draw the camera: {:?} vs {:?}", foe[23].pos, alone[23].pos);
    }

    fn quad(a: V3, b: V3, c: V3, d: V3) -> [[V3; 3]; 2] {
        [[a, b, c], [a, c, d]]
    }

    /// Build a real triangle-mesh box (12 triangles) for `Stage::of`.
    fn box_tris(min: V3, max: V3) -> Vec<[V3; 3]> {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let mut tris = Vec::with_capacity(12);
        tris.extend_from_slice(&quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1])); // -Y
        tris.extend_from_slice(&quad([x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1])); // +Y
        tris.extend_from_slice(&quad([x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1])); // -X
        tris.extend_from_slice(&quad([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1])); // +X
        tris.extend_from_slice(&quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1])); // +Z
        tris.extend_from_slice(&quad([x0, y1, z0], [x1, y1, z0], [x1, y0, z0], [x0, y0, z0])); // -Z
        tris
    }

    #[test]
    fn live_director_navigates_real_bvh_pillar_and_produces_valid_sight_camera() {
        let mut tris = Vec::new();
        // Floor + thick 60x60x240 pillar at x=[190..250], y=[30..90]
        tris.extend_from_slice(&quad([-2000.0, -2000.0, 0.0], [2000.0, -2000.0, 0.0], [2000.0, 2000.0, 0.0], [-2000.0, 2000.0, 0.0]));
        tris.extend(box_tris([190.0, 30.0, 0.0], [250.0, 90.0, 240.0]));
        let stage = Stage::of(tris.clone(), tris);

        let mut dir = LiveDirector::new();
        let mut inp = cuet::StepInput::default();
        inp.hero_vel = cuet::Vec3::new(260.0, 0.0, 0.0);
        inp.dt = 1.0 / 64.0;

        let mut squeezed = 0usize;
        for t in 0..140 {
            inp.hero_pos = cuet::Vec3::new((t as f32) * (260.0 / 64.0), 0.0, 0.0);
            let (cam, out) = dir.step(&stage, &inp);
            assert!(cam.pos.iter().all(|v| v.is_finite()));
            assert!(cam.pitch.is_finite() && cam.yaw.is_finite() && cam.zoom.is_finite());
            assert!(cam.pitch >= -89.0 && cam.pitch <= 89.0);
            // Sight's Eye projection must work cleanly on the hero
            let eye = cam.eye(16.0 / 9.0);
            let hero_eye = [inp.hero_pos.x as f64, inp.hero_pos.y as f64, (inp.hero_pos.z + 64.0) as f64];
            assert!(eye.project(hero_eye).is_some(), "hero fell behind lens on tick {t}");
            if out.cam_pos.sub(inp.hero_pos).norm() < 40.0 {
                squeezed += 1;
            }
        }
        assert_eq!(squeezed, 0, "real BVH pillar squeezed the camera into the hero on {squeezed} ticks");
    }

    #[test]
    fn live_director_handles_cramped_interior_and_large_engagement() {
        // Cramped interior corridor: walls at y = -90 and y = +90, ceiling at z = 180
        let mut tris = Vec::new();
        tris.extend_from_slice(&quad([-1000.0, -90.0, 0.0], [1000.0, -90.0, 0.0], [1000.0, 90.0, 0.0], [-1000.0, 90.0, 0.0]));
        tris.extend_from_slice(&quad([-1000.0, -90.0, 180.0], [1000.0, -90.0, 180.0], [1000.0, 90.0, 180.0], [-1000.0, 90.0, 180.0]));
        tris.extend_from_slice(&quad([-1000.0, -90.0, 0.0], [1000.0, -90.0, 0.0], [1000.0, -90.0, 180.0], [-1000.0, -90.0, 180.0]));
        tris.extend_from_slice(&quad([-1000.0, 90.0, 0.0], [1000.0, 90.0, 0.0], [1000.0, 90.0, 180.0], [-1000.0, 90.0, 180.0]));
        let stage = Stage::of(tris.clone(), tris);

        let mut dir = LiveDirector::new();
        // Populate 8 active entities (large 4v4 engagement)
        dir.cuet.arena.count = 8;
        for i in 0..8 {
            dir.cuet.arena.entities[i] = cuet::Entity {
                active: true,
                pos: cuet::Vec3::new(140.0 + (i as f32) * 28.0, ((i as f32) - 3.5) * 18.0, 0.0),
                threat: 0.6 + 0.05 * (i as f32),
                priority: 0.8,
                visibility: 1.0,
                ..cuet::Entity::default()
            };
        }
        let mut inp = cuet::StepInput::default();
        inp.mode = cuet::DirectorialMode::TacticalMacro;
        inp.corridor = cuet::Corridor {
            min: cuet::Vec3::new(-980.0, -88.0, 0.0),
            max: cuet::Vec3::new(980.0, 88.0, 178.0),
        };
        for t in 0..64 {
            inp.hero_pos = cuet::Vec3::new((t as f32) * 3.0, 0.0, 0.0);
            let (cam, _) = dir.step(&stage, &inp);
            assert!(cam.pos[1] > -90.0 && cam.pos[1] < 90.0, "camera escaped corridor walls: y={}", cam.pos[1]);
            assert!(cam.pos[2] > 0.0 && cam.pos[2] < 180.0, "camera escaped ceiling/floor: z={}", cam.pos[2]);
        }
    }

    #[test]
    fn live_director_lifecycle_reset_seek_and_graceful_degradation() {
        let stage = Stage::bare(0.0);
        let mut dir = LiveDirector::new();
        let mut inp = cuet::StepInput::default();

        // Missing/empty targets + bare stage
        let (c0, _) = dir.step(&stage, &inp);
        assert!(c0.pos.iter().all(|v| v.is_finite()));

        // Map transition / replay seek via reset + snap_to_pose
        dir.reset();
        dir.snap_to_pose([500.0, 200.0, 120.0], [620.0, 200.0, 64.0]);
        let c_snap = dir.camera();
        assert!((c_snap.pos[0] - 500.0).abs() < 1e-3);
        assert!(c_snap.pitch > 0.0, "looking down (z 120 -> 64) must yield positive Source 2 pitch");

        // Graceful free-mode degradation when no Stage exists
        inp.hero_pos = cuet::Vec3::new(620.0, 200.0, 0.0);
        let (c_free, _) = dir.step_free(&inp);
        assert!(c_free.pos.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn stage_clearance_allows_low_angle_camera_above_floor_and_from_pose_matches() {
        // Horizontal floor at z = 0 plus vertical wall at y = 100
        let mut tris = Vec::new();
        tris.extend_from_slice(&quad([-500.0, -500.0, 0.0], [500.0, -500.0, 0.0], [500.0, 500.0, 0.0], [-500.0, 500.0, 0.0]));
        tris.extend_from_slice(&quad([-500.0, 100.0, 0.0], [500.0, 100.0, 0.0], [500.0, 100.0, 300.0], [-500.0, 100.0, 300.0]));
        let stage = Stage::of(tris.clone(), tris);

        // Low-angle camera 10 u above floor (above 4.8 u floor exemption, below 25.6 u inflated exemption)
        let low_cam = cuet::Vec3::new(0.0, 0.0, 10.0);
        let clear_floor = stage_clearance(&stage, low_cam, low_cam);
        assert!(
            clear_floor >= cuet::ROOM,
            "low-angle camera 10 u above floor was falsely rejected: clear={clear_floor}"
        );

        // Camera 10 u above floor AND 11 u from vertical wall must report ~11 u (< cuet::ROOM),
        // proving the closer floor does not mask the vertical wall.
        let corner_cam = cuet::Vec3::new(0.0, 89.0, 10.0);
        let clear_corner = stage_clearance(&stage, corner_cam, corner_cam);
        assert!(
            (clear_corner - 11.0).abs() < 0.25 && clear_corner < cuet::ROOM,
            "floor at 10 u masked vertical wall at 11 u: clear={clear_corner}"
        );

        // Camera 10 u above floor AND 20 u from vertical wall must report exact ~20 u clearance.
        let mid_cam = cuet::Vec3::new(0.0, 80.0, 10.0);
        let clear_mid = stage_clearance(&stage, mid_cam, mid_cam);
        assert!(
            (clear_mid - 20.0).abs() < 0.25,
            "expected ~20 u wall clearance above floor, got {clear_mid}"
        );

        // Camera 3 u above floor (< 4.8 u floor minimum) must be rejected (< cuet::ROOM).
        let floor_clip_cam = cuet::Vec3::new(0.0, 0.0, 3.0);
        let clear_floor_clip = stage_clearance(&stage, floor_clip_cam, floor_clip_cam);
        assert!(
            (clear_floor_clip - 3.0).abs() < 0.25 && clear_floor_clip < cuet::ROOM,
            "camera 3 u above floor should be rejected: clear={clear_floor_clip}"
        );

        // Verify `Camera::from(CameraPoseSource2)` matches `LiveDirector::camera()`
        let mut dir = LiveDirector::new();
        dir.snap_to_pose([100.0, -50.0, 120.0], [200.0, 0.0, 64.0]);
        let c1 = dir.camera();
        let c2 = Camera::from(dir.cuet.to_source2_pose());
        assert!((c1.pos[0] - c2.pos[0]).abs() < 1e-6);
        assert!((c1.pitch - c2.pitch).abs() < 1e-6);
        assert!((c1.yaw - c2.yaw).abs() < 1e-6);
        assert!((c1.zoom - c2.zoom).abs() < 1e-6);
    }

    #[test]
    fn pen_test_hostile_stage_triangles_and_lingering_teammate_blocker() {
        // Empty stage, zero-area degenerate tris, NaN/Inf vertices, and inverted normals
        let hostile_tris = vec![
            [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
            [[f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [[f64::INFINITY, -f64::INFINITY, 0.0], [1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
            [[-100.0, 100.0, 0.0], [-100.0, -100.0, 0.0], [100.0, -100.0, 0.0]], // flipped floor
        ];
        for stage in [Stage::of(vec![], vec![]), Stage::of(hostile_tris.clone(), hostile_tris)] {
            let mut dir = LiveDirector::new();
            let inp = cuet::StepInput::default();
            for _ in 0..8 {
                let (cam, _) = dir.step(&stage, &inp);
                assert!(cam.pos.iter().all(|v| v.is_finite()) && cam.pitch.is_finite() && cam.yaw.is_finite());
            }
        }

        // follow_with edge cases: empty timeline, missing subject, duplicate/non-monotonic timestamps, short friends, >16 entities, NaN eye
        let bare = Stage::bare(0.0);
        let want_nan = Wanted { eye: f64::NAN, ..Wanted::behind(cuet::DirectorialMode::Universal, 64.0, 80.0, 16.0) };
        assert!(follow(&bare, &[], &[], &[], &want_nan).cameras.is_empty());
        let mut crowd = Vec::new();
        crowd.push(Some(Mark { feet: [0.0, 0.0, 0.0], yaw: 0.0 }));
        for i in 1..20 {
            crowd.push(Some(Mark { feet: [i as f64 * 40.0, 0.0, 0.0], yaw: 180.0 }));
        }
        let cast = vec![vec![None], crowd.clone(), crowd];
        let f = follow(&bare, &[1.0, 1.0, 0.5], &cast, &[true], &want_nan);
        assert!(f.cameras.iter().all(|c| c.pos.iter().all(|v| v.is_finite())));

        // A teammate standing directly behind the hero on the camera sightline for > PASSES is avoided
        let stage = Stage::bare(0.0);
        let mut dir = LiveDirector::new();
        let blocker = [cuet::Obstacle::vertical_cylinder((-70.0, 0.0), 0.0, 80.0, 18.0)];
        let inp = cuet::StepInput::default();
        let mut out = dir.step_among(&stage, &blocker, &inp).1;
        for _ in 0..160 {
            out = dir.step_among(&stage, &blocker, &inp).1;
        }
        let clear = cuet::obstacle_clearance(out.cam_pos, cuet::Vec3::new(0.0, 0.0, 50.0), &blocker[0]);
        assert!(clear > 0.0, "camera stayed staring through lingering teammate blocker: pos={:?} clear={clear}", out.cam_pos);
    }
}
