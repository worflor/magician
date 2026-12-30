//! Where the camera stands and what it holds in the picture.
//!
//! The camera is kept as a turn round the hero, a height and a distance, and never as a point of the world, so a hero who
//! runs, dashes or falls takes the camera along and only what the shot itself does is seen as movement.
//!
//! 1. **The line.** What the shot is along: toward the opponent in a fight, else the way the hero is going, else the way
//!    they face. It turns slowly and not at all for small changes, so a hero who looks about doesn't swing the camera.
//! 2. **The places.** Angles round that line, near and far, low and high. One is judged by what it sees now and shortly,
//!    how much room it has, whether both people fit, how far away it is from here, and by taste.
//! 3. **The way there.** Critically damped, with a limit on speed. A wall between brings the camera in along its line at
//!    once and lets it out again slowly.
//! 4. **The picture.** The aim puts the hero (and their opponent) where they belong in the frame, with room ahead of them.

use crate::{DirectorialMode, Vec3, ROOM};
use core::f32::consts::{PI, TAU};

/// The picture is judged as wide as this against its height.
const WIDE: f32 = 16.0 / 9.0;
/// How much of the picture's height somebody is kept inside.
const INSIDE: f32 = 0.92;

/// Angles round the line, in degrees off the camera that looks along it, and how high they look from.
const TURNS: [f32; 11] = [0.0, 24.0, -24.0, 48.0, -48.0, 75.0, -75.0, 110.0, -110.0, 150.0, -150.0];
const RISES: [f32; 4] = [6.0, 16.0, 34.0, 52.0];
pub const PLACES: usize = TURNS.len() * RISES.len();
/// How often the places are judged, in seconds.
const JUDGE_EVERY: f32 = 0.125;
/// The hero has been out of sight this long, or the camera squeezed: cut to a place that has them.
const LOST: f32 = 0.45;
/// How far they may move in the picture before the camera turns after them, in radians.
const LOOSE: f32 = 0.05;
/// The camera has room when it can stand this share of the distance at which all of them just fit the picture.
const SQUEEZE: f32 = 0.75;
/// The ways out of a squeeze, in degrees round and up, the nearest first.
const WAYS: [(f32, f32); 26] = [
    (0.0, 14.0), (15.0, 0.0), (-15.0, 0.0), (15.0, 14.0), (-15.0, 14.0), (0.0, 28.0), (32.0, 0.0), (-32.0, 0.0), (32.0, 14.0), (-32.0, 14.0), (24.0, 28.0), (-24.0, 28.0), (0.0, 44.0),
    (52.0, 0.0), (-52.0, 0.0), (52.0, 22.0), (-52.0, 22.0), (0.0, 60.0), (75.0, 0.0), (-75.0, 0.0), (75.0, 28.0), (-75.0, 28.0), (110.0, 8.0), (-110.0, 8.0), (150.0, 14.0), (-150.0, 14.0),
];
/// What comes between for no longer than this is let pass.
const PASSES: f32 = 0.35;
/// As thick as a post: a wall is thicker.
const POST: f32 = 40.0;
/// No cut sooner than this after the last.
const UNCUT: f32 = 2.0;

fn wrap(a: f32) -> f32 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    } else if a < -PI {
        a += TAU;
    }
    a
}

/// A value on its way to another: critically damped, never faster than `most` a second.
#[derive(Clone, Copy, Debug, Default)]
pub struct Eased {
    pub at: f32,
    pub pace: f32,
}

impl Eased {
    fn put(&mut self, at: f32) {
        *self = Eased { at, pace: 0.0 };
    }

    /// After something that moves at `with`: no lag behind a steady run, an ease into and out of one.
    fn after(&mut self, at: f32, with: f32, time: f32, dt: f32) {
        self.at += with * dt;
        self.pace -= with;
        let gap = at - self.at;
        self.go(gap, time, 4000.0, dt);
        self.pace += with;
    }

    /// Toward `gap` away from here, in about `time` seconds.
    fn go(&mut self, gap: f32, time: f32, most: f32, dt: f32) {
        let w = 2.0 / time.max(1e-3);
        let x = w * dt;
        let decay = 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x);
        let held = gap.clamp(-most * time, most * time);
        let t = (self.pace - w * held) * dt;
        self.pace = (self.pace - w * t) * decay;
        let moved = held + (t - held) * decay;
        self.at += moved;
    }
}

