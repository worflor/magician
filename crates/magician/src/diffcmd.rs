//! `magician diff <a.vpk> <b.vpk>`: whether two paks are the same mod, the proof a move or a rebuild needs.
//!
//! The same file (one sha256, and one for each numbered part of a split pak) is the end of it. Otherwise every path is one of: only in the first, only in the second,
//! the same bytes, or different bytes; and a compiled file with different bytes is either the same contents (every
//! block but the compiler's own record, RED2 or REDI, and any data after the blocks, byte for byte: what two compiles
//! of one source give) or different contents, with the blocks that differ and what differs in them (`says`). Exit 0 when no file differs in what it
//! holds, 1 when one does.

use super::*;
use lint::changes::Changes;

/// How many differences of a file are listed without `--verbose`.
const LISTED: usize = 4;

/// How one path compares across the two paks.
#[derive(Debug, PartialEq)]
pub(crate) enum Change {
    OnlyFirst,
    OnlySecond,
    /// Different bytes, the same contents: only the compiler's record differs.
    Recompiled,
    /// Different contents: the blocks that differ (or why they could not be compared), and what differs in them.
    Changed(String, Changes),
}

/// Whether two compiled files hold the same thing, and if not, what differs.
pub(crate) fn compare_resource(a: &[u8], b: &[u8]) -> Change {
    let (Ok(ra), Ok(rb)) = (resource::parse(a), resource::parse(b)) else {
        return Change::Changed("different bytes (not compiled resources, so nothing finer to compare)".into(), Changes::default());
    };
    let mut differ: Vec<String> = Vec::new();
    let tags = |r: &resource::Resource, d: &[u8]| r.contents(d).map(|(x, _)| x.tag_str()).collect::<Vec<_>>();
    if tags(&ra, a) != tags(&rb, b) {
        let (x, y) = (tags(&ra, a), tags(&rb, b));
        let kinds: std::collections::BTreeSet<&String> = x.iter().chain(&y).collect();
        let of = |list: &[String], k: &String| list.iter().filter(|t| *t == k).count();
        let counts: Vec<String> = kinds.into_iter().map(|k| (k, of(&x, k), of(&y, k))).filter(|(_, m, n)| m != n).map(|(k, m, n)| format!("{k} {m} -> {n}")).collect();
        return Change::Changed(if counts.is_empty() { "the same blocks in another order".into() } else { format!("other blocks: {}", counts.join(", ")) }, Changes::default());
    }
    differ.extend(ra.contents(a).zip(rb.contents(b)).filter(|(x, y)| x.1 != y.1).map(|(x, _)| x.0.tag_str()));
    if ra.after(a) != rb.after(b) {
        differ.push("the data after the blocks".into());
    }
    if differ.is_empty() {
        Change::Recompiled
    } else {
        Change::Changed(format!("{} differ{}", differ.join(", "), if differ.len() == 1 { "s" } else { "" }), Changes::default())
    }
}

/// Every path whose file is not the same in both paks, sorted by path.
pub(crate) fn compare(a: &vpk::Vpk, b: &vpk::Vpk, game: Option<&gamefiles::GameFiles>) -> Result<Vec<(String, Change)>, String> {
    let theirs: std::collections::BTreeMap<&str, &vpk::Entry> = b.entries.iter().map(|e| (e.path.as_str(), e)).collect();
    let ours: std::collections::BTreeMap<&str, &vpk::Entry> = a.entries.iter().map(|e| (e.path.as_str(), e)).collect();
    let mut out: Vec<(String, Change)> = ours.keys().filter(|p| !theirs.contains_key(*p)).map(|p| (p.to_string(), Change::OnlyFirst)).collect();
    let both: Vec<(&str, &vpk::Entry, &vpk::Entry)> = ours.iter().filter_map(|(p, e)| theirs.get(p).map(|f| (*p, *e, *f))).collect();
    // a file these refer to: a clip's skeleton
    let find = |p: &str| [a, b].iter().find_map(|v| v.find(p).and_then(|e| v.read(e).ok())).or_else(|| game.and_then(|g| lint::Game::read(g, p)));
    // no file waits for another, and none is held longer than it takes to compare
    let compared = lint::par::map(&both, |&(p, e, f)| -> Result<Option<(String, Change)>, String> {
        // the bytes themselves: the CRC in a pak's directory is only what its maker wrote there
        let x = a.read(e).map_err(|err| format!("{}: {p}: {err}", a.dir_path.display()))?;
        let y = b.read(f).map_err(|err| format!("{}: {p}: {err}", b.dir_path.display()))?;
        if x == y {
            return Ok(None);
        }
        Ok(Some((p.to_string(), match compare_resource(&x, &y) {
            Change::Changed(why, _) => Change::Changed(why, crate::says::differences(p, &x, &y, &find)),
            c => c,
        })))
    });
    for c in compared {
        out.extend(c?);
    }
    for p in theirs.keys().filter(|p| !ours.contains_key(*p)) {
        out.push((p.to_string(), Change::OnlySecond));
    }
    out.sort_by(|x, y| x.0.cmp(&y.0));
    Ok(out)
}

