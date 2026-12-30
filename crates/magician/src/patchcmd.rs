//! `magician patchday` and `magician prove`: the patch-day entry points (pure parts in patchday.rs).

use super::*;
use std::collections::{BTreeMap, BTreeSet};

/// `mod.toml` files for `patchday`: the `--mod` flags; else every mod under the mods folder when one is named
/// (`MAGICIAN_MODS`, `mods =`); else the mods of the nearest folder, from the working one upward (then from this
/// binary's), that has any one or two levels below it; else the mod.toml of the working folder (modctx.rs). So a
/// folder of mods is found from inside any of them, from the folder itself and from the one above it, whatever the
/// folders are called. A `--mod` that is not a mod is refused: a typo in it read as a mod with nothing to say, and the
/// day was called clear.
fn find_mod_tomls(args: &[String]) -> Result<Vec<PathBuf>, String> {
    let given = flags(args, "--mod");
    if !given.is_empty() {
        return given.iter().map(|m| crate::modctx::ModCtx::load(Path::new(m), "--mod").map(|c| c.toml)).collect();
    }
    if let Some(f) = paths::mods() {
        return Ok(patchday::mod_tomls_under(&f.path));
    }
    let mut starts: Vec<PathBuf> = std::env::current_dir().into_iter().collect();
    if let Ok(exe) = std::env::current_exe() {
        starts.extend(exe.parent().map(Path::to_path_buf));
    }
    for s in starts {
        for dir in s.ancestors() {
            let v = patchday::mod_tomls_under(dir);
            if !v.is_empty() {
                return Ok(v);
            }
        }
    }
    // no folder of mods: the mod of this folder, if it is one
    Ok(std::env::current_dir().ok().and_then(|d| crate::modctx::find_upward(&d)).into_iter().collect())
}

/// A mod manifest as patch day reads it.
struct Manifest {
    path: PathBuf,
    text: String,
    slug: String,
    owners: Vec<String>,
    /// `[proven] builds`: the summary, which says nothing about bytes.
    claimed: Vec<String>,
    ledger: proofs::Ledger,
    /// The mod's files as installed, when every one the ledger holds for it reads as installed.
    files: Option<Vec<proofs::FileId>>,
    binding: proofs::Binding,
    /// What the game loads for them, when the ledger says what its passes loaded.
    effective: Option<crate::resources::Effective>,
}

/// The files the install ledger holds for `owners`, with their bytes' sha256, when every one of them reads as the ledger
/// installed it; `None` when one is missing or replaced (the game then holds bytes no proof could speak for).
fn installed_files(ledger: &[install::Installed], rows: &[(String, String, Option<String>)], owners: &[String], sha: &BTreeMap<String, String>) -> Option<Vec<proofs::FileId>> {
    let mut v = Vec::new();
    for (r, (_, crc, disk)) in ledger.iter().zip(rows).filter(|(r, _)| install::is_owned(owners, &r.owner)) {
        if disk.as_deref() != Some(crc.as_str()) {
            return None;
        }
        v.push(proofs::FileId { owner: r.owner.clone(), file: r.name.clone(), crc: crc.clone(), sha256: sha.get(&r.name)?.clone() });
    }
    v.sort();
    Some(v)
}

/// Whether the engine changed between two builds, from their engine sidecars: a report line and its JSON. A build with
/// no sidecar is said to have none, never guessed at.
fn engine_report(reference: &Path, from: &str, to: &str) -> (String, String) {
    let j = jsonout::Obj::new().str("from", from).str("to", to);
    let (a, b) = (patchday::Engine::load(&patchday::engine_path(reference, from)), patchday::Engine::load(&patchday::engine_path(reference, to)));
    let (a, b) = match (a, b) {
        (Ok(a), Ok(b)) => (a, b),
        (a, _) => {
            let missing = if a.is_err() { from } else { to };
            return (format!("engine {from} -> {to}: no engine record for build {missing}, so whether the engine changed is not known"), j.str("state", "unknown").str("no_record", missing).build());
        }
    };
    let d = patchday::engine_delta(&a, &b);
    let unknown = if d.unknown.is_empty() { String::new() } else { format!(" ({} not known as shipped on one side: {})", d.unknown.len(), d.unknown.join(", ")) };
    let j = j.strs("changed", &d.changed).strs("added", &d.added).strs("removed", &d.removed).strs("unknown", &d.unknown);
    if d.same() {
        (format!("engine {from} -> {to}: data only: the same {} executables, libraries and shader archives{unknown}", b.files.len() - d.unknown.len()), j.str("state", "data-only").build())
    } else {
        let files = d.files();
        let shown: Vec<&str> = files.iter().take(8).map(String::as_str).collect();
        (
            format!(
                "engine {from} -> {to}: engine too: {} file(s) changed, added or removed: {}{}{unknown}. The mods' files are run by new code: look harder in game",
                files.len(),
                shown.join(", "),
                if files.len() > 8 { format!(" and {} more (--json lists them)", files.len() - 8) } else { String::new() }
            ),
            j.str("state", "engine-too").build(),
        )
    }
}

/// What an update did to the classes the game reads its files into, from their sidecars: report lines and JSON.
fn class_report(reference: &Path, from: &str, to: &str) -> (Vec<String>, String) {
    let j = jsonout::Obj::new().str("from", from).str("to", to);
    let load = |b: &str| patchday::Classes::load(&patchday::classes_path(reference, b));
    let (a, b) = match (load(from), load(to)) {
        (Ok(a), Ok(b)) => (a, b),
        (a, _) => {
            let missing = if a.is_err() { from } else { to };
            return (vec![format!("classes {from} -> {to}: no class record for build {missing}, so what the game learned to read isn't known")], j.str("state", "unknown").str("no_record", missing).build());
        }
    };
    let d = patchday::class_delta(&a, &b);
    let j = j
        .str("state", if d == patchday::ClassDelta::default() { "same" } else { "changed" })
        .strs("added", &d.added)
        .strs("removed", &d.removed)
        .raw("changed", jsonout::arr(d.changed.iter().map(|c| jsonout::Obj::new().str("class", &c.class).strs("gained", &c.gained).strs("lost", &c.lost).build())))
        .int("moved", d.moved as i64)
        .build();
    let few = |v: &[String], n: usize| format!("{}{}", v[..v.len().min(n)].join(", "), if v.len() > n { format!(" and {} more", v.len() - n) } else { String::new() });
    let mut out = vec![if d == patchday::ClassDelta::default() {
        format!("classes {from} -> {to}: the same")
    } else {
        format!("classes {from} -> {to}: {} new, {} gone, {} with other fields, {} only laid out anew", d.added.len(), d.removed.len(), d.changed.len(), d.moved)
    }];
    for (what, v) in [("new", &d.added), ("gone", &d.removed)] {
        if !v.is_empty() {
            out.push(format!("  {what}: {}", few(v, 12)));
        }
    }
    // a field that went is a key files still set and nothing reads: those first
    let mut changed: Vec<&patchday::Reshaped> = d.changed.iter().collect();
    changed.sort_by_key(|c| c.lost.is_empty());
    for c in changed.iter().take(8) {
        let part = |sign: &str, v: &[String]| v.iter().take(4).map(|f| format!(" {sign}{f}")).collect::<String>() + &if v.len() > 4 { format!(" {sign}{} more", v.len() - 4) } else { String::new() };
        out.push(format!("  {}:{}{}", c.class, part("-", &c.lost), part("+", &c.gained)));
    }
    if changed.len() > 8 {
        out.push(format!("  and {} more (--json lists them)", changed.len() - 8));
    }
    (out, j)
}

