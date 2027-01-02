//! What differs between two versions of one compiled file, in the terms of what it is: a material's parameters, a
//! texture's pixels, a model's surfaces and cloth, the values of an effect, a sound, a clip or a data file. For
//! `magician diff`, which knows only that a block's bytes are not the same.

use lint::changes::{between, show, Change, Changes};
use mesh::model::{Hitbox, Surface};
use std::collections::BTreeMap;

fn row(name: impl Into<String>, a: Option<String>, b: Option<String>) -> Change {
    Change { path: name.into(), ours: a, valve: b, art: false }
}

/// Every named thing that is on one side only, or other on the two.
fn named<T, S: Fn(&T) -> String>(a: &BTreeMap<String, T>, b: &BTreeMap<String, T>, what: &str, say: S, out: &mut Vec<Change>) {
    let names: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for n in names {
        let (x, y) = (a.get(n).map(&say), b.get(n).map(&say));
        if x != y {
            out.push(row(format!("{what} {n}"), x, y));
        }
    }
}

/// What differs in one file, first pak's side first; nothing when nothing this reads does.
pub fn differences(
    path: &str,
    a: &[u8],
    b: &[u8],
    read_a: &dyn Fn(&str) -> Option<Vec<u8>>,
    read_b: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Changes {
    let lower_path = path.to_ascii_lowercase();
    let list = match path.rsplit('.').next().unwrap_or("") {
        "vmat_c" => crate::materialcmd::between(a, b),
        "vtex_c" => texture(a, b),
        "vmdl_c" => return model(a, b),
        "vxml_c" => return layout(a, b),
        "vcss_c" | "vjs_c" | "vts_c" | "vsvg_c" => return panorama_text(a, b),
        "txt" if lint::localize::is_localization_path(path) => return localization(a, b),
        "gi" | "cfg" | "txt" | "vcfg" => return text_lines(a, b),
        _ if lower_path.contains(".gi.magician-backup-") || lower_path.ends_with(".gi.bak") || lower_path.ends_with(".gi.old") => return text_lines(a, b),
        _ if crate::changescmd::reads(path) => {
            return match crate::changescmd::values(path, a, b, read_a, read_b) {
                Ok(c) => c,
                Err(e) => Changes { list: vec![row(format!("could not compare {path}: {e}"), None, None)], more: 0 },
            };
        }
        _ => return data(a, b),
    };
    Changes { list, more: 0 }
}

const MAX_TEXT_DIFFS: usize = 200;

/// What differs in a compiled Panorama layout: element ids and panel types (`lint::layout`), falling back to text lines
/// when the id and panel-type sets are unchanged (e.g. attribute or stylesheet edits).
fn layout(a: &[u8], b: &[u8]) -> Changes {
    let mut out = Vec::new();
    let set_diff = |label: &str, xa: Option<std::collections::BTreeSet<String>>, xb: Option<std::collections::BTreeSet<String>>, out: &mut Vec<Change>| {
        let (Some(p), Some(q)) = (xa, xb) else { return };
        for n in p.difference(&q) {
            out.push(row(format!("{label} {n}"), Some("present".into()), None));
        }
        for n in q.difference(&p) {
            out.push(row(format!("{label} {n}"), None, Some("present".into())));
        }
    };
    set_diff("layout id", lint::layout::ids(a), lint::layout::ids(b), &mut out);
    set_diff("panel type", lint::layout::panel_types(a), lint::layout::panel_types(b), &mut out);
    if !out.is_empty() {
        return Changes { list: out, more: 0 };
    }
    panorama_text(a, b)
}

/// Extract text payload from a compiled Panorama resource (`u32 crc + u16 names + entries + text`) or bare text.
fn panorama_body(data: &[u8]) -> Option<String> {
    let r = resource::parse(data).ok()?;
    let d = resource::block_bytes(data, r.block(b"DATA")?);
    if d.is_empty() {
        return None;
    }
    if !d.contains(&0) {
        if let Ok(t) = std::str::from_utf8(d) {
            return Some(t.to_string());
        }
    }
    let names = u16::from_le_bytes([*d.get(4)?, *d.get(5)?]);
    let mut at = 6usize;
    for _ in 0..names {
        let end = d.get(at..)?.iter().position(|&c| c == 0)?;
        at = at.checked_add(end + 1 + 8)?;
    }
    let text = d.get(at..)?;
    std::str::from_utf8(text).ok().map(str::to_string)
}

fn panorama_text(a: &[u8], b: &[u8]) -> Changes {
    let (Some(ta), Some(tb)) = (panorama_body(a), panorama_body(b)) else {
        return Changes::default();
    };
    line_diff(&ta, &tb)
}

fn text_lines(a: &[u8], b: &[u8]) -> Changes {
    let (Ok(ta), Ok(tb)) = (lint::localize::decode_text(a), lint::localize::decode_text(b)) else {
        return Changes::default();
    };
    line_diff(&ta, &tb)
}

fn line_diff(ta: &str, tb: &str) -> Changes {
    let lines = |t: &str| {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for l in t.lines().map(|s| s.trim_end_matches('\r').trim()).filter(|s| !s.is_empty()) {
            let s = if l.chars().count() > 140 { format!("{}...", l.chars().take(140).collect::<String>()) } else { l.to_string() };
            *m.entry(s).or_insert(0) += 1;
        }
        m
    };
    let (ma, mb) = (lines(ta), lines(tb));
    let keys: std::collections::BTreeSet<&String> = ma.keys().chain(mb.keys()).collect();
    let mut list = Vec::new();
    let mut more = 0usize;
    for k in keys {
        let (ca, cb) = (ma.get(k).copied().unwrap_or(0), mb.get(k).copied().unwrap_or(0));
        if ca == cb {
            continue;
        }
        if list.len() >= MAX_TEXT_DIFFS {
            more += 1;
            continue;
        }
        let (oa, ob) = match (ca, cb) {
            (0, n) => (None, Some(if n == 1 { "present".into() } else { format!("{n}x") })),
            (n, 0) => (Some(if n == 1 { "present".into() } else { format!("{n}x") }), None),
            (x, y) => (Some(format!("{x}x")), Some(format!("{y}x"))),
        };
        list.push(row(format!("line {k}"), oa, ob));
    }
    Changes { list, more }
}

fn localization(a: &[u8], b: &[u8]) -> Changes {
    let (fa, fb) = (lint::localize::parse(a), lint::localize::parse(b));
    if !fa.has_tokens && !fb.has_tokens {
        return text_lines(a, b);
    }
    let keys: std::collections::BTreeSet<&String> = fa.tokens.keys().chain(fb.tokens.keys()).collect();
    let mut list = Vec::new();
    let mut more = 0usize;
    let cut = |s: &str| if s.chars().count() > 96 { format!("{}...", s.chars().take(96).collect::<String>()) } else { s.to_string() };
    for k in keys {
        let (va, vb) = (fa.tokens.get(k), fb.tokens.get(k));
        if va.map(|x| x.1.as_str()) == vb.map(|x| x.1.as_str()) {
            continue;
        }
        if list.len() >= MAX_TEXT_DIFFS {
            more += 1;
            continue;
        }
        let orig = va.or(vb).map(|x| x.0.as_str()).unwrap_or(k.as_str());
        list.push(row(
            format!("token {orig}"),
            va.map(|x| format!("{:?}", cut(&x.1))),
            vb.map(|x| format!("{:?}", cut(&x.1))),
        ));
    }
    Changes { list, more }
}

/// The values of a file's data block.
fn data(a: &[u8], b: &[u8]) -> Changes {
    match (resource::kv3_block(a, b"DATA"), resource::kv3_block(b, b"DATA")) {
        (Some(Ok(x)), Some(Ok(y))) => between(&x, &y, &|_| false),
        _ => Changes::default(),
    }
}

const CHANNELS: [&str; 4] = ["red", "green", "blue", "alpha"];

fn mip_diff(prefix: &str, p: &[u8], q: &[u8], pixels: usize, out: &mut Vec<Change>) {
    let pixels = pixels.max(1);
    for (c, name) in CHANNELS.iter().enumerate() {
        let (mut sum, mut most, mut n) = (0u64, 0u8, 0usize);
        for (s, t) in p.iter().skip(c).step_by(4).zip(q.iter().skip(c).step_by(4)) {
            let d = s.abs_diff(*t);
            sum += u64::from(d);
            most = most.max(d);
            n += usize::from(d > 0);
        }
        if most > 0 {
            let mean = |x: &[u8]| format!("mean level {:.1}", x.iter().skip(c).step_by(4).map(|v| f64::from(*v)).sum::<f64>() / pixels as f64);
            out.push(row(
                format!("{prefix}{name}, off by {:.1} on average and {most} at most over {:.0}% of the picture", sum as f64 / pixels as f64, 100.0 * n as f64 / pixels as f64),
                Some(mean(p)),
                Some(mean(q)),
            ));
        }
    }
}

fn texture(a: &[u8], b: &[u8]) -> Vec<Change> {
    let (x, y) = (crate::materialcmd::tex_desc(a), crate::materialcmd::tex_desc(b));
    let mut out = Vec::new();
    let mips = match (&x, &y) {
        (Some((tx, _)), Some((ty, _))) if tx.mips == ty.mips => u32::from(tx.mips),
        _ => 1,
    };
    if x.as_ref().map(|t| &t.1) != y.as_ref().map(|t| &t.1) {
        out.push(row("texture", x.map(|t| t.1), y.map(|t| t.1)));
    }
    let (Some((w, h, p)), Some((v, k, q))) = (mark::addon::decode_mip(a, 0), mark::addon::decode_mip(b, 0)) else { return out };
    if (w, h) != (v, k) {
        return out;
    }
    mip_diff("", &p, &q, w * h, &mut out);
    // Also check lower mips (mip 1 and the smallest mip) so mip-chain or alpha-coverage drift is visible.
    if mips > 1 {
        let mut extra = vec![1u32];
        if mips - 1 != 1 {
            extra.push(mips - 1);
        }
        for mip in extra {
            if let (Some((mw, mh, mp)), Some((mv, mk, mq))) = (mark::addon::decode_mip(a, mip), mark::addon::decode_mip(b, mip)) {
                if (mw, mh) == (mv, mk) {
                    mip_diff(&format!("mip {mip} "), &mp, &mq, mw * mh, &mut out);
                }
            }
        }
    }
    out
}

/// What one mesh is at the nearest level of detail.
#[derive(Default)]
struct Shape {
    triangles: usize,
    vertices: usize,
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    skin: Vec<([u16; 8], [f32; 8])>,
    materials: Vec<String>,
}

fn shapes(s: &[Surface]) -> BTreeMap<String, Shape> {
    let mut out: BTreeMap<String, Shape> = BTreeMap::new();
    for s in s {
        let m = out.entry(s.mesh.clone()).or_default();
        m.triangles += s.tris.len();
        m.vertices += s.positions.len();
        m.positions.extend(&s.positions);
        m.uvs.extend(&s.uvs);
        m.skin.extend(s.joints.iter().copied().zip(s.weights.iter().copied()));
        m.materials.push(s.material.clone());
    }
    out
}

fn hitbox(h: &Hitbox) -> String {
    let kind = match h.kind() {
        mesh::model::HitboxKind::Box => "box",
        mesh::model::HitboxKind::Sphere => "sphere",
        mesh::model::HitboxKind::Capsule => "capsule",
    };
    format!("{kind} on {} from {:?} to {:?}, radius {}, group {}", h.bone, h.min, h.max, h.radius, h.group)
}

fn canon_quat(q: [f32; 4]) -> [f32; 4] {
    let flip = if q[3].abs() > 1e-6 {
        q[3] < 0.0
    } else if q[0].abs() > 1e-6 {
        q[0] < 0.0
    } else if q[1].abs() > 1e-6 {
        q[1] < 0.0
    } else {
        q[2] < 0.0
    };
    q.map(|v| {
        let x = if flip { -v } else { v };
        if x.abs() < 1e-5 { 0.0 } else { x }
    })
}

fn bone_desc(s: &mesh::model::Skeleton, i: usize) -> String {
    let parent = s.parents.get(i).copied().and_then(|pi| usize::try_from(pi).ok()).and_then(|pi| s.names.get(pi)).map(String::as_str).unwrap_or("root");
    let p = s.pos.get(i).copied().unwrap_or([0.0; 3]);
    let q = canon_quat(s.rot.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]));
    format!("parent {parent}, at {:.2} {:.2} {:.2}, rot {:.3} {:.3} {:.3} {:.3}", p[0], p[1], p[2], q[0], q[1], q[2], q[3])
}

