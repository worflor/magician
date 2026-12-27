//! Which files Valve's effects draw, and which effects draw each (M174). A picture is chosen by who draws it, not by the
//! folder it lies in: `materials/effects/spark.vtex_c` is as much an effect's as anything under `materials/particle`.
//! Collected once per build and kept as a table (`effect_files.tsv` in the reference folder).

use std::collections::{BTreeMap, BTreeSet};

/// How one file is drawn by Valve's effects.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawn {
    /// It is a picture an effect draws as it is: named by the effect, or the colour of a material the effect names. A
    /// texture of a model that an effect draws is not: how much of the model shows is asked of the whole effect.
    pub picture: bool,
    /// The whole effects it is in, by the root the game plays: at most `KEPT` of them, spread over all there are, and
    /// none for a picture, which is judged by itself.
    pub effects: Vec<String>,
    /// How they play a texture (`frames::Use`): the sequences they take of its sheet and how far through each they get.
    /// None of a texture that only materials name.
    pub plays: Vec<String>,
}

pub type EffectFiles = BTreeMap<String, Drawn>;

/// How many effects are kept for a file: a material or a model does the same to each effect that draws it.
const KEPT: usize = 8;

/// The slots of a material that hold its colour, as `cue::material_picture` reads them.
pub(crate) const COLOUR: &[&str] = &["g_tColor", "g_tAlbedo", "g_tDecal"];

pub fn header(build: &str) -> String {
    format!("# magician effect files build={build} rev=2")
}

/// Build the table. `effects` are Valve's effects with the files each names, `plays` how each texture is played by them,
/// `read` gives a file's bytes.
pub fn collect(effects: &BTreeMap<String, Vec<String>>, plays: &BTreeMap<String, BTreeSet<String>>, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> EffectFiles {
    let mut by: BTreeMap<String, (bool, BTreeSet<&String>)> = BTreeMap::new();
    for (e, files) in effects {
        for f in files.iter().filter(|f| [".vtex_c", ".vmat_c", ".vmdl_c", ".vsnap_c"].iter().any(|x| f.ends_with(x))) {
            let to = by.entry(f.clone()).or_default();
            to.0 |= f.ends_with(".vtex_c");
            to.1.insert(e);
        }
    }
    // the materials of the models they draw, then the colour of every material
    let pass = |by: &mut BTreeMap<String, (bool, BTreeSet<&String>)>, ext: &str, direct: Option<&BTreeSet<String>>| {
        let from: Vec<(String, BTreeSet<&String>)> = by.iter().filter(|(p, _)| p.ends_with(ext)).map(|(p, d)| (p.clone(), d.1.clone())).collect();
        for (p, users) in from {
            let Some(d) = read(&p) else { continue };
            let named: Vec<String> = match direct {
                None => resource::parse(&d).map(|r| crate::ref_targets(&r)).unwrap_or_default().into_iter().filter(|t| t.ends_with(".vmat_c")).collect(),
                Some(_) => resource::material::from_compiled(&d).ok().and_then(|m| COLOUR.iter().find_map(|s| m.texture(s)).map(crate::deep::compiled)).into_iter().collect(),
            };
            for t in named {
                let to = by.entry(t).or_default();
                to.0 |= direct.is_some_and(|d| d.contains(&p));
                to.1.extend(&users);
            }
        }
    };
    let direct: BTreeSet<String> = by.keys().filter(|p| p.ends_with(".vmat_c")).cloned().collect();
    pass(&mut by, ".vmdl_c", None);
    pass(&mut by, ".vmat_c", Some(&direct));
    // what a player sees is the whole effect, so a part is asked about in the ones that play it
    let mut above: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
    for (e, files) in effects {
        files.iter().filter(|f| f.ends_with(".vpcf_c") && *f != e).for_each(|f| above.entry(f.as_str()).or_default().push(e));
    }
    let roots = |users: &BTreeSet<&String>| -> Vec<String> {
        let mut seen: BTreeSet<&String> = users.iter().copied().collect();
        let mut next: Vec<&String> = seen.iter().copied().collect();
        let mut out = BTreeSet::new();
        while let Some(e) = next.pop() {
            match above.get(e.as_str()) {
                Some(up) => next.extend(up.iter().copied().filter(|u| seen.insert(u))),
                None => {
                    out.insert(e);
                }
            }
        }
        // effects that only play each other have no root
        let out: Vec<&String> = if out.is_empty() { users.iter().copied().collect() } else { out.into_iter().collect() };
        let step = out.len().div_ceil(KEPT).max(1);
        out.into_iter().step_by(step).cloned().collect()
    };
    by.into_iter()
        .map(|(f, (picture, users))| {
            let plays = plays.get(&f).into_iter().flatten().cloned().collect();
            (f, Drawn { picture, effects: if picture { Vec::new() } else { roots(&users) }, plays })
        })
        .collect()
}

pub fn to_tsv(t: &EffectFiles, build: &str) -> String {
    let mut out = header(build) + "\n";
    for (f, d) in t {
        out += &format!("{f}\t{}\t{}\t{}\n", if d.picture { "picture" } else { "part" }, d.effects.join(","), d.plays.join(","));
    }
    out
}

pub fn parse_tsv(text: &str) -> EffectFiles {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut w = l.split('\t');
            let (f, kind, effects, plays) = (w.next()?, w.next()?, w.next()?, w.next().unwrap_or(""));
            let list = |s: &str| s.split(',').filter(|e| !e.is_empty()).map(String::from).collect();
            Some((f.to_string(), Drawn { picture: kind == "picture", effects: list(effects), plays: list(plays) }))
        })
        .collect()
}

