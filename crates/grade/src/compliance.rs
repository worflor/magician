//! Compliance: is the mod fair to play with? Three states, read from the lint run and the allowances.
//!
//! - **pass** (`ranked-safe`): every fair-play check the mod's files call for ran, and nothing is unresolved;
//! - **fail** (`freeform`): at least one measurement past a fair-play limit; the skin took liberties with how the hero
//!   reads, which informs and never rates it lower;
//! - **unknown** (`fair play not checked`): a check that should have run could not (a light lint over a model, or M144: a file or
//!   Valve's original that did not decode), or the mod ships a kind of file no fair-play rule reads (`files::Reads::Unread`:
//!   a config, a script, game data). Unknown never becomes pass.
//!
//! Each fair-play rule is one of three kinds (`rubric.rs` defaults, moved by a policy): never allowable (a finding
//! fails fair play whatever an allowance says), advisory (reported, never a violation), or bounded (needs an
//! allowance with a reason, and the allowance holds only within the rule's limit, which the record lists beside the
//! measured value). A violation never changes the description: what a mod makes its own and whether it is fair are
//! separate.

use crate::files::{self, Kind, Reads, Shipped};
use crate::policy::Policy;
use crate::rubric::{is_compliance, is_fair_play, UNCHECKED};
use lint::allow::{apply, Allowance};
use lint::report::Depth;
use lint::{Finding, Severity};

/// The severity a finding is reported at under the policy. Fair play is lenient unless enforced: by default every
/// fair-play finding and every M144 is at most a warning, so lint, build and install never stop on one alone (the
/// grade still reads them, and its label still says freeform or fair play not checked). With `fair_play.enforce = true` every one that can
/// fail fair play or leave it unknown (all but the advisory rules) is an error. Anything else keeps its rule's own
/// severity: a broken reference is an error whatever the policy says.
pub fn severity(code: &str, message: &str, own: Severity, p: &Policy) -> Severity {
    if !is_compliance(code, message) {
        own
    } else if !p.enforce {
        own.min(Severity::Warn)
    } else if p.compliance.advisory.iter().any(|a| a == code) {
        own
    } else {
        Severity::Error
    }
}

/// `severity` over a lint run, in place: what `lint`, `build`, `release`, `install` and `grade` act on.
pub fn set_severities(findings: &mut [Finding], p: &Policy) {
    for f in findings.iter_mut() {
        f.severity = severity(f.code, &f.message, f.severity, p);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pass,
    Fail,
    Unknown,
}

impl State {
    pub fn id(self) -> &'static str {
        match self {
            State::Pass => "pass",
            State::Fail => "fail",
            State::Unknown => "unknown",
        }
    }
    /// The words a reader sees: `ranked-safe`, `freeform` or `fair play not checked`. `id` stays the machine value.
    pub fn name(self) -> &'static str {
        match self {
            State::Pass => "ranked-safe",
            State::Fail => "freeform",
            State::Unknown => "fair play not checked",
        }
    }
    /// The label's mark: `ranked-safe`, `freeform` or `fair play not checked`. Every graded skin carries one, so a
    /// player who cares reads it from the label either way.
    pub fn mark(self) -> Option<&'static str> {
        match self {
            State::Pass => Some("ranked-safe"),
            State::Fail => Some("freeform"),
            State::Unknown => Some("fair play not checked"),
        }
    }
}

/// What the mod ships that fair play has rules for, and every kind of file in it, so a verdict can name the ones no
/// rule reads. Models, particles, sounds, sound stacks and game data count where they replace Valve's; `materials` and
/// `effects` are any at all, since one of the mod's own can be seen through walls as well as one of Valve's.
#[derive(Debug, Clone, Default)]
pub struct Applicable {
    pub models: bool,
    pub particles: bool,
    pub sounds: bool,
    pub materials: bool,
    pub effects: bool,
    pub stacks: bool,
    pub data: bool,
    pub ships: Vec<Shipped>,
    /// Files under a name the game never looks up (`lash.VMDL_C`, `./lash.vmdl_c`): no rule compared them with Valve's.
    pub misnamed: Vec<String>,
}

