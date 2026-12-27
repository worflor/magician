//! TOML as far as a `mod.toml` needs it: tables, keys, texts of all four kinds, lists over several lines, `{ }` tables,
//! numbers, dates and comments, each value with where it stands in the file. No dependency, and one reader for
//! everything that opens a manifest, so two commands never read two different mods out of one file.
//!
//! A line that can't be read is kept as the file's problem and passed over; the rest is read. What to do about a problem
//! is the caller's to decide.

use std::ops::Range;

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Text(String),
    /// A number or a date, as written.
    Number(String),
    Truth(bool),
    List(Vec<Value>),
    Table(Vec<(String, Value)>),
    /// It could not be read, and why.
    Unread(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    /// The table it is in: `mod`, `a.b`, `""` above every table, `clip#2` in the second `[[clip]]`.
    pub table: String,
    pub key: String,
    pub value: Value,
    /// Where its line starts, in bytes.
    pub at: usize,
    /// Where the value stands, in bytes.
    pub span: Range<usize>,
}

#[derive(Default, Debug)]
pub struct Doc {
    pub entries: Vec<Entry>,
    /// Every `[table]` line but the `[[...]]` ones, with where it starts.
    pub tables: Vec<(String, usize)>,
    /// The first thing that is not TOML: where, and what is wrong.
    pub problem: Option<Bad>,
}

pub type Bad = (usize, String);

/// The 1-based line a byte of a text is on.
pub fn line(text: &str, at: usize) -> usize {
    text.as_bytes()[..at.min(text.len())].iter().filter(|b| **b == b'\n').count() + 1
}

impl Doc {
    pub fn get(&self, table: &str, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.table == table && e.key == key)
    }
}

/// Lists inside lists deeper than any person writes.
const DEEP: usize = 32;
/// Lines that can't be read before the file is given up on: it is something else.
const ENOUGH: usize = 100;

pub fn read(all: &str) -> Doc {
    let mut r = Reader { all, at: 0 };
    // a byte-order mark (Notepad, PowerShell 5) is not part of the text
    r.eat("\u{feff}");
    let mut doc = Doc::default();
    let (mut table, mut nth, mut wrong) = (String::new(), 0, 0);
    loop {
        r.blank();
        if r.peek().is_none() || wrong == ENOUGH {
            return doc;
        }
        let at = r.at;
        let mut key = None;
        if let Err(bad) = r.statement(&mut doc, &mut table, &mut nth, &mut key) {
            if let Some((key, from)) = key {
                doc.push(&table, key, Value::Unread(bad.1.clone()), at, from..from);
            }
            doc.problem.get_or_insert(bad);
            wrong += 1;
            // the next line is read as if this one were right
            r.at = at;
            r.skip(|c| c != '\n');
        }
    }
}

impl Doc {
    fn push(&mut self, table: &str, path: Vec<String>, value: Value, at: usize, span: Range<usize>) {
        let mut path: Vec<String> = (!table.is_empty()).then(|| table.to_string()).into_iter().chain(path).collect();
        let key = path.pop().unwrap_or_default();
        let table = path.join(".");
        // `mod = { slug = "x" }` is `[mod]` on one line
        if let Value::Table(inner) = &value {
            let under = if table.is_empty() { key.clone() } else { format!("{table}.{key}") };
            for (k, v) in inner {
                self.push(&under, k.split('.').map(str::to_string).collect(), v.clone(), at, span.clone());
            }
        }
        self.entries.push(Entry { table, key, value, at, span });
    }
}

