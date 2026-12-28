//! `magician judge`: other people's mods against an organiser's rules, a folder at a time.
//!
//! Each thing in the folder is one submission: a download as it came (`.zip`, `.7z`, `.rar`), a pak, or a folder of
//! them. Each gets one of three answers, with the rule, the file, the number and the limit behind it:
//!
//! - ALLOWED: nothing in it won't load, it is inside every fair-play limit, and it meets the policy's `[accept]`.
//! - NOT ALLOWED: one of those fails.
//! - UNDECIDED: something in it could not be judged (a kind of file no rule reads, an archive that doesn't open, a
//!   check that didn't finish). It is never counted as a pass: a person has to look.
//!
//! Everything in a submission is answered for. What a player would copy into the game by hand (a loose `cfg`, an effect
//! beside the pak) is judged by nothing here, so it leaves the submission undecided; only what is there to be read or
//! looked at (`archive::is_document`) is passed by.
//!
//! What a mod says about itself is not read: no `magician.allow` in it counts, only the organiser's own `--allow FILE`.
//! Fair play is enforced here unless the policy file itself says `enforce = false`. Every submission is judged in a
//! process of its own, with a time limit, so one that breaks its check costs the others nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use grade::accept::{self, Touched};
use grade::compliance::{self, State};
use lint::report::Depth;
use lint::Severity;
use mesh::glb::Json;

use super::*;
use crate::heroes::Heroes;
use crate::jsonout::{arr, Obj};

/// Set on the process that judges one submission; its value is where it may unpack.
const ONE: &str = "MAGICIAN_JUDGE_ONE";
/// Set beside it when the caller named the submission itself: a link they typed is followed, and a mod's own working folder
/// (it has a `mod.toml`) holds its sources, which are no download.
const NAMED: &str = "MAGICIAN_JUDGE_NAMED";
/// The longest one submission may take, in seconds, unless `--timeout` says otherwise. The largest skins take one.
const TIMEOUT: u64 = 900;
/// How many are judged at once: each check uses every core for most of its run, and holds the mod in memory.
const AT_ONCE: usize = 2;
/// The most ways of installing one submission that are judged (two paks that share files are two mods).
const WAYS: usize = 16;
/// The reasons shown for one submission; `--json` and `--csv` have every one.
const SHOWN: usize = 8;
/// The longest a finding is written on the screen, before its rule, number and limit.
const LINE: usize = 420;
/// A spreadsheet's cell holds 32,767 characters.
const CELL: usize = 32_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Answer {
    Allowed,
    NotAllowed,
    Undecided,
}

impl Answer {
    fn id(self) -> &'static str {
        match self {
            Answer::Allowed => "allowed",
            Answer::NotAllowed => "not_allowed",
            Answer::Undecided => "undecided",
        }
    }
    fn words(self) -> &'static str {
        match self {
            Answer::Allowed => "ALLOWED",
            Answer::NotAllowed => "NOT ALLOWED",
            Answer::Undecided => "UNDECIDED",
        }
    }
}

/// One thing that stands between a mod and ALLOWED.
#[derive(Debug, Clone, PartialEq)]
struct Reason {
    /// `broken`, `fair_play`, `house_rule` (each refuses) or `unchecked`, `unreadable` (each leaves it undecided).
    kind: &'static str,
    rule: Option<String>,
    path: Option<String>,
    why: String,
    measures: Vec<compliance::Measure>,
    /// The policy key the limit is, and the line that sets it.
    key: Option<String>,
    set_by: Option<String>,
    /// How it was installed when this shows, when that is not the plain way.
    with: Option<String>,
}

impl Reason {
    fn undecided(kind: &'static str, path: Option<String>, why: impl Into<String>) -> Reason {
        Reason { kind, rule: None, path, why: why.into(), measures: Vec::new(), key: None, set_by: None, with: None }
    }
    /// The reason as an organiser would tell it to the player who sent the mod, for a rule that has one plain meaning.
    fn plain(&self) -> Option<String> {
        if self.kind == "broken" {
            return Some("Part of it is broken: the game won't load or play it.".into());
        }
        let measured = |name: &str| self.measures.iter().find(|m| m.name == name).map(|m| (m.value, m.limit));
        let units = |what: &str| match measured("worst_units") {
            Some((v, limit)) => format!("{what} up to {v:.1} units past what a bullet can hit, and the limit is {}.", grade::json::num(limit)),
            None => format!("{what} too far past what a bullet can hit."),
        };
        Some(match self.rule.as_deref()? {
            "M124" => {
                let from: String = match self.why.split(" view").next()? {
                    "top" => "From above".into(),
                    "below" => "From below".into(),
                    "back" => "From behind".into(),
                    "front" => "From the front".into(),
                    _ => "From the side".into(),
                };
                let (share, limit) = measured("silhouette_share_of_valves")?;
                format!("{from}, only {:.1}% of the hero's outline is left, and at least {}% has to stay.", share * 100.0, grade::json::num(limit * 100.0))
            }
            "M129" | "M140" => units("The costume reaches"),
            "M152" => "The hero is harder to read in a fight than Valve's, because of a material.".into(),
            "M063" => "A sound people listen for is quieter, shorter or gone.".into(),
            "M081" => "An effect is much brighter or bigger than Valve's.".into(),
            "M082" => "An effect lights the scene harder than Valve's.".into(),
            "M174" => "An effect people need to see is gone, or shows much less than Valve's.".into(),
            "M175" => "It has a material that shows through walls.".into(),
            "M176" => "It has an effect that shows through walls.".into(),
            "M177" => "It changes numbers in the game's own rules.".into(),
            "M180" => "It changes how the game mixes its sounds.".into(),
            "M182" => "A sound is much louder than Valve's, or carries further.".into(),
            _ => return None,
        })
    }
    fn refuses(&self) -> bool {
        !matches!(self.kind, "unchecked" | "unreadable")
    }
    fn json(&self) -> String {
        Obj::new()
            .str("kind", self.kind)
            .opt_str("rule", self.rule.as_deref())
            .opt_str("path", self.path.as_deref())
            .opt_str("plain", self.plain().as_deref())
            .str("why", &self.why)
            .raw("measures", arr(self.measures.iter().map(|m| Obj::new().str("name", m.name).num("value", m.value).num("limit", m.limit).str("policy_key", m.key).build())))
            .opt_str("policy_key", self.key.as_deref())
            .opt_str("set_by", self.set_by.as_deref())
            .opt_str("with", self.with.as_deref())
            .build()
    }
}

