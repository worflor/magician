//! A hero's footprint: every game file that makes up that hero's look, sound and feel, discovered
//! from the game's own data rather than a hand-kept list.
//!
//! Roots come from the hero's block in `scripts/heroes.vdata` (model, sound-event files, panorama
//! art, UI scene maps, ability slots) and each ability's block in `scripts/abilities.vdata`
//! (particles, sound events, HUD icon). From the model, the compiled dependency tables (RERL) are
//! walked to reach materials, textures, skeleton, anim graphs and clips. Sound-event files keep their
//! `.vsnd` references inside the KV3 data block, so they're read from the decompiled text.
//!
//! Paths in the hero and ability data establish use even when their filenames are generic.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};

pub const ATTRIBUTION_REV: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cat {
    Model,
    Materials,
    /// Must never be shipped: replacing it breaks the hero on the next update.
    Skeleton,
    /// Must never be shipped (AnimGraph2 isn't editable; the hero's own graph has to load).
    AnimGraph,
    /// Gameplay-script data (vdata): must never be shipped.
    Data,
    Animation,
    AbilityVfx,
    Sound,
    Voice,
    UiArt,
    Scene,
}

impl Cat {
    pub fn label(self) -> &'static str {
        match self {
            Cat::Model => "model",
            Cat::Materials => "materials",
            Cat::Skeleton => "skeleton",
            Cat::AnimGraph => "anim graph",
            Cat::Data => "game data",
            Cat::Animation => "animation",
            Cat::AbilityVfx => "ability vfx",
            Cat::Sound => "sound",
            Cat::Voice => "voice",
            Cat::UiArt => "ui art",
            Cat::Scene => "scene",
        }
    }
    pub fn protected(self) -> bool {
        matches!(self, Cat::Skeleton | Cat::AnimGraph | Cat::Data)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item {
    pub cat: Cat,
    /// What the item belongs to: an ability key, "weapon", "core", "movement", "ui", ...
    pub group: String,
    /// Compiled path as a mod would ship it (or a map VPK path for scenes).
    pub path: String,
}

#[derive(Debug, Default)]
pub struct Footprint {
    pub hero_key: String,
    pub display: String,
    pub tokens: Vec<String>,
    pub abilities: Vec<(String, String)>, // (slot, ability key)
    pub items: Vec<Item>,
    /// The hero's name logos (`panorama/images/heroes/hero_names/...`), whatever their tokens: a new one is a rename.
    pub name_art: Vec<String>,
    /// The hero's own model, compiled path, as heroes.vdata names it. The "core" group holds more models than this
    /// one (an effect model the hero's own materials pull in, a sword it always carries), so it is kept by itself.
    pub model: String,
    /// One predecessor per resource for the hero, from the build's reference index.
    pub attribution: BTreeMap<String, String>,
}

impl Footprint {
    /// The hero's own model: the one heroes.vdata names, else (a footprint put together by hand) the first core model.
    pub fn hero_model(&self) -> Option<&str> {
        if !self.model.is_empty() {
            return Some(&self.model);
        }
        self.by_cat(Cat::Model).find(|i| i.group == "core").map(|i| i.path.as_str())
    }
    pub fn by_cat(&self, c: Cat) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.cat == c)
    }
    pub fn cat_of(&self, path: &str) -> Option<Cat> {
        self.items.iter().find(|i| i.path == path).map(|i| i.cat)
    }
}

/// All "..." contents in a text block.
pub fn quoted(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find('"') {
        let after = &rest[a + 1..];
        match after.find('"') {
            Some(b) => {
                out.push(after[..b].to_string());
                rest = &after[b + 1..];
            }
            None => break,
        }
    }
    out
}

/// The block of a top-level key in a decompiled vdata/KV3 file (`\t<key> =` up to the next
/// top-level key).
pub fn top_level_block<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let start = text.find(&format!("\n\t{key} ="))? + 1;
    Some(block_at(text, start, key))
}

/// The block whose key line, `\t<key> =`, starts at `start`.
fn block_at<'a>(text: &'a str, start: usize, key: &str) -> &'a str {
    let head = key.len() + "\t =".len();
    let body = &text[start + head..];
    let mut end = body.len();
    let mut off = 0;
    for line in body.split_inclusive('\n') {
        if off > 0 && line.starts_with('\t') && !line.starts_with("\t\t") && !line.starts_with("\t}") && line.contains(" =") {
            end = off;
            break;
        }
        off += line.len();
    }
    &text[start..start + head + end]
}

