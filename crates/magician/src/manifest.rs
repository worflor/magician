//! What a mod's `mod.toml` gets wrong. `grade::manifest` answers for one key at a time and has nothing to say about the
//! rest of the file, so a slip (a quote left out, `heroo`, `[mdo]`) read as a key that was never written, and a command went on to
//! judge a mod that was not the one described. Every command that opens a manifest asks here first, and is refused
//! with the line and what is wrong with it.
//!
//! The whole file has to be TOML. A key or a table Magician doesn't know is the maker's own and left alone, unless it
//! is a letter or two from one it does.

use crate::cli;
use grade::toml::{self, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Text,
    List,
    /// One string or a list of them.
    Either,
    /// Builds: numbers, or numbers in quotes.
    Builds,
}
use Kind::*;

/// Every key Magician reads, by its table.
const KEYS: &[(&str, &[(&str, Kind)])] = &[
    ("mod", &[("slug", Text), ("name", Text), ("author", Text), ("hero", Text), ("kind", Text), ("addon", Text), ("owners", List), ("paks", List), ("with", List), ("scenes", List)]),
    ("target", &[("model", Text), ("skeleton", Text), ("material", Text), ("part", Text)]),
    ("proven", &[("builds", Builds), ("evidence", List)]),
    ("identity", &[("name", Text), ("voice", Text)]),
    ("rights", &[("state", Text), ("notes", Text), ("policy", Text)]),
    ("mark", &[("key", Text)]),
    ("authoring", &[("tools", List), ("inputs", List), ("steps", List), ("outputs", List), ("pins", List)]),
    ("ingame", &[("holder", Text), ("map", Text), ("pass", Either), ("quick", Either)]),
    ("fair_play", &[("notes", Text)]),
    ("regions", &[]),
];

fn wrong(kind: Kind, v: &Value) -> Option<&'static str> {
    let text = |v: &Value| matches!(v, Value::Text(_));
    let build = |v: &Value| matches!(v, Value::Text(t) | Value::Number(t) if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()));
    let all = |v: &Value, is: &dyn Fn(&Value) -> bool| matches!(v, Value::List(items) if items.iter().all(is));
    match kind {
        Text => (!text(v)).then_some("one text in quotes"),
        List => (!all(v, &text)).then_some("a list of texts, [\"a\", \"b\"]"),
        Either => (!text(v) && !all(v, &text)).then_some("a text in quotes, or a list of them"),
        Builds => (!all(v, &build)).then_some("a list of build numbers, [6965]"),
    }
}

/// What is wrong with a manifest, the first of it, as `line N: ...`.
pub fn problem(text: &str) -> Option<String> {
    let doc = toml::read(text);
    // what is not TOML comes first: a line after it may only look wrong because of it
    let (at, why) = doc.problem.clone().or_else(|| misread(text, &doc))?;
    Some(format!("line {}: {why}", toml::line(text, at)))
}

/// What reads as TOML and not as a manifest.
fn misread(text: &str, doc: &toml::Doc) -> Option<toml::Bad> {
    let mut found: Vec<toml::Bad> = Vec::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (name, at) in &doc.tables {
        if let Some(first) = seen.insert(name, *at) {
            found.push((*at, format!("[{name}] is here a second time (line {} has it too): put its keys together", toml::line(text, first))));
        }
        if !KEYS.iter().any(|(t, _)| t == name) {
            found.extend(cli::nearest(name, KEYS.iter().map(|(t, _)| *t)).map(|t| (*at, format!("[{name}] is not a table Magician reads: did you mean [{t}]?"))));
        }
    }
    let mut seen: HashMap<(&str, &str), usize> = HashMap::new();
    for e in &doc.entries {
        if let Some(first) = seen.insert((&e.table, &e.key), e.at) {
            found.push((e.at, format!("{} is set a second time (line {} sets it too)", e.key, toml::line(text, first))));
        }
        let Some((_, keys)) = KEYS.iter().find(|(t, _)| *t == e.table) else {
            let home = KEYS.iter().find(|(_, keys)| e.table.is_empty() && keys.iter().any(|(k, _)| *k == e.key));
            found.extend(home.map(|(t, _)| (e.at, format!("{} stands above every table, where nothing reads it: put it under [{t}]", e.key))));
            continue;
        };
        match keys.iter().find(|(k, _)| *k == e.key) {
            Some((_, kind)) => found.extend(wrong(*kind, &e.value).map(|want| (e.at, format!("[{}] {} is {want}", e.table, e.key)))),
            // a key beside the one it is close to is the maker's own
            None => found.extend(cli::nearest(&e.key, keys.iter().map(|(k, _)| *k)).filter(|k| doc.get(&e.table, k).is_none()).map(|k| (e.at, format!("{} is not a key of [{}] that Magician reads: did you mean {k}?", e.key, e.table)))),
        }
    }
    found.into_iter().min_by_key(|(at, _)| *at)
}

