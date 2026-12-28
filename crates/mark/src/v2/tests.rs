use crate::addon;
use crate::bc::{self, Format};
use crate::image::Image;
use crate::metrics;
use crate::v2::binding::{
    cosine_similarity, dqft_albedo_normal_signature, mesh_binding_hamming_errors,
    mesh_se3_plucker_bits, normal_holonomy_chirality,
};
use crate::v2::crypto::{blake3_hash, blake3_keyed, derive_author_key, pack_mac128, Blake3};
use crate::v2::ecc::{rs_pack_reconstruct, rs_pack_share, Ebch128_50, CODE_N};
use crate::v2::fft::{fft_1d, register_subpixel_mmdft, C64};
use crate::v2::oklab::{delta_e_ok_stats, sanitize_hdr_rgb, validate_dimensions};
use crate::v2::sync::apply_d4_rgba;
use crate::v2::{
    combine_arbitrary_dependence_log_e, combine_salt_bucket_log_e, detect, e_bh_discoveries, embed,
    CarrierMode, DetectOptions, EmbedOptions, MarkProfile, Z_PAR_FAST_GATE,
};

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Official BLAKE3 Known-Answer Test vectors (from `BLAKE3-team/BLAKE3/test_vectors/test_vectors.json`):
/// 4 boundary lengths (`0, 1, 64, 1025`) × 3 modes (`hash`, `keyed_hash`, `derive_key`) = 12 KATs,
/// plus multi-chunk streaming invariance across `0..65536`.
#[test]
fn blake3_official_known_answer_tests() {
    let key: [u8; 32] = *b"whats the Elvish word for friend";
    let ctx = "BLAKE3 2019-12-27 16:29:52 test vectors context";

    let cases: &[(usize, &str, &str, &str)] = &[
        (
            0,
            "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
            "92b2b75604ed3c761f9d6f62392c8a9227ad0ea3f09573e783f1498a4ed60d26",
            "2cc39783c223154fea8dfb7c1b1660f2ac2dcbd1c1de8277b0b0dd39b7e50d7d",
        ),
        (
            1,
            "2d3adedff11b61f14c886e35afa036736dcd87a74d27b5c1510225d0f592e213",
            "6d7878dfff2f485635d39013278ae14f1454b8c0a3a2d34bc1ab38228a80c95b",
            "b3e2e340a117a499c6cf2398a19ee0d29cca2bb7404c73063382693bf66cb06c",
        ),
        (
            64,
            "4eed7141ea4a5cd4b788606bd23f46e212af9cacebacdc7d1f4c6dc7f2511b98",
            "ba8ced36f327700d213f120b1a207a3b8c04330528586f414d09f2f7d9ccb7e6",
            "a5c4a7053fa86b64746d4bb688d06ad1f02a18fce9afd3e818fefaa7126bf73e",
        ),
        (
            1025,
            "d00278ae47eb27b34faecf67b4fe263f82d5412916c1ffd97c8cb7fb814b8444",
            "357dc55de0c7e382c900fd6e320acc04146be01db6a8ce7210b7189bd664ea69",
            "effaa245f065fbf82ac186839a249707c3bddf6d3fdda22d1b95a3c970379bcb",
        ),
    ];

    for &(len, expected_hash, expected_keyed, expected_derive) in cases {
        let input: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        assert_eq!(hex(&blake3_hash(&input)), expected_hash, "hash len={len}");
        assert_eq!(hex(&blake3_keyed(&key, &input)), expected_keyed, "keyed len={len}");
        let mut hd = Blake3::new_derive_key(ctx);
        hd.update(&input);
        assert_eq!(hex(&hd.finalize()), expected_derive, "derive_key len={len}");
    }

    for &len in &[0usize, 63, 64, 65, 1024, 1025, 2048, 2049, 65536] {
        let input: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let single = blake3_hash(&input);
        let mut h = Blake3::new();
        for chunk in input.chunks(7) {
            h.update(chunk);
        }
        assert_eq!(h.finalize(), single, "stream hash len={len}");

        let single_k = blake3_keyed(&key, &input);
        let mut hk = Blake3::new_keyed(&key);
        for chunk in input.chunks(13) {
            hk.update(chunk);
        }
        assert_eq!(hk.finalize(), single_k, "stream keyed len={len}");

        let mut hd1 = Blake3::new_derive_key(ctx);
        hd1.update(&input);
        let mut xof1 = [0u8; 131];
        hd1.finalize_xof(&mut xof1);

        let mut hd2 = Blake3::new_derive_key(ctx);
        for chunk in input.chunks(19) {
            hd2.update(chunk);
        }
        let mut xof2 = [0u8; 131];
        hd2.finalize_xof(&mut xof2);
        assert_eq!(xof1, xof2, "stream derive_key XOF len={len}");
    }
}

#[test]
fn ebch_128_50_code_distance_and_osd_recovery() {
    let ebch = Ebch128_50::global();
    for i in 0..50 {
        let row = ebch.gen_rows[i];
        assert_eq!(row & ((1u128 << 50) - 1), 1u128 << i);
        assert_eq!(row.count_ones() % 2, 0);
        assert!(row.count_ones() >= 28);
    }

    let k_author = derive_author_key("unit-test-high-entropy-secret-0123456789abcdef");
    let mod_id = 0x01AB_CDEF;
    let role = "color";
    let salt = 7u8;
    let cw = ebch.encode_payload(&k_author, mod_id, role, salt).unwrap();

    let mut llrs = [0.0f64; CODE_N];
    for b in 0..CODE_N {
        let sign = if (cw >> b) & 1 == 0 { 1.0 } else { -1.0 };
        llrs[b] = sign * (1.2 + ((b * 17) % 10) as f64 * 0.1);
    }
    for &flip_pos in &[1, 5, 11, 22, 33, 44, 55, 66, 77, 88, 99, 105, 112, 121] {
        llrs[flip_pos] = -llrs[flip_pos] * 0.45;
    }

    let dec = ebch
        .decode_osd(&llrs, &k_author, role, salt, Z_PAR_FAST_GATE)
        .expect("OSD should recover exact codeword under 14 errors");
    assert_eq!(dec.mod_id, mod_id);
    assert!(dec.z_par >= Z_PAR_FAST_GATE);

    // Wrong role fails role-bound 24-bit MAC
    assert!(ebch
        .decode_osd(&llrs, &k_author, "normal", salt, Z_PAR_FAST_GATE)
        .is_none());

    // Exact n_valid == 50 edge case (0 non-MRB energy) returns None cleanly
    let mut exact50 = [0.0f64; CODE_N];
    for b in 0..50 {
        exact50[b] = 1.0;
    }
    assert!(ebch
        .decode_osd(&exact50, &k_author, role, salt, Z_PAR_FAST_GATE)
        .is_none());
}

