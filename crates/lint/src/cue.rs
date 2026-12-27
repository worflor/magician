//! What a player reads from an effect, measured from the compiled systems (M174, the mirror of M081): does it draw at
//! all, how much of the screen it takes and how strongly, how far it reaches, whether it follows the size the game
//! gives it, how long it lasts, and from how far off it shows.
//!
//! An effect is a tree: the ring of a ground strike is one system, a muzzle flash is a root that draws nothing and
//! nine children that do. So a system is measured with every child under it, each child as the mod would have it
//! (the mod's copy, else Valve's). Every drawing system becomes one `Layer` per renderer, and a layer is measured from
//! what its own functions write: the emitters give how many, the initializers and operators the radius, alpha,
//! colour and lifetime, the renderer the rest. A value the game hands over at run time is known by the control
//! point it comes from and compared as such.
//!
//! What can't be measured is said, never guessed: a function this file does not know that writes something a player
//! sees, a value read from what the game does, a texture that does not decode. A thing that is unmeasured in the same
//! way in Valve's own system cancels out (`compare`): the mod left it as it was.
//!
//! The bytes are a stranger's. A tree is cut at `MAX_LAYERS`, `MAX_SYSTEMS` and `MAX_DEPTH`, and a cut tree is not
//! judged.

use crate::deep::compiled;
use crate::policy::FairPlay;
use resource::kv3::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The most systems, renderers and levels of children one effect is followed through. Valve's largest effect has far
/// fewer of each (`magician corpus`); a tree past them is said to be unmeasured.
pub const MAX_SYSTEMS: usize = 512;
pub const MAX_LAYERS: usize = 1024;
pub const MAX_DEPTH: usize = 12;

/// The size a control point is taken to hold where a system reads its reach or radius from one: the two sides read
/// the same number in game, so only its being the same on both matters.
const NOMINAL_SIZE: f64 = 300.0;
/// A layer that holds less than this share of its effect's whole picture is not what a player reads from it, so its
/// reach and its time do not speak for the effect.
const READ_SHARE: f64 = 0.02;
/// The particle attributes read here, by the engine's field numbers.
const LIFE: i64 = 1;
const RADIUS: i64 = 3;
const TINT: i64 = 6;
const ALPHA: i64 = 7;
const ALPHA2: i64 = 16;

/// How much of a texture shows: the mean of its alpha, the mean of its brightest channel under that alpha (what an
/// additive layer adds), and the most any texel adds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    pub alpha: f64,
    pub light: f64,
    pub peak: f64,
}

/// Measure a compiled texture at the first of its mips that is small enough (64 pixels or less on a side): what is
/// asked is how much shows, which every mip keeps.
pub fn picture(data: &[u8]) -> Option<Picture> {
    let t = resource::texture::info(data)?;
    let mips = u32::from(t.mips.max(1));
    let small = (0..mips).find(|m| (u32::from(t.width) >> m).max(u32::from(t.height) >> m) <= 64).unwrap_or(mips - 1);
    let (_, _, px) = resource::pixels::decode(data, small)?;
    let n = px.len() / 4;
    if n == 0 {
        return None;
    }
    let (mut alpha, mut light, mut peak) = (0.0, 0.0, 0.0f64);
    for p in px.as_chunks::<4>().0 {
        let a = f64::from(p[3]) / 255.0;
        let c = f64::from(p[0].max(p[1]).max(p[2])) / 255.0 * a;
        alpha += a;
        light += c;
        peak = peak.max(c);
    }
    Some(Picture { alpha: alpha / n as f64, light: light / n as f64, peak })
}

/// Where an effect's files come from: a system's data and a texture's or model's bytes, as one side has them.
pub struct Files<'a> {
    pub system: &'a dyn Fn(&str) -> Option<Value>,
    pub bytes: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Pictures already measured, by path: one texture is drawn by many systems.
    pub pictures: &'a std::cell::RefCell<BTreeMap<String, Option<Picture>>>,
}

impl Files<'_> {
    fn picture(&self, path: &str) -> Option<Picture> {
        if let Some(p) = self.pictures.borrow().get(path) {
            return *p;
        }
        let p = (self.bytes)(path).as_deref().and_then(picture);
        self.pictures.borrow_mut().insert(path.to_string(), p);
        p
    }
}

/// What a value of a system comes to: `peak` is the most it reaches over a particle's life, `mean` its average over
/// that life; a random range counts as its middle on both.
#[derive(Debug, Clone, PartialEq)]
struct Num {
    peak: f64,
    mean: f64,
    /// The control point the game hands the value over on.
    from: Option<i64>,
    /// Why it isn't known, when it isn't.
    unknown: Option<String>,
}

impl Num {
    fn of(x: f64) -> Num {
        Num { peak: x, mean: x, from: None, unknown: None }
    }
    fn times(&self, o: &Num) -> Num {
        Num { peak: self.peak * o.peak, mean: self.mean * o.mean, from: self.from.or(o.from), unknown: self.unknown.clone().or_else(|| o.unknown.clone()) }
    }
    fn plus(&self, o: &Num) -> Num {
        Num { peak: self.peak + o.peak, mean: self.mean + o.mean, from: self.from.or(o.from), unknown: self.unknown.clone().or_else(|| o.unknown.clone()) }
    }
    fn larger(self, o: Num) -> Num {
        if o.peak > self.peak { o } else { self }
    }
}

/// The mean and the most of a curve over its stored points, read as straight lines between them.
fn curve(v: &Value) -> Option<(f64, f64)> {
    let pts: Vec<(f64, f64)> = v.at("m_Curve.m_spline")?.as_array().iter().filter_map(|p| Some((p.get("x")?.as_f64()?, p.get("y")?.as_f64()?))).collect();
    let (first, last) = (pts.first()?, pts.last()?);
    let peak = pts.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    let area: f64 = pts.windows(2).map(|w| (w[1].0 - w[0].0) * (w[0].1 + w[1].1) / 2.0).sum();
    let wide = last.0 - first.0;
    // before its first point a curve holds that point's value, and after its last that one's
    let mean = if wide > 1e-9 {
        if (0.0..=1.0).contains(&first.0) && (0.0..=1.0).contains(&last.0) { area + first.0 * first.1 + (1.0 - last.0) * last.1 } else { area / wide }
    } else {
        first.1
    };
    Some((mean, peak))
}

fn curve_end(v: &Value) -> f64 {
    v.at("m_Curve.m_spline").and_then(|s| s.as_array().last()).and_then(|p| p.get("y")).and_then(Value::as_f64).unwrap_or(0.0)
}

