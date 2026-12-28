//! The analyser's two promises, checked against evaluating the expressions for real: the interval reported holds
//! every value the expression takes, and a divide by zero or a root of a negative that can happen is noted.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use expr::{analyze, parse, Iv, Note};
use fuzz::Rng;
use std::collections::HashMap;

fn run(src: &str) -> (Iv, Vec<Note>) {
    let a = analyze(&parse(src).unwrap(), &expr::default_attrs());
    (a.value.range(), a.notes)
}

/// Near the largest number there is, written out: the language has no exponents.
fn huge() -> String {
    format!("1{}", "0".repeat(308))
}

fn divides(src: &str) -> bool {
    run(src).1.contains(&Note::DivideByZero)
}

#[test]
fn a_remap_whose_inputs_can_meet_divides_by_zero() {
    for src in [
        "return RemapVal(0.5, 1, 1, 0, 10);",
        "return RemapVal(0, 0, 0, 0, 10);",
        "return RemapVal(1, 0, 0, 0, 10);",
        "return RemapVal(.5, $AmmoPercent, $ReloadProgress, 0, 1);",
    ] {
        let (r, notes) = run(src);
        assert!(notes.contains(&Note::DivideByZero), "{src}");
        assert_eq!(r, Iv::ALL, "{src}");
    }
}

#[test]
fn a_remap_reads_both_ends_of_every_input() {
    assert_eq!(run("return RemapVal(0.5, 0, 1, $AmmoPercent, 1);").0, Iv::new(0.5, 1.0));
    assert_eq!(run("return RemapVal(0.5, 0, 1, 0, 1 + $AmmoPercent);").0, Iv::new(0.5, 1.0));
    assert_eq!(run("return RemapVal($AmmoPercent, 0, 1, 2, 4);"), (Iv::new(2.0, 4.0), vec![]));
    assert_eq!(run("return RemapVal(.5, 0, 1 + $AmmoPercent, 0, 1);").0, Iv::new(0.25, 0.5));
    assert_eq!(run("return RemapVal(time(), 0, 1, 3, 3);").0, Iv::pt(3.0));
}

#[test]
fn a_clamp_between_moving_bounds_holds_every_bound() {
    assert_eq!(run("return clamp(5, $AmmoPercent * 10, $ReloadProgress * 10);").0, Iv::new(0.0, 10.0));
    // bounds that never cross stay as tight as they were
    assert_eq!(run("return clamp($AmmoPercent * 10, 2, 3 + $ReloadProgress);").0, Iv::new(2.0, 4.0));
}

#[test]
fn a_value_that_is_not_a_number_is_unbounded() {
    for src in ["return time() - time();", "return lerp(time(), time(), 2);", "return pow(time(), 0) * 0 + (time() - time());"] {
        assert_eq!(run(src).0, Iv::ALL, "{src}");
    }
    assert_eq!(Iv::new(f64::NAN, 1.0), Iv::ALL);
    assert_eq!(Iv::new(0.0, f64::NAN), Iv::ALL);
    // a zero weight drops an unbounded end
    assert_eq!(run("return lerp(2, time(), 0);").0, Iv::pt(2.0));
    assert_eq!(run("return lerp(5, 5, $Unknown);").0, Iv::pt(5.0));
}

#[test]
fn a_smoothstep_or_a_power_can_divide_by_zero() {
    assert!(divides("return smoothstep(1, 1, $AmmoPercent);"));
    assert!(divides("return smoothstep(0, $AmmoPercent, .5);"));
    assert!(divides("return pow($AmmoPercent, -1);"));
    assert!(!divides("return smoothstep(1, 0, $AmmoPercent);"));
    assert!(!divides("return smoothstep(float2(0, 2), float2(1, 3), $AmmoPercent);"));
    assert!(!divides("return pow($AmmoPercent, 2) + pow(1 + $AmmoPercent, -1);"));
}

