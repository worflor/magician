//! `magician doctor`: is this machine ready, and what exactly to do where it is not. One line per thing Magician
//! depends on, each `ok`, `todo` (works, but do this), `skip` (optional, not set up) or `FAIL` (commands that need it
//! stop), with the command or the config line that fixes it. Reads only; exit 1 when something fails.

use super::*;
use crate::modctx::ModCtx;
use crate::style;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ok,
    Todo,
    Skip,
    Fail,
}

impl State {
    pub fn id(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Todo => "todo",
            State::Skip => "skip",
            State::Fail => "FAIL",
        }
    }
}

pub struct Check {
    pub name: &'static str,
    pub state: State,
    pub detail: String,
    pub fix: Option<String>,
}

fn c(name: &'static str, state: State, detail: impl Into<String>, fix: Option<String>) -> Check {
    Check { name, state, detail: detail.into(), fix }
}

/// An example path for a fix, written as this system writes paths.
fn native(windows: &str) -> String {
    if cfg!(windows) { windows.to_string() } else { windows.replace('\\', "/") }
}

/// Whether a program named without a folder is on PATH.
fn on_path(name: &Path) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) { vec![String::new(), ".exe".into(), ".cmd".into(), ".bat".into()] } else { vec![String::new()] };
    std::env::split_paths(&std::env::var_os("PATH")?).find_map(|d| exts.iter().map(|e| d.join(format!("{}{e}", name.display()))).find(|p| p.is_file()))
}

/// The stock `gameinfo.gi` Magician kept for a build (`install`'s backup before its first edit): this build's, else the
/// newest of an earlier build, with the build it is of.
pub fn stock_gameinfo(citadel: &Path, build: Option<&str>) -> Option<(String, PathBuf)> {
    let want: Option<u64> = build.and_then(|b| b.parse().ok());
    let mut found: Vec<(u64, PathBuf)> = std::fs::read_dir(citadel)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let b: u64 = n.strip_prefix("gameinfo.gi.magician-backup-")?.parse().ok()?;
            want.is_none_or(|w| b <= w).then(|| (b, e.path()))
        })
        .collect();
    found.sort();
    found.pop().map(|(b, p)| (b.to_string(), p))
}

