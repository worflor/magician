//! An organiser's own rules (`[accept]` in a policy) asked of a mod: what may be shipped, for whom, how large. Each
//! refusal names the key that made it and the line it was set on, so a player can be told whose rule it is.

use crate::files::{as_looked_up, shipped, Kind};
use crate::policy::Policy;
use lint::{Finding, Severity};

/// One of the organiser's rules a mod doesn't meet.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    /// The policy key, e.g. `accept.files`.
    pub key: &'static str,
    /// Where the policy sets it (`cup.toml line 4`).
    pub set_by: String,
    pub path: Option<String>,
    pub why: String,
    /// The rule code, for a finding the organiser stops on.
    pub rule: Option<&'static str>,
}

/// One hero a mod changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Touched {
    pub names: Vec<String>,
    pub example: String,
}

/// What of a mod the rules are asked about.
pub struct Mod<'a> {
    pub paths: &'a [&'a str],
    /// Those of them the game has a file at.
    pub replaced: &'a [&'a str],
    /// Every hero it changes, each by the words a policy may name it with (its name, its key) and one of its files.
    /// Empty when no file is a hero's.
    pub heroes: &'a [Touched],
    pub bytes: u64,
    /// The findings no allowance took.
    pub findings: &'a [Finding],
}

/// Whether two names are one hero's: by name or key, however they are spelt (`Mo & Krill`, `mo_krill`, `hero_krill`).
pub fn same_hero(a: &str, b: &str) -> bool {
    let flat = |s: &str| s.trim().to_lowercase().trim_start_matches("hero_").replace([' ', '_', '&', '-'], "");
    flat(a) == flat(b)
}

