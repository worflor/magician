//! `magician diff <a.vpk> <b.vpk>`: whether two paks are the same mod, the proof a move or a rebuild needs.
//!
//! The same file (one sha256, and one for each numbered part of a split pak) is the end of it. Otherwise every path is one of: only in the first, only in the second,
//! the same bytes, or different bytes; and a compiled file with different bytes is either the same contents (every
//! block but the compiler's own record, RED2 or REDI, and any data after the blocks, byte for byte: what two compiles
//! of one source give) or different contents, with the blocks that differ and what differs in them (`says`). Exit 0 when no file differs in what it
//! holds, 1 when one does.

use super::*;
use lint::changes::Changes;

/// How many differences of a file are listed without `--verbose`.
const LISTED: usize = 4;

/// How one path compares across the two paks.
#[derive(Debug, PartialEq)]
pub(crate) enum Change {
    OnlyFirst,
    OnlySecond,
    /// Different bytes, the same contents: only the compiler's record differs.
    Recompiled,
    /// Different contents: the blocks that differ (or why they could not be compared), and what differs in them.
    Changed(String, Changes),
}

/// Whether two compiled files hold the same thing, and if not, what differs.
pub(crate) fn compare_resource(a: &[u8], b: &[u8]) -> Change {
    let (Ok(ra), Ok(rb)) = (resource::parse(a), resource::parse(b)) else {
        return Change::Changed("different bytes (not compiled resources, so nothing finer to compare)".into(), Changes::default());
    };
    let mut differ: Vec<String> = Vec::new();
    let tags = |r: &resource::Resource, d: &[u8]| r.contents(d).map(|(x, _)| x.tag_str()).collect::<Vec<_>>();
    if tags(&ra, a) != tags(&rb, b) {
        let (x, y) = (tags(&ra, a), tags(&rb, b));
        let kinds: std::collections::BTreeSet<&String> = x.iter().chain(&y).collect();
        let of = |list: &[String], k: &String| list.iter().filter(|t| *t == k).count();
        let counts: Vec<String> = kinds.into_iter().map(|k| (k, of(&x, k), of(&y, k))).filter(|(_, m, n)| m != n).map(|(k, m, n)| format!("{k} {m} -> {n}")).collect();
        return Change::Changed(if counts.is_empty() { "the same blocks in another order".into() } else { format!("other blocks: {}", counts.join(", ")) }, Changes::default());
    }
    differ.extend(ra.contents(a).zip(rb.contents(b)).filter(|(x, y)| x.1 != y.1).map(|(x, _)| x.0.tag_str()));
    if ra.after(a) != rb.after(b) {
        differ.push("the data after the blocks".into());
    }
    if differ.is_empty() {
        Change::Recompiled
    } else {
        Change::Changed(format!("{} differ{}", differ.join(", "), if differ.len() == 1 { "s" } else { "" }), Changes::default())
    }
}

/// Every path whose file is not the same in both paks, sorted by path.
pub(crate) fn compare(a: &vpk::Vpk, b: &vpk::Vpk, game: Option<&gamefiles::GameFiles>) -> Result<Vec<(String, Change)>, String> {
    let theirs: std::collections::BTreeMap<&str, &vpk::Entry> = b.entries.iter().map(|e| (e.path.as_str(), e)).collect();
    let ours: std::collections::BTreeMap<&str, &vpk::Entry> = a.entries.iter().map(|e| (e.path.as_str(), e)).collect();
    let mut out: Vec<(String, Change)> = ours.keys().filter(|p| !theirs.contains_key(*p)).map(|p| (p.to_string(), Change::OnlyFirst)).collect();
    let both: Vec<(&str, &vpk::Entry, &vpk::Entry)> = ours.iter().filter_map(|(p, e)| theirs.get(p).map(|f| (*p, *e, *f))).collect();
    let read_a = |p: &str| a.find(p).and_then(|e| a.read(e).ok()).or_else(|| game.and_then(|g| lint::Game::read(g, p)));
    let read_b = |p: &str| b.find(p).and_then(|e| b.read(e).ok()).or_else(|| game.and_then(|g| lint::Game::read(g, p)));
    // no file waits for another, and none is held longer than it takes to compare
    let compared = lint::par::map(&both, |&(p, e, f)| -> Result<Option<(String, Change)>, String> {
        // the bytes themselves: the CRC in a pak's directory is only what its maker wrote there
        let x = a.read(e).map_err(|err| format!("{}: {p}: {err}", a.dir_path.display()))?;
        let y = b.read(f).map_err(|err| format!("{}: {p}: {err}", b.dir_path.display()))?;
        if x == y {
            return Ok(None);
        }
        Ok(Some((p.to_string(), match compare_resource(&x, &y) {
            Change::Changed(why, _) => Change::Changed(why, crate::says::differences(p, &x, &y, &read_a, &read_b)),
            c => c,
        })))
    });
    for c in compared {
        out.extend(c?);
    }
    for p in theirs.keys().filter(|p| !ours.contains_key(*p)) {
        out.push((p.to_string(), Change::OnlySecond));
    }
    out.sort_by(|x, y| x.0.cmp(&y.0));
    Ok(out)
}