#[test]
fn a_root_or_a_power_of_less_than_nothing_is_not_a_number() {
    for src in ["return sqrt(-1);", "return sqrt($AmmoPercent - 1);", "return pow($AmmoPercent - 1, .5);"] {
        assert_eq!(run(src), (Iv::ALL, vec![Note::NotANumber]), "{src}");
    }
    // what is built on one knows no more than it does
    assert_eq!(run("return !sqrt(-1);").0, Iv::new(0.0, 1.0));
    assert_eq!(run("return sqrt(-1) ? 10 : 0;").0, Iv::new(0.0, 10.0));
    assert_eq!(run("return sqrt(-1) != 0;").0, Iv::new(0.0, 1.0));
    assert!(divides("return 1 / (!sqrt(-1));") && divides("return smoothstep(sqrt(-1), 2, .5);"));
    // and one that can't be below zero, or is raised to a whole number, is a number
    assert_eq!(run("return sqrt($AmmoPercent * 4);"), (Iv::new(0.0, 2.0), vec![]));
    assert_eq!(run("return sqrt(max(0, $AmmoPercent - 1));"), (Iv::pt(0.0), vec![]));
    assert_eq!(run("return pow($AmmoPercent - 1, 2);").1, vec![]);
}

#[test]
fn an_overflow_is_not_a_limit() {
    // infinity itself: `inf - inf` and `0 * inf` are not numbers
    assert_eq!(run(&"return frac(HUGE * 10);".replace("HUGE", &huge())).0, Iv::ALL);
    assert_eq!(run(&"return 0 * (HUGE * 10);".replace("HUGE", &huge())).0, Iv::ALL);
    // no limit, which is never reached
    assert_eq!(run("return frac(time());").0, Iv::new(0.0, 1.0));
    assert_eq!(run("return 0 * time();").0, Iv::pt(0.0));
    // two ends further apart than a number can say
    assert_eq!(run(&"return RemapVal($AmmoPercent, -HUGE, HUGE, 0, 1);".replace("HUGE", &huge())).0, Iv::ALL);
    assert_eq!(run(&"return smoothstep(-HUGE, HUGE, 0);".replace("HUGE", &huge())).0, Iv::new(0.0, 1.0));
    assert_eq!(run(&"return lerp(-HUGE, HUGE, .5);".replace("HUGE", &huge())).0, Iv::pt(0.0));
    // either zero to a negative power
    let zeros = HashMap::from([("z".to_string(), Iv::new(-0.0, 0.0))]);
    assert_eq!(analyze(&parse("return pow($z, -1);").unwrap(), &zeros).value.range(), Iv::ALL);
}

#[test]
fn swizzled_numbers_are_read_and_exponents_are_refused_as_the_compiler_does() {
    for src in ["return 1E-3;", "return 2.5e+2;", "return 1.e2;", "return 1e;"] {
        assert!(parse(src).is_err_and(|e| e.contains("exponent")), "{src}");
    }
    assert_eq!(run("return .5.x;").0, Iv::pt(0.5));
    assert_eq!(run("return 0x10 + 1.5f;").0, Iv::pt(17.5));
    assert_eq!(run("return 1. + 2;").0, Iv::pt(3.0));
    assert!(parse(&format!("return {}0;", huge())).is_err(), "a number too large to hold");
}

