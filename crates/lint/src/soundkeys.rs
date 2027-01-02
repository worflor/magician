//! What of a sound event's settings is accounted for (M063, M064, M182). `deep::sound_events` holds an event's volume, reach
//! and base to Valve's. This holds every other key: the sounds it plays, by what is in them; how long it says they last; the
//! levels of its parts; when it starts, at what pitch, and how many of it may play. A key that is none of these is either known to
//! hide nothing (`HARMLESS`, with the reason beside each group) or said to be unread (M144). So a key no one has
//! thought of is said, never passed.
//!
//! Two events are compared as the game reads them: a key an event leaves to its base is the base's.

use crate::policy::FairPlay;
use resource::kv3::Value;
use resource::sound::Heard;
use std::collections::{BTreeMap, BTreeSet};

/// What comes of comparing two events files key by key.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Told {
    pub less: Vec<String>,
    pub more: Vec<String>,
    /// Cues that are heard much louder than Valve's: the event, and what of it.
    pub loud: Vec<(String, String)>,
    /// Keys that differ and are not read, and sounds that can't be measured.
    pub unread: Vec<String>,
}

/// Keys that take nothing from what a player hears, whatever they are set to.
const HARMLESS: &[&str] = &[
    // names and notes: which hero's lines these are, what is read ahead of time, whose beat it keeps
    "context_name", "preload_vsnds", "vsnd_selection_type", "sync_bpm", "syncpoints", "vsnd_files_track_name", "type", "base",
    // how it goes once it has been stopped, and the shape of a fade
    "volume_fade_out", "fade_type", "volume_enemy_targeting_boost_disable_update",
    // how wide it is and which way it comes from, not how loud: spread, a fold to one channel, the head's own shadow, the
    // shift of something that passes by
    "spread_max", "spread_min", "spread_max_value", "spread_min_value", "spread_max_value_neutral", "spread_max_value_opponent", "spread_max_value_player", "spread_max_value_team", "spread_value_attacker", "spread_value_victim", "mono_downmix_enabled", "mono_downmix_max_distance",
    "mono_downmix_min_distance", "hrtf_mix", "hrtf_on", "hrtf_on_neutral", "hrtf_on_opponent", "hrtf_on_player", "hrtf_on_team", "panner_mode", "doppler_factor", "doppler_on",
    // which of its sounds is chosen: every one of them is judged
    "recency_bias_max_scale", "recency_bias_min_scale",
    // held to Valve's by `deep::sound_events`, and below
    "volume", "vsnd_duration",
];

/// How a key is held to Valve's.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// Of what the event plays, by the cue it is part of: the event itself (empty), or one kept for an occasion
    /// (`low_ammo` for `vsnd_files_low_ammo` and `low_ammo_vol_offset_db`).
    Plays(String),
    /// A level in dB: less is quieter.
    Level,
    /// Seconds until it is heard.
    Wait,
    Pitch,
    /// How many may play, or how long before the next may.
    Limit,
    Unread,
}

/// Whether `before` different sounds of Valve's that have become one are a loss of what they told, of `changed` that are
/// other ones: a skin may well give two or three cues one sound.
pub(crate) fn is_one_hum(before: usize, changed: usize) -> bool {
    before >= 4 && before * 2 > changed
}

/// The parts of an event that sound together: its own sounds and those of its tracks. The first track is the event's
/// own sounds under another name, which only its level is written with.
const TRACK_FILES: &str = ".track_vsnd_files";
const TRACK_LEVELS: [&str; 3] = [".vsnd_track_vol_offset_db", ".vsnd_track_volume_rand_min", ".vsnd_track_volume_rand_max"];

/// The span a level is picked from at every play, in dB beside the event's own.
const RANDOM: [&str; 2] = ["volume_rand_min", "volume_rand_max"];