/// Every top-level key of a decompiled vdata/KV3 file and where its block starts, found in one read of the text: for a
/// caller with thousands of names to look up in a file of many megabytes. Answers as `top_level_block` does.
struct Blocks<'a> {
    text: &'a str,
    starts: HashMap<&'a str, usize>,
}

impl<'a> Blocks<'a> {
    fn new(text: &'a str) -> Self {
        let mut starts = HashMap::new();
        for (i, _) in text.match_indices("\n\t") {
            let line = text[i + 2..].split('\n').next().unwrap_or_default();
            if let Some(end) = line.find(" =") {
                starts.entry(&line[..end]).or_insert(i + 1);
            }
        }
        Blocks { text, starts }
    }

    fn start(&self, key: &str) -> Option<usize> {
        // a name with these in it is no key of a line, and is looked for as it stands
        if key.contains(" =") || key.contains('\n') {
            return self.text.find(&format!("\n\t{key} =")).map(|i| i + 1);
        }
        self.starts.get(key).copied()
    }

    fn has(&self, key: &str) -> bool {
        self.start(key).is_some()
    }

    fn get(&self, key: &str) -> Option<&'a str> {
        self.start(key).map(|s| block_at(self.text, s, key))
    }
}

/// Whole-word token match: `lash` matches `lash_flog`, `heroes_wip/lash/` and `lash_v2`, but not
/// `muzzleflashx`, `splash` or `slash`. Letters on either side break the match; digits, `_`, `/`,
/// `.` and `-` don't.
pub fn has_token(path: &str, token: &str) -> bool {
    token_pos(path, token).is_some()
}

/// Where a token first stands in a path as a whole word.
pub fn token_pos(path: &str, token: &str) -> Option<usize> {
    let p = path.as_bytes();
    let step = token.chars().next()?.len_utf8();
    let mut from = 0;
    while let Some(i) = path[from..].find(token) {
        let a = from + i;
        let b = a + token.len();
        let before_ok = a == 0 || !p[a - 1].is_ascii_alphabetic();
        let after_ok = b >= p.len() || !p[b].is_ascii_alphabetic();
        if before_ok && after_ok {
            return Some(a);
        }
        from = a + step;
    }
    None
}

/// Map a source path to the compiled path Deadlock looks up.
/// Panorama art gets its extension folded into the name: `x.psd` → `x_psd.vtex_c`, `x.svg` → `x.vsvg_c`.
pub fn compiled(src: &str) -> String {
    let s = src.trim_start_matches("file://{images}/");
    let s = if src.starts_with("file://{images}/") { format!("panorama/images/{s}") } else { s.to_string() };
    let lower = s.to_ascii_lowercase();
    for ext in ["psd", "png", "tga", "jpg"] {
        if let Some(stem) = lower.strip_suffix(&format!(".{ext}")) {
            return format!("{stem}_{ext}.vtex_c");
        }
    }
    if let Some(stem) = lower.strip_suffix(".svg") {
        return format!("{stem}.vsvg_c");
    }
    if lower.ends_with("_c") { lower } else { format!("{lower}_c") }
}

pub struct Sources {
    pub game: PathBuf,
    pub decompiled: PathBuf,
    pub vrf_cli: PathBuf,
}

