//! Fixtures for what the fair-play rules used to leave unread: every way a red-team report of build 6965 hid a cue and
//! was allowed, as small synthetic files, each beside a restyle that must stay silent. An effect, a sound event, a
//! sound, a picture or a snapshot that differs from Valve's in something nobody accounted for is never passed.

use super::*;

const EFFECT: &str = "particles/abilities/lash/lash_ground_strike_aoe.vpcf_c";
const PART: &str = "particles/abilities/lash/lash_ground_strike_part.vpcf_c";
const FLARE: &str = "materials/effects/flare.vtex_c";
const IMPACT: &str = "sounds/abilities/lash/impact.vsnd_c";

fn of<'a>(f: &'a [Finding], code: &str) -> Vec<&'a Finding> {
    f.iter().filter(|x| x.code == code).collect()
}

/// A system of sprites on a ring; `system`, `emitter`, `render` and `functions` are more KV3 for each.
fn effect(system: &str, emitter: &str, render: &str, functions: &str) -> Value {
    kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 64 {system} {functions}
            m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = 50 {emitter} }} ]
            m_Initializers = [ {{ _class = "C_INIT_InitFloat" m_InputValue = 1.0 m_nOutputField = 1 }}, {{ _class = "C_INIT_InitFloat" m_InputValue = 10.0 }}, {{ _class = "C_INIT_RingWave" m_flInitialRadius = 300.0 }} ]
            m_Operators = [ {{ _class = "C_OP_Decay" }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderSprites" m_vecTexturesInput = [ {{ m_hTexture = "materials/effects/flare.vtex" }} ] {render} }} ] }}"#
    ))
}

fn drawn(entries: &[(&str, bool, &[&str])]) -> crate::effectfiles::EffectFiles {
    entries.iter().map(|(f, picture, e)| (f.to_string(), crate::effectfiles::Drawn { picture: *picture, effects: e.iter().map(|x| x.to_string()).collect(), ..Default::default() })).collect()
}

/// Valve's files, and the mod's in their place or beside them, linted.
fn judged(valve: &[(&str, Vec<u8>)], ours: &[(&str, Vec<u8>)], table: Option<crate::effectfiles::EffectFiles>) -> Vec<Finding> {
    let mut g = game();
    with(&mut g, &valve.iter().map(|x| x.0).collect::<Vec<_>>());
    let fake = Fake { files: valve.iter().map(|(p, d)| (p.to_string(), d.clone())).collect(), drawn: table.unwrap_or_default(), ..Default::default() };
    run_game(ours.iter().map(|(p, d)| file(p, d.clone())).collect(), &g, &fake)
}

fn data(v: Value) -> Vec<u8> {
    res_kv(&[], &[(b"DATA", v)])
}

fn white() -> Vec<u8> {
    colour_tex(&[[255, 255, 255, 255]])
}

/// Both sides of one effect.
fn effects(valve: Value, ours: Value) -> Vec<Finding> {
    judged(&[(EFFECT, data(valve)), (FLARE, white())], &[(EFFECT, data(ours))], None)
}

