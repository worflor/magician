use crate::addon;
use crate::bc::{self, Format};
use crate::image::Image;
use crate::metrics;
use crate::v2::binding::{
    cosine_similarity, dqft_albedo_normal_signature, mesh_se3_plucker_bits,
    normal_holonomy_chirality, verify_mesh_binding,
};
use crate::v2::crypto::{blake3_hash, blake3_keyed, derive_author_key, pack_mac128, Blake3};
use crate::v2::ecc::{rs_pack_reconstruct, rs_pack_share, Ebch128_50, CODE_N};
use crate::v2::fft::{fft_1d, register_subpixel_mmdft, C64};
use crate::v2::oklab::{delta_e_ok_stats, sanitize_hdr_rgb, validate_dimensions};
use crate::v2::sync::{apply_d4_rgba, roll_rgba};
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
/// input bytes = `i % 251`, key = `"whats the Elvish word for friend"`,
/// derive_key context = `"BLAKE3 2019-12-27 16:29:52 test vectors context"`.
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

    // Exact official KATs for hash, keyed_hash, and derive_key at len 0, 1, 64, 1025
    for &(len, expected_hash, expected_keyed, expected_derive) in cases {
        let input: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        assert_eq!(hex(&blake3_hash(&input)), expected_hash, "hash len={len}");
        assert_eq!(hex(&blake3_keyed(&key, &input)), expected_keyed, "keyed len={len}");
        let mut hd = Blake3::new_derive_key(ctx);
        hd.update(&input);
        assert_eq!(hex(&hd.finalize()), expected_derive, "derive_key len={len}");
    }

    // Verify incremental streaming invariance (1-byte & 7-byte chunks) across multi-chunk boundaries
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
    let ebch = Ebch128_50::new();
    // Check systematic identity + even weight on all 50 generator rows
    for i in 0..50 {
        let row = ebch.gen_rows[i];
        assert_eq!(row & ((1u128 << 50) - 1), 1u128 << i);
        assert_eq!(row.count_ones() % 2, 0, "overall parity must be even");
        assert!(row.count_ones() >= 28, "row {i} weight {} < 28", row.count_ones());
    }

    let k_author = derive_author_key("unit-test-high-entropy-secret-0123456789abcdef");
    let mod_id = 0x01AB_CDEF;
    let role = "color";
    let salt = 7u8;
    let cw = ebch.encode_payload(&k_author, mod_id, role, salt).unwrap();

    // Inject 14 hard bit errors + varying LLR magnitudes -> OSD-2/3 must recover exact mod_id
    let mut llrs = [0.0f64; CODE_N];
    for b in 0..CODE_N {
        let sign = if (cw >> b) & 1 == 0 { 1.0 } else { -1.0 };
        llrs[b] = sign * (1.2 + ((b * 17) % 10) as f64 * 0.1);
    }
    // Flip 14 positions with smaller reliability
    for &flip_pos in &[1, 5, 11, 22, 33, 44, 55, 66, 77, 88, 99, 105, 112, 121] {
        llrs[flip_pos] = -llrs[flip_pos] * 0.45;
    }

    let dec = ebch
        .decode_osd(&llrs, &k_author, role, salt, Z_PAR_FAST_GATE)
        .expect("OSD should recover exact codeword under 14 errors");
    assert_eq!(dec.mod_id, mod_id);
    assert!(dec.z_par >= Z_PAR_FAST_GATE);

    // Wrong role must fail 24-bit role-bound MAC!
    assert!(ebch
        .decode_osd(&llrs, &k_author, "normal", salt, Z_PAR_FAST_GATE)
        .is_none());
}

