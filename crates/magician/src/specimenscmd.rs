//! `magician specimens --mod RELEASE --out DIR`: working mods, each broken on purpose in every way it has room for, with
//! labels (`crates/specimens`). What the linter says of each goes beside the truth, and a fault it should have named and
//! did not is counted out loud.

use crate::{archive, cli::Stop};
use lint::Game;
use specimens::breaks::{self, Break};
use specimens::conflicts::{self, Download, Kind, Release};
use specimens::page::{self, Entry, Label, Said, Sighting};
use specimens::pak::{File, Pak};
use specimens::release::{self, Mod};
use specimens::zip::Member;
use specimens::{check, write, Group};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// A folder of our own that is gone when this is.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Scratch, String> {
        let at = std::env::temp_dir().join(format!("magician-specimens-{}", std::process::id()));
        std::fs::create_dir_all(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        Ok(Scratch(at))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The releases named: each a zip or a pak, or a folder of them. In order of name and version.
fn releases(from: &[String]) -> Result<Vec<PathBuf>, Stop> {
    let is = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("vpk"));
    let mut all = Vec::new();
    for f in from.iter().map(PathBuf::from) {
        if f.is_dir() {
            let dir = std::fs::read_dir(&f).map_err(|e| Stop::Usage(format!("{}: {e}", f.display())))?;
            all.extend(dir.flatten().map(|e| e.path()).filter(|p| is(p)));
        } else {
            all.push(f);
        }
    }
    if all.is_empty() {
        return Err(Stop::Usage("--mod holds no .zip or .vpk".into()));
    }
    all.sort_by_key(|p| (release::family(&stem(p)).to_string(), release::version(&stem(p)), p.clone()));
    if let Some(twice) = all.windows(2).find(|w| stem(&w[0]) == stem(&w[1])) {
        return Err(Stop::Usage(format!("{} and {} have the same name, and a case is known by the name of its release", twice[0].display(), twice[1].display())));
    }
    Ok(all)
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// One release: the whole download, and the pak in it that the game loads.
fn read_mod(release: &Path, scratch: &Path) -> Result<Mod, String> {
    let fail = |e: String| format!("{}: {e}", release.display());
    let whole = std::fs::read(release).map_err(|e| fail(e.to_string()))?;
    let sha256 = grade::sha256::hex(&whole);
    let mut zip = None;
    let members = if release.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
        vec![Member::new(&crate::name_for_json(release), whole)]
    } else {
        let files = archive::zip_files(&whole).map_err(fail)?;
        zip = Some(whole);
        files.into_iter().map(|(name, data)| Member::new(&name, data)).collect()
    };
    let base = |m: &Member| m.text().rsplit('/').next().unwrap_or_default().to_string();
    let paks: Vec<usize> = (0..members.len()).filter(|&i| crate::install::is_pak_name(&base(&members[i]))).collect();
    let at = match paks[..] {
        [one] => one,
        [] => return Err(fail("no pakNN_dir.vpk in it".into())),
        _ => return Err(fail("more than one pakNN_dir.vpk in it, and this takes a mod with one".into())),
    };
    let pak = scratch.join(base(&members[at]));
    std::fs::write(&pak, &members[at].data).map_err(|e| format!("{}: {e}", pak.display()))?;
    let files = vpk::Vpk::open(&pak).and_then(|v| lint::ModFile::from_vpk(&v));
    let _ = std::fs::remove_file(&pak);
    let files = files.map_err(|e| fail(e.to_string()))?;
    Ok(Mod { name: stem(release), sha256, zip, pak: base(&members[at]), at, members, files: files.into_iter().map(|f| File::new(&f.path, f.data)).collect() })
}

/// What every case is made with.
struct Set<'a> {
    base: &'a lint::Baseline,
    game: &'a crate::gamefiles::GameFiles,
    only: &'a [String],
    labels_only: bool,
    out: &'a Path,
    seen: &'a [Sighting],
}

