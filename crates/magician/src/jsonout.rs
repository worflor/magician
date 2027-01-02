//! Hand-written JSON for the machine-readable outputs (`--json` on lint, drift, patchday, grade and release;
//! `lint --json-out`, `mesh --json-out`, `rules --json`), written with the one JSON writer (`grade::json`); the
//! shapes are fixed by the tests below. Every document a command prints with
//! `--json` starts with a `schema` string (`magician.<command>/<version>`).

use lint::allow::Applied;
use lint::{Finding, Severity, RULES};

pub use grade::json::{arr, num, s, Obj};

pub fn severity(v: Severity) -> &'static str {
    match v {
        Severity::Error => "error",
        Severity::Warn => "warn",
        Severity::Info => "info",
    }
}

fn path(p: &Option<String>) -> String {
    p.as_deref().map_or("null".to_string(), s)
}

const UNCHECKED_CODES: &[&str] = &["M091", "M100", "M144", "M191"];

fn allowable(code: &str) -> bool {
    !grade::rubric::NEVER_ALLOWABLE.contains(&code)
        && code != grade::rubric::UNCHECKED
        && code != "M021"
}

fn finding(f: &Finding, allowed: Option<&str>) -> String {
    let mut o = format!(
        "{{\"code\":{},\"name\":{},\"severity\":{},\"path\":{},\"message\":{},\"in_game\":{},\"allowed\":{}",
        s(f.code), s(f.name), s(severity(f.severity)), path(&f.path), s(&f.message), s(lint::rule(f.code).in_game), allowed.is_some()
    );
    if let Some(r) = allowed {
        o.push_str(&format!(",\"reason\":{}", s(r)));
    } else if f.severity != Severity::Info && allowable(f.code) {
        let line = lint::allow::format_line(f.code, f.path.as_deref(), "*", "<write reason>");
        o.push_str(&format!(",\"allow_line\":{}", s(&line)));
    }
    o.push('}');
    o
}

/// The whole lint run after allowances: kept and allowed findings in one list (each marked), the stale
/// allowances, unchecked rules, and the counts the text output ends with.
pub fn lint_run(r: &Applied, build: &str, vpk: &str, deep: bool) -> String {
    let errors = r.kept.iter().filter(|x| x.severity == Severity::Error).count();
    let warns = r.kept.iter().filter(|x| x.severity == Severity::Warn).count();
    let mut all: Vec<String> = r.kept.iter().map(|f| finding(f, None)).collect();
    all.extend(r.allowed.iter().map(|(f, why)| finding(f, Some(why))));
    let unchecked: Vec<String> = r
        .kept
        .iter()
        .filter(|f| UNCHECKED_CODES.contains(&f.code))
        .map(|f| format!("{{\"code\":{},\"path\":{},\"message\":{}}}", s(f.code), path(&f.path), s(&f.message)))
        .collect();
    let stale: Vec<String> = r
        .stale
        .iter()
        .map(|a| format!("{{\"line\":{},\"code\":{},\"path\":{},\"match\":{}}}", a.line, s(&a.code), s(&a.path), s(&a.needle)))
        .collect();
    format!(
        "{{\"schema\":\"magician.lint/1\",\"vpk\":{},\"build\":{},\"depth\":{},\"counts\":{{\"errors\":{errors},\"warnings\":{warns},\"notes\":{},\"allowed\":{},\"stale\":{}}},\"unchecked\":[{}],\"findings\":[{}],\"stale_allowances\":[{}]}}\n",
        s(vpk), s(build), s(if deep { "deep" } else { "light" }),
        r.kept.len() - errors - warns, r.allowed.len(), r.stale.len(), unchecked.join(","), all.join(","), stale.join(",")
    )
}

/// LOD table and census summary carried into `magician.mesh/1`.
pub struct MeshSummary<'a> {
    pub ours: &'a lint::mesh::census::Census,
    pub valve: Option<&'a lint::mesh::census::Census>,
    pub fp: &'a lint::policy::FairPlay,
}

