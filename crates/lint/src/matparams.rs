//! The material parameters and features Valve's own materials set, per shader and by the kind each is stored as, on
//! one build (`material_params.tsv` in the build's reference folder). The CSDK's compiler keeps every name a `.vmat`
//! gives it, known to the shader or not (docs/reference/engine.md, Materials), so a compiled material cannot say which
//! of its names the shader reads. What Valve's shipped materials set is the evidence: a name no Valve material of
//! that shader sets is one the shader most likely ignores (M150).

use std::collections::BTreeMap;

/// shader (lowercase) -> `kind:name` -> how many of Valve's materials of that shader set it; `""` counts the
/// shader's materials.
pub type MaterialParams = BTreeMap<String, BTreeMap<String, u32>>;

/// The header line a cache must start with to be read: a file from an older format is collected again.
pub fn header(build: &str) -> String {
    format!("# magician material params build={build} rev=2")
}

/// Texture windows that show parts of two cells of their sheet (M154). `pbr.vfx` scales a sheet about its middle, so a
/// window one cell of `n` wide (scale `1/n`) with no offset spans the middle of the sheet: with an even `n` it starts
/// half a cell in. A stretched pattern has the same scale and no cells, so only a window someone aimed is judged: an
/// offset of whole cells, or an expression that moves a window of three or more (Valve stretches and scrolls patterns by
/// a half, a quarter and a tenth in ten materials of build 6916, none of them aimed at a cell).
/// `(input, axis, n, offset, the nearest offset that lands on a cell)`.
pub fn split_windows(m: &resource::material::Material) -> Vec<(String, char, u32, f64, f64)> {
    let on = |f: &str| m.ints.iter().any(|(n, v)| n == f && *v != 0);
    if !m.shader.eq_ignore_ascii_case("pbr.vfx") || !on("F_ENABLE_TEXTURE_TRANSFORMS") {
        return Vec::new();
    }
    let vector = |name: &str| m.vectors.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
    let mut out = Vec::new();
    for (name, scale) in &m.vectors {
        let Some((input, layer)) = name.split_once("TexcoordScale") else { continue };
        let offset_name = format!("{input}TexcoordOffset{layer}");
        let offset = vector(&offset_name).unwrap_or([0.0; 4]);
        for (i, axis) in ['u', 'v'].into_iter().enumerate() {
            let n = (1.0 / scale[i]).round();
            if !(2.0..=64.0).contains(&n) || (scale[i] * n - 1.0).abs() > 1e-3 {
                continue; // a whole sheet, a tile, or no grid
            }
            let cell = (0.5 - 0.5 * scale[i] + offset[i]) * n;
            // half way between two, the one before it
            let nearest = (cell - 0.51).ceil();
            let steps = offset[i] * n;
            let aimed = steps.abs() > 0.5 && (steps - steps.round()).abs() < 0.01
                || n >= 3.0 && m.dynamic.iter().any(|(d, _)| *d == offset_name);
            if aimed && (cell - nearest).abs() > 0.05 {
                out.push((offset_name.clone(), axis, n as u32, offset[i], offset[i] + (nearest - cell) / n));
            }
        }
    }
    out
}

/// Every name a compiled material sets, with the kind it is stored as: `feature`, `int`, `float`, `vector`,
/// `texture`, `dynamic`.
pub fn names(m: &resource::material::Material) -> Vec<(&'static str, String)> {
    let mut v: Vec<(&'static str, String)> = m
        .ints
        .iter()
        .map(|(n, _)| (if n.starts_with("F_") { "feature" } else { "int" }, n.clone()))
        .chain(m.floats.iter().map(|(n, _)| ("float", n.clone())))
        .chain(m.vectors.iter().map(|(n, _)| ("vector", n.clone())))
        .chain(m.textures.iter().map(|(n, _)| ("texture", n.clone())))
        .chain(m.dynamic.iter().map(|(n, _)| ("dynamic", n.clone())))
        .collect();
    v.sort();
    v.dedup();
    v
}

pub fn collect(m: &resource::material::Material, into: &mut MaterialParams) {
    let s = into.entry(m.shader.to_ascii_lowercase()).or_default();
    *s.entry(String::new()).or_insert(0) += 1;
    for (k, n) in names(m) {
        *s.entry(format!("{k}:{n}")).or_insert(0) += 1;
    }
}

pub fn to_tsv(p: &MaterialParams, build: &str) -> String {
    let mut out = format!("{}\n# shader\tkind:name\tmaterials (\"\" = the shader's material count)\n", header(build));
    for (shader, names) in p {
        for (n, c) in names {
            out += &format!("{shader}\t{n}\t{c}\n");
        }
    }
    out
}

pub fn parse_tsv(text: &str) -> MaterialParams {
    let mut p = MaterialParams::new();
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let mut f = l.split('\t');
        let (Some(s), Some(n), Some(c)) = (f.next(), f.next(), f.next()) else { continue };
        let Ok(c) = c.trim().parse::<u32>() else { continue };
        p.entry(s.to_string()).or_default().insert(n.to_string(), c);
    }
    p
}

