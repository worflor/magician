//! One answer to "is this referenced file there, and where": the pak(s) given, then the game, the order `lint`
//! resolves in (a file the mod ships, else one in the build's file table). `refs` and `scan` both ask here, so
//! neither can call a file unresolved that the other, or lint, finds.

use super::*;
use std::collections::HashSet;

pub(crate) struct Resolver {
    /// Each pak's file name and paths, in the order given: the first that holds a path is where it is found.
    paks: Vec<(String, HashSet<String>)>,
    /// The game's file table (citadel and core), or None when there is no game to look in.
    game: Option<Baseline>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Where<'a> {
    Pak(&'a str),
    Game,
    /// In no pak given and not in the game.
    Missing,
    /// In no pak given, and the game could not be looked in: not the same as missing.
    Unknown,
}

impl<'a> Where<'a> {
    /// Where it was found, as one word or a pak's name.
    pub(crate) fn label(&self) -> &'a str {
        match self {
            Where::Pak(n) => n,
            Where::Game => "game",
            Where::Missing => "missing",
            Where::Unknown => "unknown",
        }
    }
    pub(crate) fn found(&self) -> bool {
        matches!(self, Where::Pak(_) | Where::Game)
    }
}

impl Resolver {
    pub(crate) fn new(paks: &[(&Path, &vpk::Vpk)], game: Option<Baseline>) -> Resolver {
        let paks = paks.iter().map(|(p, v)| (name_for_json(p), v.entries.iter().map(|e| e.path.clone()).collect())).collect();
        Resolver { paks, game }
    }

    /// The game's side for a command that reads a pak and can do without a game: `--baseline`, else the installed
    /// build's table. A `--baseline` or `--game` that was given and does not read is an error; a machine with no
    /// game found is not.
    pub(crate) fn game_table(args: &[String]) -> Result<Option<Baseline>, String> {
        if flag(args, "--baseline").is_none() && flag(args, "--game").is_none() && paths::game(None).is_err() {
            return Ok(None);
        }
        load_base(args).map(Some)
    }

    pub(crate) fn has_game(&self) -> bool {
        self.game.is_some()
    }

    pub(crate) fn find(&self, path: &str) -> Where<'_> {
        if let Some((name, _)) = self.paks.iter().find(|(_, files)| files.contains(path)) {
            return Where::Pak(name);
        }
        match &self.game {
            Some(b) if b.contains(path) => Where::Game,
            Some(_) => Where::Missing,
            None => Where::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paks_come_first_then_the_game_and_no_game_is_not_missing() {
        let d = std::env::temp_dir().join(format!("magician-resolve-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("pak10_dir.vpk"), d.join("pak11_dir.vpk"));
        vpk::write(&a, &[("materials/both.vtex_c".to_string(), b"a".to_vec())]).unwrap();
        vpk::write(&b, &[("materials/both.vtex_c".to_string(), b"b".to_vec()), ("materials/second.vtex_c".to_string(), b"b".to_vec())]).unwrap();
        let (va, vb) = (open(&a).unwrap(), open(&b).unwrap());
        let mut base = Baseline::default();
        base.files.insert("materials/valve.vtex_c".into(), lint::FileInfo { crc: 0, size: 0 });
        let r = Resolver::new(&[(&a, &va), (&b, &vb)], Some(base));
        assert_eq!(r.find("materials/both.vtex_c"), Where::Pak("pak10_dir.vpk"));
        assert_eq!(r.find("materials/second.vtex_c"), Where::Pak("pak11_dir.vpk"));
        assert_eq!(r.find("materials/valve.vtex_c"), Where::Game);
        assert_eq!(r.find("materials/nowhere.vtex_c"), Where::Missing);
        assert_eq!(Resolver::new(&[(&a, &va)], None).find("materials/valve.vtex_c"), Where::Unknown);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