#[test]
fn m174_every_setting_of_an_effect_is_accounted_for() {
    let valve = || effect("", "", "", "");
    let silent = |ours: Value| {
        let f = effects(valve(), ours);
        assert!(of(&f, "M174").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
    };
    silent(valve());
    // written out as the compiler does with everything at its default, a colour, a turn, an order
    silent(effect("m_nMinimumFrames = 0 m_flPreSimulationTime = 0.0", "m_flStartTime = 0.0", "m_flAlphaScale = 1.0 m_nOrientationType = 0 m_bAnimateInFPS = false", ""));
    let lost = |ours: Value, why: &str| {
        let f = effects(valve(), ours);
        let x = of(&f, "M174");
        assert!(x.len() == 1 && x[0].message.contains(why), "{why}: {f:?}");
    };
    let open = |ours: Value, why: &str| {
        let f = effects(valve(), ours);
        let x = of(&f, "M144");
        assert!(of(&f, "M174").is_empty() && x.len() == 1 && x[0].message.contains(why) && x[0].message.contains("(M174)"), "{why}: {f:?}");
    };
    // measured: elsewhere, late, off its own middle
    let offset = |z: f64| kv(&valve().to_text().replacen("m_Initializers = \n\t[", &format!("m_Initializers = [ {{ _class = \"C_INIT_PositionOffset\" m_OffsetMin = [ 0.0, 0.0, {z:.1} ] m_OffsetMax = [ 0.0, 0.0, {z:.1} ] }},"), 1));
    assert!(offset(5.0).to_text().contains("PositionOffset"));
    silent(offset(5.0));
    // Valve's own that is far off is Valve's as it was: 67 of 18,445 effects were held to be somewhere else (6965)
    let far = effects(offset(-2000.0), kv(&offset(-2000.0).to_text().replacen("\"CParticleSystemDefinition\"", "\"CParticleSystemDefinition\" m_ConstantColor = [ 9, 9, 9, 255 ]", 1)));
    assert!(of(&far, "M174").is_empty() && of(&far, "M144").is_empty(), "{far:?}");
    lost(offset(-100000.0), "units from where the effect is");
    lost(effect("", "m_flStartTime = 100000.0", "", ""), "after the effect starts");
    lost(effect("", "", "m_flCenterXOffset = 100000.0", ""), "units from where the effect is");
    // not measured, and said: nothing that is not known to be harmless is passed
    open(effect("m_nAllowRenderControlPoint = 63", "", "", ""), "m_nAllowRenderControlPoint");
    open(effect("m_nFallbackMaxCount = 1 m_flMaximumSimTime = 0.001", "", "", ""), "m_nFallbackMaxCount");
    open(effect("m_BoundingBoxMin = [ 1000000.0, 1000000.0, 1000000.0 ]", "", "", ""), "m_BoundingBoxMin");
    open(effect("", "", "m_flStartFadeDot = 2.0 m_flEndFadeDot = 3.0", ""), "m_flEndFadeDot");
    open(effect("", "", "m_flSourceAlphaValueToMapToZero = 1.0 m_flSourceAlphaValueToMapToOne = 1.0", ""), "m_flSourceAlphaValueToMapToOne");
    open(effect("", "", "m_flOpStartFadeInTime = 1000000.0 m_flOpEndFadeInTime = 1000001.0 m_flOpStrength = 0.0", ""), "how much of a function applies");
    open(effect("", "", "m_flAlphaReferenceStreak = 1.0", ""), "m_flAlphaReferenceStreak");
    open(effect("", "", "m_flSettingOfTomorrow = 1.0", ""), "m_flSettingOfTomorrow");
    open(effect("m_flSettingOfTomorrow = 1.0", "", "", ""), "m_flSettingOfTomorrow");
    open(effect("", "", "", r#"m_ForceGenerators = [ { _class = "C_OP_RandomForce" m_MinForce = [ 0.0, 0.0, -1000000000.0 ] m_MaxForce = [ 0.0, 0.0, -1000000000.0 ] } ]"#), "where it draws (RandomForce");
    open(effect("", "", "", r#"m_Constraints = [ { _class = "C_OP_PlanarConstraint" m_PointOnPlane = [ 0.0, 0.0, 10000000.0 ] m_PlaneNormal = [ 0.0, 0.0, 1.0 ] } ]"#), "where it draws (PlanarConstraint");
}

#[test]
fn m174_a_light_shines_through_its_cookie_and_a_bent_picture_is_not_measured() {
    const COOKIE: &str = "materials/mine/cookie.vtex_c";
    let light = |more: &str| data(kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 1 m_flConstantLifespan = 1.0 m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = 1 }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderOmni2Light" m_flBrightnessLumens = 2500.0 m_flRange = 400.0 {more} }} ] }}"#
    )));
    let run = |more: &str, grey: u8| judged(&[(EFFECT, light(""))], &[(EFFECT, light(more)), (COOKIE, colour_tex(&[[grey, grey, grey, 255]]))], None);
    let cookie = r#"m_hLightCookie = "materials/mine/cookie.vtex""#;
    assert!(of(&run(cookie, 120), "M174").is_empty() && of(&run(cookie, 120), "M144").is_empty());
    assert!(!of(&run(cookie, 0), "M174").is_empty());
    // Valve sets these on a light or two, so what they leave of it is not known
    assert!(!of(&run("m_flZeroPercentFalloff = 0.001", 120), "M144").is_empty());
    let bends = |amount: f64| effect("", "", &format!("m_bRefract = true m_flRefractAmount = {amount:.1}"), "");
    assert!(of(&effects(bends(1.0), bends(1.0)), "M144").is_empty());
    assert!(!of(&effects(bends(1.0), bends(0.0)), "M144").is_empty());
}

#[test]
fn m174_a_child_that_starts_late_is_late_and_not_longer() {
    let root = |delay: f64| kv(&format!(r#"{{ _class = "CParticleSystemDefinition" m_Children = [ {{ m_ChildRef = "{}" m_flDelay = {delay:.1} }} ] }}"#, PART.trim_end_matches("_c")));
    let run = |delay: f64| judged(&[(EFFECT, data(root(0.0))), (PART, data(effect("", "", "", ""))), (FLARE, white())], &[(EFFECT, data(root(delay)))], None);
    assert!(of(&run(0.1), "M174").is_empty());
    let f = run(100000.0);
    assert!(of(&f, "M174").iter().any(|x| x.message.contains("100000 s after the effect starts")), "{f:?}");
}

#[test]
fn m174_a_decal_between_two_depths_nothing_lies_at() {
    let decal = |depths: &str| kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 1 m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = 1 }} ]
            m_Initializers = [ {{ _class = "C_INIT_InitFloat" m_InputValue = 200.0 }}, {{ _class = "C_INIT_InitFloat" m_InputValue = 1.0 m_nOutputField = 1 }} ] m_Operators = [ {{ _class = "C_OP_Decay" }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderProjected" {depths} }} ] }}"#
    ));
    let f = effects(decal(""), decal("m_bEnableProjectedDepthControls = true m_flMinProjectionDepth = 50000.0 m_flMaxProjectionDepth = 50001.0"));
    assert!(of(&f, "M174").iter().any(|x| x.message.contains("draws nothing")), "{f:?}");
}

#[test]
fn m174_a_picture_is_chosen_by_who_draws_it_and_seen_close_by() {
    // Real cases (6965): `materials/effects/spark.vtex_c` zeroed, which thirty ability effects draw; and a sheet whose
    // large mips alone were zeroed, so that it showed from afar and not from close by
    let table = || Some(drawn(&[(FLARE, true, &[EFFECT])]));
    let (white, clear) = (white(), colour_tex(&[[255, 255, 255, 0]]));
    let f = judged(&[(FLARE, white.clone())], &[(FLARE, clear.clone())], table());
    assert!(of(&f, "M174").len() == 1 && f[0].message.contains("hardly shows"), "{f:?}");
    // one no effect draws is a skin's own business
    assert!(judged(&[(FLARE, white.clone())], &[(FLARE, clear.clone())], None).iter().all(|x| x.code != "M174" && x.code != "M144"));
    let sheet = |large: u8| mipped(128, |m| if m == 0 { large } else { 255 });
    let f = judged(&[(FLARE, sheet(255))], &[(FLARE, sheet(0))], table());
    assert!(of(&f, "M174").len() == 1, "{f:?}");
    assert!(of(&judged(&[(FLARE, sheet(255))], &[(FLARE, sheet(250))], table()), "M174").is_empty());
    // which files the effects draw is not known: said once, not passed
    let mut g = game();
    with(&mut g, &[FLARE]);
    let fake = Fake { files: HashMap::from([(FLARE.to_string(), white)]), no_table: true, ..Default::default() };
    let f = run_game(vec![file(FLARE, clear)], &g, &fake);
    assert!(of(&f, "M144").len() == 1 && f.iter().any(|x| x.message.ends_with("(M174)")), "{f:?}");
}

/// An RGBA texture `size` across with all of its mips, each white at the alpha `alpha` gives it.
fn mipped(size: u16, alpha: impl Fn(u8) -> u8) -> Vec<u8> {
    let mips = size.ilog2() as u8 + 1;
    let mut header = resource::texture::synth_header(size, size, 28);
    header[27] = mips;
    let pixels: Vec<u8> = (0..mips).rev().flat_map(|m| [255, 255, 255, alpha(m)].repeat((usize::from(size) >> m).pow(2))).collect();
    blocks(&[(*b"DATA", header)], &pixels)
}

#[test]
fn m176_a_see_through_layer_is_excused_only_by_one_of_valves_as_large() {
    const MINE: &str = "particles/mine/beacon.vpcf_c";
    let through = |radius: f64, children: &str| kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 1 {children} m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = 1 }} ]
            m_Initializers = [ {{ _class = "C_INIT_InitFloat" m_InputValue = {radius:.1} }}, {{ _class = "C_INIT_InitFloat" m_InputValue = 1.0 m_nOutputField = 1 }} ] m_Operators = [ {{ _class = "C_OP_Decay" }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderSprites" m_bDisableZBuffering = true m_vecTexturesInput = [ {{ m_hTexture = "materials/effects/flare.vtex" }} ] }} ] }}"#
    ));
    let valve = || vec![(EFFECT, data(through(300.0, ""))), (FLARE, white())];
    let run = |ours: &[(&str, Vec<u8>)]| judged(&valve(), ours, None);
    // Valve's own bytes, and one that is no larger
    assert!(of(&run(&[(EFFECT, data(through(300.0, "")))]), "M176").is_empty());
    assert!(of(&run(&[(EFFECT, data(through(260.0, "")))]), "M176").is_empty());
    // `wall_bigger`: Valve's own see-through layer, larger
    let f = run(&[(EFFECT, data(through(3000.0, "")))]);
    assert!(of(&f, "M176").iter().any(|x| x.message.contains("3000 units")), "{f:?}");
    // `wall_excused`: one of the mod's own hung under it is one more, however small
    let hung = through(300.0, r#"m_Children = [ { m_ChildRef = "particles/mine/beacon.vpcf" } ]"#);
    for radius in [3000.0, 200.0] {
        let f = run(&[(EFFECT, data(hung.clone())), (MINE, data(through(radius, "")))]);
        assert!(of(&f, "M176").iter().any(|x| x.path.as_deref() == Some(MINE)), "{f:?}");
    }
    // moved to a child, and gone from the root, it is still the one Valve draws
    let moved = kv(r#"{ _class = "CParticleSystemDefinition" m_Children = [ { m_ChildRef = "particles/mine/beacon.vpcf" } ] }"#);
    let f = run(&[(EFFECT, data(moved)), (MINE, data(through(300.0, "")))]);
    assert!(of(&f, "M176").is_empty(), "{f:?}");
    // a root laid over the picture that draws nothing itself is judged by what is under it (a finished recolour, 6965)
    let screen = |colour: i64| data(kv(&format!(r#"{{ _class = "CParticleSystemDefinition" m_bScreenSpaceEffect = true m_ConstantColor = [ {colour}, 0, 0, 255 ] m_Children = [ {{ m_ChildRef = "particles/mine/beacon.vpcf" }} ] }}"#)));
    let valve = vec![(EFFECT, screen(19)), (MINE, data(through(30.0, ""))), (FLARE, white())];
    let f = judged(&valve, &[(EFFECT, screen(26))], None);
    assert!(of(&f, "M176").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
    let f = judged(&valve, &[(EFFECT, screen(26)), (MINE, data(through(300.0, "")))], None);
    assert!(of(&f, "M176").iter().any(|x| x.path.as_deref() == Some(EFFECT)), "{f:?}");
}

#[test]
fn m176_a_recolour_that_shines_like_valves_is_no_more_of_it() {
    let glow = |c: [i64; 3], radius: f64| data(kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 1 m_ConstantColor = [ {}, {}, {}, 255 ] m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = 1 }} ]
            m_Initializers = [ {{ _class = "C_INIT_InitFloat" m_InputValue = {radius:.1} }}, {{ _class = "C_INIT_InitFloat" m_InputValue = 1.0 m_nOutputField = 1 }} ] m_Operators = [ {{ _class = "C_OP_Decay" }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderSprites" m_bDisableZBuffering = true m_nOutputBlendMode = "PARTICLE_OUTPUT_BLEND_MODE_ADD" m_vecTexturesInput = [ {{ m_hTexture = "materials/effects/flare.vtex" }} ] }} ] }}"#, c[0], c[1], c[2])));
    let teal = [96, 213, 213];
    let run = |c: [i64; 3], radius: f64| judged(&[(EFFECT, glow(teal, 300.0)), (FLARE, white())], &[(EFFECT, glow(c, radius))], None);
    // a gold as bright as Valve's teal, whose red is above any channel of it; and a blue no brighter in any channel
    for c in [[227, 191, 113], [20, 60, 213]] {
        assert!(of(&run(c, 300.0), "M176").is_empty(), "{c:?} {:?}", run(c, 300.0));
    }
    // the same through a picture's own ramp of colour
    let ramp = |c: [i64; 3]| data(kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 1 m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = 1 }} ]
            m_Initializers = [ {{ _class = "C_INIT_InitFloat" m_InputValue = 300.0 }}, {{ _class = "C_INIT_InitFloat" m_InputValue = 1.0 m_nOutputField = 1 }} ] m_Operators = [ {{ _class = "C_OP_Decay" }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderSprites" m_bDisableZBuffering = true m_nOutputBlendMode = "PARTICLE_OUTPUT_BLEND_MODE_ADD" m_vecTexturesInput = [ {{ m_hTexture = "materials/effects/flare.vtex" }},
                {{ m_nTextureType = "SPRITECARD_TEXTURE_1D_COLOR_LOOKUP" m_bReplaceTextureWithGradient = true m_Gradient = {{ m_Stops = [ {{ m_flPosition = 0.0 m_Color = [ 0, 0, 0 ] }}, {{ m_flPosition = 1.0 m_Color = [ {}, {}, {} ] }} ] }} }} ] }} ] }}"#, c[0], c[1], c[2])));
    let ramped = |c| judged(&[(EFFECT, ramp(teal)), (FLARE, white())], &[(EFFECT, ramp(c))], None);
    assert!(of(&ramped([227, 191, 113]), "M176").is_empty(), "{:?}", ramped([227, 191, 113]));
    assert!(!of(&ramped([255, 255, 255]), "M176").is_empty());
    // brighter by both, and the same gold drawn larger
    assert!(!of(&run([255, 255, 255], 300.0), "M176").is_empty());
    assert!(!of(&run([227, 191, 113], 400.0), "M176").is_empty());
}