impl Sources {
    fn vpk(&self) -> PathBuf {
        self.game.join("citadel").join("pak01_dir.vpk")
    }
    /// The text of one of the game's data files, kept per build: Magician's own reading of it, and Source 2 Viewer's
    /// for a file that reader can't take.
    pub fn text(&self, compiled_path: &str) -> Result<String, String> {
        let src = compiled_path.trim_end_matches("_c");
        let out = self.decompiled.join(src.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !out.exists() {
            // Two grades at once (two pipelines, or tests in parallel) may want the same file: each writes in a folder
            // of its own, and the file is renamed into the cache, whole, by whichever finishes first.
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::path::absolute(&self.decompiled).unwrap_or_else(|_| self.decompiled.clone()).join(format!(".decompiling-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let made = dir.join(src.replace('/', std::path::MAIN_SEPARATOR_STR));
            let ready = match self.own_text(compiled_path) {
                Some(text) => std::fs::create_dir_all(made.parent().unwrap_or(&dir)).and_then(|()| std::fs::write(&made, text)).map_err(|e| format!("{}: {e}", made.display())),
                None => self.viewer_text(compiled_path, &dir),
            };
            let moved = ready.is_ok() && made.is_file() && {
                if let Some(parent) = out.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::rename(&made, &out).is_ok() || out.is_file()
            };
            let _ = std::fs::remove_dir_all(&dir);
            ready?;
            if !moved {
                return Err(format!("could not decompile {compiled_path}"));
            }
        }
        std::fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display()))
    }

    fn own_text(&self, compiled_path: &str) -> Option<String> {
        let pak = vpk::Vpk::open(self.vpk()).ok()?;
        let data = pak.read(pak.find(compiled_path)?).ok()?;
        Some(resource::kv3_block(&data, b"DATA")?.ok()?.to_text())
    }

    /// Source 2 Viewer's decompile of one file into `dir`.
    fn viewer_text(&self, compiled_path: &str, dir: &Path) -> Result<(), String> {
        let abs = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let cli = if self.vrf_cli.components().count() > 1 { abs(&self.vrf_cli) } else { self.vrf_cli.clone() };
        // It writes exceptions.txt into its working folder when a decompile fails: that is the reference folder's
        // business, never the folder the user ran Magician from. Every path it is given is absolute.
        let status = std::process::Command::new(&cli)
            .current_dir(dir)
            .args(["-i"]).arg(abs(&self.vpk()))
            .args(["-f", compiled_path, "-d", "-o"]).arg(dir)
            .arg("--quiet")
            // it still says "--- Wrote 1 files" on stdout, which is the caller's: one JSON document under --json
            .stdout(std::process::Stdio::null())
            .status()
            .map_err(|e| {
                // A bare name that no PATH folder holds can come back as "permission denied" (an unreadable folder
                // on PATH, as Windows' own folders are under WSL): say it is missing, which is what it is.
                let bare = self.vrf_cli.components().count() <= 1;
                let found = bare && std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(&self.vrf_cli).is_file() || d.join(format!("{}.exe", self.vrf_cli.display())).is_file()));
                if bare && !found {
                    format!("{compiled_path} needs Source 2 Viewer's CLI: install it and set MAGICIAN_VRF (or `vrf =` in the config file) to it")
                } else {
                    format!("running {}: {e}", self.vrf_cli.display())
                }
            })?;
        if status.success() { Ok(()) } else { Err(format!("could not decompile {compiled_path}")) }
    }
}

/// Resolve "lash", "hero_lash", or a display name ("Sinclair") to a heroes.vdata key.
pub fn resolve_hero(heroes: &str, localization: &str, arg: &str) -> Option<(String, String)> {
    let a = arg.to_ascii_lowercase();
    let mut names: HashMap<String, String> = HashMap::new();
    for line in localization.lines() {
        let q = quoted(line);
        if q.len() >= 2 {
            if let Some(k) = q[0].strip_suffix(":n") {
                names.entry(k.to_string()).or_insert_with(|| q[1].clone());
            }
        }
    }
    let key = if heroes.contains(&format!("\n\t{a} =")) {
        a.clone()
    } else if heroes.contains(&format!("\n\thero_{a} =")) {
        format!("hero_{a}")
    } else {
        names.iter().find(|(k, v)| v.to_ascii_lowercase() == a && heroes.contains(&format!("\n\t{k} =")))?.0.clone()
    };
    let display = names.get(&key).cloned().unwrap_or_else(|| key.trim_start_matches("hero_").to_string());
    Some((key, display))
}

/// Whether a string of the hero's own heroes.vdata block is UI art of the hero's. The block names its card, portrait
/// and icon images, and they are its own whatever they are called: Lady Geist's are `spectre_card`, `spectre_sm`,
/// which no token of hero_ghost or geist.vmdl matches. Other images (shared ones) need a token.
fn hero_block_art(s: &str, owned: bool) -> bool {
    s.starts_with("file://{images}/") && (owned || s.starts_with("file://{images}/heroes/"))
}

