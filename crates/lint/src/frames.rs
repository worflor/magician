//! Which part of a texture an effect shows (M174). A texture may be a sheet of many pictures (`resource::sheet`), and a
//! particle shows one of them at a time, so the average of the whole says nothing of what a player sees: one empty frame
//! among fifteen full ones is 94% solid and draws nothing. So a sheet is measured frame by frame, and an effect's
//! picture is the frames it plays, each for as long as it plays it.
//!
//! What it plays is read from the effect: the sequence its particles are given, and how far through it they get in their
//! lives. A choice that can't be read is said, unless every frame it could be shows about as much.

use crate::cue::{self, Picture, Verdict, UNEVEN};
use crate::ledger::mark;
use crate::policy::FairPlay;
use resource::kv3::Value;
use std::collections::BTreeMap;

/// The particle attributes that hold the frame: the sequence, the one a second picture is taken from, and the frame of
/// one that is set by hand.
pub(crate) const SEQUENCE: i64 = 9;
pub(crate) const SECOND: i64 = 13;
pub(crate) const FRAME: i64 = 38;

/// Seconds an effect with no end is taken to be looked at.
const LONG: f64 = 10.0;
/// More of a sheet than this many times its texture is not measured: the frames of a sheet share a texture out, and a
/// file that says otherwise only wants the time.
const TIMES_OVER: usize = 24;

/// A sequence as it is played: each frame's share of its time, and what the frame shows.
#[derive(Debug, Clone, PartialEq)]
struct Played {
    clamp: bool,
    speed: f64,
    frames: Vec<(f64, Picture)>,
}

/// What a texture shows, whole and in parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub whole: Picture,
    sheet: Vec<Played>,
    /// What each of eight by eight squares of it holds, row by row.
    squares: [[Picture; 8]; 8],
}

fn least(a: Picture, b: Picture) -> Picture {
    Picture { alpha: a.alpha.min(b.alpha), light: a.light.min(b.light), grey: a.grey.min(b.grey), peak: a.peak.min(b.peak) }
}

/// The mean of a part of an image, and its brightest texel: `[left, top, right, bottom]` in shares of it, at least one
/// texel large.
fn part(px: &[u8], w: usize, h: usize, r: [f32; 4]) -> Picture {
    let side = |a: f32, b: f32, n: usize| {
        let at = |x: f32| ((f64::from(x.clamp(0.0, 1.0)) * n as f64).round() as usize).min(n);
        let a = at(a).min(n - 1);
        (a, at(b).max(a + 1))
    };
    let ((x0, x1), (y0, y1)) = (side(r[0], r[2], w), side(r[1], r[3], h));
    let (mut alpha, mut light, mut grey, mut peak) = (0.0, 0.0, 0.0, 0.0f64);
    for y in y0..y1 {
        for p in px[(y * w + x0) * 4..(y * w + x1) * 4].as_chunks::<4>().0 {
            let a = f64::from(p[3]) / 255.0;
            let c = f64::from(p[0].max(p[1]).max(p[2])) / 255.0 * a;
            alpha += a;
            light += c;
            grey += (0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])) / 255.0 * a;
            peak = peak.max(c);
        }
    }
    let n = ((x1 - x0) * (y1 - y0)) as f64;
    Picture { alpha: alpha / n, light: light / n, grey: grey / n, peak }
}

fn area(r: [f32; 4]) -> f64 {
    f64::from((r[2] - r[0]).max(0.0)) * f64::from((r[3] - r[1]).max(0.0))
}

