//! The effective resource view of mounted add-on archives. Lower numbered slots win.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lint::ModFile;

pub struct Archive {
    pub path: PathBuf,
    pub name: String,
    pub len: usize,
    pub diagnostics: Vec<lint::Finding>,
}

pub struct View {
    pub archives: Vec<Archive>,
    pub files: Vec<ModFile>,
    pub providers: BTreeMap<String, usize>,
    pub shadowed: Vec<String>,
}

/// What the game can load from the add-on mount, including files another installer put there.
pub fn mounted_paks(dir: &Path) -> Result<Vec<PathBuf>, String> {
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            let mut paths = Vec::new();
            for entry in entries {
                let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
                if slot(&path) < 100 && path.is_file() { paths.push(path); }
            }
            paths.sort();
            Ok(paths)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}

/// A pak the game loads as a mod: its path under `addons/`, with forward slashes, and where it is.
pub type Mounted = (String, PathBuf);

/// Every pak the game loads as a mod, in the order it looks: `addons/` and the folders in it that `gameinfo.gi` mounts
/// (a mod manager's profile is one). An update resets that file and mounts none of them, so then it is what was there
/// to be mounted: `addons/` and each folder in it that holds a pak. The second value is the mounts the file names.
pub fn addon_paks(citadel: &Path, gameinfo: &str) -> Result<(Vec<Mounted>, Vec<String>), String> {
    let mut mounts: Vec<String> = Vec::new();
    for (k, v) in super::gameinfo::search_paths(gameinfo) {
        let v = v.replace('\\', "/").trim_end_matches('/').to_string();
        let low = v.to_ascii_lowercase();
        let new = !mounts.iter().any(|m| m.eq_ignore_ascii_case(&v));
        if k.eq_ignore_ascii_case("Game") && (low == "citadel/addons" || low.starts_with("citadel/addons/")) && !low.split('/').any(|p| p == "..") && new {
            mounts.push(v);
        }
    }
    let addons = citadel.join("addons");
    let folders: Vec<String> = if mounts.is_empty() {
        let mut inside: Vec<String> = std::fs::read_dir(&addons).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        inside.sort();
        std::iter::once(String::new()).chain(inside).collect()
    } else {
        mounts.iter().map(|m| m["citadel/addons".len()..].trim_start_matches('/').to_string()).collect()
    };
    let mut out = Vec::new();
    for f in folders {
        let mut paks = mounted_paks(&if f.is_empty() { addons.clone() } else { addons.join(super::build::native(&f)) })?;
        paks.sort_by_key(|p| slot(p));
        out.extend(paks.into_iter().map(|p| (if f.is_empty() { super::name_for_json(&p) } else { format!("{f}/{}", super::name_for_json(&p)) }, p)));
    }
    Ok((out, mounts))
}

/// Digest the winning bytes reachable from the project's resources. Unrelated mounts contribute nothing.
/// The build binds stock bytes. Add-on overrides contribute exact contents, even when a stock file was expected.
pub fn effective_digest(roots: &[PathBuf], overlays: &[PathBuf]) -> Result<String, String> {
    effective_digest_with(roots, overlays, None, &|_| Vec::new())
}

pub fn effective_digest_with(roots: &[PathBuf], overlays: &[PathBuf], anchor: Option<String>, stock_refs: &dyn Fn(&str) -> Vec<String>) -> Result<String, String> {
    let root_view = View::open(roots)?;
    let working = root_view.providers.keys().cloned().chain(anchor).collect();
    let combined = if roots == overlays { root_view } else { View::open(overlays)? };
    Ok(hash_reachable(&combined, working, stock_refs))
}

fn hash_reachable(view: &View, mut pending: BTreeSet<String>, stock_refs: &dyn Fn(&str) -> Vec<String>) -> String {
    let by_path: BTreeMap<_, _> = view.files.iter().map(|f| (f.path.as_str(), &f.data)).collect();
    let mut seen = BTreeMap::new();
    while let Some(path) = pending.pop_first() {
        if seen.contains_key(&path) { continue; }
        let sha = by_path.get(path.as_str()).map(|data| {
            if let Ok(r) = resource::parse(data) { pending.extend(lint::ref_targets(&r)); }
            grade::sha256::hex(data)
        });
        if sha.is_none() { pending.extend(stock_refs(&path)); }
        seen.insert(path, sha);
    }
    let mut digest = grade::sha256::Sha256::new();
    digest.update(b"magician.effective/2\0");
    for (path, sha) in seen {
        digest.update(&(path.len() as u64).to_le_bytes());
        digest.update(path.as_bytes());
        digest.update(sha.as_deref().unwrap_or("stock").as_bytes());
    }
    digest.hex()
}

pub fn slot(path: &Path) -> u32 {
    let name = super::name_for_json(path).to_ascii_lowercase();
    if super::install::is_pak_name(&name) { name[3..5].parse().unwrap_or(100) } else { 100 }
}

impl View {
    pub fn open(paks: &[PathBuf]) -> Result<Self, String> {
        let (view, unread) = Self::open_report(paks);
        if let Some((_, error)) = unread.into_iter().next() { return Err(error); }
        Ok(view)
    }

    /// The paks as they come: an earlier one wins, whatever its name says.
    pub fn open_in_order(paks: &[PathBuf]) -> Result<Self, String> {
        let (view, unread) = Self::report(paks.to_vec());
        if let Some((_, error)) = unread.into_iter().next() { return Err(error); }
        Ok(view)
    }

