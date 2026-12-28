//! `magician headless check`: what a mod changes for the game's own server.
//!
//! The same scene is played twice, once with the mod's paks and once without: the hero, as the sandbox map's four
//! targets, is told to shoot until it reloads, swing, jump and use each ability, and what it does is recorded tick by
//! tick. The first of the four stands still and does exactly the same in every run of the game (twelve of twelve when
//! this was written); one of the others walks about and bumps into the rest, and those never do. So the first is the one
//! judged, and the game's own run is the only judge. A mod that changes how a hero looks must leave its shots, swings, casts and
//! cooldowns on the ticks they were on, and must not make the engine complain about anything it didn't before.
//!
//! This module is the part that needs no server: the script, and what two records and two consoles say. It never says
//! how a mod looks, because a server has no materials, colours, particles or sounds to look at (`UNSEEN`).
// Only a machine that can run the server has two records to compare; the tests run everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::headlesshit::{self as hit, Shot};
use crate::heroes::Hero;
use mesh::glb::{parse_json, Json};
use std::collections::{BTreeMap, BTreeSet};

/// Said with every report.
pub const UNSEEN: &str = "a server has no materials, colours, particles or sounds: none of them, nor flicker, was looked at, and only the game itself shows them";

const RATE: f64 = 64.0;
/// Ticks after a cue is over in which what it began can end.
const REST: u64 = 96;
/// How many charges an ability has left.
const CHARGES: &str = "m_iRemainingCharges";
/// Ticks after a cue at which the first hero is scanned, early and late in what it began.
const SCANS: [u64; 2] = [16, 48];
/// How far apart a scan's rays are, in units. A box that moves at all changes the distances along every ray that meets it, so
/// the grid need only be finer than the boxes (the smallest is over 10 units across).
const SPACING: &str = "3";
/// When the heroes' idling is started over, and when the first cue is, on the game's clock. The heroes are there within a
/// second or two, or, when the disk is busy, within the twenty that they are waited for.
const LEVEL: &str = "24s";
const BEGIN: &str = "30s";

/// One thing the heroes are told to do.
struct Cue {
    name: String,
    start: String,
    stop: String,
    ticks: u64,
}

fn cues(hero: &Hero) -> Vec<Cue> {
    let cue = |name: &str, c: &str, on: usize, ticks: u64| Cue { name: name.into(), start: format!("{c} {on}"), stop: format!("{c} 0"), ticks };
    // long enough to empty a magazine and fill it again
    let mut v = vec![cue("shoot", "citadel_bot_shoot", 1, 960), cue("melee", "citadel_bot_melee", 1, 192), cue("heavy melee", "citadel_bot_melee", 2, 256), cue("jump", "citadel_bot_jump", 1, 128)];
    for (i, a) in hero.abilities.iter().enumerate() {
        v.push(cue(&format!("ability {} ({a})", i + 1), "citadel_bot_use_ability", i + 1, if i == 3 { 512 } else { 320 }));
    }
    v
}

/// The cvars the scene needs before its map: which hero the four targets are; SourceTV, a viewer inside the server
/// without which it has nobody to send a pose to and makes none, given one every tick; and none of the things a stray
/// shot can knock a bonus out of.
pub fn settings(hero: &Hero) -> Vec<String> {
    vec![format!("citadel_hero_testing_dummy_target {}", hero.id), "tv_enable 1".into(), "tv_delay 0".into(), "tv_snapshotrate 64".into(), "citadel_breakable_prop_breakable_enabled 0".into(), "citadel_powerup_spawn_enabled 0".into(), "citadel_pickup_spawner_enabled 0".into()]
}