pub fn build(src: &Sources, arg: &str) -> Result<Footprint, String> {
    let heroes = src.text("scripts/heroes.vdata_c")?;
    let abilities = src.text("scripts/abilities.vdata_c")?;
    let abilities = Blocks::new(&abilities);
    let loc_path = src.game.join("citadel/resource/localization/citadel_gc_hero_names/citadel_gc_hero_names_english.txt");
    let loc = std::fs::read_to_string(&loc_path).unwrap_or_default();
    let (key, display) = resolve_hero(&heroes, &loc, arg).ok_or_else(|| format!("no hero '{arg}' in heroes.vdata"))?;
    let block = top_level_block(&heroes, &key).ok_or_else(|| format!("no block for {key}"))?;

    let mut fp = Footprint { hero_key: key.clone(), display, ..Default::default() };
    let strings = quoted(block);

    // Tokens: hero key suffix, model folder and stem.
    let mut tokens: BTreeSet<String> = BTreeSet::new();
    tokens.insert(key.trim_start_matches("hero_").to_string());
    let model_src = block.lines().find_map(|line| {
        let (key, value) = line.trim().split_once('=')?;
        (key.trim() == "m_strModelName").then(|| quoted(value).into_iter().next()).flatten()
    }).ok_or("hero has no model")?;
    let mp = Path::new(&model_src);
    if let Some(stem) = mp.file_stem() {
        tokens.insert(stem.to_string_lossy().into_owned());
    }
    if let Some(dir) = mp.parent().and_then(|d| d.file_name()) {
        tokens.insert(dir.to_string_lossy().trim_end_matches("_v2").trim_end_matches("_v3").to_string());
    }
    tokens.retain(|t| t.len() >= 3);
    fp.tokens = tokens.iter().cloned().collect();
    let owned = |p: &str| tokens.iter().any(|t| has_token(p, t));

    let mut items: BTreeSet<Item> = BTreeSet::new();
    fn add(items: &mut BTreeSet<Item>, cat: Cat, group: &str, path: String) {
        items.insert(Item { cat, group: group.to_string(), path });
    }

    // Ability slots, in declaration order.
    for line in block.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("ESlot_") {
            if let Some((slot, val)) = rest.split_once('=') {
                let v = quoted(val);
                if let Some(ab) = v.first() {
                    if abilities.has(ab) {
                        fp.abilities.push((slot.trim().to_string(), ab.clone()));
                    }
                }
            }
        }
    }

    // Hero-level art and scenes.
    let mut sound_files: Vec<(String, bool)> = Vec::new();
    for s in &strings {
        if s.starts_with("file://{images}/heroes/hero_names/") {
            fp.name_art.push(compiled(s));
        }
        if hero_block_art(s, owned(s)) {
            add(&mut items, Cat::UiArt, "ui", compiled(s));
        } else if s.ends_with(".vmap") && owned(s) {
            // UI scenes ship as their own map VPKs (maps/ui/hero_shop/lash_shop.vpk), not inside pak01.
            // Valve has switched some off (team reveal: empty folder, missing clip), so a scene only
            // counts if the game actually ships its map.
            let vpk_rel = s.trim_end_matches(".vmap").to_string() + ".vpk";
            if src.game.join("citadel").join(&vpk_rel).exists() {
                add(&mut items, Cat::Scene, "ui", vpk_rel);
            }
        } else if s.ends_with(".vsndevts") {
            sound_files.push((compiled(s), s.contains("/vo/")));
        }
    }

    // Abilities: particles, ability models, HUD icons, and which sound events each one uses.
    let mut event_group: HashMap<String, String> = HashMap::new();
    for (slot, ab) in &fp.abilities {
        let group = if slot.starts_with("Weapon") { "weapon".to_string() } else { ab.clone() };
        let mut pending = VecDeque::from([ab.clone()]);
        let mut visited = BTreeSet::new();
        while let Some(ability) = pending.pop_front() {
            if !visited.insert(ability.clone()) { continue; }
            let Some(ab_block) = abilities.get(&ability) else { continue; };
            for s in quoted(ab_block) {
                if s.ends_with(".vpcf") {
                    add(&mut items, Cat::AbilityVfx, &group, compiled(&s));
                } else if s.ends_with(".vmdl") {
                    add(&mut items, Cat::Model, &group, compiled(&s));
                } else if s.starts_with("file://{images}/") {
                    add(&mut items, Cat::UiArt, &group, compiled(&s));
                } else if abilities.has(&s) {
                    pending.push_back(s);
                } else if s.contains('.') && !s.contains('/') && !s.contains(' ') && s.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                    event_group.insert(s.clone(), group.clone());
                }
            }
        }
    }

    // Explicit model and ability use is stronger evidence than any filename token.
    let vpk = vpk::Vpk::open(src.vpk()).map_err(|e| e.to_string())?;
    let core = vpk::Vpk::open(src.game.join("core").join("pak01_dir.vpk")).ok();
    let mut queue: VecDeque<(String, String)> = VecDeque::new();
    fp.model = compiled(&model_src);
    queue.push_back((compiled(&model_src), "core".into()));
    let vfx_roots: Vec<Item> = items.iter().filter(|i| matches!(i.cat, Cat::AbilityVfx | Cat::Model)).cloned().collect();
    for it in &vfx_roots {
        queue.push_back((it.path.clone(), it.group.clone()));
    }
    let mut seen = BTreeSet::new();
    while let Some((path, group)) = queue.pop_front() {
        if !seen.insert((path.clone(), group.clone())) {
            continue;
        }
        let entry = vpk.find(&path).map(|e| (&vpk, e)).or_else(|| core.as_ref().and_then(|c| c.find(&path).map(|e| (c, e))));
        let Some((pak, e)) = entry else { continue };
        if let Some(mut cat) = classify(&path) {
            if group == "core" && (path.ends_with(".vmat_c") || path.ends_with(".vtex_c")) {
                cat = Cat::Materials;
            }
            let g = if cat == Cat::Animation { clip_group(&path) } else { group.clone() };
            add(&mut items, cat, &g, path.clone());
        }
        if let Ok(data) = pak.read(e) {
            if let Ok(r) = resource::parse(&data) {
                for t in lint::ref_targets(&r) {
                    // A base graph listing another hero's variation is not a use. Compiled materials on a
                    // model (including generically named ones) are actual dependencies of the draw.
                    let authored = path.ends_with(".vmdl_c") && t.ends_with(".vmat_c")
                        || path.ends_with(".vmat_c") && t.ends_with(".vtex_c") && !t.starts_with("materials/default/")
                        || !group.eq("core") && t.ends_with(".vpcf_c");
                    if owned(&t) || authored {
                        queue.push_back((t, group.clone()));
                    }
                }
            }
        }
    }

    // Sounds: decompile the hero's sound-event files and group each event's vsnd files.
    for (sf, is_vo) in &sound_files {
        let Ok(text) = src.text(sf) else { continue };
        let mut current = String::new();
        for line in text.lines() {
            if line.starts_with('\t') && !line.starts_with("\t\t") && line.trim_end().ends_with('=') {
                current = line.trim().trim_end_matches('=').trim().trim_matches('"').to_string();
            }
            for s in quoted(line) {
                if s.ends_with(".vsnd") {
                    let cat = if *is_vo || s.contains("/vo/") { Cat::Voice } else { Cat::Sound };
                    let group = if cat == Cat::Voice {
                        voice_group(&s, &fp.tokens)
                    } else {
                        event_group.get(&current).cloned().unwrap_or_else(|| sound_group(&current))
                    };
                    add(&mut items, cat, &group, compiled(&s));
                }
            }
        }
    }

    if let Ok(evidence) = std::fs::read_to_string(src.decompiled.with_file_name("user_edges.tsv")) {
        let version = format!("rev={ATTRIBUTION_REV}");
        let valid = evidence.lines().next().is_some_and(|header| header.starts_with("# magician users evidence ") && header.split_whitespace().any(|word| word == version));
        for line in evidence.lines().skip(2).filter(|_| valid) {
            let mut cells = line.splitn(3, '\t');
            if let (Some(path), Some(owner), Some(via)) = (cells.next(), cells.next(), cells.next()) {
                if owner == key && via != "[path token]" {
                    fp.attribution.insert(path.into(), via.into());
                }
            }
        }
        let present: BTreeSet<_> = items.iter().map(|i| i.path.clone()).collect();
        for path in fp.attribution.keys().filter(|p| !present.contains(*p) && !p.starts_with("materials/default/")) {
            let group = attribution_group(&fp, path);
            match (classify(path), group) {
                (Some(Cat::AbilityVfx), Some(group)) if group == "core" && (path.ends_with(".vmat_c") || path.ends_with(".vtex_c")) => add(&mut items, Cat::Materials, &group, path.clone()),
                (Some(cat @ (Cat::AbilityVfx | Cat::Materials | Cat::Model)), Some(group)) => {
                    add(&mut items, cat, &group, path.clone());
                }
                _ => {}
            }
        }
    }
    fp.items = items.into_iter().collect();
    Ok(fp)
}

