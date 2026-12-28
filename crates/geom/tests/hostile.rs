//! The kernel on the meshes and numbers a stranger's file can hand it: a cut on any plane is capped, and nothing
//! panics or runs without end on values that are huge, not numbers or out of range.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use geom::clip::{clip, Plane};
use geom::{font, image, mass::mass, raster, shape, v3};

type Mesh = (Vec<[f64; 3]>, Vec<[u32; 3]>);

/// splitmix64: the same numbers below `n` from the same seed, everywhere.
fn rng(mut seed: u64) -> impl FnMut(usize) -> usize {
    move |n| {
        seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

fn cube(s: f64) -> Mesh {
    let p = (0..8).map(|i| [if i & 1 == 0 { 0.0 } else { s }, if i & 2 == 0 { 0.0 } else { s }, if i & 4 == 0 { 0.0 } else { s }]).collect();
    let t = vec![[0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5]];
    (p, t)
}

fn volume((p, t): &Mesh) -> f64 {
    if t.is_empty() { 0.0 } else { mass(p, t).unwrap().volume }
}

#[test]
fn a_cut_whose_crossings_are_not_exact_doubles_is_still_capped() {
    let (p, t) = cube(2.0);
    let (q, u, capped) = clip(&p, &t, &Plane { n: [1.0, 2.0, 3.0], d: 1.0 });
    assert!(capped);
    assert!((volume(&(q, u)) - 1.0 / 36.0).abs() < 1e-12);
}

#[test]
fn the_two_sides_of_any_cut_are_closed_and_add_to_the_whole() {
    let mesh = cube(2.0);
    let mut below = rng(3);
    let mut unit = move || below(2_000_001) as f64 / 1e6 - 1.0;
    for _ in 0..3000 {
        let n = [unit(), unit(), unit()];
        let through = [1.0 + unit(), 1.0 + unit(), 1.0 + unit()];
        let d = n[0] * through[0] + n[1] * through[1] + n[2] * through[2];
        let mut total = 0.0;
        for pl in [Plane { n, d }, Plane { n: [-n[0], -n[1], -n[2]], d: -d }] {
            let (q, u, capped) = clip(&mesh.0, &mesh.1, &pl);
            assert!(capped, "{pl:?}");
            total += volume(&(q, u));
        }
        assert!((total - 8.0).abs() < 1e-9, "{n:?} {d}: {total}");
    }
}

#[test]
fn an_open_mesh_cut_on_any_plane_is_left_uncapped() {
    let (p, mut t) = cube(2.0);
    t.truncate(10); // one face missing
    let (_, _, capped) = clip(&p, &t, &Plane { n: [1.0, 2.0, 3.0], d: 7.0 });
    assert!(!capped);
}

#[test]
fn a_cut_off_the_numbers_does_not_panic() {
    let (mut p, t) = cube(2.0);
    p[3] = [f64::NAN, f64::INFINITY, -f64::INFINITY];
    let (_, _, capped) = clip(&p, &t, &Plane { n: [1.0, 2.0, 3.0], d: 1.0 });
    assert!(!capped);
    let (p, t) = cube(2.0);
    assert!(!clip(&p, &t, &Plane { n: [f64::NAN, 0.0, 0.0], d: 1.0 }).2);
}

#[test]
fn a_broken_deflate_stream_is_an_error_not_a_panic() {
    // a stored block with no length, a match before any output, a stored block longer than the input, and the two
    // length codes and two distance codes the format reserves
    for bad in [&[0x01u8][..], &[0x03, 0x02], &[0x01, 0x05, 0x00, 0xfa, 0xff, 1], &[0x1b, 0x03], &[0x4b, 0x04, 0x3e]] {
        assert!(image::inflate(bad).is_err(), "{bad:02x?}");
    }
    let mut below = rng(5);
    let good = image::deflate(b"abcabcabcabc the same again abcabc");
    for n in 0..20_000 {
        let mut b = good.clone();
        for _ in 0..1 + n % 4 {
            let i = below(b.len());
            b[i] ^= 1 << below(8);
        }
        let keep = 1 + below(b.len());
        b.truncate(keep);
        let _ = image::inflate(&b);
    }
}

#[test]
fn symmetry_of_points_far_out_or_not_numbers_comes_back() {
    let far = [[1e25, 0.0, 0.0], [1e25, 1.0, 0.0], [1e25, 0.0, 1.0], [1e25, 0.0, 0.0]];
    let _ = shape::symmetry(&far);
    let _ = shape::symmetry(&[[1e300, 0.0, 0.0], [-1e300, 1.0, 0.0], [0.0, 1e300, 1.0], [0.0, 0.0, -1e300]]);
    let mut pts = vec![[f64::NAN; 3]; 3000];
    assert!(shape::symmetry(&pts).is_none());
    pts.extend([[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]]);
    assert!(shape::symmetry(&pts).unwrap().mean_error < 1e-12, "the points that are numbers are still symmetric");
}

#[test]
fn a_few_points_flung_far_from_the_rest_are_probed_quickly() {
    let mut pts: Vec<[f64; 3]> = (0..100_000).map(|i| [(i % 100) as f64 * 1e-6, (i / 100 % 100) as f64 * 1e-6, (i / 10_000) as f64 * 1e-6]).collect();
    pts.push([1000.0, 1000.0, 1000.0]);
    let t = std::time::Instant::now();
    assert!(shape::symmetry(&pts).is_some());
    assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
}

#[test]
fn an_edge_past_the_vertex_count_is_an_error() {
    assert!(shape::spectrum(4, &[(0, 99)]).unwrap_err().contains("99"));
    assert!(shape::spectrum(4, &[(99, 0)]).is_err());
}

#[test]
fn a_loop_or_a_shell_with_a_coordinate_that_is_not_a_number_is_not_trusted() {
    let mut pos: Vec<[f64; 3]> = (0..200).map(|i| [(i as f64 * 0.1).cos(), (i as f64 * 0.1).sin(), 0.0]).collect();
    for i in (0..200).step_by(3) {
        pos[i][i % 2] = f64::NAN;
    }
    let lp: Vec<u32> = (0..200).collect();
    let (tris, ok) = geom::triangulate::triangulate_loop(&lp, &pos);
    assert!(!ok && tris.len() == 198);
    let _ = geom::bvh::Bvh::new(pos.windows(3).map(|w| [w[0], w[1], w[2]]).collect());
    let (mut p, t) = cube(1.0);
    p[0] = [f64::NAN; 3];
    assert!(mass(&p, &t).is_none());
}

#[test]
fn a_stored_block_whose_length_check_is_wrong_is_refused() {
    let block = |nlen: [u8; 2]| [&[0x01, 0x04, 0x00][..], &nlen, b"abcd"].concat();
    assert_eq!(image::inflate(&block([0xFB, 0xFF])).unwrap(), b"abcd");
    for bad in [[0, 0], [0xFB, 0x00], [0x04, 0x00]] {
        assert!(image::inflate(&block(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn drawing_far_outside_an_image_draws_nothing_and_ends() {
    const RED: image::Rgba = [255, 0, 0, 255];
    let blank = image::Image::new(8, 8, [0; 4]);
    let mut im = blank.clone();
    assert_eq!((im.get(8, 0), im.get(0, 8), im.get(10, 10)), ([0; 4], [0; 4], [0; 4]));
    for far in [i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX] {
        im.rect(far, 0, 10, 1, RED);
        im.rect(0, far, 1, 10, RED);
        im.outline(far, far, 10, 10, RED);
        im.text(far, far, "far", 1, RED);
        im.blit(&blank, far, far);
        im.line(far, far, far, 0, RED);
    }
    im.text(0, 100, "big", usize::MAX, RED);
    assert_eq!(im.px, blank.px);
    // a huge rectangle and a line from one end of the numbers to the other still cross the image
    im.rect(i64::MIN, 2, i64::MAX, 1, RED);
    assert_eq!(im.px, blank.px, "it ends before it gets here");
    im.rect(-5, 2, i64::MAX, 1, RED);
    im.line(i64::MIN, 5, i64::MAX, 5, RED);
    assert!((0..8).all(|x| im.get(x, 2) == RED && im.get(x, 5) == RED && im.get(x, 4) == [0; 4]));
}

#[test]
fn sizes_no_picture_has_are_answered_without_overflow() {
    let none = image::Image::new(usize::MAX / 2, 4, [0; 4]);
    assert_eq!((none.w, none.h, none.px.len()), (0, 0, 0));
    assert_eq!(image::encode_png(2, 2, &[9; 4]), image::encode_png(2, 2, &[9, 9, 9, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert!(!image::encode_png(usize::MAX, 2, &[]).is_empty());
    assert_eq!(font::text_width("hello", usize::MAX), usize::MAX);
    assert_eq!(raster::ascii(&[], 4, 4, 4), "....\n....\n");
    let mut bounds = v3::Aabb::empty();
    bounds.grow([0.0; 3]);
    bounds.grow([1.0; 3]);
    let fitted = raster::Frame::fit(raster::NAMED[0], &bounds, 0.5, usize::MAX);
    assert!(fitted.w <= 3 * raster::MAX_SIDE && fitted.h <= 3 * raster::MAX_SIDE);
    let huge = raster::Frame { w: 1 << 62, h: 4, ..raster::Frame::fit(raster::NAMED[0], &bounds, 0.5, 0) };
    let r = raster::rasterize(huge, &[], &|_| false);
    assert_eq!(r.any.len(), r.frame.w * r.frame.h);
}
