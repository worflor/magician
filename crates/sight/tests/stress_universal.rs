//! Adversarial stress & randomized property tests for the universal cinematography suite:
//! - `sight::hud` (500 adversarial/randomized SVGs across all combat states + PNG contact sheets)
//! - `sight::see` (`Target::disk`, `Target::capsule`, `Target::burst`) & `sight::plan::wish_for_vfx` (2,000 cases)
//! - `sight::live::LiveDirector::step_vfx` (50,000 randomized ticks with real BVH + NaN/Inf injection)
//! - `sight::change::diff_report` & `sight::brief::ShotBrief` (200 randomized material/geometry diffs)

use geom::v3::V3;
use resource::material::PbrProfile;
use sight::body::{classify_clip_role, Body, SubjectKind, Surface};
use sight::brief::{classify_mod_path, ShotBrief, SubjectSpec};
use sight::change::{diff_report, ChangeMask};
use sight::hud::{CrosshairState, CrosshairSvg, DEADLOCK_PLATES};
use sight::live::{cuet, LiveDirector, VfxCueState};
use sight::plan::{wish_for_vfx, VfxFraming};
use sight::see::Target;
use sight::stage::Stage;
use std::collections::HashMap;

struct Rng(u64);
impl Rng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn f32(&mut self, lo: f32, hi: f32) -> f32 {
        let u = (self.next_u64() as f64) / (u64::MAX as f64);
        lo + (hi - lo) * (u as f32)
    }
    fn f64(&mut self, lo: f64, hi: f64) -> f64 {
        let u = (self.next_u64() as f64) / (u64::MAX as f64);
        lo + (hi - lo) * u
    }
    fn usize(&mut self, n: usize) -> usize {
        (self.next_u64() as usize) % n.max(1)
    }
}

fn quad(a: V3, b: V3, c: V3, d: V3) -> [[V3; 3]; 2] {
    [[a, b, c], [a, c, d]]
}

