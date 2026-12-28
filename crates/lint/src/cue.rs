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
//! sees, a setting that is neither read here nor known to be harmless (`ledger`), a value read from what the game does,
//! a texture that does not decode. A thing that is unmeasured in the same way in Valve's own system cancels out
//! (`compare`): the mod left it as it was.
//!
//! The bytes are a stranger's. A tree is cut at `MAX_LAYERS`, `MAX_SYSTEMS` and `MAX_DEPTH`, and a cut tree is not
//! judged.

use crate::curve::Curve;
use crate::deep::compiled;
use crate::frames::{look, Choice, Look, Use};
use crate::ledger::{self, mark};
use crate::policy::FairPlay;
use crate::shape::{shape, Shape};
use resource::kv3::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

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
/// additive layer adds), the same with its colour taken to grey, and the most any texel adds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Picture {
    pub alpha: f64,
    pub light: f64,
    pub grey: f64,
    pub peak: f64,
}

/// What the whole of a compiled texture shows. An effect that plays a sheet shows a frame of it (`frames`).
pub fn picture(data: &[u8]) -> Option<Picture> {
    look(data).map(|l| l.whole)
}

/// Where an effect's files come from: a system's data and a texture's or model's bytes, as one side has them.
#[derive(Clone, Copy)]
pub struct Files<'a> {
    pub system: &'a dyn Fn(&str) -> Option<Value>,
    pub bytes: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Pictures and models already measured, by path: one texture is drawn by many systems.
    pub pictures: &'a Measured,
    /// How bright a colour is taken for, 0 to 1: `brightest` or `luminous`.
    pub shine: fn([f64; 3]) -> f64,
}

/// A colour (0 to 255) by its brightest channel: a blue cue is no less of a cue than a white one.
pub fn brightest(c: [f64; 3]) -> f64 {
    c.into_iter().fold(0.0, f64::max) / 255.0
}

/// A colour by the light it gives off, on the same scale: two hues that shine alike come out alike.
pub fn luminous(c: [f64; 3]) -> f64 {
    crate::deep::luminance(c).powf(1.0 / 2.2)
}

/// What a side's files were measured to be.
#[derive(Debug, Default)]
pub struct Measured {
    looks: RefCell<BTreeMap<String, Option<Rc<Look>>>>,
    shapes: RefCell<BTreeMap<String, Option<Rc<Shape>>>>,
}

impl Files<'_> {
    fn look(&self, path: &str) -> Option<Rc<Look>> {
        if let Some(p) = self.pictures.looks.borrow().get(path) {
            return p.clone();
        }
        let p = (self.bytes)(path).as_deref().and_then(look).map(Rc::new);
        self.pictures.looks.borrow_mut().insert(path.to_string(), p.clone());
        p
    }

    fn picture(&self, path: &str) -> Option<Picture> {
        self.look(path).map(|l| l.whole)
    }

    fn shape(&self, path: &str) -> Option<Rc<Shape>> {
        if let Some(p) = self.pictures.shapes.borrow().get(path) {
            return p.clone();
        }
        let p = (self.bytes)(path).as_deref().and_then(shape).map(Rc::new);
        self.pictures.shapes.borrow_mut().insert(path.to_string(), p.clone());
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
    /// Seconds of the effect that go by before it comes to anything: a curve over the effect's age that starts at zero.
    wait: f64,
}

impl Num {
    fn of(x: f64) -> Num {
        Num { peak: x, mean: x, from: None, unknown: None, wait: 0.0 }
    }
    fn times(&self, o: &Num) -> Num {
        Num { peak: self.peak * o.peak, mean: self.mean * o.mean, from: self.from.or(o.from), unknown: self.unknown.clone().or_else(|| o.unknown.clone()), wait: self.wait.max(o.wait) }
    }
    fn plus(&self, o: &Num) -> Num {
        Num { peak: self.peak + o.peak, mean: self.mean + o.mean, from: self.from.or(o.from), unknown: self.unknown.clone().or_else(|| o.unknown.clone()), wait: self.wait.max(o.wait) }
    }
    fn larger(self, o: Num) -> Num {
        if o.peak > self.peak { o } else { self }
    }
}

/// The most seconds or particles a curve over an effect's age or a count is followed: past a minute, a curve that has
/// come to nothing yet is not seen.
const FAR: f64 = 60.0;

/// Points read as straight lines between them, over the part from 0 to `end` that is ever reached: the mean, the most,
/// and where it first comes to a twentieth of that.
fn over(c: &Curve, end: f64) -> Option<(f64, f64, f64)> {
    let marks = c.0.iter().map(|p| p.x).chain(c.turns()).filter(|x| (0.0..=end).contains(x));
    let mut xs: Vec<f64> = (0..=64).map(|i| end * f64::from(i) / 64.0).chain(marks).collect();
    xs.sort_by(f64::total_cmp);
    let ys = xs.iter().map(|x| c.at(*x)).collect::<Option<Vec<f64>>>()?;
    let peak = ys.iter().cloned().fold(f64::MIN, f64::max);
    let area: f64 = xs.windows(2).zip(ys.windows(2)).map(|(x, y)| (x[1] - x[0]) * (y[0] + y[1]) / 2.0).sum();
    let wait = xs.iter().zip(&ys).find(|(_, y)| **y >= peak * 0.05).map_or(0.0, |(x, _)| *x);
    Some((if end > 0.0 { area / end } else { c.at(0.0)? }, peak, if peak > 0.0 { wait } else { 0.0 }))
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
    let unknown = |x: f64, from: Option<i64>, why: &str| Num { peak: x, mean: x, from, unknown: Some(format!("{why}{}", mark(v))), wait: 0.0 };
    let maps = |m: &str| map.starts_with(m);
    let remap = || Curve::straight([(f("m_flInput0", 0.0), f("m_flOutput0", 0.0)), (f("m_flInput1", 1.0), f("m_flOutput1", 1.0))]);
    match kind {
        "PF_TYPE_LITERAL" => Num::of(f("m_flLiteralValue", default)),
        "PF_TYPE_RANDOM_UNIFORM" => Num::of((f("m_flRandomMin", 0.0) + f("m_flRandomMax", 1.0)) / 2.0),
        "PF_TYPE_RANDOM_BIASED" => {
            let (a, b, lean) = (f("m_flRandomMin", 0.0), f("m_flRandomMax", 1.0), f("m_flBiasParameter", 0.0));
            // a bias near the end of its range leaves only one end of the values
            if lean.abs() > 0.9 { unknown((a + b) / 2.0, None, "a random value that is nearly always at one end") } else { Num::of((a + b) / 2.0) }
        }
        "PF_TYPE_CONTROL_POINT_COMPONENT" => {
            let from = Some(f("m_nControlPoint", 0.0) as i64);
            let given = if size { NOMINAL_SIZE } else { 1.0 };
            let ends = if maps("PF_MAP_TYPE_REMAP") {
                remap()
            } else if maps("PF_MAP_TYPE_CURVE") {
                Curve::of(v)
            } else {
                Curve::default()
            };
            if let Some((least, most)) = ends.span() {
                // which end of the map the game's value falls on is the game's to say; where the two are near each other
                // it is no matter, and nothing is sized by it
                if least >= most * 0.5 {
                    Num { peak: most, ..Num::of((least + most) / 2.0) }
                } else {
                    // a map of the same value over the same range and of the same shape gives the same share of its most
                    // on both sides, so between those it is the most that is compared
                    let shape: Vec<String> = ends.0.iter().map(|p| format!("{:.4} {:.2} {:.1} {:.1}", p.x, p.y / most, p.into / most, p.out / most)).collect();
                    let shape = Value::Str(format!("{:?} {} {map} {}", from, f("m_nVectorComponent", 0.0), shape.join(" ")));
                    Num { peak: most, mean: most, from, unknown: Some(format!("a value of the game's put through a map{}", mark(&shape))), wait: 0.0 }
                }
            } else if maps("PF_MAP_TYPE_NOTCHED") {
                unknown(default, from, "a value of the game's put through a map")
            } else {
                let x = given * if maps("PF_MAP_TYPE_MULT") { f("m_flMultFactor", 1.0) } else { 1.0 };
                Num { from, ..Num::of(x) }
            }
        }
        // a value that runs with age, count or noise goes through its map
        "PF_TYPE_COLLECTION_AGE" | "PF_TYPE_ENDCAP_AGE" | "PF_TYPE_PARTICLE_AGE" | "PF_TYPE_PARTICLE_AGE_NORMALIZED" | "PF_TYPE_PARTICLE_NUMBER" | "PF_TYPE_PARTICLE_NUMBER_NORMALIZED" | "PF_TYPE_PARTICLE_NOISE" => {
            let share = kind.ends_with("NORMALIZED");
            let pts = if maps("PF_MAP_TYPE_CURVE") {
                Curve::of(v)
            } else if maps("PF_MAP_TYPE_REMAP") {
                remap()
            } else if kind == "PF_TYPE_PARTICLE_NOISE" && !maps("PF_MAP_TYPE_NOTCHED") {
                let k = if maps("PF_MAP_TYPE_MULT") { f("m_flMultFactor", 1.0) } else { 1.0 };
                let (a, b) = (k * f("m_flNoiseOutputMin", 0.0), k * f("m_flNoiseOutputMax", 1.0));
                return Num { peak: a.max(b), ..Num::of((a + b) / 2.0) };
            } else if share && !maps("PF_MAP_TYPE_NOTCHED") {
                Curve::straight([(0.0, 0.0), (1.0, if maps("PF_MAP_TYPE_MULT") { f("m_flMultFactor", 1.0) } else { 1.0 })])
            } else {
                return unknown(default, None, &format!("a value read from {}", plain(kind)));
            };
            let Some(last) = pts.0.last() else { return Num { unknown: Some("a curve with no points that can be read".into()), ..Num::of(default) } };
            if kind == "PF_TYPE_PARTICLE_NOISE" {
                // the noise only takes the values between its own ends
                let (a, b) = (f("m_flNoiseOutputMin", 0.0), f("m_flNoiseOutputMax", 1.0));
                return over(&pts.over(a, (b - a).max(1e-9)), 1.0).map_or(Num::of(default), |(mean, peak, _)| Num { peak, ..Num::of(mean) });
            }
            let end = if share { 1.0 } else { last.x.clamp(0.0, FAR) };
            let Some((mean, peak, wait)) = over(&pts, end) else { return Num::of(default) };
            // a value over seconds or a count holds its last past its end, where much of the effect is
            let mean = if share || last.x > FAR { mean } else { mean.max((mean + last.y) / 2.0) };
            Num { peak, mean, from: None, unknown: None, wait: if kind == "PF_TYPE_COLLECTION_AGE" { wait } else { 0.0 } }
        }
        other => unknown(default, None, &format!("a value read from {}", plain(other))),
    }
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

/// How bright a colour is, 0 to 1, by `shine`. A colour the file does not hold (one the game hands over) is said with
/// why. One that runs through a gradient is as bright as the gradient is on the way, or where a fixed number stops it.
fn bright(v: &Value, shine: fn([f64; 3]) -> f64) -> Result<f64, String> {
    let rgb = |c: &Value| c.numbers().get(..3).map(|n| shine([n[0], n[1], n[2]]));
    if v.get("m_nType").and_then(Value::as_str) == Some("PVEC_TYPE_FLOAT_INTERP_GRADIENT") {
        let mut pts: Vec<(f64, f64)> = v.at("m_Gradient.m_Stops").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|s| Some((s.get("m_flPosition")?.as_f64()?, rgb(s.get("m_Color")?)?))).collect();
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let pts = Curve::straight(pts);
        let at = v.get("m_FloatInterp").and_then(ledger::range).filter(|(a, b)| a == b).map(|(x, _)| x);
        let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
        let (lo, hi) = (f("m_flInterpInput0", 0.0), f("m_flInterpInput1", 1.0));
        let found = match at {
            Some(x) => {
                let t = ((x - lo) / if (hi - lo).abs() > 1e-9 { hi - lo } else { 1.0 }).clamp(0.0, 1.0);
                pts.at(t)
            }
            None => over(&pts, 1.0).map(|o| o.0),
        };
        if let Some(x) = found {
            return Ok(x.clamp(0.0, 1.0));
        }
    }
    match crate::deep::color(Some(v)) {
        Some(c) => Ok(shine(c)),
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
    /// The same with no limit at 1: how much brighter than its picture a glow is.
    pub glow: f64,
    /// Drawn over what is in front of it (`throughwalls`).
    pub through: bool,
    /// Seconds it shows; infinite when only the game ends it.
    pub seconds: f64,
    /// Seconds from the start of the effect until it is there: the delays of the children above it, its emitter's start.
    pub begins: f64,
    /// Units from the effect's own place that the nearest of it is born.
    pub away: f64,
    /// How far all of it is carried off, one way, over a particle's life, and how long that life is.
    pub drift: f64,
    pub lived: f64,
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
    /// Functions that only move it, and how far each can: no hole while that is no further than Valve's effect goes.
    pub moved: BTreeMap<String, f64>,
    /// What it takes from the game that Valve's effect may not be given: control points and single parts of one.
    pub given: BTreeSet<String>,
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
    pub others: BTreeMap<String, BTreeSet<String>>,
    /// Every control point the tree reads.
    pub reads: BTreeSet<i64>,
    /// How it plays each texture it draws (`frames::Use`), as the table of Valve's effects keeps it.
    pub plays: BTreeSet<(String, String)>,
    /// Children that could not be read.
    pub missing: BTreeSet<String>,
    /// The tree is larger than what is followed.
    pub cut: bool,
    /// What plays when the effect ends (`m_bEndCap`), measured as an effect of its own.
    pub ends: Option<Box<Cue>>,
    systems: usize,
}


/// Semantic phase of a Deadlock `.vpcf_c` particle layer for automated timing, isolation, and framing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VfxPhaseKind {
    CastWindup,
    MuzzleFlash,
    Beam,
    ProjectileTrail,
    GroundAoE,
    ImpactBurst,
    LingeringSmokeSparks,
}