/// Measure a compiled texture at every mip from the largest, which is what a player sees of it from close by, to the
/// first that is 64 pixels or less on a side, which is what they see from afar. One whose mips don't agree shows as
/// little as its weakest. None for one that does not decode, or whose sheet does not read.
pub fn look(data: &[u8]) -> Option<Look> {
    let t = resource::texture::info(data)?;
    let sheet = resource::sheet::sheet(data).ok()?.unwrap_or_default();
    // in every sheet of Valve's a sequence's number is its place, and its length is what its frames' times come to. One
    // that says otherwise would be asked for by another number, or played at another speed, than is measured here
    let agrees = |q: &resource::sheet::Sequence| {
        let long: f64 = q.frames.iter().map(|f| f64::from(f.time)).sum();
        (f64::from(q.speed) - long).abs() <= 0.02 * long.max(1.0)
    };
    if sheet.iter().enumerate().any(|(i, q)| q.id as usize != i || !agrees(q)) {
        return None;
    }
    // each rectangle once: many sequences play the same frames at another speed
    let bits = |r: &[f32; 4]| r.map(f32::to_bits);
    let mut rects: BTreeMap<[u32; 4], ([f32; 4], Option<Picture>)> = BTreeMap::new();
    for i in sheet.iter().flat_map(|q| &q.frames).flat_map(|f| &f.images) {
        for r in [i.whole, i.cropped] {
            if r.iter().any(|x| !x.is_finite()) {
                return None;
            }
            rects.insert(bits(&r), (r, None));
        }
    }
    let shares: f64 = rects.values().map(|(r, _)| area(r.map(|x| x.clamp(0.0, 1.0)))).sum();
    if rects.len() > 1 << 12 || shares > TIMES_OVER as f64 {
        return None;
    }
    let mips = u32::from(t.mips.max(1));
    let small = (0..mips).find(|m| (u32::from(t.width) >> m).max(u32::from(t.height) >> m) <= 64).unwrap_or(mips - 1);
    let (mut whole, mut parts): (Option<Picture>, Option<[[Picture; 8]; 8]>) = (None, None);
    let keep = |to: &mut Option<Picture>, p: Picture| *to = Some(to.map_or(p, |o| least(o, p)));
    for m in 0..=small {
        let (w, h, px) = resource::pixels::decode(data, m)?;
        if w == 0 || h == 0 || px.len() < w * h * 4 {
            return None;
        }
        // the texture in eight by eight squares, and the whole from them where they share it out evenly
        let mut squares = [[Picture::default(); 8]; 8];
        for (y, row) in squares.iter_mut().enumerate() {
            for (x, s) in row.iter_mut().enumerate() {
                *s = part(&px, w, h, [x as f32 / 8.0, y as f32 / 8.0, (x + 1) as f32 / 8.0, (y + 1) as f32 / 8.0]);
            }
        }
        keep(&mut whole, if w >= 8 && h >= 8 && w % 8 == 0 && h % 8 == 0 { mean(squares.iter().flatten().map(|p| (1.0, *p))) } else { part(&px, w, h, [0.0, 0.0, 1.0, 1.0]) });
        parts = Some(parts.map_or(squares, |o| std::array::from_fn(|y| std::array::from_fn(|x| least(o[y][x], squares[y][x])))));
        for (r, p) in rects.values_mut() {
            keep(p, part(&px, w, h, *r));
        }
    }
    let of = |r: &[f32; 4]| rects.get(&bits(r)).and_then(|(_, p)| *p);
    let sheet = sheet
        .iter()
        .map(|q| {
            let frames = q.frames.iter().map(|f| {
                let images = f.images.iter().filter_map(|i| {
                    let (all, cut) = (of(&i.whole)?, of(&i.cropped)?);
                    // the frame is drawn from what is cut out of it, so that has to hold what the whole does
                    let share = if area(i.whole) > 0.0 { (area(i.cropped) / area(i.whole)).min(1.0) } else { 0.0 };
                    Some(least(all, Picture { alpha: cut.alpha * share, light: cut.light * share, grey: cut.grey * share, peak: cut.peak }))
                });
                (f64::from(f.time).clamp(0.0, 1e6), images.reduce(least).unwrap_or_default())
            });
            Played { clamp: q.clamp, speed: f64::from(q.speed), frames: frames.collect() }
        })
        .collect();
    Some(Look { whole: whole?, sheet, squares: parts? })
}

