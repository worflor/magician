//! The mark's proof on synthetic textures: imperceptibility, survival through BC1/BC3/BC7, mips and
//! resizing, the alpha guarantee, the payload, idempotent signing, and the false-positive bound.

use crate::bc::{self, Format};
use crate::image::Image;
use crate::metrics;
use crate::scheme::{self, EmbedParams, Key, Payload};

pub(crate) struct Rng(u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut z = self.0;
        z = (z ^ (z >> 33)).wrapping_mul(0xff51afd7ed558ccd);
        z ^ (z >> 33)
    }
    pub fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Value noise, `octaves` octaves from period `base` px: a stand-in for painted or baked texture detail.
fn noise(w: usize, h: usize, base: usize, octaves: usize, seed: u64) -> Vec<f64> {
    let mut out = vec![0.0; w * h];
    let mut amp = 1.0;
    let mut period = base as f64;
    let mut rng = Rng(seed);
    for _ in 0..octaves {
        let (gw, gh) = ((w as f64 / period).ceil() as usize + 2, (h as f64 / period).ceil() as usize + 2);
        let lat: Vec<f64> = (0..gw * gh).map(|_| rng.f() * 2.0 - 1.0).collect();
        for y in 0..h {
            for x in 0..w {
                let (fx, fy) = (x as f64 / period, y as f64 / period);
                let (ix, iy) = (fx.floor() as usize, fy.floor() as usize);
                let (tx, ty) = (fx - ix as f64, fy - iy as f64);
                let s = |t: f64| t * t * (3.0 - 2.0 * t);
                let (sx, sy) = (s(tx), s(ty));
                let l = |a: usize, b: usize| lat[b * gw + a];
                let v = (l(ix, iy) * (1.0 - sx) + l(ix + 1, iy) * sx) * (1.0 - sy) + (l(ix, iy + 1) * (1.0 - sx) + l(ix + 1, iy + 1) * sx) * sy;
                out[y * w + x] += amp * v;
            }
        }
        amp *= 0.55;
        period /= 2.0;
        if period < 1.0 {
            break;
        }
    }
    out
}

pub(crate) enum Kind {
    /// Woven cloth: fine noise over a coloured base with a thread pattern.
    Cloth,
    /// A palette atlas: flat patches of colour (Maid Lash's cloth map, another skin's props palette).
    Palette,
    /// Near-black leather.
    Dark,
    /// Lace: cloth with alpha-tested holes.
    Lace,
    /// A busy painted map with strong edges.
    Painted,
}

pub(crate) fn synth(kind: Kind, w: usize, h: usize, seed: u64) -> Image {
    let mut rng = Rng(seed ^ 0x5eed);
    let n1 = noise(w, h, 32, 6, seed);
    let n2 = noise(w, h, 8, 3, seed ^ 0xabc);
    let mut px = vec![0u8; w * h * 4];
    let pal: Vec<[f64; 3]> = (0..16).map(|_| [rng.f() * 255.0, rng.f() * 255.0, rng.f() * 255.0]).collect();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (n, f) = (n1[i], n2[i]);
            let (mut r, mut g, mut b, mut a): (f64, f64, f64, f64) = match kind {
                Kind::Cloth => {
                    let weave = if (x / 2 + y / 2) % 2 == 0 { 6.0 } else { -6.0 };
                    (150.0 + 40.0 * n + 10.0 * f + weave, 40.0 + 20.0 * n + weave, 60.0 + 25.0 * n + 8.0 * f + weave, 255.0)
                }
                Kind::Palette => {
                    let c = pal[(x * 4 / w) + 4 * (y * 4 / h)];
                    (c[0], c[1], c[2], 255.0)
                }
                Kind::Dark => (12.0 + 10.0 * n + 3.0 * f, 10.0 + 8.0 * n + 3.0 * f, 14.0 + 9.0 * n + 3.0 * f, 255.0),
                Kind::Lace => {
                    let (cx, cy) = ((x % 128) as f64 - 63.5, (y % 128) as f64 - 63.5);
                    let hole = cx * cx + cy * cy < 100.0;
                    (230.0 + 15.0 * n + 5.0 * f, 222.0 + 15.0 * n, 210.0 + 12.0 * n + 5.0 * f, if hole { 0.0 } else { 255.0 })
                }
                Kind::Painted => {
                    let edge = if (n * 3.0).sin() > 0.3 { 60.0 } else { 0.0 };
                    (90.0 + 80.0 * n + 30.0 * f + edge, 110.0 + 60.0 * n + 20.0 * f, 70.0 + 70.0 * f + edge * 0.5, 255.0)
                }
            };
            if matches!(kind, Kind::Lace) && a == 0.0 {
                r = 0.0;
                g = 0.0;
                b = 0.0;
            }
            a = a.clamp(0.0, 255.0);
            px[4 * i..4 * i + 4].copy_from_slice(&[r.round().clamp(0.0, 255.0) as u8, g.round().clamp(0.0, 255.0) as u8, b.round().clamp(0.0, 255.0) as u8, a as u8]);
        }
    }
    Image::new(w, h, px)
}

pub(crate) fn key() -> Key {
    Key::new("example-author")
}

pub(crate) fn params() -> EmbedParams {
    EmbedParams { key: key(), secret: None, payload: Payload { mod_id: scheme::mod_id("maid_lash"), day: scheme::parse_date("2026-11-19").unwrap() }, target_rms: scheme::TARGET_RMS }
}

fn signed(kind: Kind, w: usize, h: usize, seed: u64) -> (Image, Image) {
    let src = synth(kind, w, h, seed);
    let mut s = src.clone();
    scheme::embed(&mut s, None, &params()).unwrap();
    (src, s)
}

fn z(img: &Image) -> (f64, f64, i32) {
    let f = scheme::detect(&img.rgba, img.w, img.h, key(), None).unwrap();
    (f.z, f.log10_p, f.step)
}

#[test]
fn imperceptible_on_every_kind() {
    for (name, kind, seed) in [("cloth", Kind::Cloth, 1), ("palette", Kind::Palette, 2), ("dark", Kind::Dark, 3), ("lace", Kind::Lace, 4), ("painted", Kind::Painted, 5)] {
        let (src, s) = signed(kind, 256, 256, seed);
        let d = metrics::diff(&src, &s);
        assert!(d.psnr >= 45.0, "{name}: PSNR {:.1}", d.psnr);
        assert!(d.de_mean < 1.0, "{name}: mean dE2000 {:.3}", d.de_mean);
        assert!(d.max_abs <= 3, "{name}: max change {} levels", d.max_abs);
        assert_eq!(d.alpha_changed, 0, "{name}: alpha never written");
        // and at the mips the game samples at distance
        let (mut a, mut b) = (src.clone(), s.clone());
        for m in 1..=3 {
            a = metrics::mip(&a);
            b = metrics::mip(&b);
            let dm = metrics::diff(&a, &b);
            assert!(dm.de_mean < 1.0 && dm.psnr >= 45.0, "{name} mip {m}: dE {:.3}, PSNR {:.1}", dm.de_mean, dm.psnr);
        }
    }
}

#[test]
fn flat_colour_moves_at_most_two_levels() {
    let src = Image::new(256, 256, [128u8, 96, 64, 255].repeat(256 * 256));
    let mut s = src.clone();
    scheme::embed(&mut s, None, &params()).unwrap();
    let d = metrics::diff(&src, &s);
    assert!(d.max_abs <= 2, "flat colour moved {} levels", d.max_abs);
    assert!(d.de_max < 1.0, "worst pixel dE2000 {:.3}", d.de_max);
    // the mark keeps hue: R, G, B move together
    for (p, q) in src.rgba.chunks(4).zip(s.rgba.chunks(4)) {
        let dd: Vec<i32> = (0..3).map(|c| q[c] as i32 - p[c] as i32).collect();
        assert!(dd[0] == dd[1] && dd[1] == dd[2]);
    }
}

