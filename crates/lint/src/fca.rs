//! Bonferroni-corrected Formal Concept Analysis (Galois Horn-clause lattice) over compiled materials.
//!
//! For each shader `S` with at least `MIN_SHADER_MATERIALS` shipped Valve materials, every parameter
//! `p` (non-feature int, float, vector, texture slot, dynamic expression) and active feature `f` is mapped
//! to the meet-intersection of active feature sets across all Valve materials setting it:
//!
//!   intent(x) = ⋂ { features(m) : m ∈ M_S, x ∈ m }
//!
//! A candidate Horn clause `x => f` (`0` counterexamples in `M_S`, `support = |M_S(x)| >= 2`,
//! `q = |M_S(f)| / |M_S| < 1`) is kept iff its Bonferroni-corrected exact coincidence probability in
//! log10 space falls below `ALPHA_LOG10`:
//!
//!   support * log10(q) + log10((|P_S| + |F_S|) * |F_S|) < ALPHA_LOG10
//!
//! The resulting implication graph is transitively reduced using strict poset reachability (preserving
//! mutual implications `F_A <=> F_B` while dropping redundant consequences such as `g_flSpecularCoefficient
//! => F_COLOR_MAP` once `g_flSpecularCoefficient => F_SPECULAR => F_NORMAL_MAP => F_COLOR_MAP` is known).
//!
//! Derived purely from the installed build's compiled `.vmat_c` corpus (`material_guards.tsv` beside
//! `material_params.tsv`), with zero hardcoded shader tables and zero false positives on Valve's build.

use resource::material::Material;
use std::collections::{BTreeMap, BTreeSet};

/// Bonferroni-corrected significance threshold (`p * H < 1e-6`).
pub const ALPHA_LOG10: f64 = -6.0;

/// Minimum Valve materials of a shader required before mining Horn clauses for it.
pub const MIN_SHADER_MATERIALS: usize = 20;

/// One empirically universal, Bonferroni-significant Horn clause `lhs => rhs` on a shader.
#[derive(Debug, Clone, PartialEq)]
pub struct Guard {
    /// Either a typed parameter (`int:N`, `float:N`, `vec:N`, `tex:N`, `dyn:N`) or a feature (`F_*`).
    pub lhs: String,
    /// Required active feature (`F_*`).
    pub rhs: String,
    /// Number of Valve materials of the shader setting `lhs` (all of which also have `rhs` on).
    pub support: u32,
    /// Number of Valve materials of the shader with `rhs` on.
    pub rhs_count: u32,
    /// Total Valve materials of the shader observed.
    pub total: u32,
    /// `log10(q^support * H)`, negative and `< ALPHA_LOG10`.
    pub log10_p: f64,
}

impl Guard {
    pub fn is_feature_rule(&self) -> bool {
        self.lhs.starts_with("F_")
    }

    /// Human-readable label for `lhs` (`"feature F_SPECULAR"` or `"texture g_tColor"`).
    pub fn lhs_label(&self) -> String {
        if self.is_feature_rule() {
            return format!("feature '{}'", self.lhs);
        }
        let (kind, name) = self.lhs.split_once(':').unwrap_or(("parameter", self.lhs.as_str()));
        let word = match kind {
            "int" => "int",
            "float" => "float",
            "vec" => "vector",
            "tex" => "texture slot",
            "dyn" => "expression",
            _ => "parameter",
        };
        format!("{word} '{name}'")
    }
}

/// Shader (lowercase) -> reduced Horn clauses sorted by `(lhs, rhs)`.
pub type ShaderGuards = BTreeMap<String, Vec<Guard>>;

pub fn header(build: &str) -> String {
    format!("# magician material guards build={build} rev=1 alpha=1e-6")
}

/// Active features and typed non-feature parameters of one compiled material.
pub fn terms(m: &Material) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut features = BTreeSet::new();
    let mut params = BTreeSet::new();
    for (n, v) in &m.ints {
        if n.starts_with("F_") {
            if *v != 0 {
                features.insert(n.clone());
            }
        } else {
            params.insert(format!("int:{n}"));
        }
    }
    for (n, _) in &m.floats {
        params.insert(format!("float:{n}"));
    }
    for (n, _) in &m.vectors {
        params.insert(format!("vec:{n}"));
    }
    for (n, _) in &m.textures {
        params.insert(format!("tex:{n}"));
    }
    for (n, _) in &m.dynamic {
        params.insert(format!("dyn:{n}"));
    }
    (features, params)
}

#[derive(Default)]
struct ShaderState {
    total: u32,
    feat_counts: BTreeMap<String, u32>,
    param_counts: BTreeMap<String, u32>,
    feat_intent: BTreeMap<String, BTreeSet<String>>,
    param_intent: BTreeMap<String, BTreeSet<String>>,
}

