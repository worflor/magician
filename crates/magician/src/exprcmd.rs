//! `magician expr`: what a material's expressions give, over every value their inputs can have.
//!
//! One expression typed on the command line, or every one of a material: a source, a compiled file, one in a pak or
//! the game's own. A compiled expression is read back first (`resource::expression`).

use crate::jsonout::{arr, num, Obj};
use crate::{cli, flag, flags, positional, R};
use expr::{Analysis, Iv, Note};
use std::process::ExitCode;

/// The names without a `$` that the game's own code sets on its materials: every one a material of build 6965 reads
/// and nothing in it gives.
const GAMES_OWN: [&str; 12] = [
    "alpha_ref",
    "DepthBiasAmount",
    "fac",
    "FadeOutOpacity",
    "fontTexture",
    "fullbright",
    "heroTexture",
    "inWorldRankTexture",
    "OverrideColor",
    "OverrideColorFactor",
    "SelfIllumScale",
    "uiTexture",
];

/// What a note means for whoever wrote the expression, and whether it is a mistake in it.
pub fn said(n: &Note) -> (String, bool) {
    match n {
        Note::DivideByZero => ("divide by zero possible".into(), true),
        Note::NotANumber => ("not-a-number possible: the root, the logarithm or the power of a value that can be too low for it (max(.001, x) keeps it out)".into(), true),
        Note::UnknownFunction(f) => (format!("unknown function {f}: the game's compiler refuses it"), true),
        Note::Unassigned(x) if GAMES_OWN.iter().any(|g| g.eq_ignore_ascii_case(x)) => (format!("reads {x}, which the game sets on materials of its own"), false),
        Note::Unassigned(x) => (format!("nothing above gives {x}, so the compiler makes an input of it, which the game doesn't set (a local's name misspelt?)"), true),
        Note::UnknownAttr(x) => (format!("unknown input ${x} (assumed unbounded; give --attr {x}=lo:hi)"), false),
        Note::Random => ("random() per frame".into(), false),
        Note::UsesTime => ("time()".into(), false),
    }
}

/// The expression as the compiler keeps it, so two that differ only in brackets, spaces or a local's name are the same
/// text; one that doesn't parse is itself.
pub fn plain(text: &str) -> String {
    expr::parse(text).map(|p| p.to_string()).unwrap_or_else(|_| text.to_string())
}

/// `[lo, hi]`, with null for an end there is none of.
fn range(r: Iv) -> String {
    arr([r.lo, r.hi].into_iter().map(|x| if x.is_finite() { num(x) } else { "null".into() }))
}

pub fn run(args: &[String]) -> R {
    let mut attrs = expr::default_attrs();
    for v in flags(args, "--attr") {
        let (k, r) = v.split_once('=').ok_or("--attr name=lo:hi")?;
        let (lo, hi) = r.split_once(':').ok_or("--attr name=lo:hi")?;
        let end = |s: &str| s.parse::<f64>().map_err(|_| format!("--attr {v}: {s} is no number"));
        attrs.insert(k.trim_start_matches('$').to_string(), Iv::new(end(lo)?, end(hi)?));
    }
    let mut caps: Vec<(String, f64)> = Vec::new();
    for v in flags(args, "--cap") {
        let (k, m) = v.split_once('=').ok_or("--cap PARAM=max")?;
        caps.push((k.to_string(), m.parse().map_err(|_| format!("--cap {v}: {m} is no number"))?));
    }
    let (from, items) = match flag(args, "--vmat") {
        Some(f) => crate::materialcmd::expressions(&f, args)?,
        None => (String::new(), vec![("expr".into(), positional(args).first().ok_or("expr \"<expression>\", or expr --vmat <material>")?.to_string())]),
    };
    let (mut bad, mut rows) = (0, Vec::new());
    for (param, src) in &items {
        let o = Obj::new().str("name", param).str("expression", src);
        let a: Analysis = match expr::parse(src) {
            Err(e) => {
                bad += 1;
                say!("{param}: does not read: {e}");
                rows.push(o.str("verdict", "error").str("error", &e).build());
                continue;
            }
            Ok(p) => expr::analyze(&p, &attrs),
        };
        let r = a.value.range();
        let over = caps.iter().find(|(p, max)| p == param && r.hi > *max);
        let notes: Vec<(String, bool)> = a.notes.iter().map(said).collect();
        let verdict = if over.is_some() { "exceeds cap" } else if r.bounded() { "bounded" } else { "unbounded" };
        let wrong = notes.iter().filter(|n| n.1).count() + usize::from(verdict != "bounded");
        bad += wrong;
        say!("{param}: {}  range {r}  cost {} ops  [{}]", a.value, a.cost, verdict.to_uppercase());
        for (n, _) in &notes {
            say!("    - {n}");
        }
        let words = |mistake: bool| notes.iter().filter(|n| n.1 == mistake).map(|n| n.0.clone()).collect::<Vec<_>>();
        rows.push(
            o.str("verdict", verdict)
                .raw("range", range(r))
                .raw("components", arr(a.value.0.iter().map(|i| range(*i))))
                .int("cost", a.cost as i64)
                .strs("inputs", &a.attrs)
                .strs("wrong", &words(true))
                .strs("notes", &words(false))
                .build(),
        );
    }
    if items.is_empty() {
        say!("{from}: no expression in it");
    }
    if crate::json_mode() {
        outln!("{}", Obj::new().str("schema", "magician.expr/1").str("from", &from).int("wrong", bad as i64).raw("expressions", arr(rows)).build());
    }
    Ok(if bad > 0 { ExitCode::from(cli::BROKEN) } else { ExitCode::SUCCESS })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_misspelt_local_is_a_mistake_and_the_games_own_input_is_not() {
        assert!(said(&Note::Unassigned("glwo".into())).1);
        assert!(!said(&Note::Unassigned("uitexture".into())).1);
    }

    #[test]
    fn the_same_expression_written_two_ways_is_the_same() {
        assert_eq!(plain("glow = ($Ent_Age * 2.0);\\nreturn (glow) + 0.5;"), plain("v0 = $ent_age*2;\nreturn v0+.5;"));
        assert_ne!(plain("return $ent_age*2;"), plain("return $ent_age*3;"));
        assert_eq!(plain("return ("), "return (", "what doesn't parse is compared as it is");
    }
}