/// What came of one release.
struct Done {
    entries: Vec<Entry>,
    missed: Vec<String>,
    release: Release,
}

impl Set<'_> {
    fn lint(&self, pak: &Pak, scratch: &Path) -> Result<Vec<lint::Finding>, String> {
        check::lint_paks(&[pak], self.base, self.game, false, scratch)
    }

    /// The breaks to do to a release: the newest of its mod gets them all, when nothing is wrong with it as it is.
    fn breaks(&self, m: &Mod, old: &[release::Old], newest: bool) -> Vec<Break> {
        let scripts = !m.programs().is_empty();
        let one = match (old.iter().any(|o| o.shows), scripts, old.is_empty()) {
            (true, true, _) => breaks::OUTDATED_WITH_SCRIPTS,
            (true, false, _) => breaks::OUTDATED,
            (false, true, _) => breaks::WITH_SCRIPTS,
            (false, false, false) => breaks::OLD_NAME,
            (false, false, true) if newest => return breaks::BREAKS.to_vec(),
            _ => breaks::BREAKS[0],
        };
        // the release itself, whichever of these it is
        vec![Break { make: breaks::BREAKS[0].make, ..one }]
    }

    /// Every case one release has a place for, written into the set.
    fn one_mod(&self, at: &Path, newest: bool, scratch: &Path) -> Result<Done, String> {
        let m = read_mod(at, scratch)?;
        let known = self.game.material_params().ok_or("no material parameters")?;
        let old = release::old_names(&m.files, known);
        let clean = self.lint(&m.untouched(), scratch)?;
        let mut had: std::collections::HashMap<_, usize> = std::collections::HashMap::new();
        for f in &clean {
            *had.entry((f.code, f.path.clone())).or_default() += 1;
        }
        let hero = m.hero(self.base);
        let (mut entries, mut missed, mut own, mut renumbered) = (vec![], vec![], Download::default(), None);
        // the outline's old name is a case of its own, which a release with only that wrong is like
        let like = (!old.is_empty() && old.iter().all(|o| o.was == breaks::OUTLINE_WAS)).then_some("old-outline-name");
        for b in self.breaks(&m, &old, newest) {
            let asked = self.only.is_empty() || self.only.iter().any(|o| o == b.id);
            if !asked && !matches!(b.id, "as-released" | "another-number") {
                continue;
            }
            let Some(mut made) = (b.make)(&m, self.base) else { continue };
            if b.id == "as-released" && !old.is_empty() {
                made.changed = format!("Nothing. This is a real release. {}.", release::say_old(&old));
                made.paths = old.iter().map(|o| o.path.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            }
            if b.id == "as-released" {
                made.paths.extend(m.programs());
            }
            let zip = made.download();
            let zip = (Download { file: format!("{}/{}/{}.zip", m.name, b.id, m.name), bytes: zip.len() as u64, sha256: grade::sha256::hex(&zip) }, zip);
            match b.id {
                "as-released" => own = zip.0.clone(),
                "another-number" => renumbered = made.pak.as_ref().map(|p| (zip.0.clone(), p.name.clone())),
                _ => {}
            }
            if !asked {
                continue;
            }
            let said = match &made.pak {
                Some(_) if b.id == "as-released" => Said { new: check::codes(&clean), unread: None },
                Some(p) if matches!(b.group, Group::Broken | Group::Harmless) => match self.lint(p, scratch) {
                    Ok(found) => {
                        let mut left = had.clone();
                        let fresh: Vec<_> = found
                            .into_iter()
                            .filter(|f| match left.get_mut(&(f.code, f.path.clone())) {
                                Some(n) if *n > 0 => {
                                    *n -= 1;
                                    false
                                }
                                _ => true,
                            })
                            .collect();
                        Said { new: check::codes(&fresh), unread: None }
                    }
                    Err(e) => Said { new: vec![], unread: Some(e) },
                },
                _ => Said { new: vec![], unread: None },
            };
            if !said.agrees(&b) {
                missed.push(format!("{}/{}: {} was expected of the linter", m.name, b.id, b.code.unwrap_or("")));
            }
            let pak_sha256 = made.pak.as_ref().map(|p| grade::sha256::hex(&p.bytes()));
            let is = b.on(&m, self.base);
            let known = page::evidence(&m, &is, pak_sha256.as_deref(), self.seen, like.filter(|_| old.iter().any(|o| o.shows)));
            let label = Label { of: &m, is: &is, made: &made, zip: zip.0, pak_sha256, build: &self.base.build, said: &said, known };
            let mut files = vec![(format!("{}/case.json", label.id()), label.json().into_bytes()), (format!("{}/README.md", label.id()), label.page().into_bytes())];
            if let (Some(p), breaks::Out::Case) = (&made.pak, made.comes_out(&m, &is)) {
                files.push((format!("{}/files.json", label.id()), page::files_json(&label.id(), &p.files).into_bytes()));
            }
            if !self.labels_only {
                files.push((label.zip.file.clone(), zip.1));
            }
            write::add(self.out, &files)?;
            entries.push(label.entry(hero.clone()));
        }
        write::add(self.out, &[(format!("{}/files.json", m.name), page::files_json(&m.name, &m.files).into_bytes())])?;
        let outdated = old.iter().any(|o| o.shows);
        Ok(Done { entries, missed, release: Release::of(&m, self.base, &|p| self.game.read(p), outdated, own, renumbered) })
    }

    /// Two downloads at once. A pair whose second pak needs another number than its own gets a copy of that one, renamed.
    fn conflict(&self, c: &conflicts::Conflict, all: &[Release], paths: &[PathBuf], scratch: &Path) -> Result<Entry, String> {
        let mut own = None;
        if let Some(number) = c.number.as_ref().filter(|_| c.kind != Kind::Twice) {
            let m = read_mod(&paths[c.b], scratch)?;
            let name = format!("{}{number}", m.beside_pak());
            let zip = specimens::zip::bytes(&m.download(vec![Member::new(&name, m.members[m.at].data.clone())]));
            let d = Download { file: format!("{}/{}.zip", c.id(all), m.name), bytes: zip.len() as u64, sha256: grade::sha256::hex(&zip) };
            if !self.labels_only {
                write::add(self.out, &[(d.file.clone(), zip)])?;
            }
            own = Some((d, m.pak));
        }
        let (json, text, entry) = page::conflict(c, all, own);
        write::add(self.out, &[(format!("{}/case.json", entry.id), json.into_bytes()), (format!("{}/README.md", entry.id), text.into_bytes())])?;
        Ok(entry)
    }
}

