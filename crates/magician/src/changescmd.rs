//! `magician changes`: what a mod changed in a file, against Valve's at the same path. The counterpart of
//! `material diff` and `mesh --against valve` for what those do not read: effects (`.vpcf_c`), sound events
//! (`.vsndevts_c`), sounds (`.vsnd_c`) and their stacks (`.vsndstck_c`), the snapshots effects start from (`.vsnap_c`),
//! animation clips (`.vnmclip_c`) and game data (`.vdata_c` and the other files that hold only data). A whole pak lists every such file it replaces.
//!
//! An effect also says what a player reads from it (`lint::cue`: how many layers, how far, how solid, how long, with
//! its children) on both sides, and a sound its length and level by its samples, because a list of values does not.

use crate::gamefiles::GameFiles;
use crate::jsonout::{arr, Obj};
use lint::changes::{self, Change, Changes};
use lint::cue;
use resource::kv3::Value;
use resource::sound::heard;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "changes <a> [<b> | --against valve] [--verbose] [--json] (`magician help changes`)";
/// How many values of a file are listed without `--verbose`.
const LISTED: usize = 12;
/// The least a bone moves to be named: a clip compiled twice from one source differs by less.
const TURN: f64 = 0.5;
const SHIFT: f64 = 0.05;
const SCALE: f64 = 0.01;
const ROOT_MOVE: f64 = 0.5;

/// The kinds of file read here, by what they are called.
fn kind_of(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next().unwrap_or("");
    match ext {
        "vpcf_c" => Some("effect"),
        "vsndevts_c" => Some("sound event file"),
        "vsndstck_c" => Some("sound stack file"),
        "vsnd_c" => Some("sound"),
        "vsnap_c" => Some("snapshot"),
        "vnmclip_c" => Some("animation clip"),
        e if lint::DATA_EXTS.contains(&e) => Some("game data"),
        _ => None,
    }
}

pub fn reads(path: &str) -> bool {
    kind_of(path).is_some()
}