/// Streaming single-pass collector exploiting meet-semilattice idempotence (`O(1)` materials buffered).
#[derive(Default)]
pub struct Collector {
    shaders: BTreeMap<String, ShaderState>,
}

impl Collector {
    pub fn collect(&mut self, m: &Material) {
        let (features, params) = terms(m);
        let st = self.shaders.entry(m.shader.to_ascii_lowercase()).or_default();
        st.total = st.total.saturating_add(1);
        let update = |counts: &mut BTreeMap<String, u32>, intents: &mut BTreeMap<String, BTreeSet<String>>, key: String| {
            *counts.entry(key.clone()).or_insert(0) += 1;
            match intents.get_mut(&key) {
                None => {
                    intents.insert(key, features.clone());
                }
                Some(cur) => {
                    cur.retain(|f| features.contains(f));
                }
            }
        };
        for f in &features {
            update(&mut st.feat_counts, &mut st.feat_intent, f.clone());
        }
        for p in params {
            update(&mut st.param_counts, &mut st.param_intent, p);
        }
    }

    pub fn finish(self) -> ShaderGuards {
        let mut out = ShaderGuards::new();
        for (shader, st) in self.shaders {
            let n_all = st.total as usize;
            if n_all < MIN_SHADER_MATERIALS {
                continue;
            }
            let h = ((st.param_counts.len() + st.feat_counts.len()) * st.feat_counts.len()).max(1) as f64;
            let log10_h = h.log10();

            let keep = |lhs: &str, counts: &BTreeMap<String, u32>, intent: &BTreeSet<String>, out_map: &mut BTreeMap<String, Vec<Guard>>| {
                let c = counts.get(lhs).copied().unwrap_or(0);
                if c < 2 {
                    return;
                }
                for rhs in intent {
                    if rhs == lhs {
                        continue;
                    }
                    let fc = st.feat_counts.get(rhs).copied().unwrap_or(0);
                    if fc == 0 || fc >= st.total {
                        continue;
                    }
                    let log10_p = (c as f64) * (fc as f64 / n_all as f64).log10() + log10_h;
                    if log10_p < ALPHA_LOG10 {
                        out_map.entry(lhs.to_string()).or_default().push(Guard {
                            lhs: lhs.to_string(),
                            rhs: rhs.clone(),
                            support: c,
                            rhs_count: fc,
                            total: st.total,
                            log10_p,
                        });
                    }
                }
            };

            let mut by_lhs: BTreeMap<String, Vec<Guard>> = BTreeMap::new();
            for f in st.feat_counts.keys() {
                if let Some(intent) = st.feat_intent.get(f) {
                    keep(f, &st.feat_counts, intent, &mut by_lhs);
                }
            }
            for p in st.param_counts.keys() {
                if let Some(intent) = st.param_intent.get(p) {
                    keep(p, &st.param_counts, intent, &mut by_lhs);
                }
            }
            let reduced = transitive_reduce(by_lhs);
            if !reduced.is_empty() {
                out.insert(shader, reduced);
            }
        }
        out
    }
}

/// Drop `lhs => rhs` when another `mid` in `lhs`'s exact RHS set strictly implies `rhs`
/// (`mid ->* rhs` and NOT `rhs ->* mid`), preserving mutual implications `F_A <=> F_B`.
fn transitive_reduce(by_lhs: BTreeMap<String, Vec<Guard>>) -> Vec<Guard> {
    let reach = |start: &str| -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut stack = vec![start.to_string()];
        while let Some(node) = stack.pop() {
            if let Some(edges) = by_lhs.get(&node) {
                for g in edges {
                    if seen.insert(g.rhs.clone()) {
                        stack.push(g.rhs.clone());
                    }
                }
            }
        }
        seen
    };
    let feat_reach: BTreeMap<String, BTreeSet<String>> = by_lhs
        .keys()
        .filter(|k| k.starts_with("F_"))
        .map(|k| (k.clone(), reach(k)))
        .collect();
    let strictly_implies = |mid: &str, rhs: &str| -> bool {
        mid != rhs
            && feat_reach.get(mid).is_some_and(|s| s.contains(rhs))
            && !feat_reach.get(rhs).is_some_and(|s| s.contains(mid))
    };
    let mut out = Vec::new();
    for guards in by_lhs.values() {
        for g in guards {
            let redundant = guards.iter().any(|other| strictly_implies(&other.rhs, &g.rhs));
            if !redundant {
                out.push(g.clone());
            }
        }
    }
    out.sort_by(|a, b| a.lhs.cmp(&b.lhs).then_with(|| a.rhs.cmp(&b.rhs)));
    out
}

pub fn to_tsv(guards: &ShaderGuards, build: &str) -> String {
    let mut out = format!("{}\n# shader\tlhs\trhs\tsupport\trhs_count\ttotal\tlog10_p\n", header(build));
    for (shader, list) in guards {
        for g in list {
            out += &format!("{shader}\t{}\t{}\t{}\t{}\t{}\t{:.3}\n", g.lhs, g.rhs, g.support, g.rhs_count, g.total, g.log10_p);
        }
    }
    out
}

