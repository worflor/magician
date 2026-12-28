//! Source 2 material expressions (`"DynamicParams"` in a .vmat): parse them and *prove* things about
//! them before they ship.
//!
//! The language, as Valve's own hero materials use it:
//! `v0 = .1;\nv4 = $ent_gametime-$UltCastStart;\nreturn lerp(0,4.2,clamp(v4/v0,0,1));`
//! - statements: `name = expr;` and a final `return expr;`, or an expression alone
//! - numbers (`.5`, `6.2832`; the compiler takes no `1e-3`), inputs (`$AmmoPercent`, `$luminance.x`), locals
//! - `+ - * / %`, unary `-` and `!`, comparisons, `&& ||`, `? :`, swizzles (`.x`, `.xy`), `exists($input)`
//! - one `? :` in another only in brackets; `true`, `0x10`, `1.0f`; `//` and `/* */` comments
//! - the 58 functions of `resource::expression::FUNCTIONS`
//!
//! A name nothing gives is no error to the compiler: it becomes an input of the game's, which nothing sets
//! (`Note::Unassigned`). A function it doesn't know, or one with the wrong number of arguments, it refuses.
//!
//! Expressions are pure functions evaluated every frame: no memory. "State" is derived from inputs
//! (time since a cast, ammo fraction). That is what makes them reliable, and what makes them provable:
//! every value is computed as an **interval** over all possible inputs, so a build can show that a
//! glow never exceeds a ceiling, nothing divides by zero, and the cost stays small.
//!
//! An interval holds every value its expression can take; a value that may not be a number widens it to everything.
//! An infinite end says there is no limit that way, not that infinity is reached (`time()` is `[0, +inf]`), so
//! `frac(time())` is `[0, 1]` and `0*time()` is 0; an interval that is infinity alone, `[+inf, +inf]`, is a value that
//! overflowed. Where
//! the engine's behaviour is not documented (which bound wins when `clamp`'s bounds cross, what a remap or a
//! smoothstep of no width gives) the interval holds either answer, and a width of nothing is noted as a divide by
//! zero. Arithmetic is done in `f64`, not rounded outward.

#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};
use std::fmt;

// ------------------------------------------------------------------ intervals

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iv {
    pub lo: f64,
    pub hi: f64,
}

impl Iv {
    pub const ALL: Iv = Iv { lo: f64::NEG_INFINITY, hi: f64::INFINITY };
    pub fn pt(x: f64) -> Iv {
        Iv { lo: x, hi: x }
    }
    /// The interval between two values, either way round. Everything when one of them is not a number: `min` and
    /// `max` would drop it and keep the other.
    pub fn new(a: f64, b: f64) -> Iv {
        if a.is_nan() || b.is_nan() { Iv::ALL } else { Iv { lo: a.min(b), hi: a.max(b) } }
    }
    /// The interval from `lo` up to `hi` as computed, or everything when an end is not a number (`inf - inf`).
    fn ends(lo: f64, hi: f64) -> Iv {
        if lo.is_nan() || hi.is_nan() { Iv::ALL } else { Iv { lo, hi } }
    }
    fn hull(a: Iv, b: Iv) -> Iv {
        Iv { lo: a.lo.min(b.lo), hi: a.hi.max(b.hi) }
    }
    fn of(vals: &[f64]) -> Iv {
        if vals.iter().any(|v| v.is_nan()) {
            return Iv::ALL;
        }
        Iv {
            lo: vals.iter().copied().fold(f64::INFINITY, f64::min),
            hi: vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        }
    }
    pub fn bounded(&self) -> bool {
        self.lo.is_finite() && self.hi.is_finite()
    }
    fn contains0(&self) -> bool {
        self.lo <= 0.0 && self.hi >= 0.0
    }
    fn width(&self) -> f64 {
        self.hi - self.lo
    }
    /// Infinity itself, and not a value without a limit.
    fn overflowed(&self) -> bool {
        self.lo == self.hi && self.lo.is_infinite()
    }
}

impl fmt::Display for Iv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = |x: f64| {
            if x == f64::INFINITY { "+inf".to_string() } else if x == f64::NEG_INFINITY { "-inf".to_string() } else { format!("{}", (x * 1e4).round() / 1e4) }
        };
        if self.lo == self.hi { write!(f, "{}", n(self.lo)) } else { write!(f, "[{}, {}]", n(self.lo), n(self.hi)) }
    }
}

/// `x * y` where `0 * inf` is 0: an infinite end stands for values without limit, and a zero factor annihilates every
/// one of them (`0*time()`).
fn times(x: f64, y: f64) -> f64 {
    if x == 0.0 || y == 0.0 { 0.0 } else { x * y }
}

fn mul(a: Iv, b: Iv) -> Iv {
    if (a.overflowed() && b.contains0()) || (b.overflowed() && a.contains0()) {
        return Iv::ALL;
    }
    Iv::of(&[times(a.lo, b.lo), times(a.lo, b.hi), times(a.hi, b.lo), times(a.hi, b.hi)])
}

/// `x + (y - x) * s`, keeping a weight of nothing from turning an unbounded end into "not a number". A whole weight
/// gives `y` itself: rounding `x + (y - x)` can miss it by the last place, and with it a denominator of zero.
fn mix(x: f64, y: f64, s: f64) -> f64 {
    if s == 1.0 {
        y
    } else if (y - x).is_finite() { x + times(y - x, s) } else { times(x, 1.0 - s) + times(y, s) }
}

fn monotone(a: Iv, f: impl Fn(f64) -> f64) -> Iv {
    Iv::new(f(a.lo), f(a.hi))
}

/// Past this an angle says nothing: its rounding in a shader is wider than the wave.
const FAR: f64 = 1e9;

