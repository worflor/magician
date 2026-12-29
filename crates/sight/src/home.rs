//! Where a hero should stand to be filmed.
//!
//! A shot is only as good as the place it is taken in: against a wall, or with a kiosk at the elbow, half of the sides a
//! camera could be on are gone before one is chosen. This looks over the floor of a map for places with room: level
//! ground that holds a hero, nothing in the way of where the performance takes them, and as many sides as can be to film
//! them from.

use crate::plan::ROOM;
use crate::see::walled;
use crate::stage::Stage;
use geom::v3::{add, dist, norm, scale, sub, tri_normal, V3};

/// Units from one place that is looked at to the next.
const STEP: f64 = 48.0;
/// How high above and how far under the place somebody named the ground is looked for: the level it is on, not the roofs.
const LEVEL: (f64, f64) = (120.0, 400.0);
/// The room a hero's own body takes up, and what they step over.
const BODY: f64 = 18.0;
const STEPS: f64 = 18.0;
/// Ground that rises more than this in a hero's width isn't level: they would stand on a slope or a kerb.
const LEVEL_WITHIN: f64 = 3.0;
/// Two places nearer than this are the same place.
pub const APART: f64 = 150.0;
/// Clear floor round a hero past this is worth no more.
const PLENTY: f64 = 300.0;

/// What a place has to hold.
#[derive(Debug, Clone)]
pub struct Need {
    /// The hero's height, and how far a camera stands from them.
    pub tall: f64,
    pub far: f64,
    /// Where each part of the performance takes them: points against the place itself, ahead, left and up. The hero goes
    /// from one to the next.
    pub paths: Vec<Vec<V3>>,
}

/// A place for a hero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Home {
    pub feet: V3,
    pub yaw: f64,
    /// Of the places round them a camera could be in, the share that has room and sees all of them.
    pub open: f64,
    /// The same for the third of them in front.
    pub front: f64,
    /// The same where the performance takes them: the ends of its paths, on average. 1 when they go nowhere.
    pub along: f64,
    /// Units of clear, level floor on every side, up to [`PLENTY`].
    pub room: f64,
    /// Whether the performance has the room it needs.
    pub fits: bool,
}

/// The floor under a point, when there is level ground a hero can stand on.
fn floor(s: &Stage, x: f64, y: f64, top: f64, under: f64) -> Option<f64> {
    let h = s.stops.ray([x, y, top], [0.0, 0.0, -1.0], 0.0, under, &|_| true)?;
    let t = s.stops.tris.get(h.tri as usize)?;
    (h.facing > 0.0 && norm(tri_normal(t[0], t[1], t[2]))[2] > 0.97).then_some(top - h.t)
}

/// Whether a hero can go from one place on the floor to the next: nothing at the shin or the chest.
fn passes(s: &Stage, a: V3, b: V3) -> bool {
    let way = sub(b, a);
    let far = dist(a, b);
    far < 1e-6 || [STEPS + 2.0, 55.0].iter().all(|up| s.stops.ray(add(a, [0.0, 0.0, *up]), scale(way, 1.0 / far), 0.0, far + BODY, &|_| true).is_none())
}

/// Whether a hero has room to be here: their own width of level ground, and nothing in it up to their crown.
fn holds(s: &Stage, feet: V3, tall: f64) -> bool {
    let round = |r: f64| (0..8).map(move |k| (f64::from(k) * 45.0).to_radians()).map(move |a| [a.cos() * r, a.sin() * r]);
    let level = round(BODY).all(|[x, y]| floor(s, feet[0] + x, feet[1] + y, feet[2] + STEPS, STEPS * 2.0).is_some_and(|z| (z - feet[2]).abs() <= LEVEL_WITHIN));
    let mid = (STEPS + tall) / 2.0;
    level
        && [STEPS + BODY, mid, tall].iter().all(|up| s.stops.nearest([feet[0], feet[1], feet[2] + up], BODY - 1.0, &|_| true).is_none())
        && walled(s, [feet[0], feet[1], feet[2] + mid], BODY - 1.0).is_none()
}