fn answer(reasons: &[Reason]) -> Answer {
    match () {
        _ if reasons.iter().any(Reason::refuses) => Answer::NotAllowed,
        _ if reasons.is_empty() => Answer::Allowed,
        _ => Answer::Undecided,
    }
}

/// A name out of a stranger's archive, fit to print: no control characters (a terminal acts on them).
fn printable(s: &str) -> String {
    s.chars().map(|c| if c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '?' } else { c }).collect()
}

fn cut(s: &str, most: usize) -> String {
    if s.chars().count() > most { s.chars().take(most).collect::<String>() + "..." } else { s.into() }
}

/// The heroes these files change, asked of the ones that replace a file of the game's (`paths`): a new file changes
/// nothing until a replaced one points at it. A file is the hero's whose model folder it is in, or whose word it carries
/// where the game keeps heroes' things, the first when it carries two (`particles/abilities/lash/ghost_trail`).
/// Elsewhere (a map's `ivy_leaf` material) only a whole folder or file name counts.
pub fn touched(heroes: &Heroes, paths: &[&str]) -> Vec<Touched> {
    const THEIRS: [&str; 14] = ["models/heroes", "models/weapons", "models/abilities/", "models/particle/", "materials/models/heroes", "materials/models/weapons/", "materials/models/particle/", "materials/particle/", "particles/", "soundevents/", "sounds/", "panorama/images/hero", "panorama/images/hud", "resource/"];
    // A hero the game's data keeps out of matches for now counts too when the model folder is nobody else's: the file is
    // the game's own, so its name in the path is no chance.
    let alone = |h: &crate::heroes::Hero| !h.model.is_empty() && !heroes.list.iter().any(|o| o.key != h.key && o.model_dir() == h.model_dir());
    let known: Vec<_> = heroes.list.iter().filter(|h| h.playable || alone(h)).map(|h| (h, h.model_dir(), h.tokens())).collect();
    let mut out: BTreeMap<String, Touched> = BTreeMap::new();
    for path in paths {
        let p = path.to_ascii_lowercase();
        let theirs = THEIRS.iter().any(|r| p.starts_with(r));
        // where in the path it says whose it is: a model folder is the plainest word there is
        let says = |h: &crate::heroes::Hero, dir: &str, tokens: &[String]| -> Option<usize> {
            if !dir.is_empty() && p.starts_with(dir) {
                return Some(0);
            }
            let whole = (h.playable || theirs).then(|| p.split('/').scan(0, |at, part| Some((std::mem::replace(at, *at + part.len() + 1), part))).find(|(_, part)| tokens.iter().any(|t| part.split('.').next() == Some(t.as_str()))).map(|(at, _)| at + 1)).flatten();
            let word = theirs.then(|| tokens.iter().filter_map(|t| grade::footprint::token_pos(&p, t)).min()).flatten().map(|at| at + 1);
            whole.into_iter().chain(word).min()
        };
        if let Some((h, _)) = known.iter().filter_map(|(h, dir, tokens)| says(h, dir, tokens).map(|at| (h, at))).min_by_key(|(_, at)| *at) {
            out.entry(h.name.clone()).or_insert_with(|| Touched { names: vec![h.name.clone(), h.key.clone()], example: path.to_string() });
        }
    }
    out.into_values().collect()
}

/// A hero the policy takes has to be one: a misspelt name would refuse every honest mod for the hero that was meant.
fn known_heroes(policy: &grade::Policy, heroes: &Heroes) -> Result<(), Stop> {
    for h in &policy.accept.heroes {
        if !heroes.list.iter().any(|x| accept::same_hero(h, &x.name) || accept::same_hero(h, &x.key)) {
            let at = policy.set_by.get("accept.heroes").map(|l| format!("{l}: ")).unwrap_or_default();
            let names: Vec<&str> = heroes.list.iter().filter(|x| x.playable).map(|x| x.name.as_str()).collect();
            return Err(Stop::Usage(format!("{at}accept.heroes: no hero is called {h:?}{}; `magician heroes` lists them", cli::did_you_mean(h, &names, |n| format!("{n:?}")))));
        }
    }
    Ok(())
}

/// The game's side of every judgement, read once.
struct Bench {
    policy: grade::Policy,
    enforce: bool,
    base: Baseline,
    gf: gamefiles::GameFiles,
    heroes: Option<Heroes>,
    allowances: Vec<lint::allow::Allowance>,
}