/// A float input as a value over a particle's life. `size` says the value is a size, so one the game hands over
/// stands for `NOMINAL_SIZE`; anything else it hands over stands for 1.
fn num(v: Option<&Value>, default: f64, size: bool) -> Num {
    let Some(v) = v else { return Num::of(default) };
    if let Some(x) = v.as_f64() {
        return Num::of(x);
    }
    if !matches!(v, Value::Object(_)) {
        return Num::of(default);
    }
    let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
    let kind = v.get("m_nType").and_then(Value::as_str).unwrap_or("PF_TYPE_LITERAL");
    let map = v.get("m_nMapType").and_then(Value::as_str).unwrap_or("PF_MAP_TYPE_DIRECT");
    match kind {
        "PF_TYPE_LITERAL" => Num::of(f("m_flLiteralValue", default)),
        "PF_TYPE_RANDOM_UNIFORM" | "PF_TYPE_RANDOM_BIASED" => Num::of((f("m_flRandomMin", 0.0) + f("m_flRandomMax", 1.0)) / 2.0),
        // a value that runs with age, count or noise, or one the game hands over, goes through its map
        "PF_TYPE_COLLECTION_AGE" | "PF_TYPE_ENDCAP_AGE" | "PF_TYPE_PARTICLE_AGE" | "PF_TYPE_PARTICLE_AGE_NORMALIZED" | "PF_TYPE_PARTICLE_NUMBER" | "PF_TYPE_PARTICLE_NUMBER_NORMALIZED" | "PF_TYPE_PARTICLE_NOISE"
        | "PF_TYPE_CONTROL_POINT_COMPONENT" => {
            let game = kind == "PF_TYPE_CONTROL_POINT_COMPONENT";
            let from = game.then(|| f("m_nControlPoint", 0.0) as i64);
            let (mean, peak, unknown) = match map {
                "PF_MAP_TYPE_CURVE" => match curve(v) {
                    // a curve over seconds or a count holds its last value past its end, where much of the effect is
                    Some((mean, peak)) if !kind.ends_with("NORMALIZED") => (mean.max((mean + curve_end(v)) / 2.0), peak, None),
                    Some((mean, peak)) => (mean, peak, None),
                    None => (default, default, Some("a curve with no points".to_string())),
                },
                "PF_MAP_TYPE_REMAP" | "PF_MAP_TYPE_REMAP_BIASED" => {
                    let (a, b) = (f("m_flOutput0", 0.0), f("m_flOutput1", 1.0));
                    ((a + b) / 2.0, a.max(b), None)
                }
                _ if game => {
                    let x = f("m_flMultFactor", 1.0) * if size { NOMINAL_SIZE } else { 1.0 };
                    let x = if map == "PF_MAP_TYPE_MULT" { x } else if size { NOMINAL_SIZE } else { 1.0 };
                    (x, x, None)
                }
                _ if kind == "PF_TYPE_PARTICLE_NOISE" => {
                    let (a, b) = (f("m_flNoiseOutputMin", 0.0), f("m_flNoiseOutputMax", 1.0));
                    ((a + b) / 2.0, a.max(b), None)
                }
                _ if kind.ends_with("NORMALIZED") => (0.5, 1.0, None),
                _ => (default, default, Some(format!("a value read from {}{}", plain(kind), mark(v)))),
            };
            Num { peak, mean, from, unknown }
        }
        other => Num { peak: default, mean: default, from: None, unknown: Some(format!("a value read from {}{}", plain(other), mark(v))) },
    }
}

/// A short mark of a function's or value's settings. It goes with what is said to be unmeasured, so that Valve's own
/// settings cancel out in a comparison and other settings of the same function do not.
fn mark(v: &Value) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in v.to_text().bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("#{h:016x}")
}

/// `PF_TYPE_PARTICLE_SPEED` as words: `particle speed`.
fn plain(kind: &str) -> String {
    kind.trim_start_matches("PF_TYPE_").trim_start_matches("PVEC_TYPE_").to_ascii_lowercase().replace('_', " ")
}

/// The largest length of a vector input, or none when it is not written in the file.
fn length(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    let of = |n: Vec<f64>| (n.len() >= 3).then(|| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt());
    of(v.numbers()).or_else(|| match v.get("m_nType").and_then(Value::as_str) {
        Some("PVEC_TYPE_LITERAL") | None => of(v.get("m_vLiteralValue")?.numbers()),
        _ => None,
    })
}

/// The brightest channel of a colour, 0 to 1. A colour the file does not hold (one the game hands over) is said with
/// why.
fn bright(v: &Value) -> Result<f64, String> {
    match crate::deep::color(Some(v)) {
        Some(c) => Ok(c.iter().cloned().fold(0.0, f64::max) / 255.0),
        None => Err(format!("a colour read from {}{}", v.get("m_nType").and_then(Value::as_str).map_or("what this does not know".into(), plain), mark(v))),
    }
}

/// One renderer of one system in an effect.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub system: String,
    pub class: String,
    /// How many of it are alive at once.
    pub count: f64,
    pub radius: f64,
    /// How far from its origin it is placed or flies.
    pub reach: f64,
    /// How strongly it shows, 0 to 1: alpha over its life times its picture, and for an additive layer its light.
    pub strength: f64,
    /// Seconds it shows; infinite when only the game ends it.
    pub seconds: f64,
    /// Units from the camera past which it is not drawn; infinite when the file sets no limit.
    pub far: f64,
    /// The largest it may be on screen before the renderer clamps or fades it, as a share of the screen.
    pub screen: f64,
    /// The control points its size comes from.
    pub sized_by: BTreeSet<i64>,
    /// Who it is kept from, beyond distance: a detail level, a control point that turns it off.
    pub only: BTreeSet<String>,
    /// What about it could not be measured.
    pub unsure: BTreeSet<String>,
    /// A light, a decal, a model or a picture: what `ink` is made of.
    pub light: bool,
}

impl Layer {
    /// How far across it is, from its origin out.
    pub fn span(&self) -> f64 {
        self.reach + self.radius
    }
    /// How much picture it puts up: the area it covers times how strongly it shows. Many small sprites cover no more
    /// than the disc they fly in.
    pub fn ink(&self) -> f64 {
        use std::f64::consts::PI;
        (self.count * PI * self.radius * self.radius).min(PI * self.span() * self.span()) * self.strength
    }
    pub fn draws(&self) -> bool {
        self.count > 0.0 && self.radius > 0.0 && self.strength > 0.0 && self.seconds > 0.0
    }
}

/// An effect measured: a system and its children.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cue {
    pub layers: Vec<Layer>,
    /// Effects on what is there instead of pictures of their own (a tint on the body, a shake of the camera).
    pub others: BTreeSet<String>,
    /// Every control point the tree reads.
    pub reads: BTreeSet<i64>,
    /// Children that could not be read.
    pub missing: BTreeSet<String>,
    /// The tree is larger than what is followed.
    pub cut: bool,
    systems: usize,
}