/// The script both runs play.
pub fn script(hero: &Hero) -> Vec<String> {
    let body = "m_CBodyComponent";
    let mut s = vec![
        // the heroes are there once they have a gun with something in it
        format!("@until {} m_iClip > 0 1280", hero.weapon),
        format!("@watch {} {body}.m_skeletonInstance.m_modelState.m_hModel {body}.m_animationController.m_hGraphDefinitionAG2 m_lifeState m_vecAbsVelocity pose", hero.key),
        format!("@watch {} m_iClip m_bInReload", hero.weapon),
        format!("@watch {} m_flAttackTriggeredTime m_bUsingThisMelee m_bUsingMeleeTagActive", hero.melee),
    ];
    s.extend(hero.abilities.iter().map(|a| format!("@watch {a} m_bInCastDelay m_bChanneling m_flCastCompletedTime m_flCooldownStart m_flCooldownEnd {CHARGES}")));
    s.extend(["citadel_bot_give_all_abilities".into(), "citadel_bot_use_ability_rate 1".into()]);
    // The heroes come a tick sooner or later, and stand idling from then on. Something done at a set time of the game's
    // own clock starts their idling over, so that from the first cue on both runs are at the same point of it.
    s.extend([&format!("@at {LEVEL}"), "citadel_bot_jump 1", "@wait 32", "citadel_bot_jump 0", "@wait 64", "citadel_bot_melee 2", "@wait 80", "citadel_bot_melee 0"].map(String::from));
    s.push(format!("@at {BEGIN}"));
    let scan = format!("@scan {} {SPACING}", hero.key);
    s.extend(["@mark rest".into(), scan.clone()]);
    for c in cues(hero) {
        s.extend([format!("@mark {}", c.name), c.start]);
        let mut at = 0;
        for t in SCANS {
            s.extend([format!("@wait {}", t - at), scan.clone()]);
            at = t;
        }
        s.extend([format!("@wait {}", c.ticks - at), c.stop, format!("@wait {REST}")]);
    }
    s
}

/// Something a field of the first hero, or of what it carries, became.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Event {
    pub who: String,
    /// Ticks after the cue.
    pub at: i64,
    pub field: String,
    /// A moment of the game's clock is told in ticks after the cue as well, so that two runs whose clocks began
    /// apart say the same.
    pub value: String,
}

/// A record, cut at its marks.
#[derive(Debug, Default)]
pub struct Record {
    /// The model and the animation graph the heroes got.
    pub models: BTreeSet<String>,
    pub graphs: BTreeSet<String>,
    /// How long after the first hero came each cue was. They come a few ticks sooner or later in every run, and a charge
    /// that fills by itself fills so long after they came, whatever they are told to do.
    pub since: Vec<i64>,
    /// Each cue, in order, with what followed it. Poses are kept apart: a mod may well change those.
    pub cues: Vec<(String, Vec<Event>, Vec<Event>)>,
    pub ticks: u64,
    pub error: Option<String>,
    /// Where the first hero could be hit, at each moment it was looked at.
    pub shots: Vec<Shot>,
    /// Why it couldn't be, if it couldn't.
    pub unscanned: Option<String>,
}

