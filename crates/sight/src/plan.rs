//! Shots: what a camera gets of a target over the whole of a shot, and where to put it instead.
//!
//! A place is tried against every sampled moment of the shot, and is worth its worst stretch: a camera that is right
//! until somebody walks in front of it is wrong. Seeing comes first and is a floor; among the places that see, the one
//! that makes the best picture is taken. When no place works for the whole shot, a move is planned through the places
//! that work at each moment (the cheapest path through them, as Oskam et al. and Bonatti et al. weigh one: what is
//! hidden, against how far the camera must travel), smoothed, and looked at again before it is offered.

use crate::lens::{placing, Camera};
use crate::see::{crowded, glance, glimpse, near_wall, walled, Glance, Moment, Picture, Target};
use crate::stage::Stage;
use crate::taste::{judge, would_pick, Parts, Taste};
use geom::v3::{add, dist, dot, len, scale, sub, V3};

/// The picture's shape a shot is judged at, in cells.
const W: usize = 128;
const H: usize = 72;

/// Degrees round the target from one place to the next that is given beside it: less is the same view again.
const APART: f64 = 35.0;
/// A place given beside the best has to make this much of its picture.
const WORTH: f64 = 0.35;

/// Room a camera needs round it.
pub const ROOM: f64 = 10.0;

/// The lines a shot is judged by. They are advice about a picture, not a rule of the game: `docs/reference/camera.md`
/// says what each was set by.
pub mod lines {
    /// Less than this of the target showing is a moment it is hidden.
    pub const HIDDEN: f64 = 0.5;
    /// Hidden for more than this share of a shot is a shot that doesn't show it.
    pub const HIDDEN_FOR: f64 = 0.15;
    /// One thing in front of the subject taking this much of the picture crowds it.
    pub const CROWD: f64 = 0.12;
    /// A subject this many times farther than it has been has got away from the camera.
    pub const AWAY: f64 = 1.8;
    /// A target under this share of the picture is a speck.
    pub const SPECK: f64 = 0.0004;
    /// What a found place has to keep of the target at its worst.
    pub const FOUND: f64 = 0.85;
}

/// One moment of a shot as it was looked at.
#[derive(Debug, Clone)]
pub struct Look {
    /// Seconds into the shot.
    pub t: f64,
    pub camera: Camera,
    pub glance: Glance,
    pub taste: Taste,
    /// What stands in front of the subject, and how much of the picture it takes.
    pub front: Vec<(String, f64)>,
    /// Lens to the target's middle.
    pub far: f64,
    /// Why no camera can stand here.
    pub no_place: Option<String>,
}

/// A shot looked at all the way through.
#[derive(Debug, Clone)]
pub struct Review {
    pub looks: Vec<Look>,
    /// Of the target, over the shot: the average, and the worst moment.
    pub seen: f64,
    pub worst: f64,
    /// The share of the shot in which it is hidden.
    pub hidden_for: f64,
    pub people: f64,
    /// What is wrong, in words, the worst first. Empty: the shot shows what it is of.
    pub wrong: Vec<String>,
}

/// What a shot is taken of, besides the moments.
pub struct Subject<'a> {
    pub target: &'a Target,
    /// The subject's parts, for the picture's own scores.
    pub parts: Parts<'a>,
    pub aspect: f64,
}

pub struct At<'a> {
    pub t: f64,
    pub moment: Moment<'a>,
    /// The target and the parts as they are in this moment's own pose, when the subject has one.
    pub own: Option<(&'a Target, Parts<'a>)>,
}

impl<'a> Subject<'a> {
    pub fn target_at<'b>(&'b self, at: &'b At<'a>) -> &'b Target {
        at.own.as_ref().map_or(self.target, |o| o.0)
    }
    fn parts_at<'b>(&'b self, at: &'b At<'a>) -> &'b Parts<'a> {
        at.own.as_ref().map_or(&self.parts, |o| &o.1)
    }
}

pub fn look(s: &Subject, at: &At, c: &Camera) -> Look {
    let (m, eye) = (&at.moment, c.eye(s.aspect));
    let p = Picture::take(m, &eye, W, H);
    let middle = m.cast.first().map_or(c.pos, |a| a.mark.to_world(s.target_at(at).middle));
    Look {
        t: at.t,
        camera: *c,
        glance: glance(m, s.target_at(at), &eye),
        taste: judge(m, s.parts_at(at), &eye, &p),
        front: p.in_front(m, &eye),
        far: dist(c.pos, middle),
        no_place: walled(m.stage, c.pos, ROOM).or_else(|| crowded(m, c.pos, ROOM)),
    }
}

/// Look at a shot moment by moment. `cameras`: one for each moment.
/// Judge a camera path at every moment `at`, without skipping any cut boundaries.
pub fn review(s: &Subject, at: &[At], cameras: &[Camera]) -> Review {
    review_with_cuts(s, at, cameras, &[])
}

/// Judge a camera path at every moment `at`, ignoring wall-crossing between consecutive frames
/// when `cuts` marks the destination frame index as an intentional camera cut (`cut = true`).
pub fn review_with_cuts(s: &Subject, at: &[At], cameras: &[Camera], cuts: &[usize]) -> Review {
    let pairs: Vec<(&At, &Camera)> = at.iter().zip(cameras).collect();
    let looks: Vec<Look> = lint::par::map(&pairs, |(a, c)| look(s, a, c));
    let n = looks.len().max(1) as f64;
    let mean = |f: &dyn Fn(&Look) -> f64| looks.iter().map(f).sum::<f64>() / n;
    let mut r = Review {
        seen: mean(&|l| l.glance.seen),
        worst: looks.iter().map(|l| l.glance.seen).fold(1.0, f64::min),
        hidden_for: mean(&|l| f64::from(u8::from(l.glance.seen < lines::HIDDEN))),
        people: mean(&|l| l.taste.people),
        wrong: Vec::new(),
        looks: Vec::new(),
    };
    r.wrong = wrong(&s.target.name, &looks, r.hidden_for);
    // two places with room can still have a wall between them, unless the camera intentionally cuts there
    let through = |(idx, w): (usize, &[(&At, &Camera)])| {
        cuts.binary_search(&(idx + 1)).is_err() && crossed(w[0].0.moment.stage, w[0].1.pos, w[1].1.pos)
    };
    if let Some((_, w)) = pairs.windows(2).enumerate().find(|(idx, w)| through((*idx, w))).filter(|_| looks.iter().all(|l| l.no_place.is_none())) {
        r.wrong.insert(0, format!("the camera goes through a wall ({:.1} s in)", w[1].0.t));
    }
    r.looks = looks;
    r
}

fn pc(x: f64) -> String {
    format!("{:.0}%", x * 100.0)
}

/// The stretch of a shot in which something holds, in words.
fn when(looks: &[Look], is: &dyn Fn(&Look) -> bool) -> String {
    let hit: Vec<f64> = looks.iter().filter(|l| is(l)).map(|l| l.t).collect();
    match (hit.first(), hit.last()) {
        _ if hit.len() == looks.len() => "all the way through".into(),
        (Some(a), Some(b)) if b - a > 0.05 => format!("{a:.1} to {b:.1} s in"),
        (Some(a), _) => format!("{a:.1} s in"),
        _ => String::new(),
    }
}