fn attribution_group(fp: &Footprint, path: &str) -> Option<String> {
    let mut seen = BTreeSet::new();
    let mut at = path;
    while seen.insert(at) {
        if at == fp.model || at.starts_with("scripts/heroes.vdata_c:") { return Some("core".into()); }
        if let Some(ability) = at.strip_prefix("scripts/abilities.vdata_c:") {
            if let Some((slot, _)) = fp.abilities.iter().find(|(_, a)| a == ability) {
                return Some(if slot.starts_with("Weapon") { "weapon".into() } else { ability.into() });
            }
        }
        at = fp.attribution.get(at)?;
    }
    None
}

/// Group for sound events no ability claims, by their own naming ("Lash.Wpn.Fire" → weapon).
fn sound_group(event: &str) -> String {
    let e = event.to_ascii_lowercase();
    if e.contains(".wpn") || e.contains("weapon") {
        "weapon".into()
    } else if e.contains("foot") || e.contains("jump") || e.contains("land") || e.contains("slide") || e.contains("dash") || e.contains("mantle") {
        "movement".into()
    } else if e.contains("melee") {
        "melee".into()
    } else if e.contains(".vo") || e.contains("generated.") {
        "voice".into()
    } else {
        "misc".into()
    }
}

/// Voice lines grouped by what they're for: kill, ping, match, use (ability callouts), emote, select...
/// Files are `sounds/vo/<hero>/<hero>_<category>_...` or `sounds/vo/<category>/<hero>/...`.
fn voice_group(path: &str, tokens: &[String]) -> String {
    let rest = path.trim_start_matches("sounds/vo/");
    let mut parts = rest.split('/');
    let first = parts.next().unwrap_or("");
    if !tokens.iter().any(|t| t == first) {
        return format!("vo:{first}");
    }
    let file = rest.rsplit('/').next().unwrap_or("");
    let mut f = file;
    for t in tokens {
        f = f.strip_prefix(&format!("{t}_")).unwrap_or(f);
    }
    format!("vo:{}", f.split('_').next().unwrap_or("misc"))
}