pub fn read(text: &str) -> Result<Record, String> {
    let mut r = Record::default();
    // an entity by its index: which of its kind it is, and the kind
    let mut kinds: BTreeMap<u64, String> = BTreeMap::new();
    let mut cue_at: Option<i64> = None;
    let mut came: Option<i64> = None;
    // what the first hero is playing, and which it is
    let mut posed = String::new();
    let mut marked: Option<(String, i64)> = None;
    // the last line may be cut short by a server that died
    for line in text.lines().filter(|l| l.ends_with('}')) {
        let j = parse_json(line)?;
        let tick = j.get("tick").and_then(Json::num).ok_or("a record line has no tick")?;
        r.ticks = tick as u64;
        if let Some(e) = j.get("error").and_then(Json::str) {
            r.error = Some(e.to_string());
        }
        if let Some(m) = j.get("mark").and_then(Json::str) {
            marked = Some((m.to_string(), tick as i64));
            if m == "rest" {
                // a moment to scan, not a cue
                cue_at = None;
                continue;
            }
            r.cues.push((m.to_string(), Vec::new(), Vec::new()));
            cue_at = None;
        }
        // the engine takes a command when it is ready for one: count from there
        if j.get("did").is_some() && cue_at.is_none() && !r.cues.is_empty() {
            cue_at = Some(tick as i64);
            r.since.push(tick as i64 - came.unwrap_or(0));
        }
        if let Some(why) = j.get("unscanned").and_then(Json::str) {
            r.unscanned.get_or_insert_with(|| why.to_string());
        }
        if let Some(mut shot) = hit::read(&j) {
            if let Some((cue, at)) = &marked {
                shot.cue.clone_from(cue);
                // from the command that was the cue, where there was one
                shot.after = tick as i64 - cue_at.unwrap_or(*at);
            }
            shot.pose.clone_from(&posed);
            r.shots.push(shot);
        }
        let time = j.get("time").and_then(Json::num);
        if let Some(Json::Obj(new)) = j.get("new") {
            for (i, e) in new {
                let name = |k: &str| e.get(k).and_then(Json::str).unwrap_or_default();
                // a gun is told from a boss's by its name
                if name("kind") == "player" {
                    came.get_or_insert(tick as i64);
                }
                let who = if name("kind") == "player" { "hero" } else if name("name").is_empty() { name("kind") } else { name("name") };
                kinds.insert(i.parse().map_err(|_| format!("{i:?} is not an entity's index"))?, who.to_string());
            }
        }
        for i in j.get("gone").map(Json::arr).unwrap_or_default().iter().filter_map(Json::num) {
            kinds.remove(&(i as u64));
        }
        let Some(Json::Obj(set)) = j.get("set") else { continue };
        for (i, fields) in set {
            let Json::Obj(fields) = fields else { continue };
            let i: u64 = i.parse().map_err(|_| format!("{i:?} is not an entity's index"))?;
            let Some(who) = kinds.get(&i) else { continue };
            // entities are made in the order of their heroes, so the first of a kind is the first hero's
            let first = !kinds.range(..i).any(|(_, k)| k == who);
            for (path, v) in fields {
                let field = path.rsplit('.').next().unwrap_or(path);
                let text = v.str().filter(|t| !t.is_empty());
                match (field, text) {
                    ("m_hModel", Some(t)) => drop(r.models.insert(t.to_string())),
                    ("m_hGraphDefinitionAG2", Some(t)) => drop(r.graphs.insert(t.to_string())),
                    _ => {}
                }
                if field == "pose" && first {
                    posed = v.str().unwrap_or_default().to_string();
                }
                let (Some((_, events, poses)), Some(cue), true) = (r.cues.last_mut(), cue_at, first) else { continue };
                let at = tick as i64 - cue;
                let value = match (v, time) {
                    (Json::Num(0.0), _) => "0".into(),
                    (Json::Num(v), Some(now)) if field.starts_with("m_fl") => format!("tick {}", at + ((v - now) * RATE).round() as i64),
                    (Json::Num(v), _) => v.to_string(),
                    (Json::Bool(b), _) => b.to_string(),
                    (Json::Str(s), _) => s.clone(),
                    (Json::Arr(a), _) => a.iter().filter_map(Json::num).map(|n| n.to_string()).collect::<Vec<_>>().join(" "),
                    _ => "none".into(),
                };
                let list = if field == "pose" { poses } else { events };
                list.push(Event { who: who.clone(), at, field: field.to_string(), value });
            }
        }
    }
    for (_, events, poses) in &mut r.cues {
        events.sort();
        poses.sort();
    }
    Ok(r)
}

/// What the hero did after a cue, in words.
pub fn did(events: &[Event]) -> String {
    let of = |field: &str| events.iter().filter(|e| e.field == field).collect::<Vec<_>>();
    // the lengths of the times a flag was up
    let spans = |field: &str| {
        let (mut up, mut out) = (None, Vec::new());
        for e in of(field) {
            match (e.value.as_str(), up) {
                ("true", _) => up = Some(e.at),
                ("false", Some(from)) => {
                    out.push(e.at - from);
                    up = None;
                }
                _ => {}
            }
        }
        out
    };
    let count = |n: i64, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
    let secs = |ticks: i64| format!("{:.2} s", ticks as f64 / RATE);
    let mut w = Vec::new();
    let clip: Vec<i64> = of("m_iClip").iter().filter_map(|e| e.value.parse().ok()).collect();
    let shots: i64 = clip.windows(2).map(|p| (p[0] - p[1]).max(0)).sum::<i64>() + i64::from(!clip.is_empty());
    if shots > 0 {
        w.push(count(shots, "shot"));
    }
    if let Some(t) = spans("m_bInReload").first() {
        w.push(format!("a reload of {}", secs(*t)));
    }
    let swings = of("m_flAttackTriggeredTime").iter().filter(|e| e.value != "0").count() as i64;
    if swings > 0 {
        w.push(count(swings, "swing"));
    }
    // off the ground: from no speed upwards to more than a step or a slope gives
    let up: Vec<bool> = of("m_vecAbsVelocity").iter().map(|e| e.value.rsplit(' ').next().and_then(|z| z.parse::<f64>().ok()).is_some_and(|z| z > 200.0)).collect();
    let jumps = up.windows(2).filter(|p| !p[0] && p[1]).count() as i64 + i64::from(up.first() == Some(&true));
    if jumps > 0 {
        w.push(count(jumps, "jump"));
    }
    let casts = of("m_flCastCompletedTime").iter().filter(|e| e.value != "0").count() as i64;
    if casts > 0 {
        w.push(count(casts, "cast"));
    }
    if let Some(t) = spans("m_bInCastDelay").first() {
        w.push(format!("{} to cast", secs(*t)));
    }
    if let Some(t) = spans("m_bChanneling").first() {
        w.push(format!("a channel of {}", secs(*t)));
    }
    let cool = of("m_flCooldownEnd").iter().find_map(|e| e.value.strip_prefix("tick ")?.parse::<i64>().ok().map(|end| end - e.at));
    if let Some(t) = cool.filter(|t| *t > 0) {
        w.push(format!("a cooldown of {}", secs(t)));
    }
    w.join(", ")
}