/// The patch-day check: one command that answers "did the new build break our skins, and what must be re-proven".
/// Each installed mod is compared from its own last proven build (its `mod.toml`), so a mod proven on the installed
/// build is current. Exit 1 when something is broken, 4 when everything loads but something must be re-proven in
/// game, 0 when it is all clear. `--json` prints the same report as one document.
pub fn cmd_patchday(args: &[String]) -> R {
    // before anything is captured, so a mistyped --mod costs nothing
    let tomls = find_mod_tomls(args)?;
    let game = game_dir(args)?;
    let installed = game_build(&game)?;
    let reference = reference_root();
    let capture = args.iter().any(|a| a == "--capture");
    let mut hard = 0usize; // things that stop the check or break a mod: exit 1
    let doc = jsonout::Obj::new()
        .str("schema", "magician.patchday/1")
        .str("toolchain", &cli::version())
        .str("installed", &installed)
        .str("reference", &reference.display().to_string());
    say!("patch-day check: installed build {installed}, reference {}", reference.display());

    // 1. The baseline and rig sidecar of the installed build.
    say!("\n[1] baseline for build {installed}");
    let bpath = default_baseline_path(&installed);
    let rpath = patchday::rig_path(&reference, &installed);
    let live = installed_baseline(&game)?;
    let mut baseline = jsonout::Obj::new().str("path", &bpath.display().to_string());
    let mut baseline_stale = false;
    if !bpath.is_file() {
        if capture {
            write_era(&game, &live, &bpath)?;
            baseline = baseline.str("state", "captured").int("files", live.files.len() as i64);
        } else {
            say!("  MISSING {}\n  -> run `magician patchday --capture` (or `magician baseline`) once, before anything else", bpath.display());
            if json_mode() {
                let verdict = jsonout::Obj::new().str("state", "broken").int("problems", 1).raw("reprove", "[]".into());
                outln!(
                    "{}",
                    doc.raw("baseline", baseline.str("state", "missing").build())
                        .raw("verdict", verdict.build())
                        .strs("next", &["magician patchday --capture"])
                        .build()
                );
            }
            return Ok(ExitCode::from(cli::BROKEN));
        }
    } else {
        let stored = Baseline::load(&bpath)?;
        let differ = live.files.iter().filter(|(p, f)| stored.get(p).is_none_or(|s| s.crc != f.crc)).count() + stored.files.keys().filter(|p| !live.contains(p)).count();
        if differ == 0 {
            say!("  ok: {} files, matches the installed game exactly", stored.files.len());
            baseline = baseline.str("state", "ok").int("files", stored.files.len() as i64);
        } else {
            say!("  STALE: {differ} file(s) differ between {} and the installed game (same build number, different bytes: a hotfix?). Not overwriting a baseline; capture to a new folder with `magician baseline --out FILE` and compare by hand", bpath.display());
            baseline = baseline.str("state", "stale").int("files", stored.files.len() as i64).int("differ", differ as i64);
            baseline_stale = true;
            hard += 1;
        }
    }
    let rig_state = if !rpath.is_file() {
        if capture {
            write_rig(&game, &installed, &rpath)?;
            "captured"
        } else {
            say!("  no rig sidecar {}: bone and parameter changes can't be named next patch; `magician patchday --capture` writes it", rpath.display());
            "missing"
        }
    } else {
        say!("  rig sidecar present: {}", rpath.display());
        "present"
    };
    // The engine sidecar: the executables and shader archives the data is run by.
    let epath = patchday::engine_path(&reference, &installed);
    // --verify-engine: the sidecar against the engine installed now. Valve can replace executables or shaders within a
    // build (a hotfix that leaves the build number alone); then every proof of this build saw another engine, and each
    // installed mod is re-proven (exit 4). Nothing is broken by it. A file known on neither side (an edited
    // gameinfo.gi with no stock backup) is said, never counted as a change.
    let mut engine_stale = false;
    let engine_state = if epath.is_file() {
        if args.iter().any(|arg| arg == "--verify-engine") {
            let old = patchday::Engine::load(&epath)?;
            let now = measure_engine(&game, &installed)?;
            let delta = patchday::engine_delta(&old, &now);
            let note = if delta.unknown.is_empty() { String::new() } else { format!(" ({} not known on one side: {})", delta.unknown.len(), delta.unknown.join(", ")) };
            if !delta.same() {
                say!("  STALE: the installed engine is not the one {} records for build {installed}: {}{note}; every mod proven on {installed} is re-proven", epath.display(), delta.files().join(", "));
                engine_stale = true;
                "stale"
            } else {
                say!("  engine sidecar matches the installed engine: {}{note}", epath.display());
                "verified"
            }
        } else {
            say!("  engine sidecar present: {}", epath.display());
            "present"
        }
    } else if capture {
        // Just captured from the installed engine: it matches by construction.
        say!("  {}", capture_engine(&game, &installed, &epath)?);
        "captured"
    } else {
        say!("  no engine sidecar {}: whether the engine changed can't be said next patch; `magician patchday --capture` writes it", epath.display());
        "missing"
    };
    // What the game's libraries say of their own classes, read from their files.
    let cpath = patchday::classes_path(&reference, &installed);
    if capture && !cpath.is_file() {
        match capture_classes(&game, &installed, &cpath) {
            Ok(line) => say!("  {line}"),
            Err(e) => say!("  classes not captured ({e}): the next patch can't say what the game learned to read"),
        }
    }
    let mut forgotten: Vec<String> = Vec::new();
    if let Ok(c) = patchday::Classes::load(&cpath) {
        forgotten = headless::world::READS.iter().filter(|(class, field)| !c.has("server", class, field)).map(|(class, field)| format!("{class}.{field}")).collect();
        if !forgotten.is_empty() {
            say!("  the headless server's checks read {} this build no longer has: {}. `magician headless check` can't judge what they are for until Magician is updated", if forgotten.len() == 1 { "a field" } else { "fields" }, forgotten.join(", "));
        }
    }
    // The hero data as text, kept per build like the baseline: the next patch compares each mod's hero against it.
    let hpath = patchday::hero_data_path(&reference, &installed);
    if capture && !hpath.is_file() {
        match grade_sources(args).and_then(|src| src.text("scripts/heroes.vdata_c")) {
            Ok(_) => say!("  hero data captured: {}", hpath.display()),
            Err(e) => say!("  hero data not captured ({e}): the next patch can't say what moved for a hero"),
        }
    }
    // The names Valve's materials set, kept per build: drift tells a material input a shader stopped reading from them.
    let mpath = reference.join(&installed).join("material_params.tsv");
    if capture && crate::gamefiles::material_params_kept(&reference, &installed).is_none() {
        match crate::gamefiles::material_params(&game, &mpath, &installed) {
            Ok(_) => say!("  material parameters captured: {}", mpath.display()),
            Err(e) => say!("  material parameters not captured ({e}): the next patch can't tell a material input the shader stopped reading"),
        }
    }
    let doc = doc
        .raw("baseline", baseline.build())
        .raw("rig", jsonout::Obj::new().str("state", rig_state).str("path", &rpath.display().to_string()).build())
        .raw("engine_sidecar", jsonout::Obj::new().str("state", engine_state).str("path", &epath.display().to_string()).build());

    // 2. Install state.
    say!("\n[2] install state");
    let ip = install_paths(args)?;
    let gi_text = std::fs::read_to_string(ip.gameinfo()).map_err(|e| format!("{}: {e}", ip.gameinfo().display()))?;
    let search_path = install::add_addons_search_path(&gi_text)?.is_none();
    // what the game loads, whoever put it there: Magician, a mod manager (its profiles are folders of their own) or a person
    let (mounted, mounts) = resources::addon_paks(&ip.citadel, &gi_text)?;
    let elsewhere: Vec<&str> = mounts.iter().map(String::as_str).filter(|m| !m.eq_ignore_ascii_case("citadel/addons")).collect();
    if search_path {
        say!("  gameinfo.gi: addons search path present");
    } else if !elsewhere.is_empty() && !ip.ledger().is_file() {
        say!("  gameinfo.gi: mounts {} (another tool's)", elsewhere.join(", "));
    } else if mounted.is_empty() && !ip.ledger().is_file() {
        say!("  gameinfo.gi: no addons search path, and no mod to mount");
    } else {
        say!("  gameinfo.gi: addons search path MISSING (the update reset it), so no mod loads. `magician install <pak>` for any one of the paks below re-applies the path and backs up the new stock file; for mods a mod manager put there, start the game from it once");
        hard += 1;
    }
    let bak = ip.backup(&installed);
    say!("  backup for build {installed}: {}", if bak.exists() { bak.display().to_string() } else { "none yet (the first install on this build takes it)".into() });
    // A pak another tool renamed (Deadlock Mod Manager renumbers them) is followed by its crc, read only here: it is
    // where the game loads it from, so its drift is checked under the name it has now.
    let mut ledger = install::read_installed(&ip.ledger()).map_err(Stop::Refused)?;
    let moved = install::reconcile(&mut ledger, &ip.addons());
    for (old, new) in &moved {
        say!("  {old} is now {new} (the same bytes; renamed by another tool, so the ledger's name is out of date until the next install or uninstall)");
    }
    // Each file is read once: its crc against the ledger's, and its sha256 for the proofs (a proof belongs to bytes).
    let mut sha: BTreeMap<String, String> = BTreeMap::new();
    let rows: Vec<(String, String, Option<String>)> = ledger
        .iter()
        .map(|r| {
            let p = ip.addons().join(&r.name);
            let bytes = if p.is_file() { std::fs::read(&p).ok() } else { None };
            let crc = bytes.as_ref().map(|b| format!("{:08x}", vpk::crc32(b)));
            if let Some(b) = &bytes {
                sha.insert(r.name.clone(), grade::sha256::hex(b));
            }
            (r.name.clone(), r.crc.clone(), crc)
        })
        .collect();
    let problems = patchday::ledger_problems(&rows);
    for (n, why) in &problems {
        say!("  {n}: {why}");
    }
    hard += problems.len();
    say!("  {} installed file(s) in the ledger, {} problem(s)", ledger.len(), problems.len());
    // A pak Magician didn't install is no less in the game: it is checked too, by its own name.
    let others: Vec<String> = mounted.iter().map(|(n, _)| n.clone()).filter(|n| !ledger.iter().any(|r| r.name == *n)).collect();
    if !others.is_empty() {
        say!("  {} more pak(s) that something else put there: {}", others.len(), others.join(", "));
    }
    let ledger_json: Vec<String> = ledger
        .iter()
        .zip(&rows)
        .map(|(r, (_, crc, disk))| {
            let state = match disk {
                None => "missing",
                Some(d) if d != crc => "replaced",
                _ => "installed",
            };
            let from = moved.iter().find(|(_, new)| *new == r.name).map(|(old, _)| old.as_str());
            jsonout::Obj::new().str("name", &r.name).str("crc", &r.crc).str("owner", &r.owner).str("state", state).opt_str("moved_from", from).build()
        })
        .collect();
    let install_json = jsonout::Obj::new()
        .bool("search_path", search_path)
        .opt_str("backup", bak.exists().then(|| bak.display().to_string()).as_deref())
        .raw("ledger", jsonout::arr(ledger_json))
        .strs("others", &others)
        .strs("mounts", &mounts)
        .raw("problems", jsonout::arr(problems.iter().map(|(n, w)| jsonout::Obj::new().str("name", n).str("why", w).build())))
        .build();
    let doc = doc.raw("install", install_json);

    // The mods' manifests: which owners each speaks for, its files as installed, and the builds a proof holds them on.
    // One that can't be read as it was meant is a problem of its own, listed under [4]: nothing is known of its mod.
    let mut misread: Vec<String> = Vec::new();
    let manifests: Vec<Manifest> = tomls
        .into_iter()
        .filter_map(|path| {
            let text = crate::manifest::open(&path).map_err(|why| misread.push(why)).ok()?;
            let slug = patchday::mod_slug(&text).unwrap_or_else(|| path.display().to_string());
            let owners = patchday::mod_owners(&text);
            let claimed = patchday::proven_builds(&text);
            let proof_ledger = proofs::Ledger::for_toml(&path).unwrap_or_else(proofs::Ledger::unreadable);
            let files = installed_files(&ledger, &rows, &owners, &sha);
            let effective = proof_ledger.has_effective().then(|| {
                let paks: Vec<_> = files.as_deref().unwrap_or_default().iter().map(|f| ip.addons().join(&f.file)).collect();
                proofs::effective_for_paths(&paks, Some(&game), grade::manifest::string(&text, "mod", "hero").as_deref()).ok()
            }).flatten();
            let binding = proofs::Binding::for_effective(&proof_ledger, &claimed, files.as_deref().unwrap_or_default(), effective.as_ref().map(|e| e.digest.as_str()));
            Some(Manifest { owners, claimed, ledger: proof_ledger, files, binding, effective, slug, text, path })
        })
        .collect();

    // 3. Drift of every installed pak, from the build its mod was last proven on.
    let builds = patchday::builds_on_record(&reference);
    let forced = flag(args, "--from");
    let forced_note = forced.as_deref().map(|f| format!(" (--from {f} for every mod)")).unwrap_or_default();
    say!("\n[3] drift: each mod from its last proven build -> installed {installed}{forced_note}");
    let now = Baseline::load(&bpath)?;
    let previous = patchday::default_from(&builds, &installed);
    if previous != installed {
        if let Ok(then) = Baseline::load(default_baseline_path(&previous)) {
            if then.get("scripts/heroes.vdata_c").map(|f| f.crc) != now.get("scripts/heroes.vdata_c").map(|f| f.crc) {
                say!("  note: scripts/heroes.vdata_c changed since {previous}: what moved for each mod's hero is under [4]");
            }
        }
    }
    let gf = gamefiles::GameFiles::open(&game, None);
    let mut eras: BTreeMap<String, Eras> = BTreeMap::new();
    let mut by_owner: BTreeMap<String, Vec<(String, usize, patchday::Drift)>> = BTreeMap::new();
    let mut owner_era: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    // Owners whose bytes are proven on the installed build and compared from the build proven before it (as check
    // does): a proof answers their re-prove, never a break.
    let mut proven_here: BTreeSet<String> = BTreeSet::new();
    let (view, unread) = resources::View::open_report_in_order(&mounted.iter().map(|(_, p)| p.clone()).collect::<Vec<_>>());
    for (path, e) in unread {
        say!("  {}: can't be read ({e}); BROKEN: reinstall it", path.display());
        hard += 1;
    }
    let (archives, groups, providers) = view.into_groups();
    let all_paths = providers.keys().map(String::as_str).collect();
    let named = |at: &Path| mounted.iter().find(|(_, p)| p == at).map_or("", |(n, _)| n.as_str());
    let lookup: BTreeMap<_, _> = archives.iter().zip(&groups).map(|(a, f)| (named(&a.path), (a.len, f))).collect();
    // a pak of somebody else's goes by its file and the heroes it changes: nothing here says what the mod is called
    let table = if others.is_empty() { None } else { crate::heroes::Heroes::from_game(&game).ok() };
    let strangers: Vec<install::Installed> = others
        .iter()
        .filter_map(|n| {
            let (_, files) = lookup.get(n.as_str())?;
            let theirs: Vec<&str> = files.iter().map(|f| f.path.as_str()).filter(|p| now.contains(p)).collect();
            let heroes: Vec<String> = table.as_ref().map(|t| crate::heroes::touched(t, &theirs)).unwrap_or_default();
            let owner = if heroes.is_empty() { n.clone() } else { format!("{n} ({})", heroes.join(", ")) };
            Some(install::Installed { name: n.clone(), crc: String::new(), owner })
        })
        .collect();
    for r in ledger.iter().filter(|r| lookup.contains_key(r.name.as_str())).chain(&strangers) {
        let era = owner_era
            .entry(r.owner.clone())
            .or_insert_with(|| match &forced {
                Some(f) => (f.clone(), None),
                None => match manifests.iter().find(|m| install::is_owned(&m.owners, &r.owner)) {
                    Some(m) => match patchday::era_for(&m.binding.bound, &builds, &installed) {
                        (e, None) if e == installed => match proven_before(&m.binding.bound, &installed).filter(|b| builds.contains(b)) {
                            Some(b) => {
                                proven_here.insert(r.owner.clone());
                                (b.clone(), None)
                            }
                            None => (e, None),
                        },
                        (e, Some(_)) if !m.binding.beside.is_empty() => {
                            let why = format!("its passes on {} saw other files than the game loads for it now; compared from {e}", m.binding.beside.join(", "));
                            (e, Some(why))
                        }
                        other => other,
                    },
                    None if others.contains(&r.name) => (previous.clone(), None),
                    None => (previous.clone(), Some(format!("no mod.toml claims this owner; compared from {previous}"))),
                },
            })
            .0
            .clone();
        if !eras.contains_key(&era) {
            eras.insert(era.clone(), load_eras(&era, &installed)?);
        }
        let (n, files) = lookup[r.name.as_str()];
        let d = drift_files(files, &all_paths, &eras[&era], Some(&gf));
        by_owner.entry(r.owner.clone()).or_default().push((r.name.clone(), n, d));
    }
    // Per era: did the engine change too, or only the data? It decides how hard to look in game, never the verdict.
    let mut era_list: Vec<String> = eras.keys().cloned().chain(std::iter::once(previous.clone())).filter(|e| *e != installed).collect();
    era_list.sort_by_key(|b| b.parse::<u64>().unwrap_or(0));
    era_list.dedup();
    let mut engine_json: Vec<String> = Vec::new();
    for from in &era_list {
        let (text, j) = engine_report(&reference, from, &installed);
        say!("  {text}");
        engine_json.push(j);
    }
    let mut class_json: Vec<String> = Vec::new();
    for from in &era_list {
        let (lines, j) = class_report(&reference, from, &installed);
        for l in lines {
            say!("  {l}");
        }
        class_json.push(j);
    }
    let doc = doc.raw("engine", jsonout::arr(engine_json)).raw("classes", jsonout::arr(class_json)).strs("headless_unread", &forgotten);
    let mut reprove: Vec<String> = Vec::new();
    let mut look: Vec<String> = Vec::new();
    let stranger = |owner: &str| strangers.iter().any(|s| s.owner == owner);
    let mut mods_json: Vec<String> = Vec::new();
    for (owner, paks) in &by_owner {
        let (from, note) = &owner_era[owner];
        let bad: usize = paks.iter().map(|(_, _, d)| d.bad()).sum();
        // proven here: what changed since the build proven before is answered by that proof; a break is not
        let here = proven_here.contains(owner);
        let changed: usize = if here { 0 } else { paks.iter().map(|(_, _, d)| d.changed.len() + d.rig_deps().len() + d.params.len()).sum() };
        let state = if bad > 0 { "BROKEN" } else if changed > 0 { "RE-PROVE" } else { "ok" };
        let since = match (note, forced.is_some()) {
            _ if here => format!("proven on {installed}; compared from {from}, proven before it"),
            _ if stranger(owner) => format!("compared from {from}"),
            (None, false) if from == &installed => format!("proven on {installed}"),
            (None, false) => format!("last proven on {from}"),
            _ => format!("compared from {from}"),
        };
        say!("  {owner}: {state} ({since}){}", note.as_deref().map(|n| format!(": {}", n.split(';').next().unwrap_or(n))).unwrap_or_default());
        for (name, _, d) in paks {
            if here && d.state() == "re-prove" {
                say!("    {name}: {} changed original(s) and {} changed rig file(s) since {from}, answered by the proof on {installed}", d.changed.len(), d.rig_deps().len());
            } else {
                say!("    {name}: {}", d.verdict(from, &installed));
            }
            let lines: Vec<String> = d
                .removed
                .iter()
                .map(|x| format!("replaced file Valve removed: {x}"))
                .chain(patchday::group_broken(&d.broken).into_iter().map(|x| format!("reference no longer resolves: {x}")))
                .chain(d.skeleton.iter().cloned())
                .chain(d.contract.iter().cloned())
                .chain(d.shader_inputs.iter().map(|x| format!("material input the shader no longer reads (only new bytes fix it): {x}")))
                .collect();
            for l in lines.iter().take(8) {
                say!("      {l}");
            }
            if lines.len() > 8 {
                say!("      ... {} more: `magician drift {} --from {from}` lists them", lines.len() - 8, ip.addons().join(name).display());
            }
            for l in d.params.iter().take(4) {
                say!("      warn: {l}");
            }
        }
        hard += bad;
        if bad == 0 && changed > 0 {
            if stranger(owner) {
                look.push(owner.clone());
            } else {
                reprove.push(owner.replace('_', "-"));
            }
        }
        mods_json.push(
            jsonout::Obj::new()
                .str("owner", owner)
                .str("state", &state.to_ascii_lowercase())
                .str("from", from)
                .opt_str("note", note.as_deref())
                .bool("proven_here", here)
                .raw("paks", jsonout::arr(paks.iter().map(|(name, n, d)| jsonout::drift(name, *n, d, from, &installed))))
                .build(),
        );
    }
    let doc = doc.raw("mods", jsonout::arr(mods_json));

    // 4. Mod manifests: targets still exist, proven-on ledger.
    say!("\n[4] mods");
    for why in &misread {
        say!("  NOT READ: {why}");
    }
    hard += misread.len();
    if manifests.is_empty() && misread.is_empty() {
        say!("  no mod.toml found{}", if ledger.is_empty() { "" } else { " (pass --mod <mod.toml>, or run from inside the workspace)" });
    }
    let mut unproven: Vec<String> = Vec::new();
    // Mods found here with nothing installed: listed, never judged, and the verdict says so.
    let mut idle: Vec<String> = Vec::new();
    let mut manifests_json: Vec<String> = Vec::new();
    let mut now_heroes: Option<Result<String, String>> = None;
    for m in &manifests {
        let is_installed = m.owners.iter().any(|o| by_owner.contains_key(o));
        let bound = &m.binding.bound;
        let first = bound.first().map(|f| f.parse::<u64>().unwrap_or(0)).unwrap_or(0);
        let of = builds.iter().filter(|b| b.parse::<u64>().unwrap_or(0) >= first).count().max(bound.len());
        let here = m.binding.holds(&installed);
        let unbound = m.binding.unbound_note();
        say!(
            "  {}: its installed bytes proven on {} of {of} builds on record ({}){}; build {installed}: {}{}",
            m.slug,
            bound.len(),
            m.binding.bound_text(),
            if unbound.is_empty() { String::new() } else { format!("; {unbound}") },
            if here { "proven" } else { "NOT proven" },
            if is_installed { "" } else { " (no installed pak in the ledger)" }
        );
        if is_installed && m.files.is_none() {
            say!("    its installed files do not all read as the install ledger has them ([2]), so no proof can hold them");
        }
        if let Some(files) = m.files.as_ref().filter(|_| !here) {
            for d in proofs::differences(&m.ledger, &installed, files) {
                say!("    {d}");
            }
            if let Some(why) = m.effective.as_ref().and_then(|e| proofs::beside_text(&m.binding, &installed, e, &game)) {
                say!("    {why}");
            }
        }
        for p in &m.ledger.problems {
            say!("    {}: {p} (the line counts for nothing)", proofs::FILE);
        }
        for (b, id) in m.ledger.incomplete() {
            say!("    {}: proof {id} of build {b} has lost a row (a merge?): it no longer adds up to its id and counts for nothing", proofs::FILE);
        }
        let mut missing: Vec<String> = Vec::new();
        for (k, p) in patchday::target_paths(&m.text) {
            // Only game resources: `materials_dir` is a folder, `catalog` an evidence file.
            if !patchday::is_game_resource(&p) {
                continue;
            }
            if !now.contains(&patchday::compiled_target(&p)) {
                say!("    target {k} {p}: not in build {installed}: Valve moved or removed it, the mod now replaces nothing{}", if is_installed { "" } else { " (not installed, not counted)" });
                missing.push(jsonout::Obj::new().str("key", &k).str("path", &p).build());
                if is_installed {
                    hard += 1;
                }
            }
        }
        if is_installed && (!here || engine_stale) {
            unproven.push(m.slug.clone());
        }
        if !is_installed {
            idle.push(m.slug.clone());
        }
        // The hero's own data: did anything the skin can lean on move since the build the mod is compared from?
        let mut hero_json: Option<String> = None;
        let (era, _) = patchday::era_for(&m.binding.bound, &builds, &installed);
        if let (Some(hero), true) = (patchday::mod_hero(&m.text), era != installed) {
            if now_heroes.is_none() {
                now_heroes = Some(std::fs::read_to_string(patchday::hero_data_path(&reference, &installed)).or_else(|_| grade_sources(args).and_then(|src| src.text("scripts/heroes.vdata_c"))));
            }
            let then_text = std::fs::read_to_string(patchday::hero_data_path(&reference, &era));
            let mut j = jsonout::Obj::new().str("hero", &hero).str("from", &era);
            match (then_text, now_heroes.as_ref().unwrap()) {
                (Ok(then), Ok(now_text)) if patchday::same_data(&then, now_text) => {
                    j = j.str("state", "unchanged");
                }
                (Ok(then), Ok(now_text)) => match (patchday::hero_names(&then, &hero), patchday::hero_names(now_text, &hero)) {
                    (Some(a), Some(b)) => {
                        let c = patchday::hero_change(&a, &b);
                        if c.moved() {
                            say!("    hero data: {hero} since {era}: {} name(s) gone, {} new ({} the same). Check the skin still replaces what the hero uses: `magician footprint {hero}`", c.gone.len(), c.new.len(), c.same);
                            for g in c.gone.iter().take(8) {
                                say!("      - {g}");
                            }
                            for n in c.new.iter().take(8) {
                                say!("      + {n}");
                            }
                            if c.gone.len() > 8 || c.new.len() > 8 {
                                say!("      ... ({} gone, {} new in all; --json has every one)", c.gone.len(), c.new.len());
                            }
                        } else {
                            say!("    hero data: {hero} was edited since {era}; none of the {} names a skin leans on moved (model, abilities, sounds, particles)", c.same);
                        }
                        j = j.str("state", if c.moved() { "moved" } else { "names-unchanged" }).int("same", c.same as i64).strs("gone", &c.gone).strs("new", &c.new);
                    }
                    (_, None) => {
                        say!("    hero data: {hero} is not in build {installed}'s heroes.vdata: Valve removed or renamed the hero");
                        j = j.str("state", "hero-missing");
                    }
                    (None, Some(_)) => {
                        say!("    hero data: {hero} is new since {era}: nothing to compare");
                        j = j.str("state", "hero-new");
                    }
                },
                (Err(_), _) => {
                    say!("    hero data: none on record for build {era} (`patchday --capture` keeps it from now on); compare by hand with `magician footprint {hero}`");
                    j = j.str("state", "no-record");
                }
                (_, Err(e)) => {
                    say!("    hero data: could not read build {installed}'s ({e}); compare by hand with `magician footprint {hero}`");
                    j = j.str("state", "unreadable");
                }
            }
            hero_json = Some(j.build());
        }
        manifests_json.push(
            jsonout::Obj::new()
                .str("slug", &m.slug)
                .str("path", &m.path.display().to_string())
                .strs("owners", &m.owners)
                .strs("proven", &m.binding.bound)
                .strs("claimed", &m.claimed)
                .strs("unbound", &m.binding.unbound())
                .raw("others", m.effective.as_ref().map_or_else(|| "[]".into(), |e| proofs::others_json(&e.others, &game)))
                .str("proofs", &m.path.with_file_name(proofs::FILE).display().to_string())
                .strs("proof_problems", &m.ledger.problems)
                .bool("proven_on_installed", here)
                .bool("installed", is_installed)
                .raw("missing_targets", jsonout::arr(missing))
                .raw("hero_data", hero_json.unwrap_or_else(|| "null".to_string()))
                .build(),
        );
    }
    let doc = doc.raw("manifests", jsonout::arr(manifests_json)).strs("manifests_not_read", &misread);

    say!("\nverdict");
    let installed_mods = manifests.len() - idle.len();
    // Installed owners no mod.toml here claims: their paks are drift-checked, but whether they are proven was not asked.
    let unclaimed: Vec<String> = by_owner.keys().filter(|o| !stranger(o) && !manifests.iter().any(|m| install::is_owned(&m.owners, o))).cloned().collect();
    let mut who: Vec<String> = reprove.into_iter().chain(unproven).collect();
    who.sort();
    who.dedup();
    let state = if hard > 0 {
        say!("  BROKEN: {hard} problem(s) above. Fix them first (docs/PATCH-DAY.md, \"What each failure means\").");
        "broken"
    } else if !who.is_empty() || !look.is_empty() {
        if !look.is_empty() {
            say!("  loads, but look at it in game, for the game's own files under it changed: {}", look.join(", "));
        }
        if !who.is_empty() {
            say!("  loads, but re-prove in game: {}", who.join(", "));
            say!("  then, per mod: `magician session qa --mod <its folder> --out <dir>`, look at the frames, and `magician prove <mod.toml> --evidence <dir>` to record its installed bytes on build {installed}");
        }
        "re-prove"
    } else if unclaimed.is_empty() {
        say!("  clear: every installed pak holds on {installed}{}", if installed_mods > 0 { " and every installed mod is proven on it" } else { "" });
        "clear"
    } else {
        say!("  clear: every installed pak holds on {installed}{}", if installed_mods > 0 { ", and every installed mod whose mod.toml was found is proven on it" } else { "" });
        "clear"
    };
    if previous == installed && !by_owner.is_empty() && state != "broken" {
        say!("  {installed} is the only build on record, so what the last update changed can't be told: from here on `patchday --capture` after each update can");
    }
    if !unclaimed.is_empty() {
        say!(
            "  proofs not asked: {} (installed, and no mod.toml here claims {}: `--mod <its mod.toml>`, `[mod] owners` in the mod.toml that ships it, or run from the folder that holds the mods)",
            unclaimed.join(", "),
            if unclaimed.len() == 1 { "it" } else { "them" }
        );
    }
    if !idle.is_empty() {
        idle.sort();
        say!("  not installed, so not judged: {} (`magician check <its folder>` judges a mod's own paks)", idle.join(", "));
    }
    if json_mode() {
        let listed: &[String] = if state == "re-prove" { &who } else { &[] };
        let mut next: Vec<String> = Vec::new();
        if state == "broken" {
            if baseline_stale {
                next.push("magician baseline --out <file>".to_string());
            }
            next.push("fix the problem(s) above (docs/PATCH-DAY.md, \"What each failure means\")".to_string());
        } else if state == "re-prove" {
            if !who.is_empty() {
                next.push("magician session qa --mod <folder> --out <dir>".to_string());
                next.push("magician prove <mod.toml> --evidence <dir>".to_string());
            }
            if !look.is_empty() {
                next.push("inspect the mod(s) listed in `verdict.look` in game".to_string());
            }
        }
        if !unclaimed.is_empty() && state != "broken" {
            next.push("magician patchday --mod <mod.toml>".to_string());
        }
        let verdict = jsonout::Obj::new().str("state", state).int("problems", hard as i64).strs("reprove", listed).strs("not_installed", &idle).strs("unclaimed", &unclaimed).strs("look", &look);
        outln!("{}", doc.raw("verdict", verdict.build()).strs("next", &next).build());
    }
    Ok(state_code(if state == "clear" { "clean" } else { state }))
}