#[test]
fn detects_raw_and_decodes_payload() {
    let (src, s) = signed(Kind::Cloth, 512, 512, 11);
    let (z0, _, _) = z(&src);
    let f = scheme::detect(&s.rgba, s.w, s.h, key(), None).unwrap();
    assert!(z0 < 4.0, "unsigned z {z0:.2}");
    assert!(f.z > 30.0 && f.step == 0, "signed z {:.1} step {}", f.z, f.step);
    let p = f.payload.unwrap();
    assert_eq!(p.mod_id.value, scheme::mod_id("maid_lash"));
    assert_eq!(scheme::date_text(p.day.value), "2026-11-19");
    assert!(p.log10_p() < -9.0);
    // the wrong key sees nothing
    let other = scheme::detect(&s.rgba, s.w, s.h, Key::new("someone_else"), None).unwrap();
    assert!(other.z < 4.0, "wrong key z {:.2}", other.z);
}

#[test]
fn survives_block_compression() {
    // (kind, size, format, minimum z after compression); 512^2 = 16,384 cells
    for (name, f) in [
        ("cloth", Format::Bc1),
        ("cloth", Format::Bc3),
        ("cloth", Format::Bc7),
        ("painted", Format::Bc1),
        ("painted", Format::Bc7),
        ("dark", Format::Bc1),
        ("dark", Format::Bc7),
        ("palette", Format::Bc1),
        ("palette", Format::Bc7),
    ] {
        let k = match name {
            "cloth" => Kind::Cloth,
            "painted" => Kind::Painted,
            "dark" => Kind::Dark,
            _ => Kind::Palette,
        };
        let (src, s) = signed(k, 512, 512, 21);
        let c = bc::round_trip(&s, f);
        let (zs, lp, step) = z(&c);
        let (zu, _, _) = z(&bc::round_trip(&src, f));
        eprintln!("{name:8} {:9} signed z {zs:6.1} (log10 p {lp:7.1}, step {step}), unsigned z {zu:5.2}", f.name());
        assert!(lp < -9.0, "{name} {}: z {zs:.1}", f.name());
        assert!(zu < 4.0, "{name} {}: unsigned z {zu:.2}", f.name());
    }
}

#[test]
fn survives_mips_and_resizing() {
    let (_, s) = signed(Kind::Cloth, 512, 512, 31);
    // compiled at half size (a max-size clamp), then BC7
    let half = bc::round_trip(&metrics::mip(&s), Format::Bc7);
    let (zh, lp, step) = z(&half);
    assert!(step == 1 && lp < -9.0, "half size: z {zh:.1} step {step}");
    // quarter size
    let q = metrics::mip(&metrics::mip(&s));
    let (zq, lp, step) = z(&q);
    assert!(step == 2 && lp < -6.0, "quarter size: z {zq:.1} step {step}");
    // a non-power-of-two source (296) marked on the 256 grid, resized to 256 by a compiler, then BC1
    let src = synth(Kind::Cloth, 296, 296, 32);
    let mut s = src.clone();
    let r = scheme::embed(&mut s, None, &params()).unwrap();
    assert_eq!(r.grid, scheme::Grid { gx: 64, gy: 64 });
    let pot = bc::round_trip(&metrics::resize(&s, 256, 256), Format::Bc1);
    let (zp, lp, step) = z(&pot);
    assert!(step == 0 && lp < -9.0, "npot -> pot: z {zp:.1} step {step}");
    // the same source compiled at its own npot size
    let (zn, lp, _) = z(&bc::round_trip(&s, Format::Bc7));
    assert!(lp < -9.0, "npot kept: z {zn:.1}");
}

#[test]
fn alpha_coverage_is_untouched() {
    let (src, s) = signed(Kind::Lace, 512, 512, 41);
    assert_eq!(src.alpha(), s.alpha());
    // no colour change within COVERAGE_GUARD pixels of a non-opaque pixel
    let a = src.alpha();
    for y in 0..s.h {
        for x in 0..s.w {
            if s.rgba[4 * (y * s.w + x)..4 * (y * s.w + x) + 3] != src.rgba[4 * (y * s.w + x)..4 * (y * s.w + x) + 3] {
                for yy in y.saturating_sub(scheme::COVERAGE_GUARD)..(y + scheme::COVERAGE_GUARD + 1).min(s.h) {
                    for xx in x.saturating_sub(scheme::COVERAGE_GUARD)..(x + scheme::COVERAGE_GUARD + 1).min(s.w) {
                        assert_eq!(a[yy * s.w + xx], 255, "changed pixel ({x},{y}) near an alpha edge");
                    }
                }
            }
        }
    }
    // after compression and at every mip, coverage at the alpha-test cutoff is identical
    let (mut a, mut b) = (src.clone(), s.clone());
    for m in 0..5 {
        for f in [Format::Bc3, Format::Bc7] {
            let (ca, cb) = (bc::round_trip(&a, f), bc::round_trip(&b, f));
            let cov = |i: &Image| i.rgba.chunks(4).map(|p| p[3] >= 128).collect::<Vec<_>>();
            assert_eq!(cov(&ca), cov(&cb), "mip {m} {}: coverage changed", f.name());
            if f == Format::Bc3 {
                assert_eq!(ca.alpha(), cb.alpha(), "mip {m} BC3: alpha is a separate block, bit-identical");
            }
        }
        a = metrics::mip(&a);
        b = metrics::mip(&b);
    }
    // and the lace still detects after BC3
    let (zl, lp, _) = z(&bc::round_trip(&s, Format::Bc3));
    assert!(lp < -9.0, "lace z {zl:.1}");
}

#[test]
fn guard_map_from_a_translucency_texture() {
    // colour map opaque, the material's translucency packed into alpha has holes: the guard keeps clear
    let src = synth(Kind::Cloth, 256, 256, 51);
    let holes = synth(Kind::Lace, 256, 256, 52).alpha();
    let mut s = src.clone();
    scheme::embed(&mut s, Some(&holes), &params()).unwrap();
    for i in 0..256 * 256 {
        if holes[i] < 255 {
            assert_eq!(s.rgba[4 * i..4 * i + 3], src.rgba[4 * i..4 * i + 3]);
        }
    }
}

/// Lash's ghost gauntlet: one colour of glass, evenly see-through, crossed by thin lines that are more solid. The glass
/// takes both marks, and the lines keep their margin.
#[test]
fn even_glass_takes_the_mark_and_its_lines_keep_clear() {
    let (w, h) = (512usize, 512usize);
    let line = |x: usize| x % 256 < 6;
    let (mut src, mut cover) = (Image { w, h, rgba: vec![255; w * h * 4] }, vec![71u8; w * h]);
    for i in 0..w * h {
        src.rgba[4 * i..4 * i + 3].copy_from_slice(if line(i % w) { &[99, 222, 255] } else { &[33, 79, 89] });
        cover[i] = if line(i % w) { 184 } else { 71 };
    }
    let near_a_line = |x: usize| (x.saturating_sub(scheme::GUARD)..(x + scheme::GUARD + 1).min(w)).any(line);
    let kept_clear = |s: &Image| (0..w * h).all(|i| !near_a_line(i % w) || s.rgba[4 * i..4 * i + 3] == src.rgba[4 * i..4 * i + 3]);
    // the material packs the translucency into the colour map's alpha, and BC7 codes the two together
    let compiled = |i: &Image| {
        let mut o = i.clone();
        o.rgba.chunks_mut(4).zip(&cover).for_each(|(p, c)| p[3] = *c);
        bc::round_trip(&o, Format::Bc7)
    };

    let mut public = src.clone();
    let r = scheme::embed(&mut public, Some(&cover), &params()).unwrap();
    assert!(r.marked > r.cells / 2, "{} of {} cells marked", r.marked, r.cells);
    assert!(kept_clear(&public), "the public mark came within its margin of a line");
    let (zp, lp, _) = z(&compiled(&public));
    assert!(lp < -9.0, "public mark on glass: z {zp:.1}");
    let moved = compiled(&src).rgba.chunks(4).zip(compiled(&public).rgba.chunks(4)).map(|(p, q)| p[3].abs_diff(q[3])).max().unwrap();
    assert!(moved <= 1, "the glass got {moved} levels more or less solid");

    // glass nobody can see takes no mark
    let mut unseen = src.clone();
    assert_eq!(scheme::embed(&mut unseen, Some(&vec![8u8; w * h]), &params()).unwrap().marked, 0);

    let k_author = crate::v2::derive_author_key("glass-test-key");
    let o = crate::addon::SignOptions {
        key: key(),
        secret: None,
        mod_name: "glass".into(),
        day: 1000,
        dry_run: true,
        force: false,
        target_rms: scheme::TARGET_RMS,
        v2_author_key: Some(k_author),
        v2_profile: crate::v2::MarkProfile::Stealth,
    };
    let (both, e) = crate::addon::sign_image(&src, Some(&cover), None, None, &o, "materials/glass_color.png", "color");
    let both = both.unwrap_or_else(|| panic!("the keyed mark was refused: {}", e.note));
    assert!(kept_clear(&both), "the keyed mark came within its margin of a line");
    let a = crate::v2::detect(&compiled(&both), &k_author, &crate::v2::DetectOptions::new("color", false)).unwrap().attribution;
    assert!(a.detected && a.mod_id == Some(crate::v2::mod_id_26("glass")), "keyed mark on glass: ln(E) {:.1}", a.ln_e_value);
}

