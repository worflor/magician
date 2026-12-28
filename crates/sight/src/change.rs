//! What of a hero a mod drew otherwise: its shape, or what is painted on it. `see = changed` aims at it.

use crate::body::Body;
use crate::stage::Read;
use geom::v3::V3;
use resource::kv3::Value;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

/// How far off the game's own surface a point still lies on it, in units: a compile rounds places to a few hundredths,
/// and a model that went through Blender comes back within a tenth.
const SAME: f64 = 0.4;

/// What a file holds, whatever it is called and whenever it was compiled: a texture's header and pixels.
fn holds(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    match resource::parse(bytes) {
        Ok(r) => {
            r.contents(bytes).for_each(|(_, b)| b.hash(&mut h));
            r.after(bytes).hash(&mut h);
        }
        Err(_) => bytes.hash(&mut h),
    }
    h.finish()
}

/// How a material looks, as a number: its shader and every parameter, with each texture as what it holds. Its own name and
/// its textures' are left out, so a copy under another name looks the same.
fn look(material: &str, read: Read) -> u64 {
    fn go(v: &Value, read: Read, h: &mut DefaultHasher) {
        match v {
            Value::Object(m) => m.iter().filter(|(k, _)| k != "m_materialName").for_each(|(k, v)| {
                k.hash(h);
                go(v, read, h);
            }),
            Value::Array(a) => {
                a.len().hash(h);
                a.iter().for_each(|v| go(v, read, h));
            }
            Value::Str(s) if s.ends_with(".vtex") => match read(&lint::deep::compiled(s)) {
                Some(b) => holds(&b).hash(h),
                None => s.hash(h),
            },
            v => format!("{v:?}").hash(h),
        }
    }
    let mut h = DefaultHasher::new();
    match read(&lint::deep::compiled(material)) {
        Some(b) => match resource::kv3_block(&b, b"DATA") {
            Some(Ok(v)) => go(&v, read, &mut h),
            _ => holds(&b).hash(&mut h),
        },
        None => material.hash(&mut h),
    }
    h.finish()
}

fn looks(b: &Body, read: Read) -> Vec<u64> {
    let mut known: HashMap<&str, u64> = HashMap::new();
    b.surfaces.iter().map(|s| *known.entry(&s.material).or_insert_with(|| look(&s.material, read))).collect()
}

/// Which of a mod's triangles aren't the game's: true for one that lies off the game's own surface, or on a part of it that
/// looks otherwise. Both bodies are in the same pose.
pub fn changed(ours: &Body, read: Read, valve: &Body, valves: Read) -> Vec<bool> {
    let (mine, theirs) = (looks(ours, read), looks(valve, valves));
    let which: Vec<usize> = (0..ours.count()).collect();
    let game = geom::bvh::Bvh::new(valve.mesh.tris.iter().chain(&valve.glass).copied().collect());
    lint::par::map(&which, |&i| {
        let look = ours.surface.get(i).and_then(|s| mine.get(*s as usize));
        let alike = |t: u32| valve.surface.get(t as usize).and_then(|s| theirs.get(*s as usize)) == look;
        let on = |p: V3| game.nearest(p, SAME, &alike).is_some();
        !(on(ours.middle(i)) && ours.tri(i).is_some_and(|t| t.iter().all(|p| on(*p))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{block, Surface};

    fn material(name: &str, texture: &str, gloss: f64) -> Vec<u8> {
        let s = |v: &str| Value::Str(v.into());
        let of = |k: &str, v: Value| Value::Object(vec![("m_name".into(), s(k)), ("m_value".into(), v)]);
        let data = Value::Object(vec![
            ("m_materialName".into(), s(name)),
            ("m_shaderName".into(), s("pbr.vfx")),
            ("m_floatParams".into(), Value::Array(vec![of("g_flGloss", Value::Double(gloss))])),
            ("m_textureParams".into(), Value::Array(vec![of("g_tColor", s(texture))])),
        ]);
        resource::synth_with(&[texture], &[(*b"DATA", resource::kv3::encode(&data))])
    }
    fn texture(pixels: &[u8], version: i64) -> Vec<u8> {
        let mut b = resource::synth_with(&[], &[(*b"DATA", vec![7; 32]), resource::red2_block(&[("Texture Compiler Version", version)])]);
        b.extend_from_slice(pixels);
        b
    }
    /// A body in a coat, with an arm of another material whose far end is at `reach`.
    fn man(coat: &str, reach: f64) -> Body {
        let mut t = block([-8.0, -10.0, 0.0], [8.0, 10.0, 72.0]);
        t.extend(block([8.0, -2.0, 50.0], [reach, 2.0, 54.0]));
        let s = (0..t.len()).map(|i| u32::from(i >= 12)).collect();
        let of = |m: &str| Surface { mesh: "man".into(), material: m.into(), two_sided: false };
        Body::of(t, s, vec![of(coat), of("materials/arm.vmat")])
    }

    #[test]
    fn what_a_mod_changed_is_its_shape_and_its_paint_and_nothing_else() {
        let game: HashMap<String, Vec<u8>> = [
            ("materials/coat.vmat_c", material("coat", "materials/coat.vtex", 0.5)),
            ("materials/arm.vmat_c", material("arm", "materials/arm.vtex", 0.5)),
            ("materials/coat.vtex_c", texture(&[1, 2, 3], 1)),
            ("materials/arm.vtex_c", texture(&[4, 5, 6], 1)),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .into();
        let valve = man("materials/coat.vmat", 20.0);
        // (the coat, the arm): how many of each one's twelve triangles are said to be changed
        let says = |body: &Body, files: &[(&str, Vec<u8>)]| {
            let own: HashMap<String, Vec<u8>> = files.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
            let c = changed(body, &|p| own.get(p).or_else(|| game.get(p)).cloned(), &valve, &|p| game.get(p).cloned());
            (c[..12].iter().filter(|x| **x).count(), c[12..].iter().filter(|x| **x).count())
        };
        assert_eq!(says(&valve, &[]), (0, 0));
        // compiled again, by a newer compiler: the same picture
        assert_eq!(says(&valve, &[("materials/coat.vtex_c", texture(&[1, 2, 3], 2))]), (0, 0));
        // the same coat under a name of the mod's own
        let copy = [("materials/mine.vmat_c", material("mine", "materials/mine.vtex", 0.5)), ("materials/mine.vtex_c", texture(&[1, 2, 3], 2))];
        assert_eq!(says(&man("materials/mine.vmat", 20.0), &copy), (0, 0));
        // painted again under the game's name, or only glossier
        assert_eq!(says(&valve, &[("materials/coat.vtex_c", texture(&[1, 2, 9], 1))]), (12, 0));
        assert_eq!(says(&valve, &[("materials/arm.vmat_c", material("arm", "materials/arm.vtex", 0.9))]), (0, 12));
        // a longer arm: all of it but the two triangles of the end that joins the body
        assert_eq!(says(&man("materials/coat.vmat", 26.0), &[]), (0, 10));
    }
}