fn kind(k: &str) -> Kind {
    let has = |w: &str| k.contains(w);
    let track = k.starts_with("track_");
    if k == "vsnd_files" || RANDOM.contains(&k) || track && (k.ends_with(TRACK_FILES) || TRACK_LEVELS.iter().any(|t| k.ends_with(t))) {
        Kind::Plays(String::new())
    } else if let Some(cue) = k.strip_prefix("vsnd_files_").or_else(|| k.strip_suffix("_vol_offset_db").filter(|_| !track)) {
        Kind::Plays(cue.to_string())
    } else if track {
        Kind::Unread
    } else if (has("vol") || has("db")) && !["curve", "_ls", "velocity", "speed", "crossfade", "threshold", "enable", "scale", "amount", "blend", "time", "falloff", "gain_change", "filter", "floor", "gate", "fade_in", "mult", "distance", "progress", "low_priority"].iter().any(|w| has(w)) {
        Kind::Level
    } else if matches!(k, "delay" | "delay_rand_min" | "delay_rand_max" | "volume_fade_in" | "whizby_time_to_peak") {
        Kind::Wait
    } else if matches!(k, "pitch" | "pitch_rand_min" | "pitch_rand_max") {
        Kind::Pitch
    } else if matches!(k, "limiter_on" | "limiter_max" | "limiter_max_offset_player" | "block_duration") {
        Kind::Limit
    } else {
        Kind::Unread
    }
}

/// The most other events one stands on that are read. Valve's stand on a handful.
const BASES: usize = 64;

/// An event with what its bases give it, nearest first, and whether all of them were read. `events` gives an event of the
/// side it is on.
pub fn whole(event: &Value, events: &dyn Fn(&str) -> Option<Value>) -> (BTreeMap<String, Value>, bool) {
    let mut out: BTreeMap<String, Value> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut next = std::collections::VecDeque::from([event.clone()]);
    let mut all = true;
    while let Some(e) = next.pop_front() {
        for (k, v) in e.members() {
            out.entry(k.to_ascii_lowercase()).or_insert_with(|| v.clone());
        }
        for b in crate::deep::bases(e.get("base")) {
            if seen.len() == BASES {
                all &= seen.contains(&b);
            } else if seen.insert(b.clone()) {
                next.extend(events(&b));
            }
        }
    }
    (out, all)
}

/// Two values that say the same: numbers by what a 32-bit float holds.
fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => x as f32 == y as f32,
            (None, None) => match (a, b) {
                (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(Some(x), Some(y))),
                _ => a == b || a.as_bool().is_some_and(|x| Some(x) == b.as_bool()),
            },
            // a switch written as a number
            _ => a.as_bool().zip(b.as_bool()).is_some_and(|(x, y)| x == y),
        },
        // what a key left out stands for is the stack's to say, so one that is there and says nothing is still a change
        _ => false,
    }
}

