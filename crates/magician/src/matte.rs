//! A matte: a copy of a mod's pak whose hero is painted in flat light, what a shot is of in one colour and the rest of
//! the body in another. Film the same take with it and the game itself says where the target was, frame by frame, with
//! every pose, cape and passer-by where it really was. It is for filming a recorded take on this machine, never for
//! play and never to hand out.

use resource::kv3::Value;
use sight::body::Body;
use sight::see::Target;
use std::collections::{BTreeMap, BTreeSet};

/// The game's own unlit white, repainted for each part.
const LAMP: &str = "materials/dev/primary_white_emissive.vmat_c";

/// What the target is painted, and the rest of the hero, as light (red, green, blue).
pub const TARGET: [f64; 3] = [1.0, 0.0, 1.0];
pub const REST: [f64; 3] = [0.0, 1.0, 0.0];

/// The lamp's file with other colours in it.
fn lamp(file: &[u8], colour: [f64; 3]) -> Option<Vec<u8>> {
    let mut kv = resource::kv3_block(file, b"DATA")?.ok()?;
    let mut painted = 0;
    if let Value::Object(top) = &mut kv {
        for (_, list) in top.iter_mut().filter(|(k, _)| k == "m_vectorParams") {
            let Value::Array(list) = list else { continue };
            for p in list {
                if !matches!(p.get("m_name").and_then(Value::as_str), Some("g_vColorTint1" | "g_vSelfIllumTint1")) {
                    continue;
                }
                if let Value::Object(m) = p {
                    m.iter_mut().filter(|(k, _)| k == "m_value").for_each(|(_, v)| *v = Value::Array(colour.iter().chain(&[0.0]).map(|c| Value::Double(*c)).collect()));
                    painted += 1;
                }
            }
        }
    }
    (painted == 2).then(|| resource::with_data(file, &kv))?
}

