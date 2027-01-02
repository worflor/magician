//! `magician corpus`: the rules calibrated on Valve's own content of the installed build (`lint::corpus`). Reads every
//! playable hero's model and every hero's emote voice lines from the game, measures each hero's geometry for the
//! lines M109 and M110 draw (several minutes: the census of every hero), reads every compiled file of the build
//! through for M190, writes `<reference>/<build>/corpus.tsv`, and
//! prints each calibration: how often a rule's own test fires on content that is known to work.

use crate::gamefiles::GameFiles;
use lint::corpus::{self, Corpus};
use lint::mesh::rules;
use lint::Game;
use std::path::Path;
use std::process::ExitCode;

/// M174, M175 and M176 over every effect and material Valve ships.
fn effects(gf: &GameFiles, baseline: &lint::Baseline) -> Vec<corpus::Calibration> {
    let _hint = crate::progress::start("measuring Valve's effects and materials for M174 to M176");
    let of = |ext: &str| {
        let mut v: Vec<&String> = baseline.files.keys().filter(|p| p.ends_with(ext)).collect();
        v.sort();
        v
    };
    let read = |p: &str| gf.read(p);
    let system = |p: &str| gf.read(p).and_then(|d| resource::kv3_block(&d, b"DATA")).and_then(Result::ok);
    let (paths, pictures) = (of(".vpcf_c"), Default::default());
    let files = lint::cue::Files { system: &system, bytes: &read, pictures: &pictures, shine: lint::cue::brightest };
    let (mut cues, mut over) = (Vec::new(), Vec::new());
    for p in paths {
        let Some(v) = system(p) else { continue };
        over.extend(lint::throughwalls::system(&v).into_iter().next().map(|w| (p.clone(), w)));
        cues.push((p.clone(), lint::cue::measure(p, &v, &files)));
    }
    let mats: Vec<(String, lint::throughwalls::Depth)> = of(".vmat_c").into_iter().filter_map(|p| Some((p.clone(), lint::throughwalls::material(&resource::material::from_compiled(&gf.read(p)?).ok()?)))).collect();
    let through: Vec<(String, String)> = mats.iter().filter_map(|(p, d)| if let lint::throughwalls::Depth::Through(f) = d { Some((p.clone(), f.to_string())) } else { None }).collect();
    let mut out = corpus::cue_calibrations(&cues, 20_000);
    out.push(corpus::through_calibration("M175", "materials drawn over what is in front of them", &through, mats.len()));
    let unknown: Vec<(String, String)> = mats.iter().filter_map(|(p, d)| if let lint::throughwalls::Depth::Unknown(w) = d { Some((p.clone(), w.clone())) } else { None }).collect();
    out.push(corpus::Calibration { reading: format!("{} of {} are drawn by a shader whose depth test is not known: a mod's own material on one is not judged (M144)", unknown.len(), mats.len()), ..corpus::through_calibration("M175", "materials whose depth test is not known", &unknown, mats.len()) });
    out.push(corpus::through_calibration("M176", "effects drawn over what is in front of them", &over, cues.len()));
    out
}

const SECTIONS: &[&str] = &["attachments", "cloth", "voice", "mesh", "readable", "effects"];

pub fn parse_only(arg: Option<&str>) -> Result<Option<std::collections::BTreeSet<String>>, crate::Stop> {
    let Some(raw) = arg else { return Ok(None) };
    let mut set = std::collections::BTreeSet::new();
    for part in raw.split(',').map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()) {
        if !SECTIONS.contains(&part.as_str()) {
            return Err(crate::Stop::Usage(format!("--only {part}: expected one or more of {}", SECTIONS.join(", "))));
        }
        set.insert(part);
    }
    if set.is_empty() {
        return Err(crate::Stop::Usage(format!("--only needs at least one of {}", SECTIONS.join(", "))));
    }
    Ok(Some(set))
}

