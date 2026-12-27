//! M074 svg-path-unsupported: a Panorama vector image (.vsvg_c) whose path data uses a command the game's SVG reader
//! cannot use.
//!
//! The compiler keeps the SVG text in the DATA block, after a 4-byte checksum of it and two zero bytes, and the game
//! parses that text when it loads the image (panorama.dll, 6897). Its path-data reader takes every command, but:
//!
//! - an elliptical arc (A/a) has its two flags read with `V_strtoi64`, after which the reader asks `V_GetErrno` and
//!   gives up on ERANGE without ever clearing it first. errno is whatever earlier code on that thread left, so the whole
//!   image fails at random from one build to the next: "Error parsing SVG" and "Unable to parse SVG '<path>'" in the
//!   console. Lööps Viscous 1.0.0's name logo, whose umlaut rings were arcs, loaded on 6875 and failed on 6897.
//!   Valve's 655 vector images hold one arc between them (panorama/images/upgrades/lock_icon), none in a hero's name.
//! - when the image does load, the renderer skips every arc: "Don't yet support elliptical arc rendering", printed
//!   twice for each of that logo's 16 arcs on 6875, so its rings were never drawn. Quadratic curves (Q/q/T/t) are
//!   skipped the same way, "Don't yet support quadratic bezier rendering" (read from the renderer, UNVERIFIED in game).
//!   Valve ships no quadratic curve.
//!
//! Cubic curves (C/c, S/s) are read and drawn: a circle is four of them.

/// The SVG text of a compiled vector image, from its DATA block. `None` when it is not a resource or holds no SVG.
pub fn text(data: &[u8]) -> Option<&[u8]> {
    let r = resource::parse(data).ok()?;
    let d = resource::block_bytes(data, r.block(b"DATA")?);
    let t = d.get(6..)?;
    (t.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'<')).then_some(t)
}

/// The commands in an SVG's path data the game cannot use: elliptical arcs, and quadratic curves.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Unsupported {
    pub arcs: usize,
    pub quadratics: usize,
}

pub fn unsupported(svg: &[u8]) -> Unsupported {
    let mut u = Unsupported::default();
    for d in path_data(svg) {
        for c in d {
            match c {
                b'A' | b'a' => u.arcs += 1,
                b'Q' | b'q' | b'T' | b't' => u.quadratics += 1,
                _ => {}
            }
        }
    }
    u
}

/// The path data of every `path` element: its `d` attribute. A comment, a CDATA section and the words of another
/// attribute may read like one and are not. Path data is letters for commands and numbers (whose only letter is an
/// exponent's e), so a command is any letter in it.
fn path_data(svg: &[u8]) -> Vec<&[u8]> {
    fn past<'a>(s: &'a [u8], end: &[u8]) -> &'a [u8] {
        s.windows(end.len()).position(|w| w == end).map_or(&[], |i| &s[i + end.len()..])
    }
    /// What comes before the first byte that is one of `end`, and the rest from it on.
    fn upto(s: &[u8], end: impl Fn(u8) -> bool) -> (&[u8], &[u8]) {
        s.split_at(s.iter().position(|&c| end(c)).unwrap_or(s.len()))
    }
    let mut out = Vec::new();
    let mut s = svg;
    loop {
        s = upto(s, |c| c == b'<').1;
        if s.is_empty() {
            return out;
        }
        if let Some((_, end)) = [(&b"<!--"[..], &b"-->"[..]), (b"<![CDATA[", b"]]>"), (b"<?", b"?>"), (b"<!", b">")].into_iter().find(|(start, _)| s.starts_with(start)) {
            s = past(&s[2..], end);
            continue;
        }
        let (element, rest) = upto(&s[1..], |c| c.is_ascii_whitespace() || matches!(c, b'/' | b'>'));
        let is_path = element.rsplit(|&c| c == b':').next() == Some(b"path");
        s = rest;
        loop {
            s = upto(s, |c| !c.is_ascii_whitespace() && c != b'/').1;
            if s.is_empty() || s[0] == b'>' {
                break;
            }
            let (name, rest) = upto(s, |c| c.is_ascii_whitespace() || matches!(c, b'=' | b'/' | b'>'));
            s = rest;
            let Some(value) = rest.trim_ascii_start().strip_prefix(b"=").map(<[u8]>::trim_ascii_start) else { continue };
            let quote = value.first().copied().filter(|q| matches!(q, b'"' | b'\''));
            let (value, rest) = match quote {
                Some(q) => upto(&value[1..], |c| c == q),
                None => upto(value, |c| c.is_ascii_whitespace() || c == b'>'),
            };
            s = if quote.is_some() && !rest.is_empty() { &rest[1..] } else { rest };
            if is_path && name == b"d" {
                out.push(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_path_data() {
        let svg = br#"<svg id="a" data-x="Q"><path fill-rule="evenodd" d="M0,0 A5,5 0 1 1 10,0 a5 5 0 1 1 -10 0 Z"/><path
            d = 'M1e2,0 Q1,1 2,2 T3,3 C1,1 2,2 3,3 Z'/><text>d="A"</text></svg>"#;
        assert_eq!(unsupported(svg), Unsupported { arcs: 2, quadratics: 2 });
        assert_eq!(unsupported(br#"<svg><path d="M0,0 C1,1 2,2 3,3 S4,4 5,5 L6,6 H7 V8 Z"/></svg>"#), Unsupported::default());
        // words that only look like a path's data
        for not in [r#"<!-- <path d="M0,0 A5,5 0 1 1 10,0"/> > -->"#, r#"<text title=' d="A" '>x</text>"#, r#"<![CDATA[ <path d="A"/> ]]>"#, r#"<glyph d="A"/>"#, r#"<path d2="A" d="M0,0"/>"#, r#"<?x <path d="A"/> ?>"#] {
            let svg = format!(r#"<svg>{not}<svg:path fill=red d="M0,0 a1 1 0 0 0 1 1"/></svg>"#);
            assert_eq!(unsupported(svg.as_bytes()), Unsupported { arcs: 1, quadratics: 0 }, "{not}");
        }
        // a file cut off anywhere is read to its end
        let whole = br#"<?xml?><!-- c --><svg a='1'><path d = "M0,0 A1"/>"#;
        (0..whole.len()).for_each(|n| { unsupported(&whole[..n]); });
    }

    #[test]
    fn text_skips_the_checksum() {
        let mut data = vec![0x12, 0x34, 0x56, 0x78, 0, 0];
        data.extend_from_slice(b"<svg/>");
        let f = resource::synth_with(&[], &[(*b"DATA", data)]);
        assert_eq!(text(&f), Some(&b"<svg/>"[..]));
        assert_eq!(text(&resource::synth_with(&[], &[(*b"DATA", b"\x01\x02\x03\x04\0\0\x00\x01".to_vec())])), None);
    }
}