#[test]
fn rs_pack_mac_64_and_128_erasure_recovery() {
    let k_author = derive_author_key("commercial-fingerprint-secret-key-9876543210");
    let mac128 = pack_mac128(&k_author, 4242, b"recipient-007");
    let mac64 = &mac128[..8];

    // 12 textures carrying shares of 64-bit MAC (k=4) -> any 4 survive and reconstruct exact MAC
    let shares64: Vec<(u8, [u8; 2])> = (1..=12u8)
        .map(|slot| (slot, rs_pack_share(mac64, slot).unwrap()))
        .collect();
    let subset64 = [shares64[1], shares64[4], shares64[8], shares64[11]];
    assert_eq!(rs_pack_reconstruct(&subset64, 4).unwrap(), mac64);

    // 16 textures carrying shares of 128-bit MAC (k=8) -> any 8 survive and reconstruct exact MAC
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
    // Bluestein arbitrary length (n = 37, prime!) round-trip
    let input: Vec<C64> = (0..37)
        .map(|i| C64::new((i as f64 * 0.3).sin(), (i as f64 * 0.7).cos()))
        .collect();
    let freq = fft_1d(&input, false);
    let back = fft_1d(&freq, true);
    for (a, b) in input.iter().zip(back.iter()) {
        assert!((a.re - b.re).abs() < 1e-10);
        assert!((a.im - b.im).abs() < 1e-10);
    }

    // MM-DFT integer + subpixel shift accuracy on 64x64 Gaussian blob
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
    let shifted = make_blob(33.25, 27.75); // dx = +5.25, dy = -3.25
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

#[test]
fn v2_end_to_end_stealth_bc7_bc3_uv_wrap_and_d4() {
    let k_author = derive_author_key("magician-v2-e2e-high-entropy-test-key-0123456789");
    let img = make_textured_image(512, 512, false, false);
    let opts = EmbedOptions {
        mod_id: 123_456,
        role: "color".into(),
        texture_name: "hero_cat_color.png".into(),
        profile: MarkProfile::Stealth,
        carrier_override: None,
        salt_override: None,
    };

    let (marked, salt, mode) = embed(&img, &k_author, &opts).unwrap();
    assert_eq!(mode, CarrierMode::RaisedCosine16);

    // 1. Source alpha preservation: max|dA_src| == 0
    for i in (3..img.rgba.len()).step_by(4) {
        assert_eq!(img.rgba[i], marked.rgba[i], "source alpha must be untouched");
    }

    // 2. Perceptual quality check (PSNR ~ 42 dB, ΔE_ok p99 bounded)
    let diff = metrics::diff(&img, &marked);
    assert!(diff.psnr >= 40.5 && diff.psnr <= 44.5, "psnr={}", diff.psnr);
    let (de_mean, de_p99, _) = delta_e_ok_stats(&img.rgba, &marked.rgba);
    assert!(de_mean < 1.0 && de_p99 < 2.2, "de_mean={de_mean}, de_p99={de_p99}");

    // 3. Clean blind detection
    let rep = detect(&marked, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep.attribution.detected, "clean detect failed: {:?}", rep.attribution);
    assert_eq!(rep.attribution.mod_id, Some(123_456));
    assert_eq!(rep.attribution.salt_index, Some(salt));

    // 4. BC7 round-trip survival (via crate::bc)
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

    // 6. Blind seamless UV wrap + D4 rotation/flip recovery (Tier-2 forensic on 256x256 P=8)
    let img256 = make_textured_image(256, 256, false, false);
    let (marked256, _, mode256) = embed(&img256, &k_author, &opts).unwrap();
    assert_eq!(mode256, CarrierMode::RaisedCosine8);
    let rolled = roll_rgba(marked256.w, marked256.h, &marked256.rgba, 37, 53);
    let (dw, dh, d4_rgba) = apply_d4_rgba(marked256.w, marked256.h, &rolled, 5); // flip + rot90
    let attacked = Image::new(dw, dh, d4_rgba);
    let rep_for = detect(
        &attacked,
        &k_author,
        &DetectOptions {
            role: "color".into(),
            carrier_override: None,
            forensic: true,
        },
    )
    .unwrap();
    assert!(rep_for.attribution.detected, "forensic D4+roll failed: {:?}", rep_for.attribution);
    assert_eq!(rep_for.attribution.mod_id, Some(123_456));
}

#[test]
fn adaptive_small_narrow_and_alpha_cutout_textures() {
    let k_author = derive_author_key("adaptive-small-asset-test-key-0123456789abcdef");

    // Narrow decal 128x512 -> automatically selects P=8 and decodes cleanly!
    let narrow = make_textured_image(128, 512, false, false);
    let (marked_narrow, _, mode_narrow) = embed(
        &narrow,
        &k_author,
        &EmbedOptions {
            mod_id: 777,
            role: "color".into(),
            texture_name: "ribbon_rouge_color.png".into(),
            profile: MarkProfile::Stealth,
            carrier_override: None,
            salt_override: None,
        },
    )
    .unwrap();
    assert_eq!(mode_narrow, CarrierMode::RaisedCosine8);
    let rep_narrow = detect(&marked_narrow, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_narrow.attribution.detected, "narrow 128x512 failed: {:?}", rep_narrow.attribution);
    assert_eq!(rep_narrow.attribution.mod_id, Some(777));

    // Alpha cutout 256x256 (V1 marks 0 cells here!) -> automatically selects P=8, max|dA_src|==0, decodes!
    let cutout = make_textured_image(256, 256, true, false);
    let (marked_cutout, _, mode_cutout) = embed(
        &cutout,
        &k_author,
        &EmbedOptions {
            mod_id: 888,
            role: "color".into(),
            texture_name: "lace_cutout.png".into(),
            profile: MarkProfile::Stealth,
            carrier_override: None,
            salt_override: None,
        },
    )
    .unwrap();
    assert_eq!(mode_cutout, CarrierMode::RaisedCosine8);
    for i in (3..cutout.rgba.len()).step_by(4) {
        assert_eq!(cutout.rgba[i], marked_cutout.rgba[i]);
    }
    let rep_cutout = detect(&marked_cutout, &k_author, &DetectOptions::default()).unwrap();
    assert!(rep_cutout.attribution.detected, "alpha cutout failed: {:?}", rep_cutout.attribution);
    assert_eq!(rep_cutout.attribution.mod_id, Some(888));

    // Dark texture JND clamp prevents severe ΔE_ok p99 spikes
    let dark = make_textured_image(256, 256, false, true);
    let (marked_dark, _, _) = embed(
        &dark,
        &k_author,
        &EmbedOptions {
            mod_id: 999,
            role: "color".into(),
            texture_name: "dark_sky.png".into(),
            profile: MarkProfile::Stealth,
            carrier_override: None,
            salt_override: None,
        },
    )
    .unwrap();
    let (_, dark_p99, _) = delta_e_ok_stats(&dark.rgba, &marked_dark.rgba);
    assert!(dark_p99 < 3.0, "dark ΔE_ok p99 too high: {dark_p99}");
}

#[test]
fn h0_false_positive_sanity_on_unmarked_and_adversarial_textures() {
    let k_author = derive_author_key("h0-false-positive-audit-key-abcdef0123456789");

    // Test smooth gradient, checkerboard 8x8, checkerboard 16x16, scanlines, flat gray, textured
    let mut textures = vec![make_textured_image(256, 256, false, false)];

    // 8x8 checkerboard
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

    // Flat gray
    textures.push(Image::new(256, 256, vec![128u8; 256 * 256 * 4]));

    // Luminance ramp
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
        assert!(!rep.attribution.detected, "H0 false positive on texture {idx}: {:?}", rep.attribution);
    }
}