impl Cue {
    fn shown(&self) -> impl Iterator<Item = &Layer> {
        self.layers.iter().filter(|l| l.draws())
    }
    pub fn draws(&self) -> bool {
        self.shown().next().is_some()
    }
    fn pictures(&self) -> impl Iterator<Item = &Layer> {
        self.shown().filter(|l| !l.light)
    }
    pub fn ink(&self) -> f64 {
        self.pictures().map(Layer::ink).sum()
    }
    /// The layers that carry the effect: each holds at least `READ_SHARE` of its picture.
    pub fn read(&self) -> Vec<&Layer> {
        let all = self.ink();
        self.pictures().filter(|l| l.ink() >= all * READ_SHARE).collect()
    }
    fn most(&self, f: fn(&Layer) -> f64) -> f64 {
        self.read().into_iter().map(f).fold(0.0, f64::max)
    }
    pub fn span(&self) -> f64 {
        self.most(Layer::span)
    }
    pub fn seconds(&self) -> f64 {
        self.most(|l| l.seconds)
    }
    pub fn far(&self) -> f64 {
        self.most(|l| l.far)
    }
    fn screen(&self) -> f64 {
        self.most(|l| l.screen)
    }
    fn unsure(&self) -> BTreeSet<String> {
        self.layers.iter().flat_map(|l| l.unsure.iter().cloned()).chain(self.missing.iter().map(|m| format!("a child that is not there or does not decode ({m})"))).collect()
    }
    fn sized_by(&self) -> BTreeSet<i64> {
        self.read().into_iter().flat_map(|l| l.sized_by.iter().copied()).collect()
    }
}

/// Functions that run only after the game has ended the effect say nothing of what it looks like while it plays.
fn runs(op: &Value) -> bool {
    op.get("m_nOpEndCapState").and_then(Value::as_str) != Some("PARTICLE_ENDCAP_ENDCAP_ON") && op.get("m_bDisableOperator").and_then(Value::as_bool) != Some(true)
}

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).map(Value::as_array).unwrap_or(&[]).iter().filter(|o| runs(o))
}

fn class(v: &Value) -> &str {
    v.get("_class").and_then(Value::as_str).unwrap_or("")
}

/// The control points a system reads, under any name: a key that names one (`m_nControlPoint`, `m_nCPIn`), and a
/// float or vector input whose type says its value comes from one.
fn control_points(v: &Value, out: &mut BTreeSet<i64>) {
    let (typed, from_cp) = match v.get("m_nType").and_then(Value::as_str) {
        Some(t) => (true, t.contains("CONTROL_POINT") || t.contains("_CP_")),
        None => (false, true),
    };
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "m_controlPointConfigurations" {
                    continue; // the editor's preview, which the game never reads
                }
                if let Some(n) = x.as_f64() {
                    // an input of another type keeps an unused control point field beside the one it uses
                    if (k.contains("ControlPoint") || k.contains("CP")) && (from_cp || !typed) {
                        out.insert(n as i64);
                    }
                } else {
                    control_points(x, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| control_points(x, out)),
        _ => {}
    }
}

/// Operators and initializers that change nothing of how much a player sees: where a particle is, how it turns,
/// which frame it shows, what its children are given.
fn moves_only(class: &str) -> bool {
    const PLACE: &[&str] = &[
        "Position", "Movement", "Velocity", "Rotation", "Rotate", "Spin", "Yaw", "Normal", "Lock", "Sequence", "Orient", "Path", "ControlPoint", "CreateOnModel", "CreateFrom", "Snapshot", "Hitbox", "Noise", "Direction", "Warp", "PlaceOnGround",
        "ToCP", "CPto", "Pin", "Attract", "Create", "Repulsion", "LagCompensation", "SetUserEvent", "MoveBetweenPoints", "ParentParticles", "ParentKilled", "SetToCP", "MoveToHitbox", "Dampen", "StatusEffect",
    ];
    PLACE.iter().any(|w| class.contains(w))
}

/// The attribute a function writes: its `m_nOutputField` and the like, the radius when it leaves it out.
fn field(op: &Value) -> i64 {
    ["m_nOutputField", "m_nFieldOutput", "m_nField"].iter().find_map(|k| op.get(k).and_then(Value::as_f64)).unwrap_or(RADIUS as f64) as i64
}

/// One attribute of a particle as the functions of its system write it.
struct Attr {
    value: Num,
    /// What the operators do to it over its life, on top of what it was born with.
    over: Num,
}

impl Attr {
    fn total(&self) -> Num {
        self.value.times(&self.over)
    }
    /// Apply one write: `m_nSetMethod` says whether it sets, scales or adds.
    fn write(&mut self, op: &Value, x: Num, born: bool) {
        let how = op.get("m_nSetMethod").and_then(Value::as_str).unwrap_or("PARTICLE_SET_VALUE");
        let to = if born { &mut self.value } else { &mut self.over };
        if how.contains("SCALE") {
            *to = to.times(&x);
        } else if how.contains("ADD") {
            *to = to.plus(&x);
        } else if born {
            self.value = x;
        } else {
            // an operator that sets a value replaces what the particle was born with
            self.value = x;
            self.over = Num::of(1.0);
        }
    }
}

/// What a function writes, or, for one whose value the file leaves out, that the engine's own default is not known: the
/// attribute keeps what it had, and the hole is said.
fn written(op: &Value, size: bool, had: &Num) -> Num {
    match op.get("m_InputValue") {
        Some(v) => num(Some(v), 0.0, size),
        None => Num { unknown: Some(format!("a function that states no value{}", mark(op))), ..had.clone() },
    }
}

/// Measure a system and everything under it.
pub fn measure(path: &str, root: &Value, files: &Files) -> Cue {
    let mut cue = Cue::default();
    let mut above = vec![path.to_string()];
    go(path, root, files, 0, &mut above, &BTreeSet::new(), &mut cue);
    cue
}