/// The SHA-256 of every file a pak's bytes are in, its own first.
pub(crate) fn hashes(v: &vpk::Vpk) -> Result<Vec<String>, String> {
    v.files().iter().map(|p| grade::sha256::file(p).map_err(|e| format!("{}: {e}", p.display()))).collect()
}

/// `diff --json`: the two paks (path, sha256, file count), the counts the first text line says, and every path that is
/// not the same bytes in both.
fn diff_json(state: &str, paks: [(&Path, &str, usize); 2], same: usize, changes: &[(String, Change)]) -> String {
    use crate::jsonout::{arr, Obj};
    let pak = |(path, sha, files): (&Path, &str, usize)| Obj::new().str("vpk", &path.display().to_string()).str("sha256", sha).int("files", files as i64).build();
    let count = |f: &dyn Fn(&Change) -> bool| changes.iter().filter(|(_, c)| f(c)).count() as i64;
    let counts = Obj::new()
        .int("same", same as i64)
        .int("recompiled", count(&|c| *c == Change::Recompiled))
        .int("changed", count(&|c| matches!(c, Change::Changed(..))))
        .int("only_a", count(&|c| *c == Change::OnlyFirst))
        .int("only_b", count(&|c| *c == Change::OnlySecond))
        .build();
    let items = arr(changes.iter().map(|(path, c)| {
        let (what, why) = match c {
            Change::OnlyFirst => ("only_a", None),
            Change::OnlySecond => ("only_b", None),
            Change::Recompiled => ("recompiled", None),
            Change::Changed(why, d) => ("changed", Some((why.as_str(), d))),
        };
        let o = Obj::new().str("path", path).str("change", what).opt_str("why", why.map(|w| w.0));
        let Some((_, d)) = why else { return o.build() };
        o.raw("differences", arr(d.list.iter().map(|c| Obj::new().str("name", &c.path).opt_str("a", c.ours.as_deref()).opt_str("b", c.valve.as_deref()).build()))).int("not_listed", d.more as i64).build()
    }));
    let [a, b] = paks;
    Obj::new().str("schema", "magician.diff/1").str("state", state).raw("a", pak(a)).raw("b", pak(b)).raw("counts", counts).raw("changes", items).build()
}

/// Two paks' names, each with as many of its folders as it takes to tell them apart: most paks are called the same.
fn apart(a: &Path, b: &Path) -> (String, String) {
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let (a, b) = (parts(a), parts(b));
    let last = |p: &[String], n: usize| p[p.len().saturating_sub(n)..].join("/");
    let n = (1..=a.len().max(b.len())).find(|&n| last(&a, n) != last(&b, n)).unwrap_or(1);
    (last(&a, n), last(&b, n))
}

fn files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