struct Reader<'a> {
    all: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.all[self.at..]
    }
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }
    fn bad<T>(&self, why: impl Into<String>) -> Result<T, Bad> {
        Err((self.at, why.into()))
    }
    fn skip(&mut self, what: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let n = rest.find(|c| !what(c)).unwrap_or(rest.len());
        self.at += n;
        &rest[..n]
    }
    fn spaces(&mut self) {
        self.skip(|c| matches!(c, ' ' | '\t'));
    }
    fn eat(&mut self, what: &str) -> bool {
        let there = self.rest().starts_with(what);
        self.at += if there { what.len() } else { 0 };
        there
    }
    /// The start of what is left of the line, to quote.
    fn shown(&self) -> String {
        self.rest().lines().next().unwrap_or("").trim().chars().take(40).collect()
    }
    /// Spaces and comments, over as many lines as there are.
    fn blank(&mut self) {
        loop {
            self.skip(char::is_whitespace);
            if self.peek() != Some('#') {
                return;
            }
            self.skip(|c| c != '\n');
        }
    }
    /// Nothing but a comment is left on the line.
    fn end_of_line(&mut self, after: &str) -> Result<(), Bad> {
        self.skip(|c| matches!(c, ' ' | '\t' | '\r'));
        match self.peek() {
            None | Some('\n' | '#') => Ok(()),
            Some(_) => self.bad(format!("`{}` after {after}", self.shown())),
        }
    }

    fn statement(&mut self, doc: &mut Doc, table: &mut String, nth: &mut usize, key: &mut Option<(Vec<String>, usize)>) -> Result<(), Bad> {
        let at = self.at;
        if self.eat("[") {
            let many = self.eat("[");
            let name = self.path()?.join(".");
            if name.is_empty() || !self.eat(if many { "]]" } else { "]" }) {
                return Err((at, format!("`{}`: a table's name is letters, digits, - and _, then its closing ]", self.all[at..].lines().next().unwrap_or("").trim().chars().take(40).collect::<String>())));
            }
            self.end_of_line(&format!("[{name}]"))?;
            *table = if many {
                *nth += 1;
                format!("{name}#{nth}")
            } else {
                doc.tables.push((name.clone(), at));
                name
            };
            return Ok(());
        }
        let path = self.path()?;
        if path.iter().all(String::is_empty) || !self.eat("=") {
            self.at = at;
            return self.bad(format!("`{}` is not a line of TOML: a line is `key = \"value\"`, a `[table]` or a `# comment`", self.shown()));
        }
        self.spaces();
        let from = self.at;
        *key = Some((path.clone(), from));
        let value = self.value(0)?;
        let span = from..self.at;
        self.end_of_line(&format!("{}'s value", path.join(".")))?;
        doc.push(table, path, value, at, span);
        Ok(())
    }

    /// `key`, `"key"` or `a.b`, with the spaces around it.
    fn path(&mut self) -> Result<Vec<String>, Bad> {
        let mut out = Vec::new();
        loop {
            self.spaces();
            out.push(if matches!(self.peek(), Some('"' | '\'')) { self.text()? } else { self.skip(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).to_string() });
            self.spaces();
            if !self.eat(".") {
                return Ok(out);
            }
        }
    }

    fn text(&mut self) -> Result<String, Bad> {
        let begun = self.at;
        let quote = self.rest().get(..1).unwrap_or("");
        let long = quote.repeat(3);
        let many = self.eat(&long);
        if many {
            // the line break right after the quotes is not part of the text
            let _ = self.eat("\r\n") || self.eat("\n");
        } else {
            self.at += 1;
        }
        let mut out = String::new();
        loop {
            if self.eat(if many { &long } else { quote }) {
                return Ok(out);
            }
            match self.next() {
                None if many => return Err((begun, format!("a {long} text that is never closed"))),
                None | Some('\n') if !many => return Err((begun, format!("a text that is not closed: it needs its {quote} on the same line"))),
                Some('\\') if quote == "\"" => {
                    let at = self.at - 1;
                    out.extend(self.escape(many).ok_or_else(|| (at, "a backslash in \"...\" starts an escape: write \\\\ for one, use / in a path, or put the text in '...'".to_string()))?);
                }
                Some(c) => out.push(c),
                None => {}
            }
        }
    }

    /// What stands after a backslash: one character, or none for a line that goes on.
    fn escape(&mut self, many: bool) -> Option<Option<char>> {
        Some(Some(match self.next()? {
            'b' => '\u{8}',
            't' => '\t',
            'n' => '\n',
            'f' => '\u{c}',
            'r' => '\r',
            c @ ('"' | '\\') => c,
            c @ ('u' | 'U') => {
                let digits = self.rest().get(..if c == 'u' { 4 } else { 8 }).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
                self.at += digits.len();
                char::from_u32(u32::from_str_radix(digits, 16).ok()?)?
            }
            c if many && c.is_whitespace() => {
                self.skip(char::is_whitespace);
                return Some(None);
            }
            _ => return None,
        }))
    }

    fn value(&mut self, deep: usize) -> Result<Value, Bad> {
        if deep > DEEP {
            return self.bad("lists inside lists, too deep to read");
        }
        let begun = self.at;
        match self.peek() {
            Some('"' | '\'') => self.text().map(Value::Text),
            Some('[') => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.blank();
                    if self.eat("]") {
                        return Ok(Value::List(items));
                    }
                    if self.peek().is_some() {
                        items.push(self.value(deep + 1)?);
                        self.blank();
                    }
                    if self.peek().is_none() {
                        return Err((begun, "a list that is never closed: it needs its ]".into()));
                    }
                    if !self.eat(",") && self.peek() != Some(']') {
                        return self.bad(format!("`{}` in a list: its items need a comma between them, and the list its ]", self.shown()));
                    }
                }
            }
            Some('{') => {
                self.at += 1;
                let mut inner = Vec::new();
                loop {
                    self.spaces();
                    if self.eat("}") {
                        return Ok(Value::Table(inner));
                    }
                    let path = self.path()?;
                    if path.iter().all(String::is_empty) || !self.eat("=") {
                        return Err((begun, "a { } table that is not closed on its line, or holds something other than `key = value`".into()));
                    }
                    self.spaces();
                    inner.push((path.join("."), self.value(deep + 1)?));
                    self.spaces();
                    if !self.eat(",") && self.peek() != Some('}') {
                        return self.bad("a { } table's entries need a comma between them, and all of them on one line");
                    }
                }
            }
            _ => {
                let word = self.skip(|c| !c.is_whitespace() && !matches!(c, ',' | ']' | '}' | '#'));
                let bare = word.trim_start_matches(['+', '-']);
                match word {
                    "true" | "false" => Ok(Value::Truth(word == "true")),
                    "" => Err((begun, "a key with no value".into())),
                    _ if bare.starts_with(|c: char| c.is_ascii_digit()) || matches!(bare, "inf" | "nan") => {
                        // a date may have a space before its time
                        if word.len() == 10 && word.matches('-').count() == 2 && self.rest().starts_with(' ') && self.rest()[1..].starts_with(|c: char| c.is_ascii_digit()) {
                            self.at += 1;
                            self.skip(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | 'Z' | '+' | '-'));
                        }
                        Ok(Value::Number(self.all[begun..self.at].to_string()))
                    }
                    _ => Err((begun, format!("{word} needs quotes around it"))),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(d: &Doc, table: &str, key: &str) -> String {
        match d.get(table, key).map(|e| &e.value) {
            Some(Value::Text(t)) => t.clone(),
            other => panic!("[{table}] {key}: {other:?} in {d:?}"),
        }
    }

    #[test]
    fn every_way_to_write_a_value_reads() {
        let d = read("\u{feff}top = 1\r\n[ mod ]  # a note\r\nslug = \"a\\\"b \\\\ \\u00e9 #1\"  # two\r\nraw = 'C:\\new'\r\n\"quoted key\" = 'q'\r\npaks = [\r\n  \"a\", # one\r\n  'b',\r\n]\r\nlong = \"\"\"\r\none \\\r\n   line \"\" \"\"\"\r\nwhen = 2026-12-27 10:00:00Z\r\non = true\r\n[regions]\r\nmirror = { see = \"m\", keep.it = 'k' }\r\n[[clip]]\r\nname = \"a\"\r\n[[clip]]\r\nname = \"b\"\r\n");
        assert_eq!(d.problem, None);
        assert_eq!((text(&d, "mod", "slug").as_str(), text(&d, "mod", "raw").as_str(), text(&d, "mod", "quoted key").as_str()), ("a\"b \\ \u{e9} #1", "C:\\new", "q"));
        assert_eq!(d.get("mod", "paks").unwrap().value, Value::List(vec![Value::Text("a".into()), Value::Text("b".into())]));
        assert_eq!(text(&d, "mod", "long"), "one line \"\" ");
        assert_eq!(d.get("mod", "when").unwrap().value, Value::Number("2026-12-27 10:00:00Z".into()));
        assert_eq!((d.get("mod", "on").unwrap().value.clone(), d.get("", "top").unwrap().value.clone()), (Value::Truth(true), Value::Number("1".into())));
        assert_eq!((text(&d, "regions.mirror", "see"), text(&d, "regions.mirror.keep", "it")), ("m".into(), "k".into()));
        assert_eq!((text(&d, "clip#1", "name"), text(&d, "clip#2", "name")), ("a".into(), "b".into()));
        assert_eq!(d.tables.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["mod", "regions"]);
        // one table, three ways
        for t in ["[mod]\nslug = \"x\"\n", "mod.slug = \"x\"\n", "mod = { slug = \"x\" }\n", "[\"mod\"]\n\"slug\" = 'x'"] {
            assert_eq!(text(&read(t), "mod", "slug"), "x", "{t}");
        }
    }

    #[test]
    fn a_line_that_cannot_be_read_is_the_problem_and_the_rest_is_read() {
        let t = "[mod]\nslug = \"x\npaks = [\"a\",\nhero = \"hero_lash\"\n";
        let d = read(t);
        let (at, why) = d.problem.clone().unwrap();
        assert!(line(t, at) == 2 && why.contains("not closed"), "{why}");
        assert_eq!(text(&d, "mod", "hero"), "hero_lash");
        assert!(matches!(&d.get("mod", "slug").unwrap().value, Value::Unread(w) if w.contains("not closed")));
        let e = d.get("mod", "hero").unwrap();
        assert_eq!(&t[e.span.clone()], "\"hero_lash\"");
    }

    #[test]
    fn whatever_the_file_holds_it_ends() {
        let whole = "[mod]\nslug = \"x\\u00e9\"\npaks = [ { a = 'b', c = [1] }, \"\"\"x\"\"\" ] # \u{e9}\n[[a]]\nb.c = -1\n";
        for n in (0..=whole.len()).filter(|n| whole.is_char_boundary(*n)) {
            read(&whole[..n]);
            read(&whole[n..]);
        }
        for t in ["[".repeat(50_000), format!("a = {}", "[".repeat(50_000)), "a = [\n".repeat(20_000), "\"".repeat(50_000), format!("a = {}", "{b=".repeat(20_000))] {
            assert!(read(&t).problem.is_some());
        }
    }
}