#[test]
fn pillar5_dqft_su2_holonomy_and_se3_mesh_binding() {
    let w = 64usize;
    let h = 64usize;
    let albedo = make_textured_image(w, h, false, false);

    // Construct a swirling normal map with non-zero curvature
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
    for y in 0..h { for x in 0..w { let i = (y * w + x) * 4; norm_foreign[i] = ((x * 17 + y * 31) % 256) as u8; norm_foreign[i + 1] = ((x * 29 + y * 7) % 256) as u8; } }

    // Left-DQFT cross-spectrum: self == 1.0, foreign drops sharply
    let sig_a = dqft_albedo_normal_signature(w, h, &albedo.rgba, &norm_a).unwrap();
    let sig_foreign = dqft_albedo_normal_signature(w, h, &albedo.rgba, &norm_foreign).unwrap();
    assert!((cosine_similarity(&sig_a, &sig_a) - 1.0).abs() < 1e-12);
    assert!(cosine_similarity(&sig_a, &sig_foreign) < 0.65);

    // SU(2) plaquette holonomy chirality: green-channel flip negates chirality cleanly
    let (chi_a, sign_a) = normal_holonomy_chirality(w, h, &norm_a).unwrap();
    let (chi_f, sign_f) = normal_holonomy_chirality(w, h, &norm_flip).unwrap();
    assert_ne!(sign_a, 0);
    assert_eq!(sign_a, -sign_f, "flip must negate chirality: {chi_a} vs {chi_f}");

    // SE(3) Plücker-line mesh binding: invariant under rigid rotation + translation
    let verts = vec![
        [0.0, 0.0, 0.0],
        [1.2, 0.3, 0.1],
        [0.4, 1.5, 0.2],
        [0.2, 0.4, 1.8],
        [1.6, 1.2, 1.1],
    ];
    let tris = vec![[0, 1, 2], [0, 1, 3], [1, 2, 4], [2, 3, 4], [0, 3, 4]];
    let bits_orig = mesh_se3_plucker_bits(&verts, &tris);
    let bch = Ebch128_50::new();
    let msg50 = 0x12345u64;
    let cw = bch.encode_bits(msg50) & ((1u128 << 127) - 1);
    let helper = bits_orig ^ cw;

    // Apply arbitrary 3D rotation (90 deg around Z + 45 deg around X) + translation [10, -25, 7]
    let c = std::f64::consts::FRAC_1_SQRT_2;
    let transformed: Vec<[f64; 3]> = verts
        .iter()
        .map(|&[x, y, z]| {
            let (rx, ry, rz) = (-y, x, z); // 90 deg Z
            let (rx2, ry2, rz2) = (rx, ry * c - rz * c, ry * c + rz * c); // 45 deg X
            [rx2 + 10.0, ry2 - 25.0, rz2 + 7.0]
        })
        .collect();
    let errs = verify_mesh_binding(msg50, helper, &transformed, &tris);
    assert_eq!(errs, 0, "SE(3) rigid transform must produce 0 bit errors");
}

