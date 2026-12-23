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
            '[' if !chars[i + 1..].iter().take_while(|&&x| x != ']').any(|&x| x == '{') => {
                flat = 1;
                out.push(c);
            }
            '[' | '{' => {
                depth += 1;
                out.push(c);
                line(&mut out, depth);
            }
            ']' | '}' => {
                depth -= 1;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_json_keeps_strings_whole_and_short_lists_on_a_line() {
        let t = pretty(r#"{"a":[1,2],"b":[{"c":"x, {y}: \"z\\"}],"d":[],"e":null}"#);
        assert_eq!(t, "{\n  \"a\": [1, 2],\n  \"b\": [\n    {\n      \"c\": \"x, {y}: \\\"z\\\\\"\n    }\n  ],\n  \"d\": [],\n  \"e\": null\n}\n");
    }
}
