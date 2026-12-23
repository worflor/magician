//! What is written about the cases: a label and a page for each, the index, and the pages that explain them.

use crate::breaks::{hazard, Break, Made, Out, BREAKS, OLD_NAME, OUTDATED, WITH_SCRIPTS};
use crate::conflicts::{Conflict, Download, Kind, Release, Update};
use crate::label::pretty;
use crate::pak::File;
use crate::release::{family, Mod};
use crate::{Action, Effect, Group};
use grade::json::{arr, s, strs, Obj};
use std::collections::BTreeMap;

/// What Magician made of a case, found by running it.
pub struct Said {
    /// The codes of the findings the untouched mod does not have.
    pub new: Vec<(&'static str, &'static str)>,
    /// Why it could not read the pak.
    pub unread: Option<String>,
}

impl Said {
    /// Whether Magician noticed what it should: the rule named, or for a fault with no rule, nothing to hold it to.
    pub fn agrees(&self, b: &Break) -> bool {
        b.code.is_none_or(|c| self.new.iter().any(|(n, _)| *n == c))
    }
}

/// What somebody saw when they put one pak in the game.
pub struct Sighting {
    /// The case it was, `Mod_1.0.0/cut-short`.
    pub case: String,
    /// The SHA-256 of the pak that was looked at.
    pub sha256: String,
    pub build: String,
    pub what: String,
}

impl Sighting {
    fn kind(&self) -> &str {
        self.case.rsplit('/').next().unwrap_or(&self.case)
    }
}

/// A line each of case, the pak's SHA-256, build and what was seen, with tabs between.
pub fn sightings(text: &str) -> Result<Vec<Sighting>, String> {
    let lines = text.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines
        .map(|l| match l.split('\t').collect::<Vec<_>>()[..] {
            [case, sha, build, what] if sha.len() == 64 => Ok(Sighting { case: case.into(), sha256: sha.to_ascii_lowercase(), build: build.into(), what: what.into() }),
            _ => Err(format!("not a case, a SHA-256, a build and what was seen, with tabs between: {l}")),
        })
        .collect()
}

/// How a label is known.
pub struct Evidence {
    /// `game`, `game-alike`, `released` or `format`.
    pub kind: &'static str,
    /// The build of the look, or the one the release's notes give.
    pub build: Option<String>,
    /// For `game-alike`, the case that was looked at.
    pub like: Option<String>,
    /// The sentence for people.
    pub how: String,
}

/// A look counts for a pak only when that very pak was looked at; a case made the same way from another mod is alike.
/// `like`: the kind of case to look among instead of its own.
pub fn evidence(m: &Mod, b: &Break, pak_sha256: Option<&str>, seen: &[Sighting], like: Option<&str>) -> Evidence {
    if let Some(s) = seen.iter().find(|s| s.kind() == b.id && Some(s.sha256.as_str()) == pak_sha256) {
        return Evidence { kind: "game", build: Some(s.build.clone()), like: None, how: format!("This pak was put in the game on build {}. {}", s.build, s.what) };
    }
    // two releases are only alike when somebody says in what
    let kind = like.or((b.id != "as-released").then_some(b.id));
    if let Some(s) = kind.and_then(|k| seen.iter().rev().find(|s| s.kind() == k)) {
        let what = if like.is_some() { "with the same old name in it" } else { "with the same done to it" };
        return Evidence { kind: "game-alike", build: Some(s.build.clone()), like: Some(s.case.clone()), how: format!("Another mod {what}, {}, was looked at on build {}. {} This pak was not looked at.", s.case, s.build, s.what) };
    }
    if b.id == "as-released" && b.group == Group::Works {
        if let Some(build) = m.built_for() {
            return Evidence { kind: "released", how: format!("Its own notes say that it was made for build {build}. Nothing in it is missing or out of date on this one. This pak was not looked at again."), build: Some(build), like: None };
        }
        return Evidence { kind: "format", build: None, like: None, how: "Nothing in it is missing or out of date on this build. This pak was not looked at in game.".into() };
    }
    Evidence { kind: "format", build: None, like: None, how: b.known.into() }
}

impl Evidence {
    fn json(&self) -> String {
        Obj::new().str("kind", self.kind).opt_str("build", self.build.as_deref()).opt_str("like", self.like.as_deref()).str("how", &self.how).build()
    }
}