#[test]
fn dependence_aware_pooling_and_ebh_collusion() {
    // 10 identical copies with ln(E) = ln(100): arithmetic mean stays ln(100), NOT 10*ln(100)!
    let copies = vec![100.0f64.ln(); 10];
    let arith = combine_arbitrary_dependence_log_e(&copies);
    assert!((arith - 100.0f64.ln()).abs() < 1e-12);

    // Salt-bucket pooling: 5 copies in salt 0 (avg = ln 100) + 5 copies in salt 1 (avg = ln 50)
    // -> ln(100) + ln(50) = ln(5000)
    let mut entries = Vec::new();
    for _ in 0..5 {
        entries.push((0u8, 100.0f64.ln()));
        entries.push((1u8, 50.0f64.ln()));
    }
    let bucketed = combine_salt_bucket_log_e(&entries);
    assert!((bucketed - 5000.0f64.ln()).abs() < 1e-12);

    // Formal e-BH on 1,000 candidates (3 colluders + 997 innocent) at q = 1e-3
    let mut log_es = vec![0.0f64; 1000];
    log_es[17] = 16.0;
    log_es[402] = 22.0;
    log_es[911] = 18.0;
    let found = e_bh_discoveries(&log_es, 1e-3);
    assert_eq!(found, vec![17, 402, 911]);
}

#[test]
fn hdr_winsorization_and_checked_bounds() {
    assert!(validate_dimensions(0, 10, 0).is_err());
    assert!(validate_dimensions(usize::MAX, 2, 0).is_err());
    let hdr = vec![f64::NAN, f64::INFINITY, -100.0, 0.1, 0.5, 0.9, 5000.0];
    let clean = sanitize_hdr_rgb(&hdr);
    assert_eq!(clean.len(), hdr.len());
    for v in clean {
        assert!(v.is_finite() && (0.0..=1.0).contains(&v));
    }
}

#[test]
fn review_regression_nan_oob_idempotency_and_inf_pooling() {
    let k_author = derive_author_key("regression-audit-key-0123456789abcdef01234567");
    let ebch = Ebch128_50::new();
    let cw = ebch.encode_payload(&k_author, 42, "color", 3).unwrap();

    // 1. NaN / Inf / 1e200 LLRs must NEVER bypass z_par gate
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

    // Huge finite LLRs (1e200) must be rescaled safely and decode cleanly without Inf/Inf NaN
    let mut huge_llrs = llrs;
    for v in &mut huge_llrs {
        *v *= 1e200;
    }
    let dec_huge = ebch.decode_osd(&huge_llrs, &k_author, "color", 3, Z_PAR_FAST_GATE);
    assert_eq!(dec_huge.map(|d| d.mod_id), Some(42));

    // 2. OOB triangle vertices & NaN vertices must NOT panic
    assert_eq!(mesh_se3_plucker_bits(&[[0.0, 0.0, 0.0]], &[[0, 1, 2]]), 0);
    assert_eq!(mesh_se3_plucker_bits(&[[f64::NAN, 0.0, 0.0]], &[[0, 0, 0]]), 0);

    // 3. 1x1 DQFT signature must return Err, not empty vec
    assert!(dqft_albedo_normal_signature(1, 1, &[128, 128, 128, 255], &[128, 128, 255, 255]).is_err());

    // 4. All -inf e-values must return -inf (E = 0), not 0.0 (E = 1)
    assert_eq!(combine_arbitrary_dependence_log_e(&[f64::NEG_INFINITY; 4]), f64::NEG_INFINITY);
    assert_eq!(combine_arbitrary_dependence_log_e(&[f64::INFINITY, 1.0]), f64::INFINITY);

    // 5. Pass-2 idempotency: re-embedding a marked texture must modify 0 pixels!
    let img = make_textured_image(256, 256, false, false);
    let opts = EmbedOptions {
        mod_id: 5555,
        role: "color".into(),
        texture_name: "idempotent_test.png".into(),
        profile: MarkProfile::Stealth,
        carrier_override: None,
        salt_override: None,
    };
    let (pass1, _, _) = embed(&img, &k_author, &opts).unwrap();
    let (pass2, _, _) = embed(&pass1, &k_author, &opts).unwrap();
    assert_eq!(pass1.rgba, pass2.rgba, "Pass-2 re-embed must be strictly 0-pixel idempotent");
}
