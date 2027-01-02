//! `gameinfo.gi` read against the build's stock file, for `magician doctor`: the SearchPaths block line by line, and
//! the sections a config must not change.
//!
//! Every update or "verify files" puts the stock file back and drops the addons mount; other managers and old guides
//! paste whole SearchPaths blocks from earlier builds (City Never Sleeps renamed `Game_Language` to `Game_UILanguage`, so
//! a pasted block half-works), and "performance" configs edit sections the game checks before matchmaking (Engine2,
//! MaterialSystem2, NetworkSystem, Particles, RenderSystem, SceneSystem, WorldRenderer: `Unable to enter matchmaking
//! while any party member is running Tools-mode, or has unsupported changes`, on one community page, UNVERIFIED here).
//! The stock file is the backup `install` keeps of each build's file before its first edit.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::Path;

/// A KeyValues node: a key with a value or a block of nodes.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Leaf(String, String),
    Block(String, Vec<Node>),
}

impl Node {
    pub fn key(&self) -> &str {
        match self {
            Node::Leaf(k, _) | Node::Block(k, _) => k,
        }
    }
    /// The node as one line of text with no comments or layout, keys as written: what two files share or not.
    pub fn canonical(&self) -> String {
        match self {
            Node::Leaf(k, v) => format!("{k} {v:?}"),
            Node::Block(k, c) => format!("{k} {{ {} }}", c.iter().map(Node::canonical).collect::<Vec<_>>().join(" ")),
        }
    }
}

/// The sections whose change the community reports keeps a player out of matchmaking.
pub const RESTRICTED: &[&str] = &["Engine2", "MaterialSystem2", "NetworkSystem", "Particles", "RenderSystem", "SceneSystem", "WorldRenderer"];

/// A token of a KeyValues text: a brace, or a word with where it stands (without its quotes).
#[derive(Debug, Clone, PartialEq)]
enum Token {
    Open,
    Close,
    Word(Range<usize>),
}

/// The tokens of a KeyValues text: `//` comments, quoted or bare words, `{` `}` blocks.
fn tokens(b: &[u8]) -> (Vec<Token>, Vec<String>) {
    let mut toks = Vec::new();
    let mut errors = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    while i < b.len() {
        match b[i] {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' => {
                let start_line = line;
                let start = i + 1;
                i += 1;
                let mut closed = false;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
                if i < b.len() {
                    closed = true;
                } else {
                    errors.push(format!("unclosed quote starting at line {start_line}"));
                }
                toks.push(Token::Word(start..i));
                if closed {
                    i += 1;
                }
            }
            c @ (b'{' | b'}') => {
                toks.push(if c == b'{' { Token::Open } else { Token::Close });
                i += 1;
            }
            c if c.is_ascii_whitespace() => i += 1,
            _ => {
                let start = i;
                // a bare token ends at white space, a brace, a quote or a comment
                let ends = |i: usize| i >= b.len() || b[i].is_ascii_whitespace() || matches!(b[i], b'{' | b'}' | b'"') || (b[i] == b'/' && b.get(i + 1) == Some(&b'/'));
                while !ends(i) {
                    i += 1;
                }
                toks.push(Token::Word(start..i));
            }
        }
    }
    (toks, errors)
}

/// The nodes of a KeyValues text (a conditional `[$X]` after a value is kept with it). A text that does not close its
/// blocks is read as far as it goes.
pub fn parse(text: &str) -> Vec<Node> {
    parse_checked(text).0
}

/// The same as [`parse`], also reporting unclosed quotes and unbalanced braces.
pub fn parse_checked(text: &str) -> (Vec<Node>, Vec<String>) {
    let (toks, mut errors) = tokens(text.as_bytes());
    let mut depth = 0isize;
    let mut bad_close = 0usize;
    for tok in &toks {
        match tok {
            Token::Open => depth += 1,
            Token::Close => {
                if depth == 0 {
                    bad_close += 1;
                } else {
                    depth -= 1;
                }
            }
            Token::Word(_) => {}
        }
    }
    if bad_close > 0 {
        errors.push(format!("{bad_close} unexpected closing brace(s) '}}'"));
    }
    if depth > 0 {
        errors.push(format!("{depth} unclosed brace(s) '{{'"));
    }
    (nodes(text, &toks, &mut 0, 0), errors)
}

