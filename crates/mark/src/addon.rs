//! The mark applied to an addon: which sources are colour, signing them (idempotent), the sidecar manifest
//! that lets a build check the sources stayed signed, and verification of compiled textures.
//!
//! Colour sources are found from the addon's own files, never guessed from names:
//! - a material's `TextureColor[N]` image (albedo); its `TextureTranslucency[N]` image is the coverage the
//!   compiler packs into the same texture's alpha, so the mark keeps clear of its edges;
//! - an sRGB image named by a `.vtex` (particle and UI textures); sprite-sheet frames (`.mks`) are listed
//!   and skipped, because packing frames into a sheet moves them off the grid;
//! - a loose panorama PSD (UI art).
//!
//! An image used anywhere as a non-colour input (normal, roughness, mask...) is never marked, and light
//! cookies (a mask the light projects) are skipped.

use crate::image::{self, Image};
use crate::metrics;
use crate::scheme::{self, Found, Key, Payload, Pool};
use resource::par;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "magician.signed";
/// Fewest markable cells (opaque, clear of alpha edges) a texture needs to carry the mark.
pub const MIN_CELLS: usize = 2048;
/// Projected z, after the block compression the source compiles to, a texture must reach to be signed:
/// p <= 8 exp(-32) ~ 1e-13 on its own. Below it the mark would be there but not provable texture by texture.
pub const MIN_Z: f64 = 8.0;
/// A source already detecting at this z is treated as signed and left alone.
pub const ALREADY_Z: f64 = 8.0;
/// Per-texture detection threshold for "signed" in reports: p ≤ 1e-9.
pub const SIGNED_LOG10_P: f64 = -9.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    /// `TextureColor` of these materials.
    Albedo(Vec<String>),
    /// The sRGB input of a `.vtex`.
    Vtex(String),
    /// A panorama PSD.
    Ui,
}