impl Bench {
    fn open(args: &[String]) -> Result<Bench, Stop> {
        let mut policy = load_policy(args)?;
        // An organiser who writes no `enforce` line still asks for a judgement; one who writes `false` means it.
        let enforce = policy.enforce || !policy.set_by.contains_key("fair_play.enforce");
        // so that the fingerprint names what was asked
        policy.enforce = enforce;
        let base = load_base(args)?;
        let gf = game_files(args, &base.build)?;
        let heroes = Heroes::from_game(&game_dir(args)?).ok();
        if let Some(t) = &heroes {
            known_heroes(&policy, t)?;
        }
        let allowances = load_allowances(args, Vec::new())?;
        Ok(Bench { policy, enforce, base, gf, heroes, allowances })
    }

    fn set_by(&self, key: &str) -> String {
        self.policy.set_by.get(key).cloned().unwrap_or_else(|| "default".into())
    }

    /// Judge one way of installing a submission.
    fn judge(&self, view: resources::View, bytes: u64, args: &[String]) -> Result<Judged, String> {
        let files = view.files;
        let name = view.archives.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
        let originals = original_refs(&files, args)?;
        let applicable = applicable(&files, &self.base);
        let same: BTreeSet<String> = valves_own(&files, &self.base).into_iter().collect();
        let paths: Vec<String> = files.iter().map(|f| f.path.clone()).filter(|p| !same.contains(p)).collect();
        let mut findings: Vec<lint::Finding> = view.archives.iter().flat_map(|a| a.diagnostics.iter().cloned()).collect();
        findings.extend(lint::lint_resources(&Input { vpk_name: name, files, base: Some(&self.base), built_against: None, original_refs: &originals, game: Some(&self.gf), deep: true, fair_play: &self.policy.fair_play }));
        let fair = compliance::judge(&findings, &self.allowances, Depth::Deep, applicable, &self.policy);
        let applied = lint::allow::apply(findings, &self.allowances, true, None);
        // what the organiser's own exceptions let through is said: a row can cover more than its writer thought of
        let mut let_through: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
        for (f, why) in &applied.allowed {
            let_through.entry((f.code.to_string(), why.clone())).or_default().extend(f.path.clone());
        }
        let let_through = let_through
            .into_iter()
            .map(|((code, why), at)| {
                let first = at.first().map(|p| format!(" on {p}{}", if at.len() > 1 { format!(" and {} more", at.len() - 1) } else { String::new() })).unwrap_or_default();
                format!("let through by your --allow file: {code}{first} ({why})")
            })
            .collect();
        let kept = applied.kept;
        let mut reasons = Vec::new();
        for f in kept.iter().filter(|f| f.severity == Severity::Error && !grade::rubric::is_compliance(f.code, &f.message)) {
            reasons.push(Reason { kind: "broken", rule: Some(f.code.into()), path: f.path.clone(), why: f.message.clone(), measures: Vec::new(), key: None, set_by: None, with: None });
        }
        if self.enforce {
            for v in &fair.violations {
                let key = v.measures.first().map(|m| m.key.to_string());
                reasons.push(Reason { kind: "fair_play", rule: Some(v.rule.into()), path: v.path.clone(), why: v.message.clone(), set_by: key.as_deref().map(|k| self.set_by(k)), key, measures: v.measures.clone(), with: None });
            }
        }
        let changed: Vec<&str> = paths.iter().map(String::as_str).collect();
        let replaced: Vec<&str> = changed.iter().copied().filter(|p| self.base.contains(p)).collect();
        let heroes = self.heroes.as_ref().map(|t| touched(t, &replaced)).unwrap_or_default();
        for r in accept::refusals(&accept::Mod { paths: &changed, replaced: &replaced, heroes: &heroes, bytes, findings: &kept }, &self.policy) {
            reasons.push(Reason { kind: "house_rule", rule: r.rule.map(String::from), path: r.path, why: r.why, measures: Vec::new(), key: Some(r.key.into()), set_by: Some(r.set_by), with: None });
        }
        if self.enforce && fair.state != State::Pass {
            // a file the organiser doesn't take at all needs nobody to look at it
            let refused: BTreeSet<Option<String>> = reasons.iter().filter(|r| r.kind == "house_rule").map(|r| r.path.clone()).collect();
            reasons.extend(fair.unknown.iter().filter(|u| u.path.is_none() || !refused.contains(&u.path)).map(|u| Reason::undecided("unchecked", u.path.clone(), if u.rules.is_empty() { u.why.clone() } else { format!("{} (not run: {})", u.why, u.rules.join(", ")) })));
        }
        let not_asked = (!self.enforce && fair.state != State::Pass).then(|| {
            let first = fair.violations.first().map(|v| v.message.clone()).or_else(|| fair.unknown.first().map(|u| u.why.clone())).unwrap_or_default();
            let more = (fair.violations.len() + fair.unknown.len()).saturating_sub(1);
            format!("your policy doesn't enforce fair play, which this {}: {first}{}", if fair.state == State::Fail { "is past" } else { "could not be judged on" }, if more > 0 { format!(" (and {more} more)") } else { String::new() })
        });
        let warnings = kept.iter().filter(|f| f.severity == Severity::Warn && !reasons.iter().any(|r| r.rule.as_deref() == Some(f.code) && r.path == f.path)).count();
        Ok(Judged {
            reasons,
            heroes: heroes.iter().map(|t| t.names[0].clone()).collect(),
            files: paths.len(),
            warnings,
            fair_play: fair.state.id(),
            unchecked: fair.taken_unchecked.iter().map(|s| s.says()).collect(),
            let_through,
            not_asked,
        })
    }
}

