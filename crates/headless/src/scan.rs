//! Where an entity can be hit: rays cast at it from eighteen sides, through the engine's own physics and hitboxes.
//!
//! Each view is a grid of parallel rays. For each ray that hits one of the entity's hitboxes, the record says which box
//! and how far along the ray it was, so that two runs can be compared ray for ray: the same question, put to the same
//! engine, at the same tick. A hero that stands as it did and is built as it was answers the same.
//!
//! The engine looks at an entity's hitboxes only along a line that crosses the box it keeps round that entity, and that
//! box doesn't follow the pose: it is the model's own bounds and the hull's. A head thrown above it in a leap is met by
//! a ray from above, which goes on down into the box, and by none from the side. So the views are the six faces of a
//! cube and its twelve edges: whatever sticks out past a face or an edge of the box is met by the rays that come
//! through it slanting.

use crate::trace::{Query, Tracer, EVERY_SET, HITBOX, KEYFRAMED, STATIC};

/// The middle of every grid, above the entity's origin, and how far a grid reaches from it each way. A hero is some 100
/// units tall, and the widest poses seen reach 80 from there.
pub const MIDDLE: f32 = 60.0;
pub const HALF: f32 = 120.0;
/// How far from the middle a ray starts, and how far past it it ends.
pub const REACH: f32 = 256.0;
pub const DEFAULT_STEP: f32 = 2.0;

const R: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// One side the rays come from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// The way its rays go: `+x`, or `+x-z` for the slope between two.
    pub name: &'static str,
    pub along: [f32; 3],
    /// The directions of its columns and of its rows.
    pub across: [f32; 3],
    pub up: [f32; 3],
}

const fn view(name: &'static str, along: [f32; 3], across: [f32; 3], up: [f32; 3]) -> View {
    View { name, along, across, up }
}

const X: [f32; 3] = [1.0, 0.0, 0.0];
const Y: [f32; 3] = [0.0, 1.0, 0.0];
const Z: [f32; 3] = [0.0, 0.0, 1.0];

pub const VIEWS: [View; 18] = [
    view("+x", X, Y, Z),
    view("-x", [-1.0, 0.0, 0.0], Y, Z),
    view("+y", Y, X, Z),
    view("-y", [0.0, -1.0, 0.0], X, Z),
    view("+z", Z, X, Y),
    view("-z", [0.0, 0.0, -1.0], X, Y),
    view("+x-z", [R, 0.0, -R], Y, [R, 0.0, R]),
    view("-x-z", [-R, 0.0, -R], Y, [-R, 0.0, R]),
    view("+y-z", [0.0, R, -R], X, [0.0, R, R]),
    view("-y-z", [0.0, -R, -R], X, [0.0, -R, R]),
    view("+x+z", [R, 0.0, R], Y, [-R, 0.0, R]),
    view("-x+z", [-R, 0.0, R], Y, [R, 0.0, R]),
    view("+y+z", [0.0, R, R], X, [0.0, -R, R]),
    view("-y+z", [0.0, -R, R], X, [0.0, R, R]),
    view("+x+y", [R, R, 0.0], [-R, R, 0.0], Z),
    view("-x-y", [-R, -R, 0.0], [-R, R, 0.0], Z),
    view("+x-y", [R, -R, 0.0], [R, R, 0.0], Z),
    view("-x+y", [-R, R, 0.0], [R, R, 0.0], Z),
];

/// How many columns a view has, and how many rows.
pub fn columns(step: f32) -> usize {
    ((2.0 * HALF / step).round() as usize).max(1)
}