impl Role {
    pub fn label(&self) -> String {
        match self {
            Role::Albedo(v) => format!("albedo ({})", v.iter().map(|p| p.rsplit('/').next().unwrap_or(p)).collect::<Vec<_>>().join(", ")),
            Role::Vtex(v) => format!("vtex {}", v.rsplit('/').next().unwrap_or(v)),
            Role::Ui => "ui".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Source {
    /// Path relative to the addon root, forward slashes, as on disk.
    pub path: String,
    pub role: Role,
    /// Translucency maps packed into this texture's alpha.
    pub guards: Vec<String>,
    /// Non-coverage maps packed into its alpha (metalness).
    pub packed: Vec<String>,
    /// Paired normal maps (`TextureNormal[N]`) from the same material, for DQFT & SU(2) chirality binding.
    pub normals: Vec<String>,
    /// The `.vtex` output format it compiles to (`DXT1`, `DXT5`, `BC7`, `BGRA8888`...); materials compile
    /// colour to BC7.
    pub format: Option<String>,
    /// Why this colour source is not marked, decided before reading pixels.
    pub skip: Option<String>,
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
    walk_at(root, dir, out, 0)
}

/// Folders past this depth are a link that loops back (a junction to a parent), not sources.
const MAX_DEPTH: usize = 64;

fn walk_at(root: &Path, dir: &Path, out: &mut Vec<String>, depth: usize) -> std::io::Result<()> {
    if depth > MAX_DEPTH {
        return Err(std::io::Error::other(format!("{}: folders nested past {MAX_DEPTH} levels (a link or junction that loops back?)", dir.display())));
    }
    let mut ents: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            walk_at(root, &p, out, depth + 1)?;
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

/// Quoted tokens of a line, for KeyValues (vmat) and keyvalues2 (vtex) text.
fn quoted(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(a) = rest.find('"') {
        let after = &rest[a + 1..];
        let Some(b) = after.find('"') else { break };
        out.push(&after[..b]);
        rest = &after[b + 1..];
    }
    out
}

fn is_image(p: &str) -> bool {
    matches!(image::ext(p).as_str(), "png" | "tga" | "psd")
}

/// Every colour source of an addon, with the reasons some are skipped.
pub fn discover(root: &Path) -> Result<Vec<Source>, String> {
    let mut files = Vec::new();
    walk(root, root, &mut files).map_err(|e| format!("{}: {e}", root.display()))?;
    let on_disk: BTreeMap<String, String> = files.iter().map(|f| (f.to_ascii_lowercase(), f.clone())).collect();
    let mut albedo: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut guards: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut packs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut normals_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut other_use: BTreeMap<String, String> = BTreeMap::new();
    let mut vtex_in: BTreeMap<String, String> = BTreeMap::new();
    let mut vtex_fmt: BTreeMap<String, String> = BTreeMap::new();
    let mut frames: BTreeMap<String, String> = BTreeMap::new();
    let mut cookies: BTreeSet<String> = BTreeSet::new();
    let mut vfx_unsafe: BTreeMap<String, String> = BTreeMap::new();
    for f in &files {
        let lower = f.to_ascii_lowercase();
        if lower.ends_with(".vmat") {
            let text = std::fs::read_to_string(root.join(f)).unwrap_or_default();
            let mut colour: BTreeMap<String, String> = BTreeMap::new();
            let mut trans: BTreeMap<String, String> = BTreeMap::new();
            let mut metal: BTreeMap<String, String> = BTreeMap::new();
            let mut norm: BTreeMap<String, String> = BTreeMap::new();

            if let Ok(mat) = resource::material::from_source(&text) {
                let shader_low = mat.shader.to_ascii_lowercase();
                let is_additive = mat.ints.iter().any(|(k, v)| {
                    *v != 0 && (k.eq_ignore_ascii_case("F_ADDITIVE_BLEND") || k.eq_ignore_ascii_case("F_ADDITIVE"))
                }) || shader_low.contains("additive");

                for (raw_k, raw_v) in &mat.textures {
                    if !is_image(raw_v) {
                        continue;
                    }
                    let k = raw_k.to_ascii_lowercase();
                    let v = raw_v.replace('\\', "/").to_ascii_lowercase();
                    if let Some(sfx) = k.strip_prefix("texturecolor").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                        if is_additive {
                            vfx_unsafe.entry(v.clone()).or_insert_with(|| "additive-blend VFX material (dark lift risk)".into());
                        } else if v.contains("ramp") || v.contains("_lut") || v.contains("/lut") || v.contains("gradient") || v.contains("color_curve") {
                            vfx_unsafe.entry(v.clone()).or_insert_with(|| "VFX colour ramp / LUT texture (not safe to modulate)".into());
                        }
                        colour.insert(sfx.to_string(), v);
                    } else if let Some(sfx) = k.strip_prefix("texturetranslucency").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                        // Respect F_TRANSLUCENT / F_ALPHA_TEST slot routing on pbr.vfx when known
                        let packs_into_color_a = resource::material::expected_slot(&mat, raw_k)
                            .is_none_or(|(slot, ch, _)| slot == "g_tColor" && ch == "a");
                        if packs_into_color_a {
                            trans.insert(sfx.to_string(), v.clone());
                        }
                        other_use.entry(v).or_insert_with(|| raw_k.clone());
                    } else if let Some(sfx) = k.strip_prefix("texturenormal").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                        norm.insert(sfx.to_string(), v.clone());
                        other_use.entry(v).or_insert_with(|| raw_k.clone());
                    } else if k.starts_with("texture") {
                        if let Some(sfx) = k.strip_prefix("texturemetalness").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                            let packs_into_color_a = resource::material::expected_slot(&mat, raw_k)
                                .is_none_or(|(slot, ch, _)| slot == "g_tColor" && ch == "a");
                            if packs_into_color_a {
                                metal.insert(sfx.to_string(), v.clone());
                            }
                        }
                        other_use.entry(v).or_insert_with(|| raw_k.clone());
                    }
                }
            } else {
                // Fallback for partial/shaderless KV1 fragments
                let mut kv1_additive = false;
                for line in text.lines() {
                    let low = line.trim_start().to_ascii_lowercase();
                    if low.starts_with("//") {
                        continue;
                    }
                    if (low.contains("f_additive_blend") || low.contains("f_additive")) && low.contains('1') {
                        kv1_additive = true;
                    }
                    if low.contains("shader") && low.contains("additive") {
                        kv1_additive = true;
                    }
                }
                for line in text.lines() {
                    if line.trim_start().starts_with("//") {
                        continue;
                    }
                    let q = quoted(line);
                    if q.len() != 2 || !is_image(q[1]) {
                        continue;
                    }
                    let (k, v) = (q[0].to_ascii_lowercase(), q[1].replace('\\', "/").to_ascii_lowercase());
                    if let Some(sfx) = k.strip_prefix("texturecolor").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                        if kv1_additive {
                            vfx_unsafe.entry(v.clone()).or_insert_with(|| "additive-blend VFX material (dark lift risk)".into());
                        } else if v.contains("ramp") || v.contains("_lut") || v.contains("/lut") || v.contains("gradient") || v.contains("color_curve") {
                            vfx_unsafe.entry(v.clone()).or_insert_with(|| "VFX colour ramp / LUT texture (not safe to modulate)".into());
                        }
                        colour.insert(sfx.to_string(), v);
                    } else if let Some(sfx) = k.strip_prefix("texturetranslucency").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                        trans.insert(sfx.to_string(), v.clone());
                        other_use.entry(v).or_insert_with(|| q[0].to_string());
                    } else if let Some(sfx) = k.strip_prefix("texturenormal").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                        norm.insert(sfx.to_string(), v.clone());
                        other_use.entry(v).or_insert_with(|| q[0].to_string());
                    } else if k.starts_with("texture") {
                        if let Some(sfx) = k.strip_prefix("texturemetalness").filter(|s| s.chars().all(|c| c.is_ascii_digit())) {
                            metal.insert(sfx.to_string(), v.clone());
                        }
                        other_use.entry(v).or_insert_with(|| q[0].to_string());
                    }
                }
            }
            for (sfx, img) in colour {
                albedo.entry(img.clone()).or_default().push(f.clone());
                if let Some(t) = trans.get(&sfx) {
                    guards.entry(img.clone()).or_default().insert(t.clone());
                }
                if let Some(m) = metal.get(&sfx) {
                    packs.entry(img.clone()).or_default().insert(m.clone());
                }
                if let Some(n) = norm.get(&sfx) {
                    normals_map.entry(img).or_default().insert(n.clone());
                }
            }
        } else if lower.ends_with(".vtex") {
            let text = std::fs::read_to_string(root.join(f)).unwrap_or_default();
            let mut inputs = Vec::new();
            let mut srgb = false;
            let mut fmt = String::new();
            for line in text.lines() {
                let q = quoted(line);
                if q.len() >= 3 && q[0] == "m_outputFormat" {
                    fmt = q[2].to_string();
                }
                if q.len() >= 3 && q[0] == "m_fileName" {
                    inputs.push(q[2].replace('\\', "/").to_ascii_lowercase());
                }
                if q.len() >= 3 && q[0] == "m_colorSpace" && q[2] == "srgb" {
                    srgb = true;
                }
            }
            let cookie = lower.contains("gobo") || lower.contains("cookie");
            let is_lut_path = |p: &str| {
                p.contains("ramp") || p.contains("_lut") || p.contains("/lut") || p.contains("gradient") || p.contains("color_curve")
            };
            for inp in inputs {
                if inp.ends_with(".mks") {
                    // frames named in the sheet, relative to its folder
                    let dir = inp.rsplit_once('/').map(|(d, _)| format!("{d}/")).unwrap_or_default();
                    let mks = std::fs::read_to_string(root.join(&inp)).unwrap_or_default();
                    for l in mks.lines() {
                        let t: Vec<&str> = l.split_whitespace().collect();
                        if t.first() == Some(&"frame") && t.len() >= 2 {
                            frames.insert(format!("{dir}{}", t[1].to_ascii_lowercase()), f.clone());
                        }
                    }
                } else if is_image(&inp) {
                    if cookie {
                        cookies.insert(inp.clone());
                    } else if is_lut_path(&inp) {
                        vfx_unsafe.entry(inp.clone()).or_insert_with(|| "VFX colour ramp / LUT texture (not safe to modulate)".into());
                        vtex_fmt.insert(inp.clone(), fmt.clone());
                        vtex_in.insert(inp, f.clone());
                    } else if srgb {
                        vtex_fmt.insert(inp.clone(), fmt.clone());
                        vtex_in.insert(inp, f.clone());
                    } else {
                        other_use.entry(inp).or_insert_with(|| "linear vtex input".into());
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut add = |lower: &str, role: Role, skip: Option<String>, g: Vec<String>| {
        let Some(path) = on_disk.get(lower) else { return };
        let skip = skip
            .or_else(|| vfx_unsafe.get(lower).cloned())
            .or_else(|| other_use.get(lower).map(|u| format!("also used as {u} (not colour only)")));
        let packed = packs.get(lower).map(|s| s.iter().filter_map(|x| on_disk.get(x).cloned()).collect()).unwrap_or_default();
        let normals = normals_map.get(lower).map(|s| s.iter().filter_map(|x| on_disk.get(x).cloned()).collect()).unwrap_or_default();
        let format = vtex_fmt.get(lower).cloned().filter(|f| !f.is_empty());
        out.push(Source { path: path.clone(), role, guards: g.iter().filter_map(|x| on_disk.get(x).cloned()).collect(), packed, normals, format, skip });
    };
    for (img, vmats) in &albedo {
        let g: Vec<String> = guards.get(img).map(|s| s.iter().cloned().collect()).unwrap_or_default();
        add(img, Role::Albedo(vmats.clone()), None, g);
    }
    for (img, vtex) in &vtex_in {
        if !albedo.contains_key(img) {
            add(img, Role::Vtex(vtex.clone()), None, vec![]);
        }
    }
    for (img, vtex) in &frames {
        add(img, Role::Vtex(vtex.clone()), Some("sprite-sheet frame: packing frames into a sheet moves them off the cell grid".into()), vec![]);
    }
    for img in &cookies {
        add(img, Role::Vtex(String::new()), Some("light cookie: a mask the light projects, not colour".into()), vec![]);
    }
    for f in &files {
        let lower = f.to_ascii_lowercase();
        if lower.starts_with("panorama/") && lower.ends_with(".psd") && !albedo.contains_key(&lower) && !vtex_in.contains_key(&lower) {
            add(&lower, Role::Ui, None, vec![]);
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

pub fn fnv64(b: &[u8]) -> u64 {
    let mut h = Fnv::default();
    h.over(b);
    h.0
}

/// FNV-1a over several pieces.
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn over(&mut self, b: &[u8]) {
        for x in b {
            self.0 ^= *x as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    /// One piece and its length, so two pieces never read as other two that join to the same bytes.
    fn add(&mut self, b: &[u8]) {
        self.over(&(b.len() as u64).to_le_bytes());
        self.over(b);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Signed,
    Already,
    Skipped,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Signed => "signed",
            Status::Already => "already",
            Status::Skipped => "skipped",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub role: String,
    pub status: Status,
    /// FNV-1a 64 of the file as signed (0 when skipped).
    pub hash: u64,
    pub size: (usize, usize),
    pub cells: usize,
    /// Detection z on the signed source, and after our own BC1 and BC7 round trips.
    pub z: f64,
    pub z_bc1: f64,
    pub z_bc7: f64,
    pub psnr: f64,
    pub de_mean: f64,
    pub de_max: f64,
    /// Worst mean CIEDE2000 over mips 1-3.
    pub de_mips: f64,
    pub max_abs: u8,
    pub note: String,
    /// Set when it is skipped.
    pub skip: Option<Skip>,
    /// Where the search for a carrier came to nothing: a hash of all that went into it but the secret key (`settled_on`).
    /// 0 when there was no such search. The next signing takes the answer as it stands while this is the same.
    pub settled: u64,
    /// This entry is the last signing's answer, not worked out again.
    pub remembered: bool,
    pub engine: &'static str,
    pub v2_salt: Option<u8>,
    pub v2_mode: Option<crate::v2::CarrierMode>,
    pub v2_ln_e: f64,
    pub normal_chirality: Option<i8>,
}

/// Why a source carries no mark, or no keyed one: what a reader should do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// It isn't plain colour art, and the mark stays out of it on purpose.
    ByDesign,
    /// The mark can't hold in it. The art is fine.
    Limit,
    /// The file itself can't be read or written back.
    File,
}

impl Skip {
    /// How a note about it starts.
    pub fn words(self) -> &'static str {
        match self {
            Skip::ByDesign => "not for the mark",
            Skip::Limit => "limit of the mark",
            Skip::File => "file to fix",
        }
    }
}

#[derive(Clone)]
pub struct SignOptions {
    pub key: Key,
    pub secret: Option<Key>,
    pub mod_name: String,
    pub day: u16,
    pub dry_run: bool,
    pub force: bool,
    pub target_rms: f64,
    /// When `Some`, signs with Mark v2 using this 32-byte author key derived from `MAGICIAN_MARK_SECRET`.
    pub v2_author_key: Option<[u8; crate::v2::KEY_LEN]>,
    pub v2_profile: crate::v2::MarkProfile,
}

/// Presence z on the grid the image was marked on.
pub fn z_of(img: &Image, key: Key) -> f64 {
    let g = scheme::grid_for(img.w, img.h);
    scheme::weights(&img.rgba, img.w, img.h, g, true).map_or(0.0, |w| {
        let (s, v) = scheme::presence(key, &w);
        if v > 0.0 {
            s / v.sqrt()
        } else {
            0.0
        }
    })
}

/// Sign one image in memory: returns the signed image and its entry (status Signed or Skipped).
/// `format`: what the source compiles to (None: a material's colour, BC7).
/// Build a per-pixel 32-px mip-bleed protection mask for Mark v2 from external translucency (`guard`)
/// and packed metalness (`packed`) maps so BC7 mips 0-3 never bleed across alpha/metalness edges.
fn build_edge_guard_mask(w: usize, h: usize, guard: Option<&[u8]>, packed: Option<&[u8]>) -> Option<Vec<bool>> {
    if guard.is_none() && packed.is_none() {
        return None;
    }
    let n = w * h;
    let mut bad = vec![false; n];
    let mut any_bad = false;
    if let Some(g) = guard {
        if g.len() == n {
            bad = scheme::coverage_edges(g, w, h);
            any_bad = bad.contains(&true);
        }
    }
    if let Some(pk) = packed {
        if pk.len() == n {
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let v = pk[i];
                    let right = if x + 1 < w { pk[i + 1] } else { v };
                    let down = if y + 1 < h { pk[i + w] } else { v };
                    if v.abs_diff(right) >= 8 || v.abs_diff(down) >= 8 {
                        bad[i] = true;
                        any_bad = true;
                    }
                }
            }
        }
    }
    if !any_bad {
        return None;
    }
    // Separable O(W*H) dilation by 32 px (matches v1 scheme::GUARD = 32)
    let r = scheme::GUARD;
    let mut row_d = vec![false; n];
    for y in 0..h {
        let base = y * w;
        let mut cnt = 0usize;
        for x in 0..(r + 1).min(w) {
            if bad[base + x] {
                cnt += 1;
            }
        }
        for x in 0..w {
            row_d[base + x] = cnt > 0;
            if x + r + 1 < w && bad[base + x + r + 1] {
                cnt += 1;
            }
            if x >= r && bad[base + x - r] {
                cnt -= 1;
            }
        }
    }
    let mut out = vec![false; n];
    for x in 0..w {
        let mut cnt = 0usize;
        for y in 0..(r + 1).min(h) {
            if row_d[y * w + x] {
                cnt += 1;
            }
        }
        for y in 0..h {
            out[y * w + x] = cnt > 0;
            if y + r + 1 < h && row_d[(y + r + 1) * w + x] {
                cnt += 1;
            }
            if y >= r && row_d[(y - r) * w + x] {
                cnt -= 1;
            }
        }
    }
    Some(out)
}

pub fn sign_image(src: &Image, guard: Option<&[u8]>, packed: Option<&[u8]>, format: Option<&str>, o: &SignOptions, path: &str, role: &str) -> (Option<Image>, Entry) {
    sign_seen(src, guard, packed, format, o, path, role, &Seen::default())
}

/// What the detectors have read in a source already, so signing it doesn't read it a second time.
#[derive(Default)]
struct Seen {
    public: Option<Option<Found>>,
    keyed: Option<Option<crate::v2::AttributionResult>>,
}

fn blank(path: &str, role: &str, engine: &'static str) -> Entry {
    Entry {
        path: path.into(),
        role: role.into(),
        status: Status::Skipped,
        hash: 0,
        size: (0, 0),
        cells: 0,
        z: 0.0,
        z_bc1: 0.0,
        z_bc7: 0.0,
        psnr: f64::INFINITY,
        de_mean: 0.0,
        de_max: 0.0,
        de_mips: 0.0,
        max_abs: 0,
        note: String::new(),
        skip: None,
        settled: 0,
        remembered: false,
        engine,
        v2_salt: None,
        v2_mode: None,
        v2_ln_e: 0.0,
        normal_chirality: None,
    }
}

/// An entry left without a mark, and why.
fn skipped(mut e: Entry, skip: Skip, why: &str) -> Entry {
    e.status = Status::Skipped;
    e.skip = Some(skip);
    e.note = format!("{}: {why}", skip.words());
    e
}

#[allow(clippy::too_many_arguments)]
fn sign_seen(src: &Image, guard: Option<&[u8]>, packed: Option<&[u8]>, format: Option<&str>, o: &SignOptions, path: &str, role: &str, seen: &Seen) -> (Option<Image>, Entry) {
    let mut e = blank(path, role, "v1");
    e.size = (src.w, src.h);
    // the public mark goes in first, so anyone can check a signed skin by its author's name; the keyed one sits on top
    let public = sign_public(src, guard, packed, format, o, seen, &mut e);
    let signed = match o.v2_author_key {
        None => public,
        Some(k_author) => match sign_keyed(public.as_ref().unwrap_or(src), guard, packed, format, o, &k_author, path, seen, &mut e) {
            Ok(img) => {
                e.note = match &public {
                    Ok(_) => format!("public mark z {:.0} under it, ln_e {:.1}", z_of(&img, o.key), e.v2_ln_e),
                    Err(why) => format!("no public mark: {why}; ln_e {:.1}", e.v2_ln_e),
                };
                Ok(img)
            }
            Err(why) => {
                if public.is_ok() {
                    e.note = format!("{PUBLIC_ONLY}, {}: {why}", Skip::Limit.words());
                }
                public.map_err(|_| why)
            }
        },
    };
    let img = match signed {
        Ok(img) => img,
        Err(why) => return (None, skipped(e, Skip::Limit, &why)),
    };
    if img.rgba == src.rgba {
        e.status = Status::Already;
        return (None, e);
    }
    let d = metrics::diff(src, &img);
    e.psnr = d.psnr;
    e.de_mean = d.de_mean;
    e.de_max = d.de_max;
    e.max_abs = d.max_abs;
    let (mut a, mut b) = (src.clone(), img.clone());
    for _ in 0..3 {
        if a.w < 2 || a.h < 2 {
            break;
        }
        (a, b) = par::join(|| metrics::mip(&a), || metrics::mip(&b));
        e.de_mips = e.de_mips.max(metrics::diff(&a, &b).de_mean);
    }
    e.status = Status::Signed;
    (Some(img), e)
}

/// The public mark a source carries already, at the size it was made.
fn public_in(img: &Image, o: &SignOptions) -> Option<Found> {
    scheme::detect(&img.rgba, img.w, img.h, o.key, None).filter(|f| f.step == 0 && f.z >= ALREADY_Z)
}

/// The mark anyone who knows the author's name can check. The image is given back as it is when it carries it already.
fn sign_public(src: &Image, guard: Option<&[u8]>, packed: Option<&[u8]>, format: Option<&str>, o: &SignOptions, seen: &Seen, e: &mut Entry) -> Result<Image, String> {
    if o.v2_author_key.is_some() && !o.force {
        let fresh = if seen.public.is_none() { public_in(src, o) } else { None };
        if let Some(f) = seen.public.as_ref().unwrap_or(&fresh) {
            (e.cells, e.z) = (f.cells, f.z);
            return Ok(src.clone());
        }
    }
    // the second keyed mark of v1 is left out under v2, whose whole mark is keyed
    let secret = if o.v2_author_key.is_some() { None } else { o.secret };
    let mut img = src.clone();
    let p = scheme::EmbedParams { key: o.key, secret, payload: Payload { mod_id: scheme::mod_id(&o.mod_name), day: o.day }, target_rms: o.target_rms };
    let r = scheme::embed_guarded(&mut img, guard, packed, &p)?;
    e.cells = r.marked;
    if r.marked < MIN_CELLS {
        return Err(format!("{} of its {} cells can carry it (opaque, and {} px clear of any alpha edge), {MIN_CELLS} needed", r.marked, r.cells, scheme::GUARD));
    }
    let after = |f| z_of(&crate::bc::round_trip(&img, f), o.key);
    (e.z, (e.z_bc1, e.z_bc7)) = par::join(|| z_of(&img, o.key), || par::join(|| after(crate::bc::Format::Bc1), || after(crate::bc::Format::Bc7)));
    let (projected, as_) = match format.map(|f| f.to_ascii_uppercase()) {
        Some(f) if f == "DXT1" || f == "DXT5" => (e.z_bc1, f),
        Some(f) if f.contains("8888") => (e.z, f),
        Some(f) => (e.z_bc7, f),
        None => (e.z_bc7, "BC7".to_string()),
    };
    if projected < MIN_Z {
        return Err(format!("the public mark would read z {projected:.1} after {as_}, {MIN_Z} needed (small, busy or flat art)"));
    }
    Ok(img)
}

/// The Mark v2 layer, keyed by the author's secret. The entry's scores become this layer's only when it holds.
#[allow(clippy::too_many_arguments)]
fn sign_keyed(src: &Image, guard: Option<&[u8]>, packed: Option<&[u8]>, format: Option<&str>, o: &SignOptions, k_author: &[u8; crate::v2::KEY_LEN], path: &str, seen: &Seen, e: &mut Entry) -> Result<Image, String> {
    let mut eopts = crate::v2::EmbedOptions::new(crate::v2::mod_id_26(&o.mod_name), "color", path);
    eopts.profile = o.v2_profile;
    eopts.skip_if_already_marked = !o.force;
    eopts.guard_mask = build_edge_guard_mask(src.w, src.h, guard, packed);
    let found = |img: &Image| keyed_in(img, k_author);
    let z = |a: &Option<crate::v2::AttributionResult>| a.as_ref().map_or(0.0, |a| a.z_par);
    let detected = |a: &Option<crate::v2::AttributionResult>| a.as_ref().is_some_and(|a| a.detected);
    let take = |e: &mut Entry, a: &Option<crate::v2::AttributionResult>, salt: u8, mode: crate::v2::CarrierMode| {
        e.v2_ln_e = a.as_ref().map_or(0.0, |a| a.ln_e_value);
        e.cells = a.as_ref().map_or(0, |a| a.n_valid_llr);
        (e.engine, e.v2_salt, e.v2_mode) = ("v2", Some(salt), Some(mode));
    };
    // already carries this mod's keyed mark, whichever carrier holds it: leave it, never lay a second one over it
    if !o.force {
        // what was read before signing still stands when the public mark was there and nothing has been laid since
        let a = match &seen.keyed {
            Some(read) if matches!(seen.public, Some(Some(_))) => read.clone(),
            _ => found(src),
        };
        if let Some(hit) = a.as_ref().filter(|a| a.detected && a.mod_id == Some(eopts.mod_id)) {
            let (salt, mode) = (hit.salt_index.unwrap_or(0), hit.carrier_mode);
            take(e, &a, salt, mode);
            (e.z, e.z_bc1, e.z_bc7) = (z(&a), 0.0, 0.0);
            return Ok(src.clone());
        }
    }
    // what the texture compiles to: the mark has to be there after that, and it is asked about nothing else until it is
    let (compiled, as_) = match format.map(|f| f.to_ascii_uppercase()) {
        Some(f) if f == "DXT1" || f == "DXT5" => (Some(crate::bc::Format::Bc1), f),
        Some(f) if f.contains("8888") => (None, f),
        Some(f) => (Some(crate::bc::Format::Bc7), f),
        None => (Some(crate::bc::Format::Bc7), "BC7".to_string()),
    };
    let after = |img: &Image, f: Option<crate::bc::Format>| f.map(|f| crate::bc::round_trip(img, f));
    // the carrier the texture's size calls for, then the other carriers a detector also tries: a small or mostly clear
    // picture (a card, a weapon's HUD art) often holds the finer one when the size's own does not
    let primary = crate::v2::CarrierMode::select_adaptive(src.w, src.h, &src.rgba);
    let mut modes = vec![primary];
    modes.extend_from_slice(primary.fallback_modes());
    let start_share = eopts.flat_share;
    let mut canvas = crate::v2::Canvas::new(src.w, src.h, &src.rgba, eopts.guard_mask.as_deref())?;
    let room = canvas.room();
    if room.usable == 0 {
        return Err(no_room(&room, &as_, 0.0));
    }
    let mut nearest = 0.0f64;
    for carrier in modes {
        eopts.carrier_override = Some(carrier);
        eopts.flat_share = start_share;
        // the mark eases off flat paint; where that leaves it too weak to be recovered from a crop or a warp, it takes
        // more of the flat paint, up to all of it
        let (img, salt, mode, projected) = loop {
            let (img, salt, mode) = crate::v2::embed_on(&mut canvas, src, k_author, &eopts)?;
            let shipped = after(&img, compiled);
            let projected = found(shipped.as_ref().unwrap_or(&img));
            let strong = detected(&projected) && z(&projected) >= crate::v2::ecc::Z_PAR_FORENSIC_GATE;
            if strong || eopts.flat_share >= 1.0 {
                if !detected(&projected) {
                    nearest = nearest.max(crate::v2::held(shipped.as_ref().unwrap_or(&img), k_author, &eopts, salt, mode)?);
                }
                break (img, salt, mode, projected);
            }
            eopts.flat_share = (eopts.flat_share + 0.2).min(1.0);
        };
        if detected(&projected) {
            // the ways it doesn't ship, for the table
            let read = |f: Option<crate::bc::Format>| if f == compiled { projected.clone() } else { found(after(&img, f).as_ref().unwrap_or(&img)) };
            let (raw, (bc1, bc7)) = par::join(|| read(None), || par::join(|| read(Some(crate::bc::Format::Bc1)), || read(Some(crate::bc::Format::Bc7))));
            take(e, &raw, salt, mode);
            (e.z, e.z_bc1, e.z_bc7) = (z(&raw), z(&bc1), z(&bc7));
            return Ok(img);
        }
    }
    Err(no_room(&room, &as_, nearest))
}

/// The keyed mark a picture carries, as the detector reads it.
fn keyed_in(img: &Image, k_author: &[u8; crate::v2::KEY_LEN]) -> Option<crate::v2::AttributionResult> {
    crate::v2::detect(img, k_author, &crate::v2::DetectOptions::new("color", false)).ok().map(|r| r.attribution)
}

/// Why no carrier of the keyed mark held: how much of the picture could take it, what the rest is, and how near it came.
fn no_room(r: &crate::v2::Room, as_: &str, nearest: f64) -> String {
    let share = |n: usize| 100.0 * n as f64 / r.total.max(1) as f64;
    let lost: Vec<String> = [(r.clear, "clear"), (r.edge, "too near an alpha edge"), (r.dark, "too dark")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{:.0}% {what}", share(n).max(1.0)))
        .collect();
    let lost = lost.join(", ");
    if r.usable == 0 {
        return format!("none of its {} pixels can carry it ({lost})", r.total);
    }
    let gate = crate::v2::ecc::Z_PAR_FAST_GATE;
    let reads = if nearest >= gate {
        format!("too many of its bits are wrong after {as_}")
    } else {
        format!("after {as_} the keyed mark reads z {:.1}, {gate} needed", nearest.max(0.0))
    };
    format!("{} of its {} pixels can carry it{}; {reads}", r.usable, r.total, if lost.is_empty() { String::new() } else { format!(" ({lost})") })
}

/// The coverage the compiled texture will carry: the image's own alpha, and every translucency map the
/// materials pack into it (nearest-resampled to the colour map's size), whichever is lower.
fn guard_alpha(root: &Path, img: &Image, guards: &[String]) -> Result<Option<Vec<u8>>, String> {
    if guards.is_empty() {
        return Ok(None);
    }
    let mut a = img.alpha();
    for g in guards {
        let (t, _) = image::load(&root.join(g))?;
        // a translucency map is read from its first channel (greyscale or RGB grey)
        let lum: Vec<u8> = t.rgba.chunks(4).map(|p| p[0].min(p[3])).collect();
        let r = image::resample_nearest(&lum, t.w, t.h, img.w, img.h);
        for (x, y) in a.iter_mut().zip(r) {
            *x = (*x).min(y);
        }
    }
    Ok(Some(a))
}

/// The material's metalness map, which the compiler packs into this texture's alpha (nearest-resampled).
fn packed_map(root: &Path, img: &Image, packed: &[String]) -> Result<Option<Vec<u8>>, String> {
    let Some(first) = packed.first() else { return Ok(None) };
    let (t, _) = image::load(&root.join(first))?;
    let lum: Vec<u8> = t.rgba.chunks(4).map(|p| p[0]).collect();
    Ok(Some(image::resample_nearest(&lum, t.w, t.h, img.w, img.h)))
}

/// Pixels signed at once: the working room of a source is about 130 bytes a pixel, so this many stay near 3 GB.
pub(crate) const AT_ONCE: usize = 24 << 20;

/// Sources in lots whose pictures are signed together, the largest first: `size` in pixels, and no lot past `AT_ONCE`
/// unless one picture is.
pub(crate) fn lots(sizes: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut order: Vec<(usize, usize)> = sizes.to_vec();
    order.sort_by_key(|&(i, px)| (std::cmp::Reverse(px), i));
    let mut out: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, px) in order {
        match out.iter_mut().find(|l| l.0 + px <= AT_ONCE) {
            Some(l) => {
                l.0 += px;
                l.1.push(i);
            }
            None => out.push((px, vec![i])),
        }
    }
    out.into_iter().map(|l| l.1).collect()
}

/// Sign every colour source of an addon. Idempotent: a source that already carries the mark is left alone. The sources
/// are worked out side by side and reported in the order of their paths; the files are written at the end, once every one
/// of them is known to be good, so a run that stops on an error has changed nothing.
///
/// A source no carrier held in is the slow one, tried again in full at every signing. The manifest keeps what that answer
/// was reached on, so the same art, maps, settings and Magician get the same answer at once. A secret key is not kept in
/// any form: that it is still the one the answer was reached with is shown by a texture of the same manifest that still
/// reads as signed with it. Without one, or with `force`, everything is worked out again.
pub fn sign_addon(root: &Path, o: &SignOptions, mut progress: impl FnMut(&Entry)) -> Result<Vec<Entry>, String> {
    let sources = discover(root)?;
    let mut done: Vec<Option<(Entry, Option<Vec<u8>>)>> = sources.iter().map(|_| None).collect();
    let mut sizes = Vec::new();
    for (i, s) in sources.iter().enumerate() {
        match &s.skip {
            Some(why) => done[i] = Some((skipped(blank(&s.path, &s.role.label(), engine(o)), Skip::ByDesign, why), None)),
            None => sizes.push((i, image::stated_size(&root.join(&s.path)).map_or(0, |(w, h)| w.saturating_mul(h)))),
        }
    }
    let last = Last::read(root, o);
    let settled: Vec<usize> = sizes.iter().map(|s| s.0).filter(|&i| last.answer(root, &sources[i], o).is_some()).collect();
    let mut told = 0;
    let mut tell = |done: &[Option<(Entry, Option<Vec<u8>>)>]| {
        while let Some(Some((e, _))) = done.get(told) {
            progress(e);
            told += 1;
        }
    };
    tell(&done);
    for again in [false, true] {
        if again && last.same_key(done.iter().flatten().map(|d| &d.0), o) {
            for &i in &settled {
                done[i] = last.answer(root, &sources[i], o).map(|e| (e, None));
            }
        }
        let left: Vec<(usize, usize)> = sizes.iter().copied().filter(|&(i, _)| done[i].is_none() && (again || !settled.contains(&i))).collect();
        for lot in lots(&left) {
            for (&i, one) in lot.iter().zip(par::map(&lot, |&i| sign_source(root, &sources[i], o, &last))) {
                done[i] = Some(one.map_err(|e| format!("{e}. No file was changed"))?);
            }
            tell(&done);
        }
        tell(&done);
    }
    let mut out = Vec::new();
    for (e, bytes) in done.into_iter().flatten() {
        if let Some(b) = bytes.filter(|_| !o.dry_run) {
            replace(&root.join(&e.path), &b)?;
        }
        out.push(e);
    }
    Ok(out)
}

/// How the notes of a source start that has the public mark, and no keyed one because none held.
const PUBLIC_ONLY: &str = "public mark only";

/// All that decides whether a carrier holds in a source, but the secret key: its bytes and its maps', what it compiles to,
/// how it is asked to be signed, and the Magician asking.
fn settled_on(root: &Path, s: &Source, o: &SignOptions, bytes: &[u8]) -> u64 {
    let mut h = Fnv::default();
    let how = format!("{} {} {:?} {:?} {} {:016x} {:?}", env!("CARGO_PKG_VERSION"), engine(o), o.v2_profile, s.format, o.mod_name, o.key.0, o.target_rms);
    for part in [how.as_bytes(), bytes] {
        h.add(part);
    }
    for map in s.guards.iter().chain(&s.packed).chain(&s.normals) {
        h.add(map.as_bytes());
        h.add(&std::fs::read(root.join(map)).unwrap_or_default());
    }
    h.0.max(1)
}

/// How much of a source's signed z must still read after the file changes before it is re-signed automatically.
/// Below this share (e.g. after painting over or blurring a signed texture), `sign` refreshes the mark instead of
/// returning `already`; above it, `already` keeps the original signed z in the manifest so gentle edits cannot slowly
/// erode the baseline.
const RE_SIGN_SHARE: f64 = 0.75;

#[derive(Clone, Copy)]
struct Baseline {
    z: f64,
    ln_e: Option<f64>,
    public_z: Option<f64>,
}

/// The last signing, as its manifest has it.
#[derive(Default)]
struct Last {
    engine_v2: bool,
    rows: BTreeMap<String, ManifestLine>,
}

impl Last {
    fn read(root: &Path, o: &SignOptions) -> Last {
        if o.force {
            return Last::default();
        }
        let Ok(text) = std::fs::read_to_string(root.join(MANIFEST)) else {
            return Last::default();
        };
        let engine_v2 = text.lines().any(|l| l.starts_with("# key ") && l.contains("| engine v2"));
        let rows = text.lines().filter(|l| !l.starts_with('#')).filter_map(manifest_line).map(|l| (l.path.clone(), l)).collect();
        Last { engine_v2, rows }
    }

    /// The baseline scores a source was signed at under the same engine, when its file bytes have changed since.
    fn baseline_if_changed(&self, path: &str, hash: u64, o: &SignOptions) -> Option<Baseline> {
        if self.engine_v2 != o.v2_author_key.is_some() {
            return None;
        }
        let l = self.rows.get(path)?;
        if l.hash == hash || l.status == Status::Skipped.word() || l.z <= 0.0 {
            return None;
        }
        if o.v2_author_key.is_some() && l.note.starts_with(PUBLIC_ONLY) {
            return None;
        }
        Some(Baseline { z: l.z, ln_e: l.ln_e(), public_z: l.public_z() })
    }

    /// What it found for a source where no carrier held, if nothing that went into it has changed.
    fn answer(&self, root: &Path, s: &Source, o: &SignOptions) -> Option<Entry> {
        let l = self.rows.get(&s.path).filter(|l| l.settled != 0)?;
        let bytes = std::fs::read(root.join(&s.path)).ok()?;
        if settled_on(root, s, o, &bytes) != l.settled {
            return None;
        }
        let mut e = blank(&s.path, &s.role.label(), engine(o));
        (e.size, e.cells, e.z, e.note, e.settled, e.remembered) = (l.size, l.cells, l.z, l.note.clone(), l.settled, true);
        if l.status == Status::Skipped.word() {
            e.skip = Some(Skip::Limit);
        } else {
            (e.status, e.hash) = (Status::Already, l.hash);
        }
        Some(e)
    }

    /// Was it signed with this secret? Shown by a texture it signed that is unchanged and reads as signed with it now.
    /// The public key is a name, and part of `settled_on`.
    fn same_key<'a>(&self, now: impl Iterator<Item = &'a Entry>, o: &SignOptions) -> bool {
        o.v2_author_key.is_none()
            || now.filter(|e| e.status == Status::Already && e.v2_salt.is_some()).any(|e| {
                self.rows.get(&e.path).is_some_and(|l| l.hash == e.hash && l.status != Status::Skipped.word() && !l.note.starts_with(PUBLIC_ONLY))
            })
    }
}

/// Put `bytes` in the place of a file in one step: written beside it, then moved over it, so a run that is stopped leaves
/// the art as it was or as signed, never half a file.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let say = |e: std::io::Error| format!("{}: {e}", path.display());
    // through a link to the file it names, not over the link
    let path = std::fs::canonicalize(path).map_err(say)?;
    let beside = path.with_extension(format!("{}.signing", image::ext(&path.to_string_lossy())));
    std::fs::write(&beside, bytes).and_then(|_| std::fs::rename(&beside, &path)).map_err(|e| {
        let _ = std::fs::remove_file(&beside);
        say(e)
    })
}

fn engine(o: &SignOptions) -> &'static str {
    if o.v2_author_key.is_some() { "v2" } else { "v1" }
}

/// One colour source: its entry, and the file's new bytes when it is signed now. Nothing is written.
fn sign_source(root: &Path, s: &Source, o: &SignOptions, last: &Last) -> Result<(Entry, Option<Vec<u8>>), String> {
    let role = s.role.label();
    let path = root.join(&s.path);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let hash = fnv64(&bytes);
    let (img, container) = match image::decode(&s.path, &bytes) {
        Ok(x) => x,
        Err(err) => return Ok((skipped(blank(&s.path, &role, engine(o)), Skip::File, &err), None)),
    };
    let mut seen = Seen::default();
    let mut degraded: Option<String> = None;
    if !o.force {
        let already = |cells: usize, z: f64, note: String| {
            let mut e = blank(&s.path, &role, engine(o));
            (e.status, e.hash, e.size, e.cells, e.z, e.note) = (Status::Already, hash, (img.w, img.h), cells, z, note);
            e
        };
        let prev = last.baseline_if_changed(&s.path, hash, o);
        let raw_public = scheme::detect(&img.rgba, img.w, img.h, o.key, None).filter(|f| f.step == 0);
        let public = raw_public.clone().filter(|f| f.z >= ALREADY_Z);
        if let Some(k_author) = o.v2_author_key {
            // A Mark v2 layer laid over the public mark can nudge its z slightly below ALREADY_Z while `verify` still
            // reads it as marked (p <= 1e-9). Keep it `already` when the keyed mark is also intact and not weakened.
            let v2_public = public.as_ref().or_else(|| raw_public.as_ref().filter(|f| f.log10_p <= SIGNED_LOG10_P));
            if v2_public.is_some() || prev.is_some() {
                let keyed = keyed_in(&img, &k_author);
                if let Some(a) = keyed.as_ref().filter(|a| a.detected && a.mod_id == Some(crate::v2::mod_id_26(&o.mod_name))) {
                    let dropped = prev.and_then(|b| {
                        if b.ln_e.is_some_and(|l| l > 0.0 && a.ln_e_value < RE_SIGN_SHARE * l) {
                            Some(format!("ln_e {:.1} to {:.1}", b.ln_e.unwrap(), a.ln_e_value))
                        } else if a.z_par < RE_SIGN_SHARE * b.z {
                            Some(format!("z {:.1} to {:.1}", b.z, a.z_par))
                        } else if let (Some(bp), Some(f)) = (b.public_z.filter(|&p| p > 0.0), v2_public) {
                            (f.z < RE_SIGN_SHARE * bp).then(|| format!("public z {:.1} to {:.1}", bp, f.z))
                        } else {
                            None
                        }
                    });
                    if let Some(drop_msg) = dropped {
                        degraded = Some(drop_msg);
                    } else if let Some(f) = v2_public {
                        let keep_lne = prev.and_then(|b| b.ln_e).map_or(a.ln_e_value, |b| b.max(a.ln_e_value));
                        let keep_pub = prev.and_then(|b| b.public_z).map_or(f.z, |b| b.max(f.z));
                        let note = format!("v2 mod {:07x}, salt {}, ln_e {:.1}, public mark z {:.0} under it", a.mod_id.unwrap_or(0), a.salt_index.unwrap_or(0), keep_lne, keep_pub);
                        let mut e = already(a.n_valid_llr, prev.map_or(a.z_par, |b| b.z.max(a.z_par)), note);
                        (e.v2_salt, e.v2_mode, e.v2_ln_e) = (a.salt_index, Some(a.carrier_mode), a.ln_e_value);
                        return Ok((e, None));
                    }
                }
                seen.keyed = Some(keyed);
            }
        } else if let Some(f) = public.as_ref() {
            if let Some(b) = prev.filter(|b| f.z < RE_SIGN_SHARE * b.z) {
                degraded = Some(format!("z {:.1} to {:.1}", b.z, f.z));
            } else {
                let note = f.payload.map_or(String::new(), |p| format!("mod {:04x}, signed {}", p.mod_id.value, scheme::date_text(p.day.value)));
                return Ok((already(f.cells, prev.map_or(f.z, |b| b.z.max(f.z)), note), None));
            }
        }
        seen.public = Some(public);
    }
    let guard = guard_alpha(root, &img, &s.guards)?;
    let packed = packed_map(root, &img, &s.packed)?;
    let forced;
    let opts = if degraded.is_some() {
        forced = SignOptions { force: true, ..o.clone() };
        &forced
    } else {
        o
    };
    let (signed, mut e) = sign_seen(&img, guard.as_deref(), packed.as_deref(), s.format.as_deref(), opts, &s.path, &role, &seen);
    if let Some(drop_msg) = degraded {
        let why = format!("re-signed (mark weakened from {drop_msg})");
        e.note = if e.note.is_empty() { why } else { format!("{}; {why}", e.note) };
    }
    if o.v2_author_key.is_some() {
        if let Some(np) = s.normals.first() {
            if let Ok((nimg, _)) = image::load(&root.join(np)) {
                if let Ok((_, sign)) = crate::v2::normal_holonomy_chirality_encoded(nimg.w, nimg.h, &nimg.rgba, crate::v2::NormalEncoding::TangentRgb) {
                    e.normal_chirality = Some(sign);
                    let ch_tag = format!("normal_chirality={sign:+}");
                    e.note = if e.note.is_empty() { ch_tag } else { format!("{}; {ch_tag}", e.note) };
                }
            }
        }
    }
    if !s.guards.is_empty() {
        e.note = format!("{}{}alpha guard from {}", e.note, if e.note.is_empty() { "" } else { "; " }, s.guards.join(", "));
    }
    if !s.packed.is_empty() {
        e.note = format!("{}{}clear of the edges of {} (packed into alpha)", e.note, if e.note.is_empty() { "" } else { "; " }, s.packed.join(", "));
    }
    if e.status == Status::Already {
        e.hash = fnv64(&bytes);
    }
    // the answer is about the file as it is left: a public mark laid now is part of what the next signing finds
    let held_none = e.skip == Some(Skip::Limit) || e.note.starts_with(PUBLIC_ONLY);
    let settle = |bytes: &[u8]| if held_none { settled_on(root, s, o, bytes) } else { 0 };
    let Some(si) = signed else {
        e.settled = settle(&bytes);
        return Ok((e, None));
    };
    match image::encode(&si, &container) {
        Ok(b) => {
            // the file must still decode to the signed pixels, alpha untouched
            let (back, _) = image::decode(&s.path, &b).map_err(|err| format!("{}: re-read failed: {err}", s.path))?;
            if back.rgba != si.rgba || back.alpha() != img.alpha() {
                return Err(format!("{}: the re-encoded file does not read back as signed", s.path));
            }
            (e.hash, e.settled) = (fnv64(&b), settle(&b));
            Ok((e, Some(b)))
        }
        Err(err) => Ok((skipped(e, Skip::File, &err), None)),
    }
}

fn fmt_f(x: f64) -> String {
    if x.is_finite() {
        format!("{x:.2}")
    } else {
        "inf".into()
    }
}

/// Write the sidecar manifest: one line per colour source.
/// `also` are further lines for it, after the sources. A manifest that says all of this already, whenever it was
/// written, is left as it is: signing again changes no file, so nothing is compiled again for it.
pub fn write_manifest(root: &Path, entries: &[Entry], o: &SignOptions, key_name: &str, also: &[String]) -> Result<PathBuf, String> {
    let mut t = String::new();
    t.push_str("# magician sign: the colour sources this addon's maker's mark lives in. Written by `magician sign`; read by\n");
    t.push_str("# `magician build` and `release` to check the sources are still signed. Do not hand-edit.\n");
    let v2_tag = if o.v2_author_key.is_some() {
        let prof = match o.v2_profile {
            crate::v2::MarkProfile::Stealth => "stealth",
            crate::v2::MarkProfile::Fortress => "fortress",
        };
        format!(" | engine v2 ({prof}) | mod26 {:07x}", crate::v2::mod_id_26(&o.mod_name))
    } else {
        String::new()
    };
    t.push_str(&format!(
        "# key {key_name} (public identity) | mod {} ({:04x}) | date {} | secondary key {}{v2_tag}\n",
        o.mod_name,
        scheme::mod_id(&o.mod_name),
        scheme::date_text(o.day),
        if o.secret.is_some() { "yes" } else { "no" }
    ));
    t.push_str("# path\tstatus\tfnv64\tsize\tcells\tz\tz_bc1\tz_bc7\tpsnr_db\tde2000_mean\tde2000_max\tde2000_mips\tmax_levels\trole\tsettled\tnote\n");
    for e in entries {
        t.push_str(&format!(
            "{}\t{}\t{:016x}\t{}x{}\t{}\t{:.1}\t{:.1}\t{:.1}\t{}\t{:.3}\t{:.3}\t{:.3}\t{}\t{}\t{:016x}\t{}\n",
            e.path,
            e.status.word(),
            e.hash,
            e.size.0,
            e.size.1,
            e.cells,
            e.z,
            e.z_bc1,
            e.z_bc7,
            fmt_f(e.psnr),
            e.de_mean,
            e.de_max,
            e.de_mips,
            e.max_abs,
            e.role,
            e.settled,
            e.note
        ));
    }
    for l in also {
        t.push_str(l);
        t.push('\n');
    }
    let p = root.join(MANIFEST);
    if std::fs::read_to_string(&p).is_ok_and(|old| says(&old) == says(&t)) {
        return Ok(p);
    }
    std::fs::write(&p, t).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(p)
}

/// What a manifest says, without the day it was written and what was measured while signing: a source signed that day
/// is `already` signed the next.
fn says(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| match l.strip_prefix("# key ").and_then(|k| k.split_once(" | date ")) {
            Some((key, rest)) => format!("{key} {}", rest.split_once(" | ").map_or("", |r| r.1)),
            None if l.starts_with('#') => l.to_string(),
            None => match manifest_line(l) {
                Some(m) if m.status == Status::Skipped.word() => format!("{} {:016x} {}", m.path, m.settled, m.note),
                Some(m) => format!("{} {:016x} {:016x} {}", m.path, m.hash, m.settled, m.note.starts_with(PUBLIC_ONLY)),
                None => l.to_string(),
            },
        })
        .collect()
}