/// Where the value of `key` stands in the first block called `block`, however deep that is.
pub fn value_at(text: &[u8], block: &str, key: &str) -> Option<Range<usize>> {
    let t = tokens(text).0;
    let is = |r: &Range<usize>, name: &str| text[r.clone()].eq_ignore_ascii_case(name.as_bytes());
    let named = |w: &[Token]| matches!(w, [Token::Word(r), Token::Open] if is(r, block));
    let mut at = t.windows(2).position(named)? + 2;
    let mut depth = 0;
    loop {
        match (t.get(at)?, t.get(at + 1)) {
            (Token::Open, _) => depth += 1,
            (Token::Close, _) if depth == 0 => return None,
            (Token::Close, _) => depth -= 1,
            (Token::Word(k), Some(Token::Word(v))) => {
                if depth == 0 && is(k, key) {
                    return Some(v.clone());
                }
                at += 1;
            }
            (Token::Word(_), _) => {}
        }
        at += 1;
    }
}

fn nodes(text: &str, t: &[Token], at: &mut usize, depth: usize) -> Vec<Node> {
    let word = |r: &Range<usize>| text.get(r.clone()).unwrap_or("").to_string();
    let mut out = Vec::new();
    // the game's own nests a few deep; a file that nests without end is read no further
    if depth == 64 {
        *at = t.len();
    }
    while *at < t.len() {
        let tok = &t[*at];
        *at += 1;
        let key = match tok {
            Token::Close => return out,
            Token::Open => {
                // a block with no key: read through it
                out.extend(nodes(text, t, at, depth + 1));
                continue;
            }
            Token::Word(r) => word(r),
        };
        match t.get(*at) {
            Some(Token::Open) => {
                *at += 1;
                out.push(Node::Block(key, nodes(text, t, at, depth + 1)));
            }
            Some(Token::Word(v)) => {
                *at += 1;
                out.push(Node::Leaf(key, word(v)));
            }
            _ => out.push(Node::Leaf(key, String::new())),
        }
    }
    out
}

/// The sections of the file's root block (`GameInfo { ... }`), by key.
fn sections(text: &str) -> Vec<Node> {
    parse(text).into_iter().find_map(|n| match n {
        Node::Block(k, c) if k.eq_ignore_ascii_case("GameInfo") => Some(c),
        _ => None,
    }).unwrap_or_default()
}

/// The `FileSystem.SearchPaths` entries of a file, as (key, value).
pub fn search_paths(text: &str) -> Vec<(String, String)> {
    let find = |list: &[Node], key: &str| list.iter().find_map(|n| match n {
        Node::Block(k, c) if k.eq_ignore_ascii_case(key) => Some(c.clone()),
        _ => None,
    });
    find(&sections(text), "FileSystem").and_then(|fs| find(&fs, "SearchPaths")).unwrap_or_default().into_iter().filter_map(|n| match n {
        Node::Leaf(k, v) => Some((k, v)),
        _ => None,
    }).collect()
}

/// Direct leaf `(name, value)` entries in `GameInfo.ConVars` in file order (preserving duplicates; nested blocks
/// such as `rate { min default max }` are excluded).
pub fn convars(text: &str) -> Vec<(String, String)> {
    sections(text)
        .into_iter()
        .find_map(|n| match n {
            Node::Block(k, c) if k.eq_ignore_ascii_case("ConVars") => Some(c),
            _ => None,
        })
        .unwrap_or_default()
        .into_iter()
        .filter_map(|n| match n {
            Node::Leaf(k, v) => Some((k, v)),
            Node::Block(_, _) => None,
        })
        .collect()
}

/// Top-level `GameInfo` block sections present in `stock` and absent in `current`.
pub fn missing_sections(current: &str, stock: &str) -> Vec<String> {
    let have: BTreeSet<String> = sections(current).into_iter().filter_map(|n| match n {
        Node::Block(k, _) => Some(k.to_ascii_lowercase()),
        Node::Leaf(_, _) => None,
    }).collect();
    let mut out: Vec<String> = sections(stock).into_iter().filter_map(|n| match n {
        Node::Block(k, _) if !have.contains(&k.to_ascii_lowercase()) => Some(k),
        _ => None,
    }).collect();
    out.sort();
    out.dedup();
    out
}

