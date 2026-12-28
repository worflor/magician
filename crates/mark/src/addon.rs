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
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for x in b {
        h ^= *x as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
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
    pub engine: &'static str,
    pub v2_salt: Option<u8>,
    pub v2_mode: Option<crate::v2::CarrierMode>,
    pub v2_ln_e: f64,
    pub normal_chirality: Option<i8>,
}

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
            for i in 0..n {
                if g[i] < 255 {
                    bad[i] = true;
                    any_bad = true;
                }
            }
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
    let mut e = Entry {
        path: path.into(),
        role: role.into(),
        status: Status::Skipped,
        hash: 0,
        size: (src.w, src.h),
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
        engine: "v1",
        v2_salt: None,
        v2_mode: None,
        v2_ln_e: 0.0,
        normal_chirality: None,
    };
    // the public mark goes in first, so anyone can check a signed skin by its author's name; the keyed one sits on top
    let public = sign_public(src, guard, packed, format, o, &mut e);
    let signed = match o.v2_author_key {
        None => public,
        Some(k_author) => match sign_keyed(public.as_ref().unwrap_or(src), guard, packed, format, o, &k_author, path, &mut e) {
            Ok(img) => {
                e.note = match &public {
                    Ok(_) => format!("public mark z {:.0} under it", z_of(&img, o.key)),
                    Err(why) => format!("no public mark: {why}"),
                };
                Ok(img)
            }
            Err(why) => {
                if public.is_ok() {
                    e.note = format!("public mark only: {why}");
                }
                public.map_err(|_| why)
            }
        },
    };
    let img = match signed {
        Ok(img) => img,
        Err(why) => {
            e.note = why;
            return (None, e);
        }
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
        a = metrics::mip(&a);
        b = metrics::mip(&b);
        e.de_mips = e.de_mips.max(metrics::diff(&a, &b).de_mean);
    }
    e.status = Status::Signed;
    (Some(img), e)
}