/// What a step is told. Everything is in world units and radians.
#[derive(Clone, Copy, Debug)]
pub struct Told {
    pub dt: f32,
    pub feet: Vec3,
    pub vel: Vec3,
    pub facing: f32,
    /// What of the hero is shown, above their feet, and how far out from the middle of them.
    pub low: f32,
    pub high: f32,
    pub reach: f32,
    pub eye: f32,
    /// The opponent the shot is with, and how much they are part of it (0 to 1).
    pub foe: Option<Vec3>,
    pub with: f32,
    /// The side somebody asked for, in radians left of the hero's facing, and nothing when nobody did.
    pub side: Option<f32>,
    /// How far off somebody asked for.
    pub far: Option<f32>,
    /// It stands far enough off for all of them.
    pub whole: bool,
    /// Half the picture's height at distance 1.
    pub half: f32,
    pub mode: DirectorialMode,
    pub cut: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub pos: Vec3,
    pub look: Vec3,
    pub place: usize,
    pub taste: f32,
    /// How much of the hero's line is in sight: 0 to 1.
    pub sees: f32,
    pub cut: bool,
    pub pulled: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Coverage {
    pub worth: Worth,
    started: bool,
    opens: Option<Vec3>,
    vel: Vec3,
    pace: Vec3,
    pivot: [Eased; 3],
    line: Eased,
    turn: Eased,
    rise: Eased,
    far: Eased,
    room: Eased,
    hid: f32,
    closing: bool,
    uncut: f32,
    pos: Vec3,
    place: usize,
    taste: f32,
    held: f32,
    since: f32,
    lost: f32,
    foe: [Eased; 3],
    with: Eased,
    pan: Eased,
    tilt: Eased,
    lead: Eased,
}

/// How many numbers a [`Worth`] has.
pub const LEARNED: usize = 19;

/// What a place is worth: learned from the pictures it gave over real matches.
#[derive(Clone, Copy, Debug)]
pub struct Worth {
    pub sees: f32,
    pub soon: f32,
    pub clean: f32,
    pub both: f32,
    pub cramped: f32,
    pub enough: f32,
    pub away: f32,
    pub climb: f32,
    pub off: f32,
    pub side: f32,
    pub through: f32,
    pub gain: f32,
    pub taste: f32,
    /// How long an angle is kept, how long a swing takes, how fast one may go and how much faster when a wall comes.
    pub hold: f32,
    pub swing: f32,
    pub pace: f32,
    pub hurry: f32,
    /// How fast the line turns after them, and how large a turn it lets go by.
    pub follow: f32,
    pub slack: f32,
}

impl Worth {
    /// Everything there is to learn, in one row.
    pub fn row(&self) -> [f32; LEARNED] {
        [self.sees, self.soon, self.clean, self.both, self.cramped, self.enough, self.away, self.climb, self.off, self.side, self.through, self.gain, self.taste, self.hold, self.swing, self.pace, self.hurry, self.follow, self.slack]
    }

    pub fn of(r: [f32; LEARNED]) -> Self {
        let [sees, soon, clean, both, cramped, enough, away, climb, off, side, through, gain, taste, hold, swing, pace, hurry, follow, slack] = r;
        Worth { sees, soon, clean, both, cramped, enough, away, climb, off, side, through, gain, taste, hold, swing, pace, hurry, follow, slack }
    }

    pub const fn new() -> Self {
        Worth { sees: 21.4962, soon: 1.1389, clean: 2.8523, both: 1.4680, cramped: 7.5980, enough: 0.9574, away: 2.7993, climb: 0.6442, off: 2.2236, side: 0.4722, through: 0.3732, gain: 0.25, taste: 0.60, hold: 1.5, swing: 0.2396, pace: 1.2569, hurry: 12.5338, follow: 0.6791, slack: 0.1719 }
    }
}

impl Default for Worth {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for Coverage {
    fn default() -> Self {
        Self::new()
    }
}

fn toward(yaw: f32, rise: f32) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    let (z, h) = rise.sin_cos();
    Vec3::new(c * h, s * h, z)
}

/// How far from `from` toward `to` nothing is in the way.
pub(crate) fn free<F: FnMut(Vec3, Vec3) -> f32>(clear: &mut F, from: Vec3, to: Vec3) -> f32 {
    let far = to.sub(from).norm();
    let c = clear(from, to);
    if c >= 0.0 {
        far
    } else {
        (far + c).clamp(0.0, far)
    }
}

/// How much of the picture's height the hero takes, by what the shot is for, and how high it likes to look from.
fn taste_of(mode: DirectorialMode) -> (f32, f32) {
    match mode {
        DirectorialMode::Universal => (0.42, 14.0),
        DirectorialMode::IndividualSkill => (0.56, 9.0),
        DirectorialMode::TacticalMacro => (0.27, 34.0),
        DirectorialMode::CinematicDrama => (0.52, 5.0),
        DirectorialMode::ContinuityClarity => (0.38, 16.0),
    }
}

impl Coverage {
    pub const fn new() -> Self {
        const E: Eased = Eased { at: 0.0, pace: 0.0 };
        Coverage { worth: Worth::new(), started: false, opens: None, vel: Vec3::zero(), pace: Vec3::zero(), pivot: [E; 3], line: E, turn: E, rise: E, far: E, room: E, hid: 0.0, closing: false, uncut: 0.0, pos: Vec3::zero(), place: 0, taste: 0.0, held: 0.0, since: 0.0, lost: 0.0, foe: [E; 3], with: E, pan: E, tilt: E, lead: E }
    }