/// The mean of pictures by their weights, and the brightest texel of them all.
fn mean(of: impl Iterator<Item = (f64, Picture)>) -> Picture {
    let (mut out, mut n) = (Picture::default(), 0.0);
    for (w, p) in of {
        out = Picture { alpha: out.alpha + w * p.alpha, light: out.light + w * p.light, grey: out.grey + w * p.grey, peak: if w > 0.0 { out.peak.max(p.peak) } else { out.peak } };
        n += w;
    }
    if n > 0.0 { Picture { alpha: out.alpha / n, light: out.light / n, grey: out.grey / n, peak: out.peak } } else { Picture::default() }
}

impl Played {
    /// What it shows on the average of the first `turns` times through it.
    fn over(&self, turns: f64) -> Picture {
        let all: f64 = self.frames.iter().map(|f| f.0).sum();
        let Some(first) = self.frames.first() else { return Picture::default() };
        if all <= 0.0 || turns <= 0.0 {
            return first.1;
        }
        // past this many times through it is what it shows on the whole
        let turns = turns.min(1e12);
        let last = self.frames.len() - 1;
        // one that ends holds its last frame from when it comes to it; one that starts over is there for whole turns,
        // and for a part of the next
        let (whole, end) = if self.clamp { (0.0, turns * all) } else { (turns.floor(), turns.fract() * all) };
        let mut at = 0.0;
        mean(self.frames.iter().enumerate().map(|(i, (time, p))| {
            let from = at;
            at += time;
            let to = if self.clamp && i == last { f64::INFINITY } else { at };
            ((end.min(to) - from).max(0.0) + whole * time, *p)
        }))
    }
}

/// What an effect plays of the sheets it draws.
#[derive(Debug, Clone, PartialEq, PartialOrd)]
pub struct Use {
    /// The sequences a particle may be given, least and most, or none when that is not known.
    pub sequences: Option<(u32, u32)>,
    /// How many times through its sequence a particle gets before it is gone, or none when that is not known.
    pub turns: Option<f64>,
    /// `turns` counts frames and not whole sequences.
    pub frames: bool,
    /// It shows a part of the texture alone: blown up, or laid somewhere along a rope.
    pub part: bool,
}

impl Default for Use {
    fn default() -> Self {
        Use { sequences: Some((0, 0)), turns: Some(0.0), frames: false, part: false }
    }
}

/// As the table of Valve's effects keeps it: `0-3:0.5`, with `?` for what is not known, `f` for a count of frames
/// and `p` for a part of it.
impl std::fmt::Display for Use {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.sequences {
            Some((a, b)) => write!(f, "{a}-{b}:")?,
            None => write!(f, "?:")?,
        }
        match self.turns {
            Some(t) => write!(f, "{t}")?,
            None => write!(f, "?")?,
        }
        f.write_str(if self.frames { "f" } else { "" })?;
        f.write_str(if self.part { "p" } else { "" })
    }
}

impl std::str::FromStr for Use {
    type Err = ();
    fn from_str(s: &str) -> Result<Use, ()> {
        let (q, t) = s.split_once(':').ok_or(())?;
        let (t, part) = t.strip_suffix('p').map_or((t, false), |t| (t, true));
        let (t, frames) = t.strip_suffix('f').map_or((t, false), |t| (t, true));
        let sequences = if q == "?" { None } else { Some(q.split_once('-').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).filter(|(a, b): &(u32, u32)| a <= b).ok_or(())?) };
        let turns = if t == "?" { None } else { Some(t.parse().ok().filter(|t: &f64| t.is_finite() && *t >= 0.0).ok_or(())?) };
        Ok(Use { sequences, turns, frames, part })
    }
}