/// How the replaced events of a file compare with Valve's in every key `deep::sound_events` does not read. `mine` and
/// `theirs` give an event of each side by name, `heard` what a sound of each side is measured to be (ours first), `changed`
/// whether the mod ships a sound of its own at a path.
#[allow(clippy::too_many_arguments)]
pub fn compare(ours: &Value, valve: &Value, fp: &FairPlay, mine: &dyn Fn(&str) -> Option<Value>, theirs: &dyn Fn(&str) -> Option<Value>, heard: &dyn Fn(bool, &str) -> Option<Result<Heard, String>>, shipped: &dyn Fn(&str) -> bool) -> Told {
    let mut out = Told::default();
    // the cues whose sounds are other ones now: the sounds they play, and what each played as Valve made it
    let mut played: BTreeMap<Vec<String>, (Vec<String>, Vec<(String, Vec<String>)>)> = BTreeMap::new();
    let mut changed = 0;
    for (name, ve) in valve.members() {
        let Some(oe) = ours.get(name) else { continue };
        let ((o, whole_o), (v, whole_v)) = (whole(oe, mine), whole(ve, theirs));
        if !(whole_o && whole_v) {
            out.unread.push(format!("{name}: it stands on more than {BASES} other events, and what the rest give it was not read"));
        }
        let keys: BTreeSet<&String> = o.keys().chain(v.keys()).filter(|k| !same(o.get(*k), v.get(*k))).collect();
        let mut unread: Vec<&str> = Vec::new();
        let mut cues: BTreeSet<String> = BTreeSet::new();
        let (mut waits, mut pitches, mut limits) = (false, false, false);
        // how much one level for an occasion (who hears it, how it is meant) adds to the event's own
        let mut raised = 0f64;
        let mut levels = keys.iter().any(|k| *k == "volume") || o.iter().any(|(k, x)| k.contains("vsnd_files") && crate::deep::vsnd_refs(x).iter().any(|p| shipped(p)));
        for k in keys {
            // a switch that keeps it from someone, and how far it carries, are held to Valve's by `deep::sound_events`
            let switch = |m: &BTreeMap<String, Value>| m.get(k).is_none_or(|x| x.as_bool().is_some() || matches!(x.as_f64(), Some(0.0 | 1.0)));
            // a number that is none is neither more nor less than any other, whatever is asked of it below
            if !HARMLESS.contains(&k.as_str()) && [&o, &v].iter().any(|m| m.get(k).and_then(Value::as_f64).is_some_and(|n| !n.is_finite())) {
                unread.push(k);
                continue;
            }
            if HARMLESS.contains(&k.as_str()) || k.ends_with(".vsnd_selection_type") || crate::deep::reach_is_ordered(k) || (k.starts_with("block_") && k != "block_duration" && switch(&o) && switch(&v)) {
                continue;
            }
            let num = |m: &BTreeMap<String, Value>| m.get(k).map_or(Some(0.0), Value::as_f64).filter(|n| n.is_finite());
            // a level written for sounds that neither side names is one more level
            let named = |cue: &str| cue.is_empty() || [&o, &v].iter().any(|m| m.contains_key(&format!("vsnd_files_{cue}")));
            match kind(k) {
                Kind::Plays(cue) if named(&cue) => {
                    levels = true;
                    cues.insert(cue);
                }
                Kind::Plays(_) | Kind::Level => match (num(&o), num(&v)) {
                    (Some(a), Some(b)) if a < b - fp.sound_volume_slack_db => out.less.push(format!("{name}: {k} {a} dB, Valve's {b}")),
                    (Some(a), Some(b)) if a > b + crate::mesh::rules::SOUND_LOUDER_SLACK_DB => {
                        levels = true;
                        raised = raised.max(a - b);
                        out.more.push(format!("{name}: {k} {a} dB, Valve's {b}"));
                    }
                    (Some(_), Some(_)) => {}
                    _ => unread.push(k),
                },
                Kind::Wait => waits = true,
                Kind::Pitch => pitches = true,
                Kind::Limit => limits = true,
                Kind::Unread => unread.push(k),
            }
        }
        for cue in &cues {
            sounds(name, cue, &o, &v, fp, heard, &mut out);
        }
        // which one of two the game takes is not known, and only the first was read
        let mut once = BTreeSet::new();
        if let Some((k, _)) = oe.members().iter().find(|(k, _)| !once.insert(k.to_ascii_lowercase())) {
            out.unread.push(format!("{name}: it sets {k} twice"));
        }
        if levels {
            let own = String::new();
            for cue in cues.iter().chain((!cues.contains("")).then_some(&own)) {
                if let Some(m) = louder(cue, &o, &v, raised, fp, heard) {
                    out.loud.push((name.clone(), format!("{name}: {m}")));
                    break;
                }
            }
        }
        // the length an event states is its sounds' as a rule, and those are measured (`sounds`): it is held to Valve's
        // where it says less than they last. A voice line is not judged by its length, as its file is not
        // (`deep::vsnd_compare`): Valve's own voices fail that against each other on 46% of shared lines (`magician corpus`)
        let speaks = v.get("vsnd_files").map(crate::deep::vsnd_refs).is_some_and(|f| !f.is_empty() && f.iter().all(|x| x.starts_with("sounds/vo/")));
        let states = |m: &BTreeMap<String, Value>| m.get("vsnd_duration").and_then(Value::as_f64);
        if let (false, Some(a), Some(b)) = (speaks, states(&o), states(&v)) {
            let lasts = total("", &o, true, heard).seconds;
            if a < b * fp.sound_duration_ratio && (lasts <= 0.0 || a + 0.06 < lasts * fp.sound_duration_ratio) {
                out.less.push(format!("{name}: plays {a:.2} s, Valve's {b:.2} s"));
            }
        }
        if cues.contains("") {
            // a cue is the same one when the bytes it plays are, whatever they are called
            let marks = |ours: bool, m: &BTreeMap<String, Value>| -> Vec<String> {
                let mut all: Vec<String> = m.get("vsnd_files").map(crate::deep::vsnd_refs).unwrap_or_default().into_iter().map(|p| match heard(ours, &p) { Some(Ok(h)) if h.mark != 0 => format!("{:016x}", h.mark), _ => p }).collect();
                all.sort();
                all.dedup();
                all
            };
            let (a, b) = (marks(true, &o), marks(false, &v));
            if a != b {
                changed += 1;
                let named = o.get("vsnd_files").map(crate::deep::vsnd_refs).unwrap_or_default();
                played.entry(a).or_insert_with(|| (named, Vec::new())).1.push((name.clone(), b));
            }
        }
        if waits {
            // it is heard at the latest once its longest delay is over and half of its fade has come in
            let wait = |m: &BTreeMap<String, Value>| get(m, "delay", 0.0).max(0.0) + get(m, "delay_rand_max", 0.0).max(0.0) + get(m, "volume_fade_in", 0.0).max(0.0) / 2.0 + get(m, "whizby_time_to_peak", 0.0).max(0.0);
            let (a, b) = (wait(&o), wait(&v));
            if a > b + fp.sound_late_seconds {
                out.less.push(format!("{name}: heard up to {a:.2} s after it starts (its delay and fade-in), Valve's {b:.2} s"));
            }
        }
        if pitches {
            let span = |m: &BTreeMap<String, Value>| {
                let p = get(m, "pitch", 1.0);
                (p + get(m, "pitch_rand_min", 0.0).min(0.0), p + get(m, "pitch_rand_max", 0.0).max(0.0))
            };
            let ((a, b), (c, d)) = (span(&o), span(&v));
            if a < c * fp.sound_pitch_ratio || b > d / fp.sound_pitch_ratio.max(1e-3) {
                out.less.push(format!("{name}: plays at {a:.2} to {b:.2} of its speed, Valve's at {c:.2} to {d:.2}: it is not heard as the same thing"));
            }
        }
        if limits {
            let most = |m: &BTreeMap<String, Value>| if m.get("limiter_on").and_then(|x| x.as_bool().or(x.as_f64().map(|n| n != 0.0))) == Some(true) { Some(get(m, "limiter_max", 0.0) + get(m, "limiter_max_offset_player", 0.0).min(0.0)) } else { None };
            match (most(&o), most(&v)) {
                (Some(a), b) if a < 1.0 && b.is_none_or(|b| b >= 1.0) => out.less.push(format!("{name}: its limiter lets {a} play at once, Valve's {}", b.map_or("sets no limit".into(), |b| format!("{b}")))),
                (Some(a), b) if b.is_none_or(|b| a < b) => out.less.push(format!("{name}: no more than {a} of it play at once, Valve's {}", b.map_or("sets no limit".into(), |b| format!("{b}")))),
                _ => {}
            }
            let (a, b) = (get(&o, "block_duration", 0.0), get(&v, "block_duration", 0.0));
            if a > b + fp.sound_late_seconds {
                out.less.push(format!("{name}: it is kept from playing again for {a} s, Valve's for {b}"));
            }
        }
        if !unread.is_empty() {
            let shown = unread.iter().take(4).copied().collect::<Vec<_>>().join(", ");
            let more = if unread.len() > 4 { format!(" and {} more", unread.len() - 4) } else { String::new() };
            out.unread.push(format!("{name}: {shown}{more} not as in Valve's"));
        }
    }
    // cues a player tells apart by ear that are now one and the same sound
    for (sounds, cues) in played.values() {
        let before: BTreeSet<&Vec<String>> = cues.iter().map(|c| &c.1).collect();
        if !sounds.is_empty() && is_one_hum(before.len(), changed) {
            out.less.push(format!("{} cues that are {} different sounds in Valve's are all {} now ({} and others): a player can't tell them apart", cues.len(), before.len(), sounds.iter().take(2).cloned().collect::<Vec<_>>().join(" and "), cues.iter().take(3).map(|c| c.0.as_str()).collect::<Vec<_>>().join(", ")));
        }
    }
    out
}