/// The manifest a `--mod` names: the file, or the one in the folder it names.
pub fn at(path: impl Into<PathBuf>) -> PathBuf {
    let path = path.into();
    if path.is_dir() { path.join(crate::modctx::MANIFEST) } else { path }
}

/// A manifest's text, when nothing is wrong with it. A byte-order mark (Notepad, PowerShell 5) is not part of it.
pub fn open(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match problem(&text) {
        Some(why) => Err(format!("{} {why}", path.display())),
        None => Ok(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_as_people_write_it_is_read() {
        for good in [
            "",
            "# only a note\n",
            "\u{feff}[mod]\nslug = \"x\"\n",
            "[mod]\r\nslug = \"x\"  # note\r\nowners = [\r\n  \"a\", # one\r\n  'b',\r\n]\r\n[proven]\r\nbuilds = [6864, \"6865\"]\r\n",
            "[ mod ]\nname = 'C#Coder \"the\" maker'\n[target]\nmodel = \"models/a.vmdl\"\nassistant = \"models/b.vmdl\"\nmaterials_dir = \"x\"\n",
            "[regions]\nhat = \"hat|crown\"\nmirror = { see = \"mirror_glass\", keep = \"dark\" }\n[notes]\nwhen = 2026-12-27\nsize = 1.5e3\non = true\nlong = \"\"\"two\nlines \\\" \"\"\"\nraw = '''a\\'''\n[[clip]]\nname = \"a\"\n[[clip]]\nname = \"b\"\n",
            "[ingame]\npass = \"lash_angles\"\nquick = [\"a\"]\n[mod]\n\"slug\" = \"x\"\n",
        ] {
            assert_eq!(problem(good), None, "{good:?}");
        }
    }

    #[test]
    fn a_slip_is_named_with_its_line() {
        for (bad, line, says) in [
            ("junk {{{\n", 1, "not a line of TOML"),
            ("this is not toml at all", 1, "not a line of TOML"),
            ("[mod]\nheroo = \"hero_lash\"\n", 2, "did you mean hero?"),
            ("[mod]\npak = [\"a.vpk\"]\n", 2, "did you mean paks?"),
            ("[mdo]\nslug = \"x\"\n", 1, "did you mean [mod]?"),
            ("# a\n[mod\nslug = \"x\"\n", 2, "closing ]"),
            ("[mod]\nslug = \"x\nhero = \"y\"\n", 2, "not closed"),
            ("[mod]\nslug = x\n", 2, "x needs quotes"),
            ("[mod]\nslug =\n", 2, "no value"),
            ("[mod]\nslug = \"x\"\nslug = \"y\"\n", 3, "second time (line 2"),
            ("[mod]\nslug = \"x\"\n[mod]\nhero = \"y\"\n", 3, "second time (line 1"),
            ("[mod]\npaks = \"a.vpk\"\n", 2, "[mod] paks is a list"),
            ("[mod]\nslug = [\"x\"]\n", 2, "[mod] slug is one text"),
            ("[mod]\npaks = [\"a\" \"b\"]\n", 2, "comma"),
            ("[mod]\npaks = [\"a\",\n\nhero = \"x\"\n", 4, "needs quotes"),
            ("[proven]\nbuilds = [6965, \"latest\"]\n", 2, "build numbers"),
            ("mod = { slug = \"x\", hero = 3 }\n", 1, "[mod] hero is one text"),
            ("[mod]\npaks = [\"a\",\n", 2, "never closed"),
            ("[mod]\naddon = \"D:\\new\\x\"\n", 2, "backslash"),
            ("[mod]\nslug = \"x\" y\n", 2, "after slug's value"),
            ("slug = \"x\"\n", 1, "put it under [mod]"),
        ] {
            let p = problem(bad).unwrap_or_else(|| panic!("nothing wrong with {bad:?}"));
            assert!(p.starts_with(&format!("line {line}: ")) && p.contains(says), "{bad:?}: {p}");
        }
    }
}
