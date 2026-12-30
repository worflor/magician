//! `magician sight`: what a take's cameras will see, worked out from the map, the posed heroes and where they stood
//! (the `sight` crate), and where to stand instead. `magician camera` (cinema/look.py) reads the take and writes the
//! question; this answers it. The question and the answer are JSON (docs/reference/camera.md has both).

use crate::cli::Stop;
use crate::gamefiles::GameFiles;
use geom::v3::{dist, dot, sub, Aabb, V3};
use grade::json::{self, Obj};
use mesh::glb::{parse_json, Json};
use sight::body::{self, Body, Mark, Skin, Stand};
use sight::film::{self, Clock, Close, Dark, Flaw, Pass, Placed, Reel};
use sight::home::{self, Home};
use sight::lens::Camera;
use sight::live::{self, cuet::DirectorialMode};
use sight::plan::{self, At, Found, Review, Subject, Wish};
use sight::player::{self, Rig, View};
use sight::see::{Actor, Moment, Picture, Target, Thing};
use sight::stage::{self, Stage};
use sight::taste::Parts;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub const SCHEMA: &str = "magician.sight/1";

/// How far round a shot the map is read, and its passers-by are looked at, in units.
const REACH: f64 = 1400.0;

/// The part of the map a shot plays in: round its subject and its cameras, wherever else in the match the others are.
fn ground(m: &Moments) -> Aabb {
    let mut b = Aabb::empty();
    m.cast.iter().filter_map(|marks| *marks.first()?).for_each(|s| b.grow(s.feet));
    m.cameras.iter().flatten().for_each(|c| b.grow(c.pos));
    Aabb { min: b.min.map(|v| v - REACH), max: b.max.map(|v| v + REACH) }
}

/// Leave out of each moment whoever is too far from its line of sight to be in the way: a match has twelve heroes, and
/// ten of them are somewhere else.
fn leave_out_the_far(m: &mut Moments) {
    for (i, marks) in m.cast.iter_mut().enumerate() {
        let Some(me) = marks.first().copied().flatten() else { continue };
        let a = me.feet;
        let along = m.cameras.as_ref().and_then(|c| c.get(i)).map_or([0.0; 3], |c| sub(c.pos, a));
        for other in marks.iter_mut().skip(1) {
            let far = other.is_some_and(|o| {
                let to = sub(o.feet, a);
                let k = (dot(to, along) / dot(along, along).max(1e-9)).clamp(0.0, 1.0);
                dist(to, along.map(|v| v * k)) > REACH
            });
            if far {
                *other = None;
            }
        }
    }
}

fn at<'a>(j: &'a Json, k: &str) -> &'a [Json] {
    j.get(k).map(Json::arr).unwrap_or(&[])
}
fn word<'a>(j: &'a Json, k: &str) -> Option<&'a str> {
    j.get(k).and_then(Json::str)
}
fn nums(j: &Json) -> Vec<f64> {
    j.arr().iter().filter_map(Json::num).filter(|x| x.is_finite()).collect()
}

struct Member {
    name: String,
    /// The compiled model, or the hero (as `magician heroes` names one) whose model it is.
    model: String,
    hero: String,
    clip: String,
    seconds: f64,
    /// The question named the clip: that is the pose they want.
    told: bool,
    /// Which side this member is on, when the take knows it.
    team: Option<String>,
}

/// How many moments of each of a standing hero's clips a shot goes through.
const SWAYS: usize = 4;
/// A hero's look up or down is told apart in steps of so many degrees: each is a body to make.
const LOOK: f64 = 5.0;

struct Moments {
    t: Vec<f64>,
    cameras: Option<Vec<Camera>>,
    /// Moments at which a live director cut to another place.
    cuts: Vec<usize>,
    /// For each moment, where each of the cast is (`None`: not there).
    cast: Vec<Vec<Option<Mark>>>,
    /// For each moment, how far down each of them looks, in steps of `LOOK`.
    looks: Vec<Vec<i32>>,
    /// For each moment, how the game's server held each one's bones, when that is known.
    bones: Vec<Vec<Option<Vec<f64>>>>,
    /// For each moment, the player whose own camera it is seen through, when it is.
    players: Vec<Option<Player>>,
}

/// Whose camera it is (their place in the cast), where they were set down, and how they look.
type Player = (usize, Mark, View);

struct Shot {
    name: String,
    see: String,
    find: bool,
    /// Find the fewest places that together show all of it, instead of the best ones to choose from.
    cover: bool,
    /// The camera is a live director's: placed from what had happened by each moment, in this mode.
    live: Option<DirectorialMode>,
    wish: Wish,
    /// The size of a search's pictures against the usual one, when no height is given.
    scale: f64,
    sized: bool,
    from_given: bool,
    film: Option<Footage>,
    moments: Moments,
}

struct Question {
    map: Option<String>,
    paks: Vec<PathBuf>,
    aspect: f64,
    /// The program that reads films.
    ffmpeg: String,
    cast: Vec<Member>,
    shots: Vec<Shot>,
    /// Where the first of the cast should stand, when that is what is asked.
    home: Option<Errand>,
}

/// A place wanted for a hero, near one somebody named.
struct Errand {
    near: V3,
    yaw: f64,
    within: f64,
    /// The size of the pictures that will be taken there, against the usual one.
    scale: f64,
    count: usize,
    paths: Vec<Vec<V3>>,
}

fn errand(j: &Json) -> Result<Errand, String> {
    let [x, y, z, yaw] = *j.get("near").map(nums).unwrap_or_default().first_chunk().ok_or("a home's near is [x, y, z, yaw]")?;
    let n = |k: &str, d: f64, lo: f64, hi: f64| j.get(k).and_then(Json::num).filter(|v| v.is_finite()).unwrap_or(d).clamp(lo, hi);
    let point = |p: &Json| nums(p).first_chunk::<3>().copied().ok_or("a home's path is a list of [ahead, left, up]");
    Ok(Errand {
        near: [x, y, z],
        yaw,
        within: n("within", 800.0, 50.0, 3000.0),
        scale: n("scale", 1.0, 0.1, 10.0),
        count: n("count", 3.0, 1.0, 12.0) as usize,
        paths: at(j, "paths").iter().map(|p| p.arr().iter().map(point).collect()).collect::<Result<_, _>>()?,
    })
}

/// The part of the map a home is looked for in: as far as the hero may be moved, and everything seen from there.
fn estate(e: &Errand) -> Aabb {
    let far = e.paths.iter().flatten().map(|p| p[0].hypot(p[1])).fold(REACH, f64::max) + e.within;
    Aabb { min: [e.near[0] - far, e.near[1] - far, e.near[2] - REACH], max: [e.near[0] + far, e.near[1] + far, e.near[2] + REACH] }
}

fn home_json(h: &Home, pic: Option<&str>) -> String {
    let mut o = Obj::new().raw("at", vec(&h.feet)).num("yaw", r(h.yaw, 1)).num("open", r(h.open, 4)).num("front", r(h.front, 4)).num("along", r(h.along, 4)).num("room", r(h.room, 0)).bool("fits", h.fits);
    if let Some(p) = pic {
        o = o.str("picture", p);
    }
    o.build()
}