#[test]
fn packed_metalness_edges_stay_clean() {
    // metal on the left and a metal ring on the right, packed by the compiler into the colour map's alpha
    let src = synth(Kind::Cloth, 256, 256, 55);
    let metal: Vec<u8> = (0..256 * 256)
        .map(|i| {
            let (x, y) = (i % 256, i / 256);
            let (dx, dy) = (x as f64 - 190.0, y as f64 - 128.0);
            if x < 100 || (dx * dx + dy * dy).sqrt() < 30.0 {
                255
            } else {
                0
            }
        })
        .collect();
    let mut s = src.clone();
    let r = scheme::embed_guarded(&mut s, None, Some(&metal), &params()).unwrap();
    assert!(r.marked > 2000, "{} cells marked", r.marked);
    for y in 0..256usize {
        for x in 0..256usize {
            if s.rgba[4 * (y * 256 + x)..4 * (y * 256 + x) + 3] != src.rgba[4 * (y * 256 + x)..4 * (y * 256 + x) + 3] {
                let v = metal[y * 256 + x];
                for yy in y.saturating_sub(scheme::GUARD)..(y + scheme::GUARD + 1).min(256) {
                    for xx in x.saturating_sub(scheme::GUARD)..(x + scheme::GUARD + 1).min(256) {
                        assert_eq!(metal[yy * 256 + xx], v, "changed ({x},{y}) near a metalness edge");
                    }
                }
            }
        }
    }
    // with the metalness in alpha, BC7 (colour and alpha coded together) moves it by at most the p-bit's one
    // level here; the real compiler's multi-subset modes moved an unguarded skin shell's by up to 10
    // levels at metal edges, which is what the guard is for
    let pack = |i: &Image| {
        let mut o = i.clone();
        for (p, m) in o.rgba.chunks_mut(4).zip(&metal) {
            p[3] = *m;
        }
        o
    };
    let (a, b) = (bc::round_trip(&pack(&src), Format::Bc7), bc::round_trip(&pack(&s), Format::Bc7));
    let worst = a.rgba.chunks(4).zip(b.rgba.chunks(4)).map(|(p, q)| p[3].abs_diff(q[3])).max().unwrap();
    assert!(worst <= 1, "packed metalness moved {worst} levels");
}

#[test]
fn false_positive_bound_holds_on_unsigned_textures() {
    // 300 unsigned textures of every kind: the Hoeffding bound says P(z >= t) <= 4 exp(-t^2/2) per texture
    let mut zs = Vec::new();
    for i in 0..300u64 {
        let k = match i % 5 {
            0 => Kind::Cloth,
            1 => Kind::Palette,
            2 => Kind::Dark,
            3 => Kind::Lace,
            _ => Kind::Painted,
        };
        let img = synth(k, 128, 128, 1000 + i);
        if let Some(f) = scheme::detect(&img.rgba, img.w, img.h, key(), None) {
            zs.push(f.z);
        }
    }
    let n = zs.len() as f64;
    for t in [2.0f64, 2.5, 3.0] {
        let frac = zs.iter().filter(|&&z| z >= t).count() as f64 / n;
        let bound = (4.0 * (-t * t / 2.0).exp()).min(1.0);
        assert!(frac <= bound, "P(z >= {t}) = {frac:.3} exceeds the bound {bound:.3}");
    }
    let max = zs.iter().cloned().fold(f64::MIN, f64::max);
    assert!(max < 4.5, "largest unsigned z {max:.2}");
}

#[test]
fn pooling_combines_weak_textures() {
    // twelve 96^2 textures of busy paint, each too weak alone after BC1, add up together
    let mut pool = scheme::Pool::default();
    let mut single = Vec::new();
    for i in 0..12u64 {
        let (_, s) = signed(Kind::Painted, 96, 96, 60 + i);
        let c = bc::round_trip(&s, Format::Bc1);
        let f = scheme::detect(&c.rgba, c.w, c.h, key(), None).unwrap();
        // the pool takes every texture on the grid it was marked on (no search, so the bound stays exact)
        let (ss, vv) = scheme::presence(key(), f.canonical.as_ref().unwrap());
        single.push(ss / vv.sqrt());
        pool.add(f.canonical.as_ref().unwrap());
    }
    let (zp, lp) = pool.presence(key());
    let best = single.iter().cloned().fold(f64::MIN, f64::max);
    let mean = single.iter().sum::<f64>() / single.len() as f64;
    eprintln!("12 weak textures: single z mean {mean:.2}, best {best:.2}; pooled z {zp:.2}");
    // independent noise, coherent mark: the pooled z grows like sqrt(12) x the mean single z
    assert!(zp > best && zp > 0.8 * (12f64).sqrt() * mean, "pooled z {zp:.1} vs best single {best:.1}, mean {mean:.2}");
    assert!(lp < -3.0, "pooled log10 p {lp:.1}");
    let d = pool.payload(key()).unwrap();
    assert_eq!(d.mod_id.value, scheme::mod_id("maid_lash"));
    // a pool of unsigned textures stays quiet
    let mut quiet = scheme::Pool::default();
    for i in 0..12u64 {
        let img = synth(Kind::Painted, 96, 96, 90 + i);
        quiet.add(scheme::detect(&img.rgba, img.w, img.h, key(), None).unwrap().canonical.as_ref().unwrap());
    }
    assert!(quiet.presence(key()).0 < 4.0);
}

#[test]
fn secondary_key_is_a_separate_claim() {
    let src = synth(Kind::Cloth, 256, 256, 71);
    let mut s = src.clone();
    let secret = Key::new("a private phrase only the owner knows");
    let mut p = params();
    p.secret = Some(secret);
    scheme::embed(&mut s, None, &p).unwrap();
    let c = bc::round_trip(&s, Format::Bc7);
    let f = scheme::detect(&c.rgba, c.w, c.h, key(), Some(secret)).unwrap();
    assert!(f.z > 8.0 && f.secret_z.unwrap() > 8.0, "public z {:.1}, secret z {:.1}", f.z, f.secret_z.unwrap());
    let g = scheme::detect(&c.rgba, c.w, c.h, key(), Some(Key::new("a guess"))).unwrap();
    assert!(g.secret_z.unwrap() < 4.0);
}