/// The game's `gameinfo.gi` against the build's stock file (`gameinfo.rs`): its SearchPaths, and the sections a config
/// must not change.
fn gameinfo_check(citadel: &Path, build: Option<&str>) -> Check {
    let Ok(now) = std::fs::read_to_string(citadel.join("gameinfo.gi")) else { return c("gameinfo", State::Skip, "gameinfo.gi could not be read", None) };
    let Some((of, stock)) = stock_gameinfo(citadel, build) else {
        return c("gameinfo", State::Skip, "no stock gameinfo.gi on record to compare with (the first `magician install` on a build keeps one)", None);
    };
    let Ok(st) = std::fs::read_to_string(&stock) else { return c("gameinfo", State::Skip, format!("{} could not be read", stock.display()), None) };
    let older = if build.is_some_and(|b| b != of) { format!(" (build {of}'s; this build's is not on record)") } else { String::new() };
    let d = crate::gameinfo::diff(&now, &st);
    let mut said = Vec::new();
    let (_, syntax) = crate::gameinfo::parse_checked(&now);
    if !syntax.is_empty() {
        said.push(format!("syntax error(s): {}", syntax.join("; ")));
    }
    let missing_sec = crate::gameinfo::missing_sections(&now, &st);
    if !missing_sec.is_empty() {
        said.push(format!("missing stock GameInfo section(s){older}: {}", missing_sec.join(", ")));
    }
    if !d.missing.is_empty() {
        said.push(format!("SearchPaths lacks {} of the stock file{older}: a block pasted from an older guide or another manager, so what those paths mount does not load", d.missing.iter().map(|l| format!("`{l}`")).collect::<Vec<_>>().join(", ")));
    }
    if !d.added.is_empty() {
        said.push(format!("SearchPaths adds {} beside Magician's addons mount (another manager's, or a pasted block)", d.added.iter().map(|l| format!("`{l}`")).collect::<Vec<_>>().join(", ")));
    }
    if d.reordered {
        said.push(format!("SearchPaths lists the stock file's paths in another order{older}: the first that holds a file wins, so the game may load another one than it should"));
    }
    if !d.restricted.is_empty() {
        said.push(format!("{} differ from the stock file{older}: a party with such a change is refused matchmaking ('has unsupported changes', a community report, UNVERIFIED here)", d.restricted.join(", ")));
    }
    let missing_boot = crate::gameinfo::missing_boot_paths(&now);
    if !missing_boot.is_empty() {
        said.push(format!("SearchPaths mounts a custom Game folder before 'Game citadel' without {}: the engine derives MOD from the first Game entry, so startup fails on user_keys_default", missing_boot.join(" and ")));
    }
    if let (Some(c), Some(s)) = (crate::gameinfo::pgi_version(&now), crate::gameinfo::pgi_version(&st)) {
        if !c.eq_ignore_ascii_case(&s) {
            said.push(format!("PGIVersion '{c}' differs from stock '{s}'{older} (copied from another build's gameinfo.gi)"));
        }
    }
    let nested = crate::gameinfo::nested_convar_diffs(&now, &st);
    if !nested.is_empty() {
        said.push(format!("nested ConVars differ from stock{older}: {}", nested.iter().take(4).map(|(k, c, s)| format!("{k}={c} (stock {s})")).collect::<Vec<_>>().join(", ")));
    }
    let specs = build.and_then(|b| crate::gameinfo::load_convar_specs(&crate::reference_root().join(b).join("convars.tsv")));
    let known = if specs.is_some() { None } else { citadel.parent().and_then(crate::gameinfo::live_convars) };
    let au = crate::gameinfo::audit_convars_with_specs(&now, known.as_ref(), specs.as_ref(), Some(&st));
    if !au.locked.is_empty() {
        let more = if au.locked.len() > 6 { format!(" (+{} more)", au.locked.len() - 6) } else { String::new() };
        said.push(format!("{} gameinfo_cannot_override ConVar(s) ignored by the engine: {}{more}", au.locked.len(), au.locked.iter().take(6).cloned().collect::<Vec<_>>().join(", ")));
    }
    if !au.out_of_range.is_empty() {
        said.push(format!("{} out-of-range ConVar(s): {}", au.out_of_range.len(), au.out_of_range.iter().take(4).map(|(k, v, lo, hi)| format!("{k}={v} (bounds {:?}..={:?})", lo, hi)).collect::<Vec<_>>().join(", ")));
    }
    if !au.conflicting.is_empty() {
        said.push(format!("{} ConVar(s) set more than once with conflicting values: {}", au.conflicting.len(), au.conflicting.iter().take(4).map(|(k, v)| format!("{k} ({})", v.join(" -> "))).collect::<Vec<_>>().join(", ")));
    }
    if !au.duplicates.is_empty() {
        said.push(format!("{} duplicate ConVar(s): {}", au.duplicates.len(), au.duplicates.iter().take(4).map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", ")));
    }
    if !au.unknown.is_empty() {
        let more = if au.unknown.len() > 6 { format!(" (+{} more)", au.unknown.len() - 6) } else { String::new() };
        said.push(format!("{} ConVar(s) not found in this build's game binaries: {}{more}", au.unknown.len(), au.unknown.iter().take(6).map(|(k, s)| match s { Some(n) => format!("{k} (nearest: {n})"), None => k.clone() }).collect::<Vec<_>>().join(", ")));
    }
    if said.is_empty() {
        return c("gameinfo", State::Ok, format!("as the stock file{older}, with the addons mount; no section a config must not touch is changed"), None);
    }
    c("gameinfo", State::Todo, said.join("; "), Some(format!("verify the game's files in Steam (it puts the stock file back), then `magician install` mounts addons again; the stock file is {}", stock.display())))
}