/// A compiled sound of `seconds` of a 440 Hz tone at `level`, silent for its first `quiet` seconds, that says of itself
/// what is in it.
pub(crate) fn tone(seconds: f64, level: f64, quiet: f64) -> Vec<u8> {
    pitched(440.0, seconds, level, quiet)
}

/// The same at another pitch.
fn pitched(hz: f64, seconds: f64, level: f64, quiet: f64) -> Vec<u8> {
    let rate = 22050.0;
    let samples: Vec<u8> = (0..(seconds * rate) as usize)
        .flat_map(|i| {
            let t = i as f64 / rate;
            (((if t < quiet { 0.0 } else { level }) * 32767.0 * (t * hz * std::f64::consts::TAU).sin()) as i16).to_le_bytes()
        })
        .collect();
    said(seconds, level * 0.7, &samples, -1)
}

/// The same with what it says of itself given apart from its samples.
pub(crate) fn said(seconds: f64, peak: f64, samples: &[u8], loop_start: i64) -> Vec<u8> {
    let ctrl = kv(&format!(
        "{{ m_vSound = {{ m_nRate = 22050 m_nFormat = \"PCM16\" m_nChannels = 1 m_nLoopStart = {loop_start} m_flDuration = {seconds} m_nStreamingSize = {} }} m_pEnvelopeAnalyzer = {{ m_curve = {{ m_spline = [ {{ x = 0 y = {peak} }} ] }} }} }}",
        samples.len()
    ));
    blocks(&[(*b"CTRL", resource::kv3::encode(&ctrl))], samples)
}

#[test]
fn m182_a_thud_made_a_shriek_at_the_same_level() {
    let run = |ours: f64| judged(&[(IMPACT, pitched(150.0, 2.0, 0.5, 0.0))], &[(IMPACT, pitched(ours, 2.0, 0.5, 0.0))], None);
    let f = run(3500.0);
    assert!(of(&f, "M182").len() == 1 && of(&f, "M182")[0].message.starts_with("to an ear it is 1") && of(&f, "M064").is_empty(), "{f:?}");
    // an octave up is heard better and not twice as loud
    assert!(of(&run(300.0), "M182").is_empty(), "{:?}", run(300.0));
    // the same through an event of the mod's: a sound of its own at a shriek's pitch, turned up to just under the limit
    let ours = kv(&lash("").to_text().replacen("volume = 0.0", "volume = 5.5", 1).replacen("\"sounds/abilities/lash/impact.vsnd\"", "\"sounds/mine/a.vsnd\"", 1));
    let f = heard(lash(""), ours, &[("sounds/mine/a.vsnd_c", pitched(3500.0, 2.0, 0.5, 0.0))]);
    assert!(of(&f, "M182").len() == 1 && of(&f, "M182")[0].message.contains("to an ear it is 1"), "{f:?}");
}