/// The ray of a view with a place in its grid (row by row), for an entity at `origin`.
pub fn ray(origin: [f32; 3], view: &View, place: usize, step: f32) -> ([f32; 3], [f32; 3]) {
    let n = columns(step);
    let at = |i: usize| -HALF + (i as f32 + 0.5) * step;
    let (u, v) = (at(place % n), at(place / n));
    let (mut from, mut to) = (origin, origin);
    for a in 0..3 {
        let mid = view.across[a] * u + view.up[a] * v + if a == 2 { MIDDLE } else { 0.0 };
        from[a] += mid - view.along[a] * REACH;
        to[a] += mid + view.along[a] * REACH;
    }
    (from, to)
}

/// Is a place on the rim of its grid? A hit there says the entity may go on past it.
pub fn on_the_rim(place: usize, step: f32) -> bool {
    let n = columns(step);
    let (u, v) = (place % n, place / n);
    u == 0 || v == 0 || u + 1 == n || v + 1 == n
}

/// A view's hits: the ray's place in its grid, the hitbox hit (an index into the scan's names) and the distance to it
/// in hundredths of a unit, and whether it only skims the surface there (`skims`).
pub type Hits = Vec<(usize, usize, u32, bool)>;

/// Does a ray only skim what it hit? Then the answer can't be leaned on. Whether a ray meets a surface it runs along is
/// for the last bit of a bone's place to say, and the engine can name such a hit over a nearer one that is solid: on
/// build 6965 a ray that went 0.9 units into one shin was answered with the other, 47 units behind it and met by less
/// than a thousandth of a unit. Under this angle it is a hundredth of a unit inside a leg, or less.
fn skims(normal: [f32; 3], along: [f32; 3]) -> bool {
    let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f32>();
    dot(normal, normal) > 0.25 && dot(normal, along).abs() < 0.05
}

#[derive(Debug, Default, PartialEq)]
pub struct Scan {
    /// What each hitbox is called, and what it is to the game: the bone it follows and its hit group. A compiler may
    /// number two boxes of one name, which changes nothing that a shot does.
    pub names: Vec<(String, String)>,
    pub views: Vec<Hits>,
    pub rays: usize,
    /// Hits on the rim of a grid, or at the very start of a ray: there may be more of the entity than was seen.
    pub rim: usize,
}

/// Cast every ray at `target`. `name` says what a hitbox is called and what it is (`Scan::names`).
pub fn scan(tracer: &dyn Tracer, target: usize, origin: [f32; 3], step: f32, name: &mut dyn FnMut(usize, i16) -> (String, String)) -> Result<Scan, String> {
    if !(0.5..=16.0).contains(&step) {
        return Err(format!("a scan's rays are 0.5 to 16 units apart, not {step}"));
    }
    let mut s = Scan::default();
    // a box is named once
    let mut known: std::collections::HashMap<(usize, i16), usize> = Default::default();
    for view in &VIEWS {
        let mut hits = Vec::new();
        for place in 0..columns(step).pow(2) {
            let (from, to) = ray(origin, view, place, step);
            s.rays += 1;
            let Some(h) = tracer.trace(&Query { from, to, with: HITBOX, without: 0, only: Some(target), objects: EVERY_SET & !(KEYFRAMED | STATIC) })? else { continue };
            if h.entity != target {
                continue;
            }
            let i = *known.entry((h.hitbox, h.bone)).or_insert_with(|| {
                s.names.push(name(h.hitbox, h.bone));
                s.names.len() - 1
            });
            s.rim += usize::from(h.inside || on_the_rim(place, step));
            let distance = h.fraction * 2.0 * REACH;
            hits.push((place, i, (distance * 100.0).round().max(0.0) as u32, skims(h.normal, view.along)));
        }
        s.views.push(hits);
    }
    Ok(s)
}

