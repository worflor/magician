//! What differs between two KV3 trees, by path, with both values: a mod's game data, effect or sound events against
//! Valve's. The lint rules on game data read it (M177, M178), and `magician changes` prints it.
//!
//! A value is compared as what it says, so 1 and 1.0 are the same number. Lists whose items carry a name or a class of
//! their own (`_class` in an effect, `m_name`) are paired by it, so a function put in front of the others reads as one
//! thing added and not as every later one changed.

use resource::kv3::Value;
use std::collections::BTreeMap;

/// The most differences listed. Past it they are counted only (`Changes::more`): a file of a stranger's may differ
/// everywhere.
pub const MAX_CHANGES: usize = 20_000;
const MAX_DEPTH: usize = 64;
/// The longest a value is written.
const SHOWN: usize = 96;

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub path: String,
    /// `None`: not there.
    pub ours: Option<String>,
    pub valve: Option<String>,
    /// Both sides (or the only one) name a file, a colour's or a text's place and no rule: what a skin changes.
    pub art: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Changes {
    pub list: Vec<Change>,
    /// How many more there are than are listed.
    pub more: usize,
}

impl Changes {
    fn push(&mut self, path: &str, ours: Option<&Value>, valve: Option<&Value>) {
        if self.list.len() >= MAX_CHANGES {
            self.more += 1;
            return;
        }
        let art = ours.is_none_or(names_art) && valve.is_none_or(names_art);
        self.list.push(Change { path: path.to_string(), ours: ours.map(show), valve: valve.map(show), art });
    }
    pub fn len(&self) -> usize {
        self.list.len() + self.more
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// Whether a value only names what is drawn or heard: a resource's path.
fn names_art(v: &Value) -> bool {
    match v {
        Value::Str(s) => {
            let s = s.to_ascii_lowercase();
            const KINDS: &[&str] = &["vmdl", "vmat", "vpcf", "vtex", "vsnd", "vsvg", "vsmart", "png", "psd", "tga"];
            s.rsplit_once('.').is_some_and(|(_, e)| KINDS.contains(&e.trim_end_matches(['"', '\'']).trim_end_matches("_c")))
        }
        _ => false,
    }
}

fn cut(s: String) -> String {
    if s.chars().count() <= SHOWN { s } else { format!("{}...", s.chars().take(SHOWN).collect::<String>()) }
}

fn number(x: f64) -> String {
    if x == x.trunc() && x.abs() < 1e15 { format!("{x:.0}") } else { format!("{}", (x * 1e6).round() / 1e6) }
}

/// A value in a few words: a number, a text, a list of numbers, or what a particle input takes its value from.
pub fn show(v: &Value) -> String {
    if let Value::Bool(b) = v {
        return b.to_string();
    }
    if let Some(x) = v.as_f64() {
        return number(x);
    }
    if let Some(s) = v.as_str() {
        return cut(format!("\"{s}\""));
    }
    if let Some(s) = input(v) {
        return cut(s);
    }
    match v {
        Value::Array(a) if a.is_empty() => "[]".into(),
        Value::Array(a) if a.len() <= 16 && a.iter().all(|x| x.as_f64().is_some() || x.as_str().is_some()) => cut(format!("[{}]", a.iter().map(show).collect::<Vec<_>>().join(", "))),
        Value::Array(a) => format!("a list of {}", a.len()),
        Value::Object(m) => match v.get("_class").and_then(Value::as_str) {
            Some(c) => cut(format!("a {c}")),
            None => format!("a block of {}", m.len()),
        },
        _ => cut(v.to_text().split_whitespace().collect::<Vec<_>>().join(" ")),
    }
}

/// A particle's float or vector input as what it takes its value from. The compiler writes some forty fields for each,
/// most of them unused, so a change of kind would read as forty.
fn input(v: &Value) -> Option<String> {
    let kind = v.get("m_nType").and_then(Value::as_str)?;
    let short = kind.strip_prefix("PF_TYPE_").or_else(|| kind.strip_prefix("PVEC_TYPE_"))?;
    let f = |k: &str| v.get(k).and_then(Value::as_f64);
    let list = |x: &Value| format!("[{}]", x.numbers().iter().map(|n| number(*n)).collect::<Vec<_>>().join(", "));
    let what = match short {
        "LITERAL" => match (f("m_flLiteralValue"), v.get("m_vLiteralValue")) {
            (Some(x), _) => return Some(number(x)),
            (_, Some(x)) => return Some(list(x)),
            _ => "literal".into(),
        },
        "LITERAL_COLOR" => return v.get("m_LiteralColor").map(list),
        "RANDOM_UNIFORM" | "RANDOM_BIASED" => match (f("m_flRandomMin"), f("m_flRandomMax")) {
            (Some(a), Some(b)) => return Some(format!("random {} to {}", number(a), number(b))),
            _ => "random".into(),
        },
        "CONTROL_POINT_COMPONENT" => format!("control point {} {}", number(f("m_nControlPoint").unwrap_or(0.0)), ["x", "y", "z"].get(f("m_nVectorComponent").unwrap_or(0.0) as usize).copied().unwrap_or("x")),
        other => other.to_ascii_lowercase().replace('_', " "),
    };
    let map = match v.get("m_nMapType").and_then(Value::as_str).unwrap_or("") {
        "PF_MAP_TYPE_MULT" => format!(" x {}", number(f("m_flMultFactor").unwrap_or(1.0))),
        "PF_MAP_TYPE_REMAP" | "PF_MAP_TYPE_REMAP_BIASED" => format!(", {} to {} as {} to {}", number(f("m_flInput0").unwrap_or(0.0)), number(f("m_flInput1").unwrap_or(1.0)), number(f("m_flOutput0").unwrap_or(0.0)), number(f("m_flOutput1").unwrap_or(1.0))),
        "PF_MAP_TYPE_CURVE" => {
            let pts: Vec<String> = v.at("m_Curve.m_spline").map(Value::as_array).unwrap_or(&[]).iter().take(6).filter_map(|p| Some(format!("{}:{}", number(p.get("x")?.as_f64()?), number(p.get("y")?.as_f64()?)))).collect();
            format!(" on a curve {}", pts.join(" "))
        }
        _ => String::new(),
    };
    let stops: Vec<String> = v.at("m_Gradient.m_Stops").map(Value::as_array).unwrap_or(&[]).iter().take(4).filter_map(|s| s.get("m_Color")).map(list).collect();
    let stops = if short.contains("GRADIENT") && !stops.is_empty() { format!(" {}", stops.join(" ")) } else { String::new() };
    Some(format!("{what}{map}{stops}"))
}

fn same(a: &Value, b: &Value) -> bool {
    // whole numbers as they are: above 2^53 two of them can be one float
    let whole = |v: &Value| match v {
        Value::Int(i) => Some(i128::from(*i)),
        Value::UInt(u) => Some(i128::from(*u)),
        _ => None,
    };
    if let (Some(x), Some(y)) = (whole(a), whole(b)) {
        return x == y;
    }
    // the game's own compiler writes a 32-bit float widened to 64 (0.7868710160 for 0.786871), a text source does not
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x == y || (x as f32).is_finite() && x as f32 == y as f32 || (x.is_nan() && y.is_nan()),
        _ => a == b,
    }
}

/// The name an item of a list goes by, when it has one.
fn label(v: &Value) -> Option<&str> {
    ["_class", "m_name", "m_sName", "m_ChildRef", "m_hTexture", "name"].iter().find_map(|k| v.get(k).and_then(Value::as_str)).filter(|s| !s.is_empty())
}

/// Every difference of `ours` from `valve`. `skip` leaves a top-level key out.
pub fn between(ours: &Value, valve: &Value, skip: &dyn Fn(&str) -> bool) -> Changes {
    let mut out = Changes::default();
    go(ours, valve, "", 0, skip, &mut out);
    out
}

fn go(a: &Value, b: &Value, path: &str, depth: usize, skip: &dyn Fn(&str) -> bool, out: &mut Changes) {
    if same(a, b) {
        return;
    }
    let join = |k: &str| if path.is_empty() { k.to_string() } else { format!("{path}.{k}") };
    let whole = depth >= MAX_DEPTH || input(a).zip(input(b)).is_some_and(|(x, y)| x != y);
    match (a, b) {
        (Value::Object(m), Value::Object(n)) if !whole => {
            // the first of a repeated key is the one read, as `Value::get` has it
            let theirs: BTreeMap<&str, &Value> = n.iter().rev().map(|(k, v)| (k.as_str(), v)).collect();
            let mine: BTreeMap<&str, &Value> = m.iter().rev().map(|(k, v)| (k.as_str(), v)).collect();
            for (k, x) in mine.iter().filter(|(k, _)| depth > 0 || !skip(k)) {
                match theirs.get(k) {
                    Some(y) => go(x, y, &join(k), depth + 1, skip, out),
                    None => out.push(&join(k), Some(x), None),
                }
            }
            for (k, y) in theirs.iter().filter(|(k, _)| (depth > 0 || !skip(k)) && !mine.contains_key(*k)) {
                out.push(&join(k), None, Some(y));
            }
        }
        (Value::Array(x), Value::Array(y)) if !whole && x.iter().chain(y).any(|v| matches!(v, Value::Object(_) | Value::Array(_))) => {
            if !x.is_empty() && x.iter().all(|v| label(v).is_some()) && y.iter().all(|v| label(v).is_some()) {
                // the n-th of a name on one side is the n-th of it on the other
                let key = |list: &[Value]| {
                    let mut n: BTreeMap<String, usize> = BTreeMap::new();
                    list.iter().map(|v| {
                        let l = label(v).unwrap_or("").to_string();
                        let k = n.entry(l.clone()).or_default();
                        *k += 1;
                        (if *k > 1 { format!("{l} #{k}") } else { l }, v.clone())
                    }).collect::<Vec<_>>()
                };
                let (p, q) = (key(x), key(y));
                let theirs: BTreeMap<&str, &Value> = q.iter().map(|(k, v)| (k.as_str(), v)).collect();
                let mine: BTreeMap<&str, &Value> = p.iter().map(|(k, v)| (k.as_str(), v)).collect();
                for (k, v) in &p {
                    match theirs.get(k.as_str()) {
                        Some(w) => go(v, w, &format!("{path}[{k}]"), depth + 1, skip, out),
                        None => out.push(&format!("{path}[{k}]"), Some(v), None),
                    }
                }
                for (k, w) in q.iter().filter(|(k, _)| !mine.contains_key(k.as_str())) {
                    out.push(&format!("{path}[{k}]"), None, Some(w));
                }
                // the same things in another order: they run in the order they are listed
                let order = |l: &[(String, Value)], o: &BTreeMap<&str, &Value>| l.iter().map(|x| x.0.clone()).filter(|k| o.contains_key(k.as_str())).collect::<Vec<_>>();
                if order(&p, &theirs) != order(&q, &mine) && out.list.len() < MAX_CHANGES {
                    out.list.push(Change { path: format!("{path} (order)"), ours: Some(cut(order(&p, &theirs).join(", "))), valve: Some(cut(order(&q, &mine).join(", "))), art: false });
                }
            } else {
                for i in 0..x.len().max(y.len()) {
                    let at = format!("{path}[{i}]");
                    match (x.get(i), y.get(i)) {
                        (Some(v), Some(w)) => go(v, w, &at, depth + 1, skip, out),
                        (v, w) => out.push(&at, v, w),
                    }
                }
            }
        }
        _ => out.push(path, Some(a), Some(b)),
    }
}

/// A few of the changes in a line: `path: Valve's 5, the mod's 9`.
pub fn few(list: &[&Change], n: usize) -> String {
    let line = |c: &Change| match (&c.ours, &c.valve) {
        (Some(a), Some(b)) => format!("{}: {b} in Valve's, {a} here", c.path),
        (Some(a), None) => format!("{}: added, {a}", c.path),
        (None, Some(b)) => format!("{}: taken out, {b} in Valve's", c.path),
        (None, None) => c.path.clone(),
    };
    list.iter().take(n).map(|c| line(c)).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kv(t: &str) -> Value {
        resource::kv3::parse_text(t).unwrap()
    }
    fn rows(a: &str, b: &str) -> Vec<(String, Option<String>, Option<String>)> {
        between(&kv(a), &kv(b), &|_| false).list.into_iter().map(|c| (c.path, c.ours, c.valve)).collect()
    }

    #[test]
    fn a_number_is_compared_as_a_number_and_shown_as_one() {
        assert!(rows("{ a = 1 b = 0 }", "{ a = 1.0 b = 0.0 }").is_empty());
        assert_eq!(rows("{ a = 0 }", "{ a = 1 }"), vec![("a".into(), Some("0".into()), Some("1".into()))]);
        assert_eq!(rows("{ a = true }", "{ }"), vec![("a".into(), Some("true".into()), None)]);
    }

    #[test]
    fn a_function_put_first_is_one_change_and_a_new_order_is_said() {
        let one = r#"{ m_Operators = [ { _class = "C_OP_Decay" x = 1 }, { _class = "C_OP_Fade" y = 2 } ] }"#;
        let more = r#"{ m_Operators = [ { _class = "C_OP_New" }, { _class = "C_OP_Decay" x = 1 }, { _class = "C_OP_Fade" y = 3 } ] }"#;
        let r = rows(more, one);
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(r.iter().any(|x| x.0 == "m_Operators[C_OP_New]" && x.2.is_none()) && r.iter().any(|x| x.0 == "m_Operators[C_OP_Fade].y"), "{r:?}");
        let turned = r#"{ m_Operators = [ { _class = "C_OP_Fade" y = 2 }, { _class = "C_OP_Decay" x = 1 } ] }"#;
        assert_eq!(rows(turned, one).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["m_Operators (order)"]);
    }

    #[test]
    fn a_float_written_at_another_width_is_the_same_and_a_whole_number_is_exact() {
        assert!(same(&Value::Double(0.786871), &Value::Double(f64::from(0.786871f32))));
        assert!(!same(&Value::Double(0.786871), &Value::Double(0.78688)));
        assert!(!same(&Value::Double(1e300), &Value::Double(2e300)), "both past what 32 bits hold");
        assert!(!same(&Value::Int(9007199254740993), &Value::UInt(9007199254740992)), "one float, two numbers");
        assert!(same(&Value::Int(2), &Value::Double(2.0)));
    }

    #[test]
    fn a_particle_input_is_one_value_in_words() {
        let r = rows(r#"{ r = { m_nType = "PF_TYPE_LITERAL" m_flLiteralValue = 5.0 m_flRandomMin = 0 } }"#, r#"{ r = { m_nType = "PF_TYPE_RANDOM_UNIFORM" m_flLiteralValue = 0 m_flRandomMin = 2 m_flRandomMax = 8 } }"#);
        assert_eq!(r, vec![("r".into(), Some("5".into()), Some("random 2 to 8".into()))]);
    }

    #[test]
    fn a_file_that_differs_everywhere_or_goes_deep_is_bounded() {
        let many = |x: i64| Value::Array((0..MAX_CHANGES as i64 + 50).map(|i| Value::Int(i * 2 + x)).collect::<Vec<_>>().chunks(1).map(|c| Value::Array(c.to_vec())).collect());
        let c = between(&many(0), &many(1), &|_| false);
        assert_eq!((c.list.len(), c.more, c.len()), (MAX_CHANGES, 50, MAX_CHANGES + 50));
        let deep = |x: i64| (0..300).fold(Value::Int(x), |v, _| Value::Object(vec![("a".into(), v)]));
        assert_eq!(between(&deep(1), &deep(2), &|_| false).len(), 1);
    }
}