/// Every check, in the order a new machine would meet them. `args` are the command's (`--game`, `--csdk`, `--vrf`,
/// `--policy`, `--mod`).
pub fn checks(args: &[String]) -> Vec<Check> {
    let mut out = Vec::new();
    let config = paths::config_file();
    let config_line = |key: &str, example: &str| match &config {
        Some(p) => format!("add `{key} = {example}` to {}", p.display()),
        None => format!("set MAGICIAN_CONFIG to a file and add `{key} = {example}` to it"),
    };
    match &config {
        Some(p) if p.is_file() => out.push(c("config", State::Ok, p.display().to_string(), None)),
        Some(p) => out.push(c("config", State::Ok, format!("none at {} (every location is found or defaulted; a line there overrides one)", p.display()), None)),
        None => out.push(c("config", State::Skip, "no location for one (set MAGICIAN_CONFIG)", None)),
    }

    out.push(c("toolchain", State::Ok, format!("{}, built {}", cli::version(), env!("MAGICIAN_GIT_DATE")), None));
    // The one online check, and only when asked for (doctor is offline otherwise): it is a note, never a failure.
    if args.iter().any(|a| a == "--updates") {
        out.push(crate::update::doctor_check(args));
    }

    // The game, its build and whether it mounts the addons folder.
    let game = paths::game(flag(args, "--game"));
    let build = match &game {
        Ok(g) => {
            out.push(c("game", State::Ok, format!("{} ({})", g.path.display(), g.source), None));
            match game_build(&g.path) {
                Ok(b) => {
                    out.push(c("build", State::Ok, format!("Deadlock build {b}"), None));
                    Some(b)
                }
                Err(e) => {
                    out.push(c("build", State::Fail, e, Some("verify the game's files in Steam".into())));
                    None
                }
            }
        }
        Err(e) => {
            out.push(c("game", State::Fail, e.clone(), Some(format!("pass --game <.../Deadlock/game>, set DEADLOCK_GAME, or {}", config_line("game", &native("<...>\\steamapps\\common\\Deadlock\\game"))))));
            None
        }
    };
    if let Ok(g) = &game {
        let gi = g.path.join("citadel").join("gameinfo.gi");
        match std::fs::read_to_string(&gi).map_err(|e| e.to_string()).and_then(|t| install::add_addons_search_path(&t)) {
            Ok(None) => out.push(c("mounted", State::Ok, "gameinfo.gi loads citadel/addons", None)),
            Ok(Some(_)) => out.push(c("mounted", State::Todo, "gameinfo.gi does not load citadel/addons above the game's own files (a game update resets it)", Some("the next `magician install` adds it, with a backup".into()))),
            Err(e) => out.push(c("mounted", State::Fail, format!("{}: {e}", gi.display()), Some("verify the game's files in Steam".into()))),
        }
        out.push(gameinfo_check(&g.path.join("citadel"), build.as_deref()));
        let state = match install::game_running() {
            Ok(true) => {
                let holder = std::fs::read_to_string(paths::game_lock().path).ok().and_then(|t| install::lock_holder(&t));
                format!(
                    "running, {}: install and uninstall refuse until it closes, unless the caller holds the game lock",
                    holder.map(|h| format!("held by {h} (game lock)")).unwrap_or_else(|| "nobody holds the game lock (someone is playing)".into())
                )
            }
            Ok(false) => "not running".into(),
            Err(e) => format!("can't tell ({e}); install and uninstall will ask for --ignore-game"),
        };
        out.push(c("running", State::Ok, state, None));
    }

    // The reference folder and what it holds for the installed build.
    let reference = paths::reference();
    out.push(c("reference", State::Ok, format!("{} ({})", reference.path.display(), reference.source), None));
    // The front door's Python tools (magician session, bundle, source).
    match (paths::toolkit(), paths::python()) {
        (Ok(t), Ok((py, pre))) => out.push(c("toolkit", State::Ok, format!("{} ({}); Python {}{} ({}): magician session, bundle, source and publish run", t.path.display(), t.source, py.path.display(), pre.iter().map(|a| format!(" {a}")).collect::<String>(), py.source), None)),
        (Err(e), _) => out.push(c("toolkit", State::Todo, format!("magician session, bundle, source and publish can't run: {e}"), Some("set MAGICIAN_HOME to the magician folder (or `home = ...` in the config file)".into()))),
        (_, Err(e)) => out.push(c("toolkit", State::Todo, format!("magician session, bundle, source and publish can't run: {e}"), Some("install Python 3, or set MAGICIAN_PYTHON (or `python = ...` in the config file)".into()))),
    }
    // The camera reads recordings through a Python package of its own.
    if let (Ok(t), Ok((py, pre))) = (paths::toolkit(), paths::python()) {
        let asked = std::process::Command::new(&py.path).args(&pre).arg("-I").arg(t.path.join("cinema").join("track.py")).arg("ready").stdin(std::process::Stdio::null()).output();
        out.push(match asked {
            Ok(o) if o.status.success() => c("camera", State::Ok, format!("recordings are read by {}: magician camera runs", String::from_utf8_lossy(&o.stdout).trim()), None),
            Ok(o) => {
                let why = String::from_utf8_lossy(&o.stderr).trim().replace(['\r', '\n'], " ");
                let (why, fix) = why.split_once(". ").map_or((why.clone(), None), |(a, b)| (a.to_string(), Some(b.to_string())));
                c("camera", State::Skip, format!("magician camera can't read a recording: {why}"), fix)
            }
            Err(e) => c("camera", State::Skip, format!("magician camera can't run: {e}"), None),
        });
    }
    if let Some(b) = &build {
        let base = default_baseline_path(b);
        if base.is_file() {
            out.push(c("baseline", State::Ok, format!("build {b}: {}", base.display()), None));
        } else {
            out.push(c("baseline", State::Todo, format!("none for build {b} yet (lint reads the game live until there is; drift and patch day need it)"), Some("magician baseline   (a few seconds; a lint or check on this machine's game captures it too)".into())));
        }
        let rig = patchday::rig_path(&reference.path, b);
        if !rig.is_file() && base.is_file() {
            out.push(c("rig", State::Todo, format!("no rig sidecar for build {b}: drift can't name a renamed bone"), Some("magician baseline".into())));
        }
        if !patchday::engine_path(&reference.path, b).is_file() && base.is_file() {
            out.push(c("engine", State::Todo, format!("no engine sidecar for build {b}: the next patch day can't say whether the engine changed"), Some("magician patchday --capture   (writes only what is missing)".into())));
        }
        let users = users_index_path(b);
        let rev = std::fs::read_to_string(&users).ok().map(|t| crate::gamefiles::index_rev(&t));
        if rev.is_some_and(|r| r >= crate::gamefiles::INDEX_REV) {
            out.push(c("users", State::Ok, format!("users index for build {b}"), None));
        } else if rev.is_some() {
            out.push(c("users", State::Todo, format!("the users index for build {b} is from an older Magician: the shared-file rule (M090) does not read it (M091)"), Some("magician index   (a few minutes)".into())));
        } else {
            out.push(c("users", State::Skip, format!("no users index for build {b}: the shared-file rule (M090) does not run"), Some("magician index   (optional; a few minutes)".into())));
        }
        let on_record = patchday::builds_on_record(&reference.path);
        let older: Vec<&String> = on_record.iter().filter(|x| *x != b).collect();
        out.push(c("history", State::Ok, if older.is_empty() { "no earlier build on record (drift has nothing to compare from until the next patch)".to_string() } else { format!("earlier builds on record: {}", older.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")) }, None));
    }

    // The tools only some commands need.
    let vrf = paths::vrf(flag(args, "--vrf"));
    let vrf_at = if vrf.path.components().count() > 1 { Some(vrf.path.clone()).filter(|p| p.is_file()) } else { on_path(&vrf.path) };
    match vrf_at {
        Some(p) => out.push(c("viewer", State::Ok, format!("Source 2 Viewer CLI {} ({})", p.display(), vrf.source), None)),
        None => out.push(c("viewer", State::Skip, format!("no Source 2 Viewer CLI at {} ({}): only the offline renders in qa/ need it", vrf.path.display(), vrf.source), Some(format!("install Source 2 Viewer 21.1's CLI (github.com/ValveResourceFormat/ValveResourceFormat, release 21.1), then {}", config_line("vrf", if cfg!(windows) { "<...>\\Source2Viewer-CLI.exe" } else { "<...>/Source2Viewer-CLI" }))))),
    }
    match paths::csdk(flag(args, "--csdk")) {
        Ok(f) => {
            // the compiler is in one of the CSDK's bin folders (win64, win64_nm; build.rs picks per addon)
            let bin = f.path.join("game").join("bin");
            let has_rc = std::fs::read_dir(&bin).into_iter().flatten().flatten().any(|e| e.path().join("resourcecompiler.exe").is_file());
            if !has_rc {
                out.push(c("csdk", State::Fail, format!("{} ({}) has no resourcecompiler.exe in a folder under game/bin", f.path.display(), f.source), Some("point it at the CSDK 13 folder that holds content/ and game/".into())));
            } else {
                let d = crate::csdk::describe(&f.path);
                // Valve's compiler is a Windows program: elsewhere Wine runs it (paths::wine)
                match paths::wine() {
                    Ok(None) => out.push(c("csdk", State::Ok, format!("{} ({}): {}", f.path.display(), f.source, d.summary()), None)),
                    Ok(Some((w, p))) => out.push(c("csdk", State::Ok, format!("{} ({}): {}; resourcecompiler.exe runs under Wine {} ({}), prefix {} ({})", f.path.display(), f.source, d.summary(), w.path.display(), w.source, p.path.display(), p.source), None)),
                    Err(e) => out.push(c("csdk", State::Todo, format!("{} ({}), but build and release can't compile: {e}", f.path.display(), f.source), Some("apt install wine64 (Debian and Ubuntu), or set MAGICIAN_WINE".into()))),
                }
                if let (Some(a), Some(b)) = (&d.game_build, &build) {
                    if a != b {
                        out.push(c("csdk-game", State::Ok, format!("the CSDK's game files are build {a}, the installed game {b}: it compiles against its own copy of the shaders and defaults"), None));
                    }
                }
                // a gap Magician does not work round, said with what it breaks; the rest are in `magician csdk`
                for g in d.open_gaps() {
                    let fix = match g.id {
                        "onedrive" => Some("move the CSDK out of the synced folder (and set `csdk =` to the new place)".to_string()),
                        "asset-info" => Some("rename game/citadel/readonly_tools_asset_info.binOFF to readonly_tools_asset_info.bin".to_string()),
                        _ => g.handled.clone(),
                    };
                    out.push(c("csdk-gap", State::Todo, format!("{}: {}{}", g.what, g.breaks, if g.seen { "" } else { " (community report)" }), fix));
                }
            }
        }
        Err(_) => out.push(c("csdk", State::Skip, "no CSDK: only build, release and sign need it", Some(config_line("csdk", &native("<...>\\Reduced_CSDK_13"))))),
    }
    match load_policy(args) {
        Ok(p) => out.push(c("policy", State::Ok, format!("{} ({})", p.file.as_deref().unwrap_or("built-in"), if p.overrides().is_empty() { "the defaults".to_string() } else { format!("{} key(s) moved", p.overrides().len()) }), None)),
        Err(e) => out.push(c("policy", State::Fail, e.text().to_string(), Some("fix the line it names, or remove `policy =` from the config".into()))),
    }

    // The mod of this folder.
    let ctx = match flag(args, "--mod") {
        Some(m) => ModCtx::load(Path::new(&m), "--mod").map(Some),
        None => ModCtx::discover(),
    };
    match ctx {
        Err(e) => out.push(c("mod", State::Fail, e, None)),
        Ok(None) => out.push(c("mod", State::Skip, "no mod.toml in this folder or above it", Some("magician init <pak>   (then run magician from that folder)".into()))),
        Ok(Some(m)) => {
            out.push(c("mod", State::Ok, format!("{}: {} ({})", m.label(), m.toml.display(), m.found), None));
            let stock = game.as_ref().ok().map(|g| gamefiles::GameFiles::open(&g.path, None));
            match m.authoring() {
                Ok(authoring) => {
                    for tool in &authoring.tools {
                        let resolved = paths::on_path(tool).or_else(|| {
                            let local = m.rel(tool);
                            local.is_file().then_some(local)
                        }).or_else(|| paths::config(tool).map(PathBuf::from).filter(|p| p.is_file()));
                        out.push(c("authoring-tool", if resolved.is_some() { State::Ok } else { State::Fail },
                            match resolved {
                                Some(path) => format!("{tool}: {}", path.display()),
                                None => format!("{tool}: required by [authoring] tools and unavailable"),
                            }, None));
                    }
                    for entry in authoring.inputs.iter().chain(&authoring.steps) {
                        if let Some(path) = entry.strip_prefix("stock:") {
                            let compiled = lint::deep::compiled(path);
                            let state = match &stock {
                                None => State::Skip,
                                Some(g) if g.paks.iter().any(|p| p.find(&compiled).is_some()) => State::Ok,
                                Some(_) => State::Fail,
                            };
                            out.push(c("authoring-stock", state, format!("{compiled} on the installed build"), None));
                        } else {
                            let path = m.rel(entry);
                            out.push(c("authoring-input", if path.exists() { State::Ok } else { State::Fail }, path.display().to_string(), None));
                        }
                    }
                    for pin in &authoring.pins {
                        let check = pin.rsplit_once('#').and_then(|(path, expected)| {
                            grade::sha256::file(&m.rel(path)).ok().map(|actual| actual == expected)
                        }).unwrap_or(false);
                        out.push(c("authoring-revision", if check { State::Ok } else { State::Fail }, pin.clone(), Some("use path#sha256 and restore the expected tool file".into())));
                    }
                    for entry in &authoring.outputs {
                        let path = m.rel(entry);
                        out.push(c("authoring-output", if path.exists() { State::Ok } else { State::Todo }, path.display().to_string(), None));
                    }
                }
                Err(e) => out.push(c("authoring", State::Fail, e, None)),
            }
            let table = game.as_ref().ok().and_then(|g| heroes::Heroes::from_game(&g.path).ok());
            match (m.hero(), &table) {
                (None, _) => out.push(c("hero", State::Todo, "the mod.toml names no hero", Some("add hero = \"<hero>\" under [mod]".into()))),
                (Some(h), Some(t)) => match t.resolve(&h) {
                    Ok(x) => out.push(c("hero", State::Ok, x.label(), None)),
                    Err(e) => out.push(c("hero", State::Fail, e, Some("fix [mod] hero in the mod.toml".into()))),
                },
                (Some(h), None) => out.push(c("hero", State::Ok, format!("{h} (not checked: no hero table without the game)"), None)),
            }
            let paks = m.paks(game.as_ref().ok().map(|g| g.path.as_path())).unwrap_or_else(|e| {
                out.push(c("ledger", State::Fail, e, None));
                Vec::new()
            });
            if paks.is_empty() {
                out.push(c("paks", State::Todo, "none found: not in [mod] paks, not beside the mod.toml, not installed", Some("add paks = [\"pak33_dir.vpk\"] under [mod], or `magician release` / `install` it".into())));
            }
            for p in &paks {
                let state = if p.path.is_file() { State::Ok } else { State::Fail };
                out.push(c("pak", state, format!("{} ({}){}", p.path.display(), p.source, if state == State::Fail { ": not there" } else { "" }), None));
            }
            let kin = m.unclaimed_kin(game.as_ref().ok().map(|g| g.path.as_path())).unwrap_or_default();
            if !kin.is_empty() {
                out.push(c("owners", State::Todo, format!("the install ledger holds files for {} too, which this mod.toml does not claim", kin.join(", ")), Some(format!("if they are this mod's: owners = [{}] under [mod]", kin.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(", ")))));
            }
            let csdk = paths::csdk(flag(args, "--csdk")).ok().map(|f| f.path);
            let (allow, _) = paths::mod_allowances(&m.toml, &m.text, csdk.as_deref());
            for a in &allow {
                out.push(c("allow", State::Ok, format!("{} ({})", a.path.display(), a.source), None));
            }
            for s in m.scenes() {
                out.push(c("scene", State::Ok, format!("{} ({})", s.path.display(), s.source), None));
            }
            // Proven is asked of the bytes: the mod's own paks, else what is installed for it (proofs.rs).
            let game_path = game.as_ref().ok().map(|g| g.path.as_path());
            let ledger = crate::proofs::Ledger::for_toml(&m.toml);
            let bytes = crate::proofs::mod_bytes(&m, game_path);
            match (ledger, bytes) {
                (Err(e), _) => out.push(c("proven", State::Fail, e, Some(format!("fix or remove {}", crate::proofs::FILE)))),
                (_, Err(e)) => out.push(c("proven", State::Todo, format!("the installed files can't be held to a proof: {e}"), Some("magician install --status; reinstall the mod".into()))),
                (Ok(l), Ok(files)) => {
                    let paks: Vec<_> = m.paks(game_path).unwrap_or_default().into_iter().map(|p| p.path).collect();
                    let effective = l.has_effective().then(|| crate::proofs::effective_for_paths(&paks, game_path, m.hero().as_deref()).ok()).flatten();
                    let b = crate::proofs::Binding::for_effective(&l, &m.proven(), &files, effective.as_ref().map(|e| e.digest.as_str()));
                    let note = b.unbound_note();
                    let note = if note.is_empty() { String::new() } else { format!("; {note}") };
                    let beside = build.as_ref().zip(game_path).zip(effective.as_ref()).and_then(|((v, g), e)| crate::proofs::beside_text(&b, v, e, g));
                    let clear = beside.as_ref().and_then(|_| crate::proofs::way_clear(&l, build.as_ref()?, &files, &paks, game_path?, m.hero().as_deref(), effective.as_ref()?));
                    let note = [beside, clear].into_iter().flatten().fold(note, |n, t| format!("{n}; {t}"));
                    let bad = if l.problems.is_empty() { String::new() } else { format!("; {} line(s) of {} do not read", l.problems.len(), crate::proofs::FILE) };
                    let fix = "the in-game pass, looked at, then magician prove --evidence <its folder>";
                    match (&build, b.last()) {
                        (Some(v), Some(_)) if b.holds(v) => out.push(c("proven", State::Ok, format!("these bytes on build {v} ({} in all){note}{bad}", b.bound.len()), None)),
                        (Some(v), Some(last)) => out.push(c("proven", State::Todo, format!("these bytes last on build {last}, not on {v}{note}{bad}"), Some(format!("magician check, then {fix}")))),
                        (_, None) => out.push(c("proven", State::Todo, format!("these bytes on no build yet{note}{bad}"), Some(fix.into()))),
                        (None, Some(last)) => out.push(c("proven", State::Ok, format!("these bytes last on build {last}{note}{bad}"), None)),
                    }
                }
            }
        }
    }
    out
}

pub fn cmd_doctor(args: &[String]) -> R {
    let checks = checks(args);
    let fail = checks.iter().filter(|c| c.state == State::Fail).count();
    let todo = checks.iter().filter(|c| c.state == State::Todo).count();
    let build = checks.iter().find(|c| c.name == "build" && c.state == State::Ok).map(|c| c.detail.clone());
    if json_mode() {
        let rows = checks.iter().map(|c| jsonout::Obj::new().str("name", c.name).str("state", &c.state.id().to_ascii_lowercase()).str("detail", &c.detail).opt_str("fix", c.fix.as_deref()).build());
        outln!("{}", jsonout::Obj::new().str("schema", "magician.doctor/1").str("toolchain", &cli::version()).int("failing", fail as i64).int("todo", todo as i64).raw("checks", jsonout::arr(rows)).build());
    } else {
        let verdict = if fail > 0 { style::paint(&format!("{fail} failing"), style::Tone::Bad) } else if todo > 0 { style::paint(&format!("{todo} to do"), style::Tone::Warn) } else { style::paint("ready", style::Tone::Good) };
        say!("magician doctor: {verdict}{}", build.map(|b| format!("  ({b})")).unwrap_or_default());
        say!("");
        for c in &checks {
            say!("  {} {:<10} {}", style::word(c.state.id(), 5), c.name, c.detail);
            if let Some(f) = &c.fix {
                if c.state != State::Ok {
                    say!("  {:<5} {:<10} {} {f}", "", "", style::paint("->", style::Tone::Dim));
                }
            }
        }
    }
    Ok(if fail > 0 { ExitCode::from(cli::BROKEN) } else { ExitCode::SUCCESS })
}