/// `files.json` of a release, or of a case whose own pak is the right one to install: every file with its SHA-256, to
/// hold what a tool makes against.
pub fn files_json(of: &str, files: &[File]) -> String {
    let files: BTreeMap<&str, String> = files.iter().map(|f| (f.path.as_str(), grade::sha256::hex(&f.data))).collect();
    let all = files.iter().fold(Obj::new(), |o, (path, sha)| o.str(path, sha)).build();
    pretty(&Obj::new().str("schema", "deadlock-mod-specimens.files/1").str("of", of).raw("files", all).build())
}

/// One case in the index.
pub struct Entry {
    pub id: String,
    pub mods: Vec<String>,
    pub heroes: Vec<String>,
    pub group: Group,
    pub title: &'static str,
    pub effect: Effect,
    pub fault: Option<&'static str>,
    pub also_wrong: &'static [&'static str],
    pub action: Action,
    pub also_fine: Vec<Action>,
    pub hazard: Option<&'static str>,
    pub evidence: &'static str,
    /// Of a pair, the release that wins.
    pub wins: Option<String>,
    pub downloads: Vec<Download>,
}

impl Entry {
    /// The kind of case, the same for every mod: `cut-short`, or for two downloads what is between them.
    pub fn case(&self) -> &str {
        match (self.group, self.fault) {
            (Group::Conflicts, Some(f)) => f,
            (Group::Conflicts, None) if self.mods.len() == 1 => "same-mod-twice",
            (Group::Conflicts, None) => "no-conflict",
            _ => self.id.rsplit('/').next().unwrap_or(&self.id),
        }
    }

    fn json(&self, split: Option<&str>) -> String {
        let families: Vec<String> = self.mods.iter().map(|m| family(m).to_string()).collect();
        Obj::new()
            .str("id", &self.id)
            .str("case", self.case())
            .raw("mods", strs(&self.mods))
            .raw("families", strs(&families))
            .raw("heroes", strs(&self.heroes))
            .opt_str("split", split)
            .str("group", self.group.name())
            .str("title", self.title)
            .str("effect", self.effect.name())
            .opt_str("fault", self.fault)
            .raw("also_wrong", strs(&words(self.also_wrong)))
            .str("manager", self.action.name())
            .raw("also_fine", strs(&names(&self.also_fine)))
            .opt_str("hazard", self.hazard)
            .str("evidence", self.evidence)
            .opt_str("wins", self.wins.as_deref())
            .raw("downloads", arr(self.downloads.iter().map(download)))
            .build()
    }
}

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|w| w.to_string()).collect()
}

fn names(a: &[Action]) -> Vec<String> {
    a.iter().map(|a| a.name().to_string()).collect()
}

fn download(d: &Download) -> String {
    Obj::new().str("file", &d.file).int("bytes", d.bytes as i64).str("sha256", &d.sha256).build()
}

/// The hero with the most releases: their cases are the ones to work with, and every other hero's are held back.
fn dev_hero(all: &[Release]) -> Option<String> {
    let mut n: BTreeMap<&String, usize> = BTreeMap::new();
    all.iter().filter_map(|r| r.hero.as_ref()).for_each(|h| *n.entry(h).or_default() += 1);
    n.into_iter().rev().max_by_key(|(_, n)| *n).map(|(h, _)| h.clone())
}

/// The half of the set a case is in. A pair with a hero from each is in neither: its mods would be in both.
pub(crate) fn half(heroes: &[String], dev: Option<&str>) -> Option<&'static str> {
    let ours = heroes.iter().filter(|h| Some(h.as_str()) == dev).count();
    match ours {
        0 => Some("test"),
        n if n == heroes.len() => Some("dev"),
        _ => None,
    }
}

pub fn index_json(build: &str, cases: &[Entry], updates: &[Update], all: &[Release]) -> String {
    let dev = dev_hero(all);
    let split = |e: &Entry| half(&e.heroes, dev.as_deref());
    pretty(
        &Obj::new()
            .str("schema", "deadlock-mod-specimens.index/2")
            .str("magician", crate::VERSION)
            .str("build", build)
            .int("count", cases.len() as i64)
            .raw("cases", arr(cases.iter().map(|e| e.json(split(e)))))
            .raw("updates", arr(updates.iter().map(|u| Obj::new().str("broken", &u.broken).str("fixed", &u.fixed).build())))
            .build(),
    )
}

