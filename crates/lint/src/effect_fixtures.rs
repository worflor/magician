//! Fixtures for M174 to M179: effects that hide a cue, materials and effects seen through walls, changed game data,
//! and files of settings or code. Small synthetic files, each beside the restyle that must stay silent.

use super::*;

const RING: &str = "particles/abilities/lash/lash_ground_strike_aoe.vpcf_c";
const CHILD: &str = "particles/abilities/lash/lash_ground_strike_aoe_ring.vpcf_c";
const TEX: &str = "materials/particle/ring.vtex_c";

/// A system of `count` additive sprites on a ring, living `life` seconds. `size` is the ring's radius as KV3.
fn ring(count: usize, size: &str, sprite: f64, life: f64, extra: &str) -> Value {
    kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 64 {extra}
            m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = {count} }} ]
            m_Initializers = [ {{ _class = "C_INIT_InitFloat" m_InputValue = {life} m_nOutputField = 1 }}, {{ _class = "C_INIT_InitFloat" m_InputValue = {sprite} }},
                               {{ _class = "C_INIT_RandomColor" m_ColorMin = [ 90, 200, 255 ] m_ColorMax = [ 90, 200, 255 ] }},
                               {{ _class = "C_INIT_RingWave" m_flInitialRadius = {size} }} ]
            m_Operators = [ {{ _class = "C_OP_Decay" }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderSprites" m_nOutputBlendMode = "PARTICLE_OUTPUT_BLEND_MODE_ADD" m_vecTexturesInput = [ {{ m_hTexture = "materials/particle/ring.vtex" }} ] }} ] }}"#
    ))
}

/// The ring's size as the game hands it over, on control point `cp`.
fn given(cp: i64) -> String {
    format!(r#"{{ m_nType = "PF_TYPE_CONTROL_POINT_COMPONENT" m_nMapType = "PF_MAP_TYPE_MULT" m_nControlPoint = {cp} m_flMultFactor = 1.0 }}"#)
}

/// Valve's effect at `RING` and the mod's, linted; the texture is the game's.
fn judged(valve: Value, ours: Value, more: Vec<ModFile>) -> Vec<Finding> {
    let mut g = game();
    with(&mut g, &[RING, TEX]);
    let fake = Fake { files: HashMap::from([(RING.into(), res_kv(&[], &[(b"DATA", valve)])), (TEX.into(), colour_tex(&[[255, 255, 255, 255]]))]), ..Default::default() };
    let mut files = vec![file(RING, res_kv(&[], &[(b"DATA", ours)]))];
    files.extend(more);
    run_game(files, &g, &fake)
}

fn of<'a>(f: &'a [Finding], code: &str) -> Vec<&'a Finding> {
    f.iter().filter(|x| x.code == code).collect()
}

fn hidden(f: &[Finding]) -> String {
    let x = of(f, "M174");
    assert_eq!(x.len(), 1, "{f:?}");
    x[0].message.clone()
}