/// Boot-path entries (`Mod citadel`, `Write citadel`) missing when a custom `Game <dir>` precedes `Game citadel`.
/// Stock `gameinfo.gi` omits `Mod`/`Write`, so the engine derives `MOD` and `DEFAULT_WRITE_PATH` from the first
/// `Game` entry; placing another folder before `Game citadel` without them breaks `user_keys_default` at launch.
pub fn missing_boot_paths(text: &str) -> Vec<&'static str> {
    let entries = search_paths(text);
    let Some(cit_idx) = entries.iter().position(|(k, v)| k.eq_ignore_ascii_case("game") && v.eq_ignore_ascii_case("citadel")) else {
        return Vec::new();
    };
    let has_custom_before = entries[..cit_idx].iter().any(|(k, v)| {
        let vl = v.to_ascii_lowercase();
        k.eq_ignore_ascii_case("game") && vl != "citadel" && vl != "core" && !vl.starts_with("citadel_") && !vl.starts_with("core_")
    });
    if !has_custom_before {
        return Vec::new();
    }
    let mut missing = Vec::new();
    if !entries.iter().any(|(k, v)| k.eq_ignore_ascii_case("mod") && v.eq_ignore_ascii_case("citadel")) {
        missing.push("Mod citadel");
    }
    if !entries.iter().any(|(k, v)| k.eq_ignore_ascii_case("write") && v.eq_ignore_ascii_case("citadel")) {
        missing.push("Write citadel");
    }
    missing
}

/// The `GameInfo.PGIVersion` schema hash when present.
pub fn pgi_version(text: &str) -> Option<String> {
    sections(text).into_iter().find_map(|n| match n {
        Node::Leaf(k, v) if k.eq_ignore_ascii_case("PGIVersion") => Some(v),
        _ => None,
    })
}

/// Diffs in nested `GameInfo.ConVars` blocks (such as `rate { min default max }`) against `stock`.
/// Returns `(block.key, current_value_or_missing, stock_value)`.
pub fn nested_convar_diffs(current: &str, stock: &str) -> Vec<(String, String, String)> {
    let blocks = |text: &str| -> BTreeMap<String, BTreeMap<String, (String, String)>> {
        let mut out: BTreeMap<String, BTreeMap<String, (String, String)>> = BTreeMap::new();
        let Some(Node::Block(_, children)) = sections(text).into_iter().find(|n| matches!(n, Node::Block(k, _) if k.eq_ignore_ascii_case("ConVars"))) else {
            return out;
        };
        for child in children {
            if let Node::Block(bk, leaves) = child {
                let bmap = out.entry(bk.to_ascii_lowercase()).or_default();
                for leaf in leaves {
                    if let Node::Leaf(lk, lv) = leaf {
                        bmap.insert(lk.to_ascii_lowercase(), (format!("{bk}.{lk}"), lv));
                    }
                }
            }
        }
        out
    };
    let (cur, st) = (blocks(current), blocks(stock));
    let mut diffs = Vec::new();
    for (bk, s_leaves) in st {
        let c_leaves = cur.get(&bk);
        for (lk, (orig, sval)) in s_leaves {
            match c_leaves.and_then(|m| m.get(&lk)) {
                Some((_, cval)) if convar_eq(cval, &sval) => {}
                Some((_, cval)) => diffs.push((orig, cval.clone(), sval)),
                None => diffs.push((orig, "<missing>".into(), sval)),
            }
        }
    }
    diffs
}

/// Engine-reported metadata for one ConVar (`reference/<build>/convars.tsv`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ConVarSpec {
    pub default: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub cannot_override: bool,
}