fn truth(effect: Effect, fault: Option<&str>, also_wrong: &[&str], game: &str, (action, also_fine): (Action, &[Action]), result: &str, why: &str) -> String {
    Obj::new().str("effect", effect.name()).opt_str("fault", fault).raw("also_wrong", strs(&words(also_wrong))).str("game", game).str("manager", action.name()).raw("also_fine", strs(&names(also_fine))).raw("result", result.to_string()).str("why", why).build()
}

/// What a label is made from.
pub struct Label<'a> {
    pub of: &'a Mod,
    pub is: &'a Break,
    pub made: &'a Made,
    pub zip: Download,
    /// The pak's own SHA-256, by which a sighting is matched.
    pub pak_sha256: Option<String>,
    pub build: &'a str,
    pub said: &'a Said,
    pub known: Evidence,
}

impl Label<'_> {
    pub fn id(&self) -> String {
        format!("{}/{}", self.of.name, self.is.id)
    }

    pub fn json(&self) -> String {
        let (m, b, said) = (self.of, self.is, self.said);
        let result = match self.made.comes_out(m, b) {
            Out::Release => strs(&[&m.name]),
            Out::Case => strs(&[&self.id()]),
            Out::Nothing => "null".into(),
        };
        let inside = if self.made.members.len() > 60 { strs(&[format!("{} files", self.made.members.len())]) } else { arr(self.made.members.iter().map(|x| s(&x.text()))) };
        pretty(
            &Obj::new()
                .str("schema", "deadlock-mod-specimens.case/2")
                .str("id", &self.id())
                .raw("mods", strs(&[&m.name]))
                .str("group", b.group.name())
                .str("title", b.title)
                .raw("truth", truth(b.effect, b.fault, b.also_wrong, b.game, (b.action, &b.also_fine()), &result, b.why))
                .opt_str("hazard", hazard(b))
                .raw("evidence", self.known.json())
                .raw("made", Obj::new().str("from_sha256", &m.sha256).str("changed", &self.made.changed).opt_str("pak_sha256", self.pak_sha256.as_deref()).str("version", crate::VERSION).build())
                .raw(
                    "magician",
                    Obj::new()
                        .str("build", self.build)
                        .raw("new_codes", arr(said.new.iter().map(|(c, sev)| Obj::new().str("code", c).str("severity", sev).build())))
                        .opt_str("stops_with", said.unread.as_deref())
                        .opt_str("expected", b.code)
                        .build(),
                )
                .raw("paths", strs(&self.made.paths))
                .raw("downloads", arr([download(&self.zip)]))
                .raw("members", inside)
                .build(),
        )
    }

    pub fn page(&self) -> String {
        let (b, said) = (self.is, self.said);
        let magician = match (&said.unread, b.code) {
            (Some(e), _) => format!("It can't read the pak: {}.", e.trim_end_matches('.')),
            (None, Some(c)) if said.agrees(b) => format!("It reports {c}."),
            (None, Some(c)) => format!("It should report {c} and does not."),
            (None, None) if said.new.is_empty() => "It has nothing to add.".into(),
            (None, None) => format!("It mentions {}, and none of that is a reason to stop.", said.new.iter().map(|(c, _)| *c).collect::<Vec<_>>().join(", ")),
        };
        page(&Page { title: &format!("{}: {}", self.of.name, b.title), hazard: hazard(b), changed: &self.made.changed, effect: b.effect, game: b.game, action: b.action, also_fine: &b.also_fine(), why: b.why, how: &self.known.how, magician: Some(&magician) })
    }

    pub fn entry(&self, hero: Option<String>) -> Entry {
        let b = self.is;
        Entry { id: self.id(), mods: vec![self.of.name.clone()], heroes: hero.into_iter().collect(), group: b.group, title: b.title, effect: b.effect, fault: b.fault, also_wrong: b.also_wrong, action: b.action, also_fine: b.also_fine(), hazard: hazard(b), evidence: self.known.kind, wins: None, downloads: vec![self.zip.clone()] }
    }
}

struct Page<'a> {
    title: &'a str,
    hazard: Option<&'a str>,
    changed: &'a str,
    effect: Effect,
    game: &'a str,
    action: Action,
    also_fine: &'a [Action],
    why: &'a str,
    how: &'a str,
    magician: Option<&'a str>,
}