impl Use {
    /// The same to a coarser grain, so that thousands of effects come to a few ways of playing a sheet.
    pub fn rounded(&self) -> Use {
        let grain = |t: f64| if t < 1.0 { (t * 10.0).round() / 10.0 } else if t < 4.0 { (t * 2.0).round() / 2.0 } else if t < 100.0 { t.round() } else { 100.0 };
        Use { turns: self.turns.map(grain), ..self.clone() }
    }
}

impl Look {
    /// It is a sheet, so what it shows depends on how it is played.
    pub fn sheet(&self) -> bool {
        !self.sheet.is_empty()
    }

    pub fn patches(&self) -> impl Iterator<Item = Picture> + '_ {
        self.squares.iter().flatten().copied()
    }

    /// The strips across it, from the top down.
    pub fn strips(&self) -> impl Iterator<Item = Picture> + '_ {
        self.squares.iter().map(|row| mean(row.iter().map(|p| (1.0, *p))))
    }

    /// What an effect that plays it like this shows of it, and whether some of what it could be showing is far less: the
    /// choice then has to be known.
    pub fn played(&self, u: &Use, limit: f64) -> (Picture, bool) {
        if self.sheet.is_empty() {
            return (self.whole, false);
        }
        let turns = |q: &Played, t: f64| if u.frames && q.speed > 0.0 { t / q.speed } else { t };
        let of = |q: &Played| match u.turns {
            Some(t) => vec![q.over(turns(q, t))],
            None => q.frames.iter().map(|f| f.1).collect(),
        };
        let known = u.sequences.filter(|(a, b)| a <= b && (*b as usize) < self.sheet.len());
        let could: Vec<Picture> = match known {
            Some((a, b)) => self.sheet[a as usize..=b as usize].iter().flat_map(of).collect(),
            None => self.sheet.iter().flat_map(of).collect(),
        };
        let shows = mean(could.iter().map(|p| (1.0, *p)));
        // a sequence taken at random is any of them in turn, and the mean says what that comes to
        if known.is_some() && u.turns.is_some() {
            return (shows, false);
        }
        let far = |least: f64, all: f64| least < all * limit;
        let open = could.is_empty() || could.iter().any(|p| far(p.alpha, shows.alpha) || far(p.light, shows.light));
        (shows, open)
    }
}

impl Look {
    /// Every frame that `u` could be showing shows about what the same frame of Valve's does.
    fn keeps(&self, valve: &Look, u: &Use, fp: &FairPlay) -> bool {
        // a texture with no sheet is one frame, whatever is asked of it
        let one = |l: &Look| if l.sheet.is_empty() { vec![Played { clamp: true, speed: 1.0, frames: vec![(1.0, l.whole)] }] } else { l.sheet.clone() };
        let (ours, theirs) = (one(self), one(valve));
        let most = ours.len().max(theirs.len());
        let (from, to) = u.sequences.map_or((0, most), |(a, b)| (a as usize, (b as usize + 1).min(most).max(a as usize + 1)));
        (from..to).all(|i| {
            // one that is not there is taken as the last: what the engine makes of it has not been seen
            let (Some(a), Some(b)) = (ours.get(i).or(ours.last()), theirs.get(i).or(theirs.last())) else { return false };
            let n = a.frames.len().max(b.frames.len());
            // frame by frame, by how far through the sequence each is
            n > 0 && (0..n).all(|k| {
                let at = |q: &Played| q.frames.get(k * q.frames.len() / n).map(|f| f.1);
                at(a).zip(at(b)).is_some_and(|(x, y)| cue::fainter(&x, &y, fp).is_none())
            })
        })
    }
}

/// What a system's functions say of the frames its particles show, read in the order they run.
#[derive(Debug, Clone, Default)]
pub struct Choice {
    first: Option<(u32, u32)>,
    second: Option<(u32, u32)>,
    /// What chooses that is not read, and what sets the frame by hand.
    unread: String,
    by_hand: String,
}