/// The key and mod name an addon's manifest says it was signed with (its `# key K (public identity) | mod M (..)`
/// header line), so a check after the build verifies with the key that signed, not a guess.
pub fn manifest_key(root: &Path) -> Option<(String, String)> {
    let t = std::fs::read_to_string(root.join(MANIFEST)).ok()?;
    manifest_key_of(&t)
}

pub fn manifest_key_of(text: &str) -> Option<(String, String)> {
    let line = text.lines().find_map(|l| l.strip_prefix("# key "))?;
    let (key, rest) = line.split_once(" (public identity) | mod ")?;
    let name = rest.split(" (").next()?.trim();
    (!key.trim().is_empty()).then(|| (key.trim().to_string(), name.to_string()))
}

#[derive(Clone, Debug)]
pub struct ManifestLine {
    pub path: String,
    pub status: String,
    pub hash: u64,
    pub size: (usize, usize),
    pub cells: usize,
    pub z: f64,
    /// See `Entry::settled`; 0 in a manifest from before it was kept.
    pub settled: u64,
    pub note: String,
}

impl ManifestLine {
    fn note_number(&self, prefix: &str) -> Option<f64> {
        let tail = self.note.split_once(prefix)?.1;
        let end = tail.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(tail.len());
        tail[..end].parse().ok()
    }
    fn ln_e(&self) -> Option<f64> {
        self.note_number("ln_e ")
    }
    fn public_z(&self) -> Option<f64> {
        self.note_number("public mark z ")
    }
}