/// Load `reference/<build>/convars.tsv` (`# magician convars build=<B>` header; `name\tdefault\tmin\tmax\tflags`).
pub fn load_convar_specs(path: &Path) -> Option<HashMap<String, ConVarSpec>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut out = HashMap::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut parts = t.split('\t');
        let Some(name) = parts.next() else { continue };
        let default = parts.next().filter(|s| !s.is_empty()).map(str::to_string);
        let min = parts.next().and_then(|s| s.parse::<f64>().ok());
        let max = parts.next().and_then(|s| s.parse::<f64>().ok());
        let flags = parts.next().unwrap_or("");
        let cannot_override = flags.to_ascii_lowercase().contains("gameinfo_cannot_override");
        out.insert(name.to_ascii_lowercase(), ConVarSpec { default, min, max, cannot_override });
    }
    (!out.is_empty()).then_some(out)
}

/// Result of auditing a `gameinfo.gi`'s `ConVars` section.
#[derive(Debug, Default, PartialEq)]
pub struct ConVarAudit {
    pub total: usize,
    /// ConVars repeated with the same value across every occurrence.
    pub duplicates: Vec<(String, Vec<String>)>,
    /// ConVars repeated with differing values (only the last or engine-chosen value takes effect).
    pub conflicting: Vec<(String, Vec<String>)>,
    /// ConVars absent from the build's DLL string tables (or `convars.tsv`), with an optional nearest match (`<= 2` edits).
    pub unknown: Vec<(String, Option<String>)>,
    /// ConVars marked `gameinfo_cannot_override` in `convars.tsv` (ignored by the engine when placed in `gameinfo.gi`).
    pub locked: Vec<String>,
    /// Numeric ConVars outside `[min, max]` declared in `convars.tsv`: `(name, value, min, max)`.
    pub out_of_range: Vec<(String, f64, Option<f64>, Option<f64>)>,
}

/// Exact word-boundary ASCII identifiers collected from the installed build's DLLs (`bin/win64` and `citadel/bin/win64`).
pub fn live_convars(game: &Path) -> Option<HashSet<String>> {
    let mut out = HashSet::new();
    let mut read_any = false;
    for dir in [game.join("bin").join("win64"), game.join("citadel").join("bin").join("win64")] {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll")) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            read_any = true;
            let mut i = 0usize;
            while i < bytes.len() {
                let b = bytes[i];
                if b.is_ascii_alphabetic() || b == b'_' {
                    let start = i;
                    i += 1;
                    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                        i += 1;
                    }
                    let len = i - start;
                    if (3..=96).contains(&len) {
                        if let Ok(s) = std::str::from_utf8(&bytes[start..i]) {
                            out.insert(s.to_ascii_lowercase());
                        }
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
    read_any.then_some(out)
}

fn edit_distance(a: &str, b: &str, cap: usize) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len().abs_diff(b.len()) > cap {
        return cap + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(!ca.eq_ignore_ascii_case(cb));
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        if cur.iter().min().is_some_and(|m| *m > cap) {
            return cap + 1;
        }
        prev = cur;
    }
    prev[b.len()]
}

fn nearest_convar(name: &str, known: &HashSet<String>) -> Option<String> {
    let probe = name.trim_start_matches('/').to_ascii_lowercase();
    if probe.len() < 4 {
        return None;
    }
    known
        .iter()
        .filter(|k| k.len().abs_diff(probe.len()) <= 2 && k.as_str() != probe)
        .map(|k| (edit_distance(&probe, k, 2), k))
        .filter(|(d, _)| *d <= 2)
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)))
        .map(|(_, k)| k.clone())
}

fn convar_eq(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let norm = |s: &str| match s.to_ascii_lowercase().as_str() {
        "0" | "false" => Some(false),
        "1" | "true" => Some(true),
        _ => None,
    };
    matches!((norm(a), norm(b)), (Some(x), Some(y)) if x == y)
}

fn convar_list_eq(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| convar_eq(x, y))
}

/// Audit a `gameinfo.gi`'s `ConVars` block for duplicates, conflicting values, and ConVars missing from `known`.
/// When `stock` is given, ConVars already present in the stock file are treated as known (Valve keeps some tools-only
/// or stripped ConVars in stock `gameinfo.gi`), and duplicates inherited verbatim from stock are not reported.
#[cfg(test)]
pub fn audit_convars(text: &str, known: Option<&HashSet<String>>, stock: Option<&str>) -> ConVarAudit {
    audit_convars_with_specs(text, known, None, stock)
}

