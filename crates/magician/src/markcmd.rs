//! `magician sign` and `magician verify`: the maker's mark (crates/mark) on an addon's colour sources and in
//! compiled VPKs, plus the report lines `build` and `release` print.

use mark::addon::{self, Skip, Status, TexResult};
use crate::modctx::{self, ModCtx};
use mark::scheme::{self, Key};
use mark::v2::{
    self, combine_salt_bucket_log_e, derive_author_key,
    mesh_binding_hamming_errors, mesh_se3_plucker_bits, mod_id_26, payload_mac24, CarrierMode,
    Ebch128_50, MarkProfile,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

type R = Result<ExitCode, String>;

/// Why there is no key, and what to do. There is no built-in key: a mark signed under someone else's name would
/// claim their work.
pub const NO_KEY: &str = "no maker's mark key: give --key NAME, or name the author in the mod's mod.toml (`key = \"...\"` under [mark], or `author = \"...\"` under [mod])";

/// Maximum Hamming errors out of 127 BCH bits tolerated for an SE(3) Plücker mesh binding match
/// (eBCH(128, 50) corrects up to 13 errors cleanly).
const MESH_BINDING_MAX_HAMMING: u8 = 6;

/// A key named in a mod.toml: `[mark] key`, else `[mod] author`, with which of them it was.
pub fn key_in_toml(text: &str) -> Option<(String, &'static str)> {
    let nonempty = |s: String| (!s.trim().is_empty()).then(|| s.trim().to_string());
    grade::manifest::string(text, "mark", "key").and_then(nonempty).map(|k| (k, "[mark] key"))
        .or_else(|| grade::manifest::string(text, "mod", "author").and_then(nonempty).map(|k| (k, "[mod] author")))
}

/// The mod a sign or verify is for: the nearest mod.toml at or above `near` (an addon inside a mod's folder, a pak
/// beside its mod.toml), else the working folder's.
fn mod_near(near: Option<&Path>) -> Result<Option<ModCtx>, String> {
    let abs = near.map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
    match abs.as_deref().and_then(modctx::find_upward) {
        Some(t) => ModCtx::load(&t, "beside").map(Some),
        None => ModCtx::discover(),
    }
}

/// The key and where it came from: `--key`, else the mod's mod.toml, else `fallback` (the key the addon's
/// magician.signed manifest says it was signed with), else NO_KEY.
fn mark_key(args: &[String], ctx: Option<&ModCtx>, fallback: Option<(String, String)>) -> Result<(String, String), String> {
    if let Some(k) = flag(args, "--key") {
        return Ok((k, "--key".into()));
    }
    if let Some((k, which)) = ctx.and_then(|c| key_in_toml(&c.text)) {
        return Ok((k, format!("{which} in {}", ctx.map(|c| c.toml.display().to_string()).unwrap_or_default())));
    }
    fallback.ok_or_else(|| NO_KEY.to_string())
}

/// Names a decoded mod id can be matched against: the mod's slug and ledger owners, and any given.
fn known_mods(ctx: Option<&ModCtx>, extra: &[String]) -> Vec<String> {
    let mut v: Vec<String> = extra.to_vec();
    if let Some(c) = ctx {
        v.extend(c.slug().map(|s| s.replace('-', "_")));
        v.extend(c.owners());
    }
    v
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}
fn flags(args: &[String], name: &str) -> Vec<String> {
    args.windows(2).filter(|w| w[0] == name).map(|w| w[1].clone()).collect()
}

/// The private secondary key (v1), if the environment holds one. Never printed, never stored.
fn secret_key() -> Option<Key> {
    std::env::var(mark::SECRET_ENV).ok().filter(|s| !s.is_empty()).map(|s| Key::new(&s))
}

/// The private Mark v2 256-bit author key derived from `MAGICIAN_MARK_SECRET`, if set. Never printed, never stored.
fn v2_author_key() -> Option<[u8; v2::KEY_LEN]> {
    std::env::var(mark::SECRET_ENV).ok().filter(|s| !s.is_empty()).map(|s| derive_author_key(&s))
}

fn parse_profile(raw: Option<String>) -> Result<MarkProfile, String> {
    match raw.as_deref() {
        None | Some("stealth") => Ok(MarkProfile::Stealth),
        Some("fortress") => Ok(MarkProfile::Fortress),
        Some(other) => Err(format!("--profile {other}: want stealth or fortress")),
    }
}

fn profile_name(p: MarkProfile) -> &'static str {
    match p {
        MarkProfile::Stealth => "stealth",
        MarkProfile::Fortress => "fortress",
    }
}

fn carrier_mode_name(m: CarrierMode) -> &'static str {
    match m {
        CarrierMode::RaisedCosine4 => "rc4",
        CarrierMode::RaisedCosine8 => "rc8",
        CarrierMode::RaisedCosine16 => "rc16",
        CarrierMode::RaisedCosine16Super2 => "rc16s2",
        CarrierMode::RaisedCosine24 => "rc24",
    }
}

fn mod_name_of(id: u16, known: &[String]) -> String {
    known.iter().find(|n| scheme::mod_id(n) == id).cloned().unwrap_or_else(|| "unknown mod".into())
}

fn mod_name_of_v2(id26: u32, known: &[String]) -> String {
    known.iter().find(|n| mod_id_26(n) == id26).cloned().unwrap_or_else(|| "unknown mod".into())
}

/// "p < 10^-123" for a log10 bound.
pub fn p_text(log10_p: f64) -> String {
    if log10_p > -3.0 {
        format!("p < {:.3}", 10f64.powf(log10_p).max(1e-3))
    } else {
        format!("p < 1e{}", log10_p.ceil() as i64)
    }
}