fn go(path: &str, v: &Value, files: &Files, depth: usize, above: &mut Vec<String>, set_here: &BTreeSet<i64>, cue: &mut Cue) {
    cue.systems += 1;
    if cue.systems > MAX_SYSTEMS || cue.layers.len() > MAX_LAYERS {
        cue.cut = true;
        return;
    }
    control_points(v, &mut cue.reads);
    // control points the effect sets for itself are not the game's to hand over
    let mut set = set_here.clone();
    for op in list(v, "m_PreEmissionOperators").chain(list(v, "m_Operators")) {
        if class(op).contains("SetSingleControlPointPosition") {
            set.insert(op.get("m_nCP1").and_then(Value::as_f64).unwrap_or(1.0) as i64);
        } else if class(op).contains("SetControlPointPositions") {
            for (k, d) in [("m_nCP1", 1.0), ("m_nCP2", 2.0), ("m_nCP3", 3.0), ("m_nCP4", 4.0)] {
                set.insert(op.get(k).and_then(Value::as_f64).unwrap_or(d) as i64);
            }
        }
    }
    layers(path, v, files, &set, cue);
    for c in v.get("m_Children").map(Value::as_array).unwrap_or(&[]) {
        // a child that plays when the effect ends is not part of what it looks like while it plays
        if c.get("m_bEndCap").and_then(Value::as_bool) == Some(true) || c.get("m_bDisableChild").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(name) = c.get("m_ChildRef").and_then(Value::as_str).filter(|s| !s.is_empty()).map(compiled) else { continue };
        if depth >= MAX_DEPTH {
            cue.cut = true;
            return;
        }
        if above.contains(&name) {
            continue; // a system under itself: the engine would not load it, and following it would not end
        }
        let Some(child) = (files.system)(&name) else {
            cue.missing.insert(name);
            continue;
        };
        let level = c.get("m_nDetailLevel").and_then(Value::as_str).filter(|l| !l.ends_with("_LOW")).map(str::to_string);
        let first = cue.layers.len();
        above.push(name.clone());
        go(&name, &child, files, depth + 1, above, &set, cue);
        above.pop();
        if let Some(l) = level {
            for x in cue.layers.iter_mut().skip(first) {
                x.only.insert(format!("only at detail level {}", l.trim_start_matches("PARTICLEDETAIL_").to_ascii_lowercase()));
            }
        }
        if cue.cut {
            return;
        }
    }
}

/// How many particles a system holds at once and for how long it makes them: (alive at once given a lifetime, seconds
/// of emission).
fn emitted(v: &Value, life: f64, unsure: &mut BTreeSet<String>) -> (f64, f64) {
    let cap = v.get("m_nMaxParticles").and_then(Value::as_f64).unwrap_or(1000.0).max(0.0);
    let (mut alive, mut lasts) = (v.get("m_nInitialParticles").and_then(Value::as_f64).unwrap_or(0.0), 0.0f64);
    for e in list(v, "m_Emitters") {
        // particles taken from a snapshot or from the parent's: as many as those hold, which only the game knows
        let given = e.get("m_nSnapshotControlPoint").and_then(Value::as_f64).is_some_and(|x| x >= 0.0) || ["m_flInitFromKilledParentParticles", "m_flParentParticleScale"].iter().any(|k| e.get(k).is_some_and(|x| num(Some(x), 0.0, false).peak != 0.0));
        if given {
            unsure.insert(format!("how many it draws (as many as it is given in game{})", mark(e)));
            alive += 1.0;
        }
        let start = num(e.get("m_flStartTime"), 0.0, false);
        let mut need = |n: &Num| {
            if let Some(w) = &n.unknown {
                unsure.insert(format!("how many it draws ({w})"));
            }
        };
        match class(e) {
            "C_OP_InstantaneousEmitter" => {
                let n = num(e.get("m_nParticlesToEmit"), 100.0, false);
                need(&n);
                // a count the game hands over is one or more
                alive += if n.from.is_some() { n.peak.max(1.0) } else { n.peak };
                lasts = lasts.max(start.peak);
            }
            "C_OP_ContinuousEmitter" => {
                let (rate, span) = (num(e.get("m_flEmitRate"), 100.0, false), num(e.get("m_flEmissionDuration"), 0.0, false));
                need(&rate);
                need(&span);
                let span = if span.peak <= 0.0 { f64::INFINITY } else { span.peak };
                if rate.peak > 0.0 {
                    alive += (rate.peak * life.min(span)).max(1.0);
                    lasts = lasts.max(start.peak + span);
                }
            }
            "C_OP_MaintainEmitter" => {
                let n = num(e.get("m_nParticlesToMaintain"), 100.0, false);
                need(&n);
                alive += n.peak;
                lasts = f64::INFINITY;
            }
            "C_OP_NoiseEmitter" => {
                let rate = e.get("m_flOutputMax").and_then(Value::as_f64).unwrap_or(100.0);
                if rate > 0.0 {
                    alive += (rate * life.min(1e6)).max(1.0);
                    lasts = f64::INFINITY;
                }
            }
            other => {
                unsure.insert(format!("how many it draws ({other})"));
            }
        }
    }
    (alive.min(cap), lasts)
}