fn question(text: &str) -> Result<Question, String> {
    let j = parse_json(text).map_err(|e| format!("the question is not JSON: {e}"))?;
    if word(&j, "schema") != Some("magician.sight.question/1") {
        return Err("the question's schema is not magician.sight.question/1".into());
    }
    let cast: Vec<Member> = at(&j, "cast")
        .iter()
        .map(|a| Member {
            name: word(a, "name").unwrap_or("?").to_string(),
            model: word(a, "model").unwrap_or("").to_string(),
            hero: word(a, "hero").unwrap_or("").to_string(),
            clip: word(a, "clip").unwrap_or(body::STANDING).to_string(),
            seconds: a.get("clip_at").and_then(Json::num).unwrap_or(0.0),
            told: word(a, "clip").is_some(),
            team: a.get("team").and_then(|v| v.num().filter(|n| n.is_finite()).map(|n| (n.round() as i64).to_string()).or_else(|| v.str().map(str::to_string))),
        })
        .collect();
    if cast.is_empty() {
        return Err("the question has no cast: its first member is the subject".into());
    }
    let mut shots = Vec::new();
    for (i, s) in at(&j, "shots").iter().enumerate() {
        let name = word(s, "name").map_or_else(|| format!("shot {}", i + 1), str::to_string);
        let bad = |what: &str| format!("shot {name}: {what}");
        let mut m = Moments { t: Vec::new(), cameras: Some(Vec::new()), cuts: Vec::new(), cast: Vec::new(), looks: Vec::new(), bones: Vec::new(), players: Vec::new() };
        for k in at(s, "samples") {
            m.t.push(k.get("t").and_then(Json::num).ok_or_else(|| bad("a sample has no t"))?);
            let player = k.get("player").map(|p| player(p, at(k, "at"))).transpose().map_err(|e| bad(&e))?;
            // until the hero's model and the set are read, what the usual hero sees on open ground stands in
            let cam = player.as_ref().map(|(_, m, v)| Rig::USUAL.free(m.feet, v).0).map(|c| vec![c.pos[0], c.pos[1], c.pos[2], c.pitch, c.yaw, c.zoom]);
            m.players.push(player);
            match cam.or_else(|| k.get("cam").map(nums)) {
                Some(c) if c.len() >= 5 => {
                    if let Some(all) = m.cameras.as_mut() {
                        all.push(Camera { zoom: c.get(5).copied().unwrap_or(1.0).max(1e-3), ..Camera::new([c[0], c[1], c[2]], c[3], c[4]) });
                    }
                }
                Some(_) => return Err(bad("a sample's cam is [x, y, z, pitch, yaw] and maybe the zoom")),
                None => m.cameras = None,
            }
            let marks: Vec<Option<Mark>> = at(k, "at")
                .iter()
                .map(|p| match nums(p).as_slice() {
                    [x, y, z, yaw, ..] => Some(Mark { feet: [*x, *y, *z], yaw: *yaw }),
                    _ => None,
                })
                .collect();
            if marks.first().copied().flatten().is_none() {
                return Err(bad("a sample doesn't say where the subject is"));
            }
            m.cast.push(marks);
            // a view's 350 is 10 up
            let down = |p: &Json| nums(p).get(4).map_or(0, |p| (((p + 180.0).rem_euclid(360.0) - 180.0).clamp(-90.0, 90.0) / LOOK).round() as i32);
            m.looks.push(at(k, "at").iter().map(down).collect());
            m.bones.push(at(k, "bones").iter().map(|b| Some(nums(b)).filter(|b| !b.is_empty())).collect());
        }
        if m.t.is_empty() {
            return Err(bad("it has no samples"));
        }
        let pair = |k: &str, d: (f64, f64)| match s.get(k).map(nums).as_deref() {
            Some([a, b]) => (*a, *b),
            _ => d,
        };
        let film = match s.get("film") {
            None => None,
            Some(f) => {
                let n = |k: &str| f.get(k).and_then(Json::num).filter(|v| *v > 0.0).ok_or_else(|| bad(&format!("its film has no {k}")));
                let file = word(f, "file").ok_or_else(|| bad("its film has no file"))?.to_string();
                Some(Footage {
                    file,
                    matte: word(f, "matte").map(str::to_string),
                    against: word(f, "against").map(str::to_string),
                    against_fps: f.get("against_fps").and_then(Json::num).filter(|v| *v > 0.0).map_or_else(|| n("fps"), Ok)?,
                    twin: word(f, "twin").map(str::to_string),
                    twin_fps: f.get("twin_fps").and_then(Json::num).filter(|v| *v > 0.0).map_or_else(|| n("fps"), Ok)?,
                    size: (n("width")? as usize, n("height")? as usize),
                    fps: n("fps")?,
                    matte_fps: f.get("matte_fps").and_then(Json::num).filter(|v| *v > 0.0).map_or_else(|| n("fps"), Ok)?,
                    clock: Clock { zero: f.get("zero").and_then(Json::num).filter(|v| *v >= 0.0).ok_or_else(|| bad("its film has no zero"))?, speed: n("speed")? },
                    warm: f.get("warm").and_then(Json::num),
                    dark: at(f, "dark").iter().filter_map(|d| Some((word(d, "name")?.to_string(), word(d, "see")?.to_string()))).collect(),
                })
            }
        };
        let d = Wish::default();
        let live = match s.get("live") {
            None | Some(Json::Bool(false)) => None,
            Some(Json::Bool(true)) => Some(DirectorialMode::Universal),
            Some(m) => Some(m.str().and_then(live::mode).ok_or_else(|| bad("its live is true, or one of universal, skill, tactical, drama, continuity"))?),
        };
        shots.push(Shot {
            film,
            live,
            see: word(s, "see").unwrap_or("all").to_string(),
            sized: s.get("tall").is_some() || s.get("scale").is_some(),
            from_given: s.get("from").is_some(),
            find: matches!(s.get("find"), Some(Json::Bool(true))),
            cover: matches!(s.get("cover"), Some(Json::Bool(true))),
            scale: s.get("scale").and_then(Json::num).filter(|x| (0.1..10.0).contains(x)).unwrap_or(1.0),
            wish: Wish {
                heights: s.get("tall").map(nums).filter(|v| v.iter().all(|h| *h > 5.0)).unwrap_or_default(),
                from: pair("from", d.from),
                up: pair("up", d.up),
                count: s.get("count").and_then(Json::num).map_or(d.count, |n| n.clamp(1.0, 12.0) as usize),
                moves: d.moves && !matches!(s.get("still"), Some(Json::Bool(true))),
            },
            name,
            moments: m,
        });
    }
    let home = j.get("home").map(errand).transpose()?;
    if shots.is_empty() && home.is_none() {
        return Err("the question has no shots".into());
    }
    Ok(Question {
        map: word(&j, "map").filter(|m| !m.is_empty()).map(|m| m.rsplit(['/', '\\']).next().unwrap_or(m).to_string()),
        paks: at(&j, "paks").iter().filter_map(Json::str).map(PathBuf::from).collect(),
        aspect: j.get("aspect").and_then(Json::num).filter(|a| (0.2..8.0).contains(a)).unwrap_or(16.0 / 9.0),
        ffmpeg: word(&j, "ffmpeg").unwrap_or("ffmpeg").to_string(),
        cast,
        shots,
        home,
    })
}

/// A sample seen by a player.
fn player(j: &Json, marks: &[Json]) -> Result<Player, String> {
    fn first<const N: usize>(j: &Json) -> Option<[f64; N]> {
        nums(j).first_chunk().copied()
    }
    let who = j.get("who").and_then(Json::num).unwrap_or(0.0) as usize;
    let [x, y, z, yaw] = marks.get(who).and_then(first).ok_or("a sample doesn't say where its player is")?;
    let [pitch, looks] = j.get("view").and_then(first).ok_or("a player's view is [pitch, yaw]")?;
    let offset = j.get("offset").map(|v| first(v).ok_or("a player's offset is [forward, left, up]")).transpose()?;
    let zoom = j.get("zoom").and_then(Json::num).unwrap_or(1.0).max(1e-3);
    Ok((who, Mark { feet: [x, y, z], yaw }, View { pitch, yaw: looks, zoom, offset }))
}

/// Set everybody of a shot down on the set, and look through its players' own cameras.
fn play(m: &mut Moments, set: &Stage, rigs: &[Option<Rig>]) {
    for (i, p) in m.players.iter().enumerate() {
        let Some((who, mark, view)) = p else { continue };
        m.cast[i].iter_mut().flatten().for_each(|a| a.feet = player::lands(set, a.feet));
        if let Some(c) = m.cameras.as_mut().and_then(|c| c.get_mut(i)) {
            *c = rigs.get(*who).copied().flatten().unwrap_or(Rig::USUAL).camera(set, player::lands(set, mark.feet), view);
        }
    }
}

/// What a shot is of. `all`, `upper` (hip to crown), `face`; `changed`: what the mod drew otherwise than the game; `a word`, or several with `|`: the surfaces whose mesh or material name holds one;
/// `bone NAME [R]`: what is within R units of a bone; `ahead A B [WIDE]`: the air in front of the subject from A to B
/// units out, WIDE across, where what it throws or fires goes.
fn target(see: &str, b: &Body) -> Result<Target, String> {
    let words: Vec<&str> = see.split_whitespace().collect();
    let n = |i: usize, d: f64| words.get(i).map_or(Ok(d), |w| w.parse::<f64>().map_err(|_| format!("{see:?}: {w} is not a number")));
    match words.first().copied() {
        None | Some("all") => Target::whole("the subject", b).ok_or_else(|| "the subject draws nothing".into()),
        Some("upper") => {
            let hip = b.height * 0.52;
            Target::new("the subject", b, &|i| b.middle(i)[2] > hip).ok_or_else(|| "the subject has nothing above the hip".into())
        }
        Some("face") => {
            let f = b.face().ok_or("the subject's head can't be found: name what to see")?;
            Target::new("the face", b, &|i| dist(b.middle(i), f) <= 5.0).ok_or_else(|| "nothing is drawn where the subject's face should be".into())
        }
        Some("changed") => {
            let of = b.changed.as_ref().ok_or("changed is what a mod drew otherwise: name one with --mod or --pak")?;
            Target::new("what the mod changed", b, &|i| of.get(i).copied().unwrap_or(false)).ok_or_else(|| "the mod changes nothing drawn on the subject".into())
        }
        Some("ahead") => {
            let (a, z, wide) = (n(1, 30.0)?, n(2, 160.0)?, n(3, 24.0)?);
            Target::air("the air ahead", [a, -wide / 2.0, 52.0 - wide / 2.0], [z, wide / 2.0, 52.0 + wide / 2.0]).ok_or_else(|| format!("{see:?}: ahead FROM TO [WIDE], FROM under TO"))
        }
        Some("bone") => {
            let name = words.get(1).ok_or("bone NAME [RADIUS]")?;
            let r = n(2, 8.0)?;
            let at = b.bones.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, p)| *p).ok_or_else(|| {
                let mut near: Vec<&str> = b.bones.keys().filter(|k| k.to_ascii_lowercase().contains(&name.to_ascii_lowercase())).map(String::as_str).collect();
                near.sort_unstable();
                format!("the subject has no bone {name:?}{}", if near.is_empty() { String::new() } else { format!("; it has {}", near.iter().take(8).copied().collect::<Vec<_>>().join(", ")) })
            })?;
            Target::new(name, b, &|i| dist(b.middle(i), at) <= r).ok_or_else(|| format!("nothing is drawn within {r} units of {name}"))
        }
        Some(_) => {
            let any: Vec<&str> = see.split('|').map(str::trim).filter(|w| !w.is_empty()).collect();
            let hit: Vec<bool> = b.surfaces.iter().map(|s| any.iter().any(|w| s.named(w))).collect();
            Target::new(see, b, &|i| b.surface.get(i).and_then(|&s| hit.get(s as usize)).copied().unwrap_or(false)).ok_or_else(|| {
                let mut has: Vec<String> = b.surfaces.iter().map(|s| short(&s.material).to_string()).collect();
                has.sort_unstable();
                has.dedup();
                format!("nothing on the subject is named {see:?}; its materials are {}", has.join(", "))
            })
        }
    }
}