/// The mark anyone who knows the author's name can check. The image is given back as it is when it carries it already.
fn sign_public(src: &Image, guard: Option<&[u8]>, packed: Option<&[u8]>, format: Option<&str>, o: &SignOptions, e: &mut Entry) -> Result<Image, String> {
    if o.v2_author_key.is_some() && !o.force {
        if let Some(f) = scheme::detect(&src.rgba, src.w, src.h, o.key, None).filter(|f| f.step == 0 && f.z >= ALREADY_Z) {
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
        return Err(format!("{} markable cells (opaque, clear of alpha edges), {} needed: too small to carry the mark", r.marked, MIN_CELLS));
    }
    e.z = z_of(&img, o.key);
    e.z_bc1 = z_of(&crate::bc::round_trip(&img, crate::bc::Format::Bc1), o.key);
    e.z_bc7 = z_of(&crate::bc::round_trip(&img, crate::bc::Format::Bc7), o.key);
    let (projected, as_) = match format.map(|f| f.to_ascii_uppercase()) {
        Some(f) if f == "DXT1" || f == "DXT5" => (e.z_bc1, f),
        Some(f) if f.contains("8888") => (e.z, f),
        Some(f) => (e.z_bc7, f),
        None => (e.z_bc7, "BC7".to_string()),
    };
    if projected < MIN_Z {
        return Err(format!("projected z {projected:.1} after {as_} is under {MIN_Z}: too small, busy or flat to carry a mark provable on its own"));
    }
    Ok(img)
}

/// The Mark v2 layer, keyed by the author's secret. The entry's scores become this layer's only when it holds.
#[allow(clippy::too_many_arguments)]
fn sign_keyed(src: &Image, guard: Option<&[u8]>, packed: Option<&[u8]>, format: Option<&str>, o: &SignOptions, k_author: &[u8; crate::v2::KEY_LEN], path: &str, e: &mut Entry) -> Result<Image, String> {
    let mut eopts = crate::v2::EmbedOptions::new(crate::v2::mod_id_26(&o.mod_name), "color", path);
    eopts.profile = o.v2_profile;
    eopts.skip_if_already_marked = !o.force;
    eopts.guard_mask = build_edge_guard_mask(src.w, src.h, guard, packed);
    let dopts = crate::v2::DetectOptions::new("color", false);
    let found = |img: &Image| crate::v2::detect(img, k_author, &dopts).ok().map(|r| r.attribution);
    let format = format.map(|f| f.to_ascii_uppercase());
    let z = |a: &Option<crate::v2::AttributionResult>| a.as_ref().map_or(0.0, |a| a.z_par);
    let detected = |a: &Option<crate::v2::AttributionResult>| a.as_ref().is_some_and(|a| a.detected);
    let take = |e: &mut Entry, a: &Option<crate::v2::AttributionResult>, salt: u8, mode: crate::v2::CarrierMode| {
        e.v2_ln_e = a.as_ref().map_or(0.0, |a| a.ln_e_value);
        e.cells = a.as_ref().map_or(0, |a| a.n_valid_llr);
        (e.engine, e.v2_salt, e.v2_mode) = ("v2", Some(salt), Some(mode));
    };
    // already carries this mod's keyed mark, whichever carrier holds it: leave it, never lay a second one over it
    if !o.force {
        let a = found(src);
        if let Some(hit) = a.as_ref().filter(|a| a.detected && a.mod_id == Some(eopts.mod_id)) {
            let (salt, mode) = (hit.salt_index.unwrap_or(0), hit.carrier_mode);
            take(e, &a, salt, mode);
            (e.z, e.z_bc1, e.z_bc7) = (z(&a), 0.0, 0.0);
            return Ok(src.clone());
        }
    }
    // the carrier the texture's size calls for, then the other carriers a detector also tries: a small or mostly clear
    // picture (a card, a weapon's HUD art) often holds the finer one when the size's own does not
    let primary = crate::v2::CarrierMode::select_adaptive(src.w, src.h, &src.rgba);
    let mut modes = vec![primary];
    modes.extend_from_slice(primary.fallback_modes());
    let start_share = eopts.flat_share;
    let mut first_miss: Option<(f64, f64)> = None;
    for carrier in modes {
        eopts.carrier_override = Some(carrier);
        eopts.flat_share = start_share;
        // the mark eases off flat paint; where that leaves it too weak to be recovered from a crop or a warp, it takes
        // more of the flat paint, up to all of it
        let (img, salt, mode, raw, bc1, bc7, held) = loop {
            let (img, salt, mode) = crate::v2::embed(src, k_author, &eopts)?;
            let raw = found(&img);
            let bc1 = found(&crate::bc::round_trip(&img, crate::bc::Format::Bc1));
            let bc7 = found(&crate::bc::round_trip(&img, crate::bc::Format::Bc7));
            let projected = match format.as_deref() {
                Some("DXT1" | "DXT5") => &bc1,
                Some(f) if f.contains("8888") => &raw,
                _ => &bc7,
            };
            let strong = detected(projected) && z(projected) >= crate::v2::ecc::Z_PAR_FORENSIC_GATE;
            if strong || eopts.flat_share >= 1.0 {
                let held = detected(projected);
                break (img, salt, mode, raw, bc1, bc7, held);
            }
            eopts.flat_share = (eopts.flat_share + 0.2).min(1.0);
        };
        if held {
            take(e, &raw, salt, mode);
            (e.z, e.z_bc1, e.z_bc7) = (z(&raw), z(&bc1), z(&bc7));
            return Ok(img);
        }
        first_miss.get_or_insert((z(&raw), z(&bc7)));
    }
    let (raw, bc7) = first_miss.unwrap_or((0.0, 0.0));
    Err(format!("the keyed mark didn't survive the texture's compression (z {raw:.1}, after BC7 {bc7:.1}) in any carrier"))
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

/// Sign every colour source of an addon. Idempotent: a source that already carries the mark is left alone.
pub fn sign_addon(root: &Path, o: &SignOptions, mut progress: impl FnMut(&Entry)) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    for s in discover(root)? {
        let role = s.role.label();
        let blank = |note: String| Entry {
            path: s.path.clone(),
            role: role.clone(),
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
            note,
            engine: if o.v2_author_key.is_some() { "v2" } else { "v1" },
            v2_salt: None,
            v2_mode: None,
            v2_ln_e: 0.0,
            normal_chirality: None,
        };
        if let Some(why) = &s.skip {
            let e = blank(why.clone());
            progress(&e);
            out.push(e);
            continue;
        }
        let path = root.join(&s.path);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (img, container) = match image::decode(&s.path, &bytes) {
            Ok(x) => x,
            Err(err) => {
                let e = blank(err);
                progress(&e);
                out.push(e);
                continue;
            }
        };
        if !o.force {
            let public = scheme::detect(&img.rgba, img.w, img.h, o.key, None).filter(|f| f.step == 0 && f.z >= ALREADY_Z);
            if let Some(k_author) = o.v2_author_key.filter(|_| public.is_some()) {
                let want_mod_id = crate::v2::mod_id_26(&o.mod_name);
                if let Ok(rep) = crate::v2::detect(&img, &k_author, &crate::v2::DetectOptions::new("color", false)) {
                    if rep.attribution.detected && rep.attribution.mod_id == Some(want_mod_id) {
                        let mut e = blank(String::new());
                        e.status = Status::Already;
                        e.hash = fnv64(&bytes);
                        e.size = (img.w, img.h);
                        e.cells = rep.attribution.n_valid_llr;
                        e.z = rep.attribution.z_par;
                        e.v2_salt = rep.attribution.salt_index;
                        e.v2_mode = Some(rep.attribution.carrier_mode);
                        e.v2_ln_e = rep.attribution.ln_e_value;
                        if let Some(mid) = rep.attribution.mod_id {
                            e.note = format!("v2 mod {:07x}, salt {}, ln_e {:.1}", mid, rep.attribution.salt_index.unwrap_or(0), rep.attribution.ln_e_value);
                        }
                        progress(&e);
                        out.push(e);
                        continue;
                    }
                }
            } else if let Some(f) = public.filter(|_| o.v2_author_key.is_none()) {
                let mut e = blank(String::new());
                e.status = Status::Already;
                e.hash = fnv64(&bytes);
                e.size = (img.w, img.h);
                e.cells = f.cells;
                e.z = f.z;
                if let Some(p) = f.payload {
                    e.note = format!("mod {:04x}, signed {}", p.mod_id.value, scheme::date_text(p.day.value));
                }
                progress(&e);
                out.push(e);
                continue;
            }
        }
        let guard = guard_alpha(root, &img, &s.guards)?;
        let packed = packed_map(root, &img, &s.packed)?;
        let (signed, mut e) = sign_image(&img, guard.as_deref(), packed.as_deref(), s.format.as_deref(), o, &s.path, &role);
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
        if let Some(si) = signed {
            match image::encode(&si, &container) {
                Ok(b) => {
                    // the written file must still decode to the signed pixels, alpha untouched
                    let (back, _) = image::decode(&s.path, &b).map_err(|err| format!("{}: re-read failed: {err}", s.path))?;
                    if back.rgba != si.rgba || back.alpha() != img.alpha() {
                        return Err(format!("{}: the re-encoded file does not read back as signed", s.path));
                    }
                    e.hash = fnv64(&b);
                    if !o.dry_run {
                        std::fs::write(&path, &b).map_err(|err| format!("{}: {err}", path.display()))?;
                    }
                }
                Err(err) => {
                    e.status = Status::Skipped;
                    e.note = err;
                }
            }
        }
        progress(&e);
        out.push(e);
    }
    Ok(out)
}

fn fmt_f(x: f64) -> String {
    if x.is_finite() {
        format!("{x:.2}")
    } else {
        "inf".into()
    }
}

/// Write the sidecar manifest: one line per colour source.
pub fn write_manifest(root: &Path, entries: &[Entry], o: &SignOptions, key_name: &str) -> Result<PathBuf, String> {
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
    t.push_str("# path\tstatus\tfnv64\tsize\tcells\tz\tz_bc1\tz_bc7\tpsnr_db\tde2000_mean\tde2000_max\tde2000_mips\tmax_levels\trole\tnote\n");
    for e in entries {
        t.push_str(&format!(
            "{}\t{}\t{:016x}\t{}x{}\t{}\t{:.1}\t{:.1}\t{:.1}\t{}\t{:.3}\t{:.3}\t{:.3}\t{}\t{}\t{}\n",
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
            e.note
        ));
    }
    let p = root.join(MANIFEST);
    std::fs::write(&p, t).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(p)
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
    pub note: String,
}

pub fn read_manifest(root: &Path) -> Option<Vec<ManifestLine>> {
    let t = std::fs::read_to_string(root.join(MANIFEST)).ok()?;
    Some(
        t.lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let c: Vec<&str> = l.split('\t').collect();
                Some(ManifestLine { path: c.first()?.to_string(), status: c.get(1)?.to_string(), hash: u64::from_str_radix(c.get(2)?, 16).ok()?, note: c.last()?.to_string() })
            })
            .collect(),
    )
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
