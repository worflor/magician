//! What the labels are written with: JSON laid out for reading, and the texts that go in every set.

/// A text of ours with plain line ends, whatever the checkout it was built from uses: the set's bytes never depend on it.
pub(crate) fn text(t: &str) -> String {
    t.replace("\r\n", "\n")
}

/// `score.py`: compares a tool's answers with the labels.
pub fn score_py() -> String {
    text(include_str!("../text/score.py"))
}

/// The same JSON with one field to a line, two spaces a level; a list of plain values stays on its line.
pub fn pretty(json: &str) -> String {
    let (mut out, mut depth, mut quoted, mut escaped) = (String::new(), 0usize, false, false);
    let chars: Vec<char> = json.chars().collect();
    let mut flat = 0usize; // how deep inside a list that stays on its line
    for (i, &c) in chars.iter().enumerate() {
        if quoted {
            out.push(c);
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        let line = |out: &mut String, depth: usize| {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        };
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            '[' | '{' if flat > 0 => {
                flat += 1;
                out.push(c);
            }
            ']' | '}' if flat > 0 => {
                flat -= 1;
                out.push(c);
            }
            '[' if !holds_object(&chars[i + 1..]) => {
                flat = 1;
                out.push(c);
            }
            '[' | '{' => {
                depth += 1;
                out.push(c);
                line(&mut out, depth);
            }
            ']' | '}' => {
                // text that closes what it never opened is laid out as far as it goes
                depth = depth.saturating_sub(1);
                line(&mut out, depth);
                out.push(c);
            }
            ',' if flat > 0 => out.push_str(", "),
            ',' => {
                out.push(c);
                line(&mut out, depth);
            }
            ':' => out.push_str(": "),
            _ => out.push(c),
        }
    }
    out.push('\n');
    out
}

/// Whether an object is among the things in the list that starts `rest`, at any depth. A bracket in a string is text.
fn holds_object(rest: &[char]) -> bool {
    let (mut open, mut quoted, mut escaped) = (0usize, false, false);
    for &c in rest {
        if quoted {
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '"' => quoted = true,
            '{' => return true,
            '[' => open += 1,
            ']' if open == 0 => break,
            ']' => open -= 1,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bracket_inside_a_string_does_not_end_the_list_around_it() {
        assert_eq!(pretty(r#"["]",{"a":1}]"#), "[\n  \"]\",\n  {\n    \"a\": 1\n  }\n]\n");
        assert_eq!(pretty(r#"{"a":["{"]}"#), "{\n  \"a\": [\"{\"]\n}\n");
        assert_eq!(pretty(r#"[[1],{"a":2}]"#), "[\n  [1],\n  {\n    \"a\": 2\n  }\n]\n");
    }

    #[test]
    fn text_that_is_not_json_is_laid_out_without_a_panic() {
        for t in ["]", "}}", "{]]", "[\"", "\\"] {
            pretty(t);
        }
    }

    #[test]
    fn pretty_json_keeps_strings_whole_and_short_lists_on_a_line() {
        let t = pretty(r#"{"a":[1,2],"b":[{"c":"x, {y}: \"z\\"}],"d":[],"e":null}"#);
        assert_eq!(t, "{\n  \"a\": [1, 2],\n  \"b\": [\n    {\n      \"c\": \"x, {y}: \\\"z\\\\\"\n    }\n  ],\n  \"d\": [],\n  \"e\": null\n}\n");
    }
}