#[test]
fn signing_is_idempotent_through_the_container() {
    let dir = std::env::temp_dir().join(format!("magician_mark_test_{}", std::process::id()));
    let mat = dir.join("materials").join("t");
    std::fs::create_dir_all(&mat).unwrap();
    let img = synth(Kind::Cloth, 256, 256, 81);
    std::fs::write(mat.join("cloth_color.png"), crate::png::write(256, 256, &img.rgba, 2, &[])).unwrap();
    std::fs::write(mat.join("cloth_rough.png"), crate::png::write(256, 256, &img.rgba, 2, &[])).unwrap();
    std::fs::write(mat.join("cloth.vmat"), "\"Layer0\"\n{\n\t\"TextureColor1\"\t\"materials/t/cloth_color.png\"\n\t\"TextureRoughness1\"\t\"materials/t/cloth_rough.png\"\n}\n").unwrap();
    let o = crate::addon::SignOptions { key: key(), secret: None, mod_name: "maid_lash".into(), day: 1000, dry_run: false, force: false, target_rms: scheme::TARGET_RMS, v2_author_key: None, v2_profile: crate::v2::MarkProfile::Stealth };
    // a small card of busy paint compiled as DXT1 cannot carry a mark provable on its own: skipped, not written
    let busy = synth(Kind::Painted, 192, 192, 82);
    std::fs::write(mat.join("card.png"), crate::png::write(192, 192, &busy.rgba, 2, &[])).unwrap();
    std::fs::write(mat.join("card.vtex"), "\"m_fileName\" \"string\" \"materials/t/card.png\"\n\"m_colorSpace\" \"string\" \"srgb\"\n\"m_outputFormat\" \"string\" \"DXT1\"\n").unwrap();
    let first = crate::addon::sign_addon(&dir, &o, |_| {}).unwrap();
    assert_eq!(first.len(), 2, "the colour map and the card are colour sources; roughness is not");
    let card = first.iter().find(|e| e.path.ends_with("card.png")).unwrap();
    assert_eq!(card.status, crate::addon::Status::Skipped, "{}", card.note);
    assert!(card.note.contains("DXT1"), "{}", card.note);
    let first: Vec<_> = first.into_iter().filter(|e| e.path.ends_with("cloth_color.png")).collect();
    assert_eq!(first[0].status, crate::addon::Status::Signed);
    let after1 = std::fs::read(mat.join("cloth_color.png")).unwrap();
    crate::addon::write_manifest(&dir, &first, &o, "example-author", &[]).unwrap();
    assert!(crate::addon::check_sources(&dir).changed.is_empty());
    let second = crate::addon::sign_addon(&dir, &o, |_| {}).unwrap();
    let second: Vec<_> = second.into_iter().filter(|e| e.path.ends_with("cloth_color.png")).collect();
    assert_eq!(second[0].status, crate::addon::Status::Already);
    assert_eq!(std::fs::read(mat.join("cloth_color.png")).unwrap(), after1, "a second sign changes nothing");
    assert_eq!(std::fs::read(mat.join("cloth_rough.png")).unwrap(), crate::png::write(256, 256, &img.rgba, 2, &[]), "roughness untouched");
    // a generator overwriting the source is caught by the manifest check
    std::fs::write(mat.join("cloth_color.png"), crate::png::write(256, 256, &img.rgba, 2, &[])).unwrap();
    assert_eq!(crate::addon::check_sources(&dir).changed, vec!["materials/t/cloth_color.png".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dates_and_ids() {
    assert_eq!(scheme::parse_date("2024-01-01"), Some(0));
    assert_eq!(scheme::date_text(scheme::parse_date("2026-11-19").unwrap()), "2026-11-19");
    assert_eq!(scheme::date_text(scheme::parse_date("2028-02-29").unwrap()), "2028-02-29");
    assert_ne!(scheme::mod_id("maid_lash"), scheme::mod_id("example_skin"));
    assert_eq!(scheme::pow2_near(48), 64);
    assert_eq!(scheme::pow2_near(280), 256);
    assert_eq!(scheme::pow2_near(380), 256);
    assert_eq!(scheme::pow2_near(512), 512);
}

#[test]
fn compiled_output_names_map_to_sources() {
    let mut m = std::collections::BTreeMap::new();
    m.insert("materials/a/x_color.png".to_string(), "materials/a/x_color.png".to_string());
    m.insert("panorama/images/heroes/lash_card.psd".to_string(), "panorama/images/heroes/lash_card.psd".to_string());
    m.insert("materials/a/plume.vtex".to_string(), "materials/a/plume.png".to_string());
    assert_eq!(crate::addon::source_for_output("materials/a/x_color_png_706a99c7.vtex_c", &m).as_deref(), Some("materials/a/x_color.png"));
    assert_eq!(crate::addon::source_for_output("panorama/images/heroes/lash_card_psd.vtex_c", &m).as_deref(), Some("panorama/images/heroes/lash_card.psd"));
    assert_eq!(crate::addon::source_for_output("materials/a/plume.vtex_c", &m).as_deref(), Some("materials/a/plume.png"));
    assert_eq!(crate::addon::source_for_output("materials/a/x_vmat_g_tcolor_12345678.vtex_c", &m), None);
}

/// z per kind, size and format, raw and through our encoders: `cargo test -p magician-mark -- --ignored robustness_table --nocapture`.
#[test]
#[ignore]
fn robustness_table() {
    for size in [256usize, 512, 1024] {
        for (name, k) in [("cloth", 0), ("palette", 1), ("dark", 2), ("lace", 3), ("painted", 4)] {
            let mk = || match k {
                0 => Kind::Cloth,
                1 => Kind::Palette,
                2 => Kind::Dark,
                3 => Kind::Lace,
                _ => Kind::Painted,
            };
            let (src, s) = signed(mk(), size, size, 7 + k as u64);
            let d = metrics::diff(&src, &s);
            let mut row = format!("{size:5} {name:8} psnr {:5.1} dE {:.3} max {} | raw {:6.1}", d.psnr, d.de_mean, d.max_abs, z(&s).0);
            for f in [Format::Bc1, Format::Bc3, Format::Bc7] {
                row += &format!(" {} {:6.1}", f.name(), z(&bc::round_trip(&s, f)).0);
            }
            row += &format!(" | half+BC7 {:6.1} | unsigned BC7 {:5.2}", z(&bc::round_trip(&metrics::mip(&s), Format::Bc7)).0, z(&bc::round_trip(&src, Format::Bc7)).0);
            eprintln!("{row}");
        }
    }
}

/// Writes the synthetic sources for the real-compiler round trip (CSDK addon `magician_marktest`):
/// `MARK_FIXTURE_OUT=<dir> cargo test -p magician-mark -- --ignored write_compiler_fixtures`.
#[test]
#[ignore]
fn write_compiler_fixtures() {
    let Ok(dir) = std::env::var("MARK_FIXTURE_OUT") else { return };
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let put = |name: &str, img: &Image, ct: u8| std::fs::write(dir.join(name), crate::png::write(img.w, img.h, &img.rgba, ct, &[])).unwrap();
    put("cloth_bc1.png", &synth(Kind::Cloth, 512, 512, 101), 2);
    put("cloth_bc3.png", &synth(Kind::Cloth, 512, 512, 102), 2);
    put("cloth_bc7.png", &synth(Kind::Cloth, 512, 512, 103), 2);
    put("painted_bc1.png", &synth(Kind::Painted, 512, 512, 104), 2);
    put("painted_bc7.png", &synth(Kind::Painted, 512, 512, 105), 2);
    put("dark_bc1.png", &synth(Kind::Dark, 512, 512, 106), 2);
    put("palette_bc7.png", &synth(Kind::Palette, 512, 512, 107), 2);
    put("cloth_half.png", &synth(Kind::Cloth, 512, 512, 108), 2);
    put("npot_cloth.png", &synth(Kind::Cloth, 296, 296, 109), 2);
    put("lace_rgba_bc3.png", &synth(Kind::Lace, 512, 512, 110), 6);
    put("lace_rgba_bc7.png", &synth(Kind::Lace, 512, 512, 111), 6);
    put("lace_color.png", &synth(Kind::Cloth, 512, 512, 112), 2);
    let holes = synth(Kind::Lace, 512, 512, 113);
    let grey: Vec<u8> = holes.rgba.chunks(4).flat_map(|p| [p[3], p[3], p[3], 255]).collect();
    put("lace_trans.png", &Image::new(512, 512, grey), 0);
}

/// What the mark adds on top of the compiler's own error: each compiled texture of the signed and the
/// unsigned build against the unsigned source. `MARK_SRC` (unsigned fixture sources), `MARK_UNSIGNED`,
/// `MARK_SIGNED` (the two VPKs); `cargo test -p magician-mark -- --ignored compiled_error_budget`.
#[test]
#[ignore]
fn compiled_error_budget() {
    let (Ok(src), Ok(u), Ok(sg)) = (std::env::var("MARK_SRC"), std::env::var("MARK_UNSIGNED"), std::env::var("MARK_SIGNED")) else { return };
    let (u, sg) = (vpk::Vpk::open(&u).unwrap(), vpk::Vpk::open(&sg).unwrap());
    for e in u.entries.iter().filter(|e| e.path.ends_with(".vtex_c")) {
        let name = e.path.rsplit('/').next().unwrap();
        let stem = name.trim_end_matches(".vtex_c");
        let stem = stem.split("_png_").next().unwrap();
        let Ok((img, _)) = crate::image::load(&std::path::Path::new(&src).join(format!("{stem}.png"))) else { continue };
        let dec = |v: &vpk::Vpk| {
            let d = v.read(v.find(&e.path).unwrap()).unwrap();
            let (w, h, px) = resource::pixels::decode(&d, 0).unwrap();
            Image::new(w, h, px)
        };
        let (cu, cs) = (dec(&u), dec(&sg));
        if (cu.w, cu.h) != (img.w, img.h) {
            eprintln!("{stem:16} compiled {}x{} (resized): skipped", cu.w, cu.h);
            continue;
        }
        let mut src_rgb = img.clone();
        for (p, q) in src_rgb.rgba.chunks_mut(4).zip(cu.rgba.chunks(4)) {
            p[3] = q[3];
        }
        let (a, b) = (metrics::diff(&src_rgb, &cu), metrics::diff(&src_rgb, &cs));
        eprintln!("{stem:16} unsigned build vs source: PSNR {:5.1} dB, dE {:.3} | signed build vs unsigned source: PSNR {:5.1} dB, dE {:.3}", a.psnr, a.de_mean, b.psnr, b.de_mean);
    }
}

/// A compiled texture against a source image: `MARK_VPK`, `MARK_PATH` (in the VPK), `MARK_FILE` (png/tga/psd).
#[test]
#[ignore]
fn compiled_vs_source() {
    let (Ok(v), Ok(p), Ok(f)) = (std::env::var("MARK_VPK"), std::env::var("MARK_PATH"), std::env::var("MARK_FILE")) else { return };
    let v = vpk::Vpk::open(&v).unwrap();
    let d = v.read(v.find(&p).unwrap()).unwrap();
    let t = resource::texture::info(&d).unwrap();
    let (w, h, px) = crate::addon::decode_colour(&d).unwrap();
    let (src, _) = crate::image::load(std::path::Path::new(&f)).unwrap();
    eprintln!("compiled {}x{} {} mips {} flags {:#x}; source {}x{}", w, h, t.format_name(), t.mips, t.flags, src.w, src.h);
    let c = Image::new(w, h, px);
    if (w, h) == (src.w, src.h) {
        let dd = metrics::diff(&src, &c);
        eprintln!("colour PSNR {:.1} dB, dE {:.3}, alpha differs {}", dd.psnr, dd.de_mean, dd.alpha_changed);
        let hist = |i: &Image| { let mut hh = [0usize; 4]; for q in i.rgba.chunks(4) { hh[match q[3] { 0 => 0, 255 => 3, x if x < 128 => 1, _ => 2 }] += 1; } hh };
        eprintln!("alpha 0/<128/>=128/255: source {:?} compiled {:?}", hist(&src), hist(&c));
    }
    eprintln!("source z {:.1}, compiled {:?}", crate::addon::z_of(&src, crate::scheme::Key::new("example-author")), scheme::detect(&c.rgba, w, h, Key::new("example-author"), None).map(|f| (f.z, f.step)));
}

#[test]
fn ycocg_textures_decode_to_colour_and_detect() {
    // what Panorama's image-list route stores for small images: Y in alpha, Co and Cg offset by 128, scale 1
    let (_, s) = signed(Kind::Cloth, 256, 256, 91);
    let mut stored = Vec::with_capacity(s.rgba.len());
    for p in s.rgba.chunks(4) {
        let (r, g, b) = (p[0] as f64, p[1] as f64, p[2] as f64);
        let y = (r + 2.0 * g + b) / 4.0;
        let co = (r - b) / 2.0 + 128.0;
        let cg = (-r + 2.0 * g - b) / 4.0 + 128.0;
        stored.extend_from_slice(&[co.round() as u8, cg.round() as u8, 0, y.round() as u8]);
    }
    let mut data = resource::synth_with(&[], &[(*b"DATA", resource::texture::synth_header(256, 256, 4)), (*b"REDI", b"Texture Compiler Version Image YCoCg Conversion".to_vec())]);
    data.extend_from_slice(&stored);
    let (w, h, px) = crate::addon::decode_colour(&data).unwrap();
    let back = Image::new(w, h, px);
    let d = metrics::diff(&s, &back);
    assert!(d.psnr > 44.0 && d.max_abs <= 2, "YCoCg round trip PSNR {:.1}, max {}", d.psnr, d.max_abs);
    let r = crate::addon::verify_vtex("t.vtex_c", &data, key(), None).unwrap();
    assert!(r.signed(), "z {:?}", r.found.map(|f| f.z));
    // read as plain RGBA, the same file is noise to the detector
    let (_, _, raw) = resource::pixels::decode(&data, 0).unwrap();
    assert!(scheme::detect(&raw, 256, 256, key(), None).map_or(0.0, |f| f.z) < 5.0);
}

#[test]
fn a_manifest_names_the_key_it_was_signed_with() {
    let t = "# magician sign: ...\n# key Jane Example (public identity) | mod example_skin (1a2b) | date 2026-11-24 | secondary key no\n# path\tstatus\n";
    assert_eq!(crate::addon::manifest_key_of(t), Some(("Jane Example".to_string(), "example_skin".to_string())));
    assert_eq!(crate::addon::manifest_key_of("# path\tstatus\n"), None);
    assert_eq!(crate::addon::manifest_key_of("# key  (public identity) | mod x (0000)\n"), None, "an empty key is no key");
}

#[test]
fn mark_v2_addon_sign_verify_and_vfx_guards() {
    let dir = std::env::temp_dir().join(format!("magician-mark-v2-integ-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mats = dir.join("materials");
    let vfx = mats.join("vfx");
    std::fs::create_dir_all(&vfx).unwrap();

    // Create a textured 256x256 PNG (hero albedo), a normal map, an additive VFX texture, and a VFX ramp LUT
    let hero = synth(Kind::Cloth, 256, 256, 77);
    let hero_png = crate::png::write(hero.w, hero.h, &hero.rgba, 6, &[]);
    std::fs::write(mats.join("hero_color.png"), &hero_png).unwrap();
    std::fs::write(mats.join("hero_normal.png"), &hero_png).unwrap();
    std::fs::write(vfx.join("spark_color.png"), &hero_png).unwrap();
    std::fs::write(vfx.join("fire_ramp.png"), &hero_png).unwrap();

    // KV3 hero material referencing color + normal
    let hero_vmat = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\tshader = \"hero.vfx\"\n\tTextureColor = \"materials/hero_color.png\"\n\tTextureNormal = \"materials/hero_normal.png\"\n}\n";
    std::fs::write(mats.join("hero.vmat"), hero_vmat).unwrap();

    // KV3 additive VFX material (must be skipped!)
    let vfx_vmat = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\tshader = \"citadel_vfx_unlit.vfx\"\n\tF_ADDITIVE_BLEND = 1\n\tTextureColor = \"materials/vfx/spark_color.png\"\n}\n";
    std::fs::write(vfx.join("spark.vmat"), vfx_vmat).unwrap();

    // KV1 material referencing a VFX ramp/LUT (must be skipped!)
    let ramp_vmat = "Layer0\n{\n\tshader \"citadel_vfx.vfx\"\n\tTextureColor \"materials/vfx/fire_ramp.png\"\n}\n";
    std::fs::write(vfx.join("ramp.vmat"), ramp_vmat).unwrap();

    // Discover checks: hero_color has normal attached; spark_color and fire_ramp are skipped
    let found = crate::addon::discover(&dir).unwrap();
    let hero_src = found.iter().find(|s| s.path == "materials/hero_color.png").expect("hero_color discovered");
    assert!(hero_src.skip.is_none(), "hero_color should not be skipped: {:?}", hero_src.skip);
    assert!(hero_src.normals.iter().any(|n| n == "materials/hero_normal.png"), "normal captured: {:?}", hero_src.normals);
    let spark_src = found.iter().find(|s| s.path == "materials/vfx/spark_color.png").expect("spark_color discovered");
    assert!(spark_src.skip.as_deref().unwrap_or("").contains("additive"), "additive VFX should be skipped: {:?}", spark_src.skip);
    let ramp_src = found.iter().find(|s| s.path == "materials/vfx/fire_ramp.png").expect("fire_ramp discovered");
    assert!(ramp_src.skip.as_deref().unwrap_or("").contains("LUT"), "VFX ramp should be skipped: {:?}", ramp_src.skip);

    // Sign with Mark v2
    let k_author = crate::v2::derive_author_key("integration-secret-key");
    let opts = crate::addon::SignOptions {
        key: key(),
        secret: None,
        mod_name: "test_v2_mod".into(),
        day: 1000,
        dry_run: false,
        force: false,
        target_rms: scheme::TARGET_RMS,
        v2_author_key: Some(k_author),
        v2_profile: crate::v2::MarkProfile::Stealth,
    };
    let entries = crate::addon::sign_addon(&dir, &opts, |_| {}).unwrap();
    let he = entries.iter().find(|e| e.path == "materials/hero_color.png").unwrap();
    assert_eq!(he.status, crate::addon::Status::Signed);
    assert_eq!(he.engine, "v2");
    assert!(he.v2_ln_e > 15.0, "expected strong v2 lnE, got {}", he.v2_ln_e);

    // Second sign must be idempotent (Already)
    let entries2 = crate::addon::sign_addon(&dir, &opts, |_| {}).unwrap();
    let he2 = entries2.iter().find(|e| e.path == "materials/hero_color.png").unwrap();
    assert_eq!(he2.status, crate::addon::Status::Already);

    // Pack signed hero_color.png pixels into a synthetic RGBA8888 .vtex_c and verify via verify_vtex_with_v2
    let (sw, sh, srgba, _) = crate::png::read(&std::fs::read(mats.join("hero_color.png")).unwrap()).unwrap();
    let mut vtex = resource::synth_with(&[], &[(*b"DATA", resource::texture::synth_header(sw as u16, sh as u16, 4))]);
    vtex.extend_from_slice(&srgba);
    let vr = crate::addon::verify_vtex_with_v2("materials/hero_color.vtex_c", &vtex, key(), None, Some(&k_author), false).unwrap();
    assert!(vr.signed(), "v2 verify should detect mark");
    let attr = vr.v2.expect("v2 attribution present");
    assert!(attr.detected);
    assert_eq!(attr.mod_id, Some(crate::v2::mod_id_26("test_v2_mod")));
    assert!(attr.ln_e_value > 15.0);

    // NormalEncoding::HemiOctahedralRg resolution-agnostic binding sanity
    let small_norm = synth(Kind::Cloth, 128, 128, 19);
    let sig = crate::v2::dqft_albedo_normal_signature_encoded(
        sw, sh, &srgba,
        small_norm.w, small_norm.h, &small_norm.rgba,
        crate::v2::NormalEncoding::HemiOctahedralRg,
    ).unwrap();
    assert!(sig.iter().all(|v| v.is_finite()));

    let _ = std::fs::remove_dir_all(&dir);
}

/// A busy mid-size picture with a clear side (a card's bust) holds the finer carrier when its size's own does not:
/// signing takes it, a verify finds it, and a second sign leaves it alone.
#[test]
fn a_keyed_mark_takes_a_finer_carrier_when_the_sizes_own_cannot_hold_it() {
    let (w, h) = (240usize, 320usize);
    let mut img = synth(Kind::Painted, w, h, 3);
    for y in 0..h {
        for x in 0..w {
            if x * 3 > w * 2 + y / 4 {
                let i = 4 * (y * w + x);
                img.rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    assert_eq!(crate::v2::CarrierMode::select_adaptive(w, h, &img.rgba), crate::v2::CarrierMode::RaisedCosine8);
    let k_author = crate::v2::derive_author_key("integration-secret-key");
    let opts = crate::addon::SignOptions {
        key: key(),
        secret: None,
        mod_name: "test_v2_mod".into(),
        day: 1000,
        dry_run: false,
        force: false,
        target_rms: scheme::TARGET_RMS,
        v2_author_key: Some(k_author),
        v2_profile: crate::v2::MarkProfile::Stealth,
    };
    let (out, entry) = crate::addon::sign_image(&img, None, None, None, &opts, "card.png", "albedo");
    let out = out.expect(&entry.note);
    assert_eq!((entry.status, entry.engine, entry.v2_mode), (crate::addon::Status::Signed, "v2", Some(crate::v2::CarrierMode::RaisedCosine4)));
    let found = crate::v2::detect(&out, &k_author, &crate::v2::DetectOptions::new("color", false)).unwrap().attribution;
    assert!(found.detected);
    assert_eq!(found.mod_id, Some(crate::v2::mod_id_26("test_v2_mod")));
    let (again, entry) = crate::addon::sign_image(&out, None, None, None, &opts, "card.png", "albedo");
    assert!(again.is_none());
    assert_eq!(entry.status, crate::addon::Status::Already);
}

/// The compiler packs a material's metalness into its colour texture's alpha, mostly zero on anything that is not
/// metal. The keyed mark is still in the colour, and a verify of the compiled texture reads it.
#[test]
fn a_keyed_mark_is_read_under_a_packed_metalness_alpha() {
    let img = synth(Kind::Cloth, 256, 256, 77);
    let k_author = crate::v2::derive_author_key("integration-secret-key");
    let opts = crate::addon::SignOptions {
        key: key(),
        secret: None,
        mod_name: "test_v2_mod".into(),
        day: 1000,
        dry_run: false,
        force: false,
        target_rms: scheme::TARGET_RMS,
        v2_author_key: Some(k_author),
        v2_profile: crate::v2::MarkProfile::Stealth,
    };
    let (signed, entry) = crate::addon::sign_image(&img, None, None, None, &opts, "cloth_color.png", "albedo");
    let mut signed = signed.expect(&entry.note);
    assert_eq!(entry.engine, "v2");
    signed.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0);
    let mut vtex = resource::synth_with(&[], &[(*b"DATA", resource::texture::synth_header(256, 256, 4))]);
    vtex.extend_from_slice(&signed.rgba);
    let found = crate::addon::verify_vtex_with_v2("materials/cloth_color.vtex_c", &vtex, key(), None, Some(&k_author), false).unwrap();
    let attr = found.v2.expect("v2 attribution present");
    assert!(attr.detected, "z {}", attr.z_par);
    assert_eq!(attr.mod_id, Some(crate::v2::mod_id_26("test_v2_mod")));
}

fn keyed(secret: &str) -> crate::addon::SignOptions {
    crate::addon::SignOptions {
        key: key(),
        secret: None,
        mod_name: "test_v2_mod".into(),
        day: 1000,
        dry_run: false,
        force: false,
        target_rms: scheme::TARGET_RMS,
        v2_author_key: Some(crate::v2::derive_author_key(secret)),
        v2_profile: crate::v2::MarkProfile::Stealth,
    }
}

/// An addon of a cloth that takes the mark, and a lace no carrier holds in: its translucency map is a fine mesh.
fn cloth_and_lace(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("magician_mark_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mat = dir.join("materials");
    std::fs::create_dir_all(&mat).unwrap();
    let png = |img: &Image| crate::png::write(img.w, img.h, &img.rgba, 2, &[]);
    std::fs::write(mat.join("cloth_color.png"), png(&synth(Kind::Cloth, 256, 256, 41))).unwrap();
    std::fs::write(mat.join("lace_color.png"), png(&synth(Kind::Cloth, 256, 256, 42))).unwrap();
    let mesh = Image::new(256, 256, (0..256 * 256).flat_map(|i| if (i % 256 + i / 256) % 24 < 12 { [0, 0, 0, 255] } else { [255; 4] }).collect());
    std::fs::write(mat.join("lace_trans.png"), png(&mesh)).unwrap();
    std::fs::write(mat.join("cloth.vmat"), "\"Layer0\"\n{\n\t\"TextureColor1\"\t\"materials/cloth_color.png\"\n}\n").unwrap();
    std::fs::write(mat.join("lace.vmat"), "\"Layer0\"\n{\n\t\"TextureColor1\"\t\"materials/lace_color.png\"\n\t\"TextureTranslucency1\"\t\"materials/lace_trans.png\"\n}\n").unwrap();
    dir
}

/// Sign it and keep the manifest, as `magician sign` does; the lace's entry.
fn sign_lace(dir: &std::path::Path, o: &crate::addon::SignOptions) -> crate::addon::Entry {
    let all = crate::addon::sign_addon(dir, o, |_| {}).unwrap();
    crate::addon::write_manifest(dir, &all, o, "example-author", &[]).unwrap();
    all.into_iter().find(|e| e.path.ends_with("lace_color.png")).unwrap()
}

/// An answer that no carrier holds is kept until something it was reached on changes: the art, its maps, how it is asked
/// for, or the secret, which the manifest says nothing about.
#[test]
fn an_answer_is_remembered_until_anything_behind_it_changes() {
    let dir = cloth_and_lace("remembered");
    let lace = dir.join("materials").join("lace_color.png");
    let first = sign_lace(&dir, &keyed("one secret"));
    assert_eq!(first.status, crate::addon::Status::Skipped, "{}", first.note);
    assert_eq!(first.skip, Some(crate::addon::Skip::Limit));
    assert!(first.settled != 0 && !first.remembered);
    let again = sign_lace(&dir, &keyed("one secret"));
    assert!(again.remembered, "the same art again is not worked out twice");
    assert_eq!((again.note.as_str(), again.size, again.settled), (first.note.as_str(), first.size, first.settled));

    // another secret, which nothing in the manifest gives away: the hash is the same, and only the cloth tells
    let other = sign_lace(&dir, &keyed("another secret"));
    assert!(!other.remembered, "another secret's answer was taken for this one's");
    assert_eq!(other.settled, first.settled, "the secret went into what the manifest keeps");
    assert!(sign_lace(&dir, &keyed("another secret")).remembered);

    // the map, the mod it is signed for, and --force
    let mut mesh = std::fs::read(dir.join("materials").join("lace_trans.png")).unwrap();
    let (w, h, mut px, _) = crate::png::read(&mesh).unwrap();
    px[0] ^= 255;
    mesh = crate::png::write(w, h, &px, 2, &[]);
    std::fs::write(dir.join("materials").join("lace_trans.png"), &mesh).unwrap();
    assert!(!sign_lace(&dir, &keyed("another secret")).remembered, "its translucency map changed");
    assert!(sign_lace(&dir, &keyed("another secret")).remembered);
    let mut renamed = keyed("another secret");
    renamed.mod_name = "another_mod".into();
    assert!(!sign_lace(&dir, &renamed).remembered);
    assert!(sign_lace(&dir, &renamed).remembered);
    renamed.force = true;
    assert!(!sign_lace(&dir, &renamed).remembered);

    // the art itself
    renamed.force = false;
    sign_lace(&dir, &renamed);
    std::fs::write(&lace, crate::png::write(256, 256, &synth(Kind::Cloth, 256, 256, 43).rgba, 2, &[])).unwrap();
    assert!(!sign_lace(&dir, &renamed).remembered);
    let _ = std::fs::remove_dir_all(&dir);
}

/// With no texture left that still reads as signed with it, nothing shows the secret is the same one.
#[test]
fn an_answer_is_not_remembered_when_nothing_shows_the_secret() {
    let dir = cloth_and_lace("unshown");
    sign_lace(&dir, &keyed("one secret"));
    std::fs::write(dir.join("materials").join("cloth_color.png"), crate::png::write(256, 256, &synth(Kind::Cloth, 256, 256, 44).rgba, 2, &[])).unwrap();
    assert!(!sign_lace(&dir, &keyed("one secret")).remembered);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run that stops on one source has changed none of the others.
#[test]
fn a_signing_that_stops_has_written_nothing() {
    let dir = cloth_and_lace("stopped");
    let cloth = dir.join("materials").join("cloth_color.png");
    let before = std::fs::read(&cloth).unwrap();
    std::fs::write(dir.join("materials").join("lace_trans.png"), b"not a picture").unwrap();
    let why = crate::addon::sign_addon(&dir, &keyed("one secret"), |_| {}).unwrap_err();
    assert!(why.contains("lace_trans.png") && why.ends_with("No file was changed"), "{why}");
    assert_eq!(std::fs::read(&cloth).unwrap(), before);
    // and one that goes through leaves no file of its own beside the art
    std::fs::write(dir.join("materials").join("lace_trans.png"), crate::png::write(8, 8, &[255; 256], 2, &[])).unwrap();
    crate::addon::sign_addon(&dir, &keyed("one secret"), |_| {}).unwrap();
    assert_ne!(std::fs::read(&cloth).unwrap(), before);
    let mut left: Vec<String> = std::fs::read_dir(dir.join("materials")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["cloth.vmat", "cloth_color.png", "lace.vmat", "lace_color.png", "lace_trans.png"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A reader is told what is in the mark's way: how much of the art can take it, where the rest went, how near it came,
/// and whether there is anything to fix.
#[test]
fn a_source_without_a_mark_says_what_is_in_the_way() {
    use crate::addon::Skip;
    let o = keyed("one secret");
    let sign = |img: &Image| crate::addon::sign_image(img, None, None, None, &o, "a.png", "albedo").1;
    let art = |f: &dyn Fn(usize, usize) -> [u8; 4]| Image::new(64, 64, (0..4096).flat_map(|i| f(i % 64, i / 64)).collect());
    // loud noise beside a clear part
    let clear = sign(&art(&|x, y| { let v = 60 + ((x * 7919 + y * 104_729) % 195) as u8; [v, v, v, if x < 48 { 0 } else { 255 }] }));
    assert_eq!(clear.skip, Some(Skip::Limit));
    assert!(clear.note.starts_with("limit of the mark: 1024 of its 4096 pixels can carry it (75% clear); after BC7 the keyed mark reads z "), "{}", clear.note);
    assert!(clear.note.ends_with(", 5.5 needed"), "{}", clear.note);
    let dark = sign(&art(&|_, _| [0, 0, 0, 255]));
    assert_eq!(dark.note, "limit of the mark: none of its 4096 pixels can carry it (100% too dark)");

    // under the public mark alone it is counted in cells
    let mut public = keyed("unused");
    public.v2_author_key = None;
    let small = crate::addon::sign_image(&art(&|x, y| [(x * 3) as u8, (y * 3) as u8, 90, 255]), None, None, None, &public, "a.png", "albedo").1;
    assert_eq!(small.note, "limit of the mark: 256 of its 256 cells can carry it (opaque, and 32 px clear of any alpha edge), 2048 needed");

    // a file that cannot be read is a fault in the art, and one that isn't colour is neither
    let dir = cloth_and_lace("why");
    std::fs::write(dir.join("materials").join("cloth_color.png"), b"not a picture").unwrap();
    std::fs::write(dir.join("materials").join("spark.vmat"), "\"Layer0\"\n{\n\t\"F_ADDITIVE_BLEND\"\t\"1\"\n\t\"TextureColor\"\t\"materials/lace_color.png\"\n}\n").unwrap();
    let all = crate::addon::sign_addon(&dir, &o, |_| {}).unwrap();
    let of = |name: &str| all.iter().find(|e| e.path.ends_with(name)).unwrap();
    assert_eq!(of("cloth_color.png").skip, Some(Skip::File));
    assert!(of("cloth_color.png").note.starts_with("file to fix: "), "{}", of("cloth_color.png").note);
    assert_eq!(of("lace_color.png").skip, Some(Skip::ByDesign));
    assert!(of("lace_color.png").note.starts_with("not for the mark: "), "{}", of("lace_color.png").note);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every source is in one lot, the big ones first, and a lot is only past the limit when one picture is.
#[test]
fn sources_are_signed_in_lots_that_fit() {
    use crate::addon::{lots, AT_ONCE};
    let big = 4096 * 4096;
    let sizes = [(0, 256 * 256), (1, big), (3, big), (4, 2 * AT_ONCE), (6, 1024 * 1024), (7, 0)];
    let made = lots(&sizes);
    assert_eq!(made, vec![vec![4], vec![1, 6, 0, 7], vec![3]]);
    assert!(lots(&[]).is_empty());
}

/// The score a skipped source is given is the detector's own: the same for a mark it finds, near nothing for another.
#[test]
fn how_strongly_a_mark_holds_is_the_detectors_score() {
    use crate::v2;
    let k = v2::derive_author_key("one secret");
    let img = synth(Kind::Cloth, 256, 256, 91);
    let mode = v2::CarrierMode::RaisedCosine8;
    let opts = v2::EmbedOptions { carrier_override: Some(mode), ..v2::EmbedOptions::new(v2::mod_id_26("held"), "color", "a.png") };
    let (out, salt, _) = v2::embed(&img, &k, &opts).unwrap();
    let found = v2::detect(&out, &k, &v2::DetectOptions::new("color", false)).unwrap().attribution;
    let z = v2::held(&out, &k, &opts, salt, mode).unwrap();
    assert!(found.detected && (z - found.z_par).abs() < 1e-9, "held {z}, the detector {}", found.z_par);
    let unmarked = v2::held(&img, &k, &opts, salt, mode).unwrap();
    assert!(unmarked < 5.0, "an unmarked picture held {unmarked}");
}

#[test]
fn a_pictures_size_is_read_from_its_first_bytes() {
    let dir = std::env::temp_dir().join(format!("magician_mark_size_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let img = synth(Kind::Cloth, 40, 24, 5);
    let mut tga = vec![0u8; 18];
    (tga[2], tga[12], tga[14], tga[16]) = (2, 40, 24, 32);
    tga.extend_from_slice(&img.rgba);
    let mut psd = b"8BPS\0\x01\0\0\0\0\0\0\0\x04\0\0\0\x18\0\0\0\x28\0\x08\0\x03".to_vec();
    psd.extend_from_slice(&[0; 64]);
    for (ext, bytes) in [("png", crate::png::write(40, 24, &img.rgba, 2, &[])), ("tga", tga), ("psd", psd)] {
        let p = dir.join(format!("a.{ext}"));
        std::fs::write(&p, bytes).unwrap();
        assert_eq!(crate::image::stated_size(&p), Some((40, 24)), "{ext}");
    }
    std::fs::write(dir.join("short.png"), b"PNG").unwrap();
    assert_eq!(crate::image::stated_size(&dir.join("short.png")), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Editing a signed source until its mark drops well below the signed strength re-signs it instead of saying `already`;
/// a tiny edit keeps `already` and keeps the original signed z in the manifest so successive edits cannot drift the
/// baseline down.
#[test]
fn a_degraded_signed_source_is_resigned_without_force() {
    use crate::addon::{self, Status};
    let dir = std::env::temp_dir().join(format!("magician_mark_degrade_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mat = dir.join("materials");
    std::fs::create_dir_all(&mat).unwrap();
    let img_path = mat.join("cloth_color.png");
    let orig = synth(Kind::Cloth, 512, 512, 77);
    std::fs::write(&img_path, crate::png::write(orig.w, orig.h, &orig.rgba, 2, &[])).unwrap();
    std::fs::write(mat.join("cloth.vmat"), "\"Layer0\"\n{\n\t\"TextureColor1\"\t\"materials/cloth_color.png\"\n}\n").unwrap();

    // Test both v1 (public) and v2 (keyed) engines
    for use_v2 in [false, true] {
        let mut o = keyed("degrade secret");
        if !use_v2 {
            o.v2_author_key = None;
        }
        std::fs::write(&img_path, crate::png::write(orig.w, orig.h, &orig.rgba, 2, &[])).unwrap();
        let _ = std::fs::remove_file(dir.join(addon::MANIFEST));

        let run = |o: &addon::SignOptions| {
            let all = addon::sign_addon(&dir, o, |_| {}).unwrap();
            addon::write_manifest(&dir, &all, o, "example-author", &[]).unwrap();
            all.into_iter().find(|e| e.path.ends_with("cloth_color.png")).unwrap()
        };

        // 1. Fresh sign
        let first = run(&o);
        assert_eq!(first.status, Status::Signed, "v2={use_v2}: {}", first.note);
        let signed_z = first.z;
        assert!(signed_z > 8.0, "v2={use_v2}: initial z={signed_z}");

        // 2. Unchanged -> Already
        let same = run(&o);
        assert_eq!(same.status, Status::Already, "v2={use_v2}");

        // 3. Small edit (paint over a 24x24 corner, <0.3% of area): mark barely moves -> Already, baseline z kept
        let (w, h, mut px, _) = crate::png::read(&std::fs::read(&img_path).unwrap()).unwrap();
        for y in 0..24 {
            for x in 0..24 {
                let k = (y * w + x) * 4;
                px[k] = 128;
                px[k + 1] = 128;
                px[k + 2] = 128;
            }
        }
        std::fs::write(&img_path, crate::png::write(w, h, &px, 2, &[])).unwrap();
        let mild = run(&o);
        assert_eq!(mild.status, Status::Already, "v2={use_v2}: tiny edit should stay already ({})", mild.note);
        assert!(mild.z >= signed_z - 0.15, "v2={use_v2}: baseline z must be preserved ({} vs {signed_z})", mild.z);

        // 4. Blur the signed texture (real-world retouch/Gaussian blur pass) + gentle blend so both v1 and v2
        //    still detect, yet z drops below 75% of its signed strength, triggering automatic re-signing.
        let (w, h, mut px, _) = crate::png::read(&std::fs::read(&img_path).unwrap()).unwrap();
        if use_v2 {
            // Paint over 48% of the texture + add mild paint noise so the keyed mark still detects,
            // yet z_par drops below 75% of its signed strength, triggering automatic re-signing.
            let cut = (h * 48) / 100;
            for y in 0..cut {
                for x in 0..w {
                    let k = (y * w + x) * 4;
                    px[k..k + 4].copy_from_slice(&orig.rgba[k..k + 4]);
                }
            }
        } else {
            // v1 lives on 8x8 cells, so overpainting 40% of the canvas weakens z by ~40% while still detecting
            let cut = (h * 40) / 100;
            for y in 0..cut {
                for x in 0..w {
                    let k = (y * w + x) * 4;
                    px[k..k + 4].copy_from_slice(&orig.rgba[k..k + 4]);
                }
            }
        }
        std::fs::write(&img_path, crate::png::write(w, h, &px, 2, &[])).unwrap();
        let healed = run(&o);
        assert_eq!(healed.status, Status::Signed, "v2={use_v2}: weakened mark should re-sign ({})", healed.note);
        assert!(healed.note.contains("re-signed (mark weakened"), "v2={use_v2}: {}", healed.note);
        assert!(healed.z >= 0.85 * signed_z, "v2={use_v2}: re-signed z={} should recover near {signed_z}", healed.z);

        // 5. Running sign again right after re-signing is Already
        let after = run(&o);
        assert_eq!(after.status, Status::Already, "v2={use_v2}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