/// Clips grouped by the moment they serve. UI clips (hero select, reveal, pose, shop) are where a
/// skin's fantasy is sold first.
pub fn clip_group(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let has = |k: &str| name.contains(k);
    if has("ui_") || has("hero_pose") || has("idle_loadout") || has("shopping") || has("roster") || has("countdown") {
        "clips:ui".into()
    } else if has("ability_") || has("cast_") {
        "clips:abilities".into()
    } else if has("melee") || has("parry") {
        "clips:melee".into()
    } else if has("death") || has("flinch") || has("stun") || has("knockdown") || has("stagger") || has("hard_landing") {
        "clips:reactions".into()
    } else if has("aim_") {
        "clips:aim".into()
    } else {
        "clips:locomotion".into()
    }
}

fn classify(path: &str) -> Option<Cat> {
    let ext = path.rsplit('.').next().unwrap_or("");
    Some(match ext {
        "vmdl_c" => Cat::Model,
        "vmat_c" | "vtex_c" if path.starts_with("models/") => Cat::Materials,
        "vmat_c" | "vtex_c" => Cat::AbilityVfx,
        "vnmskel_c" => Cat::Skeleton,
        "vnmgraph_c" => Cat::AnimGraph,
        "vnmclip_c" => Cat::Animation,
        "vpcf_c" => Cat::AbilityVfx,
        "vdata_c" => Cat::Data,
        _ => return None,
    })
}