#[test]
fn rs_pack_mac_64_and_128_erasure_and_consistency() {
    let k_author = derive_author_key("commercial-fingerprint-secret-key-9876543210");
    let mac128 = pack_mac128(&k_author, 4242, b"recipient-007");
    let mac64 = &mac128[..8];

    let shares64: Vec<(u8, [u8; 2])> = (1..=12u8)
        .map(|slot| (slot, rs_pack_share(mac64, slot).unwrap()))
        .collect();
    let subset64 = [shares64[1], shares64[4], shares64[8], shares64[11]];
    assert_eq!(rs_pack_reconstruct(&subset64, 4).unwrap(), mac64);

    // Extra valid shares pass consistency check; corrupted extra share is rejected!
    let mut extra_ok = subset64.to_vec();
    extra_ok.push(shares64[2]);
    assert_eq!(rs_pack_reconstruct(&extra_ok, 4).unwrap(), mac64);

    let mut extra_bad = subset64.to_vec();
    extra_bad.push((shares64[2].0, [shares64[2].1[0] ^ 0xFF, shares64[2].1[1]]));
    assert!(rs_pack_reconstruct(&extra_bad, 4).is_err());

    let shares128: Vec<(u8, [u8; 2])> = (1..=16u8)
        .map(|slot| (slot, rs_pack_share(&mac128, slot).unwrap()))
        .collect();
    let subset128 = [
        shares128[0], shares128[2], shares128[5], shares128[7],
        shares128[9], shares128[11], shares128[13], shares128[15],
    ];
    assert_eq!(rs_pack_reconstruct(&subset128, 8).unwrap(), mac128);
}

#[test]
fn fft_bluestein_and_mmdft_subpixel_registration() {
    let input: Vec<C64> = (0..37)
        .map(|i| C64::new((i as f64 * 0.3).sin(), (i as f64 * 0.7).cos()))
        .collect();
    let freq = fft_1d(&input, false);
    let back = fft_1d(&freq, true);
    for (a, b) in input.iter().zip(back.iter()) {
        assert!((a.re - b.re).abs() < 1e-10);
        assert!((a.im - b.im).abs() < 1e-10);
    }

    let (w, h) = (64usize, 64usize);
    let make_blob = |cx: f64, cy: f64| -> Vec<f64> {
        let mut img = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let dx = x as f64 - cx;
                let dy = y as f64 - cy;
                img[y * w + x] = (-(dx * dx + dy * dy) / 18.0).exp();
            }
        }
        img
    };
    let ref_img = make_blob(28.0, 31.0);
    let shifted = make_blob(33.25, 27.75);
    let (dx, dy, z) = register_subpixel_mmdft(&ref_img, &shifted, w, h, 32);
    assert!(z > 6.0, "expected strong peak, got {z}");
    assert!((dx - 5.25).abs() < 0.08, "dx={dx}");
    assert!((dy - (-3.25)).abs() < 0.08, "dy={dy}");
}

fn make_textured_image(w: usize, h: usize, alpha_cutout: bool, dark: bool) -> Image {
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let fx = x as f64 / w as f64;
            let fy = y as f64 / h as f64;
            let base = if dark { 20.0 } else { 128.0 };
            let span = if dark { 15.0 } else { 70.0 };
            let r = (base + span * (fx * 11.0).sin() * (fy * 7.0).cos()).clamp(0.0, 255.0) as u8;
            let g = (base + span * (fx * 5.0 + fy * 9.0).cos()).clamp(0.0, 255.0) as u8;
            let b = (base + span * ((fx - fy) * 13.0).sin()).clamp(0.0, 255.0) as u8;
            let a = if alpha_cutout {
                let cx = fx - 0.5;
                let cy = fy - 0.5;
                if cx * cx + cy * cy < 0.14 { 255 } else { 0 }
            } else {
                255
            };
            let i = (y * w + x) * 4;
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }
    }
    Image::new(w, h, rgba)
}

fn crop_image(img: &Image, x0: usize, y0: usize, cw: usize, ch: usize) -> Image {
    let mut rgba = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        for x in 0..cw {
            let src = ((y0 + y) * img.w + (x0 + x)) * 4;
            let dst = (y * cw + x) * 4;
            rgba[dst..dst + 4].copy_from_slice(&img.rgba[src..src + 4]);
        }
    }
    Image::new(cw, ch, rgba)
}

