//! Can the hero still be shot where the game's own hero can? The hitbox half of `headless check`.
//!
//! At set moments of the scene both runs cast the same grid of rays at the first hero through the server's own physics
//! (`headless::scan`), so the two answers are compared ray for ray. A ray that hits one and misses the other is a shot
//! that lands on a different hero. Nothing here is a judgement: the server is exact (the same scene gives the same
//! answer twice, ray for ray), so any difference is the mod's, and the only question is where it came from.
//!
//! A mod's animations move its hitboxes, under the same clip names as the game's, so a difference alone doesn't say
//! what caused it. When there is one, the mod's paks are run once more without the clips the game ships itself:
//!
//! - **What differs with the game's own animations playing** is a hero that was built differently: another hitbox set,
//!   size or bounds. It is a change.
//! - **What differs only with the mod's clips in** is the mod's animation, which is what the mod is. It is told, with
//!   its numbers, and not judged: whether that animation is fair is not for a ray to say.

#![cfg_attr(not(windows), allow(dead_code))]

use headless::scan;
use mesh::glb::Json;
use std::collections::{BTreeMap, BTreeSet};

/// A difference in distance that is the arithmetic's: a tenth of a unit, a fortieth of a finger's width.
const SAME: f64 = 0.1;

/// One scan of the first hero.
#[derive(Debug, Clone, Default)]
pub struct Shot {
    pub cue: String,
    /// Ticks after the cue.
    pub after: i64,
    /// What its animation graph was playing then.
    pub pose: String,
    pub origin: [f64; 3],
    /// The box round the hero, from its origin: the engine looks for hitboxes only along rays that cross it. None in a
    /// record that doesn't say.
    pub bounds: Option<[[f64; 3]; 2]>,
    pub step: f64,
    /// Hits where the scan's own reach ends: there may be more of the hero than it saw.
    pub rim: usize,
    /// For each ray that hit: its view and place in it, the box (the bone it follows and its hit group), and how far
    /// along.
    pub hits: BTreeMap<(String, u32), (String, f64)>,
    /// The rays that only skim what they hit (`headless::scan`).
    pub skims: BTreeSet<(String, u32)>,
    /// What the model calls each box.
    pub called: BTreeMap<String, String>,
}

/// Read a `scan` line of the record. `None` when it isn't one.
pub fn read(j: &Json) -> Option<Shot> {
    j.get("scan")?;
    let names: Vec<&str> = j.get("names")?.arr().iter().filter_map(Json::str).collect();
    let boxes: Vec<&str> = j.get("boxes")?.arr().iter().filter_map(Json::str).collect();
    let mut origin = [0.0; 3];
    for (o, v) in origin.iter_mut().zip(j.get("origin")?.arr()) {
        *o = v.num()?;
    }
    let Json::Obj(views) = j.get("views")? else { return None };
    let corner = |side: &Json| -> Option<[f64; 3]> { side.arr().iter().map(Json::num).collect::<Option<Vec<f64>>>()?.try_into().ok() };
    let bounds = match j.get("bounds").map(Json::arr) {
        None => None,
        Some([least, most]) => Some([corner(least)?, corner(most)?]),
        Some(_) => return None,
    };
    let mut shot = Shot { origin, bounds, step: j.get("step")?.num()?, rim: j.get("rim").and_then(Json::num).unwrap_or(0.0) as usize, ..Shot::default() };
    for (b, n) in boxes.iter().zip(&names) {
        shot.called.entry(b.to_string()).or_insert_with(|| n.to_string());
    }
    for (view, text) in views {
        for hit in text.str()?.split_whitespace() {
            let mut n = hit.split(':').map(str::parse::<u32>);
            let (Some(Ok(ray)), Some(Ok(name)), Some(Ok(distance))) = (n.next(), n.next(), n.next()) else { return None };
            shot.hits.insert((view.clone(), ray), ((*boxes.get(name as usize)?).to_string(), f64::from(distance) / 100.0));
            if n.next().is_some() {
                shot.skims.insert((view.clone(), ray));
            }
        }
    }
    Some(shot)
}

