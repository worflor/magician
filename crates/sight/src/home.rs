//! Where a hero should stand to be filmed.
//!
//! A shot is only as good as the place it is taken in: against a wall, or with a kiosk at the elbow, half of the sides a
//! camera could be on are gone before one is chosen. This looks over the floor of a map for places with room: level
//! ground that holds a hero, nothing in the way of where the performance takes them, and as many sides as can be to film
//! them from.

use crate::lens::Camera;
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
    /// The same along where the performance takes them: intermediate stops and ends of its paths, on average. 1 when they go nowhere.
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

/// Whether a hero of height `tall` can go from one place on the floor to the next: nothing from shin to crown.
fn passes(s: &Stage, a: V3, b: V3, tall: f64) -> bool {
    let way = sub(b, a);
    let far = dist(a, b);
    if far < 1e-6 {
        return true;
    }
    let dir = scale(way, 1.0 / far);
    let top = (tall - 4.0).max(STEPS + 2.0);
    let steps = ((top - (STEPS + 2.0)) / 22.0).ceil().max(1.0) as usize;
    (0..=steps).all(|i| {
        let up = STEPS + 2.0 + (top - (STEPS + 2.0)) * (i as f64 / steps as f64);
        s.stops.ray(add(a, [0.0, 0.0, up]), dir, 0.0, far + BODY, &|_| true).is_none()
    })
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
/// Cardinals and diagonals are walked first so a nearby wall tightens the bound early.
fn room(s: &Stage, feet: V3, tall: f64) -> f64 {
    const ORDER: [i32; 16] = [0, 4, 8, 12, 2, 6, 10, 14, 1, 3, 5, 7, 9, 11, 13, 15];
    let mut least = PLENTY;
    for k in ORDER {
        let (dy, dx) = (f64::from(k) * 22.5).to_radians().sin_cos();
        let mut z = feet[2];
        let mut gone = 0.0;
        while gone < least {
            let next = [feet[0] + dx * (gone + 24.0), feet[1] + dy * (gone + 24.0)];
            let here = [feet[0] + dx * gone, feet[1] + dy * gone, z];
            match floor(s, next[0], next[1], z + STEPS, STEPS * 2.0) {
                Some(f) if passes(s, here, [next[0], next[1], f], tall) => z = f,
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

/// Coarse 8-direction visibility probe used to shortlist candidates before full 24-direction scoring.
fn sides_coarse(s: &Stage, feet: V3, n: &Need) -> f64 {
    let middle = add(feet, [0.0, 0.0, n.tall * 0.5]);
    let mut clear = 0usize;
    for b in 0..8 {
        let (y, x) = (b as f64 * 45.0).to_radians().sin_cos();
        for up in [0.0f64, 14.0] {
            let (z, flat) = up.to_radians().sin_cos();
            if sees(s, add(middle, scale([x * flat, y * flat, z], n.far)), feet, n.tall) {
                clear += 1;
            }
        }
    }
    clear as f64 / 16.0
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

/// A clear camera showing a hero standing at `h`, preferring front-quarter views and falling back to any open side.
pub fn view(s: &Stage, h: &Home, n: &Need) -> Camera {
    let middle = add(h.feet, [0.0, 0.0, n.tall * 0.5]);
    let aim = |pos: V3| {
        let d = sub(middle, pos);
        let flat = d[0].hypot(d[1]).max(1e-6);
        Camera::new(pos, (-d[2]).atan2(flat).to_degrees(), d[1].atan2(d[0]).to_degrees())
    };
    // try front-quarter angles first, then work round the compass
    for off in [25.0, -25.0, 0.0, 45.0, -45.0, 75.0, -75.0, 110.0, -110.0, 150.0, -150.0, 180.0] {
        let (y, x) = (h.yaw + off).to_radians().sin_cos();
        for up in [14.0f64, 24.0, 4.0] {
            let (z, flat) = up.to_radians().sin_cos();
            let pos = add(middle, scale([x * flat, y * flat, z], n.far));
            if sees(s, pos, h.feet, n.tall) {
                return aim(pos);
            }
        }
    }
    let (y, x) = (h.yaw + 25.0).to_radians().sin_cos();
    let (z, flat) = 14.0f64.to_radians().sin_cos();
    aim(add(middle, scale([x * flat, y * flat, z], n.far)))
}

/// Whether the performance has room when the hero faces this way: each leg clear up to crown height, and ground under
/// every point on it that stays on the ground (including intermediate points along long legs).
fn fits(s: &Stage, feet: V3, yaw: f64, n: &Need) -> bool {
    let (sin, cos) = yaw.to_radians().sin_cos();
    let at = |p: &V3| add(feet, [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos, p[2]]);
    let on_ground = |q: V3, up: f64| floor(s, q[0], q[1], feet[2] + STEPS + up.max(0.0), STEPS * 3.0).is_some();
    n.paths.iter().all(|path| {
        path.iter().all(|p| p[2] > STEPS || on_ground(at(p), p[2]))
            && path.windows(2).all(|w| {
                let (a, b) = (at(&w[0]), at(&w[1]));
                if !passes(s, a, b, n.tall) {
                    return false;
                }
                if w[0][2] <= STEPS && w[1][2] <= STEPS {
                    let steps = (dist(a, b) / 96.0).floor() as usize;
                    for i in 1..steps {
                        let t = i as f64 / steps as f64;
                        let q = add(a, scale(sub(b, a), t));
                        if !on_ground(q, 0.0) {
                            return false;
                        }
                    }
                }
                true
            })
    })
}

/// How open the places are along where the performance takes the hero: each path is judged by its tightest stop
/// (intermediate points on long legs and its end), averaged across the paths.
fn along(s: &Stage, feet: V3, yaw: f64, n: &Need) -> f64 {
    let (sin, cos) = yaw.to_radians().sin_cos();
    let at = |p: &V3| [feet[0] + p[0] * cos - p[1] * sin, feet[1] + p[0] * sin + p[1] * cos, p[2]];
    let mut path_scores: Vec<f64> = Vec::new();
    for path in &n.paths {
        let mut stops: Vec<V3> = Vec::new();
        if path.len() < 2 {
            if let Some(p) = path.first().filter(|p| p[0].hypot(p[1]) > 24.0) {
                stops.push(at(p));
            }
        } else {
            for w in path.windows(2) {
                let (a, b) = (at(&w[0]), at(&w[1]));
                let d = (b[0] - a[0]).hypot(b[1] - a[1]);
                let segs = (d / 160.0).ceil().max(1.0) as usize;
                for i in 1..=segs {
                    let t = i as f64 / segs as f64;
                    let q = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
                    if stops.last().is_none_or(|prev| (prev[0] - q[0]).hypot(prev[1] - q[1]) > 48.0) {
                        stops.push(q);
                    }
                }
            }
        }
        if !stops.is_empty() {
            let worst = stops
                .iter()
                .map(|p| floor(s, p[0], p[1], feet[2] + STEPS + p[2].max(0.0), LEVEL.1).map_or(0.0, |z| mean(&sides(s, [p[0], p[1], z], n))))
                .fold(f64::INFINITY, f64::min);
            path_scores.push(worst);
        }
    }
    if path_scores.is_empty() { 1.0 } else { mean(&path_scores) }
}

/// The place itself, judged as a found one is.
pub fn judge(s: &Stage, feet: V3, yaw: f64, n: &Need) -> Home {
    let feet = floor(s, feet[0], feet[1], feet[2] + STEPS + 6.0, LEVEL.1).map_or(feet, |z| [feet[0], feet[1], z]);
    let all = sides(s, feet, n);
    Home { feet, yaw, open: mean(&all), front: front(&all, yaw), along: along(s, feet, yaw, n), room: room(s, feet, n.tall), fits: holds(s, feet, n.tall) && fits(s, feet, yaw, n) }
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
/// before the others; then room to spare; staying near the requested level; and among places as good, the nearest to `near`.
fn worth(h: &Home, near: V3, base_z: f64, within: f64) -> f64 {
    let level_drop = ((h.feet[2] - base_z).abs() - 48.0).clamp(0.0, 200.0) / 200.0;
    f64::from(u8::from(h.fits)) * 2.0 + h.open + 0.5 * h.front + 0.5 * h.along + 0.15 * h.room / PLENTY - 0.25 * level_drop - 0.1 * dist(h.feet, near) / within
}

/// The best places within `within` units of `near`, on its own level, no two of them the same; none when nobody can stand
/// there at all. The hero keeps facing `yaw` where that serves, and turns by as little as does where it doesn't.
pub fn find(s: &Stage, near: V3, yaw: f64, within: f64, n: &Need, count: usize) -> Vec<Home> {
    let base_z = floor(s, near[0], near[1], near[2] + STEPS + 6.0, LEVEL.1).unwrap_or(near[2]);
    let k = (within / STEP).floor() as i64;
    let grid: Vec<(f64, f64)> = (-k..=k).flat_map(|i| (-k..=k).map(move |j| (i as f64 * STEP, j as f64 * STEP))).filter(|(x, y)| x.hypot(*y) <= within).collect();
    let stand: Vec<(V3, f64)> = lint::par::map(&grid, |(x, y)| {
        let (x, y) = (near[0] + x, near[1] + y);
        let feet = [x, y, floor(s, x, y, near[2] + LEVEL.0, LEVEL.0 + LEVEL.1)?];
        holds(s, feet, n.tall).then(|| (feet, room(s, feet, n.tall)))
    })
    .into_iter()
    .flatten()
    .collect();
    // Coarse-to-fine visibility pass: shortlist the best spots (and preserve spatial diversity across 144 u buckets)
    // using an 8-direction probe before paying for the full 24x3 camera sweep.
    let mut stand = stand;
    stand.sort_by(|a, b| (b.1 - 0.05 * dist(b.0, near)).total_cmp(&(a.1 - 0.05 * dist(a.0, near))));
    stand.truncate(600);
    let mut coarse: Vec<(V3, f64, f64)> = lint::par::map(&stand, |&(feet, rm)| {
        let open = sides_coarse(s, feet, n);
        let level_drop = ((feet[2] - base_z).abs() - 48.0).clamp(0.0, 200.0) / 200.0;
        let est = open + 0.15 * rm / PLENTY - 0.25 * level_drop - 0.1 * dist(feet, near) / within;
        (feet, rm, est)
    });
    coarse.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut picked: Vec<(V3, f64)> = Vec::new();
    let mut cells: std::collections::HashSet<(i64, i64)> = std::collections::HashSet::new();
    for &(feet, rm, _) in &coarse {
        let cell = ((feet[0] / 144.0).floor() as i64, (feet[1] / 144.0).floor() as i64);
        if picked.len() < 80 || cells.insert(cell) {
            picked.push((feet, rm));
            if picked.len() >= 140 {
                break;
            }
        }
    }
    let mut found: Vec<Home> = lint::par::map(&picked, |&(feet, room)| {
        let all = sides(s, feet, n);
        let turned = |k: i32| yaw + f64::from(if k % 2 == 0 { k / 2 } else { -(k + 1) / 2 }) * 15.0;
        let as_it_is = |yaw: f64| Home { feet, yaw: (yaw + 180.0).rem_euclid(360.0) - 180.0, open: mean(&all), front: front(&all, yaw), along: 1.0, room, fits: fits(s, feet, yaw, n) };
        let mut best = as_it_is(yaw);
        for k in 1..24 {
            if best.fits && best.front >= 0.99 {
                break;
            }
            let h = as_it_is(turned(k));
            if worth(&h, near, base_z, within) > worth(&best, near, base_z, within) + 0.02 {
                best = h;
            }
        }
        best
    });
    found.sort_by(|a, b| worth(b, near, base_z, within).total_cmp(&worth(a, near, base_z, within)));
    // where they travel is looked at last, and only for the best of the places to start
    if n.paths.iter().any(|p| !p.is_empty()) {
        found.truncate(80);
        found = lint::par::map(&found, |h| Home { along: along(s, h.feet, h.yaw, n), ..*h });
        found.sort_by(|a, b| worth(b, near, base_z, within).total_cmp(&worth(a, near, base_z, within)));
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

    #[test]
    fn a_low_overhang_stops_a_tall_hero() {
        // an awning at z 68..88 clears shin (20) and chest (55) but catches a 95-unit hero's head
        let s = yard(&[([100.0, -900.0, 68.0], [160.0, 900.0, 88.0])]);
        let dash = vec![vec![[0.0; 3], [260.0, 0.0, 0.0]]];
        assert!(judge(&s, [0.0; 3], 0.0, &Need { tall: 64.0, far: 150.0, paths: dash.clone() }).fits);
        assert!(!judge(&s, [0.0; 3], 0.0, &Need { tall: 95.0, far: 150.0, paths: dash }).fits);
    }

    #[test]
    fn a_narrow_tunnel_mid_dash_counts_against_along() {
        // open start and open courtyard at x=480, linked by a walled tunnel at x=160..340
        let s = yard(&[([160.0, -70.0, 0.0], [340.0, -45.0, 260.0]), ([160.0, 45.0, 0.0], [340.0, 70.0, 260.0])]);
        let n = need(vec![vec![[0.0; 3], [480.0, 0.0, 0.0]]]);
        let typed = judge(&s, [0.0; 3], 0.0, &n);
        assert!(typed.fits && typed.open > 0.9 && typed.along < 0.75, "tunnel mid-path should lower along: {typed:?}");
    }

    #[test]
    fn a_pit_mid_leg_is_not_passed_over() {
        // two separate slabs with a 200-unit gap between x=150 and x=350
        let mut t = block([-400.0, -400.0, -20.0], [150.0, 400.0, 0.0]);
        t.extend(block([350.0, -400.0, -20.0], [800.0, 400.0, 0.0]));
        let s = Stage::of(t.clone(), t);
        let n = need(vec![vec![[0.0; 3], [450.0, 0.0, 0.0]]]);
        assert!(!judge(&s, [0.0; 3], 0.0, &n).fits, "a ground leg over a gap cannot fit");
    }

    #[test]
    fn an_elevated_deck_stays_on_its_level_when_open() {
        // wide ground at z=0, plus an open deck at z=220 around the named spot
        let mut t = block([-900.0, -900.0, -20.0], [900.0, 900.0, 0.0]);
        t.extend(block([-240.0, -240.0, 200.0], [240.0, 240.0, 220.0]));
        let s = Stage::of(t.clone(), t);
        let best = find(&s, [0.0, 0.0, 220.0], 0.0, 500.0, &need(vec![]), 1)[0];
        assert!((best.feet[2] - 220.0).abs() < 1.0, "expected spot on deck z=220, got {best:?}");
    }
}
