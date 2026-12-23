//! What Magician's linter says of a case.

use crate::pak::Pak;
use lint::{Baseline, Finding, Game, Input, ModFile, Severity};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

pub fn severity(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warn => "warn",
        Severity::Info => "info",
    }
}

/// Lint paks that are installed together: the lowest number wins a path two of them hold. `scratch` is a folder the paks
/// are written into and taken out of again.
pub fn lint_paks(paks: &[&Pak], base: &Baseline, game: &dyn Game, deep: bool, scratch: &Path) -> Result<Vec<Finding>, String> {
    let mut paks = paks.to_vec();
    paks.sort_by(|a, b| a.name.cmp(&b.name));
    let (mut found, mut files, mut held, mut all) = (Vec::new(), Vec::new(), BTreeSet::new(), Vec::new());
    for p in &paks {
        let at = scratch.join(&p.name);
        std::fs::write(&at, p.bytes()).map_err(|e| format!("{}: {e}", at.display()))?;
        let parts: Vec<_> = if p.alone { vec![] } else { p.parts() }.into_iter().map(|(name, bytes)| (scratch.join(name), bytes)).collect();
        for (at, bytes) in &parts {
            std::fs::write(at, bytes).map_err(|e| format!("{}: {e}", at.display()))?;
        }
        let read = vpk::Vpk::open(&at).and_then(|v| ModFile::from_vpk(&v));
        parts.iter().map(|(at, _)| at).chain([&at]).for_each(|f| drop(std::fs::remove_file(f)));
        let read = read.map_err(|e| e.to_string())?;
        found.extend(lint::archive_findings(&p.name, &read));
        all.push((p.name.as_str(), read));
    }
    found.extend(lint::shared_paths(&all.iter().map(|(name, files)| (*name, files.as_slice())).collect::<Vec<_>>()).into_iter().map(|(_, f)| f));
    files.extend(all.into_iter().flat_map(|(_, files)| files).filter(|f| held.insert(f.path.clone())));
    let originals: HashMap<String, Vec<String>> = files
        .iter()
        .filter(|f| f.path.ends_with("_c") && base.contains(&f.path))
        .filter_map(|f| Some((f.path.clone(), lint::ref_targets(&resource::parse(&game.read(&f.path)?).ok()?))))
        .collect();
    let policy = grade::Policy::default();
    let names = paks.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
    found.extend(lint::lint_resources(&Input { vpk_name: names, files, base: Some(base), built_against: None, original_refs: &originals, game: Some(game), deep, fair_play: &policy.fair_play }));
    grade::compliance::set_severities(&mut found, &policy);
    Ok(found)
}

/// Each code with its worst severity, in code order.
pub fn codes(found: &[Finding]) -> Vec<(&'static str, &'static str)> {
    let all: BTreeSet<&'static str> = found.iter().map(|f| f.code).collect();
    let worst = |code: &str| {
        let has = |s: Severity| found.iter().any(|f| f.code == code && f.severity == s);
        if has(Severity::Error) { "error" } else if has(Severity::Warn) { "warn" } else { "info" }
    };
    all.into_iter().map(|c| (c, worst(c))).collect()
}