/// How much of the world a picture of a target should hold from top to bottom: the target with air round it, and never
/// so close that the lens is against it.
fn size(t: &Target) -> f64 {
    let b = &t.bounds;
    let (tall, wide) = (b.max[2] - b.min[2], (b.max[0] - b.min[0]).hypot(b.max[1] - b.min[1]));
    (tall * 1.4).max(wide * 0.9).clamp(38.0, 400.0)
}

/// How far out from the middle of the hero a target reaches, to whichever side: all but the last twentieth of it, so one
/// long tail or barrel doesn't send the camera across the street.
fn reach(t: &Target) -> f64 {
    let mut out: Vec<f64> = t.points.iter().map(|(p, ..)| p[0].hypot(p[1])).collect();
    out.sort_by(f64::total_cmp);
    out.get(out.len() * 19 / 20).copied().unwrap_or(16.0)
}

/// How far apart the two places furthest from each other are that the subject is at.
fn travels(m: &Moments) -> f64 {
    let feet: Vec<V3> = m.cast.iter().filter_map(|c| c.first().copied().flatten()).map(|m| m.feet).collect();
    feet.iter().flat_map(|a| feet.iter().map(|b| dist(*a, *b))).fold(0.0, f64::max)
}

/// Look for places. A typed shot said which side it wants and how close, so a still place near that comes first; then a
/// still place anywhere, with a move that keeps to the side asked for beside it.
fn search(s: &Subject, at: &[At], shot: &Shot, wish: &Wish) -> Vec<Found> {
    let clean = |f: &[Found]| f.first().is_some_and(|f| f.review.wrong.is_empty() && f.review.worst >= 0.7);
    let Some(c) = shot.moments.cameras.as_ref().filter(|_| !shot.from_given) else { return plan::find(s, at, wish) };
    let (off, tall) = plan::asked(s, at, c);
    let heights = if shot.sized { wish.heights.clone() } else { [1.0, 1.4, 2.0, 0.75].iter().map(|k| k * tall).collect() };
    let near = Wish { from: (off, 50.0), heights, moves: false, ..wish.clone() };
    let mut found = plan::find(s, at, &near);
    if clean(&found) {
        return found;
    }
    let wide = plan::find(s, at, &Wish { moves: false, ..wish.clone() });
    let worth = |f: &[Found]| f.first().map_or((usize::MAX, 0.0), |f| (f.review.wrong.len(), -f.review.worst));
    let (a, b) = (worth(&wide), worth(&found));
    if a.0 < b.0 || a.0 == b.0 && a.1 < b.1 {
        found = wide;
    }
    let mv = plan::find(s, at, &Wish { moves: true, heights: near.heights[..1].to_vec(), ..near });
    found.extend(mv.into_iter().filter(|f| f.path.len() > 1 && clean(std::slice::from_ref(f))).take(1));
    if !clean(&found) {
        found.sort_by_key(|f| f.review.wrong.len());
    }
    found
}

fn short(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p).trim_end_matches(".vmat")
}

fn r(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k
}
fn vec(v: &[f64]) -> String {
    json::arr(v.iter().map(|x| json::num(r(*x, 2))))
}
fn shares(v: &[(String, f64)]) -> String {
    json::arr(v.iter().take(4).map(|(n, x)| Obj::new().str("who", n).num("share", r(*x, 4)).build()))
}
fn cam(c: &Camera) -> String {
    vec(&[c.pos[0], c.pos[1], c.pos[2], c.pitch, c.yaw])
}

fn review_json(v: &Review) -> Obj {
    let looks = v.looks.iter().map(|l| {
        Obj::new()
            .num("t", r(l.t, 3))
            .raw("cam", cam(&l.camera))
            .num("seen", r(l.glance.seen, 4))
            .num("framed", r(l.glance.framed, 4))
            .num("size", r(l.glance.size, 5))
            .raw("hidden_by", shares(&l.glance.hidden_by))
            .raw("in_front", shares(&l.front))
            .num("away", r(l.far, 1))
            .num("tall", r(l.taste.tall, 3))
            .num("face", r(l.taste.face, 3))
            .num("outline", r(l.taste.outline, 3))
            .num("headroom", r(l.taste.headroom, 3))
            .num("lead", r(l.taste.lead, 3))
            .num("alone", r(l.taste.alone, 3))
            .num("level", r(l.taste.level, 3))
            .opt_str("no_place", l.no_place.as_deref())
            .build()
    });
    Obj::new().num("seen", r(v.seen, 4)).num("worst", r(v.worst, 4)).num("hidden_for", r(v.hidden_for, 4)).num("people", r(v.people, 3)).strs("wrong", &v.wrong).raw("looks", json::arr(looks))
}

fn found_json(f: &Found, typed: Option<&Review>, t: &[f64]) -> String {
    let path = f.path.iter().zip(t).map(|(c, t)| Obj::new().num("t", r(*t, 3)).raw("cam", cam(c)).build());
    let mut o = review_json(&f.review).num("lovely", r(f.lovely, 3)).bool("moves", f.path.len() > 1).raw("path", json::arr(path));
    if let Some(y) = typed {
        o = o.num("picked_over_typed", r(plan::picked_over(&f.review, y), 3));
    }
    o.build()
}

/// The moment a picture of a shot is made at: its worst, or half way through one that has none.
fn telling(v: &Review) -> usize {
    let worst = v.looks.iter().enumerate().min_by(|a, b| a.1.glance.seen.total_cmp(&b.1.glance.seen));
    match worst {
        Some((i, l)) if l.glance.seen < plan::lines::HIDDEN => i,
        _ => v.looks.iter().enumerate().max_by(|a, b| crowd(a.1).total_cmp(&crowd(b.1))).filter(|(_, l)| crowd(l) >= plan::lines::CROWD).map_or(v.looks.len() / 2, |(i, _)| i),
    }
}
fn crowd(l: &plan::Look) -> f64 {
    l.front.first().map_or(0.0, |f| f.1)
}

fn picture(dir: &Path, name: &str, s: &Subject, a: &At, c: &Camera) -> Result<String, String> {
    let (w, h) = (960, (960.0 / s.aspect).round() as usize);
    let eye = c.eye(s.aspect);
    let rows: Vec<usize> = (0..h).collect();
    let cells = lint::par::map(&rows, |&j| {
        (0..w).map(|i| a.moment.shows(s.target_at(a), eye.pos, eye.through((i as f64 + 0.5) / w as f64 * 2.0 - 1.0, 1.0 - (j as f64 + 0.5) / h as f64 * 2.0), 1e5)).collect::<Vec<_>>()
    });
    let p = Picture { w, h, cells: cells.into_iter().flatten().collect() };
    let file = dir.join(format!("{}.png", file_name(name)));
    std::fs::write(&file, geom::image::encode_png(w, h, &p.clay(&a.moment, s.target_at(a), &eye))).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file.display().to_string())
}

/// A shot's passes, moment by moment: which thing each cell shows (`sight::film`'s numbers) and how far ahead of the lens it is.
fn passes(s: &Subject, at: &[At], cameras: &[Camera]) -> Vec<Pass> {
    let (w, h) = PASS;
    let pairs: Vec<(&At, &Camera)> = at.iter().zip(cameras).collect();
    lint::par::map(&pairs, |(a, c)| {
        let eye = c.eye(s.aspect);
        let p = Picture::of(&a.moment, s.target_at(a), &eye, w, h);
        let of = |c: &sight::see::Cell| match c {
            None => film::NOTHING,
            Some((Thing::Set(_), _)) => film::SET,
            Some((Thing::Cast(0, t), _)) if s.target.of.get(*t as usize).copied().unwrap_or(false) => film::TARGET,
            Some((Thing::Cast(0, _), _)) => film::SUBJECT,
            Some((Thing::Cast(k, _), _)) => (film::OTHERS as usize + k - 1).min(255) as u8,
        };
        // a cell keeps how far its ray went; a depth pass is how far ahead of the lens that is
        let ahead = |i: usize| dot(eye.forward, eye.through(((i % w) as f64 + 0.5) / w as f64 * 2.0 - 1.0, 1.0 - ((i / w) as f64 + 0.5) / h as f64 * 2.0));
        let far = p.cells.iter().enumerate().map(|(i, c)| c.map_or(0.0, |c| c.1 * ahead(i)) as f32).collect();
        Pass { t: a.t, is: p.cells.iter().map(of).collect(), far }
    })
}