/// Does a ray of a view cross the box round the hero? A ray that doesn't is never looked along, whatever the hitboxes
/// are.
fn crosses(s: &Shot, view: &str, place: u32) -> bool {
    let Some(bounds) = s.bounds else { return true };
    let Some(v) = scan::VIEWS.iter().find(|v| v.name == view) else { return false };
    let (from, to) = scan::ray([0.0; 3], v, place as usize, s.step as f32);
    let (mut near, mut far) = (0f64, 1f64);
    for a in 0..3 {
        let (from, along) = (f64::from(from[a]), f64::from(to[a]) - f64::from(from[a]));
        if along == 0.0 {
            if from < bounds[0][a] || from > bounds[1][a] {
                return false;
            }
            continue;
        }
        let (t0, t1) = ((bounds[0][a] - from) / along, (bounds[1][a] - from) / along);
        near = near.max(t0.min(t1));
        far = far.min(t0.max(t1));
    }
    near <= far
}

/// How one scan differs from the game's own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Difference {
    pub rays: usize,
    /// Shots that hit the game's hero and miss the mod's, and the other way about.
    pub lost: usize,
    pub gained: usize,
    /// Shots that hit both, but another box, or the same box nearer or further.
    pub boxed: usize,
    pub moved: usize,
    pub furthest: f64,
    /// How much higher the hit area sits than the game's, seen from the four sides: the average height of the rays that
    /// hit, mod's less the game's.
    pub rise: f64,
    /// Boxes, of those the rays met, that only one of the heroes has.
    pub missing: BTreeSet<String>,
    pub extra: BTreeSet<String>,
    /// The boxes whose shots changed, most shots first.
    pub where_: Vec<(String, usize)>,
    /// The furthest a side of the box round the hero is from the game's own.
    pub bounds: f64,
    /// How far apart the two heroes stood. The rays go where the hero is, so this is told apart from its shape.
    pub shifted: f64,
    /// Hits at the end of the scan's reach, in either.
    pub rim: usize,
    /// The lowest any hitbox is, as a height from the hero's feet, in the game's own and with the mod. None when no ray
    /// from below met one in both.
    pub low: Option<(f64, f64)>,
}

impl Difference {
    pub fn any(&self) -> bool {
        self.lost + self.gained + self.boxed + self.moved > 0 || self.shifted > SAME
    }
}

/// The lowest point of any box that the rays both runs can see reach, from the feet up: what a ray from below meets
/// first.
fn low(s: &Shot, seen: impl Fn(&(String, u32)) -> bool) -> Option<f64> {
    s.hits.iter().filter(|(k, _)| k.0 == "+z" && seen(k)).map(|(_, (_, d))| d - f64::from(scan::REACH - scan::MIDDLE)).reduce(f64::min)
}

pub fn compare(own: &Shot, with: &Shot) -> Difference {
    // only rays both heroes' boxes let through can be compared; the boxes are told of by themselves
    let both = |k: &(String, u32)| crosses(own, &k.0, k.1) && crosses(with, &k.0, k.1);
    // a ray that skims what either run hit says nothing: a box that did move is met square by others
    let skimmed = |k: &(String, u32)| own.skims.contains(k) || with.skims.contains(k);
    let shifted = own.origin.iter().zip(&with.origin).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
    let sides = |s: &Shot| s.bounds.map(|b| b.concat());
    let bounds = sides(own).zip(sides(with)).map_or(0.0, |(a, b)| a.iter().zip(&b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max));
    let mut d = Difference { bounds, rays: own.hits.keys().filter(|k| both(k)).count(), low: low(own, both).zip(low(with, both)), shifted, rim: own.rim.max(with.rim), ..Difference::default() };
    let mut changed: BTreeMap<String, usize> = BTreeMap::new();
    let mut note = |n: &str| *changed.entry(n.to_string()).or_default() += 1;
    for (ray, (name, at)) in own.hits.iter().filter(|(k, _)| both(k) && !skimmed(k)) {
        match with.hits.get(ray) {
            None => {
                d.lost += 1;
                note(name);
            }
            Some((other, _)) if other != name => {
                d.boxed += 1;
                note(name);
            }
            Some((_, there)) if (there - at).abs() > SAME => {
                d.moved += 1;
                d.furthest = d.furthest.max((there - at).abs());
                note(name);
            }
            Some(_) => {}
        }
    }
    for (ray, (name, _)) in with.hits.iter().filter(|(k, _)| both(k) && !skimmed(k)) {
        if !own.hits.contains_key(ray) {
            d.gained += 1;
            note(name);
        }
    }
    let height = |s: &Shot| {
        let zs: Vec<f64> = s
            .hits
            .keys()
            .filter(|k| both(k) && !skimmed(k) && matches!(k.0.as_str(), "+x" | "-x" | "+y" | "-y"))
            .filter_map(|(view, place)| scan::VIEWS.iter().find(|v| v.name == view.as_str()).map(|v| f64::from(scan::ray([0.0; 3], v, *place as usize, s.step as f32).0[2])))
            .collect();
        (!zs.is_empty()).then(|| zs.iter().sum::<f64>() / zs.len() as f64)
    };
    d.rise = height(with).zip(height(own)).map_or(0.0, |(w, o)| w - o);
    let boxes = |s: &Shot| s.hits.values().map(|h| h.0.clone()).collect::<BTreeSet<String>>();
    let (a, b) = (boxes(own), boxes(with));
    // a box by the model's own name, and by what it is as well where two that differ share one
    let all: BTreeMap<&String, &String> = with.called.iter().chain(&own.called).collect();
    let called = |b: &String| match all.get(b) {
        Some(n) if all.values().filter(|x| x == &n).count() > 1 => format!("{n} ({b})"),
        Some(n) => n.to_string(),
        None => b.clone(),
    };
    (d.missing, d.extra) = (a.difference(&b).map(called).collect(), b.difference(&a).map(called).collect());
    let mut most: Vec<(String, usize)> = changed.iter().map(|(b, n)| (called(b), *n)).collect();
    most.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
    d.where_ = most;
    d
}