/// Every renderer of one system as layers.
fn layers(path: &str, v: &Value, files: &Files, set: &BTreeSet<i64>, cue: &mut Cue) {
    let renderers: Vec<&Value> = list(v, "m_Renderers").collect();
    if renderers.is_empty() {
        return;
    }
    let base = v.get("m_ConstantColor").map(Value::numbers).unwrap_or_default();
    let fixed = |x: f64| Attr { value: Num::of(x), over: Num::of(1.0) };
    let mut unsure: BTreeSet<String> = BTreeSet::new();
    let mut life = fixed(v.get("m_flConstantLifespan").and_then(Value::as_f64).unwrap_or(1.0));
    let mut radius = fixed(v.get("m_flConstantRadius").and_then(Value::as_f64).unwrap_or(5.0));
    let mut alpha = fixed(base.get(3).copied().unwrap_or(255.0) / 255.0);
    let mut alpha2 = fixed(1.0);
    let mut light: Result<f64, String> = Ok(if base.len() >= 3 { base[0].max(base[1]).max(base[2]) / 255.0 } else { 1.0 });
    // how far from the origin, and at what speed, a particle is born
    let (mut reach, mut speed) = (Num::of(0.0), Num::of(0.0));

    for op in list(v, "m_Initializers") {
        let c = class(op).trim_start_matches("C_INIT_");
        match c {
            "InitFloat" => {
                let f = field(op);
                let had = match f {
                    LIFE => &life,
                    ALPHA => &alpha,
                    ALPHA2 => &alpha2,
                    _ => &radius,
                };
                let x = written(op, f == RADIUS, &had.value);
                match f {
                    LIFE => life.write(op, x, true),
                    RADIUS => radius.write(op, x, true),
                    ALPHA => alpha.write(op, x, true),
                    ALPHA2 => alpha2.write(op, x, true),
                    _ => {}
                }
            }
            "InitVec" if field_or(op, TINT) == TINT => {
                if let Some(x) = op.get("m_InputValue") {
                    light = bright(x);
                }
            }
            "RandomColor" => {
                let (a, b) = (op.get("m_ColorMin").map(bright).unwrap_or(Ok(1.0)), op.get("m_ColorMax").map(bright).unwrap_or(Ok(1.0)));
                light = a.and_then(|a| b.map(|b| (a + b) / 2.0));
            }
            "RandomRadius" => radius.value = num(op.get("m_flRadiusMax"), 1.0, true),
            "RandomLifeTime" => life.value = Num::of((num(op.get("m_fLifetimeMin"), 0.0, false).peak + num(op.get("m_fLifetimeMax"), 0.0, false).peak) / 2.0),
            "RandomAlpha" => alpha.value = Num::of((num(op.get("m_nAlphaMin"), 255.0, false).peak + num(op.get("m_nAlphaMax"), 255.0, false).peak) / 510.0),
            "RingWave" => {
                reach = reach.larger(num(op.get("m_flInitialRadius"), 0.0, true).plus(&num(op.get("m_flThickness"), 0.0, true)));
                speed = speed.larger(num(op.get("m_flInitialSpeedMax"), 0.0, true));
            }
            "CreateWithinSphereTransform" => {
                reach = reach.larger(num(op.get("m_fRadiusMax"), 0.0, true));
                speed = speed.larger(num(op.get("m_fSpeedMax"), 0.0, true));
                if let Some(s) = length(op.get("m_LocalCoordinateSystemSpeedMax")) {
                    speed = speed.larger(Num::of(s));
                }
            }
            "CreateWithinBox" => {
                let far = length(op.get("m_vecMin")).unwrap_or(0.0).max(length(op.get("m_vecMax")).unwrap_or(0.0));
                reach = reach.larger(Num::of(far));
            }
            _ if HARMLESS.contains(&c) => {}
            _ => judge_other(op, c, &mut unsure),
        }
    }
    // what ends a particle: with nothing that does, it stays until the game ends the effect
    let mut dies = false;
    // the share of its life a fade leaves it seen
    let mut faded = 1.0f64;
    for op in list(v, "m_Operators") {
        let c = class(op).trim_start_matches("C_OP_");
        let f = |k: &str, d: f64| op.get(k).and_then(Value::as_f64).unwrap_or(d);
        match c {
            "Decay" => dies = true,
            "SetFloat" => {
                let out = field(op);
                let x = written(op, out == RADIUS, &Num::of(1.0));
                match out {
                    LIFE => life.write(op, x, false),
                    RADIUS => radius.write(op, x, false),
                    ALPHA => alpha.write(op, x, false),
                    ALPHA2 => alpha2.write(op, x, false),
                    _ => {}
                }
            }
            "SetVec" if field_or(op, TINT) == TINT => {
                if let (Some(x), false) = (op.get("m_InputValue"), op.get("m_nSetMethod").and_then(Value::as_str).is_some_and(|s| s.contains("SCALE"))) {
                    light = bright(x);
                }
            }
            "InterpolateRadius" => {
                let (a, b) = (f("m_flStartScale", 1.0), f("m_flEndScale", 1.0));
                radius.over = radius.over.times(&Num { peak: a.max(b), mean: (a + b) / 2.0, from: None, unknown: None });
            }
            "FadeInSimple" => faded *= 1.0 - f("m_flFadeInTime", 0.25).clamp(0.0, 1.0) / 2.0,
            "FadeOutSimple" => faded *= 1.0 - f("m_flFadeOutTime", 0.25).clamp(0.0, 1.0) / 2.0,
            "FadeAndKill" | "FadeAndKillForTracers" => {
                dies = true;
                let (a, b) = (f("m_flStartFadeInTime", 0.0), f("m_flEndFadeInTime", 0.5));
                let (x, y) = (f("m_flStartFadeOutTime", 0.5), f("m_flEndFadeOutTime", 1.0));
                let (first, last) = (f("m_flStartAlpha", 1.0), f("m_flEndAlpha", 0.0));
                let part = |from: f64, to: f64, a: f64, b: f64| (to.clamp(0.0, 1.0) - from.clamp(0.0, 1.0)).max(0.0) * (a + b) / 2.0;
                faded *= (part(a, b, first, 1.0) + part(b, x, 1.0, 1.0) + part(x, y, 1.0, last)).clamp(0.0, 1.0);
            }
            "ColorInterpolate" => {
                if let (Some(to), Ok(from)) = (op.get("m_ColorFade").map(bright), &light) {
                    light = to.map(|t| (t + from) / 2.0);
                }
            }
            _ if HARMLESS.contains(&c) => {}
            _ => judge_other(op, c, &mut unsure),
        }
    }
    let life = life.total();
    let lived = if dies { life.peak.max(0.0) } else { f64::INFINITY };
    if let Some(w) = life.unknown.as_ref().filter(|_| dies) {
        unsure.insert(format!("how long it lasts ({w})"));
    }
    let (count, making) = emitted(v, lived, &mut unsure);
    let (radius, alpha) = (radius.total(), alpha.total().times(&alpha2.total()));
    // a push that slows down goes less far than this; both sides are measured the same way
    let fly = Num { peak: speed.peak * if lived.is_finite() { lived } else { 1.0 }, ..speed.clone() };
    let mut sized_by: BTreeSet<i64> = BTreeSet::new();
    for n in [&radius, &reach, &speed] {
        if let Some(cp) = n.from.filter(|cp| !set.contains(cp)) {
            sized_by.insert(cp);
        }
        if let Some(w) = &n.unknown {
            unsure.insert(format!("how large it is ({w})"));
        }
    }
    if let Some(w) = &alpha.unknown {
        unsure.insert(format!("how solid it is ({w})"));
    }
    let mut only: BTreeSet<String> = BTreeSet::new();
    if let Some(cp) = v.get("m_nSkipRenderControlPoint").and_then(Value::as_f64).filter(|x| *x >= 0.0) {
        only.insert(format!("control point {cp} can turn it off"));
    }
    for (k, what) in [("m_nMinCPULevel", "processor"), ("m_nMinGPULevel", "graphics")] {
        if let Some(l) = v.get(k).and_then(Value::as_f64).filter(|x| *x > 0.0) {
            only.insert(format!("only at {what} level {l} and up"));
        }
    }
    let far = v.get("m_flMaxDrawDistance").and_then(Value::as_f64).filter(|x| *x > 0.0).unwrap_or(f64::INFINITY);
    let limits = Seen { count, making, lived, radius: &radius, alpha: alpha.mean * faded, reach: reach.peak + fly.peak, light: &light, far };
    for r in renderers {
        renderer(path, r, files, &limits, &sized_by, &only, &unsure, cue);
    }
}

fn field_or(op: &Value, d: i64) -> i64 {
    ["m_nOutputField", "m_nFieldOutput"].iter().find_map(|k| op.get(k).and_then(Value::as_f64)).unwrap_or(d as f64) as i64
}