fn wrong(name: &str, looks: &[Look], hidden_for: f64) -> Vec<String> {
    let mut out = Vec::new();
    let total = |pick: &dyn Fn(&Look) -> Vec<(String, f64)>| {
        let mut all: Vec<(String, f64)> = Vec::new();
        for (n, v) in looks.iter().flat_map(pick) {
            match all.iter_mut().find(|a| a.0 == n) {
                Some(a) => a.1 += v,
                None => all.push((n, v)),
            }
        }
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        all
    };
    let stuck = |l: &Look| l.no_place.is_some();
    if let Some(why) = looks.iter().find_map(|l| l.no_place.clone()) {
        out.push(format!("the camera has no room: {why} ({})", when(looks, &stuck)));
    }
    if hidden_for > lines::HIDDEN_FOR {
        let hid = |l: &Look| l.glance.seen < lines::HIDDEN;
        let bad: Vec<&Look> = looks.iter().filter(|l| hid(l)).collect();
        let outside = bad.iter().map(|l| 1.0 - l.glance.framed).sum::<f64>() / bad.len().max(1) as f64;
        let behind = total(&|l| if hid(l) { l.glance.hidden_by.clone() } else { Vec::new() });
        let covered: f64 = behind.iter().map(|b| b.1).sum::<f64>() / bad.len().max(1) as f64;
        let mut why = Vec::new();
        if outside > 0.25 {
            why.push(format!("{} of it is out of the picture", pc(outside)));
        }
        if covered > 0.1 {
            why.push(format!("behind {}", behind.iter().take(2).map(|b| b.0.as_str()).collect::<Vec<_>>().join(" and ")));
        }
        if why.is_empty() {
            why.push("this side of it doesn't show".into());
        }
        out.push(format!("{name} is hidden {} of the shot ({}): {}", pc(hidden_for), when(looks, &hid), why.join(", ")));
    }
    let crowd = |l: &Look| l.front.first().is_some_and(|f| f.1 >= lines::CROWD);
    if looks.iter().any(crowd) {
        let most = looks.iter().filter_map(|l| l.front.first()).max_by(|a, b| a.1.total_cmp(&b.1)).cloned().unwrap_or_default();
        out.push(format!("{} stands in front and fills up to {} of the picture ({})", most.0, pc(most.1), when(looks, &crowd)));
    }
    // only going away counts: one that comes up to the lens grows, which is what such a shot is for
    let (mut near, mut gone) = (f64::MAX, (0.0, 0.0));
    for l in looks {
        near = near.min(l.far);
        if near > 1.0 && l.far > 100.0 && l.far / near > lines::AWAY && l.far > gone.1 {
            gone = (near, l.far);
        }
    }
    if gone.1 > 0.0 {
        out.push(format!("{name} goes from {:.0} to {:.0} units away: it won't stay the size it starts at", gone.0, gone.1));
    }
    let speck = |l: &Look| l.glance.seen >= lines::HIDDEN && l.glance.size < lines::SPECK;
    if looks.iter().filter(|l| speck(l)).count() * 2 > looks.len() {
        out.push(format!("{name} is a speck: under {:.2}% of the picture", lines::SPECK * 100.0));
    }
    out
}

/// What a search may choose from.
#[derive(Debug, Clone)]
pub struct Wish {
    /// How much of the world the picture's height holds, in units: the shot's size. A place that has no room at the
    /// first is looked for at the next.
    pub heights: Vec<f64>,
    /// Bearings allowed, against the way the subject faces: (middle, how far either side).
    pub from: (f64, f64),
    /// Degrees up from level the camera may stand.
    pub up: (f64, f64),
    /// How many places to give back.
    pub count: usize,
    /// Whether the camera may move when no still place sees it all the way through.
    pub moves: bool,
}

impl Default for Wish {
    fn default() -> Wish {
        Wish { heights: vec![110.0], from: (0.0, 180.0), up: (-8.0, 40.0), count: 3, moves: true }
    }
}

/// A place found.
#[derive(Debug, Clone)]
pub struct Found {
    /// One camera for a shot that stands still, one for each moment of a move.
    pub path: Vec<Camera>,
    pub review: Review,
    /// 0 to 1, among the places it was picked from.
    pub lovely: f64,
}

/// The fewest still places that show a target from every side.
#[derive(Debug, Clone, Default)]
pub struct Cover {
    /// The one that shows the most first, then each the one that adds the most to those before it.
    pub found: Vec<Found>,
    /// After each of them, how much of what can be seen of the target has been.
    pub shown: Vec<f64>,
    /// The share of the target no camera round it sees: the inside of a sleeve, the soles of the feet.
    pub never: f64,
}

/// A place that adds less than this isn't worth a picture.
const ADDS: f64 = 0.02;

/// Find the places that together show all of a target there is to see. Each is the one that adds the most to those
/// before it, which comes within a few hundredths of the best there is of as many places (what a place adds only ever
/// falls as others are taken, and for such a sum the greedy way never does worse than 63% of the best). Of those that add
/// about as much, the better picture is taken.
pub fn cover(s: &Subject, at: &[At], w: &Wish) -> Cover {
    let mid: Vec<V3> = at.iter().filter_map(|a| a.moment.cast.first().map(|c| c.mark.to_world(s.target_at(a).middle))).collect();
    if mid.len() != at.len() || at.is_empty() || s.target.points.is_empty() {
        return Cover::default();
    }
    let faces = mean_yaw(at.iter().filter_map(|a| a.moment.cast.first().map(|c| c.mark.yaw)));
    let middle = scale(mid.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / mid.len() as f64);
    let few = thin(at);
    let spots: Vec<Camera> = w.heights.iter().flat_map(|h| places(w, *h, middle, faces)).map(|p| placing(p, middle, spot(p, middle, faces), s.aspect)).collect();
    // what each place shows of every point, on average over the moments
    let views: Vec<Vec<f64>> = lint::par::map(&spots, |c| {
        let mut sum = vec![0.0; s.target.points.len()];
        if walled(at[0].moment.stage, c.pos, ROOM).is_some() || few.iter().any(|&k| crowded(&at[k].moment, c.pos, ROOM).is_some()) {
            return sum;
        }
        for &k in &few {
            let seen = crate::see::shown(&at[k].moment, s.target_at(&at[k]), &c.eye(s.aspect));
            sum.iter_mut().zip(seen).for_each(|(a, b)| *a += b / few.len() as f64);
        }
        sum
    });
    let mut most = vec![0.0f64; s.target.points.len()];
    views.iter().for_each(|v| most.iter_mut().zip(v).for_each(|(a, b)| *a = a.max(*b)));
    let all: f64 = most.iter().sum();
    let mut out = Cover { never: most.iter().filter(|m| **m == 0.0).count() as f64 / most.len() as f64, ..Cover::default() };
    let mut have = vec![0.0f64; most.len()];
    while out.found.len() < w.count && all > 0.0 {
        let gain: Vec<f64> = views.iter().map(|v| v.iter().zip(&have).map(|(v, h)| (v - h).max(0.0)).sum::<f64>() / all).collect();
        let best = gain.iter().fold(0.0, |a: f64, b| a.max(*b));
        if best < ADDS {
            break;
        }
        let mut run: Vec<usize> = (0..spots.len()).filter(|&i| gain[i] >= best * 0.93).collect();
        run.sort_by(|a, b| gain[*b].total_cmp(&gain[*a]).then(a.cmp(b)));
        run.truncate(16);
        let one = Wish { count: 1, ..w.clone() };
        let Some(f) = still(s, at, &few, run.iter().map(|&i| spots[i]).collect(), middle, &one).pop() else { break };
        let i = run.into_iter().find(|&i| f.path.first() == Some(&spots[i])).unwrap_or(0);
        have.iter_mut().zip(&views[i]).for_each(|(a, b)| *a = a.max(*b));
        out.shown.push(have.iter().sum::<f64>() / all);
        out.found.push(f);
    }
    out
}