/// Every value that differs between two versions of a file this reads. `read_a` and `read_b` resolve files referenced by
/// each side (a clip's skeleton, an effect's children, a sound event's sounds).
pub fn values(
    path: &str,
    a: &[u8],
    b: &[u8],
    read_a: &dyn Fn(&str) -> Option<Vec<u8>>,
    read_b: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Changes, String> {
    let c = compare_with(path, "", a, "", b, read_a, read_b)?;
    let mut out = c.changes;
    let mut head: Vec<Change> = Vec::new();
    if let Some((x, y)) = c.reads.filter(|(x, y)| x != y) {
        head.push(Change { path: c.kind.into(), ours: Some(x), valve: Some(y), art: false });
    }
    for l in c.less {
        head.push(Change { path: format!("shows less: {l}"), ours: None, valve: None, art: false });
    }
    for l in c.louder {
        head.push(Change { path: format!("louder: {l}"), ours: None, valve: None, art: false });
    }
    for u in c.unjudged {
        head.push(Change { path: format!("not judged: {u}"), ours: None, valve: None, art: false });
    }
    for (n, d, u, s) in c.moved {
        let line = if s >= SCALE {
            format!("{n} held up to {d:.1} degrees, {u:.2} units and scale {s:.2} elsewhere")
        } else {
            format!("{n} held up to {d:.1} degrees and {u:.2} units elsewhere")
        };
        head.push(Change { path: line, ours: None, valve: None, art: false });
    }
    out.list.splice(0..0, head);
    Ok(out)
}

/// What reads a file this does not.
fn elsewhere(path: &str) -> String {
    match path.rsplit('.').next().unwrap_or("") {
        "vmat_c" | "vmat" => format!("{path}: `magician material diff` compares materials"),
        "vmdl_c" | "vmdl" => format!("{path}: `magician mesh <pak> <model>` compares models"),
        _ => format!("{path}: changes reads effects (.vpcf_c), sound events (.vsndevts_c), sounds (.vsnd_c), sound stacks (.vsndstck_c), particle snapshots (.vsnap_c), animation clips (.vnmclip_c) and game data (.vdata_c and the like), compiled"),
    }
}

/// Where one side's files come from: a pak or nothing, then the game.
struct Side {
    pak: Option<vpk::Vpk>,
    game: bool,
}

struct Loaded {
    path: String,
    label: String,
    data: Vec<u8>,
    side: Side,
}

fn load(spec: &str, game: &GameFiles) -> Result<Loaded, crate::Stop> {
    let lower = spec.to_ascii_lowercase();
    if let Some(p) = spec.strip_prefix("valve:") {
        let path = lint::deep::compiled(p);
        let data = lint::Game::read(game, &path).ok_or_else(|| format!("the game has no {path}"))?;
        return Ok(Loaded { label: format!("Valve's {path}"), path, data, side: Side { pak: None, game: true } });
    }
    if let Some(i) = lower.find(".vpk:") {
        let (vp, rest) = (spec.get(..i + 4).unwrap_or(spec), spec.get(i + 5..).unwrap_or(""));
        let pak = vpk::Vpk::open(vp).map_err(|e| format!("{vp}: {e}"))?;
        let path = crate::pak_path(&|x| pak.find(x).is_some(), rest);
        let e = pak.find(&path).ok_or_else(|| crate::not_in(&path, Path::new(vp)))?;
        let data = pak.read(e).map_err(|e| e.to_string())?;
        return Ok(Loaded { label: format!("{path} in {vp}"), path, data, side: Side { pak: Some(pak), game: true } });
    }
    let data = std::fs::read(spec).map_err(|e| format!("{spec}: {e}"))?;
    // the game path of a loose file: from its last folder named like one of the game's
    let clean = lower.replace('\\', "/");
    let tops = ["particles/", "soundevents/", "soundstacks/", "sounds/", "scripts/", "models/", "materials/", "animation/", "animgraphs/"];
    let path = tops.iter().filter_map(|t| clean.rfind(&format!("/{t}")).map(|i| i + 1).or_else(|| clean.starts_with(t).then_some(0))).max().and_then(|i| clean.get(i..)).unwrap_or(&clean).to_string();
    Ok(Loaded { label: spec.to_string(), path, data, side: Side { pak: None, game: true } })
}

/// One file compared.
struct Compared {
    path: String,
    kind: &'static str,
    a: String,
    b: String,
    /// What a player reads from each side, when there is a measure of it.
    reads: Option<(String, String)>,
    /// What the fair-play rules make of it, in the default policy's limits.
    less: Vec<String>,
    /// What of a sound is heard much louder or further.
    louder: Vec<String>,
    unjudged: Vec<String>,
    /// A clip's bones that are held other than in b: name, degrees, units, scale.
    moved: Vec<(String, f64, f64, f64)>,
    changes: Changes,
}

impl Compared {
    fn differ(&self) -> usize {
        self.changes.len() + self.moved.len() + self.less.len() + self.louder.len()
    }
}

/// The data of a file: a sound keeps its own in `CTRL`.
fn tree(path: &str, data: &[u8]) -> Result<Value, String> {
    let tag = if path.ends_with(".vsnd_c") { b"CTRL" } else { b"DATA" };
    match resource::kv3_block(data, tag) {
        Some(Ok(v)) => Ok(v),
        Some(Err(e)) => Err(format!("{path}: its data did not decode ({e})")),
        None => Err(format!("{path}: no data block that this reads")),
    }
}

fn sound_words(v: &Value, data: &[u8]) -> String {
    let (dur, peak) = lint::deep::vsnd_measure(v);
    let mut out = Vec::new();
    out.extend(dur.map(|d| format!("{d:.2} s")));
    out.extend(peak.map(|p| if p > 0.0 { format!("peak {:.1} dB", 20.0 * p.log10()) } else { "peak silent".to_string() }));
    out.extend(lint::deep::vsnd_format(v).map(|(rate, ch, _)| format!("{rate} Hz, {ch} channel(s)")));
    out.push(match heard(data) {
        Ok(h) if h.peak <= resource::sound::SILENCE => format!("{:.2} s of samples, silent", h.seconds),
        Ok(h) => format!("{:.2} s of samples, heard for {:.2} s from {:.2} s on, loudest {:.1} dB", h.seconds, h.sounding, h.begins, 20.0 * h.peak.log10()),
        Err(e) => format!("samples not read: {e}"),
    });
    out.join(", ")
}

/// A block's bytes, none where there is no such block.
fn block<'a>(data: &'a [u8], tag: &[u8; 4]) -> &'a [u8] {
    resource::parse(data).ok().and_then(|r| r.block(tag).map(|b| resource::block_bytes(data, b))).unwrap_or(&[])
}