    /// The same with nothing remembered but what it has learned.
    pub fn afresh(&self) -> Coverage {
        Coverage { worth: self.worth, ..Self::new() }
    }

    /// Open on this place, whatever the best one is.
    pub fn begin(&mut self, at: Vec3) {
        self.opens = Some(at);
    }

    /// One step. `clear` is as [`CueT::step_with_clearance`](crate::CueT::step_with_clearance) has it, and `taste` gives
    /// each place its vote.
    pub fn step<F: FnMut(Vec3, Vec3) -> f32, T: FnMut(&mut [Seen; PLACES])>(&mut self, told: &Told, clear: &mut F, taste: &mut T) -> Shot {
        let dt = told.dt;
        let fresh = !self.started || told.cut;
        let (share, liked) = taste_of(told.mode);
        let tall = (told.high - told.low).max(20.0);
        // the middle of them, or lower under something low
        let foot = Vec3::new(told.feet.x, told.feet.y, told.feet.z + 12.0);
        let up = told.low + 0.62 * tall;
        let ceil_hero = free(clear, foot, Vec3::new(foot.x, foot.y, told.feet.z + (up + 10.0).max(200.0)));
        let head = ceil_hero.min(up + 10.0) + 2.0;
        // nobody fits under less than half of them: that is the floor, and their feet are a little below it for now
        let mid = Vec3::new(told.feet.x, told.feet.y, told.feet.z + if head < 0.35 * tall { up } else { up.min(head) });
        // the pace of the last third of a second: a strafe to and fro goes nowhere
        let k = if fresh { 1.0 } else { 1.0 - (-dt / 0.33).exp() };
        self.vel = self.vel.lerp(told.vel, k);
        let speed = self.vel.x.hypot(self.vel.y);
        self.pace = self.pace.lerp(told.vel, if fresh { 1.0 } else { 1.0 - (-dt / 0.08).exp() });

        // the middle of them, eased: tight along the ground, looser up and down so that a jump isn't a bump
        for (i, (at, v)) in [(mid.x, told.vel.x), (mid.y, told.vel.y), (mid.z, told.vel.z)].into_iter().enumerate() {
            if fresh {
                self.pivot[i].put(at);
                self.pivot[i].pace = v;
            } else {
                // a runner who stops dead stops the camera too, instead of letting momentum carry it into their back
                let p = self.pivot[i].pace;
                if (p - v) * (at - self.pivot[i].at) <= 0.0 && p.abs() > v.abs() {
                    self.pivot[i].pace = v;
                }
                self.pivot[i].after(at, v, if i == 2 { 0.24 } else { 0.16 }, dt);
            }
        }
        // a hero falls faster than the ease: never let them out of the picture
        self.pivot[2].at = self.pivot[2].at.clamp(mid.z - 30.0, mid.z + 30.0);
        let mut pivot = Vec3::new(self.pivot[0].at, self.pivot[1].at, self.pivot[2].at);
        // on the hero's side of every wall: one who stops dead against it is not overshot
        let past = pivot.sub(mid);
        let gone = past.norm();
        if gone > 0.5 {
            let open = free(clear, mid, pivot.add(past.scale(6.0 / gone))) - 6.0;
            if open < gone {
                pivot = mid.add(past.scale(open.max(0.0) / gone));
                (self.pivot[0].at, self.pivot[1].at, self.pivot[2].at) = (pivot.x, pivot.y, pivot.z);
            }
        }

        // the opponent, eased, so that another one is moved to and not jumped to
        let with = if told.foe.is_some() { told.with } else { 0.0 };
        if fresh {
            self.with.put(with);
        } else {
            let gap = with - self.with.at;
            self.with.go(gap, 0.6, 2.0, dt);
        }
        if let Some(f) = told.foe {
            for (i, at) in [f.x, f.y, f.z].into_iter().enumerate() {
                if fresh || self.with.at < 0.03 {
                    self.foe[i].put(at);
                } else {
                    let gap = at - self.foe[i].at;
                    self.foe[i].go(gap, 0.35, 1500.0, dt);
                }
            }
        }
        let foe = Vec3::new(self.foe[0].at, self.foe[1].at, self.foe[2].at);
        let w = self.with.at.clamp(0.0, 1.0);

        // 1. the line
        let going = ((speed - 60.0) / 180.0).clamp(0.0, 1.0);
        let to_foe = foe.sub(pivot);
        let mut way = toward(told.facing, 0.0).scale(0.35 * (1.0 - going));
        if speed > 1.0 {
            way = way.add(Vec3::new(self.vel.x / speed, self.vel.y / speed, 0.0).scale(going));
        }
        let flat = to_foe.x.hypot(to_foe.y);
        way = way.scale(1.0 - w);
        if flat > 1.0 {
            way = way.add(Vec3::new(to_foe.x / flat, to_foe.y / flat, 0.0).scale(w));
        }
        let mut wanted = if way.x.hypot(way.y) > 1e-3 { way.y.atan2(way.x) } else { self.line.at };
        if let Some(side) = told.side {
            wanted = told.facing + side - PI;
        }
        if fresh {
            self.line.put(wanted);
        } else {
            let gap = wrap(wanted - self.line.at);
            let slack = if told.side.is_some() { 0.1 } else { self.worth.slack };
            let gap = gap - gap.clamp(-slack, slack);
            self.line.go(gap, 1.0 / self.worth.follow, self.worth.follow, dt);
        }

        // 2. the places
        let half = told.half.clamp(0.1, 2.0);
        let base = told.far.unwrap_or(tall / (2.0 * half * share));
        let fits = told.reach + 0.5 * tall / (half * INSIDE);
        let base = if told.far.is_none() && told.whole { base.max(fits) } else { base };
        self.since += dt;
        self.held += dt;
        self.uncut += dt;
        let gaze = [
            Vec3::new(told.feet.x, told.feet.y, told.feet.z + told.eye),
            Vec3::new(told.feet.x, told.feet.y, told.feet.z + 0.5 * tall),
            Vec3::new(told.feet.x, told.feet.y, told.feet.z + 0.25 * tall),
        ];
        let mut on = On { told, base, half, pivot, gaze, foe, w, liked, ceil_hero, clear, taste };
        if fresh {
            let (best, _) = self.best(&mut on, true);
            self.take(best);
            if let Some(at) = self.opens.take().filter(|_| !told.cut) {
                // somebody chose where it opens: it goes on from there
                let from = at.sub(pivot);
                self.turn.put(from.y.atan2(from.x));
                self.rise.put(from.z.atan2(from.x.hypot(from.y)));
                self.far.put(from.norm().max(ROOM));
            }
        } else if self.since >= JUDGE_EVERY {
            let (best, mine) = self.best(&mut on, false);
            let tired = self.held > self.worth.hold && best.score > mine.score + self.worth.gain;
            let blind = self.held > 0.25 && !mine.good() && (best.good() || best.room.min(best.sees) > mine.room.min(mine.sees) + 0.2);
            if (tired || blind) && best.place != self.place {
                self.place = best.place;
                self.held = 0.0;
                self.taste = best.taste;
            }
            self.since = 0.0;
        }
        let before = (self.turn, self.rise);
        if !fresh {
            let there = self.look(self.place, &mut on);
            let is = self.worth;
            let hurry = if self.lost > 0.0 { 1.35 * is.hurry } else if self.closing { is.hurry } else { 1.0 };
            let gap = wrap(there.yaw - self.turn.at);
            self.turn.go(gap, is.swing / hurry, is.pace * hurry, dt);
            let gap = there.rise - self.rise.at;
            self.rise.go(gap, is.swing / hurry, 0.7 * is.pace * hurry, dt);
            let gap = there.far - self.far.at;
            self.far.go(gap, 0.7, 160.0, dt);
        }

        // squeezed, or about to be: over it or round it, by the nearest way that has room for all of them, and at once
        let need = SQUEEZE * fits;
        let mut has = |yaw: f32, rise: f32, after: f32, far: f32| {
            let from = pivot.add(self.vel.scale(after));
            let dir_h = toward(yaw, rise);
            let open_h = free(on.clear, from, from.add(dir_h.scale(far + ROOM))) - ROOM;
            open_h > far - 0.5 && (on.clear)(from.add(dir_h.scale(far)), from.add(dir_h.scale(far))) >= 0.85 * ROOM
        };
        if !fresh && self.far.at > need {
            // how long it still has room: one that is about to run out is left in time, and one that has, at once
            let mut left = |yaw: f32, rise: f32| [0.0, 0.12, 0.3].into_iter().position(|s| !has(yaw, rise, s, need)).unwrap_or(3);
            let mine = left(self.turn.at, self.rise.at);
            if mine < 3 {
                let held = left(before.0.at, before.1.at);
                if held > mine {
                    // its own swing is what takes the room: it waits
                    (self.turn, self.rise) = (Eased { at: before.0.at, pace: 0.0 }, Eased { at: before.1.at, pace: 0.0 });
                }
                let way = WAYS.iter().map(|(y, r)| (y.to_radians(), r.to_radians())).find(|(y, r)| self.rise.at + r < 1.3 && left(self.turn.at + y, self.rise.at + r) > held.max(mine).min(2));
                if let (Some((y, r)), true) = (way, held < 3) {
                    let (time, most) = if held.max(mine) < 2 { (0.04, 12.0) } else { (0.2, 3.0) };
                    let step = 1.0 - (-dt / time).exp();
                    let (yaw, rise) = (self.turn.at + (y * step).clamp(-most * dt, most * dt), self.rise.at + (r * step).clamp(-most * dt, most * dt));
                    self.turn.put(yaw);
                    self.rise.put(rise);
                }
            }
        }

        // 3. the way there. What only passes between them is let pass; what stays is come in front of, before it is there
        // when it can be seen coming
        let mut cut = fresh;
        let mut dir = toward(self.turn.at, self.rise.at);
        let most = self.far.at;
        let mut open = |after: f32| {
            let from = pivot.add(self.vel.scale(after));
            (free(on.clear, from, from.add(dir.scale(most + ROOM))) - ROOM).clamp(0.0, most)
        };
        let (now, soon, later) = (open(0.0), open(0.3), open(0.6));
        let whole = most - 0.5;
        self.closing = now < whole || soon < whole || later < whole;
        self.hid = if now < whole { self.hid + dt } else { 0.0 };
        // a post passes, a wall doesn't: how thick it is, seen from the camera's side
        let mut thin = || {
            let out = pivot.add(dir.scale(most));
            most - now - ROOM - free(on.clear, out, pivot) < POST
        };
        let held_at = pivot.add(dir.scale(self.room.at));
        let passing = now < whole && soon >= whole && later >= whole && self.hid < PASSES && thin() && (on.clear)(held_at, held_at) >= 0.9 * ROOM;
        let (to, time) = if passing || (now >= whole && (soon >= whole || later >= whole)) {
            (most, 0.9)
        } else if now < whole {
            (now, 0.12)
        } else {
            (soon.min(later).max(0.5 * most), 0.5)
        };
        if fresh {
            self.room.put(now);
        } else {
            let gap = to - self.room.at;
            // out again slowly, unless it is so near that nobody can be made out
            let tight = (1.6 - self.room.at / (0.5 * fits)).clamp(0.0, 1.0);
            if gap > 0.0 && self.room.at < need {
                // room for all of them again, as soon as there is any
                self.room.put(self.room.at + gap.min(need - self.room.at).min(900.0 * dt));
            }
            let gap = to - self.room.at;
            self.room.go(gap, if gap > 0.0 { (time - 0.6 * tight).max(0.15) } else { time }, if gap > 0.0 { 130.0 + 420.0 * tight } else { 900.0 }, dt);
        }
        self.room.at = self.room.at.clamp(0.0, if passing { most } else { most.min(now.max(self.room.at.min(now + 4.0))) });
        let mut pos = pivot.add(dir.scale(self.room.at));
        // never in a wall, nor through one
        let solid = |p: Vec3, clear: &mut F| clear(p, p) < 0.85 * ROOM;
        let mut wall_crossed = false;
        if !fresh && (solid(pos, on.clear) || (!passing && (on.clear)(self.pos, pos) < 0.0)) {
            let pulled = pivot.add(dir.scale(now));
            if now < self.room.at && (on.clear)(self.pos, pulled) >= 0.0 && !solid(pulled, on.clear) {
                self.room.put(now);
                pos = pulled;
            } else if !passing && (on.clear)(self.pos, pos) < 0.0 {
                // moving from `self.pos` to `pos` would pass through a wall: cut cleanly rather than flying through it
                self.room.put(now);
                pos = pulled;
                wall_crossed = true;
            } else {
                self.room.put(now);
                pos = pulled;
            }
        }
        let sees = on.gaze.iter().map(|g| f32::from(u8::from((on.clear)(pos, *g) >= 0.0))).sum::<f32>() * (1.0 / 3.0);
        let near = pos.sub(pivot).norm() < 0.55 * fits || (on.clear)(pos, pos) < 0.85 * ROOM;
        self.lost = if (sees < 1.0 && !passing) || near { self.lost + dt } else { 0.0 };
        // a jump or wall crossing is a cut, and one is made to somewhere worth it
        let jumped = !fresh && pos.sub(self.pos).sub(self.pace.scale(dt)).norm() > 40.0;
        if !fresh && (wall_crossed || (self.uncut > UNCUT && (jumped || self.lost > LOST)) || (self.uncut > 0.6 * UNCUT && near)) {
            let (best, _) = self.best(&mut on, true);
            if best.good() || ((near || wall_crossed) && best.sees >= 1.0 && best.room > 0.6 && best.wall_at_cam >= 0.85 * ROOM) {
                self.take(best);
                dir = toward(self.turn.at, self.rise.at);
                self.room.put(best.at.sub(pivot).norm());
                pos = best.at;
                cut = true;
            }
        }
        if cut {
            self.uncut = 0.0;
            self.lost = 0.0;
            self.hid = 0.0;
        }
        self.pos = pos;
        let pulled = self.room.at < self.far.at - 1.0;
        let _ = dir;

        // 4. the picture
        let (pan, tilt) = self.framed(told, pos, foe, w, speed, cut);
        if cut {
            self.pan.put(pan);
            self.tilt.put(tilt);
        } else {
            // they have a little room to move in before the camera turns after them
            let gap = wrap(pan - self.pan.at);
            self.pan.go(gap - gap.clamp(-LOOSE, LOOSE), 0.2, 6.0, dt);
            let gap = tilt - self.tilt.at;
            self.tilt.go(gap - gap.clamp(-0.6 * LOOSE, 0.6 * LOOSE), 0.24, 4.0, dt);
        }
        // whatever the ease does, the hero stays in the picture
        let me = mid.sub(pos);
        let (mp, mt) = (me.y.atan2(me.x), me.z.atan2(me.x.hypot(me.y)));
        let over = wrap(self.pan.at - mp);
        let (wide, high) = (0.72 * (half * WIDE).atan(), 0.55 * half.atan());
        self.pan.at = mp + over.clamp(-wide, wide);
        let flat = me.x.hypot(me.y).max(1.0);
        let (f_lo, f_hi) = ((told.feet.z + told.low - pos.z).atan2(flat), (told.feet.z + told.high - pos.z).atan2(flat));
        let edge = half.atan() * INSIDE;
        let (least, most) = (f_hi - edge, f_lo + edge);
        self.tilt.at = if least <= most { self.tilt.at.clamp(least, most) } else { mt + (self.tilt.at - mt).clamp(-high, high) };
        self.started = true;
        let look = pos.add(toward(self.pan.at, self.tilt.at).scale(me.norm().max(60.0)));
        Shot { pos, look, place: self.place, taste: self.taste, sees, cut: cut && !fresh, pulled }
    }