/// How far the floor goes on, level and with nothing on it, to the nearest side.
fn room(s: &Stage, feet: V3) -> f64 {
    let mut least = PLENTY;
    for k in 0..16 {
        let (dy, dx) = (f64::from(k) * 22.5).to_radians().sin_cos();
        let mut z = feet[2];
        let mut gone = 0.0;
        while gone < least {
            let next = [feet[0] + dx * (gone + 24.0), feet[1] + dy * (gone + 24.0)];
            let here = [feet[0] + dx * gone, feet[1] + dy * gone, z];
            match floor(s, next[0], next[1], z + STEPS, STEPS * 2.0) {
                Some(f) if passes(s, here, [next[0], next[1], f]) => z = f,
                _ => break,
            }
            gone += 24.0;
        }
        least = least.min(gone);
    }
    least
}

/// Whether a camera here has room and sees a hero at `feet`, all of them.
fn sees(s: &Stage, pos: V3, feet: V3, tall: f64) -> bool {
    let to = sub(feet, pos);
    let flat = to[0].hypot(to[1]).max(1e-6);
    let side = [-to[1] / flat * BODY, to[0] / flat * BODY];
    let points = [[0.0, 0.0, 4.0], [0.0, 0.0, tall * 0.5], [0.0, 0.0, tall - 2.0], [side[0], side[1], tall * 0.45], [-side[0], -side[1], tall * 0.45]];
    walled(s, pos, ROOM).is_none()
        && points.iter().all(|p| {
            let (at, far) = (add(feet, *p), dist(pos, add(feet, *p)));
            s.seen.ray(pos, scale(sub(at, pos), 1.0 / far), 1e-3, far - 1.0, &|_| true).is_none()
        })
}

/// The sides round a place a camera sees from, every 15 degrees from +x: of the three heights at each, the share.
fn sides(s: &Stage, feet: V3, n: &Need) -> [f64; 24] {
    let middle = add(feet, [0.0, 0.0, n.tall * 0.5]);
    std::array::from_fn(|b| {
        let (y, x) = (b as f64 * 15.0).to_radians().sin_cos();
        let clear = [0.0f64, 14.0, 28.0].iter().filter(|up| {
            let (z, flat) = up.to_radians().sin_cos();
            sees(s, add(middle, scale([x * flat, y * flat, z], n.far)), feet, n.tall)
        });
        clear.count() as f64 / 3.0
    })
}

/// Whether the performance has room when the hero faces this way: each leg clear, and ground under every point on it
/// that is on the ground.
fn fits(s: &Stage, feet: V3, yaw: f64, n: &Need) -> bool {
    let (sin, cos) = yaw.to_radians().sin_cos();
    let at = |p: &V3| add(feet, [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos, p[2]]);
    n.paths.iter().all(|path| {
        path.iter().all(|p| p[2] > STEPS || floor(s, at(p)[0], at(p)[1], feet[2] + STEPS + p[2].max(0.0), STEPS * 3.0).is_some())
            && path.windows(2).all(|w| passes(s, at(&w[0]), at(&w[1])))
    })
}

/// How open the places are that the performance ends in.
fn along(s: &Stage, feet: V3, yaw: f64, n: &Need) -> f64 {
    let (sin, cos) = yaw.to_radians().sin_cos();
    let ends: Vec<f64> = n
        .paths
        .iter()
        .filter_map(|path| path.last())
        .map(|p| {
            let (x, y) = (feet[0] + p[0] * cos - p[1] * sin, feet[1] + p[0] * sin + p[1] * cos);
            floor(s, x, y, feet[2] + STEPS + p[2].max(0.0), LEVEL.1).map_or(0.0, |z| mean(&sides(s, [x, y, z], n)))
        })
        .collect();
    if ends.is_empty() { 1.0 } else { mean(&ends) }
}