fn clip_words(v: &Value) -> String {
    let frames = v.get("m_compressedPoseOffsets").map(|o| o.numbers().len()).unwrap_or(0).max(1);
    format!("{:.2} s in {frames} frame(s){}", v.get("m_flDuration").and_then(Value::as_f64).unwrap_or(0.0), if v.get("m_bIsAdditive").and_then(Value::as_bool) == Some(true) { ", laid over another pose" } else { "" })
}

fn db_text(v: f64) -> String {
    if v <= resource::sound::SILENCE {
        "silent".into()
    } else {
        format!("{:.1} dB", 20.0 * v.log10())
    }
}

fn heard_words(h: &resource::sound::Heard, bytes: usize) -> String {
    format!(
        "{:.2} s, loud {}, ear {}, peak {} ({bytes} bytes)",
        h.seconds,
        db_text(h.loud),
        db_text(h.ear),
        db_text(h.peak),
    )
}

fn root_motion_delta(x: &Value, y: &Value) -> Option<Change> {
    let frames = |v: &Value| -> Vec<[f64; 3]> {
        v.get("m_rootMotion")
            .and_then(|r| r.get("m_transforms"))
            .map(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .map(|t| {
                let n = t.numbers();
                [n.first().copied().unwrap_or(0.0), n.get(1).copied().unwrap_or(0.0), n.get(2).copied().unwrap_or(0.0)]
            })
            .collect()
    };
    let (a, b) = (frames(x), frames(y));
    if a.is_empty() && b.is_empty() {
        return None;
    }
    let at = |list: &[[f64; 3]], i: usize, n: usize| -> [f64; 3] {
        if list.is_empty() {
            return [0.0; 3];
        }
        if list.len() == 1 {
            return list[0];
        }
        let j = if n > 1 { (i as f64 / (n - 1) as f64 * (list.len() - 1) as f64).round() as usize } else { 0 };
        list.get(j).copied().unwrap_or([0.0; 3])
    };
    let n = a.len().max(b.len());
    let (mut max_xy, mut max_z, mut az, mut bz) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..n {
        let (p, q) = (at(&a, i, n), at(&b, i, n));
        let xy = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
        let dz = (p[2] - q[2]).abs();
        max_xy = max_xy.max(xy);
        if dz > max_z {
            max_z = dz;
            (az, bz) = (p[2], q[2]);
        }
    }
    if max_xy < ROOT_MOVE && max_z < ROOT_MOVE {
        return None;
    }
    Some(Change {
        path: format!("root motion differs (up to {max_z:.1} units vertical, {max_xy:.1} horizontal)"),
        ours: Some(format!("z {az:.1}")),
        valve: Some(format!("z {bz:.1}")),
        art: false,
    })
}

fn compare(a: &Loaded, b: &Loaded, game: &GameFiles) -> Result<Compared, String> {
    let bytes = |l: &Loaded, p: &str| -> Option<Vec<u8>> {
        l.side.pak.as_ref().and_then(|v| v.find(p).and_then(|e| v.read(e).ok())).or_else(|| if l.side.game { lint::Game::read(game, p) } else { None })
    };
    compare_with(&a.path, &a.label, &a.data, &b.label, &b.data, &|p| bytes(a, p), &|p| bytes(b, p))
}

fn compare_with(
    path: &str,
    label_a: &str,
    data_a: &[u8],
    label_b: &str,
    data_b: &[u8],
    read_a: &dyn Fn(&str) -> Option<Vec<u8>>,
    read_b: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Compared, String> {
    let kind = kind_of(path).ok_or_else(|| elsewhere(path))?;
    let (x, y) = (tree(path, data_a)?, tree(path, data_b)?);
    let fp = lint::policy::DEFAULT;
    let (mut reads, mut less, mut louder, mut unjudged, mut moved) = (None, Vec::new(), Vec::new(), Vec::new(), Vec::new());
    match kind {
        "effect" => {
            let measure = |read: &dyn Fn(&str) -> Option<Vec<u8>>, v: &Value| {
                let system = |p: &str| read(p).and_then(|d| resource::kv3_block(&d, b"DATA")).and_then(Result::ok);
                cue::measure(path, v, &cue::Files { system: &system, bytes: read, pictures: &cue::Measured::default(), shine: cue::brightest })
            };
            let (m, n) = (measure(read_a, &x), measure(read_b, &y));
            let v = cue::compare(&m, &n, &fp);
            reads = Some((cue::what(&m), cue::what(&n)));
            (less, unjudged) = (v.lost, v.unjudged);
        }
        "sound" => {
            reads = Some((sound_words(&x, data_a), sound_words(&y, data_b)));
            let voice = path.starts_with("sounds/vo/");
            less = lint::deep::vsnd_compare(&x, &y, &fp, voice).0;
            match (heard(data_a), heard(data_b)) {
                (Ok(m), Ok(n)) => less.extend(lint::deep::heard_compare(&m, &n, &fp, voice)),
                (Err(e), _) => unjudged.push(format!("what a plays: {e}")),
                (_, Err(e)) => unjudged.push(format!("what b plays: {e}")),
            }
            less.extend(resource::sound::disagrees(data_a));
        }
        "sound event file" => {
            // a base in another file is the same on both sides unless an event names another one
            let (mine, theirs) = (|n: &str| x.get(n).cloned(), |n: &str| y.get(n).cloned());
            let play = |ours: bool, p: &str| (if ours { read_a(p) } else { read_b(p) }).map(|d| heard(&d));
            let (quieter, _, far) = lint::deep::sound_events(&x, &y, &fp, &mine, &theirs);
            let told = lint::soundkeys::compare(&x, &y, &fp, &mine, &theirs, &play, &|p| read_a(p) != read_b(p));
            louder = told.loud.into_iter().map(|(_, m)| m).chain(far).collect();
            less = quieter.into_iter().chain(told.less).collect();
            unjudged = told.unread;
        }
        "snapshot" => {
            reads = Some((lint::effectfiles::snapshot_words(data_a), lint::effectfiles::snapshot_words(data_b)));
            let v = lint::effectfiles::snapshot(data_a, data_b, &fp);
            (less, unjudged) = (v.lost, v.unjudged);
        }
        "animation clip" => {
            reads = Some((clip_words(&x), clip_words(&y)));
            match lint::carry::clip_moves_full(&x, &y, TURN, SHIFT, SCALE) {
                Ok(m) => {
                    let skeleton = x.get("m_skeleton").or_else(|| y.get("m_skeleton")).and_then(Value::as_str).unwrap_or("");
                    let skel_path = lint::deep::compiled(skeleton);
                    let names = read_a(&skel_path).or_else(|| read_b(&skel_path)).map(|d| lint::carry::bone_names(&d)).unwrap_or_default();
                    moved = m.into_iter().map(|(i, d, u, s)| (names.get(i).cloned().unwrap_or_else(|| format!("bone {i}")), d, u, s)).collect();
                }
                Err(e) => unjudged.push(format!("which bones move: {e}")),
            }
        }
        _ => {}
    }
    // the editor's preview of an effect, which the game never reads; a clip's packed poses and a sound's envelope are
    // read above and say nothing number by number
    let skip = |k: &str| {
        k == "m_controlPointConfigurations"
            || kind == "animation clip" && matches!(k, "m_compressedPoseData" | "m_compressedPoseOffsets" | "m_trackCompressionSettings")
            || kind == "sound" && k == "m_pEnvelopeAnalyzer"
            || k.starts_with('_') && k != "_class"
    };
    let mut changes = changes::between(&x, &y, &skip);
    if kind == "animation clip" {
        if let Some(rm) = root_motion_delta(&x, &y) {
            changes.list.insert(0, rm);
        }
    }
    if kind == "sound" {
        let points = |v: &Value| v.at("m_pEnvelopeAnalyzer.m_curve.m_spline").map(|s| s.as_array().len()).unwrap_or(0);
        let whole = changes::between(x.get("m_pEnvelopeAnalyzer").unwrap_or(&Value::Null), y.get("m_pEnvelopeAnalyzer").unwrap_or(&Value::Null), &|_| false);
        if !whole.is_empty() {
            changes.list.push(Change { path: "m_pEnvelopeAnalyzer".into(), ours: Some(format!("its loudness over time, {} points", points(&x))), valve: Some(format!("another, {} points", points(&y))), art: false });
        }
    }
    // what lies outside the block that is compared value by value
    match kind {
        "sound" => {
            let (m, n) = (resource::sound::samples(data_a), resource::sound::samples(data_b));
            if m != n {
                let (ha, hb) = (heard(data_a), heard(data_b));
                let (sa, sb) = match (ha, hb) {
                    (Ok(ha), Ok(hb)) => (heard_words(&ha, m.len()), heard_words(&hb, n.len())),
                    _ => (format!("{} bytes", m.len()), format!("other ones, {} bytes", n.len())),
                };
                changes.list.push(Change { path: "samples".into(), ours: Some(sa), valve: Some(sb), art: false });
            }
        }
        "snapshot" => {
            let (m, n) = (block(data_a, b"SNAP"), block(data_b, b"SNAP"));
            if m != n {
                changes.list.push(Change { path: "points".into(), ours: Some(format!("{} bytes", m.len())), valve: Some(format!("other ones, {} bytes", n.len())), art: false });
            }
        }
        _ => {}
    }
    Ok(Compared { path: path.to_string(), kind, a: label_a.to_string(), b: label_b.to_string(), reads, less, louder, unjudged, moved, changes })
}

fn state(c: &Change) -> &'static str {
    match (&c.ours, &c.valve) {
        (Some(_), None) => "only-a",
        (None, Some(_)) => "only-b",
        _ => "differs",
    }
}

fn to_json(c: &Compared) -> String {
    let mut o = Obj::new().str("path", &c.path).str("kind", c.kind).str("a", &c.a).str("b", &c.b);
    if let Some((x, y)) = &c.reads {
        o = o.str("a_shows", x).str("b_shows", y);
    }
    o.strs("shows_less", &c.less)
        .strs("louder", &c.louder)
        .strs("not_judged", &c.unjudged)
        .int("differ", c.differ() as i64)
        .int("not_listed", c.changes.more as i64)
        .raw("bones", arr(c.moved.iter().map(|(n, d, u, s)| Obj::new().str("name", n).num("degrees", *d).num("units", *u).num("scale", *s).build())))
        .raw("rows", arr(c.changes.list.iter().map(|r| Obj::new().str("name", &r.path).str("state", state(r)).opt_str("a", r.ours.as_deref()).opt_str("b", r.valve.as_deref()).build())))
        .build()
}

fn print(c: &Compared, verbose: bool) {
    outln!("a\t{}", c.a);
    outln!("b\t{}", c.b);
    if let Some((x, y)) = &c.reads {
        outln!("a {}\t{x}", match c.kind { "effect" => "shows", "snapshot" => "holds", _ => "plays" });
        outln!("b {}\t{y}", match c.kind { "effect" => "shows", "snapshot" => "holds", _ => "plays" });
    }
    for l in &c.less {
        outln!("less\t{l}");
    }
    for l in &c.louder {
        outln!("louder\t{l}");
    }
    for u in &c.unjudged {
        outln!("not judged\t{u}");
    }
    let shown = if verbose { c.changes.list.len() } else { LISTED };
    let bones = if verbose { c.moved.len() } else { LISTED };
    for (n, d, u, s) in c.moved.iter().take(bones) {
        if *s >= SCALE {
            outln!("moved\t{n}\tup to {d:.1} degrees\t{u:.2} units\tscale {s:.2}");
        } else {
            outln!("moved\t{n}\tup to {d:.1} degrees\t{u:.2} units");
        }
    }
    if c.moved.len() > bones {
        outln!("moved\tand {} more bone(s)\t\t", c.moved.len() - bones);
    }
    for r in c.changes.list.iter().take(shown) {
        outln!("{}\t{}\t{}\t{}", state(r), r.path, r.ours.as_deref().unwrap_or("-"), r.valve.as_deref().unwrap_or("-"));
    }
    if c.kind == "animation clip" {
        outln!("{} bone(s) are held other than in b (by {TURN} degrees, {SHIFT} units or scale {SCALE} at some moment)", c.moved.len());
    }
    let left = c.changes.len().saturating_sub(shown);
    outln!("{} {}value(s) of this {} differ{}", c.changes.len(), if c.kind == "animation clip" { "other " } else { "" }, c.kind, if left > 0 && !verbose { format!(" ({left} more: --verbose or --json lists them)") } else if left > 0 { format!(" ({left} more than are listed)") } else { String::new() });
}

pub fn cmd_changes(args: &[String]) -> crate::R {
    let pos = crate::positional(args);
    let a = pos.first().ok_or(USAGE)?;
    let against = crate::flag(args, "--against");
    if pos.len() > 2 {
        return Err(crate::Stop::Usage(format!("changes takes one or two files: {USAGE}")));
    }
    match (pos.get(1), against.as_deref()) {
        (Some(_), Some(_)) => return Err(crate::Stop::Usage("changes takes a second file or --against valve, not both".into())),
        (None, Some(o)) if o != "valve" => return Err(crate::Stop::Usage(format!("--against {o}: the only file changes compares against by name is valve; give a second file instead"))),
        _ => {}
    }
    let json = !crate::TEXT.load(std::sync::atomic::Ordering::Relaxed);
    let verbose = args.iter().any(|x| x == "--verbose");
    // two files of one's own need no game; without one, a child or a texture neither side ships is unread, and said so
    let valves = pos.len() < 2 || pos.iter().any(|p| p.starts_with("valve:"));
    let game = match crate::game_dir(args) {
        Ok(g) => GameFiles::open(&g, None),
        Err(e) if valves => return Err(e.into()),
        Err(_) => GameFiles::open(Path::new(""), None),
    };
    let mut out: Vec<Compared> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut unread = 0;
    let whole = a.to_ascii_lowercase().ends_with(".vpk");
    if whole {
        if pos.len() > 1 {
            return Err(crate::Stop::Usage("a whole pak is compared with Valve's files; to compare two files name each as <pak>:<path>".into()));
        }
        let pak = vpk::Vpk::open(a.as_str()).map_err(|e| format!("{a}: {e}"))?;
        let mut paths: Vec<String> = pak.entries.iter().map(|e| e.path.clone()).collect();
        paths.sort();
        drop(pak);
        for p in paths {
            let Some(valve) = lint::Game::read(&game, &p) else { continue };
            if kind_of(&p).is_none() {
                unread += 1;
                continue;
            }
            let mine = load(&format!("{a}:{p}"), &game)?;
            if mine.data == valve {
                continue;
            }
            let theirs = Loaded { label: format!("Valve's {p}"), path: p.clone(), data: valve, side: Side { pak: None, game: true } };
            match compare(&mine, &theirs, &game) {
                Ok(c) => out.push(c),
                Err(e) => failed.push(e),
            }
        }
    } else {
        let mine = load(a, &game)?;
        if kind_of(&mine.path).is_none() {
            return Err(elsewhere(&mine.path).into());
        }
        let theirs = match pos.get(1) {
            Some(b) => load(b, &game)?,
            None => load(&format!("valve:{}", mine.path), &game).map_err(|_| format!("{} is a new file: Valve ships none at its path, so there is nothing to compare it with. Give the file it was made from too (`changes <a> valve:<path>`)", mine.path))?,
        };
        if kind_of(&theirs.path) != kind_of(&mine.path) {
            return Err(crate::Stop::Usage(format!("{} and {} are not the same kind of file", mine.path, theirs.path)));
        }
        out.push(compare(&mine, &theirs, &game)?);
    }
    let differ = out.iter().filter(|c| c.differ() > 0).count();
    if json {
        outln!("{}", Obj::new().str("schema", "magician.changes/1").int("differ", differ as i64).int("other_files", unread).strs("not_read", &failed).raw("files", arr(out.iter().map(to_json))).build());
    } else {
        for (i, c) in out.iter().enumerate() {
            if i > 0 {
                outln!();
            }
            print(c, verbose);
        }
        for f in &failed {
            outln!("not read\t{f}");
        }
        if whole {
            outln!("{}{} file(s) of the kinds this reads replace Valve's with something else{}", if out.is_empty() { "" } else { "\n" }, out.len(), if unread > 0 { format!("; {unread} more replace a material, model, texture or other file (`magician material diff`, `magician mesh`)") } else { String::new() });
        }
    }
    if !failed.is_empty() {
        return Err(format!("{} file(s) could not be compared", failed.len()).into());
    }
    Ok(if differ == 0 { ExitCode::SUCCESS } else { ExitCode::from(crate::cli::BROKEN) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heard_words_and_db_text_format_silence_and_levels() {
        assert_eq!(db_text(0.0), "silent");
        assert_eq!(db_text(1.0), "0.0 dB");
        let h = resource::sound::Heard { seconds: 1.5, peak: 0.5, whole: 0.5, loud: 0.25, ear: 0.0, begins: 0.0, sounding: 1.0, loops: false, mark: 0 };
        let w = heard_words(&h, 1234);
        assert!(w.contains("1.50 s") && w.contains("loud -12.0 dB") && w.contains("ear silent") && w.contains("peak -6.0 dB") && w.contains("1234 bytes"), "{w}");
    }

    #[test]
    fn root_motion_delta_reports_lost_vertical_travel() {
        let clip = |zs: &str| resource::kv3::parse_text(&format!("{{ m_rootMotion = {{ m_transforms = [ {zs} ] }} }}")).unwrap();
        let flat = clip("[ 0.0, 0.0, 0.0 ], [ 0.0, 0.0, 0.0 ]");
        let climb = clip("[ 0.0, 0.0, 0.0 ], [ 0.0, 0.0, 42.0 ]");
        assert!(root_motion_delta(&flat, &flat).is_none());
        let d = root_motion_delta(&flat, &climb).unwrap();
        assert!(d.path.contains("42.0 units vertical") && d.ours.as_deref() == Some("z 0.0") && d.valve.as_deref() == Some("z 42.0"), "{d:?}");
    }
}