struct Judged {
    reasons: Vec<Reason>,
    heroes: Vec<String>,
    files: usize,
    warnings: usize,
    fair_play: &'static str,
    unchecked: Vec<String>,
    let_through: Vec<String>,
    /// What fair play would have said, where the policy doesn't ask it.
    not_asked: Option<String>,
}

/// What a folder holds: its paks, its archives, and by its path in the folder everything else that is no document.
#[derive(Default)]
struct Found {
    paks: Vec<PathBuf>,
    archives: Vec<PathBuf>,
    others: Vec<String>,
}

/// Everything under `dir`, each list in path order.
fn found_in(top: &Path, dir: &Path, found: &mut Found) -> Result<(), String> {
    let mut at: Vec<PathBuf> = std::fs::read_dir(dir).and_then(|r| r.map(|e| e.map(|e| e.path())).collect()).map_err(|e| format!("{}: {e}", dir.display()))?;
    at.sort();
    for p in at {
        let named = p.strip_prefix(top).unwrap_or(&p).to_string_lossy().replace('\\', "/");
        if p.is_symlink() {
            // it could lead anywhere, or back here
            found.others.push(format!("{named} (a link, which is not followed)"));
        } else if p.is_dir() {
            found_in(top, &p, found)?;
        } else if archive::is_archive(&p) {
            found.archives.push(p);
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
            if !archive::is_mac_file(&p) {
                found.paks.push(p);
            }
        } else if !archive::is_document(&named) {
            found.others.push(named);
        }
    }
    Ok(())
}

/// The ways a player can end up with these paks: all of them, where the lower slot wins; and, for each pak that loses a
/// file with other bytes to another, that pak on top. Two "variants" of a skin are two mods, and each is judged.
fn ways(paks: &[PathBuf]) -> Result<Vec<(Option<String>, Vec<PathBuf>)>, String> {
    let mut ordered = paks.to_vec();
    ordered.sort_by_key(|p| resources::slot(p));
    let mut winner: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut opened: Vec<vpk::Vpk> = Vec::new();
    let mut out = vec![(None, ordered.clone())];
    for (i, p) in ordered.iter().enumerate() {
        let v = open(p)?;

        // by the bytes: two files can be given one CRC on purpose
        let loses = v.entries.iter().any(|e| {
            winner.get(&e.path).is_some_and(|&(pak, at)| {
                let first = &opened[pak];
                let f = &first.entries[at];
                f.crc != e.crc || f.size() != e.size() || first.read(f).ok() != v.read(e).ok()
            })
        });
        for (at, e) in v.entries.iter().enumerate() {
            winner.entry(e.path.clone()).or_insert((i, at));
        }
        opened.push(v);
        if loses {
            let mut on_top = vec![p.clone()];
            on_top.extend(ordered.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, p)| p.clone()));
            out.push((Some(format!("{} on top", called(p, paks))), on_top));
        }
    }
    Ok(out)
}

/// A pak by its file name, with its folder where two share one.
fn called(p: &Path, all: &[PathBuf]) -> String {
    let name = name_for_json(p);
    if all.iter().filter(|o| name_for_json(o).eq_ignore_ascii_case(&name)).count() > 1 {
        let dir = p.parent().and_then(Path::file_name).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        return format!("{dir}/{name}");
    }
    name
}