/// The range of `f` (sine or cosine) over `a`, where `peak` is the first angle at which `f` is 1. Its extrema are at
/// `peak + k*pi`, 1 for even `k` and -1 for odd.
fn wave(a: Iv, f: fn(f64) -> f64, peak: f64) -> Iv {
    if a.width() >= std::f64::consts::TAU || a.lo.abs().max(a.hi.abs()) > FAR {
        return Iv::new(-1.0, 1.0);
    }
    let (mut lo, mut hi) = (f(a.lo).min(f(a.hi)), f(a.lo).max(f(a.hi)));
    let k0 = ((a.lo - peak) / std::f64::consts::PI).ceil() as i64;
    let k1 = ((a.hi - peak) / std::f64::consts::PI).floor() as i64;
    for k in k0..=k1 {
        if k % 2 == 0 { hi = 1.0 } else { lo = -1.0 }
    }
    Iv { lo, hi }
}

// ------------------------------------------------------------------ values (1..4 components)

#[derive(Clone, Debug, PartialEq)]
pub struct Val(pub Vec<Iv>);

impl Val {
    fn s(i: Iv) -> Val {
        Val(vec![i])
    }
    fn comps(&self) -> usize {
        self.0.len()
    }
    fn comp(&self, i: usize) -> Iv {
        match self.0.len() {
            0 => Iv::new(f64::NEG_INFINITY, f64::INFINITY),
            1 => self.0[0],
            n => self.0[i.min(n - 1)],
        }
    }
    /// Component `i` as a swizzle reads it. A scalar stands for every component. What a vector gives past its width
    /// (`float2(1, 2).z`) is not documented and the compiler takes it, so either of nothing and the last one.
    fn picked(&self, i: usize) -> Iv {
        let width = self.comps();
        if width > 1 && i >= width { Iv::hull(self.comp(i), Iv::pt(0.0)) } else { self.comp(i) }
    }
    fn zip(a: &Val, b: &Val, mut f: impl FnMut(Iv, Iv) -> Iv) -> Val {
        let n = a.comps().max(b.comps());
        Val((0..n).map(|i| f(a.comp(i), b.comp(i))).collect())
    }
    /// `f` over one component of each argument at a time, a scalar standing for every component.
    fn each<const N: usize>(args: [&Val; N], mut f: impl FnMut([Iv; N]) -> Iv) -> Val {
        let n = args.iter().map(|a| a.comps()).max().unwrap_or(0);
        Val((0..n).map(|k| f(args.map(|a| a.comp(k)))).collect())
    }
    fn map(&self, mut f: impl FnMut(Iv) -> Iv) -> Val {
        Val(self.0.iter().map(|&x| f(x)).collect())
    }
    pub fn range(&self) -> Iv {
        self.0.iter().copied().reduce(Iv::hull).unwrap_or(Iv::pt(0.0))
    }
}

impl fmt::Display for Val {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.len() == 1 {
            write!(f, "{}", self.0[0])
        } else {
            write!(f, "float{}(", self.0.len())?;
            for (i, v) in self.0.iter().enumerate() {
                if i > 0 { write!(f, ", ")? }
                write!(f, "{v}")?;
            }
            write!(f, ")")
        }
    }
}

// ------------------------------------------------------------------ parsing

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Attr(String),
    Op(&'static str),
    Dot(String),
}

/// The number starting at `st` and where it ends, as the game's compiler reads one: digits with or without a point,
/// `0x` and hex digits, and an `f` after one with a point.
fn number(s: &[char], st: usize) -> Result<(f64, usize), String> {
    let run = |mut i: usize, is: fn(&char) -> bool| {
        while s.get(i).is_some_and(is) {
            i += 1;
        }
        i
    };
    let text = |a: usize, b: usize| s[a..b].iter().collect::<String>();
    if s[st] == '0' && s.get(st + 1) == Some(&'x') {
        let i = run(st + 2, char::is_ascii_hexdigit);
        let n = u32::from_str_radix(&text(st + 2, i), 16).map_err(|_| format!("bad number '{}'", text(st, i)))?;
        return Ok((f64::from(n), i));
    }
    let mut i = run(st, char::is_ascii_digit);
    if s[st] == '0' && i > st + 1 {
        return Err(format!("the game's compiler reads no number that starts with a nought it doesn't need ('{}')", text(st, i)));
    }
    let point = s.get(i) == Some(&'.');
    if point {
        i = run(i + 1, char::is_ascii_digit);
    }
    let t = text(st, i);
    let n: f64 = t.parse().map_err(|_| format!("bad number '{t}'"))?;
    if !n.is_finite() {
        return Err(format!("number too large '{t}'"));
    }
    match s.get(i) {
        Some('e' | 'E') => Err("a number with an exponent: the game's compiler takes none, so write it out (.001)".into()),
        Some('f') if point => Ok((n, i + 1)),
        Some(c) if c.is_ascii_alphabetic() || *c == '_' => Err(format!("'{t}{c}': a number runs into a letter")),
        _ => Ok((n, i)),
    }
}

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let s: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < s.len() {
        let c = s[i];
        if c.is_whitespace() || c == '\\' && s.get(i + 1) == Some(&'n') {
            i += if c == '\\' { 2 } else { 1 };
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && s.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let (n, end) = number(&s, i)?;
            out.push(Tok::Num(n));
            i = end;
            continue;
        }
        if c == '/' && s.get(i + 1) == Some(&'/') {
            // a new line in a .vmat's string is written `\n`
            while i < s.len() && s[i] != '\n' && !(s[i] == '\\' && s.get(i + 1) == Some(&'n')) {
                i += 1;
            }
            continue;
        }
        if c == '/' && s.get(i + 1) == Some(&'*') {
            i = (i + 2..s.len()).find(|&k| s[k] == '*' && s.get(k + 1) == Some(&'/')).ok_or("a comment that doesn't end")? + 2;
            continue;
        }
        if c == '.' {
            let st = i + 1;
            i += 1;
            while i < s.len() && s[i].is_ascii_alphabetic() {
                i += 1;
            }
            if i == st {
                return Err("a '.' with no swizzle after it".into());
            }
            // the engine's vectors hold four; a longer one would also grow without limit as locals are read
            if i - st > 4 {
                return Err("a swizzle names at most four components".into());
            }
            // refused by the game's compiler too
            if let Some(c) = s[st..i].iter().find(|c| !"xyzwrgba".contains(**c)) {
                return Err(format!("'{c}' in a swizzle: only xyzw or rgba are allowed"));
            }
            out.push(Tok::Dot(s[st..i].iter().collect()));
            continue;
        }
        if c == '$' || c.is_ascii_alphabetic() || c == '_' {
            let st = i;
            i += 1;
            while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == '_') {
                i += 1;
            }
            let t: String = s[st..i].iter().collect();
            out.push(if let Some(a) = t.strip_prefix('$') { Tok::Attr(a.to_string()) } else { Tok::Ident(t) });
            continue;
        }
        let two: String = s[i..(i + 2).min(s.len())].iter().collect();
        let op = match two.as_str() {
            "<=" => Some("<="),
            ">=" => Some(">="),
            "==" => Some("=="),
            "!=" => Some("!="),
            "&&" => Some("&&"),
            "||" => Some("||"),
            _ => None,
        };
        if let Some(o) = op {
            out.push(Tok::Op(o));
            i += 2;
            continue;
        }
        let one = match c {
            '+' => "+", '-' => "-", '*' => "*", '/' => "/", '%' => "%", '(' => "(", ')' => ")", ',' => ",", '?' => "?", ':' => ":",
            '<' => "<", '>' => ">", '=' => "=", ';' => ";", '!' => "!",
            _ => return Err(format!("unexpected character '{c}'")),
        };
        out.push(Tok::Op(one));
        i += 1;
    }
    Ok(out)
}

