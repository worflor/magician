//! Valve KeyValues1 localization files (`resource/localization/**/*.txt`): `M189` and `magician diff`.
//!
//! Deadlock ships UTF-8 (sometimes UTF-16LE with BOM) KeyValues1 files whose `"Tokens" { "key" "value" }`
//! table drives subtitles, ability tooltips, hero names and UI labels. A localization mod ships a whole
//! copy of a file, so:
//!
//! - a broken quote, bad encoding or unbalanced brace truncates or drops the file;
//! - duplicate token keys shadow one another silently;
//! - keys Valve added on the installed build are missing from the outdated copy, rendering as raw
//!   `#Token_Name` strings in game;
//! - dropped or altered format placeholders (`{s:name}`, `{d:count}`, `%s1`) break UI text substitution.

use std::collections::BTreeMap;

/// A parsed KeyValues1 localization file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocFile {
    /// Lowercased token key -> `(original_key, value)`.
    pub tokens: BTreeMap<String, (String, String)>,
    /// Whether a `"Tokens"` section was seen.
    pub has_tokens: bool,
    /// Original keys that appeared more than once inside `"Tokens"`.
    pub duplicates: Vec<String>,
    /// Encoding or structural syntax errors.
    pub errors: Vec<String>,
}

/// Decode UTF-16LE/BE (by BOM) or UTF-8 (stripping optional BOM).
pub fn decode_text(bytes: &[u8]) -> Result<String, &'static str> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        if rest.len() % 2 != 0 {
            return Err("UTF-16LE file has an odd byte length");
        }
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16(&units).map_err(|_| "invalid UTF-16LE sequence");
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        if rest.len() % 2 != 0 {
            return Err("UTF-16BE file has an odd byte length");
        }
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16(&units).map_err(|_| "invalid UTF-16BE sequence");
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    std::str::from_utf8(body).map(str::to_string).map_err(|_| "invalid UTF-8 sequence")
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Word(String),
    Open,
    Close,
}

fn lex(text: &str) -> (Vec<Tok>, Vec<String>) {
    let mut toks = Vec::new();
    let mut errors = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    let mut line = 1usize;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                toks.push(Tok::Open);
                i += 1;
            }
            b'}' => {
                toks.push(Tok::Close);
                i += 1;
            }
            b'"' => {
                let start_line = line;
                i += 1;
                let mut s = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    let c = bytes[i];
                    if c == b'\\' {
                        if let Some(&next) = bytes.get(i + 1) {
                            match next {
                                b'"' => s.push('"'),
                                b'\\' => s.push('\\'),
                                b'n' => s.push('\n'),
                                b't' => s.push('\t'),
                                b'r' => s.push('\r'),
                                other => {
                                    s.push('\\');
                                    s.push(other as char);
                                }
                            }
                            if next == b'\n' {
                                line += 1;
                            }
                            i += 2;
                            continue;
                        }
                    }
                    if c == b'"' {
                        closed = true;
                        i += 1;
                        break;
                    }
                    if c == b'\n' {
                        line += 1;
                    }
                    if let Some(ch) = text[i..].chars().next() {
                        s.push(ch);
                        i += ch.len_utf8();
                    } else {
                        break;
                    }
                }
                if !closed {
                    errors.push(format!("unclosed quote starting at line {start_line}"));
                }
                toks.push(Tok::Word(s));
            }
            c if c.is_ascii_whitespace() => i += 1,
            _ => {
                let start = i;
                let ends = |i: usize| i >= bytes.len() || bytes[i].is_ascii_whitespace() || matches!(bytes[i], b'{' | b'}' | b'"') || (bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/'));
                while !ends(i) {
                    i += 1;
                }
                toks.push(Tok::Word(text[start..i].to_string()));
            }
        }
    }
    (toks, errors)
}