/// `work` for each of `n`, a few at a time (each holds a mod in memory several times over), with what came of them in
/// order. The first that fails stops the rest.
fn each<T: Send>(n: usize, work: &(dyn Fn(usize, usize) -> Result<T, String> + Sync)) -> Result<Vec<T>, String> {
    let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 6)).min(n);
    let (next, failed) = (std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicBool::new(false));
    let hand = |worker: usize| {
        let mut mine = Vec::new();
        while !failed.load(std::sync::atomic::Ordering::Relaxed) {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if i >= n {
                break;
            }
            mine.push((i, work(i, worker).inspect_err(|_| failed.store(true, std::sync::atomic::Ordering::Relaxed))?));
        }
        Ok(mine)
    };
    let mut done: Vec<(usize, T)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..workers).map(|w| s.spawn({ let hand = &hand; move || hand(w) })).collect();
        hands.into_iter().map(|h| h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))).collect::<Result<Vec<_>, String>>()
    })?
    .into_iter()
    .flatten()
    .collect();
    done.sort_by_key(|(i, _)| *i);
    Ok(done.into_iter().map(|(_, t)| t).collect())
}

pub(crate) fn cmd_specimens(args: &[String]) -> Result<ExitCode, Stop> {
    let out = crate::flag(args, "--out").map(PathBuf::from).ok_or_else(|| Stop::Usage("specimens --out DIR: name the folder to write into".into()))?;
    let from = crate::flags(args, "--mod");
    if from.is_empty() {
        return Err(Stop::Usage("specimens --mod RELEASE --out DIR: name a mod to make them from (a .zip, a .vpk or a folder of them)".into()));
    }
    let has = |f: &str| args.iter().any(|a| a == f);
    write::may_write(&out, has("--replace")).map_err(Stop::Refused)?;
    let read = |name: &str| crate::flag(args, name).map(|f| std::fs::read_to_string(&f).map_err(|e| Stop::Usage(format!("{name} {f}: {e}")))).transpose();
    let seen = page::sightings(&read("--seen")?.unwrap_or_default()).map_err(|e| Stop::Usage(format!("--seen: {e}")))?;
    let verify = read("--verify")?;
    let only = crate::flags(args, "--only");
    if let Some(o) = only.iter().find(|o| *o != "conflicts" && !breaks::BREAKS.iter().any(|b| b.id == o.as_str())) {
        return Err(Stop::Usage(format!("--only {o}: there is no such case; there are {}", breaks::BREAKS.iter().map(|b| b.id).chain(["conflicts"]).collect::<Vec<_>>().join(", "))));
    }
    let paths = releases(&from)?;
    let base = crate::load_base(args)?;
    let game = crate::game_files(args, &base.build)?;
    // without these a mod that an update broke would be labelled as one that works
    if game.material_params().is_none() || game.particle_classes.is_none() || game.effect_files.is_none() {
        return Err(Stop::Refused("the game's own materials and particle effects could not be read, and the labels would be wrong without them".into()));
    }
    let scratch = Scratch::new()?;
    write::clear(&out).map_err(Stop::Refused)?;
    let set = Set { base: &base, game: &game, only: &only, labels_only: has("--labels"), out: &out, seen: &seen };
    let newest = release::newest(&paths.iter().map(|p| stem(p)).collect::<Vec<_>>());
    // a folder for each worker, so that two paks of one name never meet
    let hand = |worker: usize| {
        let own = scratch.0.join(worker.to_string());
        std::fs::create_dir_all(&own).map_err(|e| format!("{}: {e}", own.display())).map(|()| own)
    };
    let done = each(paths.len(), &|i, worker| {
        let d = set.one_mod(&paths[i], newest[i], &hand(worker)?)?;
        say!("{}: {}", d.release.name, d.entries.len());
        Ok(d)
    })
    .map_err(Stop::Refused)?;
    let (mut entries, mut missed, mut all) = (vec![], vec![], vec![]);
    for d in done {
        entries.extend(d.entries);
        missed.extend(d.missed);
        all.push(d.release);
    }
    if only.is_empty() || only.iter().any(|o| o == "conflicts") {
        let newest: Vec<usize> = (0..all.len()).filter(|&i| newest[i] && !all[i].outdated).collect();
        let pairs = conflicts::conflicts(&all, &newest);
        entries.extend(each(pairs.len(), &|i, worker| set.conflict(&pairs[i], &all, &paths, &hand(worker)?)).map_err(Stop::Refused)?);
    }
    let updates = conflicts::updates(&all);
    let index = page::index_json(&base.build, &entries, &updates, &all);
    let texts = [("index.json", index.clone()), ("CASES.md", page::cases(&base.build, &entries, &updates, &all)), ("SCHEMA.md", page::schema()), ("score.py", specimens::label::score_py())];
    write::add(&out, &texts.map(|(name, t)| (name.to_string(), t.into_bytes())))?;
    missed.iter().for_each(|m| say!("missed  {m}"));
    say!("{} cases from {} releases on build {}, {} missed by the linter -> {}", entries.len(), all.len(), base.build, missed.len(), out.display());
    let differ = verify.map(|old| write::differences(&old, &index)).unwrap_or_default();
    differ.iter().for_each(|d| say!("differs  {d}"));
    Ok(if missed.is_empty() && differ.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) })
}