/// `magician mesh`: verdict, LOD table and stats, the fair-play silhouettes against Valve's model (the numbers the
/// report prints and M124 judges; empty when there is no Valve model to compare with) and every finding. `findings`
/// are (code, message) in the order printed.
pub fn mesh_run(model: &str, vpk: &str, verdict: &str, silhouettes: &[lint::mesh::views::ViewCompare], angled: &[lint::mesh::views::ViewCompare], findings: &[(&'static str, String)], summary: Option<MeshSummary<'_>>) -> String {
    let views = |list: &[lint::mesh::views::ViewCompare]| list
        .iter()
        .map(|c| {
            Obj::new()
                .str("view", c.view)
                .num("percent_of_valve", 100.0 * c.ratio())
                .num("iou", c.iou)
                .int("ours_px", c.ours as i64)
                .int("valve_px", c.valve as i64)
                .int("added_px", c.added as i64)
                .int("lost_px", c.lost as i64)
                .build()
        })
        .collect::<Vec<_>>()
        .join(",");
    let items: Vec<String> = findings
        .iter()
        .map(|(c, m)| {
            let r = lint::rule(c);
            format!("{{\"code\":{},\"name\":{},\"severity\":{},\"message\":{},\"in_game\":{}}}", s(c), s(r.name), s(severity(r.severity)), s(m), s(r.in_game))
        })
        .collect();
    let (lods_json, stats_json) = match summary {
        Some(ms) => {
            let (o, v, fp) = (ms.ours, ms.valve, ms.fp);
            let lods = arr(o.lods.iter().enumerate().map(|(k, l)| {
                let mut obj = Obj::new()
                    .int("lod", k as i64)
                    .int("tris", l.tris as i64)
                    .int("verts", l.verts as i64)
                    .int("draws", l.draws as i64);
                if let Some(vl) = v.and_then(|x| x.lods.get(k)) {
                    obj = obj.int("valve_tris", vl.tris as i64).int("valve_verts", vl.verts as i64).int("valve_draws", vl.draws as i64);
                }
                obj.build()
            }));
            let e = &o.envelope;
            let env_json = (e.area > 0.0).then(|| {
                let mut eo = Obj::new()
                    .num("area", e.area)
                    .num("beyond_2_pct", 100.0 * e.beyond(2.0) / e.area)
                    .num("beyond_warn_pct", 100.0 * e.beyond(fp.hitbox_warn_units) / e.area)
                    .num("warn_units", fp.hitbox_warn_units)
                    .num("beyond_taste_pct", 100.0 * e.beyond(fp.hitbox_taste_units) / e.area)
                    .num("taste_units", fp.hitbox_taste_units)
                    .num("p999", e.p999);
                if let Some(ve) = v.map(|x| &x.envelope).filter(|x| x.area > 0.0) {
                    eo = eo.num("valve_beyond_warn_pct", 100.0 * ve.beyond(fp.hitbox_warn_units) / ve.area).num("valve_p999", ve.p999);
                }
                eo.build()
            });
            let sym_json = o.symmetry.as_ref().map(|sy| {
                let mut so = Obj::new().str("axis", &sy.axis.to_string()).num("mean_error", sy.mean_error).num("max_error", sy.max_error);
                if let Some(vs) = v.and_then(|x| x.symmetry.as_ref()) {
                    so = so.num("valve_mean_error", vs.mean_error).num("valve_max_error", vs.max_error);
                }
                so.build()
            });
            let mut so = Obj::new()
                .int("bones", o.model.skeleton.names.len() as i64)
                .int("shells", o.shells.len() as i64)
                .int("textures", o.textures.len() as i64)
                .int("texture_bytes", o.texture_bytes as i64)
                .int("shape_families", o.families.len() as i64)
                .raw("envelope", env_json.unwrap_or_else(|| "null".into()))
                .raw("symmetry", sym_json.unwrap_or_else(|| "null".into()));
            if let Some(vc) = v {
                so = so
                    .int("valve_bones", vc.model.skeleton.names.len() as i64)
                    .int("valve_shells", vc.shells.len() as i64)
                    .int("valve_textures", vc.textures.len() as i64)
                    .int("valve_texture_bytes", vc.texture_bytes as i64);
            }
            (lods, so.build())
        }
        None => ("[]".into(), "null".into()),
    };
    format!(
        "{{\"schema\":\"magician.mesh/1\",\"model\":{},\"vpk\":{},\"verdict\":{},\"lods\":{lods_json},\"stats\":{stats_json},\"silhouettes\":[{}],\"angled\":[{}],\"findings\":[{}]}}\n",
        s(model), s(vpk), s(verdict), views(silhouettes), views(angled), items.join(",")
    )
}

/// One pak's drift between two eras (`drift --json`, and each pak of `patchday --json`).
pub fn drift(vpk: &str, files: usize, d: &crate::patchday::Drift, from: &str, to: &str) -> String {
    let deps: Vec<&String> = d.deps.iter().collect();
    Obj::new()
        .str("vpk", vpk)
        .int("files", files as i64)
        .str("state", d.state())
        .str("verdict", &d.verdict(from, to))
        .strs("changed", &d.changed)
        .strs("removed", &d.removed)
        .strs("broken", &crate::patchday::group_broken(&d.broken))
        .strs("deps_changed", &deps)
        .raw("dependency_consumers", arr(d.consumers.iter().map(|(p, consumers)| {
            Obj::new().str("path", p).strs("consumers", &consumers.iter().collect::<Vec<_>>()).str("action", "review").build()
        })))
        .strs("rig_deps_changed", &d.rig_deps())
        .strs("bones_lost", &d.skeleton)
        .strs("params_lost", &d.params)
        .strs("shader_inputs_lost", &d.shader_inputs)
        .bool("contract_checked", d.contract_checked)
        .strs("contract", &d.contract)
        .int("contract_own", d.contract_own as i64)
        .build()
}

#[cfg(test)]
pub fn rules() -> String {
    rules_with_record(|_| true, None)
}

/// Each rule's record on one build, as `rules` prints it: Valve's own content it fires on (`magician corpus`), and
/// what the game said of its findings in witnessed passes (`magician witness`).
pub struct RuleRecord<'a> {
    pub build: &'a str,
    pub corpus: &'a [(String, usize, usize, String)],
    pub witness: &'a std::collections::BTreeMap<String, [usize; 4]>,
}

/// The catalogue as `magician.rules/1`, the rules `keep` takes by code. `fair_play` says the rule is judged on the
/// fair-play axis rather than as a break (M062 for its hitboxes only, and M144, the check that could not run). With a
/// record, `build` and per rule `corpus` (each calibration: fires, of, reading) and `witness`
/// (confirmed, contradicted, not reached, a frame's or the files'), `[]` and `null` where the build has none.
pub fn rules_with_record(keep: impl Fn(&str) -> bool, record: Option<&RuleRecord>) -> String {
    let items: Vec<String> = RULES
        .iter()
        .filter(|r| keep(r.code))
        .map(|r| {
            let fair = grade::rubric::FAIR_PLAY_RULES.contains(&r.code) || r.code == grade::rubric::UNCHECKED;
            let mut o = Obj::new().str("code", r.code).str("name", r.name).str("severity", severity(r.severity)).bool("fair_play", fair).str("in_game", r.in_game);
            if let Some(rec) = record {
                let corpus = arr(rec.corpus.iter().filter(|c| c.0 == r.code).map(|(_, fires, of, reading)| Obj::new().int("fires", *fires as i64).int("of", *of as i64).str("reading", reading).build()));
                let witness = rec.witness.get(r.code).map(|[c, x, n, f]| Obj::new().int("confirmed", *c as i64).int("contradicted", *x as i64).int("not_reached", *n as i64).int("frame_or_files", *f as i64).build());
                o = o.raw("corpus", corpus).raw("witness", witness.unwrap_or_else(|| "null".into()));
            }
            o.build()
        })
        .collect();
    let build = record.map(|r| format!(",\"build\":{}", s(r.build))).unwrap_or_default();
    format!("{{\"schema\":\"magician.rules/1\"{build},\"rules\":[{}]}}\n", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_shape() {
        let j = rules();
        assert!(j.starts_with("{\"schema\":\"magician.rules/1\",\"rules\":[{\"code\":\"M001\",\"name\":\"path-case\",\"severity\":\"error\""));
        assert!(j.trim_end().ends_with("}]}"));
        assert!(j.contains("\"code\":\"M124\",\"name\":\"silhouette-fair-play\",\"severity\":\"error\",\"fair_play\":true,") && j.contains("\"code\":\"M144\",\"name\":\"fair-play-unchecked\",\"severity\":\"warn\",\"fair_play\":true,"), "{j}");
        assert!(j.contains("\"code\":\"M030\",\"name\":\"dangling-ref\",\"severity\":\"error\",\"fair_play\":false,"), "{j}");
    }

    #[test]
    fn lint_shape() {
        let f = Finding { code: "M011", name: "loose-media", severity: Severity::Warn, path: Some("a/b.png".into()), message: "say \"hi\"".into() };
        let locked = Finding { code: "M021", name: "not-a-resource", severity: Severity::Error, path: Some("x.vtex_c".into()), message: "bad".into() };
        let unchk = Finding { code: "M144", name: "fair-play-unchecked", severity: Severity::Warn, path: Some("m.vmdl_c".into()), message: "unread".into() };
        let g = Finding { code: "M001", name: "path-case", severity: Severity::Error, path: None, message: "x".into() };
        let r = Applied { kept: vec![f, locked, unchk], allowed: vec![(g, "known and accepted".into())], stale: vec![] };
        let j = lint_run(&r, "6864", "p.vpk", true);
        assert!(j.starts_with("{\"schema\":\"magician.lint/1\",\"vpk\":\"p.vpk\""), "{j}");
        assert!(j.contains("\"depth\":\"deep\""));
        assert!(j.contains("\"counts\":{\"errors\":1,\"warnings\":2,\"notes\":0,\"allowed\":1,\"stale\":0}"), "{j}");
        assert!(j.contains("\"unchecked\":[{\"code\":\"M144\",\"path\":\"m.vmdl_c\",\"message\":\"unread\"}]"), "{j}");
        assert!(j.contains("\"message\":\"say \\\"hi\\\"\",\"in_game\":"), "{j}");
        assert!(j.contains("\"allow_line\":\"M011\\ta/b.png\\t*\\t<write reason>\""), "{j}");
        assert!(!j.contains("\"allow_line\":\"M021"), "M021 is never allowable: {j}");
        assert!(!j.contains("\"allow_line\":\"M144"), "M144 is never allowable: {j}");
        assert!(j.contains("\"allowed\":true,\"reason\":\"known and accepted\"}"));
    }

    #[test]
    fn drift_shape() {
        let mut d = crate::patchday::Drift::default();
        d.changed.push("a.vnmclip_c".into());
        let j = drift("pak10_dir.vpk", 3, &d, "6861", "6864");
        assert!(j.starts_with("{\"vpk\":\"pak10_dir.vpk\",\"files\":3,\"state\":\"re-prove\",\"verdict\":\"review on 6864"), "{j}");
        assert!(j.contains("\"changed\":[\"a.vnmclip_c\"]") && j.contains("\"contract_checked\":false"), "{j}");
    }

    #[test]
    fn mesh_shape() {
        let j = mesh_run("m.vmdl_c", "p.vpk", "PASS", &[], &[], &[], None);
        assert_eq!(j, "{\"schema\":\"magician.mesh/1\",\"model\":\"m.vmdl_c\",\"vpk\":\"p.vpk\",\"verdict\":\"PASS\",\"lods\":[],\"stats\":null,\"silhouettes\":[],\"angled\":[],\"findings\":[]}\n");
        let mut ours = lint::mesh::census::Census::default();
        ours.lods.push(lint::mesh::census::LodStats { tris: 100, verts: 60, draws: 2, ..Default::default() });
        ours.model.skeleton.names = vec!["root".into(), "head".into()];
        ours.envelope = lint::mesh::census::Envelope { area: 10.0, ..Default::default() };
        // the silhouette the report prints (and M124 judges) is in the file too
        let front = lint::mesh::views::ViewCompare { view: "front", ours: 930, valve: 1000, iou: 0.9, added: 10, lost: 80 };
        let angle = lint::mesh::views::ViewCompare { view: "left-high", ours: 90, valve: 100, iou: 0.9, added: 0, lost: 10 };
        let j = mesh_run("m.vmdl_c", "p.vpk", "FAIL", &[front], &[angle], &[], Some(MeshSummary { ours: &ours, valve: None, fp: &lint::policy::DEFAULT }));
        assert!(j.contains("\"lods\":[{\"lod\":0,\"tris\":100,\"verts\":60,\"draws\":2}]"), "{j}");
        assert!(j.contains("\"bones\":2,\"shells\":0,\"textures\":0,\"texture_bytes\":0,\"shape_families\":0"), "{j}");
        assert!(j.contains("\"angled\":[{\"view\":\"left-high\",\"percent_of_valve\":90,"), "{j}");
        assert!(j.contains("\"silhouettes\":[{\"view\":\"front\",\"percent_of_valve\":93,\"iou\":0.9,\"ours_px\":930,\"valve_px\":1000,\"added_px\":10,\"lost_px\":80}]"), "{j}");
    }
}