pub fn read_manifest(root: &Path) -> Option<Vec<ManifestLine>> {
    let t = std::fs::read_to_string(root.join(MANIFEST)).ok()?;
    Some(t.lines().filter(|l| !l.starts_with('#')).filter_map(manifest_line).collect())
}

fn manifest_line(l: &str) -> Option<ManifestLine> {
    let c: Vec<&str> = l.split('\t').collect();
    let hex = |s: &str| u64::from_str_radix(s, 16).ok();
    Some(ManifestLine {
        path: c.first()?.to_string(),
        status: c.get(1)?.to_string(),
        hash: hex(c.get(2)?)?,
        size: c.get(3).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((0, 0)),
        cells: c.get(4).and_then(|s| s.parse().ok()).unwrap_or(0),
        z: c.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.0),
        settled: if c.len() == 16 { hex(c[14]).unwrap_or(0) } else { 0 },
        note: c.last()?.to_string(),
    })
}

/// Are the sources still the files that were signed?
#[derive(Default, Debug)]
pub struct SourceCheck {
    pub manifest: bool,
    pub signed: Vec<String>,
    /// Signed once, since overwritten (a generator re-ran): needs `magician sign` again.
    pub changed: Vec<String>,
    pub missing: Vec<String>,
    /// Colour sources the manifest does not know (new since signing).
    pub new: Vec<String>,
    pub skipped: usize,
}

