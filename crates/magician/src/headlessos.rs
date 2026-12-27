//! What a headless server needs of the operating system. The server is a Windows program: on Windows it is this program
//! run again, tied to it by a job; on Linux it is `magician-headless-host.exe` under Wine, with a prefix of Magician's
//! own, no display and no Steam.

use crate::cli::Stop;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The program that becomes the server.
#[cfg(windows)]
pub fn host() -> Result<PathBuf, Stop> {
    std::env::current_exe().map_err(|e| Stop::Broken(e.to_string()))
}
#[cfg(not(windows))]
pub fn host() -> Result<PathBuf, Stop> {
    crate::paths::headless_host().map(|f| f.path).map_err(Stop::Refused)
}

/// Start this program again so that it outlives the shell or agent that asked.
#[cfg(windows)]
pub fn spawn_apart(exe: &Path, args: &[String]) -> std::io::Result<Child> {
    use headless::win;
    use std::os::windows::process::CommandExt;
    win::keep_outputs();
    let spawn = |flags: u32| Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(flags).spawn();
    // the job of whoever asked may end what it started, unless it lets go
    let own = win::CREATE_NO_WINDOW | win::CREATE_NEW_PROCESS_GROUP;
    spawn(own | win::CREATE_BREAKAWAY_FROM_JOB).or_else(|_| spawn(own))
}
#[cfg(not(windows))]
pub fn spawn_apart(exe: &Path, args: &[String]) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    // a group of its own: the terminal's Ctrl-C and hang-up go to the group that asked
    Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn()
}

/// What starts servers, once everything it needs is there. A server started from it ends when this process does.
#[cfg(windows)]
pub struct System {
    _leash: headless::win::Leash,
}
#[cfg(windows)]
impl System {
    pub fn ready(_game: &Path) -> Result<System, Stop> {
        let leash = headless::win::Leash::on_this_process().map_err(|e| Stop::Broken(format!("could not tie the server to this process, so none is started: {e}")))?;
        Ok(System { _leash: leash })
    }
    /// A path as the server reads it.
    pub fn path(&self, p: &Path) -> PathBuf {
        p.to_path_buf()
    }
    pub fn server(&self, host: &Path, config: &Path) -> Command {
        use headless::win;
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(host);
        c.arg(headless::launch::HOST).arg(config).creation_flags(win::CREATE_NO_WINDOW | win::BELOW_NORMAL_PRIORITY);
        c
    }
}

/// The first Wine whose own code lets Steam's library load: 11.0 dies in it, 11.20 has the fix.
#[cfg(any(not(windows), test))]
const FIRST_WINE: (u32, u32) = (11, 20);

/// `wine-11.23 (Staging)` as numbers.
#[cfg(any(not(windows), test))]
fn wine_version(says: &str) -> Option<(u32, u32)> {
    let v = says.trim().strip_prefix("wine-")?;
    let mut n = v.split(|c: char| !c.is_ascii_digit()).map(str::parse);
    Some((n.next()?.ok()?, n.next().and_then(Result::ok).unwrap_or(0)))
}

#[cfg(not(windows))]
pub struct System {
    wine: PathBuf,
    prefix: PathBuf,
}
#[cfg(not(windows))]
impl System {
    pub fn ready(game: &Path) -> Result<System, Stop> {
        // Wine reads a program into memory a page at a time, and WSL's view of a Windows drive hands it blank ones
        let game = game.canonicalize().unwrap_or_else(|_| game.to_path_buf());
        if on_a_shared_drive(&std::fs::read_to_string("/proc/self/mounts").unwrap_or_default(), &game) {
            return Err(Stop::Refused(format!("{} is on a drive that Windows shares with this Linux (WSL), and Wine can't run a program from there. Run Magician on Windows, or copy the game to a Linux drive and name it with DEADLOCK_GAME", game.display())));
        }
        let (wine, prefix) = crate::paths::wine().map_err(Stop::Refused)?.ok_or_else(|| Stop::Refused("no Wine is set up".into()))?;
        let s = System { wine: wine.path, prefix: prefix.path };
        let says = Command::new(&s.wine).arg("--version").output().map_err(|e| Stop::Refused(format!("{}: {e}", s.wine.display())))?;
        let says = String::from_utf8_lossy(&says.stdout).trim().to_string();
        match wine_version(&says) {
            Some(v) if v < FIRST_WINE => return Err(Stop::Refused(format!("{} is {says}, and the game's server needs {}.{} or newer (before it, Wine can't load Steam's library). Get a newer one (WineHQ's `winehq-devel` or `winehq-staging`) and name it with MAGICIAN_WINE or `wine =`", s.wine.display(), FIRST_WINE.0, FIRST_WINE.1))),
            Some(_) => {}
            None => return Err(Stop::Refused(format!("{} --version says {says:?}, which is no Wine version", s.wine.display()))),
        }
        s.set_up(&says)?;
        Ok(s)
    }

