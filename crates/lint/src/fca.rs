//! Bonferroni-corrected Formal Concept Analysis (Galois Horn-clause lattice) over compiled materials.
//!
//! Each shader's material population `M_S` is first quotiented by exact structural signature
//! (`m1 ~ m2` iff `features(m1) == features(m2)` and `params(m1) == params(m2)`), so template clones
//! and recolors count as one independent configuration rather than inflating support. Over the
//! quotient lattice `Q_S = M_S / ~` (with `|Q_S| >= MIN_SHADER_MATERIALS`), every parameter `p`
//! (non-feature int, float, vector, texture slot, dynamic expression) and active feature `f` is
//! mapped to the meet-intersection of active feature sets across all distinct configurations setting it:
//!
//!   intent(x) = ⋂ { features(q) : q ∈ Q_S, x ∈ q }
//!
//! A candidate Horn clause `x => f` (`0` counterexamples in `Q_S`, `support = |Q_S(x)| >= 2`,
//! `p_f = |Q_S(f)| / |Q_S| < 1`) is kept iff its Bonferroni-corrected exact coincidence probability in
//! log10 space falls below `ALPHA_LOG10`:
//!
//!   support * log10(p_f) + log10((|P_S| + |F_S|) * |F_S|) < ALPHA_LOG10
//!
//! The resulting implication graph is transitively reduced using strict poset reachability (preserving
//! mutual implications `F_A <=> F_B` while dropping redundant consequences such as `g_flSpecularCoefficient
//! => F_COLOR_MAP` once `g_flSpecularCoefficient => F_SPECULAR => F_NORMAL_MAP => F_COLOR_MAP` is known).
//!
//! Raw file counts and distinct folder counts are recorded beside quotient-signature support so reports
//! stay transparent about sample diversity. Derived purely from the installed build's compiled `.vmat_c`
//! corpus (`material_guards.tsv` beside `material_params.tsv`), with zero hardcoded shader tables and
//! zero false positives on Valve's build.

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
    /// Distinct `(features, params)` configurations setting `lhs` (all with `rhs` on).
    pub support: u32,
    /// Distinct `(features, params)` configurations with `rhs` on.
    pub rhs_count: u32,
    /// Total distinct `(features, params)` configurations of the shader observed.
    pub total: u32,
    /// `log10(q^support * H)` on the quotient lattice, negative and `< ALPHA_LOG10`.
    pub log10_p: f64,
    /// Total raw Valve materials setting `lhs`.
    pub files: u32,
    /// Distinct parent directories across Valve materials setting `lhs` (`0` when paths were not provided).
    pub dirs: u32,
    /// Total raw Valve materials of the shader observed.
    pub total_files: u32,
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
    format!("# magician material guards build={build} rev=2 quotient=sig alpha=1e-6")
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

fn dir_of(path: &str) -> Option<&str> {
    let p = path.trim();
    if p.is_empty() {
        return None;
    }
    Some(p.rsplit_once('/').map_or(p, |(d, _)| d))
}

#[derive(Default)]
struct SigInfo {
    files: u32,
    dirs: BTreeSet<String>,
}

#[derive(Default)]
struct ShaderState {
    total_files: u32,
    sigs: BTreeMap<(BTreeSet<String>, BTreeSet<String>), SigInfo>,
}

/// Collector quotienting each shader's materials by exact `(features, params)` configuration so
/// template clones and recolors count once toward support and Bonferroni significance.
#[derive(Default)]
pub struct Collector {
    shaders: BTreeMap<String, ShaderState>,
}

impl Collector {
    pub fn collect(&mut self, m: &Material) {
        self.collect_from("", m);
    }

    pub fn collect_from(&mut self, path: &str, m: &Material) {
        let (features, params) = terms(m);
        let st = self.shaders.entry(m.shader.to_ascii_lowercase()).or_default();
        st.total_files = st.total_files.saturating_add(1);
        let info = st.sigs.entry((features, params)).or_default();
        info.files = info.files.saturating_add(1);
        if let Some(d) = dir_of(path) {
            info.dirs.insert(d.to_string());
        }
    }