/// Whether `path` is under `pattern`: a prefix, or a pattern whose `*` stands for any run of characters. Either slash
/// parts folders, and a slash in front, one too many or a space at an end changes nothing about what was meant.
fn under(path: &str, pattern: &str) -> bool {
    let (path, pattern) = (as_looked_up(path), as_looked_up(pattern));
    if !pattern.contains('*') {
        return path.starts_with(&pattern);
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    let Some(mut rest) = path.strip_prefix(first) else { return false };
    for p in &parts[1..parts.len() - 1] {
        match rest.find(p) {
            Some(i) => rest = &rest[i + p.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

pub fn refusals(m: &Mod, p: &Policy) -> Vec<Refusal> {
    let set_by = |key: &str| p.set_by.get(key).cloned().unwrap_or_else(|| "default".into());
    let mut out = Vec::new();
    let mut refuse = |key: &'static str, path: Option<String>, rule: Option<&'static str>, why: String| out.push(Refusal { key, set_by: set_by(key), path, why, rule });
    let replaced: std::collections::HashSet<&str> = m.replaced.iter().copied().collect();
    for s in shipped(m.paths.iter().copied(), |p| replaced.contains(p)) {
        if !p.accept.files.iter().any(|k| Kind::parse(k) == Some(s.kind)) {
            refuse("accept.files", Some(s.example.clone()), None, format!("ships {}, and the kinds taken are {}", s.says(), p.accept.files.join(", ")));
        }
    }
    for pattern in &p.accept.not_paths {
        let mut hit = m.paths.iter().filter(|x| under(x, pattern));
        if let Some(first) = hit.next() {
            let more = hit.count();
            refuse("accept.not_paths", Some(first.to_string()), None, format!("ships {first}{}, and \"{pattern}\" is not taken", if more > 0 { format!(" and {more} more") } else { String::new() }));
        }
    }
    // a mod with nothing of its own in it changes no hero
    if !p.accept.heroes.is_empty() && !m.paths.is_empty() {
        let taken = p.accept.heroes.join(", ");
        if m.heroes.is_empty() {
            refuse("accept.heroes", None, None, format!("is for no hero that can be told from its files, and the heroes taken are {taken}"));
        }
        for t in m.heroes.iter().filter(|t| !t.names.iter().any(|n| p.accept.heroes.iter().any(|h| same_hero(n, h)))) {
            refuse("accept.heroes", Some(t.example.clone()), None, format!("changes {} ({}), and the heroes taken are {taken}", t.names.first().map_or("a hero", String::as_str), t.example));
        }
    }
    if p.accept.max_mb > 0.0 && m.bytes as f64 > p.accept.max_mb * 1e6 {
        refuse("accept.max_mb", None, None, format!("is {:.1} MB, and the limit is {} MB", m.bytes as f64 / 1e6, crate::json::num(p.accept.max_mb)));
    }
    // An error already refuses the mod as broken; what the key adds is the warnings and notes.
    for f in m.findings.iter().filter(|f| f.severity != Severity::Error && p.accept.stop_on.iter().any(|c| c == f.code)) {
        refuse("accept.stop_on", f.path.clone(), Some(f.code), f.message.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(policy: &str, paths: &[&str], heroes: &[Touched], bytes: u64) -> Vec<Refusal> {
        refusals(&Mod { paths, replaced: paths, heroes, bytes, findings: &[] }, &crate::policy::parse(policy, "cup.toml").unwrap())
    }

    #[test]
    fn with_no_rules_everything_is_taken() {
        assert!(refusals(&Mod { paths: &["cfg/a.cfg", "models/a.vmdl_c"], replaced: &[], heroes: &[], bytes: 1 << 40, findings: &[] }, &Policy::default()).is_empty());
    }

    #[test]
    fn each_refusal_names_the_file_and_the_line_of_the_rule() {
        let r = ask("[accept]\nfiles = [\"materials\", \"textures\"]\n", &["materials/particle/a.vmat_c", "models/heroes/b.vmdl_c", "models/heroes/a.vmdl_c"], &[], 0);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].key, r[0].set_by.as_str(), r[0].path.as_deref()), ("accept.files", "cup.toml line 2", Some("models/heroes/a.vmdl_c")));
        assert_eq!(r[0].why, "ships models (models/heroes/a.vmdl_c and 1 more), and the kinds taken are materials, textures");
        let r = ask("[accept]\nnot_paths = [\"sounds/vo/\", \"*/banner_*.vtex_c\"]\n", &["Sounds/VO/lash/a.vsnd_c", "panorama/banner_x.vtex_c", "panorama/x.vtex_c"], &[], 0);
        assert_eq!(r.iter().map(|x| x.path.as_deref().unwrap()).collect::<Vec<_>>(), vec!["Sounds/VO/lash/a.vsnd_c", "panorama/banner_x.vtex_c"]);
        // however the folder was typed, it is the folder
        for typed in ["cfg/", "/cfg/", "CFG\\", "cfg\\\\", " cfg/", "*.cfg "] {
            assert_eq!(ask(&format!("[accept]\nnot_paths = [\"{typed}\"]\n"), &["cfg/autoexec.cfg"], &[], 0).len(), 1, "{typed:?}");
        }
        // and however the mod wrote its path, it is the file the game would read
        for path in ["cfg\\autoexec.cfg", "/CFG/autoexec.cfg", "cfg//autoexec.cfg"] {
            assert_eq!(ask("[accept]\nnot_paths = [\"cfg/\"]\n", &[path], &[], 0).len(), 1, "{path}");
        }
        assert!(ask("[accept]\nmax_mb = 10\n", &[], &[], 10_000_000).is_empty());
        assert_eq!(ask("[accept]\nmax_mb = 10\n", &[], &[], 10_100_000)[0].why, "is 10.1 MB, and the limit is 10 MB");
    }

    #[test]
    fn a_hero_is_known_by_name_or_key_and_none_is_no_match() {
        let hero = |name: &str, key: &str| Touched { names: vec![name.into(), key.into()], example: format!("models/{key}.vmdl_c") };
        let geist = [hero("Lady Geist", "hero_ghost")];
        assert!(ask("[accept]\nheroes = [\"lady geist\"]\n", &[], &geist, 0).is_empty());
        assert!(ask("[accept]\nheroes = [\"ghost\"]\n", &[], &geist, 0).is_empty());
        assert!(ask("[accept]\nheroes = [\"Lash\"]\n", &["a"], &geist, 0)[0].why.starts_with("changes Lady Geist (models/hero_ghost"));
        // a skin for a hero that is taken may not change one that isn't
        let two = [hero("Lash", "hero_lash"), hero("Ivy", "hero_tengu")];
        let r = ask("[accept]\nheroes = [\"Lash\"]\n", &["a"], &two, 0);
        assert_eq!((r.len(), r[0].path.as_deref()), (1, Some("models/hero_tengu.vmdl_c")));
        assert_eq!(ask("[accept]\nheroes = [\"Lash\"]\n", &["maps/a.vmap_c"], &[], 0).len(), 1);
        assert!(ask("[accept]\nheroes = [\"Lash\"]\n", &[], &[], 0).is_empty(), "a pak of the game's own files changes no hero");
    }
}