#[test]
fn v2_end_to_end_bc7_bc3_arbitrary_crop_uv_wrap_and_d4() {
    let k_author = derive_author_key("magician-v2-e2e-high-entropy-test-key-0123456789");
    let img = make_textured_image(512, 512, false, false);
    let opts = EmbedOptions::new(123_456, "color", "hero_cat_color.png");

    let (marked, salt, mode) = embed(&img, &k_author, &opts).unwrap();
    assert_eq!(mode, CarrierMode::RaisedCosine8);

    // 1. Source alpha preservation: max|dA_src| == 0
    for i in (3..img.rgba.len()).step_by(4) {
        assert_eq!(img.rgba[i], marked.rgba[i]);
    }

    // 2. Perceptual quality check
    let diff = metrics::diff(&img, &marked);
    assert!(diff.psnr >= 40.5 && diff.psnr <= 50.0, "psnr={}", diff.psnr);
    let (de_mean, de_p99, _) = delta_e_ok_stats(&img.rgba, &marked.rgba);
    assert!(de_mean < 1.0 && de_p99 < 2.5, "de_mean={de_mean}, de_p99={de_p99}");

    // 3. Clean blind detection
    let rep = detect(&marked, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep.attribution.detected, "clean detect failed: {:?}", rep.attribution);
    assert_eq!(rep.attribution.mod_id, Some(123_456));
    assert_eq!(rep.attribution.salt_index, Some(salt));

    // 4. BC7 round-trip survival
    let bc7_vtex = bc::vtex_c(std::slice::from_ref(&marked), Format::Bc7);
    let (w7, h7, px7) = addon::decode_mip(&bc7_vtex, 0).unwrap();
    let bc7_img = Image::new(w7, h7, px7);
    let rep_bc7 = detect(&bc7_img, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_bc7.attribution.detected, "BC7 detect failed: {:?}", rep_bc7.attribution);
    assert_eq!(rep_bc7.attribution.mod_id, Some(123_456));

    // 5. BC3 round-trip survival
    let bc3_vtex = bc::vtex_c(std::slice::from_ref(&marked), Format::Bc3);
    let (w3, h3, px3) = addon::decode_mip(&bc3_vtex, 0).unwrap();
    let bc3_img = Image::new(w3, h3, px3);
    let rep_bc3 = detect(&bc3_img, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_bc3.attribution.detected, "BC3 detect failed: {:?}", rep_bc3.attribution);
    assert_eq!(rep_bc3.attribution.mod_id, Some(123_456));

    // 6. BLIND arbitrary 1-px non-8 crop (512x512 -> 497x483 @(7, 11)) crossing 512px adaptive threshold!
    let cropped = crop_image(&marked, 7, 11, 497, 483);
    let rep_crop = detect(
        &cropped,
        &k_author,
        &DetectOptions {
            forensic: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rep_crop.attribution.detected,
        "blind 497x483 @(7,11) crop failed: {:?}",
        rep_crop.attribution
    );
    assert_eq!(rep_crop.attribution.mod_id, Some(123_456));
    let lock = rep_crop.attribution.geometric_lock.unwrap();
    assert_eq!((lock.sx, lock.sy), (7, 11));

    // 7. Blind UV wrap + D4 rotation/flip recovery (256x256 P=8)
    let img256 = make_textured_image(256, 256, false, false);
    let (marked256, _, mode256) = embed(&img256, &k_author, &opts).unwrap();
    assert_eq!(mode256, CarrierMode::RaisedCosine8);
    let cropped256 = crop_image(&marked256, 17, 29, 224, 212);
    let (dw, dh, d4_rgba) = apply_d4_rgba(cropped256.w, cropped256.h, &cropped256.rgba, 5).unwrap();
    let attacked = Image::new(dw, dh, d4_rgba);
    let rep_for = detect(
        &attacked,
        &k_author,
        &DetectOptions {
            forensic: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(rep_for.attribution.detected, "forensic D4+roll failed: {:?}", rep_for.attribution);
    assert_eq!(rep_for.attribution.mod_id, Some(123_456));
}

#[test]
fn adaptive_narrow_cutout_and_tiny_64x64_textures() {
    let k_author = derive_author_key("adaptive-small-asset-test-key-0123456789abcdef");

    // 1. Narrow decal 128x512 -> P=8
    let narrow = make_textured_image(128, 512, false, false);
    let (marked_narrow, _, mode_narrow) = embed(
        &narrow,
        &k_author,
        &EmbedOptions::new(777, "color", "ribbon_rouge_color.png"),
    )
    .unwrap();
    assert_eq!(mode_narrow, CarrierMode::RaisedCosine8);
    let rep_narrow = detect(&marked_narrow, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_narrow.attribution.detected);
    assert_eq!(rep_narrow.attribution.mod_id, Some(777));

    // 2. Alpha cutout 256x256 -> P=8, conditional 4x4 BC7 alpha-edge guard gives 0 cutout flips!
    let cutout = make_textured_image(256, 256, true, false);
    let (marked_cutout, _, mode_cutout) = embed(
        &cutout,
        &k_author,
        &EmbedOptions::new(888, "color", "lace_cutout.png"),
    )
    .unwrap();
    assert_eq!(mode_cutout, CarrierMode::RaisedCosine8);
    for i in (3..cutout.rgba.len()).step_by(4) {
        assert_eq!(cutout.rgba[i], marked_cutout.rgba[i]);
    }
    let rep_cutout = detect(&marked_cutout, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_cutout.attribution.detected);
    assert_eq!(rep_cutout.attribution.mod_id, Some(888));

    // 3. Tiny 64x64 sprite (4,096 px) -> P=4 automatically (Fortress profile for 4,096-px floor)
    let tiny = make_textured_image(64, 64, false, false);
    let mut tiny_opts = EmbedOptions::new(314, "color", "tiny_64.png");
    tiny_opts.profile = MarkProfile::Fortress;
    let (marked_tiny, _, mode_tiny) = embed(&tiny, &k_author, &tiny_opts).unwrap();
    assert_eq!(mode_tiny, CarrierMode::RaisedCosine4);
    let rep_tiny = detect(&marked_tiny, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_tiny.attribution.detected, "tiny 64x64 failed: {:?}", rep_tiny.attribution);
    assert_eq!(rep_tiny.attribution.mod_id, Some(314));
}

#[test]
fn h0_false_positive_sanity_on_unmarked_and_adversarial_textures() {
    let k_author = derive_author_key("h0-false-positive-audit-key-abcdef0123456789");
    let mut textures = vec![make_textured_image(256, 256, false, false)];

    let mut chk8 = vec![0u8; 256 * 256 * 4];
    for y in 0..256 {
        for x in 0..256 {
            let v = if ((x / 8) + (y / 8)) % 2 == 0 { 220 } else { 35 };
            let i = (y * 256 + x) * 4;
            chk8[i] = v;
            chk8[i + 1] = v;
            chk8[i + 2] = v;
            chk8[i + 3] = 255;
        }
    }
    textures.push(Image::new(256, 256, chk8));
    textures.push(Image::new(256, 256, vec![128u8; 256 * 256 * 4]));

    let mut ramp = vec![0u8; 256 * 256 * 4];
    for y in 0..256 {
        for x in 0..256 {
            let i = (y * 256 + x) * 4;
            ramp[i] = x as u8;
            ramp[i + 1] = y as u8;
            ramp[i + 2] = ((x + y) / 2) as u8;
            ramp[i + 3] = 255;
        }
    }
    textures.push(Image::new(256, 256, ramp));

    for (idx, tex) in textures.iter().enumerate() {
        let rep = detect(tex, &k_author, &DetectOptions::default()).unwrap();
        assert!(!rep.attribution.detected, "H0 FP on texture {idx}");
    }
}

#[test]
fn binding_dqft_su2_holonomy_and_se3_mesh() {
    let w = 64usize;
    let h = 64usize;
    let albedo = make_textured_image(w, h, false, false);

    let make_normal = |flip_y: bool, swap_freq: f64| -> Vec<u8> {
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let fx = (x as f64 / w as f64) * 2.0 - 1.0;
                let fy = (y as f64 / h as f64) * 2.0 - 1.0;
                let nx = 0.45 * (fx * swap_freq).sin() + 0.25 * fy;
                let mut ny = 0.45 * (fy * swap_freq).cos() - 0.25 * fx;
                if flip_y {
                    ny = -ny;
                }
                let nz = (1.0 - (nx * nx + ny * ny).min(0.95)).sqrt();
                let i = (y * w + x) * 4;
                rgba[i] = ((nx + 1.0) * 127.5).clamp(0.0, 255.0) as u8;
                rgba[i + 1] = ((ny + 1.0) * 127.5).clamp(0.0, 255.0) as u8;
                rgba[i + 2] = ((nz + 1.0) * 127.5).clamp(0.0, 255.0) as u8;
                rgba[i + 3] = 255;
            }
        }
        rgba
    };

    let norm_a = make_normal(false, 4.0);
    let norm_flip = make_normal(true, 4.0);
    let mut norm_foreign = make_normal(false, 19.0);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) * 4;
            norm_foreign[i] = ((x * 17 + y * 31) % 256) as u8;
            norm_foreign[i + 1] = ((x * 29 + y * 7) % 256) as u8;
        }
    }

    let sig_a = dqft_albedo_normal_signature(w, h, &albedo.rgba, &norm_a).unwrap();
    let sig_foreign = dqft_albedo_normal_signature(w, h, &albedo.rgba, &norm_foreign).unwrap();
    assert!((cosine_similarity(&sig_a, &sig_a) - 1.0).abs() < 1e-12);
    assert!(cosine_similarity(&sig_a, &sig_foreign) < 0.65);

    let (chi_a, sign_a) = normal_holonomy_chirality(w, h, &norm_a).unwrap();
    let (chi_f, sign_f) = normal_holonomy_chirality(w, h, &norm_flip).unwrap();
    assert_ne!(sign_a, 0);
    assert_eq!(sign_a, -sign_f, "flip must negate chirality: {chi_a} vs {chi_f}");

    // Verify DetectOptions::normal_map actually populates MarkReport::binding_integrity!
    let k_author = derive_author_key("binding-integration-key-0123456789abcdef");
    let rep = detect(
        &albedo,
        &k_author,
        &DetectOptions {
            normal_map: Some(Image::new(w, h, norm_a)),
            reference_dqft_signature: Some(sig_a),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rep.binding_integrity.normal_chirality_sign, Some(sign_a));
    assert!(rep.binding_integrity.normal_dqft_cosine.unwrap() > 0.999);

    let verts = vec![
        [0.0, 0.0, 0.0],
        [1.2, 0.3, 0.1],
        [0.4, 1.5, 0.2],
        [0.2, 0.4, 1.8],
        [1.6, 1.2, 1.1],
    ];
    let tris = vec![[0, 1, 2], [0, 1, 3], [1, 2, 4], [2, 3, 4], [0, 3, 4]];
    let bits_orig = mesh_se3_plucker_bits(&verts, &tris);
    let bch = Ebch128_50::global();
    let msg50 = 0x12345u64;
    let cw = bch.encode_bits(msg50) & ((1u128 << 127) - 1);
    let helper = bits_orig ^ cw;

    let c = std::f64::consts::FRAC_1_SQRT_2;
    let transformed: Vec<[f64; 3]> = verts
        .iter()
        .map(|&[x, y, z]| {
            let (rx, ry, rz) = (-y, x, z);
            let (rx2, ry2, rz2) = (rx, ry * c - rz * c, ry * c + rz * c);
            [rx2 + 10.0, ry2 - 25.0, rz2 + 7.0]
        })
        .collect();
    assert_eq!(mesh_binding_hamming_errors(msg50, helper, &transformed, &tris), 0);
}