impl VfxPhaseKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CastWindup => "cast",
            Self::MuzzleFlash => "muzzle",
            Self::Beam => "beam",
            Self::ProjectileTrail => "trail",
            Self::GroundAoE => "aoe",
            Self::ImpactBurst => "impact",
            Self::LingeringSmokeSparks => "smoke",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "cast" | "windup" | "cast_windup" => Some(Self::CastWindup),
            "muzzle" | "flash" | "muzzle_flash" => Some(Self::MuzzleFlash),
            "beam" | "rope" | "cable" => Some(Self::Beam),
            "trail" | "projectile" | "projectile_trail" => Some(Self::ProjectileTrail),
            "aoe" | "ground" | "ground_aoe" | "ring" | "decal" => Some(Self::GroundAoE),
            "impact" | "burst" | "impact_burst" | "endcap" => Some(Self::ImpactBurst),
            "smoke" | "sparks" | "lingering" | "linger" => Some(Self::LingeringSmokeSparks),
            _ => None,
        }
    }
}

/// Temporal, spatial, and overdraw profile of one classified VFX layer.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseSpan {
    pub system: String,
    pub class: String,
    pub phase: VfxPhaseKind,
    pub is_endcap: bool,
    pub t_start: f64,
    pub t_peak: f64,
    pub t_end: f64,
    pub infinite: bool,
    pub span: f64,
    pub overdraw_ratio: f64,
    pub additive_bloom: f64,
    pub energy: f64,
    pub through_walls: bool,
    pub sized_by_cps: Vec<i64>,
}

/// Decomposed timeline across all layers (including endcaps) of a `.vpcf_c` tree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VfxTimeline {
    pub phases: Vec<PhaseSpan>,
    pub total_duration: f64,
    pub peak_time: f64,
    pub max_span: f64,
    pub max_overdraw: f64,
    pub max_bloom: f64,
}

fn has_vfx_token(s: &str, words: &[&str]) -> bool {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| !tok.is_empty() && words.iter().any(|w| tok.eq_ignore_ascii_case(w)))
}

fn classify_layer_phase(l: &Layer, is_endcap: bool, total_cps: usize) -> VfxPhaseKind {
    let cls = l.class.to_ascii_lowercase();
    let sys = &l.system;
    if is_endcap {
        return VfxPhaseKind::ImpactBurst;
    }
    if cls.contains("projected") || has_vfx_token(sys, &["aoe", "ring", "ground", "decal", "zone"]) {
        return VfxPhaseKind::GroundAoE;
    }
    if has_vfx_token(sys, &["smoke", "sparks", "ember", "embers", "ash", "dust"]) && !has_vfx_token(sys, &["muzzle"]) {
        return VfxPhaseKind::LingeringSmokeSparks;
    }
    if has_vfx_token(sys, &["impact", "hit", "detonate", "detonation", "explode", "explosion", "burst"]) {
        return VfxPhaseKind::ImpactBurst;
    }
    if cls.contains("rope") || cls.contains("cable") || (cls.contains("trail") && total_cps >= 2 && l.drift <= 1.0) || has_vfx_token(sys, &["beam", "tether", "laser"]) {
        return VfxPhaseKind::Beam;
    }
    if cls.contains("trail") || has_vfx_token(sys, &["trail", "proj", "projectile", "bullet"]) || l.drift > 60.0 {
        return VfxPhaseKind::ProjectileTrail;
    }
    if has_vfx_token(sys, &["muzzle", "flash"]) || (l.lived <= 0.25 && l.seconds <= 0.35 && l.span() <= 70.0 && (l.glow > 1.0 || l.light)) {
        return VfxPhaseKind::MuzzleFlash;
    }
    if has_vfx_token(sys, &["cast", "windup", "charge", "telegraph"]) || (l.begins < 0.05 && l.seconds <= 0.65 && l.lived <= 0.65 && l.glow >= 0.5) {
        return VfxPhaseKind::CastWindup;
    }
    if l.begins > 0.08 && l.lived <= 0.5 && l.glow >= 1.2 {
        return VfxPhaseKind::ImpactBurst;
    }
    VfxPhaseKind::LingeringSmokeSparks
}

impl VfxTimeline {
    /// Decompose a parsed [`Cue`] (and any endcap cue) into a classified, time-ordered phase timeline.
    pub fn from_cue(cue: &Cue) -> Self {
        let mut out = Self::default();
        let total_cps = cue.reads.len();
        let mut best_energy = -1.0_f64;

        let mut push_layers = |layers: &[Layer], is_endcap: bool| {
            let base_offset = if is_endcap {
                out.phases.iter().filter(|p| !p.infinite).map(|p| p.t_end).fold(0.0_f64, f64::max)
            } else {
                0.0
            };
            for l in layers {
                if !l.draws() {
                    continue;
                }
                let phase = classify_layer_phase(l, is_endcap, total_cps);
                let t_start = (if l.begins.is_finite() { l.begins.max(0.0) } else { 0.0 }) + base_offset;
                let infinite = !l.seconds.is_finite() || l.seconds > 30.0;
                let dur = if infinite {
                    if l.lived.is_finite() && l.lived > 0.0 { l.lived.clamp(0.25, 6.0) } else { 2.0 }
                } else {
                    l.seconds.clamp(0.01, 30.0)
                };
                let t_end = t_start + dur;
                let peak_frac = match phase {
                    VfxPhaseKind::MuzzleFlash | VfxPhaseKind::ImpactBurst => 0.20,
                    VfxPhaseKind::CastWindup => 0.70,
                    VfxPhaseKind::LingeringSmokeSparks => 0.35,
                    _ => 0.45,
                };
                let t_peak = t_start + dur * peak_frac;
                let span = if l.span().is_finite() { l.span().max(0.0) } else { 0.0 };
                let r = if l.radius.is_finite() { l.radius.max(0.0) } else { 0.0 };
                let count = if l.count.is_finite() { l.count.max(0.0) } else { 0.0 };
                let overdraw_ratio = if span > 1e-3 {
                    ((count * r * r) / (span * span)).min(10_000.0)
                } else {
                    count.min(10_000.0)
                };
                let additive_bloom = if l.glow.is_finite() { l.glow.max(0.0) } else { 0.0 };
                let energy = l.ink().max(0.0) * (1.0 + additive_bloom);
                if energy > best_energy {
                    best_energy = energy;
                    out.peak_time = t_peak;
                }
                out.total_duration = out.total_duration.max(t_end);
                out.max_span = out.max_span.max(span);
                out.max_overdraw = out.max_overdraw.max(overdraw_ratio);
                out.max_bloom = out.max_bloom.max(additive_bloom);
                out.phases.push(PhaseSpan {
                    system: l.system.clone(),
                    class: l.class.clone(),
                    phase,
                    is_endcap,
                    t_start,
                    t_peak,
                    t_end,
                    infinite,
                    span,
                    overdraw_ratio,
                    additive_bloom,
                    energy,
                    through_walls: l.through,
                    sized_by_cps: l.sized_by.iter().copied().collect(),
                });
            }
        };

        push_layers(&cue.layers, false);
        if let Some(end) = &cue.ends {
            push_layers(&end.layers, true);
        }
        out.phases.sort_by(|a, b| {
            a.t_start
                .total_cmp(&b.t_start)
                .then_with(|| a.t_peak.total_cmp(&b.t_peak))
                .then_with(|| a.phase.cmp(&b.phase))
        });
        out
    }

    /// Return all layers matching a requested VFX phase.
    pub fn filter(&self, phase: VfxPhaseKind) -> Vec<&PhaseSpan> {
        self.phases.iter().filter(|p| p.phase == phase).collect()
    }

    /// Suggested `(t_start, t_peak, t_end)` capture window for the whole effect or a single phase.
    pub fn sample_window(&self, phase: Option<VfxPhaseKind>) -> (f64, f64, f64) {
        let items: Vec<&PhaseSpan> = match phase {
            Some(p) => self.filter(p),
            None => self.phases.iter().collect(),
        };
        if items.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let t_start = items.iter().map(|p| p.t_start).fold(f64::INFINITY, f64::min);
        let t_end = items.iter().map(|p| p.t_end).fold(0.0_f64, f64::max);
        let t_peak = items
            .iter()
            .max_by(|a, b| a.energy.total_cmp(&b.energy).then_with(|| a.additive_bloom.total_cmp(&b.additive_bloom)))
            .map_or((t_start + t_end) * 0.5, |p| p.t_peak);
        (t_start, t_peak, t_end)
    }
}

impl Cue {
    /// Every layer, the ones that play at the end as well.
    fn all(&self) -> Vec<&Layer> {
        self.layers.iter().chain(self.ends.iter().flat_map(|e| e.all())).collect()
    }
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

/// Functions that run only after the game has ended the effect say nothing of what it looks like while it plays, and
/// one kept for the editor never runs in the game.
pub(crate) fn runs(op: &Value) -> bool {
    op.get("m_nOpEndCapState").and_then(Value::as_str) != Some("PARTICLE_ENDCAP_ENDCAP_ON") && !crate::deep::never_runs(op)
}

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).map(Value::as_array).unwrap_or(&[]).iter().filter(|o| runs(o))
}

