//! The private folder a server runs from.
//!
//! The game folder is 38 GB of paks, which the engine only reads: they are hard links, as are the DLLs and programs.
//! Writing to a hard link writes to the original, so nothing the engine may write is ever one: configs, saves and
//! every other file are copies (about 11 MB), and `Seat::check_originals` looks afterwards that no linked file
//! changed. The player's own settings, demos and addons are left out.
//!
//! A hard link also keeps an old build's data on the disk after Steam has replaced it, so a seat never outlives its
//! server: it takes under a second to make, is made for the build that is installed, and is removed at the end. What
//! a crash leaves is cleared by the next headless command (`sweep`).

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The server's own program name. Everything that looks for the running game looks for `deadlock.exe`, so a seat is
/// never taken for it.
pub const HOST_EXE: &str = "magician-headless.exe";
/// The file that says whose a seat is.
pub const OWNER: &str = "owner.txt";
/// Servers at once, unless the caller says otherwise.
pub const MAX_SEATS: usize = 3;
/// The first seat's port; seat n has PORT + n.
pub const PORT: u16 = 27200;

/// What becomes of one file of the game folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Link,
    Copy,
    Skip,
}

/// `rel` is the file's path under `game/`, with forward slashes.
pub fn fate(rel: &str) -> Fate {
    let low = rel.to_ascii_lowercase();
    let mut parts = low.split('/');
    let (top, second) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let name = low.rsplit('/').next().unwrap_or("");
    let wanted = match top {
        "bin" => second == "win64",
        "core" => second != "tools",
        // the folder's own files, and the folders the server reads: not the player's addons, saves and screenshots
        "citadel" => !low["citadel/".len().min(low.len())..].contains('/') || matches!(second, "bin" | "cfg" | "maps" | "resource" | "scripts"),
        _ => false,
    };
    if !wanted {
        return Fate::Skip;
    }
    if name == "deadlock.exe" || name.contains("magician") {
        return Fate::Skip;
    }
    // what the game or the player wrote there: demos, logs, caches (some named after the account), settings, dumps
    const WRITTEN: &[&str] = &[".dem", ".log", ".stats", ".soc", ".piw", ".bak", ".mdmp", ".vcfg_lastclouded", "_cache_v3.json"];
    const SETTINGS: &[&str] = &["user_convars_", "user_keys_0", "video.", "machine_convars."];
    if WRITTEN.iter().any(|e| name.ends_with(e)) || (low.contains("/cfg/") && SETTINGS.iter().any(|p| name.starts_with(p))) {
        return Fate::Skip;
    }
    if low.contains("/localization/") && !name.contains("english") {
        return Fate::Skip;
    }
    if [".vpk", ".dll", ".exe"].iter().any(|e| name.ends_with(e)) { Fate::Link } else { Fate::Copy }
}

/// The seat's `gameinfo.gi`: the game's, with the setting that makes the server sleep between ticks through one call
/// the host can answer (`host::clock`), instead of inside the network system. The mods' search path is the caller's.
pub fn gameinfo(text: &str) -> Result<String, String> {
    const KEY: &str = "SinglePlayerAsyncRendering";
    if text.contains(KEY) {
        return Ok(text.to_string());
    }
    let mut at = 0;
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        at += line.len();
        let t = line.trim();
        if t == "Engine2" || t == "\"Engine2\"" {
            inside = true;
        } else if inside && t.starts_with('{') {
            let end = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            return Ok(format!("{}\t\t{KEY} 1{end}{}", &text[..at], &text[at..]));
        }
    }
    Err("gameinfo.gi has no Engine2 section".into())
}

/// One hard link: the original, its size and its time when the seat was made.
#[derive(Debug, Clone)]
struct Original {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

/// What a seat is made of.
pub struct Recipe<'a> {
    /// The installed game's `game` folder.
    pub game: &'a Path,
    /// The program that becomes the server (this one).
    pub exe: &'a Path,
    /// Steam's client library and the two it needs, so that the server never looks for the player's Steam.
    pub steam: &'a [PathBuf],
    /// The mods, in load order.
    pub paks: &'a [PathBuf],
    /// The edited `gameinfo.gi`.
    pub gameinfo: &'a str,
}