fn whole(v: &Value) -> Option<(u32, u32)> {
    let (a, b) = crate::ledger::range(v)?;
    // a number between two is one or the other
    (a >= 0.0 && b < 65536.0).then_some((a.floor() as u32, b.ceil() as u32))
}

impl Choice {
    pub fn of(system: &Value) -> Choice {
        let mut out = Choice::default();
        let set = |k: &str| system.get(k).map_or(Some((0, 0)), whole);
        (out.first, out.second) = (set("m_nConstantSequenceNumber"), set("m_nConstantSequenceNumber1"));
        let list = |k: &str| system.get(k).map(Value::as_array).unwrap_or(&[]).iter();
        for op in list("m_Initializers").chain(list("m_Operators")) {
            if !crate::cue::runs(op) {
                continue;
            }
            let class = op.get("_class").and_then(Value::as_str).unwrap_or("");
            let name = class.trim_start_matches("C_INIT_").trim_start_matches("C_OP_");
            let field = ["m_nOutputField", "m_nFieldOutput", "m_nField"].iter().find_map(|k| op.get(k).and_then(Value::as_f64)).map(|x| x as i64);
            let to = match name {
                "RandomSequence" | "SequenceFromCP" => SEQUENCE,
                "RandomSecondSequence" => SECOND,
                _ => field.unwrap_or(-1),
            };
            if to == FRAME {
                out.by_hand += &mark(op);
            }
            if to != SEQUENCE && to != SECOND {
                continue;
            }
            let plain = op.members().iter().all(|(k, _)| ["_class", "m_nSequenceMin", "m_nSequenceMax", "m_bShuffle", "m_bLinear", "m_InputValue", "m_nOutputField", "m_Notes"].contains(&k.as_str()));
            let span = match name {
                "RandomSequence" | "RandomSecondSequence" => {
                    let n = |k: &str| op.get(k).map_or(Some((0, 0)), whole);
                    n("m_nSequenceMin").zip(n("m_nSequenceMax")).map(|(a, b)| (a.0.min(b.0), a.1.max(b.1)))
                }
                "InitFloat" | "SetFloat" => op.get("m_InputValue").and_then(whole),
                _ => None,
            }
            .filter(|_| plain);
            if span.is_none() {
                out.unread += &mark(op);
            }
            *(if to == SEQUENCE { &mut out.first } else { &mut out.second }) = span;
        }
        out
    }

    /// A mark of what chooses the animation of a model, when anything does.
    pub fn of_model(&self) -> String {
        let given = [self.first, self.second].iter().any(|x| *x != Some((0, 0)));
        format!("{}{}{}", self.unread, self.by_hand, if given { mark(&Value::Array(vec![number(self.first), number(self.second)])) } else { String::new() })
    }

    /// How a renderer of the system plays the sheets it draws, the first texture's and the ones laid over it, with a mark
    /// of what of it is not read. `lived` is how long a particle is there.
    pub fn by(&self, r: &Value, lived: f64) -> (Use, Use, String) {
        let mut unread = self.unread.clone();
        let mut first = self.first;
        if let Some(x) = r.get("m_nSequenceOverride") {
            // below zero leaves the particle its own
            match crate::ledger::range(x) {
                Some((_, b)) if b < 0.0 => {}
                _ => {
                    first = whole(x);
                    unread += &mark(x);
                }
            }
        }
        let frames = r.get("m_bAnimateInFPS").and_then(Value::as_bool) == Some(true);
        let rate = r.get("m_flAnimationRate").map_or(Some((0.1, 0.1)), crate::ledger::range).filter(|(a, _)| *a >= 0.0).map(|(a, b)| (a + b) / 2.0);
        let kind = r.get("m_nAnimationType").and_then(Value::as_str).unwrap_or("ANIMATION_TYPE_FIXED_RATE");
        let turns = match kind {
            "ANIMATION_TYPE_FIXED_RATE" => rate.map(|x| x * lived.min(LONG)),
            "ANIMATION_TYPE_FIT_LIFETIME" => rate,
            _ => None,
        };
        if turns.is_none() {
            unread += &self.by_hand;
            unread += &mark(&Value::Object(vec![("how".into(), Value::Str(kind.into())), ("rate".into(), r.get("m_flAnimationRate").cloned().unwrap_or(Value::Null))]));
        }
        let of = |sequences| Use { sequences, turns, frames, part: false };
        (of(first), of(self.second), unread + &mark(&Value::Array(vec![number(first), number(self.second)])))
    }
}

