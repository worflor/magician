//! Writing the set into a folder, and taking an older one out of it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The first bytes of `index.json`, by which a folder is known to be a set this command wrote.
const MARK: &str = "{\n  \"schema\": \"deadlock-mod-specimens.index/";

/// The cases an index lists, each with the checksums of its downloads.
pub fn listed(index: &str) -> BTreeMap<String, Vec<String>> {
    let field = |line: &str, name: &str| Some(line.trim().strip_prefix(&format!("\"{name}\": \""))?.split('"').next()?.to_string());
    let (mut out, mut at): (BTreeMap<String, Vec<String>>, String) = Default::default();
    for l in index.lines() {
        if let Some(id) = field(l, "id") {
            at = id.clone();
            out.insert(id, vec![]);
        } else if let (Some(sha), Some(case)) = (field(l, "sha256"), out.get_mut(&at)) {
            case.push(sha);
        }
    }
    out
}

/// What `new` has that `old` has not, and the other way round, one line each. Empty: they are the same set.
pub fn differences(old: &str, new: &str) -> Vec<String> {
    let (old, new) = (listed(old), listed(new));
    let ids: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    ids.into_iter()
        .filter_map(|id| match (old.get(id), new.get(id)) {
            (Some(a), Some(b)) if a == b => None,
            (Some(_), Some(_)) => Some(format!("{id} has other bytes")),
            (Some(_), None) => Some(format!("{id} was not made")),
            _ => Some(format!("{id} is new")),
        })
        .collect()
}

/// Whether `dir` may be written into: it is not there, it is empty, or it holds a set and `replace` was asked for.
pub fn may_write(dir: &Path, replace: bool) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    let mut entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if entries.next().is_none() {
        return Ok(());
    }
    let is_set = std::fs::read_to_string(dir.join("index.json")).is_ok_and(|t| t.starts_with(MARK));
    match (is_set, replace) {
        (true, true) => Ok(()),
        (true, false) => Err(format!("{} has a set in it already. Give --out another folder, or --replace to take the old cases out first (name every release in one go: a set is made whole)", dir.display())),
        _ => Err(format!("{} has files in it and is not a set of specimens: give --out an empty folder", dir.display())),
    }
}

/// Take the cases of an older set out of `dir`. Only the folders its index lists: a case somebody added by hand stays.
pub fn clear(dir: &Path) -> Result<(), String> {
    let index = std::fs::read_to_string(dir.join("index.json")).unwrap_or_default();
    let ours = |id: &String| id.split('/').count() == 2 && id.split('/').all(|p| !p.is_empty() && !p.starts_with('.')) && !id.contains(['\\', ':']);
    for old in listed(&index).into_keys().filter(ours).map(|id| dir.join(id)).filter(|p| p.join("case.json").exists()) {
        std::fs::remove_dir_all(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        // the release's own folder, when that was the last of it
        old.parent().map(std::fs::remove_dir);
    }
    Ok(())
}

/// Write `files` under `dir`, leaving all else in it as it is.
pub fn add(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    for (path, bytes) in files {
        let at = dir.join(path);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&at, bytes).map_err(|e| format!("{}: {e}", at.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(cases: &[(&str, &str)]) -> String {
        let cases: Vec<String> = cases.iter().map(|(id, sha)| format!("    {{\n      \"id\": \"{id}\",\n      \"sha256\": \"{sha}\"\n    }}")).collect();
        format!("{MARK}2\",\n  \"cases\": [\n{}\n  ]\n}}\n", cases.join(",\n"))
    }

    #[test]
    fn an_older_set_comes_out_when_asked_and_what_somebody_added_stays() {
        let dir = std::env::temp_dir().join(format!("magician-specimens-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let case = |id: &str| (format!("{id}/case.json"), b"{}".to_vec());
        let set = index(&[("Hat_1.0.0/cut-short", "a"), ("Hat_1.0.0/../../x", "b"), ("Coat_1.0.0/own-name", "c")]);
        may_write(&dir, false).unwrap();
        add(&dir, &[("index.json".into(), set.into_bytes()), case("Hat_1.0.0/cut-short"), case("Hat_1.0.0/mine"), case("Coat_1.0.0/own-name")]).unwrap();
        assert!(may_write(&dir, false).unwrap_err().contains("--replace"));
        may_write(&dir, true).unwrap();
        clear(&dir).unwrap();
        assert!(dir.join("Hat_1.0.0/mine/case.json").exists());
        assert!(!dir.join("Hat_1.0.0/cut-short").exists() && !dir.join("Coat_1.0.0").exists());
        std::fs::remove_file(dir.join("index.json")).unwrap();
        assert!(may_write(&dir, true).is_err(), "a folder that is not a set is left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_sets_differ_by_case_and_by_bytes() {
        let (a, b) = (index(&[("A/x", "1"), ("A/y", "2")]), index(&[("A/x", "3"), ("A/z", "4")]));
        assert!(differences(&a, &a).is_empty());
        assert_eq!(differences(&a, &b), ["A/x has other bytes", "A/y was not made", "A/z is new"]);
    }
}