/// Each tried on the CSDK's compiler.
#[test]
fn what_the_games_compiler_takes_is_read_and_what_it_refuses_is_refused() {
    let taken = [
        "$a ? ($b ? 1 : 2) : 3", "$a ? 1 : ($b ? 2 : 3)", "$a < $b < $c", "$a == $b == $c", "$a < $b == $c",
        "!-$a", "--$a", "-!$a", "!!$a", "$a && $b || $c", "$a || $b && $c", "$a || $b || $c", "$a && $b && $c",
        ".5.x", "float3(1,2,3).xy.x", "$a.xyzw.w", "$a.xr", "$a.rgb", "-$a.x", "($a+$b).y", "sin($a).x",
        "$a*-$b", "$a - -$b", "$a+-$b", "+$a", "$a ? 1 : 2 + 3", "$a % $b * $c", "$a && ($b ? 1 : 0)",
        "($b ? 1 : 0) && $a", "$a = 3; return $a", "v = 3; v.x", "return $a", "// c\\nreturn $a;",
        "/* c */ return $a;", "1.+2", "1..x", "1.0f", "return ($a);", "return float2(1,2)+$a.xy;",
        "x1y = 2; return x1y;", "_a = 2; return _a;", "$_a", "$a1.x", "sin = 2; return sin;",
        "time = 2; return time;", "return exists($a) ? 1 : 0;", "return time().x;", "return true;",
        "return 0x10;", "return $a != $b;",
    ];
    let refused = [
        "$a ? $b ? 1 : 2 : 3", "$a ? 1 : $b ? 2 : 3", "2.x", "$a.xyzwx", "v = 3, v", "return $a;;",
        "v=1;;return v;", "01", "1f", "v0.x = 3; return v0;", "return exists($a.x);", "return exists(1);",
        "return $a ? 1;", "return 1,2;", "if ($a) { return 1; } return 2;", "return $a & $b;", "return $a ^ 2;",
        "return $a <> $b;",
    ];
    for src in taken {
        assert!(parse(src).is_ok(), "{src}: {:?}", parse(src).err());
    }
    for src in refused {
        assert!(parse(src).is_err(), "{src} read");
    }
    assert_eq!(run("$a = 3; return $A;"), (Iv::pt(3.0), vec![]), "an input given a value is that");
    assert_eq!(run("return // half\\n 1;").0, Iv::pt(1.0));
}

#[test]
fn a_name_nothing_gives_is_said() {
    // the compiler takes it, and makes an input of it that the game never sets
    let (r, notes) = run("glow = $AmmoPercent*2; return glwo+1;");
    assert_eq!((r, notes), (Iv::ALL, vec![Note::Unassigned("glwo".into())]));
    assert_eq!(run("v0 = v0+1; return v0;").1, [Note::Unassigned("v0".into())], "nor is a local there before its own line");
    assert_eq!(run("glow = 1; return glow;"), (Iv::pt(1.0), vec![]));
}

#[test]
fn an_input_is_known_by_its_name_in_any_case() {
    assert_eq!(run("return $ammopercent + $AMMOPERCENT;"), (Iv::new(0.0, 2.0), vec![]));
}

#[test]
fn an_expression_alone_is_what_it_returns() {
    assert_eq!(run("$AmmoPercent*3").0, Iv::new(0.0, 3.0));
    assert!(parse("v0 = 3;").is_err() && parse("").is_err() && parse("5 5").is_err() && parse("return 1; return 2;").is_err(), "the compiler refuses each");
}