/// Boxes that only one of the heroes has: met at most moments of one's scene, and at none of the other's. No animation
/// takes a box off a hero or puts one on, so this is the model's doing whatever clips played.
pub fn only_one_has(own: &[Shot], with: &[Shot]) -> (BTreeSet<String>, BTreeSet<String>) {
    let met = |shots: &[Shot]| {
        let mut m: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for s in shots {
            for b in s.hits.values().map(|h| &h.0).collect::<BTreeSet<_>>() {
                m.entry(b.clone()).or_insert_with(|| (0, s.called.get(b).unwrap_or(b).clone())).0 += 1;
            }
        }
        m
    };
    let (a, b) = (met(own), met(with));
    let less = |x: &BTreeMap<String, (usize, String)>, n: usize, y: &BTreeMap<String, (usize, String)>| x.iter().filter(|(k, v)| v.0 * 2 > n && !y.contains_key(*k)).map(|(_, v)| v.1.clone()).collect();
    (less(&a, own.len(), &b), less(&b, with.len(), &a))
}

/// A moment of the scene, compared.
#[derive(Debug, Clone)]
pub struct Moment {
    pub cue: String,
    pub after: i64,
    /// What played there was the game's own animation: the same clips, or a run with the mod's clips left out.
    pub games_own: bool,
    pub found: Difference,
    /// The game's own scene doesn't repeat itself here.
    pub chance: bool,
}

impl Moment {
    /// A change that is the mod's and not its animation's.
    pub fn changed(&self) -> bool {
        self.games_own && !self.chance && self.found.any()
    }
}

/// Every moment both records have a scan of, in the game's order. A moment only one has is no comparison.
pub fn moments(own: &[Shot], with: &[Shot]) -> Vec<Moment> {
    own.iter()
        .filter_map(|a| {
            let b = with.iter().find(|b| b.cue == a.cue && b.after == a.after)?;
            Some(Moment { cue: a.cue.clone(), after: a.after, games_own: a.pose == b.pose, found: compare(a, b), chance: false })
        })
        .collect()
}

/// Take out what the game's own scene doesn't repeat, given it played again.
pub fn settle(found: &mut [Moment], again: &[Moment]) {
    for f in found {
        f.chance = again.iter().any(|a| a.cue == f.cue && a.after == f.after && a.found.any());
    }
}

fn boxes(list: &[(String, usize)]) -> String {
    list.iter().take(3).map(|(n, c)| format!("{n} ({c})")).collect::<Vec<_>>().join(", ")
}