    /// The same, and what doesn't read beside it.
    pub fn open_report_in_order(paks: &[PathBuf]) -> (Self, Vec<(PathBuf, String)>) {
        Self::report(paks.to_vec())
    }

    pub fn open_report(paks: &[PathBuf]) -> (Self, Vec<(PathBuf, String)>) {
        let mut ordered = paks.to_vec();
        ordered.sort_by_key(|path| slot(path));
        Self::report(ordered)
    }

    fn report(ordered: Vec<PathBuf>) -> (Self, Vec<(PathBuf, String)>) {
        let mut view = Self { archives: Vec::new(), files: Vec::new(), providers: BTreeMap::new(), shadowed: Vec::new() };
        let mut unread = Vec::new();
        let mut read = Vec::new();
        for path in ordered {
            // an empty pak is nothing to have an opinion of: it read as one that breaks no rule
            let some = |files: Vec<ModFile>| if files.is_empty() { Err(format!("{}: an empty pak, with no file in it", path.display())) } else { Ok(files) };
            match super::open(&path).and_then(|pak| ModFile::from_vpk(&pak).map_err(|e| format!("{}: {e}", path.display()))).and_then(some) {
                Ok(files) => read.push((super::name_for_json(&path), path, files)),
                Err(e) => unread.push((path, e)),
            }
        }
        let shared = lint::shared_paths(&read.iter().map(|(name, _, files)| (name.as_str(), files.as_slice())).collect::<Vec<_>>());
        for (name, path, files) in read {
            let new = view.archives.len();
            let len = files.len();
            let mut diagnostics = lint::archive_findings(&name, &files);
            diagnostics.extend(shared.iter().filter(|(at, _)| *at == new).map(|(_, f)| f.clone()));
            for f in files {
                match view.providers.entry(f.path.clone()) {
                    std::collections::btree_map::Entry::Occupied(winner) => {
                        // a pak that lists a path twice loses to itself, before it is among the archives (M192)
                        let wins = view.archives.get(*winner.get()).map_or(name.as_str(), |a| a.name.as_str());
                        view.shadowed.push(format!("{} ({wins} wins over {name})", f.path));
                    }
                    std::collections::btree_map::Entry::Vacant(provider) => {
                        provider.insert(new);
                        view.files.push(f);
                    }
                }
            }
            view.archives.push(Archive { path, name, len, diagnostics });
        }
        (view, unread)
    }

    pub fn into_groups(mut self) -> (Vec<Archive>, Vec<Vec<ModFile>>, BTreeMap<String, usize>) {
        let mut groups = vec![Vec::new(); self.archives.len()];
        for file in self.files.drain(..) { groups[self.providers[&file.path]].push(file); }
        (self.archives, groups, self.providers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A v2 pak with `path` listed twice, which `vpk::write` refuses to make.
    fn listed_twice() -> Vec<u8> {
        let one = vpk::to_bytes(&[("panorama/styles/a.vcss_c".into(), b"one".to_vec()), ("panorama/styles/b.vcss_c".into(), b"one".to_vec())]).unwrap();
        let at = one.windows(2).position(|w| w == b"b\0").unwrap();
        let mut two = one;
        two[at] = b'a';
        two
    }

    #[test]
    fn a_path_a_pak_lists_twice_is_a_finding_not_a_crash() {
        let root = std::env::temp_dir().join(format!("magician-resource-twice-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let pak = root.join("pak10_dir.vpk");
        std::fs::write(&pak, listed_twice()).unwrap();
        let (archives, groups, _) = View::open(std::slice::from_ref(&pak)).unwrap().into_groups();
        assert_eq!(groups[0].len(), 1);
        assert!(archives[0].diagnostics.iter().any(|f| f.code == "M192"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn effective_identity_follows_winners_and_ignores_unrelated_mounts() {
        let root = std::env::temp_dir().join(format!("magician-resource-order-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let stock = "panorama/styles/stock.vcss_c".to_string();
        let (first, second, extra) = (root.join("pak10_dir.vpk"), root.join("pak20_dir.vpk"), root.join("pak30_dir.vpk"));
        vpk::write(&first, &[(stock.clone(), b"one".to_vec())]).unwrap();
        vpk::write(&second, &[(stock.clone(), b"two".to_vec())]).unwrap();
        vpk::write(&extra, &[("panorama/styles/unrelated.vcss_c".into(), b"three".to_vec())]).unwrap();
        let roots = [second.clone(), first.clone()];
        let view = View::open(&roots).unwrap();
        assert_eq!(view.files[0].data, b"one");
        assert_eq!(view.shadowed, ["panorama/styles/stock.vcss_c (pak10_dir.vpk wins over pak20_dir.vpk)"]);
        let a = effective_digest(&roots, &roots).unwrap();
        assert_eq!(effective_digest(&roots, &[first.clone(), second.clone(), extra]).unwrap(), a);
        vpk::write(&first, &[(stock.clone(), b"two".to_vec())]).unwrap();
        vpk::write(&second, &[(stock, b"one".to_vec())]).unwrap();
        assert_ne!(effective_digest(&roots, &roots).unwrap(), a);
        let _ = std::fs::remove_dir_all(root);
    }
}