/// The points a camera may stand round `at`: bearings every 15 degrees and heights every 8.
fn places(w: &Wish, height: f64, at: V3, faces: f64) -> Vec<V3> {
    let mut out = Vec::new();
    {
        let far = height / (2.0 * crate::lens::HALF_HEIGHT);
        for b in 0..24 {
            let off = f64::from(b) * 15.0 - 180.0;
            let turn = (off - w.from.0 + 540.0).rem_euclid(360.0) - 180.0;
            if turn.abs() > w.from.1 + 1e-6 {
                continue;
            }
            let yaw = (faces + off).to_radians();
            let mut up = w.up.0;
            while up <= w.up.1 {
                let (s, c) = up.to_radians().sin_cos();
                out.push(add(at, scale([c * yaw.cos(), c * yaw.sin(), s], far)));
                up += 8.0;
            }
        }
    }
    out
}

/// Where in the picture the target goes: a little off the middle, with the room on the side the subject faces.
fn spot(pos: V3, at: V3, faces: f64) -> (f64, f64) {
    let to = (at[1] - pos[1]).atan2(at[0] - pos[0]).to_degrees();
    // facing right in the picture when the subject's yaw is clockwise of the camera's
    let across = -((faces - to).to_radians().sin());
    (-0.22 * across, 0.0)
}

/// What a place is worth at each moment: how much of the target it sees, 0 where no camera can stand. `every`: how many
/// of the target's points to skip between those looked at.
fn tried(s: &Subject, at: &[&At], c: &Camera, every: usize) -> Vec<f64> {
    let eye = c.eye(s.aspect);
    if at.first().is_none_or(|a| walled(a.moment.stage, c.pos, ROOM).is_some()) {
        return vec![0.0; at.len()];
    }
    at.iter().map(|a| if crowded(&a.moment, c.pos, ROOM).is_some() { 0.0 } else { glimpse(&a.moment, s.target_at(a), &eye, every).0 }).collect()
}

/// Whether a wall stands between two places a camera goes from and to, or at either: a unit past each is looked at too, so
/// a place right on a wall is no way through it.
fn crossed(s: &Stage, a: V3, b: V3) -> bool {
    let far = dist(a, b);
    if far < 1e-6 {
        return false;
    }
    let way = scale(sub(b, a), 1.0 / far);
    s.walls.ray(sub(a, way), way, 0.0, far + 2.0, &|_| true).is_some()
}

/// The worst stretch: the average of the worst fifth of the moments, so one frame can't sink a place and a second can.
fn low(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len().div_ceil(5).max(1).min(v.len().max(1));
    v.iter().take(n).sum::<f64>() / n as f64
}

/// What a typed shot asked for: the bearing it looks from, against the way the subject faces, and how much of the world
/// its picture holds from top to bottom at the target, as it opens.
pub fn asked(s: &Subject, at: &[At], cameras: &[Camera]) -> (f64, f64) {
    let (Some(first), Some(c)) = (at.first(), cameras.first()) else { return (0.0, 110.0) };
    let Some(a) = first.moment.cast.first() else { return (0.0, 110.0) };
    let m = a.mark.to_world(s.target_at(first).middle);
    let bearing = (c.pos[1] - m[1]).atan2(c.pos[0] - m[0]).to_degrees();
    ((bearing - a.mark.yaw + 540.0).rem_euclid(360.0) - 180.0, (dist(c.pos, m) * 2.0 * crate::lens::HALF_HEIGHT).clamp(38.0, 700.0))
}

fn mean_yaw(v: impl Iterator<Item = f64>) -> f64 {
    let (s, c) = v.fold((0.0, 0.0), |a, y| (a.0 + y.to_radians().sin(), a.1 + y.to_radians().cos()));
    s.atan2(c).to_degrees()
}

/// Find places for a shot: still ones first; a move only when no still one keeps the target in sight.
pub fn find(s: &Subject, at: &[At], w: &Wish) -> Vec<Found> {
    let mut best: Vec<Found> = Vec::new();
    // the worst of it, not the average: a dash that ends half out of the picture shows most of them most of the time
    let worth = |f: &[Found]| f.first().map_or((usize::MAX, 0.0), |f| (f.review.wrong.len(), f.review.worst));
    // a still place of any size before a move
    let still = Wish { moves: false, ..w.clone() };
    for (w, h) in w.heights.iter().map(|h| (&still, h)).chain(w.heights.iter().take(usize::from(w.moves)).map(|h| (w, h))) {
        let f = find_at(s, at, w, *h);
        let (a, b) = (worth(&f), worth(&best));
        if best.is_empty() || a.0 < b.0 || a.0 == b.0 && a.1 > b.1 + 0.1 {
            best = f;
        }
        if worth(&best).0 == 0 && worth(&best).1 >= lines::FOUND {
            break;
        }
    }
    best
}

fn find_at(s: &Subject, at: &[At], w: &Wish, height: f64) -> Vec<Found> {
    let mid: Vec<V3> = at.iter().filter_map(|a| a.moment.cast.first().map(|c| c.mark.to_world(s.target_at(a).middle))).collect();
    if mid.len() != at.len() || at.is_empty() {
        return Vec::new();
    }
    let faces = mean_yaw(at.iter().filter_map(|a| a.moment.cast.first().map(|c| c.mark.yaw)));
    let middle = scale(mid.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / mid.len() as f64);
    let spots: Vec<Camera> = places(w, height, middle, faces).into_iter().map(|p| placing(p, middle, spot(p, middle, faces), s.aspect)).collect();
    // a quick look at five moments throws out most places; the ones left are looked at all the way through
    let few = thin(at);
    let quick: Vec<&At> = few.iter().map(|&k| &at[k]).collect();
    let mut order: Vec<(f64, usize)> = lint::par::map(&spots, |c| low(&tried(s, &quick, c, 9))).into_iter().zip(0..).collect();
    let best_first = |a: &(f64, usize), b: &(f64, usize)| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
    order.sort_by(best_first);
    let line = order.first().map_or(0.0, |o| o.0) - 0.15;
    order.retain(|o| o.0 >= line && o.0 > 0.0);
    order.truncate(120);
    let all: Vec<&At> = at.iter().collect();
    let mut order: Vec<(f64, usize)> = lint::par::map(&order, |&(_, i)| (low(&tried(s, &all, &spots[i], 3)), i));
    order.sort_by(best_first);
    let best = order.first().map_or(0.0, |o| o.0);
    // everything that sees about as well as the best is in the running; then it is a question of the picture
    let floor = if best >= lines::FOUND { lines::FOUND } else { best - 0.03 };
    let mut run: Vec<usize> = order.iter().filter(|o| o.0 >= floor && o.0 > 0.0).map(|o| o.1).collect();
    run.truncate(64);
    let mut found = still(s, at, &few, run.iter().map(|&i| spots[i]).collect(), middle, w);
    let works = found.first().is_some_and(|f| f.review.worst >= lines::HIDDEN && f.review.wrong.is_empty());
    if w.moves && !works && at.len() > 2 {
        if let Some(m) = moving(s, at, w, height, &mid) {
            // a move is offered when it sees what no still camera does
            let gain = m.review.seen - found.first().map_or(0.0, |f| f.review.seen);
            let cured = m.review.wrong.len() < found.first().map_or(usize::MAX, |f| f.review.wrong.len());
            if gain > 0.05 || cured && gain > -0.02 {
                found.insert(0, m);
            }
        }
    }
    found.truncate(w.count);
    found
}

/// Five moments that stand for the shot, for the slower look at a picture.
fn thin(at: &[At]) -> Vec<usize> {
    let n = at.len();
    let mut v: Vec<usize> = (0..5).map(|k| k * (n - 1) / 4).collect();
    v.dedup();
    v
}