fn get(m: &BTreeMap<String, Value>, k: &str, d: f64) -> f64 {
    m.get(k).and_then(Value::as_f64).unwrap_or(d)
}

/// The most sounds of one list that are measured; past it the rest is said to be unread.
const MOST: usize = 256;

/// What a cue comes to with all of its parts at their levels.
#[derive(Default)]
struct Total {
    /// Its power on average over the sounds it picks from, and with the quietest of each part.
    mean: f64,
    least: f64,
    /// Its power with the loudest of each part.
    most: f64,
    /// `mean` and `most` of the sounds as an ear weighs them.
    ear_mean: f64,
    ear_most: f64,
    /// The quietest sound of the loudest part.
    quietest: String,
    /// Of the parts that are heard beside the loudest: how long the longest lasts at the least, and is heard, whether it
    /// starts over, and when the first is there at the latest.
    seconds: f64,
    sounding: f64,
    loops: bool,
    begins: f64,
    sounds: Vec<String>,
    /// What the event plays its own sounds at, on average and at the most, in dB.
    levels: (f64, f64),
    unread: Vec<String>,
}

fn total(cue: &str, m: &BTreeMap<String, Value>, ours: bool, heard: &dyn Fn(bool, &str) -> Option<Result<Heard, String>>) -> Total {
    // each part: its sounds, its level in dB on average, at the least and at the most
    let mut parts: Vec<(Vec<String>, f64, f64, f64)> = Vec::new();
    let [a, b] = RANDOM.map(|k| get(m, k, 0.0));
    let random = (a.min(b), a.max(b));
    let mut part = |files: &str, offset: f64, low: f64, high: f64| {
        let list = m.get(files).map(crate::deep::vsnd_refs).unwrap_or_default();
        let level = get(m, "volume", 0.0) + offset;
        let (low, high) = (low.min(high) + random.0, low.max(high) + random.1);
        parts.push((list, level + (low + high) / 2.0, level + low, level + high));
    };
    if cue.is_empty() {
        let of = |t: &str| TRACK_LEVELS.map(|k| get(m, &format!("{t}{k}"), 0.0));
        let [o, a, b] = of("track_1");
        part("vsnd_files", o, a, b);
        for k in m.keys().filter(|k| k.starts_with("track_") && k.ends_with(TRACK_FILES)) {
            let [o, a, b] = of(&k[..k.len() - TRACK_FILES.len()]);
            part(k, o, a, b);
        }
    } else {
        part(&format!("vsnd_files_{cue}"), get(m, &format!("{cue}_vol_offset_db"), 0.0), 0.0, 0.0);
    }
    let mut out = Total { levels: parts.first().map_or((0.0, 0.0), |p| (p.1, p.3)), ..Total::default() };
    let mut read: Vec<(f64, f64, String, Vec<Heard>)> = Vec::new();
    for (list, mean, low, high) in parts {
        if list.len() > MOST {
            out.unread.push(format!("{} sounds are more than are measured", list.len()));
        }
        let mut all: Vec<(String, Heard)> = Vec::new();
        for p in list.iter().take(MOST) {
            match heard(ours, p) {
                Some(Ok(h)) => all.push((p.clone(), h)),
                Some(Err(why)) => out.unread.push(format!("{p}: {why}")),
                // one that is nowhere is M030's
                None => {}
            }
        }
        out.sounds.extend(list);
        let Some((name, quiet)) = all.iter().map(|(p, h)| (p.clone(), h.loud)).min_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
        let power = |db: f64| 10f64.powf(db / 10.0);
        let level = all.iter().map(|(_, h)| h.loud * h.loud).sum::<f64>() / all.len() as f64 * power(mean);
        out.most += all.iter().map(|(_, h)| h.loud * h.loud).fold(0.0, f64::max) * power(high);
        out.ear_mean += all.iter().map(|(_, h)| h.ear * h.ear).sum::<f64>() / all.len() as f64 * power(mean);
        out.ear_most += all.iter().map(|(_, h)| h.ear * h.ear).fold(0.0, f64::max) * power(high);
        read.push((level, quiet * quiet * power(low), name, all.into_iter().map(|x| x.1).collect()));
    }
    out.mean = read.iter().map(|x| x.0).sum();
    out.least = read.iter().map(|x| x.1).sum();
    let loudest = read.iter().map(|x| x.0).fold(0.0, f64::max);
    out.quietest = read.iter().find(|x| x.0 == loudest).map(|x| x.2.clone()).unwrap_or_default();
    // a part 20 dB under the loudest is not what is heard
    let with: Vec<&Vec<Heard>> = read.iter().filter(|x| x.0 > 0.0 && x.0 >= loudest * 0.01).map(|x| &x.3).collect();
    let longest = |f: fn(&Heard) -> f64| with.iter().map(|l| l.iter().map(f).fold(f64::INFINITY, f64::min)).fold(0.0, f64::max);
    out.seconds = longest(|h| h.seconds);
    out.sounding = longest(|h| h.sounding);
    out.loops = with.iter().any(|l| l.iter().all(|h| h.loops));
    out.begins = with.iter().map(|l| l.iter().map(|h| h.begins).fold(0.0, f64::max)).fold(f64::INFINITY, f64::min);
    out
}