/// Same as [`audit_convars`], also checking `gameinfo_cannot_override` flags and numeric `[min, max]` bounds when
/// `specs` (`reference/<build>/convars.tsv`) is available.
pub fn audit_convars_with_specs(
    text: &str,
    known: Option<&HashSet<String>>,
    specs: Option<&HashMap<String, ConVarSpec>>,
    stock: Option<&str>,
) -> ConVarAudit {
    let mut stock_by_key: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Some(st) = stock {
        for (k, v) in convars(st) {
            stock_by_key.entry(k.to_ascii_lowercase()).or_default().push(v);
        }
    }
    let spec_keys: Option<HashSet<String>> = specs.map(|sp| sp.keys().cloned().collect());
    let list = convars(text);
    let total = list.len();
    let mut by_key: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for (k, v) in list {
        let entry = by_key.entry(k.to_ascii_lowercase()).or_insert_with(|| (k, Vec::new()));
        entry.1.push(v);
    }
    let mut audit = ConVarAudit { total, ..ConVarAudit::default() };
    for (low, (orig, vals)) in by_key {
        let stock_vals = stock_by_key.get(&low);
        if vals.len() > 1 {
            let inherited = stock_vals.is_some_and(|sv| convar_list_eq(&vals, sv));
            if !inherited {
                if vals.iter().all(|v| convar_eq(&vals[0], v)) {
                    audit.duplicates.push((orig.clone(), vals.clone()));
                } else {
                    audit.conflicting.push((orig.clone(), vals.clone()));
                }
            }
        }
        let known_set = spec_keys.as_ref().or(known);
        if let Some(ks) = known_set {
            if !ks.contains(&low) && stock_vals.is_none() {
                audit.unknown.push((orig.clone(), nearest_convar(&low, ks)));
            }
        }
        if let Some(spec) = specs.and_then(|sp| sp.get(&low)) {
            let same_as_stock = stock_vals.is_some_and(|sv| convar_list_eq(&vals, sv));
            if spec.cannot_override && !same_as_stock {
                audit.locked.push(orig.clone());
            }
            if !same_as_stock {
                if let Some(v) = vals.last().and_then(|s| s.parse::<f64>().ok()) {
                    let below = spec.min.is_some_and(|lo| v < lo);
                    let above = spec.max.is_some_and(|hi| v > hi);
                    if below || above {
                        audit.out_of_range.push((orig, v, spec.min, spec.max));
                    }
                }
            }
        }
    }
    audit
}

/// What a `gameinfo.gi` changes against the stock file of its build.
#[derive(Debug, Default, PartialEq)]
pub struct Diff {
    /// Stock SearchPaths entries the file lacks (`key value`).
    pub missing: Vec<String>,
    /// Entries the file adds that are not Magician's addons mount (another manager's, or a pasted block's).
    pub added: Vec<String>,
    /// The stock entries the file does have, when it has them in another order.
    pub reordered: bool,
    /// Restricted sections that differ from the stock file's, or that the stock file has not.
    pub restricted: Vec<String>,
}

/// The entries `install` writes: the addons mount, and the `Mod` and `Write` roots kept on `citadel` when it is first.
fn magicians(k: &str, v: &str) -> bool {
    (k.eq_ignore_ascii_case("Game") && v.eq_ignore_ascii_case("citadel/addons")) || ((k.eq_ignore_ascii_case("Mod") || k.eq_ignore_ascii_case("Write")) && v.eq_ignore_ascii_case("citadel"))
}

