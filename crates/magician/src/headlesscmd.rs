//! `magician headless`: Deadlock's own server from a private folder, with no window (the `headless` crate).
//!
//! `run` is the whole of it: take a seat, make its folder, start the server, send it its commands, end it, look that
//! the game's own files are as they were, and remove the folder. The process that does this owns the server: they are
//! in one job, so the server ends with it however it ends, and what it leaves on the disk is cleared by the next
//! headless command. `up` is a `run` with no window that stays; `send`, `status` and `down` talk to it through files.
//! `check` is two runs of one script, with a mod's paks and without, and what the mod changed (`headlesscheck`).
//! What Windows and Linux do differently is in `headlessos`.

use crate::cli::Stop;
use crate::{flag, positional, R};
use headless::seat::{self, Taken};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// How many runs' logs are kept.
const KEEP_RUNS: usize = 10;
/// How many of the game's own scenes are kept, one a hero and build (about 3 MB each).
const KEEP_STOCK: usize = 24;

pub fn cmd_headless(args: &[String]) -> R {
    let rest = args.get(1..).unwrap_or(&[]);
    let root = paths_root();
    match args.first().map(String::as_str) {
        Some("run") => run(rest, &root),
        Some("up") => up(rest, &root),
        Some("check") => check(rest, &root),
        Some("send") => send(rest, &root),
        Some("status") => status(&root),
        Some("down") => down(rest, &root),
        Some(o) => Err(Stop::Usage(format!("headless run, up, check, send, status or down, not {o:?}"))),
        None => Err(Stop::Usage("headless run, up, check, send, status or down (`magician help headless`)".into())),
    }
}

fn paths_root() -> PathBuf {
    crate::paths::headless().path
}

/// Every value of an option that may be given more than once.
fn values(args: &[String], name: &str) -> Vec<String> {
    args.windows(2).filter(|w| w[0] == name).map(|w| w[1].clone()).collect()
}

fn number(args: &[String], name: &str, default: u64) -> Result<u64, Stop> {
    flag(args, name).map_or(Ok(default), |v| v.parse().map_err(|_| Stop::Usage(format!("{name} takes a whole number, not {v:?}"))))
}

/// A run's lines (`headless::script`): the script's (`#` starts a comment), then the command line's.
fn commands(args: &[String]) -> Result<Vec<String>, Stop> {
    let mut out = Vec::new();
    if let Some(f) = flag(args, "--script") {
        let t = std::fs::read_to_string(&f).map_err(|e| Stop::Usage(format!("{f}: {e}")))?;
        out.extend(t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from));
    }
    out.extend(positional(args).into_iter().cloned());
    // a script that can't be read is an error now, not after the server has come up
    for l in &out {
        headless::script::parse(l).map_err(Stop::Usage)?;
    }
    Ok(out)
}

/// The game's app manifest: `steamapps/appmanifest_1422450.acf`, three folders above `game`.
fn manifest(game: &Path) -> PathBuf {
    game.ancestors().nth(3).unwrap_or(game).join("appmanifest_1422450.acf")
}
fn updating(game: &Path) -> bool {
    std::fs::read_to_string(manifest(game)).ok().and_then(|t| seat::steam_updating(&t)).unwrap_or(false)
}

/// Clear what dead runs left, and say so.
fn sweep(root: &Path) {
    let (cleared, stuck) = seat::sweep(root, &crate::lock::holder_alive);
    for t in cleared {
        errln!("magician: cleared seat {} of a run that ended without cleaning up (pid {})", t.index, t.pid);
    }
    for (t, e) in stuck {
        errln!("magician: seat {} of a dead run could not be cleared: {}: {e}", t.index, t.dir.display());
    }
}

/// The run's state file: `starting`, `up`, or `ended <exit code> <why>`.
const STATE: &str = "state.txt";
const CONSOLE: &str = "console.txt";
const STOP: &str = "stop.txt";

/// A running seat by its number, else the only one there is.
fn pick(root: &Path, which: Option<&String>) -> Result<Taken, Stop> {
    let all = seat::taken(root);
    match which {
        Some(w) => all.into_iter().find(|t| t.index.to_string() == *w).ok_or_else(|| Stop::Usage(format!("no server in seat {w} (`magician headless status`)"))),
        None if all.len() == 1 => Ok(all.into_iter().next().unwrap_or_default()),
        None if all.is_empty() => Err(Stop::Usage("no headless server is running".into())),
        None => Err(Stop::Usage("several headless servers are running: name a seat (`magician headless status`)".into())),
    }
}

fn send(args: &[String], root: &Path) -> R {
    use std::io::Write;
    let pos = positional(args);
    let which = pos.first().ok_or_else(|| Stop::Usage("headless send <seat> '<command>'...".into()))?;
    let t = pick(root, Some(which))?;
    let mut text = String::new();
    // the seat is the first word; a command may well be the same number
    for c in commands(&crate::without(args, which))? {
        text += &format!("{c}\n");
    }
    if text.is_empty() {
        return Err(Stop::Usage("headless send <seat> '<command>'...".into()));
    }
    let file = Path::new(t.get("run")).join(headless::COMMANDS);
    std::fs::OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| f.write_all(text.as_bytes())).map_err(|e| Stop::Broken(format!("{}: {e}", file.display())))?;
    Ok(ExitCode::SUCCESS)
}

fn status(root: &Path) -> R {
    sweep(root);
    let all = seat::taken(root);
    for t in &all {
        let state = std::fs::read_to_string(Path::new(t.get("run")).join(STATE)).unwrap_or_default();
        let age = crate::lock::now_secs().saturating_sub(t.started);
        say!("seat {}  {}  {}, build {}, port {}, {age} s, pid {}\n        {}", t.index, state.trim(), t.get("map"), t.get("build"), seat::PORT + t.index as u16, t.pid, t.get("run"));
    }
    if all.is_empty() {
        say!("no headless server is running ({})", root.display());
    }
    if !crate::TEXT.load(std::sync::atomic::Ordering::Relaxed) {
        let rows = all.iter().map(|t| {
            let state = std::fs::read_to_string(Path::new(t.get("run")).join(STATE)).unwrap_or_default();
            crate::jsonout::Obj::new().int("seat", t.index as i64).str("state", state.trim()).str("map", t.get("map")).str("build", t.get("build")).int("port", i64::from(seat::PORT) + t.index as i64).int("pid", i64::from(t.pid)).str("run", t.get("run")).build()
        });
        outln!("{}", crate::jsonout::Obj::new().str("schema", "magician.headless-status/1").raw("seats", crate::jsonout::arr(rows)).build());
    }
    Ok(ExitCode::SUCCESS)
}