    fn take(&mut self, best: Seen) {
        self.place = best.place;
        self.taste = best.taste;
        self.held = 0.0;
        self.since = 0.0;
        self.turn.put(best.yaw);
        self.rise.put(best.rise);
        self.far.put(best.far);
    }

    /// The best place there is, to move to from here or to cut to, and the one it has as it is now.
    fn best<F: FnMut(Vec3, Vec3) -> f32, T: FnMut(&mut [Seen; PLACES])>(&self, on: &mut On<F, T>, cut: bool) -> (Seen, Seen) {
        let mut all: [Seen; PLACES] = core::array::from_fn(|place| self.weigh(place, on, cut));
        (on.taste)(&mut all);
        // the taste is a vote among the ones that show the hero, against what they have in common
        let (sum, n) = all.iter().filter(|s| s.sees >= 1.0).fold((0.0, 0.0f32), |(a, n), s| (a + s.taste, n + 1.0));
        let usual = sum / n.max(1.0);
        for s in &mut all {
            s.score += self.worth.taste * (s.taste - usual).clamp(-4.0, 4.0);
        }
        let best = all.iter().skip(1).fold(all[0], |a, b| if b.score > a.score { *b } else { a });
        (best, all[self.place])
    }

    /// A place with its score.
    fn weigh<F: FnMut(Vec3, Vec3) -> f32, T>(&self, place: usize, on: &mut On<F, T>, cut: bool) -> Seen {
        let is = &self.worth;
        let mut seen = self.look(place, on);
        let round = wrap(seen.yaw - self.turn.at);
        let mut away = 0.0;
        if self.started && cut {
            // two pictures of one thing from nearly one place read as a slip, and one from the other side of the action turns
            // left into right
            let over = wrap(self.turn.at - self.line.at - PI) * wrap(seen.yaw - self.line.at - PI) < -0.05;
            away = 1.2 * (1.0 - round.abs() / 0.52).max(0.0) + 0.5 * f32::from(u8::from(over)) * on.w;
        } else if self.started {
            away = is.away * round.abs() / PI + is.climb * (seen.rise - self.rise.at).abs();
            // half the way there: a swing through a wall is no swing
            if round.abs() > 0.3 {
                let half = on.pivot.add(toward(self.turn.at + 0.5 * round, 0.5 * (self.rise.at + seen.rise)).scale(seen.far));
                away += is.through * (is.enough - free(on.clear, on.pivot, half) / seen.far).max(0.0);
            }
        }
        let turn = TURNS[place % TURNS.len()].abs();
        let side_w = is.side * on.w + is.side.max(1.05) * (1.0 - on.w);
        let side = if on.told.side.is_some() { turn / 60.0 } else { side_w * turn / 180.0 };
        let off = is.off * (seen.rise.to_degrees() - on.liked).abs() / 45.0;
        let cramped = is.cramped * (is.enough - seen.room).max(0.0);
        seen.score = is.sees * seen.sees + is.soon * seen.soon + is.clean * seen.clean + is.both * on.w * seen.both - cramped - away - off - side;
        seen
    }