pub fn cmd_diff(args: &[String]) -> R {
    let p = positional(args);
    let (Some(pa), Some(pb)) = (p.first(), p.get(1)) else {
        return Err(Stop::Usage("diff <a.vpk> <b.vpk> [--gone]".into()));
    };
    let verbose = args.iter().any(|x| x == "--verbose");
    let (pa, pb) = (Path::new(pa.as_str()), Path::new(pb.as_str()));
    let is_plain = |p: &Path| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        name.contains(".gi.magician-backup-")
            || name.ends_with(".gi.bak")
            || name.ends_with(".gi.old")
            || p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "gi" | "cfg" | "txt" | "vcfg"))
    };
    if is_plain(pa) && is_plain(pb) {
        let xa = std::fs::read(pa).map_err(|e| format!("{}: {e}", pa.display()))?;
        let xb = std::fs::read(pb).map_err(|e| format!("{}: {e}", pb.display()))?;
        let (sa, sb) = (grade::sha256::hex(&xa), grade::sha256::hex(&xb));
        let (na, nb) = apart(pa, pb);
        if xa == xb {
            say!("the same file: sha256 {sa}");
            if json_mode() {
                outln!("{}", diff_json("the same file", [(pa, &sa, 1), (pb, &sb, 1)], 1, &[]));
            }
            return Ok(ExitCode::SUCCESS);
        }
        let d = crate::says::differences(&na, &xa, &xb, &|_| None, &|_| None);
        let changes = vec![(na.clone(), Change::Changed("text differs".into(), d))];
        let state = "different";
        say!("{state}: {na} vs {nb}");
        if let Change::Changed(_, d) = &changes[0].1 {
            let shown = if verbose { d.list.len() } else { LISTED.max(20) };
            for c in d.list.iter().take(shown) {
                say!("  {}", crate::says::line(c, &na, &nb));
            }
            if d.len() > shown {
                say!("  and {} more{}", d.len() - shown, if verbose { "" } else { " (--verbose)" });
            }
        }
        if json_mode() {
            outln!("{}", diff_json(state, [(pa, &sa, 1), (pb, &sb, 1)], 0, &changes));
        }
        return Ok(ExitCode::from(cli::BROKEN));
    }
    let (a, b) = (open(pa)?, open(pb)?);
    let (all_a, all_b) = (hashes(&a)?, hashes(&b)?);
    let (sa, sb) = (all_a[0].clone(), all_b[0].clone());
    let (na, nb) = apart(pa, pb);
    if args.iter().any(|x| x == "--gone") {
        let paths: Vec<&str> = b.entries.iter().map(|e| e.path.as_str()).collect();
        let gone = gone::since(&a, &paths, &|p| b.find(p).and_then(|e| b.read(e).ok()))?;
        let lines = gone.lines();
        say!("{}", if lines.is_empty() { format!("nothing that is in {na} is missing in {nb}") } else { format!("not in {nb}, of what is in {na}:") });
        lines.iter().for_each(|l| say!("  {l}"));
        if json_mode() {
            outln!("{}", gone.json());
        }
        return Ok(ExitCode::from(if gone.less() { cli::BROKEN } else { cli::CLEAN }));
    }
    if all_a == all_b {
        say!("the same file: {}, sha256 {sa}", files(a.entries.len()));
        if json_mode() {
            outln!("{}", diff_json("the same file", [(pa, &sa, a.entries.len()), (pb, &sb, b.entries.len())], a.entries.len(), &[]));
        }
        return Ok(ExitCode::SUCCESS);
    }
    let game = game_dir(args).ok().map(|g| gamefiles::GameFiles::open(&g, None));
    let changes = compare(&a, &b, game.as_ref())?;
    let count = |f: &dyn Fn(&Change) -> bool| changes.iter().filter(|(_, c)| f(c)).count();
    let only_a = count(&|c| *c == Change::OnlyFirst);
    let only_b = count(&|c| *c == Change::OnlySecond);
    let recompiled = count(&|c| *c == Change::Recompiled);
    let changed = count(&|c| matches!(c, Change::Changed(..)));
    // a path that a pak lists twice is one file to the game
    let paths: std::collections::BTreeSet<&str> = a.entries.iter().map(|e| e.path.as_str()).collect();
    let same = paths.len() - only_a - recompiled - changed;
    let differs = only_a + only_b + changed > 0;
    say!(
        "{}: {na} has {}, {nb} {}; {same} the same bytes, {recompiled} the same contents in different bytes, {changed} different, {only_a} only in {na}, {only_b} only in {nb}",
        if differs { "different" } else { "the same files" },
        files(a.entries.len()),
        files(b.entries.len())
    );
    for (what, pick) in [
        (format!("only in {na}"), &(|c: &Change| *c == Change::OnlyFirst) as &dyn Fn(&Change) -> bool),
        (format!("only in {nb}"), &|c: &Change| *c == Change::OnlySecond),
        ("different contents".to_string(), &|c: &Change| matches!(c, Change::Changed(..))),
        ("the same contents, recompiled (only the compiler's record differs)".to_string(), &|c: &Change| *c == Change::Recompiled),
    ] {
        let these: Vec<&(String, Change)> = changes.iter().filter(|(_, c)| pick(c)).collect();
        if these.is_empty() {
            continue;
        }
        say!("{what} ({}):", these.len());
        for (p, c) in these {
            match c {
                Change::Changed(why, d) => {
                    say!("  {p}  ({why})");
                    let shown = if verbose { d.list.len() } else { LISTED };
                    for c in d.list.iter().take(shown) {
                        say!("      {}", crate::says::line(c, &na, &nb));
                    }
                    if d.len() > shown {
                        say!("      and {} more{}", d.len() - shown, if verbose { "" } else { " (--verbose)" });
                    }
                }
                _ => say!("  {p}"),
            }
        }
    }
    say!("sha256 {sa}  {}\nsha256 {sb}  {}", pa.display(), pb.display());
    if json_mode() {
        let state = if differs { "different" } else { "the same files" };
        outln!("{}", diff_json(state, [(pa, &sa, a.entries.len()), (pb, &sb, b.entries.len())], same, &changes));
    }
    Ok(ExitCode::from(if differs { cli::BROKEN } else { cli::CLEAN }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A compiled resource with the given blocks after its RERL, and `tail` after them (resource::synth_with).
    fn res(blocks: &[(&[u8; 4], &[u8])], tail: &[u8]) -> Vec<u8> {
        let mut d = resource::synth_with(&[], &blocks.iter().map(|(t, b)| (**t, b.to_vec())).collect::<Vec<_>>());
        d.extend_from_slice(tail);
        d
    }

    #[test]
    fn a_recompile_differs_only_in_the_compiler_s_record() {
        let a = res(&[(b"RED2", b"compiled on monday"), (b"DATA", b"the same kv3")], b"pixels");
        let b = res(&[(b"RED2", b"compiled on tuesday, elsewhere"), (b"DATA", b"the same kv3")], b"pixels");
        assert_eq!(compare_resource(&a, &b), Change::Recompiled);
        let c = res(&[(b"RED2", b"x"), (b"DATA", b"another kv3")], b"pixels");
        assert_eq!(compare_resource(&a, &c), Change::Changed("DATA differs".into(), Changes::default()));
        let d = res(&[(b"RED2", b"x"), (b"DATA", b"the same kv3")], b"other pixels");
        assert_eq!(compare_resource(&a, &d), Change::Changed("the data after the blocks differs".into(), Changes::default()));
        let e = res(&[(b"DATA", b"the same kv3"), (b"ANIM", b"x"), (b"ANIM", b"y")], b"pixels");
        assert_eq!(compare_resource(&res(&[(b"DATA", b"the same kv3")], b"pixels"), &e), Change::Changed("other blocks: ANIM 0 -> 2".into(), Changes::default()));
        assert!(matches!(compare_resource(b"plain", b"text"), Change::Changed(w, _) if w.contains("not compiled resources")));
    }

    #[test]
    fn two_paks_compare_path_by_path() {
        let d = std::env::temp_dir().join(format!("magician-diff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let same = res(&[(b"DATA", b"kept")], b"");
        let a = d.join("pak01_dir.vpk");
        let b = d.join("pak10_dir.vpk");
        vpk::write(&a, &[
            ("materials/a.vmat_c".to_string(), same.clone()),
            ("materials/b.vmat_c".to_string(), res(&[(b"RED2", b"one"), (b"DATA", b"b")], b"")),
            ("materials/c.vmat_c".to_string(), res(&[(b"DATA", b"c")], b"")),
            ("materials/old.vmat_c".to_string(), same.clone()),
        ]).unwrap();
        vpk::write(&b, &[
            ("materials/a.vmat_c".to_string(), same.clone()),
            ("materials/b.vmat_c".to_string(), res(&[(b"RED2", b"two"), (b"DATA", b"b")], b"")),
            ("materials/c.vmat_c".to_string(), res(&[(b"DATA", b"C!")], b"")),
            ("materials/new.vmat_c".to_string(), same),
        ]).unwrap();
        let c = compare(&open(&a).unwrap(), &open(&b).unwrap(), None).unwrap();
        assert_eq!(c, vec![
            ("materials/b.vmat_c".to_string(), Change::Recompiled),
            ("materials/c.vmat_c".to_string(), Change::Changed("DATA differs".into(), Changes::default())),
            ("materials/new.vmat_c".to_string(), Change::OnlySecond),
            ("materials/old.vmat_c".to_string(), Change::OnlyFirst),
        ]);
        assert!(compare(&open(&a).unwrap(), &open(&a).unwrap(), None).unwrap().is_empty());
        // Real case: a file's bytes changed under the CRC its directory gives, and the two were "the same"
        let mut bytes = std::fs::read(&a).unwrap();
        let last = bytes.len() - 1 - bytes.iter().rev().position(|&x| x == b'c').unwrap();
        bytes[last] = b'k';
        let t = d.join("pak20_dir.vpk");
        std::fs::write(&t, &bytes).unwrap();
        assert_eq!(compare(&open(&a).unwrap(), &open(&t).unwrap(), None).unwrap().len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