/// What to say of a moment that differs.
pub fn say(m: &Moment) -> String {
    let d = &m.found;
    let mut parts = Vec::new();
    for (n, what) in [(d.lost, "shots that hit the game's hero miss"), (d.gained, "hit where the game's hero isn't"), (d.boxed, "hit another box"), (d.moved, "hit nearer or further")] {
        if n > 0 {
            parts.push(format!("{n} {what}"));
        }
    }
    if d.furthest > 0.0 {
        parts.push(format!("furthest by {:.1} units", d.furthest));
    }
    if d.shifted > SAME {
        parts.push(format!("standing {:.1} units away", d.shifted));
    }
    if d.rise.abs() >= 0.5 {
        parts.push(format!("the hit area {:.1} units {}", d.rise.abs(), if d.rise > 0.0 { "higher" } else { "lower" }));
    }
    for (set, what) in [(&d.missing, "no"), (&d.extra, "an extra")] {
        for n in set {
            parts.push(format!("{what} {n}"));
        }
    }
    // a box that reaches under the feet where the game's doesn't is in the ground
    if let Some((own, with)) = d.low.filter(|(own, with)| *with < own - 1.0 && *with < -1.0) {
        parts.push(format!("the lowest box {:.1} units under the feet, where the game's is at {own:+.1}", -with));
    }
    format!("{} +{}: {} of {} rays ({})", m.cue, m.after, parts.join(", "), d.rays, boxes(&d.where_))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mesh::glb::parse_json;

    fn shot(cue: &str, pose: &str, hits: &str) -> Shot {
        let j = parse_json(&format!("{{\"scan\":\"h\",\"origin\":[1,2,3],\"step\":2,\"names\":[\"head\",\"foot\"],\"boxes\":[\"skull group 1\",\"toe group 7\"],\"views\":{{\"+x\":\"{hits}\",\"+z\":\"5:1:19400\"}}}}")).unwrap();
        Shot { cue: cue.into(), pose: pose.into(), ..read(&j).unwrap() }
    }

    #[test]
    fn a_hit_area_that_moved_up_says_so() {
        let z = |place| f64::from(scan::ray([0.0; 3], &scan::VIEWS[0], place, 2.0).0[2]);
        let (low, high) = (1, (2..100_000).find(|&p| z(p) > z(1) + 4.0).unwrap());
        let (a, b) = (shot("shoot", "p", &format!("{low}:0:10000")), shot("shoot", "p", &format!("{high}:0:10000")));
        let d = compare(&a, &b);
        assert!((d.rise - (z(high) - z(low))).abs() < 1e-6 && compare(&b, &a).rise < 0.0 && compare(&a, &a).rise == 0.0, "{}", d.rise);
        assert!(say(&moments(&[a], &[b])[0]).contains("higher"));
    }

    #[test]
    fn a_shot_that_lands_differently_is_counted_by_what_changed() {
        let a = shot("shoot", "p", "1:0:10000 2:0:10000 3:0:10000 4:1:10000");
        let b = shot("shoot", "p", "1:0:10005 2:0:10300 3:1:10000 6:1:10000");
        let d = compare(&a, &b);
        assert_eq!((d.lost, d.gained, d.boxed, d.moved), (1, 1, 1, 1), "a twentieth of a unit is nothing");
        assert!((d.furthest - 3.0).abs() < 1e-9 && d.where_[0] == ("foot".into(), 2));
        assert_eq!((d.low, d.bounds), (Some((-2.0, -2.0)), 0.0));
        assert!(!compare(&a, &a).any() && compare(&a, &a).rays == 5);
        let m = &moments(&[a], &[b])[0];
        assert!(m.changed() && say(m).starts_with("shoot +0: 1 shots that hit the game's hero miss, 1 hit where"), "{}", say(m));
    }

    #[test]
    fn a_box_only_one_hero_has_is_the_models_doing_whatever_played() {
        // other clips in every moment, so nothing else could be laid to the model
        let own = [shot("rest", "p", "1:0:10000"), shot("shoot", "p", "1:0:10000"), shot("jump", "p", "2:1:10000")];
        let gone = [shot("rest", "q", "1:1:10000"), shot("shoot", "q", "9:1:9000"), shot("jump", "q", "2:1:10000")];
        assert!(moments(&own, &gone).iter().all(|m| !m.changed()));
        let of = |b: &str| BTreeSet::from([b.to_string()]);
        assert_eq!(only_one_has(&own, &gone), (of("head"), BTreeSet::new()));
        assert_eq!(only_one_has(&gone, &own), (BTreeSet::new(), of("head")));
        // hidden at some moments, or met only once in the whole scene, is not gone
        assert_eq!(only_one_has(&own, &own[..2]), Default::default());
        assert_eq!(only_one_has(&[own[2].clone(), own[0].clone(), own[2].clone()], &[own[2].clone()]), Default::default());
    }

    #[test]
    fn a_ray_that_only_skims_a_box_decides_nothing() {
        // the shin in front is skimmed in one run and missed by a hair in the other, which hits the one behind
        let a = shot("shoot", "p", "1:0:10000:1 2:0:10000 3:0:10000:1");
        assert!(!compare(&a, &shot("shoot", "p", "1:1:14000 2:0:10000")).any());
        assert!(!compare(&shot("shoot", "p", "1:1:14000 2:0:10000"), &a).any());
        // the engine can answer with a skim over a solid hit in front of it
        assert!(!compare(&shot("shoot", "p", "1:1:14000:1 2:0:10000"), &shot("shoot", "p", "1:0:10000 2:0:10000")).any());
        assert!(compare(&a, &shot("shoot", "p", "1:0:10000:1 2:0:10300")).any());
    }

    #[test]
    fn a_box_is_its_bone_and_hit_group_whatever_it_is_called() {
        let made = |names: &str, boxes: &str, hits: &str| read(&parse_json(&format!("{{\"scan\":\"h\",\"origin\":[0,0,0],\"step\":2,\"names\":[{names}],\"boxes\":[{boxes}],\"views\":{{\"+x\":\"{hits}\"}}}}")).unwrap()).unwrap();
        // two boxes of one name, which a compiler numbered
        let own = made("\"bench\",\"bench\"", "\"seat group 3\",\"seat group 3\"", "1:0:100 2:1:200");
        let numbered = made("\"bench\",\"bench1\"", "\"seat group 3\",\"seat group 3\"", "1:0:100 2:1:200");
        assert!(!compare(&own, &numbered).any());
        // the same box under the same name, that no longer counts as the head
        let head = made("\"head\"", "\"skull group 1\"", "1:0:100");
        let chest = made("\"head\"", "\"skull group 2\"", "1:0:100");
        let m = &moments(&[head], &[chest])[0];
        assert!(m.changed() && say(m).contains("no head (skull group 1), an extra head (skull group 2)"), "{}", say(m));
    }

    #[test]
    fn a_mods_own_animation_is_not_a_change_and_what_the_game_does_not_repeat_is_chance() {
        let a = shot("melee", "p", "1:0:10000");
        let other = shot("melee", "q", "2:0:10000");
        let mut m = moments(std::slice::from_ref(&a), &[other]);
        assert!(m[0].found.any() && !m[0].changed());
        let moved = shot("melee", "p", "2:0:10000");
        m = moments(std::slice::from_ref(&a), std::slice::from_ref(&moved));
        assert!(m[0].changed());
        settle(&mut m, &moments(std::slice::from_ref(&a), &[moved]));
        assert!(!m[0].changed() && m[0].chance);
        settle(&mut m, &moments(std::slice::from_ref(&a), std::slice::from_ref(&a)));
        assert!(m[0].changed());
    }

    #[test]
    fn a_line_that_is_no_scan_is_none_and_a_broken_one_is_too() {
        assert!(read(&parse_json("{\"tick\":1}").unwrap()).is_none());
        // level, 59 up and 41 to the side
        let mut wide = shot("shoot", "p", "7119:0:10000");
        wide.bounds = Some([[-60.0, -60.0, -20.0], [60.0, 60.0, 130.0]]);
        let mut narrow = shot("shoot", "p", "");
        narrow.bounds = Some([[-20.0, -20.0, 0.0], [20.0, 20.0, 100.0]]);
        let d = compare(&wide, &narrow);
        assert!(d.lost == 0 && d.rays == 0 && d.bounds == 40.0, "a ray that only one box lets through says nothing of the hitboxes: {d:?}");
        // a record that says nothing of the box, and a hero no ray from below met: no numbers of either
        narrow.bounds = None;
        narrow.hits.clear();
        let d = compare(&wide, &narrow);
        assert!(d.bounds == 0.0 && d.low.is_none(), "{d:?}");
        let m = &moments(std::slice::from_ref(&wide), std::slice::from_ref(&narrow))[0];
        assert!(!say(m).contains("lowest box"), "{}", say(m));
        for bad in ["{\"scan\":\"h\"}", "{\"scan\":\"h\",\"origin\":[1,2,3],\"names\":[],\"boxes\":[],\"views\":{\"+x\":\"1:0:5\"}}"] {
            assert!(read(&parse_json(bad).unwrap()).is_none(), "{bad}");
        }
    }
}