/// Write a shot's passes as a renderer would hand them over: raw 8-bit ids and 32-bit depths, moment after moment.
fn write_passes(dir: &Path, name: &str, all: &[Pass]) -> Result<(), String> {
    let ids: Vec<u8> = all.iter().flat_map(|p| p.is.iter().copied()).collect();
    let far: Vec<u8> = all.iter().flat_map(|p| p.far.iter().flat_map(|d| d.to_le_bytes())).collect();
    for (ext, bytes) in [("id", ids), ("depth", far)] {
        let f = dir.join(format!("{}.{ext}.raw", file_name(name)));
        std::fs::write(&f, bytes).map_err(|e| format!("{}: {e}", f.display()))?;
    }
    Ok(())
}

/// A film of a shot, as the question gives it.
struct Footage {
    file: String,
    /// The same shot of the same take with a matte pak on.
    matte: Option<String>,
    /// Another film of the same shot of the same take, to hold this one against.
    against: Option<String>,
    against_fps: f64,
    /// A second film of what this one is of, to tell a change from what the game never does twice.
    twin: Option<String>,
    twin_fps: f64,
    size: (usize, usize),
    fps: f64,
    matte_fps: f64,
    clock: Clock,
    /// Film seconds from the paused take's first movement to the shot's start.
    warm: Option<f64>,
    /// Parts that must stay dark: what they are called, and what they are (as `see`).
    dark: Vec<(String, String)>,
}

/// A piece of a film: a corner and a size, in its own pixels.
type Cut = (usize, usize, usize, usize);

/// A film's frames from a little before the shot to a little after: the whole picture scaled to the pass, and each of
/// `cuts` as it is. One reading of the file gives them all (a lossless film is slow to read): ffmpeg stacks them.
fn reels(ffmpeg: &str, file: &str, fps: f64, c: &Clock, dur: f64, cuts: &[Cut]) -> Result<Vec<Reel>, String> {
    let from = ((c.zero - 0.25).max(0.0) * fps).round() / fps;
    let wide = cuts.iter().map(|c| c.2).fold(PASS.0, usize::max);
    let mut graph = format!("[0:v]format=gbrp,split={}", cuts.len() + 1);
    (0..=cuts.len()).for_each(|i| graph += &format!("[s{i}]"));
    graph += &format!(";[s0]scale={}:{}:flags=area,pad={wide}:{}[p0]", PASS.0, PASS.1, PASS.1);
    for (i, (x, y, w, h)) in cuts.iter().enumerate() {
        graph += &format!(";[s{}]crop={w}:{h}:{x}:{y},pad={wide}:{h}[p{}]", i + 1, i + 1);
    }
    graph += ";";
    (0..=cuts.len()).for_each(|i| graph += &format!("[p{i}]"));
    graph += &if cuts.is_empty() { "null".to_string() } else { format!("vstack=inputs={}", cuts.len() + 1) };
    graph += ",format=rgb24[out]";
    let r = std::process::Command::new(ffmpeg)
        .args(["-nostdin", "-v", "error", "-ss", &format!("{from:.4}"), "-t", &format!("{:.4}", c.zero - from + dur / c.speed + 0.25), "-i", file])
        .args(["-filter_complex", &graph, "-map", "[out]", "-f", "rawvideo", "-"])
        .output()
        .map_err(|e| format!("{ffmpeg}: {e}"))?;
    let sizes: Vec<(usize, usize)> = std::iter::once(PASS).chain(cuts.iter().map(|c| (c.2, c.3))).collect();
    let row = wide * 3;
    let one = row * sizes.iter().map(|s| s.1).sum::<usize>();
    let n = r.stdout.len() / one;
    if n < 5 {
        return Err(format!("{file}: ffmpeg read {n} frames of the shot ({})", String::from_utf8_lossy(&r.stderr).trim()));
    }
    let mut top = 0;
    Ok(sizes
        .into_iter()
        .map(|(w, h)| {
            let mut data = Vec::with_capacity(n * w * h * 3);
            for f in r.stdout.chunks_exact(one) {
                (top..top + h).for_each(|y| data.extend_from_slice(&f[y * row..y * row + w * 3]));
            }
            top += h;
            Reel { w, h, fps, from, data }
        })
        .collect())
}

fn flaw_json(f: &Flaw) -> String {
    Obj::new().str("kind", f.kind).num("from", r(f.from, 2)).num("to", r(f.to, 2)).num("look_at", r(f.look_at, 3)).num("share", r(f.share, 3)).raw("place", json::arr(f.place.iter().map(|v| json::num(r(*v, 4))))).str("says", &f.says).build()
}

/// A film's clock. With `warm` it is read off the film itself: the moment the paused take begins to run, and `warm` film
/// seconds on. Without, or when the film doesn't show that moment, it is the one that was given.
fn clocked(ffmpeg: &str, file: &str, fps: f64, f: &Footage) -> Result<(Clock, Option<f64>), String> {
    let Some(warm) = f.warm else { return Ok((f.clock, None)) };
    let open = reels(ffmpeg, file, fps, &Clock { zero: 0.0, speed: 1.0 }, 3.0, &[])?.remove(0);
    let began = film::begins(&open);
    Ok((Clock { zero: began.map_or(f.clock.zero, |b| b + warm), ..f.clock }, began))
}

/// What a film of a shot shows, held against its forecast. `dark`: the parts that must stay dark.
fn watched(ffmpeg: &str, f: &Footage, s: &Subject, dark: &[Target], at: &[At], cameras: &[Camera], v: &Review, all: &[Pass]) -> Result<String, String> {
    let dur = at.last().map_or(0.0, |a| a.t);
    let still = cameras.windows(2).all(|c| c[0] == c[1]);
    let cuts: Vec<Result<Cut, String>> = dark.iter().map(|t| cut(f.size, t, s.aspect, at, cameras)).collect();
    let good: Vec<Cut> = cuts.iter().filter_map(|c| c.as_ref().ok().copied()).collect();
    // a film that was cut off before its shot is no reason to look at none of the others: only its own answer says so
    let whole = clocked(ffmpeg, &f.file, f.fps, f).and_then(|(clock, began)| Ok((reels(ffmpeg, &f.file, f.fps, &clock, dur, &good)?, clock, began)));
    let (read, clock, began) = match whole {
        Err(why) if why.starts_with(&f.file) => return Ok(Obj::new().str("camera", "can't tell").num("ends_early", r(dur, 2)).raw("flaws", json::arr(Vec::<String>::new())).build()),
        other => other?,
    };
    let mut read = read.into_iter();
    let main = read.next().ok_or("no picture")?;
    let mut flaws = Vec::new();
    let mut o = match film::placed(&main, &clock, all, still) {
        Placed::There(x, y) => Obj::new().str("camera", "there").raw("off", json::arr([x, y].iter().map(|v| json::num(r(f64::from(*v) / PASS.1 as f64, 4))))),
        Placed::Elsewhere => Obj::new().str("camera", "elsewhere"),
        Placed::CantTell => Obj::new().str("camera", "can't tell"),
    };
    // (a film that starts with the shot has no such moment to look for)
    if f.warm.is_some() {
        o = o.raw("began", began.map_or_else(|| "null".to_string(), |b| json::num(r(b, 3))));
    }
    if let Some(s) = film::ends_early(&main, &clock, dur) {
        o = o.num("ends_early", r(s, 2));
    }
    let stuck = film::stuck(&main, &clock, dur);
    o = o.raw("stuck", json::arr(stuck.iter().map(|(a, b)| json::arr([json::num(r(*a, 2)), json::num(r(*b, 2))]))));
    // a moving picture has no usual self to hold a frame against, and in a film that stands still nobody is where they were due
    let looked = still && stuck.is_empty();
    o = o.bool("looked_for_strangers", looked);
    if looked {
        flaws.extend(film::looming(&main, &clock, all));
    }
    flaws.extend(film::blinking(&main, &clock, all));
    flaws.extend(film::missing(&main, &clock, all));
    flaws.extend(film::checkered(&main, &clock, all));
    let mut kept = Vec::new();
    for (((name, _), t), cut) in f.dark.iter().zip(dark).zip(cuts) {
        let is = match cut {
            Err(why) => Dark::CantTell(why),
            Ok((x, y, w, h)) => {
                let reel = read.next().ok_or("ffmpeg gave fewer pieces than it was asked for")?;
                film::dark(&Close { reel, at: (x, y), film: f.size, masks: masks(f.size, (x, y, w, h), t, s.aspect, at, cameras) }, &clock)
            }
        };
        let row = Obj::new().str("name", name);
        kept.push(match is {
            Dark::Watched(found) => {
                let n = found.len();
                flaws.extend(found.into_iter().map(|x| Flaw { says: format!("{name}: {}", x.says), ..x }));
                row.bool("told", true).int("lit", n as i64).build()
            }
            Dark::CantTell(why) => row.bool("told", false).str("why", &why).build(),
        });
    }
    if !kept.is_empty() {
        o = o.raw("dark", json::arr(kept));
    }
    if let Some(b) = &f.against {
        o = o.raw("against", against(ffmpeg, b, f, &main, &clock, dur, all)?);
    }
    if let Some(m) = &f.matte {
        let (clock, began) = clocked(ffmpeg, m, f.matte_fps, f)?;
        let m = reels(ffmpeg, m, f.matte_fps, &clock, dur, &[])?.remove(0);
        // a count on the wrong seconds would be passed off as a measurement
        if began.is_none() && f.warm.is_some() || !film::stuck(&m, &clock, dur).is_empty() {
            return Ok(o.bool("matte_read", false).raw("flaws", json::arr(flaws.iter().map(flaw_json))).build());
        }
        let shown: Vec<(f64, f64)> = v.looks.iter().filter(|l| l.glance.size > 0.0).map(|l| (l.t, (film::matted(&m, &clock, l.t) / l.glance.size).min(1.5))).collect();
        let n = shown.len().max(1) as f64;
        o = o
            .num("shown", r(shown.iter().map(|s| s.1).sum::<f64>() / n, 4))
            .num("shown_worst", r(shown.iter().map(|s| s.1).fold(1.5, f64::min), 4))
            .num("hidden_for", r(shown.iter().filter(|s| s.1 < plan::lines::HIDDEN).count() as f64 / n, 4))
            .raw("shows", json::arr(shown.iter().map(|(t, x)| Obj::new().num("t", r(*t, 3)).num("shown", r(*x, 4)).build())));
    }
    Ok(o.raw("flaws", json::arr(flaws.iter().map(flaw_json))).build())
}