fn page(p: &Page) -> String {
    let also = if p.also_fine.is_empty() { String::new() } else { format!(" It can also {}.", p.also_fine.iter().map(|a| a.says()).collect::<Vec<_>>().join(", or ")) };
    let hazard = p.hazard.map_or(String::new(), |h| format!("**Careful:** {h}.\n\n"));
    let magician = p.magician.map_or(String::new(), |m| format!("\n**What Magician's linter says:** {m}\n"));
    let mut effect = p.effect.says().to_string();
    effect[..1].make_ascii_uppercase();
    format!("# {}\n\n{hazard}**What was done to it:** {}\n\n**In game:** {effect}. {}\n\n**A mod manager should** {}.{also} {}.\n\n**How we know:** {}\n{magician}", p.title, p.changed, p.game, p.action.says(), p.why, p.how)
}

/// The same words about two downloads.
fn both(page: String) -> String {
    [("install it", "install them"), ("clean it up", "clean them up"), ("refuse it", "refuse them")].into_iter().fold(page, |t, (one, two)| t.replace(one, two))
}

/// The label, the page and the index's line of two downloads at once. `own` is the second one's file when this case has
/// a copy of its own, with the name its pak had.
pub fn conflict(c: &Conflict, all: &[Release], own: Option<(Download, String)>) -> (String, String, Entry) {
    let (id, says, a, b) = (c.id(all), c.says(all), &all[c.a], &all[c.b]);
    let changed = match &own {
        Some((_, was)) => format!("Nothing to {}. In the copy of {} here, {was} is called {}, and {} has {}.", a.name, b.name, c.number.as_deref().unwrap_or(was), a.name, a.pak),
        None if c.kind == Kind::Twice => format!("Nothing to the first. In the second, {} is called {}.", a.pak, c.number.as_deref().unwrap_or(&a.pak)),
        None => "Nothing. These are two real releases.".into(),
    };
    let second = if c.kind == Kind::Twice { a.renumbered.as_ref().map_or_else(Download::default, |(d, _)| d.clone()) } else { b.zip.clone() };
    let downloads = vec![a.zip.clone(), own.map_or(second, |(d, _)| d)];
    let known = Evidence { kind: "format", build: None, like: None, how: format!("{} This pair was not looked at in game.", says.known) };
    let also_fine = says.action.also_fine(Group::Conflicts, says.effect, &says.wrong(), c.kind == Kind::Twice);
    let mods = if c.kind == Kind::Twice { vec![a.name.clone()] } else { vec![a.name.clone(), b.name.clone()] };
    let result = match c.kind {
        Kind::Versions => strs(&[&b.name]),
        Kind::Twice => strs(&[&a.name]),
        Kind::Apart | Kind::SameNumber => strs(&mods),
        Kind::Meet | Kind::Hidden => "null".into(),
    };
    let json = pretty(
        &Obj::new()
            .str("schema", "deadlock-mod-specimens.case/2")
            .str("id", &id)
            .raw("mods", strs(&mods))
            .str("group", Group::Conflicts.name())
            .str("title", says.title)
            .raw("truth", truth(says.effect, says.fault, says.also_wrong, &says.game, (says.action, &also_fine), &result, says.why))
            .opt_str("hazard", None)
            .raw("evidence", known.json())
            .raw("made", Obj::new().str("changed", &changed).str("version", crate::VERSION).build())
            .raw("paths", strs(&c.paths))
            .opt_str("wins", c.wins(all))
            .raw("downloads", arr(downloads.iter().map(download)))
            .build(),
    );
    let shared = match c.paths.as_slice() {
        [] => String::new(),
        some => {
            let list = some.iter().map(|p| format!("- `{p}`")).collect::<Vec<_>>().join("\n");
            match some.len() {
                0..=10 => format!("\n**The files it is about:**\n\n{list}\n"),
                n => format!("\n<details><summary>The {n} files it is about</summary>\n\n{list}\n\n</details>\n"),
            }
        }
    };
    let title = if c.kind == Kind::Twice { format!("{} twice", a.name) } else { format!("{} with {}", a.name, b.name) };
    let text = both(page(&Page { title: &title, hazard: None, changed: &changed, effect: says.effect, game: &says.game, action: says.action, also_fine: &also_fine, why: says.why, how: &known.how, magician: None })) + &shared;
    let mut heroes: Vec<String> = [&a.hero, &b.hero].into_iter().flatten().cloned().collect();
    heroes.dedup();
    let entry = Entry { id, mods, heroes, group: Group::Conflicts, title: says.title, effect: says.effect, fault: says.fault, also_wrong: says.also_wrong, action: says.action, also_fine, hazard: None, evidence: known.kind, wins: c.wins(all).map(str::to_string), downloads };
    (json, text, entry)
}