/// Functions that say nothing of how much shows: they end or keep particles as the game ends the effect, or choose a
/// frame of the texture.
const HARMLESS: &[&str] = &["EndCapTimedDecay", "EndCapTimedFreeze", "LerpEndCapScalar", "LerpEndCapVector", "FadeIn", "FadeOut", "RandomTrailLength", "RandomYawFlip", "RandomNamedModelSequence", "RandomModelSequence", "RemapNamedModelSequenceToScalar", "SetAttributeToScalarExpression"];

/// A function that is not measured: said when it writes something a player sees, or can take particles away.
fn judge_other(op: &Value, name: &str, unsure: &mut BTreeSet<String>) {
    let named = ["m_nOutputField", "m_nFieldOutput", "m_nField", "m_nOutputFieldNumber"].iter().find_map(|k| op.get(k).and_then(Value::as_f64)).map(|x| x as i64);
    // what a function that names no attribute writes: the radius for one that works on numbers (an oscillator's is the
    // alpha), the place for one that works on vectors
    let field = named.unwrap_or(match name {
        n if n.contains("Vec") => 0,
        n if n.starts_with("Oscillate") => ALPHA,
        n if n.contains("Scalar") || n.contains("Float") => RADIUS,
        _ => -1,
    });
    let what = match field {
        LIFE => "how long it lasts",
        RADIUS => "how large it is",
        ALPHA | ALPHA2 => "how solid it is",
        TINT => "its colour",
        _ if ["Cull", "Kill", "Decay"].iter().any(|w| name.contains(w)) => "how many it draws",
        _ if field >= 0 || moves_only(name) => return,
        _ => "how many it draws",
    };
    unsure.insert(format!("{what} ({name}{})", mark(op)));
}

/// What the system's functions gave every renderer of it.
struct Seen<'a> {
    count: f64,
    making: f64,
    lived: f64,
    radius: &'a Num,
    alpha: f64,
    reach: f64,
    light: &'a Result<f64, String>,
    far: f64,
}

#[allow(clippy::too_many_arguments)] // one call, and a struct for it would only name the same eight things again
fn renderer(path: &str, r: &Value, files: &Files, s: &Seen, sized_by: &BTreeSet<i64>, only: &BTreeSet<String>, unsure: &BTreeSet<String>, cue: &mut Cue) {
    if cue.layers.len() >= MAX_LAYERS {
        cue.cut = true;
        return;
    }
    let c = class(r).trim_start_matches("C_OP_Render").to_string();
    let mut unsure = unsure.clone();
    let mut sized_by = sized_by.clone();
    let mut take = |k: &str, d: f64, what: &str, size: bool| {
        let n = num(r.get(k), d, size);
        if let Some(w) = &n.unknown {
            unsure.insert(format!("{what} ({w})"));
        }
        n
    };
    let scale = take("m_flRadiusScale", 1.0, "how large it is", false);
    let solid = take("m_flAlphaScale", 1.0, "how solid it is", false);
    let over = take("m_flOverbrightFactor", 1.0, "how bright it is", false);
    if let Some(cp) = scale.from {
        sized_by.insert(cp);
    }
    let mut radius = s.radius.peak * scale.peak;
    let mut light = match s.light {
        Ok(l) => *l,
        Err(w) => {
            unsure.insert(format!("its colour ({w})"));
            1.0
        }
    };
    if let Some(x) = r.get("m_vecColorScale") {
        match bright(x) {
            Ok(b) => light *= b,
            Err(w) => {
                unsure.insert(format!("its colour ({w})"));
            }
        }
    }
    let mut strength = s.alpha * solid.mean;
    let (mut screen, mut is_light) = (f64::INFINITY, false);
    match c.as_str() {
        "Sprites" | "Ropes" | "Trails" | "Cables" => {
            let blend = r.get("m_nOutputBlendMode").and_then(Value::as_str).unwrap_or("");
            // an additive layer adds its light, so a black one draws nothing; a blended one covers what is behind it
            let adds = blend.ends_with("MODE_ADD");
            let (shown, peak) = drawn(r, files, adds, &mut unsure);
            strength *= shown * peak;
            if adds {
                strength *= light * over.peak;
            }
            let clamp = |k: &str| num(r.get(k), f64::INFINITY, false).peak;
            screen = clamp("m_flMaxSize").min(clamp("m_flEndFadeSize").max(clamp("m_flStartFadeSize")));
            if r.get("m_bRefract").and_then(Value::as_bool) == Some(true) {
                unsure.insert("how solid it is (it bends what is behind it)".into());
            }
        }
        "Models" => {
            match model_size(r, files) {
                Some(m) => radius *= m,
                None => {
                    unsure.insert(format!("how large it is (the model {})", models(r).first().cloned().unwrap_or_else(|| "it is given in game".into())));
                }
            }
        }
        "Projected" => {
            for m in r.get("m_vecProjectedMaterials").map(Value::as_array).unwrap_or(&[]) {
                if let Some(p) = m.get("m_hMaterial").and_then(Value::as_str).filter(|p| !p.is_empty()) {
                    match material_picture(&compiled(p), files) {
                        Some(x) => strength *= x.alpha,
                        None => {
                            unsure.insert(format!("how solid it is (the material {p})"));
                        }
                    }
                    break;
                }
            }
        }
        x if x.contains("Light") => {
            is_light = true;
            let lumens = num(r.get("m_flBrightnessLumens").or_else(|| r.get("m_flBrightnessLumensPerMeter")), 1.0, false);
            strength = lumens.peak * light * solid.mean;
            radius = num(r.get("m_flRange"), radius.max(1.0), true).peak;
        }
        "Blobs" => radius = num(r.get("m_renderRadius"), radius, true).peak,
        other => {
            if s.count > 0.0 {
                cue.others.insert(other.to_string());
            }
            return;
        }
    }
    let picture = if is_light { strength } else { strength.clamp(0.0, 1.0) };
    cue.layers.push(Layer {
        system: path.to_string(),
        class: c,
        count: s.count,
        radius: radius.max(0.0),
        reach: s.reach.max(0.0),
        strength: picture,
        seconds: s.making + s.lived,
        far: s.far,
        screen,
        sized_by,
        only: only.clone(),
        unsure,
        light: is_light,
    });
}