/// A film held against another of the same shot of the same take.
fn against(ffmpeg: &str, file: &str, f: &Footage, main: &Reel, clock: &Clock, dur: f64, all: &[Pass]) -> Result<String, String> {
    let read = |file: &str, fps: f64| -> Result<(Reel, Clock), String> {
        let (other, began) = clocked(ffmpeg, file, fps, f)?;
        // its clock is set by the picture: read enough of it for that, more when the film didn't say when its take began
        let zero = (other.zero - if began.is_some() { 0.25 } else { film::lines::SLIPS }).max(0.0);
        let early = other.zero - zero;
        Ok((reels(ffmpeg, file, fps, &Clock { zero, ..other }, dur + (early + film::lines::SLIPS) * other.speed, &[])?.remove(0), other))
    };
    let (reel, other) = read(file, f.against_fps)?;
    let twin = f.twin.as_deref().map(|t| read(t, f.twin_fps)).transpose()?;
    let Some(h) = film::held(main, clock, &reel, &other, all, twin.as_ref().map(|(r, c)| (r, c))).filter(|h| h.len() * 2 >= all.len()) else {
        return Ok(Obj::new().bool("read", false).build());
    };
    let moments = h.iter().map(|m| {
        let list = |v: &[f64], n| json::arr(v.iter().map(|v| json::num(r(*v, n))));
        Obj::new().num("t", r(m.t, 3)).num("size", r(m.size, 5)).raw("look_at", list(&m.look_at, 3)).num("on", r(m.on, 4)).num("off", r(m.off, 4)).raw("chance", m.chance.map_or("null".into(), |c| json::num(r(c, 3)))).raw("own", m.own.map_or("null".into(), |o| list(&o, 4))).raw("place", list(&m.place, 4)).build()
    });
    Ok(Obj::new().bool("read", true).raw("moments", json::arr(moments)).build())
}

/// The piece of a film a target stays in, with some room round it.
fn cut((fw, fh): (usize, usize), target: &Target, aspect: f64, at: &[At], cameras: &[Camera]) -> Result<Cut, String> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for (a, c) in at.iter().zip(cameras) {
        let (Some(me), eye) = (a.moment.cast.first(), c.eye(aspect)) else { continue };
        for (p, ..) in &target.points {
            if let Some((x, y, _)) = eye.project(me.mark.to_world(*p)).filter(|(x, y, _)| x.abs() < 1.0 && y.abs() < 1.0) {
                let q = [(x + 1.0) / 2.0 * fw as f64, (1.0 - y) / 2.0 * fh as f64];
                (0..2).for_each(|k| (lo[k], hi[k]) = (lo[k].min(q[k]), hi[k].max(q[k])));
            }
        }
    }
    if lo[0] > hi[0] {
        return Err("it is never in the picture".into());
    }
    let room = film::SWAYS as f64 * fh as f64 / 1080.0;
    let (x0, y0) = ((lo[0] - room).max(0.0) as usize & !1, (lo[1] - room).max(0.0) as usize & !1);
    let (w, h) = ((((hi[0] + room) as usize).min(fw) - x0) & !1, (((hi[1] + room) as usize).min(fh) - y0) & !1);
    if w * h > 700 * 700 {
        return Err("it crosses too much of the picture to be followed: it needs a shot in which the hero stands".into());
    }
    Ok((x0, y0, w, h))
}

/// Where a target shows in a piece of a film, moment by moment, pixel by pixel.
fn masks((fw, fh): (usize, usize), (x0, y0, w, h): Cut, target: &Target, aspect: f64, at: &[At], cameras: &[Camera]) -> Vec<(f64, Vec<bool>)> {
    let pairs: Vec<(&At, &Camera)> = at.iter().zip(cameras).collect();
    lint::par::map(&pairs, |(a, c)| {
        let eye = c.eye(aspect);
        let of = |i: usize| {
            let (x, y) = ((x0 + i % w) as f64 + 0.5, (y0 + i / w) as f64 + 0.5);
            let d = eye.through(x / fw as f64 * 2.0 - 1.0, 1.0 - y / fh as f64 * 2.0);
            matches!(a.moment.shows(target, eye.pos, d, 1e5), Some((Thing::Cast(0, t), _)) if target.of.get(t as usize).copied().unwrap_or(false))
        };
        (a.t, (0..w * h).map(of).collect::<Vec<_>>())
    })
}

/// The size a pass is written at.
const PASS: (usize, usize) = (320, 180);

fn file_name(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
}