pub fn check_sources(root: &Path) -> SourceCheck {
    let mut c = SourceCheck::default();
    let Some(m) = read_manifest(root) else { return c };
    c.manifest = true;
    let known: BTreeSet<String> = m.iter().map(|l| l.path.clone()).collect();
    for l in &m {
        match l.status.as_str() {
            "signed" | "already" => match std::fs::read(root.join(&l.path)) {
                Ok(b) if fnv64(&b) == l.hash => c.signed.push(l.path.clone()),
                Ok(_) => c.changed.push(l.path.clone()),
                Err(_) => c.missing.push(l.path.clone()),
            },
            _ => c.skipped += 1,
        }
    }
    if let Ok(srcs) = discover(root) {
        for s in srcs {
            if !known.contains(&s.path) {
                c.new.push(s.path);
            }
        }
    }
    c
}

// ---------------------------------------------------------------------------------------------- verification

#[derive(Clone, Debug)]
pub struct TexResult {
    pub path: String,
    pub w: usize,
    pub h: usize,
    pub format: &'static str,
    pub found: Option<Found>,
    pub v2: Option<crate::v2::AttributionResult>,
    pub note: Option<String>,
}

impl TexResult {
    pub fn signed(&self) -> bool {
        self.v2.as_ref().is_some_and(|a| a.detected)
            || self.found.as_ref().is_some_and(|f| f.log10_p <= SIGNED_LOG10_P)
    }
}