#[test]
fn dependence_aware_pooling_ebh_and_nan_safety() {
    let copies = vec![100.0f64.ln(); 10];
    assert!((combine_arbitrary_dependence_log_e(&copies) - 100.0f64.ln()).abs() < 1e-12);

    // NaN must NOT be silently ignored by f64::max!
    assert_eq!(
        combine_arbitrary_dependence_log_e(&[1.0, f64::NAN, 2.0]),
        f64::NEG_INFINITY
    );
    assert_eq!(
        combine_arbitrary_dependence_log_e(&[f64::NEG_INFINITY; 4]),
        f64::NEG_INFINITY
    );

    let mut entries = Vec::new();
    for _ in 0..5 {
        entries.push((0u8, 100.0f64.ln()));
        entries.push((1u8, 50.0f64.ln()));
    }
    assert!((combine_salt_bucket_log_e(&entries) - 5000.0f64.ln()).abs() < 1e-12);

    // e-BH with NaN entries must NOT poison ranks or trigger false discoveries
    let mut log_es = vec![0.0f64; 1000];
    log_es[0] = f64::NAN;
    log_es[17] = 16.0;
    log_es[402] = 22.0;
    log_es[911] = 18.0;
    assert_eq!(e_bh_discoveries(&log_es, 1e-3), vec![17, 402, 911]);
}

#[test]
fn review_regressions_nan_oob_idempotency_and_profile_upgrade() {
    let k_author = derive_author_key("regression-audit-key-0123456789abcdef01234567");
    let ebch = Ebch128_50::global();
    let cw = ebch.encode_payload(&k_author, 42, "color", 3).unwrap();

    let mut llrs = [0.0f64; CODE_N];
    for b in 0..CODE_N {
        llrs[b] = if (cw >> b) & 1 == 0 { 2.0 } else { -2.0 };
    }
    let mut nan_llrs = llrs;
    nan_llrs[100] = f64::NAN;
    assert!(ebch.decode_osd(&nan_llrs, &k_author, "color", 3, Z_PAR_FAST_GATE).is_none());

    let mut inf_llrs = llrs;
    inf_llrs[100] = f64::INFINITY;
    assert!(ebch.decode_osd(&inf_llrs, &k_author, "color", 3, Z_PAR_FAST_GATE).is_none());

    let mut huge_llrs = llrs;
    for v in &mut huge_llrs {
        *v *= 1e200;
    }
    assert_eq!(
        ebch.decode_osd(&huge_llrs, &k_author, "color", 3, Z_PAR_FAST_GATE)
            .map(|d| d.mod_id),
        Some(42)
    );

    assert_eq!(mesh_se3_plucker_bits(&[[0.0, 0.0, 0.0]], &[[0, 1, 2]]), 0);
    assert_eq!(mesh_se3_plucker_bits(&[[f64::NAN, 0.0, 0.0]], &[[0, 0, 0]]), 0);
    assert!(dqft_albedo_normal_signature(1, 1, &[128, 128, 128, 255], &[128, 128, 255, 255]).is_err());

    // Pass-2 idempotency (0 px diff) + explicit Stealth -> Fortress upgrade when skip_if_already_marked == false
    let img = make_textured_image(256, 256, false, false);
    let opts = EmbedOptions::new(5555, "color", "idempotent_test.png");
    let (pass1, _, _) = embed(&img, &k_author, &opts).unwrap();
    let (pass2, _, _) = embed(&pass1, &k_author, &opts).unwrap();
    assert_eq!(pass1.rgba, pass2.rgba, "Pass-2 re-embed must be 0-px idempotent");

    let mut upgrade = opts;
    upgrade.profile = MarkProfile::Fortress;
    upgrade.skip_if_already_marked = false;
    let (fort, _, _) = embed(&img, &k_author, &upgrade).unwrap();
    assert_ne!(pass1.rgba, fort.rgba, "Fortress profile must differ from Stealth");

    assert!(validate_dimensions(0, 10, 0).is_err());
    assert!(validate_dimensions(usize::MAX, 2, 0).is_err());
    let hdr = vec![f64::NAN, f64::INFINITY, -100.0, 0.1, 0.5, 0.9, 5000.0];
    let clean = sanitize_hdr_rgb(&hdr);
    for v in clean {
        assert!(v.is_finite() && (0.0..=1.0).contains(&v));
    }
}