/// The best still places round `middle` of those in the running, no two alike.
fn still(s: &Subject, at: &[At], few: &[usize], run: Vec<Camera>, middle: V3, w: &Wish) -> Vec<Found> {
    let scored: Vec<(Camera, Taste, f64)> = lint::par::map(&run, |c| {
        let eye = c.eye(s.aspect);
        let mut sum = Taste::default();
        let mut crowd = 0.0f64;
        for &k in few {
            let m = &at[k].moment;
            let p = Picture::take(m, &eye, 80, 45);
            let t = judge(m, s.parts_at(&at[k]), &eye, &p);
            sum.people += t.people;
            sum.face += t.face;
            sum.outline += t.outline;
            sum.headroom += t.headroom;
            sum.lead += t.lead;
            sum.level += t.level;
            sum.tall += t.tall;
            sum.alone += t.alone;
            crowd = crowd.max(p.in_front(m, &eye).first().map_or(0.0, |f| f.1));
        }
        let n = few.len() as f64;
        (*c, Taste { people: sum.people / n, face: sum.face / n, outline: sum.outline / n, headroom: sum.headroom / n, lead: sum.lead / n, level: sum.level / n, tall: sum.tall / n, alone: sum.alone / n }, crowd)
    });
    if scored.is_empty() {
        return Vec::new();
    }
    let among = scored.iter().map(|x| x.1.people).sum::<f64>() / scored.len() as f64;
    let mut rank: Vec<(f64, f64, Camera)> = scored
        .iter()
        .map(|(c, t, crowd)| {
            let lovely = t.lovely(among);
            // a crowded picture is a seeing fault, so it goes behind every clear one
            (if *crowd >= lines::CROWD { lovely - 1.0 } else { lovely }, lovely, *c)
        })
        .collect();
    rank.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Found> = Vec::new();
    // (where even the best is crowded, all of them are said)
    let least = rank.first().map(|r| r.0).filter(|best| *best > 0.0).map_or(f64::MIN, |best| best * WORTH);
    let alike = |a: V3, b: V3| {
        let (a, b) = (sub(a, middle), sub(b, middle));
        dot(a, b) > len(a) * len(b) * APART.to_radians().cos()
    };
    for (worth, lovely, c) in rank {
        if out.len() >= w.count || worth < least {
            break;
        }
        if out.iter().any(|f| f.path.first().is_some_and(|p| alike(p.pos, c.pos))) {
            continue;
        }
        let review = review(s, at, &vec![c; at.len()]);
        out.push(Found { path: vec![c], review, lovely });
    }
    // a place that turned out wrong in the close look goes behind one that didn't
    out.sort_by_key(|f| (f.review.wrong.len(), f.review.worst < 0.7));
    out
}

/// Units a second a planned camera moves for choice: a brisk dolly. Past half as much again it never cuts across.
pub const SPEED: f64 = 160.0;

/// How far a camera that goes along with a subject may be from where it would be, as a share of how far off it stands.
const LAG: f64 = 0.3;

/// How gently a camera goes along with its subject, in seconds, the gentlest first: the first that isn't left behind is it.
const EASES: [f64; 10] = [0.9, 0.7, 0.5, 0.42, 0.35, 0.3, 0.25, 0.2, 0.16, 0.12];

/// What the loveliest picture is worth to a move against the plainest, at one moment. Losing sight of a tenth of the
/// target costs as much, so a move goes where the picture is better and never gives up seeing for it.
const LIKES: f64 = 0.4;

/// How lovely the picture is from each place of the grid at each moment, 0 to 1. Five moments are looked at and the ones
/// between go from one to the next: a place goes along with the subject, so its picture changes slowly. A place that
/// sees too little to be chosen is not looked at.
fn liked(s: &Subject, at: &[At], cameras: &[Vec<Camera>], seen: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let few = thin(at);
    let ask: Vec<(usize, usize)> = few.iter().flat_map(|&k| (0..seen[k].len()).filter(move |&j| seen[k][j] >= lines::HIDDEN).map(move |j| (k, j))).collect();
    let tastes: Vec<Taste> = lint::par::map(&ask, |&(k, j)| {
        let (m, eye) = (&at[k].moment, cameras[k][j].eye(s.aspect));
        judge(m, s.parts_at(&at[k]), &eye, &Picture::take(m, &eye, 80, 45))
    });
    let among = tastes.iter().map(|t| t.people).sum::<f64>() / tastes.len().max(1) as f64;
    let mut looked = vec![vec![0.0; seen[0].len()]; at.len()];
    for (&(k, j), t) in ask.iter().zip(&tastes) {
        looked[k][j] = t.lovely(among);
    }
    (0..at.len())
        .map(|k| {
            let (a, b) = (few.iter().rev().find(|f| **f <= k).copied().unwrap_or(k), few.iter().find(|f| **f >= k).copied().unwrap_or(k));
            let u = if a == b { 0.0 } else { (at[k].t - at[a].t) / (at[b].t - at[a].t).max(1e-6) };
            looked[a].iter().zip(&looked[b]).map(|(x, y)| x * (1.0 - u) + y * u).collect()
        })
        .collect()
}

/// A move: the cheapest path through each moment's places that no wall stands across.
fn moving(s: &Subject, at: &[At], w: &Wish, height: f64, mid: &[V3]) -> Option<Found> {
    let yaws: Vec<f64> = at.iter().filter_map(|a| a.moment.cast.first().map(|c| c.mark.yaw)).collect();
    // the camera goes with the subject's travel, not its every step or turn
    let faces = mean_yaw(yaws.iter().copied());
    let times: Vec<f64> = at.iter().map(|a| a.t).collect();
    // as gently as it can without being left behind: who bursts forward is past a camera that eases into it
    let far = height / (2.0 * crate::lens::HALF_HEIGHT);
    let behind = |p: &[V3]| p.iter().zip(mid).map(|(p, m)| dist(*p, *m)).fold(0.0, f64::max);
    let (ease, goes) = EASES.map(|wide| (wide, glide(mid, &times, wide))).into_iter().find(|(_, p)| behind(p) <= far * LAG).unwrap_or((0.0, mid.to_vec()));
    // the room in the picture is on the side the subject faces by then
    let ways: Vec<V3> = yaws.iter().map(|y| [y.to_radians().cos(), y.to_radians().sin(), 0.0]).collect();
    let facing: Vec<f64> = smooth(&ways, &times, 0.5).iter().map(|v| v[1].atan2(v[0]).to_degrees()).collect();
    let grid: Vec<V3> = places(w, height, [0.0; 3], faces);
    let steps: Vec<usize> = (0..at.len()).collect();
    let stands = |k: usize, g: V3| {
        let p = add(goes[k], g);
        placing(p, mid[k], spot(p, mid[k], facing[k]), s.aspect)
    };
    let cameras: Vec<Vec<Camera>> = steps.iter().map(|&k| grid.iter().map(|g| stands(k, *g)).collect()).collect();
    let layers: Vec<Vec<f64>> = lint::par::map(&steps, |&k| cameras[k].iter().map(|c| tried(s, &[&at[k]], c, 6)[0]).collect());
    let lovely = liked(s, at, &cameras, &layers);
    let costs = |k: usize, j: usize| {
        let v = layers[k][j];
        (if v <= 0.0 { 6.0 } else { (1.0 - v) * 4.0 }) + (1.0 - lovely[k][j]) * LIKES
    };
    let mut cost: Vec<f64> = (0..grid.len()).map(|j| costs(0, j)).collect();
    let mut from: Vec<Vec<usize>> = Vec::new();
    for k in 1..layers.len() {
        let dt = (times[k] - times[k - 1]).max(1e-3);
        let mut next = vec![f64::MAX; grid.len()];
        let mut back = vec![0; grid.len()];
        for (j, g) in grid.iter().enumerate() {
            for (i, h) in grid.iter().enumerate() {
                let (to, was) = (add(goes[k], *g), add(goes[k - 1], *h));
                let v = dist(to, was) / dt;
                if v > SPEED * 1.5 && i != j {
                    continue;
                }
                let c = cost[i] + (v / SPEED).powi(2) * 0.6 * dt.min(1.0);
                if c < next[j] && !crossed(at[k].moment.stage, was, to) {
                    (next[j], back[j]) = (c, i);
                }
            }
            next[j] += costs(k, j);
        }
        cost = next;
        from.push(back);
    }
    let mut at_end = (0..grid.len()).min_by(|a, b| cost[*a].total_cmp(&cost[*b]))?;
    let mut way = vec![at_end];
    for back in from.iter().rev() {
        at_end = back[at_end];
        way.push(at_end);
    }
    way.reverse();
    let rough: Vec<V3> = way.iter().map(|i| grid[*i]).collect();
    let mut best: Option<Found> = None;
    // the smoothest path that still sees: round it less until it does. Only the way round the subject is rounded, or the
    // rounding would leave the camera behind again
    for wide in [0.9, 0.5, 0.25] {
        let pos = with_room(at, &rough, &goes, stiff(&times, wide));
        let aim = if ease > 0.0 { glide(mid, &times, wide.min(0.35).min(ease)) } else { mid.to_vec() };
        let path: Vec<Camera> = pos.iter().zip(&aim).zip(&facing).map(|((p, a), f)| placing(*p, *a, spot(*p, *a, *f), s.aspect)).collect();
        let r = review(s, at, &path);
        let good = r.wrong.is_empty();
        if best.as_ref().is_none_or(|b| r.seen > b.review.seen + 0.02 || good && !b.review.wrong.is_empty()) {
            let taste = r.looks.iter().map(|l| l.taste.lovely(r.people)).sum::<f64>() / r.looks.len().max(1) as f64;
            best = Some(Found { path, review: r, lovely: taste });
        }
        if good {
            break;
        }
    }
    best
}

