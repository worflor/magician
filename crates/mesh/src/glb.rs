//! Just enough glTF-binary reading to prove the native decode against Source 2 Viewer's export:
//! a JSON parser, accessors (float, normalised and integer component types, byte strides) and the
//! node tree's world matrices. Not a general glTF loader.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(BTreeMap<String, Json>),
}

impl Json {
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(m) => m.get(k),
            _ => None,
        }
    }
    pub fn at(&self, i: usize) -> Option<&Json> {
        match self {
            Json::Arr(a) => a.get(i),
            _ => None,
        }
    }
    pub fn arr(&self) -> &[Json] {
        match self {
            Json::Arr(a) => a,
            _ => &[],
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    /// A count, offset or index: a whole number from 0 up that a double holds exactly. A plain cast would make 0 of a
    /// negative one and read the wrong bytes.
    pub fn index(&self) -> Option<usize> {
        self.num().filter(|n| (0.0..=9_007_199_254_740_992.0).contains(n) && n.fract() == 0.0).and_then(|n| usize::try_from(n as u64).ok())
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
}

pub fn parse_json(s: &str) -> Result<Json, String> {
    let b = s.as_bytes();
    let mut p = 0;
    let v = value(b, &mut p, 0)?;
    ws(b, &mut p);
    if p != b.len() {
        return Err(format!("trailing JSON at byte {p}"));
    }
    Ok(v)
}

fn ws(b: &[u8], p: &mut usize) {
    while *p < b.len() && matches!(b[*p], b' ' | b'\t' | b'\n' | b'\r') {
        *p += 1;
    }
}

/// How deep objects and arrays may nest: far past any glTF or report, and short of the stack's end.
pub const MAX_JSON_DEPTH: usize = 128;

fn value(b: &[u8], p: &mut usize, depth: usize) -> Result<Json, String> {
    ws(b, p);
    let c = *b.get(*p).ok_or("JSON ended early")?;
    if depth == MAX_JSON_DEPTH && matches!(c, b'{' | b'[') {
        return Err(format!("JSON nested more than {MAX_JSON_DEPTH} deep"));
    }
    match c {
        b'{' => {
            *p += 1;
            let mut m = BTreeMap::new();
            ws(b, p);
            if b.get(*p) == Some(&b'}') {
                *p += 1;
                return Ok(Json::Obj(m));
            }
            loop {
                ws(b, p);
                let k = match value(b, p, depth + 1)? {
                    Json::Str(s) => s,
                    _ => return Err("object key is not a string".into()),
                };
                ws(b, p);
                if b.get(*p) != Some(&b':') {
                    return Err(format!("expected ':' at {p}"));
                }
                *p += 1;
                let v = value(b, p, depth + 1)?;
                m.insert(k, v);
                ws(b, p);
                match b.get(*p) {
                    Some(b',') => *p += 1,
                    Some(b'}') => {
                        *p += 1;
                        return Ok(Json::Obj(m));
                    }
                    _ => return Err(format!("expected ',' or '}}' at {p}")),
                }
            }
        }
        b'[' => {
            *p += 1;
            let mut a = Vec::new();
            ws(b, p);
            if b.get(*p) == Some(&b']') {
                *p += 1;
                return Ok(Json::Arr(a));
            }
            loop {
                a.push(value(b, p, depth + 1)?);
                ws(b, p);
                match b.get(*p) {
                    Some(b',') => *p += 1,
                    Some(b']') => {
                        *p += 1;
                        return Ok(Json::Arr(a));
                    }
                    _ => return Err(format!("expected ',' or ']' at {p}")),
                }
            }
        }
        b'"' => {
            *p += 1;
            let mut s = String::new();
            loop {
                let c = *b.get(*p).ok_or("unterminated string")?;
                *p += 1;
                match c {
                    b'"' => return Ok(Json::Str(s)),
                    b'\\' => {
                        let e = *b.get(*p).ok_or("bad escape")?;
                        *p += 1;
                        match e {
                            b'n' => s.push('\n'),
                            b't' => s.push('\t'),
                            b'r' => s.push('\r'),
                            b'b' => s.push('\u{8}'),
                            b'f' => s.push('\u{c}'),
                            b'u' => s.push(unicode_escape(b, p)?),
                            b'"' | b'\\' | b'/' => s.push(e as char),
                            _ => return Err(format!("unknown escape at {p}")),
                        }
                    }
                    0..0x20 => return Err(format!("a control character in a string at byte {}: JSON writes it as an escape", *p - 1)),
                    _ => {
                        // copy the UTF-8 run
                        let start = *p - 1;
                        let mut end = *p;
                        while end < b.len() && b[end] != b'"' && b[end] != b'\\' && b[end] >= 0x20 {
                            end += 1;
                        }
                        s.push_str(std::str::from_utf8(&b[start..end]).map_err(|e| e.to_string())?);
                        *p = end;
                    }
                }
            }
        }
        b't' if b[*p..].starts_with(b"true") => {
            *p += 4;
            Ok(Json::Bool(true))
        }
        b'f' if b[*p..].starts_with(b"false") => {
            *p += 5;
            Ok(Json::Bool(false))
        }
        b'n' if b[*p..].starts_with(b"null") => {
            *p += 4;
            Ok(Json::Null)
        }
        _ => {
            let start = *p;
            while *p < b.len() && matches!(b[*p], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *p += 1;
            }
            let t = std::str::from_utf8(&b[start..*p]).map_err(|e| e.to_string())?;
            let n = t.parse::<f64>().ok().filter(|n| n.is_finite() && is_json_number(t.as_bytes()));
            n.map(Json::Num).ok_or_else(|| format!("bad number '{t}' at {start}"))
        }
    }
}

/// The four hex digits of a `\\u` escape at `p`.
fn hex4(b: &[u8], p: usize) -> Option<u32> {
    b.get(p..p + 4)?.iter().try_fold(0, |n, &c| Some(n * 16 + (c as char).to_digit(16)?))
}

/// The character of the `\\u` escape whose digits start at `p`, taking the second half of a surrogate pair with it. A
/// half on its own is U+FFFD.
fn unicode_escape(b: &[u8], p: &mut usize) -> Result<char, String> {
    let mut code = hex4(b, *p).ok_or("bad \\u")?;
    *p += 4;
    if (0xd800..0xdc00).contains(&code) && b.get(*p..*p + 2) == Some(b"\\u") {
        if let Some(low) = hex4(b, *p + 2).filter(|l| (0xdc00..0xe000).contains(l)) {
            code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
            *p += 6;
        }
    }
    Ok(char::from_u32(code).unwrap_or('\u{fffd}'))
}

/// JSON's number: `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`. Rust's own parser takes more.
fn is_json_number(t: &[u8]) -> bool {
    let digits = |mut i: usize| {
        while t.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let mut i = usize::from(t.first() == Some(&b'-'));
    let whole = digits(i);
    if whole == i || (t.get(i) == Some(&b'0') && whole > i + 1) {
        return false;
    }
    i = whole;
    if t.get(i) == Some(&b'.') {
        let end = digits(i + 1);
        if end == i + 1 {
            return false;
        }
        i = end;
    }
    if matches!(t.get(i), Some(b'e' | b'E')) {
        let from = i + 1 + usize::from(matches!(t.get(i + 1), Some(b'+' | b'-')));
        i = digits(from);
        if i == from {
            return false;
        }
    }
    i == t.len()
}

pub struct Glb {
    pub json: Json,
    pub bin: Vec<u8>,
}

impl Glb {
    pub fn read(bytes: &[u8]) -> Result<Glb, String> {
        if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
            return Err("not a glb".into());
        }
        let word = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        if word(4) != 2 {
            return Err(format!("glb version {}, not 2", word(4)));
        }
        if word(8) as usize != bytes.len() {
            return Err(format!("the glb's header says {} bytes and the file has {}: cut off or damaged", word(8), bytes.len()));
        }
        let mut p = 12;
        let mut json = None;
        let mut bin = Vec::new();
        while p + 8 <= bytes.len() {
            let len = word(p) as usize;
            let kind = &bytes[p + 4..p + 8];
            let body = bytes.get(p + 8..p + 8 + len).ok_or("glb chunk past the end")?;
            if kind == b"JSON" {
                json = Some(parse_json(std::str::from_utf8(body).map_err(|e| e.to_string())?)?);
            } else if kind == b"BIN\0" {
                bin = body.to_vec();
            }
            p += 8 + len;
        }
        Ok(Glb { json: json.ok_or("glb has no JSON chunk")?, bin })
    }

    /// An accessor's values as floats (normalised integer types scaled), `n` components each.
    pub fn accessor(&self, i: usize) -> Result<(usize, Vec<f32>), String> {
        self.each(i, |ct, norm, b| match ct {
            5126 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
            5123 => {
                let x = u16::from_le_bytes([b[0], b[1]]) as f32;
                if norm { x / 65535.0 } else { x }
            }
            5122 => {
                let x = i16::from_le_bytes([b[0], b[1]]) as f32;
                if norm { (x / 32767.0).max(-1.0) } else { x }
            }
            5121 => {
                let x = b[0] as f32;
                if norm { x / 255.0 } else { x }
            }
            _ => {
                let x = b[0] as i8 as f32;
                if norm { (x / 127.0).max(-1.0) } else { x }
            }
        })
    }

    /// An accessor's components, each made of its type, whether it is normalised, and its bytes.
    fn each<T>(&self, i: usize, of: impl Fn(u32, bool, &[u8]) -> T) -> Result<(usize, Vec<T>), String> {
        let a = self.json.get("accessors").and_then(|x| x.at(i)).ok_or("accessor out of range")?;
        // offsets, strides and counts are the file's numbers: each is read as an index, and past the buffer is an error
        let given = |of: &Json, key: &str| of.get(key).map(|v| v.index().ok_or_else(|| format!("{key} is not a whole number from 0 up"))).transpose();
        let count = given(a, "count")?.ok_or("accessor without a count")?;
        let n = match a.get("type").and_then(Json::str).unwrap_or("") {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            t => return Err(format!("accessor type {t}")),
        };
        let ct = a.get("componentType").and_then(Json::num).unwrap_or(0.0) as u32;
        let norm = matches!(a.get("normalized"), Some(Json::Bool(true)));
        let csize = match ct {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(format!("component type {ct}")),
        };
        let bv_i = given(a, "bufferView")?.ok_or("sparse/empty accessor")?;
        let bv = self.json.get("bufferViews").and_then(|x| x.at(bv_i)).ok_or("bufferView out of range")?;
        let base = given(bv, "byteOffset")?.unwrap_or(0).checked_add(given(a, "byteOffset")?.unwrap_or(0)).ok_or("accessor offset out of range")?;
        let stride = given(bv, "byteStride")?.unwrap_or(n * csize);
        // a shorter stride would read the same bytes again, for as many elements as the count names
        if stride < n * csize {
            return Err(format!("byteStride {stride} is shorter than one element"));
        }
        // where the last element ends, checked before the count sizes anything
        let end = count.checked_sub(1).map_or(Some(0), |last| last.checked_mul(stride)?.checked_add(base)?.checked_add(n * csize));
        if end.is_none_or(|end| end > self.bin.len()) {
            return Err("accessor past the buffer".into());
        }
        let mut out = Vec::with_capacity(count * n);
        for e in 0..count {
            for c in 0..n {
                out.push(of(ct, norm, &self.bin[base + e * stride + c * csize..][..csize]));
            }
        }
        Ok((n, out))
    }

    /// Accessor indices as u32 (index buffers).
    pub fn indices(&self, i: usize) -> Result<Vec<u32>, String> {
        // a whole number past 2^24 is another one as a float: each is read as what it is
        let values = self.each(i, |ct, _, b| match ct {
            5126 => Some(f32::from_le_bytes([b[0], b[1], b[2], b[3]])).filter(|x| *x >= 0.0 && x.fract() == 0.0 && *x < 4_294_967_296.0).map(|x| x as u32),
            5125 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            5123 => Some(u32::from(u16::from_le_bytes([b[0], b[1]]))),
            5122 => u32::try_from(i16::from_le_bytes([b[0], b[1]])).ok(),
            5121 => Some(u32::from(b[0])),
            _ => u32::try_from(b[0] as i8).ok(),
        })?;
        values.1.into_iter().collect::<Option<Vec<u32>>>().ok_or_else(|| format!("accessor {i} holds values that are not indices"))
    }
}

#[cfg(test)]
mod depth_tests {
    use super::*;

    #[test]
    fn a_number_that_is_not_an_index_is_an_error_not_zero() {
        let glb = |view: &str, accessor: &str| Glb { json: parse_json(&format!("{{\"bufferViews\":[{{{view}}}],\"accessors\":[{{\"componentType\":5122,\"type\":\"SCALAR\",{accessor}}}]}}")).unwrap(), bin: [1i16, -1].iter().flat_map(|v| v.to_le_bytes()).collect() };
        let good = "\"bufferView\":0,\"count\":1";
        assert_eq!(glb("", good).accessor(0).unwrap(), (1, vec![1.0]));
        assert_eq!(glb("", good).indices(0).unwrap(), [1]);
        assert!(glb("", "\"bufferView\":0,\"count\":2").indices(0).is_err(), "-1 is no index");
        // read as they are kept: a large one is not its neighbour, and one no index can be is refused
        let one = |ct: u32, bytes: [u8; 4]| Glb { json: parse_json(&format!("{{\"bufferViews\":[{{}}],\"accessors\":[{{\"componentType\":{ct},\"type\":\"SCALAR\",{good}}}]}}")).unwrap(), bin: bytes.to_vec() }.indices(0);
        assert_eq!(one(5125, (u32::MAX - 1).to_le_bytes()), Ok(vec![u32::MAX - 1]));
        assert_eq!((one(5126, 7f32.to_le_bytes()), one(5121, [200, 0, 0, 0])), (Ok(vec![7]), Ok(vec![200])));
        assert!([1e20f32, 4_294_967_296.0, f32::NAN, 0.5, -1.0].iter().all(|x| one(5126, x.to_le_bytes()).is_err()));
        for (view, accessor) in [
            ("\"byteOffset\":-10", good),
            ("\"byteStride\":-4", good),
            ("\"byteStride\":1", good),
            ("\"byteOffset\":1.5", good),
            ("", "\"bufferView\":0,\"count\":1,\"byteOffset\":-2"),
            ("", "\"bufferView\":-1,\"count\":1"),
            ("", "\"bufferView\":0,\"count\":-1"),
            ("", "\"bufferView\":0"),
            ("", "\"bufferView\":0,\"count\":3"),
        ] {
            assert!(glb(view, accessor).accessor(0).is_err(), "{view} {accessor}");
        }
    }

    #[test]
    fn a_header_with_another_version_or_length_is_refused() {
        let mut glb = b"glTF".to_vec();
        for word in [2u32, 24, 4] {
            glb.extend(word.to_le_bytes());
        }
        glb.extend(b"JSON{}  ");
        assert!(Glb::read(&glb).is_ok());
        for (at, wrong) in [(4, 1u32), (4, 99), (8, 23), (8, 999_999)] {
            let mut bad = glb.clone();
            bad[at..at + 4].copy_from_slice(&wrong.to_le_bytes());
            assert!(Glb::read(&bad).is_err(), "{at} {wrong}");
        }
    }

    #[test]
    fn a_control_character_stands_in_json_only_as_an_escape() {
        for bad in ["\"a\u{0}b\"", "\"a\nb\"", "\"\u{1f}\"", "{\"a\tb\":1}", "\u{c}1", "[1,\u{b}2]"] {
            assert!(parse_json(bad).is_err(), "{bad:?}");
        }
        assert_eq!(parse_json(" \t\r\n\"a\\nb\u{7f}\" ").unwrap(), Json::Str("a\nb\u{7f}".into()));
    }

    #[test]
    fn nesting_past_the_limit_is_an_error_not_a_stack_overflow() {
        let text = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
        assert!(parse_json(&text(MAX_JSON_DEPTH)).is_ok());
        for n in [MAX_JSON_DEPTH + 1, 2_000_000] {
            assert!(parse_json(&text(n)).err().is_some_and(|e| e.contains("nested more than")), "{n}");
        }
        assert!(parse_json(&"{\"a\":".repeat(1_000_000)).is_err());
    }
}
