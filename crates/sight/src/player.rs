//! The camera a player looks through: over the hero's shoulder, where the hero's own model puts it.
//!
//! A hero's model carries the game's camera as points on it. `standing_pivot` is what the camera turns about, and
//! `far_00`, `far_01` and `far_02` are where it is while the player looks level, straight down and straight up. In between
//! it goes from one to the other. Measured on build 6965 with `spec_pos`, 48 stills each of Lash and Haze: worked out this
//! way it is within 2 units of the game's, from 45 degrees up to 70 down, wherever nothing is behind the hero.
//!
//! With `citadel_camera_overrides_enabled` the model's points are left out, and the camera is the typed offset from a
//! place 86 units above any hero's feet. That is within 8 units of the game's.
//!
//! A hero set down in the air falls, and a wall behind them brings the camera nearer.

use crate::body::Mark;
use crate::lens::Camera;
use crate::stage::Stage;
use geom::v3::{add, dist, norm, scale, sub, V3};
use resource::kv3::Value;
use std::collections::HashMap;

/// How high above the feet the camera overrides count from.
const OVERRIDES_AT: f64 = 86.0;
/// How far a hero set down in the air is followed to the ground, and how deep in it they may have been set.
const FALLS: (f64, f64) = (1000.0, 24.0);
/// How far the camera stays off what brings it nearer.
const OFF: f64 = 6.0;

/// Which way a player looks, and what the camera overrides say (forward, left, up), when they are on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub pitch: f64,
    pub yaw: f64,
    pub zoom: f64,
    pub offset: Option<V3>,
}

/// A hero's camera points, from their feet and facing +x.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rig {
    pub pivot: f64,
    /// How far behind the pivot, and how far to the left of it, looking level, down and up.
    pub level: (f64, f64),
    pub down: (f64, f64),
    pub up: (f64, f64),
}

impl Rig {
    /// Haze's, for a model that has none.
    pub const USUAL: Rig = Rig { pivot: 86.25, level: (92.0, -34.5), down: (97.75, -34.5), up: (69.0, -34.5) };

    /// The points of a compiled model, `None` when it hasn't got them all.
    pub fn of(model: &[u8]) -> Option<Rig> {
        let r = resource::parse(model).ok()?;
        let mut at = HashMap::new();
        for m in r.blocks_tagged(b"MDAT").filter_map(|b| resource::kv3::decode(resource::block_bytes(model, b)).ok()) {
            for a in m.get("m_attachments").map(Value::as_array).unwrap_or(&[]) {
                let v = a.get("value").unwrap_or(a);
                let place = v.get("m_vInfluenceOffsets").and_then(|o| o.as_array().first()).map(Value::numbers);
                if let (Some(n), Some([x, y, z])) = (v.get("m_name").and_then(Value::as_str), place.as_deref()) {
                    at.insert(n.to_string(), [*x, *y, *z]);
                }
            }
        }
        let point = |name: &str| at.get(name).copied();
        let pivot = point("standing_pivot")?;
        let of = |name: &str| point(name).map(|p| ((p[0] - pivot[0]).hypot(p[2] - pivot[2]), p[1] - pivot[1]));
        Some(Rig { pivot: pivot[2], level: of("far_00")?, down: of("far_01")?, up: of("far_02")? })
    }

    /// Where the camera is with nothing in its way, and what it turns about.
    pub fn free(&self, feet: V3, v: &View) -> (Camera, V3) {
        let (m, p) = (Mark { feet, yaw: v.yaw }, v.pitch.to_radians());
        let (from, to) = match v.offset {
            Some([x, y, z]) => (OVERRIDES_AT, [x * p.cos() + z * p.sin(), y, z * p.cos() - x * p.sin()]),
            None => {
                let end = if v.pitch > 0.0 { self.down } else { self.up };
                let t = (v.pitch.abs() / 90.0).min(1.0);
                let t = t * t * (3.0 - 2.0 * t);
                let (back, left) = (self.level.0 + (end.0 - self.level.0) * t, self.level.1 + (end.1 - self.level.1) * t);
                (self.pivot, [-back * p.cos(), left, back * p.sin()])
            }
        };
        let turns = [0.0, 0.0, from];
        (Camera { zoom: v.zoom, ..Camera::new(m.to_world(add(turns, to)), v.pitch, v.yaw) }, m.to_world(turns))
    }

    /// Where the camera is on a set: a wall between it and the hero brings it in front of that wall.
    pub fn camera(&self, s: &Stage, feet: V3, v: &View) -> Camera {
        let (c, pivot) = self.free(feet, v);
        let far = dist(c.pos, pivot);
        if far < 1e-6 {
            return c;
        }
        let way = norm(sub(c.pos, pivot));
        match s.walls.ray(pivot, way, 1e-3, far + OFF, &|_| true) {
            Some(h) => Camera { pos: add(pivot, scale(way, (h.t - OFF).clamp(0.0, far))), ..c },
            None => c,
        }
    }
}