impl Applicable {
    /// From the paths a mod ships (less the ones byte-identical to Valve's) and whether Valve has a file at a path.
    pub fn of<'a>(paths: impl IntoIterator<Item = &'a str> + Clone, valves: impl Fn(&str) -> bool) -> Applicable {
        let is = |p: &str, ext: &str| p.to_ascii_lowercase().ends_with(ext);
        let replaced = |ext: &str| paths.clone().into_iter().any(|p| is(p, ext) && valves(p));
        let ships = files::shipped(paths.clone(), &valves);
        let any = |kind: Kind| ships.iter().any(|s| s.kind == kind);
        let effects = paths.clone().into_iter().any(|p| is(p, ".vpcf_c"));
        let named: std::collections::BTreeSet<&str> = paths.clone().into_iter().collect();
        // beside one of the right name the game reads that, and the rules did
        let misnamed = named.iter().filter(|p| Kind::of(&files::as_looked_up(p)).reads() == Reads::Judged).filter(|p| { let l = files::as_looked_up(p); l != **p && !named.contains(l.as_str()) }).map(|p| p.to_string()).collect();
        Applicable {
            models: replaced(".vmdl_c"),
            particles: replaced(".vpcf_c"),
            sounds: replaced(".vsndevts_c") || replaced(".vsnd_c"),
            materials: paths.clone().into_iter().any(|p| is(p, ".vmat_c")),
            effects,
            stacks: any(Kind::Stacks),
            data: lint::DATA_EXTS.iter().any(|e| replaced(&format!(".{e}"))),
            ships,
            misnamed,
        }
    }

    /// The fair-play rules these files call for, and which of them only a deep lint runs.
    fn rules(&self) -> Vec<(&'static str, bool)> {
        let mut out = Vec::new();
        if self.models {
            out.extend([("M062", false), ("M124", true), ("M183", true), ("M129", true), ("M130", true), ("M131", false), ("M140", true), ("M152", false)]);
        }
        if self.particles {
            out.extend([("M081", false), ("M082", false), ("M174", false)]);
        }
        if self.effects {
            out.push(("M176", false));
        }
        if self.stacks {
            out.push(("M180", false));
        }
        if self.sounds {
            out.extend([("M063", false), ("M182", false)]);
        }
        if self.materials {
            out.push(("M175", false));
        }
        if self.data {
            out.push(("M177", false));
        }
        out.sort();
        out
    }
}

/// What a finding measured, the limit it was judged against, and the policy key that holds the limit. The name says
/// which way is past it: a `..._share_of_valves` or `..._length` falls under its limit, everything else goes over.
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    pub name: &'static str,
    pub value: f64,
    pub limit: f64,
    pub key: &'static str,
}