    /// Have Wine make its prefix, once for each version of it. It copies its own Windows files, which on a busy disk
    /// takes minutes.
    fn set_up(&self, says: &str) -> Result<(), Stop> {
        use std::time::{Duration, Instant};
        let made = self.prefix.join("magician-headless.txt");
        if std::fs::read_to_string(&made).is_ok_and(|t| t.trim() == says) {
            return Ok(());
        }
        let broken = |e: std::io::Error| Stop::Broken(format!("{}: {e}", self.prefix.display()));
        std::fs::create_dir_all(&self.prefix).map_err(broken)?;
        errln!("magician: {says} is setting up its folder {} (once; up to a few minutes)", self.prefix.display());
        let mut c = self.wine();
        c.args(["wineboot", "--init"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        headless::unix::ends_with_us(&mut c);
        let mut boot = c.spawn().map_err(broken)?;
        let begun = Instant::now();
        let mut done = None;
        while done.is_none() && begun.elapsed() < Duration::from_secs(600) {
            std::thread::sleep(Duration::from_millis(100));
            done = boot.try_wait().map_err(broken)?;
        }
        if done.is_none() {
            let _ = boot.kill();
            let _ = boot.wait();
        }
        // the last thing it writes; a set-up that stalled after it is whole all the same
        let whole = self.prefix.join("user.reg").is_file() && self.prefix.join("drive_c/windows/system32/kernel32.dll").is_file();
        if !whole {
            return Err(Stop::Broken(format!("Wine could not set up {}: run `WINEPREFIX={} {} wineboot --init` to see why", self.prefix.display(), self.prefix.display(), self.wine.display())));
        }
        std::fs::write(&made, says).map_err(broken)
    }

    /// Wine with nothing around it: its own prefix, no display to open a window on, none of its messages in the
    /// server's console, and Steam's library as it is, never Proton's stand-in for it.
    fn wine(&self) -> Command {
        let mut c = Command::new(&self.wine);
        c.env("WINEPREFIX", &self.prefix)
            .env("WINEDEBUG", "-all")
            .env("WINEDLLOVERRIDES", "steamclient64=n;tier0_s64=n;vstdlib_s64=n;lsteamclient=d;mscoree,mshtml,winemenubuilder.exe=")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY");
        c
    }
    /// A path as the server reads it.
    pub fn path(&self, p: &Path) -> PathBuf {
        crate::paths::wine_path(p).into()
    }
    pub fn server(&self, host: &Path, config: &Path) -> Command {
        let mut c = self.wine();
        c.arg(host).arg(headless::launch::START).arg(self.path(config));
        headless::unix::ends_with_us(&mut c);
        c
    }
}

/// Is this file on a drive shared over 9p, as `/proc/self/mounts` has it? The deepest mount that holds it says.
#[cfg_attr(windows, allow(dead_code))]
fn on_a_shared_drive(mounts: &str, file: &Path) -> bool {
    let of = |l: &str| {
        let mut w = l.split(' ').skip(1);
        Some((PathBuf::from(w.next()?.replace("\\040", " ")), w.next()? == "9p"))
    };
    mounts.lines().filter_map(of).filter(|(at, _)| file.starts_with(at)).max_by_key(|(at, _)| at.components().count()).is_some_and(|(_, shared)| shared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_drive_under_linux_is_known() {
        let mounts = "/dev/sdc / ext4 rw 0 0\nC:\\134 /mnt/c 9p rw,trans=fd 0 0\n/dev/sdd /mnt/c/linux\\040disk ext4 rw 0 0\n";
        assert!(on_a_shared_drive(mounts, Path::new("/mnt/c/Deadlock/game")));
        assert!(!on_a_shared_drive(mounts, Path::new("/home/me/Deadlock/game")));
        assert!(!on_a_shared_drive(mounts, Path::new("/mnt/c/linux disk/game")));
        assert!(!on_a_shared_drive("", Path::new("/home")));
    }

    #[test]
    fn wine_says_its_version_in_a_few_ways() {
        assert_eq!(wine_version("wine-11.23 (Staging)\n"), Some((11, 23)));
        assert_eq!(wine_version("wine-12.0-rc3"), Some((12, 0)));
        assert_eq!(wine_version("wine-9.0 (Ubuntu 9.0~repack-4build3)"), Some((9, 0)));
        assert!(wine_version("wine-11.0").unwrap() < FIRST_WINE && wine_version("wine-11.20").unwrap() >= FIRST_WINE);
        assert_eq!(wine_version("zsh: not found"), None);
    }
}