/// Where a hero set down at a place comes to stand.
pub fn lands(s: &Stage, feet: V3) -> V3 {
    let from = add(feet, [0.0, 0.0, FALLS.1]);
    s.walls.ray(from, [0.0, 0.0, -1.0], 0.0, FALLS.0 + FALLS.1, &|_| true).map_or(feet, |h| [feet[0], feet[1], from[2] - h.t])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::block;

    const LASH: Rig = Rig { pivot: 92.45, level: (96.3, -46.22), down: (112.99, -46.22), up: (73.19, -46.22) };

    fn view(pitch: f64, offset: Option<V3>) -> View {
        View { pitch, yaw: 0.0, zoom: 1.0, offset }
    }

    #[test]
    fn the_camera_is_where_the_game_had_it() {
        // (pitch, forward of the feet, above them), as `spec_pos` printed it for Lash on build 6965, his feet at 0
        for (pitch, x, z) in [(-45.0, -60.6, 32.0), (-20.0, -88.4, 60.5), (0.0, -96.5, 92.6), (20.0, -92.4, 126.3), (45.0, -73.7, 166.4), (70.0, -37.7, 196.2)] {
            let (c, _) = LASH.free([0.0; 3], &view(pitch, None));
            assert!(dist(c.pos, [x, -46.2, z]) < 2.0, "{pitch}: {:?}", c.pos);
        }
        for (offset, at) in [([-135.0, -34.0, 0.0], [-130.7, -34.0, 109.3]), ([60.0, -34.0, 0.0], [56.0, -34.0, 76.3]), ([-135.0, -34.0, 40.0], [-123.4, -34.0, 148.6])] {
            let (c, _) = LASH.free([0.0; 3], &view(10.0, Some(offset)));
            assert!(dist(c.pos, at) < 8.0, "{offset:?}: {:?}", c.pos);
        }
        let (c, _) = LASH.free([10.0, 20.0, 0.0], &View { yaw: 90.0, ..view(0.0, None) });
        assert!(dist(c.pos, [10.0 + 46.22, 20.0 - 96.3, 92.45]) < 1e-6, "it turns with the hero: {:?}", c.pos);
    }

    #[test]
    fn a_wall_brings_it_in_front_and_a_hero_in_the_air_falls() {
        let mut set = block([-60.0, -500.0, 0.0], [-50.0, 500.0, 500.0]);
        set.extend(block([-500.0, -500.0, -10.0], [500.0, 500.0, 0.0]));
        let s = Stage::of(set.clone(), set);
        let c = LASH.camera(&s, [0.0; 3], &view(0.0, None));
        assert!(c.pos[0] > -50.0 && c.pos[0] < -40.0 && c.pos[1] < -20.0, "{:?}", c.pos);
        assert_eq!(LASH.camera(&Stage::bare(0.0), [0.0; 3], &view(0.0, None)), LASH.free([0.0; 3], &view(0.0, None)).0);
        assert_eq!((lands(&s, [0.0, 0.0, 40.0]), lands(&s, [0.0, 0.0, -5.0])), ([0.0; 3], [0.0; 3]));
        assert_eq!(lands(&s, [900.0, 0.0, 40.0]), [900.0, 0.0, 40.0], "nothing to land on");
    }

    #[test]
    fn a_models_own_points_are_read_and_all_are_needed() {
        let model = |names: &[&str]| {
            let at = |n: &str| match n {
                "standing_pivot" => "[0.0, 0.0, 92.0]",
                "far_00" => "[-96.0, -46.0, 92.0]",
                "far_01" => "[0.0, -46.0, 205.0]",
                _ => "[0.0, -46.0, 19.0]",
            };
            let all: Vec<String> = names.iter().map(|n| format!(r#"{{ key = "{n}" value = {{ m_name = "{n}" m_vInfluenceOffsets = [ {}, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0] ] }} }}"#, at(n))).collect();
            resource::synth_with(&[], &[(*b"MDAT", resource::kv3::encode(&resource::kv3::parse_text(&format!("{{ m_attachments = [ {} ] }}", all.join(", "))).unwrap()))])
        };
        let all = ["far_02", "standing_pivot", "far_00", "far_01"];
        assert_eq!(Rig::of(&model(&all)), Some(Rig { pivot: 92.0, level: (96.0, -46.0), down: (113.0, -46.0), up: (73.0, -46.0) }));
        assert_eq!((Rig::of(&model(&all[1..])), Rig::of(b"no")), (None, None));
    }
}