pub fn run(game: &Path, build: &str, out: Option<&Path>, baseline: &lint::Baseline, only: Option<&std::collections::BTreeSet<String>>) -> Result<ExitCode, String> {
    let want = |s: &str| only.is_none_or(|set| set.contains(s));
    let gf = GameFiles::open(game, None);
    let need_models = want("attachments") || want("cloth") || want("mesh");
    let models: Vec<(String, Vec<u8>)> = if need_models {
        let heroes = crate::heroes::Heroes::from_game(game)?;
        let mut paths: Vec<String> = heroes.list.iter().filter(|h| h.playable && !h.model.is_empty()).map(|h| format!("{}_c", h.model)).collect();
        paths.sort();
        paths.dedup();
        lint::par::map(&paths, |p| gf.read(p).map(|d| (p.clone(), d))).into_iter().flatten().collect()
    } else {
        Vec::new()
    };
    let mut calibrations: Vec<corpus::Calibration> = Vec::new();
    let mut attachments = std::collections::BTreeMap::new();
    let mut cloth_rows = Vec::new();
    let mut voice_count = 0usize;
    if want("attachments") {
        let attach: Vec<(String, Vec<String>)> = models
            .iter()
            .filter_map(|(p, d)| lint::deep::contract(d).map(|c| (p.clone(), c.attachments.into_iter().map(|(n, _)| n).collect())))
            .collect();
        let (a, census) = corpus::attachment_census(&attach);
        attachments = a;
        // M062's line: how far each attachment on a body bone sits off the body, in units of the hero's size
        let reach: Vec<(String, String, f64)> = models
            .iter()
            .filter_map(|(p, d)| lint::reach::read(d).ok().map(|r| (p, r)))
            .flat_map(|(p, r)| r.points.iter().filter(|x| !x.hero_frame).map(|x| (p.clone(), x.name.clone(), x.off_body() / r.size)).collect::<Vec<_>>())
            .collect();
        let reach = corpus::attachment_reach_calibration(&reach, rules::ATTACH_OFF_BODY_VALVE);
        calibrations.push(census);
        calibrations.push(reach);
    }
    if want("cloth") {
        let (rows, cloth) = corpus::cloth_census(&models);
        cloth_rows = rows;
        calibrations.push(cloth);
    }
    if want("voice") {
        let mut voices: Vec<&String> = baseline.files.keys().filter(|p| p.starts_with("sounds/vo/") && p.contains("/emote/") && p.ends_with(".vsnd_c")).collect();
        voices.sort();
        let durations: Vec<(String, f64)> = lint::par::map(&voices, |p| {
            let d = gf.read(p)?;
            let ctrl = resource::kv3_block(&d, b"CTRL")?.ok()?;
            lint::deep::vsnd_measure(&ctrl).0.map(|s| ((*p).clone(), s))
        })
        .into_iter()
        .flatten()
        .collect();
        voice_count = durations.len();
        calibrations.push(corpus::voice_calibration(&durations, lint::policy::FairPlay::default().sound_duration_ratio));
    }
    if want("mesh") {
        // M109 and M110: each hero measured whole (the census, about 8 s a hero), its fold and crossing line in its size
        let hint = crate::progress::start(&format!("measuring {} hero models for M109 and M110", models.len()));
        let vm = |p: &str| gf.read(&lint::deep::compiled(p)).and_then(|d| lint::mesh::mat_info(&d));
        let vt = |p: &str| gf.read(p).and_then(|d| lint::deep::tex_info(&d));
        let vf = |p: &str| gf.read(p);
        let env = lint::mesh::Env { material: &vm, texture: &vt, file: &vf };
        let (mut folds, mut crossings) = (Vec::new(), Vec::new());
        for (p, d) in &models {
            if let Ok(c) = lint::mesh::Census::build(d, &env) {
                let size = rules::model_size(&c);
                folds.push((p.clone(), rules::folds(&c, None).iter().map(|x| x.length).sum::<f64>() / size));
                crossings.push((p.clone(), rules::crossings(&c, None).iter().map(|x| x.length).sum::<f64>() / size));
            }
        }
        drop(hint);
        calibrations.push(corpus::line_calibration("M109", "visible fold line in units of the hero's size", &folds, rules::FOLD_RATE_VALVE));
        calibrations.push(corpus::line_calibration("M110", "visible crossing line in units of the hero's size", &crossings, rules::CROSS_RATE_VALVE));
    }
    if want("readable") {
        // M190: every compiled file the build ships, read through
        let mut compiled: Vec<&String> = baseline.files.keys().filter(|p| p.ends_with("_c")).collect();
        compiled.sort();
        let hint = crate::progress::start(&format!("reading {} compiled files through for M190", compiled.len()));
        let read: Vec<(bool, Option<(String, String)>, bool)> = lint::par::map(&compiled, |p| {
            let Some(data) = gf.read(p) else { return (false, None, false) };
            let (mut broken, mut unchecked) = (None, false);
            for issue in lint::integrity::issues(p, &data) {
                match issue {
                    resource::check::Issue::Broken(why) => broken = broken.or(Some(((*p).clone(), why))),
                    resource::check::Issue::Unchecked(_) => unchecked = true,
                }
            }
            (true, broken, unchecked)
        });
        drop(hint);
        let unreadable: Vec<(String, String)> = read.iter().filter_map(|r| r.1.clone()).collect();
        calibrations.push(corpus::readable_calibration(&unreadable, read.iter().filter(|r| r.2).count(), read.iter().filter(|r| r.0).count()));
    }
    if want("effects") {
        calibrations.extend(effects(&gf, baseline));
    }
    let c = Corpus { build: build.to_string(), calibrations, attachments, models: models.iter().map(|(p, _)| p.clone()).collect(), cloth: cloth_rows };
    if let Some(out) = out {
        if let Some(dir) = out.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let tmp = out.with_extension("tsv.partial");
        std::fs::write(&tmp, corpus::to_tsv(&c)).and_then(|_| std::fs::rename(&tmp, out)).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    say!("build {build}: {} hero models, {} emote voice lines read from the game", c.models.len(), voice_count);
    for k in &c.calibrations {
        say!("{} {}: fires on {} of {} of Valve's own (worst {:.2}{})", k.rule, k.measure, k.fires, k.of, k.worst, if k.worst_at.is_empty() { String::new() } else { format!(", {}", k.worst_at) });
        say!("     {}", k.reading);
    }
    match out {
        Some(out) => say!("-> {}", out.display()),
        None => say!("(partial run: corpus.tsv not overwritten; pass --out FILE to save)"),
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_only_validates_section_lists() {
        assert!(matches!(parse_only(None), Ok(None)));
        let set = parse_only(Some("cloth, VOICE , effects")).unwrap().unwrap();
        let got: Vec<&str> = set.iter().map(String::as_str).collect();
        assert_eq!(got, ["cloth", "effects", "voice"]);
        assert!(matches!(parse_only(Some("bogus")), Err(crate::Stop::Usage(_))));
        assert!(matches!(parse_only(Some(" , ")), Err(crate::Stop::Usage(_))));
    }
}