/// Summary counts, for `magician footprint`.
pub fn summary(fp: &Footprint) -> BTreeMap<(Cat, String), usize> {
    let mut m = BTreeMap::new();
    for i in &fp.items {
        *m.entry((i.cat, i.group.clone())).or_insert(0) += 1;
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_whole_words() {
        for yes in ["models/heroes_wip/lash/lash.vmdl_c", "particles/abilities/lash/lash_flog_cast.vpcf_c", "models/heroes_staging/lash_v2/clips/x.vnmclip_c", "sounds/vo/lash/lash_kill_01.vsnd_c"] {
            assert!(has_token(yes, "lash"), "{yes}");
        }
        for no in ["materials/effects/muzzleflashx.vtex_c", "particles/generic/splash.vpcf_c", "sounds/slash.vsnd_c", "x/flashlight.vtex_c"] {
            assert!(!has_token(no, "lash"), "{no}");
        }
    }

    #[test]
    fn a_token_is_found_where_it_stands_in_any_alphabet() {
        assert_eq!(token_pos("particles/slash/x/lash_fx.vpcf_c", "lash"), Some(18), "not the one inside slash");
        assert_eq!(token_pos("a\u{e9}/\u{e9}", "\u{e9}"), Some(4));
        assert_eq!((token_pos("\u{e9}lash", "lash"), token_pos("x", ""), token_pos("", "x")), (Some(2), None, None));
    }

    #[test]
    fn the_hero_s_own_block_names_its_art_whatever_it_is_called() {
        // Lady Geist (hero_ghost, geist.vmdl): her cards are spectre_*, which no token matches
        assert!(hero_block_art("file://{images}/heroes/spectre_card.psd", false));
        assert!(hero_block_art("file://{images}/heroes/guns/spectre_gun.psd", false));
        // an image elsewhere in the block still needs a token
        assert!(!hero_block_art("file://{images}/hud/shared_ring.psd", false));
        assert!(hero_block_art("file://{images}/hud/ghost_ring.psd", true));
        assert!(!hero_block_art("models/heroes_wip/geist/geist.vmdl", true));
    }

    #[test]
    fn compiled_paths() {
        assert_eq!(compiled("file://{images}/heroes/lash_sm.psd"), "panorama/images/heroes/lash_sm_psd.vtex_c");
        assert_eq!(compiled("file://{images}/heroes/hero_names/lash.svg"), "panorama/images/heroes/hero_names/lash.vsvg_c");
        assert_eq!(compiled("particles/abilities/lash/lash_flog_cast.vpcf"), "particles/abilities/lash/lash_flog_cast.vpcf_c");
        assert_eq!(compiled("sounds/weapons/lash/Fire_01.vsnd"), "sounds/weapons/lash/fire_01.vsnd_c");
    }

    #[test]
    fn blocks_and_quotes() {
        let text = "{\n\thero_a = \n\t{\n\t\tm = resource_name:\"models/a/a.vmdl\"\n\t}\n\thero_b = \n\t{\n\t\tx = \"y\"\n\t}\n}";
        let a = top_level_block(text, "hero_a").unwrap();
        assert!(a.contains("models/a/a.vmdl"));
        assert!(!a.contains("hero_b"));
        assert_eq!(quoted(a), vec!["models/a/a.vmdl"]);
    }

    #[test]
    fn the_index_answers_as_the_search_does() {
        let text = "\tfirst = 1\n{\n\thero_a = \n\t{\n\t\tdeep = \"hero_b\"\n\t}\n\thero_b = \n\t{\n\t\tx = \"y\"\n\t}\n\thero_a = \n\t{\n\t}\n\todd = a = b\n\tspaced  = 1\n}";
        let index = Blocks::new(text);
        for key in ["hero_a", "hero_b", "deep", "\tdeep", "first", "odd", "odd = a", "spaced", "spaced ", "hero_", "ero_a", "", "}", "hero_a = \n\t{", "nobody"] {
            assert_eq!(index.get(key), top_level_block(text, key), "{key:?}");
            assert_eq!(index.has(key), top_level_block(text, key).is_some(), "{key:?}");
        }
        assert!(index.get("hero_a").unwrap().contains("deep"), "the first of two");
    }

    #[test]
    fn resolves_display_names() {
        let heroes = "{\n\thero_magician = \n\t{\n\t}\n}";
        let loc = "\t\t\"hero_magician:n\" \"Sinclair\"\n";
        assert_eq!(resolve_hero(heroes, loc, "Sinclair"), Some(("hero_magician".into(), "Sinclair".into())));
        assert_eq!(resolve_hero(heroes, loc, "magician"), Some(("hero_magician".into(), "Sinclair".into())));
        assert_eq!(resolve_hero(heroes, loc, "nobody"), None);
    }
}