/// The scan as the record holds it.
pub fn json(s: &Scan, origin: [f32; 3], step: f32) -> String {
    let list = |of: fn(&(String, String)) -> &str| s.names.iter().map(|n| crate::world::quote(of(n))).collect::<Vec<_>>().join(",");
    let views: Vec<String> = VIEWS.iter().zip(&s.views).map(|(v, hits)| format!("\"{}\":\"{}\"", v.name, hits.iter().map(|(r, n, d, skims)| format!("{r}:{n}:{d}{}", if *skims { ":1" } else { "" })).collect::<Vec<_>>().join(" "))).collect();
    format!("\"origin\":[{},{},{}],\"step\":{step},\"rays\":{},\"rim\":{},\"names\":[{}],\"boxes\":[{}],\"views\":{{{}}}", origin[0], origin[1], origin[2], s.rays, s.rim, list(|n| &n.0), list(|n| &n.1), views.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::Hit;

    type Box3 = ([f32; 3], [f32; 3]);

    /// How far along a ray a box begins, if the ray meets it.
    fn meets(q: &Query, (lo, hi): Box3) -> Option<f32> {
        let (mut near, mut far) = (0f32, 1f32);
        for a in 0..3 {
            let d = q.to[a] - q.from[a];
            if d == 0.0 {
                if q.from[a] < lo[a] || q.from[a] > hi[a] {
                    return None;
                }
                continue;
            }
            let (t0, t1) = ((lo[a] - q.from[a]) / d, (hi[a] - q.from[a]) / d);
            near = near.max(t0.min(t1));
            far = far.min(t0.max(t1));
        }
        (near <= far).then_some(near)
    }

    /// Hitboxes behind the box the engine keeps round its entity, as the engine has them: a ray that doesn't cross
    /// that box meets nothing.
    struct Hero {
        round: Box3,
        boxes: Vec<Box3>,
    }
    impl Tracer for Hero {
        fn trace(&self, q: &Query) -> Result<Option<Hit>, String> {
            if meets(q, self.round).is_none() {
                return Ok(None);
            }
            let first = self.boxes.iter().enumerate().filter_map(|(i, b)| Some((meets(q, *b)?, i))).min_by(|a, b| a.0.total_cmp(&b.0));
            Ok(first.map(|(fraction, i)| Hit { fraction, point: [0.0; 3], normal: [0.0; 3], entity: q.only.unwrap(), hitbox: i, bone: i as i16, inside: fraction == 0.0 }))
        }
    }
    const POST: Box3 = ([-10.0, -10.0, 0.0], [10.0, 10.0, 80.0]);
    const ROUND: Box3 = ([-30.0, -40.0, -14.0], [36.0, 40.0, 112.0]);

    fn look(h: &Hero, step: f32) -> Scan {
        scan(h, 1, [0.0; 3], step, &mut |i, bone| (["chest", "head"][i].into(), format!("bone {bone}"))).unwrap()
    }
    fn seen(s: &Scan, view: &str, what: &str) -> usize {
        let i = s.names.iter().position(|n| n.0 == what);
        s.views[VIEWS.iter().position(|v| v.name == view).unwrap()].iter().filter(|h| Some(h.1) == i).count()
    }

    #[test]
    fn every_side_of_a_box_is_seen() {
        let s = look(&Hero { round: ROUND, boxes: vec![POST] }, 4.0);
        assert_eq!((s.names.len(), s.views.len(), s.rays, s.rim), (1, 18, 18 * 3600, 0));
        // a ray every 4 meets a box 20 wide (its edges count) 6 times across and 20 up, and 6 by 6 from above
        assert_eq!([seen(&s, "+x", "chest"), seen(&s, "-y", "chest"), seen(&s, "+z", "chest")], [120, 120, 36]);
        assert!(s.views[0].iter().all(|(_, _, d, _)| *d == 24600), "246 units from a start 256 back to a face at -10");
        assert!(s.views.iter().all(|v| !v.is_empty()));
        assert!(json(&s, [0.0; 3], 4.0).starts_with("\"origin\":[0,0,0],\"step\":4,\"rays\":64800,\"rim\":0,"));
        assert!(scan(&Hero { round: ROUND, boxes: vec![] }, 1, [0.0; 3], 0.1, &mut |_, _| Default::default()).is_err());
    }

    #[test]
    fn a_head_above_the_engines_box_is_seen_from_its_sides() {
        let head = ([-8.0, -8.0, 122.0], [8.0, 8.0, 140.0]);
        let s = look(&Hero { round: ROUND, boxes: vec![POST, head] }, 3.0);
        assert_eq!(seen(&s, "+x", "head"), 0, "a level ray up there never crosses the box, so the engine says nothing of it");
        let whole = look(&Hero { round: ([-200.0; 3], [200.0; 3]), boxes: vec![POST, head] }, 3.0);
        for v in ["-z", "+x-z", "-x-z", "+y-z", "-y-z"] {
            let (n, all) = (seen(&s, v, "head"), seen(&whole, v, "head"));
            assert!(n * 10 > all * 6, "{v}: {n} of {all}");
        }
        // and one past an edge of the box, by the slope that comes in through it
        let past = look(&Hero { round: ROUND, boxes: vec![POST, ([40.0, -8.0, 116.0], [52.0, 8.0, 128.0])] }, 3.0);
        assert!(seen(&past, "-x-z", "head") > 0);
        assert_eq!(seen(&past, "-z", "head") + seen(&past, "+x", "head"), 0);
    }

    #[test]
    fn the_map_is_no_part_of_the_question() {
        // the engine answers a ray that asks for the map with the floor, and looks at nothing whose box lies past it
        struct Asked(std::cell::Cell<bool>);
        impl Tracer for Asked {
            fn trace(&self, q: &Query) -> Result<Option<Hit>, String> {
                self.0.set(self.0.get() || q.objects & (STATIC | KEYFRAMED) != 0);
                Ok(None)
            }
        }
        let t = Asked(false.into());
        scan(&t, 1, [0.0; 3], 16.0, &mut |_, _| Default::default()).unwrap();
        assert!(!t.0.get());
    }

    #[test]
    fn a_ray_along_a_surface_skims_it() {
        assert!(skims([0.02, 0.9998, 0.0], X) && !skims([-0.1, 0.995, 0.0], X) && !skims([-1.0, 0.0, 0.0], X));
        assert!(!skims([0.0; 3], X), "an answer with no normal says nothing");
        let s = Scan { views: vec![vec![(7, 0, 100, false), (8, 0, 200, true)]], ..Scan::default() };
        assert!(json(&s, [0.0; 3], 2.0).contains("\"+x\":\"7:0:100 8:0:200:1\""));
    }

    #[test]
    fn an_entity_that_reaches_the_rim_is_told_of() {
        let wide = ([-10.0, -130.0, 0.0], [10.0, 130.0, 80.0]);
        assert!(look(&Hero { round: wide, boxes: vec![wide] }, 4.0).rim > 0);
        assert!(on_the_rim(0, 4.0) && on_the_rim(59, 4.0) && !on_the_rim(61, 4.0) && on_the_rim(3599, 4.0));
    }

    #[test]
    fn a_views_rays_go_one_way_and_its_directions_are_square_to_each_other() {
        let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f32>();
        for v in &VIEWS {
            for (a, b, want) in [(v.along, v.across, 0.0), (v.along, v.up, 0.0), (v.across, v.up, 0.0), (v.along, v.along, 1.0), (v.across, v.across, 1.0), (v.up, v.up, 1.0)] {
                assert!((dot(a, b) - want).abs() < 1e-6, "{}", v.name);
            }
        }
        assert_eq!(ray([100.0, 200.0, 300.0], &VIEWS[0], 0, 2.0), ([-156.0, 81.0, 241.0], [356.0, 81.0, 241.0]));
        let (from, to) = ray([0.0; 3], &VIEWS[5], columns(2.0) + 1, 2.0);
        assert_eq!((from, to), ([-117.0, -117.0, 316.0], [-117.0, -117.0, -196.0]));
    }
}