#[test]
fn every_function_of_the_language_is_known_and_its_range_holds_what_it_gives() {
    for (name, takes) in resource::expression::FUNCTIONS {
        let args = ["$A", ".1", ".2", ".3", ".4"][..takes].join(",");
        assert!(!run(&format!("return {name}({args});")).1.iter().any(|n| matches!(n, Note::UnknownFunction(_))), "{name}");
    }
    let dot = |n: i32| move |x: f64| f64::from(n) * x * 0.5;
    let of: [(&str, Box<dyn Fn(f64) -> f64>); 16] = [
        ("step(.5,X)", Box::new(|x| f64::from(u8::from(x >= 0.5)))),
        ("sign(X)", Box::new(|x| if x == 0.0 { 0.0 } else { x.signum() })),
        ("sqr(X)", Box::new(|x| x * x)),
        ("exp(X)", Box::new(f64::exp)),
        ("exp2(X)", Box::new(f64::exp2)),
        ("radians(X)", Box::new(f64::to_radians)),
        ("degrees(X)", Box::new(f64::to_degrees)),
        ("log(X)", Box::new(f64::ln)),
        ("log2(X)", Box::new(f64::log2)),
        ("log10(X)", Box::new(f64::log10)),
        ("rsqrt(X)", Box::new(|x| 1.0 / x.sqrt())),
        ("X%2", Box::new(|x| x % 2.0)),
        ("RemapValClamped(X,-1,1,3,7)", Box::new(|x| 3.0 + 4.0 * ((x + 1.0) / 2.0).clamp(0.0, 1.0))),
        ("dot2(X,.5)", Box::new(dot(2))),
        ("dot3(X,.5)", Box::new(dot(3))),
        ("dot4(X,.5)", Box::new(dot(4))),
    ];
    for (src, f) in of {
        for (lo, hi) in [(-3.0, 2.0), (0.0, 5.0), (0.5, 4.0), (-2.0, -0.5)] {
            let a = analyze(&parse(&format!("return {};", src.replace('X', "$X"))).unwrap(), &HashMap::from([("X".to_string(), Iv::new(lo, hi))]));
            let r = a.value.range();
            for k in 0..=100 {
                let y = f(lo + (hi - lo) * f64::from(k) / 100.0);
                let told = a.notes.contains(&Note::NotANumber) || a.notes.contains(&Note::DivideByZero);
                assert!(if y.is_finite() { y >= r.lo - 1e-9 && y <= r.hi + 1e-9 } else { told }, "{src} of {lo} to {hi}: {y}, not in {r}");
            }
        }
    }
}

#[test]
fn a_swizzle_names_at_most_four_components() {
    assert!(parse("return $A.xyzw;").is_ok());
    assert!(parse("return $A.xyzwx;").is_err());
}

#[test]
fn thousands_of_distinct_inputs_are_analysed_quickly() {
    let mut src = String::new();
    for i in 0..60_000 {
        src.push_str(&format!("v = $a{i} + f{i}();\n"));
    }
    src.push_str("return v;");
    let p = parse(&src).unwrap();
    let t = std::time::Instant::now();
    let a = analyze(&p, &expr::default_attrs());
    assert_eq!((a.attrs.len(), a.notes.len()), (60_000, 120_000));
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
}

// ------------------------------------------------------------------ random expressions