#[derive(Debug, Clone)]
enum Ex {
    Num(f64),
    Attr(String),
    Local(String),
    Neg(Box<Ex>),
    Not(Box<Ex>),
    Bin(&'static str, Box<Ex>, Box<Ex>),
    Tern(Box<Ex>, Box<Ex>, Box<Ex>),
    Call(String, Vec<Ex>),
    Swizzle(Box<Ex>, String),
}

struct P {
    t: Vec<Tok>,
    i: usize,
    /// How deep the parser has recursed, against `MAX_DEPTH`.
    depth: usize,
}

/// The deepest expression read. Real DynamicParams are a handful of levels; a mod's `.vmat` decides what is in it, so
/// a deeper one (thousands of nested brackets, or a chain of thousands of operators) is refused instead of
/// overflowing the stack while it is parsed, analysed or dropped.
const MAX_DEPTH: usize = 100;

/// An expression's depth, never more than `MAX_DEPTH + 1` deep to compute: `P` refuses any node deeper than that.
fn depth(e: &Ex) -> usize {
    1 + match e {
        Ex::Num(_) | Ex::Attr(_) | Ex::Local(_) => 0,
        Ex::Neg(a) | Ex::Not(a) | Ex::Swizzle(a, _) => depth(a),
        Ex::Bin(_, a, b) => depth(a).max(depth(b)),
        Ex::Tern(a, b, c) => depth(a).max(depth(b)).max(depth(c)),
        Ex::Call(_, args) => args.iter().map(depth).max().unwrap_or(0),
    }
}

impl P {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn eat(&mut self, op: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Op(o)) if *o == op) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn want(&mut self, op: &str) -> Result<(), String> {
        if self.eat(op) { Ok(()) } else { Err(format!("expected '{op}' at token {}", self.i)) }
    }
    /// `e`, unless it is deeper than `MAX_DEPTH`.
    fn bounded(&self, e: Ex) -> Result<Ex, String> {
        if depth(&e) > MAX_DEPTH {
            return Err(format!("expression nested deeper than {MAX_DEPTH} levels"));
        }
        Ok(e)
    }
    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(format!("expression nested deeper than {MAX_DEPTH} levels"));
        }
        Ok(())
    }
    fn expr(&mut self) -> Result<Ex, String> {
        self.enter()?;
        let e = self.expr_inner();
        self.depth -= 1;
        e
    }
    fn expr_inner(&mut self) -> Result<Ex, String> {
        let c = self.or()?;
        if self.eat("?") {
            let a = self.or()?;
            let nested = "a `? :` inside another: the game's compiler takes one only in brackets";
            if self.eat("?") {
                return Err(nested.into());
            }
            self.want(":")?;
            let b = self.or()?;
            if self.eat("?") {
                return Err(nested.into());
            }
            return self.bounded(Ex::Tern(Box::new(c), Box::new(a), Box::new(b)));
        }
        Ok(c)
    }
    fn bin_level(&mut self, ops: &[&'static str], next: fn(&mut P) -> Result<Ex, String>) -> Result<Ex, String> {
        let mut l = next(self)?;
        'outer: loop {
            for &o in ops {
                if self.eat(o) {
                    let r = next(self)?;
                    l = self.bounded(Ex::Bin(o, Box::new(l), Box::new(r)))?;
                    continue 'outer;
                }
            }
            return Ok(l);
        }
    }
    fn or(&mut self) -> Result<Ex, String> {
        self.bin_level(&["||"], P::and)
    }
    fn and(&mut self) -> Result<Ex, String> {
        self.bin_level(&["&&"], P::cmp)
    }
    fn cmp(&mut self) -> Result<Ex, String> {
        self.bin_level(&["<=", ">=", "==", "!=", "<", ">"], P::add)
    }
    fn add(&mut self) -> Result<Ex, String> {
        self.bin_level(&["+", "-"], P::mul)
    }
    fn mul(&mut self) -> Result<Ex, String> {
        self.bin_level(&["*", "/", "%"], P::unary)
    }
    fn unary(&mut self) -> Result<Ex, String> {
        self.enter()?;
        let e = self.unary_inner();
        self.depth -= 1;
        e
    }
    fn unary_inner(&mut self) -> Result<Ex, String> {
        if self.eat("-") {
            let a = self.unary()?;
            return self.bounded(Ex::Neg(Box::new(a)));
        }
        if self.eat("!") {
            let a = self.unary()?;
            return self.bounded(Ex::Not(Box::new(a)));
        }
        if self.eat("+") {
            return self.unary();
        }
        self.postfix()
    }
    fn postfix(&mut self) -> Result<Ex, String> {
        let mut e = self.atom()?;
        while let Some(Tok::Dot(sw)) = self.peek().cloned() {
            self.i += 1;
            e = self.bounded(Ex::Swizzle(Box::new(e), sw))?;
        }
        Ok(e)
    }
    fn atom(&mut self) -> Result<Ex, String> {
        match self.peek().cloned() {
            Some(Tok::Num(n)) => {
                self.i += 1;
                Ok(Ex::Num(n))
            }
            Some(Tok::Attr(a)) => {
                self.i += 1;
                Ok(Ex::Attr(a))
            }
            Some(Tok::Ident(id)) => {
                self.i += 1;
                if self.eat("(") {
                    let mut args = Vec::new();
                    if !self.eat(")") {
                        loop {
                            args.push(self.expr()?);
                            if self.eat(")") { break; }
                            self.want(",")?;
                        }
                    }
                    if let Some(n) = arity(&id).filter(|n| *n != args.len()) {
                        let s = if n == 1 { "" } else { "s" };
                        return Err(format!("{id}() expects {n} argument{s}, found {}", args.len()));
                    }
                    if id == "exists" && !matches!(args[..], [Ex::Attr(_) | Ex::Local(_)]) {
                        return Err("exists() takes the name of an input and nothing else".into());
                    }
                    self.bounded(Ex::Call(id, args))
                } else if id == "true" || id == "false" {
                    Ok(Ex::Num(f64::from(u8::from(id == "true"))))
                } else {
                    Ok(Ex::Local(id))
                }
            }
            Some(Tok::Op("(")) => {
                self.i += 1;
                let e = self.expr()?;
                self.want(")")?;
                Ok(e)
            }
            other => Err(format!("unexpected {other:?} at token {}", self.i)),
        }
    }
}

