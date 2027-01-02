//! `magician help --json`: every command as data, read from the same usage text, shared-option table and option check
//! as the words, so the two cannot drift. What the usage text does not say in one place, a command's one-line purpose
//! and the exit codes it uses, is declared once here and printed by `magician help <command>` too.

use crate::cli::{self, Shared, Spec, Takers};
use crate::jsonout::{arr, Obj};

/// What each exit code means, in the order of the usage text's paragraph.
pub(crate) const CODES: &[(u8, &str)] = &[
    (cli::CLEAN, "clean, nothing to do"),
    (cli::BROKEN, "broken: a contract or rule failed and someone must act"),
    (cli::USAGE, "usage error: bad arguments, a missing file, a tool that is not there"),
    (cli::REFUSED, "refused on purpose, nothing changed"),
    (cli::REPROVE, "re-prove: it loads, but must be proven in game on this build"),
    (cli::UPDATE_AVAILABLE, "an update is available"),
];

/// Front-door Python verbs that accept `--json` themselves (only these two emit a JSON document on stdout).
const PASSTHROUGH_JSON: &[&str] = &["reprove", "camera"];

/// `(command, what it is for, the exit codes it uses)`. The front-door verbs exit as their tool does.
pub(crate) const ABOUT: &[(&str, &str, &[u8])] = &[
    ("doctor", "check this machine's setup", &[0, 1, 2]),
    ("new", "start a skin from nothing", &[0, 2, 3]),
    ("init", "write a mod.toml for paks or an addon's sources", &[0, 2, 3]),
    ("check", "one verdict on a mod on the installed build", &[0, 1, 2, 4]),
    ("session", "run a mod's in-game session", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
    ("reprove", "patch day in game, every mod that needs it", &[0, 1, 2, 3, 4]),
    ("camera", "see what a take's cameras will see", &[0, 1, 2, 4]),
    ("bundle", "build a player release bundle", &[0, 1, 2]),
    ("source", "build a mod source from bundles", &[0, 1, 2]),
    ("publish", "upload a bundle as a new version on a mod page", &[0, 1, 2, 3]),
    ("baseline", "snapshot the installed build's file table", &[0, 2]),
    ("ls", "list the files of a pak", &[0, 2]),
    ("diff", "say whether two paks are the same mod", &[0, 1, 2]),
    ("refs", "what a compiled resource depends on, and where each is", &[0, 2]),
    ("dump", "print a block of a compiled resource", &[0, 2]),
    ("index", "build the index of who uses each game file", &[0, 2]),
    ("corpus", "calibrate the rules on Valve's content", &[0, 2]),
    ("specimens", "break copies of a working mod on purpose, each with a label", &[0, 1, 2, 3]),
    ("kv", "find every value under a key across files", &[0, 2]),
    ("textures", "texture formats and sizes in a pak", &[0, 2]),
    ("scan", "parse every compiled resource and find unresolved references", &[0, 1, 2]),
    ("mesh", "judge a compiled model against Valve's", &[0, 1, 2]),
    ("cloth", "read a compiled model's cloth", &[0, 2]),
    ("changes", "say what a mod changed in a file against Valve's", &[0, 1, 2]),
    ("cache", "show or clear the findings cache", &[0, 2]),
    ("lint", "check paks against the rules", &[0, 1, 2]),
    ("witness", "read an in-game log against what the paks ship", &[0, 2]),
    ("pack", "merge folders and paks into one pak", &[0, 1, 2]),
    ("unpack", "take a pak apart into a folder", &[0, 1, 2]),
    ("rules", "list the lint rules", &[0, 2]),
    ("footprint", "everything a hero is made of", &[0, 2]),
    ("heroes", "the installed build's heroes and their models", &[0, 2]),
    ("project", "a mod project's identity, owners and archives", &[0, 2]),
    ("inspect", "what a project's archives hold, part by part", &[0, 1, 2]),
    ("rehearse", "preview a project's parts without the game", &[0, 1, 2]),
    ("grade", "grade a hero mod", &[0, 1, 2]),
    ("rubric", "the grading criteria and weights in force", &[0, 2]),
    ("policy", "every judgement value in force and where it came from", &[0, 2]),
    ("install", "put paks in the game", &[0, 1, 2, 3]),
    ("uninstall", "take installed paks out of the game", &[0, 2, 3]),
    ("scene", "split, check, compose or install a hero-page scene patch", &[0, 1, 2, 3]),
    ("build", "compile an addon into a pak and lint it", &[0, 1, 2, 3]),
    ("release", "build, lint and grade a hero mod's pak", &[0, 1, 2, 3]),
    ("sign", "put the maker's mark in an addon's textures", &[0, 2]),
    ("verify", "read the maker's mark from a pak", &[0, 2]),
    ("drift", "what a game update changed under a mod", &[0, 1, 2, 4]),
    ("patchday", "check every mod against a new build", &[0, 1, 2, 4]),
    ("prove", "record that a mod was seen working on a build", &[0, 2, 3]),
    ("paths", "where every location resolved to", &[0, 2]),
    ("csdk", "say which CSDK this is", &[0, 2]),
    ("material", "inspect, compare, export, apply and verify materials", &[0, 1, 2, 3]),
    ("sight", "answer a geometry question about what a camera sees", &[0, 2]),
    ("headless", "run the game's server with no window", &[0, 1, 2, 3, 4]),
    ("update", "check for and apply a newer Magician", &[0, 1, 2, 3, 5]),
    ("expr", "prove a material expression's range and cost", &[0, 1, 2]),
];

fn about(cmd: &str) -> Option<&'static (&'static str, &'static str, &'static [u8])> {
    ABOUT.iter().find(|a| a.0 == cmd)
}

