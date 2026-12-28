//! A material's compiled expressions, read back as the text they were written in.
//!
//! A `.vmat`'s `DynamicParams` are compiled into a small stack program, one blob a parameter, in the `.vmat_c`'s
//! `m_dynamicParams`. The compiler keeps what was written: nothing is folded or reordered, brackets are gone, locals are
//! numbered in the order they are first given, and an input is the hash of its name, which `m_renderAttributesUsed`
//! holds in full. So the text that comes out compiles to the same bytes.
//!
//! The byte codes and the functions' numbers were read off what the CSDK 13 compiler made of one material for each
//! function and operator (97 expressions), and then off all 1,504 expressions of Deadlock 6965, every one of which reads.
//! Source 2 Viewer's `VfxEval` has the same table.

/// Every function of the language by its number, with how many arguments it takes. The compiler refuses any other.
pub const FUNCTIONS: [(&str, usize); 58] = [
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("frac", 1),
    ("floor", 1),
    ("ceil", 1),
    ("saturate", 1),
    ("clamp", 3),
    ("lerp", 3),
    ("dot4", 2),
    ("dot3", 2),
    ("dot2", 2),
    ("log", 1),
    ("log2", 1),
    ("log10", 1),
    ("exp", 1),
    ("exp2", 1),
    ("sqrt", 1),
    ("rsqrt", 1),
    ("sign", 1),
    ("abs", 1),
    ("pow", 2),
    ("step", 2),
    ("smoothstep", 3),
    ("float4", 4),
    ("float3", 3),
    ("float2", 2),
    ("time", 0),
    ("min", 2),
    ("max", 2),
    ("SrgbLinearToGamma", 1),
    ("SrgbGammaToLinear", 1),
    ("random", 2),
    ("normalize", 1),
    ("length", 1),
    ("sqr", 1),
    ("rotation2d", 1),
    ("rotate2d", 2),
    ("sincos", 1),
    ("TextureSize", 1),
    ("TextureAverageColor", 1),
    ("MatrixIdentity", 0),
    ("MatrixScale", 1),
    ("MatrixTranslate", 1),
    ("MatrixAxisAngle", 1),
    ("MatrixAxisToAxis", 2),
    ("MatrixMultiply", 2),
    ("MatrixColorCorrect", 1),
    ("MatrixColorCorrect2", 2),
    ("MatrixColorTint", 1),
    ("normalize_safe", 1),
    ("Remap01ScaleOffset", 1),
    ("radians", 1),
    ("degrees", 1),
    ("MatrixColorTint2", 2),
    ("MatrixColorTint3", 3),
    ("RemapVal", 5),
    ("RemapValClamped", 5),
];

/// How tightly an operator holds, loosest first: `?:`, `||`, `&&`, comparisons, sums, products, `-x`, and what needs no
/// brackets anywhere.
const TERN: u8 = 0;
const OR: u8 = 1;
const AND: u8 = 2;
const COMPARE: u8 = 3;
const SUM: u8 = 4;
const PRODUCT: u8 = 5;
const UNARY: u8 = 6;
const WHOLE: u8 = 7;

/// Deeper than anything written by hand (as `magician-expr` reads), so a made-up blob can't build one text in another
/// without end.
const DEEPEST: usize = 100;

struct Text {
    s: String,
    holds: u8,
    depth: usize,
}

impl Text {
    /// The text as an operand of something that holds as tightly as `by`.
    fn within(&self, by: u8) -> String {
        if self.holds < by { format!("({})", self.s) } else { self.s.clone() }
    }
}

struct Reader<'a> {
    code: &'a [u8],
    /// Each input's hash and name.
    inputs: Vec<(u32, &'a str)>,
    /// What locals are called before their number: `v`, unless an input is called that.
    local: &'static str,
    /// The statements before the `return`.
    lines: Vec<String>,
}

/// The hash the engine knows an input by: its name in lowercase, `$` and all.
fn hash(name: &str) -> u32 {
    crate::murmur2(name.to_ascii_lowercase().as_bytes(), 0x3141_5926)
}