/// How many arguments a function of the language takes. The game's compiler refuses any other number.
fn arity(function: &str) -> Option<usize> {
    if function == "exists" {
        return Some(1);
    }
    resource::expression::FUNCTIONS.iter().find(|(n, _)| *n == function).map(|(_, takes)| *takes)
}

/// A parsed expression program: local assignments then a return.
pub struct Program {
    stmts: Vec<(String, Ex)>,
    ret: Ex,
}

/// The program as the compiler keeps it: no brackets it doesn't need, locals numbered in the order they are first given
/// (`v0`), inputs in lowercase, numbers as the 32-bit ones they become.
impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut given: HashMap<&str, usize> = HashMap::new();
        for (name, e) in &self.stmts {
            // the name is there from the next line on
            let text = shown(e, &given, 0);
            let n = given.len();
            let n = *given.entry(name).or_insert(n);
            writeln!(f, "v{n} = {text};")?;
        }
        write!(f, "return {};", shown(&self.ret, &given, 0))
    }
}

/// An expression as text, in brackets when it holds looser than `by` (0 `?:`, 1 `||`, 2 `&&`, 3 comparisons, 4 sums,
/// 5 products, 6 a sign, 7 whole).
fn shown(e: &Ex, given: &HashMap<&str, usize>, by: u8) -> String {
    let one = |x: &Ex, by: u8| shown(x, given, by);
    let (text, holds) = match e {
        Ex::Num(n) => {
            let s = (*n as f32).to_string();
            (s.strip_prefix("0.").map(|d| format!(".{d}")).unwrap_or(s), 7)
        }
        Ex::Attr(a) => {
            let a = format!("${}", a.to_ascii_lowercase());
            (given.get(a.as_str()).map(|n| format!("v{n}")).unwrap_or(a), 7)
        }
        Ex::Local(l) => (given.get(l.as_str()).map(|n| format!("v{n}")).unwrap_or_else(|| l.to_ascii_lowercase()), 7),
        Ex::Neg(x) => (format!("-{}", one(x, 7)), 6),
        Ex::Not(x) => (format!("!{}", one(x, 7)), 6),
        Ex::Bin(op, a, b) => {
            let holds = match *op { "||" => 1, "&&" => 2, "+" | "-" => 4, "*" | "/" | "%" => 5, _ => 3 };
            (if holds < 4 { format!("{} {op} {}", one(a, holds), one(b, holds + 1)) } else { format!("{}{op}{}", one(a, holds), one(b, holds + 1)) }, holds)
        }
        // the compiler makes the same of `a ? 1 : b` and `a || b`
        Ex::Tern(c, a, b) if matches!(**a, Ex::Num(1.0)) => (format!("{} || {}", one(c, 1), one(b, 2)), 1),
        Ex::Tern(c, a, b) => (format!("{} ? {} : {}", one(c, 1), one(a, 1), one(b, 1)), 0),
        Ex::Swizzle(x, sw) => {
            let mut s: Vec<char> = sw.chars().map(|c| match c { 'r' => 'x', 'g' => 'y', 'b' => 'z', 'a' => 'w', c => c }).collect();
            // it fills four up with the last one named
            while s.len() > 1 && s[s.len() - 1] == s[s.len() - 2] {
                s.pop();
            }
            // `2.x` is no number and no swizzle to the compiler
            let of = if matches!(**x, Ex::Num(_)) { format!("({})", one(x, 0)) } else { one(x, 7) };
            (format!("{of}.{}", s.iter().collect::<String>()), 7)
        }
        Ex::Call(f, args) if f == "exists" => (format!("exists({})", args.iter().map(|a| shown(a, &HashMap::new(), 0)).collect::<Vec<_>>().join(",")), 7),
        Ex::Call(f, args) => (format!("{f}({})", args.iter().map(|a| one(a, 0)).collect::<Vec<_>>().join(",")), 7),
    };
    if holds < by { format!("({text})") } else { text }
}