/// Extract LOD-0 mesh geometry from a compiled `.vmdl_c` for SE(3) Plücker binding.
fn extract_vmdl_geometry(bytes: &[u8]) -> Option<(Vec<[f64; 3]>, Vec<[usize; 3]>)> {
    let model = mesh::parse(bytes).ok()?;
    let (surfaces, _) = model.surfaces(0);
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for s in &surfaces {
        let base = verts.len();
        verts.extend(s.positions.iter().map(|p| [p[0] as f64, p[1] as f64, p[2] as f64]));
        tris.extend(s.tris.iter().map(|t| [base + t[0] as usize, base + t[1] as usize, base + t[2] as usize]));
    }
    if verts.is_empty() || tris.is_empty() {
        return None;
    }
    Some((verts, tris))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MeshBindingRecord {
    path: String,
    helper_mask: u128,
    mod_id_26: u32,
}

/// Parse `# mesh\t<relpath>\t<helper_mask_hex>\t<mod_id_26_hex>` lines from a `magician.signed` manifest.
fn parse_mesh_bindings(manifest_text: &str) -> Vec<MeshBindingRecord> {
    let mut out = Vec::new();
    for line in manifest_text.lines() {
        let Some(rest) = line.strip_prefix("# mesh\t") else { continue };
        let parts: Vec<&str> = rest.split('\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let Ok(helper_mask) = u128::from_str_radix(parts[1].trim(), 16) else { continue };
        let Ok(mod_id_val) = u32::from_str_radix(parts[2].trim(), 16) else { continue };
        out.push(MeshBindingRecord {
            path: parts[0].trim().to_string(),
            helper_mask,
            mod_id_26: mod_id_val,
        });
    }
    out
}

/// Recursively locate `.vmdl_c` files under `dir` and compute SE(3) Plücker binding lines for `magician.signed`.
fn collect_vmdl_bindings(root: &Path, k_author: &[u8; v2::KEY_LEN], mod_name: &str) -> Vec<MeshBindingRecord> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("vmdl_c")) {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(root, &mut files);
    files.sort();
    let mid = mod_id_26(mod_name);
    let Ok(mac24) = payload_mac24(k_author, mid, "mesh", 0) else { return Vec::new(); };
    let msg50 = ((mid as u64) << 24) | (mac24 as u64);
    let cw = Ebch128_50::global().encode_bits(msg50) & ((1u128 << 127) - 1);
    let mut records = Vec::new();
    for f in files {
        let Ok(bytes) = std::fs::read(&f) else { continue };
        let Some((verts, tris)) = extract_vmdl_geometry(&bytes) else { continue };
        let obs = mesh_se3_plucker_bits(&verts, &tris);
        if obs == 0 {
            continue;
        }
        let rel = f.strip_prefix(root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        records.push(MeshBindingRecord {
            path: rel,
            helper_mask: cw ^ obs,
            mod_id_26: mid,
        });
    }
    records
}

/// What the mod is called in the mark, when `--mod` doesn't say: the slug of the mod.toml at or above the addon
/// (the name `verify` knows it by), else the addon folder's name (a repo `addon` folder takes its mod folder's name).
fn addon_mod_name(root: &Path) -> Result<String, String> {
    // absolute first: from inside the mod's folder the addon is just `addon`, which has no parent to be named for
    let abs = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    if let Some(t) = modctx::find_upward(&abs) {
        if let Some(slug) = ModCtx::load(&t, "beside")?.slug() {
            return Ok(slug.replace('-', "_"));
        }
    }
    let file = |p: &Path| p.file_name().map(|s| s.to_string_lossy().into_owned());
    let name = file(&abs).unwrap_or_default();
    Ok(if name == "addon" { abs.parent().and_then(file).map(|s| s.replace('-', "_")).unwrap_or(name) } else { name })
}

/// `sign --mod` is the mod's name. A mod.toml (or its folder), as other commands take there, is read for its slug
/// instead of being signed in as a name.
fn given_mod_name(v: &str) -> Result<String, String> {
    let p = Path::new(v);
    let toml = if p.is_dir() { p.join(modctx::MANIFEST) } else { p.to_path_buf() };
    if toml.file_name().is_some_and(|n| n == modctx::MANIFEST) && toml.is_file() {
        let slug = ModCtx::load(&toml, "--mod")?.slug().ok_or(format!("{}: no [mod] slug to name the mod by", toml.display()))?;
        return Ok(slug.replace('-', "_"));
    }
    if v.ends_with(".toml") || v.contains(['/', '\\']) {
        return Err(format!("--mod {v}: want the mod's name, or its {}", modctx::MANIFEST));
    }
    Ok(v.to_string())
}

/// An addon given by CSDK name or by path, with the mod's name for it.
fn resolve_addon(arg: &str, args: &[String]) -> Result<(PathBuf, String), String> {
    let p = Path::new(arg);
    if p.is_dir() {
        return Ok((p.to_path_buf(), addon_mod_name(p)?));
    }
    crate::paths::addon_name(arg)?;
    let csdk = crate::paths::csdk(flag(args, "--csdk"))?.path;
    let dir = csdk.join("content").join("citadel_addons").join(arg);
    if !dir.is_dir() {
        return Err(crate::no_addon(&csdk, arg));
    }
    Ok((dir, arg.to_string()))
}

pub fn cmd_sign(args: &[String]) -> R {
    let usage = "sign <addon|dir> [--mod NAME] [--date YYYY-MM-DD] [--key NAME] [--profile stealth|fortress] [--legacy-v1] [--dry-run] [--force]";
    let p = crate::positional(args);
    let (root, name) = resolve_addon(p.first().ok_or(usage)?, args)?;
    let ctx = mod_near(Some(&root))?;
    let signed_with = addon::manifest_key(&root).map(|(k, _)| (k, format!("the key {} was signed with", root.join(addon::MANIFEST).display())));
    let (key_name, from) = mark_key(args, ctx.as_ref(), signed_with)?;
    errln!("magician:   mark key {key_name} ({from})");
    let day = match flag(args, "--date") {
        Some(d) => scheme::parse_date(&d).ok_or(format!("--date {d}: want YYYY-MM-DD from 2024-01-01"))?,
        None => scheme::today(),
    };
    let profile = parse_profile(flag(args, "--profile"))?;
    let legacy_v1 = args.iter().any(|a| a == "--legacy-v1");
    let secret = secret_key();
    let v2_key = if legacy_v1 { None } else { v2_author_key() };
    let o = addon::SignOptions {
        key: Key::new(&key_name),
        secret,
        mod_name: match flag(args, "--mod") { Some(v) => given_mod_name(&v)?, None => name },
        day,
        dry_run: args.iter().any(|a| a == "--dry-run"),
        force: args.iter().any(|a| a == "--force"),
        target_rms: scheme::TARGET_RMS,
        v2_author_key: v2_key,
        v2_profile: profile,
    };
    let engine_desc = if v2_key.is_some() {
        format!(", Mark v2 ({}, mod26 {:07x}) from {}", profile_name(profile), mod_id_26(&o.mod_name), mark::SECRET_ENV)
    } else if secret.is_some() {
        format!(", Mark v1 + secondary key from {}", mark::SECRET_ENV)
    } else {
        String::new()
    };
    outln!(
        "sign {}: key {key_name}, mod {} ({:04x}), date {}{}{}",
        root.display(),
        o.mod_name,
        scheme::mod_id(&o.mod_name),
        scheme::date_text(o.day),
        engine_desc,
        if o.dry_run { " (dry run: nothing written)" } else { "" }
    );
    outln!("{:<8} {:>9} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}  source", "status", "size", "cells", "z", "z_bc1", "z_bc7", "PSNR", "dE", "dEmip");
    let started = std::time::Instant::now();
    let entries = addon::sign_addon(&root, &o, |e| outln!("{}", sign_row(e)))?;
    let n = |s: Status| entries.iter().filter(|e| e.status == s).count();
    let signed: Vec<&addon::Entry> = entries.iter().filter(|e| e.status == Status::Signed).collect();
    let worst_psnr = signed.iter().map(|e| e.psnr).fold(f64::INFINITY, f64::min);
    let worst_de = signed.iter().map(|e| e.de_mean).fold(0.0, f64::max);
    outln!(
        "{} colour source(s): {} signed now, {} already signed, {} skipped ({:.1}s){}",
        entries.len(),
        n(Status::Signed),
        n(Status::Already),
        n(Status::Skipped),
        started.elapsed().as_secs_f64(),
        if signed.is_empty() { String::new() } else { format!("; worst PSNR {worst_psnr:.1} dB, worst mean dE2000 {worst_de:.3}") }
    );
    for l in without_a_mark(&entries) {
        outln!("  {l}");
    }
    if !o.dry_run {
        let bindings = v2_key.as_ref().map(|k| collect_vmdl_bindings(&root, k, &o.mod_name)).unwrap_or_default();
        let lines: Vec<String> = bindings.iter().map(|b| format!("# mesh\t{}\t{:032x}\t{:07x}", b.path, b.helper_mask, b.mod_id_26)).collect();
        let m = addon::write_manifest(&root, &entries, &o, &key_name, &lines)?;
        if !lines.is_empty() {
            outln!("mesh bindings -> {} SE(3) Plücker record(s) in {}", lines.len(), m.display());
        }
        outln!("manifest -> {}", m.display());
    }
    Ok(ExitCode::SUCCESS)
}

/// One source of a signing, under `sign`'s headings.
fn sign_row(e: &addon::Entry) -> String {
    if e.status == Status::Skipped {
        return format!("{:<8} {:>9} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}  {}: {}", "skipped", if e.size.0 > 0 { format!("{}x{}", e.size.0, e.size.1) } else { "-".into() }, if e.cells > 0 { e.cells.to_string() } else { "-".into() }, "-", "-", "-", "-", "-", "-", e.path, e.note);
    }
    if e.status == Status::Already {
        return format!("{:<8} {:>9} {:>6} {:>6.1} {:>6} {:>6} {:>6} {:>6} {:>6}  {} ({})", "already", format!("{}x{}", e.size.0, e.size.1), e.cells, e.z, "-", "-", "-", "-", "-", e.path, e.note);
    }
    let mut meta = e.note.clone();
    if e.engine == "v2" {
        let mode_str = e.v2_mode.map(carrier_mode_name).unwrap_or("standard");
        let tag = format!("v2 {mode_str}, lnE {:.1}", e.v2_ln_e);
        meta = if meta.is_empty() { tag } else { format!("{tag}; {meta}") };
    }
    format!(
        "{:<8} {:>9} {:>6} {:>6.1} {:>6.1} {:>6.1} {:>6.1} {:>6.3} {:>6.3}  {}{}",
        "signed",
        format!("{}x{}", e.size.0, e.size.1),
        e.cells,
        e.z,
        e.z_bc1,
        e.z_bc7,
        e.psnr,
        e.de_mean,
        e.de_mips,
        e.path,
        if meta.is_empty() { String::new() } else { format!(" ({meta})") }
    )
}

/// Under a signing's totals: how many sources have no mark by what stands in its way, and how many of the answers are
/// the last signing's.
fn without_a_mark(entries: &[addon::Entry]) -> Vec<String> {
    let of = |s: Skip| entries.iter().filter(|e| e.status == Status::Skipped && e.skip == Some(s)).count();
    let kinds: Vec<String> = [(Skip::ByDesign, ""), (Skip::Limit, " (nothing is wrong with the art)"), (Skip::File, " (it cannot be read as it is)")]
        .iter()
        .filter(|(s, _)| of(*s) > 0)
        .map(|(s, what)| format!("{} {}{what}", of(*s), s.words()))
        .collect();
    let mut lines = Vec::new();
    if !kinds.is_empty() {
        lines.push(format!("skipped: {}", kinds.join(", ")));
    }
    let kept = entries.iter().filter(|e| e.remembered).count();
    if kept > 0 {
        lines.push(format!("{kept} answer(s) are the last signing's, for the same art and maps (--force works them out again)"));
    }
    lines
}

struct Verified {
    results: Vec<TexResult>,
    pool: scheme::Pool,
    v2_entries: Vec<(u8, f64)>,
    v2_buckets: std::collections::BTreeSet<u8>,
    v2_detected: usize,
    v2_checked: usize,
}

impl Verified {
    /// Dependence-aware pooled log e-value across all v2 textures:
    /// independent across distinct salt buckets, conservative within each salt bucket.
    fn v2_pooled_log_e(&self) -> f64 {
        if self.v2_entries.is_empty() {
            return 0.0;
        }
        combine_salt_bucket_log_e(&self.v2_entries)
    }
}

/// Decode and detect over many compiled textures on every core; the pool takes each texture's
/// canonical-grid weights (and v2 salt-bucket log e-values) as they arrive, so memory stays flat over a whole game pack.
fn verify_many(
    items: impl Iterator<Item = (String, Vec<u8>)>,
    key: Key,
    secret: Option<Key>,
    v2_key: Option<[u8; v2::KEY_LEN]>,
    forensic: bool,
    keep: impl Fn(&str) -> bool + Sync,
) -> Verified {
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 16);
    let (tx, rx) = std::sync::mpsc::sync_channel::<(String, Vec<u8>)>(workers * 2);
    let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
    let (rtx, rrx) = std::sync::mpsc::channel::<TexResult>();
    let keep = &keep;
    let (mut results, pool, v2_entries, v2_buckets, v2_detected, v2_checked) = std::thread::scope(|s| {
        for _ in 0..workers {
            let rx = rx.clone();
            let rtx = rtx.clone();
            s.spawn(move || loop {
                let job = rx.lock().unwrap().recv();
                let Ok((path, data)) = job else { break };
                if let Some(r) = addon::verify_vtex_with_v2(&path, &data, key, secret, v2_key.as_ref(), forensic) {
                    let _ = rtx.send(r);
                }
            });
        }
        drop(rtx);
        let collector = s.spawn(move || {
            let mut results = Vec::new();
            let mut pool = scheme::Pool::default();
            let mut v2_entries: Vec<(u8, f64)> = Vec::new();
            let mut v2_buckets: std::collections::BTreeSet<u8> = std::collections::BTreeSet::new();
            let mut v2_detected = 0usize;
            let mut v2_checked = 0usize;
            for mut r in rrx {
                if let Some(ref a) = r.v2 {
                    v2_checked += 1;
                    if a.detected {
                        v2_detected += 1;
                    }
                    if keep(&r.path) && a.ln_e_value.is_finite() {
                        if let Some(bucket) = a.salt_index {
                            v2_buckets.insert(bucket);
                            v2_entries.push((bucket, a.ln_e_value));
                        }
                    }
                }
                if let Some(w) = r.found.as_mut().and_then(|f| f.canonical.take()) {
                    if keep(&r.path) {
                        pool.add(&w);
                    }
                }
                results.push(r);
            }
            (results, pool, v2_entries, v2_buckets, v2_detected, v2_checked)
        });
        // the reader stays on this thread (the VPK's file handles are not shareable) and in archive order
        for it in items {
            if tx.send(it).is_err() {
                break;
            }
        }
        drop(tx);
        collector.join().expect("collector")
    });
    results.sort_by(|a, b| a.path.cmp(&b.path));
    Verified { results, pool, v2_entries, v2_buckets, v2_detected, v2_checked }
}

fn payload_text(d: &scheme::Decoded, extra: &[String]) -> String {
    format!(
        "mod {} ({:04x}, z {:.1}), signed {} (z {:.1}); wrong-decode {}",
        mod_name_of(d.mod_id.value, extra),
        d.mod_id.value,
        d.mod_id.z,
        scheme::date_text(d.day.value),
        d.day.z,
        p_text(d.log10_p())
    )
}

/// `payload_text`'s values, one field each.
fn payload_json(d: &scheme::Decoded, extra: &[String]) -> String {
    crate::jsonout::Obj::new()
        .str("mod", &mod_name_of(d.mod_id.value, extra))
        .str("mod_id", &format!("{:04x}", d.mod_id.value))
        .num("mod_z", d.mod_id.z)
        .str("signed", &scheme::date_text(d.day.value))
        .num("signed_z", d.day.z)
        .num("wrong_decode_log10_p", d.log10_p())
        .build()
}

fn v2_payload_json(a: &v2::AttributionResult, extra: &[String]) -> String {
    let mid = a.mod_id.unwrap_or(0);
    crate::jsonout::Obj::new()
        .str("mod", &mod_name_of_v2(mid, extra))
        .str("mod_id", &format!("{mid:07x}"))
        .num("mod_z", a.z_par)
        .num("ln_e_value", a.ln_e_value)
        .build()
}

/// Compare alpha and colour of the same texture in two compiled forms (signed vs unsigned sources).
fn against(a: &[u8], b: &[u8]) -> Option<String> {
    let (ta, tb) = (resource::texture::info(a)?, resource::texture::info(b)?);
    if (ta.width, ta.height) != (tb.width, tb.height) {
        return Some(format!("size differs ({}x{} vs {}x{})", ta.width, ta.height, tb.width, tb.height));
    }
    let mips = ta.mips.min(tb.mips).max(1) as u32;
    let (mut bits, mut cov, mut amax) = (0usize, 0usize, 0u8);
    let mut top = None;
    let mut per_mip: Vec<String> = Vec::new();
    for m in 0..mips {
        let before = cov;
        let (Some((w, h, pa)), Some((_, _, pb))) = (addon::decode_mip(a, m), addon::decode_mip(b, m)) else { break };
        for (x, y) in pa.chunks(4).zip(pb.chunks(4)) {
            bits += (x[3] != y[3]) as usize;
            amax = amax.max(x[3].abs_diff(y[3]));
            cov += ((x[3] >= 128) != (y[3] >= 128)) as usize;
        }
        if cov > before {
            per_mip.push(format!("mip {m} ({}x{}): {}", w, h, cov - before));
        }
        if m == 0 {
            top = Some(mark::metrics::diff(&mark::image::Image::new(w, h, pb), &mark::image::Image::new(w, h, pa)));
        }
    }
    let d = top?;
    if addon::is_ycocg(a) {
        return Some(format!("vs the unsigned build (both encoded; block choices differ): PSNR {:.1} dB, mean dE2000 {:.3}; stored YCoCg (alpha holds luma, no coverage)", d.psnr, d.de_mean));
    }
    Some(format!(
        "vs the unsigned build (both encoded; block choices differ): PSNR {:.1} dB, mean dE2000 {:.3}; alpha {} over {mips} mip(s), coverage at 0.5 {}",
        d.psnr,
        d.de_mean,
        if bits == 0 { "bit-identical".to_string() } else { format!("{bits} texel(s) differ by at most {amax}") },
        if cov == 0 { "identical".to_string() } else { format!("{cov} texel(s) flip [{}]", per_mip.join(", ")) }
    ))
}

fn strip_hash(p: &str) -> String {
    let base = p.strip_suffix(".vtex_c").unwrap_or(p);
    match base.rsplit_once('_') {
        Some((stem, h)) if h.len() == 8 && h.chars().all(|c| c.is_ascii_hexdigit()) => stem.to_string(),
        _ => base.to_string(),
    }
}

/// Locate a `magician.signed` manifest beside the VPK or in the mod's addon directory for SE(3) mesh bindings.
fn find_mesh_bindings_for_vpk(vpath: &Path, ctx: Option<&ModCtx>) -> Vec<MeshBindingRecord> {
    let mut candidates = Vec::new();
    if let Some(parent) = vpath.parent() {
        candidates.push(parent.join(addon::MANIFEST));
    }
    if let Some(c) = ctx {
        candidates.push(c.dir.join(addon::MANIFEST));
        candidates.push(c.dir.join("addon").join(addon::MANIFEST));
    }
    for cand in candidates {
        if let Ok(text) = std::fs::read_to_string(&cand) {
            let recs = parse_mesh_bindings(&text);
            if !recs.is_empty() {
                return recs;
            }
        }
    }
    Vec::new()
}

pub fn cmd_verify(args: &[String]) -> R {
    let usage = "verify <vpk> [--key NAME] [--prefix P] [--sample N] [--summary] [--against <unsigned.vpk>] [--mod NAME]... [--forensic]";
    let p = crate::positional(args);
    let vpath = PathBuf::from(p.first().ok_or(usage)?.as_str());
    let v = vpk::Vpk::open(&vpath).map_err(|e| format!("{}: {e}", vpath.display()))?;
    let ctx = mod_near(vpath.parent())?;
    let (key_name, from) = mark_key(args, ctx.as_ref(), None)?;
    errln!("magician:   mark key {key_name} ({from})");
    let key = Key::new(&key_name);
    let secret = secret_key();
    let v2_key = v2_author_key();
    let forensic = args.iter().any(|a| a == "--forensic");
    let prefix = flag(args, "--prefix").unwrap_or_default();
    let sample: usize = flag(args, "--sample").and_then(|s| s.parse().ok()).unwrap_or(0);
    let summary = args.iter().any(|a| a == "--summary");
    let json = crate::json_mode();
    let extra = known_mods(ctx.as_ref(), &flags(args, "--mod"));
    let mut todo: Vec<&vpk::Entry> = v.entries.iter().filter(|e| e.path.starts_with(&prefix) && e.path.ends_with(".vtex_c")).collect();
    let total = todo.len();
    if sample > 0 && sample < todo.len() {
        // a deterministic, evenly spread sample by path order
        todo.sort_by(|a, b| a.path.cmp(&b.path));
        let step = todo.len() as f64 / sample as f64;
        todo = (0..sample).map(|i| todo[(i as f64 * step) as usize]).collect();
    }
    todo.sort_by_key(|e| (e.archive_index, e.offset));
    say!(
        "verify {}: key {key_name}{}, {} of {total} texture(s){}",
        vpath.display(),
        if v2_key.is_some() {
            format!(" + Mark v2{} from {}", if forensic { " (forensic)" } else { "" }, mark::SECRET_ENV)
        } else if secret.is_some() {
            format!(" + secondary key from {}", mark::SECRET_ENV)
        } else {
            String::new()
        },
        todo.len(),
        if prefix.is_empty() { String::new() } else { format!(" under {prefix}") }
    );
    let started = std::time::Instant::now();
    let vref = &v;
    let items = todo.into_iter().filter_map(move |e| vref.read(e).ok().map(|d| (e.path.clone(), d)));
    let res = verify_many(items, key, secret, v2_key, forensic, |_| true);
    let other = match flag(args, "--against") {
        Some(a) => Some(vpk::Vpk::open(&a).map_err(|e| format!("{a}: {e}"))?),
        None => None,
    };
    let other_by_stem: BTreeMap<String, &vpk::Entry> = other.as_ref().map(|o| o.entries.iter().filter(|e| e.path.ends_with(".vtex_c")).map(|e| (strip_hash(&e.path), e)).collect()).unwrap_or_default();
    let mut zs = Vec::new();
    let (mut signed, mut decoded) = (0usize, 0usize);
    if !summary {
        say!("{:>7} {:>9} {:<9} {:>5} {:>7} {:<15}  texture", "z", "size", "format", "scale", "p", "payload");
    }
    let mut rows = Vec::new();
    for r in &res.results {
        let row = || crate::jsonout::Obj::new().str("path", &r.path).int("width", r.w as i64).int("height", r.h as i64).str("format", r.format);
        // Mark v2 authenticated hit takes precedence
        if let Some(ref a) = r.v2 {
            if a.detected {
                decoded += 1;
                signed += 1;
                zs.push(a.z_par);
                if !summary {
                    let log10_p = -(a.ln_e_value / std::f64::consts::LN_10);
                    if json {
                        let mut o = row()
                            .bool("decoded", true)
                            .bool("marked", true)
                            .str("engine", "v2")
                            .num("z", a.z_par)
                            .num("z_par", a.z_par)
                            .num("ln_e_value", a.ln_e_value)
                            .num("log10_p", log10_p)
                            .str("carrier_mode", carrier_mode_name(a.carrier_mode))
                            .raw("payload", v2_payload_json(a, &extra));
                        if let Some(si) = a.salt_index {
                            o = o.int("salt_index", si as i64);
                        }
                        if let Some(mid) = a.mod_id {
                            o = o.str("mod_id_26", &format!("{mid:07x}"));
                        }
                        if let Some(f) = &r.found {
                            o = o.num("public_z", f.z).bool("public_marked", f.log10_p <= addon::SIGNED_LOG10_P);
                        }
                        rows.push(o.build());
                    }
                    let pay = a.mod_id.map(|id| format!("{} [v2]", mod_name_of_v2(id, &extra))).unwrap_or_else(|| "[v2]".into());
                    let p_str = if log10_p <= -3.0 { format!("1e{}", log10_p.ceil() as i64) } else { format!("{:.3}", 10f64.powf(log10_p)) };
                    say!(
                        "{:>7.1} {:>9} {:<9} {:>5} {:>7} {:<15}  {} (v2 {}, lnE {:.1}{})",
                        a.z_par,
                        format!("{}x{}", r.w, r.h),
                        r.format,
                        carrier_mode_name(a.carrier_mode),
                        p_str,
                        pay,
                        r.path,
                        carrier_mode_name(a.carrier_mode),
                        a.ln_e_value,
                        r.found.as_ref().map_or(String::new(), |f| format!(", public mark z {:.1}", f.z))
                    );
                    if let (Some(o), Some(e)) = (&other, other.as_ref().and_then(|o| o.find(&r.path)).or_else(|| other_by_stem.get(&strip_hash(&r.path)).copied())) {
                        if let (Ok(ab), Ok(bb)) = (v.read(v.find(&r.path).unwrap()), o.read(e)) {
                            if let Some(t) = against(&ab, &bb) {
                                say!("{:>48}  {t}", "");
                            }
                        }
                    }
                }
                continue;
            }
        }
        let Some(f) = &r.found else {
            if !summary {
                if json {
                    rows.push(row().bool("decoded", false).str("note", r.note.as_deref().unwrap_or("")).build());
                }
                say!("{:>7} {:>9} {:<9} {:>5} {:>7} {:<15}  {} ({})", "-", format!("{}x{}", r.w, r.h), r.format, "-", "-", "-", r.path, r.note.as_deref().unwrap_or(""));
            }
            continue;
        };
        decoded += 1;
        zs.push(f.z);
        if r.signed() {
            signed += 1;
        }
        if !summary {
            if json {
                let payload = f.payload.as_ref().map_or("null".into(), |d| payload_json(d, &extra));
                let mut o = row().bool("decoded", true).bool("marked", r.signed()).str("engine", "v1").num("z", f.z).num("log10_p", f.log10_p).raw("payload", payload);
                if let Some(z) = f.secret_z {
                    o = o.num("secondary_z", z);
                }
                rows.push(o.build());
            }
            let pay = f.payload.as_ref().map(|d| format!("{} {}", mod_name_of(d.mod_id.value, &extra), scheme::date_text(d.day.value))).unwrap_or_else(|| "-".into());
            let sec = f.secret_z.map(|s| format!(", secondary z {s:.1}")).unwrap_or_default();
            let scale = match f.step {
                0 => "1",
                1 => "1/2",
                2 => "1/4",
                _ => "2",
            };
            say!("{:>7.1} {:>9} {:<9} {:>5} {:>7} {:<15}  {}{}", f.z, format!("{}x{}", r.w, r.h), r.format, scale, if f.log10_p <= -3.0 { format!("1e{}", f.log10_p.ceil() as i64) } else { format!("{:.3}", 10f64.powf(f.log10_p)) }, pay, r.path, sec);
            if let (Some(o), Some(e)) = (&other, other.as_ref().and_then(|o| o.find(&r.path)).or_else(|| other_by_stem.get(&strip_hash(&r.path)).copied())) {
                if let (Ok(a), Ok(b)) = (v.read(v.find(&r.path).unwrap()), o.read(e)) {
                    if let Some(t) = against(&a, &b) {
                        say!("{:>48}  {t}", "");
                    }
                }
            }
        }
    }
    // a keyed hit is held to its own code, not to the public mark's threshold
    let by = match res.v2_detected {
        0 => "p < 1e-9 each".to_string(),
        n => format!("{n} by the keyed mark, any other at p < 1e-9"),
    };
    say!(
        "{} texture(s) decoded in {:.1}s, {} carry the mark ({by}); {} not decodable or not colour",
        decoded,
        started.elapsed().as_secs_f64(),
        signed,
        res.results.len() - decoded
    );
    if !zs.is_empty() {
        let n = zs.len() as f64;
        let max = zs.iter().cloned().fold(f64::MIN, f64::max);
        let mean = zs.iter().sum::<f64>() / n;
        let sd = (zs.iter().map(|z| (z - mean).powi(2)).sum::<f64>() / n).sqrt();
        say!("z over textures: mean {mean:.2}, sd {sd:.2}, max {max:.2}");
        for t in [3.0f64, 4.0, 5.0, 6.0] {
            let k = zs.iter().filter(|&&z| z >= t).count();
            let bound = (8.0 * (-t * t / 2.0).exp()).min(1.0);
            say!("  z >= {t}: {k} ({:.4}%; the Hoeffding bound over at most 8 tries allows {:.4}%)", 100.0 * k as f64 / n, 100.0 * bound);
        }
    }
    let (zp, lp) = res.pool.presence(key);
    say!("combined over {} texture(s) on their marked grid: z {zp:.1}, {}", res.pool.textures, p_text(lp));
    // v1's second keyed mark is only there where Mark v2 isn't
    if let Some(s) = secret.filter(|_| res.v2_detected == 0) {
        let (zs2, lp2) = res.pool.presence(s);
        say!("combined, secondary key: z {zs2:.1}, {}", p_text(lp2));
    }
    let v2_pooled_le = res.v2_pooled_log_e();
    if v2_key.is_some() && res.v2_checked > 0 {
        // an e-value under 1 is no evidence at all, not a probability over 1
        let v2_lp = (-v2_pooled_le / std::f64::consts::LN_10).min(0.0);
        say!(
            "combined Mark v2 over {} texture(s) ({} authenticated, {} salt bucket(s)): ln(E) {v2_pooled_le:.2}, {}",
            res.v2_checked,
            res.v2_detected,
            res.v2_buckets.len(),
            p_text(v2_lp)
        );
    }
    let pooled_payload = if zp >= scheme::DECODE_Z { res.pool.payload(key) } else { None };
    if let Some(d) = &pooled_payload {
        say!("payload (pooled): {}", payload_text(d, &extra));
    }

    // SE(3) Plücker mesh binding verification when a manifest with `# mesh` records is present
    let mut mesh_binding_rows: Vec<String> = Vec::new();
    if let Some(ref k_author) = v2_key {
        let mesh_recs = find_mesh_bindings_for_vpk(&vpath, ctx.as_ref());
        for rec in &mesh_recs {
            let vpk_entry = v.find(&rec.path).or_else(|| {
                v.entries.iter().find(|e| e.path.eq_ignore_ascii_case(&rec.path))
            });
            let Some(entry) = vpk_entry else { continue };
            let Ok(bytes) = v.read(entry) else { continue };
            let Some((verts, tris)) = extract_vmdl_geometry(&bytes) else { continue };
            let Ok(mac24) = payload_mac24(k_author, rec.mod_id_26, "mesh", 0) else { continue };
            let msg50 = ((rec.mod_id_26 as u64) << 24) | (mac24 as u64);
            let errs = mesh_binding_hamming_errors(msg50, rec.helper_mask, &verts, &tris);
            let ok = errs <= MESH_BINDING_MAX_HAMMING;
            say!(
                "mesh binding {}: {} ({errs}/127 Hamming errors, mod {} {:07x})",
                entry.path,
                if ok { "verified SE(3)" } else { "MISMATCH" },
                mod_name_of_v2(rec.mod_id_26, &extra),
                rec.mod_id_26
            );
            if json {
                mesh_binding_rows.push(
                    crate::jsonout::Obj::new()
                        .str("path", &entry.path)
                        .bool("verified", ok)
                        .int("hamming_errors", errs as i64)
                        .str("mod_id_26", &format!("{:07x}", rec.mod_id_26))
                        .build(),
                );
            }
        }
    }

    if json {
        use crate::jsonout::{arr, Obj};
        let pooled = Obj::new().int("textures", res.pool.textures as i64).num("z", zp).num("log10_p", lp).raw("payload", pooled_payload.map_or("null".into(), |d| payload_json(&d, &extra))).build();
        let mut doc = Obj::new().str("schema", "magician.verify/1").str("vpk", &vpath.display().to_string()).str("prefix", &prefix).str("key", &key_name);
        doc = doc.int("textures", total as i64).int("checked", res.results.len() as i64).int("decoded", decoded as i64).int("marked", signed as i64).raw("pooled", pooled);
        if v2_key.is_some() {
            let v2_pooled = Obj::new()
                .int("checked", res.v2_checked as i64)
                .int("authenticated", res.v2_detected as i64)
                .int("salt_buckets", res.v2_buckets.len() as i64)
                .num("pooled_log_e", v2_pooled_le)
                .build();
            doc = doc.raw("v2_pooled", v2_pooled);
        }
        if !mesh_binding_rows.is_empty() {
            doc = doc.raw("mesh_bindings", arr(mesh_binding_rows));
        }
        if !summary {
            doc = doc.raw("results", arr(rows));
        }
        outln!("{}", doc.build());
    }
    Ok(ExitCode::SUCCESS)
}

/// Why a texture has no mark, from what the manifest says of its source: one line for every source of a kind. What the
/// mark can't hold in is told from what it is kept off and from a file at fault, in an older manifest's words too.
fn why_unsigned(status: &str) -> String {
    let why = status.strip_prefix("skipped: ").unwrap_or(status);
    let has = |s: &str| why.contains(s);
    if status == "signed" || status == "already" {
        "MISSING: the source is signed but the compiled texture does not carry the mark".to_string()
    } else if why.starts_with(Skip::File.words()) {
        status.to_string()
    } else if let Some(kind) = [("sprite-sheet", "sprite-sheet frames"), ("light cookie", "a light cookie"), ("also used as", "also a non-colour input")].iter().find(|(s, _)| has(s)) {
        format!("skipped: {}: {}", Skip::ByDesign.words(), kind.1)
    } else if why.starts_with(Skip::Limit.words()) || has("too small") || has("didn't survive") || has("did not survive") {
        format!("skipped: {}, nothing is wrong with the art (`magician sign --dry-run` says how much of each can carry it)", Skip::Limit.words())
    } else {
        status.to_string()
    }
}

/// Lines for `build` and `release`: are the sources still signed, and does the package carry the mark?
/// `files` are the packaged compiled files; `roots` the addons' content folders (with their manifests).
pub fn mark_report(files: &[(String, Vec<u8>)], roots: &[PathBuf]) -> Vec<String> {
    let mut lines = Vec::new();
    // colour sources by lowercase path; a .vtex maps to its input; manifest status per source
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let mut status: BTreeMap<String, String> = BTreeMap::new();
    let mut changed = Vec::new();
    let mut manifests = 0;
    for root in roots {
        let Ok(found) = addon::discover(root) else { continue };
        for s in &found {
            sources.insert(s.path.to_ascii_lowercase(), s.path.clone());
            if let addon::Role::Vtex(v) = &s.role {
                if !v.is_empty() && s.skip.is_none() {
                    sources.insert(v.to_ascii_lowercase(), s.path.clone());
                }
            }
            if let Some(why) = &s.skip {
                status.insert(s.path.clone(), format!("skipped: {}: {why}", Skip::ByDesign.words()));
            }
        }
        let c = addon::check_sources(root);
        if c.manifest {
            manifests += 1;
            for l in addon::read_manifest(root).unwrap_or_default() {
                status.insert(l.path.clone(), if l.status == "skipped" { format!("skipped: {}", l.note) } else { l.status.clone() });
            }
            for p in &c.changed {
                status.insert(p.clone(), "changed since signing".into());
            }
            changed.extend(c.changed.iter().map(|p| format!("{p} ({})", root.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())));
            for p in &c.new {
                status.entry(p.clone()).or_insert_with(|| "new since signing".into());
            }
        }
    }
    // the key the sources were signed with (their manifest says), else the mod's own; with neither, nothing to check
    let signed_with = roots.iter().find_map(|r| addon::manifest_key(r));
    let ctx = match mod_near(roots.first().map(PathBuf::as_path)) {
        Ok(ctx) => ctx,
        Err(why) => {
            lines.push(format!("signed: not checked ({why})"));
            return lines;
        }
    };
    let key_name = match signed_with.as_ref().map(|(k, _)| k.clone()).or_else(|| ctx.as_ref().and_then(|c| key_in_toml(&c.text)).map(|(k, _)| k)) {
        Some(k) => k,
        None => {
            lines.push(format!("signed: not checked ({NO_KEY}; then `magician sign <addon>` after the generators)"));
            return lines;
        }
    };
    let mut names = known_mods(ctx.as_ref(), &[]);
    names.extend(signed_with.map(|(_, m)| m));
    let key = Key::new(&key_name);
    let v2_key = v2_author_key();
    let colour: Vec<(String, Vec<u8>)> = files.iter().filter(|(p, _)| p.ends_with(".vtex_c") && addon::source_for_output(p, &sources).is_some()).cloned().collect();
    let src_of: BTreeMap<String, String> = colour.iter().map(|(p, _)| (p.clone(), addon::source_for_output(p, &sources).unwrap())).collect();
    // pool the textures whose source the manifest calls signed: chosen by the manifest, not by correlation
    let signed_src = |p: &str| src_of.get(p).and_then(|s| status.get(s)).is_some_and(|st| st == "signed" || st == "already");
    let res = verify_many(colour.into_iter(), key, secret_key(), v2_key, false, |p| signed_src(p));
    let m = res.results.len();
    let n = res.results.iter().filter(|r| r.signed()).count();
    let (zp, lp) = res.pool.presence(key);
    let v2_note = if v2_key.is_some() && res.v2_checked > 0 {
        format!(", Mark v2 {}/{} (lnE {:.1})", res.v2_detected, res.v2_checked, res.v2_pooled_log_e())
    } else {
        String::new()
    };
    lines.push(format!(
        "signed: {n}/{m} colour textures, combined {} (z {zp:.1} over {} signed texture(s)){v2_note}{}",
        p_text(lp),
        res.pool.textures,
        if manifests == 0 { "; no magician.signed manifest: run `magician sign <addon>` after the generators" } else { "" }
    ));
    if zp >= scheme::DECODE_Z {
        if let Some(d) = res.pool.payload(key) {
            lines.push(format!("  payload: {}", payload_text(&d, &names)));
        }
    }
    if !changed.is_empty() {
        lines.push(format!("  {} source(s) changed since signing (a generator re-ran): run `magician sign` again: {}", changed.len(), changed.join(", ")));
    }
    let mut why: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for r in &res.results {
        if r.signed() {
            continue;
        }
        let s = src_of.get(&r.path).cloned().unwrap_or_default();
        let st = status.get(&s).cloned().unwrap_or_else(|| "not in the manifest".into());
        let reason = why_unsigned(&st);
        let z = r.v2.as_ref().map(|a| format!(" v2 z_par {:.1}", a.z_par))
            .or_else(|| r.found.as_ref().map(|f| format!(" z {:.1}", f.z)))
            .unwrap_or_default();
        why.entry(reason).or_default().push(format!("{}{z}", r.path.rsplit('/').next().unwrap_or(&r.path)));
    }
    for (reason, list) in why {
        let shown: Vec<&str> = list.iter().take(6).map(String::as_str).collect();
        lines.push(format!("  unsigned {} ({}): {}{}", list.len(), reason, shown.join(", "), if list.len() > 6 { ", ..." } else { "" }));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_the_mods_own_and_the_given_one_wins() {
        assert_eq!(key_in_toml("[mod]\nauthor = \"Jane\"\n"), Some(("Jane".to_string(), "[mod] author")));
        assert_eq!(key_in_toml("[mod]\nauthor = \"Jane\"\n[mark]\nkey = \"jx\"\n"), Some(("jx".to_string(), "[mark] key")));
        assert_eq!(key_in_toml("[mod]\nauthor = \"  \"\n[mark]\nkey = \"\"\n"), None, "blank is no key");
        assert_eq!(key_in_toml("[mod]\nslug = \"x\"\n"), None);
        let ctx = ModCtx { toml: PathBuf::from("m/mod.toml"), dir: PathBuf::from("m"), text: "[mod]\nauthor = \"Jane\"\n".into(), found: "t".into(), paks: None };
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(mark_key(&args(&["--key", "given"]), Some(&ctx), None).unwrap().0, "given");
        assert_eq!(mark_key(&args(&[]), Some(&ctx), Some(("old".into(), "manifest".into()))).unwrap().0, "Jane", "the mod.toml before the old manifest");
        assert_eq!(mark_key(&args(&[]), None, Some(("old".into(), "manifest".into()))).unwrap().0, "old");
        assert_eq!(mark_key(&args(&[]), None, None).unwrap_err(), NO_KEY);
        assert!(!NO_KEY.contains("woflo"));
    }

    #[test]
    fn a_decoded_mod_is_named_from_the_mod_and_the_names_given() {
        let ctx = ModCtx { toml: PathBuf::from("m/mod.toml"), dir: PathBuf::from("m"), text: "[mod]\nslug = \"example-skin\"\nowners = [\"example_voice\"]\n".into(), found: "t".into(), paks: None };
        let names = known_mods(Some(&ctx), &["other".to_string()]);
        assert_eq!(mod_name_of(scheme::mod_id("example_skin"), &names), "example_skin");
        assert_eq!(mod_name_of(scheme::mod_id("example_voice"), &names), "example_voice");
        assert_eq!(mod_name_of(scheme::mod_id("other"), &names), "other");
        assert_eq!(mod_name_of(scheme::mod_id("nobody"), &names), "unknown mod");
        assert_eq!(mod_name_of_v2(mod_id_26("example_skin"), &names), "example_skin");
        assert_eq!(mod_name_of_v2(mod_id_26("nobody"), &names), "unknown mod");
    }

    #[test]
    fn profile_and_mesh_binding_manifest_parsing() {
        assert_eq!(parse_profile(None).unwrap(), MarkProfile::Stealth);
        assert_eq!(parse_profile(Some("stealth".into())).unwrap(), MarkProfile::Stealth);
        assert_eq!(parse_profile(Some("fortress".into())).unwrap(), MarkProfile::Fortress);
        assert!(parse_profile(Some("invalid".into())).is_err());

        let text = "# magician sign\n# mesh\tmodels/heroes/lash.vmdl_c\t0000000000000000000000000000cafe\t0123456\n";
        let recs = parse_mesh_bindings(text);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].path, "models/heroes/lash.vmdl_c");
        assert_eq!(recs[0].helper_mask, 0xcafe);
        assert_eq!(recs[0].mod_id_26, 0x0123456);
    }

    #[test]
    fn a_texture_without_a_mark_is_told_by_its_kind() {
        let limit = why_unsigned("skipped: limit of the mark: 1024 of its 4096 pixels can carry it (75% clear), 2048 needed");
        assert!(limit.starts_with("skipped: limit of the mark, nothing is wrong with the art"), "{limit}");
        for old in ["skipped: 12 markable cells (opaque, clear of alpha edges), 2048 needed: too small to carry the mark", "skipped: the keyed mark didn't survive the texture's compression (z 0.0, after BC7 0.0) in any carrier"] {
            assert_eq!(why_unsigned(old), limit, "an older manifest's words");
        }
        assert_eq!(why_unsigned("skipped: not for the mark: a light cookie (a mask, not paint)"), "skipped: not for the mark: a light cookie");
        assert_eq!(why_unsigned("skipped: file to fix: the PNG is cut short"), "skipped: file to fix: the PNG is cut short");
        assert!(why_unsigned("already").starts_with("MISSING"));
        assert_eq!(why_unsigned("changed since signing"), "changed since signing");
    }

    #[test]
    fn a_mod_is_named_by_its_slug_and_a_mod_toml_given_as_its_name_is_read() {
        let d = std::env::temp_dir().join(format!("magician-mark-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = d.join("glass-hand");
        std::fs::create_dir_all(m.join("addon")).unwrap();
        std::fs::write(m.join("mod.toml"), "[mod]\nslug = \"lash-glass-hand\"\n").unwrap();
        let bare = d.join("plain-skin").join("addon");
        std::fs::create_dir_all(&bare).unwrap();
        assert_eq!(addon_mod_name(&m.join("addon")).unwrap(), "lash_glass_hand");
        assert_eq!(addon_mod_name(&bare).unwrap(), "plain_skin", "with no mod.toml, the folder's");
        for given in [m.join("mod.toml"), m.clone()] {
            assert_eq!(given_mod_name(&given.to_string_lossy()).unwrap(), "lash_glass_hand");
        }
        assert_eq!(given_mod_name("my_skin").unwrap(), "my_skin");
        assert!(given_mod_name("nowhere/mod.toml").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