/// Parse a KeyValues1 localization file, extracting `"Tokens" { ... }`.
pub fn parse(bytes: &[u8]) -> LocFile {
    let text = match decode_text(bytes) {
        Ok(t) => t,
        Err(e) => {
            return LocFile { errors: vec![e.to_string()], ..LocFile::default() };
        }
    };
    let (toks, mut errors) = lex(&text);
    let mut file = LocFile::default();
    let mut depth = 0usize;
    let mut tokens_depth: Option<usize> = None;
    let mut i = 0usize;
    let is_cond = |s: &str| s.starts_with('[') && s.ends_with(']');
    while i < toks.len() {
        match &toks[i] {
            Tok::Open => {
                depth += 1;
                i += 1;
            }
            Tok::Close => {
                if depth == 0 {
                    errors.push("unexpected closing brace '}'".into());
                } else {
                    if tokens_depth == Some(depth) {
                        tokens_depth = None;
                    }
                    depth -= 1;
                }
                i += 1;
            }
            Tok::Word(w) => {
                if tokens_depth.is_none() && w.eq_ignore_ascii_case("tokens") && toks.get(i + 1) == Some(&Tok::Open) {
                    file.has_tokens = true;
                    depth += 1;
                    tokens_depth = Some(depth);
                    i += 2;
                    continue;
                }
                if tokens_depth == Some(depth) {
                    if let Some(Tok::Word(val)) = toks.get(i + 1) {
                        let low = w.to_ascii_lowercase();
                        if file.tokens.contains_key(&low) {
                            file.duplicates.push(w.clone());
                        }
                        file.tokens.insert(low, (w.clone(), val.clone()));
                        i += 2;
                        // skip optional platform/language condition token such as `[$WIN32]` or `[english]`
                        if matches!(toks.get(i), Some(Tok::Word(c)) if is_cond(c)) {
                            i += 1;
                        }
                        continue;
                    }
                }
                i += 1;
            }
        }
    }
    if depth != 0 {
        errors.push(format!("{depth} unclosed brace(s) '{{'"));
    }
    file.errors = errors;
    file
}

/// Extract sorted Source 2 format placeholders (`{s:name}`, `{d:count}`, `%s1`, `%s`, `%d`).
pub fn placeholders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'{' && bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic) && bytes.get(i + 2) == Some(&b':') {
            if let Some(end) = bytes[i + 3..].iter().position(|&b| b == b'}') {
                if end > 0 && bytes[i + 3..i + 3 + end].iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') {
                    out.push(text[i..=i + 3 + end].to_ascii_lowercase());
                    i += 4 + end;
                    continue;
                }
            }
        } else if bytes[i] == b'%' && matches!(bytes.get(i + 1), Some(b's' | b'd')) {
            let mut end = i + 2;
            while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                end += 1;
            }
            if !bytes.get(end).is_some_and(u8::is_ascii_alphabetic) {
                out.push(text[i..end].to_ascii_lowercase());
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out.sort();
    out
}

/// What differs between a mod's localization file and Valve's file at the same path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drift {
    pub errors: Vec<String>,
    pub duplicates: Vec<String>,
    /// Original keys present in Valve's file and absent in the mod's copy.
    pub missing: Vec<String>,
    /// `(original_key, valve_placeholders, mod_placeholders)` where placeholders differ.
    pub placeholder_mismatches: Vec<(String, Vec<String>, Vec<String>)>,
    /// `(original_key, tags)` where an added or modified token introduces non-HTML `<...>` markup that Panorama hides.
    pub bad_tags: Vec<(String, Vec<String>)>,
}

/// Real HTML/Panorama formatting tags accepted in Source 2 localization strings.
const HTML_TAGS: &[&str] = &[
    "a", "b", "br", "child", "div", "em", "font", "h1", "h2", "h3", "h4", "h5", "h6", "i", "img", "label", "li", "p", "panel", "s", "span", "strong", "u",
];