pub fn parse(src: &str) -> Result<Program, String> {
    let toks = lex(src)?;
    let mut p = P { t: toks, i: 0, depth: 0 };
    let mut stmts = Vec::new();
    loop {
        match p.peek().cloned() {
            Some(Tok::Ident(id)) if id == "return" => {
                p.i += 1;
                let e = p.expr()?;
                p.eat(";");
                if p.peek().is_some() {
                    return Err("tokens after return".into());
                }
                return Ok(Program { stmts, ret: e });
            }
            // an expression alone is what it returns
            Some(t) if !(matches!(t, Tok::Ident(_) | Tok::Attr(_)) && p.t.get(p.i + 1) == Some(&Tok::Op("="))) => {
                let e = p.expr()?;
                p.eat(";");
                if p.peek().is_some() {
                    return Err("tokens after the expression".into());
                }
                return Ok(Program { stmts, ret: e });
            }
            Some(t @ (Tok::Ident(_) | Tok::Attr(_))) => {
                // an input given a value here is that from then on
                let id = match t { Tok::Attr(a) => format!("${}", a.to_ascii_lowercase()), Tok::Ident(id) => id, _ => String::new() };
                p.i += 1;
                p.want("=")?;
                let e = p.expr()?;
                p.want(";")?;
                stmts.push((id, e));
            }
            None => return Err("missing return".into()),
            other => return Err(format!("expected a statement, got {other:?}")),
        }
    }
}

// ------------------------------------------------------------------ analysis

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Note {
    DivideByZero,
    /// A root or a power of a number that may be below zero.
    NotANumber,
    UnknownAttr(String),
    /// A name that no line above gives and that has no `$`: the compiler makes an input of it, which is nothing unless
    /// the game sets one by that name (`uiTexture`). Most often a local's name, misspelt.
    Unassigned(String),
    Random,
    UsesTime,
    UnknownFunction(String),
}

pub struct Analysis {
    pub value: Val,
    pub cost: usize,
    pub notes: Vec<Note>,
    pub attrs: Vec<String>,
}

/// Known attribute ranges. Anything else is unbounded and reported, because a proof is only as good as
/// its inputs.
pub fn default_attrs() -> HashMap<String, Iv> {
    let mut m = HashMap::new();
    for (k, lo, hi) in [
        ("ent_gametime", 0.0, 10800.0), // a 3-hour match ceiling
        ("ent_age", 0.0, 10800.0),
        ("AmmoPercent", 0.0, 1.0),
        ("ReloadProgress", 0.0, 1.0),
        ("ent_invuln", 0.0, 1.0),
        ("ent_weakened", 0.0, 1.0),
        ("ent_weakpoint_hit", 0.0, 1.0),
    ] {
        m.insert(k.to_string(), Iv::new(lo, hi));
    }
    m
}

struct Cx<'a> {
    attrs: &'a HashMap<String, Iv>,
    locals: HashMap<String, Val>,
    cost: usize,
    notes: Vec<Note>,
    used: Vec<String>,
    /// What `notes` and `used` already hold: a mod's file decides how many names there are.
    noted: HashSet<Note>,
    seen: HashSet<String>,
}