/// The names of `m` that no Valve material of its shader sets, or None when Valve ships no material of that shader
/// (nothing to judge by).
pub fn unread(m: &resource::material::Material, p: &MaterialParams) -> Option<Vec<String>> {
    let known = p.get(&m.shader.to_ascii_lowercase())?;
    let lower: std::collections::HashSet<String> = known.keys().filter_map(|k| k.split_once(':')).map(|(_, n)| n.to_ascii_lowercase()).collect();
    let mut out: Vec<String> = names(m).into_iter().map(|(_, n)| n).filter(|n| !lower.contains(&n.to_ascii_lowercase())).collect();
    out.dedup();
    Some(out)
}

/// Every name of one shader on one build, lowercase, without its kind.
fn known_names(p: &MaterialParams, shader: &str) -> Option<std::collections::BTreeMap<String, String>> {
    let known = p.get(&shader.to_ascii_lowercase())?;
    Some(known.keys().filter_map(|k| k.split_once(':')).map(|(_, n)| (n.to_ascii_lowercase(), n.to_string())).collect())
}

/// Levenshtein distance, over ASCII-lowercased bytes, stopping early once past `cap`.
fn distance(a: &str, b: &str, cap: usize) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len().abs_diff(b.len()) > cap {
        return cap + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(!ca.eq_ignore_ascii_case(cb));
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        if cur.iter().min().is_some_and(|m| *m > cap) {
            return cap + 1;
        }
        prev = cur;
    }
    prev[b.len()]
}

/// The name among `candidates` closest to `name` within two edits (a layer suffix `1` added, a typo fixed), the
/// nearest first and then the alphabetically first: what a shader most likely calls the input now.
fn nearest<'a>(name: &str, candidates: impl Iterator<Item = &'a String>) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    candidates
        .filter(|c| c.to_ascii_lowercase() != lower)
        .map(|c| (distance(&lower, c, 2), c))
        .filter(|(d, _)| *d <= 2)
        .min_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)))
        .map(|(_, c)| c.clone())
}

/// For an M150 name: the name Valve's materials of the shader set on this build that is closest to it, which the
/// material most likely meant (or which the shader renamed it to). Never a name the material already sets.
pub fn suggest(m: &resource::material::Material, p: &MaterialParams, name: &str) -> Option<String> {
    let known = known_names(p, &m.shader)?;
    let sets: std::collections::HashSet<String> = names(m).into_iter().map(|(_, n)| n.to_ascii_lowercase()).collect();
    nearest(name, known.iter().filter(|(l, _)| !sets.contains(*l)).map(|(_, n)| n))
}

/// A name a material sets that Valve's materials of its shader set on the older build and none sets on the newer one:
/// the shader most likely stopped reading it in the update, so the setting went quiet with no error. `now_name` is
/// the closest name new on the newer build (a rename), when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost {
    pub shader: String,
    pub name: String,
    /// How many of Valve's materials of the shader set it on the older build.
    pub then_count: u32,
    pub now_name: Option<String>,
}

/// Provenance of a shader parameter that existed on an earlier build and disappeared before the current build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamProvenance {
    pub last_build: String,
    pub gone_build: String,
    pub renamed_to: Option<String>,
}

/// `shader (lowercase)` -> `param name (lowercase)` -> [`ParamProvenance`].
pub type ParamHistory = BTreeMap<String, BTreeMap<String, ParamProvenance>>;