fn model(a: &[u8], b: &[u8]) -> Changes {
    let (Ok(x), Ok(y)) = (mesh::parse(a), mesh::parse(b)) else { return data(a, b) };
    let mut out = Vec::new();
    let mut more = 0usize;
    let (p, q) = (shapes(&x.surfaces(0).0), shapes(&y.surfaces(0).0));
    named(&p, &q, "mesh", |s| format!("{} triangles, {} vertices", s.triangles, s.vertices), &mut out);
    named(&p, &q, "materials of", |s| s.materials.join(", "), &mut out);
    for (n, s) in &p {
        let Some(t) = q.get(n).filter(|t| t.vertices == s.vertices && t.triangles == s.triangles) else { continue };
        let far = s.positions.iter().zip(&t.positions).map(|(u, v)| (0..3).map(|i| f64::from(u[i] - v[i]).powi(2)).sum::<f64>().sqrt());
        let (moved, most) = far.fold((0usize, 0.0f64), |(k, m), d| (k + usize::from(d > 1e-3), m.max(d)));
        if moved > 0 {
            out.push(row(format!("mesh {n}, {moved} of {} vertices moved, {most:.2} units at most", s.vertices), None, None));
        }
        let turned = s.uvs.iter().zip(&t.uvs).filter(|(u, v)| (u[0] - v[0]).abs().max((u[1] - v[1]).abs()) > 1e-3).count();
        if turned > 0 {
            out.push(row(format!("mesh {n}, {turned} of {} vertices elsewhere on the texture", s.vertices), None, None));
        }
        let held = s.skin.iter().zip(&t.skin).filter(|(u, v)| u.0 != v.0 || u.1.iter().zip(&v.1).any(|(g, h)| (g - h).abs() > 0.01)).count();
        if held > 0 {
            out.push(row(format!("mesh {n}, {held} of {} vertices held by other bones or weights", s.vertices), None, None));
        }
    }
    // Summary deltas for lower levels of detail (LOD1+).
    let lods = x.lod_switch.len().max(y.lod_switch.len()).min(8);
    for lod in 1..lods {
        let summarize = |m: &mesh::model::Model| {
            let s = shapes(&m.surfaces(lod as u32).0);
            if s.is_empty() {
                return None;
            }
            let tris: usize = s.values().map(|v| v.triangles).sum();
            let verts: usize = s.values().map(|v| v.vertices).sum();
            let mats: std::collections::BTreeSet<&str> = s.values().flat_map(|v| v.materials.iter().map(String::as_str)).collect();
            Some(format!("{tris} triangles, {verts} vertices, {} material(s)", mats.len()))
        };
        let (sx, sy) = (summarize(&x), summarize(&y));
        if sx != sy {
            out.push(row(format!("LOD{lod}"), sx, sy));
        }
    }
    let bones = |m: &mesh::model::Model| {
        m.skeleton
            .names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), bone_desc(&m.skeleton, i)))
            .collect::<BTreeMap<_, _>>()
    };
    named(&bones(&x), &bones(&y), "bone", String::clone, &mut out);
    let boxes = |m: &mesh::model::Model| m.hitboxes.iter().map(|h| (format!("{} {}", h.set, h.name), hitbox(h))).collect::<BTreeMap<_, _>>();
    named(&boxes(&x), &boxes(&y), "hitbox", String::clone, &mut out);
    match (mesh::cloth::read(a), mesh::cloth::read(b)) {
        (Ok(c), Ok(d)) => {
            let chains = |c: Option<mesh::cloth::Cloth>| c.map(|c| crate::clothcmd::in_words(&c)).unwrap_or_default();
            named(&chains(c), &chains(d), "cloth", String::clone, &mut out);
        }
        (ea, eb) => {
            let say = |e: Result<_, String>| e.err();
            out.push(row("cloth unreadable", say(ea), say(eb)));
        }
    }
    // the rest of its data: attachments, animation graphs, body groups. What is read above says it better.
    if let (Some(Ok(u)), Some(Ok(v))) = (resource::kv3_block(a, b"DATA"), resource::kv3_block(b, b"DATA")) {
        let rest = between(&u, &v, &|k| matches!(k, "m_modelSkeleton" | "m_refMeshes" | "m_refLODGroupMasks" | "m_remappingTable" | "m_remappingTableStarts" | "m_modelInfo"));
        more += rest.more;
        out.extend(rest.list);
        let k = "m_modelInfo.m_keyValueText";
        let (s, t) = (u.at(k), v.at(k));
        if s != t {
            out.push(row(k, s.map(show), t.map(show)));
        }
    }
    Changes { list: out, more }
}

