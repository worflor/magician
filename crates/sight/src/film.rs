//! What a film shows, measured from its own frames and held against what was worked out for it.
//!
//! The forecast says what every cell of the picture is of: the set, the subject, the target, somebody else. The film
//! says what was there. Between them:
//!
//! - **the camera**: the set's edges as worked out must lie on the film's edges, there and not a few cells away;
//! - **the target**: a matte film (the same take with the target painted flat, `matte`) counts it cell by cell;
//! - **what nothing explains**: a big thing with a hard edge that stays off the cast and wasn't there the rest of the
//!   time. A flash only adds light and a change of the weather has no edge, so neither is called a thing;
//! - **blinking**: the subject jumping between two brightnesses while the picture round it doesn't;
//! - **the error red**: the flat red the game draws where a material is missing;
//! - **a part that must stay dark**, lit;
//! - **a second film** of the same take: what differs between the two, cell by cell (`held`).
//!
//! Every number is measured on the frames; where a film can't settle a question the answer is that it can't.

/// Frames of one size, RGB, in order.
pub struct Reel {
    pub w: usize,
    pub h: usize,
    pub fps: f64,
    /// The first frame's second in the film.
    pub from: f64,
    pub data: Vec<u8>,
}

impl Reel {
    pub fn len(&self) -> usize {
        self.data.len().checked_div(self.w * self.h * 3).unwrap_or(0)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn frame(&self, i: usize) -> &[u8] {
        let n = self.w * self.h * 3;
        self.data.get(i * n..(i + 1) * n).unwrap_or(&[])
    }
}

/// How a film's seconds run against its shot's: film second = `zero` + shot second / `speed`.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub zero: f64,
    pub speed: f64,
}

impl Clock {
    pub fn shot_second(&self, r: &Reel, frame: usize) -> f64 {
        (r.from + frame as f64 / r.fps - self.zero) * self.speed
    }
    pub fn frame(&self, r: &Reel, second: f64) -> usize {
        (((self.zero + second / self.speed.max(1e-6) - r.from) * r.fps).round().max(0.0) as usize).min(r.len().saturating_sub(1))
    }
}

/// What a cell of the forecast is of.
pub const NOTHING: u8 = 0;
pub const SET: u8 = 1;
pub const SUBJECT: u8 = 2;
pub const TARGET: u8 = 3;
pub const OTHERS: u8 = 4;

/// The forecast of one moment, at the film's cells.
pub struct Pass {
    /// Seconds into the shot.
    pub t: f64,
    pub is: Vec<u8>,
    /// How far ahead of the lens, along its axis.
    pub far: Vec<f32>,
}

/// Where these were set is in docs/reference/camera.md.
pub mod lines {
    /// How far (in cells) the film's edges may lie from the forecast's.
    pub const OFF: i32 = 3;
    /// How far round a better match is looked for.
    pub const REACH: i32 = 12;
    /// A match stands out from every place farther off by at least this.
    pub const STANDS_OUT: f64 = 0.12;
    /// A match this near the right place (in cells) needs only to be the best one, and a peak: a wall of the same windows
    /// over and over fits almost as well a window along, and falls away between the two like any other.
    pub const CLOSE: i32 = 2;
    /// A peak stands this far above everything four and five cells away from it. 45 right cameras stood 0.095 or more
    /// above it; of 88 wrong ones none that came so close stood more than 0.064.
    pub const PEAK: f64 = 0.08;
    /// Where the set's nearness bends by this share of itself inside a cell, it has an edge.
    pub const BEND: f32 = 0.02;
    /// A paused take has this many cells (of 57,600, on the right) that change from frame to frame, at most: grain.
    pub const RESTS: f64 = 6.0;
    /// So long a run of frames that are each the last one again, to the cell, is no pause and no calm: the game draws
    /// its grain anew in every frame it makes.
    pub const STUCK: f64 = 0.3;
    /// A film that ends this many seconds of the take before its shot does was cut off.
    pub const CUT_OFF: f64 = 0.4;
    /// Fewer cells of edge than this say nothing.
    pub const EDGES: usize = 150;
    /// A cell this far (of 255) from its usual self has changed.
    pub const CHANGED: i32 = 28;
    /// A thing that takes this much of the picture looms.
    pub const LOOMS: f64 = 0.12;
    /// The seconds of film either side that a frame's near past and future are taken from.
    pub const ROUND: f64 = 2.0;
    /// Of a thing's cells, how many get darker somewhere: light alone never does that.
    pub const SOLID: f64 = 0.15;
    /// Of a thing's outline, how much is a hard edge: a change of light has none.
    pub const HARD: f64 = 0.55;
    /// Of the edges the set has behind a thing, how many are gone: light and shade leave them to be seen.
    pub const WIPED: f64 = 0.6;
    /// A pale thing against something dark makes nothing darker: then this much of its outline has to be hard.
    pub const CRISP: f64 = 0.8;
    /// A hard edge: the change goes from nothing to twice this inside a cell or two.
    pub const STEP: f32 = 24.0;
    /// A jump of the subject's brightness (of 255) inside a tenth of a second.
    pub const JUMP: f64 = 22.0;
    /// So many jumps, each against the last, are blinking.
    pub const JUMPS: usize = 4;
    /// A spell and the next of its kind differ by no more than this many times ...
    pub const BEAT: f64 = 2.0;
    /// ... and they go on for this many of the shot's seconds.
    pub const GOES_ON: f64 = 1.0;
    /// Of the subject's cells, the share in the error's flat red that says a material is missing.
    pub const RED: f64 = 0.01;
    /// Of the picture, the share in the error's checkers that says an effect or a texture is missing.
    pub const CHECKERS: f64 = 0.0008;
    /// A part that must stay dark is lit when three quarters of it is no longer under this (of 255) ...
    pub const DARK: f64 = 48.0;
    /// ... and this far above its own usual.
    pub const LIT: f64 = 24.0;
    /// Two films of one take show the same thing where they are this close (of 255), a cell and a frame either way.
    pub const SAME: u8 = 12;
    /// Cells round one the game doesn't repeat that it may roll into the next time.
    pub const ROLLED: usize = 3;
    /// The film's seconds either way that the second film's clock is looked for over.
    pub const SLIPS: f64 = 1.5;
}

/// Whether a frame is the one before it again, to the last cell.
fn again(r: &Reel, f: usize) -> bool {
    f > 0 && r.frame(f) == r.frame(f - 1)
}

/// When the take begins to run in a film that opens on it paused, in the film's seconds. How long a recorder takes to
/// start and a console to be typed into differs from film to film, by more than a second on a busy machine, and
/// everything else is timed from here. Looked for on the right of the picture, off the console. `None` when the
/// film doesn't open on a paused take, or stands still so that the moment is lost.
pub fn begins(r: &Reel) -> Option<f64> {
    let n = r.len();
    let moved: Vec<f64> = (1..n)
        .map(|f| {
            let (a, b) = (r.frame(f - 1), r.frame(f));
            let grey = |v: &[u8], i: usize| v[i * 3..i * 3 + 3].iter().map(|c| i32::from(*c)).sum::<i32>() / 3;
            (0..r.w * r.h).filter(|i| i % r.w * 5 >= r.w * 3 && (grey(a, *i) - grey(b, *i)).abs() > 8).count() as f64
        })
        .collect();
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let (least, next) = ((r.fps * 0.2) as usize, (r.fps * 0.25) as usize);
    let over = |k: usize| 2.0 + 4.0 * mean(&moved[..k]);
    let k = (least..moved.len().saturating_sub(next)).find(|k| mean(&moved[..*k]) <= lines::RESTS && mean(&moved[*k..k + next]) > over(*k))?;
    let first = (k..k + next).find(|i| moved[*i] > over(k))?;
    let mut run = 0;
    let held = (1..=first).any(|f| {
        run = if again(r, f) { run + 1 } else { 0 };
        run as f64 >= r.fps * 0.15
    });
    (!held).then_some(r.from + (first + 1) as f64 / r.fps)
}

/// The seconds of the take a film ends before its shot does, when it was cut off: a recorder stops a moment after.
pub fn ends_early(r: &Reel, c: &Clock, dur: f64) -> Option<f64> {
    Some(dur - c.shot_second(r, r.len())).filter(|s| *s > lines::CUT_OFF)
}

/// Where a film stands still while the take runs on, as (from, to) in the film's seconds: the game or the recorder
/// couldn't keep up, and what happened then isn't on it.
pub fn stuck(r: &Reel, c: &Clock, secs: f64) -> Vec<(f64, f64)> {
    let (a, b) = (c.frame(r, 0.0), c.frame(r, secs));
    let hit: Vec<(usize, bool)> = (a + 1..=b).map(|f| (f, again(r, f))).collect();
    let at = |f: usize| r.from + f as f64 / r.fps;
    spans(&hit, 1).into_iter().map(|(x, y)| (at(x - 1), at(y))).filter(|(x, y)| y - x >= lines::STUCK).collect()
}

/// Whether the camera was where the shot put it.
#[derive(Debug, Clone, PartialEq)]
pub enum Placed {
    /// It was; how many cells off the best match is.
    There(i32, i32),
    /// The set isn't where it was worked out to be.
    Elsewhere,
    /// Not enough of the set's edges to tell.
    CantTell,
}

/// Something wrong with a film, with when and where to look.
#[derive(Debug, Clone, PartialEq)]
pub struct Flaw {
    pub kind: &'static str,
    /// Seconds into the shot.
    pub from: f64,
    pub to: f64,
    /// The film's second where it shows best.
    pub look_at: f64,
    /// How much of the picture (or of the subject) it takes.
    pub share: f64,
    /// Where in the picture: left, top, right, bottom, each 0..1.
    pub place: [f64; 4],
    pub says: String,
}

fn grey(rgb: &[u8]) -> Vec<f32> {
    rgb.as_chunks::<3>().0.iter().map(|p| 0.299 * f32::from(p[0]) + 0.587 * f32::from(p[1]) + 0.114 * f32::from(p[2])).collect()
}

/// How steep a picture is at each cell (Sobel).
fn steep(g: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0; g.len()];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let p = |dx: isize, dy: isize| g[((y as isize + dy) * w as isize + x as isize + dx) as usize];
            let gx = p(1, -1) + 2.0 * p(1, 0) + p(1, 1) - p(-1, -1) - 2.0 * p(-1, 0) - p(-1, 1);
            let gy = p(-1, 1) + 2.0 * p(0, 1) + p(1, 1) - p(-1, -1) - 2.0 * p(0, -1) - p(1, -1);
            out[y * w + x] = gx.hypot(gy) / 8.0;
        }
    }
    out
}

/// Grown by `r` cells every way (`by` true), or shrunk.
fn grow(m: &[bool], w: usize, h: usize, r: usize, by: bool) -> Vec<bool> {
    let line = |m: &[bool], along: usize, across: usize, step: usize, next: usize| {
        let mut out = vec![!by; m.len()];
        for j in 0..across {
            let mut count = 0usize;
            let at = |i: usize| j * next + i * step;
            for i in 0..along + r {
                if i < along && m[at(i)] == by {
                    count += 1;
                }
                if i > 2 * r && m[at(i - 2 * r - 1)] == by {
                    count -= 1;
                }
                if i >= r && count > 0 {
                    out[at(i - r)] = by;
                }
            }
        }
        out
    };
    let across = line(m, w, h, 1, w);
    line(&across, h, w, w, 1)
}