fn class(v: &Value) -> &str {
    v.get("_class").and_then(Value::as_str).unwrap_or("")
}

/// The control points a system reads, under any name: a key that names one (`m_nControlPoint`, `m_nCPIn`), and a
/// float or vector input whose type says its value comes from one.
pub(crate) fn control_points(v: &Value, out: &mut BTreeSet<i64>) {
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
        "Position", "Movement", "Velocity", "Rotation", "Rotate", "Spin", "Yaw", "Normal", "Lock", "Sequence", "Orient", "Path", "ControlPoint", "CreateOnModel", "CreateFrom", "Snapshot", "Hitbox", "CurlNoise", "TurbulenceForce", "Direction", "Warp", "PlaceOnGround",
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
fn written(op: &Value, size: bool, had: &Num, attr: &dyn Fn(i64) -> Option<Num>) -> Num {
    match op.get("m_InputValue") {
        // a value read from another attribute of the same particle
        Some(v) if v.get("m_nType").and_then(Value::as_str) == Some("PF_TYPE_PARTICLE_FLOAT") => {
            let f = |k: &str, d: f64| v.get(k).and_then(Value::as_f64).unwrap_or(d);
            let map = v.get("m_nMapType").and_then(Value::as_str).unwrap_or("PF_MAP_TYPE_DIRECT");
            let at = |x: f64| match map {
                "PF_MAP_TYPE_DIRECT" => Some(x),
                "PF_MAP_TYPE_MULT" => Some(x * f("m_flMultFactor", 1.0)),
                "PF_MAP_TYPE_REMAP" => Curve::straight([(f("m_flInput0", 0.0), f("m_flOutput0", 0.0)), (f("m_flInput1", 1.0), f("m_flOutput1", 1.0))]).at(x),
                "PF_MAP_TYPE_CURVE" => Curve::of(v).at(x),
                _ => None,
            };
            match attr(f("m_nScalarAttribute", RADIUS as f64) as i64) {
                Some(n) => match (at(n.peak), at(n.mean)) {
                    (Some(a), Some(b)) => Num { peak: a.max(b), mean: b, ..n },
                    _ => num(Some(v), 0.0, size),
                },
                None => num(Some(v), 0.0, size),
            }
        }
        Some(v) => num(Some(v), 0.0, size),
        None => Num { unknown: Some(format!("a function that states no value{}", mark(op))), ..had.clone() },
    }
}

/// Measure a system and everything under it.
pub fn measure(path: &str, root: &Value, files: &Files) -> Cue {
    let mut cue = Cue::default();
    let mut above = vec![path.to_string()];
    go(path, root, files, 0, &mut above, &Above::default(), &mut cue);
    cue
}

fn go(path: &str, v: &Value, files: &Files, depth: usize, above: &mut Vec<String>, above_it: &Above, cue: &mut Cue) {
    cue.systems += 1;
    if cue.systems > MAX_SYSTEMS || cue.layers.len() > MAX_LAYERS {
        cue.cut = true;
        return;
    }
    control_points(v, &mut cue.reads);
    // control points the effect sets for itself are not the game's to hand over
    let mut above_it = above_it.clone();
    for op in list(v, "m_PreEmissionOperators").chain(list(v, "m_Operators")) {
        if class(op).contains("SetSingleControlPointPosition") {
            above_it.set.insert(op.get("m_nCP1").and_then(Value::as_f64).unwrap_or(1.0) as i64);
        } else if class(op).contains("SetControlPointPositions") {
            for (k, d) in [("m_nCP1", 1.0), ("m_nCP2", 2.0), ("m_nCP3", 3.0), ("m_nCP4", 4.0)] {
                above_it.set.insert(op.get(k).and_then(Value::as_f64).unwrap_or(d) as i64);
            }
        }
    }
    above_it.own.extend(ledger::sets(&mut list(v, "m_PreEmissionOperators").chain(list(v, "m_Operators"))));
    let first = cue.layers.len();
    let lasts = layers(path, v, files, &above_it, cue);
    // what is not accounted for in the system itself holds for everything under it, which is started, moved and culled
    // with it
    let (mut whole, mut moved) = (BTreeSet::new(), BTreeMap::new());
    // functions that start, stop or choose among the children of one group
    let mut groups: Vec<(i64, String)> = Vec::new();
    ledger::system(v, lasts, &mut whole);
    for op in list(v, "m_PreEmissionOperators") {
        let c = class(op).trim_start_matches("C_OP_");
        if c.contains("ControlPoint") && !c.starts_with("Stop") || c.contains("CP") && !c.contains("Duration") {
            carried(op, c, 1.0, &mut whole, &mut moved);
        } else {
            let hole = format!("when it plays ({c}{})", mark(op));
            match op.get("m_nChildGroupID").and_then(Value::as_f64) {
                Some(g) if c.contains("Child") => groups.push((g as i64, hole)),
                _ => {
                    whole.insert(hole);
                }
            }
        }
    }
    for c in v.get("m_Children").map(Value::as_array).unwrap_or(&[]) {
        if c.get("m_bDisableChild").and_then(Value::as_bool) == Some(true) {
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
        let mut entry = BTreeSet::new();
        ledger::child(c, &mut entry);
        let group = child.get("m_nGroupID").and_then(Value::as_f64).unwrap_or(0.0) as i64;
        entry.extend(groups.iter().filter(|(g, _)| *g == group).map(|(_, hole)| hole.clone()));
        let first = cue.layers.len();
        above.push(name.clone());
        let late = c.get("m_flDelay").and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
        // a child that plays when the effect ends is not part of what it looks like while it plays
        if c.get("m_bEndCap").and_then(Value::as_bool) == Some(true) {
            let mut end = cue.ends.take().unwrap_or_default();
            end.systems = cue.systems;
            go(&name, &child, files, depth + 1, above, &Above { late, ..above_it.clone() }, &mut end);
            above.pop();
            (cue.systems, cue.cut) = (end.systems, cue.cut || end.cut);
            cue.ends = Some(end);
            if cue.cut {
                return;
            }
            continue;
        }
        go(&name, &child, files, depth + 1, above, &Above { late: above_it.late + late, ..above_it.clone() }, cue);
        above.pop();
        for x in cue.layers.iter_mut().skip(first) {
            if let Some(l) = &level {
                x.only.insert(format!("only at detail level {}", l.trim_start_matches("PARTICLEDETAIL_").to_ascii_lowercase()));
            }
            x.unsure.extend(entry.iter().cloned());
        }
        if cue.cut {
            return;
        }
    }
    for x in cue.layers.iter_mut().skip(first) {
        x.unsure.extend(whole.iter().cloned());
        x.moved.extend(moved.iter().map(|(k, u)| (k.clone(), *u)));
    }
}

/// What the systems above one give it.
#[derive(Clone, Default)]
struct Above {
    /// Control points they set to a fixed place, which are not the game's to size an effect with.
    set: BTreeSet<i64>,
    /// Every control point they set, and a mark of how.
    own: BTreeMap<i64, String>,
    /// Seconds until it is started.
    late: f64,
}

/// A function that only moves what is there: how far it can, or that it can take particles away as well.
fn carried(op: &Value, name: &str, life: f64, unsure: &mut BTreeSet<String>, moved: &mut BTreeMap<String, f64>) {
    let m = ledger::moves(op, life);
    if m.kills {
        unsure.insert(format!("how many it draws ({name}{})", mark(op)));
    }
    if m.units > 0.0 {
        moved.insert(format!("where it draws ({name}{})", mark(op)), m.units);
    }
}

/// How many particles a system holds at once, for how long it makes them, and when it starts to: (alive at once given a
/// lifetime, seconds of emission, seconds until the first).
fn emitted(v: &Value, life: f64, unsure: &mut BTreeSet<String>) -> (f64, f64, f64) {
    let cap = v.get("m_nMaxParticles").and_then(Value::as_f64).unwrap_or(1000.0).max(0.0);
    let (mut alive, mut lasts) = (v.get("m_nInitialParticles").and_then(Value::as_f64).unwrap_or(0.0), 0.0f64);
    let mut begins = if alive > 0.0 { 0.0 } else { f64::INFINITY };
    for e in list(v, "m_Emitters") {
        // particles taken from a snapshot or from the parent's: as many as those hold, which only the game knows
        let given = e.get("m_nSnapshotControlPoint").and_then(Value::as_f64).is_some_and(|x| x >= 0.0) || ["m_flInitFromKilledParentParticles", "m_flParentParticleScale"].iter().any(|k| e.get(k).is_some_and(|x| num(Some(x), 0.0, false).peak != 0.0));
        if given {
            unsure.insert(format!("how many it draws (as many as it is given in game{})", mark(e)));
            alive += 1.0;
        }
        // a start the game hands over is taken as at once, and one it reads from elsewhere is said to be unknown
        let start = num(e.get("m_flStartTime"), 0.0, false);
        if let Some(w) = &start.unknown {
            unsure.insert(format!("when it draws ({w})"));
        }
        let start = if start.from.is_some() { 0.0 } else { start.peak.max(0.0) };
        ledger::function(e, EMITTER, unsure);
        for (k, least) in [("m_nMaxEmittedPerFrame", 1.0), ("m_nLimitPerUpdate", 1.0)] {
            if e.get(k).and_then(Value::as_f64).is_some_and(|x| x < least) {
                unsure.insert(format!("how many it draws ({k}{})", mark(e)));
            }
        }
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
                let n = if n.from.is_some() { n.peak.max(1.0) } else { n.peak };
                alive += n;
                if n > 0.0 {
                    begins = begins.min(start);
                }
            }
            "C_OP_ContinuousEmitter" => {
                let (rate, span) = (num(e.get("m_flEmitRate"), 100.0, false), num(e.get("m_flEmissionDuration"), 0.0, false));
                need(&rate);
                need(&span);
                let span = if span.peak <= 0.0 { f64::INFINITY } else { span.peak };
                if rate.peak > 0.0 {
                    alive += (rate.peak * life.min(span)).max(1.0);
                    lasts = lasts.max(span);
                    // the first one comes after a whole one is due, however slowly they come
                    begins = begins.min(start + rate.wait + if e.get("m_bForceEmitOnFirstUpdate").and_then(Value::as_bool) == Some(true) { 0.0 } else { 1.0 / rate.peak });
                }
            }
            "C_OP_MaintainEmitter" => {
                let n = num(e.get("m_nParticlesToMaintain"), 100.0, false);
                need(&n);
                alive += n.peak;
                lasts = f64::INFINITY;
                if n.peak > 0.0 {
                    begins = begins.min(start + n.wait);
                }
            }
            "C_OP_NoiseEmitter" => {
                let rate = e.get("m_flOutputMax").and_then(Value::as_f64).unwrap_or(100.0);
                if rate > 0.0 {
                    alive += (rate * life.min(1e6)).max(1.0);
                    lasts = f64::INFINITY;
                    begins = begins.min(start + 1.0 / rate);
                }
            }
            other => {
                unsure.insert(format!("how many it draws ({other})"));
            }
        }
    }
    (alive.min(cap), lasts, if begins.is_finite() { begins } else { 0.0 })
}