/// The lines `magician help <command>` ends with.
pub(crate) fn in_short(cmd: &str) -> String {
    let Some((_, purpose, codes)) = about(cmd) else { return String::new() };
    if cmd == "session" {
        return format!("\nIn short: {purpose}. Exit codes: its own (0-9; `magician session --help` lists them).\n");
    }
    let codes: Vec<String> = codes.iter().map(u8::to_string).collect();
    format!("\nIn short: {purpose}. Exit codes it uses: {}.\n", codes.join(", "))
}

/// The command lines of a command's paragraphs, each on one line: the usage text's signatures without their
/// descriptions.
fn forms(usage: &str, cmd: &str) -> Vec<String> {
    let head = format!("  magician {cmd}");
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for l in usage.lines() {
        let indent = l.len() - l.trim_start().len();
        let starts = l.starts_with(&head) && l[head.len()..].chars().next().is_none_or(|c| c == ' ');
        if starts {
            let t = l.trim();
            out.push(t.split("  ").next().unwrap_or(t).trim_end().to_string());
            open = true;
        } else if open && (4..40).contains(&indent) && l.trim_start().starts_with(['[', '<', '|']) {
            let t = l.trim();
            if let Some(last) = out.last_mut() {
                last.push(' ');
                last.push_str(t.split("  ").next().unwrap_or(t).trim_end());
            }
        } else {
            open = false;
        }
    }
    out
}

/// The word an option's value is called by in a command's signatures (`FILE` for `--allow FILE`).
fn value_name(forms: &[String], option: &str) -> Option<String> {
    forms.iter().find_map(|f| {
        let mut words = f.split_whitespace();
        words.find(|w| w.trim_start_matches('[') == option)?;
        let v = words.next()?.trim_end_matches(['.', ']']);
        (!v.is_empty() && !v.starts_with(['[', '-', '|'])).then(|| v.to_string())
    })
}

fn command(spec: &Spec, cmd: &str, switches: &[&str]) -> String {
    let forms = forms(spec.usage, cmd);
    let inherited = spec.inherited(cmd);
    let repeatable = cli::repeatable(spec.usage);
    let supports_json = cli::JSON_COMMANDS.contains(&cmd) || PASSTHROUGH_JSON.contains(&cmd);
    let options = spec.takes(cmd).into_iter().filter(|o| !matches!(o.as_str(), "--help" | "-h" | "--version") && (o != "--json" || supports_json)).map(|o| {
        let shared: Option<&Shared> = spec.shared.iter().find(|s| s.name == o && match s.takers {
            Takers::Every => !spec.passthrough.contains(&cmd),
            Takers::Only(l) => l.contains(&cmd),
        });
        let raw_value = match shared {
            Some(s) if !s.value.is_empty() => Some(s.value.to_string()),
            Some(_) => None,
            None => value_name(&forms, &o).or_else(|| inherited.iter().find(|i| **i == o).and_then(|_| value_name(&self::forms(spec.usage, "lint"), &o))),
        };
        let passthrough_switch = spec.passthrough.contains(&cmd) && raw_value.is_none();
        let switch = switches.contains(&o.as_str()) || o == "--json" || o == "--no-cache" || passthrough_switch;
        let value = if switch { None } else { raw_value };
        let from = if shared.is_some() { "shared" } else if inherited.contains(&o) { "inherited" } else { "own" };
        Obj::new().str("name", &o).bool("takes_value", !switch).opt_str("value", value.as_deref()).bool("repeatable", repeatable.contains(&o)).str("declared", from).build()
    });
    let options = arr(options);
    let (purpose, codes) = about(cmd).map_or(("", &[][..]), |a| (a.1, a.2));
    Obj::new()
        .str("command", cmd)
        .str("purpose", purpose)
        .strs("usage", &forms)
        .raw("options", options)
        .raw("exit_codes", arr(codes.iter().map(u8::to_string)))
        .bool("json", supports_json)
        .bool("passthrough", spec.passthrough.contains(&cmd))
        .str("help", &(spec.help(Some(cmd)) + &in_short(cmd)))
        .build()
}