/// Every cell's usual colour over the shot: the middle one of up to 61 frames. A camera that stands still sees the set
/// this way with nobody in front of it, wherever somebody isn't for most of the shot.
pub fn plate(r: &Reel, frames: (usize, usize)) -> Vec<u8> {
    let (a, b) = frames;
    let n = (b - a + 1).min(61);
    let pick: Vec<&[u8]> = (0..n).map(|i| r.frame(a + i * (b - a) / (n - 1).max(1))).collect();
    let rows: Vec<usize> = (0..r.h).collect();
    let out = lint::par::map(&rows, |&y| {
        let mut row = Vec::with_capacity(r.w * 3);
        let mut v = Vec::with_capacity(n);
        for c in y * r.w * 3..(y + 1) * r.w * 3 {
            v.clear();
            v.extend(pick.iter().filter_map(|f| f.get(c)));
            let mid = v.len() / 2;
            row.push(if v.is_empty() { 0 } else { *v.select_nth_unstable(mid).1 });
        }
        row
    });
    out.concat()
}

/// The set's edges in a forecast: where one flat thing ends and another begins, off the cast and off the picture's rim.
/// One over the depth runs in a straight line across anything flat, however slanted, and bends where it ends.
fn edges(p: &Pass, w: usize, h: usize) -> Vec<bool> {
    let rim = lines::REACH as usize + 1;
    let cast: Vec<bool> = p.is.iter().map(|c| *c >= SUBJECT).collect();
    let cast = grow(&cast, w, h, 4, true);
    let near = |i: usize| if p.is[i] == NOTHING { 1e-5 } else { 1.0 / p.far[i].max(1.0) };
    let bends = |i: usize, by: usize| {
        let (a, me, b) = (near(i - by), near(i), near(i + by));
        (a + b - 2.0 * me).abs() > lines::BEND * a.max(me).max(b)
    };
    let mut out = vec![false; w * h];
    for y in rim..h.saturating_sub(rim) {
        for x in rim..w.saturating_sub(rim) {
            let i = y * w + x;
            out[i] = !cast[i] && (bends(i, 1) || bends(i, w));
        }
    }
    out
}

/// Was it filmed from where it was worked out to be? The edges of each moment's forecast are laid on the film's own,
/// moved a few cells every way, and the best place must be the right one.
///
/// `still`: the camera doesn't move, so the picture's usual self is held against one forecast, clear of everywhere the
/// cast goes: an explosion or a passer-by in some of the frames is in none of it.
pub fn placed(r: &Reel, c: &Clock, passes: &[Pass], still: bool) -> Placed {
    let (w, h, reach) = (r.w, r.h, lines::REACH);
    let usual = frames(r, c, passes).filter(|_| still).map(|f| plate(r, f));
    let whole = usual.as_ref().and_then(|_| passes.first()).map(|p| {
        let mut one = Pass { t: p.t, is: p.is.clone(), far: p.far.clone() };
        passes.iter().for_each(|q| one.is.iter_mut().zip(&q.is).filter(|(_, q)| **q >= SUBJECT).for_each(|(o, q)| *o = *q));
        one
    });
    let step = (passes.len() / 6).max(1);
    let some: Vec<&Pass> = whole.as_ref().map_or_else(|| passes.iter().step_by(step).collect(), |p| vec![p]);
    let side = (2 * reach + 1) as usize;
    let scored = lint::par::map(&some, |p| {
        let e: Vec<usize> = edges(p, w, h).iter().enumerate().filter(|(_, e)| **e).map(|(i, _)| i).collect();
        let g = grey(usual.as_deref().unwrap_or_else(|| r.frame(c.frame(r, p.t))));
        let s: Vec<f64> = steep(&g, w, h).iter().map(|v| f64::from(v.sqrt())).collect();
        let n = s.len().max(1) as f64;
        let mean = s.iter().sum::<f64>() / n;
        let sd = (s.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt().max(1e-6);
        // an edge is a cell wide and may fall either side of a line between cells
        let near = |i: usize| s[i].max(s[i.saturating_sub(1)]).max(s[i.saturating_sub(w)]);
        let stands: Vec<f64> = (0..s.len()).map(|i| (near(i) - mean) / sd).collect();
        let mut at = vec![0.0; side * side];
        for (k, v) in at.iter_mut().enumerate() {
            let (dx, dy) = ((k % side) as i32 - reach, (k / side) as i32 - reach);
            *v = e.iter().map(|&i| stands[(i as i32 + dy * w as i32 + dx) as usize]).sum::<f64>();
        }
        (at, e.len())
    });
    let count: usize = scored.iter().map(|s| s.1).sum();
    if count < lines::EDGES {
        return Placed::CantTell;
    }
    let sum: Vec<f64> = (0..side * side).map(|k| scored.iter().map(|s| s.0[k]).sum::<f64>() / count as f64).collect();
    let near = |k: usize| ((k % side) as i32 - reach).abs() <= lines::OFF && ((k / side) as i32 - reach).abs() <= lines::OFF;
    let best = |is: &dyn Fn(usize) -> bool| (0..side * side).filter(|k| is(*k)).max_by(|a, b| sum[*a].total_cmp(&sum[*b])).unwrap_or(0);
    let here = best(&near);
    // the cells next to the right place are half right themselves: they are no rival
    let rival = best(&|k| ((k % side) as i32 - reach).abs() > lines::OFF + 2 || ((k / side) as i32 - reach).abs() > lines::OFF + 2);
    let (dx, dy) = ((here % side) as i32 - reach, (here / side) as i32 - reach);
    let foot = best(&|k| (4..=5).contains(&((k % side) as i32 - reach - dx).abs().max(((k / side) as i32 - reach - dy).abs())));
    let ahead = sum[here] - sum[rival];
    let close = dx.abs().max(dy.abs()) <= lines::CLOSE;
    if ahead > lines::STANDS_OUT || close && ahead > 0.0 && sum[here] > sum[foot] + lines::PEAK {
        Placed::There(dx, dy)
    } else {
        Placed::Elsewhere
    }
}

/// The cells of a matte frame in the target's paint, and in the rest of the hero's.
pub fn painted(rgb: &[u8]) -> (Vec<bool>, Vec<bool>) {
    let is = |f: &dyn Fn(i32, i32, i32) -> bool| rgb.as_chunks::<3>().0.iter().map(|p| f(i32::from(p[0]), i32::from(p[1]), i32::from(p[2]))).collect();
    // light through the game's own tone curve: the paint's channels far above the one it lacks
    (is(&|r, g, b| r > 110 && b > 110 && r.min(b) - g > 70), is(&|r, g, b| g > 110 && g - r.max(b) > 70))
}

/// How much of the target a matte film shows at each moment: the cells that are painted, against the cells it would
/// take with nothing in the way.
pub fn matted(r: &Reel, c: &Clock, t: f64) -> f64 {
    let f = r.frame(c.frame(r, t));
    painted(f).0.iter().filter(|m| **m).count() as f64 / (r.w * r.h) as f64
}

/// Two films of one shot of one take at a moment: how much of what they show isn't the same.
#[derive(Debug, Clone, PartialEq)]
pub struct Differs {
    /// Seconds into the shot.
    pub t: f64,
    /// The moment in each film, in its own seconds.
    pub look_at: [f64; 2],
    /// How much of the picture the subject takes, as worked out.
    pub size: f64,
    /// Cells that differ on and close round the subject, against the cells the subject takes.
    pub on: f64,
    /// Of the rest of the picture, the share that differs.
    pub off: f64,
    /// Of what is on and close round the subject, the share the game draws anew every time (its sparks and smoke): what
    /// differs there says nothing. None when no film of the same files was given to tell it by.
    pub chance: Option<f64>,
    /// `on` and `off` between the two films of the same files: how much differs with nothing changed.
    pub own: Option<[f64; 2]>,
    /// Where the biggest patch on the subject is, or in the rest when there is none on them.
    pub place: [f64; 4],
}

/// The least and the most every cell shows, a cell and a frame either way.
fn around(r: &Reel, f: usize) -> Vec<([u8; 3], [u8; 3])> {
    let near = [r.frame(f.saturating_sub(1)), r.frame(f), r.frame((f + 1).min(r.len().saturating_sub(1)))];
    let wide = |m: &[([u8; 3], [u8; 3])], step: usize, first: &dyn Fn(usize) -> bool, last: &dyn Fn(usize) -> bool| {
        (0..m.len())
            .map(|i| {
                let (mut lo, mut hi) = m[i];
                for j in [(!first(i)).then(|| i - step), (!last(i)).then(|| i + step)].into_iter().flatten() {
                    (0..3).for_each(|k| (lo[k], hi[k]) = (lo[k].min(m[j].0[k]), hi[k].max(m[j].1[k])));
                }
                (lo, hi)
            })
            .collect::<Vec<_>>()
    };
    let one: Vec<([u8; 3], [u8; 3])> = (0..r.w * r.h)
        .map(|i| {
            let of = |pick: &dyn Fn(u8, u8) -> u8| [0, 1, 2].map(|k| near.iter().map(|n| n[i * 3 + k]).reduce(pick).unwrap_or(0));
            (of(&|a, b| a.min(b)), of(&|a, b| a.max(b)))
        })
        .collect();
    let (w, n) = (r.w, r.w * r.h);
    let across = wide(&one, 1, &|i| i % w == 0, &|i| i % w == w - 1);
    wide(&across, w, &|i| i < w, &|i| i + w >= n)
}

/// The cells two frames differ in. Each must be outside everything the other film shows round there, both ways: a hero
/// half a frame further on, a flake of snow or a line a cell to the side is no difference. One that stands alone isn't either.
fn apart(a: &Reel, fa: usize, b: &Reel, fb: usize) -> Vec<bool> {
    let (ra, rb) = (around(a, fa), around(b, fb));
    let out = |v: &[u8], r: &([u8; 3], [u8; 3])| (0..3).any(|k| v[k] < r.0[k].saturating_sub(lines::SAME) || v[k] > r.1[k].saturating_add(lines::SAME));
    let (pa, pb) = (a.frame(fa), b.frame(fb));
    let m: Vec<bool> = (0..a.w * a.h).map(|i| out(&pa[i * 3..], &rb[i]) && out(&pb[i * 3..], &ra[i])).collect();
    let (w, h) = (a.w, a.h);
    let friends = |i: usize| {
        let (x, y) = (i % w, i / w);
        (y.saturating_sub(1)..(y + 2).min(h)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(w)).map(move |x| y * w + x)).filter(|j| m[*j]).count()
    };
    (0..w * h).map(|i| m[i] && friends(i) >= 4).collect()
}