/// The settings of an emitter that are read, or that only say how the same particles are spread over the frames.
const EMITTER: &[&str] = &[
    "m_flStartTime", "m_nParticlesToEmit", "m_flEmitRate", "m_flEmissionDuration", "m_nParticlesToMaintain", "m_flOutputMax", "m_flOutputMin", "m_nSnapshotControlPoint", "m_flInitFromKilledParentParticles", "m_flParentParticleScale", "m_nMaxEmittedPerFrame", "m_nLimitPerUpdate",
    "m_bForceEmitOnFirstUpdate", "m_bForceEmitOnLastUpdate", "m_nEmitterIndex", "m_flNoiseScale", "m_flOffset", "m_flWorldNoiseScale", "m_flWorldTimeScale",
];

/// What is read of the functions the measure knows. A setting of theirs that is not here is a hole.
fn reads(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "InitFloat" | "InitVec" | "SetFloat" | "SetVec" => &["m_InputValue", "m_nOutputField", "m_nSetMethod", "m_bNormalizedOutput"],
        "RandomColor" => &["m_ColorMin", "m_ColorMax", "m_TintMin", "m_TintMax", "m_flTintPerc", "m_flUpdateThreshold", "m_nTintBlendMode", "m_nFieldOutput", "m_nTintCP", "m_flLightAmplification"],
        "RandomRadius" => &["m_flRadiusMin", "m_flRadiusMax", "m_flRadiusRandExponent"],
        "RandomLifeTime" => &["m_fLifetimeMin", "m_fLifetimeMax", "m_fLifetimeRandExponent"],
        "RandomAlpha" => &["m_nAlphaMin", "m_nAlphaMax", "m_flAlphaRandExponent"],
        // where a particle is born: the point is judged by whether Valve's effect is given it, the rest is measured
        "RingWave" => &["m_TransformInput", "m_bEvenDistribution", "m_bXYVelocityOnly", "m_flInitialRadius", "m_flInitialSpeedMax", "m_flInitialSpeedMin", "m_flParticlesPerOrbit", "m_flPitch", "m_flRoll", "m_flYaw", "m_flThickness", "m_nAssociatedEmitterIndex"],
        "CreateWithinSphereTransform" => &[
            "m_LocalCoordinateSystemSpeedMax", "m_LocalCoordinateSystemSpeedMin", "m_TransformInput", "m_bLocalCoords", "m_fRadiusMax", "m_fRadiusMin", "m_fSpeedMax", "m_fSpeedMin", "m_fSpeedRandExp", "m_flEndCPGrowthTime", "m_nAssociatedEmitterIndex", "m_nFieldOutput",
            "m_nFieldVelocity", "m_vecDistanceBias", "m_vecDistanceBiasAbs",
        ],
        "CreateWithinBox" => &["m_vecMin", "m_vecMax", "m_bLocalSpace", "m_nControlPointNumber", "m_randomnessParameters"],
        "PositionOffset" => &["m_OffsetMin", "m_OffsetMax", "m_TransformInput", "m_bLocalCoords", "m_bProportional"],
        "Decay" => &["m_bForcePreserveParticleOrder", "m_bRopeDecay"],
        "InterpolateRadius" => &["m_flStartScale", "m_flEndScale", "m_flStartTime", "m_flEndTime", "m_flBias", "m_bEaseInAndOut"],
        "FadeInSimple" => &["m_flFadeInTime", "m_nFieldOutput"],
        "FadeOutSimple" => &["m_flFadeOutTime", "m_nFieldOutput"],
        "FadeIn" => &["m_flFadeInTimeMin", "m_flFadeInTimeMax", "m_flFadeInTimeExp", "m_bProportional"],
        "FadeOut" => &["m_flFadeOutTimeMin", "m_flFadeOutTimeMax", "m_flFadeOutTimeExp", "m_flFadeBias", "m_bProportional", "m_bEaseInAndOut"],
        "FadeAndKill" | "FadeAndKillForTracers" => &["m_flStartFadeInTime", "m_flEndFadeInTime", "m_flStartFadeOutTime", "m_flEndFadeOutTime", "m_flStartAlpha", "m_flEndAlpha", "m_bForcePreserveParticleOrder"],
        "ColorInterpolate" => &["m_ColorFade", "m_flFadeStartTime", "m_flFadeEndTime", "m_bEaseInOut", "m_nFieldOutput"],
        "BasicMovement" => &["m_Gravity", "m_fDrag", "m_massControls", "m_nMaxConstraintPasses", "m_bUseNewCode"],
        _ => return None,
    })
}

/// An attribute that `op` writes and the measure does not follow. The renderers say whether it matters: one that takes
/// its alpha, its trail's length or what it cuts away from it. Anything else is how it is turned or which frame it shows.
fn aside(op: &Value, a: i64, renderers: &[&Value], unsure: &mut BTreeSet<String>) {
    const NORMAL: i64 = 21;
    // a picture laid flat on a direction that is none has no side to be seen from
    if a == NORMAL && extent(op.get("m_InputValue")).is_some_and(|e| e.iter().all(|p| p.0.abs().max(p.1.abs()) < 0.1)) {
        unsure.insert(format!("how large it is (which way it faces{})", mark(op)));
    }
    const TRAIL_LENGTH: i64 = 10;
    const BORN: i64 = 8;
    let read = renderers.iter().any(|r| {
        let trail = class(r).ends_with("RenderTrails") && a == TRAIL_LENGTH;
        trail || r.members().iter().any(|(k, v)| {
            let number = (k.contains("Alpha2Field") || k == "m_nSelfIllumPerParticle" || k == "m_nVertCropField" || k == "m_nSubModelField" || k == "m_nBodyGroupField") && v.as_f64() == Some(a as f64);
            // the renderers name what cuts a picture away by a word, not a number: the extra data, whichever it is
            number || (k.starts_with("m_nPerParticleAlpha") && matches!(a, 18 | 19 | 26..=28))
        })
    });
    if a == BORN {
        unsure.insert(format!("how long it lasts (when it was born{})", mark(op)));
    } else if read && !(a == TRAIL_LENGTH && op.get("m_InputValue").and_then(ledger::range).is_some_and(|(least, _)| least >= 0.02)) {
        unsure.insert(format!("how solid it is (attribute {a}, which its renderer reads{})", mark(op)));
    }
}

/// A vector as the file states it, least and most of each part: a literal, or a random one between two.
fn extent(v: Option<&Value>) -> Option<[(f64, f64); 3]> {
    let v = v?;
    let of = |n: Vec<f64>| (n.len() >= 3).then(|| [(n[0], n[0]), (n[1], n[1]), (n[2], n[2])]);
    of(v.numbers()).or_else(|| match v.get("m_nType").and_then(Value::as_str) {
        Some("PVEC_TYPE_LITERAL") | None => of(v.get("m_vLiteralValue")?.numbers()),
        Some("PVEC_TYPE_FLOAT_COMPONENTS") => {
            let part = |k: &str| v.get(k).and_then(ledger::range);
            Some([part("m_FloatComponentX")?, part("m_FloatComponentY")?, part("m_FloatComponentZ")?])
        }
        _ => None,
    })
}

/// Of everything between two vectors, the part nearest to nothing: how far every particle is moved, one way.
fn nearest(a: Option<&Value>, b: Option<&Value>) -> [f64; 3] {
    let zero = [(0.0, 0.0); 3];
    let (a, b) = (extent(a).unwrap_or(zero), extent(b).unwrap_or(zero));
    std::array::from_fn(|i| {
        let (lo, hi) = (a[i].0.min(b[i].0), a[i].1.max(b[i].1));
        if lo > 0.0 { lo } else if hi < 0.0 { hi } else { 0.0 }
    })
}