/// Formats that can carry colour (normal maps and single-channel masks are ATI1N/ATI2N; BC6H is HDR).
pub fn colour_format(f: u8) -> bool {
    matches!(f, 1 | 2 | 4 | 20 | 28)
}

/// The compiler's edit-info (the RED2 block, LZ4 KV3) names this conversion when it stored a DXT5 texture as YCoCg (Panorama's
/// image-list route does it for small images such as the HUD's vertical portrait).
/// Mip 0 as RGBA8, undoing YCoCg storage (Y in alpha, Co and Cg in red and green, the scale in blue: van
/// Waveren and Castaño's YCoCg-DXT5, as Source 2 Viewer decodes it).
/// Inspects only parsed `RED2`/`REDI` KV3 metadata (never raw pixel payloads).
pub fn is_ycocg(data: &[u8]) -> bool {
    const NEEDLE: &[u8] = b"YCoCg Conversion";
    if [b"RED2", b"REDI"]
        .iter()
        .any(|t| matches!(resource::kv3_block(data, t), Some(Ok(kv)) if kv.to_text().contains("YCoCg Conversion")))
    {
        return true;
    }
    let Ok(res) = resource::parse(data) else { return false };
    [b"RED2", b"REDI"].iter().any(|t| {
        res.block(t).is_some_and(|b| {
            resource::block_bytes(data, b).windows(NEEDLE.len()).any(|w| w == NEEDLE)
        })
    })
}