/// How many frames later the second film runs than its clock says, over these moments: where the two are most alike.
/// `was`: what it was before them, for a picture in which nothing moves.
fn late(a: &Reel, ca: &Clock, b: &Reel, cb: &Clock, passes: &[&Pass], was: i64) -> i64 {
    let some: Vec<&Pass> = passes.iter().step_by((passes.len() / 12).max(1)).copied().collect();
    let far = (lines::SLIPS * b.fps) as i64;
    let mut all: Vec<i64> = (-far..=far).collect();
    all.sort_by_key(|n| (n - was).abs());
    let off = lint::par::map(&all, |&n| {
        let mut sum = 0u64;
        for p in &some {
            let f = cb.frame(b, p.t) as i64 + n;
            // what the film doesn't reach is as unlike as can be
            let Some(y) = usize::try_from(f).ok().filter(|f| *f < b.len()) else {
                sum += 20 * (a.w * a.h) as u64;
                continue;
            };
            let (x, y) = (a.frame(ca.frame(a, p.t)), b.frame(y));
            sum += (0..a.w * a.h).step_by(2).map(|i| u64::from((0..3).map(|k| x[i * 3 + k].abs_diff(y[i * 3 + k])).max().unwrap_or(0).min(40))).sum::<u64>();
        }
        sum
    });
    all.iter().zip(off).min_by_key(|x| x.1).map_or(was, |x| *x.0)
}

/// The moments between one standstill and the next. A film that stood still while the game caught its breath runs that
/// much later from there on; until the next one its clock is steady to a frame. So it is set again after each, and
/// nowhere else: a mod that starts something later than the game did is a difference, not a clock.
fn spells<'a>(a: &Reel, ca: &Clock, b: &Reel, cb: &Clock, passes: &'a [Pass]) -> Vec<(i64, Vec<&'a Pass>)> {
    let stood = |r: &Reel, from: usize, to: usize| (from + 1..to).any(|f| again(r, f) && again(r, f + 1));
    let mut out: Vec<(i64, Vec<&Pass>)> = Vec::new();
    let (mut from, mut was) = (0, 0);
    while from < passes.len() {
        // where it stands still is found on the clock as it runs since the last time
        let at = |n: i64, p: &Pass| (cb.frame(b, p.t) as i64 + n).clamp(0, b.len() as i64 - 1) as usize;
        let end = |n: i64| {
            let next = (from + 1..passes.len()).find(|&k| stood(a, ca.frame(a, passes[k - 1].t), ca.frame(a, passes[k].t)) || stood(b, at(n, &passes[k - 1]), at(n, &passes[k])));
            next.unwrap_or(passes.len())
        };
        let mut to = end(was);
        let mut n = late(a, ca, b, cb, &passes[from..to].iter().collect::<Vec<_>>(), was);
        if end(n) != to {
            to = end(n);
            n = late(a, ca, b, cb, &passes[from..to].iter().collect::<Vec<_>>(), n);
        }
        out.push((n, passes[from..to].iter().collect()));
        (from, was) = (to, n);
    }
    out
}

/// Two films of the same shot of the same take: a take plays back the same every time, from the same place, so what
/// differs is what was changed between them, or what the game rolls anew each time: snow, and the sparks and smoke of an
/// ability, which can cover a hero whole. `same`, a second film of what `a` is of, tells the two apart: where those two
/// differ, nothing is said. A moment one of the films stands still at is left out.
pub fn held(a: &Reel, ca: &Clock, b: &Reel, cb: &Clock, passes: &[Pass], same: Option<(&Reel, &Clock)>) -> Option<Vec<Differs>> {
    if [Some(b), same.map(|s| s.0)].into_iter().flatten().any(|r| (a.w, a.h) != (r.w, r.h) || r.len() < 3) || a.len() < 3 {
        return None;
    }
    let (w, h) = (a.w, a.h);
    let lined = |b: &Reel, cb: &Clock| -> Vec<Option<usize>> {
        let late = spells(a, ca, b, cb, passes).into_iter().flat_map(|(n, all)| all.into_iter().map(move |p| (n, p)));
        late.map(|(n, p)| usize::try_from(cb.frame(b, p.t) as i64 + n).ok().filter(|f| *f < b.len() && !again(b, *f))).collect()
    };
    let (other, twin) = (lined(b, cb), same.map(|(c, cc)| lined(c, cc)));
    let at: Vec<usize> = (0..passes.len()).collect();
    let moments = lint::par::map(&at, |&i| {
        let (p, fb) = (&passes[i], other[i]?);
        let fa = ca.frame(a, p.t);
        if again(a, fa) {
            return None;
        }
        // what the game doesn't repeat, and as far round it as its next roll may reach
        let twins = match (same, &twin) {
            (Some((c, _)), Some(t)) => Some(apart(a, fa, c, t[i]?)),
            _ => None,
        };
        let rolled = twins.as_ref().map(|m| grow(m, w, h, lines::ROLLED, true));
        let me: Vec<bool> = p.is.iter().map(|c| *c == SUBJECT || *c == TARGET).collect();
        let cells: Vec<usize> = (0..w * h).filter(|i| me[*i]).collect();
        // the forecast stands them there in one pose: an arm or a leap reaches as far again as a third of them
        let tall = cells.last().map_or(0, |l| l / w - cells[0] / w);
        let zone = grow(&me, w, h, (tall / 3).clamp(3, 40), true);
        let mut m = apart(a, fa, b, fb);
        if let Some(r) = &rolled {
            m.iter_mut().zip(r).for_each(|(m, r)| *m &= !r);
        }
        let near = zone.iter().filter(|z| **z).count().max(1);
        let chance = rolled.map(|r| r.iter().zip(&zone).filter(|(r, z)| **r && **z).count() as f64 / near as f64);
        let count = |m: &[bool]| {
            let on = (0..w * h).filter(|i| m[*i] && zone[*i]).count();
            let off = m.iter().filter(|m| **m).count() - on;
            (on, [(on as f64 / cells.len().max(1) as f64).min(1.0), off as f64 / zone.iter().filter(|z| !**z).count().max(1) as f64])
        };
        let (on, share) = count(&m);
        let best = biggest(&m.iter().zip(&zone).map(|(m, z)| *m && *z == (on > 0)).collect::<Vec<_>>(), w, h);
        let (mut lo, mut hi) = ((w, h), (0, 0));
        best.iter().map(|i| (i % w, i / w)).for_each(|(x, y)| (lo, hi) = ((lo.0.min(x), lo.1.min(y)), (hi.0.max(x + 1), hi.1.max(y + 1))));
        Some(Differs {
            t: p.t,
            size: cells.len() as f64 / (w * h) as f64,
            chance,
            own: twins.map(|m| count(&m).1),
            look_at: [a.from + fa as f64 / a.fps, b.from + fb as f64 / b.fps],
            on: share[0],
            off: share[1],
            place: if best.is_empty() { [0.0; 4] } else { [lo.0 as f64 / w as f64, lo.1 as f64 / h as f64, hi.0 as f64 / w as f64, hi.1 as f64 / h as f64] },
        })
    });
    Some(moments.into_iter().flatten().collect())
}

fn spans(hit: &[(usize, bool)], gap: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &(f, _) in hit.iter().filter(|h| h.1) {
        match out.last_mut() {
            Some(l) if f <= l.1 + gap => l.1 = f,
            _ => out.push((f, f)),
        }
    }
    out
}

/// The biggest patch of a mask: its cells.
fn biggest(m: &[bool], w: usize, h: usize) -> Vec<usize> {
    let mut left = m.to_vec();
    let mut best = Vec::new();
    for start in 0..m.len() {
        if !left[start] {
            continue;
        }
        left[start] = false;
        let (mut all, mut next) = (vec![start], 0);
        while let Some(&i) = all.get(next) {
            next += 1;
            let (x, y) = (i % w, i / w);
            for (ok, j) in [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)] {
                if ok && left[j] {
                    left[j] = false;
                    all.push(j);
                }
            }
        }
        if all.len() > best.len() {
            best = all;
        }
    }
    best
}

/// A changed patch of one frame that isn't the cast.
#[derive(Debug, Clone, Copy, Default)]
struct Patch {
    share: f64,
    solid: f64,
    /// Of the set's edges behind it, the share that is gone; none when there are hardly any.
    wiped: Option<f64>,
    hard: f64,
    place: [f64; 4],
}

fn patch(now: &[u8], usual: &[u8], known: &[bool], w: usize, h: usize) -> Patch {
    let mut most = vec![0.0f32; w * h];
    let mut darker = vec![false; w * h];
    for (i, (a, b)) in now.as_chunks::<3>().0.iter().zip(usual.as_chunks::<3>().0.iter()).enumerate() {
        let d = [0, 1, 2].map(|k| i32::from(a[k]) - i32::from(b[k]));
        most[i] = d.iter().map(|v| v.abs()).max().unwrap_or(0) as f32;
        darker[i] = d.iter().any(|v| *v < -20);
    }
    let m: Vec<bool> = most.iter().zip(known).map(|(d, k)| *d > lines::CHANGED as f32 && !k).collect();
    let m = grow(&grow(&m, w, h, 1, false), w, h, 1, true);
    let cells = biggest(&m, w, h);
    if cells.len() < 12 {
        return Patch::default();
    }
    let mut is = vec![false; w * h];
    cells.iter().for_each(|&i| is[i] = true);
    // its outline, where the cast or the picture's rim doesn't cut it off
    let inner = grow(&is, w, h, 1, false);
    let near = grow(known, w, h, 2, true);
    let s = steep(&most, w, h);
    let (was, seen) = (steep(&grey(usual), w, h), steep(&grey(now), w, h));
    let (mut line, mut hard) = (0usize, 0usize);
    let (mut lo, mut hi) = ((w, h), (0, 0));
    for &i in &cells {
        let (x, y) = (i % w, i / w);
        lo = (lo.0.min(x), lo.1.min(y));
        hi = (hi.0.max(x + 1), hi.1.max(y + 1));
        if !inner[i] && !near[i] && x > 1 && y > 1 && x + 2 < w && y + 2 < h {
            let here = [i, i - 1, i + 1, i - w, i + w];
            // where the set has an edge of its own, light falling on it ends there too
            if here.iter().any(|&j| was[j] > lines::STEP) {
                continue;
            }
            line += 1;
            // the edge of a thing is a step: steep there or a cell either way
            hard += usize::from(here.iter().any(|&j| s[j] > lines::STEP));
        }
    }
    // light falls on what is behind and leaves its edges to be seen; a thing in front wipes them out
    let behind: Vec<usize> = cells.iter().copied().filter(|&i| inner[i] && was[i] > lines::STEP).collect();
    let gone = behind.iter().filter(|&&i| seen[i] < was[i] / 2.0).count();
    Patch {
        share: cells.len() as f64 / (w * h) as f64,
        solid: cells.iter().filter(|i| darker[**i]).count() as f64 / cells.len() as f64,
        wiped: (behind.len() >= 20).then_some(gone as f64 / behind.len() as f64),
        hard: hard as f64 / line.max(1) as f64,
        place: [lo.0 as f64 / w as f64, lo.1 as f64 / h as f64, hi.0 as f64 / w as f64, hi.1 as f64 / h as f64],
    }
}

fn nearest(passes: &[Pass], t: f64) -> Option<&Pass> {
    passes.iter().min_by(|a, b| (a.t - t).abs().total_cmp(&(b.t - t).abs()))
}

/// The frames of a shot itself, without what the recording has before and after.
pub fn frames(r: &Reel, c: &Clock, passes: &[Pass]) -> Option<(usize, usize)> {
    let (a, b) = (c.frame(r, passes.first()?.t), c.frame(r, passes.last()?.t));
    (b > a + 4).then_some((a, b))
}