/// The path nearest to `p` that jerks least. It keeps as much of what changes slowly as [`smooth`] with the same `wide`, and
/// lets less of what changes fast through, so a camera can follow as close and ride softer. It may swing a little past a
/// sudden stop, which a camera's place can and a direction can't.
fn glide(p: &[V3], t: &[f64], wide: f64) -> Vec<V3> {
    calmest(p, &vec![1.0; p.len()], stiff(t, wide))
}

/// What a jerk costs against being off, for a path to be as smooth as one averaged with a bell `wide` seconds across: a
/// movement both halve is what they are matched by.
fn stiff(t: &[f64], wide: f64) -> f64 {
    let long = t.first().zip(t.last()).map_or(0.0, |(a, b)| b - a);
    let step = (long / t.len().saturating_sub(1).max(1) as f64).max(1e-3);
    (wide / step / (2.0 * 2f64.ln()).sqrt()).powi(6)
}

/// The way round a subject, smoothed and put where they go by then, and kept off walls and people: where it comes too near
/// one it is wanted further off, more each time, and the whole path is smoothed again with that.
fn with_room(at: &[At], round: &[V3], goes: &[V3], stiff: f64) -> Vec<V3> {
    let (mut want, mut weight) = (round.to_vec(), vec![1.0; round.len()]);
    for again in 0.. {
        let pos: Vec<V3> = calmest(&want, &weight, stiff).iter().zip(goes).map(|(p, g)| add(*p, *g)).collect();
        let mut near = false;
        for (k, p) in pos.iter().enumerate() {
            let m = &at[k].moment;
            let wall = near_wall(m.stage, *p, ROOM);
            let who = m.cast.iter().filter_map(|a| a.body.mesh.nearest(a.mark.to_body(*p), ROOM, &|_| true).map(|n| (a.mark.to_world(n.1), n.2)));
            if let Some((q, d)) = wall.into_iter().chain(who).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|n| n.1 > 1e-6) {
                near = true;
                want[k] = sub(add(q, scale(sub(*p, q), ROOM * 1.2 / d)), goes[k]);
                weight[k] *= 3.0;
            }
        }
        if !near || again == 6 {
            return pos;
        }
    }
    unreachable!("the loop ends by itself")
}

/// Of all paths, the one with the least of `weight` times the square of how far it is from `p` and `stiff` times the square
/// of its jerk. Only neighbours up to three moments apart have to do with each other, so it is solved in one pass there and
/// one back.
fn calmest(p: &[V3], weight: &[f64], stiff: f64) -> Vec<V3> {
    let n = p.len();
    if n < 4 {
        return p.to_vec();
    }
    // the diagonal and the three beside it
    let mut a: Vec<[f64; 4]> = weight.iter().map(|w| [*w, 0.0, 0.0, 0.0]).collect();
    let jerk = [-1.0, 3.0, -3.0, 1.0];
    for k in 0..n - 3 {
        for i in 0..4 {
            for j in 0..=i {
                a[k + i][i - j] += stiff * jerk[i] * jerk[j];
            }
        }
    }
    let mut x: Vec<V3> = p.iter().zip(weight).map(|(p, w)| scale(*p, *w)).collect();
    for i in 0..n {
        for b in (1..=3.min(i)).rev() {
            let known: f64 = (b + 1..=3.min(i)).map(|c| a[i][c] * a[i - b][c - b] * a[i - c][0]).sum();
            a[i][b] = (a[i][b] - known) / a[i - b][0];
        }
        for b in 1..=3.min(i) {
            a[i][0] -= a[i][b] * a[i][b] * a[i - b][0];
            x[i] = sub(x[i], scale(x[i - b], a[i][b]));
        }
    }
    for i in (0..n).rev() {
        x[i] = scale(x[i], 1.0 / a[i][0]);
        for b in 1..=3.min(n - 1 - i) {
            x[i] = sub(x[i], scale(x[i + b], a[i + b][b]));
        }
    }
    x
}

/// A path averaged over time with a bell `wide` seconds across. Past its ends it is taken to go on as it was going
/// (each side mirrored through its end), so the first and last moments stay where they are.
fn smooth(p: &[V3], t: &[f64], wide: f64) -> Vec<V3> {
    let n = p.len();
    if n < 3 {
        return p.to_vec();
    }
    let step = ((t[n - 1] - t[0]) / (n - 1) as f64).max(1e-3);
    let reach = (wide * 2.5 / step).ceil() as i64;
    let last = n as i64 - 1;
    let past = |k: i64| {
        let on = |k: i64| p[k.clamp(0, last) as usize];
        match k {
            k if k < 0 => add(scale(p[0], 2.0), scale(on(-k), -1.0)),
            k if k > last => add(scale(on(last), 2.0), scale(on(2 * last - k), -1.0)),
            k => on(k),
        }
    };
    (0..n as i64)
        .map(|i| {
            let (mut sum, mut all) = ([0.0; 3], 0.0);
            for k in -reach..=reach {
                let w = (-(k as f64 * step / wide).powi(2) / 2.0).exp();
                sum = add(sum, scale(past(i + k), w));
                all += w;
            }
            scale(sum, 1.0 / all)
        })
        .collect()
}