/// Judge one submission, in this process: its answer as one JSON object.
fn one(path: &Path, scratch: &Path, args: &[String]) -> Result<String, Stop> {
    let mut notes: Vec<String> = Vec::new();
    let mut reasons: Vec<Reason> = Vec::new();
    let mut found = Found::default();
    let named = std::env::var_os(NAMED).is_some();
    if path.is_symlink() && !named {
        found.others.push(format!("{} (a link, which is not followed)", name_for_json(path)));
    } else if path.is_dir() {
        found_in(path, path, &mut found)?;
    } else if archive::is_archive(path) {
        found.archives.push(path.to_path_buf());
    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
        found.paks.push(path.to_path_buf());
    } else {
        found.others.push(name_for_json(path));
    }
    let Found { mut paks, archives, mut others } = found;
    for (i, a) in archives.iter().enumerate() {
        let into = scratch.join(i.to_string());
        std::fs::create_dir_all(&into).map_err(|e| format!("{}: {e}", into.display()))?;
        match archive::unpack_each(a, &into) {
            Ok(u) => {
                paks.extend(u.vpks);
                // an archive inside is part of the submission, and nothing has looked in it
                for l in u.left.iter().filter(|l| archive::is_archive(Path::new(l))) {
                    reasons.push(Reason::undecided("unchecked", Some(l.clone()), format!("{l} is an archive inside the archive, which was not opened")));
                }
                others.extend(u.left.into_iter().filter(|l| !l.ends_with('/') && !archive::is_archive(Path::new(l)) && !archive::is_document(l)));
                notes.extend(u.notes);
            }
            Err(e) => reasons.push(Reason::undecided("unreadable", None, e.replace(&*a.to_string_lossy(), &name_for_json(a)))),
        }
    }
    if let Some(first) = others.first() {
        let more = if others.len() > 1 { format!(" and {} more", others.len() - 1) } else { String::new() };
        if named && path.join(modctx::MANIFEST).is_file() {
            notes.push(format!("only the paks were judged; {first}{more} in this folder is taken for the mod's source"));
        } else {
            let paks = if paks.is_empty() { "" } else { " beside its paks" };
            reasons.push(Reason::undecided("unchecked", Some(first.clone()), format!("Magician can't judge {first}{more}{paks}, and a player could still put it in the game by hand")));
        }
    }
    let every = paks.clone();
    paks.retain(|p| !initcmd::is_chunk(p, &every));
    // A pak that doesn't open is said, and the ones that do are judged without it.
    let mut open_ones = Vec::new();
    for p in paks {
        match open(&p) {
            Ok(_) => open_ones.push(p),
            Err(e) => reasons.push(Reason::undecided("unreadable", Some(called(&p, &every)), e.replace(&*p.to_string_lossy(), &called(&p, &every)))),
        }
    }
    let paks = open_ones;
    let mut fingerprints = Vec::new();
    for p in &paks {
        // a split pak is its numbered parts too
        let v = open(p)?;
        for (file, sha) in v.files().iter().zip(diffcmd::hashes(&v)?) {
            fingerprints.push((if file == p { called(p, &paks) } else { name_for_json(file) }, sha));
        }
    }
    let mut doc = Obj::new();
    let mut heroes = BTreeSet::new();
    if paks.is_empty() {
        if reasons.is_empty() {
            reasons.push(Reason::undecided("unreadable", None, "no pak in it"));
        }
    } else {
        let bench = Bench::open(args)?;
        let all_ways = ways(&paks)?;
        let (mut files, mut warnings, mut fair_play) = (0, 0, "pass");
        for (with, order) in all_ways.iter().take(WAYS) {
            let j = bench.judge(resources::View::open_in_order(order)?, pak_bytes(&paks), args)?;
            if with.is_none() {
                (files, warnings) = (j.files, j.warnings);
                if files == 0 {
                    notes.push("every file in it is the game's own, byte for byte: it changes nothing".into());
                }
            }
            fair_play = match (fair_play, j.fair_play) {
                ("fail", _) | (_, "fail") => "fail",
                ("unknown", _) | (_, "unknown") => "unknown",
                _ => "pass",
            };
            heroes.extend(j.heroes);
            for n in j.unchecked.iter().map(|s| format!("taken without a check: {s}")).chain(j.let_through).chain(j.not_asked) {
                if !notes.contains(&n) {
                    notes.push(n);
                }
            }
            for mut r in j.reasons {
                if !reasons.iter().any(|x| x.kind == r.kind && x.rule == r.rule && x.path == r.path && x.why == r.why) {
                    r.with.clone_from(with);
                    reasons.push(r);
                }
            }
        }
        if all_ways.len() > WAYS {
            reasons.push(Reason::undecided("unchecked", None, format!("its paks can be installed in {} ways that differ, and {WAYS} were judged", all_ways.len())));
        }
        doc = doc.int("files", files as i64).int("warnings", warnings as i64).str("fair_play", fair_play).int("ways", all_ways.len() as i64);
    }
    // what refuses it first: the rest changes nothing about the answer
    reasons.sort_by_key(|r| (!r.refuses(), match r.kind { "house_rule" => 0, "fair_play" => 1, _ => 2 }));
    let a = answer(&reasons);
    Ok(doc
        .str("answer", a.id())
        .raw("reasons", arr(reasons.iter().map(Reason::json)))
        .strs("heroes", &heroes.into_iter().collect::<Vec<_>>())
        .strs("notes", &notes)
        .raw("paks", arr(fingerprints.iter().map(|(n, sha)| Obj::new().str("pak", n).str("sha256", sha).build())))
        .build())
}

/// The submissions in what was named: a folder's own mods (a folder with a `mod.toml` is one), an archive, a pak. What
/// in a folder is none of these is a submission all the same, one nobody can judge, unless it is only there to be read
/// (the organiser's own sheet and rules lie there too): then it is listed as passed over.
fn submissions(named: &[PathBuf]) -> Result<(Vec<PathBuf>, Vec<String>), Stop> {
    let (mut subs, mut passed_over) = (Vec::new(), Vec::new());
    let is_mod = |p: &Path| archive::is_archive(p) || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk"));
    for n in named {
        if n.is_file() {
            if !is_mod(n) {
                return Err(Stop::Usage(format!("{}: not a pak, an archive of paks or a folder of them", n.display())));
            }
            subs.push(n.clone());
            continue;
        }
        if n.join(modctx::MANIFEST).is_file() {
            subs.push(n.clone());
            continue;
        }
        let mut at: Vec<PathBuf> = std::fs::read_dir(n).and_then(|r| r.map(|e| e.map(|e| e.path())).collect()).map_err(|e| Stop::Usage(format!("{}: {e}", n.display())))?;
        at.sort();
        let files: Vec<PathBuf> = at.iter().filter(|p| p.is_file()).cloned().collect();
        for p in at {
            let nothing = if p.is_symlink() {
                false
            } else if p.is_dir() {
                let mut f = Found::default();
                found_in(&p, &p, &mut f)?;
                f.paks.is_empty() && f.archives.is_empty() && f.others.is_empty()
            } else {
                archive::is_document(&name_for_json(&p)) || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("allow"))
            };
            match () {
                _ if nothing => passed_over.push(name_for_json(&p)),
                _ if is_mod(&p) && initcmd::is_chunk(&p, &files) => {}
                _ => subs.push(p),
            }
        }
    }
    Ok((subs, passed_over))
}

/// One submission's answer, as the process that judged it gave it.
struct Said {
    name: String,
    json: String,
    v: Json,
}

fn text_of<'a>(v: &'a Json, key: &str) -> &'a str {
    v.get(key).and_then(Json::str).unwrap_or("")
}
fn list_of<'a>(v: &'a Json, key: &str) -> &'a [Json] {
    match v.get(key) {
        Some(Json::Arr(a)) => a,
        _ => &[],
    }
}