/// Build cross-build parameter removal/rename provenance from ascending `(build, params)` snapshots preceding `current_build`.
pub fn build_history(snapshots: &[(String, MaterialParams)], current_build: &str, current: &MaterialParams) -> ParamHistory {
    let mut last_seen: BTreeMap<(String, String), (usize, String)> = BTreeMap::new();
    for (idx, (_, mp)) in snapshots.iter().enumerate() {
        for (shader, counts) in mp {
            for k in counts.keys() {
                let Some((_, name)) = k.split_once(':') else { continue };
                last_seen.insert((shader.to_ascii_lowercase(), name.to_ascii_lowercase()), (idx, name.to_string()));
            }
        }
    }
    let mut out: ParamHistory = BTreeMap::new();
    for ((shader, low_name), (last_idx, orig_name)) in last_seen {
        let Some(now_counts) = current.get(&shader) else { continue };
        let now_names: BTreeMap<String, String> = now_counts
            .keys()
            .filter_map(|k| k.split_once(':'))
            .map(|(_, n)| (n.to_ascii_lowercase(), n.to_string()))
            .collect();
        if now_names.contains_key(&low_name) {
            continue;
        }
        let last_build = snapshots[last_idx].0.clone();
        let (gone_build, next_params) = if last_idx + 1 < snapshots.len() {
            (snapshots[last_idx + 1].0.clone(), &snapshots[last_idx + 1].1)
        } else {
            (current_build.to_string(), current)
        };
        let count = |p: &BTreeMap<String, u32>, name: &str| -> u32 {
            p.iter().filter(|(k, _)| k.split_once(':').is_some_and(|(_, x)| x.eq_ignore_ascii_case(name))).map(|(_, c)| *c).max().unwrap_or(0)
        };
        let renamed_to = snapshots[last_idx].1.get(&shader).zip(next_params.get(&shader)).and_then(|(t, n)| {
            let new_live: Vec<&String> = now_names
                .iter()
                .filter(|(l, x)| {
                    if l.as_str() == low_name {
                        return false;
                    }
                    let (was, is) = (count(t, x), count(n, x));
                    is > 0 && (was == 0 || is / 2 >= was)
                })
                .map(|(_, x)| x)
                .collect();
            nearest(&orig_name, new_live.into_iter())
        });
        out.entry(shader).or_default().insert(low_name, ParamProvenance { last_build, gone_build, renamed_to });
    }
    out
}

