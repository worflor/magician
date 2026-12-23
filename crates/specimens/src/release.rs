//! A mod as its maker released it: the whole download, the pak in it, and what is true of it before anything is done.

use crate::pak::{File, Pak};
use crate::zip::Member;
use lint::matparams::{self, MaterialParams};
use std::collections::BTreeMap;

pub struct Mod {
    /// The release's own file name without its extension, such as `LashGhostGauntlet_1.0.2`.
    pub name: String,
    /// The SHA-256 of the release it was read from.
    pub sha256: String,
    /// The release byte for byte, when it is a zip.
    pub zip: Option<Vec<u8>>,
    /// The download's files, in its order. The pak is `members[at]`.
    pub members: Vec<Member>,
    pub at: usize,
    /// The pak's own name, and its files.
    pub pak: String,
    pub files: Vec<File>,
}

/// The kinds of file that run when somebody opens them.
const PROGRAMS: [&str; 14] = ["exe", "com", "scr", "msi", "dll", "bat", "cmd", "ps1", "vbs", "js", "sh", "py", "jar", "lnk"];

impl Mod {
    /// The mod without its version: two releases of one mod have the same.
    pub fn family(&self) -> &str {
        family(&self.name)
    }

    /// The pak in pieces, to change one of them.
    pub fn whole(&self) -> Pak {
        Pak::new(&self.pak, self.files.clone())
    }

    /// The pak byte for byte as it was released.
    pub fn untouched(&self) -> Pak {
        Pak { raw: Some(self.members[self.at].data.clone()), ..self.whole() }
    }

    /// One of `all` for this mod and this use: other mods get others, and the same mod always the same one. With one name
    /// everywhere a tool could learn the name and not the fault.
    pub fn pick<T: Copy>(&self, what: &str, all: &[T]) -> T {
        let n = vpk::crc32(format!("{what} {}", self.family()).as_bytes());
        all[n as usize % all.len()]
    }

    pub fn has(&self, path: &str) -> bool {
        self.files.iter().any(|f| f.path == path)
    }

    /// The folder in the download that the pak is in, with its slash: empty at the top.
    pub fn beside_pak(&self) -> String {
        let at = self.members[self.at].text();
        at.rfind('/').map_or(String::new(), |i| at[..=i].to_string())
    }

    /// The download with `these` where the pak was. A list of checksums or a manifest in it that names the pak's gets
    /// the new one, as the maker's own tools would have written it.
    pub fn download(&self, these: Vec<Member>) -> Vec<Member> {
        let sum = |b: &[u8]| grade::sha256::hex(b);
        let (was, is) = (&self.members[self.at].data, these.first().map(|m| m.data.as_slice()));
        let sums = is.filter(|b| b != was).map(|b| (sum(was), sum(b)));
        let mut out = Vec::with_capacity(self.members.len() + these.len());
        for (i, m) in self.members.iter().enumerate() {
            if i == self.at {
                out.extend(these.iter().cloned());
                continue;
            }
            let mut m = m.clone();
            if let (Some((was, is)), true) = (&sums, [".txt", ".json", ".md"].iter().any(|e| m.text().ends_with(e))) {
                if let Some(t) = std::str::from_utf8(&m.data).ok().filter(|t| t.contains(was)) {
                    m = m.with(t.replace(was, is).into_bytes());
                }
            }
            out.push(m);
        }
        out
    }

    /// The hero it is for, by the game's own name for its folder: the one most of the files it replaces are in.
    pub fn hero(&self, game: &dyn Ships) -> Option<String> {
        let mut heroes: BTreeMap<String, usize> = BTreeMap::new();
        for f in self.files.iter().filter(|f| game.ships(&f.path)) {
            let mut parts = f.path.split('/');
            if parts.next() != Some("models") {
                continue;
            }
            if let Some(hero) = parts.by_ref().find(|p| p.starts_with("heroes")).and_then(|_| parts.next()).filter(|h| !h.contains('.')) {
                let hero = hero.rsplit_once("_v").filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map_or(hero, |(h, _)| h);
                *heroes.entry(hero.to_string()).or_default() += 1;
            }
        }
        heroes.into_iter().rev().max_by_key(|(_, n)| *n).map(|(h, _)| h)
    }

    /// The game build its own notes say it was made for ("Built for Deadlock build 6913", "Tested in the sandbox on Deadlock build 6913").
    pub fn built_for(&self) -> Option<String> {
        self.members.iter().filter(|m| m.text().to_ascii_lowercase().contains("readme")).find_map(|m| {
            let t = String::from_utf8_lossy(&m.data);
            let after = &t[t.find("Deadlock build ")? + 15..];
            let n: String = after.chars().take_while(char::is_ascii_digit).collect();
            (n.len() >= 4).then_some(n)
        })
    }