impl Cx<'_> {
    fn note(&mut self, n: Note) {
        if self.noted.insert(n.clone()) {
            self.notes.push(n);
        }
    }
    fn ev(&mut self, e: &Ex) -> Val {
        match e {
            Ex::Num(n) => Val::s(Iv::pt(*n)),
            Ex::Attr(a) if self.locals.contains_key(&format!("${}", a.to_ascii_lowercase())) => self.locals[&format!("${}", a.to_ascii_lowercase())].clone(),
            Ex::Attr(a) => {
                if self.seen.insert(a.clone()) {
                    self.used.push(a.clone());
                }
                // the engine knows an input by its name in lowercase
                match self.attrs.get(a).or_else(|| self.attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(a)).map(|(_, v)| v)) {
                    Some(iv) => Val::s(*iv),
                    None => {
                        self.note(Note::UnknownAttr(a.clone()));
                        // Unknown width: model as a scalar. Swizzles broadcast it (`$luminance.x`),
                        // and it never widens a float3 result into a float4.
                        Val::s(Iv::ALL)
                    }
                }
            }
            Ex::Local(l) => match self.locals.get(l) {
                Some(v) => v.clone(),
                // Valve's own materials read the clock as `time` as often as `time()`
                None if l.eq_ignore_ascii_case("time") => {
                    self.note(Note::UsesTime);
                    Val::s(Iv::new(0.0, f64::INFINITY))
                }
                None => {
                    self.note(Note::Unassigned(l.clone()));
                    Val::s(Iv::ALL)
                }
            },
            Ex::Neg(x) => {
                self.cost += 1;
                self.ev(x).map(|i| Iv::new(-i.hi, -i.lo))
            }
            Ex::Not(x) => {
                self.cost += 1;
                let v = self.ev(x).range();
                Val::s(if v.lo > 0.0 || v.hi < 0.0 { Iv::pt(0.0) } else if v == Iv::pt(0.0) { Iv::pt(1.0) } else { Iv::new(0.0, 1.0) })
            }
            Ex::Bin(op, a, b) => {
                self.cost += 1;
                let (x, y) = (self.ev(a), self.ev(b));
                match *op {
                    "+" => Val::zip(&x, &y, |p, q| Iv::ends(p.lo + q.lo, p.hi + q.hi)),
                    "-" => Val::zip(&x, &y, |p, q| Iv::ends(p.lo - q.hi, p.hi - q.lo)),
                    "*" => Val::zip(&x, &y, mul),
                    "/" => {
                        if y.0.iter().any(|q| q.contains0()) {
                            self.note(Note::DivideByZero);
                        }
                        Val::zip(&x, &y, |p, q| {
                            if q.contains0() { Iv::ALL } else { mul(p, Iv::new(1.0 / q.lo, 1.0 / q.hi)) }
                        })
                    }
                    "%" => {
                        if y.0.iter().any(|q| q.contains0()) {
                            self.note(Note::DivideByZero);
                        }
                        // less than the divisor either way, and of either sign: which one isn't documented
                        Val::zip(&x, &y, |p, q| {
                            let most = q.lo.abs().max(q.hi.abs());
                            if q.contains0() || !most.is_finite() || !p.bounded() { Iv::ALL } else { Iv::new(-most, most) }
                        })
                    }
                    _ => {
                        let (p, q) = (x.range(), y.range());
                        let (t, f) = match *op {
                            "<" => (p.hi < q.lo, p.lo >= q.hi),
                            "<=" => (p.hi <= q.lo, p.lo > q.hi),
                            ">" => (p.lo > q.hi, p.hi <= q.lo),
                            ">=" => (p.lo >= q.hi, p.hi < q.lo),
                            "==" => (p.lo == p.hi && q.lo == q.hi && p.lo == q.lo, p.hi < q.lo || p.lo > q.hi),
                            "!=" => (p.hi < q.lo || p.lo > q.hi, p.lo == p.hi && q.lo == q.hi && p.lo == q.lo),
                            "&&" => (p.lo > 0.0 && q.lo > 0.0, p == Iv::pt(0.0) || q == Iv::pt(0.0)),
                            "||" => (p.lo > 0.0 || q.lo > 0.0, p == Iv::pt(0.0) && q == Iv::pt(0.0)),
                            _ => (false, false),
                        };
                        Val::s(if t { Iv::pt(1.0) } else if f { Iv::pt(0.0) } else { Iv::new(0.0, 1.0) })
                    }
                }
            }
            Ex::Tern(c, a, b) => {
                self.cost += 1;
                let cv = self.ev(c).range();
                let (x, y) = (self.ev(a), self.ev(b));
                if cv == Iv::pt(1.0) { x } else if cv == Iv::pt(0.0) { y } else { Val::zip(&x, &y, Iv::hull) }
            }
            Ex::Swizzle(x, sw) => {
                let v = self.ev(x);
                Val(sw.chars().map(|c| v.picked(match c { 'x' | 'r' => 0, 'y' | 'g' => 1, 'z' | 'b' => 2, _ => 3 })).collect())
            }
            // whether an input is there is asked of its name, with `$` or without
            Ex::Call(f, args) if f == "exists" => {
                self.cost += 1;
                match args.first() {
                    Some(Ex::Attr(a) | Ex::Local(a)) => {
                        if self.seen.insert(a.clone()) {
                            self.used.push(a.clone());
                        }
                    }
                    _ => self.note(Note::UnknownFunction("exists() of something that is no input".into())),
                }
                Val::s(Iv::new(0.0, 1.0))
            }
            Ex::Call(f, args) => {
                self.cost += 1;
                let a: Vec<Val> = args.iter().map(|x| self.ev(x)).collect();
                // the parser has seen to the count of every function named here
                let arg = |i: usize| a[i].clone();
                match f.as_str() {
                    "time" => {
                        self.note(Note::UsesTime);
                        Val::s(Iv::new(0.0, f64::INFINITY))
                    }
                    "random" => {
                        self.note(Note::Random);
                        let (lo, hi) = (arg(0).range(), arg(1).range());
                        Val::s(Iv::new(lo.lo.min(hi.lo), lo.hi.max(hi.hi)))
                    }
                    "sin" => arg(0).map(|i| wave(i, f64::sin, std::f64::consts::FRAC_PI_2)),
                    "cos" => arg(0).map(|i| wave(i, f64::cos, 0.0)),
                    "abs" => arg(0).map(|i| if i.contains0() { Iv::new(0.0, i.lo.abs().max(i.hi.abs())) } else { Iv::new(i.lo.abs(), i.hi.abs()) }),
                    "frac" => arg(0).map(|i| if i.overflowed() { Iv::ALL } else if i.bounded() && i.lo.floor() == i.hi.floor() { Iv::new(i.lo - i.lo.floor(), i.hi - i.hi.floor()) } else { Iv::new(0.0, 1.0) }),
                    "floor" => arg(0).map(|i| monotone(i, f64::floor)),
                    "ceil" => arg(0).map(|i| monotone(i, f64::ceil)),
                    "sqrt" => arg(0).map(|i| {
                        if i.lo < 0.0 {
                            self.note(Note::NotANumber);
                            return Iv::ALL;
                        }
                        monotone(i, f64::sqrt)
                    }),
                    "saturate" => arg(0).map(|i| Iv::new(i.lo.clamp(0.0, 1.0), i.hi.clamp(0.0, 1.0))),
                    "min" => Val::zip(&arg(0), &arg(1), |p, q| Iv { lo: p.lo.min(q.lo), hi: p.hi.min(q.hi) }),
                    "max" => Val::zip(&arg(0), &arg(1), |p, q| Iv { lo: p.lo.max(q.lo), hi: p.hi.max(q.hi) }),
                    // `min(max(x, lo), hi)` or `max(min(x, hi), lo)`: the same until the bounds cross. Both only rise
                    // with each input, so their ends come from the inputs' ends.
                    "clamp" => Val::each([&arg(0), &arg(1), &arg(2)], |[v, l, h]| {
                        Iv::hull(Iv::new(v.lo.max(l.lo).min(h.lo), v.hi.max(l.hi).min(h.hi)), Iv::new(v.lo.min(h.lo).max(l.lo), v.hi.min(h.hi).max(l.hi)))
                    }),
                    // a + (b-a)t is linear in each of the three, so its extremes are at the corners
                    "lerp" => Val::each([&arg(0), &arg(1), &arg(2)], |[a, b, t]| {
                        let mut vs = vec![];
                        for x in [a.lo, a.hi] {
                            for y in [b.lo, b.hi] {
                                for s in [t.lo, t.hi] {
                                    vs.push(mix(x, y, s));
                                }
                            }
                        }
                        Iv::of(&vs)
                    }),
                    "smoothstep" => Val::each([&arg(0), &arg(1), &arg(2)], |[e0, e1, x]| {
                        if e0.lo <= e1.hi && e1.lo <= e0.hi {
                            self.note(Note::DivideByZero);
                        }
                        if e0.lo == e0.hi && e1.lo == e1.hi && e0.lo < e1.lo && (e1.lo - e0.lo).is_finite() {
                            let ss = |v: f64| {
                                let t = ((v - e0.lo) / (e1.lo - e0.lo)).clamp(0.0, 1.0);
                                t * t * (3.0 - 2.0 * t)
                            };
                            Iv::new(ss(x.lo), ss(x.hi))
                        } else {
                            Iv::new(0.0, 1.0)
                        }
                    }),
                    "pow" => Val::zip(&arg(0), &arg(1), |b, e| {
                        // zero to a negative power is one over zero
                        if b.contains0() && e.lo < 0.0 {
                            self.note(Note::DivideByZero);
                        }
                        if b.lo < 0.0 && !(e.lo == e.hi && e.lo.fract() == 0.0) {
                            self.note(Note::NotANumber);
                        }
                        if e.bounded() && (b.lo > 0.0 || b.lo == 0.0 && e.lo >= 0.0) {
                            Iv::of(&[b.lo.powf(e.lo), b.lo.powf(e.hi), b.hi.powf(e.lo), b.hi.powf(e.hi)])
                        } else {
                            Iv::ALL
                        }
                    }),
                    // RemapVal(x, a, b, c, d): linear map [a,b] -> [c,d], unclamped. With `b - a` of one sign,
                    // t = (x-a)/(b-a) is monotone in each of x, a and b, and c + (d-c)t is linear in c, d and t, so
                    // the extremes are at the corners.
                    "RemapVal" => Val::each([&arg(0), &arg(1), &arg(2), &arg(3), &arg(4)], |[x, a, b, c, d]| {
                        if a.lo <= b.hi && b.lo <= a.hi {
                            self.note(Note::DivideByZero);
                            return Iv::ALL;
                        }
                        let mut vs = vec![];
                        for x in [x.lo, x.hi] {
                            for a in [a.lo, a.hi] {
                                for b in [b.lo, b.hi] {
                                    // a span too wide for a number says nothing of where in it `x` is
                                    let t = if a.is_finite() && b.is_finite() && !(b - a).is_finite() { f64::NAN } else { (x - a) / (b - a) };
                                    for c in [c.lo, c.hi] {
                                        for d in [d.lo, d.hi] {
                                            // (nor is anything known of `inf / inf`)
                                            vs.push(if t.is_nan() { t } else { mix(c, d, t) });
                                        }
                                    }
                                }
                            }
                        }
                        Iv::of(&vs)
                    }),
                    "float2" | "float3" | "float4" => {
                        let mut comps = Vec::new();
                        for v in &a {
                            comps.extend(v.0.iter().copied());
                        }
                        comps.truncate(args.len());
                        Val(comps)
                    }
                    "RemapValClamped" => Val::each([&arg(0), &arg(1), &arg(2), &arg(3), &arg(4)], |[_, a, b, c, d]| {
                        if a.lo <= b.hi && b.lo <= a.hi {
                            self.note(Note::DivideByZero);
                        }
                        Iv::hull(c, d)
                    }),
                    "step" => Val::zip(&arg(0), &arg(1), |_, _| Iv::new(0.0, 1.0)),
                    "sign" => arg(0).map(|i| Iv::new(if i.lo > 0.0 { 1.0 } else if i.lo == 0.0 { 0.0 } else { -1.0 }, if i.hi < 0.0 { -1.0 } else if i.hi == 0.0 { 0.0 } else { 1.0 })),
                    "sqr" => arg(0).map(|i| {
                        let (a, b) = (i.lo * i.lo, i.hi * i.hi);
                        if i.contains0() { Iv::new(0.0, a.max(b)) } else { Iv::new(a, b) }
                    }),
                    "exp" => arg(0).map(|i| monotone(i, f64::exp)),
                    "exp2" => arg(0).map(|i| monotone(i, f64::exp2)),
                    "radians" => arg(0).map(|i| monotone(i, f64::to_radians)),
                    "degrees" => arg(0).map(|i| monotone(i, f64::to_degrees)),
                    // no logarithm below nought, and none that is a number at it
                    "log" | "log2" | "log10" => arg(0).map(|i| {
                        if i.lo <= 0.0 {
                            self.note(Note::NotANumber);
                            return Iv::ALL;
                        }
                        monotone(i, match f.as_str() { "log" => f64::ln, "log2" => f64::log2, _ => f64::log10 })
                    }),
                    "rsqrt" => arg(0).map(|i| {
                        if i.lo < 0.0 {
                            self.note(Note::NotANumber);
                        }
                        if i.contains0() {
                            self.note(Note::DivideByZero);
                        }
                        if i.lo <= 0.0 { Iv::ALL } else { monotone(i, |x| 1.0 / x.sqrt()) }
                    }),
                    "length" => Val::s(Iv::new(0.0, f64::INFINITY)),
                    "normalize" | "normalize_safe" => arg(0).map(|_| Iv::new(-1.0, 1.0)),
                    "dot2" | "dot3" | "dot4" => {
                        let (a, b) = (arg(0), arg(1));
                        let n = match f.as_str() { "dot2" => 2, "dot3" => 3, _ => 4 };
                        Val::s((0..n).map(|k| mul(a.comp(k), b.comp(k))).fold(Iv::pt(0.0), |s, i| Iv::ends(s.lo + i.lo, s.hi + i.hi)))
                    }
                    // of the language, but what it gives isn't worked out here: a matrix, a texture's size or colour
                    known if arity(known).is_some() => Val::s(Iv::ALL),
                    other => {
                        self.note(Note::UnknownFunction(other.to_string()));
                        Val::s(Iv::ALL)
                    }
                }
            }
        }
    }
}