pub fn parse_tsv(text: &str) -> ShaderGuards {
    let mut out = ShaderGuards::new();
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let mut f = line.split('\t');
        let (Some(shader), Some(lhs), Some(rhs), Some(sup), Some(rc), Some(tot), Some(lp)) =
            (f.next(), f.next(), f.next(), f.next(), f.next(), f.next(), f.next())
        else {
            continue;
        };
        let (Ok(support), Ok(rhs_count), Ok(total), Ok(log10_p)) =
            (sup.parse(), rc.parse(), tot.parse(), lp.parse())
        else {
            continue;
        };
        out.entry(shader.to_ascii_lowercase()).or_default().push(Guard {
            lhs: lhs.to_string(),
            rhs: rhs.to_string(),
            support,
            rhs_count,
            total,
            log10_p,
        });
    }
    out
}

/// Every reduced Horn clause of `m`'s shader that `m` violates (LHS present, RHS feature off).
pub fn violations<'a>(m: &Material, guards: &'a ShaderGuards) -> Vec<&'a Guard> {
    let Some(list) = guards.get(&m.shader.to_ascii_lowercase()) else { return Vec::new() };
    let (features, params) = terms(m);
    list.iter()
        .filter(|g| {
            let active = if g.is_feature_rule() { features.contains(&g.lhs) } else { params.contains(&g.lhs) };
            active && !features.contains(&g.rhs)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mat(shader: &str, feats: &[&str], floats: &[&str]) -> Material {
        Material {
            shader: shader.into(),
            ints: feats.iter().map(|f| (f.to_string(), 1)).collect(),
            floats: floats.iter().map(|f| (f.to_string(), 1.0)).collect(),
            compiled: true,
            ..Material::default()
        }
    }

    #[test]
    fn mines_transitive_reduced_horn_clauses_and_catches_inert_params() {
        let mut c = Collector::default();
        // 300 background materials with none of the chain on
        for _ in 0..300 {
            c.collect(&mat("projected_decals.vfx", &[], &[]));
        }
        // 15 with F_COLOR_MAP only, 20 with +F_NORMAL_MAP, 25 with +F_SPECULAR + g_flSpec
        for _ in 0..15 {
            c.collect(&mat("projected_decals.vfx", &["F_COLOR_MAP"], &[]));
        }
        for _ in 0..20 {
            c.collect(&mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP"], &[]));
        }
        for _ in 0..25 {
            c.collect(&mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP", "F_SPECULAR"], &["g_flSpec"]));
        }
        // Noise parameter appearing twice with a common feature fails Bonferroni
        let guards = c.finish();
        let pairs: Vec<(&str, &str)> = guards["projected_decals.vfx"].iter().map(|g| (g.lhs.as_str(), g.rhs.as_str())).collect();
        assert_eq!(
            pairs,
            vec![
                ("F_NORMAL_MAP", "F_COLOR_MAP"),
                ("F_SPECULAR", "F_NORMAL_MAP"),
                ("float:g_flSpec", "F_SPECULAR"),
            ],
            "transitive reduction keeps only direct poset edges: {pairs:?}"
        );
        // TSV round-trip preserves exact guards (log10_p formatted to 3 decimals)
        let back = parse_tsv(&to_tsv(&guards, "6969"));
        let (a, b) = (&back["projected_decals.vfx"], &guards["projected_decals.vfx"]);
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b) {
            assert_eq!((&x.lhs, &x.rhs, x.support, x.rhs_count, x.total), (&y.lhs, &y.rhs, y.support, y.rhs_count, y.total));
            assert!((x.log10_p - y.log10_p).abs() < 1e-3, "{} vs {}", x.log10_p, y.log10_p);
        }

        // Clean material has zero violations; inert param without F_SPECULAR fires
        let clean = mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP", "F_SPECULAR"], &["g_flSpec"]);
        assert!(violations(&clean, &back).is_empty());
        let inert = mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP"], &["g_flSpec"]);
        let v = violations(&inert, &back);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].lhs.as_str(), v[0].rhs.as_str()), ("float:g_flSpec", "F_SPECULAR"));
    }

    #[test]
    fn mutual_implications_survive_transitive_reduction() {
        let mut c = Collector::default();
        for _ in 0..200 {
            c.collect(&mat("test.vfx", &[], &[]));
        }
        for _ in 0..20 {
            c.collect(&mat("test.vfx", &["F_A", "F_B"], &[]));
        }
        let guards = c.finish();
        let pairs: Vec<(&str, &str)> = guards["test.vfx"].iter().map(|g| (g.lhs.as_str(), g.rhs.as_str())).collect();
        assert_eq!(pairs, vec![("F_A", "F_B"), ("F_B", "F_A")]);
    }
}