/// How much of a sprite's textures shows: the mean of the first that draws a picture, and what the ones multiplied
/// into it leave of it at their brightest.
fn drawn(r: &Value, files: &Files, adds: bool, unsure: &mut BTreeSet<String>) -> (f64, f64) {
    let (mut first, mut rest) = (None, 1.0);
    for t in r.get("m_vecTexturesInput").map(Value::as_array).unwrap_or(&[]) {
        let kind = t.get("m_nTextureType").and_then(Value::as_str).unwrap_or("");
        // distortion, normal and motion maps, and a colour lookup, are not the picture
        if !(kind.is_empty() || kind.ends_with("_DIFFUSE") || kind.ends_with("_ZOOM") && !kind.contains("UVDISTORTION")) || t.get("m_bEnabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let Some(path) = t.get("m_hTexture").and_then(Value::as_str).filter(|p| !p.is_empty()) else { continue };
        let Some(p) = files.picture(&compiled(path)) else {
            unsure.insert(format!("its picture ({path})"));
            continue;
        };
        let mix = t.get("m_nTextureChannels").and_then(Value::as_str).unwrap_or("");
        // a mix that takes only the alpha draws the particle's colour through it
        let light = if mix.ends_with("_MIX_A") { p.alpha } else { p.light };
        match first {
            None => first = Some(if adds { light } else { p.alpha }),
            Some(_) if t.get("m_nTextureBlendMode").is_none() => rest *= if adds { p.peak } else { 1.0 },
            Some(_) => {}
        }
    }
    (first.unwrap_or(1.0), rest)
}

fn models(r: &Value) -> Vec<String> {
    r.get("m_ModelList").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|m| m.get("m_model").and_then(Value::as_str)).filter(|m| !m.is_empty()).map(compiled).collect()
}

/// The largest half-width of the models a renderer draws, from the bounds of the meshes inside each compiled model.
fn model_size(r: &Value, files: &Files) -> Option<f64> {
    let mut most: f64 = 0.0;
    for m in models(r).iter().take(16) {
        let data = (files.bytes)(m)?;
        let d = resource::kv3_block(&data, b"MDAT")?.ok()?;
        for o in d.get("m_sceneObjects")?.as_array() {
            let corner = |k: &str| o.get(k).map(Value::numbers).filter(|n| n.len() == 3);
            let (lo, hi) = (corner("m_vMinBounds")?, corner("m_vMaxBounds")?);
            most = lo.iter().zip(&hi).map(|(a, b)| (b - a).abs() / 2.0).fold(most, f64::max);
        }
    }
    (most > 0.0).then_some(most)
}

/// The picture of a decal's material: the texture that holds its colour.
pub fn material_picture(path: &str, files: &Files) -> Option<Picture> {
    let m = resource::material::from_compiled(&(files.bytes)(path)?).ok()?;
    let t = ["g_tColor", "g_tAlbedo", "g_tDecal"].iter().find_map(|s| m.texture(s))?;
    files.picture(&compiled(t))
}

/// A picture that shows less than the limit's share of Valve's. The alpha is asked first: a dark smoke in place of a
/// white one is a restyle. A picture with no alpha of its own (every pixel solid) shows by its light alone.
pub fn fainter(ours: &Picture, valve: &Picture, fp: &FairPlay) -> Option<String> {
    let (what, a, b) = if ours.alpha < valve.alpha * fp.cue_picture_ratio {
        ("solid", ours.alpha, valve.alpha)
    } else if valve.alpha > 0.99 && ours.light < valve.light * fp.cue_picture_ratio {
        ("bright", ours.light, valve.light)
    } else {
        return None;
    };
    Some(format!("the picture is {:.2}% {what} on average, Valve's {:.1}%: what Valve's effects draw with it hardly shows", 100.0 * a, 100.0 * b))
}

/// What a comparison came to: what a player no longer reads, and what could not be told.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Verdict {
    pub lost: Vec<String>,
    pub unjudged: Vec<String>,
}

/// A length, share or time the way a person reads it.
fn show(x: f64) -> String {
    if x.is_infinite() {
        "no limit".into()
    } else if x >= 100.0 {
        format!("{x:.0}")
    } else if x >= 1.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.3}")
    }
}

/// What a hole in a measure is about, by the words that open it (`Layer::unsure`).
const SIZE: &[&str] = &["how large", "how many", "a child"];
const PICTURE: &[&str] = &["how large", "how many", "how solid", "how bright", "its colour", "its picture", "a child"];
const TIME: &[&str] = &["how long", "how many", "a child"];