/// The place itself, judged as a found one is.
pub fn judge(s: &Stage, feet: V3, yaw: f64, n: &Need) -> Home {
    let feet = floor(s, feet[0], feet[1], feet[2] + STEPS + 6.0, LEVEL.1).map_or(feet, |z| [feet[0], feet[1], z]);
    let all = sides(s, feet, n);
    Home { feet, yaw, open: mean(&all), front: front(&all, yaw), along: along(s, feet, yaw, n), room: room(s, feet), fits: holds(s, feet, n.tall) && fits(s, feet, yaw, n) }
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len().max(1) as f64
}

/// How open the third of the sides is that a hero facing `yaw` turns their front to.
fn front(all: &[f64; 24], yaw: f64) -> f64 {
    let mid = (yaw / 15.0).round() as i64;
    mean(&(-4..=4).map(|k| all[(mid + k).rem_euclid(24) as usize]).collect::<Vec<_>>())
}

/// What a place is worth. That the performance fits comes first; then how many sides it can be filmed from, the front
/// before the others; then room to spare; and among places as good, the nearest to the one somebody named.
fn worth(h: &Home, near: V3, within: f64) -> f64 {
    f64::from(u8::from(h.fits)) * 2.0 + h.open + 0.5 * h.front + 0.5 * h.along + 0.15 * h.room / PLENTY - 0.1 * dist(h.feet, near) / within
}