fn where_in(p: [f64; 4]) -> &'static str {
    let (x, y) = ((p[0] + p[2]) / 2.0, (p[1] + p[3]) / 2.0);
    match ((x * 3.0) as i32, (y * 3.0) as i32) {
        (0, 0) => "top left",
        (1, 0) => "at the top",
        (_, 0) => "top right",
        (0, 1) => "on the left",
        (1, 1) => "in the middle",
        (_, 1) => "on the right",
        (0, _) => "bottom left",
        (1, _) => "at the bottom",
        _ => "bottom right",
    }
}

/// Things that come into a still picture and that nobody of the cast is. Only for a camera that stands still.
///
/// A frame is held against its usual self twice: over the whole shot, which finds what comes and stays, and over the few
/// seconds round it, which finds what flies by while the evening's light goes up and down.
pub fn looming(r: &Reel, c: &Clock, passes: &[Pass]) -> Vec<Flaw> {
    let Some((a, b)) = frames(r, c, passes) else { return Vec::new() };
    let whole = plate(r, (a, b));
    let (half, every) = (((r.fps * lines::ROUND) as usize).max(4), (r.fps as usize).max(1));
    let near: Vec<Vec<u8>> = if b - a <= 2 * half { Vec::new() } else { (a..=b).step_by(every).map(|m| plate(r, (m.saturating_sub(half).max(a), (m + half).min(b)))).collect() };
    let cast: Vec<Vec<bool>> = passes.iter().map(|p| grow(&p.is.iter().map(|c| *c >= SUBJECT).collect::<Vec<_>>(), r.w, r.h, 7, true)).collect();
    // between two moments of the forecast somebody who dashes is in neither place
    let known: Vec<Vec<bool>> = (0..cast.len()).map(|k| (0..r.w * r.h).map(|i| cast[k.saturating_sub(1)..(k + 2).min(cast.len())].iter().any(|c| c[i])).collect()).collect();
    let is = |p: &Patch| {
        let hides = p.wiped.is_none_or(|w| w >= lines::WIPED);
        p.share >= lines::LOOMS && p.hard >= lines::HARD && hides && (p.solid >= lines::SOLID || p.hard >= lines::CRISP && p.wiped.is_some())
    };
    let all: Vec<usize> = (a..=b).collect();
    let got = lint::par::map(&all, |&f| {
        let t = c.shot_second(r, f);
        let k = passes.iter().enumerate().min_by(|x, y| (x.1.t - t).abs().total_cmp(&(y.1.t - t).abs())).map_or(0, |x| x.0);
        let long = patch(r.frame(f), &whole, &known[k], r.w, r.h);
        match near.get(((f - a + every / 2) / every).min(near.len().saturating_sub(1))) {
            Some(n) if !is(&long) => patch(r.frame(f), n, &known[k], r.w, r.h),
            _ => long,
        }
    });
    let hit: Vec<(usize, bool)> = all.iter().zip(&got).map(|(f, p)| (*f, is(p))).collect();
    spans(&hit, (r.fps * 0.2) as usize)
        .into_iter()
        .filter(|(x, y)| y > x)
        .map(|(x, y)| {
            let at = (x..=y).max_by(|i, j| got[i - a].share.total_cmp(&got[j - a].share)).unwrap_or(x);
            let p = got[at - a];
            Flaw {
                kind: "looms",
                from: c.shot_second(r, x),
                to: c.shot_second(r, y),
                look_at: r.from + at as f64 / r.fps,
                share: p.share,
                place: p.place,
                says: format!("something nothing accounts for fills {:.0}% of the picture, {}", p.share * 100.0, where_in(p.place)),
            }
        })
        .collect()
}

fn mean_over(f: &[f32], m: &[bool]) -> Option<f64> {
    let (mut s, mut n) = (0.0, 0usize);
    for (v, _) in f.iter().zip(m).filter(|(_, m)| **m) {
        s += f64::from(*v);
        n += 1;
    }
    (n >= 20).then_some(s / n as f64)
}

/// The subject jumping between bright and dark while the rest of the picture doesn't.
pub fn blinking(r: &Reel, c: &Clock, passes: &[Pass]) -> Option<Flaw> {
    let (a, b) = frames(r, c, passes)?;
    let mine = |p: &Pass| p.is.iter().map(|c| *c == SUBJECT || *c == TARGET).collect::<Vec<bool>>();
    // a cell counts while the subject is on it in the moments either side too: one that runs uncovers what is behind
    let masks: Vec<(Vec<bool>, Vec<bool>)> = (0..passes.len())
        .map(|k| {
            let mut me = mine(&passes[k]);
            for q in [k.wrapping_sub(1), k + 1].iter().filter_map(|q| passes.get(*q)) {
                me.iter_mut().zip(mine(q)).for_each(|(a, b)| *a &= b);
            }
            let near = grow(&mine(&passes[k]), r.w, r.h, 6, true);
            (grow(&me, r.w, r.h, 1, false), near.iter().map(|n| !n).collect())
        })
        .collect();
    let all: Vec<usize> = (a..=b).collect();
    let lit = lint::par::map(&all, |&f| {
        let t = c.shot_second(r, f);
        let k = passes.iter().enumerate().min_by(|x, y| (x.1.t - t).abs().total_cmp(&(y.1.t - t).abs()))?.0;
        let g = grey(r.frame(f));
        Some((mean_over(&g, &masks[k].0)?, mean_over(&g, &masks[k].1)?))
    });
    let gap = ((r.fps * 0.1).round() as usize).max(1);
    // (frame, up or down) of each jump, one for a jump however many frames it takes
    let mut jumps: Vec<(usize, bool)> = Vec::new();
    for i in gap..lit.len() {
        let (Some(was), Some(is)) = (lit[i - gap], lit[i]) else { continue };
        let (me, rest) = (is.0 - was.0, is.1 - was.1);
        if me.abs() >= lines::JUMP && rest.abs() < me.abs() / 3.0 && jumps.last().is_none_or(|j| j.1 != (me > 0.0)) {
            jumps.push((a + i, me > 0.0));
        }
    }
    // a blink keeps a beat: each bright spell is as long as the last, each dark one too, and it goes on. A cast or a
    // dash moves the hero off the pose they were worked out in, and what is behind them shows for a moment: jumps too,
    // of any length, soon over
    let mut best: &[(usize, bool)] = &[];
    for start in 0..jumps.len() {
        let mut end = start + 1;
        while end < jumps.len() {
            let gap = |i: usize| (jumps[i].0 - jumps[i - 1].0) as f64;
            if gap(end) > r.fps * 2.5 || end > start + 2 && !(1.0 / lines::BEAT..=lines::BEAT).contains(&(gap(end) / gap(end - 2))) {
                break;
            }
            end += 1;
        }
        if end - start > best.len() {
            best = &jumps[start..end];
        }
    }
    let (first, last) = (best.first()?.0, best.last()?.0);
    if best.len() < lines::JUMPS || c.shot_second(r, last) - c.shot_second(r, first) < lines::GOES_ON {
        return None;
    }
    let every = 2.0 * (last - first) as f64 / (best.len() - 1) as f64 / r.fps * c.speed;
    Some(Flaw {
        kind: "blinks",
        from: c.shot_second(r, first),
        to: c.shot_second(r, last),
        look_at: r.from + first as f64 / r.fps,
        share: 1.0,
        place: [0.0, 0.0, 1.0, 1.0],
        says: format!("the subject jumps between bright and dark {} times, about every {every:.2} s, and the picture round it doesn't", best.len()),
    })
}

/// The red and orange checkers the game draws an effect or a texture in when what it is made of is missing: both
/// colours at once, anywhere in the picture, with nothing of green or blue in the red.
pub fn checkered(r: &Reel, c: &Clock, passes: &[Pass]) -> Option<Flaw> {
    let (a, b) = frames(r, c, passes)?;
    let some: Vec<usize> = (0..=60).map(|i| a + (b - a) * i / 60).collect();
    let n = (r.w * r.h) as f64;
    let got = lint::par::map(&some, |&f| {
        let (mut red, mut orange, mut p) = (0usize, 0usize, [1.0f64, 1.0, 0.0, 0.0]);
        for (i, x) in r.frame(f).as_chunks::<3>().0.iter().enumerate() {
            let [r0, g, b] = [i32::from(x[0]), i32::from(x[1]), i32::from(x[2])];
            if r0 <= 110 || b * 6 >= r0 {
                continue;
            }
            if g * 6 < r0 {
                red += 1;
            } else if g * 50 > r0 * 11 && g * 2 < r0 {
                orange += 1;
            } else {
                continue;
            }
            let (x, y) = ((i % r.w) as f64 / r.w as f64, (i / r.w) as f64 / r.h as f64);
            p = [p[0].min(x), p[1].min(y), p[2].max(x), p[3].max(y)];
        }
        let (red, orange) = (red as f64 / n, orange as f64 / n);
        (red >= lines::CHECKERS && orange >= red * 0.3 && red >= orange * 0.1).then_some((f, red + orange, p))
    });
    let hit: Vec<(usize, f64, [f64; 4])> = got.into_iter().flatten().collect();
    let worst = hit.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    (hit.len() >= 3).then(|| Flaw {
        kind: "error checkers",
        from: c.shot_second(r, hit[0].0),
        to: c.shot_second(r, hit[hit.len() - 1].0),
        look_at: r.from + worst.0 as f64 / r.fps,
        share: worst.1,
        place: worst.2,
        says: format!("up to {:.0}% of the picture is in the red and orange checkers the game draws where an effect or a texture is missing", (worst.1 * 100.0).max(1.0)),
    })
}

/// The flat red the game draws a surface in when its material is missing, on the subject.
pub fn missing(r: &Reel, c: &Clock, passes: &[Pass]) -> Option<Flaw> {
    let (a, b) = frames(r, c, passes)?;
    let some: Vec<usize> = (0..=40).map(|i| a + (b - a) * i / 40).collect();
    let got = lint::par::map(&some, |&f| {
        let p = nearest(passes, c.shot_second(r, f))?;
        let me: Vec<bool> = grow(&p.is.iter().map(|c| *c == SUBJECT || *c == TARGET).collect::<Vec<_>>(), r.w, r.h, 3, true);
        let on = me.iter().filter(|m| **m).count();
        let red: Vec<(usize, [i32; 3])> = r
            .frame(f)
            .as_chunks::<3>().0.iter()
            .enumerate()
            .filter(|(i, _)| me[*i])
            .map(|(i, p)| (i, [i32::from(p[0]), i32::from(p[1]), i32::from(p[2])]))
            .filter(|(_, p)| p[0] > 150 && p[1].max(p[2]) < p[0] / 4)
            .collect();
        // nothing lights it, so it is one colour all over: a red dress isn't
        let mid = |k: usize| {
            let mut v: Vec<i32> = red.iter().map(|p| p.1[k]).collect();
            v.sort_unstable();
            v.get(v.len() / 2).copied().unwrap_or(0)
        };
        let m = [mid(0), mid(1), mid(2)];
        let flat = red.iter().filter(|p| (0..3).all(|k| (p.1[k] - m[k]).abs() <= 10)).count();
        let share = flat as f64 / on.max(1) as f64;
        (share >= lines::RED && flat * 10 >= red.len() * 6 && flat >= 6).then_some((f, share))
    });
    let hit: Vec<(usize, f64)> = got.into_iter().flatten().collect();
    let worst = hit.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    // one odd frame of a red flash is no missing material
    (hit.len() >= 5).then(|| Flaw {
        kind: "error red",
        from: c.shot_second(r, hit[0].0),
        to: c.shot_second(r, hit[hit.len() - 1].0),
        look_at: r.from + worst.0 as f64 / r.fps,
        share: worst.1,
        place: [0.0, 0.0, 1.0, 1.0],
        says: format!("{:.0}% of the subject is one flat red, the colour the game draws where a material is missing", worst.1 * 100.0),
    })
}