/// Where `ours` falls short of `valve`: each with the words of the holes that would make it no more than a guess.
fn losses(ours: &Cue, valve: &Cue, fp: &FairPlay) -> Vec<(&'static [&'static str], String)> {
    let mut out: Vec<(&'static [&'static str], String)> = Vec::new();
    if valve.read().is_empty() {
        // an effect that is only light: how much light it gives, unless the replacement puts up a picture instead
        let sum = |c: &Cue| c.shown().filter(|l| l.light).map(|l| l.strength).sum::<f64>();
        let (a, b) = (sum(ours), sum(valve));
        if ours.read().is_empty() && a < b * fp.cue_picture_ratio {
            out.push((PICTURE, format!("its light is {} of Valve's", share(a, b))));
        }
        return out;
    }
    // the size the game hands over: a ring that shows how far an ability reaches
    let given = valve.sized_by();
    let sized = |c: &Cue| c.pictures().filter(|l| l.sized_by.iter().any(|cp| given.contains(cp))).map(Layer::ink).sum::<f64>();
    let mut told = false;
    let (a, b) = (ours.ink(), valve.ink());
    let faint = a < b * fp.cue_picture_ratio;
    if !given.is_empty() && sized(ours) < sized(valve) * fp.cue_picture_ratio {
        let names = given.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" and ");
        let read = given.iter().any(|cp| ours.reads.contains(cp));
        // one that follows the size and shows too little of itself is said below, as what it is
        if !read || !faint {
            let how = if read { "hardly anything that shows in the replacement was measured to take its size from it" } else { "the replacement never reads it" };
            out.push((if read { SIZE } else { &[] }, format!("the game gives this effect its size on control point {names}, and {how}: it no longer shows how large the game makes it")));
            told = true;
        }
    }
    if faint {
        out.push((PICTURE, format!("it puts up {} of the picture Valve's does (area covered x how solid or bright): {}; Valve's {}", share(a, b), what(ours), what(valve))));
    }
    // Reach, time and distance are asked of the picture, not of the layer that has the most: how much shows at that
    // share of Valve's and past it. Then a speck that flies as far as Valve's ring did is not a ring, and a spark that
    // Valve's effect has too is not lost because something beside it grew. Where the whole picture is already too
    // little, too little of it at a distance is the same thing said again.
    let kept = |f: fn(&Layer) -> f64, least: f64| {
        let sum = |c: &Cue| c.pictures().filter(|l| f(l) >= least).map(Layer::ink).sum::<f64>();
        let (a, b) = (sum(ours), sum(valve));
        (a < b * fp.cue_picture_ratio).then(|| (ours.most(f), share(a, b))).filter(|(most, _)| !faint || *most < least)
    };
    let limit = |x: f64, words: &str| if x.is_infinite() { format!("Valve's {words}") } else { format!("Valve's {}", show(x)) };
    let span = valve.span() * fp.cue_size_ratio;
    if let Some((a, left)) = kept(Layer::span, span).filter(|_| !told) {
        let m = if a < span { format!("it reaches {} units, Valve's {}", show(a), show(valve.span())) } else { format!("{left} of Valve's picture is left {} units out, and Valve's reaches {}", show(span), show(valve.span())) };
        out.push((SIZE, m));
    }
    let time = valve.seconds() * fp.cue_time_ratio;
    if let Some((a, left)) = kept(|l| l.seconds, time) {
        let valves = limit(valve.seconds(), "stays until the game ends it");
        out.push((TIME, if a < time {
            format!("it is gone after {} s, {valves}", show(a))
        } else if time.is_infinite() {
            format!("{left} of Valve's picture is left once the rest of it has gone, and {valves}")
        } else {
            format!("{left} of Valve's picture is left after {} s, {valves}", show(time))
        }));
    }
    let far = valve.far() * fp.cue_distance_ratio;
    if let Some((a, left)) = kept(|l| l.far, far) {
        let valves = limit(valve.far(), "sets no limit");
        out.push((&[], if a < far {
            format!("it is not drawn past {} units from the camera, {valves}", show(a))
        } else if far.is_infinite() {
            format!("{left} of Valve's picture is left past the distance the rest of it is drawn from, and {valves}")
        } else {
            format!("{left} of Valve's picture is left past {} units from the camera, {valves}", show(far))
        }));
    }
    // past half of the screen a clamp cuts nothing a player reads
    let screen = (valve.screen() * fp.cue_size_ratio).min(0.5);
    if let Some((a, left)) = kept(|l| l.screen, screen) {
        let valves = limit(valve.screen(), "sets no such limit");
        out.push((&[], if a < screen { format!("its renderers hold it to {} of the screen, {valves}", show(a)) } else { format!("{left} of Valve's picture is left past {} of the screen, {valves}", show(screen)) }));
    }
    // a condition on every layer that carries it, where Valve's has a layer without
    let all = |c: &Cue| c.read().into_iter().map(|l| l.only.clone()).reduce(|a, b| a.intersection(&b).cloned().collect()).unwrap_or_default();
    for o in all(ours).difference(&all(valve)) {
        out.push((&[], format!("fewer players see it: {o}, Valve's has no such condition")));
    }
    out
}

/// What a replacement no longer shows of Valve's effect, at the limits in `fp`.
pub fn compare(ours: &Cue, valve: &Cue, fp: &FairPlay) -> Verdict {
    let mut out = Verdict::default();
    if ours.cut || valve.cut {
        out.unjudged.push(format!("the effect has more than {MAX_SYSTEMS} systems, {MAX_LAYERS} renderers or {MAX_DEPTH} levels of children"));
        return out;
    }
    if !valve.draws() {
        // an effect that only acts on what is there (a tint on a body, a shake) is judged by still having it
        if !ours.draws() {
            if !valve.layers.is_empty() && ours.layers != valve.layers {
                out.unjudged.push(format!("nothing in Valve's own was measured to draw: {}", unsaid(&valve.unsure().iter().collect::<Vec<_>>())));
            } else {
                out.lost.extend(valve.others.difference(&ours.others).map(|o| format!("it no longer has Valve's {o}, all there is to that effect")));
            }
        }
        return out;
    }
    // what is unmeasured on both sides in the same way is Valve's own, left as it was
    let (mine, theirs) = (ours.unsure(), valve.unsure());
    let new: Vec<&String> = mine.difference(&theirs).collect();
    let holes: Vec<&String> = mine.symmetric_difference(&theirs).collect();
    if !ours.draws() {
        if new.is_empty() {
            let why = if ours.layers.is_empty() { "no renderer in it or its children" } else { "every layer comes to no particles, no size, no strength or no time" };
            out.lost.push(format!("it draws nothing ({why}); Valve's draws {}", what(valve)));
        } else {
            out.unjudged.push(format!("nothing in it was measured to draw: {}", unsaid(&new)));
        }
        return out;
    }
    let found = losses(ours, valve, fp);
    if found.is_empty() {
        // the layers that were measured whole: when they are enough by themselves, what the others come to is no matter
        let sure = Cue { layers: ours.layers.iter().filter(|l| l.unsure.is_subset(&theirs)).cloned().collect(), ..ours.clone() };
        if !new.is_empty() && (!sure.draws() || !losses(&sure, valve, fp).is_empty()) {
            out.unjudged.push(unsaid(&new));
        }
        return out;
    }
    for (words, m) in found {
        let about: Vec<&String> = holes.iter().filter(|h| words.iter().any(|w| h.starts_with(w))).copied().collect();
        if about.is_empty() {
            out.lost.push(m);
        } else {
            out.unjudged.push(format!("{m}, on a measure with holes in it: {}", unsaid(&about)));
        }
    }
    out
}

fn share(a: f64, b: f64) -> String {
    let p = 100.0 * a / b;
    if p < 1.0 { format!("{p:.2}%") } else { format!("{p:.0}%") }
}

/// The unmeasured things in words, a few of them, without the marks that tell two settings of one function apart.
fn unsaid(list: &[&String]) -> String {
    let clean = |u: &str| match u.split_once('#') {
        Some((a, _)) => format!("{a})"),
        None => u.to_string(),
    };
    let all: BTreeSet<String> = list.iter().map(|u| clean(u)).collect();
    let more = if all.len() > 3 { format!(", and {} more", all.len() - 3) } else { String::new() };
    if all.is_empty() {
        return "it is born with no size, no strength or no time".into();
    }
    format!("{}{more}", all.into_iter().take(3).collect::<Vec<_>>().join(", "))
}

/// An effect in a line: how many layers, how far it reaches, how strong its strongest is, how long it lasts.
pub fn what(c: &Cue) -> String {
    let read = c.read();
    if read.is_empty() {
        let lights = c.shown().filter(|l| l.light).count();
        return format!("{lights} light(s) and no picture");
    }
    let strong = read.iter().map(|l| l.strength).fold(0.0, f64::max);
    let time = if c.seconds().is_infinite() { "until the game ends it".to_string() } else { format!("{} s", show(c.seconds())) };
    format!("{} layer(s) out to {} units, the strongest {:.0}% solid, {time}", read.len(), show(c.span()), 100.0 * strong)
}
