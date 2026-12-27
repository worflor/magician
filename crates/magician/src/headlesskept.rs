//! What `magician headless check` found, kept for `magician check` to say: one line per run in
//! `<reference>/<build>/headless.tsv`, held to the bytes of the paks it was of. Other bytes have no result here.

use std::path::PathBuf;

/// One run's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// `ok`, `broken`, or `unjudged` (nothing broken seen, and something not looked at).
    pub state: String,
    pub hero: String,
    pub what: String,
}

fn file(build: &str) -> PathBuf {
    crate::reference_root().join(build).join("headless.tsv")
}

/// The paks as one identity: their bytes in the order the game mounts them, whatever they are called.
fn key(paks: &[PathBuf]) -> Option<String> {
    let mut ordered = paks.to_vec();
    ordered.sort_by_key(|p| crate::resources::slot(p));
    let mut h = grade::sha256::Sha256::new();
    for p in &ordered {
        h.update(grade::sha256::file(p).ok()?.as_bytes());
    }
    Some(h.hex())
}

fn read(text: &str, key: &str) -> Option<Kept> {
    text.lines().rev().find_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        (c.len() == 4 && c[0] == key).then(|| Kept { state: c[1].into(), hero: c[2].into(), what: c[3].into() })
    })
}

/// Write a run down. It is a convenience of `check`'s: failing to keep it takes nothing from the run itself.
pub fn keep(paks: &[PathBuf], build: &str, k: &Kept) {
    let Some(key) = key(paks) else { return };
    let line = [key.as_str(), &k.state, &k.hero, &k.what].map(|s| s.replace(['\t', '\r', '\n'], " ")).join("\t") + "\n";
    let at = file(build);
    let _ = at.parent().map(std::fs::create_dir_all);
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(at) {
        let _ = std::io::Write::write_all(&mut f, line.as_bytes());
    }
}

/// The last answer for exactly these paks on this build.
pub fn of(paks: &[PathBuf], build: &str) -> Option<Kept> {
    let text = std::fs::read_to_string(file(build)).ok()?;
    read(&text, &key(paks)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_run_of_the_same_bytes_answers_and_no_other() {
        let t = "aa\tbroken\thero_lash\thitboxes gone: hand\nbb\tok\thero_lash\tloads\naa\tok\thero_lash\tloads\nhalf a li";
        assert_eq!(read(t, "aa").unwrap().state, "ok");
        assert_eq!(read(t, "bb").unwrap().what, "loads");
        assert!(read(t, "cc").is_none());
        // the same bytes under another slot's name are the same mod; other bytes aren't
        let d = std::env::temp_dir().join(format!("magician-headless-kept-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b, c) = (d.join("pak10_dir.vpk"), d.join("pak40_dir.vpk"), d.join("pak11_dir.vpk"));
        for (p, x) in [(&a, b"one"), (&b, b"one"), (&c, b"two")] {
            std::fs::write(p, x).unwrap();
        }
        assert_eq!(key(std::slice::from_ref(&a)), key(&[b]));
        assert_ne!(key(std::slice::from_ref(&a)), key(std::slice::from_ref(&c)));
        assert_eq!(key(&[a.clone(), c.clone()]), key(&[c, a]), "the slots order them, not the command line");
        assert!(key(&[d.join("none.vpk")]).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
