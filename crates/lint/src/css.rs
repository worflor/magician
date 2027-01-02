//! Panorama CSS (`.vcss_c`) static checks (`M193`).
//!
//! Source 2's Panorama stylesheet parser accepts a subset of CSS and silently drops or rejects web-CSS
//! constructs that the CSDK compiler still writes into `.vcss_c`. Every pattern checked here was verified
//! at `0 / 463` across Valve's stock build `6969` `.vcss_c` files (after stripping `/* ... */` comments
//! and string literals) and observed in real bug fixes or live releases of community HUD mods:
//!
//! - `!important` (silently rejected/dropped by Panorama's CSS parser);
//! - `hittest` / `hittestchildren` (XML attributes, not CSS properties);
//! - `pointer-events`, `justify-content`, `align-items`, `flex-direction`, `gap`, `float`, and web
//!   `top`/`bottom`/`left`/`right` offsets;
//! - CSS-wide `unset` values;
//! - `display: flex|grid|inline-flex|block|inline-block` and `position: absolute|relative|fixed|sticky`.

use std::collections::BTreeSet;

/// A single invalid Panorama CSS construct found in a stylesheet, with a short actionable description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub kind: &'static str,
    pub detail: String,
}

/// Extract the CSS text payload from a compiled `.vcss_c` resource (or return `None` when not readable text).
pub fn body(data: &[u8]) -> Option<&str> {
    let r = resource::parse(data).ok()?;
    let d = resource::block_bytes(data, r.block(b"DATA")?);
    if d.is_empty() {
        return None;
    }
    if !d.contains(&0) {
        return std::str::from_utf8(d).ok();
    }
    let names = u16::from_le_bytes([*d.get(4)?, *d.get(5)?]);
    let mut at = 6usize;
    for _ in 0..names {
        let end = d.get(at..)?.iter().position(|&c| c == 0)?;
        at = at.checked_add(end + 1 + 8)?;
    }
    std::str::from_utf8(d.get(at..)?).ok()
}

/// Strip `/* ... */` comments and replace quoted string literals with `""` so prose and URLs never trigger findings.
fn strip_comments_and_strings(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(' ');
        } else if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str("\"\"");
        } else if let Some(ch) = css[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Check Panorama CSS text (after comment/string stripping) for invalid web-CSS constructs (`0 / 463` on Valve build `6969`).
pub fn check_text(css: &str) -> Vec<Issue> {
    let clean = strip_comments_and_strings(css);
    let mut seen: BTreeSet<&'static str> = BTreeSet::new();
    let mut out = Vec::new();
    let mut record = |kind: &'static str, detail: String| {
        if seen.insert(kind) {
            out.push(Issue { kind, detail });
        }
    };

    // Walk every declaration inside `{ ... }` blocks (skipping top-level selectors and `@keyframes` headers).
    let mut in_block = 0usize;
    let mut start = 0usize;
    let bytes = clean.as_bytes();
    let mut i = 0usize;
    while i <= bytes.len() {
        let ch = bytes.get(i).copied();
        match ch {
            Some(b'{') => {
                in_block += 1;
                start = i + 1;
            }
            Some(b';' | b'}') | None => {
                if in_block > 0 {
                    let decl = clean[start..i].trim();
                    if let Some((raw_prop, raw_val)) = decl.split_once(':') {
                        let prop = raw_prop.trim().to_ascii_lowercase();
                        let val_raw = raw_val.trim();
                        let val = val_raw.to_ascii_lowercase();
                        if val.contains("!important") && is_important_token(&val) {
                            record("!important", format!("uses `!important` on `{prop}` (Panorama silently rejects/drops `!important` declarations; raise selector specificity instead)"));
                        }
                        if matches!(prop.as_str(), "hittest" | "hittestchildren") {
                            record("hittest-in-css", format!("sets `{prop}` in CSS (it is an XML panel attribute or JS property, not CSS)"));
                        } else if prop == "pointer-events" {
                            record("pointer-events", "sets `pointer-events` (not supported in Panorama CSS; use `hittest=\"false\"` in XML or JS)".into());
                        } else if matches!(prop.as_str(), "justify-content" | "align-items" | "flex-direction" | "gap" | "float" | "top" | "bottom" | "left" | "right") {
                            record(
                                match prop.as_str() {
                                    "justify-content" => "justify-content",
                                    "align-items" => "align-items",
                                    "flex-direction" => "flex-direction",
                                    "gap" => "gap",
                                    "float" => "float",
                                    _ => "web-edge-offset",
                                },
                                format!("uses web-CSS `{prop}` (unsupported in Panorama; use `flow-children`, `align`, `margin`, or `position: <x> <y> <z>`)"),
                            );
                        }
                        let first_word = val.split_ascii_whitespace().next().unwrap_or("");
                        if first_word == "unset" {
                            record("unset", format!("uses `unset` on `{prop}` (Panorama rejects CSS-wide `unset`; use an explicit value like `auto`, `none`, or `clip`)"));
                        } else if prop == "display" && matches!(first_word, "flex" | "grid" | "inline-flex" | "block" | "inline-block") {
                            record("display-web", format!("uses `display: {first_word}` (unsupported in Panorama; use `flow-children`)"));
                        } else if prop == "position" && matches!(first_word, "absolute" | "relative" | "fixed" | "sticky") {
                            record("position-web", format!("uses `position: {first_word}` (unsupported in Panorama; use `align`/`margin` or 3-length `position`)"));
                        }
                    }
                }
                if ch == Some(b'}') {
                    in_block = in_block.saturating_sub(1);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn is_important_token(val_lower: &str) -> bool {
    let mut from = 0usize;
    while let Some(rel) = val_lower[from..].find("!important") {
        let at = from + rel;
        let after = val_lower.as_bytes().get(at + "!important".len());
        if !after.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_') {
            return true;
        }
        from = at + "!important".len();
    }
    false
}

/// Check a compiled `.vcss_c` resource for invalid Panorama CSS constructs.
pub fn check_compiled(data: &[u8]) -> Vec<Issue> {
    body(data).map(check_text).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_invalid_panorama_css_and_ignores_comments_strings_and_valid_rules() {
        let css = r#"
            /* !important pointer-events: none; position: relative; */
            .Valid {
                vertical-align: middle;
                z-index: 5;
                margin-top: 4px;
                opacity-mask: none;
                background-image: url("s2r://panorama/images/pointer-events/important.vtex");
                position: 10px 20px 0px;
                flow-children: down;
            }
            .Bad {
                visibility: collapse !important;
                hittest: false;
                pointer-events: none;
                height: unset;
                display: flex;
                position: relative;
                justify-content: center;
                left: 12px;
            }
        "#;
        let found: Vec<&str> = check_text(css).into_iter().map(|i| i.kind).collect();
        for expected in ["!important", "hittest-in-css", "pointer-events", "unset", "display-web", "position-web", "justify-content", "web-edge-offset"] {
            assert!(found.contains(&expected), "missing {expected} in {found:?}");
        }
        let clean = r#".Ok { vertical-align: middle; z-index: 2; margin-left: 10px; opacity-mask: none; }"#;
        assert!(check_text(clean).is_empty(), "{:?}", check_text(clean));
    }

    #[test]
    fn reads_compiled_vcss_data_block() {
        let css = b".A { visibility: collapse !important; }";
        let mut data = vec![0u8; 6];
        data[4..6].copy_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(css);
        let res = resource::synth_with(&[], &[(*b"DATA", data)]);
        assert_eq!(check_compiled(&res).iter().map(|i| i.kind).collect::<Vec<_>>(), vec!["!important"]);
    }
}
