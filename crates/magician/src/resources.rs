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

/// What the game loads for a mod, among everything mounted.
#[derive(Debug, Clone, Default)]
pub struct Effective {
    /// The digest of the winning bytes reachable from the mod's resources. Unrelated mounts contribute nothing. The
    /// build binds stock bytes; add-on overrides contribute exact contents, even when a stock file was expected.
    pub digest: String,
    /// The other paks with a file in what the mod loads, in the order they are mounted.
    pub others: Vec<Other>,
}

/// Another mod's pak with files in what a mod loads.
#[derive(Debug, Clone, PartialEq)]
pub struct Other {
    pub pak: PathBuf,
    /// The mod's own files it wins with other bytes.
    pub wins: Vec<String>,
    /// Files it holds that the mod's files, or the game's own on the way from them, name.
    pub gives: Vec<String>,
}

pub fn effective(roots: &[PathBuf], overlays: &[PathBuf], anchor: Option<String>, stock_refs: &dyn Fn(&str) -> Vec<String>) -> Result<Effective, String> {
    let root_view = View::open(roots)?;
    let working: BTreeSet<String> = root_view.providers.keys().cloned().chain(anchor).collect();
    if roots == overlays {
        return Ok(Effective { digest: hash_reachable(&root_view, working, &|_| true, stock_refs).0, others: Vec::new() });
    }
    let combined = View::open(overlays)?;
    let ours: Vec<bool> = combined.archives.iter().map(|a| roots.contains(&a.path)).collect();
    let (digest, named) = hash_reachable(&combined, working, &|path| combined.providers.get(path).is_none_or(|&a| ours[a]), stock_refs);
    let mut others: Vec<Other> = combined.archives.iter().map(|a| Other { pak: a.path.clone(), wins: Vec::new(), gives: Vec::new() }).collect();
    let bytes = |view: &View, path: &str| view.files.iter().find(|f| f.path == path).map(|f| grade::sha256::hex(&f.data));
    for path in named {
        let Some(&at) = combined.providers.get(&path).filter(|&&a| !ours[a]) else { continue };
        if !root_view.providers.contains_key(&path) {
            others[at].gives.push(path);
        } else if bytes(&root_view, &path) != bytes(&combined, &path) {
            others[at].wins.push(path);
        }
    }
    others.retain(|o| !o.wins.is_empty() || !o.gives.is_empty());
    Ok(Effective { digest, others })
}

/// The digest of everything reachable from `pending`, and the paths named by it, by a file `counts` says is the mod's
/// own or by the game's: another mod's file named only by that mod's own is left out.
fn hash_reachable(view: &View, mut pending: BTreeSet<String>, counts: &dyn Fn(&str) -> bool, stock_refs: &dyn Fn(&str) -> Vec<String>) -> (String, BTreeSet<String>) {
    let by_path: BTreeMap<_, _> = view.files.iter().map(|f| (f.path.as_str(), &f.data)).collect();
    let mut seen = BTreeMap::new();
    let mut named = pending.clone();
    while let Some(path) = pending.pop_first() {
        if seen.contains_key(&path) { continue; }
        let (sha, refs) = match by_path.get(path.as_str()) {
            Some(data) => (Some(grade::sha256::hex(data)), resource::parse(data).map(|r| lint::ref_targets(&r).into_iter().collect::<Vec<_>>()).unwrap_or_default()),
            None => (None, stock_refs(&path)),
        };
        if counts(&path) { named.extend(refs.iter().cloned()); }
        pending.extend(refs);
        seen.insert(path, sha);
    }
    let mut digest = grade::sha256::Sha256::new();
    digest.update(b"magician.effective/2\0");
    for (path, sha) in seen {
        digest.update(&(path.len() as u64).to_le_bytes());
        digest.update(path.as_bytes());
        digest.update(sha.as_deref().unwrap_or("stock").as_bytes());
    }
    (digest.hex(), named)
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

    /// The paks as they come, an earlier one winning whatever its name says, and what doesn't read beside them.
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
        let of = |roots: &[PathBuf], mounted: &[PathBuf]| effective(roots, mounted, None, &|_| Vec::new()).unwrap();
        let a = of(&roots, &roots).digest;
        let beside = of(&roots, &[first.clone(), second.clone(), extra]);
        assert_eq!((beside.digest, beside.others), (a.clone(), vec![]));
        vpk::write(&first, &[(stock.clone(), b"two".to_vec())]).unwrap();
        vpk::write(&second, &[(stock, b"one".to_vec())]).unwrap();
        assert_ne!(of(&roots, &roots).digest, a);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn another_mods_pak_is_named_with_the_files_it_wins_and_gives() {
        let root = std::env::temp_dir().join(format!("magician-resource-others-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let paks: Vec<PathBuf> = [5, 7, 10, 20].iter().map(|n| root.join(format!("pak{n:02}_dir.vpk"))).collect();
        let file = |name: &str, bytes: &[u8]| (format!("panorama/styles/{name}.vcss_c"), bytes.to_vec());
        // ours is pak10, which names a game file; pak05 holds that one and one of ours, pak07 the same bytes as ours
        let ours = [file("a", b"ours"), file("b", b"ours")];
        vpk::write(&paks[0], &[file("a", b"theirs"), file("game", b"theirs"), file("own", b"theirs")]).unwrap();
        vpk::write(&paks[1], &[file("b", b"ours")]).unwrap();
        vpk::write(&paks[2], &ours).unwrap();
        vpk::write(&paks[3], &[file("a", b"later"), file("elsewhere", b"later")]).unwrap();
        let refs = |p: &str| if p == "panorama/styles/start.vcss_c" { vec!["panorama/styles/game.vcss_c".to_string()] } else { vec![] };
        let e = effective(&paks[2..3], &paks, Some("panorama/styles/start.vcss_c".into()), &refs).unwrap();
        assert_eq!(e.others, [Other { pak: paks[0].clone(), wins: vec!["panorama/styles/a.vcss_c".into()], gives: vec!["panorama/styles/game.vcss_c".into()] }]);
        assert_ne!(e.digest, effective(&paks[2..3], &paks[2..3], Some("panorama/styles/start.vcss_c".into()), &refs).unwrap().digest);
        let _ = std::fs::remove_dir_all(root);
    }
}
