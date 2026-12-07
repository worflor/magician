//! Reading a mod's `mod.toml`, line by line (the file is flat enough that a TOML parser isn't worth a dependency).
//! The keys Magician reads:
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

/// A quoted string value of `key` in `[section]`.
pub fn string(toml: &str, section: &str, key: &str) -> Option<String> {
    let (value, tail) = quoted(array_start(toml, section, key)?.trim_start()).ok()?;
    let tail = tail.lines().next().unwrap_or("").trim();
    (tail.is_empty() || tail.starts_with('#')).then_some(value)
}

/// An array of quoted strings in `[section]` (including multiline arrays).
pub fn list(toml: &str, section: &str, key: &str) -> Vec<String> {
    string_list(toml, section, key).ok().flatten().unwrap_or_default()
}

/// Preserve the distinction between an absent field, a bad field, and an explicit list.
pub fn string_list(toml: &str, section: &str, key: &str) -> Result<Option<Vec<String>>, String> {
    let Some(mut rest) = array_start(toml, section, key) else { return Ok(None) };
    let error = |why: &str| format!("[{section}] {key}: {why}");
    rest = rest.trim_start().strip_prefix('[').ok_or_else(|| error("expected an array of strings"))?;
    let mut values = Vec::new();
    loop {
        rest = whitespace(rest);
        if let Some(tail) = rest.strip_prefix(']') {
            let end = tail.lines().next().unwrap_or("").trim();
            if !end.starts_with('#') && !end.is_empty() {
                return Err(error("unexpected text after the array"));
            }
            return Ok(Some(values));
        }
        let (item, tail) = quoted(rest).map_err(error)?;
        values.push(item);
        rest = whitespace(tail);
        if rest.starts_with(']') {
            continue;
        }
        rest = rest.strip_prefix(',').ok_or_else(|| error("expected a comma or closing bracket"))?;
    }
}

fn whitespace(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        match s.strip_prefix('#') {
            Some(comment) => s = comment.split_once('\n').map_or("", |(_, next)| next),
            None => return s,
        }
    }
}

fn quoted(s: &str) -> Result<(String, &str), &'static str> {
    let quote = s.chars().next().filter(|q| matches!(q, '\'' | '"')).ok_or("expected a quoted string")?;
    let mut chars = s[1..].char_indices();
    let mut out = String::new();
    while let Some((i, ch)) = chars.next() {
        match ch {
            ch if ch == quote => return Ok((out, &s[i + 2..])),
            '\\' if quote == '"' => match chars.next().map(|(_, c)| c) {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('b') => out.push('\u{8}'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('f') => out.push('\u{c}'),
                Some('r') => out.push('\r'),
                Some(c @ ('u' | 'U')) => {
                    let mut code = 0;
                    for _ in 0..if c == 'u' { 4 } else { 8 } {
                        code = code * 16 + chars.next().and_then(|(_, d)| d.to_digit(16)).ok_or("invalid Unicode escape")?;
                    }
                    out.push(char::from_u32(code).ok_or("invalid Unicode escape")?);
                }
                _ => return Err("unsupported escape in array string"),
            },
            '\r' | '\n' => return Err("expected a closing quote"),
            _ => out.push(ch),
        }
    }
    Err("expected a closing quote")
}

fn array_start<'a>(toml: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut inside = false;
    let mut tail = toml;
    while !tail.is_empty() {
        let line = tail.lines().next()?;
        let t = line.trim();
        if t.starts_with('[') {
            inside = section_of(t) == Some(section);
        } else if inside {
            if let Some((k, _)) = line.split_once('=') {
                let k = k.trim();
                if k == key || quoted(k).is_ok_and(|(name, tail)| tail.is_empty() && name == key) {
                    let start = line.find('=')? + 1;
                    return Some(&tail[start..]);
                }
            }
        }
        tail = tail.split_once('\n').map_or("", |(_, next)| next);
    }
    None
}

/// The builds a mod was proven on (`[proven] builds = [6861, "6864"]`), ascending, each once.
pub fn proven(toml: &str) -> Vec<String> {
    let Some(v) = value(toml, "proven", "builds") else { return Vec::new() };
    let body = v.split('#').next().unwrap_or("");
    let mut out: Vec<String> = body.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(String::from).collect();
    out.sort_by_key(|n| n.parse::<u64>().unwrap_or(0));
    out.dedup();
    out
}

/// The section a line opens: `[name]` (spaces inside the brackets allowed, a comment after them), or `None` for a
/// line that is not a header. `[[name]]` is not `[name]`. Every reader and writer of `mod.toml` (grade, patchday,
/// `prove`) decides sections with this, so a build `prove` writes is the build they read.
pub fn section_of(line: &str) -> Option<&str> {
    let t = line.trim();
    t.strip_prefix('[')?.split_once(']').map(|(name, _)| name.trim())
}

/// The raw text after `key =` in `[section]`.
fn value<'a>(toml: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut inside = false;
    for line in toml.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = section_of(t) == Some(section);
        } else if inside {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim() == key {
                    return Some(v);
                }
            }
        }
    }
    None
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