pub fn cmd_sight(args: &[String]) -> Result<ExitCode, Stop> {
    let file = crate::positional(args).first().map(|s| s.to_string()).ok_or("sight <question.json | -> [--pictures DIR] [--passes DIR] [--matte OUT_dir.vpk] [--game DIR]")?;
    let text = if file == "-" { std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())? } else { std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))? };
    let mut q = question(&text)?;
    let game = crate::paths::game(crate::flag(args, "--game")).map(|g| g.path)?;
    let files = GameFiles::open(&game, None);
    let map_pak = match &q.map {
        Some(m) => {
            let p = game.join("citadel").join("maps").join(format!("{m}.vpk"));
            Some(vpk::Vpk::open(&p).map_err(|e| format!("{}: {e}", p.display()))?)
        }
        None => None,
    };
    let mut mods = Vec::new();
    for p in &q.paks {
        mods.push(vpk::Vpk::open(p).map_err(|e| format!("{}: {e}", p.display()))?);
    }
    let own = |path: &str| mods.iter().find_map(|p| p.find(path).map(|e| p.read(e).ok()));
    let valves = |path: &str| match map_pak.as_ref().and_then(|p| p.find(path).map(|e| p.read(e).ok())) {
        Some(b) => b,
        None => lint::Game::read(&files, path),
    };
    let read = |path: &str| -> Option<Vec<u8>> { own(path).unwrap_or_else(|| valves(path)) };
    let mut clips: Vec<String> = Vec::new();
    for p in mods.iter().chain(files.paks.iter().map(|p| &**p)) {
        clips.extend(p.entries.iter().map(|e| e.path.clone()).filter(|p| p.ends_with(".vnmclip_c")));
    }

    q.shots.iter_mut().for_each(|s| leave_out_the_far(&mut s.moments));
    let keep: Vec<Aabb> = q.shots.iter().map(|s| ground(&s.moments)).chain(q.home.as_ref().map(estate)).collect();
    let mut notes = Vec::new();
    let set = match &q.map {
        Some(m) => stage::load(m, &read, &keep)?,
        None => {
            notes.push("no map was named: the set is a bare floor".to_string());
            Stage::bare(keep.iter().map(|b| b.min[2] + REACH).fold(f64::INFINITY, f64::min))
        }
    };
    notes.extend(set.notes.iter().cloned());
    let heroes = crate::heroes::Heroes::from_game(&game)?;
    let here: Vec<bool> = (0..q.cast.len()).map(|i| i == 0 || q.shots.iter().flat_map(|s| &s.moments.cast).any(|m| m.get(i).is_some_and(Option::is_some))).collect();
    for (c, _) in q.cast.iter_mut().zip(&here).filter(|(c, here)| **here && c.model.is_empty()) {
        match heroes.resolve(&c.hero) {
            Ok(h) => c.model.clone_from(&h.model),
            Err(e) => notes.push(format!("{}: {e}", c.name)),
        }
    }
    // a hero in the same pose is one body, however many stand about
    let mut skins: Vec<(String, Result<Skin, String>)> = Vec::new();
    let mut bodies: Vec<(String, Body)> = Vec::new();
    let mut which = Vec::new();
    for (c, here) in q.cast.iter().zip(&here) {
        if !here {
            which.push(None);
            continue;
        }
        if !skins.iter().any(|s| s.0 == c.model) {
            skins.push((c.model.clone(), Skin::read(&c.model, &read)));
        }
        let key = format!("{}|{}|{}", c.model, c.clip, c.seconds);
        let i = bodies.iter().position(|b| b.0 == key).unwrap_or_else(|| {
            let skin = skins.iter().find(|s| s.0 == c.model).map(|s| &s.1);
            let b = match skin {
                Some(Ok(s)) => s.in_clip(&c.clip, c.seconds, &clips, &read),
                e => Body::stand_in(format!("{}; a box the size of a hero stands in", e.and_then(|e| e.as_ref().err()).map_or("no model", String::as_str))),
            };
            if let Err(e) = &b.pose {
                notes.push(format!("{}: {e}", c.name));
            }
            bodies.push((key, b));
            bodies.len() - 1
        });
        which.push(Some(i));
    }
    if !mods.is_empty() && q.shots.iter().any(|s| s.see == "changed" || s.film.iter().flat_map(|f| &f.dark).any(|d| d.1 == "changed")) {
        let c = &q.cast[0];
        // the game's own body in the mod's pose: a mod that only moves the hero has changed nothing on them
        let posed = |p: &str| if p.ends_with(".vnmclip_c") || p.ends_with(".vnmskel_c") { read(p) } else { valves(p) };
        let me = &mut bodies[which[0].unwrap_or(0)].1;
        me.changed = Some(match body::load(&c.model, &c.clip, c.seconds, &clips, &posed) {
            Ok(b) => sight::change::changed(me, &read, &b, &valves),
            Err(_) => vec![true; me.count()],
        });
    }
    let me = &bodies[which[0].unwrap_or(0)].1;
    let eye = me.face().map_or(64.0, |f| f[2].clamp(30.0, 100.0));
    let tall = (0..me.count()).map(|i| me.middle(i)[2]).fold(eye, f64::max);
    let friends: Vec<bool> = q.cast.iter().map(|c| q.cast[0].team.as_ref().is_some_and(|mine| c.team.as_ref() == Some(mine))).collect();
    for s in &mut q.shots {
        if let Some(mode) = s.live {
            let t = target(&s.see, me).map_err(|e| format!("shot {}: {e}", s.name))?;
            let high = s.sized.then(|| s.wish.heights.first().copied().unwrap_or((size(&t) * s.scale).max(30.0)));
            let mut want = live::Wanted { low: t.bounds.min[2], high: t.bounds.max[2], far: high.map(|h| h / (2.0 * sight::lens::HALF_HEIGHT)), ..live::Wanted::behind(mode, eye, tall, reach(&t)) };
            // `any` is no side: it follows as a player does
            if s.from_given && s.wish.from.1 < 180.0 {
                want.from = s.wish.from.0;
            }
            let shot = live::follow(&set, &s.moments.t, &s.moments.cast, &friends, &want);
            s.moments.cameras = Some(shot.cameras);
            s.moments.cuts = shot.cuts;
        }
    }
    let whole = Target::whole("the subject", me).ok_or("the subject draws nothing")?;
    let face = me.face().and_then(|f| Target::new("face", me, &|i| dist(me.middle(i), f) <= 4.5));
    let eyes = me.face().and_then(|f| Target::new("eyes", me, &|i| dist(me.middle(i), f) <= 2.2));
    let pictures = crate::flag(args, "--pictures").map(PathBuf::from);
    let pass_dir = crate::flag(args, "--passes").map(PathBuf::from);
    for d in pictures.iter().chain(&pass_dir) {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let homes = match q.home.as_ref() {
        None => None,
        Some(e) => {
            // as far off as the largest of the pictures a search tries stands
            let far = size(&whole) * e.scale * 1.4 / (2.0 * sight::lens::HALF_HEIGHT);
            let need = home::Need { tall, far, paths: e.paths.clone() };
            let typed = home::judge(&set, e.near, e.yaw, &need);
            let found = home::find(&set, e.near, e.yaw, e.within, &need, e.count);
            let draw_home = |name: &str, h: &Home| -> Result<Option<String>, String> {
                let Some(d) = &pictures else { return Ok(None) };
                let subject = Subject { target: &whole, parts: Parts { body: &whole, face: face.as_ref(), eyes: eyes.as_ref() }, aspect: q.aspect };
                let at = At { t: 0.0, own: None, moment: Moment { stage: &set, cast: vec![Actor { name: &q.cast[0].name, body: me, mark: Mark { feet: h.feet, yaw: h.yaw } }] } };
                picture(d, name, &subject, &at, &home::view(&set, h, &need)).map(Some)
            };
            let typed_pic = draw_home("home_there", &typed)?;
            let mut found_json = Vec::with_capacity(found.len());
            for (i, h) in found.iter().enumerate() {
                let pic = draw_home(&format!("home_{}", i + 1), h)?;
                found_json.push(home_json(h, pic.as_deref()));
            }
            Some(Obj::new().raw("typed", home_json(&typed, typed_pic.as_deref())).raw("found", json::arr(found_json)).build())
        }
    };
    if q.shots.iter().any(|s| s.moments.players.iter().any(Option::is_some)) {
        let looks = |i: usize| q.shots.iter().flat_map(|s| s.moments.players.iter().flatten()).any(|p| p.0 == i);
        let rigs: Vec<Option<Rig>> = q.cast.iter().enumerate().map(|(i, c)| looks(i).then(|| read(&lint::deep::compiled(&c.model)).and_then(|b| Rig::of(&b))).flatten()).collect();
        notes.extend(q.cast.iter().enumerate().filter(|(i, _)| looks(*i) && rigs[*i].is_none()).map(|(_, c)| format!("{}: the model has no camera points, so another hero's stand in", c.name)));
        q.shots.iter_mut().for_each(|s| play(&mut s.moments, &set, &rigs));
    }
    // nobody knows how a standing hero is held at a moment of a recording, so a shot has to do for all the ways there are
    let stands: Vec<Option<(&Skin, Vec<Stand>)>> = lint::par::map(&(0..q.cast.len()).collect::<Vec<_>>(), |&i| {
        let c = &q.cast[i];
        let skin = skins.iter().find(|s| s.0 == c.model).and_then(|s| s.1.as_ref().ok()).filter(|_| !c.told)?;
        // the others only have to be about right
        Some((skin, skin.standing(if i == 0 { SWAYS } else { 1 }, &clips, &read))).filter(|s| !s.1.is_empty())
    });

    if let Some(f) = crate::flag(args, "--matte") {
        // one film, one matte: it is of what the first shot is of
        let t = target(&q.shots[0].see, me)?;
        let mut own = Vec::new();
        if let Some(p) = mods.first() {
            for e in &p.entries {
                own.push((e.path.clone(), p.read(e).map_err(|x| format!("{}: {x}", e.path))?));
            }
        }
        vpk::write(&f, &crate::matte::files(own, me, &t, &read)?).map_err(|e| format!("{f}: {e}"))?;
    }

    let mut out = Vec::new();
    for s in &q.shots {
        let t = target(&s.see, me).map_err(|e| format!("shot {}: {e}", s.name))?;
        // everyone whose bones are known, in the pose of each moment, and the subject's parts wherever that takes them
        let slots: Vec<(usize, usize)> = s.moments.bones.iter().enumerate().flat_map(|(k, b)| {
            // somebody left out for being far off has no place in it, whatever is known of their pose
            let there = &s.moments.cast[k];
            b.iter().enumerate().filter(|(i, b)| b.is_some() && there.get(*i).is_some_and(Option::is_some)).map(move |(i, _)| (k, i))
        }).collect();
        let held: Vec<Result<Body, String>> = lint::par::map(&slots, |&(k, i)| {
            let (Some(c), Some(bones)) = (q.cast.get(i), &s.moments.bones[k][i]) else { return Err("bones of somebody who isn't there".into()) };
            let skin = skins.iter().find(|x| x.0 == c.model).ok_or("no model")?.1.as_ref().map_err(String::clone)?;
            skin.held(bones).map_err(|e| format!("{}: {e}", c.name))
        });
        if let Some(e) = held.iter().find_map(|h| h.as_ref().err()) {
            return Err(format!("shot {}: {e}", s.name).into());
        }
        let pose_of = |k: usize, i: usize| slots.iter().position(|x| *x == (k, i)).and_then(|n| held[n].as_ref().ok());
        let parts_in = |b: &Body| [Some(t.moved(b)), Some(whole.moved(b)), face.as_ref().map(|f| f.moved(b)), eyes.as_ref().map(|e| e.moved(b))];
        let own: Vec<Option<[Option<Target>; 4]>> = (0..s.moments.t.len()).map(|k| pose_of(k, 0).map(parts_in)).collect();
        // the rest stand, looking where the take says: (who, which of the ways they may stand, how far down)
        let way = |k: usize, i: usize| {
            let n = stands.get(i)?.as_ref()?.1.len();
            Some((i, if i == 0 { k * n / s.moments.t.len().max(1) } else { 0 }, s.moments.looks[k].get(i).copied().unwrap_or(0)))
        };
        let mut ways: Vec<(usize, usize, i32)> = Vec::new();
        for (k, marks) in s.moments.cast.iter().enumerate() {
            ways.extend(marks.iter().enumerate().filter(|(i, m)| m.is_some() && !slots.contains(&(k, *i))).filter_map(|(i, _)| way(k, i)));
        }
        ways.sort_unstable();
        ways.dedup();
        let stood: Vec<Option<Body>> = lint::par::map(&ways, |&(i, n, down)| stands[i].as_ref().map(|(skin, s)| skin.stood(&s[n], f64::from(down) * LOOK)));
        let stood_of = |k: usize, i: usize| way(k, i).and_then(|w| ways.binary_search(&w).ok()).and_then(|n| Some((n, stood[n].as_ref()?)));
        // the subject is the first of the cast, so theirs come first
        let swayed: Vec<[Option<Target>; 4]> = lint::par::map(&stood[..ways.partition_point(|w| w.0 == 0)], |b| b.as_ref().map_or([None, None, None, None], parts_in));
        let subject = Subject { target: &t, parts: Parts { body: &whole, face: face.as_ref(), eyes: eyes.as_ref() }, aspect: q.aspect };
        let ats: Vec<At> = s
            .moments
            .t
            .iter()
            .zip(&s.moments.cast)
            .enumerate()
            .map(|(k, (&t, marks))| At {
                t,
                own: match own[k].as_ref().or_else(|| stood_of(k, 0).and_then(|(n, _)| swayed.get(n))) {
                    Some([Some(t), Some(body), face, eyes]) => Some((t, Parts { body, face: face.as_ref(), eyes: eyes.as_ref() })),
                    _ => None,
                },
                moment: Moment {
                    stage: &set,
                    cast: marks.iter().enumerate().filter_map(|(i, m)| Some(Actor { name: &q.cast.get(i)?.name, body: pose_of(k, i).or_else(|| stood_of(k, i).map(|(_, b)| b)).unwrap_or(&bodies[(*which.get(i)?)?].1), mark: (*m)? })).collect(),
                },
            })
            .collect();
        let all = match &s.moments.cameras {
            Some(c) if pass_dir.is_some() || s.film.is_some() => passes(&subject, &ats, c),
            _ => Vec::new(),
        };
        if let Some(d) = &pass_dir {
            write_passes(d, &s.name, &all)?;
        }
        let typed = s.moments.cameras.as_ref().map(|c| plan::review_with_cuts(&subject, &ats, c, &s.moments.cuts));
        let mut wish = s.wish.clone();
        if wish.heights.is_empty() && s.cover {
            // from every side, all of it is in the picture
            let e = [0, 1, 2].map(|k| t.bounds.max[k] - t.bounds.min[k]);
            wish.heights = vec![(e[2].max(e[0].hypot(e[1]) / q.aspect) * 1.12 * s.scale).max(30.0)];
        }
        if wish.heights.is_empty() {
            let h = (size(&t) * s.scale).max(30.0);
            wish.heights = vec![h, h * 0.75, h * 1.4];
            // a camera that has to stand still for somebody who doesn't: the whole of their way, at the last
            let way = travels(&s.moments);
            if (!wish.moves || typed.is_some()) && way > h {
                wish.heights.extend([(way * 0.6 / q.aspect + h).max(h * 2.0), way / q.aspect * 1.15 + h]);
            }
        }
        let cover = s.cover.then(|| plan::cover(&subject, &ats, &wish));
        let found = match &cover {
            Some(c) => c.found.clone(),
            None if s.find => search(&subject, &ats, s, &wish),
            None => Vec::new(),
        };
        let mut o = Obj::new().str("name", &s.name).str("see", &s.see);
        if let (Some(v), Some(c)) = (&typed, &s.moments.cameras) {
            let mut j = review_json(v);
            if let Some(d) = &pictures {
                let k = telling(v);
                j = j.str("picture", &picture(d, &s.name, &subject, &ats[k], &c[k])?).num("picture_t", ats[k].t);
            }
            o = o.raw("typed", j.build());
            if let Some(f) = &s.film {
                let dark = f.dark.iter().map(|(n, see)| target(see, me).map_err(|e| format!("region {n}: {e}"))).collect::<Result<Vec<_>, _>>()?;
                o = o.raw("film", watched(&q.ffmpeg, f, &subject, &dark, &ats, c, v, &all)?);
            }
        }
        if let (Some(_), Some(c)) = (s.live, &s.moments.cameras) {
            // the director's lens too: its modes narrow it
            let path = c.iter().zip(&s.moments.t).enumerate().map(|(k, (c, t))| {
                let mut p = Obj::new().num("t", r(*t, 3)).raw("cam", vec(&[c.pos[0], c.pos[1], c.pos[2], c.pitch, c.yaw, c.zoom]));
                if s.moments.cuts.binary_search(&k).is_ok() {
                    p = p.bool("cut", true);
                }
                p.build()
            });
            o = o.raw("path", json::arr(path));
        }
        if s.find || s.cover {
            let mut list = Vec::new();
            for (i, f) in found.iter().enumerate() {
                if let Some(d) = &pictures {
                    let k = telling(&f.review);
                    picture(d, &format!("{}.found{}", s.name, i + 1), &subject, &ats[k], &f.review.looks[k].camera)?;
                }
                list.push(found_json(f, typed.as_ref(), &s.moments.t));
            }
            o = o.raw("found", json::arr(list));
            if let Some(c) = &cover {
                o = o.raw("shown", json::arr(c.shown.iter().map(|x| json::num(r(*x, 4))))).num("never", r(c.never, 4));
            }
        }
        out.push(o.build());
    }
    // a member whose bones were given all along stood in no clip
    let own = |i: usize| q.shots.iter().all(|s| s.moments.bones.iter().zip(&s.moments.cast).all(|(b, c)| c.get(i).is_none_or(Option::is_none) || b.get(i).is_some_and(Option::is_some)));
    let poses = q.cast.iter().zip(&which).enumerate().filter_map(|(k, (c, &i))| Some(Obj::new().str("name", &c.name).str("model", &c.model).opt_str("clip", bodies[i?].1.pose.as_deref().ok().filter(|_| !own(k))).bool("bones", own(k)).build()));
    let mut answer = Obj::new().str("schema", SCHEMA).raw("cast", json::arr(poses)).int("set_triangles", set.seen.tris.len() as i64).strs("notes", &notes).raw("shots", json::arr(out));
    if let Some(h) = homes {
        answer = answer.raw("home", h);
    }
    say!("{}", answer.build());
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sight::body::{block, Surface};

    #[test]
    fn a_sample_can_be_seen_by_a_player() {
        let s = |p: &str| question(&asked(&format!(r#"{{"samples": [{{"t": 0, "at": [[0, 0, 0, 0], [100, 0, 50, 180]], "player": {p}}}]}}"#)));
        let q = s(r#"{"who": 1, "view": [10, 180], "offset": [-100, 0, 0]}"#).unwrap();
        let m = &q.shots[0].moments;
        let c = m.cameras.as_ref().unwrap()[0];
        assert!((c.pitch, c.yaw) == (10.0, 180.0) && c.pos[0] > 190.0, "behind the one who looks: {c:?}");
        let mut m = q.shots.into_iter().next().unwrap().moments;
        play(&mut m, &Stage::bare(0.0), &[None, None]);
        let low = m.cameras.as_ref().unwrap()[0];
        assert!((c.pos[2] - low.pos[2] - 50.0).abs() < 1e-6 && m.cast[0][1].unwrap().feet == [100.0, 0.0, 0.0], "they came down to the ground: {low:?}");
        for (p, why) in [(r#"{"who": 2, "view": [0, 0]}"#, "where its player is"), (r#"{"view": [0]}"#, "[pitch, yaw]"), (r#"{"view": [0, 0], "offset": [1]}"#, "[forward, left, up]")] {
            let e = s(p).err().unwrap();
            assert!(e.contains(why), "{e}");
        }
    }

    #[test]
    fn a_shot_can_ask_for_a_live_camera() {
        let live = |v: &str| question(&asked(&format!(r#"{{"samples": [{{"t": 0, "at": [[0, 0, 0, 0]]}}], "live": {v}}}"#))).map(|q| (q.shots[0].live, q.shots[0].moments.cameras.is_none()));
        assert_eq!(live("true").unwrap(), (Some(DirectorialMode::Universal), true));
        assert_eq!(live(r#""drama""#).unwrap(), (Some(DirectorialMode::CinematicDrama), true));
        assert_eq!(live("false").unwrap().0, None);
        assert!(live(r#""moody""#).err().unwrap().contains("universal, skill, tactical, drama, continuity"));
    }

    #[test]
    fn cast_members_keep_their_team() {
        let q = question(
            r#"{"schema": "magician.sight.question/1", "cast": [{"name": "A", "hero": "A", "team": 2}, {"name": "B", "hero": "B", "team": 2}, {"name": "C", "hero": "C", "team": 3}, {"name": "D", "hero": "D"}], "shots": [{"samples": [{"t": 0, "at": [[0, 0, 0, 0]]}]}]}"#,
        )
        .unwrap();
        let teams: Vec<Option<&str>> = q.cast.iter().map(|c| c.team.as_deref()).collect();
        assert_eq!(teams, [Some("2"), Some("2"), Some("3"), None]);
    }

    #[test]
    fn a_sample_can_say_how_the_server_held_somebody() {
        let q = question(&asked(r#"{"samples": [{"t": 0, "at": [[0, 0, 0, 0], [9, 0, 0, 0]], "bones": [null, [1, 2, 3, 1, 0, 0, 0, 1]]}, {"t": 1, "at": [[0, 0, 0, 0]]}]}"#)).unwrap();
        let b = &q.shots[0].moments.bones;
        assert_eq!((b[0][0].is_none(), b[0][1].as_deref(), b[1].len()), (true, Some(&[1.0, 2.0, 3.0, 1.0, 0.0, 0.0, 0.0, 1.0][..]), 0));
    }

    fn asked(shot: &str) -> String {
        format!(r#"{{"schema": "magician.sight.question/1", "map": "maps/street.vpk", "cast": [{{"name": "A", "hero": "A"}}, {{"name": "B", "model": "b"}}], "shots": [{shot}]}}"#)
    }

    #[test]
    fn only_what_is_near_a_shot_is_looked_at() {
        let row = |cam: &str, others: &str| format!(r#"{{"name": "s", "samples": [{{"t": 0{cam}, "at": [[100, 0, 0, 90], {others}]}}]}}"#);
        let near = |json: &str| {
            let mut m = question(&asked(json)).unwrap().shots.remove(0).moments;
            leave_out_the_far(&mut m);
            (m.cast[0][1].is_some(), ground(&m))
        };
        // somebody at the other end of the map is left out, and doesn't make the map that is read any bigger
        let (seen, b) = near(&row(r#", "cam": [200, 0, 60, 0, 180]"#, "[9000, 0, 0, 0]"));
        assert!(!seen);
        assert_eq!((b.min[0], b.max[0]), (100.0 - REACH, 200.0 + REACH));
        assert!(near(&row(r#", "cam": [200, 0, 60, 0, 180]"#, "[900, 0, 0, 0]")).0);
        // halfway along a long view is in the way of it
        assert!(near(&row(r#", "cam": [6000, 0, 60, 0, 180]"#, "[3000, 0, 0, 0]")).0);
    }

    #[test]
    fn a_question_is_read_as_it_was_put() {
        let q = question(&asked(
            r#"{"name": "s", "see": "hat|crown", "find": true, "from": [90, 50], "scale": 0.45,
                "samples": [{"t": 0, "cam": [1, 2, 3, 4, 5], "at": [[0, 0, 0, 90], null]}, {"t": 0.5, "cam": [1, 2, 3, 4, 5, 2], "at": [[9, 0, 0, 90], [5, 5, 5, 0]]}],
                "film": {"file": "s.mkv", "width": 1920, "height": 1080, "fps": 60, "zero": 4.75, "speed": 0.4, "dark": [{"name": "m", "see": "glass"}]}}"#,
        ))
        .unwrap();
        let s = &q.shots[0];
        assert_eq!((q.map.as_deref(), s.see.as_str(), s.find, s.sized, s.from_given), (Some("street.vpk"), "hat|crown", true, true, true));
        assert_eq!((s.wish.from, s.scale), ((90.0, 50.0), 0.45));
        assert_eq!(s.moments.t, [0.0, 0.5]);
        assert_eq!(s.moments.cameras.as_ref().unwrap()[1].zoom, 2.0);
        // somebody who isn't there at a moment is nobody, not somebody at the origin
        assert!(s.moments.cast[0][1].is_none() && s.moments.cast[1][1].is_some());
        let f = s.film.as_ref().unwrap();
        assert_eq!((f.matte_fps, f.clock.zero, f.dark.len()), (60.0, 4.75, 1));
        assert_eq!((f.against.as_deref(), f.against_fps), (None, 60.0));
        // one sample without a camera: there is no typed shot to judge
        let q = question(&asked(r#"{"samples": [{"t": 0, "at": [[0, 0, 0, 0]]}]}"#)).unwrap();
        assert!(q.shots[0].moments.cameras.is_none() && q.shots[0].name == "shot 1");
    }

    #[test]
    fn a_question_can_be_where_somebody_should_stand() {
        let of = |home: &str| question(&asked("").replacen(r#""shots": []"#, &format!(r#""shots": [], "home": {home}"#), 1));
        let q = of(r#"{"near": [100, 200, 8, 45], "count": 99, "paths": [[[0, 0, 0], [900, 1200, 0]], []]}"#).unwrap();
        let e = q.home.as_ref().unwrap();
        assert_eq!((e.near, e.yaw, e.within, e.scale, e.count), ([100.0, 200.0, 8.0], 45.0, 800.0, 1.0, 12));
        assert_eq!(e.paths, [vec![[0.0, 0.0, 0.0], [900.0, 1200.0, 0.0]], vec![]]);
        // the map is read as far as they may be moved, and from there as far as the plan takes them or a camera sees
        let b = estate(e);
        let far = REACH.max(1500.0) + 800.0;
        assert_eq!((b.min[0], b.max[1]), (100.0 - far, 200.0 + far));
        for (home, says) in [(r#"{"near": [1, 2, 3]}"#, "near is [x, y, z, yaw]"), (r#"{"near": [1, 2, 3, 4], "paths": [[[1, 2]]]}"#, "[ahead, left, up]")] {
            let e = of(home).err().unwrap_or_default();
            assert!(e.contains(says), "{home}: {e:?}");
        }
    }

    #[test]
    fn a_still_of_somebody_on_the_move_holds_the_whole_way() {
        let q = |more: &str| question(&asked(&format!(r#"{{"find": true{more}, "samples": [{{"t": 0, "at": [[0, 0, 0, 0]]}}, {{"t": 1, "at": [[300, 400, 0, 0], [9000, 0, 0, 0]]}}, {{"t": 2, "at": [[30, 40, 0, 0]]}}]}}"#))).unwrap().shots.remove(0);
        assert_eq!(travels(&q("").moments), 500.0, "the subject's own two places furthest apart");
        assert_eq!((q("").wish.moves, q(r#", "still": true"#).wish.moves, q(r#", "still": false"#).wish.moves), (true, false, true));
    }

    #[test]
    fn a_question_that_cant_be_answered_says_what_is_wrong_with_it() {
        for (text, says) in [
            ("{".to_string(), "not JSON"),
            (r#"{"schema": "x"}"#.to_string(), "schema"),
            (r#"{"schema": "magician.sight.question/1", "shots": []}"#.to_string(), "no cast"),
            (asked(""), "no shots"),
            (asked(r#"{"name": "s", "samples": []}"#), "shot s: it has no samples"),
            (asked(r#"{"samples": [{"at": [[0, 0, 0, 0]]}]}"#), "no t"),
            (asked(r#"{"samples": [{"t": 0, "cam": [1, 2], "at": [[0, 0, 0, 0]]}]}"#), "pitch"),
            (asked(r#"{"samples": [{"t": 0, "at": [null, [0, 0, 0, 0]]}]}"#), "where the subject is"),
            (asked(r#"{"samples": [{"t": 0, "at": [[0, 0, 0, 0]]}], "film": {"file": "x", "width": 1, "height": 1, "fps": 0}}"#), "no fps"),
        ] {
            let e = question(&text).err().unwrap_or_default();
            assert!(e.contains(says), "{text}: {e:?}");
        }
    }

    #[test]
    fn what_to_see_is_named_by_words_bones_and_air() {
        let mut t = block([-5.0, -5.0, 60.0], [5.0, 5.0, 70.0]);
        t.extend(block([-8.0, -8.0, 0.0], [8.0, 8.0, 60.0]));
        let one = |m: &str| Surface { mesh: "body".into(), material: format!("materials/{m}.vmat"), two_sided: false };
        let mut b = Body::of(t, (0..24).map(|i| i / 12).collect(), vec![one("top_hat"), one("coat")]);
        b.bones.insert("hand_R".into(), [8.0, 0.0, 40.0]);
        let on = |see: &str| target(see, &b).map(|t| t.of.iter().filter(|o| **o).count());
        assert_eq!((on("all"), on("hat"), on("HAT|coat")), (Ok(24), Ok(12), Ok(24)));
        assert!(on("bone hand_r 30").unwrap() > 0);
        assert_eq!(target("ahead 30 160", &b).unwrap().of.iter().filter(|o| **o).count(), 0);
        assert!(on("crown").unwrap_err().contains("its materials are coat, top_hat"));
        assert!(on("bone hand").unwrap_err().contains("it has hand_R"));
        assert!(on("bone hand_R far").unwrap_err().contains("not a number"));
    }
}