    pub fn finish(self) -> ShaderGuards {
        let mut out = ShaderGuards::new();
        for (shader, st) in self.shaders {
            let n_all = st.sigs.len();
            if n_all < MIN_SHADER_MATERIALS {
                continue;
            }
            let mut feat_counts: BTreeMap<String, u32> = BTreeMap::new();
            let mut param_counts: BTreeMap<String, u32> = BTreeMap::new();
            let mut feat_files: BTreeMap<String, u32> = BTreeMap::new();
            let mut param_files: BTreeMap<String, u32> = BTreeMap::new();
            let mut feat_dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            let mut param_dirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            let mut feat_intent: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            let mut param_intent: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

            for ((features, params), info) in &st.sigs {
                let update = |counts: &mut BTreeMap<String, u32>,
                                  files: &mut BTreeMap<String, u32>,
                                  dirs: &mut BTreeMap<String, BTreeSet<String>>,
                                  intents: &mut BTreeMap<String, BTreeSet<String>>,
                                  key: &String| {
                    *counts.entry(key.clone()).or_insert(0) += 1;
                    *files.entry(key.clone()).or_insert(0) += info.files;
                    if !info.dirs.is_empty() {
                        dirs.entry(key.clone()).or_default().extend(info.dirs.iter().cloned());
                    }
                    match intents.get_mut(key) {
                        None => {
                            intents.insert(key.clone(), features.clone());
                        }
                        Some(cur) => {
                            cur.retain(|f| features.contains(f));
                        }
                    }
                };
                for f in features {
                    update(&mut feat_counts, &mut feat_files, &mut feat_dirs, &mut feat_intent, f);
                }
                for p in params {
                    update(&mut param_counts, &mut param_files, &mut param_dirs, &mut param_intent, p);
                }
            }

            let h = ((param_counts.len() + feat_counts.len()) * feat_counts.len()).max(1) as f64;
            let log10_h = h.log10();

            let keep = |lhs: &str,
                        counts: &BTreeMap<String, u32>,
                        files: &BTreeMap<String, u32>,
                        dirs: &BTreeMap<String, BTreeSet<String>>,
                        intent: &BTreeSet<String>,
                        out_map: &mut BTreeMap<String, Vec<Guard>>| {
                let c = counts.get(lhs).copied().unwrap_or(0);
                if c < 2 {
                    return;
                }
                let raw_files = files.get(lhs).copied().unwrap_or(c);
                let n_dirs = dirs.get(lhs).map_or(0, |s| s.len() as u32);
                for rhs in intent {
                    if rhs == lhs {
                        continue;
                    }
                    let fc = feat_counts.get(rhs).copied().unwrap_or(0);
                    if fc == 0 || fc as usize >= n_all {
                        continue;
                    }
                    let log10_p = (c as f64) * (fc as f64 / n_all as f64).log10() + log10_h;
                    if log10_p < ALPHA_LOG10 {
                        out_map.entry(lhs.to_string()).or_default().push(Guard {
                            lhs: lhs.to_string(),
                            rhs: rhs.clone(),
                            support: c,
                            rhs_count: fc,
                            total: n_all as u32,
                            log10_p,
                            files: raw_files,
                            dirs: n_dirs,
                            total_files: st.total_files,
                        });
                    }
                }
            };

            let mut by_lhs: BTreeMap<String, Vec<Guard>> = BTreeMap::new();
            for f in feat_counts.keys() {
                if let Some(intent) = feat_intent.get(f) {
                    keep(f, &feat_counts, &feat_files, &feat_dirs, intent, &mut by_lhs);
                }
            }
            for p in param_counts.keys() {
                if let Some(intent) = param_intent.get(p) {
                    keep(p, &param_counts, &param_files, &param_dirs, intent, &mut by_lhs);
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
    let mut out = format!("{}\n# shader\tlhs\trhs\tsupport\trhs_count\ttotal\tlog10_p\tfiles\tdirs\ttotal_files\n", header(build));
    for (shader, list) in guards {
        for g in list {
            out += &format!(
                "{shader}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{}\t{}\t{}\n",
                g.lhs, g.rhs, g.support, g.rhs_count, g.total, g.log10_p, g.files, g.dirs, g.total_files
            );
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
        let files = f.next().and_then(|s| s.parse().ok()).unwrap_or(support);
        let dirs = f.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let total_files = f.next().and_then(|s| s.parse().ok()).unwrap_or(total);
        out.entry(shader.to_ascii_lowercase()).or_default().push(Guard {
            lhs: lhs.to_string(),
            rhs: rhs.to_string(),
            support,
            rhs_count,
            total,
            log10_p,
            files,
            dirs,
            total_files,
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

    fn distinct_mat(shader: &str, feats: &[&str], floats: &[&str], tag: usize) -> Material {
        let mut m = mat(shader, feats, floats);
        m.floats.push((format!("g_flVar{tag}"), tag as f64));
        m
    }

    #[test]
    fn mines_transitive_reduced_horn_clauses_and_catches_inert_params() {
        let mut c = Collector::default();
        // 300 distinct background configurations with none of the chain on
        for i in 0..300 {
            c.collect_from(&format!("materials/bg_{}/m.vmat_c", i % 20), &distinct_mat("projected_decals.vfx", &[], &[], i));
        }
        // 15 with F_COLOR_MAP only, 20 with +F_NORMAL_MAP, 25 with +F_SPECULAR + g_flSpec
        for i in 0..15 {
            c.collect_from(&format!("materials/c_{}/m.vmat_c", i % 5), &distinct_mat("projected_decals.vfx", &["F_COLOR_MAP"], &[], 1000 + i));
        }
        for i in 0..20 {
            c.collect_from(&format!("materials/n_{}/m.vmat_c", i % 5), &distinct_mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP"], &[], 2000 + i));
        }
        for i in 0..25 {
            c.collect_from(&format!("materials/s_{}/m.vmat_c", i % 6), &distinct_mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP", "F_SPECULAR"], &["g_flSpec"], 3000 + i));
        }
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
        // TSV round-trip preserves exact guards including files/dirs/total_files
        let back = parse_tsv(&to_tsv(&guards, "6969"));
        let (a, b) = (&back["projected_decals.vfx"], &guards["projected_decals.vfx"]);
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b) {
            assert_eq!(
                (&x.lhs, &x.rhs, x.support, x.rhs_count, x.total, x.files, x.dirs, x.total_files),
                (&y.lhs, &y.rhs, y.support, y.rhs_count, y.total, y.files, y.dirs, y.total_files)
            );
            assert!((x.log10_p - y.log10_p).abs() < 1e-3, "{} vs {}", x.log10_p, y.log10_p);
        }
        assert_eq!(a[2].support, 25);
        assert_eq!(a[2].files, 25);
        assert_eq!(a[2].dirs, 6);
        // Backward-compat: rev=1 7-column lines parse cleanly
        let legacy = parse_tsv("# magician material guards build=6969 rev=1 alpha=1e-6\npbr.vfx\tfloat:g_flA\tF_A\t10\t20\t200\t-7.500\n");
        let lg = &legacy["pbr.vfx"][0];
        assert_eq!((lg.support, lg.files, lg.dirs, lg.total_files), (10, 10, 0, 200));

        // Clean material has zero violations; inert param without F_SPECULAR fires
        let clean = mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP", "F_SPECULAR"], &["g_flSpec"]);
        assert!(violations(&clean, &back).is_empty());
        let inert = mat("projected_decals.vfx", &["F_COLOR_MAP", "F_NORMAL_MAP"], &["g_flSpec"]);
        let v = violations(&inert, &back);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].lhs.as_str(), v[0].rhs.as_str()), ("float:g_flSpec", "F_SPECULAR"));
    }

    #[test]
    fn cloned_templates_count_as_one_configuration() {
        let mut c = Collector::default();
        for i in 0..200 {
            c.collect_from(&format!("materials/bg_{i}/m.vmat_c"), &distinct_mat("test.vfx", &[], &[], i));
        }
        // 50 identical recolor clones of one template must collapse to support = 1 and produce zero guards
        for i in 0..50 {
            c.collect_from(&format!("materials/clone_{i}/m.vmat_c"), &mat("test.vfx", &["F_A", "F_B"], &["g_flOnlyOnClone"]));
        }
        assert!(c.finish().is_empty(), "cloned template must not inflate Bonferroni support");
    }

    #[test]
    fn mutual_implications_survive_transitive_reduction() {
        let mut c = Collector::default();
        for i in 0..200 {
            c.collect(&distinct_mat("test.vfx", &[], &[], i));
        }
        for i in 0..20 {
            c.collect(&distinct_mat("test.vfx", &["F_A", "F_B"], &[], 1000 + i));
        }
        let guards = c.finish();
        let pairs: Vec<(&str, &str)> = guards["test.vfx"].iter().map(|g| (g.lhs.as_str(), g.rhs.as_str())).collect();
        assert_eq!(pairs, vec![("F_A", "F_B"), ("F_B", "F_A")]);
    }
}