/// The expression a compiled blob holds. `inputs` are the names in the material's `m_renderAttributesUsed`.
pub fn text(code: &[u8], inputs: &[String]) -> Result<String, String> {
    if code.len() > usize::from(u16::MAX) {
        return Err(format!("{} bytes, more than its own jumps can reach", code.len()));
    }
    let numbered = |n: &str| n.strip_prefix('v').is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    let local = if inputs.iter().any(|n| numbered(n)) { "local" } else { "v" };
    let mut r = Reader { code, inputs: inputs.iter().map(|n| (hash(n), n.as_str())).collect(), local, lines: Vec::new() };
    let end = code.len().checked_sub(1).filter(|&e| code[e] == 0).ok_or("it doesn't end with a return")?;
    let value = r.span(0, end, 0)?;
    r.lines.push(format!("return {};", value.s));
    Ok(r.lines.join("\n"))
}

impl Reader<'_> {
    fn bytes<const N: usize>(&self, at: usize) -> Result<[u8; N], String> {
        self.code.get(at..).and_then(|c| c.first_chunk::<N>()).copied().ok_or_else(|| format!("it stops in the middle of a step, at byte {at}"))
    }

    fn jump(&self, at: usize) -> Result<usize, String> {
        Ok(usize::from(u16::from_le_bytes(self.bytes(at)?)))
    }

    fn input(&self, at: usize) -> Result<String, String> {
        let h = u32::from_le_bytes(self.bytes(at)?);
        self.inputs.iter().find(|(x, _)| *x == h).map(|(_, n)| n.to_string()).ok_or_else(|| format!("it reads an input the material doesn't name ({h:08x})"))
    }

    /// The one value the steps from `at` up to `end` leave. `inside` counts the conditions it stands in: only the
    /// outermost steps can give a local.
    fn span(&mut self, mut at: usize, end: usize, inside: usize) -> Result<Text, String> {
        if inside > DEEPEST {
            return Err(format!("conditions nested deeper than {DEEPEST}"));
        }
        let mut stack: Vec<Text> = Vec::new();
        let none = || "a step wants a value that isn't there".to_string();
        while at < end {
            let op = self.code[at];
            let start = at;
            at += 1;
            let made = match op {
                0x04 => {
                    // the two sides follow each other, each but the last with a jump past the end of the other; which
                    // of them comes first is how `a && b` (0 first) differs from `a ? b : 0`
                    let (yes, no) = (self.jump(at)?, self.jump(at + 2)?);
                    at += 4;
                    let (first, second) = (yes.min(no), yes.max(no));
                    let skip = second.checked_sub(3).filter(|&s| first == at && s >= first && self.code.get(s) == Some(&0x02)).ok_or_else(|| format!("a condition at byte {start} that leads nowhere known"))?;
                    let past = self.jump(skip + 1)?;
                    if past < second || past > end {
                        return Err(format!("a condition at byte {start} that leads outside itself"));
                    }
                    let c = stack.pop().ok_or_else(none)?;
                    let a = self.span(first, skip, inside + 1)?;
                    let b = self.span(second, past, inside + 1)?;
                    at = past;
                    let depth = c.depth.max(a.depth).max(b.depth);
                    if no < yes && a.s == "0" {
                        Text { s: format!("{} && {}", c.within(AND), b.within(COMPARE)), holds: AND, depth }
                    } else if yes < no && a.s == "1" {
                        Text { s: format!("{} || {}", c.within(OR), b.within(AND)), holds: OR, depth }
                    } else {
                        let (a, b) = if yes < no { (a, b) } else { (b, a) };
                        Text { s: format!("{} ? {} : {}", c.within(OR), a.within(OR), b.within(OR)), holds: TERN, depth }
                    }
                }
                0x06 => {
                    let [f, zero] = self.bytes(at)?;
                    at += 2;
                    let (name, takes) = *FUNCTIONS.get(usize::from(f)).filter(|_| zero == 0).ok_or_else(|| format!("a function this reader doesn't know ({f})"))?;
                    let args = stack.split_off(stack.len().checked_sub(takes).ok_or_else(none)?);
                    let list: Vec<&str> = args.iter().map(|a| a.s.as_str()).collect();
                    Text { s: format!("{name}({})", list.join(",")), holds: WHOLE, depth: args.iter().map(|a| a.depth).max().unwrap_or(0) }
                }
                0x07 => {
                    let x = f32::from_le_bytes(self.bytes(at)?);
                    at += 4;
                    if !x.is_finite() {
                        return Err("a constant that is no number".into());
                    }
                    let s = x.to_string();
                    // `.5`, as everybody writes it
                    let s = s.strip_prefix("0.").map(|d| format!(".{d}")).unwrap_or(s);
                    Text { s, holds: if x.is_sign_negative() { UNARY } else { WHOLE }, depth: 0 }
                }
                0x08 => {
                    let [n] = self.bytes(at)?;
                    at += 1;
                    let v = stack.pop().ok_or_else(none)?;
                    if inside > 0 || !stack.is_empty() {
                        return Err(format!("a local given in the middle of something, at byte {start}"));
                    }
                    self.lines.push(format!("{}{n} = {};", self.local, v.s));
                    continue;
                }
                0x09 => {
                    let [n] = self.bytes(at)?;
                    at += 1;
                    Text { s: format!("{}{n}", self.local), holds: WHOLE, depth: 0 }
                }
                0x0c | 0x18 => {
                    let v = stack.pop().ok_or_else(none)?;
                    // `--x` would be read as something else in most languages; here a bracket costs nothing
                    let inner = if op == 0x18 && v.s.starts_with('-') { format!("({})", v.s) } else { v.within(UNARY) };
                    Text { s: format!("{}{inner}", if op == 0x18 { '-' } else { '!' }), holds: UNARY, depth: v.depth }
                }
                0x0d..=0x17 => {
                    let (sign, holds) = [("==", COMPARE), ("!=", COMPARE), (">", COMPARE), (">=", COMPARE), ("<", COMPARE), ("<=", COMPARE), ("+", SUM), ("-", SUM), ("*", PRODUCT), ("/", PRODUCT), ("%", PRODUCT)][usize::from(op - 0x0d)];
                    let (b, a) = (stack.pop().ok_or_else(none)?, stack.pop().ok_or_else(none)?);
                    let space = if holds == COMPARE { " " } else { "" };
                    let right = if b.s.starts_with('-') { format!("({})", b.s) } else { b.within(holds + 1) };
                    Text { s: format!("{}{space}{sign}{space}{right}", a.within(holds)), holds, depth: a.depth.max(b.depth) }
                }
                0x19 => {
                    let s = self.input(at)?;
                    at += 4;
                    Text { s, holds: WHOLE, depth: 0 }
                }
                0x1e => {
                    let [picks] = self.bytes(at)?;
                    at += 1;
                    let v = stack.pop().ok_or_else(none)?;
                    let mut names: Vec<char> = (0..4).map(|k| ['x', 'y', 'z', 'w'][usize::from(picks >> (2 * k) & 3)]).collect();
                    // the compiler fills four up with the last one named
                    while names.len() > 1 && names[names.len() - 1] == names[names.len() - 2] {
                        names.pop();
                    }
                    // `2.x` is no number and no swizzle to the compiler
                    let of = if v.s.starts_with(|c: char| c == '.' || c.is_ascii_digit()) && v.holds == WHOLE { format!("({})", v.s) } else { v.within(WHOLE) };
                    Text { s: format!("{of}.{}", names.iter().collect::<String>()), holds: WHOLE, depth: v.depth }
                }
                0x1f => {
                    let s = self.input(at)?;
                    at += 4;
                    Text { s: format!("exists({s})"), holds: WHOLE, depth: 0 }
                }
                _ => return Err(format!("a step this reader doesn't know ({op:#04x} at byte {start})")),
            };
            if made.depth >= DEEPEST {
                return Err(format!("nested deeper than {DEEPEST} levels"));
            }
            stack.push(Text { depth: made.depth + 1, ..made });
        }
        match (stack.pop(), stack.is_empty(), at == end) {
            (Some(v), true, true) => Ok(v),
            _ => Err("it doesn't come down to one value".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(hex: &str, inputs: &[&str]) -> Result<String, String> {
        let digit = |c: u8| (c as char).to_digit(16).unwrap() as u8;
        let code: Vec<u8> = hex.as_bytes().chunks(2).map(|p| digit(p[0]) * 16 + digit(p[1])).collect();
        text(&code, &inputs.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn what_the_compiler_made_reads_as_it_was_written() {
        let (health, age) = ("$ent_health", "$ent_age");
        // each blob is the CSDK 13 compiler's, of the text beside it
        for (hex, inputs, was) in [
            ("1914b7b257070000803f0f0418001000070000000002230019b92c01c407000000401100", vec![health, age], "return $ent_health > 1 && $ent_age < 2;"),
            ("1914b7b257070000803f0f0410001800070000803f02230019b92c01c407000000401100", vec![health, age], "return $ent_health > 1 || $ent_age < 2;"),
            ("1914b7b257070000803f0f04100018000700000040021d00070000404000", vec![health], "return $ent_health > 1 ? 2 : 3;"),
            (
                "1914b7b257070000803f0f041000300019b92c01c407000000400f04200028000700008040022d00070000a040024d0019b92c01c4070000c040110440004800070000e040024d00070000004100",
                vec![health, age],
                "return $ent_health > 1 ? ($ent_age > 2 ? 4 : 5) : ($ent_age < 6 ? 7 : 8);",
            ),
            ("070000803f1914b7b257070000803f0f0415001d0019b92c01c402220007000040400700000040151300", vec![health, age], "return 1+($ent_health > 1 ? $ent_age : 3)*2;"),
            ("1914b7b25719b92c01c40700004040141400", vec![health, age], "return $ent_health-($ent_age-3);"),
            ("1914b7b25707000000401508000900070000803f130801090009011500", vec![health], "v0 = $ent_health*2;\nv1 = v0+1;\nreturn v0*v1;"),
            ("1f14b7b257040a0012001914b7b257021700070000803f00", vec![health], "return exists($ent_health) ? $ent_health : 1;"),
            ("1951031f171e0000", vec!["$luminance"], "return $luminance.x;"),
            ("070000803f0700000040070000404019b92c01c40618001e5b00", vec![age], "return float4(1,2,3,$ent_age).wzy;"),
        ] {
            assert_eq!(read(hex, &inputs).unwrap(), was);
        }
        // the engine knows an input by its lowercase name
        assert_eq!(read("19b92c01c400", &["$Ent_AGE"]).unwrap(), "return $Ent_AGE;");
    }

    #[test]
    fn a_local_is_never_called_what_an_input_is() {
        let h: String = hash("v0").to_le_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(read(&format!("19{h}070000803f130800090000"), &["v0"]).unwrap(), "local0 = v0+1;\nreturn local0;");
    }

    #[test]
    fn what_is_no_program_is_refused() {
        for (hex, why) in [
            ("", "doesn't end"),
            ("070000803f", "doesn't end"),
            ("0700", "middle of a step"),
            ("1300", "wants a value"),
            ("070000803f070000803f00", "one value"),
            ("fe00", "doesn't know"),
            ("06fe0000", "doesn't know"),
            ("19b92c01c400", "doesn't name"),
            ("070000c07f00", "no number"),
            ("070000803f040000000000", "leads nowhere"),
            ("070000803f040a001200070000000002ff00070000000000", "leads outside"),
        ] {
            let e = read(hex, &[]).err().unwrap_or_else(|| panic!("{hex} read"));
            assert!(e.contains(why), "{hex}: {e}");
        }
        let deep = format!("070000803f{}00", "18".repeat(200));
        assert!(read(&deep, &[]).err().unwrap().contains("deeper"));
    }
}