/// The SHA-256 of every file a pak's bytes are in, its own first.
pub(crate) fn hashes(v: &vpk::Vpk) -> Result<Vec<String>, String> {
    v.files().iter().map(|p| grade::sha256::file(p).map_err(|e| format!("{}: {e}", p.display()))).collect()
}

/// `diff --json`: the two paks (path, sha256, file count), the counts the first text line says, and every path that is
/// not the same bytes in both.
fn diff_json(state: &str, paks: [(&Path, &str, usize); 2], same: usize, changes: &[(String, Change)]) -> String {
    use crate::jsonout::{arr, Obj};
    let pak = |(path, sha, files): (&Path, &str, usize)| Obj::new().str("vpk", &path.display().to_string()).str("sha256", sha).int("files", files as i64).build();
    let count = |f: &dyn Fn(&Change) -> bool| changes.iter().filter(|(_, c)| f(c)).count() as i64;
    let counts = Obj::new()
        .int("same", same as i64)
        .int("recompiled", count(&|c| *c == Change::Recompiled))
        .int("changed", count(&|c| matches!(c, Change::Changed(..))))
        .int("only_a", count(&|c| *c == Change::OnlyFirst))
        .int("only_b", count(&|c| *c == Change::OnlySecond))
        .build();
    let items = arr(changes.iter().map(|(path, c)| {
        let (what, why) = match c {
            Change::OnlyFirst => ("only_a", None),
            Change::OnlySecond => ("only_b", None),
            Change::Recompiled => ("recompiled", None),
            Change::Changed(why, d) => ("changed", Some((why.as_str(), d))),
        };
        let o = Obj::new().str("path", path).str("change", what).opt_str("why", why.map(|w| w.0));
        let Some((_, d)) = why else { return o.build() };
        o.raw("differences", arr(d.list.iter().map(|c| Obj::new().str("name", &c.path).opt_str("a", c.ours.as_deref()).opt_str("b", c.valve.as_deref()).build()))).int("not_listed", d.more as i64).build()
    }));
    let [a, b] = paks;
    Obj::new().str("schema", "magician.diff/1").str("state", state).raw("a", pak(a)).raw("b", pak(b)).raw("counts", counts).raw("changes", items).build()
}

/// Two paks' names, each with as many of its folders as it takes to tell them apart: most paks are called the same.
fn apart(a: &Path, b: &Path) -> (String, String) {
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let (a, b) = (parts(a), parts(b));
    let last = |p: &[String], n: usize| p[p.len().saturating_sub(n)..].join("/");
    let n = (1..=a.len().max(b.len())).find(|&n| last(&a, n) != last(&b, n)).unwrap_or(1);
    (last(&a, n), last(&b, n))
}

fn files(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}


/// Semantic impact, pre-flight Asset IntelliSense risks, and cinematography hints for one changed file.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct SemanticEntry {
    pub path: String,
    pub domain: &'static str,
    pub art_only: bool,
    pub impacts: Vec<&'static str>,
    pub risks: Vec<String>,
    pub sight_hint: Option<String>,
}

fn domain_label(d: sight::brief::AssetDomain) -> &'static str {
    use sight::brief::AssetDomain as D;
    match d {
        D::HeroModel => "hero_model",
        D::WeaponModel => "weapon_model",
        D::PropOrNpcModel => "prop_model",
        D::MaterialOrTexture => "material_or_texture",
        D::VfxParticle => "vfx",
        D::HudOrCrosshair => "hud",
        D::Audio => "audio",
        D::Other => "other",
    }
}

fn push_unique(v: &mut Vec<&'static str>, tag: &'static str) {
    if !v.contains(&tag) {
        v.push(tag);
    }
}

