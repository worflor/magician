//! Sound stacks (`soundstacks/*.vsndstck_c`) against Valve's, stack by stack: M180. A stack is the little program every
//! sound event runs through: it sets how loud a sound is, how far it carries, who hears it and what muffles it. So a
//! mod that changes one of Valve's changes every sound that uses it, an enemy's included, and none of the sound events
//! says so (M063 reads those). A stack of the mod's own, under a name of its own, changes nothing of Valve's until
//! one of Valve's events is moved to it, which M063 says it can't judge (`deep::stacks_swapped`).
//!
//! Stacks go by name, not by file: which of two with one name the game takes is not known, so a name of Valve's in
//! another file is a finding as well.

use crate::changes;
use resource::kv3::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The files read here. The mix graphs (`.vmix_c`), DSP presets and data beside them are not stacks.
pub fn is_stack_file(path: &str) -> bool {
    path.starts_with("soundstacks/") && path.ends_with(".vsndstck_c")
}

/// Every stack Valve defines, by its name in lower case, with the files that define it.
pub fn owners<'a>(files: impl IntoIterator<Item = (&'a str, &'a Value)>) -> BTreeMap<String, BTreeSet<String>> {
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (path, v) in files {
        for (name, _) in v.members() {
            out.entry(name.to_ascii_lowercase()).or_default().insert(path.to_string());
        }
    }
    out
}

/// What a mod's stack file does to Valve's stacks. `valve` is Valve's file at the same path, if there is one.
pub fn compare(path: &str, ours: &Value, valve: Option<&Value>, owners: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let twice: BTreeSet<&str> = ours.members().iter().filter(|(k, _)| !seen.insert(k.to_ascii_lowercase())).map(|(k, _)| k.as_str()).collect();
    let find = |v: &Value, name: &str| v.members().iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, x)| x.clone());
    let theirs = valve.map(Value::members).unwrap_or(&[]);
    for (name, v) in theirs {
        let Some(o) = find(ours, name) else {
            out.push(format!("Valve's stack '{name}' is gone: what the sounds that use it do without it is not known, and they may not play"));
            continue;
        };
        let c = changes::between(&o, v, &|_| false);
        if !c.is_empty() {
            let more = if c.len() > 3 { format!("; and {} more (`magician changes <pak>:{path}` lists them)", c.len() - 3) } else { String::new() };
            out.push(format!("Valve's stack '{name}' is changed, for every sound that uses it: {}{more}", changes::few(&c.list.iter().collect::<Vec<_>>(), 3)));
        }
    }
    for (name, _) in ours.members() {
        let key = name.to_ascii_lowercase();
        if theirs.iter().any(|(k, _)| k.eq_ignore_ascii_case(name)) {
            continue;
        }
        if let Some(files) = owners.get(&key) {
            out.push(format!("its stack '{name}' has the name of one Valve defines in {}: the sounds that use Valve's may play through this one", files.iter().take(2).cloned().collect::<Vec<_>>().join(" and ")));
        }
    }
    for name in twice {
        // the reader takes the first of a repeated key; what the game takes has not been seen
        if owners.contains_key(&name.to_ascii_lowercase()) {
            out.push(format!("Valve's stack '{name}' is in this file twice: which of them the game plays is not known"));
        }
    }
    out
}

/// Opvar operators in a sound stack whose `input_field_name` is empty or `"none"` (logs `failed-to-get-field-none` every
/// frame in game). Verified 0/58 across Valve's stack files.
pub fn opvar_problems(root: &Value) -> Vec<String> {
    let mut out = Vec::new();
    root.walk(&mut |path, v| {
        let Some(op) = v.get("operator").and_then(Value::as_str) else { return };
        if !op.to_ascii_lowercase().starts_with("opvar_") {
            return;
        }
        let Some(field) = v.get("input_field_name").and_then(Value::as_str) else { return };
        if field.is_empty() || field.eq_ignore_ascii_case("none") {
            let name = v.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(path);
            out.push(format!("{op} ({name}) sets input_field_name to '{field}', which fails at runtime and floods the console"));
        }
    });
    out
}