/// One cue, with the mod beside without it.
#[derive(Debug)]
pub struct Beside {
    pub cue: String,
    pub did: String,
    /// The first thing that is not as it was, if any, and how many aren't.
    pub first: Option<String>,
    pub changed: usize,
    /// Ticks at which its pose is the same, of all.
    pub poses: (usize, usize),
    /// The game's own scene is not the same twice here, so a difference says nothing.
    pub chance: bool,
}

pub fn compare(own: &Record, with: &Record) -> Vec<Beside> {
    let mut out = Vec::new();
    for (i, (cue, a, pa)) in own.cues.iter().enumerate() {
        let empty = (cue.clone(), Vec::new(), Vec::new());
        let (_, b, pb) = with.cues.get(i).filter(|c| c.0 == *cue).unwrap_or(&empty);
        let (sa, sb): (BTreeSet<&Event>, BTreeSet<&Event>) = (a.iter().collect(), b.iter().collect());
        let mut odd: Vec<(&&Event, bool)> = sa.difference(&sb).map(|e| (e, false)).chain(sb.difference(&sa).map(|e| (e, true))).collect();
        // a charge that fills by itself is as far from the hero's coming in both runs, not from the cue
        let late = with.since.get(i).zip(own.since.get(i)).map_or(0, |(b, a)| b - a);
        let twin = |e: &Event, new: bool| {
            let at = if new { e.at + late } else { e.at - late };
            e.field == CHARGES && odd.iter().any(|(o, n)| *n != new && o.at == at && (&o.who, &o.field, &o.value) == (&e.who, &e.field, &e.value))
        };
        let own_time: Vec<bool> = odd.iter().map(|(e, new)| late != 0 && twin(e, *new)).collect();
        let mut keep = own_time.iter().map(|t| !t);
        odd.retain(|_| keep.next().unwrap());
        odd.sort_by_key(|(e, new)| (e.at, *new));
        let first = odd.first().map(|(e, new)| {
            // the same field's nearest value on the other side says it best
            let other = if *new { a } else { b }.iter().filter(|o| (&o.who, &o.field) == (&e.who, &e.field)).min_by_key(|o| (o.at - e.at).abs());
            let say = |e: &Event| format!("{} at tick {}", e.value, e.at);
            let (mine, theirs) = (Some(**e), other);
            let (own, modded) = if *new { (theirs, mine) } else { (mine, theirs) };
            format!("{} {}: {} in the game's own, {} with the mod", e.who, e.field, own.map_or("never".into(), say), modded.map_or("never".into(), say))
        });
        let (sa, sb): (BTreeSet<&Event>, BTreeSet<&Event>) = (pa.iter().collect(), pb.iter().collect());
        out.push(Beside { cue: cue.clone(), did: did(a), first, changed: odd.len(), poses: (sa.intersection(&sb).count(), sa.len().max(sb.len())), chance: false });
    }
    out
}