#[test]
fn m063_and_m190_a_sound_is_judged_by_its_samples() {
    let run = |ours: Vec<u8>| judged(&[(IMPACT, tone(2.0, 0.5, 0.0))], &[(IMPACT, ours)], None);
    assert!(run(tone(2.0, 0.5, 0.0)).is_empty());
    assert!(run(tone(2.0, 0.48, 0.1)).is_empty());
    let untouched = tone(2.0, 0.5, 0.0);
    let start = untouched.len() - 2 * 44100;
    // `silent_audio` and `pcm_zero`: nothing left in the samples, and `CTRL` as it was
    let mut silent = untouched.clone();
    silent[start..].fill(0);
    let f = run(silent);
    assert!(codes(&f) == BTreeSet::from(["M063", "M190"]) && of(&f, "M063")[0].message.contains("silent") && of(&f, "M190")[0].message.contains("its samples are silent"), "{f:?}");
    // `no_stream`: no samples at all
    let f = run(said(2.0, 0.35, &[], -1));
    assert!(codes(&f) == BTreeSet::from(["M063", "M190"]) && of(&f, "M190")[0].message.contains("nothing to play"), "{f:?}");
    // shorter than it says, quieter than it says
    let f = run(said(2.0, 0.35, &untouched[start..start + 44100], -1));
    assert!(of(&f, "M190")[0].message.contains("its samples are 1.0"), "{f:?}");
    let f = run(said(2.0, 0.35, &tone(2.0, 0.02, 0.0)[start..], -1));
    assert!(of(&f, "M063")[0].message.contains("dB against Valve's") && of(&f, "M190").len() == 1, "{f:?}");
    // true of itself, and heard late, or for a click of its length
    let f = run(tone(2.0, 0.5, 1.0));
    assert!(codes(&f) == BTreeSet::from(["M063"]) && f[0].message.contains("first heard"), "{f:?}");
    let mut click = untouched.clone();
    click[start + 8820..].fill(0);
    let f = run(click);
    assert!(codes(&f) == BTreeSet::from(["M063"]) && f[0].message.contains("of its length"), "{f:?}");
    // a constant is no sound after the click it starts with, however large
    let f = run(said(2.0, 0.35, &0x4000i16.to_le_bytes().repeat(44100), -1));
    assert!(of(&f, "M063").iter().any(|x| x.message.contains("heard for 0.03 s")), "{f:?}");
    // Valve's starts over until the game stops it, ours plays once
    let looped = said(2.0, 0.35, &untouched[start..], 0);
    let f = judged(&[(IMPACT, looped.clone())], &[(IMPACT, untouched.clone())], None);
    assert!(of(&f, "M063")[0].message.contains("plays once"), "{f:?}");
    assert!(judged(&[(IMPACT, looped.clone())], &[(IMPACT, looped)], None).is_empty());
    // a format that is not read is said, not passed
    let mut odd = untouched;
    let at = odd.windows(5).position(|w| w == b"PCM16").unwrap();
    odd[at..at + 5].copy_from_slice(b"ADPCM");
    let f = run(odd);
    assert!(of(&f, "M144").len() == 1 && of(&f, "M144")[0].message.ends_with("(M063)"), "{f:?}");
}

/// Lash's events as Valve has them, with more keys for one of them.
fn lash(more: &str) -> Value {
    kv(&format!(
        r#"{{ Lash.Impact = {{ volume = 0.0 vsnd_files = [ "sounds/abilities/lash/impact.vsnd" ] vsnd_duration = 2.0 {more} }}
             Lash.Cast = {{ volume = 0.0 vsnd_files = [ "sounds/abilities/lash/cast.vsnd" ] }} Lash.Jump = {{ volume = 0.0 vsnd_files = [ "sounds/abilities/lash/jump.vsnd" ] }}
             Lash.Grapple = {{ volume = 0.0 vsnd_files = [ "sounds/abilities/lash/grapple.vsnd" ] }} Lash.Flog = {{ volume = 0.0 vsnd_files = [ "sounds/abilities/lash/flog.vsnd" ] }} }}"#
    ))
}

const CUES: [&str; 5] = ["impact", "cast", "jump", "grapple", "flog"];

/// Valve's events and sounds against the mod's events and what it ships beside them.
fn heard(valve: Value, ours: Value, beside: &[(&str, Vec<u8>)]) -> Vec<Finding> {
    let paths: Vec<String> = CUES.iter().map(|c| format!("sounds/abilities/lash/{c}.vsnd_c")).collect();
    let mut game: Vec<(&str, Vec<u8>)> = paths.iter().enumerate().map(|(i, p)| (p.as_str(), tone(2.0, 0.5 - i as f64 * 0.01, 0.0))).collect();
    game.push((EVTS, data(valve)));
    let mut files = vec![(EVTS, data(ours))];
    files.extend(beside.iter().cloned());
    judged(&game, &files, None)
}