pub struct Seat {
    pub index: usize,
    pub dir: PathBuf,
    originals: Vec<Original>,
    /// Files linked, files copied, bytes copied.
    pub made: (usize, usize, u64),
}

pub fn seats_dir(root: &Path) -> PathBuf {
    root.join("seats")
}

impl Seat {
    pub fn port(&self) -> u16 {
        PORT + self.index as u16
    }
    pub fn game(&self) -> PathBuf {
        self.dir.join("game")
    }
    pub fn bin(&self) -> PathBuf {
        self.game().join("bin").join("win64")
    }
    pub fn host(&self) -> PathBuf {
        self.bin().join(HOST_EXE)
    }

    /// Take a free seat (`Ok(None)` when all are taken) and write whose it is. Making the folder is the claim: only
    /// one process can.
    pub fn claim(root: &Path, max: usize, owner: &str) -> io::Result<Option<Seat>> {
        std::fs::create_dir_all(seats_dir(root))?;
        for index in 0..max {
            let dir = seats_dir(root).join(index.to_string());
            match std::fs::create_dir(&dir) {
                Ok(()) => {
                    std::fs::write(dir.join(OWNER), owner)?;
                    return Ok(Some(Seat { index, dir, originals: Vec::new(), made: (0, 0, 0) }));
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Fill the seat. Whatever fails, `remove` still clears it.
    pub fn build(&mut self, r: &Recipe) -> Result<(), String> {
        let game = self.game();
        for top in ["bin", "core", "citadel"] {
            self.take(r.game, &game, top).map_err(|e| format!("{top}: {e}"))?;
        }
        let bin = self.bin();
        let into = |from: &Path, to: PathBuf| std::fs::copy(from, &to).map(drop).map_err(|e| format!("{}: {e}", from.display()));
        into(r.exe, self.host())?;
        for s in r.steam {
            into(s, bin.join(s.file_name().unwrap_or_default()))?;
        }
        let citadel = game.join("citadel");
        std::fs::write(citadel.join("gameinfo.gi"), r.gameinfo).map_err(|e| format!("gameinfo.gi: {e}"))?;
        let addons = citadel.join("addons");
        std::fs::create_dir_all(&addons).map_err(|e| format!("addons: {e}"))?;
        for (i, p) in r.paks.iter().enumerate() {
            into(p, addons.join(format!("pak{:02}_dir.vpk", i + 1)))?;
        }
        Ok(())
    }

    fn take(&mut self, from: &Path, to: &Path, rel: &str) -> io::Result<()> {
        for e in std::fs::read_dir(from.join(rel))? {
            let e = e?;
            let rel = format!("{rel}/{}", e.file_name().to_string_lossy());
            let kind = e.file_type()?;
            if kind.is_dir() {
                self.take(from, to, &rel)?;
                continue;
            }
            let how = fate(&rel);
            if !kind.is_file() || how == Fate::Skip {
                continue;
            }
            let (src, dst) = (e.path(), to.join(&rel));
            if let Some(d) = dst.parent() {
                std::fs::create_dir_all(d)?;
            }
            if how == Fate::Link {
                let m = std::fs::metadata(&src)?;
                std::fs::hard_link(&src, &dst).map_err(|e| {
                    io::Error::new(e.kind(), format!("could not hard-link {} ({e}); the headless folder must be on the game's own drive (MAGICIAN_HEADLESS, or `headless =` in the config file)", src.display()))
                })?;
                self.originals.push(Original { path: src, len: m.len(), modified: m.modified().ok() });
                self.made.0 += 1;
            } else {
                self.made.2 += std::fs::copy(&src, &dst)?;
                self.made.1 += 1;
            }
        }
        Ok(())
    }

    /// The linked files of the game that are not as they were when the seat was made: none, unless Steam updated the
    /// game meanwhile or something wrote through a link.
    pub fn check_originals(&self) -> Vec<PathBuf> {
        self.originals.iter().filter(|o| std::fs::metadata(&o.path).map_or(true, |m| m.len() != o.len || m.modified().ok() != o.modified)).map(|o| o.path.clone()).collect()
    }

    /// Delete the folder. Deleting a hard link deletes the name, never the original.
    pub fn remove(self) -> io::Result<()> {
        remove(&self.dir)
    }
}

/// Delete a seat's folder. A server that has just ended may hold its files a moment longer, so it is tried for five
/// seconds. The owner file goes last: a half-deleted seat still says whose it was.
fn remove(dir: &Path) -> io::Result<()> {
    let mut last = Ok(());
    for _ in 0..50 {
        last = std::fs::read_dir(dir).and_then(|list| {
            for e in list {
                let e = e?;
                if e.file_name() == OWNER {
                    continue;
                }
                if e.file_type()?.is_dir() { std::fs::remove_dir_all(e.path())? } else { std::fs::remove_file(e.path())? }
            }
            std::fs::remove_dir_all(dir)
        });
        match &last {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    last
}

/// A taken seat, as its owner file tells it: `key value` lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Taken {
    pub index: usize,
    pub dir: PathBuf,
    pub pid: u32,
    pub started: u64,
    pub fields: Vec<(String, String)>,
}

impl Taken {
    pub fn get(&self, key: &str) -> &str {
        self.fields.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v)
    }
}

/// The seats there are, by number. A folder whose owner file isn't written yet has pid 0.
pub fn taken(root: &Path) -> Vec<Taken> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(seats_dir(root)).into_iter().flatten().flatten() {
        let Some(index) = e.file_name().to_str().and_then(|n| n.parse().ok()) else { continue };
        let text = std::fs::read_to_string(e.path().join(OWNER)).unwrap_or_default();
        let fields: Vec<(String, String)> = text.lines().filter_map(|l| l.split_once(' ')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let mut t = Taken { index, dir: e.path(), fields, ..Taken::default() };
        t.pid = t.get("pid").parse().unwrap_or(0);
        t.started = t.get("started").parse().unwrap_or(0);
        out.push(t);
    }
    out.sort_by_key(|t| t.index);
    out
}

/// Clear the seats whose owner is gone: a killed run, a crash, a power cut. (The server itself died with its owner:
/// `win::Leash`.) A folder with no owner yet is one being claimed, unless it is a minute old. Returns what was cleared
/// and what could not be.
pub fn sweep(root: &Path, alive: &dyn Fn(u32, u64) -> bool) -> (Vec<Taken>, Vec<(Taken, io::Error)>) {
    let (mut cleared, mut stuck) = (Vec::new(), Vec::new());
    for t in taken(root) {
        let dead = if t.pid == 0 {
            let age = std::fs::metadata(&t.dir).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
            age.is_some_and(|a| a > Duration::from_secs(60))
        } else {
            !alive(t.pid, t.started)
        };
        if dead {
            match remove(&t.dir) {
                Ok(()) => cleared.push(t),
                Err(e) => stuck.push((t, e)),
            }
        }
    }
    (cleared, stuck)
}

/// Is Steam updating the game? From the app manifest's `StateFlags`: an update running, started, paused, or any of its
/// stages (reconfiguring, downloading, staging, committing). A server holds the game's files open, so it must not be
/// in an update's way. `None` when the manifest isn't there or doesn't say.
pub fn steam_updating(manifest: &str) -> Option<bool> {
    let flags: u64 = manifest.lines().find_map(|l| {
        let q: Vec<&str> = l.split('"').collect();
        (q.len() >= 4 && q[1] == "StateFlags").then(|| q[3].parse().ok()).flatten()
    })?;
    const BUSY: u64 = 0x100 | 0x400 | 0x1_0000 | 0x2_0000 | 0x4_0000 | 0x8_0000 | 0x10_0000 | 0x20_0000 | 0x40_0000;
    Some(flags & BUSY != 0)
}

/// Keep the newest `keep` run folders (by name, which starts with the time) and delete the rest.
pub fn prune_runs(runs: &Path, keep: usize) {
    let mut all: Vec<PathBuf> = std::fs::read_dir(runs).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    all.sort();
    let n = all.len().saturating_sub(keep);
    for old in all.drain(..n) {
        let _ = std::fs::remove_dir_all(old);
    }
}

/// Remove all but the `keep` folders written to last.
pub fn prune_oldest(all: &Path, keep: usize) {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(all).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok().filter(|m| m.is_dir())?.modified().ok()?, e.path()))).collect();
    found.sort();
    let n = found.len().saturating_sub(keep);
    for (_, old) in found.drain(..n) {
        let _ = std::fs::remove_dir_all(old);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("magician-headless-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn put(p: PathBuf, text: &str) -> PathBuf {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn only_what_the_engine_reads_is_linked_and_the_players_own_files_stay_out() {
        for (rel, want) in [
            ("citadel/pak01_042.vpk", Fate::Link),
            ("citadel/maps/dl_midtown.vpk", Fate::Link),
            ("citadel/bin/win64/server.dll", Fate::Link),
            ("bin/win64/engine2.dll", Fate::Link),
            ("citadel/gameinfo.gi", Fate::Copy),
            ("citadel/steam.inf", Fate::Copy),
            ("citadel/cfg/user_keys_default.vcfg", Fate::Copy),
            ("citadel/cfg/server.cfg", Fate::Copy),
            ("core/cfg/user_keys_dev_default.vcfg", Fate::Copy),
            ("citadel/cfg/user_keys_0_slot0.vcfg", Fate::Skip),
            ("citadel/cfg/user_convars_0_slot0.vcfg", Fate::Skip),
            ("citadel/cfg/video.txt", Fate::Skip),
            ("citadel/addons/pak01_dir.vpk", Fate::Skip),
            ("citadel/replays/1.dem", Fate::Skip),
            ("citadel/account_1.stats", Fate::Skip),
            ("citadel/console.log", Fate::Skip),
            ("citadel/gameinfo.gi.magician-1.bak", Fate::Skip),
            ("citadel/resource/localization/citadel_gc/citadel_gc_french.txt", Fate::Skip),
            ("citadel/resource/localization/citadel_gc/citadel_gc_english.txt", Fate::Copy),
            ("core/tools/x.dll", Fate::Skip),
            ("bin/win64/deadlock.exe", Fate::Skip),
            ("bin/other/x.dll", Fate::Skip),
            ("other/x.vpk", Fate::Skip),
        ] {
            assert_eq!(fate(rel), want, "{rel}");
        }
    }

    #[test]
    fn a_seat_shares_the_paks_and_owns_everything_else() {
        let d = temp("make");
        let game = d.join("game");
        let pak = put(game.join("citadel/pak01_dir.vpk"), "valve");
        put(game.join("citadel/cfg/server.cfg"), "a");
        put(game.join("bin/win64/engine2.dll"), "dll");
        put(game.join("core/pak01_dir.vpk"), "core");
        put(game.join("citadel/addons/pak01_dir.vpk"), "the player's own mod");
        let exe = put(d.join("magician.exe"), "exe");
        let (steam, skin) = (put(d.join("steamclient64.dll"), "steam"), put(d.join("skin.vpk"), "skin"));
        let root = d.join("headless");
        let mut s = Seat::claim(&root, 2, "pid 7\nstarted 9\nmap m\n").unwrap().unwrap();
        s.build(&Recipe { game: &game, exe: &exe, steam: &[steam], paks: &[skin], gameinfo: "gi" }).unwrap();
        assert_eq!(s.made, (3, 1, 1));
        let g = s.game();
        assert_eq!(std::fs::read_to_string(g.join("citadel/addons/pak01_dir.vpk")).unwrap(), "skin");
        assert_eq!(std::fs::read_to_string(g.join("citadel/gameinfo.gi")).unwrap(), "gi");
        assert!(s.host().is_file() && s.bin().join("steamclient64.dll").is_file());
        // a copy is the seat's own
        std::fs::write(g.join("citadel/cfg/server.cfg"), "changed").unwrap();
        assert_eq!(std::fs::read_to_string(game.join("citadel/cfg/server.cfg")).unwrap(), "a");
        assert!(s.check_originals().is_empty());
        // and a write through a link is noticed
        std::fs::write(g.join("citadel/pak01_dir.vpk"), "written through").unwrap();
        assert_eq!(s.check_originals(), std::slice::from_ref(&pak));
        std::fs::write(&pak, "valve").unwrap();
        s.remove().unwrap();
        assert_eq!(std::fs::read_to_string(&pak).unwrap(), "valve", "removing a seat leaves the game alone");
        assert!(taken(&root).is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn seats_are_claimed_once_each_and_a_dead_owners_is_swept() {
        let d = temp("claim");
        let a = Seat::claim(&d, 2, "pid 1\nstarted 5\nmap one\n").unwrap().unwrap();
        let b = Seat::claim(&d, 2, "pid 2\nstarted 5\n").unwrap().unwrap();
        assert_eq!((a.port(), b.port()), (PORT, PORT + 1));
        assert!(Seat::claim(&d, 2, "pid 3\n").unwrap().is_none(), "both are taken");
        assert_eq!(taken(&d)[0].get("map"), "one");
        let (cleared, stuck) = sweep(&d, &|pid, started| pid == 2 && started == 5);
        assert_eq!((cleared.len(), stuck.len()), (1, 0));
        assert_eq!(cleared[0].pid, 1);
        assert_eq!(Seat::claim(&d, 2, "pid 3\n").unwrap().unwrap().index, 0, "the swept seat is free again");
        // a folder whose owner is not written yet is being claimed right now
        std::fs::create_dir(seats_dir(&d).join("5")).unwrap();
        assert!(sweep(&d, &|_, _| true).0.is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_engine_setting_goes_into_engine2_and_only_once() {
        let g = "\"GameInfo\"\r\n{\r\n\tEngine2\r\n\t{\r\n\t\tA 1\r\n\t}\r\n}\r\n";
        let out = gameinfo(g).unwrap();
        assert!(out.contains("\tEngine2\r\n\t{\r\n\t\tSinglePlayerAsyncRendering 1\r\n\t\tA 1\r\n"), "{out}");
        assert_eq!(gameinfo(&out).unwrap(), out);
        assert!(gameinfo("GameInfo\n{\n}\n").is_err());
    }

    #[test]
    fn steam_is_updating_only_while_an_update_runs() {
        let m = |f: u64| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"1422450\"\n\t\"StateFlags\"\t\t\"{f}\"\n}}\n");
        assert_eq!(steam_updating(&m(4)), Some(false), "installed");
        assert_eq!(steam_updating(&m(6)), Some(false), "an update is wanted but has not begun");
        assert_eq!(steam_updating(&m(1026)), Some(true), "started");
        assert_eq!(steam_updating(&m(4 | 0x10_0000)), Some(true), "downloading");
        assert_eq!(steam_updating("x"), None);
    }

    #[test]
    fn old_runs_go_and_the_newest_stay() {
        let d = temp("runs");
        for n in ["1-a", "2-b", "3-c"] {
            std::fs::create_dir(d.join(n)).unwrap();
        }
        prune_runs(&d, 2);
        assert!(!d.join("1-a").exists() && d.join("2-b").exists() && d.join("3-c").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