#[test]
fn stress_crosshair_svg_500_randomized_and_adversarial_cases() {
    let mut rng = Rng(0xC055_4A12_DEAD_BEEF);
    let colors = ["#fff", "#00ff88", "#ff0055cc", "rgb(12,255,90)", "cyan", "black", "none", "#invalid"];
    let states = [
        CrosshairState::Idle,
        CrosshairState::Spread(6.0),
        CrosshairState::Ads(0.7),
        CrosshairState::Hitmarker,
        CrosshairState::Reload(0.65),
    ];

    for case in 0..500 {
        let vw = if case % 17 == 0 { rng.f32(-10.0, 5.0) } else { rng.f32(16.0, 256.0) };
        let vh = if case % 19 == 0 { 0.0 } else { rng.f32(16.0, 256.0) };
        let mut svg = format!(r#"<svg viewBox="0 0 {vw:.2} {vh:.2}" width="{vw:.0}" height="{vh:.0}">"#);
        let n_prims = 1 + rng.usize(12);
        for _ in 0..n_prims {
            let col = colors[rng.usize(colors.len())];
            let sw = rng.f32(0.0, 6.0);
            match rng.usize(5) {
                0 => {
                    let cx = rng.f32(-10.0, vw.abs() + 10.0);
                    let cy = rng.f32(-10.0, vh.abs() + 10.0);
                    let r = rng.f32(-2.0, 20.0);
                    svg.push_str(&format!(r#"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="{col}" stroke="black" stroke-width="{sw:.1}"/>"#));
                }
                1 => {
                    let x = rng.f32(-5.0, 64.0);
                    let y = rng.f32(-5.0, 64.0);
                    let w = rng.f32(-2.0, 24.0);
                    let h = rng.f32(-2.0, 24.0);
                    svg.push_str(&format!(r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" fill="{col}"/>"#));
                }
                2 => {
                    let x1 = rng.f32(0.0, 64.0);
                    let y1 = rng.f32(0.0, 64.0);
                    let x2 = rng.f32(0.0, 64.0);
                    let y2 = rng.f32(0.0, 64.0);
                    svg.push_str(&format!(r#"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{col}" stroke-width="{sw:.1}"/>"#));
                }
                3 => {
                    svg.push_str(&format!(
                        r#"<polygon points="{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}" fill="{col}" stroke="white" stroke-width="1"/>"#,
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                    ));
                }
                _ => {
                    svg.push_str(&format!(
                        r#"<path d="M {:.1} {:.1} L {:.1} {:.1} C {:.1} {:.1} {:.1} {:.1} {:.1} {:.1} Z" fill="{col}" stroke="black" stroke-width="{sw:.1}"/>"#,
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                        rng.f32(0.0, 64.0), rng.f32(0.0, 64.0),
                    ));
                }
            }
        }
        if case % 23 != 0 {
            svg.push_str("</svg>");
        }
        let parsed = CrosshairSvg::parse(svg.as_bytes()).expect("valid <svg> tag should parse");
        let st = states[case % states.len()];
        let rep = parsed.evaluate(32, 32, st);
        assert!(rep.min_plate_contrast.is_finite() && rep.min_plate_contrast >= 1.0 && rep.min_plate_contrast <= 21.01);
        assert!(rep.head_obscuration_12px >= 0.0 && rep.head_obscuration_12px <= 1.0);
        assert!(rep.head_obscuration_24px >= 0.0 && rep.head_obscuration_24px <= 1.0);
        assert!(rep.center_offset_px.0.is_finite() && rep.center_offset_px.1.is_finite());
        if case % 100 == 0 {
            let png = parsed.render_contact_sheet(16, &states[..2], DEADLOCK_PLATES);
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
    }
}

#[test]
fn stress_vfx_targets_and_wish_2000_randomized_cases() {
    let mut rng = Rng(0x7F31_9901_ABCD_4321);
    let framings = [
        VfxFraming::CastWindup,
        VfxFraming::MuzzleFlash,
        VfxFraming::Beam,
        VfxFraming::ProjectileTrail,
        VfxFraming::GroundAoE,
        VfxFraming::ImpactBurst,
        VfxFraming::LingeringSmokeSparks,
    ];

    for i in 0..2000 {
        let a = [rng.f64(-2000.0, 2000.0), rng.f64(-2000.0, 2000.0), rng.f64(-200.0, 800.0)];
        let b = if i % 25 == 0 {
            a
        } else {
            [rng.f64(-2000.0, 2000.0), rng.f64(-2000.0, 2000.0), rng.f64(-200.0, 800.0)]
        };
        let r = if i % 40 == 0 { -5.0 } else { rng.f64(0.1, 300.0) };
        let th = rng.f64(0.0, 40.0);

        if let Some(d) = Target::disk("d", a, r, th) {
            assert!(r > 0.0 && d.air && d.points.len() == 200);
            for (p, _, _) in &d.points {
                assert!(p.iter().all(|v| v.is_finite()));
                for k in 0..3 {
                    assert!(p[k] >= d.bounds.min[k] - 1e-6 && p[k] <= d.bounds.max[k] + 1e-6);
                }
            }
        }
        if let Some(c) = Target::capsule("c", a, b, r) {
            assert!(r > 0.0 && c.air && c.points.len() == 200);
            for (p, _, _) in &c.points {
                assert!(p.iter().all(|v| v.is_finite()));
                for k in 0..3 {
                    assert!(p[k] >= c.bounds.min[k] - 1e-6 && p[k] <= c.bounds.max[k] + 1e-6);
                }
            }
        }
        let inner = rng.f64(0.0, r.abs());
        if let Some(bu) = Target::burst("b", a, inner, r) {
            assert!(r > 0.0 && inner <= r && bu.air);
            for (p, _, _) in &bu.points {
                assert!(p.iter().all(|v| v.is_finite()));
                for k in 0..3 {
                    assert!(p[k] >= bu.bounds.min[k] - 1e-6 && p[k] <= bu.bounds.max[k] + 1e-6);
                }
            }
        }

        let fr = framings[i % framings.len()];
        let span = if i % 50 == 0 { f64::NAN } else { rng.f64(-10.0, 600.0) };
        let w = wish_for_vfx(fr, span, None);
        assert!(w.heights.iter().all(|h| h.is_finite() && *h > 0.0));
        assert!(w.from.0.is_finite() && w.from.1.is_finite() && w.up.0.is_finite() && w.up.1.is_finite());
    }
}

#[test]
fn stress_live_director_step_vfx_50000_ticks_with_bvh_and_nan_faults() {
    // Real BVH arena: floor at z=0, two side walls, and a central pillar
    let mut tris = Vec::new();
    tris.extend_from_slice(&quad([-2000.0, -400.0, 0.0], [2000.0, -400.0, 0.0], [2000.0, 400.0, 0.0], [-2000.0, 400.0, 0.0]));
    tris.extend_from_slice(&quad([-2000.0, -400.0, 0.0], [2000.0, -400.0, 0.0], [2000.0, -400.0, 350.0], [-2000.0, -400.0, 350.0]));
    tris.extend_from_slice(&quad([-2000.0, 400.0, 0.0], [2000.0, 400.0, 0.0], [2000.0, 400.0, 350.0], [-2000.0, 400.0, 350.0]));
    tris.extend_from_slice(&quad([200.0, -40.0, 0.0], [280.0, -40.0, 0.0], [280.0, -40.0, 300.0], [200.0, -40.0, 300.0]));
    tris.extend_from_slice(&quad([200.0, 40.0, 0.0], [280.0, 40.0, 0.0], [280.0, 40.0, 300.0], [200.0, 40.0, 300.0]));
    let stage = Stage::of(tris.clone(), tris);

    let mut dir = LiveDirector::new();
    let mut rng = Rng(0x50A4_1234_5678_9ABC);
    let framings = [
        VfxFraming::CastWindup,
        VfxFraming::MuzzleFlash,
        VfxFraming::Beam,
        VfxFraming::ProjectileTrail,
        VfxFraming::GroundAoE,
        VfxFraming::ImpactBurst,
        VfxFraming::LingeringSmokeSparks,
    ];

    let mut inp = cuet::StepInput::default();
    let mut nan_faults = 0usize;
    for t in 0..50_000usize {
        if t % 5000 == 0 && t > 0 {
            dir.reset();
        }
        let hx = ((t as f32) * 0.03).sin() * 600.0;
        let hy = ((t as f32) * 0.02).cos() * 200.0;
        inp.dt = rng.f32(1.0 / 240.0, 1.0 / 15.0);
        inp.hero_pos = cuet::Vec3::new(hx, hy, 0.0);
        inp.hero_vel = cuet::Vec3::new(rng.f32(-300.0, 300.0), rng.f32(-300.0, 300.0), 0.0);

        let inject_nan = t % 1000 == 777;
        let vfx = if inject_nan {
            nan_faults += 1;
            VfxCueState {
                framing: framings[t % framings.len()],
                anchor: [f64::NAN, f64::INFINITY, -f64::INFINITY],
                endpoint: Some([f64::NAN, 0.0, 0.0]),
                span: f64::NAN,
                t_since_spawn: f64::NAN,
                snap_beat: true,
            }
        } else {
            VfxCueState {
                framing: framings[(t / 64) % framings.len()],
                anchor: [hx as f64 + 60.0, hy as f64, 64.0],
                endpoint: if t % 3 == 0 { Some([hx as f64 + 320.0, hy as f64 + 40.0, 64.0]) } else { None },
                span: rng.f64(30.0, 300.0),
                t_since_spawn: (t % 128) as f64 / 64.0,
                snap_beat: t % 256 == 0,
            }
        };

        let (cam, out) = dir.step_vfx(&stage, &inp, &vfx);
        assert!(cam.pos.iter().all(|v| v.is_finite()), "non-finite cam.pos on tick {t}");
        assert!(cam.pitch.is_finite() && cam.yaw.is_finite() && cam.zoom.is_finite(), "non-finite angles on tick {t}");
        assert!(cam.pitch >= -89.0 && cam.pitch <= 89.0, "pitch out of range on tick {t}: {}", cam.pitch);
        assert!(out.cam_pos.is_finite() && out.look_at.is_finite(), "non-finite output on tick {t}");
    }
    assert_eq!(nan_faults, 50);
}

#[test]
fn stress_semantic_diff_and_universal_shot_brief_invariants() {
    let mut rng = Rng(0xD1FF_B21E_F00D_1111);
    let empty: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..200 {
        let off = if i % 2 == 0 { rng.f64(2.0, 50.0) } else { 0.0 };
        let t_valve = sight::body::block([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        let t_ours = sight::body::block([off, 0.0, 0.0], [10.0 + off, 10.0, 10.0]);
        let s = vec![0u32; t_valve.len()];
        let surf = vec![Surface { mesh: "m".into(), material: "materials/x.vmat".into(), two_sided: false }];
        let b_v = Body::of(t_valve, s.clone(), surf.clone());
        let b_o = Body::of(t_ours, s, surf);
        let rep = diff_report(&b_o, &|p| empty.get(p).cloned(), &b_v, &|p| empty.get(p).cloned());
        if off > 1.0 {
            assert!(rep.geometry_tris > 0);
            assert!(rep.changed_bounds.is_some());
            assert_eq!(rep.changed_by(ChangeMask::GEOMETRY).iter().filter(|&&b| b).count(), rep.geometry_tris);
        } else {
            assert_eq!(rep.geometry_tris, 0);
        }

        let pbr = PbrProfile { has_metalness: i % 3 == 0, has_self_illum: i % 5 == 0, self_illum_scale: 1.5, ..Default::default() };
        let brief = ShotBrief::from_subject(&SubjectSpec::WeaponOrProp {
            model: "models/weapons/test.vmdl_c".into(),
            kind: SubjectKind::WeaponProp,
            attachment: Some("muzzle".into()),
            pbr,
        });
        assert_eq!(brief.wants_grazing_angle, pbr.wants_grazing_angle());
        assert_eq!(brief.wants_dark_check, pbr.wants_dark_check());
        let _ = classify_mod_path("particles/x.vpcf_c");
        let _ = classify_clip_role("weapon_reload_tactical");
    }
}