/// `name: a -> b`, `name: only in <a>, x` or the name alone.
pub fn line(c: &Change, a: &str, b: &str) -> String {
    match (&c.ours, &c.valve) {
        (Some(x), Some(y)) => format!("{}: {x} -> {y}", c.path),
        (Some(x), None) => format!("{}: only in {a}, {x}", c.path),
        (None, Some(y)) => format!("{}: only in {b}, {y}", c.path),
        (None, None) => c.path.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_is_said_from_the_first_to_the_second() {
        assert_eq!(line(&row("g_flA", Some("1".into()), Some("2".into())), "x", "y"), "g_flA: 1 -> 2");
        assert_eq!(line(&row("g_flA", None, Some("2".into())), "x", "y"), "g_flA: only in y, 2");
        assert_eq!(line(&row("4 vertices moved", None, None), "x", "y"), "4 vertices moved");
    }

    #[test]
    fn what_cannot_be_read_says_so_or_stays_silent() {
        for path in ["models/x.vmdl_c", "materials/x.vmat_c", "materials/x.vtex_c", "panorama/x.vxml_c", "panorama/x.vcss_c"] {
            assert_eq!(differences(path, b"one", b"two", &|_| None, &|_| None), Changes::default(), "{path}");
        }
        let d = differences("particles/x.vpcf_c", b"one", b"two", &|_| None, &|_| None);
        assert_eq!(d.list.len(), 1);
        assert!(d.list[0].path.contains("could not compare particles/x.vpcf_c"), "{d:?}");
    }

    #[test]
    fn model_helpers_report_quaternion_parent_and_hitbox_shape() {
        assert_eq!(canon_quat([0.0, 0.0, 0.0, 1.0]), canon_quat([0.0, 0.0, 0.0, -1.0]));
        assert_eq!(canon_quat([-0.0, 1e-6, 0.0, 1.0]), [0.0, 0.0, 0.0, 1.0]);
        let s = mesh::model::Skeleton {
            names: vec!["pelvis".into(), "spine".into()],
            parents: vec![-1, 0],
            pos: vec![[0.0; 3], [1.0, 2.0, 3.0]],
            rot: vec![[0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, -1.0]],
        };
        assert_eq!(bone_desc(&s, 1), "parent pelvis, at 1.00 2.00 3.00, rot 0.000 0.000 0.000 1.000");
        let hb = |shape: i64| Hitbox { set: "default".into(), name: "head".into(), bone: "head".into(), min: [0.0; 3], max: [0.0; 3], radius: 5.0, shape, group: 1 };
        assert!(hitbox(&hb(0)).starts_with("box on head"));
        assert!(hitbox(&hb(1)).starts_with("sphere on head"));
        assert!(hitbox(&hb(2)).starts_with("capsule on head"));
    }

    #[test]
    fn layout_and_lower_mips_are_compared() {
        let laco = |id: &str, panel: &str| {
            let kv = format!("{{ m_AST = [ {{ eType = \"PANEL\" name = \"{panel}\" }} {{ eType = \"PANEL_ATTRIBUTE\" name = \"id\" child = {{ name = \"{id}\" }} }} ] }}");
            resource::synth_with(&[], &[(*b"LaCo", resource::kv3::encode(&resource::kv3::parse_text(&kv).unwrap()))])
        };
        let d = differences("panorama/layout/hud.vxml_c", &laco("A", "P1"), &laco("B", "P2"), &|_| None, &|_| None);
        assert!(d.list.iter().any(|c| c.path == "layout id A" && c.ours.as_deref() == Some("present")), "{d:?}");
        assert!(d.list.iter().any(|c| c.path == "layout id B" && c.valve.as_deref() == Some("present")), "{d:?}");
        assert!(d.list.iter().any(|c| c.path == "panel type P1" && c.ours.as_deref() == Some("present")), "{d:?}");
        assert!(d.list.iter().any(|c| c.path == "panel type P2" && c.valve.as_deref() == Some("present")), "{d:?}");

        let solid = |w: usize, h: usize, px: [u8; 4]| mark::image::Image::new(w, h, px.repeat(w * h));
        let ta = mark::bc::vtex_c(&[solid(8, 8, [128, 128, 128, 255]), solid(4, 4, [128, 128, 128, 255]), solid(2, 2, [128, 128, 128, 255])], mark::bc::Format::Bc3);
        let tb = mark::bc::vtex_c(&[solid(8, 8, [128, 128, 128, 255]), solid(4, 4, [255, 255, 255, 255]), solid(2, 2, [0, 0, 0, 255])], mark::bc::Format::Bc3);
        let td = texture(&ta, &tb);
        assert!(td.iter().any(|c| c.path.starts_with("mip 1 ")), "{td:?}");
        assert!(td.iter().any(|c| c.path.starts_with("mip 2 ")), "{td:?}");
        assert!(!td.iter().any(|c| c.path.starts_with("red,")), "{td:?}");
    }

    #[test]
    fn panorama_scripts_and_localization_diff_semantically() {
        let js = |body: &[u8]| resource::synth_with(&[], &[(*b"DATA", body.to_vec())]);
        let d = differences("panorama/scripts/hud.vjs_c", &js(b"const a = 1;\nconst b = 2;\n"), &js(b"const a = 1;\nconst b = 3;\n"), &|_| None, &|_| None);
        assert!(d.list.iter().any(|c| c.path.contains("const b = 2;")), "{d:?}");
        assert!(d.list.iter().any(|c| c.path.contains("const b = 3;")), "{d:?}");

        let la = br#""lang" { "Tokens" { "A" "Hello" "B" "Old" } }"#;
        let lb = br#""lang" { "Tokens" { "A" "Hello" "B" "New" "C" "Added" } }"#;
        let ld = differences("resource/localization/citadel_main/citadel_main_english.txt", la, lb, &|_| None, &|_| None);
        assert_eq!(ld.list.len(), 2, "{ld:?}");
        assert!(ld.list.iter().any(|c| c.path == "token B"), "{ld:?}");
        assert!(ld.list.iter().any(|c| c.path == "token C" && c.ours.is_none()), "{ld:?}");
    }
}