/// Extract sorted non-HTML `<tag>` / `<stage direction>` sequences from a localization value.
/// Panorama parses `<...>` as markup and hides unknown tags (e.g. `<battle cry>` or `<tchk>` render invisible);
/// real Valve HTML/Panorama tags (`<span>`, `<br/>`, `<b>`, `<i>`, `<a>`, `<panel>`, `<child>`) are ignored.
pub fn unknown_tags(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let mut j = i + 1;
            if bytes.get(j) == Some(&b'/') {
                j += 1;
            }
            if bytes.get(j).is_some_and(u8::is_ascii_alphabetic) {
                let limit = (i + 120).min(bytes.len());
                if let Some(rel) = bytes[j..limit].iter().position(|&b| b == b'>') {
                    let close = j + rel;
                    let name_end = bytes[j..close]
                        .iter()
                        .position(|b| b.is_ascii_whitespace() || *b == b'/')
                        .map_or(close, |k| j + k);
                    let name = text[j..name_end].to_ascii_lowercase();
                    if !HTML_TAGS.contains(&name.as_str()) {
                        out.push(text[i..=close].to_ascii_lowercase());
                    }
                    i = close + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out.sort();
    out.dedup();
    out
}

pub fn compare(ours: &LocFile, valve: Option<&LocFile>) -> Drift {
    let mut d = Drift {
        errors: ours.errors.clone(),
        duplicates: ours.duplicates.clone(),
        ..Drift::default()
    };
    if let Some(v) = valve {
        for (low, (orig_k, v_val)) in &v.tokens {
            match ours.tokens.get(low) {
                None => d.missing.push(orig_k.clone()),
                Some((_, o_val)) if o_val != v_val => {
                    let vp = placeholders(v_val);
                    let op = placeholders(o_val);
                    if vp != op {
                        d.placeholder_mismatches.push((orig_k.clone(), vp, op));
                    }
                    let vtags = unknown_tags(v_val);
                    let added_bad: Vec<String> = unknown_tags(o_val).into_iter().filter(|t| !vtags.contains(t)).collect();
                    if !added_bad.is_empty() {
                        d.bad_tags.push((orig_k.clone(), added_bad));
                    }
                }
                Some(_) => {}
            }
        }
        for (low, (orig_k, o_val)) in &ours.tokens {
            if !v.tokens.contains_key(low) {
                let bad = unknown_tags(o_val);
                if !bad.is_empty() {
                    d.bad_tags.push((orig_k.clone(), bad));
                }
            }
        }
    } else {
        for (orig_k, o_val) in ours.tokens.values() {
            let bad = unknown_tags(o_val);
            if !bad.is_empty() {
                d.bad_tags.push((orig_k.clone(), bad));
            }
        }
    }
    d
}

/// Whether `path` is a localization text file under `resource/localization/`.
pub fn is_localization_path(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    p.starts_with("resource/localization/") && p.ends_with(".txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_utf8_and_utf16le_tokens_with_escapes_and_conditions() {
        let txt = "\"lang\"\n{\n\t\"Language\" \"English\"\n\t\"Tokens\"\n\t{\n\t\t// comment\n\t\t\"Hero_Name\" \"Lash \\\"One\\\"\" [$WIN32]\n\t\t\"Ability_Desc\" \"Deals {d:dmg} to {s:target} (%s1)\"\n\t\t\"hero_name\" \"Dup\"\n\t}\n}\n";
        let f = parse(txt.as_bytes());
        assert!(f.has_tokens && f.errors.is_empty(), "{f:?}");
        assert_eq!(f.tokens.len(), 2);
        assert_eq!(f.duplicates, vec!["hero_name"]);
        assert_eq!(placeholders(&f.tokens["ability_desc"].1), vec!["%s1", "{d:dmg}", "{s:target}"]);
        // UTF-16LE with BOM
        let mut u16b = vec![0xFF, 0xFE];
        for c in txt.encode_utf16() {
            u16b.extend_from_slice(&c.to_le_bytes());
        }
        assert_eq!(parse(&u16b).tokens.len(), 2);
    }

    #[test]
    fn detects_syntax_errors_missing_tokens_and_placeholder_drift() {
        let valve = parse(br#""lang" { "Tokens" { "A" "Hi {s:who}" "B" "New patch string" } }"#);
        let modf = parse(br#""lang" { "Tokens" { "A" "Hi there" } }"#);
        let d = compare(&modf, Some(&valve));
        assert_eq!(d.missing, vec!["B"]);
        assert_eq!(d.placeholder_mismatches.len(), 1);
        assert_eq!(d.placeholder_mismatches[0].0, "A");
        // syntax errors
        let broken = parse(br#""lang" { "Tokens" { "A" "unclosed }"#);
        assert!(!broken.errors.is_empty(), "{broken:?}");
    }

    #[test]
    fn ignores_non_placeholder_percents_and_braces() {
        assert!(placeholders("50% slower, {foo}, 100%").is_empty());
    }

    #[test]
    fn flags_added_non_html_tags_without_nagging_on_html_or_stock_lines() {
        assert!(unknown_tags("<span class=\"hi\">Deals <b>5</b><br/>damage</span> and 3 < 5").is_empty());
        assert_eq!(unknown_tags("Wait... <tchk> [sigh] <battle cry>"), vec!["<battle cry>", "<tchk>"]);
        let valve = parse(br#""lang" { "Tokens" { "Stock" "<laughs>" "Edited" "Move some meds" } }"#);
        let modf = parse(br#""lang" { "Tokens" { "Stock" "<laughs>" "Edited" "Wait, <tchk> move some meds" "New" "<sigh>" } }"#);
        let d = compare(&modf, Some(&valve));
        assert_eq!(d.bad_tags, vec![("Edited".into(), vec!["<tchk>".into()]), ("New".into(), vec!["<sigh>".into()])]);
    }
}