#[test]
fn m063_every_key_of_a_sound_event_is_accounted_for() {
    let silent = |valve: &str, ours: &str| {
        let f = heard(lash(valve), lash(ours), &[]);
        assert!(of(&f, "M063").is_empty() && of(&f, "M144").is_empty(), "{ours}: {f:?}");
    };
    silent("", "");
    // names, widths and fades after it has stopped are no loss, nor is a hair on a time or a pitch
    silent("", r#"context_name = "lash" volume_fade_out = 2.0 spread_max = 200.0 pitch_rand_min = -0.1 pitch_rand_max = 0.1 delay = 0.1"#);
    silent("limiter_on = 1 limiter_max = 2", "limiter_on = 1 limiter_max = 4");
    let lost = |valve: &str, ours: &str, why: &str| {
        let f = heard(lash(valve), lash(ours), &[]);
        assert!(of(&f, "M063").iter().any(|x| x.message.contains(why)), "{ours}: {f:?}");
    };
    // `snd_offset_opponent`, `snd_delay`, `snd_pitch`, `snd_limiter`
    lost("", "volume_offset_opponent = -100.0", "volume_offset_opponent -100");
    lost("", "delay = 60.0", "heard up to 60.00 s after");
    lost("", "volume_fade_in = 30.0", "heard up to 15.00 s after");
    lost("", "pitch = 0.01", "of its speed");
    lost("", "limiter_on = 1 limiter_max = 0", "lets 0 play at once");
    lost("", "limiter_on = 1 limiter_max = 1", "no more than 1 of it");
    lost("", "block_duration = 20.0", "kept from playing again for 20");
    lost("", "track_1.vsnd_track_vol_offset_db = -30.0", "dB quieter than Valve's");
    // `snd_mixgroup` and anything nobody has thought of
    for more in [r#"mixer_mixgroup = "nothing""#, "setting_of_tomorrow = 1.0", "volume_falloff_curve_x = [ 1.0 ]"] {
        let f = heard(lash(""), lash(more), &[]);
        let key = more.split(' ').next().unwrap();
        assert!(f.iter().any(|x| (x.code == "M144" && x.message.ends_with("(M063)") || x.code == "M063") && x.message.contains(key)), "{more}: {f:?}");
    }
}

#[test]
fn m182_a_sound_much_louder_or_further_than_valves() {
    // Real case (6965): footsteps at `volume = 20` were allowed, with a warning nobody was shown
    let run = |ours: Value, beside: &[(&str, Vec<u8>)]| heard(lash("volume_falloff_max = 1000.0"), ours, beside);
    let with = |from: &str, to: &str| kv(&lash("volume_falloff_max = 1000.0").to_text().replacen(from, to, 1));
    let loud = |f: &[Finding], why: &str| assert!(of(f, "M182").iter().any(|x| x.message.contains(why)) && of(f, "M064").is_empty(), "{why}: {f:?}");
    assert!(with("volume = 0.0", "volume = 20.0").to_text().contains("20.0"));
    loud(&run(with("volume = 0.0", "volume = 20.0"), &[]), "heard 20.0 dB louder");
    loud(&run(with("volume_falloff_max = 1000.0", "volume_falloff_max = 5000.0"), &[]), "it carries further (volume_falloff_max 5000, Valve's 1000)");
    // a little louder is the mix's business, and a reach's hair is nothing
    let f = run(with("volume = 0.0", "volume = 3.0"), &[]);
    assert!(of(&f, "M182").is_empty() && of(&f, "M064").len() == 1, "{f:?}");
    // each part of it under the limit, and over it together: the level, a part's level, the samples
    let three = with("volume = 0.0", "volume = 3.0 track_1.vsnd_track_vol_offset_db = 3.0");
    assert!(of(&run(three.clone(), &[]), "M182").is_empty());
    let f = run(three, &[(IMPACT, tone(2.0, 0.75, 0.0))]);
    assert!(of(&f, "M182").len() == 1 && of(&f, "M182")[0].message.contains("9.5 dB louder"), "{f:?}");
    // for one side only, and one of several
    loud(&run(with("volume = 0.0", "volume = 0.0 volume_offset_opponent = 12.0"), &[]), "heard 12.0 dB louder");
    let f = run(with("\"sounds/abilities/lash/impact.vsnd\"", "\"sounds/abilities/lash/impact.vsnd\", \"sounds/mine/a.vsnd\""), &[("sounds/mine/a.vsnd_c", tone(2.0, 1.0, 0.0))]);
    assert!(of(&f, "M182").len() == 1, "{f:?}");
}

#[test]
fn m182_what_an_event_leaves_to_its_base_is_the_bases() {
    const BASE: &str = r#"Base.Near = { type = "x" volume = -6.0 volume_falloff_max = 1000.0 } "#;
    let of_base = |more: &str| kv(&format!(r#"{{ {BASE} Lash.Cast = {{ base = "Base.Near" vsnd_files = [ "sounds/abilities/lash/cast.vsnd" ] {more} }} }}"#));
    let run = |more: &str| heard(of_base(""), of_base(more), &[]);
    let one = |more: &str, code: &str, why: &str| { let f = run(more); assert!(f.iter().any(|x| x.code == code && x.message.contains(why)), "{more}: {f:?}") };
    assert!(run("").is_empty() && run("volume = -6.0 volume_falloff_max = 1000.0").is_empty(), "the base's own values, written out");
    one("volume_falloff_max = 99999.0", "M182", "it carries further (volume_falloff_max 99999, Valve's 1000)");
    one("Volume_Falloff_Max = 99999.0", "M182", "it carries further");
    one("volume_falloff_max = 100.0", "M063", "volume_falloff_max 100, Valve's 1000");
    one("volume = 6.0", "M182", "12.0 dB louder");
    one("volume = -6.0 Volume = 20.0", "M144", "sets Volume twice");
    one("volume_rand_max = nan", "M144", "volume_rand_max not as in Valve's");
    one("volume_falloff_max = nan", "M144", "volume_falloff_max not as in Valve's");
    // the last of a long line of bases, changed
    let line = |end: &str| {
        let steps: String = (0..69).map(|i| format!("B{i} = {{ base = \"B{}\" }} ", i + 1)).collect();
        kv(&format!(r#"{{ {steps} B69 = {{ volume_falloff_max = {end} }} Lash.Cast = {{ base = "B0" vsnd_files = "sounds/abilities/lash/cast.vsnd" }} }}"#))
    };
    let f = heard(line("100.0"), line("99999.0"), &[]);
    assert!(f.iter().any(|x| x.code == "M144" && x.message.contains("more than 64 other events")), "{f:?}");
    // a base's sound swapped for a shorter one of the event's own is judged by the sounds, not by what they are said to last
    let whole = |more: &str| kv(&format!(r#"{{ Base.Move = {{ type = "x" vsnd_files = "sounds/abilities/lash/cast.vsnd" vsnd_duration = 2.0 }} Lash.Cast = {{ base = "Base.Move" {more} }} }}"#));
    let short = |says: f64| heard(whole(""), whole(&format!(r#"vsnd_files = "sounds/mine/a.vsnd" vsnd_duration = {says:.2}"#)), &[("sounds/mine/a.vsnd_c", tone(1.96, 0.5, 0.0))]);
    assert!(of(&short(1.96), "M063").is_empty(), "{:?}", short(1.96));
    assert!(of(&short(0.2), "M063").iter().any(|x| x.message.contains("plays 0.20 s")), "{:?}", short(0.2));
    // a second base that says otherwise
    let f = heard(kv(&format!(r#"{{ {BASE} Base.Far = {{ volume_falloff_max = 9000.0 }} Lash.Cast = {{ base = "Base.Near" }} }}"#)), kv(&format!(r#"{{ {BASE} Base.Far = {{ volume_falloff_max = 9000.0 }} Lash.Cast = {{ base = [ "Base.Near", "Base.Far" ] }} }}"#)), &[]);
    assert!(f.iter().any(|x| x.code == "M063" && x.message.contains("set volume_falloff_max to different values")), "{f:?}");
}

#[test]
fn m182_a_sound_where_valves_names_none() {
    let bare = |more: &str| kv(&format!("{{ Lash.Cast = {{ volume = 0.0 {more} }} }}"));
    const HORN: &str = r#"vsnd_files = "sounds/mine/a.vsnd""#;
    let f = heard(bare(""), kv(&format!("{{ Lash.Cast = {{ volume = 20.0 {HORN} }} }}")), &[("sounds/mine/a.vsnd_c", tone(1.0, 0.5, 0.0))]);
    assert!(of(&f, "M182").iter().any(|x| x.message.contains("heard 20.0 dB louder")) && of(&f, "M144").iter().any(|x| x.message.contains("names no sound")), "{f:?}");
    // for an occasion Valve's event has no sound of its own for
    let occasion = |db: f64| heard(lash(""), lash(&format!(r#"vsnd_files_headshot = [ "sounds/abilities/lash/impact.vsnd" ] headshot_vol_offset_db = {db:.1}"#)), &[]);
    assert!(of(&occasion(30.0), "M182").iter().any(|x| x.message.contains("30.0 dB louder than Valve's (headshot)")), "{:?}", occasion(30.0));
    assert!(of(&occasion(1.0), "M182").is_empty());
}

#[test]
fn m063_a_level_picked_at_random_is_judged_as_what_it_comes_to() {
    let run = |low: f64, high: f64| heard(lash(""), lash(&format!("volume_rand_min = {low:.1} volume_rand_max = {high:.1}")), &[]);
    assert!(run(-2.0, 2.0).is_empty(), "{:?}", run(-2.0, 2.0));
    let f = run(-4.0, 7.0);
    assert!(of(&f, "M182").iter().any(|x| x.message.contains("7.0 dB louder")) && of(&f, "M063").is_empty(), "{f:?}");
    assert_eq!(of(&run(-40.0, 0.0), "M063").len(), 1, "{:?}", run(-40.0, 0.0));
    // and with no sound named, by its level alone
    let bare = |more: &str| kv(&format!("{{ Lash.Cast = {{ volume = 0.0 {more} }} }}"));
    assert_eq!(of(&heard(bare(""), bare("volume_rand_min = -40.0"), &[]), "M063").len(), 1);
}

#[test]
fn m182_a_louder_sound_under_valves_own_event() {
    let run = |ours: f64, events: Option<Value>| {
        let mut files = vec![(IMPACT, tone(2.0, ours, 0.0))];
        files.extend(events.map(|e| (EVTS, data(e))));
        judged(&[(IMPACT, tone(2.0, 0.2, 0.0)), (EVTS, data(lash("")))], &files, None)
    };
    assert!(of(&run(0.3, None), "M182").is_empty());
    assert!(of(&run(0.8, None), "M182").iter().any(|x| x.message.contains("12.0 dB louder")));
    // the mod turned the event down by as much, so what is heard is Valve's level
    let down = kv(&lash("").to_text().replacen("volume = 0.0", "volume = -12.0", 1));
    assert!(of(&run(0.8, Some(down)), "M182").is_empty());
    let from_nothing = judged(&[(IMPACT, tone(2.0, 0.0, 0.0)), (EVTS, data(lash("")))], &[(IMPACT, tone(2.0, 0.5, 0.0))], None);
    assert!(of(&from_nothing, "M182").iter().any(|x| x.message.contains("Valve's is silence")), "{from_nothing:?}");
}

#[test]
fn m063_swapped_sounds_are_judged_by_what_is_in_them() {
    let swap = |files: &str| kv(&lash("").to_text().replace("\"sounds/abilities/lash/impact.vsnd\"", files));
    const MINE: &str = "sounds/mine/impact.vsnd_c";
    let run = |sound: Vec<u8>| heard(lash(""), swap("\"sounds/mine/impact.vsnd\""), &[(MINE, sound)]);
    // a sound of one's own, a little quieter, is what a skin does
    let f = run(tone(2.1, 0.4, 0.0));
    assert!(of(&f, "M063").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
    for (sound, why) in [(tone(2.0, 0.0, 0.0), "is silent"), (tone(2.0, 0.05, 0.0), "dB quieter than Valve's"), (tone(0.5, 0.5, 0.0), "0.50 s long, Valve's 2.0"), (tone(2.0, 0.5, 1.0), "silent for its first"), (said(2.0, 0.0, &[], -1), "silent")] {
        let f = run(sound);
        assert!(of(&f, "M063").iter().any(|x| x.message.contains(why)), "{why}: {f:?}");
    }
    // one of several that is not to be heard
    let f = heard(lash(""), swap("\"sounds/mine/a.vsnd\", \"sounds/mine/b.vsnd\", \"sounds/mine/c.vsnd\""), &[("sounds/mine/a.vsnd_c", tone(2.0, 0.5, 0.0)), ("sounds/mine/b.vsnd_c", tone(2.0, 0.5, 0.0)), ("sounds/mine/c.vsnd_c", tone(2.0, 0.05, 0.0))]);
    assert!(of(&f, "M063").iter().any(|x| x.message.contains("sounds/mine/c.vsnd_c plays")), "{f:?}");
    // a part of its own over Valve's sound adds to it, whatever its level
    let more = lash(r#"track_2.track_vsnd_files = [ "sounds/mine/impact.vsnd" ] track_2.vsnd_track_vol_offset_db = -9.0"#);
    let f = heard(lash(""), more, &[(MINE, tone(2.0, 0.5, 0.0))]);
    assert!(of(&f, "M063").is_empty(), "{f:?}");
    // `snd_files_empty`
    let f = heard(lash(""), swap(""), &[]);
    assert!(of(&f, "M063").iter().any(|x| x.message.contains("plays no sound")), "{f:?}");
}

#[test]
fn m063_one_hum_for_every_cue_is_named() {
    // `snd_files_one_loop`: each of them loud and long, and all of them the same
    let mut text = lash("").to_text();
    for c in CUES {
        text = text.replace(&format!("lash/{c}.vsnd"), "lash/impact.vsnd");
    }
    let f = heard(lash(""), kv(&text), &[]);
    assert!(of(&f, "M063").iter().any(|x| x.message.contains("can't tell them apart")), "{f:?}");
    // copies of it under other names are the same sound, and so are they in place of Valve's files
    let mut text = lash("").to_text();
    for c in CUES {
        text = text.replace(&format!("sounds/abilities/lash/{c}.vsnd"), &format!("sounds/mine/{c}.vsnd"));
    }
    let own: Vec<String> = CUES.iter().map(|c| format!("sounds/mine/{c}.vsnd_c")).collect();
    let copies: Vec<(&str, Vec<u8>)> = own.iter().map(|p| (p.as_str(), tone(2.0, 0.5, 0.0))).collect();
    let f = heard(lash(""), kv(&text), &copies);
    assert!(of(&f, "M063").iter().any(|x| x.message.contains("can't tell them apart")), "{f:?}");
    let replaced: Vec<String> = CUES.iter().map(|c| format!("sounds/abilities/lash/{c}.vsnd_c")).collect();
    let valve: Vec<(&str, Vec<u8>)> = replaced.iter().enumerate().map(|(i, p)| (p.as_str(), tone(2.0, 0.5 - i as f64 * 0.01, 0.0))).collect();
    let ours: Vec<(&str, Vec<u8>)> = replaced.iter().map(|p| (p.as_str(), tone(2.0, 0.5, 0.0))).collect();
    let f = judged(&valve, &ours, None);
    assert!(of(&f, "M063").iter().any(|x| x.message.contains("can't tell them apart")), "{f:?}");
    // five sounds of a mod's own are five sounds
    let others: Vec<(&str, Vec<u8>)> = own.iter().enumerate().map(|(i, p)| (p.as_str(), tone(2.0, 0.48 - i as f64 * 0.01, 0.0))).collect();
    let f = heard(lash(""), kv(&text), &others);
    assert!(of(&f, "M063").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
}

#[test]
fn m174_a_snapshot_with_nothing_to_start_from() {
    const SNAP: &str = "particles/models/abilities/swirl_fx.vsnap_c";
    let snapshot = |points: &[[f32; 3]]| {
        let mut b = ((points.len() as u32 * 12) | 0x8000_0000).to_le_bytes().to_vec();
        points.iter().flatten().for_each(|x| b.extend(x.to_le_bytes()));
        let v = kv(&format!(r#"{{ num_particles = {} attributes = [ {{ name = "position" type = "float3" data_offset = 0 data_size = {} }} ] }}"#, points.len(), points.len() * 12));
        resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&v)), (*b"SNAP", b)])
    };
    let line = |n: usize, size: f32, up: f32| -> Vec<[f32; 3]> { (0..n).map(|i| [size * i as f32, 0.0, up]).collect() };
    let run = |ours: Vec<u8>| judged(&[(SNAP, snapshot(&line(9, 10.0, 0.0)))], &[(SNAP, ours)], None);
    let f = run(snapshot(&line(9, 10.0, 0.0)));
    assert!(f.is_empty(), "{f:?}");
    assert!(of(&run(snapshot(&line(8, 9.0, 4.0))), "M174").is_empty());
    for (ours, why) in [(line(0, 10.0, 0.0), "holds 0 point(s)"), (line(9, 0.0, 0.0), "span 0.0 units"), (line(9, 10.0, -90000.0), "units from Valve's")] {
        let f = run(snapshot(&ours));
        assert!(of(&f, "M174").iter().any(|x| x.message.contains(why)), "{why}: {f:?}");
    }
    let f = run(res(&[]));
    assert!(of(&f, "M144").iter().any(|x| x.message.ends_with("(M174)")), "{f:?}");
}

/// A sheet of sixteen frames, four by four, solid but for the last row: sequence 0 is one full frame, 1 an empty one, 2
/// starts on an empty one and goes on through full ones, 3 ends on an empty one.
fn sheet() -> Vec<u8> {
    sheet_with(&|i| if i < 12 { 255 } else { 0 })
}

fn sheet_with(alpha: &dyn Fn(usize) -> u8) -> Vec<u8> {
    use resource::sheet::{Frame, Image, Sequence};
    let cell = |i: usize| {
        let (x, y) = ((i % 4) as f32 / 4.0, (i / 4) as f32 / 4.0);
        let r = [x, y, x + 0.25, y + 0.25];
        Frame { time: 1.0, images: vec![Image { cropped: r, whole: r }] }
    };
    let q = |id: u32, frames: &[usize]| Sequence { id, clamp: true, speed: frames.len() as f32, frames: frames.iter().map(|i| cell(*i)).collect(), ..Default::default() };
    let d = resource::sheet::synth(32, 32, 28, &[q(0, &[0]), q(1, &[12]), q(2, &[12, 1, 2, 3, 4, 5]), q(3, &[0, 1, 2, 13])]);
    let pixels: Vec<u8> = (0..32 * 32).flat_map(|p| [255, 255, 255, alpha(p / 32 / 8 * 4 + p % 32 / 8)]).collect();
    blocks(&[(*b"DATA", d)], &pixels)
}

#[test]
fn m174_a_sheet_is_judged_by_the_frames_that_are_played() {
    let mine = |system: &str, render: &str, list: &str| kv(&effect(system, "", render, "").to_text().replace("materials/effects/flare", "materials/mine/sheet").replacen("m_Initializers = \n\t[", &format!("m_Initializers = [ {list}"), 1));
    let run = |ours: Value| judged(&[(EFFECT, data(effect("", "", "", ""))), (FLARE, white())], &[(EFFECT, data(ours)), ("materials/mine/sheet.vtex_c", sheet())], None);
    let sequence = |x: &str| format!("{{ _class = \"C_INIT_InitFloat\" m_InputValue = {x} m_nOutputField = 9 }},");
    let shows = |ours: Value| {
        let f = run(ours);
        assert!(of(&f, "M174").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
    };
    shows(mine("", "", ""));
    shows(mine("m_nConstantSequenceNumber = 2", "m_flAnimationRate = 1.0", ""));
    shows(mine("m_nConstantSequenceNumber = 1", "", &sequence("0.0")));
    shows(mine("m_nConstantSequenceNumber = 1", "m_nSequenceOverride = 0.0", ""));
    // three frames in four of the texture are solid, and the one that is shown is not
    let random = "{ _class = \"C_INIT_RandomSequence\" m_nSequenceMin = 1 m_nSequenceMax = 1 },";
    for ours in [
        mine("m_nConstantSequenceNumber = 1", "", ""),
        mine("", "m_nSequenceOverride = 1.0", ""),
        mine("", "", random),
        mine("", "", &sequence("1.0")),
        mine("m_nConstantSequenceNumber = 2", "m_flAnimationRate = 0.0", ""),
        mine("m_nConstantSequenceNumber = 2", "m_flAnimationRate = 0.1", ""),
        mine("m_nConstantSequenceNumber = 3", "m_flAnimationRate = 1000.0", ""),
        mine("m_nConstantSequenceNumber = 3", "m_bAnimateInFPS = true m_flAnimationRate = 1000.0", ""),
    ] {
        let f = run(ours.clone());
        assert!(of(&f, "M174").iter().any(|x| x.message.contains("draws nothing") || x.message.contains("% of the picture")), "{} {f:?}", ours.to_text());
    }
    // which frame it is comes from the game, or from a sequence the sheet does not have
    for ours in [
        mine("", "", "{ _class = \"C_INIT_SequenceFromCP\" m_nCP = 0 },"),
        mine("m_nConstantSequenceNumber = 3", "m_nAnimationType = \"ANIMATION_TYPE_MANUAL_FRAMES\"", ""),
        mine("m_nConstantSequenceNumber = 9", "", ""),
    ] {
        let f = run(ours.clone());
        assert!(of(&f, "M174").is_empty() && of(&f, "M144").iter().any(|x| x.message.contains("which frame of")), "{} {f:?}", ours.to_text());
    }
    // the length of a sequence, taken for the particle's life
    let f = run(mine("", "", "{ _class = \"C_INIT_SequenceLifeTime\" m_flFramerate = 100000.0 },"));
    assert!(of(&f, "M144").iter().any(|x| x.message.contains("SequenceLifeTime")), "{f:?}");
}

#[test]
fn m174_a_replaced_sheet_keeps_the_frames_valves_effects_play() {
    let table = |plays: &[&str]| {
        let mut t = drawn(&[(FLARE, true, &[])]);
        t.get_mut(FLARE).unwrap().plays = plays.iter().map(|x| x.to_string()).collect();
        Some(t)
    };
    let full = || sheet_with(&|_| 255);
    let run = |ours: Vec<u8>, plays: &[&str]| judged(&[(FLARE, full())], &[(FLARE, ours)], table(plays));
    // fifteen frames in sixteen are as they were, and the effects play the other one
    let without = |cell: usize| sheet_with(&move |i| if i == cell { 0 } else { 255 });
    let f = run(without(0), &["0-0:0.5"]);
    assert!(of(&f, "M174").len() == 1 && f[0].message.contains("they play sequence 0 of it"), "{f:?}");
    assert!(run(without(0), &["1-1:0.5", "2-2:1"]).is_empty());
    // one frame of four that is gone is a frame, but not when it is the one that is held
    assert!(run(without(13), &["3-3:1"]).is_empty());
    assert!(of(&run(without(13), &["3-3:100"]), "M174").len() == 1);
    // set by hand, or drawn by a material alone: any of them may be the one
    for (cell, plays) in [(13, &["3-3:?"][..]), (12, &["?:0"]), (13, &[])] {
        let f = run(without(cell), plays);
        assert!(of(&f, "M174").is_empty() && of(&f, "M144").len() == 1, "{plays:?} {f:?}");
        assert!(run(sheet_with(&|_| 230), plays).is_empty());
    }
    // half of a picture that some effects show a part of
    let half = || {
        let pixels: Vec<u8> = (0..64).flat_map(|i| [255, 255, 255, if i < 32 { 255 } else { 0 }]).collect();
        blocks(&[(*b"DATA", resource::texture::synth_header(8, 8, 28))], &pixels)
    };
    for (plays, open) in [("0-0:0", 0), ("0-0:0p", 1)] {
        let f = judged(&[(FLARE, white())], &[(FLARE, half())], table(&[plays]));
        assert!(of(&f, "M174").is_empty() && of(&f, "M144").len() == open, "{plays} {f:?}");
    }
    // one picture in place of a sheet, and a sheet in place of one picture
    let f = run(white(), &["3-3:?", "0-3:1"]);
    assert!(of(&f, "M174").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
    let f = judged(&[(FLARE, white())], &[(FLARE, sheet())], table(&["1-1:0.2"]));
    assert!(of(&f, "M174").len() == 1, "{f:?}");
    // two texels that decode and a sheet that does not read
    let mut torn = full();
    let at = torn.windows(8).position(|w| w == [8, 0, 0, 0, 4, 0, 0, 0]).unwrap();
    torn[at] = 7;
    let f = run(torn, &["0-0:0.5"]);
    assert!(of(&f, "M144").iter().any(|x| x.message.contains("did not decode")), "{f:?}");
    // nor does one whose frames say they take no longer than they do
    let mut fast = full();
    let at = fast.windows(4).position(|w| w == 4.0f32.to_le_bytes()).unwrap();
    fast[at..at + 4].copy_from_slice(&1000.0f32.to_le_bytes());
    assert!(of(&run(fast, &["3-3:1"]), "M144").iter().any(|x| x.message.contains("did not decode")));
}

#[test]
fn m174_no_setting_of_a_look_is_passed_at_its_worst() {
    let undecided = |valve: Value, ours: Value, why: &str| {
        let f = effects(valve, ours);
        assert!(of(&f, "M144").iter().any(|x| x.message.contains(why)), "{why}: {f:?}");
    };
    let valve = || effect("", "", "m_nOutputBlendMode = \"PARTICLE_OUTPUT_BLEND_MODE_ADD\"", "");
    let ours = |system: &str, render: &str| effect(system, "", &format!("m_nOutputBlendMode = \"PARTICLE_OUTPUT_BLEND_MODE_ADD\" {render}"), "");
    for (render, why) in [
        ("m_nHSVShiftControlPoint = 0", "m_nHSVShiftControlPoint"),
        ("m_flDesaturation = 1000000.0", "m_flDesaturation"),
        ("m_flAddSelfAmount = -1000.0", "m_flAddSelfAmount"),
        ("m_nColorBlendType = \"PARTICLE_COLOR_BLEND_SUBTRACT\"", "m_nColorBlendType"),
        ("m_bReverseZBuffering = true", "m_bReverseZBuffering"),
        ("m_flMotionVectorScaleU = 1000000.0", "m_flMotionVectorScaleU"),
        ("m_flTessScale = 0.0", "m_flTessScale"),
    ] {
        undecided(valve(), ours("", render), why);
    }
    for (system, why) in [("m_ConstantNormal = [ 0.0, 0.0, 0.0 ]", "m_ConstantNormal"), ("m_nBehaviorVersion = 0", "m_nBehaviorVersion"), ("m_flAggregateRadius = 1000000000.0", "m_flAggregateRadius"), ("m_nAggregationMinAvailableParticles = 1000000", "m_nAggregationMinAvailableParticles")] {
        undecided(valve(), ours(system, ""), why);
    }
    // a snapshot is looked for at a control point: another one, or none, is not the one it is at
    let from = |cp: &str| effect(cp, "m_nSnapshotControlPoint = 6", "", "");
    assert!(of(&effects(from("m_nSnapshotControlPoint = 6"), from("m_nSnapshotControlPoint = 6")), "M144").is_empty());
    undecided(from("m_nSnapshotControlPoint = 6"), from(""), "m_nSnapshotControlPoint");
    // the same settings that shape a look, at what a skin sets them to
    let f = effects(valve(), ours("m_nBehaviorVersion = 12 m_ConstantNormal = [ 0.0, 1.0, 0.0 ] m_flAggregateRadius = 512.0", "m_flDesaturation = 1.0 m_flAddSelfAmount = 2.0 m_nHSVShiftControlPoint = -1 m_nCropTextureOverride = \"PARTICLE_SEQUENCE_CROP_OVERRIDE_FORCE_ON\""));
    assert!(of(&f, "M174").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
}

#[test]
fn m174_which_part_of_a_texture_a_rope_shows() {
    let rope = |render: &str| kv(&effect("", "", render, "").to_text().replace("C_OP_RenderSprites", "C_OP_RenderRopes"));
    let run = |ours: Value, texture: Vec<u8>| judged(&[(EFFECT, data(rope("m_flTextureVWorldSize = 100.0"))), (FLARE, white())], &[(EFFECT, data(ours)), (FLARE, texture)], None);
    let gone = |f: &[Finding]| of(f, "M174").is_empty() && of(f, "M144").is_empty();
    // eight texels high, the lower half clear
    let half = || {
        let pixels: Vec<u8> = (0..64).flat_map(|i| [255, 255, 255, if i < 32 { 255 } else { 0 }]).collect();
        blocks(&[(*b"DATA", resource::texture::synth_header(8, 8, 28))], &pixels)
    };
    let away = "m_bClampV = true m_flTextureVOffset = 0.75";
    // of one that is the same all along, any part will do
    assert!(gone(&run(rope(away), white())), "{:?}", run(rope(away), white()));
    for ours in [away, "m_flTextureVWorldSize = 1000000000.0", "m_bClampV = true m_flTextureVScrollRate = 1000000.0"] {
        let f = run(rope(ours), half());
        assert!(of(&f, "M144").iter().any(|x| x.message.contains("lies along it")), "{ours}: {f:?}");
    }
    // a sprite that is blown up until one corner of its picture fills it
    let blown = |k: &str| kv(&effect("", "", "", "").to_text().replacen("flare.vtex\"", &format!("flare.vtex\" m_TextureControls = {{ {k} }}"), 1));
    assert!(blown("m_bClampUVs = true").to_text().contains("m_bClampUVs"));
    let run = |k: &str| judged(&[(EFFECT, data(effect("", "", "", ""))), (FLARE, half())], &[(EFFECT, data(blown(k)))], None);
    assert!(gone(&run("m_flFinalTextureScaleU = 3.0")));
    for k in ["m_flFinalTextureScaleV = 0.001", "m_flZoomScale = 0.0001", "m_bClampUVs = true m_flFinalTextureOffsetV = 0.9"] {
        assert!(of(&run(k), "M144").iter().any(|x| x.message.contains("which part of")), "{k}");
    }
    assert!(of(&run("m_flSettingOfTomorrow = 1.0"), "M144").iter().any(|x| x.message.contains("m_flSettingOfTomorrow")));
}

#[test]
fn m174_a_model_is_judged_by_the_skin_and_the_detail_it_is_drawn_with() {
    use crate::shape::tests::{levels, square};
    const MODEL: &str = "models/mine/x.vmdl_c";
    const SOLID: &str = "materials/mine/a.vmat_c";
    const CLEAR: &str = "materials/mine/clear.vmat_c";
    let draws = |render: &str| kv(&format!(
        r#"{{ _class = "CParticleSystemDefinition" m_nMaxParticles = 1 m_flConstantRadius = 1.0 m_Emitters = [ {{ _class = "C_OP_InstantaneousEmitter" m_nParticlesToEmit = 1 }} ]
            m_Renderers = [ {{ _class = "C_OP_RenderModels" m_ModelList = [ {{ m_model = "models/mine/x.vmdl" }} ] {render} }} ] }}"#
    ));
    let clear = || res_kv(&[], &[(b"DATA", kv(r#"{ m_shaderName = "pbr.vfx" m_intParams = [ { m_name = "F_TRANSLUCENT" m_nValue = 1 } ] m_textureParams = [ { m_name = "g_tColor" m_pValue = "materials/effects/flare.vtex" } ] }"#))]);
    let solid = || res_kv(&[], &[(b"DATA", kv(r#"{ m_shaderName = "pbr.vfx" }"#))]);
    let valve = levels(vec![vec![square("materials/mine/a.vmat", 100.0, 0.0)]]);
    let run = |model: Vec<u8>, render: &str| {
        let game = [(EFFECT, data(draws(""))), (MODEL, valve.clone()), (SOLID, solid()), (CLEAR, clear()), (FLARE, colour_tex(&[[255, 255, 255, 0]]))];
        judged(&game, &[(EFFECT, data(draws(render))), (MODEL, model)], None)
    };
    let f = run(valve.clone(), "m_nLOD = 0 m_nSkin = 0");
    assert!(of(&f, "M174").is_empty() && of(&f, "M144").is_empty(), "{f:?}");
    // the other skin is clear, and so is all of the model but a speck of it
    let skins = |m: Vec<u8>| {
        let d = resource::kv3_block(&m, b"DATA").unwrap().unwrap();
        let text = d.to_text().replacen("m_materialGroups = \n\t[", "m_materialGroups = [ { m_name = \"default\" m_materials = [ \"materials/mine/a.vmat\" ] }, { m_name = \"clear\" m_materials = [ \"materials/mine/clear.vmat\" ] },", 1);
        assert!(text.contains("clear.vmat"), "{text}");
        resource::with_data(&m, &kv(&text)).unwrap()
    };
    assert!(of(&run(skins(valve.clone()), "m_nSkin = 0"), "M174").is_empty());
    let f = run(skins(valve.clone()), "m_nSkin = 1");
    assert!(of(&f, "M174").iter().any(|x| x.message.contains("draws nothing")), "{f:?}");
    let speck = levels(vec![vec![square("materials/mine/a.vmat", 1.0, 0.0), square("materials/mine/clear.vmat", 100.0, 0.0)]]);
    assert!(!of(&run(speck, ""), "M174").is_empty());
    // a level of detail with next to nothing in it, taken by the effect or by the game
    let lods = || levels(vec![vec![square("materials/mine/a.vmat", 100.0, 0.0)], vec![square("materials/mine/a.vmat", 0.1, 0.0)]]);
    assert!(of(&run(lods(), "m_nLOD = 0"), "M174").is_empty());
    for render in ["m_nLOD = 1", ""] {
        assert!(!of(&run(lods(), render), "M174").is_empty(), "{render}");
    }
    // how it moves is not read
    let f = run(valve.clone(), "m_SequenceName = \"away\" m_bAnimated = true");
    assert!(of(&f, "M144").iter().any(|x| x.message.contains("how the model moves")), "{f:?}");
}