/// The names of `m` that went quiet between two builds (`Lost`), sorted by name. Empty when either build has no
/// material of the shader (nothing to judge by).
pub fn lost(m: &resource::material::Material, then: &MaterialParams, now: &MaterialParams) -> Vec<Lost> {
    let shader = m.shader.to_ascii_lowercase();
    let (Some(t), true) = (then.get(&shader), now.contains_key(&shader)) else { return Vec::new() };
    let count = |p: &BTreeMap<String, u32>, name: &str| -> u32 {
        p.iter().filter(|(k, _)| k.split_once(':').is_some_and(|(_, x)| x.eq_ignore_ascii_case(name))).map(|(_, c)| *c).max().unwrap_or(0)
    };
    let (tn, nn) = (known_names(then, &shader).unwrap_or_default(), known_names(now, &shader).unwrap_or_default());
    // the names Valve's materials took up: new, or set by at least twice as many materials as before (6909's
    // g_flCloakBlurAmount1 was one material's dynamic input on 6899 and 753 materials' float on 6909)
    let n = now.get(&shader);
    let taken_up = |x: &str| {
        let (was, is) = (count(t, x), n.map_or(0, |n| count(n, x)));
        // halved rather than doubled: a count in a damaged cache is any u32
        is > 0 && (was == 0 || is / 2 >= was)
    };
    let new: Vec<&String> = nn.iter().filter(|(_, x)| taken_up(x)).map(|(_, x)| x).collect();
    let mut out: Vec<Lost> = names(m)
        .into_iter()
        .map(|(_, x)| x)
        .filter(|x| tn.contains_key(&x.to_ascii_lowercase()) && !nn.contains_key(&x.to_ascii_lowercase()))
        .map(|x| Lost { shader: m.shader.clone(), then_count: count(t, &x), now_name: nearest(&x, new.iter().copied()), name: x })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use resource::material::Material;

    fn mat(shader: &str, names: &[&str]) -> Material {
        Material { shader: shader.into(), floats: names.iter().map(|n| (n.to_string(), 1.0)).collect(), compiled: true, ..Material::default() }
    }

    #[test]
    fn names_valve_does_not_set_are_unread() {
        let mut p = MaterialParams::new();
        collect(&mat("pbr.vfx", &["g_flA", "g_flB"]), &mut p);
        collect(&mat("pbr.vfx", &["g_flA"]), &mut p);
        assert_eq!(p["pbr.vfx"]["float:g_flA"], 2);
        assert_eq!(p["pbr.vfx"][""], 2);
        let back = parse_tsv(&to_tsv(&p, "6875"));
        assert_eq!(back, p);
        assert_eq!(unread(&mat("PBR.vfx", &["g_fla", "g_flRimLightScale1"]), &back), Some(vec!["g_flRimLightScale1".to_string()]));
        assert_eq!(unread(&mat("other.vfx", &["g_flA"]), &back), None);
    }

    /// Build 6909 renamed pbr.vfx's outline tint to a layer-1 name (`g_vSolidOutlineTint1`) and fixed a typo
    /// (`g_flCubmapFogAmount` became `g_flCubemapFogAmount1`); every skin that still set the old names lost them.
    #[test]
    fn a_name_valve_stopped_setting_is_lost_with_its_new_name() {
        let (mut then, mut now) = (MaterialParams::new(), MaterialParams::new());
        collect(&mat("pbr.vfx", &["g_vSolidOutlineTint", "g_flCubmapFogAmount", "g_flKept"]), &mut then);
        collect(&mat("pbr.vfx", &["g_vSolidOutlineTint", "g_flKept"]), &mut then);
        collect(&mat("pbr.vfx", &["g_vSolidOutlineTint1", "g_flCubemapFogAmount1", "g_flKept", "g_flUnrelatedNew"]), &mut now);
        let ours = mat("pbr.vfx", &["g_vSolidOutlineTint", "g_flCubmapFogAmount", "g_flKept", "g_flMyTypo"]);
        let l = lost(&ours, &then, &now);
        assert_eq!(l.len(), 2, "{l:?}");
        assert_eq!((l[0].name.as_str(), l[0].then_count, l[0].now_name.as_deref()), ("g_flCubmapFogAmount", 1, Some("g_flCubemapFogAmount1")));
        assert_eq!((l[1].name.as_str(), l[1].then_count, l[1].now_name.as_deref()), ("g_vSolidOutlineTint", 2, Some("g_vSolidOutlineTint1")));
        // a name Valve never set is M150's, not a loss; a name still set is fine; no shader on either side, nothing
        assert!(lost(&ours, &then, &MaterialParams::new()).is_empty());
        assert!(lost(&mat("pbr.vfx", &["g_flKept"]), &then, &now).is_empty());
        // M150's hint: the nearest name set on this build, never one the material sets already
        assert_eq!(suggest(&ours, &now, "g_vSolidOutlineTint").as_deref(), Some("g_vSolidOutlineTint1"));
        assert_eq!(suggest(&mat("pbr.vfx", &["g_vSolidOutlineTint", "g_vSolidOutlineTint1"]), &now, "g_vSolidOutlineTint"), None);
        assert_eq!(suggest(&ours, &now, "g_flMyTypo"), None, "nothing within two edits");
    }

    #[test]
    fn the_largest_counts_a_cache_can_hold_are_compared_without_overflow() {
        let cache = |name: &str| parse_tsv(&format!("pbr.vfx\t\t4294967295\npbr.vfx\tfloat:{name}\t3000000000\npbr.vfx\tfloat:g_flA1\t4294967295\n"));
        let l = lost(&mat("pbr.vfx", &["g_flA"]), &cache("g_flA"), &cache("g_flB"));
        assert_eq!((l.len(), l[0].then_count, l[0].now_name.as_deref()), (1, 3_000_000_000, Some("g_flB")));
    }

    #[test]
    fn a_new_name_one_material_already_had_is_still_the_new_name() {
        // 6909: g_flCloakBlurAmount1 was one material's dynamic input on 6899; every glass material set it on 6909
        let (mut then, mut now) = (MaterialParams::new(), MaterialParams::new());
        let dynamic = Material { shader: "pbr.vfx".into(), dynamic: vec![("g_flCloakBlurAmount1".into(), "1".into())], compiled: true, ..Material::default() };
        collect(&dynamic, &mut then);
        for _ in 0..3 {
            collect(&mat("pbr.vfx", &["g_flCloakBlurAmount"]), &mut then);
            collect(&mat("pbr.vfx", &["g_flCloakBlurAmount1"]), &mut now);
        }
        let l = lost(&mat("pbr.vfx", &["g_flCloakBlurAmount"]), &then, &now);
        assert_eq!(l.len(), 1, "{l:?}");
        assert_eq!(l[0].now_name.as_deref(), Some("g_flCloakBlurAmount1"));
    }

    #[test]
    fn builds_cross_build_param_history_with_rename_and_removal_build() {
        let (mut b6899, mut b6909, mut b6969) = (MaterialParams::new(), MaterialParams::new(), MaterialParams::new());
        collect(&mat("pbr.vfx", &["g_vSolidOutlineTint", "g_flKept", "g_flRemoved"]), &mut b6899);
        collect(&mat("pbr.vfx", &["g_vSolidOutlineTint1", "g_flKept"]), &mut b6909);
        collect(&mat("pbr.vfx", &["g_vSolidOutlineTint1", "g_flKept", "g_flLater"]), &mut b6969);
        let hist = build_history(&[("6899".into(), b6899), ("6909".into(), b6909)], "6969", &b6969);
        let p = &hist["pbr.vfx"]["g_vsolidoutlinetint"];
        assert_eq!((p.last_build.as_str(), p.gone_build.as_str(), p.renamed_to.as_deref()), ("6899", "6909", Some("g_vSolidOutlineTint1")));
        let r = &hist["pbr.vfx"]["g_flremoved"];
        assert_eq!((r.last_build.as_str(), r.gone_build.as_str(), r.renamed_to.as_deref()), ("6899", "6909", None));
        assert!(!hist["pbr.vfx"].contains_key("g_flkept"));
    }
}