    /// What a place has to offer.
    fn look<F: FnMut(Vec3, Vec3) -> f32, T>(&self, place: usize, on: &mut On<F, T>) -> Seen {
        let On { told, base, half, pivot, gaze, foe, w, clear, .. } = on;
        let (told, base, half_w, half_h, pivot, foe, w) = (*told, *base, *half * WIDE, *half, *pivot, *foe, *w);
        let (turn, rise) = (TURNS[place % TURNS.len()].to_radians(), RISES[place / TURNS.len()].to_radians());
        let yaw = wrap(self.line.at + PI + turn);
        let dir = toward(yaw, rise);
        // both of them in the picture: off the line between them, from far enough back
        let mut far = base;
        let mut both = 0.0;
        if w > 0.05 {
            let f = foe.sub(pivot);
            let right = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
            let (across, deep) = (f.dot(right).abs(), -(f.x * dir.x + f.y * dir.y));
            // the width the two of them take, seen from `far`, is to be under three quarters of the picture
            let span = |far: f32| across / (far + deep).max(1.0);
            if told.far.is_none() {
                let need = across / (1.15 * half_w) - deep;
                far = far.max((need * w).min(base * 1.9));
            }
            both = if far + deep > 40.0 { (1.4 - span(far) / half_w).clamp(0.0, 1.0) } else { 0.0 };
        }
        let at = pivot.add(dir.scale(far));
        let open = free(*clear, pivot, at);
        let mut room = (open / far).clamp(0.0, 1.0);
        // judged from where it would come to stand
        let stand = pivot.add(dir.scale((open - ROOM).max(ROOM).min(far)));
        // a camera pressed beside a parallel wall or under a beam has little room either
        let wall_at_cam = clear(stand, stand).max(0.0);
        let wall_ok = (wall_at_cam / ROOM).clamp(0.0, 1.0);
        room *= 0.85 + 0.15 * wall_ok;
        let ceil_cam = free(*clear, stand, stand.add(Vec3::new(0.0, 0.0, 120.0)));
        let sees = gaze.iter().map(|g| f32::from(u8::from(clear(stand, *g) >= 0.0))).sum::<f32>() * (1.0 / 3.0);
        let mut soon = sees;
        if self.vel.norm_sq() > 3600.0 {
            let mut there = |s: f32| {
                // as far as they can go: a run at a wall ends there
                let run = self.vel.scale(s);
                let step = run.norm().max(1.0);
                let on = run.scale(((free(*clear, pivot, pivot.add(run)) - 16.0) / step).clamp(0.0, 1.0));
                (free(*clear, pivot.add(on), at.add(on)) / far).min(1.0)
            };
            soon = 0.5 * (there(0.35) + there(0.8));
        }
        // what stands close to the lens, across the picture they are seen in
        let right = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
        let off = stand.sub(pivot).norm();
        let mut clean = 0.0;
        let mut clean_min = 1.0f32;
        let mut center_clean = 1.0f32;
        for (idx, (x, y)) in [(-0.6, 0.05), (0.6, 0.05), (-0.3, 0.55), (0.3, 0.55), (0.0, 0.28)].into_iter().enumerate() {
            let p = pivot.add(right.scale(x * half_w * off)).add(Vec3::new(0.0, 0.0, y * half_h * off));
            let val = (free(*clear, stand, p) / off.max(1.0) / 0.8).min(1.0);
            clean += 0.2 * val;
            clean_min = clean_min.min(val);
            if idx == 4 {
                center_clean = val;
            }
        }
        // 6-ray body silhouette (crown, L/R shoulders, L/R knees, shin) + 2 lower-frustum fan rays
        let tall = (told.high - told.low).max(20.0);
        let reach = told.reach.max(10.0);
        let feet_z = told.feet.z + told.low;
        let sil_pts = [
            Vec3::new(told.feet.x, told.feet.y, feet_z + 0.94 * tall),
            Vec3::new(told.feet.x, told.feet.y, feet_z + 0.72 * tall).add(right.scale(-0.85 * reach)),
            Vec3::new(told.feet.x, told.feet.y, feet_z + 0.72 * tall).add(right.scale(0.85 * reach)),
            Vec3::new(told.feet.x, told.feet.y, feet_z + 0.22 * tall).add(right.scale(-0.65 * reach)),
            Vec3::new(told.feet.x, told.feet.y, feet_z + 0.22 * tall).add(right.scale(0.65 * reach)),
            Vec3::new(told.feet.x, told.feet.y, feet_z + 0.08 * tall),
        ];
        let mut sil_top_clear = 0.0f32;
        let mut sil_bot_clear = 0.0f32;
        for (k, pt) in sil_pts.into_iter().enumerate() {
            let h = f32::from(u8::from(clear(stand, pt) >= 0.0)) * (1.0 / 3.0);
            if k < 3 {
                sil_top_clear += h;
            } else {
                sil_bot_clear += h;
            }
        }
        let sil_clear = 0.5 * (sil_top_clear + sil_bot_clear);
        let low_l = pivot.add(right.scale(-0.45 * half_w * off)).add(Vec3::new(0.0, 0.0, -0.32 * half_h * off));
        let low_r = pivot.add(right.scale(0.45 * half_w * off)).add(Vec3::new(0.0, 0.0, -0.32 * half_h * off));
        let clean_low = (free(*clear, stand, low_l) / off.max(1.0) / 0.8).min(1.0)
            .min((free(*clear, stand, low_r) / off.max(1.0) / 0.8).min(1.0));
        // both of them only where both can be seen
        let seen = w <= 0.05 || clear(stand, foe) >= 0.0;
        if !seen {
            both *= 0.4;
        }
        Seen { place, yaw, rise, far, at: stand, aim: pivot.lerp(foe, 0.35 * w * both), sees, soon, room, both, foe: seen, clean, clean_min, center_clean, sil_clear, sil_top_clear, sil_bot_clear, clean_low, wall_at_cam, ceil_cam, ceil_hero: on.ceil_hero, taste: 0.0, score: 0.0 }
    }

