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

/// The value of every `d` attribute: the path data. Path data is letters for commands and numbers (whose only letter
/// is an exponent's e), so a command is any letter in it.
fn path_data(svg: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 1;
    while i < svg.len() {
        if svg[i] == b'd' && svg[i - 1].is_ascii_whitespace() {
            let mut j = i + 1;
            while svg.get(j).is_some_and(u8::is_ascii_whitespace) {
                j += 1;
            }
            if svg.get(j) == Some(&b'=') {
                j += 1;
                while svg.get(j).is_some_and(u8::is_ascii_whitespace) {
                    j += 1;
                }
                if let Some(&q) = svg.get(j).filter(|&&q| q == b'"' || q == b'\'') {
                    if let Some(n) = svg[j + 1..].iter().position(|&c| c == q) {
                        out.push(&svg[j + 1..j + 1 + n]);
                        i = j + 1 + n;
                    }
                }
            }
        }
        i += 1;
    }
    out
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