/// Whether one cue of an event is heard past the limit over Valve's: its levels, its parts' and what is in its sounds,
/// together, since each of them alone can stay under any limit. `raised` is what a level for an occasion adds.
fn louder(cue: &str, o: &BTreeMap<String, Value>, v: &BTreeMap<String, Value>, raised: f64, fp: &FairPlay, heard: &dyn Fn(bool, &str) -> Option<Result<Heard, String>>) -> Option<String> {
    let whose = if cue.is_empty() { String::new() } else { format!(" ({cue})") };
    let (a, mut b) = (total(cue, o, true, heard), total(cue, v, false, heard));
    if !cue.is_empty() && b.sounds.is_empty() {
        // a sound for an occasion Valve has none for: it is heard beside Valve's own, or in its place
        b = total("", v, false, heard);
    }
    // one that names no sound is played with one the game picks, at its level all the same
    if a.sounds.is_empty() && !(b.sounds.is_empty() && cue.is_empty()) {
        return None;
    }
    let level = (a.levels.0 - b.levels.0).max(a.levels.1 - b.levels.1);
    let silent = resource::sound::SILENCE.powi(2);
    let db = |x: f64, y: f64| 10.0 * (x.max(1e-12) / y.max(1e-12)).log10();
    let (by, ear) = if !a.unread.is_empty() || !b.unread.is_empty() || a.quietest.is_empty() || b.quietest.is_empty() {
        // what can't be measured, or is in neither pak, is said elsewhere; the level it is played at is known all the same
        (level, level)
    } else if b.most <= silent {
        return (a.most > silent).then(|| format!("it plays {}, and Valve's plays silence{whose}", a.sounds.first().map_or("a sound", String::as_str)));
    } else {
        let ear = |x: f64, y: f64| db(x.max(silent), y.max(silent));
        (db(a.mean, b.mean).max(db(a.most, b.most)), ear(a.ear_mean, b.ear_mean).max(ear(a.ear_most, b.ear_most)))
    };
    let (by, ear) = (by + raised, ear + raised);
    if by > fp.sound_louder_db {
        return Some(format!("it is heard {by:.1} dB louder than Valve's{whose}"));
    }
    (ear > fp.sound_ear_db).then(|| format!("to an ear it is {ear:.1} dB louder than Valve's{whose}"))
}