    /// The aim that puts them where they belong in the picture.
    fn framed(&mut self, told: &Told, pos: Vec3, foe: Vec3, w: f32, speed: f32, fresh: bool) -> (f32, f32) {
        let tall = told.high - told.low;
        let feet = Vec3::new(told.feet.x, told.feet.y, told.feet.z + told.low);
        let flat = |p: Vec3| (p.x - pos.x).hypot(p.y - pos.y).max(1.0);
        let up = |p: Vec3, z: f32| (p.z + z - pos.z).atan2(flat(p));
        let bear = |p: Vec3| (p.y - pos.y).atan2(p.x - pos.x);
        let mine = bear(feet);
        // room ahead of them, the way they go (or face): a seventh of the picture
        let way = if speed > 90.0 { Vec3::new(self.vel.x / speed, self.vel.y / speed, 0.0) } else { toward(told.facing, 0.0).scale(0.5) };
        let left = Vec3::new(-mine.sin(), mine.cos(), 0.0);
        if fresh {
            self.lead.put(way.dot(left));
        } else {
            let gap = way.dot(left) - self.lead.at;
            self.lead.go(gap, 0.9, 2.0, told.dt);
        }
        let mut pan = mine + 0.16 * self.lead.at * (1.0 - w);
        let (low, high) = (up(feet, 0.0), up(feet, tall));
        // the middle of them in the middle of the picture, which puts their eyes on its upper third
        let mut tilt = 0.5 * (low + high) + 0.01;
        if w > 0.02 {
            let f = Vec3::new(foe.x, foe.y, foe.z);
            let theirs = wrap(bear(f) - mine);
            let half = (told.half * WIDE).atan();
            // in front of the lens, and near enough to one another to share a picture
            let fit = w * (1.0 - ((theirs.abs() - 1.3 * half) / (0.5 * half)).clamp(0.0, 1.0));
            pan += fit * theirs.clamp(-1.3 * half, 1.3 * half) * 0.5;
            let up_there = (f.z - pos.z).atan2(flat(f));
            tilt += fit * (up_there - tilt).clamp(-0.35, 0.35) * 0.4;
        }
        // all of them, whatever else: their crown and their feet inside the picture
        let half = told.half.atan() * INSIDE;
        let (least, most) = (high - half, low + half);
        let tilt = if least <= most { tilt.clamp(least, most) } else { 0.5 * (low + high) };
        (pan, tilt)
    }
}

/// What places are judged against at one moment.
struct On<'a, F, T> {
    told: &'a Told,
    base: f32,
    half: f32,
    pivot: Vec3,
    gaze: [Vec3; 3],
    foe: Vec3,
    w: f32,
    liked: f32,
    ceil_hero: f32,
    clear: &'a mut F,
    taste: &'a mut T,
}

/// A place as it was judged.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub place: usize,
    pub yaw: f32,
    pub rise: f32,
    pub far: f32,
    pub at: Vec3,
    /// About where it would look.
    pub aim: Vec3,
    pub sees: f32,
    pub soon: f32,
    pub room: f32,
    pub both: f32,
    /// Whether the opponent is in sight.
    pub foe: bool,
    /// How much of the picture round them is open.
    pub clean: f32,
    pub clean_min: f32,
    pub center_clean: f32,
    pub sil_clear: f32,
    pub sil_top_clear: f32,
    pub sil_bot_clear: f32,
    pub clean_low: f32,
    pub wall_at_cam: f32,
    pub ceil_cam: f32,
    pub ceil_hero: f32,
    pub taste: f32,
    pub score: f32,
}

impl Seen {
    /// Somewhere a shot can be had from: all of them in sight, from most of the way out.
    fn good(&self) -> bool {
        self.sees >= 1.0 && self.room > 0.6 && self.soon > 0.5 && self.wall_at_cam >= 0.85 * ROOM
    }
}