pub fn decode_colour(data: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    decode_mip(data, 0)
}

/// Any mip as RGBA8, YCoCg undone.
pub fn decode_mip(data: &[u8], mip: u32) -> Option<(usize, usize, Vec<u8>)> {
    let (w, h, mut px) = resource::pixels::decode(data, mip)?;
    if is_ycocg(data) {
        for p in px.chunks_mut(4) {
            let s = ((p[2] >> 3) + 1) as f64;
            let co = (p[0] as f64 - 128.0) / s;
            let cg = (p[1] as f64 - 128.0) / s;
            let y = p[3] as f64;
            let c = |v: f64| v.round().clamp(0.0, 255.0) as u8;
            p.copy_from_slice(&[c(y + co - cg), c(y + cg), c(y - co - cg), 255]);
        }
    }
    Some((w, h, px))
}

/// Decode a compiled texture's top mip and detect (Mark v1).
pub fn verify_vtex(path: &str, data: &[u8], key: Key, secret: Option<Key>) -> Option<TexResult> {
    verify_vtex_with_v2(path, data, key, secret, None, false)
}

/// Decode a compiled texture's top mip and detect both marks: the public one, and Mark v2 when `v2_author_key` is
/// given. Sprite-sheet flipbooks are left out.
pub fn verify_vtex_with_v2(
    path: &str,
    data: &[u8],
    key: Key,
    secret: Option<Key>,
    v2_author_key: Option<&[u8; crate::v2::KEY_LEN]>,
    forensic: bool,
) -> Option<TexResult> {
    let t = resource::texture::info(data)?;
    let mut r = TexResult {
        path: path.into(),
        w: t.width as usize,
        h: t.height as usize,
        format: t.format_name(),
        found: None,
        v2: None,
        note: None,
    };
    if !colour_format(t.format) {
        r.note = Some("not a colour format".into());
        return Some(r);
    }
    if resource::sheet::sheet(data).ok().flatten().is_some() {
        r.note = Some("sprite sheet (packed animation frames)".into());
        return Some(r);
    }
    match decode_colour(data) {
        Some((w, h, px)) => {
            if let Some(k_author) = v2_author_key {
                let mut img = Image::new(w, h, px.clone());
                let dopts = crate::v2::DetectOptions::new("color", forensic);
                let read = |img: &Image| crate::v2::detect(img, k_author, &dopts).ok().map(|rep| rep.attribution);
                r.v2 = read(&img);
                // a compiled colour texture's alpha is not always coverage: a material's metalness is packed there, and
                // the keyed detector skips the colour under a low alpha. Where that finds nothing, read the colour whole
                if !r.v2.as_ref().is_some_and(|a| a.detected) && img.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 16) {
                    img.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
                    if let Some(whole) = read(&img).filter(|a| a.detected) {
                        r.v2 = Some(whole);
                    }
                }
            }
            r.found = scheme::detect(&px, w, h, key, secret);
            if r.found.is_none() && r.v2.is_none() {
                r.note = Some("too small for the cell grid".into());
            }
        }
        None => r.note = Some("pixels not decodable (compressed mips or unknown layout)".into()),
    }
    Some(r)
}