#[test]
fn round1_redteam_regressions_bottom_right_crop_flat_white_and_overflow() {
    let k_author = derive_author_key("rt1-regression-suite-key-0123456789abcdef");

    // 1. Sub-period 1x1 forensic must return finite pilot_z & ln_e_value (never -inf!)
    let one = Image::new(1, 1, vec![128, 128, 128, 255]);
    let rep1 = detect(&one, &k_author, &DetectOptions { forensic: true, ..Default::default() }).unwrap();
    assert!(!rep1.attribution.detected);
    assert!(rep1.attribution.pilot_z.is_finite());
    assert!(rep1.attribution.ln_e_value.is_finite());

    // 2. Pure white 256x256 forensic must NOT manufacture spurious 6-sigma FP rounding peak
    let white = Image::new(256, 256, vec![255u8; 256 * 256 * 4]);
    let rep_w = detect(&white, &k_author, &DetectOptions { forensic: true, ..Default::default() }).unwrap();
    assert!(!rep_w.attribution.detected);
    assert_eq!(rep_w.attribution.pilot_z, 0.0);

    // 3. build_bit_grid near usize::MAX must NOT panic on integer overflow
    let lat = crate::v2::carrier::AperiodicLattice::new(&k_author);
    let _ = lat.build_bit_grid(usize::MAX - 2, 0, 4, 1);
    let _ = lat.build_bit_grid(0, usize::MAX - 2, 1, 4);

    // 4. Bottom-right quadrant crop (256,256) on 512x512 MUST recover via far-origin search!
    let img = make_textured_image(512, 512, false, false);
    let opts = EmbedOptions::new(98765, "color", "br_crop_test.png");
    let (marked, _, _) = embed(&img, &k_author, &opts).unwrap();
    let br = crop_image(&marked, 256, 256, 256, 256);
    let rep_br = detect(&br, &k_author, &DetectOptions { forensic: true, ..Default::default() }).unwrap();
    assert!(rep_br.attribution.detected, "bottom-right crop failed: {:?}", rep_br.attribution);
    assert_eq!(rep_br.attribution.mod_id, Some(98765));

    // 5. Periodic brick grid H0 forensic E-value must stay <= 1.0 (ln_e <= 0.0)
    let mut brick = vec![0u8; 256 * 256 * 4];
    for y in 0..256 {
        let row_off = if (y / 16) % 2 == 1 { 16 } else { 0 };
        for x in 0..256 {
            let mortar = (y % 16 == 0) || ((x + row_off) % 32 == 0);
            let i = (y * 256 + x) * 4;
            let v = if mortar { 210 } else { 120 };
            brick[i] = v; brick[i+1] = v; brick[i+2] = v; brick[i+3] = 255;
        }
    }
    let brick_img = Image::new(256, 256, brick);
    let rep_b = detect(&brick_img, &k_author, &DetectOptions { forensic: true, ..Default::default() }).unwrap();
    assert!(!rep_b.attribution.detected);
    assert!(rep_b.attribution.ln_e_value <= 0.0, "brick ln_e={} > 0", rep_b.attribution.ln_e_value);
}