/// What in a console is a complaint and what is never the mod's: the table `ingame/logdiff.py` reads the client's with.
const CONSOLE: &str = include_str!("../../../ingame/console.tsv");

/// The rows of one kind, without it.
fn rows(kind: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    CONSOLE.lines().filter_map(move |l| l.strip_prefix(kind)?.strip_prefix('\t')).map(|l| l.split('\t').collect())
}

fn complains(line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    rows("word").any(|r| match r[0].strip_prefix('^') {
        Some(w) => low.match_indices(w).any(|(i, _)| !low[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_')),
        None => low.contains(r[0]),
    })
}

/// A console's complaints, each once, with what differs from run to run (times, addresses, counts) taken out of the
/// key.
pub fn complaints(console: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for l in console.lines() {
        let l = l.trim();
        if complains(l) && !noise(l) {
            out.entry(plain(l)).or_insert_with(|| l.to_string());
        }
    }
    out
}

fn noise(line: &str) -> bool {
    rows("noise").any(|r| r[0] != "client" && r.get(1).is_some_and(|n| line.contains(n)))
}

/// The files a line names, as the game's paks spell them, without the `_c` a compiled file ends in. The engine doesn't
/// always end its line before it begins the next, so a name ends where its extension does (`KNOWN`), not at a space.
fn named(line: &str) -> Vec<String> {
    const KNOWN: [&str; 14] = [".vmdl", ".vmesh", ".vphys", ".vseq", ".vagrp", ".vnmclip", ".vnmgraph", ".vnmskel", ".vmat", ".vtex", ".vpcf", ".vsnd", ".vsndevts", ".vdata"];
    let low = line.to_ascii_lowercase().replace('\\', "/");
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '.' | '-' | '+');
    let mut out = Vec::new();
    for word in low.split(|c| !part(c)).filter(|w| w.contains('/')) {
        // the longest extension that fits where one begins: `.vsndevts` before `.vsnd`
        let end = KNOWN.iter().filter_map(|k| word.find(k).map(|i| (i, i + k.len()))).min_by_key(|&(i, end)| (i, std::cmp::Reverse(end)));
        if let Some((_, end)) = end {
            out.push(word[..end].to_string());
        }
    }
    out
}

/// A line with each bare number and address as `#`. A number inside a name (`lash_02.vnmclip`) is part of the name.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '.' | '\\' | '-');
    for c in line.chars().chain(['\n']) {
        if part(c) {
            word.push(c);
            continue;
        }
        // a sentence's full stop is no part of its last number
        let digits = word.strip_prefix("0x").unwrap_or(&word).trim_end_matches('.');
        let hex = digits.len() >= 8 && digits.bytes().all(|b| b.is_ascii_hexdigit());
        let number = !digits.is_empty() && digits.bytes().any(|b| b.is_ascii_digit()) && digits.trim_end_matches("ms").trim_end_matches('s').bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'/'));
        out += if hex || number { "#" } else { &word };
        word.clear();
        if c != '\n' {
            out.push(c);
        }
    }
    out
}

/// Take out what the game's own scene does not repeat either, given how it compares with itself played again.
pub fn settle(found: &mut [Beside], own: &[Beside]) {
    for (f, o) in found.iter_mut().zip(own) {
        if o.changed > 0 {
            (f.first, f.changed, f.chance) = (None, 0, true);
        }
        f.chance |= o.poses.0 != o.poses.1;
    }
}

/// The complaints the mod's run has and the game's own has not. `ships` is the mod's files.
///
/// The engine has no one word for a file it can't read, so a list of words always misses one. But it has nothing to say
/// about a file of the mod's that it doesn't say of the game's own at the same path, whatever the words: such a line is a
/// complaint too.
pub fn new_complaints(own: &str, with: &str, ships: &BTreeSet<String>) -> Vec<String> {
    let had = complaints(own);
    let mut new: BTreeMap<String, String> = complaints(with).into_iter().filter(|(k, _)| !had.contains_key(k)).collect();
    let all: BTreeSet<String> = own.lines().map(|l| plain(l.trim())).collect();
    for l in with.lines().map(str::trim) {
        let key = plain(l);
        if !all.contains(&key) && !noise(l) && named(l).iter().any(|f| ships.contains(f)) {
            new.entry(key).or_insert_with(|| l.to_string());
        }
    }
    new.into_values().collect()
}

