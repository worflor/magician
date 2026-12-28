//! What differs between two versions of one compiled file, in the terms of what it is: a material's parameters, a
//! texture's pixels, a model's surfaces and cloth, the values of an effect, a sound, a clip or a data file. For
//! `magician diff`, which knows only that a block's bytes are not the same.

use lint::changes::{between, show, Change, Changes};
use mesh::model::{Hitbox, Surface};
use std::collections::BTreeMap;

fn row(name: impl Into<String>, a: Option<String>, b: Option<String>) -> Change {
    Change { path: name.into(), ours: a, valve: b, art: false }
}

fn art_row(name: impl Into<String>, a: Option<String>, b: Option<String>) -> Change {
    Change { path: name.into(), ours: a, valve: b, art: true }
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
pub fn differences(path: &str, a: &[u8], b: &[u8], find: &dyn Fn(&str) -> Option<Vec<u8>>) -> Changes {
    let list = match path.rsplit('.').next().unwrap_or("") {
        "vmat_c" => crate::materialcmd::between(a, b),
        "vtex_c" => texture(a, b),
        "vmdl_c" => model(a, b),
        _ if crate::changescmd::reads(path) => return crate::changescmd::values(path, a, b, find).unwrap_or_default(),
        _ => return data(a, b),
    };
    Changes { list, more: 0 }
}

/// The values of a file's data block.
fn data(a: &[u8], b: &[u8]) -> Changes {
    match (resource::kv3_block(a, b"DATA"), resource::kv3_block(b, b"DATA")) {
        (Some(Ok(x)), Some(Ok(y))) => between(&x, &y, &|_| false),
        _ => Changes::default(),
    }
}

const CHANNELS: [&str; 4] = ["red", "green", "blue", "alpha"];

fn texture(a: &[u8], b: &[u8]) -> Vec<Change> {
    let (x, y) = (crate::materialcmd::tex_desc(a), crate::materialcmd::tex_desc(b));
    let mut out = Vec::new();
    if x.as_ref().map(|t| &t.1) != y.as_ref().map(|t| &t.1) {
        out.push(row("texture", x.map(|t| t.1), y.map(|t| t.1)));
    }
    if let (Some(ra), Some(rb)) = (resource::texture::reflectivity(a), resource::texture::reflectivity(b)) {
        let (la, lb) = (resource::texture::mean_luma(ra), resource::texture::mean_luma(rb));
        if (la - lb).abs() > 0.01 {
            out.push(art_row("reflectivity luma", Some(format!("{la:.3}")), Some(format!("{lb:.3}"))));
        }
    }
    let (Some((w, h, p)), Some((v, k, q))) = (mark::addon::decode_mip(a, 0), mark::addon::decode_mip(b, 0)) else { return out };
    if (w, h) != (v, k) {
        out.push(row("dimensions changed (pixel diff skipped)", Some(format!("{w}x{h}")), Some(format!("{v}x{k}"))));
        return out;
    }
    let pixels = (w * h).max(1);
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
            out.push(art_row(format!("{name}, off by {:.1} on average and {most} at most over {:.0}% of the picture", sum as f64 / pixels as f64, 100.0 * n as f64 / pixels as f64), Some(mean(&p)), Some(mean(&q))));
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
    format!("on {} from {:?} to {:?}, radius {}, group {}", h.bone, h.min, h.max, h.radius, h.group)
}

fn model(a: &[u8], b: &[u8]) -> Vec<Change> {
    let (Ok(x), Ok(y)) = (mesh::parse(a), mesh::parse(b)) else { return data(a, b).list };
    let mut out = Vec::new();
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
    let bone_map = |m: &mesh::model::Model| {
        m.skeleton
            .names
            .iter()
            .enumerate()
            .filter_map(|(i, n)| Some((n.clone(), (*m.skeleton.pos.get(i)?, *m.skeleton.rot.get(i)?))))
            .collect::<BTreeMap<_, _>>()
    };
    let (ba, bb) = (bone_map(&x), bone_map(&y));
    for n in ba.keys().chain(bb.keys()).collect::<std::collections::BTreeSet<_>>() {
        match (ba.get(n), bb.get(n)) {
            (Some((pa, qa)), Some((pb, qb))) => {
                let finite_a = pa.iter().all(|v| v.is_finite()) && qa.iter().all(|v| v.is_finite());
                let finite_b = pb.iter().all(|v| v.is_finite()) && qb.iter().all(|v| v.is_finite());
                if !finite_a || !finite_b {
                    out.push(row(
                        format!("bone {n} (non-finite transform)"),
                        Some(if finite_a { format!("at {:.2} {:.2} {:.2}", pa[0], pa[1], pa[2]) } else { "non-finite".into() }),
                        Some(if finite_b { format!("at {:.2} {:.2} {:.2}", pb[0], pb[1], pb[2]) } else { "non-finite".into() }),
                    ));
                } else {
                    let dpos = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
                    let na = (qa[0] * qa[0] + qa[1] * qa[1] + qa[2] * qa[2] + qa[3] * qa[3]).sqrt();
                    let nb = (qb[0] * qb[0] + qb[1] * qb[1] + qb[2] * qb[2] + qb[3] * qb[3]).sqrt();
                    let drot_deg = if na > 1e-6 && nb > 1e-6 {
                        let dot_q = ((qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3]) / (na * nb))
                            .abs()
                            .clamp(0.0, 1.0);
                        2.0 * dot_q.acos().to_degrees()
                    } else if (na > 1e-6) != (nb > 1e-6) {
                        180.0
                    } else {
                        0.0
                    };
                    if dpos > 0.01 || drot_deg > 0.5 {
                        out.push(row(
                            format!("bone {n} (moved {dpos:.2} u, rotated {drot_deg:.1} deg)"),
                            Some(format!("at {:.2} {:.2} {:.2}", pa[0], pa[1], pa[2])),
                            Some(format!("at {:.2} {:.2} {:.2}", pb[0], pb[1], pb[2])),
                        ));
                    }
                }
            }
            (Some((pa, _)), None) => out.push(row(format!("bone {n}"), Some(format!("at {:.2} {:.2} {:.2}", pa[0], pa[1], pa[2])), None)),
            (None, Some((pb, _))) => out.push(row(format!("bone {n}"), None, Some(format!("at {:.2} {:.2} {:.2}", pb[0], pb[1], pb[2])))),
            (None, None) => {}
        }
    }
    let boxes = |m: &mesh::model::Model| {
        let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for h in &m.hitboxes {
            map.entry(format!("{}/{}", h.set, h.name)).or_default().push(hitbox(h));
        }
        for v in map.values_mut() {
            v.sort();
        }
        map
    };
    named(&boxes(&x), &boxes(&y), "hitbox", |v| v.join(" | "), &mut out);
    if let (Ok(c), Ok(d)) = (mesh::cloth::read(a), mesh::cloth::read(b)) {
        let chains = |c: Option<mesh::cloth::Cloth>| c.map(|c| crate::clothcmd::in_words(&c)).unwrap_or_default();
        named(&chains(c), &chains(d), "cloth", String::clone, &mut out);
    }
    // the rest of its data: attachments, animation graphs, body groups. What is read above says it better.
    if let (Some(Ok(u)), Some(Ok(v))) = (resource::kv3_block(a, b"DATA"), resource::kv3_block(b, b"DATA")) {
        out.extend(between(&u, &v, &|k| matches!(k, "m_modelSkeleton" | "m_refMeshes" | "m_refLODGroupMasks" | "m_remappingTable" | "m_remappingTableStarts" | "m_modelInfo")).list);
        let k = "m_modelInfo.m_keyValueText";
        let (s, t) = (u.at(k), v.at(k));
        if s != t {
            out.push(row(k, s.map(show), t.map(show)));
        }
    }
    out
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
    fn what_cannot_be_read_says_nothing_rather_than_something_wrong() {
        for path in ["models/x.vmdl_c", "materials/x.vmat_c", "materials/x.vtex_c", "particles/x.vpcf_c", "scripts/x.vdata_c", "panorama/x.vcss_c"] {
            assert_eq!(differences(path, b"one", b"two", &|_| None), Changes::default(), "{path}");
        }
    }
}