/// What one cue of an event plays on both sides, by what is in the sounds and at the levels the event plays them.
fn sounds(name: &str, cue: &str, o: &BTreeMap<String, Value>, v: &BTreeMap<String, Value>, fp: &FairPlay, heard: &dyn Fn(bool, &str) -> Option<Result<Heard, String>>, out: &mut Told) {
    use crate::mesh::rules::{HEARD_SLACK_DB, SOUND_ODD_ONE_DB, SOUND_SOUNDING_RATIO};
    let (a, b) = (total(cue, o, true, heard), total(cue, v, false, heard));
    let silent = resource::sound::SILENCE.powi(2);
    let whose = if cue.is_empty() { String::new() } else { format!(" ({cue})") };
    let unknown = |out: &mut Told, whys: &[String]| out.unread.push(format!("{name}: what it plays could not be measured{whose} ({})", whys.iter().take(2).cloned().collect::<Vec<_>>().join("; ")));
    if b.sounds.is_empty() && cue.is_empty() {
        if let Some(first) = a.sounds.first() {
            out.unread.push(format!("{name}: it plays {first}, and Valve's names no sound: what the game plays for it is not known"));
        } else if a.levels.0 < b.levels.0 - fp.sound_volume_slack_db {
            out.less.push(format!("{name}: it is played at {:.1} dB on average, Valve's at {:.1}", a.levels.0, b.levels.0));
        }
        return;
    }
    if b.sounds.is_empty() {
        // a sound for an occasion Valve has none for: whether it is one more or takes another's place is the stack's to say
        if !a.sounds.is_empty() {
            let own = total("", o, true, heard);
            if !a.unread.is_empty() || a.mean < own.mean {
                out.unread.push(format!("{name}: it has sounds for '{cue}', where Valve's has none, and they are quieter than its own: whether they play in their place is not known"));
            }
        }
        return;
    }
    if !b.unread.is_empty() {
        return unknown(out, &b.unread);
    }
    // where Valve names silence (`sounds/common/null.vsnd`) there is nothing to lose
    if b.mean <= silent {
        return;
    }
    if a.sounds.is_empty() {
        out.less.push(format!("{name}: plays no sound{whose}, Valve's {} ({})", b.sounds.len(), b.sounds.first().map_or("", String::as_str)));
        return;
    }
    if !a.unread.is_empty() {
        return unknown(out, &a.unread);
    }
    let db = |x: f64, y: f64| 10.0 * (x.max(1e-12) / y.max(1e-12)).log10();
    let (mean, least) = (db(a.mean, b.mean), db(a.least, b.least));
    if a.mean <= silent {
        out.less.push(if a.quietest.is_empty() { format!("{name}: none of the sounds it plays is there{whose}") } else { format!("{name}: what it plays is silent{whose} ({})", a.quietest) });
        return;
    }
    if mean < -fp.sound_peak_slack_db - HEARD_SLACK_DB {
        out.less.push(format!("{name}: its sounds play {:.1} dB quieter than Valve's{whose}", -mean));
    } else if least < -SOUND_ODD_ONE_DB && b.least > silent {
        out.less.push(format!("{name}: {} plays {:.1} dB quieter than the quietest of Valve's{whose}", a.quietest, -least));
    }
    if b.loops && !a.loops {
        out.less.push(format!("{name}: its sound plays once, for {:.2} s, and Valve's starts over until the game stops it{whose}", a.seconds));
    }
    let voice = b.sounds.iter().all(|x| x.starts_with("sounds/vo/"));
    if !voice && !b.loops && a.seconds + 0.06 < b.seconds * fp.sound_duration_ratio {
        out.less.push(format!("{name}: its sounds are {:.2} s long, Valve's {:.2} s{whose}", a.seconds, b.seconds));
    } else if a.sounding < b.sounding * SOUND_SOUNDING_RATIO {
        out.less.push(format!("{name}: it is heard for {:.2} s of its length, Valve's for {:.2} s{whose}", a.sounding, b.sounding));
    }
    if a.begins > b.begins + fp.sound_late_seconds {
        out.less.push(format!("{name}: it is silent for its first {:.2} s, Valve's for {:.2}{whose}", a.begins, b.begins));
    }
}

/// Music events whose `sync_bpm` is zero (`citadel_music` never starts when `sync_bpm` is `[0.0]`). Verified 0/161 across
/// Valve's sound event files.
pub fn music_problems(events: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for (name, ev) in events.members() {
        let Some(bpm) = ev.get("sync_bpm") else { continue };
        let zero = match bpm {
            Value::Array(items) => !items.is_empty() && items.iter().all(|x| x.as_f64() == Some(0.0)),
            _ => bpm.as_f64() == Some(0.0),
        };
        if zero {
            out.push(format!("{name}: sync_bpm is 0; a queued citadel_music event with sync_bpm 0 never starts"));
        }
    }
    out
}
