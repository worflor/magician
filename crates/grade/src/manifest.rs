//! What a mod's `mod.toml` says (read by `toml.rs`). The keys Magician reads:
//!
//! ```text
//! [mod]
//! slug   = "example-skin"            # the install-ledger owner is the slug with '-' as '_'
//! name   = "Example Skin"
//! hero   = "hero_magician"              # `grade --mod` grades against this hero
//! owners = ["example_voice"]           # other ledger owners the mod installs under (patch day)
//! [target]
//! model = "models/heroes_staging/magician_v2/magician.vmdl"
//! [proven]
//! builds   = [6864]                     # written by `magician prove`, never by hand
//! evidence = ["proof/kit-hud.png"]      # what the proof was (listed in the grade record)
//! [identity]
//! name  = "Example Skin"             # what a replaced name logo reads (default: [mod] name)
//! voice = "new"                         # a new voice identity, declared (bytes can't tell it from a treatment)
//! [rights]
//! state = "unreviewed"                  # unreviewed | cleared | denied: a person's call, never Magician's
//! notes = "original modelling only"
//! ```

use crate::toml::{read, Value};

/// A text value of `key` in `[section]`.
pub fn string(toml: &str, section: &str, key: &str) -> Option<String> {
    match read(toml).get(section, key).map(|e| &e.value) {
        Some(Value::Text(t)) => Some(t.clone()),
        _ => None,
    }
}

/// A list of texts in `[section]`.
pub fn list(toml: &str, section: &str, key: &str) -> Vec<String> {
    string_list(toml, section, key).ok().flatten().unwrap_or_default()
}

/// Preserve the distinction between an absent field, a bad field, and an explicit list.
pub fn string_list(toml: &str, section: &str, key: &str) -> Result<Option<Vec<String>>, String> {
    let doc = read(toml);
    let Some(e) = doc.get(section, key) else { return Ok(None) };
    let error = |why: &str| format!("[{section}] {key}: {why}");
    match &e.value {
        Value::Unread(why) => Err(error(why)),
        Value::List(items) => items.iter().map(|i| if let Value::Text(t) = i { Ok(t.clone()) } else { Err(error("expected an array of strings")) }).collect::<Result<_, _>>().map(Some),
        _ => Err(error("expected an array of strings")),
    }
}

/// The builds a mod was proven on (`[proven] builds = [6861, "6864"]`), ascending, each once.
pub fn proven(toml: &str) -> Vec<String> {
    let doc = read(toml);
    let items = match doc.get("proven", "builds").map(|e| &e.value) {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => &[],
    };
    let mut out: Vec<String> = items.iter().filter_map(|v| if let Value::Text(t) | Value::Number(t) = v { Some(t.clone()) } else { None }).filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).collect();
    out.sort_by_key(|n| n.parse::<u64>().unwrap_or(0));
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_keys_magician_uses() {
        let t = "# a mod\n[mod]\nslug = \"example-skin\"  # note\nhero = \"hero_magician\"\nowners = [\"example_voice\", \"example_showcase\"]\n[proven]\nbuilds = [6864, \"6861\", 6864]  # by the harness\nevidence = [\"proof/a.png\"]\n[rights]\nstate = \"cleared\"\n";
        assert_eq!(string(t, "mod", "slug").as_deref(), Some("example-skin"));
        assert_eq!(string(t, "mod", "hero").as_deref(), Some("hero_magician"));
        assert_eq!(list(t, "mod", "owners"), vec!["example_voice", "example_showcase"]);
        assert_eq!(proven(t), vec!["6861", "6864"]);
        assert_eq!(list(t, "proven", "evidence"), vec!["proof/a.png"]);
        assert_eq!(string(t, "rights", "state").as_deref(), Some("cleared"));
        assert_eq!(string(t, "rights", "notes"), None);
        assert_eq!(string(t, "mod", "name"), None);
        assert!(proven("[mod]\nslug = \"x\"\n").is_empty());
    }
}