/// The files of a matte of `body`: the mod's own, with every material the body wears repainted. A material is the
/// target's when most of what it covers is. What is seen through keeps its own unless it is the target: painted, a glow
/// round the hero would hide them.
pub fn files(own: Vec<(String, Vec<u8>)>, body: &Body, target: &Target, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<(String, Vec<u8>)>, String> {
    let white = read(LAMP).ok_or_else(|| format!("the game has no {LAMP} to paint a matte with"))?;
    let odd = || format!("{LAMP} isn't laid out as Magician knows it: no matte");
    let (on, off) = (lamp(&white, TARGET).ok_or_else(odd)?, lamp(&white, REST).ok_or_else(odd)?);
    let mut worn: BTreeMap<String, (usize, usize, bool)> = BTreeMap::new();
    for (i, s) in body.surface.iter().enumerate() {
        let Some(s) = body.surfaces.get(*s as usize) else { continue };
        let n = worn.entry(format!("{}_c", s.material.trim_end_matches("_c"))).or_default();
        n.0 += usize::from(target.of.get(i).copied().unwrap_or(false));
        n.1 += 1;
        n.2 |= i < body.mesh.tris.len();
    }
    worn.retain(|_, n| n.2 || n.0 > 0);
    let mut out: BTreeMap<String, Vec<u8>> = own.into_iter().collect();
    let mut is: BTreeSet<bool> = BTreeSet::new();
    for (path, (n, all, _)) in worn {
        let hit = 2 * n > all;
        is.insert(hit);
        out.insert(path, if hit { on.clone() } else { off.clone() });
    }
    if !is.contains(&true) {
        return Err("a matte paints whole materials, and what this shot is of is less than half of any: name one (`see` a word of a material's name)".into());
    }
    Ok(out.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sight::body::{block, Surface};

    fn white(params: &str) -> Vec<u8> {
        let kv = resource::kv3::parse_text(&format!("{{ m_shaderName = \"pbr.vfx\" m_vectorParams = [ {params} ] }}")).unwrap();
        resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&kv))])
    }
    const BOTH: &str = "{ m_name = \"g_vColorTint1\" m_value = [1.0, 1.0, 1.0, 0.0] } { m_name = \"g_vOther\" m_value = [3.0, 3.0, 3.0, 0.0] } { m_name = \"g_vSelfIllumTint1\" m_value = [1.0, 1.0, 1.0, 0.0] }";

    fn light(file: &[u8]) -> Vec<Vec<f64>> {
        let kv = resource::kv3_block(file, b"DATA").unwrap().unwrap();
        let Some(Value::Array(all)) = kv.get("m_vectorParams") else { panic!("no parameters") };
        all.iter().map(|p| p.get("m_value").unwrap().numbers()).collect()
    }

    /// Two blocks: a hat in one material, a coat in another.
    fn hero() -> Body {
        let mut t = block([-5.0, -5.0, 60.0], [5.0, 5.0, 70.0]);
        t.extend(block([-8.0, -8.0, 0.0], [8.0, 8.0, 60.0]));
        let one = |m: &str| Surface { mesh: "m".into(), material: format!("materials/{m}.vmat"), two_sided: false };
        Body::of(t, (0..24).map(|i| i / 12).collect(), vec![one("hat"), one("coat")])
    }

    #[test]
    fn the_target_is_one_light_the_rest_another_and_the_mod_keeps_its_other_files() {
        let b = hero();
        let hat = Target::new("hat", &b, &|i| i < 12).unwrap();
        let own = vec![("materials/hat.vmat_c".to_string(), vec![1]), ("particles/x.vpcf_c".to_string(), vec![2])];
        let got = files(own, &b, &hat, &|p| (p == LAMP).then(|| white(BOTH))).unwrap();
        assert_eq!(got.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["materials/coat.vmat_c", "materials/hat.vmat_c", "particles/x.vpcf_c"]);
        assert_eq!(light(&got[1].1), [vec![1.0, 0.0, 1.0, 0.0], vec![3.0, 3.0, 3.0, 0.0], vec![1.0, 0.0, 1.0, 0.0]]);
        assert_eq!(light(&got[0].1)[0], [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(got[2].1, [2]);
    }

    #[test]
    fn a_glow_is_left_as_it_is_and_a_glass_hat_is_painted() {
        let mut b = hero();
        b.glass = block([-20.0, -20.0, 0.0], [20.0, 20.0, 80.0]);
        b.glass.extend(block([-5.0, -5.0, 70.0], [5.0, 5.0, 75.0]));
        b.surface.extend((0..24).map(|i| 2 + i / 12));
        b.surfaces.extend(["glow", "crown"].map(|m| Surface { mesh: "m".into(), material: format!("materials/{m}.vmat"), two_sided: false }));
        let crown = Target::new("crown", &b, &|i| b.surface[i] == 3).unwrap();
        let got = files(Vec::new(), &b, &crown, &|p| (p == LAMP).then(|| white(BOTH))).unwrap();
        assert_eq!(got.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["materials/coat.vmat_c", "materials/crown.vmat_c", "materials/hat.vmat_c"]);
        assert_eq!(light(&got[1].1)[0], [1.0, 0.0, 1.0, 0.0]);
    }

    #[test]
    fn what_cant_be_painted_is_refused() {
        let b = hero();
        let whole = |p: &str| (p == LAMP).then(|| white(BOTH));
        // a third of the coat is no material of its own
        let part = Target::new("part", &b, &|i| (12..16).contains(&i)).unwrap();
        assert!(files(Vec::new(), &b, &part, &whole).unwrap_err().contains("less than half"));
        let hat = Target::new("hat", &b, &|i| i < 12).unwrap();
        assert!(files(Vec::new(), &b, &hat, &|_| None).unwrap_err().contains("the game has no"));
        // a game update that lays the lamp out another way
        let one = |p: &str| (p == LAMP).then(|| white("{ m_name = \"g_vColorTint1\" m_value = [1.0, 1.0, 1.0, 0.0] }"));
        assert!(files(Vec::new(), &b, &hat, &one).unwrap_err().contains("isn't laid out"));
    }
}