/// Analyze one changed file using Magician's domain parsers (cloth physics, PBR profiles, SVG crosshair
/// contrast/symmetry, and diff descriptions) to emit deterministic impacts, reshoot risks, and sight hints.
pub(crate) fn analyze_semantic(
    path: &str,
    change: &Change,
    a_bytes: Option<&[u8]>,
    b_bytes: Option<&[u8]>,
    find_a: &dyn Fn(&str) -> Option<Vec<u8>>,
    find_b: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> SemanticEntry {
    let domain = sight::brief::classify_mod_path(path);
    let mut entry = SemanticEntry {
        path: path.to_string(),
        domain: domain_label(domain),
        art_only: true,
        impacts: Vec::new(),
        risks: Vec::new(),
        sight_hint: None,
    };

    match change {
        Change::Recompiled => {
            entry.impacts.push("recompile_only");
            return entry;
        }
        Change::OnlyFirst => {
            entry.art_only = false;
            entry.impacts.push("removed_file");
            entry.risks.push(format!("{path} removed in second pak; verify no live reference breaks"));
            return entry;
        }
        Change::OnlySecond => {
            entry.impacts.push("added_file");
            if !matches!(domain, sight::brief::AssetDomain::MaterialOrTexture | sight::brief::AssetDomain::HudOrCrosshair) {
                entry.art_only = false;
            }
        }
        Change::Changed(_, d) => {
            if d.list.is_empty() || d.list.iter().any(|c| !c.art) {
                entry.art_only = false;
            }
            for row in &d.list {
                let p = row.path.to_ascii_lowercase();
                if p.contains("vertices moved") || p.starts_with("mesh ") && p.contains("triangles") {
                    push_unique(&mut entry.impacts, "geometry");
                }
                if p.contains("held by other bones") {
                    push_unique(&mut entry.impacts, "skinning");
                    entry.risks.push("skin weights changed: verify posed animation clips, not static T-pose".into());
                }
                if p.contains("elsewhere on the texture") {
                    push_unique(&mut entry.impacts, "uv_mapping");
                }
                if p.starts_with("bone ") {
                    if p.contains("rotated ") && !p.contains("rotated 0.0 deg") {
                        push_unique(&mut entry.impacts, "bone_rotation");
                    } else {
                        push_unique(&mut entry.impacts, "bone_transform");
                    }
                    entry.risks.push(format!("{}: verify IK, attachments, and hitboxes", row.path));
                }
                if p.starts_with("hitbox ") {
                    push_unique(&mut entry.impacts, "hitbox");
                    entry.risks.push(format!("hitbox changed ({}): re-verify combat hit registration", row.path));
                }
                if p.starts_with("cloth ") {
                    push_unique(&mut entry.impacts, "cloth_physics");
                }
                if p.contains("dimensions changed") {
                    push_unique(&mut entry.impacts, "texture_size");
                    entry.risks.push("texture dimensions changed: verify mipmaps and texel density".into());
                }
                if p.contains("reflectivity luma") {
                    push_unique(&mut entry.impacts, "pbr_albedo");
                }
                if p.contains("alpha, off by") {
                    push_unique(&mut entry.impacts, "pbr_alpha_or_metal");
                }
                if p.contains("(order)") {
                    push_unique(&mut entry.impacts, "operator_order");
                    entry.risks.push(format!("{} reordered: execution order changed even if scalar values match", row.path));
                }
            }
        }
    }

    let ext = path.rsplit('.').next().unwrap_or("");
    if ext == "vmdl_c" {
        let mut meshes: Vec<String> = Vec::new();
        if let Change::Changed(_, d) = change {
            for row in &d.list {
                if let Some(rest) = row.path.strip_prefix("mesh ") {
                    let name = rest.split(',').next().unwrap_or("").trim();
                    if !name.is_empty() && !meshes.iter().any(|m| m == name) {
                        meshes.push(name.to_string());
                    }
                } else if let Some(rest) = row.path.strip_prefix("materials of ") {
                    let name = rest.trim();
                    if !name.is_empty() && !meshes.iter().any(|m| m == name) {
                        meshes.push(name.to_string());
                    }
                }
            }
        }
        entry.sight_hint = Some(if meshes.is_empty() { "changed".into() } else { meshes.join("|") });
        if let Some(bytes) = b_bytes {
            if let Ok(Some(fe)) = mesh::cloth::read(bytes) {
                let geom_issues = lint::cloth::rest_and_leash(&fe);
                let pen = geom_issues.iter().filter(|g| g.min_clearance < 0.0).count();
                let leash = geom_issues.iter().filter(|g| g.leash_ratio.is_some_and(|r| r > 1.0)).count();
                if pen > 0 {
                    push_unique(&mut entry.impacts, "cloth_physics");
                    entry.risks.push(format!("cloth rest-pose collider penetration on {pen} free node(s): check cloth before filming"));
                }
                if leash > 0 {
                    push_unique(&mut entry.impacts, "cloth_physics");
                    entry.risks.push(format!("cloth stray-radius leash saturated on {leash} node(s) under hero fall"));
                }
            }
        }
    } else if ext == "vmat_c" {
        let stem = path.rsplit('/').next().unwrap_or(path).trim_end_matches("_c");
        entry.sight_hint = Some(stem.to_string());
        if let Some(bytes) = b_bytes {
            let prev_probs: std::collections::BTreeSet<String> = a_bytes
                .map(|ab| lint::pbrcombo::problems(ab).into_iter().collect())
                .unwrap_or_default();
            for prob in lint::pbrcombo::problems(bytes) {
                if !prev_probs.contains(&prob) {
                    push_unique(&mut entry.impacts, "pbr_compile_error");
                    entry.risks.push(format!("pbr.vfx combo conflict: {prob}"));
                }
            }
            if let Ok(mb) = resource::material::from_compiled(bytes) {
                let prev_sw: std::collections::BTreeSet<(String, char)> = a_bytes
                    .and_then(|ab| resource::material::from_compiled(ab).ok())
                    .map(|ma| lint::matparams::split_windows(&ma).into_iter().map(|(k, c, _, _, _)| (k, c)).collect())
                    .unwrap_or_default();
                for (param, ch, _, lo, hi) in lint::matparams::split_windows(&mb) {
                    if !prev_sw.contains(&(param.clone(), ch)) {
                        push_unique(&mut entry.impacts, "pbr_compile_error");
                        entry.risks.push(format!("material split window on {param} ({ch}: {lo:.2}..{hi:.2})"));
                    }
                }
                let pb = mb.pbr_profile();
                let pa = a_bytes
                    .and_then(|ab| resource::material::from_compiled(ab).ok())
                    .map(|ma| ma.pbr_profile());
                if pb.wants_grazing_angle() {
                    push_unique(&mut entry.impacts, "pbr_specular");
                    if !pa.is_some_and(|p| p.wants_grazing_angle()) {
                        entry.risks.push("newly metallic/sheen/glossy PBR surface: use oblique grazing angle (~30 deg) instead of flat front-on".into());
                    }
                }
                if pb.wants_dark_check() {
                    push_unique(&mut entry.impacts, "pbr_emissive");
                    let prev_si = pa.map_or(0.0, |p| p.self_illum_scale);
                    if (pb.self_illum_scale - prev_si).abs() > 0.25 || pa.is_none() {
                        entry.risks.push(format!("emissive surface (self_illum_scale={:.2}): run dark-region / bloom readability check", pb.self_illum_scale));
                    }
                }
            }
        }
    } else if ext == "vsvg_c" || ext == "svg" {
        entry.sight_hint = Some("hud_matrix".into());
        if let Some(bytes) = b_bytes {
            if let Some(svg_b) = sight::hud::CrosshairSvg::parse(bytes) {
                let rep_b = svg_b.evaluate(64, 64, sight::hud::CrosshairState::Idle);
                if rep_b.min_plate_contrast < 2.0 {
                    push_unique(&mut entry.impacts, "hud_contrast");
                    entry.risks.push(format!(
                        "crosshair contrast drops to {:.2}:1 on {} (< 2.0 WCAG severe visibility loss)",
                        rep_b.min_plate_contrast, rep_b.worst_plate
                    ));
                }
                if rep_b.center_offset_px.0.abs() > 2.0 || rep_b.center_offset_px.1.abs() > 2.0 {
                    push_unique(&mut entry.impacts, "hud_symmetry");
                    entry.risks.push(format!(
                        "crosshair centroid off-center by ({:.2}, {:.2}) px on 64x64 grid",
                        rep_b.center_offset_px.0, rep_b.center_offset_px.1
                    ));
                }
                if rep_b.head_obscuration_12px > 0.65 {
                    push_unique(&mut entry.impacts, "hud_obscuration");
                    entry.risks.push(format!(
                        "crosshair covers {:.0}% of 12px head circle at center",
                        rep_b.head_obscuration_12px * 100.0
                    ));
                }
            }
        }
    } else if ext == "vpcf_c" {
        push_unique(&mut entry.impacts, "vfx_phase");
        let measure_tl = |bytes: &[u8], reader: &dyn Fn(&str) -> Option<Vec<u8>>| -> Option<lint::cue::VfxTimeline> {
            let root = resource::kv3_block(bytes, b"DATA")?.ok()?;
            let sys = |p: &str| reader(p).and_then(|d| resource::kv3_block(&d, b"DATA")?.ok());
            let measured = lint::cue::Measured::default();
            let files = lint::cue::Files { system: &sys, bytes: reader, pictures: &measured, shine: lint::cue::brightest };
            let cue = lint::cue::measure(path, &root, &files);
            Some(lint::cue::VfxTimeline::from_cue(&cue))
        };
        let tl_b = b_bytes.and_then(|bb| measure_tl(bb, find_b));
        let tl_a = a_bytes.and_then(|ab| measure_tl(ab, find_a));
        if let Some(tb) = &tl_b {
            let (ws, wp, we) = tb.sample_window(None);
            entry.sight_hint = Some(format!("vfx_window[{ws:.2},{wp:.2},{we:.2}]"));
            if let Some(ta) = &tl_a {
                let phases_a: std::collections::BTreeSet<_> = ta.phases.iter().map(|p| p.phase).collect();
                let phases_b: std::collections::BTreeSet<_> = tb.phases.iter().map(|p| p.phase).collect();
                for added in phases_b.difference(&phases_a) {
                    entry.risks.push(format!("VFX added phase '{}' (capture window {ws:.2}..{we:.2}s)", added.as_str()));
                }
                for removed in phases_a.difference(&phases_b) {
                    entry.risks.push(format!("VFX removed phase '{}'", removed.as_str()));
                }
                if tb.max_bloom >= 1.5 && tb.max_bloom > ta.max_bloom * 1.5 + 0.1 {
                    push_unique(&mut entry.impacts, "vfx_bloom");
                    entry.risks.push(format!("VFX peak bloom jumped {:.2} -> {:.2}: check glare/readability at t={:.2}s", ta.max_bloom, tb.max_bloom, tb.peak_time));
                }
                if tb.max_overdraw >= 4.0 && tb.max_overdraw > ta.max_overdraw * 1.8 + 0.5 {
                    push_unique(&mut entry.impacts, "vfx_overdraw");
                    entry.risks.push(format!("VFX peak overdraw jumped {:.1} -> {:.1}", ta.max_overdraw, tb.max_overdraw));
                }
                if (tb.peak_time - ta.peak_time).abs() > 0.15 {
                    entry.risks.push(format!("VFX peak timing shifted {:.2}s -> {:.2}s: update capture beat", ta.peak_time, tb.peak_time));
                }
                let tw_a = ta.phases.iter().any(|p| p.through_walls);
                let tw_b = tb.phases.iter().any(|p| p.through_walls);
                if !tw_a && tw_b {
                    push_unique(&mut entry.impacts, "vfx_through_walls");
                    entry.risks.push("VFX gained a through-walls / depth-disabled layer".into());
                }
            } else {
                if tb.max_bloom >= 2.5 {
                    push_unique(&mut entry.impacts, "vfx_bloom");
                    entry.risks.push(format!("new VFX has high peak bloom ({:.2}): check glare/readability at t={:.2}s", tb.max_bloom, tb.peak_time));
                }
                if tb.max_overdraw >= 6.0 {
                    push_unique(&mut entry.impacts, "vfx_overdraw");
                    entry.risks.push(format!("new VFX has high peak overdraw ({:.1})", tb.max_overdraw));
                }
                if tb.phases.iter().any(|p| p.through_walls) {
                    push_unique(&mut entry.impacts, "vfx_through_walls");
                    entry.risks.push("new VFX contains a through-walls / depth-disabled layer".into());
                }
            }
        } else {
            entry.sight_hint = Some("vfx_timeline".into());
        }
    }

    entry.risks.sort();
    entry.risks.dedup();
    entry
}

fn semantic_diff_json(
    state: &str,
    paks: [(&Path, &str, usize); 2],
    same: usize,
    changes: &[(String, Change)],
    semantics: &[SemanticEntry],
) -> String {
    use crate::jsonout::{arr, Obj};
    let pak = |(path, sha, files): (&Path, &str, usize)| Obj::new().str("vpk", &path.display().to_string()).str("sha256", sha).int("files", files as i64).build();
    let count = |f: &dyn Fn(&Change) -> bool| changes.iter().filter(|(_, c)| f(c)).count() as i64;
    let changed_n = count(&|c| matches!(c, Change::Changed(..)));
    let only_a_n = count(&|c| *c == Change::OnlyFirst);
    let only_b_n = count(&|c| *c == Change::OnlySecond);
    let reshoot_needed = (changed_n + only_a_n + only_b_n) > 0;
    let total_risks: usize = semantics.iter().map(|s| s.risks.len()).sum();

    let counts = Obj::new()
        .int("same", same as i64)
        .int("recompiled", count(&|c| *c == Change::Recompiled))
        .int("changed", changed_n)
        .int("only_a", only_a_n)
        .int("only_b", only_b_n)
        .int("art_only", semantics.iter().filter(|s| s.art_only).count() as i64)
        .int("reshoot_risks", total_risks as i64)
        .build();

    let items = arr(changes.iter().zip(semantics).map(|((path, c), sem)| {
        let (what, why) = match c {
            Change::OnlyFirst => ("only_a", None),
            Change::OnlySecond => ("only_b", None),
            Change::Recompiled => ("recompiled", None),
            Change::Changed(why, d) => ("changed", Some((why.as_str(), d))),
        };
        let impacts = arr(sem.impacts.iter().map(|s| crate::jsonout::s(s)));
        let risks = arr(sem.risks.iter().map(|s| crate::jsonout::s(s)));
        let o = Obj::new()
            .str("path", path)
            .str("domain", sem.domain)
            .str("change", what)
            .bool("art_only", sem.art_only)
            .raw("impacts", impacts)
            .raw("reshoot_risks", risks)
            .opt_str("sight_hint", sem.sight_hint.as_deref())
            .opt_str("why", why.map(|w| w.0));
        let Some((_, d)) = why else { return o.build() };
        o.raw(
            "differences",
            arr(d.list.iter().map(|c| {
                Obj::new()
                    .str("name", &c.path)
                    .opt_str("a", c.ours.as_deref())
                    .opt_str("b", c.valve.as_deref())
                    .bool("art", c.art)
                    .build()
            })),
        )
        .int("not_listed", d.more as i64)
        .build()
    }));

    let [a, b] = paks;
    Obj::new()
        .str("schema", "magician.semantic-diff/1")
        .str("state", state)
        .bool("reshoot_needed", reshoot_needed)
        .raw("a", pak(a))
        .raw("b", pak(b))
        .raw("counts", counts)
        .raw("changes", items)
        .build()
}

pub fn cmd_semantic_diff(args: &[String]) -> R {
    let mut extended = Vec::with_capacity(args.len() + 1);
    extended.push("--semantic".to_string());
    extended.extend_from_slice(args);
    cmd_diff(&extended)
}

pub fn cmd_diff(args: &[String]) -> R {
    let p = positional(args);
    let (Some(pa), Some(pb)) = (p.first(), p.get(1)) else {
        return Err(Stop::Usage("diff <a.vpk> <b.vpk>".into()));
    };
    let verbose = args.iter().any(|x| x == "--verbose");
    let semantic = args.iter().any(|x| x == "--semantic");
    let (pa, pb) = (Path::new(pa.as_str()), Path::new(pb.as_str()));
    let (a, b) = (open(pa)?, open(pb)?);
    let (all_a, all_b) = (hashes(&a)?, hashes(&b)?);
    let (sa, sb) = (all_a[0].clone(), all_b[0].clone());
    let (na, nb) = apart(pa, pb);
    if all_a == all_b {
        say!("the same file: {}, sha256 {sa}", files(a.entries.len()));
        if json_mode() {
            if semantic {
                outln!("{}", semantic_diff_json("the same file", [(pa, &sa, a.entries.len()), (pb, &sb, b.entries.len())], a.entries.len(), &[], &[]));
            } else {
                outln!("{}", diff_json("the same file", [(pa, &sa, a.entries.len()), (pb, &sb, b.entries.len())], a.entries.len(), &[]));
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    let game = game_dir(args).ok().map(|g| gamefiles::GameFiles::open(&g, None));
    let changes = compare(&a, &b, game.as_ref())?;
    let count = |f: &dyn Fn(&Change) -> bool| changes.iter().filter(|(_, c)| f(c)).count();
    let only_a = count(&|c| *c == Change::OnlyFirst);
    let only_b = count(&|c| *c == Change::OnlySecond);
    let recompiled = count(&|c| *c == Change::Recompiled);
    let changed = count(&|c| matches!(c, Change::Changed(..)));
    // a path that a pak lists twice is one file to the game
    let paths: std::collections::BTreeSet<&str> = a.entries.iter().map(|e| e.path.as_str()).collect();
    let same = paths.len() - only_a - recompiled - changed;
    let differs = only_a + only_b + changed > 0;
    say!(
        "{}: {na} has {}, {nb} {}; {same} the same bytes, {recompiled} the same contents in different bytes, {changed} different, {only_a} only in {na}, {only_b} only in {nb}",
        if differs { "different" } else { "the same files" },
        files(a.entries.len()),
        files(b.entries.len())
    );
    for (what, pick) in [
        (format!("only in {na}"), &(|c: &Change| *c == Change::OnlyFirst) as &dyn Fn(&Change) -> bool),
        (format!("only in {nb}"), &|c: &Change| *c == Change::OnlySecond),
        ("different contents".to_string(), &|c: &Change| matches!(c, Change::Changed(..))),
        ("the same contents, recompiled (only the compiler's record differs)".to_string(), &|c: &Change| *c == Change::Recompiled),
    ] {
        let these: Vec<&(String, Change)> = changes.iter().filter(|(_, c)| pick(c)).collect();
        if these.is_empty() {
            continue;
        }
        say!("{what} ({}):", these.len());
        for (p, c) in these {
            match c {
                Change::Changed(why, d) => {
                    say!("  {p}  ({why})");
                    let shown = if verbose { d.list.len() } else { LISTED };
                    for c in d.list.iter().take(shown) {
                        say!("      {}", crate::says::line(c, &na, &nb));
                    }
                    if d.len() > shown {
                        say!("      and {} more{}", d.len() - shown, if verbose { "" } else { " (--verbose)" });
                    }
                }
                _ => say!("  {p}"),
            }
        }
    }
    say!("sha256 {sa}  {}\nsha256 {sb}  {}", pa.display(), pb.display());
    let semantics: Vec<SemanticEntry> = if semantic {
        changes
            .iter()
            .map(|(path, c)| {
                let ab = a.find(path).and_then(|e| a.read(e).ok());
                let bb = b.find(path).and_then(|e| b.read(e).ok());
                let find_a = |p: &str| a.find(p).and_then(|e| a.read(e).ok()).or_else(|| game.as_ref().and_then(|g| lint::Game::read(g, p)));
                let find_b = |p: &str| b.find(p).and_then(|e| b.read(e).ok()).or_else(|| game.as_ref().and_then(|g| lint::Game::read(g, p)));
                analyze_semantic(path, c, ab.as_deref(), bb.as_deref(), &find_a, &find_b)
            })
            .collect()
    } else {
        Vec::new()
    };
    if semantic {
        say!("semantic-diff: reshoot_needed={differs}, pre-flight risks={}", semantics.iter().map(|s| s.risks.len()).sum::<usize>());
        for s in &semantics {
            if !s.impacts.is_empty() || !s.risks.is_empty() {
                say!("  [{}] {}  impacts=[{}]{}", s.domain, s.path, s.impacts.join(", "), s.sight_hint.as_deref().map_or(String::new(), |h| format!("  sight={h}")));
                for r in &s.risks {
                    say!("      ! {r}");
                }
            }
        }
    }
    if json_mode() {
        let state = if differs { "different" } else { "the same files" };
        if semantic {
            outln!("{}", semantic_diff_json(state, [(pa, &sa, a.entries.len()), (pb, &sb, b.entries.len())], same, &changes, &semantics));
        } else {
            outln!("{}", diff_json(state, [(pa, &sa, a.entries.len()), (pb, &sb, b.entries.len())], same, &changes));
        }
    }
    Ok(ExitCode::from(if differs { cli::BROKEN } else { cli::CLEAN }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A compiled resource with the given blocks after its RERL, and `tail` after them (resource::synth_with).
    fn res(blocks: &[(&[u8; 4], &[u8])], tail: &[u8]) -> Vec<u8> {
        let mut d = resource::synth_with(&[], &blocks.iter().map(|(t, b)| (**t, b.to_vec())).collect::<Vec<_>>());
        d.extend_from_slice(tail);
        d
    }

    #[test]
    fn a_recompile_differs_only_in_the_compiler_s_record() {
        let a = res(&[(b"RED2", b"compiled on monday"), (b"DATA", b"the same kv3")], b"pixels");
        let b = res(&[(b"RED2", b"compiled on tuesday, elsewhere"), (b"DATA", b"the same kv3")], b"pixels");
        assert_eq!(compare_resource(&a, &b), Change::Recompiled);
        let c = res(&[(b"RED2", b"x"), (b"DATA", b"another kv3")], b"pixels");
        assert_eq!(compare_resource(&a, &c), Change::Changed("DATA differs".into(), Changes::default()));
        let d = res(&[(b"RED2", b"x"), (b"DATA", b"the same kv3")], b"other pixels");
        assert_eq!(compare_resource(&a, &d), Change::Changed("the data after the blocks differs".into(), Changes::default()));
        let e = res(&[(b"DATA", b"the same kv3"), (b"ANIM", b"x"), (b"ANIM", b"y")], b"pixels");
        assert_eq!(compare_resource(&res(&[(b"DATA", b"the same kv3")], b"pixels"), &e), Change::Changed("other blocks: ANIM 0 -> 2".into(), Changes::default()));
        assert!(matches!(compare_resource(b"plain", b"text"), Change::Changed(w, _) if w.contains("not compiled resources")));
    }

    #[test]
    fn two_paks_compare_path_by_path() {
        let d = std::env::temp_dir().join(format!("magician-diff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let same = res(&[(b"DATA", b"kept")], b"");
        let a = d.join("pak01_dir.vpk");
        let b = d.join("pak10_dir.vpk");
        vpk::write(&a, &[
            ("materials/a.vmat_c".to_string(), same.clone()),
            ("materials/b.vmat_c".to_string(), res(&[(b"RED2", b"one"), (b"DATA", b"b")], b"")),
            ("materials/c.vmat_c".to_string(), res(&[(b"DATA", b"c")], b"")),
            ("materials/old.vmat_c".to_string(), same.clone()),
        ]).unwrap();
        vpk::write(&b, &[
            ("materials/a.vmat_c".to_string(), same.clone()),
            ("materials/b.vmat_c".to_string(), res(&[(b"RED2", b"two"), (b"DATA", b"b")], b"")),
            ("materials/c.vmat_c".to_string(), res(&[(b"DATA", b"C!")], b"")),
            ("materials/new.vmat_c".to_string(), same),
        ]).unwrap();
        let c = compare(&open(&a).unwrap(), &open(&b).unwrap(), None).unwrap();
        assert_eq!(c, vec![
            ("materials/b.vmat_c".to_string(), Change::Recompiled),
            ("materials/c.vmat_c".to_string(), Change::Changed("DATA differs".into(), Changes::default())),
            ("materials/new.vmat_c".to_string(), Change::OnlySecond),
            ("materials/old.vmat_c".to_string(), Change::OnlyFirst),
        ]);
        assert!(compare(&open(&a).unwrap(), &open(&a).unwrap(), None).unwrap().is_empty());
        // Real case: a file's bytes changed under the CRC its directory gives, and the two were "the same"
        let mut bytes = std::fs::read(&a).unwrap();
        let last = bytes.len() - 1 - bytes.iter().rev().position(|&x| x == b'c').unwrap();
        bytes[last] = b'k';
        let t = d.join("pak20_dir.vpk");
        std::fs::write(&t, &bytes).unwrap();
        assert_eq!(compare(&open(&a).unwrap(), &open(&t).unwrap(), None).unwrap().len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}

#[cfg(test)]
mod semantic_diff_tests {
    use super::*;

    #[test]
    fn magician_semantic_diff_flags_recompiled_no_reshoot_and_crosshair_contrast_risk() {
        let none_fn = |_: &str| None;
        let re = analyze_semantic("models/heroes/x.vmdl_c", &Change::Recompiled, None, None, &none_fn, &none_fn);
        assert_eq!(re.impacts, vec!["recompile_only"]);
        assert!(re.risks.is_empty());

        let low_contrast_svg = br##"<svg viewBox="0 0 64 64"><circle cx="44" cy="32" r="4" fill="#d8e0e8"/></svg>"##;
        let ch = Change::Changed("DATA differs".into(), Changes::default());
        let hud = analyze_semantic("panorama/images/hud/reticle.vsvg_c", &ch, None, Some(low_contrast_svg), &none_fn, &none_fn);
        assert_eq!(hud.domain, "hud");
        assert!(hud.impacts.contains(&"hud_contrast"));
        assert!(hud.impacts.contains(&"hud_symmetry"));
        assert!(hud.risks.iter().any(|r| r.contains("WCAG")));
        assert_eq!(hud.sight_hint.as_deref(), Some("hud_matrix"));

        // PBR compile conflict: F_SHEEN + F_DETAIL on pbr.vfx
        use resource::kv3::Value;
        let ip = |k: &str, v: i64| Value::Object(vec![("m_name".into(), Value::Str(k.into())), ("m_nValue".into(), Value::Int(v))]);
        let bad_mat = Value::Object(vec![
            ("m_materialName".into(), Value::Str("materials/x/a.vmat".into())),
            ("m_shaderName".into(), Value::Str("pbr.vfx".into())),
            ("m_intParams".into(), Value::Array(vec![ip("F_SHEEN", 1), ip("F_DETAIL", 1)])),
        ]);
        let bad_vmat = resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&bad_mat))]);
        let mat_sem = analyze_semantic("materials/x/a.vmat_c", &ch, None, Some(&bad_vmat), &none_fn, &none_fn);
        assert!(mat_sem.impacts.contains(&"pbr_compile_error"), "impacts={:?}", mat_sem.impacts);
        assert!(mat_sem.risks.iter().any(|r| r.contains("pbr.vfx combo conflict")), "risks={:?}", mat_sem.risks);
    }
}