pub fn analyze(p: &Program, attrs: &HashMap<String, Iv>) -> Analysis {
    let mut cx = Cx { attrs, locals: HashMap::new(), cost: 0, notes: vec![], used: vec![], noted: HashSet::new(), seen: HashSet::new() };
    for (name, e) in &p.stmts {
        let v = cx.ev(e);
        cx.locals.insert(name.clone(), v);
    }
    let value = cx.ev(&p.ret);
    Analysis { value, cost: cx.cost, notes: cx.notes, attrs: cx.used }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(src: &str) -> Iv {
        analyze(&parse(src).unwrap(), &default_attrs()).value.range()
    }

    #[test]
    fn valves_inferno_glow_is_bounded() {
        // shipped on Infernus: 4*sin(2t)+5 -> [1, 9]
        assert_eq!(range("return 4*sin(2*time())+5;"), Iv::new(1.0, 9.0));
    }

    #[test]
    fn valves_artist_weapon_reads_ammo() {
        assert_eq!(range("return max($AmmoPercent,smoothstep(.5,1,$ReloadProgress));"), Iv::new(0.0, 1.0));
    }

    #[test]
    fn valves_flicker_with_random_is_clamped() {
        let a = analyze(&parse("return clamp(7.25+1.15*sin(time()*6.2832*.4)+random(-.1,.1),6,10);").unwrap(), &default_attrs());
        assert!(a.value.range().lo >= 6.0 && a.value.range().hi <= 10.0);
        assert!(a.notes.contains(&Note::Random) && a.notes.contains(&Note::UsesTime));
    }

    #[test]
    fn nurses_envelope_state_machine_parses_and_flags_unknown_inputs() {
        let src = "v0 = 0;\\nv1 = .1;\\nv2 = 0;\\nv3 = .5;\\nv4 = $ent_gametime-$UltCastStart;\\nv5 = (v4-(v2+$UltChannelDuration))/v3;\\nv6 = clamp((v4<$UltChannelDuration) ? (v4-v0)/v1 : 1-v5,0,1);\\nreturn lerp(float3(0,0,0),float3(1,1,1),v6);";
        let a = analyze(&parse(src).unwrap(), &default_attrs());
        assert_eq!(a.value.comps(), 3);
        assert_eq!(a.value.range(), Iv::new(0.0, 1.0), "the clamp proves the envelope stays in [0,1]");
        assert!(a.notes.iter().any(|n| matches!(n, Note::UnknownAttr(x) if x == "UltCastStart")));
    }

    #[test]
    fn divide_by_zero_is_caught() {
        let a = analyze(&parse("return 1/$AmmoPercent;").unwrap(), &default_attrs());
        assert!(a.notes.contains(&Note::DivideByZero));
        assert!(!a.value.range().bounded());
        let b = analyze(&parse("return 1/max(.001,$AmmoPercent);").unwrap(), &default_attrs());
        assert!(!b.notes.contains(&Note::DivideByZero));
        assert_eq!(b.value.range(), Iv::new(1.0, 1000.0));
    }

    #[test]
    fn frac_tick_and_sin_on_small_ranges() {
        assert_eq!(range("return frac(time());"), Iv::new(0.0, 1.0));
        let s = range("return sin(.5*$AmmoPercent);");
        assert!(s.lo >= 0.0 && s.hi < 0.48, "sin on [0,.5] is [0, sin .5]: {s}");
    }

    #[test]
    fn ternary_on_a_known_condition_picks_a_branch() {
        assert_eq!(range("return 2 > 1 ? 5 : 100;"), Iv::pt(5.0));
        assert_eq!(range("return $ent_invuln > 2 ? 5 : 0;"), Iv::pt(0.0));
    }
}