/// A small part of the picture at the film's own size, for a target too fine for the cells the rest is measured at.
pub struct Close {
    pub reel: Reel,
    /// Its corner in the film, and the film's size.
    pub at: (usize, usize),
    pub film: (usize, usize),
    /// The target's cells in it, moment by moment.
    pub masks: Vec<(f64, Vec<bool>)>,
}

/// How far (in the film's own pixels, at 1080 lines) a posed part may be from where it really was.
pub const LOOSE: usize = 40;
/// How much of the picture round a watched part is read (the same pixels): it may sway this far from its forecast.
pub const SWAYS: usize = 120;
/// The surround a dark part is told by and followed by: from this far outside it to this far.
const RIM: (usize, usize) = (3, 12);

/// What a part that must stay dark did over a film.
#[derive(Debug, Clone)]
pub enum Dark {
    /// It was found, and stayed dark but for these.
    Watched(Vec<Flaw>),
    /// The film never shows it dark where it should be, or it is too small: this film doesn't settle it.
    CantTell(String),
}

/// The dark part's own pixels at a moment, and its surround's, about its middle.
struct Shape {
    t: f64,
    middle: (i32, i32),
    inside: Vec<(i32, i32)>,
    rim: Vec<(i32, i32)>,
}

fn shape(t: f64, m: &[bool], w: usize, h: usize, k: f64) -> Shape {
    let size = |v: f64| (v * k).round().max(1.0) as usize;
    let list = |m: &[bool]| m.iter().enumerate().filter(|(_, m)| **m).map(|(i, _)| ((i % w) as i32, (i / w) as i32)).collect::<Vec<_>>();
    // its own rim is half the frame round it, and a pose is never exact
    let inside = list(&grow(m, w, h, size(2.0), false));
    let (near, far) = (grow(m, w, h, size(RIM.0 as f64), true), grow(m, w, h, size(RIM.1 as f64), true));
    let rim = list(&far.iter().zip(&near).map(|(f, n)| *f && !n).collect::<Vec<_>>());
    let n = inside.len().max(1) as i32;
    let middle = (inside.iter().map(|p| p.0).sum::<i32>() / n, inside.iter().map(|p| p.1).sum::<i32>() / n);
    let about = |v: Vec<(i32, i32)>| v.into_iter().map(|(x, y)| (x - middle.0, y - middle.1)).collect();
    Shape { t, middle, inside: about(inside), rim: about(rim) }
}

/// The brightest channel of each pixel.
fn bright(rgb: &[u8]) -> Vec<u8> {
    rgb.as_chunks::<3>().0.iter().map(|p| p[0].max(p[1]).max(p[2])).collect()
}