/// `magician prove <mod.toml> [--build N] [--date YYYY-MM-DD] [--evidence DIR] [--pak FILE]...`: record that the
/// mod's bytes were seen working in game on a build. Run it only after the in-game pass for that build was looked at
/// (a green exit code is not proof; docs/PDD.md).
///
/// The proof goes into the mod's proof ledger (`proofs.tsv` beside its `mod.toml`, proofs.rs): every file the install
/// ledger holds for the mod's owners, as installed now (owner, name, crc, sha256), or the files `--pak` names (a
/// release copy proven earlier), and the session folder the pass was written into. The build is also added to
/// `[proven] builds`, the summary a person reads. Refused, with nothing written, when the mod has no installed file,
/// what is installed is not what the install ledger says it installed, or these bytes were proven on an earlier build
/// and their drift from it to this one is broken (only new bytes fix a break; `proven_before`).
///
/// `--hold` records nothing: it writes what the proof would say into the evidence folder (`filmed.tsv`,
/// [`proofs::Filmed`]), after the same refusals. A session does it before it takes its paks out, since what the pass
/// saw can't be read afterwards. A proof with that folder as its evidence is of those files, installed or not.
pub fn cmd_prove(args: &[String]) -> R {
    let usage = "prove <mod.toml> [--build <build>] [--date YYYY-MM-DD] [--evidence DIR] [--hold] [--pak FILE]...";
    let p = positional(args);
    let ctx = crate::modctx::ModCtx::load(Path::new(p.first().ok_or(usage)?.as_str()), "given")?;
    let game = game_dir(args);
    let installed = game.as_ref().ok().and_then(|g| game_build(g).ok());
    let named = flags(args, "--pak");
    let hold = args.iter().any(|a| a == "--hold");
    let evidence_dir = flag(args, "--evidence").map(|e| {
        let path = std::path::absolute(Path::new(&e)).unwrap_or_else(|_| PathBuf::from(&e));
        if path.is_file() { path.parent().map(Path::to_path_buf).unwrap_or(path) } else { path }
    });
    if hold && (evidence_dir.as_ref().is_none_or(|d| !d.is_dir()) || !named.is_empty()) {
        return Err(Stop::Usage("--hold keeps what is installed now for a later proof, in the pass folder: it needs --evidence <that folder>, and takes no --pak".into()));
    }
    if let (true, Some(b), Some(i)) = (hold, flag(args, "--build"), &installed) {
        if b != *i {
            return Err(Stop::Refused(format!("{}: the installed game is build {i} now, not {b}, so what the pass loaded can't be read any more. Nothing was held", ctx.label())));
        }
    }
    let filmed = match &evidence_dir {
        Some(d) if !hold => proofs::Filmed::read(d).map_err(|e| Stop::Refused(format!("{}: {e}. Nothing was recorded", ctx.label())))?,
        _ => None,
    };
    if let Some(f) = filmed.as_ref().filter(|_| named.is_empty()) {
        if let Some(x) = f.files.iter().find(|x| !install::is_owned(&ctx.owners(), &x.owner)) {
            return Err(Stop::Refused(format!("{}: that pass filmed {} of {}, another mod. Nothing was recorded", ctx.label(), x.file, x.owner)));
        }
        if let Some(b) = flag(args, "--build").filter(|b| *b != f.build) {
            return Err(Stop::Refused(format!("{}: that pass was filmed on build {}, not {b}. Nothing was recorded", ctx.label(), f.build)));
        }
    }
    let build = match (flag(args, "--build").or_else(|| filmed.as_ref().filter(|_| named.is_empty()).map(|f| f.build.clone())), &installed) {
        (Some(b), _) => b,
        (None, Some(b)) => b.clone(),
        (None, None) => return Err(Stop::Usage(format!("no installed game to read the build from ({}); pass --build", game.err().unwrap_or_default()))),
    };
    let date = match flag(args, "--date") {
        Some(d) if mark::scheme::parse_date(&d).is_some() => d,
        Some(d) => return Err(Stop::Usage(format!("--date {d} is not a date (YYYY-MM-DD)"))),
        None => mark::scheme::date_text(mark::scheme::today()),
    };
    // the paks among the files, where they are, for the drift a proof must answer to (below)
    let mut pak_paths: Vec<PathBuf> = Vec::new();
    let held = filmed.as_ref().filter(|_| named.is_empty());
    let files: Vec<proofs::FileId> = if let Some(f) = held {
        f.files.clone()
    } else if named.is_empty() {
        let g = game.as_ref().map_err(|e| Stop::Usage(format!("{e}; pass --pak FILE to prove files that are not installed")))?;
        let owners = ctx.owners();
        let files = proofs::installed(g, &owners).map_err(|e| Stop::Refused(format!("{}: what is installed is not readable as the install ledger has it, so nothing was recorded: {e}", ctx.label())))?;
        if files.is_empty() {
            return Err(Stop::Refused(format!(
                "{}: the install ledger holds no file for {} in {}, so there are no bytes to prove; install the mod (`magician install`), run its in-game pass, then prove it (or name released files with --pak). Nothing was recorded",
                ctx.label(),
                owners.join(", "),
                g.display()
            )));
        }
        let addons = install::Paths { citadel: g.join("citadel") }.addons();
        pak_paths.extend(files.iter().filter(|f| install::is_pak_name(&f.file)).map(|f| addons.join(crate::build::native(&f.file))));
        files
    } else {
        let mut v = Vec::new();
        for n in &named {
            let path = Path::new(n);
            v.push(proofs::named(path, &ctx.owner_for(path, game.as_deref().ok()).map_err(Stop::Usage)?).map_err(|e| Stop::Usage(format!("--pak {e}")))?);
            pak_paths.push(path.to_path_buf());
        }
        v
    };
    // A proof answers a re-prove, never a break. If these bytes were proven on an earlier build and their drift from
    // it to this one is broken (a bone they use renamed, a replaced original removed, a contract lost), no look in
    // game makes the bytes right, and recording one would make the next drift start past the break: refused.
    let mut ledger = proofs::Ledger::for_toml(&ctx.toml)?;
    let mut drift_json: Option<String> = None;
    let mut drift_note: Option<String> = None;
    let looked = if named.is_empty() && held.is_none() {
        Some(proofs::effective_for_paths(&pak_paths, game.as_deref().ok(), ctx.hero().as_deref())?)
    } else { None };
    // a release copy of the very paks a pass filmed was seen with what that pass loaded
    let effective: Option<String> = looked.as_ref().map(|e| e.digest.clone()).or_else(|| filmed.as_ref().filter(|f| f.build == build && f.holds(&files)).map(|f| f.effective.clone()));
    let history = ledger.artifact_history(&files);
    if let Some(from) = proven_before(&history, &build).cloned() {
        if let Some(f) = held {
            // the paks may be gone: what they were compared with was asked while they were in
            drift_json = f.drift_from(&from);
            let why = match &drift_json {
                None => Some("that proof was recorded after this pass"),
                Some(d) => d.contains("\"state\":\"unknown\"").then_some("it could not be when the pass ended"),
            };
            drift_note = why.map(|w| format!("not compared with {from}, the build these bytes were proven on before: {w}"));
        }
    }
    if let Some(from) = proven_before(&history, &build).filter(|_| held.is_none()).cloned() {
        let here = installed.as_deref() == Some(build.as_str());
        let gf = game.as_ref().ok().filter(|_| here).map(|g| gamefiles::GameFiles::open(g, None));
        let j = jsonout::Obj::new().str("from", &from).str("to", &build);
        match mod_drift(&pak_paths, &from, &build, gf.as_ref()) {
            Ok(md) if md.bad() > 0 => {
                return Err(Stop::Refused(format!(
                    "{}: these bytes were proven on {from}, and their contract broke between {from} and {build}: {}. A proof on {build} would not make them work: a look in game answers a re-prove, and a break is fixed only by new bytes (rebuild against build {build}, install, run the pass, prove those). Nothing was recorded",
                    ctx.label(),
                    md.broken_text(3)
                )));
            }
            Ok(md) => drift_json = Some(j.str("state", md.state()).int("changed", md.changed() as i64).int("rig", md.rig() as i64).build()),
            Err(e) => {
                drift_note = Some(format!("not compared with {from}, the build these bytes were proven on before: {e}"));
                drift_json = Some(j.str("state", "unknown").str("why", &e).build());
            }
        }
    }
    if hold {
        let dir = evidence_dir.unwrap_or_default();
        let e = looked.unwrap_or_default();
        let filmed = proofs::Filmed { build: build.clone(), files, effective: e.digest, drift: drift_json };
        let path = filmed.write(&dir, &ctx.label())?;
        say!("{}: {} file(s) of build {build} held in {}; a proof is recorded once somebody has looked at the pass: `magician prove --evidence {}`", ctx.label(), filmed.files.len(), path.display(), dir.display());
        if let Ok(g) = &game {
            for o in proofs::others_text(&e.others, g) {
                say!("  note: seen while {o}");
            }
        }
        if json_mode() {
            let rows = filmed.files.iter().map(|f| jsonout::Obj::new().str("owner", &f.owner).str("file", &f.file).str("crc", &f.crc).str("sha256", &f.sha256).build());
            outln!("{}", jsonout::Obj::new().str("schema", "magician.prove/1").str("mod", &ctx.label()).str("build", &build).bool("recorded", false).str("held", &path.display().to_string()).raw("files", jsonout::arr(rows)).str("effective_sha256", &filmed.effective).build());
        }
        return Ok(ExitCode::SUCCESS);
    }
    let evidence = match flag(args, "--evidence") {
        None => None,
        Some(e) => {
            let path = std::path::absolute(Path::new(&e)).unwrap_or_else(|_| PathBuf::from(&e));
            let index = if path.is_dir() { path.join("index.md") } else { path.clone() };
            if !path.exists() {
                return Err(Stop::Usage(format!("--evidence {}: not there (the folder the in-game pass wrote, with its index.md, or one file of it)", path.display())));
            }
            let sha = if index.is_file() { Some(grade::sha256::file(&index).map_err(|err| format!("{}: {err}", index.display()))?) } else { None };
            Some((path.display().to_string(), sha))
        }
    };
    let text = std::fs::read_to_string(&ctx.toml).map_err(|e| format!("{}: {e}", ctx.toml.display()))?;
    // The summary first, so a mod.toml it cannot be written into refuses before anything changes.
    let summary = patchday::add_proven(&text, &build)?;
    let before = ledger.text();
    let id = ledger.add_effective(&build, &date, &files, evidence.as_ref().map(|(p, s)| (p.as_str(), s.as_deref())), effective.as_deref()).map_err(Stop::Refused)?;
    let lpath = ctx.toml.with_file_name(proofs::FILE);
    let fresh = ledger.text() != before;
    if fresh {
        install::write_atomic(&lpath, ledger.text().as_bytes()).map_err(|e| format!("{}: {e}", lpath.display()))?;
    }
    if summary != text {
        install::write_atomic(&ctx.toml, summary.as_bytes()).map_err(|e| format!("{}: {e}", ctx.toml.display()))?;
    }
    let claimed = patchday::proven_builds(&summary);
    let binding = proofs::Binding::for_effective(&ledger, &claimed, &files, effective.as_deref());
    say!("{}: proof {id} of build {build} ({date}) {} {}", ctx.label(), if fresh { "recorded in" } else { "was already in" }, lpath.display());
    for f in &files {
        say!("  {:<20} {:<32} crc {}  sha256 {}", f.owner, f.file, f.crc, f.sha256);
    }
    if held.is_some() {
        say!("  these are the files that pass filmed ({}), whatever is installed now", proofs::FILMED);
    } else if named.is_empty() {
        for o in ctx.owners().iter().filter(|o| !files.iter().any(|f| install::same_mod(&f.owner, o))) {
            say!("  note: nothing is installed for {o}, so this proof says nothing about its files");
        }
    } else if filmed.as_ref().is_some_and(|f| !f.holds(&files)) {
        say!("  note: the pass in {} filmed other files than the ones named here ({})", evidence.as_ref().map_or("", |(p, _)| p.as_str()), proofs::FILMED);
    }
    if let Ok(g) = &game {
        for o in looked.iter().flat_map(|e| proofs::others_text(&e.others, g)) {
            say!("  note: seen while {o}");
        }
    }
    match &evidence {
        Some((p, Some(s))) if Path::new(p).is_dir() => say!("  evidence {p} (index.md sha256 {s})"),
        Some((p, Some(s))) => say!("  evidence {p} (sha256 {s})"),
        Some((p, None)) => say!("  evidence {p} (no index.md in it: only the path is recorded)"),
        None => say!("  no evidence folder named (--evidence DIR records the session the pass was written into)"),
    }
    if let Some(i) = installed.as_ref().filter(|i| **i != build) {
        say!("  note: build {build} is not the installed build {i}: recorded as given");
    }
    if let Some(n) = &drift_note {
        say!("  note: {n}");
    }
    say!("  these bytes are proven on {}; [proven] builds lists {}{}", binding.bound_text(), claimed.join(", "), if binding.unbound().is_empty() { String::new() } else { format!("; {}", binding.unbound_note()) });
    if json_mode() {
        let rows = files.iter().map(|f| jsonout::Obj::new().str("owner", &f.owner).str("file", &f.file).str("crc", &f.crc).str("sha256", &f.sha256).build());
        let doc = jsonout::Obj::new()
            .str("schema", "magician.prove/1")
            .str("mod", &ctx.label())
            .str("build", &build)
            .str("date", &date)
            .str("proof", &id)
            .bool("recorded", fresh)
            .str("ledger", &lpath.display().to_string())
            .raw("files", jsonout::arr(rows))
            .opt_str("evidence", evidence.as_ref().map(|(p, _)| p.as_str()))
            .opt_str("evidence_sha256", evidence.as_ref().and_then(|(_, s)| s.as_deref()))
            .opt_str("effective_sha256", effective.as_deref())
            .strs("proven", &binding.bound)
            .strs("unbound", &binding.unbound())
            .raw("drift", drift_json.unwrap_or_else(|| "null".into()))
            .build();
        outln!("{doc}");
    }
    Ok(ExitCode::SUCCESS)
}