/// Whether a complaint can only be the mod's doing: it names a file the game doesn't have, one the mod ships or its
/// files name, so the game's own run couldn't have said it by chance. `theirs` is those files; `stock` says whether the
/// game has a file, by its source's name.
pub fn only_the_mods(line: &str, theirs: &BTreeSet<String>, stock: &dyn Fn(&str) -> bool) -> bool {
    named(line).iter().any(|f| theirs.contains(f) && !stock(f))
}

/// A mod's files as `new_complaints` wants them: a line names a file by its source's name.
pub fn ships<'a>(paths: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    paths.into_iter().map(|p| p.to_ascii_lowercase()).map(|p| p.strip_suffix("_c").map_or(p.clone(), str::to_string)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero() -> Hero {
        Hero { key: "hero_lash".into(), name: "Lash".into(), model: "models/heroes_wip/lash/lash.vmdl".into(), playable: true, id: 31, weapon: "gun".into(), melee: "fists".into(), abilities: vec!["slam".into(), "grapple".into(), "flog".into(), "ult".into()] }
    }

    /// A made-up record: one hero whose clock began at `from`, whose reload takes `reload` ticks.
    fn record(from: f64, index: u64, reload: i64, pose: &str) -> String {
        let t = |tick: i64| from + tick as f64 / RATE;
        [
            "{\"tick\":1,\"schema\":\"magician.headless-ticks/1\",\"world\":true}".to_string(),
            format!("{{\"tick\":9,\"time\":{},\"new\":{{\"{index}\":{{\"class\":\"P\",\"kind\":\"player\",\"name\":\"hero_lash\"}},\"{}\":{{\"class\":\"W\",\"kind\":\"weapon\",\"name\":\"gun\"}},\"{}\":{{\"class\":\"A\",\"kind\":\"slam\",\"name\":\"\"}}}},\"set\":{{\"{index}\":{{\"a.m_hModel\":\"models/heroes_wip/lash/lash.vmdl\",\"b.m_hGraphDefinitionAG2\":\"hero.vnmgraph+lash.vnmgraph\"}},\"{}\":{{\"m_iClip\":2,\"m_bInReload\":false}}}}}}", t(9), index + 1, index + 2, index + 1),
            "{\"tick\":10,\"mark\":\"shoot\"}".into(),
            "{\"tick\":11,\"did\":\"citadel_bot_shoot 1\"}".into(),
            format!("{{\"tick\":12,\"time\":{},\"set\":{{\"{}\":{{\"m_iClip\":1}},\"{index}\":{{\"pose\":\"{pose}\"}}}}}}", t(12), index + 1),
            format!("{{\"tick\":15,\"time\":{},\"set\":{{\"{}\":{{\"m_iClip\":0,\"m_bInReload\":true}}}}}}", t(15), index + 1),
            format!("{{\"tick\":{},\"time\":{},\"set\":{{\"{}\":{{\"m_iClip\":2,\"m_bInReload\":false}}}}}}", 15 + reload, t(15 + reload), index + 1),
            "{\"tick\":200,\"mark\":\"ability 1 (slam)\"}".into(),
            "{\"tick\":200,\"did\":\"citadel_bot_use_ability 1\"}".into(),
            format!("{{\"tick\":202,\"time\":{},\"set\":{{\"{}\":{{\"m_bInCastDelay\":true}}}}}}", t(202), index + 2),
            format!("{{\"tick\":212,\"time\":{0},\"set\":{{\"{1}\":{{\"m_bInCastDelay\":false,\"m_flCastCompletedTime\":{0},\"m_flCooldownStart\":{0},\"m_flCooldownEnd\":{2}}}}}}}", t(212), index + 2, t(212) + 8.0),
            "{\"tick\":213,\"did".into(),
        ]
        .join("\n")
    }

    #[test]
    fn two_runs_of_the_same_are_the_same_whatever_their_clocks_and_numbers() {
        let (a, b) = (read(&record(1.0, 206, 64, "aa:01")).unwrap(), read(&record(1.0625, 211, 64, "aa:01")).unwrap());
        assert_eq!(a.models.iter().collect::<Vec<_>>(), ["models/heroes_wip/lash/lash.vmdl"]);
        assert_eq!(a.graphs.len(), 1);
        let c = compare(&a, &b);
        assert_eq!(c.iter().map(|c| c.cue.as_str()).collect::<Vec<_>>(), ["shoot", "ability 1 (slam)"]);
        assert!(c.iter().all(|c| c.changed == 0 && c.first.is_none()), "{c:?}");
        assert_eq!(c[0].poses, (1, 1));
        assert_eq!(c[0].did, "2 shots, a reload of 1.00 s");
        assert_eq!(c[1].did, "1 cast, 0.16 s to cast, a cooldown of 8.00 s");
    }

    #[test]
    fn a_reload_that_takes_longer_is_said_with_both_ticks_and_a_pose_is_not_a_fault() {
        let (a, b) = (read(&record(1.0, 206, 64, "aa:01")).unwrap(), read(&record(1.0, 206, 80, "aa:02")).unwrap());
        let c = compare(&a, &b);
        assert_eq!(c[0].first.as_deref(), Some("gun m_bInReload: false at tick 68 in the game's own, false at tick 84 with the mod"));
        assert_eq!((c[0].changed, c[0].poses, c[1].changed), (4, (0, 1), 0));
    }

    #[test]
    fn what_the_game_does_not_repeat_is_not_the_mods() {
        let [a, again, with] = [64, 70, 80].map(|r| read(&record(1.0, 206, r, "aa:01")).unwrap());
        let mut c = compare(&a, &with);
        settle(&mut c, &compare(&a, &again));
        assert_eq!((c[0].changed, c[0].chance, c[1].chance), (0, true, false));
        let mut c = compare(&a, &with);
        settle(&mut c, &compare(&a, &a));
        assert!(c[0].changed > 0 && !c[0].chance, "the game repeats it, so it is the mod's");
    }

    /// A hero who comes at `came`, is told to swing at 200, and has a second charge `fills` ticks after coming.
    fn charging(came: i64, fills: i64) -> Record {
        let line = |tick: i64, rest: &str| format!("{{\"tick\":{tick},\"time\":{},{rest}}}", tick as f64 / RATE);
        read(
            &[
                line(came, "\"new\":{\"5\":{\"class\":\"P\",\"kind\":\"player\",\"name\":\"hero_lash\"},\"6\":{\"class\":\"A\",\"kind\":\"slam\",\"name\":\"\"}},\"set\":{\"6\":{\"m_iRemainingCharges\":1}}"),
                line(200, "\"mark\":\"melee\""),
                line(200, "\"did\":\"citadel_bot_melee 1\""),
                line(came + fills, "\"set\":{\"6\":{\"m_iRemainingCharges\":2}}"),
            ]
            .join("\n"),
        )
        .unwrap()
    }

    #[test]
    fn a_charge_that_fills_by_itself_is_told_from_when_the_hero_came() {
        let c = compare(&charging(21, 230), &charging(18, 230));
        assert_eq!((c[0].changed, c[0].first.as_deref()), (0, None), "it came three ticks sooner, and so did the charge");
        let c = compare(&charging(21, 230), &charging(18, 240));
        assert_eq!(c[0].changed, 2, "a charge that takes longer is still a change: {c:?}");
        let c = compare(&charging(18, 230), &charging(18, 240));
        assert_eq!(c[0].changed, 2, "{c:?}");
    }

    #[test]
    fn what_never_happened_with_the_mod_is_a_change() {
        let a = read(&record(1.0, 206, 64, "aa:01")).unwrap();
        let b = read(record(1.0, 206, 64, "aa:01").split("{\"tick\":200").next().unwrap()).unwrap();
        let c = compare(&a, &b);
        assert!(c[1].first.as_deref().unwrap().ends_with("never with the mod"), "{c:?}");
    }

    #[test]
    fn a_complaint_is_new_when_its_words_are() {
        let none = BTreeSet::new();
        let own = "12/26 05:46:01 Failed loading resource \"a/lash_01.vnmclip_c\" (ERROR_FILEOPEN: File not found)\nWarning: 12 things at 0x7fff1234\n[SteamNetSockets] Failed to connect\nall is well";
        let with = "12/26 05:47:59 Failed loading resource \"a/lash_01.vnmclip_c\" (ERROR_FILEOPEN: File not found)\nWarning: 14 things at 0x7fff9999\n12/26 05:47:59 Failed loading resource \"a/lash_02.vnmclip_c\" (ERROR_FILEOPEN: File not found)";
        assert_eq!(new_complaints(own, with, &none), ["12/26 05:47:59 Failed loading resource \"a/lash_02.vnmclip_c\" (ERROR_FILEOPEN: File not found)"]);
        assert!(new_complaints(with, with, &none).is_empty());
        let mine = ships(["a/lash_02.vnmclip_c", "a/lash.vmdl_c"]);
        let stock = |f: &str| f == "a/lash.vmdl";
        assert!(only_the_mods("Failed loading resource \"a/lash_02.vnmclip_c\"", &mine, &stock));
        assert!(!only_the_mods("Failed loading resource \"a/lash.vmdl_c\"", &mine, &stock), "the game has a file there too");
        assert!(!only_the_mods("Hero has no such attachment", &mine, &stock), "names nothing");
        assert!(new_complaints("", "AuthStatus (invalid):  Failed  (No response from server)", &none).is_empty(), "the network is cut off, with a mod or without");
    }

    #[test]
    fn a_line_about_a_file_of_the_mods_is_a_complaint_in_any_words() {
        let ships = ships(["models/heroes_staging/lash_v2/clips/lift.vnmclip_c", "models/heroes_wip/lash/lash.vmdl_c", "soundevents/hero/lash.vsndevts_c"]);
        // as the engine wrote them on 6965: the first runs on into the next line
        let clip = "12/26 05:47:59 Couldn't load KV3 for resource: models/heroes_staging/lash_v2/clips/lift.vnmclipLoaded hero 207/hero_lash";
        let model = "Bad KV3 data in control block for 'models/heroes_wip/lash/lash.vmdl':";
        for l in [clip, model] {
            assert_eq!(new_complaints("Loaded hero 207/hero_lash", l, &BTreeSet::new()), [l], "by its words");
        }
        // words nobody listed, and a compiled name with the other slash
        let odd = "Resource models\\heroes_wip\\lash\\lash.vmdl_c has 0 blocks";
        assert_eq!(new_complaints("", odd, &ships), [odd]);
        assert!(new_complaints("", odd, &BTreeSet::new()).is_empty());
        assert!(new_complaints(odd, odd, &ships).is_empty(), "the game's own file gets the same line");
        assert!(new_complaints("", "Resource models/heroes_wip/geist/geist.vmdl has 0 blocks", &ships).is_empty(), "not a file of the mod's");
        assert_eq!(named("x soundevents/hero/lash.vsndevts_c y"), ["soundevents/hero/lash.vsndevts"]);
        // the target that walks about looks where it likes
        assert!(new_complaints("", "CNavMesh::TestRayToMesh error.  Ray did not exit nav area.", &ships).is_empty());
    }

    #[test]
    fn the_table_of_complaints_holds_for_this_reader_too() {
        let (same, other): (Vec<_>, Vec<_>) = (rows("same").collect(), rows("other").collect());
        assert!(same.len() > 2 && other.len() > 1 && rows("word").count() > 10 && rows("noise").all(|r| matches!(r[0], "both" | "client" | "server") && r.len() == 2));
        for r in &same {
            assert!(complains(r[0]) && complains(r[1]));
            assert_eq!(plain(r[0]), plain(r[1]));
        }
        for r in &other {
            assert_ne!(plain(r[0]), plain(r[1]));
        }
        assert!(complains("Bad pose") && !complains("a forbad thing"));
        assert!(noise("a sound event of no hero") && !noise("PredictionError 3"), "the server's own noise, not the client's");
    }

    #[test]
    fn the_script_is_one_the_server_can_read_and_names_every_ability() {
        let s = script(&hero());
        for l in &s {
            headless::script::parse(l).unwrap();
        }
        for a in &hero().abilities {
            assert!(s.iter().any(|l| l.starts_with(&format!("@watch {a} "))));
        }
        assert!(s.contains(&"citadel_bot_use_ability 4".to_string()) && s.iter().filter(|l| l.starts_with("@scan hero_lash ")).count() == 1 + 8 * SCANS.len());
        assert!(settings(&hero()).contains(&"citadel_hero_testing_dummy_target 31".to_string()));
    }
}