/// `current` against `stock`.
pub fn diff(current: &str, stock: &str) -> Diff {
    let line = |(k, v): &(String, String)| format!("{k} {v}");
    let same = |a: &(String, String), b: &(String, String)| a.0.eq_ignore_ascii_case(&b.0) && a.1.eq_ignore_ascii_case(&b.1);
    let (cur, st) = (search_paths(current), search_paths(stock));
    let order = |of: &[(String, String)]| {
        let mut out: Vec<usize> = of.iter().filter_map(|x| st.iter().position(|s| same(x, s))).collect();
        let mut met = std::collections::BTreeSet::new();
        out.retain(|i| met.insert(*i));
        out
    };
    let reordered = !order(&cur).is_sorted();
    let missing = st.iter().filter(|s| !cur.iter().any(|c| same(c, s))).map(line).collect();
    let added = cur.iter().filter(|c| !st.iter().any(|s| same(c, s)) && !magicians(&c.0, &c.1)).map(line).collect();
    let (cs, ss) = (sections(current), sections(stock));
    let restricted = RESTRICTED
        .iter()
        .filter(|r| {
            let of = |list: &[Node]| list.iter().filter(|n| n.key().eq_ignore_ascii_case(r)).map(Node::canonical).collect::<Vec<_>>();
            of(&cs) != of(&ss)
        })
        .map(|r| r.to_string())
        .collect();
    Diff { missing, added, reordered, restricted }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\t// localized images\n\t\t\tGame_UILanguage\t\tcitadel_*LANGUAGE*\n\t\t\tGame_LowViolence\tcitadel_lv\n\t\t\tGame\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcore\n\t\t}\n\t}\n\tRenderSystem\n\t{\n\t\tVulkanUseSecondaryCommandBuffers 1\n\t}\n\tEngine2\n\t{\n\t\tHasModAppSystems 1 // a comment\n\t}\n}\n";

    #[test]
    fn the_stock_file_against_itself_and_with_magician_s_mount() {
        assert_eq!(diff(STOCK, STOCK), Diff::default());
        let mounted = STOCK.replace("\t\t\tGame\t\t\t\tcitadel\n", "\t\t\tMod\t\t\t\tcitadel\n\t\t\tWrite\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel/addons\n\t\t\tGame\t\t\t\tcitadel\n");
        assert_eq!(diff(&mounted, STOCK), Diff::default(), "Magician's own mount is no change");
        // comments and layout are not changes
        assert_eq!(diff(&STOCK.replace("HasModAppSystems 1 // a comment", "\"HasModAppSystems\"   \"1\""), STOCK), Diff::default());
    }

    #[test]
    fn a_block_pasted_from_an_older_build_and_a_performance_config() {
        // City Never Sleeps renamed Game_Language to Game_UILanguage: an older guide's block lacks the new line
        let pasted = STOCK.replace("Game_UILanguage\t\tcitadel_*LANGUAGE*", "Game_Language\t\tcitadel_*LANGUAGE*");
        let d = diff(&pasted, STOCK);
        assert_eq!(d.missing, vec!["Game_UILanguage citadel_*LANGUAGE*"]);
        assert_eq!(d.added, vec!["Game_Language citadel_*LANGUAGE*"]);
        assert!(d.restricted.is_empty());
        // a config that changes a restricted section, or adds one the stock file has not
        let tuned = STOCK.replace("VulkanUseSecondaryCommandBuffers 1", "VulkanUseSecondaryCommandBuffers 0").replace("\tEngine2\n", "\tParticles\n\t{\n\t\tMaxParticles 64\n\t}\n\tEngine2\n");
        assert_eq!(diff(&tuned, STOCK).restricted, vec!["Particles", "RenderSystem"]);
    }

    #[test]
    fn search_paths_are_read_from_the_file_system_block() {
        assert_eq!(search_paths(STOCK).len(), 4);
        assert_eq!(search_paths(STOCK)[0], ("Game_UILanguage".to_string(), "citadel_*LANGUAGE*".to_string()));
        assert!(search_paths("not keyvalues {").is_empty());
    }

    #[test]
    fn the_first_path_wins_so_their_order_is_a_change() {
        let core_first = STOCK.replace("\t\t\tGame\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcore\n", "\t\t\tGame\t\t\t\tcore\n\t\t\tGame\t\t\t\tcitadel\n");
        assert_eq!(diff(&core_first, STOCK), Diff { reordered: true, ..Diff::default() });
        // one entry twice is met where it first stands
        let twice = STOCK.replace("\t\t\tGame\t\t\t\tcore\n", "\t\t\tGame\t\t\t\tcore\n\t\t\tGame\t\t\t\tcitadel\n");
        assert_eq!(diff(&twice, STOCK), Diff::default());
    }

    #[test]
    fn a_value_is_found_by_its_block_and_key() {
        let of = |text: &str| value_at(text.as_bytes(), "ModelDoc", "features").map(|r| text[r].to_string());
        assert_eq!(of("GameInfo { ModelDoc { \"features\" \"a;b\" // \"c\"\n } }").as_deref(), Some("a;b"));
        assert_eq!(of("// ModelDoc { features no }\nModelDoc\n{\n\tmore { features inner }\n\tfeatures a;b\n}").as_deref(), Some("a;b"));
        assert_eq!(of("\"title\" \"ModelDoc\" modeldoc { \"other\" \"features\" Features \"\" }").as_deref(), Some(""));
        for none in ["", "ModelDoc", "ModelDoc { features", "ModelDoc { } features a", "ModelDoc { features { a b } }"] {
            assert_eq!(of(none), None, "{none}");
        }
    }

    #[test]
    fn audits_convars_syntax_and_missing_sections() {
        let bad = "\"GameInfo\" { ConVars { \"a\" \"1\" \"a\" \"2\" \"b\" \"0\" \"b\" \"0\" \"c\" \"1\" \"c\" \"true\" \"d\" \"0\" \"d\" \"0\" \"e\" \"1\" \"rate\" { \"min\" \"1\" } \"/typo_var\" \"1\" } ";
        let (_, errs) = parse_checked(bad);
        assert!(errs.iter().any(|e| e.contains("unclosed brace")), "{errs:?}");
        let known: HashSet<String> = ["a", "b", "c", "d", "good_var"].into_iter().map(String::from).collect();
        let stock = "\"GameInfo\" { Physics { } ConVars { \"d\" \"0\" \"d\" \"0\" \"e\" \"1\" } }";
        let au = audit_convars(bad, Some(&known), Some(stock));
        assert_eq!(au.total, 10, "nested rate block excluded");
        assert_eq!(au.conflicting.len(), 1);
        assert_eq!(au.conflicting[0].0, "a");
        let dup_names: Vec<&str> = au.duplicates.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(dup_names, vec!["b", "c"], "bool-equivalent duplicate grouped; stock-inherited 'd' skipped");
        assert_eq!(au.unknown.len(), 1, "stock-inherited 'e' skipped");
        assert_eq!(au.unknown[0].0, "/typo_var");
        assert_eq!(missing_sections(bad, stock), vec!["Physics"]);
    }

    #[test]
    fn catches_missing_boot_paths_pgi_version_nested_rate_and_convar_specs() {
        let stock = "\"GameInfo\" { PGIVersion \"AAA\" FileSystem { SearchPaths { Game citadel Game core } } ConVars { \"rate\" { \"min\" \"133120\" \"default\" \"786432\" } \"fov\" \"90\" } }";
        let bad = "\"GameInfo\" { PGIVersion \"BBB\" FileSystem { SearchPaths { Game citadel/addons Game citadel Game core } } ConVars { \"rate\" { \"min\" \"98304\" } \"fov\" \"100\" \"locked\" \"0\" } }";
        assert_eq!(missing_boot_paths(bad), vec!["Mod citadel", "Write citadel"]);
        assert!(missing_boot_paths(stock).is_empty());
        let fixed = bad.replace("Game citadel Game core", "Mod citadel Write citadel Game citadel Game core");
        assert!(missing_boot_paths(&fixed).is_empty());
        assert_eq!(pgi_version(stock).as_deref(), Some("AAA"));
        assert_eq!(pgi_version(bad).as_deref(), Some("BBB"));
        assert_eq!(
            nested_convar_diffs(bad, stock),
            vec![
                ("rate.default".into(), "<missing>".into(), "786432".into()),
                ("rate.min".into(), "98304".into(), "133120".into()),
            ]
        );
        let mut specs = HashMap::new();
        specs.insert("fov".into(), ConVarSpec { default: Some("90".into()), min: Some(75.0), max: Some(90.0), cannot_override: false });
        specs.insert("locked".into(), ConVarSpec { default: Some("1".into()), min: None, max: None, cannot_override: true });
        let au = audit_convars_with_specs(bad, None, Some(&specs), Some(stock));
        assert_eq!(au.locked, vec!["locked"]);
        assert_eq!(au.out_of_range, vec![("fov".into(), 100.0, Some(75.0), Some(90.0))]);
        assert!(au.unknown.is_empty());
    }
}