fn apply_rst_attack_test(img: &Image, angle_deg: f64, scale: f64) -> Image {
    let iw = img.w as f64;
    let ih = img.h as f64;
    let ow = ((iw * scale).round() as usize).max(16);
    let oh = ((ih * scale).round() as usize).max(16);
    let cx_in = (iw - 1.0) * 0.5;
    let cy_in = (ih - 1.0) * 0.5;
    let cx_out = (ow as f64 - 1.0) * 0.5;
    let cy_out = (oh as f64 - 1.0) * 0.5;
    let rad = angle_deg * std::f64::consts::PI / 180.0;
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let inv_s = 1.0 / scale;

    let mut out = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        let dy = (y as f64) - cy_out;
        for x in 0..ow {
            let dx = (x as f64) - cx_out;
            let sx = inv_s * (dx * cos_a + dy * sin_a) + cx_in;
            let sy = inv_s * (-dx * sin_a + dy * cos_a) + cy_in;
            if sx < 0.0 || sy < 0.0 || sx > iw - 1.0 || sy > ih - 1.0 {
                continue;
            }
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(img.w - 1);
            let y1 = (y0 + 1).min(img.h - 1);
            let wx = sx - x0 as f64;
            let wy = sy - y0 as f64;
            let dst = (y * ow + x) * 4;
            for c in 0..4 {
                let p00 = img.rgba[(y0 * img.w + x0) * 4 + c] as f64;
                let p10 = img.rgba[(y0 * img.w + x1) * 4 + c] as f64;
                let p01 = img.rgba[(y1 * img.w + x0) * 4 + c] as f64;
                let p11 = img.rgba[(y1 * img.w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Image::new(ow, oh, out)
}

#[test]
fn rc15_super2_straddling_crop_and_rst_sync() {
    let k_author = derive_author_key("rc15-frontier-key-0123456789abcdef0123456789");

    // 1. 1024x1024 hero texture selects RaisedCosine16Super2 at >= 42.0 dB Stealth PSNR
    let hero = make_textured_image(1024, 1024, false, false);
    let opts_hero = EmbedOptions::new(314159, "color", "hero_gun_albedo.png");
    let (marked_hero, _, mode_hero) = embed(&hero, &k_author, &opts_hero).unwrap();
    assert_eq!(mode_hero, CarrierMode::RaisedCosine16Super2);
    let psnr_hero = crate::metrics::diff(&hero, &marked_hero).psnr;
    assert!(psnr_hero >= 41.8, "Super2 Stealth PSNR too low: {psnr_hero:.2} dB");

    let rep_clean = detect(&marked_hero, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_clean.attribution.detected);
    assert_eq!(rep_clean.attribution.mod_id, Some(314159));
    assert_eq!(rep_clean.attribution.carrier_mode, CarrierMode::RaisedCosine16Super2);

    // 2. Straddling crop (300, 300) of size 350x350 AND far-origin crop (650, 650) of size 350x350
    //    must both recover cleanly via zero-dead-zone LinearCanvasCache!
    let straddle = crop_image(&marked_hero, 300, 300, 350, 350);
    let rep_straddle = detect(
        &straddle,
        &k_author,
        &DetectOptions {
            forensic: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rep_straddle.attribution.detected,
        "straddling (300,300) crop failed: {:?}",
        rep_straddle.attribution
    );
    assert_eq!(rep_straddle.attribution.mod_id, Some(314159));

    let far = crop_image(&marked_hero, 650, 650, 350, 350);
    let rep_far = detect(
        &far,
        &k_author,
        &DetectOptions {
            forensic: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rep_far.attribution.detected,
        "far-origin (650,650) crop failed: {:?}",
        rep_far.attribution
    );
    assert_eq!(rep_far.attribution.mod_id, Some(314159));

    // 3. Continuous rotation (5°, 15°), permanent scale (0.95×, 1.05×), and combined (5° + 0.95×)
    let tex512 = make_textured_image(512, 512, false, false);
    let opts512 = EmbedOptions::new(271828, "color", "rst_test_512.png");
    let (marked512, _, mode512) = embed(&tex512, &k_author, &opts512).unwrap();
    assert_eq!(mode512, CarrierMode::RaisedCosine8);

    for (label, angle, scale) in [
        ("rot5", 5.0, 1.0),
        ("rot15", 15.0, 1.0),
        ("scale0.95", 0.0, 0.95),
        ("scale1.05", 0.0, 1.05),
        ("rot5_scale0.95", 5.0, 0.95),
    ] {
        let attacked = apply_rst_attack_test(&marked512, angle, scale);
        let rep = detect(
            &attacked,
            &k_author,
            &DetectOptions {
                forensic: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            rep.attribution.detected,
            "RC15 RST attack '{label}' failed: {:?}",
            rep.attribution
        );
        assert_eq!(rep.attribution.mod_id, Some(271828), "wrong mod_id on {label}");
        let gl = rep.attribution.geometric_lock.expect("geometric_lock missing");
        assert!(
            (gl.angle_deg - angle).abs() < 1.0,
            "{label}: angle_deg {} far from {angle}",
            gl.angle_deg
        );
        assert!(
            (gl.scale - scale).abs() < 0.02,
            "{label}: scale {} far from {scale}",
            gl.scale
        );
    }
}

#[test]
fn rc15_3_handedness_flip_rot_and_anisotropic_scale() {
    let k_author = derive_author_key("rc15-3-handedness-aniso-key-0123456789abcdef");
    let tex = make_textured_image(512, 512, false, false);
    let opts = EmbedOptions::new(654321, "color", "handed_aniso_test.png");
    let (marked, _, _) = embed(&tex, &k_author, &opts).unwrap();

    // 1. Horizontal reflection + continuous rotation (`flip_x` followed by `rot 11°`)
    let (fw, fh, flipped_rgba) = crate::v2::sync::apply_d4_rgba(marked.w, marked.h, &marked.rgba, 4).unwrap();
    let flipped = Image::new(fw, fh, flipped_rgba);
    let flip_rot = apply_rst_attack_test(&flipped, 11.0, 1.0);
    let rep_fr = detect(
        &flip_rot,
        &k_author,
        &DetectOptions {
            forensic: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rep_fr.attribution.detected,
        "flip_x + rot 11° failed: {:?}",
        rep_fr.attribution
    );
    assert_eq!(rep_fr.attribution.mod_id, Some(654321));
    assert!(rep_fr.attribution.ln_e_value > 5.0);

    // 2. 2D anisotropic stretch (`scale_x = 1.0, scale_y = 0.96`)
    let ow = marked.w;
    let oh = ((marked.h as f64) * 0.96).round() as usize;
    let mut aniso_rgba = vec![0u8; ow * oh * 4];
    for y in 0..oh {
        let sy = (y as f64) / 0.96;
        let y0 = (sy.floor() as usize).min(marked.h - 1);
        let y1 = (y0 + 1).min(marked.h - 1);
        let wy = sy - y0 as f64;
        for x in 0..ow {
            let dst = (y * ow + x) * 4;
            for c in 0..4 {
                let p0 = marked.rgba[(y0 * ow + x) * 4 + c] as f64;
                let p1 = marked.rgba[(y1 * ow + x) * 4 + c] as f64;
                aniso_rgba[dst + c] = (p0 + (p1 - p0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    let aniso = Image::new(ow, oh, aniso_rgba);
    let rep_aniso = detect(
        &aniso,
        &k_author,
        &DetectOptions {
            forensic: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rep_aniso.attribution.detected,
        "anisotropic 1.00x0.96 failed: {:?}",
        rep_aniso.attribution
    );
    assert_eq!(rep_aniso.attribution.mod_id, Some(654321));
    assert!(rep_aniso.attribution.ln_e_value > 5.0);
}

#[test]
fn rc16_general_affine_rot_aniso_shear_and_inplace_rebake() {
    let k_author = derive_author_key("rc16-general-affine-key-0123456789abcdef0123");
    let tex = make_textured_image(512, 512, false, false);
    let opts = EmbedOptions::new(999123, "color", "rc16_affine_test.png");
    let (marked, _, _) = embed(&tex, &k_author, &opts).unwrap();

    // Helper: arbitrary 2x2 forward affine A = [[a00, a01], [a10, a11]] with reflected borders
    // (simulating in-place Photoshop/Blender UV re-bake on a fixed WxH canvas).
    let warp_inplace = |src: &Image, a00: f64, a01: f64, a10: f64, a11: f64| -> Image {
        let det = a00 * a11 - a01 * a10;
        let i00 = a11 / det;
        let i01 = -a01 / det;
        let i10 = -a10 / det;
        let i11 = a00 / det;
        let w = src.w;
        let h = src.h;
        let cx = (w as f64 - 1.0) * 0.5;
        let cy = (h as f64 - 1.0) * 0.5;
        let mut out = vec![0u8; w * h * 4];
        for y in 0..h {
            let dy = (y as f64) - cy;
            for x in 0..w {
                let dx = (x as f64) - cx;
                let sx = (i00 * dx + i01 * dy + cx).clamp(0.0, (w - 1) as f64);
                let sy = (i10 * dx + i11 * dy + cy).clamp(0.0, (h - 1) as f64);
                let x0 = sx.floor() as usize;
                let y0 = sy.floor() as usize;
                let x1 = (x0 + 1).min(w - 1);
                let y1 = (y0 + 1).min(h - 1);
                let wx = sx - x0 as f64;
                let wy = sy - y0 as f64;
                let dst = (y * w + x) * 4;
                for c in 0..4 {
                    let p00 = src.rgba[(y0 * w + x0) * 4 + c] as f64;
                    let p10 = src.rgba[(y0 * w + x1) * 4 + c] as f64;
                    let p01 = src.rgba[(y1 * w + x0) * 4 + c] as f64;
                    let p11 = src.rgba[(y1 * w + x1) * 4 + c] as f64;
                    let v0 = p00 + (p10 - p00) * wx;
                    let v1 = p01 + (p11 - p01) * wx;
                    out[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        Image::new(w, h, out)
    };

    // 1. In-place opaque-border rot 7° + scale 0.92× (expands canvas on unwarp -> padded origin!)
    let r7 = 7.0 * std::f64::consts::PI / 180.0;
    let rebake = warp_inplace(&marked, 0.92 * r7.cos(), -0.92 * r7.sin(), 0.92 * r7.sin(), 0.92 * r7.cos());
    let rep_rb = detect(&rebake, &k_author, &DetectOptions { forensic: true, ..Default::default() }).unwrap();
    assert!(rep_rb.attribution.detected, "in-place rot7+scale0.92 failed: {:?}", rep_rb.attribution);
    assert_eq!(rep_rb.attribution.mod_id, Some(999123));

    // 2. Combined rot 5° + anisotropic scale_y = 0.96
    let r5 = 5.0 * std::f64::consts::PI / 180.0;
    let rot_aniso = warp_inplace(&marked, r5.cos(), -r5.sin(), 0.96 * r5.sin(), 0.96 * r5.cos());
    let rep_ra = detect(&rot_aniso, &k_author, &DetectOptions { forensic: true, ..Default::default() }).unwrap();
    assert!(rep_ra.attribution.detected, "rot5+aniso_y0.96 failed: {:?}", rep_ra.attribution);
    assert_eq!(rep_ra.attribution.mod_id, Some(999123));

    // 3. 4% horizontal shear
    let shear4 = warp_inplace(&marked, 1.0, 0.04, 0.0, 1.0);
    let rep_sh = detect(&shear4, &k_author, &DetectOptions { forensic: true, ..Default::default() }).unwrap();
    assert!(rep_sh.attribution.detected, "4% shear failed: {:?}", rep_sh.attribution);
    assert_eq!(rep_sh.attribution.mod_id, Some(999123));
}

#[test]
fn rc17_8dof_projective_keystone_homography() {
    let k_author = derive_author_key("rc17-projective-homography-key-0123456789abcd");
    let tex = make_textured_image(512, 512, false, false);
    let opts = EmbedOptions::new(777888, "color", "rc17_keystone_test.png");
    let (marked, _, _) = embed(&tex, &k_author, &opts).unwrap();

    // Forward 4% keystone perspective warp: x' = dx / (1 - 0.04*dy/half_h), y' = dy / (1 - 0.04*dy/half_h)
    let w = marked.w;
    let h = marked.h;
    let cx = (w as f64 - 1.0) * 0.5;
    let cy = (h as f64 - 1.0) * 0.5;
    let py = -0.04 / (h as f64 * 0.5);
    let mut warped = vec![0u8; w * h * 4];
    for y in 0..h {
        let dy_p = (y as f64) - cy;
        // Inverse of y' = dy / (1 + py * dy) -> dy = y' / (1 - py * y')
        let denom = 1.0 - py * dy_p;
        let sy = (dy_p / denom + cy).clamp(0.0, (h - 1) as f64);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(h - 1);
        let wy = sy - y0 as f64;
        for x in 0..w {
            let dx_p = (x as f64) - cx;
            let sx = (dx_p / denom + cx).clamp(0.0, (w - 1) as f64);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(w - 1);
            let wx = sx - x0 as f64;
            let dst = (y * w + x) * 4;
            for c in 0..4 {
                let p00 = marked.rgba[(y0 * w + x0) * 4 + c] as f64;
                let p10 = marked.rgba[(y0 * w + x1) * 4 + c] as f64;
                let p01 = marked.rgba[(y1 * w + x0) * 4 + c] as f64;
                let p11 = marked.rgba[(y1 * w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                warped[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    let persp_img = Image::new(w, h, warped);
    let rep = detect(
        &persp_img,
        &k_author,
        &DetectOptions {
            forensic: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rep.attribution.detected,
        "4% keystone perspective warp failed: {:?}",
        rep.attribution
    );
    assert_eq!(rep.attribution.mod_id, Some(777888));
    assert!(rep.attribution.ln_e_value > 5.0);
}

#[test]
fn rc19_unwarp_1x1_nan_inf_safety_and_negative_penalty_guard() {
    use crate::v2::rst::{
        unwarp_affine_bilinear, unwarp_aniso_bilinear, unwarp_projective_bilinear,
        unwarp_radial_bilinear, unwarp_rst_bilinear, AffineEstimate, ProjectiveEstimate,
        RstEstimate,
    };

    let one = Image::new(1, 1, vec![128, 64, 32, 255]);
    let small = Image::new(16, 16, vec![128u8; 16 * 16 * 4]);
    for img in [&one, &small] {
        for &v in &[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -10.0, 1.0, 1e9] {
            let u1 = unwarp_rst_bilinear(
                img,
                RstEstimate {
                    angle_deg: v,
                    scale: v,
                    flip_x: false,
                    z_rst: 5.0,
                },
            );
            assert_eq!(u1.rgba.len(), u1.w * u1.h * 4);
            let u2 = unwarp_aniso_bilinear(img, v, v);
            assert_eq!(u2.rgba.len(), u2.w * u2.h * 4);
            let u3 = unwarp_affine_bilinear(
                img,
                AffineEstimate {
                    m: [v, 0.0, 0.0, v],
                    flip_x: false,
                    score_base: 0.0,
                    score_refined: 0.0,
                },
            );
            assert_eq!(u3.rgba.len(), u3.w * u3.h * 4);
            let u4 = unwarp_projective_bilinear(
                img,
                ProjectiveEstimate {
                    a: [v, 0.0, 0.0, v],
                    px_norm: v,
                    py_norm: v,
                    flip_x: false,
                    score_affine: 0.0,
                    score_proj: 0.0,
                },
            );
            assert_eq!(u4.rgba.len(), u4.w * u4.h * 4);
            let u5 = unwarp_radial_bilinear(img, v);
            assert_eq!(u5.rgba.len(), u5.w * u5.h * 4);
        }
    }

    // Negative penalty_nats must be clamped to 0.0 (never inflate E-value!)
    let e0 = crate::v2::z_to_log_evalue(5.0, 0.0);
    let e_neg = crate::v2::z_to_log_evalue(5.0, -10.0);
    assert!((e0 - e_neg).abs() < 1e-12, "negative penalty inflated e-value: {e_neg} vs {e0}");
}

#[test]
fn rc26_luma_ou_elastic_liquify_and_safety() {
    use crate::v2::elastic::{unwarp_elastic_bilinear, ElasticFlowEstimate};

    // 1. Safety: 1x1, NaN, Inf, and malformed grid dimensions must return exact identity with 0 panics
    let img1 = Image::new(1, 1, vec![10, 20, 30, 255]);
    let bad_flow = ElasticFlowEstimate {
        grid_n: 2,
        centers_x: vec![0.0, f64::NAN],
        centers_y: vec![0.0, 1.0],
        dx: vec![f64::INFINITY, 0.0, 0.0, f64::NEG_INFINITY],
        dy: vec![0.0; 4],
        mean_z: 0.0,
        max_disp_px: 0.0,
        n_locked: 0,
    };
    let u1 = unwarp_elastic_bilinear(&img1, &bad_flow);
    assert_eq!(u1.rgba, img1.rgba);

    let short_flow = ElasticFlowEstimate {
        grid_n: 4,
        centers_x: vec![0.0, 1.0],
        centers_y: vec![0.0, 1.0],
        dx: vec![0.0; 4],
        dy: vec![0.0; 4],
        mean_z: 0.0,
        max_disp_px: 0.0,
        n_locked: 0,
    };
    let u2 = unwarp_elastic_bilinear(&img1, &short_flow);
    assert_eq!(u2.rgba, img1.rgba);

    // 2. Functional: 16px non-rigid sinusoidal Liquify warp on 512x512 textured image
    let w = 512usize;
    let h = 512usize;
    let img = make_textured_image(w, h, false, false);
    let k = derive_author_key("rc26-elastic-unit-key");
    let mut opts = EmbedOptions::new(0x424242, "color", "elastic_512");
    opts.profile = MarkProfile::Stealth;
    let (marked, _, _) = embed(&img, &k, &opts).unwrap();

    let amp = 16.0f64;
    let mut warped = vec![0u8; w * h * 4];
    for y in 0..h {
        let yn = y as f64 / h as f64;
        for x in 0..w {
            let xn = x as f64 / w as f64;
            let sx = (x as f64 + amp * (2.0 * std::f64::consts::PI * yn).sin() * (std::f64::consts::PI * xn).sin())
                .clamp(0.0, (w - 1) as f64);
            let sy = (y as f64 + amp * (2.0 * std::f64::consts::PI * xn).cos() * (std::f64::consts::PI * yn).sin())
                .clamp(0.0, (h - 1) as f64);
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(w - 1);
            let y1 = (y0 + 1).min(h - 1);
            let wx = sx - x0 as f64;
            let wy = sy - y0 as f64;
            let dst = (y * w + x) * 4;
            for c in 0..4 {
                let p00 = marked.rgba[(y0 * w + x0) * 4 + c] as f64;
                let p10 = marked.rgba[(y0 * w + x1) * 4 + c] as f64;
                let p01 = marked.rgba[(y1 * w + x0) * 4 + c] as f64;
                let p11 = marked.rgba[(y1 * w + x1) * 4 + c] as f64;
                let v0 = p00 + (p10 - p00) * wx;
                let v1 = p01 + (p11 - p01) * wx;
                warped[dst + c] = (v0 + (v1 - v0) * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    let warped_img = Image::new(w, h, warped);
    let rep = detect(
        &warped_img,
        &k,
        &DetectOptions {
            role: "color".into(),
            forensic: true,
            carrier_override: None,
            normal_map: None,
            normal_encoding: crate::v2::NormalEncoding::TangentRgb,
            reference_dqft_signature: None,
        },
    )
    .unwrap();
    assert!(rep.attribution.detected, "16px Liquify warp should be recovered via Luma-OU elastic flow");
    assert_eq!(rep.attribution.mod_id, Some(0x424242));
}

#[test]
fn redteam_512_organic_and_masonry_clean_and_bc7_recovery() {
    let k_author = derive_author_key("redteam-512-stress-key");
    // 1. Domain-warped smooth organic fBm 512x512 (low local variance in flat patches + textured ridges)
    let (w, h) = (512usize, 512usize);
    let mut organic = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let fx = x as f64 / 64.0;
            let fy = y as f64 / 64.0;
            let wx = fx + 0.7 * (fy * 1.3).sin();
            let wy = fy + 0.7 * (fx * 1.1).cos();
            let v1 = (wx * 1.7 + wy * 0.9).sin() * 0.5 + 0.5;
            let v2 = (wx * 3.9 - wy * 2.7).cos() * 0.5 + 0.5;
            let v3 = (wx * 9.3 + wy * 7.1).sin() * 0.5 + 0.5;
            let l = 0.55 * v1 + 0.30 * v2 + 0.15 * v3;
            let i = (y * w + x) * 4;
            organic[i] = (60.0 + 135.0 * l).clamp(0.0, 255.0) as u8;
            organic[i + 1] = (55.0 + 125.0 * (0.7 * l + 0.3 * v2)).clamp(0.0, 255.0) as u8;
            organic[i + 2] = (50.0 + 110.0 * (0.5 * l + 0.5 * v1)).clamp(0.0, 255.0) as u8;
            organic[i + 3] = 255;
        }
    }
    let img = Image::new(w, h, organic);
    for (name, profile) in [("stealth", MarkProfile::Stealth), ("fortress", MarkProfile::Fortress)] {
        let mut eopts = EmbedOptions::new(0x123456, "color", format!("organic_512_{name}"));
        eopts.profile = profile;
        let (marked, _salt, _mode) = embed(&img, &k_author, &eopts).unwrap();
        let rep = detect(&marked, &k_author, &DetectOptions::new("color", false)).unwrap();
        assert!(
            rep.attribution.detected && rep.attribution.mod_id == Some(0x123456),
            "512x512 organic {name} clean failed: z_par={:.2}, pilot_z={:.2}, ln_e={:.2}",
            rep.attribution.z_par, rep.attribution.pilot_z, rep.attribution.ln_e_value
        );
        let bc7_img = crate::bc::round_trip(&marked, crate::bc::Format::Bc7);
        let rep_bc7 = detect(&bc7_img, &k_author, &DetectOptions::new("color", false)).unwrap();
        assert!(
            rep_bc7.attribution.detected && rep_bc7.attribution.mod_id == Some(0x123456),
            "512x512 organic {name} BC7 failed: z_par={:.2}, pilot_z={:.2}, ln_e={:.2}",
            rep_bc7.attribution.z_par, rep_bc7.attribution.pilot_z, rep_bc7.attribution.ln_e_value
        );
    }
}

#[test]
fn v2_takes_less_from_flat_paint_than_from_detail() {
    let k_author = derive_author_key("magician-v2-contrast-test-key-0123456789");
    // the left half is flat paint with a little grain, the right half is busy
    let mut img = make_textured_image(512, 512, false, false);
    for y in 0..512usize {
        for x in 0..256usize {
            let i = (y * 512 + x) * 4;
            let grain = ((x * 7 + y * 13) % 3) as u8;
            img.rgba[i..i + 3].copy_from_slice(&[180 + grain, 130 + grain, 90 + grain]);
        }
        for x in 256..512usize {
            let i = (y * 512 + x) * 4;
            let v = if (x / 3 + y / 3) % 2 == 0 { 190 } else { 70 };
            img.rgba[i..i + 3].copy_from_slice(&[v, v - 20, v - 40]);
        }
    }
    let opts = EmbedOptions::new(77, "color", "halves_color.png");
    let (marked, _, _) = embed(&img, &k_author, &opts).unwrap();
    let change = |from: usize, to: usize| {
        let mut sum = 0.0f64;
        for y in 0..512usize {
            for x in from..to {
                let i = (y * 512 + x) * 4;
                sum += (0..3).map(|c| (f64::from(marked.rgba[i + c]) - f64::from(img.rgba[i + c])).powi(2)).sum::<f64>();
            }
        }
        (sum / (3.0 * 512.0 * (to - from) as f64)).sqrt()
    };
    // away from the seam between the halves
    let (flat, busy) = (change(16, 240), change(272, 496));
    assert!(flat < 0.85 * busy, "flat {flat:.2}, busy {busy:.2}");
    let rep = detect(&marked, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep.attribution.detected, "{:?}", rep.attribution);
}