fn down(args: &[String], root: &Path) -> R {
    let list = if args.iter().any(|a| a == "--all") { seat::taken(root) } else { vec![pick(root, positional(args).first().copied())?] };
    for t in &list {
        let _ = std::fs::write(Path::new(t.get("run")).join(STOP), "");
    }
    // its owner ends the server and removes the folder; if the owner is gone the sweep does
    let gone = || seat::taken(root).iter().all(|n| !list.iter().any(|t| t.index == n.index && t.pid == n.pid));
    for _ in 0..300 {
        if gone() {
            break;
        }
        sweep(root);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !gone() {
        return Err(Stop::Broken("a server did not end within 30 seconds (`magician headless status`)".into()));
    }
    for t in &list {
        say!("seat {} is down; its log is in {}", t.index, t.get("run"));
    }
    Ok(ExitCode::SUCCESS)
}

/// The server's process on Windows: everything after this is `headless::host`.
#[cfg(windows)]
pub fn host(config: &str) -> ExitCode {
    match headless::host::run(Path::new(config)) {
        Ok(c) => ExitCode::from(c.clamp(0, 255) as u8),
        Err(e) => {
            errln!("magician-headless: {e}");
            ExitCode::from(headless::launch::NOT_STARTED)
        }
    }
}
#[cfg(not(windows))]
pub fn host(_: &str) -> ExitCode {
    errln!("magician: a headless server is a Windows program; here `magician headless` starts it under Wine");
    ExitCode::from(crate::cli::REFUSED)
}

use here::{check, run, up};

mod here {
    use super::*;
    use crate::headlessos as os;
    use headless::driver::Lines;
    use headless::launch::{self, Config, Tail};
    use std::process::{Child, Stdio};
    use std::time::{Duration, Instant};

    /// The options of a run, as given to `run` or `up`.
    struct Plan {
        game: PathBuf,
        build: String,
        map: String,
        paks: Vec<PathBuf>,
        commands: Vec<String>,
        extra: Vec<String>,
        limit: Duration,
        realtime: bool,
        stay: bool,
        max: usize,
        out: PathBuf,
    }

    fn plan(args: &[String], root: &Path) -> Result<Plan, Stop> {
        let paks: Vec<PathBuf> = values(args, "--pak").into_iter().map(PathBuf::from).collect();
        let out = match flag(args, "--out") {
            Some(d) => std::path::absolute(&d).map_err(|e| format!("{d}: {e}"))?,
            None => a_run(root),
        };
        plan_with(args, paks, commands(args)?, values(args, "--set"), out)
    }

    /// A new folder for a run's files.
    fn a_run(root: &Path) -> PathBuf {
        root.join("runs").join(format!("{}-{}", crate::lock::now_secs(), std::process::id()))
    }

    fn plan_with(args: &[String], paks: Vec<PathBuf>, commands: Vec<String>, extra: Vec<String>, out: PathBuf) -> Result<Plan, Stop> {
        let game = crate::paths::game(flag(args, "--game"))?.path;
        let build = crate::game_build(&game)?;
        for p in &paks {
            let bytes = std::fs::File::open(p).and_then(|mut f| {
                let mut b = [0; 4];
                std::io::Read::read_exact(&mut f, &mut b).map(|()| b)
            });
            match bytes {
                Ok(b) if b == 0x55aa_1234_u32.to_le_bytes() => {}
                Ok(_) => return Err(Stop::Usage(format!("{} is not a pak (.vpk)", p.display()))),
                Err(e) => return Err(Stop::Usage(format!("{}: {e}", p.display()))),
            }
        }
        Ok(Plan {
            game,
            build,
            map: flag(args, "--map").unwrap_or_else(|| "new_player_basics".into()),
            paks,
            commands,
            extra,
            limit: Duration::from_secs(number(args, "--limit", 600)?.max(1)),
            realtime: args.iter().any(|a| a == "--realtime"),
            stay: args.iter().any(|a| a == "--stay"),
            max: number(args, "--seats", seat::MAX_SEATS as u64)?.clamp(1, 32) as usize,
            out,
        })
    }

    /// What a run came to.
    pub struct Outcome {
        pub seat: usize,
        pub out: PathBuf,
        /// Seconds from the start of the server to its map being up.
        pub startup: Option<f64>,
        pub wall: f64,
        pub made: (usize, usize, u64),
        /// Why it is not a clean run.
        pub trouble: Option<String>,
    }

    pub fn run(args: &[String], root: &Path) -> R {
        let p = plan(args, root)?;
        let stay = p.stay;
        let r = supervise(&p, root);
        if let (true, Err(e)) = (stay, &r) {
            // `up` waits on this file
            let _ = std::fs::create_dir_all(&p.out);
            let _ = std::fs::write(p.out.join(STATE), format!("ended {} {e}\n", e.code()));
        }
        let o = r?;
        let started = o.startup.map_or("never came up".to_string(), |s| format!("up in {s:.1} s"));
        say!("build {}, {}: {started}, {:.1} s in all; seat {} ({} files linked, {:.1} MB copied) is gone again", p.build, p.map, o.wall, o.seat, o.made.0, o.made.2 as f64 / 1e6);
        say!("  console  {}", o.out.join(CONSOLE).display());
        let hook = std::fs::read_to_string(o.out.join(headless::HOOK)).unwrap_or_default();
        if hook == "ok" {
            say!("  ticks    {}", o.out.join(headless::TICKS).display());
        } else if !hook.is_empty() {
            errln!("magician: this build's update loop isn't hooked: {hook}. The server runs, in real time, and takes console commands; it records no ticks");
        }
        if !crate::TEXT.load(std::sync::atomic::Ordering::Relaxed) {
            let mut d = crate::jsonout::Obj::new().str("schema", "magician.headless/1").str("build", &p.build).str("map", &p.map).str("run", &o.out.to_string_lossy()).bool("ok", o.trouble.is_none()).opt_str("trouble", o.trouble.as_deref()).str("hook", &hook).num("wall_s", o.wall);
            if let Some(s) = o.startup {
                d = d.num("startup_s", s);
            }
            outln!("{}", d.build());
        }
        match o.trouble {
            None => Ok(ExitCode::SUCCESS),
            Some(t) => {
                errln!("magician: {t}");
                Ok(ExitCode::from(crate::cli::BROKEN))
            }
        }
    }

    fn supervise(p: &Plan, root: &Path) -> Result<Outcome, Stop> {
        sweep(root);
        if updating(&p.game) {
            return Err(Stop::Refused("Steam is updating the game; a server would hold its files open. Try again when the update is done".into()));
        }
        let steam = crate::paths::steam_library()?;
        let io = |what: &str, e: std::io::Error| Stop::Broken(format!("{what}: {e}"));
        std::fs::create_dir_all(&p.out).map_err(|e| io(&p.out.display().to_string(), e))?;
        for old in [STATE, STOP, CONSOLE, headless::COMMANDS, headless::TICKS, headless::HOOK, headless::ERROR] {
            let _ = std::fs::remove_file(p.out.join(old));
        }
        if let Some(runs) = p.out.parent().filter(|r| *r == root.join("runs")) {
            seat::prune_runs(runs, KEEP_RUNS);
        }
        let owner = format!("pid {}\nstarted {}\nrun {}\nmap {}\nbuild {}\n", std::process::id(), crate::lock::now_secs(), p.out.display(), p.map, p.build);
        let Some(mut s) = seat::Seat::claim(root, p.max, &owner).map_err(|e| io("could not take a seat", e))? else {
            return Err(Stop::Refused(format!("all {} seats are taken (`magician headless status`; --seats N allows more)", p.max)));
        };
        let t0 = Instant::now();
        let r = serve(p, &mut s, &steam, t0);
        let (index, made) = (s.index, s.made);
        // whatever happened, the folder goes and the game's own files are looked at
        let changed = s.check_originals();
        let rebuilt = updating(&p.game) || crate::game_build(&p.game).map_or(true, |b| b != p.build);
        let removed = s.remove();
        let (startup, mut trouble) = r?;
        if let (Some(f), false) = (changed.first(), rebuilt) {
            trouble = Some(format!("{} of the game's own files changed during the run, {} first: verify the game's files in Steam and report this", changed.len(), f.display()));
        }
        if let Err(e) = removed {
            trouble.get_or_insert(format!("the seat's folder could not be removed ({e}); the next headless command tries again"));
        }
        let code = if trouble.is_some() { crate::cli::BROKEN } else { 0 };
        let _ = std::fs::write(p.out.join(STATE), format!("ended {code} {}\n", trouble.as_deref().unwrap_or("as asked")));
        Ok(Outcome { seat: index, out: p.out.clone(), startup, wall: t0.elapsed().as_secs_f64(), made, trouble })
    }

    /// Make the folder, run the server in it to its end. Returns its start-up time and what went wrong.
    fn serve(p: &Plan, s: &mut seat::Seat, steam: &[PathBuf], t0: Instant) -> Result<(Option<f64>, Option<String>), Stop> {
        let stock = std::fs::read_to_string(p.game.join("citadel").join("gameinfo.gi")).map_err(|e| Stop::Usage(format!("gameinfo.gi: {e}")))?;
        let gi = seat::gameinfo(&stock).map_err(Stop::Broken)?;
        let gi = crate::install::add_addons_search_path(&gi).map_err(Stop::Broken)?.unwrap_or(gi);
        let exe = os::host()?;
        // before the server exists: it ends with this process, however this one ends
        let system = os::System::ready(&p.game)?;
        s.build(&seat::Recipe { game: &p.game, exe: &exe, steam, paks: &p.paks, gameinfo: &gi }).map_err(Stop::Broken)?;
        let state = |t: &str| std::fs::write(p.out.join(STATE), format!("{t}\n"));
        let config = p.out.join("host.txt");
        let c = Config { run: system.path(&p.out), realtime: p.realtime, engine: launch::engine_args(s.port(), &p.map, &p.extra) };
        let console = p.out.join(CONSOLE);
        let broken = |e: std::io::Error| Stop::Broken(e.to_string());
        c.save(&config).map_err(broken)?;
        std::fs::write(p.out.join(headless::COMMANDS), "").map_err(broken)?;
        state("starting").map_err(broken)?;
        let log = std::fs::File::create(&console).map_err(broken)?;
        let begun = Instant::now();
        let mut child = system
            .server(&s.host(), &config)
            .current_dir(s.bin())
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(broken)?)
            .stderr(log)
            .spawn()
            .map_err(|e| Stop::Broken(format!("the server's process: {e}")))?;
        let end = |child: &mut Child| {
            let _ = child.kill();
            let _ = child.wait();
        };
        let mut tail = Tail::new(console);
        let mut startup = None;
        let mut asked = false;
        let mut last_look = Instant::now();
        loop {
            let done = child.try_wait().map_err(broken)?;
            for l in tail.new_lines() {
                if startup.is_none() && l.contains("(ss_loading -> ss_active)") {
                    startup = Some(begun.elapsed().as_secs_f64());
                    state("up").map_err(broken)?;
                    let mut text: String = p.commands.iter().map(|c| format!("{c}\n")).collect();
                    if !p.stay {
                        text += "quit\n";
                        asked = true;
                    }
                    std::fs::write(p.out.join(headless::COMMANDS), text).map_err(broken)?;
                }
            }
            if let Some(code) = done {
                let ok = startup.is_some() && asked && code.success();
                return Ok((startup, (!ok).then(|| died(&p.out.join(CONSOLE), code.code()))));
            }
            // its script can't go on: a run is over, a server that was left up only says so in its record
            if let (false, Ok(why)) = (p.stay, std::fs::read_to_string(p.out.join(headless::ERROR))) {
                end(&mut child);
                return Ok((startup, Some(why)));
            }
            if p.out.join(STOP).exists() {
                end(&mut child);
                return Ok((startup, None));
            }
            if t0.elapsed() > p.limit {
                end(&mut child);
                // a server left up has done what it was for; a run that did not finish has not
                return Ok((startup, (!p.stay).then(|| format!("the run was still going after {} s and was ended (--limit)", p.limit.as_secs()))));
            }
            if last_look.elapsed() > Duration::from_secs(1) {
                last_look = Instant::now();
                if updating(&p.game) {
                    end(&mut child);
                    return Ok((startup, Some("Steam began to update the game, so the server got out of its way".into())));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Why a server ended by itself: the engine's own fatal line, else its last one.
    fn died(console: &Path, code: Option<i32>) -> String {
        let text = String::from_utf8_lossy(&std::fs::read(console).unwrap_or_default()).into_owned();
        let line = text.lines().rfind(|l| l.contains("FATAL ERROR") || l.starts_with("magician-headless:")).or_else(|| text.lines().rfind(|l| !l.trim().is_empty())).unwrap_or("it said nothing");
        format!("the server ended by itself (exit {}): {}", code.map_or("?".into(), |c| c.to_string()), line.trim())
    }

    /// The mod to check: its paks, what to call it, and the hero it is for.
    fn subject(args: &[String], game: &Path) -> Result<(Vec<PathBuf>, String, crate::heroes::Hero), Stop> {
        use crate::modctx::ModCtx;
        let pos = positional(args);
        let is_pak = |p: &str| p.to_ascii_lowercase().ends_with(".vpk");
        let mut paks: Vec<PathBuf> = values(args, "--pak").iter().chain(pos.iter().copied().filter(|p| is_pak(p))).map(PathBuf::from).collect();
        let place = flag(args, "--mod").or_else(|| pos.iter().find(|p| !is_pak(p)).map(|p| p.to_string()));
        let ctx = match place {
            Some(p) => Some(ModCtx::load(Path::new(&p), "given")?),
            None if paks.is_empty() => Some(ModCtx::discover()?.ok_or_else(|| Stop::Usage("headless check <mod folder | mod.toml | pak>... [--hero NAME]: there is no mod.toml in this folder or above it".into()))?),
            None => None,
        };
        let heroes = crate::heroes::Heroes::from_game(game)?;
        if let (Some(c), true) = (&ctx, paks.is_empty()) {
            paks = c.paks(Some(game))?.into_iter().map(|f| f.path).collect();
            if paks.is_empty() {
                return Err(Stop::Usage(format!("{} has no pak beside its mod.toml and none installed: give one (`magician headless check <pak>`)", c.label())));
            }
        }
        let name = ctx.as_ref().map_or_else(|| paks.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect::<Vec<_>>().join(", "), ModCtx::label);
        let hero = match flag(args, "--hero").or_else(|| ctx.as_ref().and_then(ModCtx::hero)) {
            Some(h) => heroes.resolve(&h)?.clone(),
            None => {
                let mut files = Vec::new();
                for p in &paks {
                    files.extend(vpk::Vpk::open(p).map_err(|e| format!("{}: {e}", p.display()))?.entries.into_iter().map(|e| e.path));
                }
                heroes.infer(files.iter().map(String::as_str)).filter(|i| i.clear()).ok_or_else(|| Stop::Usage(format!("{name} doesn't say which hero it is for: add --hero NAME")))?.hero
            }
        };
        if hero.id == 0 || hero.weapon.is_empty() || hero.melee.is_empty() || hero.abilities.is_empty() {
            return Err(Stop::Usage(format!("{} has no number, gun or abilities in heroes.vdata, so the sandbox can't make one", hero.label())));
        }
        Ok((paks, name, hero))
    }

    pub fn check(args: &[String], root: &Path) -> R {
        use crate::headlesscheck as hc;
        use crate::headlesshit::{self as hit, Moment};
        let game = crate::paths::game(flag(args, "--game"))?.path;
        let (paks, name, hero) = subject(args, &game)?;
        let out = match flag(args, "--out") {
            Some(d) => std::path::absolute(&d).map_err(|e| format!("{d}: {e}"))?,
            None => a_run(root),
        };
        if out.parent().is_some_and(|p| p == root.join("runs")) {
            seat::prune_runs(&root.join("runs"), KEEP_RUNS);
        }
        let plan = |paks: Vec<PathBuf>, side: &str| {
            let extra = hc::settings(&hero).into_iter().chain(values(args, "--set")).collect();
            plan_with(args, paks, hc::script(&hero), extra, out.join(side))
        };
        let (own, with) = (plan(Vec::new(), "game")?, plan(paks.clone(), "mod")?);
        let t0 = Instant::now();
        sweep(root);
        // The game plays its own scene the same every time, so one of a hero does for every mod of that hero's. When a mod
        // differs from it the game plays again (below), so an odd one kept here can't fail a mod.
        let kept = root.join("stock").join(stock_key(&own));
        let had_kept = !args.iter().any(|a| a == "--fresh") && take_stock(&kept, &own.out);
        let (a, b) = if had_kept {
            let a = Outcome { seat: 0, out: own.out.clone(), startup: None, wall: 0.0, made: (0, 0, 0), trouble: None };
            (Ok(a), supervise(&with, root))
        } else if seat::taken(root).len() + 2 <= own.max {
            // both at once when there is room, which also gives them the same machine to run on
            std::thread::scope(|s| {
                let other = s.spawn(|| supervise(&with, root));
                (supervise(&own, root), other.join().unwrap_or_else(|_| Err(Stop::Broken("the mod's run stopped unexpectedly".into()))))
            })
        } else {
            (supervise(&own, root), supervise(&with, root))
        };
        let (a, b) = (a?, b?);
        let text = |o: &Outcome, f: &str| String::from_utf8_lossy(&std::fs::read(o.out.join(f)).unwrap_or_default()).into_owned();
        if let Some(t) = &a.trouble {
            return Err(Stop::Broken(format!("the game's own server didn't get through the scene, so there is nothing to compare the mod with: {t} ({})", a.out.display())));
        }
        let hook = text(&a, headless::HOOK);
        if hook != "ok" {
            return Err(Stop::Broken(format!("this build's update loop isn't hooked ({hook}), so what the heroes do can't be read; `magician headless run --pak ...` still says whether the server starts with the mod")));
        }
        if !had_kept {
            keep_stock(&own.out, &kept);
        }
        let (ra, rb) = (hc::read(&text(&a, headless::TICKS))?, hc::read(&text(&b, headless::TICKS))?);
        let mut files = Vec::new();
        for p in &paks {
            files.extend(vpk::Vpk::open(p).map_err(|e| Stop::Broken(format!("{}: {e}", p.display())))?.entries.into_iter().map(|e| e.path));
        }
        let ships = hc::ships(files.iter().map(String::as_str));
        let mut had = text(&a, CONSOLE);
        let mut new = hc::new_complaints(&had, &text(&b, CONSOLE), &ships);
        let mut beside = hc::compare(&ra, &rb);
        let mut shots = hit::moments(&ra.shots, &rb.shots);
        // a complaint about a file the game doesn't have is the mod's whatever the game does on a second play
        let index: Vec<vpk::Vpk> = ["citadel", "core"].iter().filter_map(|d| vpk::Vpk::open(game.join(d).join("pak01_dir.vpk")).ok()).collect();
        let stock = |f: &str| index.iter().any(|v| v.find(&format!("{f}_c")).is_some());
        let mut theirs = ships.clone();
        for p in &paks {
            let v = vpk::Vpk::open(p).map_err(|e| Stop::Broken(format!("{}: {e}", p.display())))?;
            for data in v.entries.iter().filter_map(|e| v.read(e).ok()) {
                let refs = resource::parse(&data).map(|r| r.ext_refs).unwrap_or_default();
                theirs.extend(hc::ships(refs.iter().map(|r| r.compiled_path()).collect::<Vec<_>>().iter().map(String::as_str)));
            }
        }
        let strange = new.iter().any(|l| !hc::only_the_mods(l, &theirs, &stock)) || beside.iter().any(|c| c.changed > 0 || c.poses.0 != c.poses.1) || shots.iter().any(|m| m.found.any());
        // A mod with animations of its own moves its boxes with them, under the same clip numbers as the game's. What
        // its model does by itself is seen with those clips left out: the game's own play on the mod's hero.
        let bare = if b.trouble.is_none() && shots.iter().any(|m| m.found.any()) { without_clips(&paks, &game, &out.join("no-clips"))? } else { None };
        // before anything is called the mod's, the game plays its own scene again: what it doesn't repeat is chance
        let (again, model) = if b.trouble.is_none() && strange {
            let again = plan(Vec::new(), "game-again")?;
            let model = bare.map(|p| plan(p, "mod-no-clips")).transpose()?;
            sweep(root);
            std::thread::scope(|s| {
                let other = model.as_ref().filter(|m| seat::taken(root).len() + 2 <= m.max).map(|m| s.spawn(|| supervise(m, root)));
                let again = supervise(&again, root);
                let model = match (other, &model) {
                    (Some(t), _) => Some(t.join().unwrap_or_else(|_| Err(Stop::Broken("a run stopped unexpectedly".into())))),
                    (None, Some(m)) => Some(supervise(m, root)),
                    (None, None) => None,
                };
                (Some(again), model)
            })
        } else {
            (None, None)
        };
        let mut again_shots = None;
        if let Some(c) = again.transpose()?.filter(|c| c.trouble.is_none()) {
            had += &text(&c, CONSOLE);
            new = hc::new_complaints(&had, &text(&b, CONSOLE), &ships);
            let record = hc::read(&text(&c, headless::TICKS))?;
            hc::settle(&mut beside, &hc::compare(&ra, &record));
            hit::settle(&mut shots, &hit::moments(&ra.shots, &record.shots));
            again_shots = Some(record.shots);
        }
        let mut animated = false;
        let separable = model.is_some();
        let model = model.transpose()?;
        let failed = model.as_ref().and_then(|c| c.trouble.clone());
        if let Some(c) = model.filter(|c| c.trouble.is_none()) {
            animated = true;
            let mut alone = hit::moments(&ra.shots, &hc::read(&text(&c, headless::TICKS))?.shots);
            if let Some(again) = &again_shots {
                hit::settle(&mut alone, &hit::moments(&ra.shots, again));
            }
            // what the model alone doesn't change is the animation's doing
            for m in &mut shots {
                match alone.iter().find(|x| x.cue == m.cue && x.after == m.after) {
                    // whatever differs with the game's animations playing is the model's, even if it broke the graph
                    Some(x) if x.found.any() && !x.chance => *m = Moment { games_own: true, ..x.clone() },
                    _ => m.games_own = false,
                }
            }
        }
        let list = |s: &std::collections::BTreeSet<String>| s.iter().map(String::as_str).collect::<Vec<_>>().join(", ");
        // a hero that got no model, or another one, has none of the mod's
        let model = (ra.models != rb.models).then(|| format!("the heroes' model is {:?} with the mod and {:?} without", list(&rb.models), list(&ra.models)));
        let graph = (ra.graphs != rb.graphs).then(|| format!("the heroes' animation graph is {:?} with the mod and {:?} without", list(&rb.graphs), list(&ra.graphs)));
        let changed = beside.iter().filter(|c| c.changed > 0).count();
        let moved = if separable && !animated { 0 } else { shots.iter().filter(|m| m.changed()).count() };
        let (gone, added) = if ra.unscanned.is_none() && rb.unscanned.is_none() { hit::only_one_has(&ra.shots, &rb.shots) } else { Default::default() };
        let broken = b.trouble.is_some() || !new.is_empty() || model.is_some() || graph.is_some() || changed > 0 || moved > 0 || !gone.is_empty() || !added.is_empty();
        // without the run that separates a mod's animations from its model, a difference can't be laid to either
        let unseparated = (separable && !animated).then(|| format!("the run without the mod's own animations failed ({}), so its model can't be told from them", failed.as_deref().unwrap_or("no reason given")));
        // a game that can't be scanned, or a scan that met nothing, hasn't been looked at, whatever else is clean
        let unscanned = ra.unscanned.clone().or_else(|| rb.unscanned.clone()).or_else(|| (!shots.iter().any(|m| m.found.rays > 0)).then(|| "no ray met a hitbox".to_string())).or(unseparated);
        // what wasn't looked at is never a pass
        let ok = !broken && unscanned.is_none();

        say!("{name} on build {}: {} on {}, {} ticks with the mod and without, in {:.1} s{}", own.build, hero.label(), own.map, ra.ticks, t0.elapsed().as_secs_f64(), if had_kept { " (the game's own scene is a kept one; --fresh plays it anew)" } else { "" });
        match &b.trouble {
            Some(t) => say!("  loads      NO: {t}"),
            None => say!("  loads      yes"),
        }
        say!("  model      {}", model.as_deref().unwrap_or(&list(&rb.models)));
        say!("  graph      {}", graph.as_deref().unwrap_or(&list(&rb.graphs)));
        say!("  complaints {}", if new.is_empty() { format!("none the game's own run hasn't ({} it has)", hc::complaints(&had).len()) } else { format!("{} the game's own run hasn't:", new.len()) });
        for l in new.iter().take(20) {
            say!("             {l}");
        }
        if new.len() > 20 {
            say!("             and {} more in {}", new.len() - 20, b.out.join(CONSOLE).display());
        }
        for c in &beside {
            let poses = match c.poses {
                (s, n) if s == n => "poses the same".to_string(),
                _ if c.chance => "the game itself doesn't repeat this exactly".to_string(),
                (s, n) => format!("{s} of {n} poses the same"),
            };
            let what = if c.did.is_empty() { "nothing, with the mod or without" } else { &c.did };
            match &c.first {
                None => say!("  {:<34} on the game's own ticks: {what}; {poses}", c.cue),
                Some(f) => say!("  {:<34} CHANGED in {} places ({poses}), first {f}", c.cue, c.changed),
            }
        }
        // what the server said of the mod's files is also evidence for or against what lint says of them
        let witnessed = if new.is_empty() { Vec::new() } else {
            match crate::witness_server(&paks, args, &text(&b, CONSOLE), &had) {
                Ok(codes) => codes,
                Err(e) => {
                    say!("  witness    not recorded: {}", e.text());
                    Vec::new()
                }
            }
        };
        if !witnessed.is_empty() {
            let mut codes = witnessed.clone();
            codes.sort_unstable();
            codes.dedup();
            say!("  witness    the server bears out {} of lint's findings ({}), kept in witness.tsv", witnessed.len(), codes.join(", "));
        }
        let posed = shots.iter().filter(|m| !m.games_own && m.found.any() && !m.chance).count();
        let bounds = shots.iter().map(|m| m.found.bounds).fold(0.0, f64::max);
        match &unscanned {
            Some(why) => say!("  hitboxes   NOT JUDGED: {why}"),
            None if moved == 0 => say!("  hitboxes   where the game's own are at {} of {} moments{}", shots.iter().filter(|m| !m.found.any() || m.chance).count(), shots.len(), if posed > 0 { format!("; at {posed} the mod's own animation moves them") } else { String::new() }),
            None => say!("  hitboxes   MOVED at {moved} of {} moments, {}:", shots.len(), if animated { "with the mod's own animations left out" } else { "with the game's own animation playing" }),
        }
        for (boxes, what) in [(&gone, "the game's hero has and this one hasn't"), (&added, "this hero has and the game's hasn't")] {
            if !boxes.is_empty() {
                say!("  hitboxes   CHANGED: {what}: {}", list(boxes));
            }
        }
        for m in shots.iter().filter(|m| m.changed()).take(8) {
            say!("             {}", hit::say(m));
        }
        if let Some(m) = shots.iter().filter(|m| !m.games_own && m.found.any() && !m.chance).max_by_key(|m| m.found.lost + m.found.gained) {
            say!("             own animation, most at {}", hit::say(m));
        }
        if let Some(m) = shots.iter().filter(|m| m.found.rim > 0).max_by_key(|m| m.found.rim).filter(|_| unscanned.is_none()) {
            say!("             the hero reaches the end of the scan at {} moments, most at {} +{} ({} hits there): what is past it isn't compared", shots.iter().filter(|m| m.found.rim > 0).count(), m.cue, m.after, m.found.rim);
        }
        if unscanned.is_none() && bounds > 0.5 {
            say!("             the box round the hero that rays must cross differs from the game's own by up to {bounds:.1} units (its model's bounds)");
        }
        // kept for `magician check`, by the bytes it was of
        crate::headlesskept::keep(&paks, &own.build, &crate::headlesskept::Kept {
            state: if ok { "ok" } else if broken { "broken" } else { "unjudged" }.into(),
            hero: hero.key.clone(),
            what: if let Some(t) = &b.trouble {
                format!("doesn't load: {t}")
            } else if broken {
                let mut w = Vec::new();
                w.extend((!new.is_empty()).then(|| format!("{} error(s) the game's own run hasn't", new.len())));
                w.extend(model.clone());
                w.extend(graph.clone());
                w.extend((changed > 0).then(|| format!("{changed} action(s) on other ticks")));
                w.extend((moved > 0).then(|| format!("hitboxes moved at {moved} of {} moments", shots.len())));
                w.extend((!gone.is_empty()).then(|| format!("hitboxes gone: {}", list(&gone))));
                w.extend((!added.is_empty()).then(|| format!("hitboxes added: {}", list(&added))));
                w.join("; ")
            } else if let Some(why) = &unscanned {
                format!("hitboxes not judged: {why}")
            } else {
                "loads, with no new error, every action on the game's own ticks and the model's hitboxes where the game's are".into()
            },
        });
        say!("  not seen   {}", hc::UNSEEN);
        say!("  records    {}", out.display());
        if !crate::TEXT.load(std::sync::atomic::Ordering::Relaxed) {
            use crate::jsonout::{arr, Obj};
            let q = |s: &str| headless::world::quote(s);
            let cues = beside.iter().map(|c| Obj::new().str("cue", &c.cue).str("did", &c.did).int("changed", c.changed as i64).opt_str("first", c.first.as_deref()).int("poses_same", c.poses.0 as i64).int("poses", c.poses.1 as i64).bool("chance", c.chance).build());
            let hits = shots.iter().map(|m| Obj::new().str("cue", &m.cue).int("after", m.after).bool("games_own", m.games_own).bool("chance", m.chance).int("rays", m.found.rays as i64).int("lost", m.found.lost as i64).int("gained", m.found.gained as i64).int("other_box", m.found.boxed as i64).int("moved", m.found.moved as i64).raw("furthest", format!("{:.3}", m.found.furthest)).raw("rise", format!("{:.3}", m.found.rise)).raw("bounds", format!("{:.3}", m.found.bounds)).int("rim", m.found.rim as i64).build());
            let d = Obj::new().str("schema", "magician.headless-check/1").bool("ok", ok).str("mod", &name).str("hero", &hero.key).str("build", &own.build).bool("loads", b.trouble.is_none()).opt_str("trouble", b.trouble.as_deref()).str("model", &list(&rb.models)).str("graph", &list(&rb.graphs)).bool("model_same", model.is_none()).bool("graph_same", graph.is_none());
            outln!("{}", d.raw("complaints", arr(new.iter().map(|l| q(l)))).raw("cues", arr(cues)).raw("hitboxes", arr(hits)).raw("hitboxes_gone", arr(gone.iter().map(|b| q(b)))).raw("hitboxes_added", arr(added.iter().map(|b| q(b)))).opt_str("unscanned", unscanned.as_deref()).str("not_seen", hc::UNSEEN).raw("witnessed", arr(witnessed.iter().map(|c| q(c)))).bool("stock_kept", had_kept).str("run", &out.to_string_lossy()).build());
        }
        // nothing broken was seen, but not everything was looked at: that is for the game itself to show
        Ok(ExitCode::from(if ok { crate::cli::CLEAN } else if broken { crate::cli::BROKEN } else { crate::cli::REPROVE }))
    }

    /// The files of a run that a later check reads.
    pub(super) const RECORD: [&str; 3] = [CONSOLE, headless::TICKS, headless::HOOK];

    /// The sources that play a scene and read it back: a change to one can change what a kept scene says. A rebuild that
    /// leaves them alone keeps every kept scene.
    pub(super) const PLAYS: [&str; 16] = [
        include_str!("../../headless/src/driver.rs"),
        include_str!("../../headless/src/host.rs"),
        include_str!("../../headless/src/launch.rs"),
        include_str!("../../headless/src/lib.rs"),
        include_str!("../../headless/src/mem.rs"),
        include_str!("../../headless/src/rtti.rs"),
        include_str!("../../headless/src/scan.rs"),
        include_str!("../../headless/src/schema.rs"),
        include_str!("../../headless/src/script.rs"),
        include_str!("../../headless/src/seat.rs"),
        include_str!("../../headless/src/trace.rs"),
        include_str!("../../headless/src/unix.rs"),
        include_str!("../../headless/src/win.rs"),
        include_str!("../../headless/src/world.rs"),
        include_str!("headlesscheck.rs"),
        include_str!("headlesshit.rs"),
    ];

    /// What a scene of the game's own depends on: the build, its files, what is played, and what plays it.
    fn stock_key(p: &Plan) -> String {
        let stamp = |f: PathBuf| {
            let m = std::fs::metadata(&f).ok();
            let when = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            format!("{} {} {when}\n", f.display(), m.map_or(0, |m| m.len()))
        };
        let mut h = grade::sha256::Sha256::new();
        h.update(format!("{} {} {}\n", p.build, p.map, p.realtime).as_bytes());
        let files = [p.game.join("citadel/pak01_dir.vpk"), p.game.join("citadel/gameinfo.gi"), p.game.join("citadel/bin/win64/server.dll"), p.game.join("bin/win64/engine2.dll")];
        // under Wine the server is a program of its own, so its file counts too
        for f in files.into_iter().chain(os::host().ok().filter(|_| cfg!(not(windows)))) {
            h.update(stamp(f).as_bytes());
        }
        h.update(env!("CARGO_PKG_VERSION").as_bytes());
        for source in PLAYS {
            h.update(source.as_bytes());
        }
        for l in p.extra.iter().chain(&p.commands) {
            h.update(l.as_bytes());
            h.update(b"\n");
        }
        h.hex()[..32].to_string()
    }

    /// Put a kept scene where this run's would be. `false` when there is none whole.
    pub(super) fn take_stock(kept: &Path, to: &Path) -> bool {
        std::fs::create_dir_all(to).is_ok() && RECORD.iter().all(|f| std::fs::copy(kept.join(f), to.join(f)).is_ok())
    }

    /// Keep a scene for the next check of this hero. Failing to is no fault of the mod's.
    pub(super) fn keep_stock(from: &Path, kept: &Path) {
        let Some(all) = kept.parent() else { return };
        // made whole beside its place, so that a check at the same time never reads half of one
        let made = all.join(format!(".making-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&made);
        if std::fs::create_dir_all(&made).is_ok() && RECORD.iter().all(|f| std::fs::copy(from.join(f), made.join(f)).is_ok()) {
            let _ = std::fs::remove_dir_all(kept);
            let _ = std::fs::rename(&made, kept);
        }
        let _ = std::fs::remove_dir_all(&made);
        seat::prune_oldest(all, KEEP_STOCK);
    }

    /// The paks with no animation clip the game ships itself, in a folder; `None` when they have none to leave out.
    fn without_clips(paks: &[PathBuf], game: &Path, to: &Path) -> Result<Option<Vec<PathBuf>>, Stop> {
        let stock = vpk::Vpk::open(game.join("citadel").join("pak01_dir.vpk")).map_err(|e| Stop::Broken(format!("the game's own pak: {e}")))?;
        let (mut out, mut left) = (Vec::new(), 0);
        for (i, p) in paks.iter().enumerate() {
            let pak = vpk::Vpk::open(p).map_err(|e| Stop::Broken(format!("{}: {e}", p.display())))?;
            let mut files = Vec::new();
            for e in &pak.entries {
                if e.path.ends_with(".vnmclip_c") && stock.find(&e.path).is_some() {
                    left += 1;
                    continue;
                }
                files.push((e.path.clone(), pak.read(e).map_err(|x| Stop::Broken(format!("{}: {x}", e.path)))?));
            }
            let at = to.join(format!("pak{:02}_dir.vpk", 10 + i));
            std::fs::create_dir_all(to).map_err(|e| Stop::Broken(format!("{}: {e}", to.display())))?;
            vpk::write(&at, &files).map_err(|e| Stop::Broken(format!("{}: {e}", at.display())))?;
            out.push(at);
        }
        Ok((left > 0).then_some(out))
    }

    pub fn up(args: &[String], root: &Path) -> R {
        let p = plan(args, root)?;
        let exe = std::env::current_exe().map_err(|e| Stop::Broken(e.to_string()))?;
        let mut a: Vec<String> = vec!["headless".into(), "run".into(), "--stay".into(), "--out".into(), p.out.to_string_lossy().into_owned()];
        let mut skip = false;
        for (i, x) in args.iter().enumerate() {
            if skip || x == "--out" {
                skip = !skip && x == "--out" && i + 1 < args.len();
                continue;
            }
            a.push(x.clone());
        }
        std::fs::create_dir_all(&p.out).map_err(|e| Stop::Broken(format!("{}: {e}", p.out.display())))?;
        let _ = std::fs::remove_file(p.out.join(STATE));
        let mut owner = os::spawn_apart(&exe, &a).map_err(|e| Stop::Broken(e.to_string()))?;
        let t0 = Instant::now();
        loop {
            let gone = owner.try_wait().ok().flatten();
            let state = std::fs::read_to_string(p.out.join(STATE)).unwrap_or_default();
            if state.starts_with("up") {
                break;
            }
            if gone.is_some() || state.starts_with("ended") {
                let mut w = state.trim().splitn(3, ' ').skip(1);
                let code = w.next().unwrap_or("1").to_string();
                let why = w.next().unwrap_or("the server's owner ended before it was up").to_string();
                return Err(match code.as_str() {
                    "2" => Stop::Usage(why),
                    "3" => Stop::Refused(why),
                    _ => Stop::Broken(why),
                });
            }
            if t0.elapsed() > Duration::from_secs(300) {
                let _ = std::fs::write(p.out.join(STOP), "");
                return Err(Stop::Broken("the server was not up after 300 seconds".into()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let t = seat::taken(root).into_iter().find(|t| Path::new(t.get("run")) == p.out).unwrap_or_default();
        say!("seat {} is up in {:.1} s: {}, build {}, port {}; it ends with `magician headless down {}` or after {} s\n        {}", t.index, t0.elapsed().as_secs_f64(), p.map, p.build, seat::PORT + t.index as u16, t.index, p.limit.as_secs(), p.out.display());
        if !crate::TEXT.load(std::sync::atomic::Ordering::Relaxed) {
            outln!("{}", crate::jsonout::Obj::new().str("schema", "magician.headless-up/1").int("seat", t.index as i64).int("port", i64::from(seat::PORT) + t.index as i64).str("build", &p.build).str("run", &p.out.to_string_lossy()).build());
        }
        Ok(ExitCode::SUCCESS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_reads_like_the_seat_is_sent() {
        let args: Vec<String> = ["1", "1", "echo 1", "1"].map(String::from).to_vec();
        let which = positional(&args)[0];
        assert_eq!(crate::without(&args, which), ["1", "echo 1", "1"]);
    }

    #[test]
    fn a_kept_scene_is_whole_or_not_there() {
        let d = std::env::temp_dir().join(format!("magician-stock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (run, kept, to) = (d.join("run"), d.join("stock/abc"), d.join("next/game"));
        std::fs::create_dir_all(&run).unwrap();
        for f in here::RECORD {
            std::fs::write(run.join(f), f).unwrap();
        }
        assert!(!here::take_stock(&kept, &to), "none is kept yet");
        here::keep_stock(&run, &kept);
        assert!(here::take_stock(&kept, &to));
        assert!(here::RECORD.iter().all(|f| std::fs::read_to_string(to.join(f)).unwrap() == *f));
        std::fs::remove_file(kept.join(headless::HOOK)).unwrap();
        assert!(!here::take_stock(&kept, &to), "half of one is none");
        assert_eq!(std::fs::read_dir(d.join("stock")).unwrap().count(), 1, "nothing half made is left");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn every_source_of_the_headless_crate_keys_the_kept_scenes() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../headless/src");
        for f in std::fs::read_dir(&src).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "rs")) {
            let text = std::fs::read_to_string(&f).unwrap();
            assert!(here::PLAYS.contains(&text.as_str()), "{} doesn't key the kept scenes: add it to PLAYS", f.display());
        }
    }

    #[test]
    fn a_seats_process_is_never_taken_for_the_game() {
        assert!(!crate::install::is_game_process(seat::HOST_EXE, ""));
        let cmd = format!("C:\\headless\\seats\\0\\game\\bin\\win64\\{}\0--headless-host\0C:\\runs\\deadlock.exe\0", seat::HOST_EXE);
        assert!(!crate::install::is_game_process(seat::HOST_EXE, &cmd));
    }

    #[test]
    fn the_app_manifest_is_three_folders_above_game() {
        let g = Path::new("lib").join("steamapps").join("common").join("Deadlock").join("game");
        assert_eq!(manifest(&g), Path::new("lib").join("steamapps").join("appmanifest_1422450.acf"));
    }

    #[test]
    fn options_given_twice_are_both_read_and_a_scripts_lines_come_first() {
        let f = std::env::temp_dir().join(format!("magician-hl-script-{}", std::process::id()));
        std::fs::write(&f, "# a comment\nstatus\n\n  bot_add  \n").unwrap();
        let a: Vec<String> = ["--pak", "a.vpk", "--pak", "b.vpk", "--script", &f.to_string_lossy(), "echo hi"].iter().map(|s| s.to_string()).collect();
        assert_eq!(values(&a, "--pak"), ["a.vpk", "b.vpk"]);
        assert_eq!(commands(&a).unwrap(), ["status", "bot_add", "echo hi"]);
        assert!(number(&["--limit".into(), "x".into()], "--limit", 1).is_err());
        std::fs::remove_file(&f).unwrap();
    }
}