/// An expression of the test's own, printed for the analyser and evaluated here.
enum E {
    Num(f64),
    Attr(usize),
    Neg(Box<E>),
    Bin(&'static str, Box<E>, Box<E>),
    Tern(Box<E>, Box<E>, Box<E>),
    Call(&'static str, Vec<E>),
}

const ATTRS: [(&str, f64, f64); 4] = [("a", 0.0, 1.0), ("b", -2.0, 3.0), ("c", 1.0, 4.0), ("d", -5.0, -1.0)];
const NUMS: [f64; 8] = [0.0, 1.0, 2.0, 0.5, 3.0, 10.0, 0.001, 7.25];
const FUNCS: [(&str, usize); 14] = [
    ("sin", 1), ("cos", 1), ("abs", 1), ("frac", 1), ("floor", 1), ("ceil", 1), ("sqrt", 1), ("saturate", 1),
    ("min", 2), ("max", 2), ("pow", 2), ("clamp", 3), ("lerp", 3), ("smoothstep", 3),
];

fn make(r: &mut Rng, depth: usize) -> E {
    if depth == 0 || r.chance(4) {
        return if r.chance(2) { E::Num(*r.pick(&NUMS)) } else { E::Attr(r.below(ATTRS.len())) };
    }
    let d = depth - 1;
    match r.below(10) {
        0 => E::Neg(Box::new(make(r, d))),
        1..=3 => E::Bin(r.pick(&["+", "-", "*", "/", "<", "<=", ">", ">=", "==", "!="]), Box::new(make(r, d)), Box::new(make(r, d))),
        4 => E::Tern(Box::new(make(r, d)), Box::new(make(r, d)), Box::new(make(r, d))),
        5 => E::Call("RemapVal", (0..5).map(|_| make(r, d)).collect()),
        _ => {
            let (name, n) = *r.pick(&FUNCS);
            E::Call(name, (0..n).map(|_| make(r, d)).collect())
        }
    }
}

fn print(e: &E) -> String {
    match e {
        E::Num(n) => format!("{n}"),
        E::Attr(i) => format!("${}", ATTRS[*i].0),
        E::Neg(a) => format!("-({})", print(a)),
        E::Bin(o, a, b) => format!("({} {o} {})", print(a), print(b)),
        E::Tern(c, a, b) => format!("({} ? {} : {})", print(c), print(a), print(b)),
        E::Call(f, a) => format!("{f}({})", a.iter().map(print).collect::<Vec<_>>().join(", ")),
    }
}

/// The value with these attributes, noting any division by zero on the way. NaN where the engine's result is not
/// defined (a negative number to a fractional power), and an undefined part makes the whole value undefined. `edge`
/// is set where a step (`floor`, a comparison) is decided by the last place of a number, which rounding moves.
fn value(e: &E, at: &[f64], flip: bool, zero: &mut bool, edge: &mut bool) -> f64 {
    let truth = |b: bool| if b { 1.0 } else { 0.0 };
    // a whole weight gives the far end itself, as it does in real arithmetic
    let blend = |x: f64, y: f64, s: f64| if s == 1.0 { y } else { x + (y - x) * s };
    match e {
        E::Num(n) => *n,
        E::Attr(i) => at[*i],
        E::Neg(a) => -value(a, at, flip, zero, edge),
        E::Tern(c, a, b) => {
            let (c, a, b) = (value(c, at, flip, zero, edge), value(a, at, flip, zero, edge), value(b, at, flip, zero, edge));
            if c.is_nan() { c } else if c != 0.0 { a } else { b }
        }
        E::Bin(o, a, b) => {
            let (a, b) = (value(a, at, flip, zero, edge), value(b, at, flip, zero, edge));
            if a.is_nan() || b.is_nan() {
                return f64::NAN;
            }
            *edge |= !matches!(*o, "+" | "-" | "*" | "/") && (a - b).abs() < 1e-12;
            match *o {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" if b == 0.0 => {
                    *zero = true;
                    f64::NAN
                }
                "/" => a / b,
                "<" => truth(a < b),
                "<=" => truth(a <= b),
                ">" => truth(a > b),
                ">=" => truth(a >= b),
                "==" => truth(a == b),
                _ => truth(a != b),
            }
        }
        E::Call(f, args) => {
            let a: Vec<f64> = args.iter().map(|x| value(x, at, flip, zero, edge)).collect();
            if a.iter().any(|x| x.is_nan()) {
                return f64::NAN;
            }
            match *f {
                "sin" => a[0].sin(),
                "cos" => a[0].cos(),
                "abs" => a[0].abs(),
                "frac" | "floor" | "ceil" => {
                    *edge |= (a[0] - a[0].round()).abs() < 1e-12;
                    match *f {
                        "frac" => a[0] - a[0].floor(),
                        "floor" => a[0].floor(),
                        _ => a[0].ceil(),
                    }
                }
                "sqrt" => a[0].sqrt(),
                "saturate" => a[0].clamp(0.0, 1.0),
                "min" => a[0].min(a[1]),
                "max" => a[0].max(a[1]),
                "pow" if a[0] == 0.0 && a[1] < 0.0 => {
                    *zero = true;
                    f64::NAN
                }
                "pow" => a[0].powf(a[1]),
                // either order of the two bounds, which differ only when they cross
                "clamp" if flip => a[0].min(a[2]).max(a[1]),
                "clamp" => a[0].max(a[1]).min(a[2]),
                "lerp" => blend(a[0], a[1], a[2]),
                "smoothstep" if a[0] == a[1] => {
                    *zero = true;
                    f64::NAN
                }
                "smoothstep" => {
                    let t = ((a[2] - a[0]) / (a[1] - a[0])).clamp(0.0, 1.0);
                    t * t * (3.0 - 2.0 * t)
                }
                _ if a[1] == a[2] => {
                    *zero = true;
                    f64::NAN
                }
                _ => blend(a[3], a[4], (a[0] - a[1]) / (a[2] - a[1])),
            }
        }
    }
}

#[test]
fn random_expressions_stay_inside_their_intervals() {
    let attrs: HashMap<String, Iv> = ATTRS.iter().map(|&(n, lo, hi)| (n.to_string(), Iv::new(lo, hi))).collect();
    let mut r = Rng::new(0x5eed);
    for case in 0..20_000 {
        let e = make(&mut r, 1 + case % 4);
        let src = format!("return {};", print(&e));
        let a = analyze(&parse(&src).unwrap(), &attrs);
        let range = a.value.range();
        assert!(!range.lo.is_nan() && !range.hi.is_nan(), "{src}");
        for _ in 0..60 {
            // the ends of each range and whole numbers more often than chance would give them
            let at: Vec<f64> = ATTRS
                .iter()
                .map(|&(_, lo, hi)| match r.below(5) {
                    0 => lo,
                    1 => hi,
                    2 => (lo + r.below((hi - lo) as usize + 1) as f64).min(hi),
                    _ => lo + (hi - lo) * (r.below(1_000_001) as f64 / 1e6),
                })
                .collect();
            let (mut zero, mut edge) = (false, false);
            let v = value(&e, &at, r.chance(2), &mut zero, &mut edge);
            assert!(!zero || a.notes.contains(&Note::DivideByZero), "{src} divides by zero at {at:?}, unnoted");
            assert!(zero || !v.is_nan() || a.notes.contains(&Note::NotANumber), "{src} is not a number at {at:?}, unnoted");
            let slack = 1e-9 * (1.0 + v.abs());
            assert!(edge || v.is_nan() || v.is_infinite() || (v >= range.lo - slack && v <= range.hi + slack), "{src} is {v} at {at:?}, outside {range}");
        }
    }
}

#[test]
fn a_swizzle_letter_that_names_no_component_is_refused() {
    for src in ["return $A.q;", "return $A.foo;", "return $A.xyq;", "return $A.y.q;"] {
        assert!(parse(src).is_err(), "{src}");
    }
    assert!(parse("return $A.q;").is_err_and(|e| e.contains("'q'")));
    assert!(parse("return $A.xyzw + $A.rgba;").is_ok());
}

#[test]
fn a_component_past_a_vectors_width_is_not_taken_for_its_last_one() {
    assert_eq!(run("return float2(1, 2).z;").0, Iv::new(0.0, 2.0));
    assert_eq!(run("return float2(1, 2).y;").0, Iv::pt(2.0));
    assert_eq!(run("return $AmmoPercent.z;").0, Iv::new(0.0, 1.0), "a scalar is every component");
}

#[test]
fn a_function_given_the_wrong_number_of_arguments_is_an_error_naming_it() {
    for (src, name) in [("min(5)", "min"), ("sin()", "sin"), ("sin(1,2,3)", "sin"), ("float2(1,2,3)", "float2"), ("float4(1)", "float4"), ("time(1)", "time"), ("clamp(1,0)", "clamp"), ("RemapVal(1,2,3,4)", "RemapVal"), ("1 + lerp(1,2,abs(1,2))", "abs")] {
        let e = parse(&format!("return {src};")).err().unwrap_or_else(|| panic!("{src} read"));
        assert!(e.starts_with(&format!("{name}() expects ")) && e.contains("found"), "{src}: {e}");
    }
    assert!(parse("return nosuch(1,2,3,4,5,6);").is_ok(), "a function not known here is a note, not a count to check");
}

#[test]
fn a_quotient_of_two_overflowed_values_is_not_nothing() {
    assert_eq!(run(&"return (HUGE+HUGE)/(HUGE+HUGE);".replace("HUGE", &huge())).0, Iv::ALL);
}