#[test]
fn m174_a_hidden_effect_cue() {
    let valve = || ring(50, "300", 10.0, 1.0, "");
    let silent = |ours: Value| {
        let f = judged(valve(), ours, vec![]);
        assert!(f.iter().all(|x| x.code != "M174" && x.code != "M144"), "{f:?}");
    };
    silent(valve());
    // a recolour, a restyle a little smaller and shorter, and a bigger one
    silent(kv(&valve().to_text().replace("90, 200, 255", "255, 20, 90")));
    silent(ring(40, "260", 9.0, 0.8, ""));
    silent(ring(60, "360", 14.0, 1.4, ""));
    // no renderer, no particles, no size, no strength: nothing is drawn
    let none = kv(r#"{ _class = "CParticleSystemDefinition" m_nMaxParticles = 0 }"#);
    for ours in [none, ring(0, "300", 10.0, 1.0, ""), ring(50, "300", 0.0, 1.0, ""), ring(50, "300", 10.0, 1.0, "m_ConstantColor = [ 255, 255, 255, 0 ]"), kv(&valve().to_text().replace("90, 200, 255", "0, 0, 0"))] {
        let m = hidden(&judged(valve(), ours, vec![]));
        assert!(m.contains("draws nothing"), "{m}");
    }
    assert!(hidden(&judged(valve(), ring(50, "40", 10.0, 1.0, ""), vec![])).contains("it reaches 50.0 units, Valve's 310"));
    assert!(hidden(&judged(valve(), ring(50, "300", 1.0, 1.0, ""), vec![])).contains("of the picture Valve's does"));
    assert!(hidden(&judged(valve(), ring(50, "300", 10.0, 0.1, ""), vec![])).contains("gone after"));
    assert!(hidden(&judged(valve(), ring(50, "300", 10.0, 1.0, "m_flMaxDrawDistance = 500.0"), vec![])).contains("not drawn past 500 units"));
    assert!(hidden(&judged(valve(), ring(50, "300", 10.0, 1.0, "m_nMinGPULevel = 3"), vec![])).contains("fewer players see it"));
    // a speck that flies as far as Valve's ring is not a ring
    let mut speck = ring(50, "20", 10.0, 1.0, "").to_text();
    speck = speck.replacen("m_Emitters", "m_Children = [ { m_ChildRef = \"particles/speck.vpcf\" } ] m_Emitters", 1);
    let f = judged(valve(), kv(&speck), vec![file("particles/speck.vpcf_c", res_kv(&[], &[(b"DATA", ring(1, "300", 6.0, 1.0, ""))]))]);
    assert!(hidden(&f).contains("of Valve's picture is left 124 units out"), "{f:?}");
}

#[test]
fn m174_reads_the_children_and_the_size_the_game_gives() {
    // Real case: Lash's ground-strike warning ring, whose radius the game sets on control point 1, replaced by an empty
    // root over a big effect that never reads it (a red-team pak on 6965): brighter and bigger, and no longer a warning
    let valve = || ring(52, &given(1), 10.0, 1.0, "");
    let root = kv(r#"{ _class = "CParticleSystemDefinition" m_nMaxParticles = 0 m_Children = [ { m_ChildRef = "particles/abilities/lash/lash_ground_strike_aoe_ring.vpcf" } ] }"#);
    let child = |size: &str| vec![file(CHILD, res_kv(&[], &[(b"DATA", ring(60, size, 40.0, 1.0, ""))]))];
    let m = hidden(&judged(valve(), root.clone(), child("400")));
    assert!(m.contains("on control point 1, and the replacement never reads it"), "{m}");
    // the same root over a child that follows the game's size is a restyle, though the root itself draws nothing
    let f = judged(valve(), root.clone(), child(&given(1)));
    assert!(of(&f, "M174").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
    // a child that is nowhere cannot be judged, and is not passed
    let f = judged(valve(), root, vec![]);
    assert!(of(&f, "M174").is_empty() && of(&f, "M144").iter().any(|x| x.message.ends_with("(M174)")), "{f:?}");
}

#[test]
fn m174_says_what_it_cannot_measure() {
    // a function this does not know that writes the radius: ours only is not judged, the same one in Valve's cancels out
    let odd = |v: Value| kv(&v.to_text().replacen("m_Operators = \n\t[", "m_Operators = [ { _class = \"C_OP_SomethingScalar\" m_nOutputField = 3 },", 1));
    let ours = odd(ring(50, "300", 10.0, 1.0, ""));
    assert!(ours.to_text().contains("SomethingScalar"));
    let f = judged(ring(50, "300", 10.0, 1.0, ""), ours.clone(), vec![]);
    let x = of(&f, "M144");
    assert!(x.len() == 1 && x[0].message.contains("how large it is (SomethingScalar)") && x[0].message.ends_with("(M174)"), "{f:?}");
    let f = judged(ours.clone(), ours, vec![]);
    assert!(of(&f, "M144").is_empty() && of(&f, "M174").is_empty(), "{f:?}");
    // a texture that does not decode decides what is seen
    let ours = kv(&ring(50, "300", 10.0, 1.0, "").to_text().replace("particle/ring.vtex", "particle/mine.vtex"));
    let f = judged(ring(50, "300", 10.0, 1.0, ""), ours, vec![file("materials/particle/mine.vtex_c", res(&[]))]);
    assert!(of(&f, "M144").iter().any(|x| x.message.contains("its picture (materials/particle/mine.vtex)")), "{f:?}");
}

#[test]
fn m174_an_effect_texture_that_shows_nothing() {
    let mut g = game();
    with(&mut g, &[TEX]);
    let drawn = crate::effectfiles::EffectFiles::from([(TEX.to_string(), crate::effectfiles::Drawn { picture: true, effects: vec![RING.into()], ..Default::default() })]);
    let fake = Fake { files: HashMap::from([(TEX.into(), colour_tex(&[[200, 200, 200, 255]]))]), drawn, ..Default::default() };
    let f = run_game(vec![file(TEX, colour_tex(&[[200, 200, 200, 0]]))], &g, &fake);
    assert!(of(&f, "M174").len() == 1 && f.iter().any(|x| x.message.contains("hardly shows")), "{f:?}");
    let f = run_game(vec![file(TEX, colour_tex(&[[0, 0, 0, 255]]))], &g, &fake);
    assert_eq!(of(&f, "M174").len(), 1, "a solid picture shows by its light: {f:?}");
    let f = run_game(vec![file(TEX, colour_tex(&[[200, 20, 20, 255]]))], &g, &fake);
    assert!(of(&f, "M174").is_empty(), "a recolour: {f:?}");
}

#[test]
fn m174_a_tree_that_never_ends_is_cut_and_not_judged() {
    // a system that is its own grandchild, and one with two children at each of forty levels: 2^40 systems if followed
    let node = |a: &str, b: &str| res_kv(&[], &[(b"DATA", kv(&format!(r#"{{ _class = "CParticleSystemDefinition" m_Children = [ {{ m_ChildRef = "{a}" }}, {{ m_ChildRef = "{b}" }} ] }}"#)))]);
    let files: Vec<ModFile> = (0..40).map(|i| file(&format!("particles/n{i}.vpcf_c"), node(&format!("particles/n{}.vpcf", i + 1), &format!("particles/n{}.vpcf", i + 1)))).collect();
    let root = kv(r#"{ _class = "CParticleSystemDefinition" m_Children = [ { m_ChildRef = "particles/n0.vpcf" } ] }"#);
    let f = judged(ring(50, "300", 10.0, 1.0, ""), root, files);
    assert!(of(&f, "M144").iter().any(|x| x.message.contains("levels of children")), "{f:?}");
    let own = kv(&format!(r#"{{ _class = "CParticleSystemDefinition" m_Children = [ {{ m_ChildRef = "{}" }} ] }}"#, RING.trim_end_matches("_c")));
    assert!(hidden(&judged(ring(50, "300", 10.0, 1.0, ""), own, vec![])).contains("draws nothing"));
}

fn mat_with(shader: &str, ints: &str) -> Vec<u8> {
    res_kv(&[], &[(b"DATA", kv(&format!("{{ m_shaderName = \"{shader}\" m_intParams = [ {ints} ] }}")))])
}

#[test]
fn m175_a_material_seen_through_walls() {
    const NODEPTH: &str = "materials/dev/spritecard_nonzbuffered.vmat_c";
    let on = r#"{ m_name = "F_DISABLE_DEPTHTEST" m_nValue = 1 }"#;
    let mut g = game();
    with(&mut g, &[MAT, NODEPTH]);
    let fake = Fake { files: HashMap::from([(MAT.into(), mat_with("spritecard.vfx", "")), (NODEPTH.into(), mat_with("spritecard.vfx", on))]), ..Default::default() };
    // Valve's hides behind a wall, ours does not
    let f = run_game(vec![file(MAT, mat_with("spritecard.vfx", on))], &g, &fake);
    assert!(of(&f, "M175").len() == 1 && f.iter().any(|x| x.message.contains("Valve's material at this path is not")), "{f:?}");
    // the feature is there and off; Valve's own draws over things too
    assert!(of(&run_game(vec![file(MAT, mat_with("spritecard.vfx", r#"{ m_name = "F_DISABLE_DEPTHTEST" m_nValue = 0 }"#))], &g, &fake), "M175").is_empty());
    assert!(of(&run_game(vec![file(NODEPTH, mat_with("spritecard.vfx", on))], &g, &fake), "M175").is_empty());
    // a material of the mod's own on its model
    let own = "models/mine/seen.vmat_c";
    let f = run_game(vec![file(MODEL, res(&["models/mine/seen.vmat"])), file(own, mat_with("solidcolor.vfx", r#"{ m_name = "F_IGNOREZ" m_nValue = 1 }"#))], &g, &fake);
    assert!(of(&f, "M175").len() == 1 && of(&f, "M175")[0].path.as_deref() == Some(own), "{f:?}");
    // no material shipped at all: the mod's model names one of Valve's that does it
    let f = run_game(vec![file(MODEL, res(&["materials/dev/spritecard_nonzbuffered.vmat"]))], &g, &fake);
    assert!(of(&f, "M175").len() == 1 && of(&f, "M175")[0].path.as_deref() == Some(MODEL), "{f:?}");
    // names the shader has no feature for, and a shader this does not know: not judged
    for (shader, ints) in [("pbr.vfx", r#"{ m_name = "F_DISABLE_DEPTH_TEST" m_nValue = 1 }"#), ("pbr.vfx", r#"{ m_name = "g_nIgnoreDepthTestGlowColor" m_nValue = 1 }"#), ("something_new.vfx", "")] {
        let f = run_game(vec![file(MODEL, res(&["models/mine/seen.vmat"])), file(own, mat_with(shader, ints))], &g, &fake);
        assert!(of(&f, "M175").is_empty() && of(&f, "M144").iter().any(|x| x.message.ends_with("(M175)")), "{shader}: {f:?}");
    }
    // an ordinary one is silent
    let f = run_game(vec![file(MODEL, res(&["models/mine/seen.vmat"])), file(own, mat_with("pbr.vfx", ""))], &g, &fake);
    assert!(of(&f, "M175").is_empty() && of(&f, "M144").iter().all(|x| !x.message.contains("M175")), "{f:?}");
}

#[test]
fn m176_an_effect_seen_through_walls() {
    let plain = || ring(50, "300", 10.0, 1.0, "");
    let over = |k: &str| kv(&plain().to_text().replacen("_class = \"C_OP_RenderSprites\"", &format!("_class = \"C_OP_RenderSprites\" {k} = true"), 1));
    for (ours, says) in [(over("m_bDisableZBuffering"), "m_bDisableZBuffering"), (over("m_bReverseZBuffering"), "m_bReverseZBuffering"), (ring(50, "300", 10.0, 1.0, "m_bScreenSpaceEffect = true"), "m_bScreenSpaceEffect")] {
        let f = judged(plain(), ours.clone(), vec![]);
        let x = of(&f, "M176");
        assert!(x.len() == 1 && x[0].message.contains(says), "{f:?}");
        // Valve's does it too
        assert!(of(&judged(ours.clone(), ours, vec![]), "M176").is_empty());
    }
    assert!(of(&judged(plain(), plain(), vec![]), "M176").is_empty());
    // a child of the mod's own: a finding, unless Valve's effect there already draws over what is in front of it
    let parent = |v: Value| kv(&v.to_text().replacen("m_Emitters", "m_Children = [ { m_ChildRef = \"particles/mine.vpcf\" } ] m_Emitters", 1));
    let mine = || vec![file("particles/mine.vpcf_c", res_kv(&[], &[(b"DATA", over("m_bDisableZBuffering"))]))];
    let f = judged(plain(), parent(plain()), mine());
    assert!(of(&f, "M176").len() == 1 && of(&f, "M176")[0].path.as_deref() == Some("particles/mine.vpcf_c"), "{f:?}");
    let f = judged(over("m_bDisableZBuffering"), parent(plain()), mine());
    assert!(of(&f, "M176").is_empty(), "{f:?}");
    // a depth bias past any of Valve's: not judged
    let f = judged(plain(), over("m_flDepthBias = 9000.0 m_bX"), vec![]);
    assert!(of(&f, "M144").iter().any(|x| x.message.contains("depth bias of 9000") && x.message.ends_with("(M176)")), "{f:?}");
}

#[test]
fn m177_and_m178_game_data_value_by_value() {
    const DATA: &str = "scripts/heroes.vdata_c";
    let data = |t: &str| res_kv(&[], &[(b"DATA", kv(t))]);
    let mut g = game();
    with(&mut g, &[DATA]);
    let fake = Fake { files: HashMap::from([(DATA.into(), data(r#"{ hero_lash = { m_strModel = "models/lash.vmdl" m_stats = { EMaxMoveSpeed = 7.5 EMaxHealth = 700 } } hero_haze = { m_n = 1 } }"#))]), ..Default::default() };
    // the same values, one written as a float: nothing changed
    let f = run_game(vec![file(DATA, data(r#"{ hero_lash = { m_strModel = "models/lash.vmdl" m_stats = { EMaxMoveSpeed = 7.5 EMaxHealth = 700.0 } } hero_haze = { m_n = 1 } }"#))], &g, &fake);
    assert!(of(&f, "M177").is_empty() && of(&f, "M178").is_empty() && of(&f, "M070")[0].message.contains("value for value"), "{f:?}");
    let f = run_game(vec![file(DATA, data(r#"{ hero_lash = { m_strModel = "models/mine.vmdl" m_stats = { EMaxMoveSpeed = 9.5 EMaxHealth = 700 } } hero_haze = { m_n = 1 } }"#))], &g, &fake);
    let (rules, art) = (of(&f, "M177"), of(&f, "M178"));
    assert!(rules.len() == 1 && rules[0].message.contains("1 value(s)") && rules[0].message.contains("hero_lash.m_stats.EMaxMoveSpeed: 7.5 in Valve's, 9.5 here"), "{f:?}");
    assert!(art.len() == 1 && art[0].message.contains("models/mine.vmdl"), "{f:?}");
    assert!(of(&f, "M070")[0].message.contains("2 value(s) that are not Valve's"), "{f:?}");
}

#[test]
fn m178_settings_that_are_not_rules_are_listed_and_not_judged() {
    let p = "postprocess/base.vpost_c";
    let data = |t: &str| res_kv(&[], &[(b"DATA", kv(t))]);
    let mut g = game();
    with(&mut g, &[p]);
    let fake = Fake { files: HashMap::from([(p.into(), data("{ m_flBloom = 1.0 }"))]), ..Default::default() };
    let f = run_game(vec![file(p, data("{ m_flBloom = 0.0 }"))], &g, &fake);
    assert!(of(&f, "M177").is_empty() && of(&f, "M178")[0].message.contains("m_flBloom: 1 in Valve's, 0 here"), "{f:?}");
}

#[test]
fn m180_a_sound_stack_of_valves_changed_dropped_or_taken() {
    let (here, core) = ("soundstacks/soundstack_citadel_seasonal_fireworks.vsndstck_c", "soundstacks/soundstacks_core.vsndstck_c");
    let data = |t: &str| res_kv(&[], &[(b"DATA", kv(t))]);
    let fire = r#"citadel_seasonal_fireworks = { operators = [ { name = "public" operator = "util_null" vol_db = "-9.0" }, { name = "out" operator = "sos_out" } ] }"#;
    let mut g = game();
    with(&mut g, &[here, core]);
    let fake = Fake { files: HashMap::from([(here.into(), data(&format!("{{ {fire} }}"))), (core.into(), data(r#"{ core_volume = { operators = [ ] } }"#))]), ..Default::default() };
    let on = |p: &str, t: &str| -> Vec<String> {
        let f = run_game(vec![file(p, data(t))], &g, &fake);
        assert!(of(&f, "M177").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
        of(&f, "M180").iter().map(|x| x.message.clone()).collect()
    };
    // Real case: a stack of the mod's own added to one of Valve's files, every one of Valve's left as it was
    let own = r#"mod_hum = { operators = [ { name = "public" vol_db = "-3.0" } ] }"#;
    assert!(on(here, &format!("{{ {fire} {own} }}")).is_empty());
    assert!(on("soundstacks/mine.vsndstck_c", &format!("{{ {own} }}")).is_empty());
    // a value of Valve's, a stack of Valve's gone, and the name of one Valve has in another file
    let m = on(here, &format!("{{ {} {own} }}", fire.replace("-9.0", "-60.0")));
    assert!(m.len() == 1 && m[0].contains("'citadel_seasonal_fireworks' is changed") && m[0].contains("operators[public].vol_db: \"-9.0\" in Valve's, \"-60.0\" here"), "{m:?}");
    let m = on(here, &format!("{{ {own} }}"));
    assert!(m.len() == 1 && m[0].contains("'citadel_seasonal_fireworks' is gone"), "{m:?}");
    for p in [here, "soundstacks/mine.vsndstck_c"] {
        let keep = if p == here { fire } else { "" };
        let m = on(p, &format!("{{ {keep} Core_Volume = {{ operators = [ ] }} }}"));
        assert!(m.len() == 1 && m[0].contains("has the name of one Valve defines in soundstacks/soundstacks_core.vsndstck_c"), "{m:?}");
    }
    // one that does not decode is said
    let f = run_game(vec![file(here, res(&[]))], &g, &fake);
    assert!(of(&f, "M144").iter().any(|x| x.message.ends_with("(M180)")), "{f:?}");
}

#[test]
fn m063_an_event_moved_to_another_stack_is_not_judged() {
    // every number of the event is Valve's, and a stack of the mod's own can still play it at nothing
    let base = "soundevents/base/example_base_events.vsndevts_c";
    let mut g = game();
    with(&mut g, &[EVTS, base]);
    let data = |t: &str| res_kv(&[], &[(b"DATA", kv(t))]);
    let fake = Fake {
        files: HashMap::from([(base.into(), data(r#"{ Base.Ability = { type = "citadel_ability" } }"#)), (EVTS.into(), data(r#"{ Lash.Cast = { base = "Base.Ability" volume = -3.0 } }"#))]),
        ..Default::default()
    };
    let on = |t: &str| -> Vec<String> { of(&run_game(vec![file(EVTS, data(t))], &g, &fake), "M144").iter().map(|x| x.message.clone()).collect() };
    let m = on(r#"{ Lash.Cast = { base = "Base.Ability" type = "mod_hum" volume = -3.0 } }"#);
    assert!(m.len() == 1 && m[0].contains("Lash.Cast through 'mod_hum', Valve's through 'citadel_ability'") && m[0].ends_with("(M063)"), "{m:?}");
    // through an event of the mod's own is the same thing
    let m = on(r#"{ Mine = { type = "mod_hum" } Lash.Cast = { base = "Mine" volume = -3.0 } }"#);
    assert!(m.len() == 1 && m[0].contains("'mod_hum'"), "{m:?}");
    // Valve's stack named outright, and events of the mod's own on a stack of its own
    assert!(on(r#"{ Mine = { type = "mod_hum" } Lash.Cast = { type = "citadel_ability" base = "Base.Ability" volume = -3.0 } }"#).is_empty());
}

#[test]
fn m179_settings_and_code_are_named() {
    let mut g = game();
    with(&mut g, &["cfg/video_defaults_0.txt"]);
    for (p, text, says) in [
        ("cfg/autoexec.cfg", "// mine\nr_shadows 0\nbind x \"say hi\"\n", "'bind x \"say hi\"'"),
        ("cfg/video_defaults_0.txt", "\"setting.r_bloom\" \"0\"", "in place of Valve's"),
        ("panorama/scripts/hud.js", "GameInterfaceAPI.ConsoleCommand('x')", "ConsoleCommand"),
        ("scripts/vscripts/cheat.lua", "print(1)", "a game script"),
        ("scripts/surfaceproperties_game.txt", "x", "a settings file"),
        ("shaders/vfx/pbr_pc_50_ps.vcs", "\0", "a compiled shader"),
    ] {
        let f = run(vec![file(p, text.as_bytes().to_vec())], Some(&g), None);
        let x = of(&f, "M179");
        assert!(x.len() == 1 && x[0].message.contains(says) && x[0].message.contains("not known"), "{p}: {f:?}");
    }
    let f = run(vec![file("cfg/server.cfg", b"sv_cheats 1".to_vec())], Some(&g), None);
    assert!(of(&f, "M179")[0].message.contains("runs it by itself"), "{f:?}");
    // a translation is text, not a setting; a compiled Panorama script is a note
    assert!(of(&run(vec![file("resource/localization/citadel_english.txt", b"x".to_vec())], Some(&g), None), "M179").is_empty());
    let f = run(vec![file("panorama/scripts/mine.vjs_c", res(&[]))], Some(&g), None);
    assert!(of(&f, "M179")[0].severity == Severity::Info, "{f:?}");
}

#[test]
fn m081_reads_the_colour_of_a_gradient() {
    // a colour by age keeps an unused black in m_LiteralColor: read as black until 6965, so a brighter one passed
    let p = "particles/weapon_fx/lash/lash_muzzle_flash_fiery.vpcf_c";
    let sprite = |c: &str| {
        kv(&format!(r#"{{ _class = "CParticleSystemDefinition" m_ConstantColor = [ 20, 20, 20, 255 ] m_Operators = [ {{ _class = "C_OP_ColorInterpolate" m_ColorFade = {{ m_nType = "PVEC_TYPE_FLOAT_INTERP_GRADIENT" m_LiteralColor = [ 0, 0, 0 ] m_Gradient = {{ m_Stops = [ {{ m_flPosition = 0.0 m_Color = [ {c} ] }} ] }} }} }} ] m_Renderers = [ {{ _class = "C_OP_RenderSprites" }} ] }}"#))
    };
    let mut g = game();
    with(&mut g, &[p]);
    let fake = Fake { files: HashMap::from([(p.into(), res_kv(&[], &[(b"DATA", sprite("60, 60, 60"))]))]), ..Default::default() };
    let f = run_game(vec![file(p, res_kv(&[], &[(b"DATA", sprite("255, 255, 255"))]))], &g, &fake);
    assert_eq!(of(&f, "M081").len(), 1, "{f:?}");
}

#[test]
fn m082_reads_the_plain_lights() {
    // C_OP_RenderStandardLight states its strength as m_flIntensity: not read until 6965, so any strength passed
    let light = |i: f64| kv(&format!(r#"{{ _class = "CParticleSystemDefinition" m_Renderers = [ {{ _class = "C_OP_RenderStandardLight" m_flIntensity = {i} m_vecColorScale = {{ m_nType = "PVEC_TYPE_LITERAL_COLOR" m_LiteralColor = [ 90, 200, 255 ] }} }} ] }}"#));
    let f = judged(light(3.0), light(30.0), vec![]);
    assert!(of(&f, "M082").iter().any(|x| x.message.contains("30 intensity, Valve's 3")), "{f:?}");
    assert!(of(&judged(light(3.0), light(3.0), vec![]), "M082").is_empty());
    // the same light by lumens is on another scale: not compared, and said
    let lumens = kv(r#"{ _class = "CParticleSystemDefinition" m_Renderers = [ { _class = "C_OP_RenderStandardLight" m_flBrightnessLumens = 9000 } ] }"#);
    assert!(of(&judged(light(3.0), lumens, vec![]), "M144").iter().any(|x| x.message.ends_with("(M082)")));
}

#[test]
fn m186_and_m187_catch_unoriented_extruded_tips_and_bad_sound_runtime_fields() {
    // M186: extruded free tip without m_NodeBases or m_ReverseOffsets
    let phys = |bases: &str, rev: &str, free: &str| {
        res_kv(&[], &[(b"PHYS", kv(&format!(r#"{{ m_pFeModel = {{ m_CtrlName = [ "root", "tip", "$cctip_0", "$cctip_1" ] m_nNodeCount = 4 m_nStaticNodes = 1 m_NodeBases = [ {bases} ] m_ReverseOffsets = [ {rev} ] m_FreeNodes = [ {free} ] }} }}"#)))])
    };
    let model = "models/heroes_wip/lash/lash.vmdl_c";
    let f = run(vec![file(model, phys("", "", "1, 2, 3"))], None, None);
    assert!(of(&f, "M186").iter().any(|x| x.message.contains("tip")), "{f:?}");
    assert!(of(&run(vec![file(model, phys("{ nNode = 1 }", "", "1, 2, 3"))], None, None), "M186").is_empty());
    assert!(of(&run(vec![file(model, phys("", "{ nBoneCtrl = 1 }", "1, 2, 3"))], None, None), "M186").is_empty());
    assert!(of(&run(vec![file(model, phys("", "", "2, 3"))], None, None), "M186").is_empty());

    // M187: opvar field 'none' in sound stacks and sync_bpm 0 in sound events
    let bad_stk = res_kv(&[], &[(b"DATA", kv(r#"{ my_stack = { ops = [ { name = "bad" operator = "opvar_get_float" input_field_name = "none" } { name = "ok" operator = "opvar_get_float" input_field_name = "real_field" } ] } }"#))]);
    let f = run(vec![file("soundstacks/soundstack_custom.vsndstck_c", bad_stk)], None, None);
    assert!(of(&f, "M187").len() == 1 && of(&f, "M187")[0].message.contains("input_field_name to 'none'"), "{f:?}");
    let bad_ev = res_kv(&[], &[(b"DATA", kv(r#"{ "Music.Bad" = { type = "citadel_music" sync_bpm = [ 0.0 ] } "Music.Ok" = { type = "citadel_music" sync_bpm = [ 120.0 ] } }"#))]);
    let f = run(vec![file("soundevents/music_custom.vsndevts_c", bad_ev)], None, None);
    assert!(of(&f, "M187").len() == 1 && of(&f, "M187")[0].message.contains("Music.Bad: sync_bpm is 0"), "{f:?}");
}