/// What a snapshot holds, in words.
pub fn snapshot_words(data: &[u8]) -> String {
    match resource::snapshot::read(data) {
        Ok(s) => {
            let what: Vec<&str> = s.floats.keys().chain(s.others.keys()).map(String::as_str).collect();
            format!("{} point(s) to start particles from, each with {}", s.points, if what.is_empty() { "nothing".into() } else { what.join(", ") })
        }
        Err(e) => format!("not read: {e}"),
    }
}

/// How a snapshot of a mod's compares with Valve's: the points an effect starts its particles from. Fewer of them, a
/// smaller figure, one that lies elsewhere, or fainter points are less to see; what else differs is said.
pub fn snapshot(ours: &[u8], valve: &[u8], fp: &crate::policy::FairPlay) -> crate::cue::Verdict {
    use resource::snapshot::{read, Snapshot};
    let mut out = crate::cue::Verdict::default();
    let (o, v) = match (read(ours), read(valve)) {
        (Ok(o), Ok(v)) => (o, v),
        (Err(e), _) => {
            out.unjudged.push(format!("the snapshot can't be read: {e}"));
            return out;
        }
        (_, Err(e)) => {
            out.unjudged.push(format!("Valve's snapshot can't be read: {e}"));
            return out;
        }
    };
    if (o.points as f64) < v.points as f64 * fp.cue_picture_ratio {
        out.lost.push(format!("it holds {} point(s) to start particles from, Valve's {}", o.points, v.points));
        return out;
    }
    // the middle of the points and how far they reach from it on their longest side
    let figure = |s: &Snapshot| -> Option<([f64; 3], f64)> {
        let (_, p) = s.floats.get("position").filter(|(n, p)| *n == 3 && !p.is_empty())?;
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for q in p.as_chunks::<3>().0 {
            for i in 0..3 {
                let x = f64::from(q[i]);
                if !x.is_finite() {
                    return None;
                }
                lo[i] = lo[i].min(x);
                hi[i] = hi[i].max(x);
            }
        }
        Some((std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0), (0..3).map(|i| (hi[i] - lo[i]) / 2.0).fold(0.0, f64::max)))
    };
    match (figure(&o), figure(&v)) {
        (Some((a, ra)), Some((b, rb))) => {
            let off = a.iter().zip(&b).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt();
            if ra < rb * fp.cue_size_ratio {
                out.lost.push(format!("its points span {:.1} units, Valve's {:.1}", 2.0 * ra, 2.0 * rb));
            }
            if off > rb.max(ra) + fp.cue_place_units {
                out.lost.push(format!("its points lie {off:.0} units from Valve's"));
            }
        }
        (None, None) => {}
        _ => out.unjudged.push("where its points lie".into()),
    }
    let names: BTreeSet<&String> = o.floats.keys().chain(v.floats.keys()).chain(o.others.keys()).chain(v.others.keys()).filter(|n| *n != "position").collect();
    for n in names {
        let mean = |s: &Snapshot| s.floats.get(n).filter(|(_, x)| !x.is_empty()).map(|(_, x)| x.iter().map(|x| f64::from(*x)).sum::<f64>() / x.len() as f64);
        match (n.as_str(), mean(&o), mean(&v)) {
            ("radius", Some(a), Some(b)) if a < b * fp.cue_size_ratio => out.lost.push(format!("its points are {a:.2} units large, Valve's {b:.2}")),
            ("opacity", Some(a), Some(b)) if a < b * fp.cue_picture_ratio => out.lost.push(format!("its points are {:.0}% solid, Valve's {:.0}%", 100.0 * a, 100.0 * b)),
            ("radius" | "opacity", Some(a), Some(_)) if a.is_finite() => {}
            // which way a point faces is how it looks, and only where there is one
            ("normal", Some(_), Some(_)) => {}
            _ if o.floats.get(n) == v.floats.get(n) && o.others.get(n) == v.others.get(n) => {}
            _ => out.unjudged.push(format!("its {n} is not Valve's")),
        }
    }
    // the bones the points hang from
    if o.strings != v.strings {
        out.unjudged.push("it names other bones than Valve's".into());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_who_draws_it() {
        let list = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let effects = BTreeMap::from([
            ("p/root.vpcf_c".to_string(), list(&["p/part.vpcf_c"])),
            ("p/part.vpcf_c".into(), list(&["m/spark.vtex_c", "m/decal.vmat_c", "m/rock.vmdl_c", "p/swirl.vsnap_c"])),
            // two that play each other
            ("p/a.vpcf_c".into(), list(&["p/b.vpcf_c"])),
            ("p/b.vpcf_c".into(), list(&["p/a.vpcf_c", "m/loop.vmdl_c"])),
        ]);
        let material = |t: &str| crate::tests::slot_mat(&[("g_tColor", t), ("g_tNormal", "m/bumps.vtex")]);
        let read = |p: &str| match p {
            "m/decal.vmat_c" => Some(material("m/decal_color.vtex")),
            "m/rock.vmat_c" => Some(material("m/rock_color.vtex")),
            "m/rock.vmdl_c" => Some(resource::synth(&["m/rock.vmat"])),
            _ => None,
        };
        let plays = BTreeMap::from([("m/spark.vtex_c".to_string(), BTreeSet::from(["0-3:0.5".to_string(), "?:?".into()]))]);
        let t = collect(&effects, &plays, &read);
        let whole = list(&["p/root.vpcf_c"]);
        assert_eq!(t["m/spark.vtex_c"], Drawn { picture: true, effects: vec![], plays: list(&["0-3:0.5", "?:?"]) });
        // a decal's colour is what is seen of it; a model's is part of the model
        assert_eq!(t["m/decal_color.vtex_c"], Drawn { picture: true, ..Default::default() });
        for part in ["m/decal.vmat_c", "m/rock.vmdl_c", "m/rock.vmat_c", "m/rock_color.vtex_c", "p/swirl.vsnap_c"] {
            assert_eq!(t[part], Drawn { picture: false, effects: whole.clone(), plays: vec![] }, "{part}");
        }
        assert_eq!(t["m/loop.vmdl_c"].effects, list(&["p/b.vpcf_c"]));
        assert!(!t.contains_key("m/bumps.vtex_c"));
        assert_eq!(parse_tsv(&to_tsv(&t, "6965")), t);
    }
}