impl Said {
    fn undecided(name: String, why: &str) -> Said {
        let json = Obj::new().str("answer", "undecided").raw("reasons", arr([Reason::undecided("unreadable", None, why).json()])).strs::<String>("heroes", &[]).strs::<String>("notes", &[]).raw("paks", "[]".into()).build();
        let v = mesh::glb::parse_json(&json).expect("this process's own JSON");
        Said { name, json, v }
    }
    fn answer(&self) -> Answer {
        match text_of(&self.v, "answer") {
            "allowed" => Answer::Allowed,
            "not_allowed" => Answer::NotAllowed,
            _ => Answer::Undecided,
        }
    }
    fn heroes(&self) -> String {
        list_of(&self.v, "heroes").iter().filter_map(Json::str).collect::<Vec<_>>().join(", ")
    }
    /// Each reason in one line: what, then the rule, the number, the limit and whose limit it is.
    fn reasons(&self) -> Vec<String> {
        list_of(&self.v, "reasons").iter().map(|r| reason_line(r, usize::MAX)).collect()
    }
    /// The same in plain words, each once.
    fn in_short(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in list_of(&self.v, "reasons") {
            let s = match text_of(r, "plain") {
                "" => cut(text_of(r, "why"), 200),
                p => p.into(),
            };
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }
    /// The bytes it is, whatever its files are called.
    fn bytes(&self) -> Vec<&str> {
        let mut b: Vec<&str> = list_of(&self.v, "paks").iter().map(|p| text_of(p, "sha256")).collect();
        b.sort();
        b
    }
}

fn reason_line(r: &Json, most: usize) -> String {
    let mut tail: Vec<String> = Vec::new();
    let some = |k: &str| r.get(k).and_then(Json::str).map(String::from);
    tail.extend(some("rule"));
    for m in list_of(r, "measures") {
        let n = |k: &str| match m.get(k) {
            Some(Json::Num(x)) => grade::json::num(*x),
            _ => String::new(),
        };
        tail.push(format!("{} {}, limit {}", text_of(m, "name"), n("value"), n("limit")));
    }
    if let Some(k) = some("policy_key") {
        tail.push(match some("set_by").as_deref() {
            None | Some("default") => format!("{k}, the default"),
            Some(line) => format!("{k}, {line}"),
        });
    }
    tail.extend(some("with").map(|w| format!("with {w}")));
    let (why, path) = (cut(&some("why").unwrap_or_default(), most), some("path"));
    let at = path.filter(|p| !why.contains(p.as_str())).map(|p| format!("{p}: ")).unwrap_or_default();
    printable(&format!("{at}{why}{}", if tail.is_empty() { String::new() } else { format!(" [{}]", tail.join("; ")) }))
}

/// The reasons to print: of one rule about one file two are enough to see it (a silhouette fails in five views, a gutted
/// sound file in forty events), then the count. Returns the lines, and how many reasons none of them speaks for.
fn shown(v: &Json) -> (Vec<String>, usize) {
    let all = list_of(v, "reasons");
    let kin = |a: &Json, b: &Json| ["kind", "rule", "path", "with"].iter().all(|k| text_of(a, k) == text_of(b, k)) && !text_of(a, "rule").is_empty();
    let (mut lines, mut told, mut reasons) = (Vec::new(), 0, 0);
    for (i, r) in all.iter().enumerate() {
        let before = all[..i].iter().filter(|o| kin(o, r)).count();
        if before >= 2 {
            continue;
        }
        if reasons >= SHOWN {
            break;
        }
        let same = all.iter().filter(|o| kin(o, r)).count();
        // the plain sentence once, and under it where it comes from
        let plain = text_of(r, "plain");
        if !plain.is_empty() && !all[..i].iter().any(|o| text_of(o, "plain") == plain) {
            lines.push(plain.to_string());
        }
        let under = if plain.is_empty() { "" } else { "  " };
        reasons += 1;
        lines.push(format!("{under}{}{}", reason_line(r, LINE), if before == 1 && same > 2 { format!(" and {} more like it", same - 2) } else { String::new() }));
        told += if before == 1 { same.max(2) - 1 } else { 1 };
    }
    (lines, all.len() - told)
}

/// A cell of the CSV: quoted, and never a formula (a file name can start with `=`, and a spreadsheet would run it). Where
/// a list is written with semicolons a spreadsheet can part a cell at one, so what follows one is held to the same.
fn cell(s: &str) -> String {
    let formula = |s: &str| s.trim_start().starts_with(['=', '+', '-', '@']);
    let s = cut(&printable(s), CELL).split(';').map(|part| if formula(part) { format!("'{part}") } else { part.into() }).collect::<Vec<_>>().join(";");
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn csv(said: &[Said], build: &str, policy: &str, fingerprint: &str) -> String {
    // the mark in front is what tells Excel the names are UTF-8
    let mut out = String::from("\u{feff}submission,answer,heroes,in_short,reasons,build,policy,policy_fingerprint,paks_sha256\r\n");
    for s in said {
        out.push_str(&[s.name.clone(), s.answer().words().to_ascii_lowercase(), s.heroes(), s.in_short().join(" "), s.reasons().join(" | "), build.into(), policy.into(), fingerprint.into(), s.bytes().join(" ")].map(|c| cell(&c)).join(","));
        out.push_str("\r\n");
    }
    out
}

/// Whether the sheet can be written where it was asked for, asked before the first mod is judged: never over something
/// that is judged, nor into it, and not where another program holds the file.
fn sheet(csv: &str, subs: &[PathBuf]) -> Result<(), Stop> {
    let whole = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
    let path = Path::new(csv);
    let at = match (path.exists(), path.parent().filter(|d| !d.as_os_str().is_empty()), path.file_name()) {
        (false, Some(dir), Some(name)) => whole(dir).join(name),
        _ => whole(path),
    };
    if let Some(s) = subs.iter().find(|s| at.starts_with(whole(s))) {
        return Err(Stop::Usage(format!("--csv {csv}: that is part of {}, which is to be judged", s.display())));
    }
    if archive::is_archive(path) || path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
        return Err(Stop::Usage(format!("--csv {csv}: that is a mod's name, not a sheet's (answers.csv)")));
    }
    let new = !path.exists();
    std::fs::OpenOptions::new().append(true).create(true).open(path).map_err(|e| Stop::Usage(format!("--csv {csv}: it can't be written there ({e}); is it open in another program?")))?;
    if new {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

/// The options every submission is judged with: what was asked, without the submissions, how the answers are shown and
/// how long one may take.
fn passed_on(args: &[String]) -> Vec<String> {
    // by where each stands: an option's value can read the same as a submission's name
    let named = positional(args);
    let mut value = false;
    let ours = |a: &&String| {
        let of_ours = std::mem::take(&mut value);
        value = matches!(a.as_str(), "--csv" | "--timeout");
        !of_ours && !value && a.as_str() != "--json" && !named.iter().any(|n| std::ptr::eq(*n, *a))
    };
    args.iter().filter(ours).cloned().collect()
}

pub fn cmd_judge(args: &[String]) -> R {
    let usage = "judge <folder | archive | pak>... [--policy FILE] [--allow FILE]... [--csv FILE] [--timeout SECS] [--json]";
    let named: Vec<PathBuf> = positional(args).iter().map(PathBuf::from).collect();
    if named.is_empty() {
        return Err(Stop::Usage(usage.into()));
    }
    if let (Some(scratch), [path]) = (std::env::var_os(ONE), named.as_slice()) {
        // stdout is the answer and nothing else
        QUIET.store(true, Ordering::Relaxed);
        outln!("{}", one(path, Path::new(&scratch), args)?);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(p) = named.iter().find(|p| !p.exists()) {
        return Err(Stop::Usage(format!("{}: no such file or folder", p.display())));
    }
    let secs = match flag(args, "--timeout") {
        Some(t) => t.parse::<u64>().ok().filter(|t| *t > 0).ok_or_else(|| Stop::Usage(format!("--timeout {t}: a number of seconds, 1 or more")))?,
        None => TIMEOUT,
    };
    // The policy, the allowances and the game are read here first: a mistake in one stops the run before it starts.
    let bench = Bench::open(args)?;
    let (subs, passed_over) = submissions(&named)?;
    if subs.is_empty() {
        return Err(Stop::Usage(format!("no pak or archive in {}", named.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))));
    }
    if let Some(f) = flag(args, "--csv") {
        sheet(&f, &subs)?;
    }
    let policy_name = paths::policy(flag(args, "--policy")).map(|f| name_for_json(&f.path)).unwrap_or_else(|| "built-in".into());
    let rest = passed_on(args);
    let me = std::env::current_exe().map_err(|e| format!("this program's own path: {e}"))?;
    let area = std::env::temp_dir().join(format!("magician-judge-{}", std::process::id()));
    std::fs::create_dir_all(&area).map_err(|e| format!("{}: {e}", area.display()))?;
    let total = subs.len();
    let queue = Arc::new(Mutex::new((0..total).collect::<std::collections::VecDeque<_>>()));
    let done: Arc<Mutex<BTreeMap<usize, Said>>> = Default::default();
    let hint = progress::start(&format!("judging {total} submission(s)"));
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE.min(total) {
            s.spawn(|| loop {
                let Some(i) = queue.lock().ok().and_then(|mut q| q.pop_front()) else { return };
                let (path, scratch) = (&subs[i], area.join(i.to_string()));
                let name = printable(&name_for_json(&std::path::absolute(path).unwrap_or_else(|_| path.clone())));
                let _ = std::fs::create_dir_all(&scratch);
                let mut c = std::process::Command::new(&me);
                c.arg("judge").arg(path).args(&rest).env(ONE, &scratch);
                if named.contains(path) {
                    c.env(NAMED, "1");
                }
                let said = match updateapply::run(&mut c, Some(secs)) {
                    Err(e) => Said::undecided(name, &format!("its check did not finish: {e}")),
                    Ok(r) => match r.out.lines().last().filter(|_| r.ok).map(|l| (l.to_string(), mesh::glb::parse_json(l))) {
                        Some((json, Ok(v))) => Said { name, json, v },
                        _ => {
                            let last = r.err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("it ended without a word");
                            Said::undecided(name, &format!("its check failed: {}", cut(&printable(last.trim_start_matches("magician: ")), 700)))
                        }
                    },
                };
                let _ = std::fs::remove_dir_all(&scratch);
                if let Ok(mut d) = done.lock() {
                    d.insert(i, said);
                }
            });
        }
    });
    drop(hint);
    let _ = std::fs::remove_dir_all(&area);
    let mut said: Vec<Said> = std::mem::take(&mut *done.lock().map_err(|_| "a judging thread failed")?).into_values().collect();
    if said.len() != total {
        return Err(Stop::from(format!("{} of {total} were judged: a judging thread failed", said.len())));
    }
    // Two entries of the same bytes are one mod under two names.
    let twins: Vec<Option<String>> = (0..said.len()).map(|i| said[..i].iter().find(|o| !o.bytes().is_empty() && o.bytes() == said[i].bytes()).map(|o| o.name.clone())).collect();
    let count = |a: Answer| said.iter().filter(|s| s.answer() == a).count();
    let (yes, no, open_) = (count(Answer::Allowed), count(Answer::NotAllowed), count(Answer::Undecided));
    let (build, fingerprint) = (bench.base.build.clone(), bench.policy.fingerprint());
    let sheet = flag(args, "--csv").map(|f| (f, csv(&said, &build, &policy_name, &fingerprint)));
    if json_mode() {
        let items = said.iter().zip(&twins).map(|(s, twin)| format!("{},{}", Obj::new().str("submission", &s.name).opt_str("same_paks_as", twin.as_deref()).build().trim_end_matches('}'), &s.json[1..]));
        outln!(
            "{}",
            Obj::new()
                .str("schema", "magician.judge/1")
                .str("build", &build)
                .raw("policy", Obj::new().str("name", &policy_name).str("fingerprint", &fingerprint).bool("fair_play_enforced", bench.enforce).build())
                .raw("counts", Obj::new().int("allowed", yes as i64).int("not_allowed", no as i64).int("undecided", open_ as i64).build())
                .raw("submissions", arr(items))
                .strs("passed_over", &passed_over)
                .strs("rules_not_run", &[(bench.gf.index_missing.is_some(), "M090"), (bench.gf.particle_classes.is_none(), "M083"), (bench.gf.material_params.is_none(), "M150")].iter().filter(|(gone, _)| *gone).map(|(_, r)| *r).collect::<Vec<_>>())
                .build()
        );
    } else {
        say!("{total} submission(s) against build {build}, by {policy_name} ({fingerprint}){}", if bench.enforce { "" } else { "; the policy does not enforce fair play" });
        let twin_of: BTreeMap<String, String> = said.iter().zip(&twins).filter_map(|(s, t)| Some((s.name.clone(), t.clone()?))).collect();
        said.sort_by(|a, b| a.answer().cmp(&b.answer()).then(a.name.cmp(&b.name)));
        for s in &said {
            let heroes = s.heroes();
            say!("\n{}  {}{}{}", style::paint(s.answer().words(), match s.answer() { Answer::Allowed => style::Tone::Good, Answer::NotAllowed => style::Tone::Bad, Answer::Undecided => style::Tone::Warn }), s.name, if heroes.is_empty() { String::new() } else { format!("  ({heroes})") }, twin_of.get(&s.name).map(|t| format!("  the same paks as {t}")).unwrap_or_default());
            let (lines, left) = shown(&s.v);
            for l in &lines {
                say!("  {l}");
            }
            if left > 0 {
                say!("  and {left} more (--json lists every one)");
            }
            for n in list_of(&s.v, "notes").iter().filter_map(Json::str) {
                say!("  note: {}", cut(&printable(n), 700));
            }
        }
        say!("\n{yes} allowed, {no} not allowed, {open_} undecided{}", if open_ > 0 { " (a person has to look at those)" } else { "" });
        if !passed_over.is_empty() {
            say!("passed over, nothing in them to judge: {}", printable(&passed_over.join(", ")));
        }
    }
    // the answers are out by now, whatever becomes of the sheet
    if let Some((f, text)) = sheet {
        write_output("--csv", &f, &text)?;
    }
    Ok(if no > 0 { ExitCode::from(1) } else if open_ > 0 { ExitCode::from(4) } else { ExitCode::SUCCESS })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heroes::Hero;

    #[test]
    fn an_option_keeps_its_value_whatever_a_submission_is_called() {
        let of = |line: &str| passed_on(&line.split(' ').map(String::from).collect::<Vec<_>>()).join(" ");
        assert_eq!(of("cup --policy cup --json"), "--policy cup");
        assert_eq!(of("a.zip --csv a.zip b.zip --timeout 9 --game g"), "--game g");
    }

    #[test]
    fn a_hero_out_of_matches_for_now_is_named_when_the_model_folder_is_nobody_elses() {
        let hero = |key: &str, name: &str, model: &str, playable| Hero { key: key.into(), name: name.into(), model: model.into(), playable, id: 1, weapon: String::new(), melee: String::new(), abilities: vec![] };
        let heroes = Heroes {
            list: vec![
                hero("hero_lash", "Lash", "models/heroes_wip/lash/lash.vmdl", true),
                hero("hero_baba", "Baba", "models/heroes_wip/baba/baba.vmdl", false),
                hero("hero_rutger", "Rutger", "models/heroes_wip/gen_man/gen_man.vmdl", false),
                hero("hero_opera", "Opera", "models/heroes_wip/gen_man/gen_man.vmdl", false),
            ],
        };
        let named = |p: &str| touched(&heroes, &[p]).into_iter().map(|t| t.names[0].clone()).collect::<Vec<_>>();
        assert_eq!(named("sounds/weapons/baba/fire_01.vsnd_c"), ["Baba"]);
        assert_eq!(named("models/heroes_wip/baba/baba.vmdl_c"), ["Baba"]);
        assert_eq!(named("particles/abilities/lash/ghost_trail.vpcf_c"), ["Lash"]);
        // a stand-in body several share is no one's, and a word outside the heroes' own folders is chance
        assert!(named("models/heroes_wip/gen_man/gen_man.vmdl_c").is_empty() && named("materials/props/baba/cloth.vmat_c").is_empty());
    }
}