fn number(x: Option<(u32, u32)>) -> Value {
    x.map_or(Value::Null, |(a, b)| Value::Array(vec![Value::Int(a.into()), Value::Int(b.into())]))
}

/// What Valve's effects no longer show of a texture that a mod replaces: `plays` is how they play it, and the mod's is
/// played the same way.
pub fn fainter(ours: &Look, valve: &Look, plays: &[String], fp: &FairPlay) -> Verdict {
    let mut out = Verdict::default();
    if !ours.sheet() && !valve.sheet() || plays.is_empty() {
        out.lost.extend(cue::fainter(&ours.whole, &valve.whole, fp));
    }
    // one that no effect names itself is drawn by a material, and what plays that is not read
    let every = [Use { sequences: None, turns: None, ..Default::default() }];
    let plays: Vec<Use> = if plays.is_empty() { every.to_vec() } else { plays.iter().filter_map(|p| p.parse().ok()).collect() };
    // where only a part of it is seen, a part that is gone may be the one: a square that Valve's fills as it does the rest
    let gone = |(a, b): (Picture, Picture)| b.alpha >= valve.whole.alpha * UNEVEN && cue::fainter(&a, &b, fp).is_some();
    if plays.iter().any(|u| u.part) && ours.patches().zip(valve.patches()).any(gone) {
        out.unjudged.push("a part of it that Valve's fills shows far less, and some of Valve's effects show a part of it alone".into());
    }
    if !ours.sheet() && !valve.sheet() {
        return out;
    }
    for u in &plays {
        let how = match u.sequences {
            Some((a, b)) if a == b => format!("sequence {a}"),
            Some((a, b)) => format!("sequences {a} to {b}"),
            None => "a sequence that is not read".into(),
        };
        let ((a, open), (b, theirs)) = (ours.played(u, UNEVEN), valve.played(u, UNEVEN));
        if let Some(m) = cue::fainter(&a, &b, fp) {
            out.lost.push(format!("{m} (they play {how} of it)"));
        } else if (open || theirs) && !ours.keeps(valve, u, fp) {
            out.unjudged.push(format!("some of its frames show far less than Valve's, and which of them are seen is not read ({how})"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(a: f64) -> Picture {
        Picture { alpha: a, light: a, grey: a, peak: a }
    }

    fn played(clamp: bool, frames: &[f64]) -> Played {
        Played { clamp, speed: frames.len() as f64, frames: frames.iter().map(|a| (1.0, solid(*a))).collect() }
    }

    #[test]
    fn a_sequence_is_what_is_played_of_it() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} {b}");
        let q = played(true, &[0.0, 1.0, 1.0, 0.0]);
        // it does not move, it gets half of the way, all of it, and twice as far as it goes
        near(q.over(0.0).alpha, 0.0);
        near(q.over(0.5).alpha, 0.5);
        near(q.over(1.0).alpha, 0.5);
        near(q.over(2.0).alpha, 0.25);
        // however fast it goes, it comes to its last frame and holds it
        near(played(true, &[0.0, 1.0]).over(f64::MAX).alpha, 1.0);
        near(played(false, &[0.0, 1.0]).over(f64::MAX).alpha, 0.5);
        // one that starts over shows the same again
        let q = played(false, &[0.0, 1.0, 1.0, 0.0]);
        near(q.over(2.0).alpha, 0.5);
        near(q.over(1.5).alpha, 0.5);
        near(q.over(1.25).alpha, 0.4);
        // a frame with no time of its own is only seen where nothing moves, and a sequence with no frames never
        near(Played { clamp: false, speed: 0.0, frames: vec![(0.0, solid(1.0))] }.over(3.0).alpha, 1.0);
        near(played(true, &[]).over(1.0).alpha, 0.0);
    }

    #[test]
    fn a_use_reads_back() {
        for u in [Use::default(), Use { sequences: Some((2, 7)), turns: Some(0.35), frames: true, part: true }, Use { sequences: None, turns: None, frames: false, part: true }] {
            assert_eq!(u.to_string().parse(), Ok(u.clone()), "{u}");
        }
        assert_eq!(Use { turns: Some(0.349), ..Default::default() }.rounded().to_string(), "0-0:0.3");
        for bad in ["", "3", "0-x:1", "0-1:", "0-1:z", "5-2:1", "0-1:nan", "0-1:inf", "0-1:-1"] {
            assert!(bad.parse::<Use>().is_err(), "{bad}");
        }
    }

    #[test]
    fn what_an_effect_plays_is_read_from_all_that_chooses_it() {
        let v = |more: &str, list: &str| resource::kv3::parse_text(&format!("{{ {more} m_Initializers = [ {list} ] }}")).unwrap();
        let r = |s: &str| resource::kv3::parse_text(&format!("{{ {s} }}")).unwrap();
        let of = |system: &Value, renderer: &str| Choice::of(system).by(&r(renderer), 2.0).0.to_string();
        let plain = v("", "");
        assert_eq!(of(&plain, ""), "0-0:0.2");
        assert_eq!(of(&plain, "m_flAnimationRate = 1.5"), "0-0:3");
        assert_eq!(of(&plain, r#"m_flAnimationRate = 1.5 m_nAnimationType = "ANIMATION_TYPE_FIT_LIFETIME" m_bAnimateInFPS = true"#), "0-0:1.5f");
        assert_eq!(of(&plain, r#"m_nAnimationType = "ANIMATION_TYPE_MANUAL_FRAMES""#), "0-0:?");
        assert_eq!(of(&plain, "m_flAnimationRate = -1.0"), "0-0:?");
        assert_eq!(of(&plain, "m_nSequenceOverride = 4.0 m_flAnimationRate = 0.0"), "4-4:0");
        assert_eq!(of(&plain, r#"m_nSequenceOverride = { m_nType = "PF_TYPE_CONTROL_POINT_COMPONENT" }"#), "?:0.2");
        assert_eq!(of(&v("m_nConstantSequenceNumber = 3", ""), ""), "3-3:0.2");
        let random = r#"{ _class = "C_INIT_RandomSequence" m_nSequenceMin = 2 m_nSequenceMax = 5 }"#;
        assert_eq!(of(&v("m_nConstantSequenceNumber = 3", random), ""), "2-5:0.2");
        // the last that writes it says what it is
        assert_eq!(of(&v("", &format!(r#"{random}, {{ _class = "C_INIT_InitFloat" m_InputValue = 1.0 m_nOutputField = 9 }}"#)), ""), "1-1:0.2");
        for unread in [r#"{ _class = "C_INIT_SequenceFromCP" m_nCP = 2 }"#, r#"{ _class = "C_INIT_RandomSequence" m_nSequenceMax = 3 m_WeightedList = [ 1 ] }"#, r#"{ _class = "C_INIT_RemapParticleCountToScalar" m_nFieldOutput = 9 }"#, r#"{ _class = "C_INIT_InitFloat" m_InputValue = -1.0 m_nOutputField = 9 }"#] {
            assert_eq!(of(&v("", unread), ""), "?:0.2", "{unread}");
        }
    }
}
