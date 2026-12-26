//! Where an entity can be hit: rays cast at it from six sides, through the engine's own physics and hitboxes.
//!
//! Each view is a grid of parallel rays. For each ray that hits one of the entity's hitboxes, the record says which box
//! and how far along the ray it was, so that two runs can be compared ray for ray: the same question, put to the same
//! engine, at the same tick. A hero that stands as it did and is built as it was answers the same.

use crate::trace::{Query, Tracer, EVERY_SET, HITBOX, KEYFRAMED};

/// Where the grid is centred on an entity's origin, and how far it reaches.
pub const HALF_WIDTH: f32 = 48.0;
pub const LOW: f32 = -8.0;
pub const HIGH: f32 = 120.0;
/// How far a ray starts and ends from the grid.
const REACH: f32 = 160.0;
pub const DEFAULT_STEP: f32 = 2.0;

/// The six sides a ray can come from: its axis, and which way along it.
pub const VIEWS: [(&str, usize, f32); 6] = [("+x", 0, 1.0), ("-x", 0, -1.0), ("+y", 1, 1.0), ("-y", 1, -1.0), ("+z", 2, 1.0), ("-z", 2, -1.0)];

/// The ray at column `u`, row `v` of a view of an entity at `origin`.
pub fn ray(origin: [f32; 3], axis: usize, way: f32, u: usize, v: usize, step: f32) -> ([f32; 3], [f32; 3]) {
    // the two axes across the view; the vertical one, when there is one, is the second
    let (a, b) = [(1, 2), (0, 2), (0, 1)][axis];
    let mut from = origin;
    from[a] += -HALF_WIDTH + (u as f32 + 0.5) * step;
    from[b] += if b == 2 { LOW } else { -HALF_WIDTH } + (v as f32 + 0.5) * step;
    let mut to = from;
    if axis == 2 {
        from[2] = origin[2] + if way > 0.0 { -REACH } else { REACH };
        to[2] = origin[2] + if way > 0.0 { REACH } else { -REACH };
    } else {
        from[axis] += -REACH * way;
        to[axis] += REACH * way;
    }
    (from, to)
}

/// How many columns and rows a view has.
pub fn grid(axis: usize, step: f32) -> (usize, usize) {
    let n = |w: f32| (w / step).round() as usize;
    (n(2.0 * HALF_WIDTH), if axis == 2 { n(2.0 * HALF_WIDTH) } else { n(HIGH - LOW) })
}

/// A view's hits: the ray's place in its grid, the hitbox hit (an index into the scan's names) and the distance to it
/// in hundredths of a unit.
pub type Hits = Vec<(usize, usize, u32)>;

#[derive(Debug, Default, PartialEq)]
pub struct Scan {
    pub names: Vec<String>,
    pub views: Vec<Hits>,
    pub rays: usize,
}

/// Cast every ray at `target`. `name` says what a hitbox is called.
pub fn scan(tracer: &dyn Tracer, target: usize, origin: [f32; 3], step: f32, name: &mut dyn FnMut(usize, i16) -> String) -> Result<Scan, String> {
    if !(0.5..=16.0).contains(&step) {
        return Err(format!("a scan's rays are 0.5 to 16 units apart, not {step}"));
    }
    let mut s = Scan::default();
    // a box is named once
    let mut known: std::collections::HashMap<(usize, i16), usize> = Default::default();
    for (_, axis, way) in VIEWS {
        let (columns, rows) = grid(axis, step);
        let mut hits = Vec::new();
        for v in 0..rows {
            for u in 0..columns {
                let (from, to) = ray(origin, axis, way, u, v, step);
                s.rays += 1;
                let Some(h) = tracer.trace(&Query { from, to, with: HITBOX, without: 0, only: Some(target), objects: EVERY_SET & !KEYFRAMED })? else { continue };
                if h.entity != target {
                    continue;
                }
                let i = *known.entry((h.hitbox, h.bone)).or_insert_with(|| {
                    s.names.push(name(h.hitbox, h.bone));
                    s.names.len() - 1
                });
                let distance = h.fraction * 2.0 * REACH;
                hits.push((v * columns + u, i, (distance * 100.0).round().max(0.0) as u32));
            }
        }
        s.views.push(hits);
    }
    Ok(s)
}

/// The scan as the record holds it.
pub fn json(s: &Scan, origin: [f32; 3], step: f32) -> String {
    let names: Vec<String> = s.names.iter().map(|n| crate::world::quote(n)).collect();
    let views: Vec<String> = VIEWS.iter().zip(&s.views).map(|((v, ..), hits)| format!("\"{v}\":\"{}\"", hits.iter().map(|(r, n, d)| format!("{r}:{n}:{d}")).collect::<Vec<_>>().join(" "))).collect();
    format!("\"origin\":[{},{},{}],\"step\":{step},\"rays\":{},\"names\":[{}],\"views\":{{{}}}", origin[0], origin[1], origin[2], s.rays, names.join(","), views.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::Hit;

    /// One box from -10 to 10 across and 0 to 80 up, at the origin.
    struct Post;
    impl Tracer for Post {
        fn trace(&self, q: &Query) -> Result<Option<Hit>, String> {
            let (lo, hi) = ([-10.0, -10.0, 0.0], [10.0, 10.0, 80.0]);
            let (mut near, mut far) = (0f32, 1f32);
            for a in 0..3 {
                let d = q.to[a] - q.from[a];
                if d == 0.0 {
                    if q.from[a] < lo[a] || q.from[a] > hi[a] {
                        return Ok(None);
                    }
                    continue;
                }
                let (t0, t1) = ((lo[a] - q.from[a]) / d, (hi[a] - q.from[a]) / d);
                near = near.max(t0.min(t1));
                far = far.min(t0.max(t1));
            }
            Ok((near <= far).then_some(Hit { fraction: near, point: [0.0; 3], normal: [0.0; 3], entity: q.only.unwrap(), hitbox: 7, bone: 3, inside: false }))
        }
    }

    #[test]
    fn every_side_of_a_box_is_seen() {
        let s = scan(&Post, 1, [0.0; 3], 4.0, &mut |_, _| "chest".into()).unwrap();
        assert_eq!(s.names, ["chest"]);
        assert_eq!(s.views.len(), 6);
        // a ray every 4 meets a box 20 wide (its edges count) 6 times across and 20 up, and 6 by 6 from above
        assert_eq!([s.views[0].len(), s.views[1].len(), s.views[4].len()], [120, 120, 36]);
        assert!(s.views[0].iter().all(|(_, _, d)| *d == 15000), "150 units from a start 160 back to a face at -10");
        assert!(json(&s, [0.0; 3], 4.0).starts_with("\"origin\":[0,0,0],\"step\":4,"));
        assert!(scan(&Post, 1, [0.0; 3], 0.1, &mut |_, _| String::new()).is_err());
    }

    #[test]
    fn a_grid_covers_the_hero_and_its_rays_go_one_way() {
        assert_eq!((grid(0, 2.0), grid(2, 2.0)), ((48, 64), (48, 48)));
        let (from, to) = ray([100.0, 200.0, 300.0], 0, 1.0, 0, 0, 2.0);
        assert_eq!((from, to), ([-60.0, 153.0, 293.0], [260.0, 153.0, 293.0]));
        let (from, to) = ray([0.0; 3], 2, -1.0, 0, 0, 2.0);
        assert!(from[2] == 160.0 && to[2] == -160.0 && from[0] == -47.0 && from[1] == -47.0);
    }
}