    /// The programs and scripts in the download, by name.
    pub fn programs(&self) -> Vec<String> {
        self.members.iter().map(Member::text).filter(|n| n.rsplit_once('.').is_some_and(|(_, e)| PROGRAMS.iter().any(|p| e.eq_ignore_ascii_case(p)))).collect()
    }
}

pub fn family(name: &str) -> &str {
    name.rsplit_once('_').filter(|(_, v)| v.starts_with(|c: char| c.is_ascii_digit())).map_or(name, |(n, _)| n)
}

/// A release's version as numbers, so that 1.0.10 comes after 1.0.9.
pub fn version(name: &str) -> Vec<u64> {
    name[family(name).len()..].split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// Which of `names` are the newest of their mod.
pub fn newest(names: &[String]) -> Vec<bool> {
    names.iter().map(|n| !names.iter().any(|o| family(o) == family(n) && version(o) > version(n))).collect()
}

/// What a break asks of the game.
pub trait Ships {
    fn ships(&self, path: &str) -> bool;
}

impl Ships for lint::Baseline {
    fn ships(&self, path: &str) -> bool {
        self.contains(path)
    }
}

/// A value a material stores under a name that the game took away and gave another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Old {
    pub path: String,
    pub was: String,
    pub now: String,
    /// Whether the player sees the difference.
    pub shows: bool,
}

/// The outline colour the game draws when a material gives none: `[0.1 0.1 0.1]`, in `pbr.vfx`'s own data.
const OUTLINE: f64 = 0.1;

/// Whether an outline of this colour looks different from the game's own.
pub fn outline_shows(colour: &[f64]) -> bool {
    colour.iter().take(3).any(|c| (c - OUTLINE).abs() > OUTLINE)
}

/// Every value in the mod's materials that an update left unread, with the name it has now.
pub fn old_names(files: &[File], known: &MaterialParams) -> Vec<Old> {
    let mut out = Vec::new();
    for f in files.iter().filter(|f| f.path.ends_with(".vmat_c")) {
        let Ok(m) = resource::material::from_compiled(&f.data) else { continue };
        for was in matparams::unread(&m, known).unwrap_or_default() {
            let Some(now) = matparams::suggest(&m, known, &was) else { continue };
            let colour = m.vectors.iter().find(|(n, _)| *n == was).map(|(_, v)| *v);
            let shows = !(was.contains("OutlineTint") && colour.is_some_and(|c| !outline_shows(&c)));
            out.push(Old { path: f.path.clone(), was, now, shows });
        }
    }
    out
}

/// `old_names` as a sentence: each name once, with the one that took its place.
pub fn say_old(old: &[Old]) -> String {
    let names: BTreeMap<&str, &str> = old.iter().map(|o| (o.was.as_str(), o.now.as_str())).collect();
    let paths: std::collections::BTreeSet<&str> = old.iter().map(|o| o.path.as_str()).collect();
    let names: Vec<String> = names.iter().map(|(was, now)| format!("{was} (now {now})")).collect();
    format!("{} of its materials set {}", paths.len(), names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_release_is_by_number() {
        let names: Vec<String> = ["Hat_1.0.9", "Hat_1.0.10", "Hat_Red_1.0.0", "Coat"].map(String::from).into();
        assert_eq!(newest(&names), [false, true, true, true]);
        assert_eq!((family("Hat_Red_1.0.0"), family("Coat")), ("Hat_Red", "Coat"));
    }

    #[test]
    fn a_list_of_checksums_follows_the_pak() {
        let was = grade::sha256::hex(b"pak");
        let m = Mod {
            name: "Hat_1.0.0".into(),
            sha256: String::new(),
            zip: None,
            members: vec![Member::new("Hat/files/pak01_dir.vpk", b"pak".to_vec()), Member::new("Hat/SHA256SUMS.txt", format!("{was}  pak").into_bytes()), Member::new("Hat/run.CMD", vec![])],
            at: 0,
            pak: "pak01_dir.vpk".into(),
            files: vec![],
        };
        let out = m.download(vec![Member::new("Hat/files/pak01_dir.vpk", b"new".to_vec())]);
        assert_eq!(out[1].data, format!("{}  pak", grade::sha256::hex(b"new")).into_bytes());
        assert_eq!((out.len(), m.beside_pak(), m.programs()), (3, "Hat/files/".into(), vec!["Hat/run.CMD".to_string()]));
    }

    #[test]
    fn an_outline_as_dark_as_the_games_own_does_not_show() {
        assert!(!outline_shows(&[0.102, 0.102, 0.102, 0.0]));
        assert!(outline_shows(&[0.5, 0.02, 0.02, 0.0]));
    }
}