/// `magician help [<command>] --json`. A command the usage text does not document is an error.
pub(crate) fn document(spec: &Spec, cmd: Option<&str>, switches: &[&str]) -> Result<String, String> {
    let all = spec.commands();
    let wanted: Vec<&String> = match cmd {
        Some(c) => vec![all.iter().find(|x| *x == c).ok_or_else(|| format!("no command {c} (`magician help --json` lists them)"))?],
        None => all.iter().collect(),
    };
    let codes = arr(CODES.iter().map(|(c, m)| Obj::new().int("code", i64::from(*c)).str("meaning", m).build()));
    Ok(Obj::new()
        .str("schema", "magician.help/1")
        .str("version", env!("CARGO_PKG_VERSION"))
        .str("git", env!("MAGICIAN_GIT"))
        .raw("exit_codes", codes)
        .raw("commands", arr(wanted.into_iter().map(|c| command(spec, c, switches))))
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_there_with_a_purpose_a_usage_line_and_its_exit_codes() {
        let spec = crate::spec();
        let commands: Vec<String> = spec.commands().into_iter().filter(|c| c != "help").collect();
        let named: Vec<&str> = ABOUT.iter().map(|a| a.0).collect();
        assert_eq!(commands.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), named.iter().copied().collect(), "ABOUT names every command the usage text documents, and no other");
        let doc = document(&spec, None, crate::SWITCHES).unwrap();
        for (cmd, purpose, codes) in ABOUT {
            assert!(doc.contains(&format!("\"command\":\"{cmd}\",\"purpose\":\"")), "{cmd}");
            assert!(!forms(spec.usage, cmd).is_empty(), "{cmd}: no usage line");
            assert!(!purpose.is_empty() && !purpose.ends_with('.'), "{cmd}");
            assert!(codes.contains(&0) && codes.contains(&2), "{cmd}: every command can succeed and can be called wrongly");
            assert!(spec.passthrough.contains(cmd) || codes.iter().all(|c| CODES.iter().any(|x| x.0 == *c)), "{cmd}");
        }
    }

    #[test]
    fn a_command_s_entry_holds_what_its_help_says() {
        let spec = crate::spec();
        let lint = forms(spec.usage, "lint");
        assert!(lint.len() == 1 && lint[0].starts_with("magician lint <mod.vpk>...") && lint[0].contains("--json"), "{lint:?}");
        assert_eq!(value_name(&lint, "--allow").as_deref(), Some("FILE"));
        assert_eq!(forms(spec.usage, "install").len(), 3);
        let doc = document(&spec, Some("refs"), crate::SWITCHES).unwrap();
        assert!(doc.contains("{\"name\":\"--with\",\"takes_value\":true,\"value\":\"<vpk>\",\"repeatable\":true,\"declared\":\"own\"}"), "{doc}");
        assert!(doc.contains("{\"name\":\"--game\",\"takes_value\":true,\"value\":\"DIR\",\"repeatable\":false,\"declared\":\"shared\"}"), "{doc}");
        assert!(document(&spec, Some("frobnicate"), crate::SWITCHES).is_err());
    }

    #[test]
    fn passthrough_switches_do_not_claim_to_take_values() {
        let spec = crate::spec();
        let has = |cmd: &str, opt: &str, takes_value: bool| {
            let doc = document(&spec, Some(cmd), crate::SWITCHES).unwrap();
            let needle = format!("\"name\":\"{opt}\",\"takes_value\":{takes_value}");
            assert!(doc.contains(&needle), "{cmd} {opt}: expected {needle} in {doc}");
        };
        has("bundle", "--zip", false);
        has("reprove", "--plan", false);
        has("source", "--prune", false);
        has("publish", "--ignore-gate", false);
        has("publish", "--page", false);
        has("publish", "--zip", true);
    }
}
