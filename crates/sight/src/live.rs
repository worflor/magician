//! Causal live camera director bridging `magician-cuet` to real `sight::Stage` map geometry.
//!
//! `plan::still()` plans offline with the whole take in hand; `LiveDirector` is the causal live
//! counterpart that only sees what has happened so far, queries real `Stage` BVH triangles via
//! `cuet::CueT::step_with_clearance`, and produces a Source 2 `lens::Camera` (`cuet` itself is zero-allocation; this bridge also avoids
//! `see::walled`'s `String` formatting allocations, though `geom::Bvh` currently allocates a small
//! traversal stack per query).

pub use cuet;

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

#[cfg(test)]
mod tests {
    use super::*;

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

        let mut eye_snaps = 0usize;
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
            if out.fallback_tier == cuet::FallbackTier::HeroEyeSnap {
                eye_snaps += 1;
            }
        }
        assert_eq!(eye_snaps, 0, "real BVH pillar triggered {eye_snaps} HeroEyeSnap ticks");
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
}