/// How a found place compares with the typed one, as people would choose.
pub fn picked_over(found: &Review, typed: &Review) -> f64 {
    would_pick(found.people, typed.people)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{block, Body, Mark, Surface};
    use crate::see::Actor;

    const WIDE: f64 = 16.0 / 9.0;
    fn man() -> Body {
        let mut t = block([-8.0, -10.0, 0.0], [8.0, 10.0, 72.0]);
        t.extend(block([14.0, -5.0, 42.0], [20.0, 5.0, 52.0]));
        let s = (0..t.len()).map(|i| u32::from(i >= 12)).collect();
        Body::of(t, s, vec![Surface { mesh: "body".into(), material: "cloth".into(), two_sided: false }, Surface { mesh: "held".into(), material: "gem".into(), two_sided: false }])
    }
    fn gem(b: &Body) -> Target {
        Target::new("gem", b, &|i| b.surface[i] == 1).unwrap()
    }
    /// The hero at the origin facing +x; the other walks from `a` to `b` over `secs`.
    fn walk<'a>(s: &'a Stage, b: &'a Body, from: V3, to: V3, secs: f64) -> Vec<At<'a>> {
        (0..13)
            .map(|k| {
                let u = f64::from(k) / 12.0;
                let feet = add(scale(from, 1.0 - u), scale(to, u));
                At {
                    own: None,
                    t: u * secs,
                    moment: Moment { stage: s, cast: vec![Actor { name: "Hero", body: b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }, Actor { name: "Dummy", body: b, mark: Mark { feet, yaw: 90.0 } }] },
                }
            })
            .collect()
    }

    #[test]
    fn a_shot_somebody_walks_into_is_sent_back_with_who_and_when() {
        let (b, s) = (man(), Stage::bare(0.0));
        let (t, w) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        // the dummy steps in between the lens and the gem
        let at = walk(&s, &b, [70.0, -40.0, 0.0], [70.0, 0.0, 0.0], 3.0);
        let c = Camera::looking_at([120.0, 0.0, 56.0], [17.0, 0.0, 47.0]);
        let r = review(&me, &at, &vec![c; at.len()]);
        assert!(r.looks[0].glance.seen > 0.99 && r.worst < 0.05, "{} {}", r.looks[0].glance.seen, r.worst);
        assert!(r.wrong.iter().any(|w| w.starts_with("gem is hidden") && w.contains("behind Dummy")), "{:?}", r.wrong);
        assert!(r.wrong.iter().any(|w| w.starts_with("Dummy stands in front")), "{:?}", r.wrong);
        // and the place found instead shows it from the first moment to the last
        let f = find(&me, &at, &Wish { heights: vec![100.0], ..Wish::default() });
        assert!(!f.is_empty() && f[0].path.len() == 1, "a still place exists");
        assert!(f[0].review.worst > 0.8 && f[0].review.wrong.is_empty(), "{:?} {}", f[0].review.wrong, f[0].review.worst);
    }

    #[test]
    fn a_handful_of_places_shows_all_of_somebody_and_one_all_of_a_thing_on_their_front() {
        let (b, s) = (man(), Stage::bare(0.0));
        let (gem, whole) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let of = |t: &'static str| if t == "gem" { &gem } else { &whole };
        let ask = |t: &'static str, w: &Wish, at: &[At]| cover(&Subject { target: of(t), parts: Parts { body: &whole, face: None, eyes: None }, aspect: WIDE }, at, w);
        // nobody else near
        let at = walk(&s, &b, [-9000.0, 0.0, 0.0], [-9000.0, 0.0, 0.0], 1.0);
        let w = Wish { heights: vec![110.0], count: 8, ..Wish::default() };
        let c = ask("whole", &w, &at);
        assert!((2..=6).contains(&c.found.len()) && *c.shown.last().unwrap() > 0.95, "{} places show {:?}", c.found.len(), c.shown);
        assert!(c.shown.windows(2).all(|s| s[1] - s[0] >= ADDS) && c.never > 0.0, "the soles of his feet: {}", c.never);
        // the same number of the best single places shows less of him: they are the best for being alike
        let same = Subject { target: &whole, parts: Parts { body: &whole, face: None, eyes: None }, aspect: WIDE };
        let shows = |all: &[Found]| {
            let seen: Vec<Vec<f64>> = all.iter().map(|f| crate::see::shown(&at[0].moment, &whole, &f.path[0].eye(WIDE))).collect();
            (0..whole.points.len()).map(|i| seen.iter().map(|v| v[i]).fold(0.0, f64::max)).sum::<f64>()
        };
        let singles = find(&same, &at, &Wish { count: c.found.len(), moves: false, ..w.clone() });
        assert!(shows(&c.found) > shows(&singles), "{} against {}", shows(&c.found), shows(&singles));
        // (what is on one side of him needs hardly more than one)
        let g = ask("gem", &w, &at);
        assert!(g.found.len() <= 3 && g.shown[0] > 0.5, "{:?}", g.shown);
        // a wall behind him: nobody stands in it to see his back, and what can't be seen is said
        let wall = vec![[[-12.0, 300.0, -10.0], [-12.0, -300.0, -10.0], [-12.0, 300.0, 300.0]], [[-12.0, 300.0, 300.0], [-12.0, -300.0, -10.0], [-12.0, -300.0, 300.0]]];
        let s = Stage::of(wall.clone(), wall);
        let up_against = ask("whole", &w, &walk(&s, &b, [9000.0, 0.0, 0.0], [9000.0, 0.0, 0.0], 1.0));
        assert!(up_against.never > c.never + 0.1 && up_against.found.iter().all(|f| f.path[0].pos[0] > -12.0), "{}", up_against.never);
        assert_eq!(ask("whole", &Wish { count: 1, ..w }, &at).found.len(), 1);
    }

    #[test]
    fn a_shot_that_shows_it_is_left_alone() {
        let (b, s) = (man(), Stage::bare(0.0));
        let (t, w) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        let at = walk(&s, &b, [-90.0, -160.0, 0.0], [-90.0, 100.0, 0.0], 3.0);
        let c = Camera::looking_at([90.0, 30.0, 60.0], [10.0, 0.0, 47.0]);
        let r = review(&me, &at, &vec![c; at.len()]);
        assert!(r.wrong.is_empty() && r.seen > 0.95, "{:?}", r.wrong);
    }

    #[test]
    fn a_speck_and_a_camera_with_no_room_are_sent_back() {
        let wall = vec![[[60.0, 300.0, -10.0], [60.0, -300.0, -10.0], [60.0, 300.0, 300.0]], [[60.0, 300.0, 300.0], [60.0, -300.0, -10.0], [60.0, -300.0, 300.0]]];
        let (b, s) = (man(), Stage::of(wall.clone(), wall));
        let (t, w) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        let at = walk(&s, &b, [-90.0, -160.0, 0.0], [-90.0, 100.0, 0.0], 3.0);
        let says = |from: V3| {
            let c = Camera::looking_at(from, [17.0, 0.0, 47.0]);
            review(&me, &at, &vec![c; at.len()]).wrong.join("; ")
        };
        assert_eq!(says([45.0, 30.0, 50.0]), "");
        // six units off the wall: nothing in the way, and no place for a camera
        assert_ne!(says([54.0, 30.0, 50.0]), "");
        assert!(says([40.0, 900.0, 50.0]).contains("speck"), "{}", says([40.0, 900.0, 50.0]));
    }

    #[test]
    fn a_still_of_a_dash_holds_where_it_ends() {
        let (b, s) = (man(), Stage::bare(0.0));
        let w = Target::whole("Hero", &b).unwrap();
        let me = Subject { target: &w, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        // they stand for most of it, then come at the camera, and stop so near that their feet are out of the picture
        let at: Vec<At> = (0..61)
            .map(|k| {
                let u = ((f64::from(k) - 54.0) / 3.0).clamp(0.0, 1.0);
                At { own: None, t: f64::from(k) * 0.2, moment: Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [u * 54.0, 0.0, 0.0], yaw: 0.0 } }] } }
            })
            .collect();
        let of = |heights: Vec<f64>| find(&me, &at, &Wish { heights, from: (0.0, 2.0), moves: false, ..Wish::default() }).remove(0).review;
        let near = of(vec![130.0]);
        assert!(near.seen > lines::FOUND && near.worst < lines::FOUND && near.wrong.is_empty(), "good most of the time: {} {} {:?}", near.seen, near.worst, near.wrong);
        assert!(of(vec![130.0, 260.0]).worst >= lines::FOUND, "so a bigger picture is taken, though they are smaller in it");
    }

    #[test]
    fn a_subject_that_runs_off_is_found_out_and_followed() {
        let (b, s) = (man(), Stage::bare(0.0));
        let (t, w) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        let at: Vec<At> = (0..17)
            .map(|k| {
                let u = f64::from(k) / 16.0;
                At { own: None, t: u * 4.0, moment: Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [u * 420.0, 0.0, 0.0], yaw: 0.0 } }] } }
            })
            .collect();
        let c = Camera::looking_at([60.0, 60.0, 60.0], [17.0, 0.0, 47.0]);
        let r = review(&me, &at, &vec![c; at.len()]);
        assert!(r.wrong.iter().any(|w| w.contains("units away")), "{:?}", r.wrong);
        assert!(r.hidden_for > 0.4);
        let f = find(&me, &at, &Wish { heights: vec![90.0], ..Wish::default() });
        assert_eq!(f[0].path.len(), at.len(), "only a move keeps up");
        assert!(f[0].review.worst > 0.8, "{} {:?} {:?}", f[0].review.worst, f[0].review.wrong, f[0].review.looks.iter().map(|l| (l.glance.clone(), l.camera)).collect::<Vec<_>>());
        // no lurch: the camera's speed is the subject's, near enough, and it never jumps
        for k in 1..at.len() {
            let v = dist(f[0].path[k].pos, f[0].path[k - 1].pos) / (at[k].t - at[k - 1].t);
            assert!(v < 160.0, "{v:.0} units/s at {k}");
        }
    }

    #[test]
    fn a_camera_walks_round_and_never_leaps() {
        // an alley open to both sides, and a screen that closes one side and the other by turns, twice a second
        let mut walls = block([-60.0, -300.0, 0.0], [-45.0, 300.0, 300.0]);
        walls.extend(block([45.0, -300.0, 0.0], [60.0, 300.0, 300.0]));
        let (b, s) = (man(), Stage::of(walls.clone(), walls));
        let screen = block([-44.0, 30.0, 0.0], [44.0, 34.0, 200.0]);
        let of = vec![0; screen.len()];
        let screen = Body::of(screen, of, vec![Surface { mesh: "screen".into(), material: "cloth".into(), two_sided: false }]);
        let (t, w) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        let at: Vec<At> = (0..33)
            .map(|k| {
                let side = Mark { feet: [0.0; 3], yaw: f64::from(k / 4 % 2) * 180.0 };
                let cast = vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }, Actor { name: "Screen", body: &screen, mark: side }];
                At { own: None, t: f64::from(k) / 8.0, moment: Moment { stage: &s, cast } }
            })
            .collect();
        let f = moving(&me, &at, &Wish { heights: vec![90.0], up: (0.0, 8.0), ..Wish::default() }, 90.0, &vec![[0.0, 0.0, 47.0]; at.len()]).expect("a move");
        let fast = (1..at.len()).map(|k| dist(f.path[k].pos, f.path[k - 1].pos) * 8.0).fold(0.0, f64::max);
        assert!(fast < 250.0, "{fast:.0} units/s");
    }

    #[test]
    fn a_camera_that_goes_through_a_wall_is_sent_back() {
        // a wall too thin for any moment to be near it
        let wall = vec![[[60.0, 300.0, -10.0], [60.0, -300.0, -10.0], [60.0, 300.0, 300.0]], [[60.0, 300.0, 300.0], [60.0, -300.0, -10.0], [60.0, -300.0, 300.0]]];
        let (b, s) = (man(), Stage::of(Vec::new(), wall));
        let (t, w) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        let at = walk(&s, &b, [-90.0, -160.0, 0.0], [-90.0, 100.0, 0.0], 2.4);
        let says = |step: f64| {
            let path: Vec<Camera> = (0..at.len()).map(|k| Camera::looking_at([100.0 - step * f64::from(u8::from(k > 5)), 40.0, 50.0], [17.0, 0.0, 47.0])).collect();
            review(&me, &at, &path).wrong.join("; ")
        };
        assert_eq!(says(0.0), "");
        assert_eq!(says(55.0), "the camera goes through a wall (1.2 s in)");
        assert!(!review_with_cuts(&me, &at, &[Camera::looking_at([200.0, 120.0, 50.0], [0.0, 0.0, 40.0]), Camera::looking_at([200.0, -120.0, 50.0], [0.0, 0.0, 40.0])], &[1]).wrong.iter().any(|w| w.contains("goes through a wall")));
    }

    #[test]
    fn a_move_goes_round_no_wall_it_would_have_to_go_through() {
        // two fences run out from the hero's sides, thin and high: every way round to the back goes through one
        let fence = |x0: f64, x1: f64| vec![[[x0, 0.0, -10.0], [x1, 0.0, -10.0], [x0, 0.0, 400.0]], [[x1, 0.0, -10.0], [x1, 0.0, 400.0], [x0, 0.0, 400.0]]];
        let mut walls = fence(25.0, 400.0);
        walls.extend(fence(-400.0, -25.0));
        let (b, s) = (man(), Stage::of(Vec::new(), walls));
        let whole = Target::whole("Hero", &b).unwrap();
        let screen = block([-300.0, 20.0, 0.0], [300.0, 24.0, 300.0]);
        let of = vec![0; screen.len()];
        let screen = Body::of(screen, of, vec![Surface { mesh: "screen".into(), material: "cloth".into(), two_sided: false }]);
        let me = Subject { target: &whole, parts: Parts { body: &whole, face: None, eyes: None }, aspect: WIDE };
        // the screen shuts one side for the first half and the other for the second
        let at: Vec<At> = (0..21)
            .map(|k| {
                let side = Mark { feet: [0.0; 3], yaw: f64::from(k / 11) * 180.0 };
                let cast = vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }, Actor { name: "Screen", body: &screen, mark: side }];
                At { own: None, t: f64::from(k) / 5.0, moment: Moment { stage: &s, cast } }
            })
            .collect();
        let f = moving(&me, &at, &Wish { heights: vec![110.0], up: (0.0, 8.0), ..Wish::default() }, 110.0, &vec![whole.middle; at.len()]).expect("a move");
        for k in 1..at.len() {
            assert!(!crossed(&s, f.path[k - 1].pos, f.path[k].pos), "through a fence at {k}: {:?} to {:?}", f.path[k - 1].pos, f.path[k].pos);
        }
    }

    #[test]
    fn a_calm_path_is_the_least_there_is_and_follows_what_is_steady() {
        let wobbly: Vec<V3> = (0..40).map(f64::from).map(|k| [k * 3.0 + (k * 2.1).sin() * 4.0, (k * 0.2).sin() * 60.0, if k > 20.0 { 50.0 } else { 0.0 }]).collect();
        let t: Vec<f64> = (0..40).map(|k| f64::from(k) * 0.1).collect();
        let weight: Vec<f64> = (0..40).map(|k| 1.0 + f64::from(k % 3)).collect();
        let jerk = |p: &[V3]| p.windows(4).map(|q| (0..3).map(|i| (q[3][i] - 3.0 * q[2][i] + 3.0 * q[1][i] - q[0][i]).powi(2)).sum::<f64>()).sum::<f64>();
        for hard in [0.5, 300.0, 1e6] {
            let costs = |p: &[V3]| p.iter().zip(&wobbly).zip(&weight).map(|((a, b), w)| w * dist(*a, *b).powi(2)).sum::<f64>() + hard * jerk(p);
            let calm = calmest(&wobbly, &weight, hard);
            let least = costs(&calm);
            for k in 0..40 {
                for (axis, by) in [(0, 0.01), (1, -0.01), (2, 0.01)] {
                    let mut other = calm.clone();
                    other[k][axis] += by;
                    assert!(costs(&other) > least, "moment {k} is better elsewhere");
                }
            }
        }
        // at the same width it is calmer than a bell, and no further from the path
        let off = |p: &[V3]| p.iter().zip(&wobbly).map(|(a, b)| dist(*a, *b)).fold(0.0, f64::max);
        let (calm, bell) = (glide(&wobbly, &t, 0.25), smooth(&wobbly, &t, 0.25));
        assert!(jerk(&calm) < jerk(&bell) && off(&calm) < off(&bell) * 1.1, "{} {} / {} {}", jerk(&calm), jerk(&bell), off(&calm), off(&bell));
        // who speeds up steadily is followed to the letter, ends and all
        let steady: Vec<V3> = t.iter().map(|t| [t * t * 90.0, t * 40.0, 7.0]).collect();
        assert!(glide(&steady, &t, 0.9).iter().zip(&steady).all(|(a, b)| dist(*a, *b) < 1e-4));
        assert_eq!((glide(&steady[..3], &t[..3], 0.9), glide(&[], &[], 0.9)), (steady[..3].to_vec(), vec![]));
    }

    #[test]
    fn a_smoothed_path_is_pushed_off_a_wall_it_would_come_too_near() {
        // the way goes round the corner of a house, and rounding it off cuts the corner
        let (b, s) = (man(), Stage::of(Vec::new(), block([60.0, 60.0, -10.0], [300.0, 300.0, 300.0])));
        let at: Vec<At> = (0..33).map(|k| At { own: None, t: f64::from(k) / 10.0, moment: Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] } }).collect();
        let round: Vec<V3> = (0..33).map(|k| if k < 16 { [46.0 + f64::from(16 - k) * 8.0, 46.0, 50.0] } else { [46.0, 46.0 + f64::from(k - 16) * 8.0, 50.0] }).collect();
        let (goes, t) = (vec![[0.0; 3]; 33], at.iter().map(|a| a.t).collect::<Vec<_>>());
        let near = |p: &[V3]| p.iter().filter_map(|p| s.walls.nearest(*p, 300.0, &|_| true)).map(|n| n.2).fold(300.0, f64::min);
        assert!(near(&glide(&round, &t, 0.5)) < ROOM);
        assert!(near(&with_room(&at, &round, &goes, stiff(&t, 0.5))) >= ROOM);
    }

    #[test]
    fn the_room_in_a_moving_picture_turns_with_the_subject() {
        let (b, s) = (man(), Stage::bare(0.0));
        let whole = Target::whole("Hero", &b).unwrap();
        let me = Subject { target: &whole, parts: Parts { body: &whole, face: None, eyes: None }, aspect: WIDE };
        // out for two seconds, and back
        let at: Vec<At> = (0..21)
            .map(|k| {
                let back = k > 10;
                let x = if back { f64::from(20 - k) * 30.0 } else { f64::from(k) * 30.0 };
                At { own: None, t: f64::from(k) / 5.0, moment: Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [x, 0.0, 0.0], yaw: if back { 180.0 } else { 0.0 } } }] } }
            })
            .collect();
        let mid: Vec<V3> = at.iter().map(|a| a.moment.cast[0].mark.to_world(whole.middle)).collect();
        let f = moving(&me, &at, &Wish { heights: vec![160.0], from: (90.0, 20.0), up: (0.0, 8.0), ..Wish::default() }, 160.0, &mid).expect("a move");
        // degrees the subject stands to the left of the picture's middle
        let left = |k: usize| {
            let (c, m) = (&f.path[k], mid[k]);
            ((m[1] - c.pos[1]).atan2(m[0] - c.pos[0]).to_degrees() - c.yaw + 540.0).rem_euclid(360.0) - 180.0
        };
        // seen from the subject's left, the way out goes to the left of the picture and the way back to the right
        assert!(left(3) < -2.0 && left(17) > 2.0, "{:.1} {:.1}", left(3), left(17));
    }

    #[test]
    fn a_subject_that_bursts_forward_doesn_t_leave_the_camera_behind() {
        let (b, s) = (man(), Stage::bare(0.0));
        let t = gem(&b);
        let w = Target::whole("Hero", &b).unwrap();
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        // stands, covers 300 units in under half a second, and stands again
        let at: Vec<At> = (0..16)
            .map(|k| {
                let x = (f64::from(k) - 6.0).clamp(0.0, 2.0) * 150.0;
                At { own: None, t: f64::from(k) / 5.0, moment: Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [x, 0.0, 0.0], yaw: 0.0 } }] } }
            })
            .collect();
        let f = find(&me, &at, &Wish { heights: vec![75.0], ..Wish::default() });
        assert!(f[0].path.len() > 1 && f[0].review.worst > 0.8 && f[0].review.wrong.is_empty(), "{} {:?}", f[0].review.worst, f[0].review.wrong);
    }

    #[test]
    fn places_given_together_are_other_views_and_worth_giving() {
        let (b, s) = (man(), Stage::bare(0.0));
        let whole = Target::whole("Hero", &b).unwrap();
        let me = Subject { target: &whole, parts: Parts { body: &whole, face: None, eyes: None }, aspect: WIDE };
        let at = [At { own: None, t: 0.0, moment: Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] } }];
        for height in [60.0, 110.0, 400.0] {
            let f = find(&me, &at, &Wish { heights: vec![height], count: 4, ..Wish::default() });
            assert!(f.len() > 1, "{height}: a body in the open has more than one good side");
            let way = |f: &Found| sub(f.path[0].pos, whole.middle);
            for (i, a) in f.iter().enumerate() {
                assert!(a.lovely >= f[0].lovely * WORTH, "{} beside {}", a.lovely, f[0].lovely);
                for b in &f[..i] {
                    let apart = (dot(way(a), way(b)) / (len(way(a)) * len(way(b)))).clamp(-1.0, 1.0).acos().to_degrees();
                    assert!(apart >= APART - 1e-6, "{height}: {apart:.0} degrees apart");
                }
            }
        }
    }

    #[test]
    fn a_place_that_can_t_be_stood_in_is_never_found() {
        let b = man();
        // walls on three sides, close: only the front is open
        let mut solid = block([-200.0, 25.0, 0.0], [300.0, 60.0, 200.0]);
        solid.extend(block([-200.0, -60.0, 0.0], [300.0, -25.0, 200.0]));
        solid.extend(block([-60.0, -60.0, 0.0], [-25.0, 60.0, 200.0]));
        let s = Stage::of(solid.clone(), solid);
        let (t, w) = (gem(&b), Target::whole("Hero", &b).unwrap());
        let me = Subject { target: &t, parts: Parts { body: &w, face: None, eyes: None }, aspect: WIDE };
        let at = [At { own: None, t: 0.0, moment: Moment { stage: &s, cast: vec![Actor { name: "Hero", body: &b, mark: Mark { feet: [0.0; 3], yaw: 0.0 } }] } }];
        for f in find(&me, &at, &Wish { heights: vec![110.0], count: 6, ..Wish::default() }) {
            assert!(f.path[0].pos[1].abs() < 25.0 && f.path[0].pos[0] > 0.0, "{:?}", f.path[0].pos);
        }
    }
}
