//! The DynamicParams expression parser and its interval proof on hostile text: an expression a mod ships must parse
//! or be refused, and its analysis must finish, never panic or recurse without bound. See `crates/fuzz`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

#[global_allocator]
static CAP: fuzz::Capped = fuzz::Capped;

#[test]
fn expressions() {
    let seeds = [
        "return clamp(7.25+1.15*sin(time()*6.2832*.4)+random(-.1,.1),6,10);",
        "return 1/max(.001,$AmmoPercent);",
        "float x = $Health * 2; float y = x > 1 ? 1 : x; return lerp(y, 0, 3) + frac(time()) % 2;",
        "return ((((($A))))) - -1 / exists($B) && !($C <= 3) || abs(-2) ^ pow(2, 10);",
    ];
    fuzz::run_text("expr", fuzz::DEFAULT_CASES * 4, &seeds, |t| {
        if let Ok(p) = expr::parse(t) {
            let _ = expr::analyze(&p, &expr::default_attrs());
            // what it is written as reads as the same again
            let s = p.to_string();
            match expr::parse(&s) {
                Ok(q) => assert_eq!(q.to_string(), s, "{t}"),
                Err(e) => assert!(e.contains("nested deeper") || e.contains("too large"), "{t}: {s}: {e}"),
            }
        }
    });
}

#[test]
fn compiled_expressions() {
    let bytes = |h: &str| -> Vec<u8> { (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect() };
    let inputs: Vec<String> = ["$ent_health", "$ent_age", "$luminance"].map(String::from).to_vec();
    let seeds = [
        "1914b7b257070000803f0f041000300019b92c01c407000000400f04200028000700008040022d00070000a040024d0019b92c01c4070000c040110440004800070000e040024d00070000004100",
        "1914b7b257070000803f0f0418001000070000000002230019b92c01c407000000401100",
        "1914b7b25707000000401508000900070000803f130801090009011500",
        "070000803f0700000040070000404019b92c01c40618001e5b00",
        "1f14b7b257040a0012001914b7b257021700070000803f00",
    ];
    // whatever reads is an expression, and the same one read twice
    fuzz::run("compiled expr", fuzz::DEFAULT_CASES * 4, seeds.iter().map(|h| bytes(h)).collect(), move |b| {
        if let Ok(t) = resource::expression::text(b, &inputs) {
            match expr::parse(&t) {
                Ok(p) => drop(expr::analyze(&p, &expr::default_attrs())),
                Err(e) => assert!(e.contains("nested deeper") || e.contains("too large"), "{t}: {e}"),
            }
        }
    });
}

#[test]
fn deep_nesting_is_refused_not_a_stack_overflow() {
    for n in [101usize, 1000, 100_000] {
        for src in [format!("return {}1{};", "(".repeat(n), ")".repeat(n)), format!("return {}1;", "-".repeat(n)), format!("return 1{};", "+1".repeat(n)), format!("return {}1{};", "abs(".repeat(n), ")".repeat(n))] {
            let e = expr::parse(&src).err().unwrap_or_else(|| panic!("{n} levels read"));
            assert!(e.contains("nested deeper than 100 levels"), "{e}");
        }
    }
    // what real materials do still reads
    assert!(expr::parse(&format!("return {}1{};", "(".repeat(40), ")".repeat(40))).is_ok());
    assert!(expr::parse(&format!("return 1{};", "+1".repeat(90))).is_ok());
}

#[test]
fn locals_that_build_on_each_other_are_analysed_in_linear_time() {
    // each local doubles the one before: inlining them would be 2^60 nodes
    let mut src = String::from("x0 = $Health;
");
    for i in 1..60 {
        src.push_str(&format!("x{i} = x{} + x{};
", i - 1, i - 1));
    }
    src.push_str("return x59;");
    let t = std::time::Instant::now();
    let p = expr::parse(&src).unwrap();
    let _ = expr::analyze(&p, &expr::default_attrs());
    assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
}

#[test]
fn a_dot_with_no_swizzle_is_refused() {
    // found by the fuzzer: `$A.` analysed as a value with no components
    for src in ["return 1/max(.001,$A../mmoPercent);", "return $A.;", "return ($A).+1;"] {
        assert!(expr::parse(src).err().is_some_and(|e| e.contains("no swizzle")), "{src}");
    }
    let p = expr::parse("return $Health.x + $A.xy;").unwrap();
    let _ = expr::analyze(&p, &expr::default_attrs());
}