/// The best places within `within` units of `near`, on its own level, no two of them the same; none when nobody can stand
/// there at all. The hero keeps facing `yaw` where that serves, and turns by as little as does where it doesn't.
pub fn find(s: &Stage, near: V3, yaw: f64, within: f64, n: &Need, count: usize) -> Vec<Home> {
    let k = (within / STEP).floor() as i64;
    let grid: Vec<(f64, f64)> = (-k..=k).flat_map(|i| (-k..=k).map(move |j| (i as f64 * STEP, j as f64 * STEP))).filter(|(x, y)| x.hypot(*y) <= within).collect();
    let stand: Vec<(V3, f64)> = lint::par::map(&grid, |(x, y)| {
        let (x, y) = (near[0] + x, near[1] + y);
        let feet = [x, y, floor(s, x, y, near[2] + LEVEL.0, LEVEL.0 + LEVEL.1)?];
        holds(s, feet, n.tall).then(|| (feet, room(s, feet)))
    })
    .into_iter()
    .flatten()
    .collect();
    // looking from every side is most of the work: the places with the most floor round them are looked at first, and
    // that many of them that the best can't be missed
    let mut stand = stand;
    stand.sort_by(|a, b| (b.1 - 0.05 * dist(b.0, near)).total_cmp(&(a.1 - 0.05 * dist(a.0, near))));
    stand.truncate(600);
    let mut found: Vec<Home> = lint::par::map(&stand, |&(feet, room)| {
        let all = sides(s, feet, n);
        let turned = |k: i32| yaw + f64::from(if k % 2 == 0 { k / 2 } else { -(k + 1) / 2 }) * 15.0;
        let as_it_is = |yaw: f64| Home { feet, yaw: (yaw + 180.0).rem_euclid(360.0) - 180.0, open: mean(&all), front: front(&all, yaw), along: 1.0, room, fits: fits(s, feet, yaw, n) };
        let mut best = as_it_is(yaw);
        for k in 1..24 {
            if best.fits && best.front >= 0.99 {
                break;
            }
            let h = as_it_is(turned(k));
            if worth(&h, near, within) > worth(&best, near, within) + 0.02 {
                best = h;
            }
        }
        best
    });
    found.sort_by(|a, b| worth(b, near, within).total_cmp(&worth(a, near, within)));
    // where they end up is looked at last, and only for the best of the places to start
    if n.paths.iter().any(|p| !p.is_empty()) {
        found.truncate(80);
        found = lint::par::map(&found, |h| Home { along: along(s, h.feet, h.yaw, n), ..*h });
        found.sort_by(|a, b| worth(b, near, within).total_cmp(&worth(a, near, within)));
    }
    let mut out: Vec<Home> = Vec::new();
    for h in found {
        if out.len() >= count {
            break;
        }
        if out.iter().all(|o| dist(o.feet, h.feet) >= APART) {
            out.push(h);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::block;

    fn yard(more: &[(V3, V3)]) -> Stage {
        let mut t = block([-900.0, -900.0, -20.0], [900.0, 900.0, 0.0]);
        for (lo, hi) in more {
            t.extend(block(*lo, *hi));
        }
        Stage::of(t.clone(), t)
    }
    fn need(paths: Vec<Vec<V3>>) -> Need {
        Need { tall: 80.0, far: 150.0, paths }
    }

    #[test]
    fn a_hero_against_a_wall_is_moved_off_it() {
        // a wall behind them and a kiosk at the elbow
        let s = yard(&[([-60.0, -900.0, 0.0], [-40.0, 900.0, 400.0]), ([-20.0, 40.0, 0.0], [80.0, 140.0, 160.0])]);
        let typed = judge(&s, [0.0; 3], 0.0, &need(vec![]));
        assert!(typed.open < 0.6, "{typed:?}");
        let best = find(&s, [0.0; 3], 0.0, 700.0, &need(vec![]), 3);
        assert_eq!(best.len(), 3);
        for h in &best {
            assert!(h.open > 0.95 && h.fits && h.feet[2].abs() < 1e-6, "{h:?}");
        }
        assert!(best[0].yaw.abs() < 1e-6, "with the front open, they face as they did: {:?}", best[0]);
        assert!(dist(best[0].feet, best[1].feet) >= APART && dist(best[1].feet, best[2].feet) >= APART);
    }

    #[test]
    fn the_performance_is_given_the_room_it_needs() {
        // an alley along y: a dash along x hits its wall, so they are turned down it
        let s = yard(&[([-900.0, -900.0, 0.0], [-170.0, 900.0, 300.0]), ([170.0, -900.0, 0.0], [900.0, 900.0, 300.0])]);
        let dash = vec![vec![[0.0; 3], [250.0, 0.0, 0.0], [420.0, 0.0, 0.0]]];
        assert!(!judge(&s, [0.0; 3], 0.0, &need(dash.clone())).fits);
        let best = find(&s, [0.0; 3], 0.0, 400.0, &need(dash), 1)[0];
        assert!(best.fits && (best.yaw.abs() - 90.0).abs() < 31.0, "{best:?}");
    }

    #[test]
    fn where_the_performance_ends_counts_too() {
        // open on both sides of them, and ahead a yard so narrow that no camera has room in it
        let s = yard(&[([300.0, -60.0, 0.0], [900.0, -40.0, 300.0]), ([300.0, 40.0, 0.0], [900.0, 60.0, 300.0])]);
        let n = need(vec![vec![[0.0; 3], [420.0, 0.0, 0.0]]]);
        let typed = judge(&s, [0.0; 3], 0.0, &n);
        assert!(typed.fits && typed.open > 0.9 && typed.along < 0.5, "{typed:?}");
        let best = find(&s, [0.0; 3], 0.0, 400.0, &n, 1)[0];
        assert!(best.along > 0.9 && best.fits, "{best:?}");
    }

    #[test]
    fn nobody_is_put_on_a_kerb_in_a_wall_or_where_players_cant_go() {
        // half the yard is a step higher, and a block of it is only for players solid
        let mut s = yard(&[([0.0, -900.0, 0.0], [900.0, 900.0, 12.0])]);
        let mut stops = s.walls.tris.clone();
        stops.extend(block([-900.0, -900.0, 0.0], [-300.0, 900.0, 300.0]));
        s.stops = geom::bvh::Bvh::new(stops);
        for h in find(&s, [0.0; 3], 0.0, 800.0, &need(vec![]), 12) {
            assert!(h.feet[0].abs() >= BODY - 1.0, "on the kerb: {h:?}");
            assert!(h.feet[0] > -300.0, "in a wall only players meet: {h:?}");
            assert!((h.feet[2] - if h.feet[0] > 0.0 { 12.0 } else { 0.0 }).abs() < 1e-6, "{h:?}");
        }
        assert!(find(&Stage::of(vec![], vec![]), [0.0; 3], 0.0, 300.0, &need(vec![]), 3).is_empty(), "no floor, no place");
    }
}