/// `CASES.md`: what is in the set, by kind of case and by mod.
pub fn cases(build: &str, all: &[Entry], updates: &[Update], releases: &[Release]) -> String {
    let dev = dev_hero(releases);
    let dev = dev.as_deref();
    let which = |e: &Entry| match half(&e.heroes, dev) {
        Some("dev") => 0,
        Some(_) => 1,
        None => 2,
    };
    let mut kinds: Vec<(&Entry, [usize; 3])> = Vec::new();
    for (g, _) in Group::ALL {
        for e in all.iter().filter(|e| e.group == g) {
            match kinds.iter_mut().find(|(k, _)| k.title == e.title) {
                Some((_, n)) => n[which(e)] += 1,
                None => {
                    let mut n = [0; 3];
                    n[which(e)] = 1;
                    kinds.push((e, n));
                }
            }
        }
    }
    let kinds: Vec<String> = kinds
        .iter()
        .map(|(e, n)| {
            let title = if e.effect == Effect::Stops { format!("{}. **Don't install it**", e.title) } else { e.title.into() };
            let mut should = e.action.says().to_string();
            should[..1].make_ascii_uppercase();
            format!("| {title} | `{}` | `{}` | {should} | {} | {} | {} |", e.case(), e.group.name(), n.iter().sum::<usize>(), n[0], n[1])
        })
        .collect();
    let mut mods: Vec<&String> = all.iter().flat_map(|e| &e.mods).collect();
    mods.sort_by_key(|m| (family(m), crate::release::version(m)));
    mods.dedup();
    let mods: Vec<String> = mods.iter().map(|m| format!("- [{m}]({m}/), {} on its own", count(all.iter().filter(|e| e.group != Group::Conflicts && e.mods == [m.to_string()]).count(), "case"))).collect();
    let updates: Vec<String> = updates.iter().map(|u| format!("- {} was broken by a game update. {} fixes it.", u.broken, u.fixed)).collect();
    format!(
        "# The cases\n\n{} from {}, labelled for Deadlock build {build} by Magician {}. This page is made with the set. [SCHEMA.md](SCHEMA.md) explains the words.\n\nA pair of mods for two heroes can be in neither half, so the last two columns don't always add up.\n\n| What it is | Case | Group | A mod manager should | How many | In dev | In test |\n|---|---|---|---|---|---|---|\n{}\n\n## Updates\n\nFor testing a tool that offers a newer version.\n\n{}\n\n## The mods\n\nThe newest release of each mod is broken in every way it has room for. Older ones are there as they were released. `conflicts/` has the newest ones two at a time.\n\n{}\n",
        count(all.len(), "case"),
        count(mods.len(), "release"),
        crate::VERSION,
        kinds.join("\n"),
        if updates.is_empty() { "None.".into() } else { updates.join("\n") },
        mods.join("\n"),
    )
}

fn count(n: usize, of: &str) -> String {
    format!("{n} {of}{}", if n == 1 { "" } else { "s" })
}

/// `SCHEMA.md`.
pub fn schema() -> String {
    let table = |head: &str, rows: Vec<String>| format!("| `{head}` | Meaning |\n|---|---|\n{}", rows.join("\n"));
    let row = |w: &str, t: &str| format!("| `{w}` | {t} |");
    crate::label::text(include_str!("../text/SCHEMA.md"))
        .replace("{{groups}}", &table("group", Group::ALL.iter().map(|(g, t)| row(g.name(), t)).collect()))
        .replace("{{effects}}", &table("effect", Effect::ALL.iter().map(|(e, t)| row(e.name(), t)).collect()))
        .replace("{{actions}}", &table("manager", Action::ALL.iter().map(|(a, t)| row(a.name(), t)).collect()))
        .replace("{{also_fine}}", &crate::ALSO_FINE.iter().map(|(a, t)| format!("| `{}` | {t} |", a.name())).collect::<Vec<_>>().join("\n"))
        .replace("{{faults}}", &table("fault", crate::FAULTS.iter().map(|(w, t)| row(w, t)).collect()))
}

/// Every break there is, the ones that are a release as it is among them.
pub fn every_break() -> impl Iterator<Item = &'static Break> {
    [&OUTDATED, &crate::breaks::OUTDATED_WITH_SCRIPTS, &OLD_NAME, &WITH_SCRIPTS].into_iter().chain(BREAKS)
}
