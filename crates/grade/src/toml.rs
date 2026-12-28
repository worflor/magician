//! TOML as far as a `mod.toml` needs it: tables, keys, texts of all four kinds, lists over several lines, `{ }` tables,
//! numbers, dates and comments, each value with where it stands in the file. No dependency, and one reader for
//! everything that opens a manifest, so two commands never read two different mods out of one file.
//!
//! A line that can't be read is kept as the file's problem and passed over; the rest is read. What to do about a problem
//! is the caller's to decide. A key or table set twice is a problem too, and both are still read.

use std::collections::BTreeMap;
use std::ops::Range;

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Text(String),
    /// A number or a date, as written.
    Number(String),
    Truth(bool),
    List(Vec<Value>),
    /// `{ }`: each key as its dotted parts.
    Table(Vec<(Vec<String>, Value)>),
    /// It could not be read, and why.
    Unread(String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    /// The table it is in: `mod`, `a.b`, `""` above every table, `clip#2` in the second `[[clip]]`. A part that is empty
    /// or holds a dot keeps its quotes (`a."b.c"`), so that no two tables share a name.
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
    let (mut table, mut nth, mut wrong) = (Table::default(), 0, 0);
    let mut names = Names::default();
    loop {
        if let Err(bad) = r.blank() {
            doc.problem.get_or_insert(bad);
            wrong += 1;
            continue;
        }
        if r.peek().is_none() || wrong == ENOUGH {
            return doc;
        }
        let at = r.at;
        let mut key = None;
        if let Err(bad) = r.statement(&mut doc, &mut names, &mut table, &mut nth, &mut key) {
            if let Some((key, from)) = key {
                doc.push(&table.name, key, Value::Unread(bad.1.clone()), at, from..from);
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
    fn push(&mut self, table: &str, mut path: Vec<String>, value: Value, at: usize, span: Range<usize>) {
        let key = path.pop().unwrap_or_default();
        let table = under(table, &path);
        // `mod = { slug = "x" }` is `[mod]` on one line
        if let Value::Table(inner) = &value {
            let under = under(&table, std::slice::from_ref(&key));
            for (k, v) in inner {
                self.push(&under, k.clone(), v.clone(), at, span.clone());
            }
        }
        self.entries.push(Entry { table, key, value, at, span });
    }
}

/// A table's name with more parts after it.
fn under(table: &str, parts: &[String]) -> String {
    let mut name = table.to_string();
    for part in parts {
        if !name.is_empty() {
            name.push('.');
        }
        // (`clip#2` is the second `[[clip]]`)
        if part.is_empty() || part.contains(['.', '#']) {
            name = name + "\"" + part + "\"";
        } else {
            name += part;
        }
    }
    name
}

/// The table the lines being read are in.
#[derive(Default)]
struct Table {
    name: String,
    path: Spot,
}

/// Where a key or table is: its parts, each with the `[[...]]` element it is in (0 outside one).
type Spot = Vec<(String, usize)>;

#[derive(Clone, Copy, PartialEq)]
enum Named {
    Value,
    Header,
    /// Only on the way to a `[a.b]`.
    Implicit,
    /// Made by a dotted key.
    Dotted,
    /// `[[...]]`, and how many there are so far.
    Array(usize),
}

/// What a file (or one `{ }`) has named so far, each with where, for TOML's "once only".
#[derive(Default)]
struct Names(BTreeMap<Spot, (Named, usize)>);

impl Names {
    /// Takes in a `[table]` or `[[table]]`: where its keys go, and where it was named before if it may not be again.
    fn header(&mut self, path: &[String], many: bool, at: usize) -> (Spot, Option<usize>) {
        let mut spot = Spot::new();
        let mut before = None;
        for (i, part) in path.iter().enumerate() {
            spot.push((part.clone(), 0));
            let last = i + 1 == path.len();
            let (named, first) = self.0.entry(spot.clone()).or_insert((Named::Implicit, at));
            match (last, *named) {
                (false, Named::Value) => before = before.or(Some(*first)),
                (false, Named::Array(n)) => spot[i].1 = n,
                (false, _) => {}
                (true, Named::Implicit) if *first == at && many => *named = Named::Array(1),
                (true, Named::Implicit) if !many => (*named, *first) = (Named::Header, at),
                (true, Named::Array(n)) if many => *named = Named::Array(n + 1),
                (true, _) => before = before.or(Some(*first)),
            }
            if let (true, Named::Array(n)) = (last, *named) {
                spot[i].1 = n;
            }
        }
        (spot, before)
    }

    /// Takes in `a.b = ...` under `base`: where it was named before, if it may not be again.
    fn key(&mut self, base: &Spot, path: &[String], at: usize) -> Option<usize> {
        let mut spot = base.clone();
        for (i, part) in path.iter().enumerate() {
            spot.push((part.clone(), 0));
            if i + 1 == path.len() {
                return self.0.insert(spot, (Named::Value, at)).map(|(_, first)| first);
            }
            let (named, first) = self.0.entry(spot.clone()).or_insert((Named::Dotted, at));
            match *named {
                Named::Implicit => *named = Named::Dotted,
                Named::Dotted => {}
                _ => return Some(*first),
            }
        }
        None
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
    /// Spaces and line ends, as many as there are. TOML has two of each: other blanks of Unicode's, and a CR alone, are
    /// not among them, and Python's reader stops at one.
    fn lines(&mut self) {
        loop {
            self.spaces();
            if !self.eat("\n") && !self.eat("\r\n") {
                return;
            }
        }
    }
    /// Spaces and comments, over as many lines as there are.
    fn blank(&mut self) -> Result<(), Bad> {
        loop {
            self.lines();
            match self.peek() {
                Some('#') => self.comment()?,
                Some(c) if c.is_whitespace() => {
                    let at = self.at;
                    self.next();
                    return Err((at, format!("a blank that TOML has no use for (U+{:04X}): only spaces, tabs and line ends stand between things", u32::from(c))));
                }
                _ => return Ok(()),
            }
        }
    }
    /// A comment, up to its line's end. A control character in one is refused: a lone CR would hide what follows it.
    fn comment(&mut self) -> Result<(), Bad> {
        let begun = self.at;
        let line = self.skip(|c| c != '\n');
        let line = if self.peek().is_some() { line.strip_suffix('\r').unwrap_or(line) } else { line };
        match line.char_indices().find(|(_, c)| c.is_ascii_control() && *c != '\t') {
            Some((i, c)) => Err((begun + i, control(c, "comment"))),
            None => Ok(()),
        }
    }
    /// Nothing but a comment is left on the line.
    fn end_of_line(&mut self, after: &str) -> Result<(), Bad> {
        self.spaces();
        match self.peek() {
            None | Some('\n') => Ok(()),
            Some('#') => self.comment(),
            Some(_) if self.rest().starts_with("\r\n") => Ok(()),
            Some(_) => self.bad(format!("`{}` after {after}", self.shown())),
        }
    }

    fn statement(&mut self, doc: &mut Doc, names: &mut Names, table: &mut Table, nth: &mut usize, key: &mut Option<(Vec<String>, usize)>) -> Result<(), Bad> {
        let at = self.at;
        if self.eat("[") {
            let many = self.eat("[");
            let path = self.path()?;
            let Some(path) = path.filter(|_| self.eat(if many { "]]" } else { "]" })) else {
                return Err((at, format!("`{}`: a table's name is letters, digits, - and _, then its closing ]", self.all[at..].lines().next().unwrap_or("").trim().chars().take(40).collect::<String>())));
            };
            let name = under("", &path);
            self.end_of_line(&format!("[{name}]"))?;
            let (spot, before) = names.header(&path, many, at);
            if let Some(first) = before {
                doc.problem.get_or_insert_with(|| (at, format!("[{name}] is here a second time (line {} has it too): put its keys together", line(self.all, first))));
            }
            table.path = spot;
            table.name = if many {
                *nth += 1;
                format!("{name}#{nth}")
            } else {
                doc.tables.push((name.clone(), at));
                name
            };
            return Ok(());
        }
        let path = self.path()?;
        let Some(path) = path.filter(|_| self.eat("=")) else {
            self.at = at;
            return self.bad(format!("`{}` is not a line of TOML: a line is `key = \"value\"`, a `[table]` or a `# comment`", self.shown()));
        };
        self.spaces();
        let from = self.at;
        *key = Some((path.clone(), from));
        let value = self.value(0)?;
        let span = from..self.at;
        self.end_of_line(&format!("{}'s value", path.join(".")))?;
        if let Some(first) = names.key(&table.path, &path, at) {
            let twice = path.last().map_or("", String::as_str);
            doc.problem.get_or_insert_with(|| (at, format!("{twice} is set a second time (line {} sets it too)", line(self.all, first))));
        }
        doc.push(&table.name, path, value, at, span);
        Ok(())
    }

    /// `key`, `"key"` or `a.b`, with the spaces around it; `None` where that is not what stands here.
    fn path(&mut self) -> Result<Option<Vec<String>>, Bad> {
        let mut out = Vec::new();
        loop {
            self.spaces();
            // a key is one line: the two long kinds of text are values only
            if self.rest().starts_with("\"\"\"") || self.rest().starts_with("'''") || out.len() == DEEP {
                return Ok(None);
            }
            out.push(if matches!(self.peek(), Some('"' | '\'')) {
                self.text()?
            } else {
                match self.skip(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')) {
                    "" => return Ok(None),
                    bare => bare.to_string(),
                }
            });
            self.spaces();
            if !self.eat(".") {
                return Ok(Some(out));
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
            if many && self.rest().starts_with(&long) {
                // one or two quotes may stand right before the closing three
                let extra = self.rest().bytes().skip(3).take(2).take_while(|b| quote.as_bytes() == [*b]).count();
                out.push_str(&quote.repeat(extra));
                self.at += 3 + extra;
                return Ok(out);
            }
            if !many && self.eat(quote) {
                return Ok(out);
            }
            if !many && self.rest().starts_with("\r\n") {
                self.at += 1;
            }
            match self.next() {
                None if many => return Err((begun, format!("a {long} text that is never closed"))),
                None | Some('\n') if !many => return Err((begun, format!("a text that is not closed: it needs its {quote} on the same line"))),
                Some('\\') if quote == "\"" => {
                    let at = self.at - 1;
                    out.extend(self.escape(many).ok_or_else(|| (at, "a backslash in \"...\" starts an escape: write \\\\ for one, use / in a path, or put the text in '...'".to_string()))?);
                }
                Some('\r') if many && self.peek() == Some('\n') => out.push('\r'),
                Some(c) if c.is_ascii_control() && c != '\t' && !(many && c == '\n') => return Err((self.at - 1, control(c, "text"))),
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
            // a backslash that ends its line, spaces aside, joins the next one to it
            c @ (' ' | '\t' | '\r' | '\n') if many => {
                self.at -= c.len_utf8();
                self.spaces();
                if !self.eat("\n") && !self.eat("\r\n") {
                    return None;
                }
                self.lines();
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
                    self.blank()?;
                    if self.eat("]") {
                        return Ok(Value::List(items));
                    }
                    if self.peek().is_some() {
                        items.push(self.value(deep + 1)?);
                        self.blank()?;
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
                let mut names = Names::default();
                self.spaces();
                if self.eat("}") {
                    return Ok(Value::Table(inner));
                }
                loop {
                    let path = self.path()?;
                    let Some(path) = path.filter(|_| self.eat("=")) else {
                        return Err((begun, "a { } table that is not closed on its line, or holds something other than `key = value` (no comma after the last)".into()));
                    };
                    self.spaces();
                    if names.key(&Spot::new(), &path, begun).is_some() {
                        return self.bad(format!("`{}` is set a second time in one {{ }} table", under("", &path)));
                    }
                    inner.push((path, self.value(deep + 1)?));
                    self.spaces();
                    if self.eat("}") {
                        return Ok(Value::Table(inner));
                    }
                    if !self.eat(",") {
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
                        if is_date(word) && self.rest().starts_with(' ') && self.rest()[1..].starts_with(|c: char| c.is_ascii_digit()) {
                            self.at += 1;
                            self.skip(|c| c.is_ascii_digit() || matches!(c, ':' | '.' | 'Z' | 'z' | '+' | '-'));
                        }
                        let written = &self.all[begun..self.at];
                        if !is_number(written) && !is_moment(written) {
                            return Err((begun, format!("{written} is not a number or a date: put quotes around it if it is a text")));
                        }
                        Ok(Value::Number(written.to_string()))
                    }
                    _ => Err((begun, format!("{word} needs quotes around it"))),
                }
            }
        }
    }
}

fn control(c: char, place: &str) -> String {
    format!("a control character (U+{:04X}) in a {place}: take it out, or write it as an escape in \"...\"", u32::from(c))
}

/// Digits of a base, with `_` only between two of them.
fn digits(s: &str, base: u32) -> bool {
    !s.is_empty() && s.split('_').all(|run| !run.is_empty() && run.chars().all(|c| c.is_digit(base)))
}

/// An integer or a float as TOML writes one.
fn is_number(s: &str) -> bool {
    for (prefix, base) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return digits(rest, base);
        }
    }
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    if matches!(s, "inf" | "nan") {
        return true;
    }
    let (s, exponent) = s.split_once(['e', 'E']).map_or((s, None), |(s, e)| (s, Some(e.strip_prefix(['+', '-']).unwrap_or(e))));
    let (whole, fraction) = s.split_once('.').map_or((s, None), |(w, f)| (w, Some(f)));
    let leading_zero = whole.len() > 1 && whole.starts_with('0');
    digits(whole, 10) && !leading_zero && fraction.is_none_or(|f| digits(f, 10)) && exponent.is_none_or(|e| digits(e, 10))
}

/// The number in exactly `len` digits, when it is within `range`.
fn field(s: &str, len: usize, range: std::ops::RangeInclusive<u32>) -> Option<u32> {
    (s.len() == len && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten().filter(|n| range.contains(n))
}

fn is_date(s: &str) -> bool {
    let mut parts = s.split('-');
    let (Some(y), Some(m), Some(d), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return false };
    let (Some(y), Some(m)) = (field(y, 4, 0..=9999), field(m, 2, 1..=12)) else { return false };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    field(d, 2, 1..=days).is_some()
}

/// `07:32:00`, with a fraction of a second or not.
fn is_time(s: &str) -> bool {
    let (s, fraction) = s.split_once('.').map_or((s, None), |(s, f)| (s, Some(f)));
    let mut parts = s.split(':');
    let (Some(h), Some(m), Some(sec), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return false };
    field(h, 2, 0..=23).is_some() && field(m, 2, 0..=59).is_some() && field(sec, 2, 0..=60).is_some() && fraction.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
}

/// A date, a time, or both with a `T` or a space between and an offset or not.
fn is_moment(s: &str) -> bool {
    if is_date(s) || is_time(s) {
        return true;
    }
    let Some((date, time)) = s.split_once(['T', 't', ' ']) else { return false };
    let time = match time.strip_suffix(['Z', 'z']) {
        Some(t) => t,
        None => match time.rfind(['+', '-']) {
            Some(i) => {
                let offset = time[i + 1..].split_once(':');
                if !offset.is_some_and(|(h, m)| field(h, 2, 0..=23).is_some() && field(m, 2, 0..=59).is_some()) {
                    return false;
                }
                &time[..i]
            }
            None => time,
        },
    };
    is_date(date) && is_time(time)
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
    fn quotes_may_stand_right_before_a_long_texts_end() {
        let d = read("a = \"\"\"hello\"\"\"\"\nb = \"\"\"hello\"\"\"\"\"\nc = \"\"\"he said \"hi\"\"\"\"\nd = '''hello''''\ne = '''hello'''''\nf = \"\"\"\"\"\"\n");
        assert_eq!(d.problem, None);
        assert_eq!(["a", "b", "c", "d", "e", "f"].map(|k| text(&d, "", k)), ["hello\"", "hello\"\"", "he said \"hi\"", "hello'", "hello''", ""]);
        assert!(read("a = \"\"\"x\"\"\"\"\"\"\n").problem.is_some(), "three more quotes are too many");
    }

    #[test]
    fn a_quoted_key_is_one_part_and_may_be_empty() {
        let d = read("a = { \"b.c\" = 1, d.e = 2 }\n\"\" = 3\n'x.y' = 4\n[z.\"\"]\nk = 5\n[m.\"n.o\"]\np = 6\n[m.n.o]\np = 7\n");
        assert_eq!(d.problem, None);
        let number = |t: &str, k: &str| match d.get(t, k).map(|e| &e.value) {
            Some(Value::Number(n)) => n.clone(),
            other => panic!("[{t}] {k}: {other:?} in {d:?}"),
        };
        assert_eq!([number("a", "b.c"), number("a.d", "e"), number("", ""), number("", "x.y"), number("z.\"\"", "k"), number("m.\"n.o\"", "p"), number("m.n.o", "p")], ["1", "2", "3", "4", "5", "6", "7"]);
        assert!(d.get("a.b", "c").is_none());
        assert!(read("[\"\"]\na = 1").get("\"\"", "a").is_some(), "a table named nothing is not the top of the file");
    }

    #[test]
    fn what_is_not_toml_is_a_problem() {
        for bad in [
            ".a = 1", "a. = 1", "a..b = 1", "[.a]", "[a.]", "[a..b]", "[]", "= 1", "\"\"\"a\"\"\" = 1", "'''a''' = 1", "[\"\"\"a\"\"\"]",
            "a = { b = 1, }", "a = { b = 1, b = 2 }", "a = { b = 1, b.c = 2 }", "a = { b.c = 1, b = 2 }", "a = [ { b = 1, b = 1 } ]",
            "a = 1abc", "a = 1.2.3.4", "a = 0xZZZ", "a = 01", "a = 1__2", "a = 1_", "a = -0x1", "a = 1.", "a = .5", "a = 1e", "a = 03.5", "a = 2026-13-01", "a = 2026-02-29", "a = 25:00:00", "a = 2026-12-27T10:00", "a = 2026-12-27T10:00:00+1",
            "a = \"x\u{0}y\"", "a = \"x\u{7}\"", "a = \"x\ry\"", "a = 'x\u{1}'", "a = \"\"\"x\ry\"\"\"", "a = \"\"\"foo\\ bar\"\"\"", "a = 1 # c\rfoo", "# c\rfoo = 1", "# c\u{0}", "a = 1\r", "a = [ # c\r ]",
        ] {
            assert!(read(bad).problem.is_some(), "{bad:?}");
        }
        for good in [
            "a = 0", "a = -0", "a = +99", "a = 1_000", "a = 0xDEAD_beef", "a = 0o755", "a = 0b1101", "a = 3.14", "a = -0.01", "a = 5e+22", "a = 6.626e-034", "a = +inf", "a = -nan",
            "a = 1979-05-27", "a = 2024-02-29", "a = 07:32:00", "a = 00:32:00.999999", "a = 1979-05-27T07:32:00Z", "a = 1979-05-27t00:32:00-07:00", "a = 1979-05-27 07:32:00.5+05:30", "a = {}", "a = { }",
            "a = \"\"\"x\\  \r\n   y\"\"\"", "a = \"tab\there\" # tab\there\r\n",
        ] {
            assert_eq!(read(good).problem, None, "{good:?}");
        }
    }

    #[test]
    fn a_blank_that_is_not_tomls_is_said_and_the_rest_is_read() {
        for c in ['\u{b}', '\u{c}', '\u{a0}', '\u{85}', '\r'] {
            let d = read(&format!("a = 1\n{c}b = 2\nc = [ 1,\n 2 ]\n"));
            assert!(d.problem.as_ref().is_some_and(|p| p.0 == 6 && p.1.contains(&format!("U+{:04X}", u32::from(c)))), "{c:?}: {:?}", d.problem);
            assert!(d.get("", "b").is_some() && d.get("", "c").is_some(), "{c:?}");
        }
        assert_eq!(read("a = 1\r\n\t \r\n[b]\r\nc = \"\"\"x \\  \r\n\r\n  y\"\"\"").problem, None);
    }

    #[test]
    fn a_table_that_is_called_like_the_first_of_many_is_not_it() {
        let d = read("[[clip]]\nname = \"a\"\n[\"clip#1\"]\nname = \"b\"\n");
        assert_eq!((text(&d, "clip#1", "name"), text(&d, "\"clip#1\"", "name")), ("a".into(), "b".into()));
    }

    #[test]
    fn a_key_or_table_is_set_once() {
        for (twice, at) in [
            ("a = 1\na = 2", 2),
            ("[a]\nx = 1\n[a]\ny = 2", 3),
            ("a.b = 1\n[a]\nc = 2", 2),
            ("a = { b = 1 }\n[a]\nc = 2", 2),
            ("a = { b = 1 }\n[a.d]", 2),
            ("a = { b = 1 }\na.c = 2", 2),
            ("a = 1\na.b = 2", 2),
            ("[a.b]\n[a]\nb = 1", 3),
            ("[a.b]\n[a]\nb.c = 1", 3),
            ("[[a]]\n[a]", 2),
            ("[a]\n[[a]]", 2),
            ("a = []\n[[a]]", 2),
            ("[a.b]\n[[a]]", 2),
            ("[[a]]\nx = 1\nx = 2", 3),
        ] {
            let d = read(twice);
            let (where_, why) = d.problem.unwrap_or_else(|| panic!("{twice:?}"));
            assert!(line(twice, where_) == at && why.contains("a second time"), "{twice:?}: {why}");
        }
        for once in ["a.b = 1\na.c = 2", "[a.b]\n[a]\nc = 1", "a.b = 1\n[a.c]", "[a]\nb.c = 1\n[a.b.d]", "[[a]]\nx = 1\n[a.b]\ny = 1\n[[a]]\nx = 2\n[a.b]\ny = 2", "[[a]]\n[[a.b]]\n[[a]]\n[[a.b]]", "[a.b.c]\n[a]\nb.d = 1"] {
            assert_eq!(read(once).problem, None, "{once:?}");
        }
    }

    #[test]
    fn whatever_the_file_holds_it_ends() {
        let whole = "[mod]\nslug = \"x\\u00e9\"\npaks = [ { a = 'b', c = [1] }, \"\"\"x\"\"\" ] # \u{e9}\n[[a]]\nb.c = -1\n";
        for n in (0..=whole.len()).filter(|n| whole.is_char_boundary(*n)) {
            read(&whole[..n]);
            read(&whole[n..]);
        }
        for t in ["[".repeat(50_000), format!("a = {}", "[".repeat(50_000)), "a = [\n".repeat(20_000), "\"".repeat(50_000), format!("a = {}", "{b=".repeat(20_000)), "a.".repeat(50_000), format!("[{}]", "a.".repeat(50_000))] {
            assert!(read(&t).problem.is_some());
        }
    }
}