/// Pool every result's canonical-grid weights.
pub fn pool<'a>(results: impl Iterator<Item = &'a TexResult>) -> Pool {
    let mut p = Pool::default();
    for r in results {
        if let Some(w) = r.found.as_ref().and_then(|f| f.canonical.as_ref()) {
            p.add(w);
        }
    }
    p
}

/// A compiled texture's colour source: `<stem>_<ext>_<hash8>.vtex_c` (a material's image),
/// `<stem>_<ext>.vtex_c` (an image list), `<stem>.vtex_c` (a `.vtex`), matched against the manifest's paths.
pub fn source_for_output(out: &str, sources: &BTreeMap<String, String>) -> Option<String> {
    let base = out.strip_suffix(".vtex_c")?.to_ascii_lowercase();
    let parts: Vec<&str> = base.split('_').collect();
    let hashed = parts.last().is_some_and(|h| h.len() == 8 && h.chars().all(|c| c.is_ascii_hexdigit()));
    let body = if hashed { parts[..parts.len() - 1].join("_") } else { base.clone() };
    for ext in ["png", "tga", "psd"] {
        if let Some(stem) = body.strip_suffix(&format!("_{ext}")) {
            if let Some(s) = sources.get(&format!("{stem}.{ext}")) {
                return Some(s.clone());
            }
        }
    }
    // a .vtex compiles to the same name; its input is in the manifest note-free map under the vtex path
    sources.get(&format!("{body}.vtex")).cloned()
}