/// Watch a part that must stay dark. A pose puts it near where it was, not exactly there, so the film says where: the
/// dark patch of its shape with something brighter all round it, near the forecast, in the frame that shows it best.
/// From there it is followed both ways by its surround, which a haze across the part doesn't change, and set straight
/// by the part itself whenever that is dark. Then its brightness is read all the way through.
pub fn dark(x: &Close, c: &Clock) -> Dark {
    let r = &x.reel;
    let (w, h) = (r.w as i32, r.h as i32);
    let k = x.film.1 as f64 / 1080.0;
    let shapes: Vec<Shape> = x.masks.iter().map(|(t, m)| shape(*t, m, r.w, r.h, k)).collect();
    let most = shapes.iter().map(|s| s.inside.len()).max().unwrap_or(0);
    if most < 24 {
        return Dark::CantTell(format!("only {most} of its pixels are clear of its rim in this film: come closer"));
    }
    let (Some(t0), Some(t1)) = (shapes.first().map(|s| s.t), shapes.last().map(|s| s.t)) else { return Dark::CantTell("no moments".into()) };
    let (a, b) = (c.frame(r, t0), c.frame(r, t1));
    let all: Vec<usize> = (a..=b).collect();
    let lit: Vec<Vec<u8>> = lint::par::map(&all, |&f| bright(r.frame(f)));
    // the shape of a moment it is hidden in says nothing: the nearest one it shows in does
    let clear: Vec<&Shape> = shapes.iter().filter(|s| s.inside.len() * 2 >= most).collect();
    let of = |f: usize| -> &Shape {
        let t = c.shot_second(r, f);
        clear.iter().copied().min_by(|p, q| (p.t - t).abs().total_cmp(&(q.t - t).abs())).unwrap_or(&shapes[0])
    };
    let hidden = |f: usize| {
        let t = c.shot_second(r, f);
        shapes.iter().min_by(|p, q| (p.t - t).abs().total_cmp(&(q.t - t).abs())).is_none_or(|s| s.inside.len() * 2 < most)
    };
    let get = |g: &[u8], p: (i32, i32), d: (i32, i32)| {
        let (x, y) = (p.0 + d.0, p.1 + d.1);
        (x >= 0 && y >= 0 && x < w && y < h).then(|| g[(y * w + x) as usize])
    };
    // three quarters of the part is darker than this
    let level = |f: usize, p: (i32, i32)| -> Option<f64> {
        let mut v: Vec<u8> = of(f).inside.iter().map(|d| get(&lit[f - a], p, *d)).collect::<Option<_>>()?;
        let at = v.len() * 3 / 4;
        Some(f64::from(*v.select_nth_unstable(at).1))
    };
    let round = |f: usize, p: (i32, i32)| -> Option<f64> {
        // a quarter of the surround may be as dark as the part: a shadow, a gap
        let mut v: Vec<u8> = of(f).rim.iter().map(|d| get(&lit[f - a], p, *d)).collect::<Option<_>>()?;
        let at = v.len() / 4;
        Some(f64::from(*v.select_nth_unstable(at).1))
    };
    let loose = (LOOSE as f64 * k).ceil() as i32;
    let some: Vec<usize> = all.iter().copied().step_by((all.len() / 40).max(1)).filter(|f| !hidden(*f)).collect();
    let seeds = lint::par::map(&some, |&f| {
        let m = of(f).middle;
        let mut best: Option<(f64, (i32, i32))> = None;
        for dy in (-loose..=loose).step_by(2) {
            for dx in (-loose..=loose).step_by(2) {
                let p = (m.0 + dx, m.1 + dy);
                let (Some(l), Some(o)) = (level(f, p), round(f, p)) else { continue };
                let stands = o - l - 0.5 * f64::from(dx * dx + dy * dy).sqrt() / k;
                if l <= lines::DARK && o >= l + lines::LIT && best.is_none_or(|b| stands > b.0) {
                    best = Some((stands, p));
                }
            }
        }
        best.map(|(s, p)| (s, f, p))
    });
    let Some((_, start, home)) = seeds.into_iter().flatten().max_by(|p, q| p.0.total_cmp(&q.0)) else {
        return Dark::CantTell("nothing near where it should be is dark with something brighter round it, in any frame".into());
    };
    let reach = ((180.0 / r.fps).ceil() * k).ceil() as i32;
    let step = |f: usize, to: usize, p: (i32, i32)| -> (i32, i32) {
        let rim = &of(f).rim;
        let off = |q: (i32, i32)| {
            // what falls outside what was read matches nothing, or the part would be followed out of it
            let s: f64 = rim.iter().map(|d| get(&lit[f - a], p, *d).zip(get(&lit[to - a], q, *d)).map_or(64.0, |(x, y)| f64::from(x.abs_diff(y)))).sum();
            // standing still wins a tie
            s / rim.len().max(1) as f64 + 0.05 * f64::from((q.0 - p.0).abs() + (q.1 - p.1).abs())
        };
        let around = |p: (i32, i32), n: i32| (-n..=n).flat_map(move |y| (-n..=n).map(move |x| (p.0 + x, p.1 + y)));
        let q = around(p, reach).min_by(|a, b| off(*a).total_cmp(&off(*b))).unwrap_or(p);
        let set = around(q, 2).filter_map(|s| Some((level(to, s)?, s))).min_by(|a, b| (a.0 + 0.5 * f64::from((a.1 .0 - q.0).abs() + (a.1 .1 - q.1).abs())).total_cmp(&(b.0 + 0.5 * f64::from((b.1 .0 - q.0).abs() + (b.1 .1 - q.1).abs()))));
        match set {
            Some((l, s)) if l <= lines::DARK => s,
            _ => q,
        }
    };
    let mut path = vec![home; all.len()];
    for f in start + 1..=b {
        path[f - a] = step(f - 1, f, path[f - 1 - a]);
    }
    for f in (a..start).rev() {
        path[f - a] = step(f + 1, f, path[f + 1 - a]);
    }
    let read: Vec<Option<f64>> = all.iter().map(|&f| if hidden(f) || round(f, path[f - a]).is_none() { None } else { level(f, path[f - a]) }).collect();
    let (asked, unread) = all.iter().zip(&read).filter(|(f, _)| !hidden(**f)).fold((0, 0), |n, (_, v)| (n.0 + 1, n.1 + usize::from(v.is_none())));
    if unread * 20 > asked {
        return Dark::CantTell(format!("it was lost for {:.0}% of the film: it went out of the picture, or further from its pose than is looked", 100.0 * unread as f64 / asked as f64));
    }
    let mut sorted: Vec<f64> = read.iter().flatten().copied().collect();
    sorted.sort_by(f64::total_cmp);
    let rest = sorted.get(sorted.len() / 2).copied().unwrap_or(f64::MAX);
    if rest > lines::DARK {
        return Dark::CantTell("it was dark for less than half of the film, so what was followed may not be it: look for yourself".into());
    }
    let hit: Vec<(usize, bool)> = all.iter().zip(&read).map(|(f, v)| (*f, v.is_some_and(|v| v > lines::DARK && v > rest + lines::LIT))).collect();
    let place = |f: usize| {
        let (p, s) = (path[f - a], of(f));
        let mut b = [f64::MAX, f64::MAX, 0.0f64, 0.0f64];
        for d in &s.inside {
            let (px, py) = (f64::from(p.0 + d.0) + x.at.0 as f64, f64::from(p.1 + d.1) + x.at.1 as f64);
            b = [b[0].min(px), b[1].min(py), b[2].max(px + 1.0), b[3].max(py + 1.0)];
        }
        [b[0] / x.film.0 as f64, b[1] / x.film.1 as f64, b[2] / x.film.0 as f64, b[3] / x.film.1 as f64]
    };
    let flaws = spans(&hit, (r.fps * 0.25) as usize)
        .into_iter()
        .filter(|(p, q)| q - p >= 2)
        .map(|(p, q)| {
            let at = (p..=q).max_by(|i, j| read[i - a].unwrap_or(0.0).total_cmp(&read[j - a].unwrap_or(0.0))).unwrap_or(p);
            let v = read[at - a].unwrap_or(0.0);
            Flaw {
                kind: "lit",
                from: c.shot_second(r, p),
                to: c.shot_second(r, q),
                look_at: r.from + at as f64 / r.fps,
                share: v / 255.0,
                place: place(at),
                says: format!("it must stay dark and doesn't: {v:.0} of 255, against {rest:.0} the rest of the time"),
            }
        })
        .collect();
    Dark::Watched(flaws)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 320;
    const H: usize = 180;
    const FPS: f64 = 30.0;

    /// A street: a bright floor, a dark wall with a door and windows, sky. The hero stands left of the middle.
    fn pass(t: f64, shift: usize) -> Pass {
        let (mut is, mut far) = (vec![SET; W * H], vec![0.0; W * H]);
        for y in 0..H {
            for x in 0..W {
                let (i, x) = (y * W + x, x + shift);
                let door = (200..240).contains(&x) && y > 60 && y < 120;
                let window = x % 40 < 14 && y > 20 && y < 44;
                far[i] = if y >= 120 { 20000.0 / (y as f32 - 80.0) } else if door || window { 900.0 } else { 500.0 };
                if y < 12 {
                    (is[i], far[i]) = (NOTHING, 0.0);
                }
            }
        }
        for y in 50..150 {
            for x in 110..140 {
                is[y * W + x] = if y < 70 { TARGET } else { SUBJECT };
                far[y * W + x] = 200.0;
            }
        }
        Pass { t, is, far }
    }

    fn painted_frame(p: &Pass, paint: &dyn Fn(usize, usize, [u8; 3]) -> [u8; 3]) -> Vec<u8> {
        let mut out = Vec::with_capacity(W * H * 3);
        for (i, (is, far)) in p.is.iter().zip(&p.far).enumerate() {
            let was = match *is {
                NOTHING => [20, 25, 40],
                SUBJECT => [90, 140, 80],
                TARGET => [180, 120, 150],
                _ if i / W >= 120 => [150, 170, 220],
                _ if *far > 800.0 => [160, 130, 60],
                _ => [70, 60, 55],
            };
            out.extend(paint(i % W, i / W, was));
        }
        out
    }

    /// Four seconds of the street, a film second of lead before it, with something painted over each frame.
    fn film(paint: &dyn Fn(f64, usize, usize, [u8; 3]) -> [u8; 3]) -> (Reel, Clock, Vec<Pass>) {
        film_of(4, paint)
    }
    fn film_of(secs: u32, paint: &dyn Fn(f64, usize, usize, [u8; 3]) -> [u8; 3]) -> (Reel, Clock, Vec<Pass>) {
        let clock = Clock { zero: 1.0, speed: 1.0 };
        let passes: Vec<Pass> = (0..=secs * 5).map(|k| pass(f64::from(k) * 0.2, 0)).collect();
        let frames = ((f64::from(secs) + 1.2) * FPS) as usize;
        let one = pass(0.0, 0);
        let data = (0..frames).flat_map(|f| painted_frame(&one, &|x, y, c| paint(f as f64 / FPS - 1.0, x, y, c))).collect();
        (Reel { w: W, h: H, fps: FPS, from: 0.0, data }, clock, passes)
    }
    fn plain(_: f64, _: usize, _: usize, c: [u8; 3]) -> [u8; 3] {
        c
    }

    /// The street with a hero who sways, snow that falls another way in every film, and the hero painted `paint`.
    fn swaying(late: f64, snow: usize, paint: [u8; 3]) -> Reel {
        let one = pass(0.0, 0);
        let data = (0..(7.0 * FPS) as usize).flat_map(|f| {
            let t = f as f64 / FPS - 2.0 - late;
            let dx = (6.0 * (t * 3.0).sin()).round() as i64;
            painted_frame(&one, &|x, y, c| {
                // no two frames of it alike, or two films would be lined up by their snow
                let flake = (x * 31 + y * 17 + (f * 41 + snow * 7919) * (f + 3 * snow + 1)).wrapping_mul(2_654_435_761) >> 7;
                if flake.is_multiple_of(211) {
                    return [250; 3];
                }
                let on = (50..150).contains(&y) && (110..140).contains(&(x as i64 - dx));
                if on && y > 100 { paint } else if on { [90, 140, 80] } else if (50..150).contains(&y) && (110..140).contains(&x) { [70, 60, 55] } else { c }
            })
        });
        Reel { w: W, h: H, fps: FPS, from: 0.0, data: data.collect() }
    }

    #[test]
    fn two_films_of_one_take_differ_where_something_was_changed_and_nowhere_else() {
        let clock = Clock { zero: 2.0, speed: 1.0 };
        let passes: Vec<Pass> = (0..=15).map(|k| pass(f64::from(k) * 0.2, 0)).collect();
        let was = swaying(0.0, 0, [60, 60, 90]);
        // the same again, 0.7 s later on the film than its clock says, and another evening's snow
        let same = held(&was, &clock, &swaying(0.7, 3, [60, 60, 90]), &clock, &passes, None).unwrap();
        let later = |m: &Differs| m.look_at[1] - m.look_at[0];
        assert!(same.len() == passes.len() && same.iter().all(|m| (later(m) - 0.7).abs() < 0.02), "{same:?}");
        assert!(same.iter().all(|m| m.on == 0.0 && m.off == 0.0), "{same:?}");
        // other trousers: half of him, there and nowhere else
        let other = held(&was, &clock, &swaying(-0.4, 5, [60, 90, 60]), &clock, &passes, None).unwrap();
        assert!(other.iter().all(|m| (later(m) + 0.4).abs() < 0.02), "{other:?}");
        for m in &other {
            assert!((0.4..0.6).contains(&m.on) && m.off == 0.0, "{m:?}");
            assert!(m.place[1] > 0.5 && m.place[3] < 0.85, "{m:?}");
        }
        // a sign that says something else is a change of the street, not of the hero
        let mut sign = swaying(0.0, 0, [60, 60, 90]);
        for f in 0..sign.len() {
            (70..100).flat_map(|y| (250..290).map(move |x| y * W + x)).for_each(|i| sign.data[(f * W * H + i) * 3] = 220);
        }
        let street = held(&was, &clock, &sign, &clock, &passes, None).unwrap();
        assert!(street.iter().all(|m| m.on == 0.0 && m.off > 0.015 && m.place[0] > 0.75), "{street:?}");
    }

    #[test]
    fn a_film_too_narrow_to_be_placed_is_no_panic() {
        for (w, h) in [(10, 30), (30, 10), (1, 1)] {
            let r = Reel { w, h, fps: 10.0, from: 0.0, data: vec![0; w * h * 3] };
            let p = Pass { t: 0.0, is: vec![0; w * h], far: vec![100.0; w * h] };
            for still in [false, true] {
                assert_eq!(placed(&r, &Clock { zero: 0.0, speed: 1.0 }, std::slice::from_ref(&p), still), Placed::CantTell);
            }
        }
    }

    #[test]
    fn what_the_game_rolls_anew_is_no_change_when_a_third_film_says_so() {
        let clock = Clock { zero: 2.0, speed: 1.0 };
        let passes: Vec<Pass> = (0..=15).map(|k| pass(f64::from(k) * 0.2, 0)).collect();
        // sparks over his chest from the first second on, somewhere else in every film
        let sparks = |mut r: Reel, seed: usize| {
            for f in 90..r.len() {
                (55..95).flat_map(|y| (105..145).map(move |x| (x, y))).for_each(|(x, y)| {
                    if ((x / 6) * 31 + (y / 6) * 17 + seed * 7919 + (f / 9) * 131).wrapping_mul(2_654_435_761) >> 9 & 3 == 0 {
                        r.data[(f * W * H + y * W + x) * 3..][..3].copy_from_slice(&[80, 120, 255]);
                    }
                });
            }
            r
        };
        let film = |seed: usize, paint| sparks(swaying(0.0, seed, paint), seed);
        let (was, twin) = (film(0, [60, 60, 90]), film(1, [60, 60, 90]));
        let late = |m: &&Differs| m.t > 1.2;
        let two = held(&was, &clock, &film(2, [60, 60, 90]), &clock, &passes, None).unwrap();
        assert!(two.iter().filter(late).filter(|m| m.on > 0.05).count() > 5 && two.iter().all(|m| m.chance.is_none()), "two films alone can't tell: {two:?}");
        let three = held(&was, &clock, &film(2, [60, 60, 90]), &clock, &passes, Some((&twin, &clock))).unwrap();
        let luck = |m: &Differs| m.own.unwrap()[0] * 0.3;
        assert!(three.iter().all(|m| m.on <= luck(m).max(0.02) && m.off == 0.0), "{:?}", three.iter().map(|m| (m.t, m.on, m.own, m.chance)).collect::<Vec<_>>());
        let clouded = |from: f64, to: f64| three.iter().filter(|m| (from..to).contains(&m.t) && m.chance.unwrap() > 0.0).count();
        assert!(clouded(0.0, 0.9) == 0 && clouded(0.9, 9.0) > 6, "{:?}", three.iter().map(|m| (m.t, m.chance)).collect::<Vec<_>>());
        // his trousers are told through the sparks above them
        let other = held(&was, &clock, &film(3, [60, 110, 60]), &clock, &passes, Some((&twin, &clock))).unwrap();
        assert!(other.iter().all(|m| m.size > 0.0 && m.on > 0.3 && m.place[1] > 0.45), "{other:?}");
    }

    #[test]
    fn a_moment_a_film_stands_still_at_is_not_held_against_anything() {
        let clock = Clock { zero: 2.0, speed: 1.0 };
        let passes: Vec<Pass> = (0..=15).map(|k| pass(f64::from(k) * 0.2, 0)).collect();
        let (was, mut held_up) = (swaying(0.0, 0, [60, 60, 90]), swaying(0.0, 1, [60, 60, 90]));
        let n = W * H * 3;
        let still = held_up.frame(90).to_vec();
        (91..120).for_each(|f| held_up.data[f * n..(f + 1) * n].copy_from_slice(&still));
        let got = held(&was, &clock, &held_up, &clock, &passes, None).unwrap();
        assert!(got.len() < passes.len() && got.iter().all(|m| !(1.05..1.95).contains(&m.t) && m.on == 0.0), "{got:?}");
        assert_eq!(held(&was, &clock, &Reel { w: 2, h: 2, fps: FPS, from: 0.0, data: vec![0; 120] }, &clock, &passes, None), None);
    }

    #[test]
    fn a_film_the_game_hitched_in_is_timed_again_from_there() {
        let clock = Clock { zero: 2.0, speed: 1.0 };
        let passes: Vec<Pass> = (0..=15).map(|k| pass(f64::from(k) * 0.2, 0)).collect();
        let (was, mut hitched) = (swaying(0.0, 0, [60, 60, 90]), swaying(0.0, 1, [60, 60, 90]));
        // half a second of one frame, and the take goes on from there
        let n = W * H * 3;
        let held_up = hitched.frame(100).repeat(15);
        hitched.data.splice(101 * n..101 * n, held_up);
        let got = held(&was, &clock, &hitched, &clock, &passes, None).unwrap();
        assert!(got.len() >= 13 && got.iter().all(|m| m.on == 0.0 && m.off == 0.0), "{got:?}");
        let later = |t: f64| got.iter().filter(|m| (m.t - t).abs() < 0.05).map(|m| m.look_at[1] - m.look_at[0]).next().unwrap();
        assert!(later(0.6).abs() < 0.05 && (later(2.6) - 0.5).abs() < 0.05, "to a frame: {got:?}");
        // a mod that starts it later than the game did is no hitch: it is told
        let mut slow = swaying(0.0, 2, [60, 60, 90]);
        let from = swaying(0.3, 2, [60, 60, 90]);
        slow.data[120 * n..].copy_from_slice(&from.data[120 * n..]);
        assert!(held(&was, &clock, &slow, &clock, &passes, None).unwrap().iter().any(|m| m.t > 2.0 && m.on > 0.02));
    }

    #[test]
    fn growing_and_shrinking_are_by_so_many_cells() {
        let mut m = vec![false; 81];
        m[40] = true;
        let g = grow(&m, 9, 9, 2, true);
        assert_eq!(g.iter().filter(|c| **c).count(), 25);
        assert_eq!(grow(&g, 9, 9, 2, false), m);
        // a mask that fills the picture isn't eaten from its rim
        assert!(grow(&[true; 81], 9, 9, 2, false).iter().all(|c| *c));
    }

    /// Three seconds from a recording's first frame: a paused street under its grain, that runs from `at` on. Every
    /// frame of `held` is the one before it.
    fn opening_of(at: f64, held: std::ops::Range<f64>, quiet: bool) -> Reel {
        let one = pass(0.0, 0);
        let mut shown = 0;
        let data = (0..(3.0 * FPS) as usize).flat_map(|f| {
            let t = f as f64 / FPS;
            if !held.contains(&t) {
                shown = f;
            }
            let runs = shown as f64 / FPS >= at;
            painted_frame(&one, &|x, y, c| {
                let grain = u8::from((x * 7 + y * 13 + shown * 5) % 23 == 0);
                let snow = (runs || !quiet) && (x * 31 + y * 17 + shown * 41) % (if runs && !quiet { 61 } else { 997 }) == 0;
                if snow { [250; 3] } else { c.map(|v| v + grain) }
            })
        });
        Reel { w: W, h: H, fps: FPS, from: 0.0, data: data.collect() }
    }

    #[test]
    fn a_film_says_when_its_take_began_to_run() {
        for at in [0.5, 1.4] {
            let b = begins(&opening_of(at, 9.0..9.0, true)).expect("it opens paused");
            assert!((b - at).abs() < 0.05, "{b} for {at}");
        }
        // one that was running already, one that never ran, and one that stood still over the moment itself
        assert_eq!(begins(&opening_of(0.0, 9.0..9.0, false)), None);
        assert_eq!(begins(&opening_of(1.4, 9.0..9.0, false)), None, "it only got livelier");
        assert_eq!(begins(&opening_of(9.0, 9.0..9.0, true)), None);
        assert_eq!(begins(&opening_of(0.6, 0.4..1.0, true)), None);
    }

    #[test]
    fn a_picture_with_no_inside_has_nothing_steep() {
        for (w, h) in [(0, 0), (0, 3), (1, 3), (3, 1), (2, 2)] {
            assert!(steep(&vec![1.0; w * h], w, h).iter().all(|x| *x == 0.0), "{w}x{h}");
        }
    }

    #[test]
    fn a_film_that_was_cut_off_says_how_much_of_the_shot_it_lacks() {
        let c = Clock { zero: 2.0, speed: 0.5 };
        let of = |secs: usize| Reel { w: 2, h: 2, fps: 10.0, from: 1.0, data: vec![0; 2 * 2 * 3 * 10 * secs] };
        assert_eq!(ends_early(&of(5), &c, 2.0), None, "six seconds in, the shot's two at half speed are over");
        assert!(ends_early(&of(3), &c, 2.0).is_some_and(|s| (s - 1.0).abs() < 1e-9));
    }

    #[test]
    fn a_film_that_stands_still_is_told_from_a_calm_one() {
        let c = Clock { zero: 0.5, speed: 0.5 };
        let s = stuck(&opening_of(0.0, 1.0..1.6, true), &c, 1.0);
        assert!(s.len() == 1 && (s[0].0 - 1.0).abs() < 0.06 && (s[0].1 - 1.6).abs() < 0.06, "{s:?}");
        assert!(stuck(&opening_of(9.0, 9.0..9.0, true), &c, 1.0).is_empty(), "grain alone is a picture that runs");
        assert!(stuck(&opening_of(0.0, 1.0..1.2, true), &c, 1.0).is_empty(), "a hitch");
        assert!(stuck(&opening_of(0.0, 2.6..3.0, true), &c, 1.0).is_empty(), "after the shot");
    }

    #[test]
    fn somebody_who_dashes_between_two_moments_is_no_stranger() {
        // one of the cast crosses the picture; the forecast has them at two moments, and they were quicker than that
        let (_, c, mut p) = film(&plain);
        for (at, x0) in [(2.0, 170), (2.2, 240)] {
            let q = p.iter_mut().find(|q| (q.t - at).abs() < 1e-6).expect("a moment");
            for y in 40..170 {
                (x0..x0 + 70).for_each(|x| q.is[y * W + x] = OTHERS);
            }
        }
        let (r, ..) = film(&|t, x, y, c| {
            let x0 = if t < 2.02 { 170 } else { 240 };
            if (2.0..2.28).contains(&t) && (x0..x0 + 70).contains(&x) && (40..170).contains(&y) { [230, 200, 120] } else { c }
        });
        assert!(looming(&r, &c, &p).is_empty(), "{:?}", looming(&r, &c, &p));
    }

    #[test]
    fn a_floor_seen_edge_on_has_no_edges_and_a_corner_has() {
        // a floor to the horizon, its depth leaping from row to row, and from column 160 a wall that turns away
        let far = (0..W * H).map(|i| {
            let (x, y) = ((i % W) as f32, (i / W) as f32);
            let floor = 9000.0 / (y - 60.0).max(0.9);
            let wall = if x < 160.0 { 700.0 } else { 700.0 * 30.0 / (x - 130.0) };
            floor.min(wall)
        });
        let e = edges(&Pass { t: 0.0, is: vec![SET; W * H], far: far.collect() }, W, H);
        let at = |x: usize, y: usize| e[y * W + x];
        assert!((30..150).all(|x| (100..160).all(|y| !at(x, y))), "the floor");
        assert!((20..60).all(|y| (158..=162).filter(|x| at(*x, y)).count() > 0 && !at(100, y) && !at(200, y)), "the corner");
    }

    #[test]
    fn a_wall_of_the_same_windows_is_still_filmed_from_where_it_was() {
        // eleven cells along, every window falls on the next one; only the drainpipe says which is which
        let wall = |shift: usize| {
            let far = (0..W * H).map(|i| {
                let (x, y) = (i % W + shift, i / W);
                if x % 11 < 5 && y % 20 < 11 || (200..203).contains(&x) { 900.0 } else { 500.0 }
            });
            vec![Pass { t: 1.0, is: vec![SET; W * H], far: far.collect() }]
        };
        let (_, c, _) = film(&plain);
        let frames = (5.2 * FPS) as usize;
        let data = painted_frame(&wall(0)[0], &|_, _, c| c).repeat(frames);
        let r = Reel { w: W, h: H, fps: FPS, from: 0.0, data };
        assert_eq!(placed(&r, &c, &wall(0), true), Placed::There(0, 0));
        assert!(matches!(placed(&r, &c, &wall(1), true), Placed::There(1, _)));
        // half a window along nothing of it fits
        assert_eq!(placed(&r, &c, &wall(5), true), Placed::Elsewhere);
    }

    #[test]
    fn a_film_from_the_right_place_is_told_from_one_that_is_not() {
        let (r, c, p) = film(&plain);
        assert_eq!(placed(&r, &c, &p, true), Placed::There(0, 0));
        // two cells off is still the place; twenty are not, and the offset isn't passed off as a match
        let near: Vec<Pass> = p.iter().map(|p| pass(p.t, 2)).collect();
        assert!(matches!(placed(&r, &c, &near, true), Placed::There(2, _)), "{:?}", placed(&r, &c, &near, true));
        let far: Vec<Pass> = p.iter().map(|p| pass(p.t, 9)).collect();
        assert_eq!(placed(&r, &c, &far, false), Placed::Elsewhere);
        // a menu over everything
        let (menu, ..) = film(&|_, x, y, _| if (x / 23 + y / 17) % 2 == 0 { [30; 3] } else { [200; 3] });
        assert_eq!(placed(&menu, &c, &p, false), Placed::Elsewhere);
        // a bare wall has nothing to go by
        let bare: Vec<Pass> = p.iter().map(|p| Pass { t: p.t, is: vec![SET; W * H], far: vec![300.0; W * H] }).collect();
        assert_eq!(placed(&r, &c, &bare, true), Placed::CantTell);
    }

    fn card(from: f64, to: f64, half: usize) -> impl Fn(f64, usize, usize, [u8; 3]) -> [u8; 3] {
        move |t, x, y, c| if (from..to).contains(&t) && x.abs_diff(240) < half && y.abs_diff(100) < half { [230, 200, 120] } else { c }
    }

    #[test]
    fn a_thing_that_grows_to_a_third_of_the_screen_looms_and_a_small_one_does_not() {
        let (r, c, p) = film(&card(2.0, 2.2, 70));
        let f = looming(&r, &c, &p);
        assert_eq!(f.len(), 1, "{f:?}");
        assert!((f[0].from - 2.0).abs() < 0.05 && (f[0].to - 2.2).abs() < 0.06 && f[0].share > 0.25, "{f:?}");
        assert!(f[0].place[0] > 0.4 && f[0].place[2] > 0.9, "{f:?}");
        let (r, c, p) = film(&card(2.0, 2.2, 20));
        assert!(looming(&r, &c, &p).is_empty());
        // the same out of a broad soft shadow that fell seconds before: only the seconds round it say what is usual
        let by = card(7.0, 7.2, 70);
        let (r, c, p) = film_of(8, &|t, x, y, c| {
            let (now, far) = (by(t, x, y, c), (x as f64 - 230.0).hypot(y as f64 - 100.0));
            if now == c && t > 4.6 { c.map(|v| (f64::from(v) * (0.2 + 0.8 * (far / 220.0).min(1.0))) as u8) } else { now }
        });
        let f = looming(&r, &c, &p);
        assert!(f.len() == 1 && (f[0].from - 7.0).abs() < 0.05, "{f:?}");
        // one that comes and stays is there to the end, though the seconds round it have got used to it
        let (r, c, p) = film_of(8, &card(4.5, 9.9, 70));
        let f = looming(&r, &c, &p);
        assert!(f.len() == 1 && f[0].from < 4.6 && f[0].to > 7.9, "{f:?}");
    }

    #[test]
    fn a_pale_thing_against_the_dark_is_told_from_light_by_what_it_hides() {
        // nothing gets darker under either: one hides the wall's windows and door, the other lights them
        let at = |x: usize, y: usize| x.abs_diff(200) < 80 && y.abs_diff(60) < 55;
        let (r, c, p) = film(&|t, x, y, c| if (2.0..2.3).contains(&t) && at(x, y) { [250, 235, 240] } else { c });
        assert_eq!(looming(&r, &c, &p).len(), 1, "{:?}", looming(&r, &c, &p));
        let (r, c, p) = film(&|t, x, y, c| if (2.0..2.3).contains(&t) && at(x, y) { c.map(|v| v.saturating_add(60)) } else { c });
        assert!(looming(&r, &c, &p).is_empty(), "{:?}", looming(&r, &c, &p));
    }

    #[test]
    fn a_flash_a_change_of_light_and_the_hero_are_not_strangers() {
        // light only adds, whatever its shape
        let (r, c, p) = film(&|t, x, y, c| if (2.0..2.4).contains(&t) && x.abs_diff(230) < 70 && y.abs_diff(90) < 70 { c.map(|v| v.saturating_add(90)) } else { c });
        assert!(looming(&r, &c, &p).is_empty(), "{:?}", looming(&r, &c, &p));
        // dusk creeping over the floor: darker, but without an edge
        let (r, c, p) = film(&|t, x, _, c| if t > 3.0 { c.map(|v| (f64::from(v) * (1.0 - 0.6 * (x as f64 / W as f64))) as u8) } else { c });
        assert!(looming(&r, &c, &p).is_empty(), "{:?}", looming(&r, &c, &p));
        // a soft shadow on the bare floor, where there is nothing behind it to be hidden
        let (r, c, p) = film(&|t, x, y, c| {
            let far = (x as f64 - 230.0).hypot((y as f64 - 178.0) * 2.0);
            if (2.0..2.5).contains(&t) && y > 121 { c.map(|v| (f64::from(v) * (0.4 + 0.6 * (far / 130.0).min(1.0))) as u8) } else { c }
        });
        assert!(looming(&r, &c, &p).is_empty(), "{:?}", looming(&r, &c, &p));
        let (r, c, p) = film(&|t, x, y, c| if t > 1.0 && (108..142).contains(&x) && (48..152).contains(&y) { [10; 3] } else { c });
        assert!(looming(&r, &c, &p).is_empty());
    }

    fn on_hero(x: usize, y: usize) -> bool {
        (110..140).contains(&x) && (50..150).contains(&y)
    }

    #[test]
    fn a_hero_that_blinks_is_found_with_its_beat_and_a_lamp_beside_it_is_not() {
        let (r, c, p) = film(&|t, x, y, c| if on_hero(x, y) && t.rem_euclid(1.0) < 0.5 { [250; 3] } else { c });
        let f = blinking(&r, &c, &p).expect("it blinks");
        assert!(f.says.contains("about every 1.0"), "{}", f.says);
        // the whole street flickering is a lamp's doing
        let (r, c, p) = film(&|t, _, _, c| if t.rem_euclid(1.0) < 0.5 { c.map(|v| v.saturating_add(70)) } else { c });
        assert_eq!(blinking(&r, &c, &p), None);
        // lighting up once and going out again isn't blinking
        let (r, c, p) = film(&|t, x, y, c| if on_hero(x, y) && (1.0..2.0).contains(&t) { [250; 3] } else { c });
        assert_eq!(blinking(&r, &c, &p), None);
        assert_eq!(blinking(&film(&plain).0, &c, &p), None);
        // short and long spells are a beat as well
        let (r, c, p) = film(&|t, x, y, c| if on_hero(x, y) && t.rem_euclid(1.0) < 0.2 { [250; 3] } else { c });
        assert!(blinking(&r, &c, &p).is_some());
        // a dash across something bright: jumps close together, over in half a second; and flashes with no beat
        let (r, c, p) = film(&|t, x, y, c| if on_hero(x, y) && (1.0..1.6).contains(&t) && t.rem_euclid(0.3) < 0.15 { [250; 3] } else { c });
        assert_eq!(blinking(&r, &c, &p), None);
        let (r, c, p) = film(&|t, x, y, c| if on_hero(x, y) && [(0.5, 0.7), (1.0, 1.9), (3.3, 3.5)].iter().any(|s| (s.0..s.1).contains(&t)) { [250; 3] } else { c });
        assert_eq!(blinking(&r, &c, &p), None);
    }

    #[test]
    fn the_errors_flat_red_is_found_and_a_red_dress_is_not() {
        let (r, c, p) = film(&|_, x, y, c| if on_hero(x, y) && y < 80 { [255, 0, 0] } else { c });
        let f = missing(&r, &c, &p).expect("it is red");
        assert!(f.share > 0.1, "{f:?}");
        let (r, c, p) = film(&|_, x, y, c| if on_hero(x, y) { [150 + (x * 7 % 90) as u8, (y % 30) as u8, 20] } else { c });
        assert_eq!(missing(&r, &c, &p), None);
        assert_eq!(missing(&film(&plain).0, &c, &p), None);
        // a dozen cells of it are a jewel
        let (r, c, p) = film(&|_, x, y, c| if (120..124).contains(&x) && (90..93).contains(&y) { [255, 0, 0] } else { c });
        assert_eq!(missing(&r, &c, &p), None);
    }

    #[test]
    fn checkers_flying_by_are_found_and_a_red_or_an_orange_sign_is_not() {
        let at = |t: f64, x: usize, y: usize| t > 1.0 && t < 2.0 && x.abs_diff(250) < 9 && y.abs_diff(60) < 9;
        let (r, c, p) = film(&|t, x, y, c| if at(t, x, y) { if (x / 3 + y / 3) % 2 == 0 { [180, 2, 0] } else { [180, 70, 0] } } else { c });
        let f = checkered(&r, &c, &p).expect("it is there");
        assert!(f.from > 0.9 && f.to < 2.1 && f.place[0] > 0.7 && f.place[3] < 0.5, "{f:?}");
        for sign in [[180, 2, 0], [180, 70, 0]] {
            let (r, c, p) = film(&|t, x, y, c| if at(t, x, y) { sign } else { c });
            assert_eq!(checkered(&r, &c, &p), None);
        }
    }

    #[test]
    fn a_dark_part_that_sways_is_kept_hold_of_with_a_haze_over_it() {
        // the opening drifts 30 pixels over the film, and the haze comes at the far end of its way
        let mut x = opening(&|_| 6);
        for f in 0..150usize {
            let (left, v) = (45 + f / 5, if (110..125).contains(&f) { 130 } else { 6 });
            for y in 0..100 {
                for px in 0..120 {
                    let hole = (left..left + 12).contains(&px) && (44..56).contains(&y);
                    let rim = (left - 5..left + 17).contains(&px) && (39..61).contains(&y);
                    let i = (f * 100 * 120 + y * 120 + px) * 3;
                    x.reel.data[i..i + 3].copy_from_slice(&if hole { [v, v / 2, v / 3] } else if rim { [200, 205, 210] } else if px < 24 { [8; 3] } else { [150, 140, 160] });
                }
            }
        }
        let Dark::Watched(f) = dark(&x, &Clock { zero: 0.0, speed: 1.0 }) else { panic!("it can tell") };
        assert_eq!(f.len(), 1, "{f:?}");
        assert!((f[0].from - 110.0 / FPS).abs() < 0.05 && (f[0].to - 124.0 / FPS).abs() < 0.05, "{f:?}");
    }

    /// A black opening 12 pixels wide in something pale, 9 to the right of where it was worked out to be, with black
    /// cloth 30 to the left.
    fn opening(lit: &dyn Fn(f64) -> u8) -> Close {
        let (w, h) = (120, 100);
        let clock = Clock { zero: 0.0, speed: 1.0 };
        let mut data = Vec::new();
        for f in 0..150 {
            let v = lit(f as f64 / FPS);
            for y in 0..h {
                for x in 0..w {
                    let hole = (63..75).contains(&x) && (44..56).contains(&y);
                    data.extend(if hole { [v, v / 2, v / 3] } else if x < 24 { [8; 3] } else { [210, 190, 180] });
                }
            }
        }
        let mask: Vec<bool> = (0..w * h).map(|i| (54..66).contains(&(i % w)) && (44..56).contains(&(i / w))).collect();
        let reel = Reel { w, h, fps: FPS, from: clock.zero, data };
        Close { reel, at: (900, 500), film: (1920, 1080), masks: (0..=24).map(|k| (f64::from(k) * 0.2, mask.clone())).collect() }
    }

    #[test]
    fn a_dark_part_is_followed_to_where_it_is_and_a_haze_across_it_is_found() {
        let c = Clock { zero: 0.0, speed: 1.0 };
        assert!(matches!(dark(&opening(&|_| 6), &c), Dark::Watched(f) if f.is_empty()));
        let Dark::Watched(f) = dark(&opening(&|t| if (3.0..3.5).contains(&t) { 140 } else { 6 }), &c) else { panic!("it can tell") };
        assert_eq!(f.len(), 1, "{f:?}");
        assert!((f[0].from - 3.0).abs() < 0.05 && (f[0].to - 3.5).abs() < 0.06, "{f:?}");
        // the place given is where the opening is, not where it was worked out to be
        assert!((f[0].place[0] * 1920.0 - 963.0).abs() < 4.0, "{f:?}");
        // never dark: this film doesn't say
        assert!(matches!(dark(&opening(&|_| 160), &c), Dark::CantTell(_)));
        let mut tiny = opening(&|_| 6);
        tiny.masks.iter_mut().for_each(|m| m.1.iter_mut().enumerate().for_each(|(i, v)| *v &= i % 120 < 56 && i / 120 < 50));
        assert!(matches!(dark(&tiny, &c), Dark::CantTell(_)));
    }

    #[test]
    fn a_dark_part_near_the_side_of_what_was_read_is_not_followed_out_of_it() {
        // the light flickers, so nothing matches exactly, and what was never read must not look like a better match
        let mut x = opening(&|_| 6);
        for f in 0..150usize {
            for y in 0..100 {
                for px in 0..120 {
                    let hole = (95..107).contains(&px) && (44..56).contains(&y);
                    let i = (f * 100 * 120 + y * 120 + px) * 3;
                    x.reel.data[i..i + 3].copy_from_slice(&if hole { [6; 3] } else { [if f % 2 == 0 { 190 } else { 210 }; 3] });
                }
            }
        }
        x.masks.iter_mut().for_each(|m| m.1 = (0..120 * 100).map(|i| (92..104).contains(&(i % 120)) && (44..56).contains(&(i / 120))).collect());
        let is = dark(&x, &Clock { zero: 0.0, speed: 1.0 });
        assert!(matches!(&is, Dark::Watched(f) if f.is_empty()), "{is:?}");
    }

    #[test]
    fn a_dark_part_that_goes_out_of_what_was_read_is_not_said_to_have_stayed_dark() {
        // it leaves on the right near the end, which is not something bright coming over it
        let mut x = opening(&|_| 6);
        for f in 0..150usize {
            let left = 60 + (f / 2).saturating_sub(30) * 2;
            for y in 0..100 {
                for px in 0..120 {
                    let hole = (left..left + 12).contains(&px) && (44..56).contains(&y);
                    let i = (f * 100 * 120 + y * 120 + px) * 3;
                    x.reel.data[i..i + 3].copy_from_slice(&if hole { [6; 3] } else { [210, 190, 180] });
                }
            }
        }
        assert!(matches!(dark(&x, &Clock { zero: 0.0, speed: 1.0 }), Dark::CantTell(why) if why.contains("lost")));
    }

    #[test]
    fn a_matte_counts_the_paint() {
        let (r, c, _) = film(&|_, x, y, _| if x < 32 { [240, 30, 235] } else if y < 90 { [20, 250, 30] } else { [150, 170, 220] });
        assert!((matted(&r, &c, 1.0) - 0.1).abs() < 1e-9);
        let (on, off) = painted(r.frame(40));
        assert_eq!((on.iter().filter(|c| **c).count(), off.iter().filter(|c| **c).count()), (32 * H, 90 * (W - 32)));
    }
}