impl Measure {
    /// `silhouette_share_of_valves 0.931, limit 0.97`.
    pub fn says(&self) -> String {
        format!("{} {}, limit {}", self.name, crate::json::num(self.value), crate::json::num(self.limit))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub rule: &'static str,
    pub path: Option<String>,
    pub message: String,
    /// The allowance's reason, when one accepted the finding.
    pub reason: Option<String>,
    pub measures: Vec<Measure>,
    /// Why a violation is one (no allowance, never allowable, over the limit).
    pub why: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unknown {
    pub rules: Vec<String>,
    pub path: Option<String>,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FairPlay {
    pub state: State,
    pub checks_run: Vec<&'static str>,
    pub unknown: Vec<Unknown>,
    pub violations: Vec<Item>,
    pub allowances: Vec<Item>,
    pub advisories: Vec<Item>,
    /// Kinds the mod ships that no fair-play rule reads: fair play is unknown while there is one.
    pub not_examined: Vec<Shipped>,
    /// Kinds of that sort the policy takes without a check (`fair_play.unchecked`).
    pub taken_unchecked: Vec<Shipped>,
    /// Kinds that are how the mod looks, moves or reads, which no fair-play rule has a say on.
    pub cosmetic: Vec<Shipped>,
}

/// The rule codes an M144 message says did not run: the list in its last parentheses.
fn unchecked_rules(message: &str) -> Vec<String> {
    let inner = message.rsplit('(').next().and_then(|t| t.split(')').next()).unwrap_or("");
    inner.split(',').map(str::trim).filter(|c| c.len() == 4 && c.starts_with('M') && c[1..].bytes().all(|b| b.is_ascii_digit())).map(String::from).collect()
}

/// What a bounded rule's finding measured, against how far an allowance may go. `None`: the measure could not be read.
fn measures(code: &str, message: &str, p: &Policy) -> Option<Vec<Measure>> {
    match code {
        "M140" => {
            let (worst, share) = lint::mesh::rules::envelope_measures(message)?;
            let (lw, ls) = p.m140_limits();
            Some(vec![
                Measure { name: "worst_units", value: worst, limit: lw, key: "compliance.m140_max_worst_units" },
                Measure { name: "visible_share", value: share, limit: ls, key: "compliance.m140_max_visible_share" },
            ])
        }
        "M130" => Some(vec![Measure { name: "wide_share", value: lint::mesh::rules::wide_measure(message)?, limit: p.compliance.m130_max_share, key: "compliance.m130_max_share" }]),
        _ => Some(vec![]),
    }
}

/// The number after `mark` in `message`, and the one before it.
fn after(message: &str, mark: &str) -> Option<f64> {
    let t = message.split(mark).nth(1)?.trim_start();
    let end = t.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(t.len());
    t[..end].trim_end_matches('.').parse().ok()
}
fn before(message: &str, mark: &str) -> Option<f64> {
    message.split(mark).next()?.rsplit([' ', '(']).next()?.parse().ok()
}

/// What any fair-play finding measured and the limit it was judged against: why a mod is past the line, in numbers.
/// Empty where the finding is not a measurement (a hitbox gone, an event removed). Read back from the message, which is
/// the one thing a lint run keeps of a finding; `every_measured_finding_says_its_value_and_its_limit` holds the two together.
pub fn measured(code: &str, message: &str, p: &Policy) -> Vec<Measure> {
    let f = &p.fair_play;
    let one = |name, value: Option<f64>, limit, key| value.map(|value| Measure { name, value: (value * 1e4).round() / 1e4, limit, key }).into_iter().collect::<Vec<_>>();
    let times = |a: Option<f64>, b: Option<f64>| a.zip(b).filter(|(_, b)| *b != 0.0).map(|(a, b)| a / b);
    let valves = after(message, "Valve's ");
    let cue_measures = |clause: &str| {
        let valves = after(clause, "Valve's ");
        let left = ["% of Valve's picture is left", "% of the picture Valve's does", "% of Valve's"].iter().find_map(|m| clause.contains(m).then(|| before(clause, m)).flatten());
        let short = |name, mark: &str, limit, key| one(name, times(after(clause, mark), valves), limit, key);
        if left.is_some() {
            one("picture_share_of_valves", left.map(|x| x / 100.0), f.cue_picture_ratio, "fair_play.cue_picture_ratio")
        } else if clause.starts_with("the picture is ") {
            one("picture_share_of_valves", times(after(clause, "the picture is "), valves), f.cue_picture_ratio, "fair_play.cue_picture_ratio")
        } else if clause.starts_with("it reaches ") {
            short("reach_share_of_valves", "it reaches ", f.cue_size_ratio, "fair_play.cue_size_ratio")
        } else if clause.starts_with("its renderers hold it to ") {
            short("screen_share_of_valves", "hold it to ", f.cue_size_ratio, "fair_play.cue_size_ratio")
        } else if clause.starts_with("it is gone after ") {
            short("time_share_of_valves", "it is gone after ", f.cue_time_ratio, "fair_play.cue_time_ratio")
        } else if clause.starts_with("it is seen ") {
            one("seconds_later", after(clause, "it is seen ").zip(valves).map(|(a, b)| a - b), f.cue_late_seconds, "fair_play.cue_late_seconds")
        } else if clause.starts_with("it is not drawn past ") {
            short("distance_share_of_valves", "it is not drawn past ", f.cue_distance_ratio, "fair_play.cue_distance_ratio")
        } else {
            Vec::new()
        }
    };
    match code {
        "M124" | "M183" => one("silhouette_share_of_valves", before(message, "% of Valve's").map(|x| x / 100.0), f.silhouette_min, "fair_play.silhouette_min"),
        "M129" => {
            let Some((worst, share)) = lint::mesh::rules::envelope_measures(message) else { return Vec::new() };
            let mut v = one("worst_units", Some(worst), f.hitbox_egregious_units, "fair_play.hitbox_egregious_units");
            v.extend(one("visible_share", Some(share), f.hitbox_egregious_share, "fair_play.hitbox_egregious_share"));
            v
        }
        "M063" if message.contains(": volume ") => one("db_quieter", valves.zip(after(message, ": volume ")).map(|(v, o)| v - o), f.sound_volume_slack_db, "fair_play.sound_volume_slack_db"),
        "M063" if message.contains(": its sounds play ") => one("db_under_valves_peak", before(message, " dB quieter"), f.sound_peak_slack_db, "fair_play.sound_peak_slack_db"),
        "M063" if message.starts_with("the loudest tenth ") => one("db_under_valves_peak", before(message, " dB against Valve's").map(|x| -x), f.sound_peak_slack_db, "fair_play.sound_peak_slack_db"),
        "M063" if message.contains(": heard up to ") => one("seconds_later", after(message, ": heard up to ").zip(valves).map(|(a, b)| a - b), f.sound_late_seconds, "fair_play.sound_late_seconds"),
        "M063" if message.contains(" dB quieter") => one("db_quieter", before(message, " dB quieter"), f.sound_volume_slack_db, "fair_play.sound_volume_slack_db"),
        "M063" if message.contains(" s long, ") => one("share_of_valves_length", times(before(message, " s long, "), valves), f.sound_duration_ratio, "fair_play.sound_duration_ratio"),
        "M063" if message.starts_with("envelope peak ") => one("db_under_valves_peak", after(message, "envelope peak ").map(|x| -x), f.sound_peak_slack_db, "fair_play.sound_peak_slack_db"),
        "M081" if message.starts_with("colour x alpha") => one("times_valves_glow", times(after(message, "overbright "), valves), f.particle_energy_ratio, "fair_play.particle_energy_ratio"),
        "M081" if message.starts_with("largest sprite") => one("times_valves_radius", times(after(message, "sprite radius "), valves), f.particle_radius_ratio, "fair_play.particle_radius_ratio"),
        "M182" if message.contains("to an ear it is ") => one("db_louder_to_ear", after(message, "to an ear it is "), f.sound_ear_db, "fair_play.sound_ear_db"),
        "M182" if message.contains("it is heard ") => one("db_louder", after(message, "it is heard "), f.sound_louder_db, "fair_play.sound_louder_db"),
        // a floor is a level, below nothing: how far over Valve's is a difference, not a share
        "M182" if message.contains("it carries further") && (message.contains("_floor ") && valves.is_some_and(|v| v <= 0.0)) => one("db_louder", before(message, ", Valve's ").zip(valves).map(|(a, b)| a - b), f.sound_louder_db, "fair_play.sound_louder_db"),
        "M182" if message.contains("it carries further") => one("times_as_far", times(before(message, ", Valve's "), valves.or(Some(0.0))), f.sound_reach_ratio, "fair_play.sound_reach_ratio"),
        "M082" if message.contains(" lumens, ") => one("times_valves_lumens", times(before(message, " lumens, "), valves), f.light_lumens_ratio, "fair_play.light_lumens_ratio"),
        "M082" if message.contains(" intensity, ") => one("times_valves_intensity", times(before(message, " intensity, "), valves), f.light_lumens_ratio, "fair_play.light_lumens_ratio"),
        "M082" if message.contains("x the luminous output") => one("times_valves_light", before(message, "x the luminous output"), f.light_output_ratio, "fair_play.light_output_ratio"),
        "M082" if message.contains(": range ") => one("times_valves_range", times(after(message, ": range "), valves), f.light_range_ratio, "fair_play.light_range_ratio"),
        // an effect can fall short in several ways at once, one clause for each
        "M174" => message.split("; ").flat_map(cue_measures).collect(),
        "M130" => one("wide_share", lint::mesh::rules::wide_measure(message), f.hitbox_warn_share, "fair_play.hitbox_warn_share"),
        "M140" => one("worst_units", lint::mesh::rules::envelope_measures(message).map(|(worst, _)| worst), f.hitbox_taste_units, "fair_play.hitbox_taste_units"),
        _ => Vec::new(),
    }
}

/// Fair play for a lint run: every finding before allowances, the allowances, the depth the run had, and what the mod
/// ships. Allowances on rules that are not fair play are applied by `lintfacts`, not here.
pub fn judge(findings: &[Finding], allowances: &[Allowance], depth: Depth, applicable: Applicable, p: &Policy) -> FairPlay {
    let mut unknown: Vec<Unknown> = Vec::new();
    let deep = matches!(depth, Depth::Deep);
    let wanted = applicable.rules();
    let deep_only: Vec<String> = wanted.iter().filter(|(_, d)| *d).map(|(c, _)| c.to_string()).collect();
    if !deep && !deep_only.is_empty() {
        unknown.push(Unknown { rules: deep_only, path: None, why: "the lint ran light, so the mesh family's fair-play rules did not run (grade without --light)".into() });
    }
    for f in findings.iter().filter(|f| f.code == UNCHECKED) {
        unknown.push(Unknown { rules: unchecked_rules(&f.message), path: f.path.clone(), why: f.message.clone() });
    }
    let of = |r: Reads| applicable.ships.iter().filter(move |s| s.kind.reads() == r).cloned();
    let taken = |s: &Shipped| p.unchecked.iter().any(|k| Kind::parse(k) == Some(s.kind));
    let (taken_unchecked, not_examined): (Vec<Shipped>, Vec<Shipped>) = of(Reads::Unread).partition(taken);
    for s in &not_examined {
        unknown.push(Unknown { rules: Vec::new(), path: Some(s.example.clone()), why: format!("{}: no fair-play rule reads this kind of file, so a person has to look", s.says()) });
    }
    if let Some(first) = applicable.misnamed.first() {
        let more = applicable.misnamed.len() - 1;
        unknown.push(Unknown { rules: Vec::new(), path: Some(first.clone()), why: format!("{first}{}: the game looks files up in lowercase and by their plain path, so it never reads this one, and it wasn't compared with Valve's (M001)", if more > 0 { format!(" and {more} more") } else { String::new() }) });
    }
    let not_run: Vec<&String> = unknown.iter().flat_map(|u| u.rules.iter()).collect();
    let checks_run: Vec<&'static str> = wanted.iter().map(|(c, _)| *c).filter(|c| !not_run.iter().any(|n| n.as_str() == *c)).collect();

    let fair: Vec<Finding> = findings.iter().filter(|f| is_fair_play(f.code, &f.message)).cloned().collect();
    let applied = apply(fair, allowances, deep, None);
    let never = |c: &str| p.compliance.never.iter().any(|x| x == c);
    let advisory = |c: &str| p.compliance.advisory.iter().any(|x| x == c);
    let item = |f: &Finding, reason: Option<String>, measures: Vec<Measure>, why: &str| Item {
        rule: f.code,
        path: f.path.clone(),
        message: f.message.clone(),
        reason,
        measures,
        why: why.to_string(),
    };
    let (mut violations, mut allowed, mut advisories) = (Vec::new(), Vec::new(), Vec::new());
    for f in &applied.kept {
        if advisory(f.code) {
            advisories.push(item(f, None, measured(f.code, &f.message, p), "advisory"));
        } else if never(f.code) {
            violations.push(item(f, None, measured(f.code, &f.message, p), "never allowable"));
        } else {
            violations.push(item(f, None, measured(f.code, &f.message, p), "needs an allowance with a written reason"));
        }
    }
    for (f, reason) in &applied.allowed {
        if advisory(f.code) {
            advisories.push(item(f, Some(reason.clone()), measured(f.code, &f.message, p), "advisory"));
        } else if never(f.code) {
            violations.push(item(f, Some(reason.clone()), measured(f.code, &f.message, p), "never allowable: an allowance does not waive it"));
        } else {
            match measures(f.code, &f.message, p) {
                Some(m) if m.is_empty() => allowed.push(item(f, Some(reason.clone()), m, "allowed with a written reason; this rule has no limit of its own")),
                Some(m) if m.iter().all(|x| x.value <= x.limit + 1e-12) => allowed.push(item(f, Some(reason.clone()), m, "within the allowance limit")),
                Some(m) => {
                    let over: Vec<String> = m.iter().filter(|x| x.value > x.limit + 1e-12).map(|x| format!("{} {} over the limit {}", x.name, crate::json::num(x.value), crate::json::num(x.limit))).collect();
                    violations.push(item(f, Some(reason.clone()), m, &format!("allowed, but {}", over.join(" and "))));
                }
                None => violations.push(item(f, Some(reason.clone()), vec![], "allowed, but its measure could not be read, so the limit cannot be checked")),
            }
        }
    }
    // One order whatever order the lint listed them in: by rule, then path, then message.
    for list in [&mut violations, &mut allowed, &mut advisories] {
        list.sort_by(|a: &Item, b: &Item| (a.rule, &a.path, &a.message).cmp(&(b.rule, &b.path, &b.message)));
    }
    let state = if !violations.is_empty() {
        State::Fail
    } else if !unknown.is_empty() {
        State::Unknown
    } else {
        State::Pass
    };
    FairPlay { state, checks_run, unknown, violations, allowances: allowed, advisories, not_examined, taken_unchecked, cosmetic: of(Reads::Cosmetic).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "models/heroes_wip/lash/lash.vmdl_c";

    fn f(code: &str, path: &str, message: &str) -> Finding {
        let r = lint::rule(code);
        Finding { code: r.code, name: r.name, severity: r.severity, path: Some(path.into()), message: message.into() }
    }

    #[test]
    fn fair_play_is_a_warning_unless_enforced_and_nothing_else_moves() {
        let lenient = Policy::default();
        let strict = crate::policy::parse("[fair_play]\nenforce = true\n", "strict.toml").unwrap();
        let sev = |code: &str, message: &str, p: &Policy| {
            let mut run = vec![f(code, MODEL, message)];
            set_severities(&mut run, p);
            run[0].severity
        };
        use Severity::{Error, Warn};
        for (code, message, lenient_is, strict_is) in [
            ("M129", "a bit much", Warn, Error),
            ("M124", "front view", Warn, Error),
            ("M063", "volume -4", Warn, Error),
            ("M062", "hitbox head_0 is gone", Warn, Error),
            ("M140", "past the taste line", Warn, Error),
            ("M144", "did not decode (M063)", Warn, Error),
            ("M081", "brighter", Warn, Warn),     // advisory: never a violation, so never an error
            ("M062", "bone 'head' is gone", Error, Error), // a lost bone is the mod not working, not fair play
            ("M030", "needs 'x'", Error, Error),
        ] {
            assert_eq!((sev(code, message, &lenient), sev(code, message, &strict)), (lenient_is, strict_is), "{code} {message}");
        }
        // a policy that moves a rule out of the advisory list makes it an error when enforced
        let m081 = crate::policy::parse("[fair_play]\nenforce = true\n[compliance]\nadvisory = [\"M130\"]\n", "p").unwrap();
        assert_eq!(sev("M081", "brighter", &m081), Error);
    }

    /// An M140 message as the lint writes it, for a worst point and visible share.
    fn m140(worst: f64, share: f64) -> Finding {
        let pct = format!("{:.2}", 100.0 * share);
        let msg = format!("106.0 u2 of visible surface ({}% of it) lies more than 10 units beyond every hitbox capsule; worst point {worst:.2} u beyond leg_upper_capsule_R at (-22, -1, 43), under the 18 u / 3.5% line: tasteful overflow needs a written reason", pct.trim_end_matches('0'));
        f("M140", MODEL, &msg)
    }

    fn allow(text: &str) -> Vec<Allowance> {
        lint::allow::parse(text).unwrap()
    }

    const MODELS: Applicable = Applicable { models: true, particles: false, sounds: false, materials: false, effects: false, stacks: false, data: false, ships: Vec::new(), misnamed: Vec::new() };

    #[test]
    fn nothing_found_on_a_deep_run_is_a_pass_naming_the_checks_that_ran() {
        let r = judge(&[], &[], Depth::Deep, Applicable { models: true, particles: true, sounds: true, materials: true, effects: true, stacks: true, data: true, ..Default::default() }, &Policy::default());
        assert_eq!(r.state, State::Pass);
        assert_eq!(r.checks_run, vec!["M062", "M063", "M081", "M082", "M124", "M129", "M130", "M131", "M140", "M152", "M174", "M175", "M176", "M177", "M180", "M182", "M183"]);
        assert_eq!(r.state.mark(), Some("ranked-safe"));
    }

    #[test]
    fn one_of_valves_files_under_a_name_the_game_never_looks_up_is_left_to_a_person() {
        const REAL: &str = "models/heroes_wip/lash/lash.vmdl_c";
        let of = |paths: &[&str]| judge(&[], &[], Depth::Deep, Applicable::of(paths.iter().copied(), |p| p == REAL), &Policy::default());
        let r = of(&["models/heroes_wip/lash/Lash.vmdl_c"]);
        assert!(r.state == State::Unknown && r.unknown.iter().any(|u| u.why.contains("lowercase") && u.why.contains("Lash.vmdl_c")), "{r:?}");
        assert_eq!(of(&[REAL]).state, State::Pass);
        assert!(!of(&[REAL, "models/heroes_wip/lash/Lash.vmdl_c"]).unknown.iter().any(|u| u.why.contains("lowercase")), "the one the game reads is there and was judged");
    }

    #[test]
    fn a_name_that_wanders_or_shouts_is_never_a_pass() {
        let of = |p: &'static str| Applicable::of([p], |x| x == "models/foliage/bush.vmdl_c");
        for p in ["./models/foliage/bush.vmdl_c", "/models/foliage/bush.vmdl_c", "models/heroes/../foliage/bush.vmdl_c", "particles/CUSTOM.VPCF_C", "x/../particles/a.vpcf_c"] {
            let r = judge(&[], &[], Depth::Deep, of(p), &Policy::default());
            assert!(r.state == State::Unknown && r.unknown.iter().any(|u| u.path.as_deref() == Some(p)), "{p}: {r:?}");
        }
        assert!(of("particles/CUSTOM.VPCF_C").effects);
    }

    #[test]
    fn a_louder_enemy_is_waived_by_nothing() {
        for m in ["Lash.Cast: it is heard 40.0 dB louder than Valve's", "Lash.Cast: it carries further (volume_falloff_max 99999, Valve's 1000)", "Lash.Cast: it plays sounds/mine/airhorn.vsnd_c, and Valve's plays silence"] {
            let f = Finding { code: "M182", name: "sound-cue-boosted", severity: lint::Severity::Error, path: Some("soundevents/hero/lash.vsndevts_c".into()), message: m.into() };
            let r = judge(&[f], &allow("M182\t*\t*\tit is funnier\n"), Depth::Deep, Applicable { sounds: true, ..Default::default() }, &Policy::default());
            assert_eq!(r.state, State::Fail, "{m}");
        }
    }

    #[test]
    fn a_floor_is_measured_in_decibels() {
        let p = Policy::default();
        let of = |a: f64, b: f64| measured("M182", &format!("X: it carries further (volume_falloff_floor {a}, Valve's {b})"), &p).into_iter().map(|m| (m.name, m.value)).collect::<Vec<_>>();
        assert_eq!(of(-5.0, -20.0), [("db_louder", 15.0)]);
        assert_eq!(of(5.0, 0.0), [("db_louder", 5.0)], "0 dB is a level like any other");
        assert_eq!(of(3000.0, 1000.0), [("times_as_far", 3.0)]);
    }

    #[test]
    fn an_allowed_m140_within_its_limit_passes_and_is_listed_with_value_and_limit() {
        // Maid Lash's bell skirt: worst point 11.27 u, 0.39% beyond 10 u, accepted with a reason
        let a = allow("M140\tmodels/heroes_wip/lash/lash.vmdl_c\t*\tthe bell skirt's flare is the signature silhouette\n");
        let r = judge(&[m140(11.27, 0.0039)], &a, Depth::Deep, MODELS, &Policy::default());
        assert_eq!(r.state, State::Pass, "{r:?}");
        assert_eq!(r.allowances.len(), 1);
        let x = &r.allowances[0];
        assert_eq!((x.rule, x.reason.as_deref()), ("M140", Some("the bell skirt's flare is the signature silhouette")));
        assert_eq!(x.measures, vec![Measure { name: "worst_units", value: 11.27, limit: 18.0, key: "compliance.m140_max_worst_units" }, Measure { name: "visible_share", value: 0.0039, limit: 0.035, key: "compliance.m140_max_visible_share" }]);
    }

    #[test]
    fn an_m140_without_a_reason_is_a_violation() {
        let r = judge(&[m140(11.27, 0.0039)], &[], Depth::Deep, MODELS, &Policy::default());
        assert_eq!((r.state, r.state.mark()), (State::Fail, Some("freeform")));
        assert!(r.violations[0].why.contains("written reason"));
    }

    #[test]
    fn an_allowance_over_the_policy_limit_is_freeform_just_under_at_and_just_over() {
        let a = allow("M140\t*\t*\tthe train is the whole point of the costume\n");
        let at = |limit: f64| {
            let p = crate::policy::parse(&format!("[compliance]\nm140_max_worst_units = {limit}\n"), "p").unwrap();
            judge(&[m140(12.5, 0.005)], &a, Depth::Deep, MODELS, &p)
        };
        assert_eq!(at(12.49).state, State::Fail);
        assert!(at(12.49).violations[0].why.contains("worst_units 12.5 over the limit 12.49"), "{:?}", at(12.49).violations);
        assert_eq!(at(12.5).state, State::Pass, "at the limit is within it");
        assert_eq!(at(12.51).state, State::Pass);
    }

    #[test]
    fn a_never_allowable_rule_fails_even_with_an_allowance() {
        let a = allow("M129\t*\t*\tthe train is the point of the costume\nM124\t*\t*\tslimmer on purpose for the silhouette\n");
        for code in ["M129", "M124"] {
            let r = judge(&[f(code, MODEL, "x")], &a, Depth::Deep, MODELS, &Policy::default());
            assert_eq!(r.state, State::Fail, "{code}");
            assert!(r.violations[0].why.contains("does not waive"), "{code}: {:?}", r.violations);
        }
        // a hidden sound cue the same way
        let r = judge(&[f("M063", "soundevents/hero/lash.vsndevts_c", "Lash.Flog: volume -4 dB, Valve's 3")], &[], Depth::Deep, Applicable { sounds: true, ..Default::default() }, &Policy::default());
        assert_eq!(r.state, State::Fail);
    }

    #[test]
    fn advisories_are_listed_and_never_fail() {
        let found = [f("M130", MODEL, "14.5% of the surface lies more than 5 units beyond every hitbox capsule"), f("M081", "particles/x.vpcf_c", "colour x alpha x overbright 0.887, Valve's 0.621 (1.4x)")];
        let r = judge(&found, &[], Depth::Deep, Applicable { models: true, particles: true, ..Default::default() }, &Policy::default());
        assert_eq!(r.state, State::Pass);
        assert_eq!(r.advisories.iter().map(|x| x.rule).collect::<Vec<_>>(), vec!["M081", "M130"]);
        // a policy that makes M130 bounded: unallowed it is a violation, allowed within its share limit it holds
        let p = crate::policy::parse("[compliance]\nadvisory = [\"M081\"]\nm130_max_share = 0.2\n", "p").unwrap();
        assert_eq!(judge(&found, &[], Depth::Deep, MODELS, &p).state, State::Fail);
        let a = allow("M130\t*\t*\tthe skirt is wide on purpose and reads as cloth\n");
        let r = judge(&found, &a, Depth::Deep, MODELS, &p);
        assert_eq!(r.state, State::Pass, "{r:?}");
        assert_eq!(r.allowances[0].measures, vec![Measure { name: "wide_share", value: 0.145, limit: 0.2, key: "compliance.m130_max_share" }]);
    }

    #[test]
    fn a_check_that_could_not_run_is_unknown_never_pass() {
        // a replaced particle whose data did not decode (lint M144)
        let u = f("M144", "particles/abilities/lash/lash_flog.vpcf_c", "the particle's data did not decode, so what it shows, its energy and its lights were not compared with Valve's (M081, M082, M174)");
        let r = judge(std::slice::from_ref(&u), &[], Depth::Deep, Applicable { particles: true, ..Default::default() }, &Policy::default());
        assert_eq!((r.state, r.state.mark()), (State::Unknown, Some("fair play not checked")));
        assert_eq!(r.unknown[0].rules, vec!["M081", "M082", "M174"]);
        assert!(r.checks_run.is_empty());
        // an allowance cannot make an unknown known
        let a = allow("M144\t*\t*\twe looked at it in game and it is fine\n");
        assert_eq!(judge(std::slice::from_ref(&u), &a, Depth::Deep, Applicable { particles: true, ..Default::default() }, &Policy::default()).state, State::Unknown);
        // a light lint over a model: the mesh rules did not run
        let r = judge(&[], &[], Depth::Light, MODELS, &Policy::default());
        assert_eq!(r.state, State::Unknown);
        assert_eq!(r.unknown[0].rules, vec!["M124", "M129", "M130", "M140", "M183"]);
        assert_eq!(r.checks_run, vec!["M062", "M131", "M152"]);
        // a light lint of a mod with no model is complete: nothing deep was called for
        assert_eq!(judge(&[], &[], Depth::Light, Applicable { sounds: true, ..Default::default() }, &Policy::default()).state, State::Pass);
        // a violation outranks an unknown
        let r = judge(&[u, f("M129", MODEL, "x")], &[], Depth::Deep, Applicable { models: true, particles: true, ..Default::default() }, &Policy::default());
        assert_eq!(r.state, State::Fail);
    }

    #[test]
    fn every_measured_finding_says_its_value_and_its_limit() {
        // the words each rule writes (lint's deep.rs and mesh/rules.rs), and what is read back from them
        for (code, message, name, value) in [
            ("M124", "front view: our in-game silhouette is 93.1% of Valve's (900 vs 967 px at 6 mm, 67 px lost): the target is harder to see than the original", "silhouette_share_of_valves", 0.931),
            ("M063", "Lash.Flog: volume -4 dB, Valve's 3", "db_quieter", 7.0),
            ("M063", "Lash.Flog: base \"a\", Valve's \"b\", where b sets volume 6: ours plays 6.0 dB quieter", "db_quieter", 6.0),
            ("M063", "0.20 s long, Valve's 2.00 s", "share_of_valves_length", 0.1),
            ("M063", "envelope peak -14.2 dB against Valve's", "db_under_valves_peak", 14.2),
            ("M063", "the loudest tenth of a second of its samples is -14.2 dB against Valve's", "db_under_valves_peak", 14.2),
            ("M063", "Lash.Flog: its sounds play 12.5 dB quieter than Valve's", "db_under_valves_peak", 12.5),
            ("M063", "Lash.Flog: its sounds are 0.20 s long, Valve's 2.00 s", "share_of_valves_length", 0.1),
            ("M063", "Lash.Flog: heard up to 60.00 s after it starts (its delay and fade-in), Valve's 0.50 s", "seconds_later", 59.5),
            ("M081", "colour x alpha x overbright 0.900, Valve's 0.300 (3.0x)", "times_valves_glow", 3.0),
            ("M081", "largest sprite radius 40.0, Valve's 10.0 (16.0x the area)", "times_valves_radius", 4.0),
            ("M082", "light 1: 900 lumens, Valve's 300", "times_valves_lumens", 3.0),
            ("M082", "light 2: colour [255.0, 0.0, 0.0] gives 2.50x the luminous output of Valve's [0.0, 0.0, 255.0] at the same lumens", "times_valves_light", 2.5),
            ("M082", "light 1: range 500, Valve's 250", "times_valves_range", 2.0),
            ("M082", "light 1: 30 intensity, Valve's 3", "times_valves_intensity", 10.0),
            ("M174", "it reaches 50.0 units, Valve's 310", "reach_share_of_valves", 0.1613),
            ("M174", "0.70% of Valve's picture is left 124 units out, and Valve's reaches 310", "picture_share_of_valves", 0.007),
            ("M174", "it puts up 4% of the picture Valve's does (area covered x how solid or bright): 1 layer(s) out to 9.0 units; Valve's 2 layer(s) out to 9.0 units", "picture_share_of_valves", 0.04),
            ("M174", "it is gone after 0.100 s, Valve's 1.0", "time_share_of_valves", 0.1),
            ("M174", "it is seen 3.0 s after the effect starts, Valve's 1.0 s after", "seconds_later", 2.0),
            ("M174", "it is not drawn past 500 units from the camera, Valve's 2000", "distance_share_of_valves", 0.25),
            ("M174", "the picture is 0.50% solid on average, Valve's 25.0%: what Valve's effects draw with it hardly shows", "picture_share_of_valves", 0.02),
            ("M174", "its light is 3% of Valve's", "picture_share_of_valves", 0.03),
        ] {
            let m = measured(code, message, &Policy::default());
            assert_eq!(m.iter().map(|x| (x.name, x.value)).collect::<Vec<_>>(), vec![(name, value)], "{message}");
            assert!(Policy::default().entries().iter().any(|(k, _, _)| k == m[0].key), "{:?}", m[0]);
        }
        let two = measured("M174", "it reaches 50.0 units, Valve's 310; it is gone after 0.100 s, Valve's 1.0", &Policy::default());
        assert_eq!(two.iter().map(|x| x.name).collect::<Vec<_>>(), ["reach_share_of_valves", "time_share_of_valves"]);
        assert!(measured("M174", "the game gives this effect its size on control point 1, and the replacement never reads it: it no longer shows how large the game makes it", &Policy::default()).is_empty());
        assert!(measured("M063", "Lash.Flog: event removed", &Policy::default()).is_empty() && measured("M062", "hitbox 'x' is gone", &Policy::default()).is_empty());
        // past the taste line with nobody's reason for it: the line it crossed, and not the one an allowance would have
        let r = judge(&[m140(11.27, 1.2)], &[], Depth::Deep, MODELS, &Policy::default());
        assert_eq!(r.violations[0].measures.iter().map(|m| (m.value, m.limit, m.key)).collect::<Vec<_>>(), vec![(11.27, 10.0, "fair_play.hitbox_taste_units")]);
        let r = judge(&[f("M124", MODEL, "front view: our in-game silhouette is 93.1% of Valve's (1 vs 2 px at 6 mm, 1 px lost)")], &[], Depth::Deep, MODELS, &Policy::default());
        assert_eq!(r.violations[0].measures[0].says(), format!("silhouette_share_of_valves 0.931, limit {}", crate::json::num(Policy::default().fair_play.silhouette_min)));
    }

    #[test]
    fn a_kind_of_file_no_rule_reads_is_unknown_until_a_policy_takes_it() {
        // A pak of one cfg had no finding and no check to run, and read as ranked-safe with `checks_run` empty.
        let ships = |paths: &[&str]| Applicable::of(paths.iter().copied(), |_| false);
        let r = judge(&[], &[], Depth::Deep, ships(&["cfg/autoexec.cfg"]), &Policy::default());
        assert_eq!((r.state, r.not_examined.len()), (State::Unknown, 1));
        assert!(r.unknown[0].why.starts_with("a config file (cfg/autoexec.cfg)"), "{:?}", r.unknown);
        // the same file riding in a skin says so too
        let r = judge(&[], &[], Depth::Deep, ships(&["materials/a.vmat_c", "scripts/heroes.vdata_c", "panorama/scripts/hud.js"]), &Policy::default());
        assert_eq!(r.state, State::Unknown);
        assert_eq!(r.not_examined.iter().map(|s| s.kind).collect::<Vec<_>>(), vec![Kind::Scripts, Kind::Data]);
        assert!(r.cosmetic.is_empty() && r.checks_run == ["M175"], "materials are read for walls: {:?}", r.checks_run);
        // looks alone are fair, and named as what no rule has a say on
        assert_eq!(judge(&[], &[], Depth::Deep, ships(&["materials/a.vtex_c"]), &Policy::default()).state, State::Pass);
        // a policy that takes game data as it comes says so, and the record keeps it
        let p = crate::policy::parse("[fair_play]\nunchecked = [\"data\"]\n", "p").unwrap();
        let r = judge(&[], &[], Depth::Deep, ships(&["scripts/heroes.vdata_c"]), &p);
        assert_eq!((r.state, r.taken_unchecked.len()), (State::Pass, 1));
    }

    #[test]
    fn a_lost_bone_is_not_fair_play_but_a_changed_hitbox_is() {
        let r = judge(&[f("M062", MODEL, "bone 'pelvis' missing")], &[], Depth::Deep, MODELS, &Policy::default());
        assert_eq!(r.state, State::Pass, "a lint error: the mod is broken, not unfair");
        let r = judge(&[f("M062", MODEL, "hitbox 'default/head_capsule' changed: 7.5 (Valve's 6.7)")], &[], Depth::Deep, MODELS, &Policy::default());
        assert_eq!(r.state, State::Fail);
    }
}
