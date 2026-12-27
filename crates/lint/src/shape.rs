//! What a model an effect draws comes to (M174): how much of its surface each of its materials covers, and how large that
//! is, taken from its triangles and not from what the file says of itself. An effect picks one of a model's skins and
//! levels of detail, and one of them may be empty.

use std::collections::BTreeMap;

/// What one material of one level of detail covers.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub material: String,
    area: f64,
    lo: [f64; 3],
    hi: [f64; 3],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shape {
    /// The parts of each level of detail.
    lods: Vec<Vec<Part>>,
    /// The materials of each skin, by their place in the first one.
    skins: Vec<Vec<String>>,
}

/// Read a compiled model: None for one whose triangles can't all be read, or that has none.
pub fn shape(data: &[u8]) -> Option<Shape> {
    let m = ::mesh::parse(data).ok()?;
    let mut out = Shape { skins: m.material_groups.iter().map(|(_, mats)| mats.iter().map(|x| x.to_ascii_lowercase()).collect()).collect(), ..Default::default() };
    for lod in 0..m.lod_count().min(64) {
        let (surfaces, notes) = m.surfaces(lod);
        if !notes.is_empty() {
            return None;
        }
        let mut parts: BTreeMap<String, Part> = BTreeMap::new();
        for s in surfaces {
            let part = parts.entry(s.material.clone()).or_insert_with(|| Part { material: s.material.clone(), area: 0.0, lo: [f64::MAX; 3], hi: [f64::MIN; 3] });
            for t in &s.tris {
                let [a, b, c] = t.map(|i| s.positions.get(i as usize).map(|p| p.map(f64::from)));
                let (a, b, c) = (a?, b?, c?);
                let (u, v): ([f64; 3], [f64; 3]) = (std::array::from_fn(|i| b[i] - a[i]), std::array::from_fn(|i| c[i] - a[i]));
                let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                let area = n.iter().map(|x| x * x).sum::<f64>().sqrt() / 2.0;
                if !area.is_finite() {
                    return None;
                }
                part.area += area;
                for p in [a, b, c] {
                    for i in 0..3 {
                        part.lo[i] = part.lo[i].min(p[i]);
                        part.hi[i] = part.hi[i].max(p[i]);
                    }
                }
            }
        }
        out.lods.push(parts.into_values().collect());
    }
    (!out.lods.is_empty()).then_some(out)
}

impl Shape {
    pub fn skins(&self) -> usize {
        self.skins.len().max(1)
    }

    /// The materials it can be drawn with.
    pub fn materials(&self) -> Vec<&String> {
        self.lods.iter().flatten().map(|p| &p.material).chain(self.skins.iter().flatten()).collect()
    }

    /// How solid it is on average over its surface, and its half-width, in skin `skin` at level of detail `lod`, or at
    /// the one that shows the least when that is the game's to choose. `solid` says how much of a material shows.
    pub fn shows(&self, skin: usize, lod: Option<usize>, solid: &mut dyn FnMut(&str) -> f64) -> (f64, f64) {
        let first = self.skins.first();
        let mut wears = |material: &str| {
            let other = first.and_then(|f| f.iter().position(|m| m == material)).and_then(|i| self.skins.get(skin)?.get(i));
            solid(other.map_or(material, String::as_str))
        };
        let mut least: Option<(f64, f64)> = None;
        for (i, parts) in self.lods.iter().enumerate() {
            if lod.is_some_and(|l| l.min(self.lods.len() - 1) != i) {
                continue;
            }
            let (mut all, mut seen, mut lo, mut hi) = (0.0, 0.0, [f64::MAX; 3], [f64::MIN; 3]);
            for p in parts {
                let s = wears(&p.material);
                all += p.area;
                seen += p.area * s;
                if s > 0.02 {
                    for k in 0..3 {
                        lo[k] = lo[k].min(p.lo[k]);
                        hi[k] = hi[k].max(p.hi[k]);
                    }
                }
            }
            let here = if all > 0.0 && seen > 0.0 {
                // a speck far away makes the bounds wide and shows nothing: no wider than what its surface could cover
                let wide = (0..3).map(|k| (hi[k] - lo[k]) / 2.0).fold(0.0, f64::max).min(4.0 * seen.sqrt());
                (seen / all, wide)
            } else {
                (0.0, 0.0)
            };
            least = Some(least.map_or(here, |l| (l.0.min(here.0), l.1.min(here.1))));
        }
        least.unwrap_or_default()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ::mesh::synth::{model, SynthDraw, SynthMesh, SynthModel};

    /// A square `side` across in one material.
    pub(crate) fn square(material: &str, side: f32, at: f32) -> SynthDraw {
        let p = |x: f32, y: f32| [at + x * side, y * side, 0.0];
        SynthDraw { material: material.into(), positions: vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)], normals: vec![[0.0, 0.0, 1.0]; 4], uvs: vec![[0.0; 2]; 4], joints: vec![[0; 4]; 4], weights: vec![[1.0, 0.0, 0.0, 0.0]; 4], tris: vec![[0, 1, 2], [0, 2, 3]] }
    }

    /// A model with one mesh for each level of detail.
    pub(crate) fn levels(lods: Vec<Vec<SynthDraw>>) -> Vec<u8> {
        let meshes = lods.into_iter().enumerate().map(|(i, draws)| SynthMesh { name: format!("m{i}"), lod_mask: 1 << i, draws, bones: vec![("root".into(), [0.0; 3])], no_uv: false });
        model(&SynthModel { name: "models/mine/x.vmdl".into(), meshes: meshes.collect(), skeleton: vec![("root".into(), -1, [0.0; 3])], ..Default::default() })
    }

    #[test]
    fn a_model_is_as_large_and_solid_as_the_triangles_it_shows() {
        let of = |s: &Shape, skin: usize, lod: Option<usize>| s.shows(skin, lod, &mut |m| if m.contains("clear") { 0.0 } else { 1.0 });
        let near = |a: (f64, f64), b: (f64, f64)| assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3, "{a:?} {b:?}");
        let s = shape(&levels(vec![vec![square("a.vmat", 10.0, 0.0), square("clear.vmat", 30.0, 0.0)]])).unwrap();
        near(of(&s, 0, None), (0.1, 5.0));
        // a level that holds next to nothing is what shows, unless the effect takes another
        let s = shape(&levels(vec![vec![square("a.vmat", 10.0, 0.0)], vec![square("a.vmat", 0.1, 0.0)]])).unwrap();
        near(of(&s, 0, None), (1.0, 0.05));
        near(of(&s, 0, Some(0)), (1.0, 5.0));
        near(of(&s, 0, Some(9)), (1.0, 0.05));
        // a speck a long way off does not make it large
        let s = shape(&levels(vec![vec![square("a.vmat", 0.1, 0.0), square("a.vmat", 0.1, 5000.0)]])).unwrap();
        assert!(of(&s, 0, None).1 < 1.0, "{:?}", of(&s, 0, None));
        // another skin wears other materials in the same places
        let mut s = shape(&levels(vec![vec![square("a.vmat", 10.0, 0.0)]])).unwrap();
        s.skins = vec![vec!["a.vmat".into()], vec!["clear.vmat".into()]];
        near(of(&s, 0, None), (1.0, 5.0));
        near(of(&s, 1, None), (0.0, 0.0));
        assert!(shape(b"nothing").is_none());
    }
}
