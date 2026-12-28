//! What the program that starts a server and the one that becomes it say to each other: the server's settings, and
//! files one of them appends to while the other reads. The first may be a Linux program and the second a Windows one.

use crate::driver::Lines;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The first argument that makes a program the server; the next is the file `Config` is read from.
pub const HOST: &str = "--headless-host";
/// The first argument that makes `magician-headless-host` start a server and wait for it: Wine gives a program that a
/// Windows program starts the console the server is typed into, and one started from Linux none.
pub const START: &str = "--start";
/// The exit code of a host that could not start the engine; its reason is the console file's last line.
pub const NOT_STARTED: u8 = 70;

/// What the supervisor tells the host, as `key value` lines in a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    /// The run's folder: `commands.txt` is read from it.
    pub run: PathBuf,
    /// Run at the wall clock's pace.
    pub realtime: bool,
    /// The engine's command line.
    pub engine: String,
}

impl Config {
    /// Write the file the host reads. A value the format cannot hold is refused: a line break would end it early and
    /// start a key of its own.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let refused = |key: &str, why: &str| Err(io::Error::new(io::ErrorKind::InvalidInput, format!("the server's {key} {why}")));
        let Some(run) = self.run.to_str() else { return refused("run folder", "is not Unicode, and the host is told it as text") };
        for (key, value) in [("run folder", run), ("command line", &self.engine)] {
            if value.contains(['\n', '\r']) {
                return refused(key, &format!("has a line break in it: {value:?}"));
            }
        }
        std::fs::write(path, self.text())
    }
    /// The file's text. `save` writes it, having checked that it reads back the same.
    pub fn text(&self) -> String {
        format!("run {}\nrealtime {}\nengine {}\n", self.run.display(), self.realtime, self.engine)
    }
    pub fn parse(t: &str) -> Config {
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' ')).unwrap_or("").to_string();
        Config { run: PathBuf::from(get("run")), realtime: get("realtime") == "true", engine: get("engine") }
    }
}

/// The engine's command line for a local, insecure, empty server.
pub fn engine_args(port: u16, map: &str, extra: &[String]) -> String {
    let mut a = format!(
        "-dedicated -console -insecure -allow_no_lobby_connect -ip 127.0.0.1 +hostport {port} +sv_lan 1 +tv_enable 0 +spec_replay_enable 0 +sv_hibernate_when_empty 0 +sv_cheats 1"
    );
    for e in extra {
        a += &format!(" +{e}");
    }
    a + &format!(" +map {map}")
}

/// The new whole lines of a file another process appends to.
pub struct Tail {
    path: PathBuf,
    at: u64,
}

impl Tail {
    pub fn new(path: PathBuf) -> Tail {
        Tail { path, at: 0 }
    }
}

impl Lines for Tail {
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_millis(1));
    }
    fn new_lines(&mut self) -> Vec<String> {
        use std::io::{Read, Seek, SeekFrom};
        // asked every tick: a file that hasn't grown isn't opened
        if std::fs::metadata(&self.path).map_or(true, |m| m.len() <= self.at) {
            return Vec::new();
        }
        let mut b = Vec::new();
        let read = std::fs::File::open(&self.path).and_then(|mut f| {
            f.seek(SeekFrom::Start(self.at))?;
            f.read_to_end(&mut b)
        });
        let Some(end) = read.ok().and_then(|_| b.iter().rposition(|c| *c == b'\n')) else { return Vec::new() };
        self.at += end as u64 + 1;
        String::from_utf8_lossy(&b[..end]).lines().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_survives_its_file() {
        let c = Config { run: PathBuf::from("x y").join("run"), realtime: true, engine: engine_args(27200, "new_player_basics", &["citadel_hero_testing_dummy_target 31".into()]) };
        assert_eq!(Config::parse(&c.text()), c);
        assert_eq!(Config::parse(""), Config::default());
    }

    #[test]
    fn a_value_with_a_line_break_is_refused_and_nothing_is_written() {
        let p = std::env::temp_dir().join(format!("magician-config-{}", std::process::id()));
        let good = Config { run: PathBuf::from("a b"), realtime: false, engine: "-dedicated +map m".into() };
        for bad in [Config { run: PathBuf::from("x\nrealtime true"), ..good.clone() }, Config { engine: "a\nrun /elsewhere".into(), ..good.clone() }, Config { engine: "a\r".into(), ..good.clone() }] {
            assert_eq!(bad.save(&p).unwrap_err().kind(), io::ErrorKind::InvalidInput, "{bad:?}");
            assert!(!p.exists());
        }
        good.save(&p).unwrap();
        assert_eq!(Config::parse(&std::fs::read_to_string(&p).unwrap()), good);
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn every_server_is_insecure_local_and_loads_its_map_last() {
        let a = engine_args(27201, "m", &["a 1".into()]);
        for must in ["-insecure", "-dedicated", "+sv_lan 1", "-ip 127.0.0.1", "+hostport 27201"] {
            assert!(a.contains(must), "{must}");
        }
        assert!(a.ends_with("+a 1 +map m"));
    }

    #[test]
    fn a_tail_gives_whole_lines_once() {
        let p = std::env::temp_dir().join(format!("magician-tail-{}", std::process::id()));
        std::fs::write(&p, "one\r\ntw").unwrap();
        let mut t = Tail::new(p.clone());
        assert_eq!(t.new_lines(), ["one"]);
        assert!(t.new_lines().is_empty());
        std::fs::write(&p, "one\r\ntwo\n\nthree\n").unwrap();
        assert_eq!(t.new_lines(), ["two", "three"]);
        std::fs::remove_file(&p).unwrap();
    }
}