fn long(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Every renderer of one system as layers. Returns how long what it draws is there.
fn layers(path: &str, v: &Value, files: &Files, above: &Above, cue: &mut Cue) -> f64 {
    let renderers: Vec<&Value> = list(v, "m_Renderers").collect();
    if renderers.is_empty() {
        return 0.0;
    }
    let base = v.get("m_ConstantColor").map(Value::numbers).unwrap_or_default();
    let fixed = |x: f64| Attr { value: Num::of(x), over: Num::of(1.0) };
    let mut unsure: BTreeSet<String> = BTreeSet::new();
    let mut life = fixed(v.get("m_flConstantLifespan").and_then(Value::as_f64).unwrap_or(1.0));
    let mut radius = fixed(v.get("m_flConstantRadius").and_then(Value::as_f64).unwrap_or(5.0));
    let mut alpha = fixed(base.get(3).copied().unwrap_or(255.0) / 255.0);
    let mut alpha2 = fixed(1.0);
    let mut light: Result<f64, String> = Ok(if base.len() >= 3 { (files.shine)([base[0], base[1], base[2]]) } else { 1.0 });
    // how far from the origin, and at what speed, a particle is born
    let (mut reach, mut speed) = (Num::of(0.0), Num::of(0.0));
    // how far every particle of it is put, and pushed each second, one way; how near to its place the nearest is born,
    // and the least it flies outwards
    let (mut put, mut push, mut inner, mut slowest) = ([0.0f64; 3], [0.0f64; 3], 0.0f64, 0.0f64);
    // what its functions keep in the attributes nothing here follows, for the ones that read them
    let mut kept_by: BTreeMap<i64, Num> = BTreeMap::new();
    let add = |to: &mut [f64; 3], x: [f64; 3]| (0..3).for_each(|i| to[i] += x[i]);
    let mut movers: Vec<(&Value, String)> = Vec::new();

    for op in list(v, "m_Initializers") {
        let c = class(op).trim_start_matches("C_INIT_");
        if let Some(known) = reads(c) {
            ledger::function(op, known, &mut unsure);
        }
        match c {
            "InitFloat" => {
                let f = field(op);
                let had = match f {
                    LIFE => &life,
                    ALPHA => &alpha,
                    ALPHA2 => &alpha2,
                    _ => &radius,
                };
                let attr = |a: i64| match a {
                    LIFE => Some(life.total()),
                    RADIUS => Some(radius.total()),
                    ALPHA => Some(alpha.total()),
                    ALPHA2 => Some(alpha2.total()),
                    _ => kept_by.get(&a).cloned(),
                };
                let x = written(op, f == RADIUS, &had.value, &attr);
                if !matches!(f, LIFE | RADIUS | ALPHA | ALPHA2) {
                    if op.get("m_nSetMethod").is_none() {
                        kept_by.insert(f, x.clone());
                    } else {
                        kept_by.remove(&f);
                    }
                }
                match f {
                    LIFE => life.write(op, x, true),
                    RADIUS => radius.write(op, x, true),
                    ALPHA => alpha.write(op, x, true),
                    ALPHA2 => alpha2.write(op, x, true),
                    other => aside(op, other, &renderers, &mut unsure),
                }
            }
            "InitVec" if field_or(op, TINT) == TINT => {
                if let Some(x) = op.get("m_InputValue") {
                    light = bright(x, files.shine);
                }
            }
            "InitVec" if matches!(field_or(op, TINT), 0 | 2) => movers.push((op, c.to_string())),
            "InitVec" => aside(op, field_or(op, TINT), &renderers, &mut unsure),
            // a colour it keeps beside its own, for what reads it
            "RandomColor" if field_or(op, TINT) != TINT => aside(op, field_or(op, TINT), &renderers, &mut unsure),
            "RandomColor" => {
                let (a, b) = (op.get("m_ColorMin").map(|x| bright(x, files.shine)).unwrap_or(Ok(1.0)), op.get("m_ColorMax").map(|x| bright(x, files.shine)).unwrap_or(Ok(1.0)));
                light = a.and_then(|a| b.map(|b| (a + b) / 2.0));
            }
            "RandomRadius" => radius.value = num(op.get("m_flRadiusMax"), 1.0, true),
            "RandomLifeTime" => life.value = Num::of((num(op.get("m_fLifetimeMin"), 0.0, false).peak + num(op.get("m_fLifetimeMax"), 0.0, false).peak) / 2.0),
            "RandomAlpha" => alpha.value = Num::of((num(op.get("m_nAlphaMin"), 255.0, false).peak + num(op.get("m_nAlphaMax"), 255.0, false).peak) / 510.0),
            "RingWave" => {
                reach = reach.larger(num(op.get("m_flInitialRadius"), 0.0, true).plus(&num(op.get("m_flThickness"), 0.0, true)));
                speed = speed.larger(num(op.get("m_flInitialSpeedMax"), 0.0, true));
                inner = inner.max(num(op.get("m_flInitialRadius"), 0.0, true).peak);
                slowest = slowest.max(least(op.get("m_flInitialSpeedMin")));
            }
            "CreateWithinSphereTransform" => {
                reach = reach.larger(num(op.get("m_fRadiusMax"), 0.0, true));
                speed = speed.larger(num(op.get("m_fSpeedMax"), 0.0, true));
                if let Some(s) = length(op.get("m_LocalCoordinateSystemSpeedMax")) {
                    speed = speed.larger(Num::of(s));
                }
                add(&mut push, nearest(op.get("m_LocalCoordinateSystemSpeedMin"), op.get("m_LocalCoordinateSystemSpeedMax")));
                inner = inner.max(num(op.get("m_fRadiusMin"), 0.0, true).peak);
                slowest = slowest.max(least(op.get("m_fSpeedMin")));
            }
            "CreateWithinBox" => {
                let far = length(op.get("m_vecMin")).unwrap_or(0.0).max(length(op.get("m_vecMax")).unwrap_or(0.0));
                reach = reach.larger(Num::of(far));
                add(&mut put, nearest(op.get("m_vecMin"), op.get("m_vecMax")));
            }
            "PositionOffset" => {
                let k = if op.get("m_bProportional").and_then(Value::as_bool) == Some(true) { radius.total().peak } else { 1.0 };
                add(&mut put, nearest(op.get("m_OffsetMin"), op.get("m_OffsetMax")).map(|x| x * k));
            }
            // a shortest trail of nothing is no trail
            "RandomTrailLength" if least(op.get("m_flMinLength")) < 0.02 && op.get("m_flMinLength").is_some() => {
                unsure.insert(format!("how large it is ({c}{})", mark(op)));
            }
            _ if HARMLESS.contains(&c) => {}
            _ if other(op, c, &renderers, &mut unsure) => movers.push((op, c.to_string())),
            _ => {}
        }
    }
    let (mut gravity, mut drag) = ([0.0f64; 3], 0.0f64);
    // what ends a particle: with nothing that does, it stays until the game ends the effect
    let mut dies = false;
    // the share of its life a fade leaves it seen
    let mut faded = 1.0f64;
    for op in list(v, "m_Operators") {
        let c = class(op).trim_start_matches("C_OP_");
        let f = |k: &str, d: f64| op.get(k).and_then(Value::as_f64).unwrap_or(d);
        if let Some(known) = reads(c) {
            ledger::function(op, known, &mut unsure);
        }
        match c {
            "Decay" => dies = true,
            "SetFloat" => {
                let out = field(op);
                let attr = |a: i64| match a {
                    LIFE => Some(life.total()),
                    RADIUS => Some(radius.total()),
                    ALPHA => Some(alpha.total()),
                    ALPHA2 => Some(alpha2.total()),
                    _ => kept_by.get(&a).cloned(),
                };
                let x = written(op, out == RADIUS, &Num::of(1.0), &attr);
                if !matches!(out, LIFE | RADIUS | ALPHA | ALPHA2) {
                    kept_by.remove(&out);
                }
                match out {
                    LIFE => life.write(op, x, false),
                    RADIUS => radius.write(op, x, false),
                    ALPHA => alpha.write(op, x, false),
                    ALPHA2 => alpha2.write(op, x, false),
                    other => aside(op, other, &renderers, &mut unsure),
                }
            }
            "SetVec" if field_or(op, TINT) == TINT => {
                if let (Some(x), false) = (op.get("m_InputValue"), op.get("m_nSetMethod").and_then(Value::as_str).is_some_and(|s| s.contains("SCALE"))) {
                    light = bright(x, files.shine);
                } else if let Some(x) = op.get("m_InputValue") {
                    // a colour times another: never brighter than either
                    light = light.and_then(|l| bright(x, files.shine).map(|b| l * b));
                }
            }
            "SetVec" if matches!(field_or(op, TINT), 0 | 2) => movers.push((op, c.to_string())),
            "SetVec" => aside(op, field_or(op, TINT), &renderers, &mut unsure),
            "InterpolateRadius" => {
                let (a, b) = (f("m_flStartScale", 1.0), f("m_flEndScale", 1.0));
                let (x, y) = (f("m_flStartTime", 0.0).clamp(0.0, 1.0), f("m_flEndTime", 1.0).clamp(0.0, 1.0));
                let mean = a * x + (a + b) / 2.0 * (y - x).max(0.0) + b * (1.0 - y.max(x));
                radius.over = radius.over.times(&Num { peak: a.max(b), ..Num::of(mean) });
            }
            "BasicMovement" => {
                let g = nearest(op.get("m_Gravity"), op.get("m_Gravity"));
                add(&mut gravity, g);
                drag = drag.max(num(op.get("m_fDrag"), 0.0, false).mean.clamp(0.0, 0.99));
            }
            // a share of its life, or seconds of it
            "FadeIn" | "FadeOut" => {
                let t = if c == "FadeIn" { f("m_flFadeInTimeMin", 0.25) } else { f("m_flFadeOutTimeMin", 0.25) };
                let whole = if op.get("m_bProportional").and_then(Value::as_bool) == Some(false) { life.total().peak.max(1e-6) } else { 1.0 };
                // one longer than the particle lives never gets to the end of it
                let t = t.max(0.0) / whole;
                faded *= if t <= 1.0 { 1.0 - t / 2.0 } else if c == "FadeIn" { 0.5 / t } else { 0.5 };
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
                if let (Some(to), Ok(from)) = (op.get("m_ColorFade").map(|x| bright(x, files.shine)), &light) {
                    light = to.map(|t| (t + from) / 2.0);
                }
            }
            _ if HARMLESS.contains(&c) => {}
            _ if other(op, c, &renderers, &mut unsure) => movers.push((op, c.to_string())),
            _ => {}
        }
    }
    movers.extend(list(v, "m_ForceGenerators").chain(list(v, "m_Constraints")).map(|op| (op, class(op).trim_start_matches("C_OP_").to_string())));
    let life = life.total();
    let lived = if dies { life.peak.max(0.0) } else { f64::INFINITY };
    if let Some(w) = life.unknown.as_ref().filter(|_| dies) {
        unsure.insert(format!("how long it lasts ({w})"));
    }
    let (count, making, begins) = emitted(v, lived, &mut unsure);
    let mut moved = BTreeMap::new();
    for (op, name) in &movers {
        carried(op, name, lived, &mut unsure, &mut moved);
    }
    // how long a push lasts: drag takes its share of the speed away thirty times a second
    let t = if lived.is_finite() { lived } else { 1.0 };
    let slows = -30.0 * (1.0 - drag).ln();
    let glide = if slows > 1e-6 { (1.0 - (-slows * t).exp()) / slows } else { t };
    let fall = if slows > 1e-6 { (t - glide) / slows } else { t * t / 2.0 };
    let drift = long(std::array::from_fn(|i| push[i] * glide + gravity[i] * fall)) + slowest * glide;
    let (radius, alpha) = (radius.total(), alpha.total().times(&alpha2.total()));
    // a push that slows down goes less far than this; both sides are measured the same way
    let fly = Num { peak: speed.peak * if lived.is_finite() { lived } else { 1.0 }, ..speed.clone() };
    let mut sized_by: BTreeSet<i64> = BTreeSet::new();
    for n in [&radius, &reach, &speed] {
        if let Some(cp) = n.from.filter(|cp| !above.set.contains(cp)) {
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
    // not drawn from further off, and not started from further off: the nearer of the two
    let far = ["m_flMaxDrawDistance", "m_flMaxCreationDistance"].iter().filter_map(|k| v.get(k).and_then(Value::as_f64)).filter(|x| *x > 0.0).fold(f64::INFINITY, f64::min);
    // what it takes from the game: whole points place it, and a single part of one sizes, times or fades it
    let (mut whole, mut parts, mut given) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    ledger::takes(v, &mut whole, &mut parts);
    // every effect is put at control point 0
    given.extend(whole.iter().filter(|cp| **cp > 0 && !above.own.contains_key(cp)).map(|cp| format!("control point {cp}")));
    // the point that turns a picture's colour, set by the effect itself
    let turned: BTreeSet<i64> = renderers.iter().filter_map(|r| r.get("m_nHSVShiftControlPoint").and_then(Value::as_f64)).map(|x| x as i64).collect();
    given.extend(turned.iter().filter_map(|cp| above.own.get(cp).map(|how| format!("control point {cp}, as it sets it itself{how}"))));
    given.extend(parts.iter().map(|(cp, part)| match above.own.get(cp) {
        Some(how) => format!("part {part} of control point {cp}, as it sets it itself{how}"),
        None => format!("part {part} of control point {cp}"),
    }));
    // a picture that is only there for a moment of its life at its size is not there at that size for the rest
    let kept = if radius.peak > 0.0 { (radius.mean / radius.peak).clamp(0.0, 1.0) } else { 0.0 };
    let wait = radius.wait.max(alpha.wait);
    let limits = Seen {
        count,
        making,
        lived,
        radius: &radius,
        alpha: alpha.mean * faded * kept,
        reach: reach.peak + fly.peak,
        light: &light,
        far,
        begins: above.late + begins + wait,
        away: (long(put) - reach.peak).max(inner - long(put)).max(0.0),
        drift,
        through: v.get("m_bScreenSpaceEffect").and_then(Value::as_bool) == Some(true),
        moved: &moved,
        given: &given,
        frames: &Choice::of(v),
    };
    for r in renderers {
        renderer(path, r, files, &limits, &sized_by, &only, &unsure, cue);
    }
    making + lived
}

/// The least a float input can be, when the file says.
fn least(v: Option<&Value>) -> f64 {
    v.and_then(ledger::range).map_or(0.0, |r| r.0.max(0.0))
}

fn field_or(op: &Value, d: i64) -> i64 {
    ["m_nOutputField", "m_nFieldOutput"].iter().find_map(|k| op.get(k).and_then(Value::as_f64)).unwrap_or(d as f64) as i64
}

/// Functions that say nothing of how much shows: they end or keep particles as the game ends the effect, or choose a
/// frame of the texture.
const HARMLESS: &[&str] = &["EndCapTimedDecay", "EndCapTimedFreeze", "LerpEndCapScalar", "LerpEndCapVector", "RandomTrailLength", "RandomYawFlip", "RandomNamedModelSequence", "RandomModelSequence", "RemapNamedModelSequenceToScalar"];

/// A function that is not measured: said when it writes something a player sees, or can take particles away. Returns
/// whether it is one that only moves them, for how far it can.
fn other(op: &Value, name: &str, renderers: &[&Value], unsure: &mut BTreeSet<String>) -> bool {
    let named = ["m_nOutputField", "m_nFieldOutput", "m_nField", "m_nOutputFieldNumber"].iter().find_map(|k| op.get(k).and_then(Value::as_f64)).map(|x| x as i64);
    // what a function that names no attribute writes: the radius for one that works on numbers (an oscillator's is the
    // alpha), the place for one that works on vectors
    let field = named.unwrap_or(match name {
        n if n.contains("Vec") => 0,
        n if n.starts_with("Oscillate") => ALPHA,
        n if n.contains("Scalar") || n.contains("Float") || matches!(n, "Noise" | "CreationNoise") => RADIUS,
        _ => -1,
    });
    let what = match field {
        LIFE => "how long it lasts",
        RADIUS => "how large it is",
        ALPHA | ALPHA2 => "how solid it is",
        TINT => "its colour",
        _ if ["Cull", "Kill", "Decay"].iter().any(|w| name.contains(w)) => "how many it draws",
        0 | 2 => return true,
        _ if field > 0 => {
            aside(op, field, renderers, unsure);
            // one that moves a particle may say as well what else it writes
            return moves_only(name) && !["Sequence", "Rotation", "Yaw"].iter().any(|w| name.contains(w));
        }
        // the length of a sequence at a rate of its own, which it takes for the particle's life
        _ if matches!(name, "AgeNoise" | "SequenceLifeTime") => "how long it lasts",
        _ if moves_only(name) => return true,
        _ => "how many it draws",
    };
    unsure.insert(format!("{what} ({name}{})", mark(op)));
    false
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
    begins: f64,
    away: f64,
    drift: f64,
    through: bool,
    moved: &'a BTreeMap<String, f64>,
    given: &'a BTreeSet<String>,
    frames: &'a Choice,
}

#[allow(clippy::too_many_arguments)] // one call, and a struct for it would only name the same eight things again
fn renderer(path: &str, r: &Value, files: &Files, s: &Seen, sized_by: &BTreeSet<i64>, only: &BTreeSet<String>, unsure: &BTreeSet<String>, cue: &mut Cue) {
    if cue.layers.len() >= MAX_LAYERS {
        cue.cut = true;
        return;
    }
    let c = class(r).trim_start_matches("C_OP_Render").to_string();
    let mut unsure = unsure.clone();
    ledger::renderer(r, &mut unsure);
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
        match bright(x, files.shine) {
            Ok(b) => light *= b,
            Err(w) => {
                unsure.insert(format!("its colour ({w})"));
            }
        }
    }
    let mut strength = s.alpha * solid.mean;
    let mut bright_over = 1.0;
    let (mut screen, mut is_light, mut away, mut count) = (f64::INFINITY, false, s.away, s.count);
    // the two ends of a rope or trail: what is at one and nothing at the other shows as half
    let ends = |a: &str, b: &str| (num(r.get(a), 1.0, false).mean + num(r.get(b), 1.0, false).mean) / 2.0;
    let shade = |k: &str| r.get(k).map_or(1.0, |x| bright(x, files.shine).unwrap_or(1.0));
    match c.as_str() {
        "Sprites" | "Ropes" | "Trails" | "Cables" => {
            let blend = r.get("m_nOutputBlendMode").and_then(Value::as_str).unwrap_or("");
            // an additive layer adds its light, so a black one draws nothing; a blended one covers what is behind it
            let adds = blend.ends_with("MODE_ADD");
            let along = (c != "Sprites").then(|| ledger::along(r)).flatten();
            let (shown, peak) = drawn(r, files, s, adds, along, &mut unsure, &mut cue.plays);
            ledger::added(r, adds, &mut unsure);
            strength *= shown * peak * ends("m_flHeadAlphaScale", "m_flTailAlphaScale").clamp(0.0, 1.0);
            // a tail or head that is narrower takes its part of the width; a wider one is no loss
            strength *= ends("m_flRadiusHeadTaper", "m_flRadiusTaper").clamp(0.0, 1.0);
            if adds {
                // lit by itself, by the world, or by neither
                let lit = num(r.get("m_flSelfIllumAmount"), 0.0, false).peak + num(r.get("m_flDiffuseAmount"), 1.0, false).peak;
                strength *= light * over.peak * lit.clamp(0.0, 1.0) * (shade("m_vecHeadColorScale") + shade("m_vecTailColorScale")) / 2.0;
            } else {
                bright_over = light * over.peak;
            }
            // a picture's middle may be moved, in shares of its own size
            let aside = |k: &str| r.get(k).and_then(ledger::range).map_or(0.0f64, |(a, b)| if a > 0.0 { a } else { (-b).max(0.0) });
            away += radius * aside("m_flCenterXOffset").hypot(aside("m_flCenterYOffset"));
            let clamp = |k: &str| num(r.get(k), f64::INFINITY, false).peak;
            screen = clamp("m_flMaxSize").min(clamp("m_flEndFadeSize").max(clamp("m_flStartFadeSize")));
            // it fades out between two sizes on screen. One of Valve's 3776 that fade states a single end (6965), and what
            // the game takes for the other has not been seen
            if let (Some(one), None) | (None, Some(one)) = (r.get("m_flStartFadeSize"), r.get("m_flEndFadeSize")) {
                unsure.insert(format!("from what size on screen it fades out (one end of the fade is not stated{})", mark(one)));
            }
            if r.get("m_bRefract").and_then(Value::as_bool) == Some(true) {
                let how = ["m_flRefractAmount", "m_nRefractBlurRadius", "m_nRefractBlurType", "m_bRefractSolid"].iter().filter_map(|k| Some((k.to_string(), r.get(k)?.clone()))).collect();
                unsure.insert(format!("how solid it is (it bends what is behind it{})", mark(&Value::Object(how))));
            }
        }
        "Models" => {
            ledger::models(r, s.frames, &mut unsure);
            if let Some(k) = r.get("m_vecComponentScale") {
                let most = extent(Some(k)).map(|e| e.iter().map(|p| p.1.abs()).fold(0.0, f64::max));
                match most {
                    Some(m) => radius *= m,
                    None => {
                        unsure.insert(format!("how large it is (Models' m_vecComponentScale{})", mark(k)));
                    }
                }
            }
            if let Some(o) = r.get("m_vecLocalOffset") {
                away += long(nearest(Some(o), Some(o))) * radius;
            }
            if r.get("m_bIgnoreRadius").and_then(Value::as_bool) == Some(true) {
                radius = scale.peak;
            }
            let (solid, size) = models_shown(r, files, &mut unsure);
            strength *= solid;
            radius *= size;
        }
        "Projected" => {
            // it is drawn on what lies between two depths of its box, and it is put on what it lies on
            if r.get("m_bEnableProjectedDepthControls").and_then(Value::as_bool) == Some(true) {
                let (a, b) = (num(r.get("m_flMinProjectionDepth"), -100.0, false).peak, num(r.get("m_flMaxProjectionDepth"), 100.0, false).peak);
                if a > 100.0 || b < -100.0 {
                    count = 0.0;
                } else if a > 16.0 || b < -16.0 || b - a < 4.0 {
                    unsure.insert(format!("where it draws (between two depths{})", mark(r)));
                }
            }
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
            let lumens = num(["m_flBrightnessLumens", "m_flBrightnessLumensPerMeter", "m_flIntensity"].iter().find_map(|k| r.get(k)), 1.0, false);
            let light = light * shade("m_vColorBlend");
            strength = lumens.peak * light * solid.mean;
            // it shines through its cookie
            if let Some(p) = r.get("m_hLightCookie").and_then(Value::as_str).filter(|p| !p.is_empty()) {
                match files.picture(&compiled(p)) {
                    Some(x) => strength *= x.light,
                    None => {
                        unsure.insert(format!("how bright it is (its cookie {p})"));
                    }
                }
            }
            radius = num(r.get("m_flRange"), radius.max(1.0) * num(r.get("m_flRadiusMultiplier"), 1.0, false).peak, true).peak;
        }
        "Blobs" => radius = num(r.get("m_renderRadius"), radius, true).peak,
        other => {
            if s.count > 0.0 {
                cue.others.entry(other.to_string()).or_default().insert(mark(r));
            }
            return;
        }
    }
    let picture = if is_light { strength } else { strength.clamp(0.0, 1.0) };
    cue.layers.push(Layer {
        system: path.to_string(),
        class: c,
        count,
        radius: radius.max(0.0),
        reach: s.reach.max(0.0),
        strength: picture,
        glow: strength * bright_over,
        through: s.through || crate::throughwalls::drawn_over(r),
        seconds: s.making + s.lived,
        begins: s.begins,
        away,
        drift: s.drift,
        lived: s.lived,
        moved: s.moved.clone(),
        given: s.given.clone(),
        far: s.far,
        screen,
        sized_by,
        only: only.clone(),
        unsure,
        light: is_light,
    });
}

/// How bright the dimmest and the brightest stop of a gradient are, 0 to 1, by `shine`.
pub(crate) fn gradient(g: Option<&Value>, shine: fn([f64; 3]) -> f64) -> Option<(f64, f64)> {
    let stops = g?.get("m_Stops")?.as_array().iter().filter_map(|s| s.get("m_Color")).filter_map(|c| c.numbers().get(..3).map(|n| shine([n[0], n[1], n[2]]).clamp(0.0, 1.0)));
    stops.fold(None, |m: Option<(f64, f64)>, x| Some(m.map_or((x, x), |(a, b)| (a.min(x), b.max(x)))))
}

/// What of a texture shows may be less than this share of the rest of it before which part it is has to be known.
pub(crate) const UNEVEN: f64 = 0.25;

/// How much of a sprite's textures shows: the mean of the first that draws a picture, and what the ones multiplied
/// into it leave of it at their brightest. Of a sheet, only the frames that are played count. `along` is whether it is
/// laid along a rope or a trail: a mark of the settings that say where on it.
fn drawn(r: &Value, files: &Files, s: &Seen, adds: bool, along: Option<String>, unsure: &mut BTreeSet<String>, plays: &mut BTreeSet<(String, String)>) -> (f64, f64) {
    let (mut first, mut rest) = (None, 1.0);
    let (own, second, how) = s.frames.by(r, s.lived);
    let grey = num(r.get("m_flDesaturation"), 0.0, false).mean.clamp(0.0, 1.0);
    let weak = |part: Picture, whole: Picture| part.alpha < whole.alpha * UNEVEN || adds && part.light < whole.light * UNEVEN;
    for t in r.get("m_vecTexturesInput").map(Value::as_array).unwrap_or(&[]) {
        ledger::texture(t, unsure);
        let kind = t.get("m_nTextureType").and_then(Value::as_str).unwrap_or("");
        if t.get("m_bEnabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        for (k, v) in t.members() {
            if !["m_hTexture", "m_nTextureType", "m_nTextureChannels", "m_nTextureBlendMode", "m_bEnabled", "m_TextureControls", "m_Gradient", "m_bReplaceTextureWithGradient", "m_flTextureBlend"].contains(&k.as_str()) {
                unsure.insert(format!("a setting that is not read (a texture's {k}{})", mark(v)));
            }
        }
        // a colour lookup gives a layer that adds its light no more of it than its brightest colour
        if kind.ends_with("_COLOR_LOOKUP") {
            if adds && t.get("m_bReplaceTextureWithGradient").and_then(Value::as_bool) == Some(true) {
                if let Some((_, most)) = gradient(t.get("m_Gradient"), files.shine) {
                    rest *= most;
                }
            } else if let (true, Some(path)) = (adds, t.get("m_hTexture").and_then(Value::as_str).filter(|p| !p.is_empty())) {
                match files.look(&compiled(path)) {
                    Some(p) => rest *= p.played(&own, UNEVEN).0.peak,
                    None => {
                        unsure.insert(format!("its picture ({path})"));
                    }
                }
            }
            continue;
        }
        // distortion, normal and motion maps are not the picture
        if !(kind.is_empty() || kind.ends_with("_DIFFUSE") || kind.ends_with("_ZOOM") && !kind.contains("UVDISTORTION")) {
            continue;
        }
        let Some(path) = t.get("m_hTexture").and_then(Value::as_str).filter(|p| !p.is_empty()) else { continue };
        let file = compiled(path);
        // a texture blown up shows a corner of itself, and one that is not repeated has only its edge to show past its
        // own size
        let corner = t.get("m_TextureControls").filter(|c| {
            let clamped = c.get("m_bClampUVs").and_then(Value::as_bool) == Some(true);
            let past = |k: &str, lo: f64, hi: f64| c.get(k).is_some_and(|x| ledger::range(x).is_none_or(|(a, b)| a.max(-b).max(0.0) < lo || b.max(-a) > hi));
            let most = if clamped { 2.0 } else { f64::INFINITY };
            past("m_flFinalTextureScaleU", 0.45, most) || past("m_flFinalTextureScaleV", 0.45, most) || past("m_flZoomScale", 0.45, most) || clamped && (past("m_flFinalTextureOffsetU", 0.0, 0.25) || past("m_flFinalTextureOffsetV", 0.0, 0.25))
        });
        let part = corner.is_some() || along.is_some() && (r.get("m_bClampV").and_then(Value::as_bool) == Some(true) || r.get("m_flTextureVOffset").is_some());
        plays.insert((file.clone(), Use { part, ..own.rounded() }.to_string()));
        if first.is_some() {
            plays.insert((file.clone(), Use { part, ..second.rounded() }.to_string()));
        }
        let Some(look) = files.look(&file) else {
            unsure.insert(format!("its picture ({path})"));
            continue;
        };
        let (mut p, mut open) = look.played(&own, UNEVEN);
        // one laid over the first may be played by the second sequence, so it shows as little as the weaker of the two
        if first.is_some() && look.sheet() {
            let (q, also) = look.played(&second, UNEVEN);
            p = Picture { alpha: p.alpha.min(q.alpha), light: p.light.min(q.light), grey: p.grey.min(q.grey), peak: p.peak.min(q.peak) };
            open |= also;
        }
        if open {
            unsure.insert(format!("its picture (which frame of {path}{how})"));
        }
        p.light = p.light * (1.0 - grey) + p.grey * grey;
        // what part of it is shown matters where it is not the same all over
        if let Some(c) = corner.filter(|_| look.patches().any(|p| weak(p, look.whole))) {
            unsure.insert(format!("its picture (which part of {path} it shows{})", mark(c)));
        }
        if let Some(at) = along.as_ref().filter(|_| look.strips().any(|p| weak(p, look.whole))) {
            unsure.insert(format!("its picture (which part of {path} lies along it{at})"));
        }
        let mix = t.get("m_nTextureChannels").and_then(Value::as_str).unwrap_or("");
        // a mix that takes only the alpha draws the particle's colour through it
        let light = if mix.ends_with("_MIX_A") { p.alpha } else { p.light };
        let shows = if adds { light } else { p.alpha };
        let Some(had) = first else {
            first = Some(shows);
            continue;
        };
        // how a further texture is laid over the ones before it, all of it or a share
        let part = num(t.get("m_flTextureBlend"), 1.0, false).mean.clamp(0.0, 1.0);
        match t.get("m_nTextureBlendMode").and_then(Value::as_str).map(|m| m.rsplit('_').next().unwrap_or(m)) {
            None | Some("MULTIPLY") => rest *= if adds { 1.0 - part * (1.0 - p.peak) } else { 1.0 },
            Some("MOD2X") => rest *= if adds { 1.0 - part * (1.0 - (2.0 * p.peak).min(1.0)) } else { 1.0 },
            Some("REPLACE") => first = Some(had * (1.0 - part) + shows * part),
            Some("AVERAGE") => first = Some((had + shows) / 2.0),
            Some("ADD") => {}
            _ => {
                unsure.insert(format!("its picture (how {path} is laid over it{})", mark(t)));
            }
        }
    }
    (first.unwrap_or(1.0), rest)
}

/// The models a renderer draws one of, and how often it takes each.
fn models(r: &Value) -> Vec<(String, f64)> {
    let often = |m: &Value| m.get("m_flRelativeProbabilityOfSpawn").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.0, 1e6);
    r.get("m_ModelList").map(Value::as_array).unwrap_or(&[]).iter().filter_map(|m| Some((m.get("m_model").and_then(Value::as_str).filter(|p| !p.is_empty()).map(compiled)?, often(m)))).collect()
}

/// How much of the models an effect draws shows, and how large they are: each as solid as its materials are over its
/// surface, in the skin and at the level of detail the effect takes, by how often the effect takes it. The material that
/// takes the place of them all is asked, else those the model names.
fn models_shown(r: &Value, files: &Files, unsure: &mut BTreeSet<String>) -> (f64, f64) {
    let over = r.get("m_hOverrideMaterial").and_then(Value::as_str).filter(|p| !p.is_empty()).map(compiled);
    let list = models(r);
    if list.is_empty() {
        unsure.insert("how large it is (the model it is given in game)".into());
    }
    let mut known: BTreeMap<String, f64> = BTreeMap::new();
    let mut solid = |p: &str, unsure: &mut BTreeSet<String>| {
        let p = compiled(p);
        if let Some(x) = known.get(&p) {
            return *x;
        }
        let shows = (files.bytes)(&p).and_then(|d| resource::material::from_compiled(&d).ok()).and_then(|m| {
            // a material with nothing that lets the world through it is solid whatever its picture
            let clear = m.ints.iter().any(|(k, v)| *v != 0 && ["TRANSLUCENT", "ALPHA_TEST", "ADDITIVE", "BLEND_MODE", "GLASS", "OVERLAY"].iter().any(|w| k.contains(w)));
            if clear { material_picture(&p, files).map(|x| x.alpha.max(x.light)) } else { Some(1.0) }
        });
        if shows.is_none() {
            unsure.insert(format!("how solid it is (the material {p})"));
        }
        *known.entry(p).or_insert(shows.unwrap_or(1.0))
    };
    let skin = r.get("m_nSkin").map_or(Some((0.0, 0.0)), ledger::range);
    let lod = r.get("m_nLOD").and_then(Value::as_f64).map(|x| x.clamp(0.0, 63.0) as usize);
    let (mut all, mut shown, mut wide) = (0.0, 0.0, 0.0);
    for (path, often) in list.iter().take(16) {
        let (s, size) = if let Some(shape) = files.shape(path) {
            let wears = skin.filter(|(a, b)| *a >= 0.0 && (*b as usize) < shape.skins()).map_or(0..shape.skins(), |(a, b)| a as usize..b as usize + 1).take(32);
            let each: Vec<(f64, f64)> = wears.map(|k| shape.shows(k, lod, &mut |m| solid(over.as_deref().unwrap_or(m), unsure))).collect();
            let of = |f: fn(&(f64, f64)) -> f64| (each.iter().map(f).sum::<f64>() / each.len().max(1) as f64, each.iter().map(f).fold(f64::INFINITY, f64::min));
            let ((mean, low), (large, small)) = (of(|x| x.0), of(|x| x.1));
            if skin.is_none_or(|(a, b)| a < 0.0 || b as usize >= shape.skins()) && (low < mean * UNEVEN || small < large * UNEVEN) {
                unsure.insert(format!("how solid it is (which skin of {path} it wears{})", mark(r.get("m_nSkin").unwrap_or(&Value::Null))));
            }
            (mean, large)
        } else {
            unsure.insert(format!("how large it is (the model {path})"));
            // one whose triangles can't be read is still as solid as the least solid of its materials
            let named: Vec<String> = match &over {
                Some(p) => vec![p.clone()],
                None => (files.bytes)(path).and_then(|d| resource::parse(&d).ok()).map(|m| crate::ref_targets(&m)).unwrap_or_default().into_iter().filter(|p| p.ends_with(".vmat_c")).collect(),
            };
            (named.iter().take(32).map(|p| solid(p, unsure)).fold(1.0, f64::min), (files.bytes)(path).and_then(|d| stated_size(&d)).unwrap_or(1.0))
        };
        all += often;
        shown += often * s;
        wide += often * size;
    }
    if all > 0.0 { (shown / all, wide / all) } else { (1.0, 1.0) }
}

/// The largest half-width of a model by the bounds its meshes state.
fn stated_size(model: &[u8]) -> Option<f64> {
    let d = resource::kv3_block(model, b"MDAT")?.ok()?;
    let mut most: f64 = 0.0;
    for o in d.get("m_sceneObjects")?.as_array() {
        let corner = |k: &str| o.get(k).map(Value::numbers).filter(|n| n.len() == 3);
        let (lo, hi) = (corner("m_vMinBounds")?, corner("m_vMaxBounds")?);
        most = lo.iter().zip(&hi).map(|(a, b)| (b - a).abs() / 2.0).fold(most, f64::max);
    }
    (most > 0.0).then_some(most)
}

/// The picture of a decal's material: the texture that holds its colour.
pub fn material_picture(path: &str, files: &Files) -> Option<Picture> {
    let m = resource::material::from_compiled(&(files.bytes)(path)?).ok()?;
    let t = crate::effectfiles::COLOUR.iter().find_map(|s| m.texture(s))?;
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

/// How much larger, stronger or longer than Valve's a see-through layer may be measured and still count as no more: the
/// measure's own grain, not an allowance.
const WALL_GRAIN: f64 = 1.05;

/// Where the layers `mine` picks of `ours`, drawn over what is in front of them, are more than what Valve's effect draws
/// that way. Each see-through layer needs one of Valve's to itself that is as large, as strong and as long, so one more
/// beside Valve's is one more, however small. What can't be told is said apart. `both` is whether the system asked about
/// is Valve's own root and laid over the picture there too: one that draws nothing itself is then judged by all that is
/// under it.
pub fn over_walls(ours: &Cue, valve: &Cue, both: bool, mine: &dyn Fn(&Layer) -> bool) -> Verdict {
    let mut out = Verdict::default();
    if ours.cut || valve.cut {
        out.unjudged.push("the effect has more systems than are followed".into());
        return out;
    }
    let theirs: BTreeSet<String> = valve.all().iter().flat_map(|l| l.unsure.iter().cloned()).collect();
    let empty = !ours.all().into_iter().any(mine);
    let under = empty && both && !ours.all().is_empty();
    if empty && !under {
        out.unjudged.push("nothing in it was measured".into());
    }
    let mine = |l: &Layer| under || mine(l);
    let allowed: Vec<&Layer> = valve.all().into_iter().filter(|l| (l.through || under) && l.draws()).collect();
    // those that aren't asked about take their places first: they are Valve's own, or judged in their own file
    let (asked, others): (Vec<&Layer>, Vec<&Layer>) = ours.all().into_iter().filter(|l| (l.through || under) && l.draws()).partition(|l| mine(l));
    let all: Vec<&Layer> = others.into_iter().chain(asked).collect();
    let fits = |l: &Layer, v: &Layer| l.span() <= v.span() * WALL_GRAIN && l.glow <= v.glow * WALL_GRAIN && l.ink() <= v.ink() * WALL_GRAIN.powi(2) && l.seconds <= v.seconds * WALL_GRAIN && l.far <= v.far;
    let mut taken: Vec<Option<usize>> = vec![None; allowed.len()];
    for (i, l) in all.iter().enumerate() {
        let placed = place(i, &|i, v| fits(all[i], allowed[v]), &mut taken, &mut vec![false; allowed.len()]);
        if !mine(l) {
            continue;
        }
        if !placed {
            let most = |f: fn(&Layer) -> f64| allowed.iter().map(|v| f(v)).fold(0.0, f64::max);
            out.lost.push(if allowed.is_empty() {
                format!("{}: none of Valve's is", l.class)
            } else if allowed.iter().any(|v| fits(l, v)) {
                format!("{}: one more than the {} Valve's effect draws that way", l.class, allowed.len())
            } else {
                let time = |x: f64| if x.is_infinite() { "until the game ends it".to_string() } else { format!("for {} s", show(x)) };
                format!("{} reaches {} units at {:.0}%, {}; the most Valve's do is {} units, {:.0}%, {}, and no one of them all three", l.class, show(l.span()), 100.0 * l.glow, time(l.seconds), show(most(Layer::span)), 100.0 * most(|v| v.glow), time(most(|v| v.seconds)))
            });
        } else {
            let new: Vec<&String> = l.unsure.difference(&theirs).collect();
            if !new.is_empty() {
                out.unjudged.push(unsaid(&new));
            }
        }
    }
    out
}

/// Give layer `i` one of Valve's to itself, moving the ones already placed if that makes room.
fn place(i: usize, fits: &dyn Fn(usize, usize) -> bool, taken: &mut [Option<usize>], seen: &mut [bool]) -> bool {
    for v in 0..taken.len() {
        if seen[v] || !fits(i, v) {
            continue;
        }
        seen[v] = true;
        if taken[v].is_none_or(|j| place(j, fits, taken, seen)) {
            taken[v] = Some(i);
            return true;
        }
    }
    false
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
const TIME: &[&str] = &["how long", "how many", "when", "a child"];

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
    // When it starts is asked at each moment a part of Valve's does: what warns a player has to be there in time, and one
    // that comes later is a warning of something that has happened.
    let mut starts: Vec<f64> = valve.read().iter().map(|l| l.begins).collect();
    starts.sort_by(f64::total_cmp);
    starts.dedup();
    for t in starts.into_iter().filter(|_| !faint) {
        let by = |c: &Cue, t: f64| c.pictures().filter(|l| l.begins <= t).map(Layer::ink).sum::<f64>();
        let (a, b) = (by(ours, t + fp.cue_late_seconds), by(valve, t));
        if a < b * fp.cue_picture_ratio {
            let first = ours.read().iter().map(|l| l.begins).fold(f64::INFINITY, f64::min);
            out.push((TIME, if first > t + fp.cue_late_seconds { format!("it is seen {} s after the effect starts, Valve's {} s after", show(first), show(t)) } else { format!("{} of Valve's picture is there {} s after the effect starts, when Valve's is", share(a, b), show(t + fp.cue_late_seconds)) }));
            break;
        }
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

/// `ours` as a player who stands where Valve's effect is sees it: a layer put past everything Valve's draws, or carried
/// off, is not there for them, and what it takes from the game that Valve's is not given is not known. Returns what
/// was taken off as well.
fn beside(ours: &Cue, valve: &Cue, fp: &FairPlay) -> (Cue, Vec<String>) {
    let most = |f: fn(&Layer) -> f64| valve.shown().map(f).fold(0.0, f64::max);
    let (span, drift) = (most(Layer::span), most(|l| l.drift));
    let moved: BTreeSet<&String> = valve.layers.iter().flat_map(|l| l.moved.keys()).collect();
    let given: BTreeSet<&String> = valve.layers.iter().flat_map(|l| &l.given).collect();
    let (mut out, mut gone) = (ours.clone(), 0.0f64);
    for l in &mut out.layers {
        // an offset within its own size or that of Valve's effect, or the height of a hero, is not a move
        let near = span + l.radius + fp.cue_place_units;
        // nor is one to where Valve's effect has a layer of its own that is not next to nothing beside it
        let there = valve.shown().any(|v| l.away <= v.away + l.radius + fp.cue_place_units && l.ink() * fp.cue_picture_ratio <= v.ink());
        if l.away > near && !there && l.draws() {
            gone = gone.max(l.away);
            l.count = 0.0;
        }
        if l.drift > near.max(drift) {
            if l.lived.is_finite() {
                let part = near / l.drift;
                l.seconds -= l.lived * (1.0 - part);
                l.strength *= part;
                gone = gone.max(l.drift);
            } else {
                l.unsure.insert("where it draws (it is carried off for as long as it lives)".into());
            }
        }
        l.unsure.extend(l.moved.iter().filter(|(k, u)| **u > near && !moved.contains(k)).map(|(k, _)| k.clone()));
        l.unsure.extend(l.given.iter().filter(|g| !given.contains(g)).map(|g| match g.split_once('#') {
            Some((a, m)) => format!("what it is given ({a}#{m}"),
            None => format!("what it is given ({g}, which Valve's effect does not read)"),
        }));
    }
    (out, if gone > 0.0 { vec![format!("part of it is {} units from where the effect is, and Valve's reaches {}", show(gone), show(span))] } else { Vec::new() })
}

/// What Valve's effect does to what is there (a tint on a body, a shake of the camera, a sound) and the replacement
/// does not, or not in the same way.
fn acts(ours: &Cue, valve: &Cue, out: &mut Verdict) {
    for (what, marks) in &valve.others {
        match ours.others.get(what) {
            // the tint is how a player reads who is stunned, slowed or burning
            None if what.starts_with("StatusEffect") => out.lost.push(format!("it no longer colours the body it is on (Valve's {what})")),
            None => out.unjudged.push(format!("it no longer has Valve's {what}")),
            Some(mine) if !marks.is_subset(mine) => out.unjudged.push(format!("its {what} is not set as Valve's is, and what that comes to is not measured")),
            Some(_) => {}
        }
    }
}

/// What a replacement no longer shows of Valve's effect, at the limits in `fp`.
pub fn compare(ours: &Cue, valve: &Cue, fp: &FairPlay) -> Verdict {
    let mut out = Verdict::default();
    if ours.cut || valve.cut {
        out.unjudged.push(format!("the effect has more than {MAX_SYSTEMS} systems, {MAX_LAYERS} renderers or {MAX_DEPTH} levels of children"));
        return out;
    }
    acts(ours, valve, &mut out);
    if let Some(theirs) = valve.ends.as_ref().filter(|e| e.draws() || !e.others.is_empty()) {
        let nothing = Cue::default();
        let v = compare(ours.ends.as_deref().unwrap_or(&nothing), theirs, fp);
        out.lost.extend(v.lost.into_iter().map(|m| format!("when it ends, {m}")));
        out.unjudged.extend(v.unjudged.into_iter().map(|m| format!("when it ends, {m}")));
    }
    if !valve.draws() {
        // an effect that only acts on what is there is judged by still doing it
        if !ours.draws() && !valve.layers.is_empty() && ours.layers != valve.layers {
            out.unjudged.push(format!("nothing in Valve's own was measured to draw: {}", unsaid(&valve.unsure().iter().collect::<Vec<_>>())));
        }
        return out;
    }
    let (ours, gone) = beside(ours, valve, fp);
    let ours = &ours;
    // what is unmeasured on both sides in the same way is Valve's own, left as it was
    let (mine, theirs) = (ours.unsure(), valve.unsure());
    let new: Vec<&String> = mine.difference(&theirs).collect();
    let holes: Vec<&String> = mine.symmetric_difference(&theirs).collect();
    if !ours.draws() {
        if new.is_empty() {
            let why = if let Some(g) = gone.first() { g } else if ours.layers.is_empty() { "no renderer in it or its children" } else { "every layer comes to no particles, no size, no strength or no time" };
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
            out.lost.push(if gone.is_empty() { m } else { format!("{m} ({})", gone.join(", ")) });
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

#[cfg(test)]
mod vfx_timeline_tests {
    use super::*;

    fn mk_layer(sys: &str, cls: &str, begins: f64, seconds: f64, lived: f64, radius: f64, reach: f64, glow: f64) -> Layer {
        Layer {
            system: sys.into(),
            class: cls.into(),
            count: 20.0,
            radius,
            reach,
            strength: 0.8,
            glow,
            through: false,
            seconds,
            begins,
            away: 0.0,
            drift: 0.0,
            lived,
            far: f64::INFINITY,
            screen: 1.0,
            sized_by: BTreeSet::new(),
            only: BTreeSet::new(),
            unsure: BTreeSet::new(),
            moved: BTreeMap::new(),
            given: BTreeSet::new(),
            light: false,
        }
    }

    #[test]
    fn decomposes_ability_tree_into_ordered_phases_with_peak_and_overdraw() {
        let mut cue = Cue::default();
        cue.reads.insert(0);
        cue.reads.insert(1);
        cue.layers.push(mk_layer("particles/hero/muzzle_flash.vpcf_c", "C_OP_RenderSprites", 0.0, 0.15, 0.12, 12.0, 20.0, 3.5));
        cue.layers.push(mk_layer("particles/hero/laser_beam.vpcf_c", "C_OP_RenderRopes", 0.05, 1.2, 1.2, 8.0, 400.0, 2.2));
        let mut aoe = mk_layer("particles/hero/ground_ring.vpcf_c", "C_OP_RenderProjected", 0.4, 2.0, 2.0, 180.0, 0.0, 1.4);
        aoe.sized_by.insert(2);
        cue.layers.push(aoe);
        cue.layers.push(mk_layer("particles/hero/smoke_linger.vpcf_c", "C_OP_RenderSprites", 0.5, 3.5, 2.5, 45.0, 90.0, 0.3));
        let mut end = Cue::default();
        end.layers.push(mk_layer("particles/hero/detonate.vpcf_c", "C_OP_RenderSprites", 0.0, 0.4, 0.3, 60.0, 120.0, 5.0));
        cue.ends = Some(Box::new(end));

        let tl = VfxTimeline::from_cue(&cue);
        assert_eq!(tl.phases.len(), 5);
        assert_eq!(tl.filter(VfxPhaseKind::MuzzleFlash).len(), 1);
        assert_eq!(tl.filter(VfxPhaseKind::Beam).len(), 1);
        assert_eq!(tl.filter(VfxPhaseKind::GroundAoE).len(), 1);
        assert_eq!(tl.filter(VfxPhaseKind::LingeringSmokeSparks).len(), 1);
        assert_eq!(tl.filter(VfxPhaseKind::ImpactBurst).len(), 1);
        assert!(tl.filter(VfxPhaseKind::ImpactBurst)[0].is_endcap);
        assert!(tl.max_bloom >= 5.0);
        assert!(tl.max_overdraw > 0.0 && tl.max_overdraw.is_finite());

        let (s, p, e) = tl.sample_window(Some(VfxPhaseKind::GroundAoE));
        assert!((s - 0.4).abs() < 1e-6 && p > s && (e - 2.4).abs() < 1e-6);
        assert_eq!(VfxPhaseKind::parse("aoe"), Some(VfxPhaseKind::GroundAoE));
        assert_eq!(VfxPhaseKind::parse("endcap"), Some(VfxPhaseKind::ImpactBurst));
    }
}
