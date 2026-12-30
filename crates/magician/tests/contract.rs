//! The automation contract, held against the built binary: `--help` and `--version` do nothing else, a typo in an
//! option is a usage error, and the exit codes keep one meaning each. Needs no game: every case stops before one is
//! looked for, or points the game at a folder that is not one.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("magician-contract-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The binary with a scratch reference folder, an empty config and no game, so nothing real can be touched.
fn magician(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(args)
        .env("MAGICIAN_REFERENCE", dir.join("reference"))
        .env("MAGICIAN_CONFIG", dir.join("config.txt"))
        .env("DEADLOCK_GAME", dir.join("no-game"))
        .env("MAGICIAN_NO_CACHE", "1")
        .env_remove("MAGICIAN_POLICY")
        .env_remove("MAGICIAN_MARK_SECRET")
        .output()
        .unwrap()
}

/// The Python 3 on PATH, as the front door looks for it (`python`, then `python3`), or None.
fn python() -> Option<&'static str> {
    ["python", "python3"].into_iter().find(|p| {
        Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).contains("Python 3"))
    })
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

#[test]
fn help_prints_usage_and_does_nothing_else() {
    let d = scratch("help");
    for args in [&["baseline", "--help"][..], &["patchday", "--capture", "-h"], &["install", "pak10_dir.vpk", "--help"], &["help"], &["--help"]] {
        let o = magician(&d, args);
        assert_eq!(o.status.code(), Some(0), "{args:?}: {}", text(&o));
        assert!(String::from_utf8_lossy(&o.stdout).contains("magician "), "{args:?}: usage on stdout");
    }
    let o = magician(&d, &["baseline", "--help"]);
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("magician baseline") && !out.contains("magician scene make") && out.contains("Exit codes"), "{out}");
    assert!(!d.join("reference").exists(), "--help must not write a baseline or anything else");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn dump_distinguishes_texture_headers_from_vector_and_text_blocks() {
    let d = scratch("dump-blocks");
    let pak = d.join("pak01_dir.vpk");
    let svg = b"<svg><path d=\"M0 0\"/></svg>";
    let mut vector = vec![0xDE, 0xAD, 0xBE, 0xEF, 0, 0];
    vector.extend_from_slice(svg);
    vector.push(0);
    vpk::write(&pak, &[
        ("panorama/demo.vsvg_c".into(), resource::synth_with(&[], &[(*b"DATA", vector)])),
        ("panorama/demo.vcss_c".into(), resource::synth_with(&[], &[(*b"DATA", b".demo { color: white; }\n".to_vec())])),
        ("materials/demo.vtex_c".into(), resource::synth_with(&[], &[(*b"DATA", resource::texture::synth_header(32, 64, 1))])),
    ]).unwrap();
    let call = |path| magician(&d, &["dump", pak.to_str().unwrap(), path]);
    let vector = call("panorama/demo.vsvg_c");
    assert!(vector.status.success(), "{}", text(&vector));
    assert_eq!(vector.stdout, svg);
    let css = call("panorama/demo.vcss_c");
    assert!(css.status.success(), "{}", text(&css));
    assert_eq!(css.stdout, b".demo { color: white; }\n");
    let texture = call("materials/demo.vtex_c");
    assert!(texture.status.success() && text(&texture).contains("32x64x1"), "{}", text(&texture));
    let _ = std::fs::remove_dir_all(&d);
}

/// A compiled sound as Valve's compiler leaves one: what it says of itself in `CTRL`, its samples behind the blocks.
fn sound(says: f64, loop_start: i32, samples: &[i16]) -> Vec<u8> {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let ctrl = resource::kv3::parse_text(&format!(
        "{{ m_vSound = {{ m_nRate = 8000 m_nFormat = \"PCM16\" m_nChannels = 1 m_nLoopStart = {loop_start} m_flDuration = {says} m_nStreamingSize = {} }} m_pEnvelopeAnalyzer = {{ m_curve = {{ m_spline = [ {{ x = 0 y = 0 }} ] }} }} }}",
        bytes.len()
    ))
    .unwrap();
    let mut d = resource::synth_with(&[], &[(*b"CTRL", resource::kv3::encode(&ctrl))]);
    d.extend_from_slice(&bytes);
    d
}

#[test]
fn a_sound_is_dumped_as_what_it_plays() {
    let d = scratch("dump-sound");
    let pak = d.join("pak01_dir.vpk");
    let tone: Vec<i16> = (0..8000).map(|i| (16384.0 * (f64::from(i) * 0.5).sin()) as i16).collect();
    vpk::write(&pak, &[("sounds/a.vsnd_c".to_string(), sound(1.0, 0, &tone)), ("sounds/b.vsnd_c".to_string(), sound(3.0, -1, &[0; 8000]))]).unwrap();
    let dump = |args: &[&str]| magician(&d, &[&["dump", pak.to_str().unwrap()], args].concat());
    let o = dump(&["sounds/a.vsnd_c"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("1.00 s, PCM16, 8000 Hz, 1 channel(s), loops") && text(&o).contains("dB over its loudest tenth"), "{}", text(&o));
    let o = dump(&["sounds/a.vsnd_c", "--json"]);
    assert!(text(&o).contains("\"sound\":{\"format\":\"PCM16\",\"rate\":8000,\"channels\":1,\"seconds\":1.") && text(&o).contains("\"disagrees\":null"), "{}", text(&o));
    // silence has no level, and a file that says it is longer than its samples is told
    let o = dump(&["sounds/b.vsnd_c"]);
    assert!(text(&o).contains("plays once") && text(&o).contains("silent") && text(&o).contains("it says it is 3.00 s long"), "{}", text(&o));
    let o = dump(&["sounds/b.vsnd_c", "--json"]);
    assert!(text(&o).contains("\"peak_db\":null"), "{}", text(&o));
    // the block itself when asked for, and its silent peak is a word, not minus infinity
    assert!(text(&dump(&["sounds/a.vsnd_c", "--block", "CTRL"])).contains("m_nStreamingSize"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn version_names_the_toolchain() {
    let d = scratch("version");
    let o = magician(&d, &["--version"]);
    assert_eq!(o.status.code(), Some(0));
    let v = String::from_utf8_lossy(&o.stdout);
    assert!(v.starts_with(&format!("magician {} (git ", env!("CARGO_PKG_VERSION"))), "{v}");
    let o = magician(&d, &["patchday", "--version"]);
    assert_eq!((o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned()), (Some(0), v.into_owned()), "--version anywhere");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rules_print_their_catalogue_as_json() {
    let d = scratch("rules");
    let o = magician(&d, &["rules", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0));
    assert!(out.starts_with("{\"schema\":\"magician.rules/1\",\"rules\":[{\"code\":\"M001\"") && out.contains("\"code\":\"M144\""), "{out}");
    // one rule by its code or its name, as check's next line names it; a code that is no rule is a usage error
    let o = magician(&d, &["rules", "m062", "floating-shell"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(out.starts_with("M062 model-contract") && out.contains("\nM111 floating-shell") && !out.contains("M001"), "{out}");
    let o = magician(&d, &["rules", "M062", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains("\"code\":\"M062\"") && !out.contains("\"code\":\"M001\""), "{out}");
    let o = magician(&d, &["rules", "floating-shel"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("did you mean `floating-shell`?"), "{}", text(&o));
    // the record on the installed build is in the JSON as in the text, and a build with none says so
    let g = fake_game(&d, &[]);
    let rules = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_magician")).args(args).env("MAGICIAN_REFERENCE", d.join("reference")).env("MAGICIAN_CONFIG", d.join("config.txt")).env("DEADLOCK_GAME", &g).output().unwrap();
    let o = rules(&["rules", "M111"]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("Nothing on record for build 6864: `magician corpus` measures each rule on Valve's own content; `magician witness`"), "{}", text(&o));
    std::fs::create_dir_all(d.join("reference").join("6864")).unwrap();
    std::fs::write(d.join("reference").join("6864").join("corpus.tsv"), "# magician corpus build=6864 models=1\ncalibration\tM111\tgap\t2\t43\t0.5\tx\tfires on 2 Valve heroes\n").unwrap();
    let o = rules(&["rules", "M111"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains("on Valve's own content (6864): fires on 2 of 43: fires on 2 Valve heroes") && out.contains("No witness on record for build 6864: `magician witness`"), "{out}");
    let o = rules(&["rules", "M111", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("{\"schema\":\"magician.rules/1\",\"build\":\"6864\",\"rules\":[{\"code\":\"M111\"") && out.contains("\"corpus\":[{\"fires\":2,\"of\":43,\"reading\":\"fires on 2 Valve heroes\"}],\"witness\":null"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_same_split_hud_lints_checks_and_installs_together() {
    let d = scratch("split-hud");
    let root = "panorama/styles/root.vcss";
    let child = "panorama/styles/child.vcss";
    let css = |refs: &[&str]| resource::synth_with(refs, &[(*b"DATA", b".example { color: white; }".to_vec())]);
    let game = fake_game(&d, &[]);
    vpk::write(game.join("citadel/pak01_dir.vpk"), &[(format!("{root}_c"), css(&[]))]).unwrap();
    std::fs::create_dir_all(game.join("core")).unwrap();
    vpk::write(game.join("core/pak01_dir.vpk"), &[("shaders/example.vcs".into(), b"core".to_vec())]).unwrap();
    std::fs::write(game.join("citadel/gameinfo.gi"), "GameInfo\n{\nFileSystem\n{\nSearchPaths\n{\nGame citadel\nGame core\n}\n}\n}\n").unwrap();
    let a = d.join("pak10_dir.vpk");
    let b = d.join("pak20_dir.vpk");
    vpk::write(&a, &[(format!("{root}_c"), css(&[child]))]).unwrap();
    vpk::write(&b, &[(format!("{child}_c"), css(&[]))]).unwrap();
    std::fs::write(d.join("mod.toml"), "[mod]\nslug = \"split-hud\"\npaks = [\n'pak20_dir.vpk',\n'pak10_dir.vpk',\n]\n").unwrap();
    let game = game.to_str().unwrap();
    let baseline = magician(&d, &["baseline", "--game", game]);
    assert!(baseline.status.success(), "{}", text(&baseline));
    let bad = magician(&d, &["lint", a.to_str().unwrap(), "--game", game, "--json"]);
    assert_eq!(bad.status.code(), Some(1), "{}", text(&bad));
    assert!(text(&bad).contains("M030"), "{}", text(&bad));
    let check = magician(&d, &["check", d.to_str().unwrap(), "--game", game, "--light", "--json"]);
    assert_eq!(check.status.code(), Some(4), "{}", text(&check));
    assert!(!text(&check).contains("M030") && !text(&check).contains("M031"), "{}", text(&check));
    let install = magician(&d, &["install", a.to_str().unwrap(), b.to_str().unwrap(), "--game", game, "--mod", "split_hud"]);
    assert!(install.status.success(), "{}", text(&install));
    let ledger = std::fs::read_to_string(Path::new(game).join("citadel/addons/.magician-installed.tsv")).unwrap();
    assert_eq!(ledger.matches("split_hud").count(), 2);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn usage_errors_exit_2() {
    let d = scratch("usage");
    for args in [&["lint", "x.vpk", "--deeep"][..], &["ls", "x.vpk", "--json"], &["no-such-command"], &["ls", "missing.vpk"], &[], &["lint", "x.vpk", "--game"], &["install", "x.vpk", "--as"], &["lint", "x.vpk", "--game", "a", "--game", "b"]] {
        let o = magician(&d, args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", text(&o));
    }
    assert!(text(&magician(&d, &["lint", "x.vpk", "--deeep"])).contains("unknown option --deeep"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn specimens_never_writes_over_a_folder_that_is_not_an_empty_one() {
    let d = scratch("specimens");
    let out = d.join("mine");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("notes.txt"), "keep").unwrap();
    std::fs::write(d.join("a.vpk"), "x").unwrap();
    let (out, pak) = (out.to_str().unwrap().to_string(), d.join("a.vpk").to_str().unwrap().to_string());
    for args in [&["specimens", "--mod", &pak][..], &["specimens", "--out", &out], &["specimens", "--mod", &pak, "--out", "new", "--only", "no-such-case"]] {
        assert_eq!(magician(&d, args).status.code(), Some(2), "{args:?}");
    }
    for more in [&[][..], &["--replace"]] {
        let o = magician(&d, &[&["specimens", "--mod", &pak, "--out", &out], more].concat());
        assert!(!o.status.success() && text(&o).contains("not a set of specimens"), "{}", text(&o));
    }
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&d);
}

/// Every file under `root` with its bytes, by path.
fn tree(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.insert(p.strip_prefix(root).unwrap().to_path_buf(), std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

#[test]
fn an_option_of_another_command_is_refused_before_anything_runs() {
    // `install --dry-run` once installed: --dry-run is sign's and update's, and the check let any command's option
    // through. A scratch game with a clean pak to install and one installed, so a run that went ahead would show.
    let d = scratch("borrowed");
    let game = fake_install(&d, "6864", b"valve clip");
    let pak = d.join("pak20_dir.vpk");
    vpk::write(&pak, &[("soundevents/x/ours.vsndevts_c".to_string(), events(3.0))]).unwrap();
    let toml = d.join("mod.toml");
    std::fs::write(&toml, "[mod]\nslug = \"x\"\nhero = \"lash\"\n").unwrap();
    let (g, p, t) = (game.to_string_lossy().into_owned(), pak.to_string_lossy().into_owned(), toml.to_string_lossy().into_owned());
    let before = tree(&d);
    for (args, takers) in [
        (vec!["install", &p, "--dry-run"], "(`publish`, `sign` and `update` take it)"),
        (vec!["uninstall", "pak10_dir.vpk", "--dry-run"], "(`publish`, `sign` and `update` take it)"),
        (vec!["install", &p, "--check"], "(`update` takes it)"),
        (vec!["release", "x_addon", "--hero", "lash", "--dry-run"], "(`publish`, `sign` and `update` take it)"),
        (vec!["prove", &t, "--dry-run"], "(`publish`, `sign` and `update` take it)"),
        (vec!["uninstall", "--all", "--status"], "(`install` takes it)"),
    ] {
        // everything else on the line is the command's own, so the borrowed option is the only reason to refuse
        let mut args = args.clone();
        args.extend(["--game", &g]);
        if args[0].ends_with("install") {
            args.push("--ignore-game");
        }
        let o = magician(&d, &args);
        let err = String::from_utf8_lossy(&o.stderr).into_owned();
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", text(&o));
        let flag = args.iter().find(|a| ["--dry-run", "--check", "--status"].contains(a)).unwrap();
        assert!(err.contains(&format!("magician: {flag} is not an option of `magician {}` {takers}; `magician help {}` lists the ones it takes", args[0], args[0])), "{args:?}: {err}");
        assert!(o.stdout.is_empty(), "{args:?}: nothing ran, so nothing was reported");
        assert_eq!(tree(&d), before, "{args:?} changed something");
    }
    // the same refusal as the one JSON document, for a script reading JSON
    let o = magician(&d, &["prove", &t, "--dry-run", "--json"]);
    assert_eq!(o.status.code(), Some(2));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("{\"schema\":\"magician.error/1\",\"command\":\"prove\",\"exit\":2,\"kind\":\"usage\"") && out.contains("--dry-run is not an option of"), "{out}");
    // what the command does take still runs: the same install, with options of its own and lint's
    let o = magician(&d, &["install", &p, "--game", &g, "--ignore-game", "--mod", "x", "--deep"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(game.join("citadel").join("addons").join("pak20_dir.vpk").is_file());
    // and help says, per command, what it takes
    let o = magician(&d, &["help", "install"]);
    let h = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(h.contains("--holder NAME") && h.contains("--ignore-game") && h.contains("lint's options") && !h.contains("--dry-run"), "{h}");
    let _ = std::fs::remove_dir_all(&d);
}

/// A folder that passes for Deadlock's `game` folder: a build number and a stock hero-page map, nothing else.
fn fake_game(root: &Path, files: &[(String, Vec<u8>)]) -> PathBuf {
    let game = root.join("game");
    std::fs::create_dir_all(game.join("citadel").join("maps").join("ui").join("hero_prefabs")).unwrap();
    std::fs::write(game.join("citadel").join("steam.inf"), "ClientVersion=6864\n").unwrap();
    vpk::write(game.join("citadel").join("maps").join("ui").join("hero_prefabs").join("lash.vpk"), files).unwrap();
    game
}

fn scene(files: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    files.iter().map(|(p, b)| (format!("maps/ui/hero_prefabs/lash{p}"), b.as_bytes().to_vec())).collect()
}

#[test]
fn a_scene_patch_that_no_longer_fits_is_broken_for_check_and_refused_for_compose() {
    let d = scratch("scene");
    let valve = scene(&[(".vmap_c", "map"), ("/entities/default_ents.vents_c", "valve lump"), ("/cubemaps/cube.vtex_c", "cube")]);
    let game = fake_game(&d, &valve);
    let ours = d.join("lash.vpk");
    vpk::write(&ours, &scene(&[(".vmap_c", "map"), ("/entities/default_ents.vents_c", "OUR lump"), ("/cubemaps/cube.vtex_c", "cube")])).unwrap();
    let g = game.to_string_lossy().into_owned();
    let patch = d.join("patch");
    let run = |args: &[&str]| {
        let mut a: Vec<&str> = args.to_vec();
        a.extend(["--game", &g]);
        magician(&d, &a)
    };
    let o = run(&["scene", "make", &ours.to_string_lossy(), "--out", &patch.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(run(&["scene", "check", &patch.to_string_lossy()]).status.code(), Some(0));
    // a patch whose `result` is not the scene these files make: compose refuses (3) and writes nothing; --force writes
    let manifest = patch.join("scene-patch.txt");
    let good = std::fs::read_to_string(&manifest).unwrap();
    let line = good.lines().find(|l| l.starts_with("result	")).unwrap().to_string();
    std::fs::write(&manifest, good.replace(&line, "result	00000000")).unwrap();
    let wrong = d.join("wrong.vpk");
    let o = run(&["scene", "compose", &patch.to_string_lossy(), "--out", &wrong.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(!wrong.exists() && text(&o).contains("not the 00000000 its author proved"), "{}", text(&o));
    let o = run(&["scene", "compose", &patch.to_string_lossy(), "--out", &wrong.to_string_lossy(), "--force"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(wrong.is_file() && text(&o).contains("NOT the 00000000 the author proved"), "{}", text(&o));
    std::fs::write(&manifest, good).unwrap();
    // the game updates the map under the patch
    fake_game(&d, &scene(&[(".vmap_c", "map"), ("/entities/default_ents.vents_c", "valve lump"), ("/cubemaps/cube.vtex_c", "a new cube")]));
    let o = run(&["scene", "check", &patch.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1), "check found something: {}", text(&o));
    let out = d.join("composed.vpk");
    let o = run(&["scene", "compose", &patch.to_string_lossy(), "--out", &out.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(3), "compose refuses: {}", text(&o));
    assert!(!out.exists(), "a refusal writes nothing");
    let _ = std::fs::remove_dir_all(&d);
}

const CLIP: &str = "models/heroes/x/clips/run.vnmclip_c";

/// A whole fake install on build `build`: Valve's two archives (one clip, one model), `gameinfo.gi` already mounting
/// the addons folder, and one installed pak of mod `mod_a` that replaces the clip, recorded in the ledger.
fn fake_install(root: &Path, build: &str, valve_clip: &[u8]) -> PathBuf {
    let game = root.join("game");
    let citadel = game.join("citadel");
    std::fs::create_dir_all(citadel.join("addons")).unwrap();
    std::fs::create_dir_all(game.join("core")).unwrap();
    std::fs::write(citadel.join("steam.inf"), format!("ClientVersion={build}\n")).unwrap();
    std::fs::write(citadel.join("gameinfo.gi"), "\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\tcitadel/addons\n\t\t\tGame\tcitadel\n\t\t\tGame\tcore\n\t\t}\n\t}\n}\n").unwrap();
    vpk::write(citadel.join("pak01_dir.vpk"), &[(CLIP.to_string(), valve_clip.to_vec()), ("models/heroes/x/x.vmdl_c".to_string(), b"valve model".to_vec())]).unwrap();
    vpk::write(game.join("core").join("pak01_dir.vpk"), &[("shaders/x.vcs".to_string(), b"core".to_vec())]).unwrap();
    let pak = citadel.join("addons").join("pak10_dir.vpk");
    vpk::write(&pak, &[(CLIP.to_string(), b"our clip".to_vec())]).unwrap();
    let crc = vpk::crc32(&std::fs::read(&pak).unwrap());
    std::fs::write(citadel.join("addons").join(".magician-installed.tsv"), format!("pak10_dir.vpk\t{crc:08x}\tmod_a\n")).unwrap();
    game
}

#[test]
fn patchday_compares_each_mod_from_its_last_proven_build() {
    let d = scratch("patchday");
    let g = |build: &str, clip: &[u8]| fake_install(&d, build, clip).to_string_lossy().into_owned();
    // build 6864 on record, then Valve changes the clip in 6865
    let game = g("6864", b"valve clip v1");
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let game = g("6865", b"valve clip v2");
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let toml = d.join("mod.toml");
    let ts = toml.to_string_lossy().into_owned();
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    let patchday = || magician(&d, &["patchday", "--game", &game, "--mod", &ts, "--json"]);
    // the installed pak proven on 6864 (it was installed then too): the clip changed under it since, so it loads and
    // must be re-proven (exit 4)
    let o = magician(&d, &["prove", &ts, "--game", &game, "--build", "6864", "--date", "2026-11-20"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("proof ") && text(&o).contains("of build 6864 (2026-11-20) recorded in"), "{}", text(&o));
    let o = patchday();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(4), "{}", text(&o));
    assert!(out.starts_with("{\"schema\":\"magician.patchday/1\"") && out.contains("\"state\":\"re-prove\""), "{out}");
    assert!(out.contains("\"owner\":\"mod_a\",\"state\":\"re-prove\",\"from\":\"6864\""), "{out}");
    assert_eq!(out.trim_end().lines().count(), 1, "one JSON document and nothing else on stdout");
    // proven on the installed build: current, so clear (exit 0), even though the clip changed since 6864
    assert_eq!(magician(&d, &["prove", &ts, "--game", &game]).status.code(), Some(0));
    let o = patchday();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("\"verdict\":{\"state\":\"clear\""));
    assert!(std::fs::read_to_string(&toml).unwrap().contains("builds = [6864, 6865]"), "the summary follows the proofs");
    // the human report says which build each mod was compared from
    let o = magician(&d, &["patchday", "--game", &game, "--mod", &ts]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("mod_a: ok (proven on 6865; compared from 6864, proven before it)"), "{}", text(&o));

    // A rebuilt pak inherits nothing: the summary still lists 6864 and 6865, the new bytes are proven on neither.
    let pak = PathBuf::from(&game).join("citadel").join("addons").join("pak10_dir.vpk");
    vpk::write(&pak, &[(CLIP.to_string(), b"our clip, rebuilt".to_vec())]).unwrap();
    let crc = vpk::crc32(&std::fs::read(&pak).unwrap());
    std::fs::write(pak.with_file_name(".magician-installed.tsv"), format!("pak10_dir.vpk\t{crc:08x}\tmod_a\n")).unwrap();
    let o = magician(&d, &["patchday", "--game", &game, "--mod", &ts]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(4), "{}", text(&o));
    assert!(out.contains("mod-a: its installed bytes proven on 0 of") && out.contains("6864, 6865 (claimed for other bytes or never recorded); build 6865: NOT proven"), "{out}");
    assert!(out.contains(&format!("pak10_dir.vpk (mod_a): crc {crc:08x} is not the bytes proven on 6865")), "{out}");
    assert!(out.contains("mod_a: RE-PROVE (compared from 6864): no proven build on record for these bytes"), "{out}");

    // A legacy list with no ledger at all reads the same way: the claim counts for nothing bound.
    std::fs::remove_file(d.join("proofs.tsv")).unwrap();
    let o = patchday();
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(4), "{}", text(&o));
    assert!(out.contains("\"proven\":[],\"claimed\":[\"6864\",\"6865\"],\"unbound\":[\"6864\",\"6865\"]"), "{out}");
    assert!(std::fs::read_to_string(&toml).unwrap().contains("builds = [6864, 6865]"), "nothing dropped from the mod.toml");

    // prove refuses what is not the ledger's bytes, and a mod with nothing installed, writing nothing
    std::fs::write(&pak, b"not what was installed").unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(text(&o).contains("not readable as the install ledger has it") && !d.join("proofs.tsv").exists(), "{}", text(&o));
    std::fs::write(&toml, "[mod]\nslug = \"mod-b\"\n[proven]\nbuilds = []\n").unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(text(&o).contains("holds no file for mod_b") && std::fs::read_to_string(&toml).unwrap().contains("builds = []"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn patchday_never_calls_a_mod_proven_whose_mod_toml_it_was_not_given() {
    // mods installed on the machine, and the check run with --mod for others: their paks hold, and the verdict must not
    // say they are proven (seen dogfooding: "every installed mod is proven on it" over eight unasked owners)
    let d = scratch("patchday-unclaimed");
    let game = fake_install(&d, "6864", b"valve clip").to_string_lossy().into_owned();
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let toml = d.join("mod.toml");
    std::fs::write(&toml, "[mod]\nslug = \"other-mod\"\n[proven]\nbuilds = []\n").unwrap();
    let ts = toml.to_string_lossy().into_owned();
    let o = magician(&d, &["patchday", "--game", &game, "--mod", &ts]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(!out.contains("every installed mod is proven on it"), "{out}");
    assert!(out.contains("clear: every installed pak holds on 6864\n") && !out.contains("is proven on it") && out.contains("proofs not asked: mod_a (installed, and no mod.toml here claims it"), "{out}");
    let o = magician(&d, &["patchday", "--game", &game, "--mod", &ts, "--json"]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("\"not_installed\":[\"other-mod\"],\"unclaimed\":[\"mod_a\"]"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn patchday_says_per_era_whether_the_engine_changed_too() {
    let d = scratch("patchday-engine");
    let game = fake_install(&d, "6864", b"valve clip");
    let g = game.to_string_lossy().into_owned();
    let bin = game.join("bin").join("win64");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("engine2.dll"), b"engine v1").unwrap();
    std::fs::write(game.join("citadel").join("shaders_pc_dir.vpk"), b"shaders v1").unwrap();
    assert_eq!(magician(&d, &["baseline", "--game", &g]).status.code(), Some(0));
    let engine = d.join("reference").join("6864").join("engine.tsv");
    let sidecar = std::fs::read_to_string(&engine).unwrap();
    assert!(sidecar.contains("bin/win64/engine2.dll\t9\t") && sidecar.contains("citadel/shaders_pc_dir.vpk\t10\t"), "{sidecar}");
    // gameinfo.gi already mounts the addons folder and there is no stock backup: not known as shipped, said so
    assert!(sidecar.contains("citadel/gameinfo.gi\t-\t-"), "{sidecar}");
    let toml = d.join("mod.toml");
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    let ts = toml.to_string_lossy().into_owned();
    assert_eq!(magician(&d, &["prove", &ts, "--game", &g]).status.code(), Some(0));
    // a data-only patch: the clip changes, the engine does not
    std::fs::write(game.join("citadel").join("steam.inf"), "ClientVersion=6865\n").unwrap();
    vpk::write(game.join("citadel").join("pak01_dir.vpk"), &[(CLIP.to_string(), b"valve clip v2".to_vec()), ("models/heroes/x/x.vmdl_c".to_string(), b"valve model".to_vec())]).unwrap();
    let o = magician(&d, &["patchday", "--game", &g, "--mod", &ts, "--capture"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(4), "{}", text(&o));
    assert!(out.contains("engine 6864 -> 6865: data only: the same 2 executables, libraries and shader archives (1 not known as shipped on one side: citadel/gameinfo.gi)"), "{out}");
    // the engine changes too: said per file, and the verdict is the same
    std::fs::write(game.join("citadel").join("steam.inf"), "ClientVersion=6866\n").unwrap();
    std::fs::write(bin.join("engine2.dll"), b"engine v2").unwrap();
    let o = magician(&d, &["patchday", "--game", &g, "--mod", &ts, "--capture", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(4), "the engine never decides the verdict: {}", text(&o));
    assert!(out.contains("\"engine\":[{\"from\":\"6864\",\"to\":\"6866\",\"changed\":[\"bin/win64/engine2.dll\"],\"added\":[],\"removed\":[],\"unknown\":[\"citadel/gameinfo.gi\"],\"state\":\"engine-too\"}"), "{out}");
    let o = magician(&d, &["patchday", "--game", &g, "--mod", &ts]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("engine 6864 -> 6866: engine too: 1 file(s) changed, added or removed: bin/win64/engine2.dll (1 not known"),"{}", text(&o));
    // --verify-engine: proven on 6866, the engine as recorded; gameinfo.gi known on neither side is said, not a change
    assert_eq!(magician(&d, &["prove", &ts, "--game", &g]).status.code(), Some(0));
    let o = magician(&d, &["patchday", "--game", &g, "--mod", &ts, "--verify-engine", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(out.contains("\"engine_sidecar\":{\"state\":\"verified\""), "{out}");
    // a same-build engine replacement (a hotfix that keeps the build number): every proof of 6866 saw another engine,
    // so the mod is re-proven (exit 4, not broken), and the recorded sidecar is kept as it was
    let hotfix_sidecar = d.join("reference").join("6866").join("engine.tsv");
    let prior = std::fs::read(&hotfix_sidecar).unwrap();
    std::fs::write(bin.join("engine2.dll"), b"engine v3").unwrap();
    let o = magician(&d, &["patchday", "--game", &g, "--mod", &ts, "--verify-engine", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(4), "{}", text(&o));
    assert!(out.contains("\"engine_sidecar\":{\"state\":\"stale\"") && out.contains("\"reprove\":[\"mod-a\"]"), "{out}");
    assert_eq!(std::fs::read(hotfix_sidecar).unwrap(), prior);
    // without the switch nothing is measured: the sidecar is only present
    let o = magician(&d, &["patchday", "--game", &g, "--mod", &ts, "--json"]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("\"engine_sidecar\":{\"state\":\"present\""), "{}", text(&o));
    // an era captured before the sidecar existed: no record, never a guess
    std::fs::remove_file(&engine).unwrap();
    let o = magician(&d, &["patchday", "--game", &g, "--mod", &ts]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("engine 6864 -> 6866: no engine record for build 6864"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn prove_records_the_installed_bytes_and_the_evidence_and_release_copies_with_pak() {
    let d = scratch("prove");
    let game = fake_install(&d, "6865", b"valve clip").to_string_lossy().into_owned();
    let toml = d.join("mod.toml");
    let ts = toml.to_string_lossy().into_owned();
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = [6861]  # filled by the harness\n").unwrap();
    let pass = d.join("pass");
    std::fs::create_dir_all(&pass).unwrap();
    std::fs::write(pass.join("index.md"), "# pass\n").unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game, "--evidence", &pass.to_string_lossy(), "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    let index_sha = sha256_hex(b"# pass\n");
    assert!(out.starts_with("{\"schema\":\"magician.prove/1\",\"mod\":\"mod-a\",\"build\":\"6865\"") && out.contains(&format!("\"evidence_sha256\":\"{index_sha}\"")), "{out}");
    assert!(out.contains("\"proven\":[\"6865\"],\"unbound\":[\"6861\"]"), "{out}");
    let ledger = std::fs::read_to_string(d.join("proofs.tsv")).unwrap();
    let pak = PathBuf::from(&game).join("citadel").join("addons").join("pak10_dir.vpk");
    let bytes = std::fs::read(&pak).unwrap();
    let row = ledger.lines().find(|l| l.starts_with("6865\t")).unwrap_or_else(|| panic!("{ledger}"));
    let c: Vec<&str> = row.split('\t').collect();
    assert_eq!((c[3], c[4], c[5], c[6], c[8]), ("mod_a", "pak10_dir.vpk", format!("{:08x}", vpk::crc32(&bytes)).as_str(), sha256_hex(&bytes).as_str(), index_sha.as_str()), "{row}");
    assert!(c[7].ends_with("pass"), "{row}");
    assert!(std::fs::read_to_string(&toml).unwrap().contains("builds = [6861, 6865]  # filled by the harness"));
    // proving the same bytes again records nothing new
    let o = magician(&d, &["prove", &ts, "--game", &game, "--evidence", &pass.to_string_lossy(), "--date", "2026-11-24"]);
    assert!(text(&o).contains("of build 6865 (2026-11-24) recorded in"), "a new date is a new row of the same proof: {}", text(&o));
    let again = magician(&d, &["prove", &ts, "--game", &game, "--evidence", &pass.to_string_lossy(), "--date", "2026-11-24"]);
    assert!(text(&again).contains("was already in"), "{}", text(&again));
    // a release copy proven earlier, by its bytes: the installed pak is not that one
    let old = d.join("release").join("pak10_dir.vpk");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    vpk::write(&old, &[(CLIP.to_string(), b"the earlier clip".to_vec())]).unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game, "--build", "6861", "--date", "2026-11-18", "--pak", &old.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("note: build 6861 is not the installed build 6865") && text(&o).contains("these bytes are proven on 6861"), "{}", text(&o));
    // the installed bytes are not proven on 6861 by it
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let o = magician(&d, &["patchday", "--game", &game, "--mod", &ts]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("its installed bytes proven on 1 of 1 builds on record (6865); 6861 (claimed for other bytes or never recorded)"), "{}", text(&o));
    // an evidence folder that is not there is a usage error, nothing written
    let before = std::fs::read_to_string(d.join("proofs.tsv")).unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game, "--evidence", &d.join("nope").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert_eq!(std::fs::read_to_string(d.join("proofs.tsv")).unwrap(), before);
    let _ = std::fs::remove_dir_all(&d);
}

const SKEL: &str = "models/heroes/x/x.vnmskel_c";
const MODEL: &str = "models/heroes/x/x.vmdl_c";

/// A compiled resource whose DATA block is this KV3 text.
fn kv3_file(text: &str) -> Vec<u8> {
    resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&resource::kv3::parse_text(text).unwrap()))])
}

/// `fake_install` on `build` with Valve's skeleton for hero x (`bones`), the model that names it and the clip, and an
/// installed pak of mod_a that replaces the model and the clip.
fn fake_rig_install(root: &Path, build: &str, bones: &[&str], valve_clip: &[u8]) -> PathBuf {
    let game = fake_install(root, build, valve_clip);
    let citadel = game.join("citadel");
    let skel = kv3_file(&format!("{{ m_boneIDs = [ {} ] }}", bones.iter().map(|b| format!("\"{b}\"")).collect::<Vec<_>>().join(", ")));
    let model = |name: &str| kv3_file(&format!("{{ m_name = \"{name}\" m_vecNmSkeletonRefs = [ \"models/heroes/x/x.vnmskel\" ] }}"));
    let clip = |name: &str| kv3_file(&format!("{{ m_name = \"{name}\" }}"));
    vpk::write(citadel.join("pak01_dir.vpk"), &[(CLIP.to_string(), clip(&String::from_utf8_lossy(valve_clip))), (MODEL.to_string(), model("valve")), (SKEL.to_string(), skel)]).unwrap();
    let pak = citadel.join("addons").join("pak10_dir.vpk");
    vpk::write(&pak, &[(CLIP.to_string(), clip("ours")), (MODEL.to_string(), model("ours"))]).unwrap();
    let crc = vpk::crc32(&std::fs::read(&pak).unwrap());
    std::fs::write(citadel.join("addons").join(".magician-installed.tsv"), format!("pak10_dir.vpk\t{crc:08x}\tmod_a\n")).unwrap();
    game
}

/// `check --json` on the mod, its exit code and its document with the scratch folder's paths taken out.
fn check_doc(d: &Path, ts: &str, game: &str) -> (Option<i32>, String) {
    let o = magician(d, &["check", ts, "--game", game, "--light", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).trim_end().to_string();
    assert_eq!(out.lines().count(), 1, "one document: {}", text(&o));
    let root = d.to_string_lossy().replace('\\', "\\\\");
    let doc = out.replace(&root, "<scratch>").replace("\\\\", "/");
    println!("check --json, exit {:?}:\n{doc}\n", o.status.code());
    (o.status.code(), doc)
}

/// The mod names the skeleton. The fixture establishes a changed dependency, but carries no evidence that the
/// removed name is used, or that the new name is its replacement.
#[test]
fn a_skeleton_dependency_change_is_reviewable_and_can_be_reproven() {
    let d = scratch("drift-break");
    let toml = d.join("mod.toml");
    let ts = toml.to_string_lossy().into_owned();
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    let game = fake_rig_install(&d, "6864", &["pelvis", "spine_1", "head"], b"valve clip").to_string_lossy().into_owned();
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    assert_eq!(magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-20"]).status.code(), Some(0));
    // In 6865 one name disappears and a different name appears.
    fake_rig_install(&d, "6865", &["pelvis", "spine_1_renamed", "head"], b"valve clip");
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let o = magician(&d, &["lint", &PathBuf::from(&game).join("citadel").join("addons").join("pak10_dir.vpk").to_string_lossy(), "--game", &game, "--json"]);
    assert_eq!(o.status.code(), Some(0), "lint alone sees nothing broken: {}", text(&o));
    let (code, doc) = check_doc(&d, &ts, &game);
    assert_eq!(code, Some(4), "{doc}");
    assert!(doc.contains("\"verdict\":\"re-prove\"") && doc.contains("\"problems\":0,\"changed\":0,\"rig\":1,\"dependencies\":1"), "{doc}");
    let pak = PathBuf::from(&game).join("citadel/addons/pak10_dir.vpk");
    let drift = magician(&d, &["drift", &pak.to_string_lossy(), "--from", "6864", "--game", &game, "--json"]);
    let drift_text = text(&drift);
    assert_eq!(drift.status.code(), Some(4), "{drift_text}");
    assert!(drift_text.contains("bone 'spine_1' absent") && drift_text.contains("\"consumers\":[\"models/heroes/x/x.vmdl_c\"]"), "{drift_text}");
    let o = magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-26"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let (code, doc) = check_doc(&d, &ts, &game);
    assert_eq!(code, Some(0), "{doc}");
    assert!(doc.contains("\"step\":\"proof\",\"state\":\"current\",\"proven\":[\"6864\",\"6865\"]"), "{doc}");
    let _ = std::fs::remove_dir_all(&d);

    // A re-prove and nothing else (Valve changed the clip the mod replaces): exit 4, and the proof answers it.
    let d = scratch("drift-reprove");
    let toml = d.join("mod.toml");
    let ts = toml.to_string_lossy().into_owned();
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    let bones = ["pelvis", "spine_1", "head"];
    let game = fake_rig_install(&d, "6864", &bones, b"valve clip v1").to_string_lossy().into_owned();
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    assert_eq!(magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-20"]).status.code(), Some(0));
    fake_rig_install(&d, "6865", &bones, b"valve clip v2");
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let (code, doc) = check_doc(&d, &ts, &game);
    assert_eq!(code, Some(4), "{doc}");
    assert!(doc.contains("\"verdict\":\"re-prove\"") && doc.contains("{\"step\":\"drift\",\"state\":\"re-prove\",\"from\":\"6864\",\"to\":\"6865\",\"problems\":0,\"changed\":1,"), "{doc}");
    let o = magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-26", "--json"]);
    assert_eq!(o.status.code(), Some(0), "a re-prove is what a proof answers: {}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("\"drift\":{\"from\":\"6864\",\"to\":\"6865\",\"state\":\"re-prove\",\"changed\":1,\"rig\":0}"), "{}", text(&o));
    let (code, doc) = check_doc(&d, &ts, &game);
    assert_eq!(code, Some(0), "{doc}");
    assert!(doc.contains("\"verdict\":\"ok\"") && doc.contains("{\"step\":\"drift\",\"state\":\"current\",\"from\":\"6864\",\"to\":\"6865\",\"proven_here\":true,\"compared\":\"re-prove\",\"problems\":0,\"changed\":1,"), "{doc}");
    let o = magician(&d, &["patchday", "--game", &game, "--mod", &ts, "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(out.contains("\"owner\":\"mod_a\",\"state\":\"ok\",\"from\":\"6864\",\"note\":null,\"proven_here\":true") && out.contains("\"verdict\":{\"state\":\"clear\""), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

fn sha256_hex(b: &[u8]) -> String {
    grade::sha256::hex(b)
}

#[test]
fn lint_and_drift_print_one_json_document() {
    let d = scratch("json");
    let game = fake_install(&d, "6864", b"valve clip").to_string_lossy().into_owned();
    let pak = PathBuf::from(&game).join("citadel").join("addons").join("pak10_dir.vpk");
    let o = magician(&d, &["lint", &pak.to_string_lossy(), "--game", &game, "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("{\"schema\":\"magician.lint/1\",\"vpk\":\"pak10_dir.vpk\",\"build\":\"6864\""), "{}", text(&o));
    assert_eq!(out.trim_end().lines().count(), 1, "{out}");
    assert_eq!(o.status.code(), Some(if out.contains("\"errors\":0,") { 0 } else { 1 }), "the exit code follows the error count");
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let o = magician(&d, &["drift", &pak.to_string_lossy(), "--from", "6864", "--game", &game, "--json"]);
    assert_eq!(o.status.code(), Some(0), "nothing changed: clean: {}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("{\"schema\":\"magician.drift/1\",\"from\":\"6864\",\"to\":\"6864\""));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_policy_comes_from_the_flag_the_environment_or_the_config_and_a_bad_one_is_a_usage_error() {
    let d = scratch("policy");
    let good = d.join("house.toml");
    std::fs::write(&good, "# a stricter house line\n[fair_play]\nhitbox_egregious_units = 15\n").unwrap();
    let bad = d.join("bad.toml");
    std::fs::write(&bad, "[fair_play]\nhitbox_units = 3\n").unwrap();
    let run = |args: &[&str], env: Option<&PathBuf>, config: Option<&PathBuf>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_magician"));
        c.args(args).env("MAGICIAN_REFERENCE", d.join("reference")).env("MAGICIAN_CONFIG", d.join("config.txt")).env_remove("MAGICIAN_POLICY");
        std::fs::write(d.join("config.txt"), config.map(|p| format!("policy = {}\n", p.display())).unwrap_or_default()).unwrap();
        if let Some(p) = env {
            c.env("MAGICIAN_POLICY", p);
        }
        c.output().unwrap()
    };
    // built-in: every key a default
    let o = run(&["policy"], None, None);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("policy\t-\tbuilt-in") && out.contains("fair_play.hitbox_egregious_units\t18\tdefault"), "{out}");
    // the flag, the environment and the config file each select it, in that order
    let g = good.to_string_lossy().into_owned();
    for (args, env, config, source) in [
        (vec!["policy", "--policy", g.as_str()], None, None, "--policy"),
        (vec!["policy"], Some(&good), None, "MAGICIAN_POLICY"),
        (vec!["policy"], None, Some(&good), "config (policy)"),
        (vec!["policy", "--policy", g.as_str()], Some(&bad), Some(&bad), "--policy"),
    ] {
        let o = run(&args, env, config);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert_eq!(o.status.code(), Some(0), "{source}: {}", String::from_utf8_lossy(&o.stderr));
        assert!(out.contains(&format!("\t{source}\n")) && out.contains("fair_play.hitbox_egregious_units\t15\thouse.toml line 3"), "{source}: {out}");
    }
    // an unknown key is refused with its line and name, through any route, by every command that reads a policy
    for (args, env) in [(vec!["policy", "--policy", bad.to_str().unwrap()], None), (vec!["rubric"], Some(&bad)), (vec!["lint", "x.vpk"], Some(&bad))] {
        let o = run(&args, env, None);
        let err = String::from_utf8_lossy(&o.stderr).into_owned();
        assert_eq!(o.status.code(), Some(2), "{args:?}: {err}");
        assert!(err.contains("bad.toml line 2: unknown key fair_play.hitbox_units"), "{args:?}: {err}");
    }
    // a policy that names a file that is not there is refused, not ignored
    let o = run(&["policy"], Some(&d.join("missing.toml")), None);
    assert_eq!(o.status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&d);
}

const EVTS: &str = "soundevents/hero/lash.vsndevts_c";

/// A compiled sound event file holding one event at `volume`.
fn events(volume: f64) -> Vec<u8> {
    let v = resource::kv3::parse_text(&format!("{{ Lash.A1.GroundStrike.Explosion = {{ base = \"Base.Ability\" volume = {volume} vsnd_files = [ ] vsnd_duration = 2.0 }} }}")).unwrap();
    resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&v))])
}

#[test]
fn install_stops_on_fair_play_only_when_enforced_and_on_any_other_error_always() {
    let d = scratch("enforce");
    let game = fake_install(&d, "6864", b"valve clip");
    let citadel = game.join("citadel");
    // Valve's sound event, and a fair-play-only mod that plays it 7 dB quieter (M063: a weakened gameplay cue)
    vpk::write(citadel.join("pak01_dir.vpk"), &[(CLIP.to_string(), b"valve clip".to_vec()), (EVTS.to_string(), events(3.0)), ("materials/x/broken.vmat_c".to_string(), resource::synth(&[]))]).unwrap();
    let quiet = d.join("pak20_dir.vpk");
    vpk::write(&quiet, &[(EVTS.to_string(), events(-4.0))]).unwrap();
    // and a mod whose only error is not fair play: a replaced material naming a texture nobody ships
    let broken = d.join("pak21_dir.vpk");
    vpk::write(&broken, &[("materials/x/broken.vmat_c".to_string(), resource::synth(&["materials/x/nowhere_color.vtex"]))]).unwrap();
    let strict = d.join("strict.toml");
    std::fs::write(&strict, "[fair_play]\nenforce = true\n").unwrap();
    let g = game.to_string_lossy().into_owned();
    let run = |args: &[&str], policy: Option<&PathBuf>| {
        let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        a.extend(["--game".into(), g.clone()]);
        if a[0].ends_with("install") {
            a.push("--ignore-game".into()); // the seat is install's and uninstall's; lint has none
        }
        if let Some(p) = policy {
            a.extend(["--policy".into(), p.to_string_lossy().into_owned()]);
        }
        let a: Vec<&str> = a.iter().map(String::as_str).collect();
        magician(&d, &a)
    };
    let installed = |name: &str| citadel.join("addons").join(name).is_file();
    let q = quiet.to_string_lossy().into_owned();

    // lenient (the default): the M063 is a warning; lint is clean and install goes ahead
    let o = run(&["lint", &q], None);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("warn  M063"), "{}", text(&o));
    let o = run(&["install", &q, "--mod", "quiet"], None);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(installed("pak20_dir.vpk"));
    assert_eq!(run(&["uninstall", "pak20_dir.vpk"], None).status.code(), Some(0));
    assert!(!installed("pak20_dir.vpk"));

    // enforced: the same finding is an error; lint exits 1 and install refuses with nothing changed
    let o = run(&["lint", &q], Some(&strict));
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("error M063"), "{}", text(&o));
    let o = run(&["install", &q, "--mod", "quiet"], Some(&strict));
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(!installed("pak20_dir.vpk"), "a refusal installs nothing");

    // the same pak in its mod's folder: the finding its author accepted per site in addon/magician.allow is allowed,
    // by lint and by install, as `check` allows it, with no --allow (Venator's M152 and M062 read as fresh warnings at
    // install on 6909, and an enforced policy would have refused the pak)
    let m = d.join("quiet-skin");
    std::fs::create_dir_all(m.join("addon")).unwrap();
    std::fs::write(m.join("mod.toml"), "[mod]\nslug = \"quiet-skin\"\n").unwrap();
    std::fs::write(m.join("addon").join("magician.allow"), format!("M063\t{EVTS}\t*\tthe design: the quiet is the joke\n")).unwrap();
    let mq = m.join("pak20_dir.vpk");
    std::fs::copy(&quiet, &mq).unwrap();
    let mq = mq.to_string_lossy().into_owned();
    let o = run(&["lint", &mq], Some(&strict));
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("allowances: 1 from ") && text(&o).contains("1 allowed"), "{}", text(&o));
    let o = run(&["install", &mq, "--mod", "quiet_skin"], Some(&strict));
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(run(&["uninstall", "pak20_dir.vpk"], None).status.code(), Some(0));
    // and from elsewhere, install's --project names the mod
    let p = m.to_string_lossy().into_owned();
    assert_eq!(run(&["install", &q, "--mod", "quiet_skin", "--project", &p], Some(&strict)).status.code(), Some(0));
    assert_eq!(run(&["uninstall", "pak20_dir.vpk"], None).status.code(), Some(0));
    // an --allow given wins: the mod's file is not read
    let empty = d.join("empty.allow");
    std::fs::write(&empty, "").unwrap();
    assert_eq!(run(&["lint", &mq, "--allow", &empty.to_string_lossy()], Some(&strict)).status.code(), Some(1));

    // an error that is not fair play is refused under either policy
    let b = broken.to_string_lossy().into_owned();
    for policy in [None, Some(&strict)] {
        let o = run(&["install", &b, "--mod", "broken"], policy);
        assert_eq!(o.status.code(), Some(3), "{policy:?}: {}", text(&o));
        assert!(!installed("pak21_dir.vpk"));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_refused_init_leaves_nothing_and_two_versions_of_a_download_get_two_folders() {
    let d = scratch("init-downloads");
    let pak = |b: &[u8]| {
        let p = d.join("tmp_dir.vpk");
        vpk::write(&p, &[("sounds/a.vsnd_c".to_string(), b.to_vec())]).unwrap();
        std::fs::read(&p).unwrap()
    };
    let (five, six) = (d.join("skin_1.0.5.zip"), d.join("skin_1.0.6.zip"));
    std::fs::write(&five, zip(&[("pak10_dir.vpk", &pak(b"five"))])).unwrap();
    std::fs::write(&six, zip(&[("pak10_dir.vpk", &pak(b"six"))])).unwrap();
    let (a, b, both) = (five.to_string_lossy().into_owned(), six.to_string_lossy().into_owned(), d.join("both"));
    let o = magician(&d, &["init", &a, &b, "--out", &both.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(text(&o).contains("nothing written") && !both.exists(), "{}", text(&o));
    for (z, folder) in [(&a, "skin-1-0-5"), (&b, "skin-1-0-6")] {
        let o = magician(&d, &["init", z]);
        assert_eq!(o.status.code(), Some(0), "{}", text(&o));
        assert!(d.join(folder).join("mod.toml").is_file() && d.join(folder).join("pak10_dir.vpk").is_file(), "{}", text(&o));
    }
    // a download goes to init, and check says so
    let o = magician(&d, &["check", &a]);
    assert!(o.status.code() == Some(2) && text(&o).contains("magician init"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

/// A zip of stored members, as any zip tool writes one.
fn zip(members: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut body, mut dir) = (Vec::new(), Vec::new());
    for (name, data) in members {
        let at = body.len() as u32;
        let mut h = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        h.extend(vpk::crc32(data).to_le_bytes());
        h.extend((data.len() as u32).to_le_bytes());
        h.extend((data.len() as u32).to_le_bytes());
        h.extend((name.len() as u16).to_le_bytes());
        h.extend([0, 0]);
        body.extend([b"PK\x03\x04".as_slice(), &h, name.as_bytes(), data].concat());
        dir.extend([b"PK\x01\x02\x14\0".as_slice(), &h, &[0; 10], &at.to_le_bytes(), name.as_bytes()].concat());
    }
    let (at, len, n) = (body.len() as u32, dir.len() as u32, members.len() as u16);
    [body, dir, b"PK\x05\x06\0\0\0\0".to_vec(), n.to_le_bytes().to_vec(), n.to_le_bytes().to_vec(), len.to_le_bytes().to_vec(), at.to_le_bytes().to_vec(), vec![0, 0]].concat()
}

#[test]
fn an_addon_is_one_folder_name_and_its_compiler_marker_a_bin_of_the_csdk() {
    let d = scratch("addon-names");
    let csdk = d.join("csdk");
    std::fs::create_dir_all(csdk.join("content").join("citadel_addons").join("a")).unwrap();
    std::fs::create_dir_all(csdk.join("game").join("citadel_addons")).unwrap();
    std::fs::create_dir_all(csdk.join("game").join("bin").join("win64")).unwrap();
    std::fs::create_dir_all(d.join("elsewhere")).unwrap();
    let c = csdk.to_string_lossy().into_owned();
    let out = d.join("o").join("pak10_dir.vpk").to_string_lossy().into_owned();
    let elsewhere = d.join("elsewhere").to_string_lossy().into_owned();
    // an unset variable, a path out of the CSDK, a walk up it: refused before a lock or log is written anywhere
    for addon in ["", "..", elsewhere.as_str(), "a/../..", r"a\..\..", "no/such"] {
        let o = magician(&d, &["build", addon, &out, "--csdk", &c, "--no-compile"]);
        assert_eq!(o.status.code(), Some(2), "build {addon:?}: {}", text(&o));
        assert!(text(&o).contains("an addon is one folder name"), "build {addon:?}: {}", text(&o));
        // sign takes a folder by path on purpose; a name that is not one is still one folder of the CSDK
        if !std::path::Path::new(addon).is_dir() {
            let o = magician(&d, &["sign", addon, "--csdk", &c, "--dry-run"]);
            assert_eq!(o.status.code(), Some(2), "sign {addon:?}: {}", text(&o));
            assert!(text(&o).contains("an addon is one folder name"), "sign {addon:?}: {}", text(&o));
        }
    }
    assert!(!csdk.join("game").join("citadel_addons").join(".magician-build.lock").exists() && !d.join("elsewhere").join(".magician-build.lock").exists());
    // the addon's own .magician-compiler can name a bin folder of the CSDK, never a path to an executable elsewhere
    std::fs::write(csdk.join("content").join("citadel_addons").join("a").join(".magician-compiler"), &elsewhere).unwrap();
    let o = magician(&d, &["build", "a", &out, "--csdk", &c, "--no-compile"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("must be the name of a folder in the CSDK"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_release_whose_grade_cannot_run_says_so_and_never_reports_an_old_one() {
    let d = scratch("release-sub");
    let game = fake_install(&d, "6864", b"valve clip").to_string_lossy().into_owned();
    let csdk = d.join("csdk");
    let src = csdk.join("content").join("citadel_addons").join("a").join("particles");
    let built = csdk.join("game").join("citadel_addons").join("a").join("particles");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&built).unwrap();
    std::fs::create_dir_all(csdk.join("game").join("bin").join("win64")).unwrap();
    std::fs::write(src.join("x.vpcf"), "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} -->\n{ }\n").unwrap();
    std::fs::write(built.join("x.vpcf_c"), resource::synth(&[])).unwrap();
    let out = d.join("out");
    std::fs::create_dir_all(&out).unwrap();
    // a previous release's record beside the pak
    std::fs::write(out.join("grade.json"), "{\"schema\":\"magician.grade/3\",\"label\":\"an old grade\"}\n").unwrap();
    let pak = out.join("pak10_dir.vpk").to_string_lossy().into_owned();
    let o = magician(&d, &["release", "a", "--hero", "hero_lash", "--csdk", &csdk.to_string_lossy(), "--no-compile", "--out", &pak, "--game", &game, "--json"]);
    // there is no Source 2 Viewer here, so grade cannot read the hero: the release says that, exit 2
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("`magician grade` did not run (exit 2)"), "{}", text(&o));
    assert!(!String::from_utf8_lossy(&o.stdout).contains("an old grade") && !out.join("grade.json").exists(), "the old record is gone, not passed off as this run's");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn build_json_is_one_document_whether_the_sources_compile_or_not() {
    let d = scratch("build-json");
    let game = fake_install(&d, "6864", b"valve clip").to_string_lossy().into_owned();
    let csdk = d.join("csdk");
    let src = csdk.join("content").join("citadel_addons").join("a").join("particles");
    let built = csdk.join("game").join("citadel_addons").join("a").join("particles");
    let bin = csdk.join("game").join("bin").join("win64");
    for dir in [&src, &built, &bin] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let text_source = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} -->\n{ }\n";
    std::fs::write(src.join("x.vpcf"), text_source).unwrap();
    std::fs::write(built.join("x.vpcf_c"), resource::synth(&[])).unwrap();
    let pak = d.join("out").join("pak10_dir.vpk").to_string_lossy().into_owned();
    let c = csdk.to_string_lossy().into_owned();
    let args = |extra: &[&str]| -> Vec<String> { ["build", "a", &pak, "--csdk", &c, "--game", &game, "--json"].iter().chain(extra).map(|a| a.to_string()).collect() };
    let run = |a: Vec<String>| magician(&d, &a.iter().map(String::as_str).collect::<Vec<_>>());
    let o = run(args(&["--no-compile"]));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("{\"schema\":\"magician.build/1\"") && out.trim_end().lines().count() == 1, "{}", text(&o));
    assert!(out.contains("\"ran\":false") && out.contains("\"files\":1") && out.contains("\"lint\":{\"schema\":\"magician.lint/1\""), "{out}");
    assert_eq!(o.status.code(), Some(if out.contains("\"ok\":true") { 0 } else { 1 }), "{out}");
    // a source the compiler can't read stops it, and the document says which: nothing is run to find that one out
    std::fs::write(bin.join("resourcecompiler.exe"), b"never run").unwrap();
    std::fs::write(src.join("x.vpcf"), format!("\u{feff}{text_source}")).unwrap();
    let o = run(args(&[]));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(out.starts_with("{\"schema\":\"magician.build/1\"") && out.contains("\"ok\":false") && out.contains("\"byte_order_marks\":[\"particles/x.vpcf\"]"), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("magician: 1 source file(s) start with a UTF-8 byte-order mark"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn scene_make_with_an_empty_out_touches_nothing_in_the_working_folder() {
    let d = scratch("scene-empty-out");
    let valve = scene(&[(".vmap_c", "map"), ("/entities/default_ents.vents_c", "valve lump")]);
    let game = fake_game(&d, &valve);
    let ours = d.join("lash.vpk");
    vpk::write(&ours, &scene(&[(".vmap_c", "map"), ("/entities/default_ents.vents_c", "OUR lump")])).unwrap();
    let work = d.join("work");
    std::fs::create_dir_all(work.join("files")).unwrap();
    std::fs::write(work.join("files").join("keep.txt"), "someone's").unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(["scene", "make", &ours.to_string_lossy(), "--out", "", "--game", &game.to_string_lossy()])
        .current_dir(&work)
        .env("MAGICIAN_REFERENCE", d.join("reference"))
        .env("MAGICIAN_CONFIG", d.join("config.txt"))
        .env_remove("MAGICIAN_POLICY")
        .env_remove("MAGICIAN_MARK_SECRET")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("--out names no folder"), "{}", text(&o));
    assert!(work.join("files").join("keep.txt").exists() && !work.join("scene-patch.txt").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn json_is_one_document_even_when_the_command_stops() {
    let d = scratch("json-errors");
    for (args, code) in [(&["drift", "x.vpk", "--from", "1", "--json"][..], 2), (&["lint", "x.vpk", "--deeep", "--json"], 2), (&["lint", "x.vpk", "--game", "--json"], 2), (&["grade", "x.vpk", "--json"], 2)] {
        let o = magician(&d, args);
        let out = String::from_utf8_lossy(&o.stdout).into_owned();
        assert_eq!(o.status.code(), Some(code), "{args:?}: {}", text(&o));
        assert_eq!(out.trim_end().lines().count(), 1, "{args:?}: one document: {out}");
        assert!(out.starts_with("{\"schema\":\"magician.error/1\",\"command\":") && out.contains(&format!("\"exit\":{code},\"kind\":\"usage\",\"error\":\"")), "{args:?}: {out}");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.starts_with("magician: "), "the reason is on stderr as before: {err}");
    }
    // without --json, stdout stays empty on a stop
    assert!(magician(&d, &["drift", "x.vpk", "--from", "1"]).stdout.is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn patchday_follows_a_pak_a_mod_manager_renamed() {
    let d = scratch("patchday-renamed");
    let game = fake_install(&d, "6864", b"valve clip");
    assert_eq!(magician(&d, &["baseline", "--game", &game.to_string_lossy()]).status.code(), Some(0));
    let toml = d.join("mod.toml");
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    assert_eq!(magician(&d, &["prove", &toml.to_string_lossy(), "--game", &game.to_string_lossy()]).status.code(), Some(0));
    // Deadlock Mod Manager renumbers the addons folder: our pak10 is pak03 now, same bytes, so the same proof
    let addons = game.join("citadel").join("addons");
    std::fs::rename(addons.join("pak10_dir.vpk"), addons.join("pak03_dir.vpk")).unwrap();
    let o = magician(&d, &["patchday", "--game", &game.to_string_lossy(), "--mod", &toml.to_string_lossy(), "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "the pak is there, under another name: {}", text(&o));
    assert!(out.contains("{\"name\":\"pak03_dir.vpk\",") && out.contains("\"state\":\"installed\",\"moved_from\":\"pak10_dir.vpk\"}"), "{out}");
    // read only: the ledger keeps its name until the next install or uninstall
    assert!(std::fs::read_to_string(addons.join(".magician-installed.tsv")).unwrap().starts_with("pak10_dir.vpk\t"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn patchday_checks_a_pak_magician_never_installed() {
    let d = scratch("patchday-others");
    // the mods of the folder it runs in are none: without this it finds the ones other tests are making beside it
    std::fs::create_dir_all(d.join("mods")).unwrap();
    std::fs::write(d.join("config.txt"), format!("mods = {}\n", d.join("mods").display())).unwrap();
    let run = |game: &Path, json: bool| {
        let g = game.to_string_lossy().into_owned();
        let args = ["patchday", "--game", &g, "--json"];
        let o = magician_in(&d, &d, &args[..if json { 4 } else { 3 }]);
        (o.status.code(), text(&o))
    };
    let base = |game: &Path| assert_eq!(magician(&d, &["baseline", "--game", &game.to_string_lossy()]).status.code(), Some(0));
    // a mod somebody copied in by hand: no ledger here says anything of it
    let game = fake_install(&d, "6864", b"valve clip v1");
    let addons = game.join("citadel").join("addons");
    std::fs::remove_file(addons.join(".magician-installed.tsv")).unwrap();
    base(&game);
    let (code, out) = run(&game, false);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("1 more pak(s) that something else put there: pak10_dir.vpk") && out.contains("6864 is the only build on record"), "{out}");
    // Valve changes the file it replaces: it loads, and somebody should look
    let game = fake_install(&d, "6865", b"valve clip v2");
    std::fs::remove_file(addons.join(".magician-installed.tsv")).unwrap();
    base(&game);
    let (code, out) = run(&game, false);
    assert_eq!(code, Some(4), "{out}");
    assert!(out.contains("pak10_dir.vpk: RE-PROVE (compared from 6864)") && out.contains("look at it in game") && !out.contains("magician prove"), "{out}");
    assert!(run(&game, true).1.contains("\"others\":[\"pak10_dir.vpk\"]"));
    // the same mod in a mod manager's profile, a folder that gameinfo.gi mounts by itself
    let profile = addons.join("profile_show");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::rename(addons.join("pak10_dir.vpk"), profile.join("pak10_dir.vpk")).unwrap();
    let gi = game.join("citadel").join("gameinfo.gi");
    let stock = std::fs::read_to_string(&gi).unwrap();
    std::fs::write(&gi, stock.replace("citadel/addons", "citadel/addons/profile_show")).unwrap();
    let (code, out) = run(&game, false);
    assert_eq!(code, Some(4), "{out}");
    assert!(out.contains("mounts citadel/addons/profile_show (another tool's)") && out.contains("profile_show/pak10_dir.vpk: RE-PROVE"), "{out}");
    // the update put the stock file back: nothing is mounted, and that is what is wrong
    std::fs::write(&gi, stock.replace("\t\t\tGame\tcitadel/addons\n", "")).unwrap();
    let (code, out) = run(&game, false);
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("addons search path MISSING") && out.contains("profile_show/pak10_dir.vpk: RE-PROVE"), "{out}");
    // a game with no mods at all has nothing wrong with it
    std::fs::remove_dir_all(&profile).unwrap();
    let (code, out) = run(&game, false);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("no mod to mount"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn patchday_reports_a_pak_that_does_not_read_as_broken_and_finishes() {
    let d = scratch("patchday-damaged");
    let game = fake_install(&d, "6864", b"valve clip");
    assert_eq!(magician(&d, &["baseline", "--game", &game.to_string_lossy()]).status.code(), Some(0));
    std::fs::write(game.join("citadel").join("addons").join("pak10_dir.vpk"), b"not a pak any more").unwrap();
    let o = magician(&d, &["patchday", "--game", &game.to_string_lossy(), "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(1), "broken, not a usage error: {}", text(&o));
    assert!(out.starts_with("{\"schema\":\"magician.patchday/1\"") && out.contains("\"verdict\":{\"state\":\"broken\""), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn patchday_with_no_baseline_says_so_in_one_document_and_writes_nothing_without_capture() {
    let d = scratch("patchday-nobase");
    let game = fake_install(&d, "6864", b"valve clip");
    let o = magician(&d, &["patchday", "--game", &game.to_string_lossy(), "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert_eq!(out.trim_end().lines().count(), 1, "{out}");
    assert!(out.contains("\"state\":\"missing\"") && out.contains("\"verdict\":{\"state\":\"broken\"") && out.contains("\"next\":[\"magician patchday --capture\"]"), "{out}");
    assert!(!d.join("reference").join("6864").join("baseline.tsv").exists(), "a check without --capture writes no baseline");
    let o = magician(&d, &["patchday", "--game", &game.to_string_lossy(), "--capture", "--json"]);
    assert!(d.join("reference").join("6864").join("baseline.tsv").is_file(), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn global_options_may_come_before_the_command() {
    let d = scratch("global-first");
    let o = magician(&d, &["--no-cache", "rules", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("{\"schema\":\"magician.rules/1\""));
    let r = d.join("elsewhere").to_string_lossy().into_owned();
    let o = magician(&d, &["--reference", &r, "paths"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains(&format!("reference\t{r}\t")), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_reader_that_stops_reading_does_not_crash_the_command() {
    use std::io::BufRead;
    let d = scratch("pipe");
    // far more listing than a pipe buffers, so the command is still writing when the reader leaves
    let files: Vec<(String, Vec<u8>)> = (0..20000).map(|i| (format!("materials/many/file_{i:05}.vmat_c"), vec![b'x'])).collect();
    let pak = d.join("pak10_dir.vpk");
    vpk::write(&pak, &files).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(["ls", &pak.to_string_lossy()])
        .env("MAGICIAN_REFERENCE", d.join("reference"))
        .env("MAGICIAN_CONFIG", d.join("config.txt"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap();
    assert!(first.starts_with("materials/many/file_00000.vmat_c"), "{first}");
    // the reader is dropped here, as `| head -1` closes the pipe
    let o = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert_eq!(o.status.code(), Some(0), "the command's own exit code, not a panic's: {err}");
    assert!(!err.contains("panicked") && !err.contains("failed printing"), "{err}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_output_file_that_cannot_be_written_fails_the_command() {
    let d = scratch("jsonout");
    let game = fake_install(&d, "6864", b"valve clip").to_string_lossy().into_owned();
    let pak = PathBuf::from(&game).join("citadel").join("addons").join("pak10_dir.vpk").to_string_lossy().into_owned();
    let nowhere = d.join("no-such-folder").join("lint.json").to_string_lossy().into_owned();
    for flag in ["--json-out", "--findings-out"] {
        let o = magician(&d, &["lint", &pak, "--game", &game, flag, &nowhere]);
        assert_eq!(o.status.code(), Some(2), "{flag}: {}", text(&o));
        assert!(text(&o).contains(&format!("magician: {flag} {nowhere}: could not write it")), "{flag}: {}", text(&o));
    }
    let ok = d.join("lint.json");
    let o = magician(&d, &["lint", &pak, "--game", &game, "--json-out", &ok.to_string_lossy()]);
    assert!(o.status.code() != Some(2) && std::fs::read_to_string(&ok).unwrap().starts_with("{\"schema\":\"magician.lint/1\""), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_first_run_on_a_build_captures_its_baseline_only_for_this_machines_own_game() {
    let d = scratch("autobase");
    let game = fake_install(&d, "6870", b"valve clip");
    let pak = game.join("citadel").join("addons").join("pak10_dir.vpk").to_string_lossy().into_owned();
    let baseline = d.join("reference").join("6870").join("baseline.tsv");
    // a game named by the environment (a drill's copy, often): read live, nothing written
    let o = magician(&d, &["lint", &pak, "--game", &game.to_string_lossy()]);
    assert!(o.status.code() != Some(2) && !baseline.exists(), "{}", text(&o));
    // the game the config file names is this machine's own: its first run on the build captures the baseline
    std::fs::write(d.join("config.txt"), format!("game = {}\n", game.display())).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_magician"))
            .args(["lint", &pak])
            .env("MAGICIAN_REFERENCE", d.join("reference"))
            .env("MAGICIAN_CONFIG", d.join("config.txt"))
            .env_remove("DEADLOCK_GAME")
            .env("MAGICIAN_NO_CACHE", "1")
            .output()
            .unwrap()
    };
    let o = run();
    assert!(o.status.code() != Some(2), "{}", text(&o));
    assert!(baseline.is_file() && baseline.with_file_name("rig.tsv").is_file(), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("first run on build 6870: captured its baseline"), "{}", text(&o));
    // and only the first
    let o = run();
    assert!(!String::from_utf8_lossy(&o.stderr).contains("captured"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

/// The binary run from `cwd`, with the scratch reference, config and game of `d`.
fn magician_in(d: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(args)
        .current_dir(cwd)
        .env("MAGICIAN_REFERENCE", d.join("reference"))
        .env("MAGICIAN_CONFIG", d.join("config.txt"))
        .env("DEADLOCK_GAME", d.join("game"))
        .env("MAGICIAN_NO_CACHE", "1")
        .env_remove("MAGICIAN_POLICY")
        .env_remove("MAGICIAN_MARK_SECRET")
        .output()
        .unwrap()
}

const HEROES_VDATA: &str = "{ hero_base = { } hero_x = { m_bDisabled = false m_strModelName = \"models/heroes/x/x.vmdl\" } hero_lash = { m_strModelName = \"models/heroes_wip/lash/lash.vmdl\" } }";

/// `fake_install` with a heroes.vdata in Valve's archive, so heroes can be named and inferred.
fn fake_install_with_heroes(root: &Path, build: &str) -> PathBuf {
    let game = fake_install(root, build, b"valve clip");
    let heroes = resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&resource::kv3::parse_text(HEROES_VDATA).unwrap()))]);
    vpk::write(game.join("citadel").join("pak01_dir.vpk"), &[(CLIP.to_string(), b"valve clip".to_vec()), ("models/heroes/x/x.vmdl_c".to_string(), b"valve model".to_vec()), ("scripts/heroes.vdata_c".to_string(), heroes)]).unwrap();
    game
}

#[test]
fn new_scaffolds_a_mod_from_the_games_own_data_and_never_over_a_folder() {
    let d = scratch("new");
    let game = fake_install_with_heroes(&d, "6868");
    // the hero's compiled model names its skeleton, as Valve's do
    let heroes = resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&resource::kv3::parse_text(HEROES_VDATA).unwrap()))]);
    let model = resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&resource::kv3::parse_text("{ m_vecNmSkeletonRefs = [ \"models/heroes/x/x.vnmskel\" ] }").unwrap()))]);
    vpk::write(game.join("citadel").join("pak01_dir.vpk"), &[(CLIP.to_string(), b"valve clip".to_vec()), ("models/heroes/x/x.vmdl_c".to_string(), model), ("scripts/heroes.vdata_c".to_string(), heroes)]).unwrap();
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    let ms = mods.to_string_lossy().into_owned();
    let o = magician_in(&d, &d, &["new", "x", "--dir", &ms, "--author", "someone"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let m = mods.join("x-skin");
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains("skeleton models/heroes/x/x.vnmskel (from the compiled model)") && out.contains("magician release --out pak10_dir.vpk"), "{out}");
    let toml = std::fs::read_to_string(m.join("mod.toml")).unwrap();
    assert!(toml.contains("model    = \"models/heroes/x/x.vmdl\"") && toml.contains("skeleton = \"models/heroes/x/x.vnmskel\"") && toml.contains("hero    = \"hero_x\""), "{toml}");
    for f in ["README.md", ".gitignore", "addon/.gitignore", "addon/magician.allow", "addon/models/heroes/x/.gitignore", "addon/particles/abilities/.gitignore", "addon/sounds/.gitignore", "addon/panorama/images/.gitignore", "package/bundle.json", "package/README.template.md", "package/CHANGELOG.md", "source/ingame/scenarios/enter_x.txt", "source/ingame/scenarios/x_angles.txt"] {
        assert!(m.join(f).is_file(), "no {f}");
    }
    // nothing of Valve's: every file it wrote is text it made
    let mut all = Vec::new();
    fn walk(p: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(p).unwrap().flatten() {
            if e.path().is_dir() { walk(&e.path(), out) } else { out.push(e.path()) }
        }
    }
    walk(&m, &mut all);
    assert!(all.iter().all(|p| std::str::from_utf8(&std::fs::read(p).unwrap()).is_ok() && !p.to_string_lossy().ends_with("_c")), "{all:?}");
    // never over a folder that is there, and never inside a mod
    let o = magician_in(&d, &d, &["new", "x", "--dir", &ms]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert_eq!(magician_in(&d, &m, &["new", "x", "--slug", "other"]).status.code(), Some(3), "not inside a mod");
    assert_eq!(magician_in(&d, &d, &["new", "nobody", "--dir", &ms]).status.code(), Some(2), "a hero the game does not have");
    // a skin that began as sketches before it had a manifest: scaffolded in place, nothing of its own replaced
    let sketch = mods.join("x-sketches");
    std::fs::create_dir_all(sketch.join("docs")).unwrap();
    std::fs::write(sketch.join("README.md"), "my notes\n").unwrap();
    std::fs::write(sketch.join("docs").join("ideas.md"), "the hat\n").unwrap();
    std::fs::write(sketch.join(".gitignore"), "*.blend1\n").unwrap();
    let o = magician_in(&d, &d, &["new", "x", "--dir", &ms, "--slug", "x-sketches"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains("a folder that was there: only what it lacked is written") && out.contains("kept, already there"), "{out}");
    assert!(out.contains("  .gitignore: it lacks the scaffold's ") && out.contains("  README.md\n"), "{out}");
    assert_eq!(std::fs::read_to_string(sketch.join("README.md")).unwrap(), "my notes\n");
    assert_eq!(std::fs::read_to_string(sketch.join(".gitignore")).unwrap(), "*.blend1\n");
    assert_eq!(std::fs::read_to_string(sketch.join("docs").join("ideas.md")).unwrap(), "the hat\n");
    assert!(sketch.join("mod.toml").is_file() && sketch.join("addon").join("magician.allow").is_file() && sketch.join("source/ingame/scenarios/x_angles.txt").is_file());
    assert!(std::fs::read_dir(&sketch).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("magician-partial")), "no temporary file left");
    // once it has a mod.toml it is a mod, and `new` stops
    assert_eq!(magician_in(&d, &d, &["new", "x", "--dir", &ms, "--slug", "x-sketches"]).status.code(), Some(3));
    // `magician` and `check` in it say plainly there is no pak yet
    let o = magician_in(&d, &m, &[]);
    assert!(text(&o).contains("no pak yet") && text(&o).contains("magician release --out pak10_dir.vpk"), "{}", text(&o));
    let o = magician_in(&d, &m, &["check", "--light"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("x-skin has no pak yet, so there is nothing to check"), "{}", text(&o));
    // a mod that was proven, whose pak lives elsewhere (a release folder): check names the bytes its last proof holds
    let sha = "ab".repeat(32);
    std::fs::write(m.join("proofs.tsv"), format!("6897\t2026-12-06\t88fe0c072f97d814\tx_skin\tpak10_dir.vpk\td3771fd1\t{sha}\t-\t-\n6880\t2026-11-27\t939588d5edfb27c7\tx_skin\tpak10_dir.vpk\tedfd3beb\t{sha}\t-\t-\n")).unwrap();
    let o = magician_in(&d, &m, &["check", "--light"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("x-skin holds no pak beside its mod.toml and none is installed, so there is nothing to check; its last proof (build 6897) holds pak10_dir.vpk crc d3771fd1 for x_skin (sha256 abababababab)"), "{}", text(&o));
    std::fs::remove_file(m.join("proofs.tsv")).unwrap();
    // once there is a pak, check reads it, and tools/bundle.py accepts the package as written
    vpk::write(m.join("pak10_dir.vpk"), &[("models/heroes/x/materials/x_body.vmat_c".to_string(), resource::synth(&[]))]).unwrap();
    let o = magician_in(&d, &m, &["check", "--light"]);
    assert!(matches!(o.status.code(), Some(0 | 1 | 4)) && String::from_utf8_lossy(&o.stdout).starts_with("x-skin: "), "{}", text(&o));
    let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("tools").join("bundle.py");
    let bundled = || Command::new(python().unwrap_or("python")).arg("-I").arg(&bundle).arg(m.join("package").join("bundle.json")).args(["--no-valve-check", "--magician", env!("CARGO_BIN_EXE_magician")]).env("DEADLOCK_GAME", &game).output();
    match bundled() {
        Ok(o) => {
            assert!(!o.status.success() && text(&o).contains("left to be filled in"), "bundle.py: {}", text(&o));
            let readme = m.join("package").join("README.template.md");
            let written = std::fs::read_to_string(&readme).unwrap().replace(" (Say what it is, in a few plain sentences.)", " A coat.");
            std::fs::write(&readme, written).unwrap();
            let o = bundled().unwrap();
            assert_eq!(o.status.code(), Some(0), "bundle.py: {}", text(&o));
            let dist = m.join("dist");
            assert!(dist.join("x-skin").join("pak10_dir.vpk").is_file(), "the pak at the bundle's top");
            assert!(!dist.join("x-skin").join("mod-interchange.json").exists(), "nothing in the release says what it holds");
            let facts: Vec<_> = std::fs::read_dir(&dist).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".release.json")).collect();
            assert_eq!(facts.len(), 1, "the release facts beside the bundle");
        }
        Err(e) => eprintln!("skipped the bundle check: no python ({e})"),
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn session_bundle_and_source_hand_everything_to_the_toolkits_python() {
    let d = scratch("frontdoor");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let run = |args: &[&str], envs: &[(&str, &Path)]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_magician"));
        c.args(args).current_dir(&d).env_remove("MAGICIAN_HOME").env_remove("MAGICIAN_PYTHON").env("MAGICIAN_CONFIG", d.join("config.txt"));
        for (k, v) in envs {
            c.env(k, v);
        }
        c.output().unwrap()
    };
    // the toolkit and Python not there: exit 2, saying what is missing and how to point at it
    let o = run(&["bundle", "x.json"], &[("MAGICIAN_HOME", &d)]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("holds no ingame/mod_session.py: point MAGICIAN_HOME"), "{}", text(&o));
    let o = run(&["session", "qa"], &[("MAGICIAN_HOME", &repo), ("MAGICIAN_PYTHON", &d.join("no-python.exe"))]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("does not run as Python 3: point MAGICIAN_PYTHON"), "{}", text(&o));
    if python().is_none() {
        eprintln!("skipped the pass-through runs: no python");
        let _ = std::fs::remove_dir_all(&d);
        return;
    }
    // found with nothing set, wherever cargo put the binary: above it in the checkout, or (a CARGO_TARGET_DIR
    // elsewhere) the checkout it was built from; the tool's --help is the tool's, with its exit code
    let o = run(&["paths"], &[]);
    let line = String::from_utf8_lossy(&o.stdout).lines().find(|l| l.starts_with("toolkit\t")).unwrap_or("").to_string();
    assert!(line.contains("the folder above this magician") || line.contains("the checkout this magician was built from"), "{line}");
    let o = run(&["bundle", "--help"], &[]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("Assemble a release from a bundle.json"), "{}", text(&o));
    let o = run(&["source", "-h"], &[("MAGICIAN_HOME", &repo)]);
    assert!(o.status.code() == Some(0) && String::from_utf8_lossy(&o.stdout).contains("Deadlock Mod Manager mod source"), "{}", text(&o));
    // the arguments arrive as given (a path with a space), and a failing tool's exit code is the verb's
    let o = run(&["bundle", "a spec.json", "--zip"], &[]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("a spec.json"), "{}", text(&o));
    // --json after the verb is the tool's, not magician's
    let o = run(&["source", "--json"], &[]);
    assert!(!String::from_utf8_lossy(&o.stdout).contains("magician.error/1"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

/// A zip of stored members, as a mod site serves one.
fn stored_zip(members: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut body, mut dir) = (Vec::new(), Vec::new());
    for (name, data) in members {
        let at = body.len() as u32;
        let fields = |h: &mut Vec<u8>| {
            h.extend([20, 0, 0, 8, 0, 0, 0, 0, 0, 0]);
            h.extend(vpk::crc32(data).to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend([0, 0]);
        };
        body.extend(0x0403_4b50u32.to_le_bytes());
        fields(&mut body);
        body.extend(name.as_bytes());
        body.extend(*data);
        dir.extend(0x0201_4b50u32.to_le_bytes());
        dir.extend([20, 0]);
        fields(&mut dir);
        dir.extend([0; 10]);
        dir.extend(at.to_le_bytes());
        dir.extend(name.as_bytes());
    }
    let (at, len) = (body.len() as u32, dir.len() as u32);
    body.extend(dir);
    body.extend(0x0605_4b50u32.to_le_bytes());
    body.extend([0; 4]);
    body.extend((members.len() as u16).to_le_bytes());
    body.extend((members.len() as u16).to_le_bytes());
    body.extend(len.to_le_bytes());
    body.extend(at.to_le_bytes());
    body.extend([0, 0]);
    body
}

#[test]
fn init_takes_a_download_into_a_folder_of_its_own_and_diff_proves_a_copy() {
    let d = scratch("initzip");
    fake_install_with_heroes(&d, "6868");
    let downloads = d.join("downloads");
    std::fs::create_dir_all(&downloads).unwrap();
    // the mod's whole pak, an older pak that is part of it, and a readme
    let built = d.join("built");
    std::fs::create_dir_all(&built).unwrap();
    let whole = built.join("whole.vpk");
    let part = built.join("part.vpk");
    vpk::write(&whole, &[("models/heroes/x/materials/x_body.vmat_c".to_string(), resource::synth(&[])), ("models/heroes/x/x_fx.vpcf_c".to_string(), b"fx".to_vec())]).unwrap();
    vpk::write(&part, &[("models/heroes/x/x_fx.vpcf_c".to_string(), b"fx".to_vec())]).unwrap();
    let (wb, pb) = (std::fs::read(&whole).unwrap(), std::fs::read(&part).unwrap());
    std::fs::write(downloads.join("Cool X Skin v2.zip"), stored_zip(&[("Cool X Skin/Cool X Skin.vpk", &wb), ("Cool X Skin/particles only.vpk", &pb), ("Cool X Skin/README.txt", b"thanks")])).unwrap();
    // the one download in a folder is that folder's mod, and `check` finds it there
    let own = d.join("cool x");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::copy(downloads.join("Cool X Skin v2.zip"), own.join("Cool X Skin v2.zip")).unwrap();
    let o = magician_in(&d, &own, &["init"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let toml = std::fs::read_to_string(own.join("mod.toml")).unwrap();
    assert!(toml.contains("slug = \"cool-x\"") && toml.contains("paks = [\"Cool X Skin.vpk\"]"), "{toml}");
    assert_eq!(std::fs::read(own.join("Cool X Skin.vpk")).unwrap(), wb);
    let mut left: Vec<String> = std::fs::read_dir(&own).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["Cool X Skin v2.zip", "Cool X Skin.vpk", "mod.toml"]);
    // which of two it is of, it asks
    std::fs::copy(downloads.join("Cool X Skin v2.zip"), own.join("other.zip")).unwrap();
    for f in ["Cool X Skin.vpk", "mod.toml"] {
        std::fs::remove_file(own.join(f)).unwrap();
    }
    let o = magician_in(&d, &own, &["init"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("magician init \"Cool X Skin v2.zip\" \"other.zip\""), "{}", text(&o));
    let o = magician_in(&d, &downloads, &["init", "Cool X Skin v2.zip"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let m = downloads.join("cool-x-skin-v2");
    let toml = std::fs::read_to_string(m.join("mod.toml")).unwrap();
    assert!(toml.contains("hero = \"hero_x\"") && toml.contains("paks = [\"Cool X Skin.vpk\"]"), "{toml}");
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains("left in it: Cool X Skin/README.txt"), "{out}");
    assert!(out.contains("left out particles only.vpk: all 1 of its files are in Cool X Skin.vpk, byte for byte"), "{out}");
    assert!(out.contains(&format!("sha256 {}", sha256_hex(&wb))), "{out}");
    assert!(!m.join("particles only.vpk").exists() && !m.join("README.txt").exists(), "only the pak that adds something stays");
    // from the mod's folder, a bare ls lists its paks
    let o = magician_in(&d, &m, &["ls"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("models/heroes/x/x_fx.vpcf_c	") && text(&o).contains("Cool X Skin.vpk"), "{}", text(&o));
    // the copy is the original, file for file and byte for byte; a changed file is named, exit 1
    let o = magician_in(&d, &d, &["diff", &whole.to_string_lossy(), &m.join("Cool X Skin.vpk").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).starts_with("the same file: 2 files"), "{}", text(&o));
    let o = magician_in(&d, &d, &["diff", &whole.to_string_lossy(), &part.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("only in whole.vpk (1):\n  models/heroes/x/materials/x_body.vmat_c\n"), "{}", text(&o));
    // a mod for no hero is said for what it is, by init and by grade
    let prop = built.join("pak05_dir.vpk");
    vpk::write(&prop, &[("models/props/crate.vmdl_c".to_string(), b"crate".to_vec()), ("materials/props/crate.vmat_c".to_string(), b"m".to_vec())]).unwrap();
    let o = magician_in(&d, &d, &["init", &prop.to_string_lossy(), "--out", &d.join("mods").join("crate").to_string_lossy()]);
    assert!(o.status.code() == Some(0) && text(&o).contains("hero   none: no file is one of a hero's, so a prop mod (models/props/crate.vmdl)"), "{}", text(&o));
    let o = magician_in(&d, &d.join("mods").join("crate"), &["grade"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("not graded: a prop mod (models/props/crate.vmdl); grades are for hero mods"), "{}", text(&o));
    // the same download again: the folder has a mod.toml, so nothing is written
    assert_eq!(magician_in(&d, &downloads, &["init", "Cool X Skin v2.zip"]).status.code(), Some(3));
    // a pak from elsewhere with --out is copied in, the same bytes
    let o = magician_in(&d, &d, &["init", &whole.to_string_lossy(), "--out", &d.join("mods").join("x").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert_eq!(std::fs::read(d.join("mods").join("x").join("whole.vpk")).unwrap(), wb);
    assert!(text(&o).contains("copied from"), "{}", text(&o));
    // without --out, a pak named from another folder is described where it lies, and init says so
    let o = magician_in(&d, &d, &["init", &whole.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(built.join("mod.toml").is_file() && text(&o).contains("where  beside the pak, which stays where it is"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_mod_folder_needs_nothing_after_the_verb() {
    let d = scratch("modfolder");
    let game = fake_install_with_heroes(&d, "6864");
    // a modder's folder with one pak in it, and nothing else
    let m = d.join("x-skin");
    std::fs::create_dir_all(&m).unwrap();
    vpk::write(m.join("pak33_dir.vpk"), &[("models/heroes/x/materials/x_body.vmat_c".to_string(), resource::synth(&[]))]).unwrap();
    // without a mod.toml, a bare verb says what it needs and how to get it
    let o = magician_in(&d, &m, &["lint"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("no mod.toml in this folder or above it") && text(&o).contains("magician init"), "{}", text(&o));
    // init writes one: the hero from the files the pak replaces, the slug from the folder
    let o = magician_in(&d, &m, &["init"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let toml = std::fs::read_to_string(m.join("mod.toml")).unwrap();
    assert!(toml.contains("slug = \"x-skin\"") && toml.contains("hero = \"hero_x\"") && toml.contains("paks = [\"pak33_dir.vpk\"]"), "{toml}");
    assert!(text(&o).contains("hero_x (x): 1 of 1 files are its own"), "{}", text(&o));
    assert_eq!(magician_in(&d, &m, &["init"]).status.code(), Some(3), "never over an existing mod.toml");
    // from a folder below it, lint finds the mod and says what it used
    std::fs::create_dir_all(m.join("notes")).unwrap();
    let o = magician_in(&d, &m.join("notes"), &["lint"]);
    assert_ne!(o.status.code(), Some(2), "{}", text(&o));
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(err.contains("magician: x-skin: ") && err.contains("pak33_dir.vpk ([mod] paks in mod.toml)"), "{err}");
    assert!(String::from_utf8_lossy(&o.stdout).contains("pak33_dir.vpk"), "{}", text(&o));
    // an explicit pak wins
    let other = d.join("pak40_dir.vpk");
    vpk::write(&other, &[("materials/x/y.vmat_c".to_string(), b"m".to_vec())]).unwrap();
    let o = magician_in(&d, &m, &["lint", &other.to_string_lossy()]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("pak40_dir.vpk") && !String::from_utf8_lossy(&o.stderr).contains("pak33"), "{}", text(&o));
    // a first look at a mod nobody has proven: lint is the end of what files tell, and the next line says a mod author
    // may stop there; the in-game pass is offered, not demanded
    assert_eq!(magician(&d, &["baseline", "--game", &game.to_string_lossy()]).status.code(), Some(0));
    let o = magician_in(&d, &m, &["check", "--light"]);
    assert_eq!(o.status.code(), Some(4), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.contains("proof  warn   not proven on any build yet") && out.contains("drift  skip   nothing to compare yet"), "{out}");
    assert!(out.contains("next: nothing in its files breaks the mod") && out.contains("you can stop here") && out.contains("magician session qa --mod"), "{out}");
    // a build the summary claims, with no proof of these bytes: check says so, and drift has no older era to use
    std::fs::write(m.join("mod.toml"), toml.replace("builds = []", "builds = [6864]")).unwrap();
    let o = magician_in(&d, &m, &["check", "--light"]);
    assert_eq!(o.status.code(), Some(4), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).contains("these bytes proven on none; 6864 (claimed for other bytes or never recorded)"), "{}", text(&o));
    // drift compares from the last build a proof holds these paks on
    let o = magician_in(&d, &m, &["prove", "--pak", &m.join("pak33_dir.vpk").to_string_lossy()]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let o = magician_in(&d, &m, &["drift", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stdout).starts_with("{\"schema\":\"magician.drift/1\",\"from\":\"6864\""), "{}", text(&o));
    // check: one verdict; proven on the installed build and clean is 0
    let o = magician_in(&d, &m, &["check", "--light"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("x-skin: ok") && out.contains("proven on 6864, the installed build"), "{out}");
    let o = magician_in(&d, &d, &["check", &m.to_string_lossy(), "--light", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("{\"schema\":\"magician.check/1\"") && out.contains("\"verdict\":\"ok\"") && out.trim_end().lines().count() == 1, "{}", text(&o));
    // install puts the mod's own pak in under its slug, through every check install makes
    let o = magician_in(&d, &m, &["install", "--ignore-game"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let ledger = std::fs::read_to_string(game.join("citadel").join("addons").join(".magician-installed.tsv")).unwrap();
    assert!(ledger.contains("pak33_dir.vpk\t") && ledger.contains("\tx_skin"), "{ledger}");
    // and uninstall takes out what the ledger holds for it, and only that
    let o = magician_in(&d, &m, &["uninstall", "--ignore-game"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let ledger = std::fs::read_to_string(game.join("citadel").join("addons").join(".magician-installed.tsv")).unwrap();
    assert!(!ledger.contains("x_skin") && ledger.contains("mod_a"), "{ledger}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn magician_alone_says_where_things_stand_and_what_to_run() {
    let d = scratch("orient");
    let o = magician_in(&d, &d, &[]);
    assert_eq!(o.status.code(), Some(2), "a command that came out empty is not a command that ran");
    let err = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(o.stdout.is_empty() && err.contains("game  not found") && err.contains("magician doctor") && err.contains("magician init <pak>") && err.contains("magician help"), "{err}");
    assert!(err.lines().count() < 20, "a screen, not the reference: {err}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn doctor_says_what_is_missing_and_how_to_fix_it() {
    let d = scratch("doctor");
    // no game: a failure, with the fix
    let o = magician_in(&d, &d, &["doctor"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(out.starts_with("magician doctor: 1 failing") && out.contains("FAIL  game") && out.contains("-> pass --game"), "{out}");
    // a game with no baseline yet: ready to work, with the baseline to do
    let game = fake_install_with_heroes(&d, "6864");
    let o = magician_in(&d, &d, &["doctor", "--json"]);
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(o.status.code(), Some(0), "{out}");
    assert!(out.starts_with("{\"schema\":\"magician.doctor/1\"") && out.contains("{\"name\":\"baseline\",\"state\":\"todo\"") && out.contains("\"fix\":\"magician baseline"), "{out}");
    assert!(!d.join("reference").join("6864").exists(), "doctor reads only");
    assert_eq!(magician(&d, &["baseline", "--game", &game.to_string_lossy()]).status.code(), Some(0));
    let out = String::from_utf8_lossy(&magician_in(&d, &d, &["doctor"]).stdout).into_owned();
    assert!(out.contains("ok    baseline"), "{out}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_hero_is_named_any_way_and_a_misspelt_one_is_answered() {
    let d = scratch("heroname");
    fake_install_with_heroes(&d, "6864");
    let o = magician_in(&d, &d, &["footprint", "lahs"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("no hero \"lahs\" in this build (did you mean hero_lash (lash)?)"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

/// The maker's mark is signed under the mod's own author, never a built-in name: `--key`, else `[mark] key`, else
/// `[mod] author`, else the key the addon was signed with before; with none, sign and verify refuse and say how.
#[test]
fn the_mark_key_comes_from_the_mod_and_there_is_no_default() {
    let d = scratch("markkey");
    let m = d.join("example-skin");
    let addon = m.join("addon");
    std::fs::create_dir_all(addon.join("materials")).unwrap();
    let a = addon.to_string_lossy().into_owned();
    let key_line = |o: &Output| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string();

    std::fs::write(m.join("mod.toml"), "[mod]\nslug = \"example-skin\"\n").unwrap();
    let o = magician(&d, &["sign", &a, "--dry-run"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("no maker's mark key") && text(&o).contains("[mark]") && text(&o).contains("author"), "{}", text(&o));

    std::fs::write(m.join("mod.toml"), "[mod]\nslug = \"example-skin\"\nauthor = \"Jane Example\"\n").unwrap();
    let o = magician(&d, &["sign", &a, "--dry-run"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(key_line(&o).contains("key Jane Example,"), "{}", text(&o));
    assert!(String::from_utf8_lossy(&o.stderr).contains("[mod] author"), "where the key came from is said: {}", text(&o));

    std::fs::write(m.join("mod.toml"), "[mod]\nslug = \"example-skin\"\nauthor = \"Jane Example\"\n[mark]\nkey = \"jx\"\n").unwrap();
    let o = magician(&d, &["sign", &a, "--dry-run"]);
    assert!(key_line(&o).contains("key jx,"), "[mark] key wins over the author: {}", text(&o));
    let o = magician(&d, &["sign", &a, "--dry-run", "--key", "given"]);
    assert!(key_line(&o).contains("key given,"), "--key wins: {}", text(&o));

    // a pak with the mod.toml beside it, or none
    let pak = m.join("pak33_dir.vpk");
    vpk::write(&pak, &[("materials/x.txt".to_string(), b"x".to_vec())]).unwrap();
    let o = magician(&d, &["verify", &pak.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(key_line(&o).contains("key jx,"), "{}", text(&o));
    let lone = d.join("lone");
    std::fs::create_dir_all(&lone).unwrap();
    std::fs::copy(&pak, lone.join("pak33_dir.vpk")).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_magician")).args(["verify", &lone.join("pak33_dir.vpk").to_string_lossy()]).current_dir(&lone)
        .env("MAGICIAN_REFERENCE", d.join("reference")).env("MAGICIAN_CONFIG", d.join("config.txt")).env("DEADLOCK_GAME", d.join("no-game")).env_remove("MAGICIAN_MARK_SECRET").output().unwrap();
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("no maker's mark key"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn update_check_exits_5_for_an_available_update_and_nothing_else_does() {
    let d = scratch("update-exit");
    // the exit codes are documented, 5 included, wherever a script looks for them
    for args in [&["--help"][..], &["help", "update"]] {
        let o = magician(&d, args);
        assert!(String::from_utf8_lossy(&o.stdout).contains("5 an update is available"), "{args:?}: {}", text(&o));
    }
    let me = String::from_utf8(magician(&d, &["update", "--describe"]).stdout).unwrap();
    let release = |name: &str, text: &str| {
        let dir = d.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("VERSION"), text).unwrap();
        dir.to_string_lossy().into_owned()
    };
    let check = |src: &str| magician(&d, &["update", "--check", "--source", src]).status.code();
    // a build that could not read its own commit (git missing, or a worktree whose git folder this system can't
    // open) can't be told from the release, which counts as an update (update::compare)
    let unknown = me.lines().any(|l| l.trim() == "commit = unknown");
    assert_eq!(check(&release("current", &me)), Some(if unknown { 5 } else { 0 }));
    assert_eq!(check(&release("newer", &me.replace(&format!("version = {}", env!("CARGO_PKG_VERSION")), "version = 99.0.0"))), Some(5));
    assert_eq!(check(&release("older", &me.replace(&format!("version = {}", env!("CARGO_PKG_VERSION")), "version = 0.0.1"))), Some(0), "a build newer than the latest release is ahead, not behind");
    assert_eq!(check(&d.join("no-release").to_string_lossy()), Some(3), "could not check");
    // no other command answers 5, and a mistyped update is a usage error
    assert_eq!(magician(&d, &["update", "--chek"]).status.code(), Some(2));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn changes_says_what_differs_between_two_files_by_path_with_both_values() {
    let d = scratch("changes");
    let dir = d.join("scripts");
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (dir.join("a.vdata_c"), dir.join("b.vdata_c"));
    std::fs::write(&a, kv3_file("{ hero_lash = { m_stats = { EMaxMoveSpeed = 9.5 EMaxHealth = 1 } m_mine = \"x\" } }")).unwrap();
    std::fs::write(&b, kv3_file("{ hero_lash = { m_stats = { EMaxMoveSpeed = 7.5 EMaxHealth = 1.0 } } }")).unwrap();
    let (sa, sb) = (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned());
    let o = magician(&d, &["changes", &sa, &sb]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("differs\thero_lash.m_stats.EMaxMoveSpeed\t9.5\t7.5") && text(&o).contains("only-a\thero_lash.m_mine\t\"x\"\t-") && text(&o).contains("2 value(s)"), "{}", text(&o));
    let o = magician(&d, &["changes", &sa, &sb, "--json"]);
    let j = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(j.starts_with("{\"schema\":\"magician.changes/1\"") && j.contains("\"state\":\"differs\"") && j.contains("\"b\":\"7.5\""), "{j}");
    assert_eq!(magician(&d, &["changes", &sa, &sa]).status.code(), Some(0), "a file against itself");
    // a kind it does not read is sent to what does, and a wrong call is a usage error
    let mat = d.join("x.vmat_c");
    std::fs::write(&mat, kv3_file("{ m_shaderName = \"pbr.vfx\" }")).unwrap();
    let sm = mat.to_string_lossy().into_owned();
    let o = magician(&d, &["changes", &sm, &sm]);
    assert!(o.status.code() == Some(2) && text(&o).contains("material diff"), "{}", text(&o));
    assert_eq!(magician(&d, &["changes", &sa, &sb, "--against", "valve"]).status.code(), Some(2));
    assert_eq!(magician(&d, &["changes", &sa, "--against", "valvee"]).status.code(), Some(2));
    // an effect says what a player reads from each side
    let fx = |n: i64| kv3_file(&format!("{{ _class = \"CParticleSystemDefinition\" m_nMaxParticles = 9 m_flConstantRadius = 20.0 m_flConstantLifespan = 1.0 m_Emitters = [ {{ _class = \"C_OP_InstantaneousEmitter\" m_nParticlesToEmit = {n} }} ] m_Operators = [ {{ _class = \"C_OP_Decay\" }} ] m_Renderers = [ {{ _class = \"C_OP_RenderSprites\" }} ] }}"));
    let (p, q) = (d.join("p.vpcf_c"), d.join("q.vpcf_c"));
    std::fs::write(&p, fx(0)).unwrap();
    std::fs::write(&q, fx(5)).unwrap();
    let o = magician(&d, &["changes", &p.to_string_lossy(), &q.to_string_lossy()]);
    assert!(text(&o).contains("less\tit draws nothing") && text(&o).contains("m_Emitters[C_OP_InstantaneousEmitter].m_nParticlesToEmit\t0\t5"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn material_diff_holds_one_number_as_one_and_names_what_it_was_given() {
    // A float written without its decimal point compiles as an integer and draws the same (seen in game, 6877): a
    // community skin's material differed from Valve's in 15 such names of 16, and diff exited 1 over them.
    let d = scratch("matdiff");
    let dir = d.join("game").join("materials").join("x");
    std::fs::create_dir_all(&dir).unwrap();
    let compiled = |params: &str| kv3_file(&format!("{{ m_materialName = \"materials/x/a.vmat\" m_shaderName = \"pbr.vfx\" {params} }}"));
    let (a, b) = (dir.join("a.vmat_c"), dir.join("b.vmat_c"));
    std::fs::write(&a, compiled("m_intParams = [ { m_name = \"g_flSelfIllumScale1\" m_nValue = 20 } ]")).unwrap();
    std::fs::write(&b, compiled("m_floatParams = [ { m_name = \"g_flSelfIllumScale1\" m_flValue = 20.0 } ]")).unwrap();
    let (sa, sb) = (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned());
    let o = magician(&d, &["material", "diff", &sa, &sb]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    assert!(text(&o).contains("0 differ; 1 hold the same number as an integer on one side and a float on the other"), "{}", text(&o));
    let o = magician(&d, &["material", "diff", &sa, &sb, "--json"]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("\"differ\":0,\"same_number_other_kind\":1"), "{}", text(&o));
    std::fs::write(&b, compiled("m_floatParams = [ { m_name = \"g_flSelfIllumScale1\" m_flValue = 21.0 } ]")).unwrap();
    assert_eq!(magician(&d, &["material", "diff", &sa, &sb]).status.code(), Some(1), "another number still differs");
    // a pak where a material was meant, and a pak where an addon was meant: said as what they are
    let pak = d.join("pak02_dir.vpk");
    vpk::write(&pak, &[("materials/x/a.vmat_c".to_string(), b"m".to_vec())]).unwrap();
    let p = pak.to_string_lossy().into_owned();
    let o = magician(&d, &["material", "diff", &p]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("is a pak, not a material: name one inside it as") && !text(&o).contains("kv1"), "{}", text(&o));
    let o = magician(&d, &["material", "verify", &p]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("is a pak: verify holds an addon's compiled materials to their sources"), "{}", text(&o));
    let o = magician(&d, &["material", "diff", &sa, "--against", "valvee"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn pack_merges_paks_and_unpack_gives_back_the_same_files() {
    let d = scratch("merge");
    let (a, b, clash) = (d.join("pak10_dir.vpk"), d.join("pak11_dir.vpk"), d.join("pak12_dir.vpk"));
    vpk::write(&a, &[("materials/a/skin.txt".into(), b"skin".to_vec()), ("materials/shared.txt".into(), b"same".to_vec())]).unwrap();
    vpk::write(&b, &[("materials/b/kit.txt".into(), b"kit".to_vec()), ("materials/shared.txt".into(), b"same".to_vec())]).unwrap();
    vpk::write(&clash, &[("materials/a/skin.txt".into(), b"another skin".to_vec())]).unwrap();
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let out = d.join("release").join("pak10_dir.vpk");
    let o = magician(&d, &["pack", &s(&a), &s(&b), &s(&out)]);
    assert!(text(&o).contains("packed 3 files"), "{}", text(&o));
    let v = vpk::Vpk::open(&out).unwrap();
    let mut got: Vec<_> = v.entries.iter().map(|e| (e.path.clone(), v.read(e).unwrap())).collect();
    got.sort();
    assert_eq!(got, vec![("materials/a/skin.txt".into(), b"skin".to_vec()), ("materials/b/kit.txt".into(), b"kit".to_vec()), ("materials/shared.txt".into(), b"same".to_vec())]);
    let o = magician(&d, &["pack", &s(&a), &s(&clash), &s(&d.join("bad_dir.vpk"))]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("materials/a/skin.txt") && !d.join("bad_dir.vpk").exists(), "{}", text(&o));
    let o = magician(&d, &["pack", &s(&a), &s(&a)]);
    assert_eq!(o.status.code(), Some(2), "a pak packed over itself: {}", text(&o));
    let un = d.join("unpacked");
    let o = magician(&d, &["unpack", &s(&out), &s(&un)]);
    assert!(text(&o).contains("unpacked 3 files"), "{}", text(&o));
    assert_eq!(std::fs::read(un.join("materials").join("b").join("kit.txt")).unwrap(), b"kit");
    let o = magician(&d, &["unpack", &s(&out), &s(&un)]);
    assert_eq!(o.status.code(), Some(2), "never over a folder with files in it: {}", text(&o));
    let again = d.join("again_dir.vpk");
    magician(&d, &["pack", &s(&un), &s(&again)]);
    assert_eq!(std::fs::read(&again).unwrap(), std::fs::read(&out).unwrap(), "unpack then pack is the same pak, byte for byte");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn unpack_refuses_what_a_folder_cannot_hold_before_writing() {
    let d = scratch("unpack-clash");
    let s = |p: &Path| p.to_string_lossy().into_owned();
    for (i, clash) in [["r/A.txt", "r/a.txt"], ["r/x", "R/X/y.txt"], ["r/a.txt", "r\\a.txt"], ["r/fine.txt", "r/nul.txt"]].iter().enumerate() {
        let pak = d.join(format!("p{i}_dir.vpk"));
        let mut files = vec![("first.txt".to_string(), b"0".to_vec())];
        files.extend(clash.iter().map(|p| (p.to_string(), b"1".to_vec())));
        std::fs::write(&pak, vpk::to_bytes(&files).unwrap()).unwrap();
        let out = d.join(format!("out{i}"));
        let o = magician(&d, &["unpack", &s(&pak), &s(&out)]);
        assert_eq!(o.status.code(), Some(1), "{clash:?}: {}", text(&o));
        assert!(text(&o).contains("nothing written") && !out.exists(), "{clash:?}: {}", text(&o));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn pack_only_cuts_a_smaller_mod_out_of_a_pak_with_what_it_references() {
    // a weapon skin cut from a full skin's pak: the weapon's effect, its child, the material it draws with and that
    // material's texture come along; the body, its own material and a clash outside the cut stay behind
    let d = scratch("only");
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let skin = d.join("pak10_dir.vpk");
    vpk::write(
        &skin,
        &[
            ("particles/weapon_fx/x/muzzle.vpcf_c".into(), resource::synth(&["particles/skin/muzzle_glint.vpcf", "materials/particle/glow.vtex"])),
            ("particles/skin/muzzle_glint.vpcf_c".into(), resource::synth(&["materials/skin/glint.vmat"])),
            ("materials/skin/glint.vmat_c".into(), resource::synth(&["materials/skin/glint_color.vtex"])),
            ("materials/skin/glint_color.vtex_c".into(), b"texture".to_vec()),
            ("models/heroes/x/x.vmdl_c".into(), resource::synth(&["materials/skin/body.vmat"])),
            ("materials/skin/body.vmat_c".into(), resource::synth(&[])),
            ("sounds/weapons/x/shoot_01.vsnd_c".into(), b"shot".to_vec()),
        ],
    )
    .unwrap();
    let other = d.join("pak11_dir.vpk");
    vpk::write(&other, &[("models/heroes/x/x.vmdl_c".into(), resource::synth(&[]))]).unwrap();
    let out = d.join("cut").join("pak05_dir.vpk");
    let o = magician(&d, &["pack", &s(&skin), &s(&other), &s(&out), "--only", "particles/weapon_fx/x/muzzle.vpcf", "--only", "sounds/weapons/x/"]);
    assert!(text(&o).contains("--only kept 5 of 7 files: 2 named, 3 they reference that the sources hold"), "{}", text(&o));
    assert!(text(&o).contains("+ materials/skin/glint_color.vtex_c  (referenced by materials/skin/glint.vmat_c)"), "{}", text(&o));
    let v = vpk::Vpk::open(&out).unwrap();
    let mut got: Vec<String> = v.entries.iter().map(|e| e.path.clone()).collect();
    got.sort();
    assert_eq!(got, ["materials/skin/glint.vmat_c", "materials/skin/glint_color.vtex_c", "particles/skin/muzzle_glint.vpcf_c", "particles/weapon_fx/x/muzzle.vpcf_c", "sounds/weapons/x/shoot_01.vsnd_c"]);
    // the model both paks hold with different bytes is outside the cut, so it is no clash; inside it, it is
    let o = magician(&d, &["pack", &s(&skin), &s(&other), &s(&d.join("bad_dir.vpk")), "--only", "models/heroes/x/x.vmdl_c"]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    let o = magician(&d, &["pack", &s(&skin), &s(&d.join("none_dir.vpk")), "--only", "particles/nothing/"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert!(text(&o).contains("--only particles/nothing/: no file of the sources is that path or under it"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_file_or_folder_that_is_not_what_was_asked_for_is_named() {
    // seen dogfooding: "io: failed to fill whole buffer" for an empty pak, an `os error 3` with no path from pack, and
    // a mistyped --fairplay view refused only after the whole mesh report
    let d = scratch("named");
    let empty = d.join("empty.vpk");
    std::fs::write(&empty, b"").unwrap();
    let o = magician(&d, &["ls", &empty.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("empty.vpk") && text(&o).contains("too short for a VPK's header"), "{}", text(&o));
    let src = d.join("src").join("materials");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("x.txt"), b"x").unwrap();
    let out = d.join("not-yet").join("pak50_dir.vpk");
    let o = magician(&d, &["pack", &d.join("src").to_string_lossy(), &out.to_string_lossy()]);
    assert!(out.is_file(), "pack makes the folder it writes into: {}", text(&o));
    let o = magician(&d, &["pack", &d.join("nope").to_string_lossy(), &out.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("nope: no such folder"), "{}", text(&o));
    let pak = d.join("pak02_dir.vpk");
    vpk::write(&pak, &[("models/x/x.vmdl_c".to_string(), b"not a model".to_vec())]).unwrap();
    let p = pak.to_string_lossy().into_owned();
    let g = fake_game(&d, &[]).to_string_lossy().into_owned();
    let o = magician(&d, &["mesh", &p, "models/x/x.vmdl_c", "--fairplay", "sideways", "--no-png", "--game", &g]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o).contains("--fairplay sideways: no such view") && !text(&o).contains("LODs"), "{}", text(&o));
    let o = magician(&d, &["mesh", &p, "models/x/x.vmdl_c", "--against", "vlave", "--no-png", "--game", &g]);
    assert!(text(&o).contains("--against vlave: valve or none"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_mod_that_is_not_there_or_does_not_read_is_never_a_clear_day() {
    let d = scratch("patchday-manifest");
    let game = fake_install(&d, "6864", b"clip").to_string_lossy().into_owned();
    let m = d.join("mods").join("a-skin");
    std::fs::create_dir_all(&m).unwrap();
    let toml = m.join("mod.toml");
    let write = |t: &str| std::fs::write(&toml, t).unwrap();
    let run = |args: &[&str]| magician(&d, args);
    // a typo, a pak and a folder with no mod in it: refused by name, with nothing captured
    let pak = d.join("x_dir.vpk");
    std::fs::write(&pak, b"pak").unwrap();
    for m in [d.join("nope"), d.join("nope").join("mod.toml"), pak, d.join("mods")] {
        let m = m.to_string_lossy().into_owned();
        let o = run(&["patchday", "--game", &game, "--mod", &m]);
        assert!(o.status.code() == Some(2) && text(&o).contains(&m), "{m}: {}", text(&o));
    }
    // a slip is refused with its line, by every command that opens the file
    write("[mod]\nslug = \"a-skin\"\nheroo = \"hero_lash\"\n");
    let (ts, dir) = (toml.to_string_lossy().into_owned(), m.to_string_lossy().into_owned());
    for args in [&["patchday", "--game", &game, "--mod", &dir][..], &["check", &dir, "--game", &game], &["project", "--mod", &ts], &["paths", "--mod", &ts], &["prove", &ts, "--game", &game]] {
        let o = run(args);
        assert!(o.status.code() == Some(2) && text(&o).contains("line 3: heroo") && text(&o).contains("did you mean hero?"), "{args:?}: {}", text(&o));
    }
    // a byte-order mark is no slip
    write("\u{feff}[mod]\nslug = \"b-skin\"\n");
    let o = run(&["project", "--mod", &dir]);
    assert!(o.status.code() == Some(0) && text(&o).contains("b-skin"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_argument_more_than_a_command_reads_is_refused() {
    let d = scratch("extra");
    for (args, extra) in [(&["check", "one", "two"][..], "two"), (&["doctor", "junk"], "junk"), (&["patchday", "junk"], "junk"), (&["diff", "a", "b", "c"], "c"), (&["unpack", "a", "b", "c", "d e"], "\"d e\"")] {
        let o = magician(&d, args);
        assert!(o.status.code() == Some(2) && text(&o).contains(&format!("{extra} is one argument more than")), "{args:?}: {}", text(&o));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_path_listed_twice_is_one_file_to_diff() {
    let d = scratch("diff-twice");
    let (a, b) = (d.join("a_dir.vpk"), d.join("b_dir.vpk"));
    let f = |p: &str, x: &str| (p.to_string(), x.as_bytes().to_vec());
    // `vpk::write` refuses a path twice, so the second name is written as `w` and renamed in the list
    let mut twice = vpk::to_bytes(&[f("w.txt", "1"), f("x.txt", "1"), f("y.txt", "2")]).unwrap();
    let at = twice.windows(2).position(|w| w == b"w\0").unwrap();
    twice[at] = b'x';
    std::fs::write(&a, twice).unwrap();
    vpk::write(&b, &[f("x.txt", "1"), f("y.txt", "3")]).unwrap();
    let o = magician(&d, &["diff", a.to_str().unwrap(), b.to_str().unwrap()]);
    assert!(o.status.code() == Some(1) && text(&o).contains("; 1 the same bytes, 0 the same contents in different bytes, 1 different, 0 only in"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn two_paks_of_one_name_are_told_apart_by_their_folders() {
    let d = scratch("diff_names");
    let (a, b) = (d.join("before").join("pak10_dir.vpk"), d.join("after").join("pak10_dir.vpk"));
    for (p, body) in [(&a, "1"), (&b, "2")] {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        vpk::write(p, &[("x.txt".to_string(), body.as_bytes().to_vec())]).unwrap();
    }
    let o = magician(&d, &["diff", a.to_str().unwrap(), b.to_str().unwrap()]);
    assert!(text(&o).contains("before/pak10_dir.vpk has 1 file, after/pak10_dir.vpk 1 file; "), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_damaged_pak_is_never_written_out_as_a_whole_one() {
    let d = scratch("damaged");
    let pak = d.join("pak10_dir.vpk");
    vpk::write(&pak, &[("materials/a.vmat_c".into(), b"the first file".to_vec()), ("materials/b.vmat_c".into(), b"the second file".to_vec())]).unwrap();
    let mut b = std::fs::read(&pak).unwrap();
    let at = b.windows(15).position(|w| w == b"the second file").unwrap();
    b[at] ^= 0x20;
    std::fs::write(&pak, &b).unwrap();
    let (p, out, again) = (pak.to_string_lossy().into_owned(), d.join("out"), d.join("again").join("pak11_dir.vpk"));
    let o = magician(&d, &["unpack", &p, &out.to_string_lossy()]);
    assert!(o.status.code() == Some(1) && text(&o).contains("materials/b.vmat_c") && text(&o).contains("checksum"), "{}", text(&o));
    assert!(out.join("materials").join("a.vmat_c").is_file() && !out.join("materials").join("b.vmat_c").exists());
    let o = magician(&d, &["pack", &p, &again.to_string_lossy()]);
    assert!(o.status.code() == Some(1) && !again.exists(), "{}", text(&o));
    // a pak made into the folder it is made of would hold itself the next time
    let inner = out.join("inner_dir.vpk");
    let o = magician(&d, &["pack", &out.to_string_lossy(), &inner.to_string_lossy()]);
    assert!(o.status.code() == Some(2) && !inner.exists() && text(&o).contains("somewhere else"), "{}", text(&o));
    // no file at all is nothing to have an opinion of
    let empty = d.join("pak12_dir.vpk");
    vpk::write(&empty, &[]).unwrap();
    let game = fake_install(&d, "6864", b"clip").to_string_lossy().into_owned();
    let o = magician(&d, &["scan", &p, "--game", &game]);
    assert!(o.status.code() == Some(1) && text(&o).contains("damaged materials/b.vmat_c"), "{}", text(&o));
    let o = magician(&d, &["lint", &empty.to_string_lossy(), "--game", &game]);
    assert!(o.status.code() == Some(2) && text(&o).contains("an empty pak"), "{}", text(&o));
    let o = magician(&d, &["lint", &out.to_string_lossy(), "--game", &game]);
    assert!(o.status.code() == Some(2) && text(&o).contains("a folder; a pak is one .vpk file"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn mark_v2_sign_and_verify_cli_round_trip() {
    let d = scratch("markv2cli");
    let m = d.join("hero-skin");
    let addon = m.join("addon");
    let mats = addon.join("materials");
    std::fs::create_dir_all(&mats).unwrap();
    std::fs::write(m.join("mod.toml"), "[mod]\nslug = \"hero-skin\"\nauthor = \"Jane Example\"\n").unwrap();

    // Generate a 256x256 textured PNG
    let mut rgba = vec![0u8; 256 * 256 * 4];
    for y in 0..256usize {
        for x in 0..256usize {
            let i = (y * 256 + x) * 4;
            let n = ((x * 37 + y * 91) ^ (x * y)) & 0xff;
            rgba[i] = (80 + (n % 90)) as u8;
            rgba[i + 1] = (70 + ((n.wrapping_mul(3)) % 90)) as u8;
            rgba[i + 2] = (90 + ((n.wrapping_mul(7)) % 90)) as u8;
            rgba[i + 3] = 255;
        }
    }
    let png_bytes = mark::png::write(256, 256, &rgba, 6, &[]);
    std::fs::write(mats.join("hero_color.png"), &png_bytes).unwrap();
    std::fs::write(
        mats.join("hero.vmat"),
        "Layer0\n{\n\tshader \"hero.vfx\"\n\tTextureColor \"materials/hero_color.png\"\n}\n",
    ).unwrap();

    // Sign with Mark v2 via MAGICIAN_MARK_SECRET
    let o = Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(["sign", &addon.to_string_lossy(), "--profile", "stealth"])
        .current_dir(&d)
        .env("MAGICIAN_MARK_SECRET", "cli-test-secret-key")
        .env("MAGICIAN_REFERENCE", d.join("reference"))
        .env("MAGICIAN_CONFIG", d.join("config.txt"))
        .env("DEADLOCK_GAME", d.join("no-game"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "sign failed: {}", text(&o));
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("Mark v2 (stealth"), "expected Mark v2 header: {out}");
    assert!(out.contains("1 signed now"), "expected 1 signed texture: {out}");

    // Pack the signed PNG pixels into a synthetic RGBA8888 .vtex_c inside a VPK
    let (sw, sh, srgba, _) = mark::png::read(&std::fs::read(mats.join("hero_color.png")).unwrap()).unwrap();
    let mut vtex = resource::synth_with(&[], &[(*b"DATA", resource::texture::synth_header(sw as u16, sh as u16, 4))]);
    vtex.extend_from_slice(&srgba);
    let pak = m.join("pak99_dir.vpk");
    vpk::write(&pak, &[("materials/hero_color.vtex_c".to_string(), vtex)]).unwrap();

    // Verify with Mark v2 + --json
    let v = Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(["verify", &pak.to_string_lossy(), "--json"])
        .current_dir(&d)
        .env("MAGICIAN_MARK_SECRET", "cli-test-secret-key")
        .env("MAGICIAN_REFERENCE", d.join("reference"))
        .env("MAGICIAN_CONFIG", d.join("config.txt"))
        .env("DEADLOCK_GAME", d.join("no-game"))
        .output()
        .unwrap();
    assert_eq!(v.status.code(), Some(0), "verify failed: {}", text(&v));
    let vout = String::from_utf8_lossy(&v.stdout);
    assert!(vout.contains("\"schema\":\"magician.verify/1\""), "missing schema: {vout}");
    assert!(vout.contains("\"engine\":\"v2\""), "expected v2 engine in JSON: {vout}");
    assert!(vout.contains("\"marked\":true"), "expected marked=true: {vout}");
    assert!(vout.contains("\"v2_pooled\""), "expected v2_pooled in JSON: {vout}");

    // the public mark is under it: the author's name alone still finds it
    let run = |args: &[&str], secret: Option<&str>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_magician"));
        c.args(args).current_dir(&d).env_remove("MAGICIAN_MARK_SECRET");
        if let Some(s) = secret {
            c.env("MAGICIAN_MARK_SECRET", s);
        }
        c.env("MAGICIAN_REFERENCE", d.join("reference")).env("MAGICIAN_CONFIG", d.join("config.txt")).env("DEADLOCK_GAME", d.join("no-game"));
        String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned()
    };
    let public = run(&["verify", &pak.to_string_lossy(), "--key", "Jane Example", "--json"], None);
    assert!(public.contains("\"engine\":\"v1\"") && public.contains("\"marked\":true"), "no public mark: {public}");

    // signing again changes nothing (and --json reports already cleanly without leaking the secret)
    let before = std::fs::read(mats.join("hero_color.png")).unwrap();
    let again = run(&["sign", &addon.to_string_lossy(), "--json"], Some("cli-test-secret-key"));
    assert!(again.starts_with("{\"schema\":\"magician.sign/1\"") && again.contains("\"signed\":0,\"already\":1,\"skipped\":0") && !again.contains("cli-test-secret-key"), "{again}");
    assert_eq!(std::fs::read(mats.join("hero_color.png")).unwrap(), before);

    let _ = std::fs::remove_dir_all(&d);
}

/// A busy opaque 256x256 picture as a PNG.
fn painted(seed: usize) -> Vec<u8> {
    let px: Vec<u8> = (0..256 * 256)
        .flat_map(|i| {
            let (x, y) = (i % 256 + seed, i / 256);
            let n = ((x * 37 + y * 91) ^ (x * y)) & 0xff;
            [80 + (n % 90) as u8, 70 + ((n * 3) % 90) as u8, 90 + ((n * 7) % 90) as u8, 255]
        })
        .collect();
    mark::png::write(256, 256, &px, 6, &[])
}

/// Signing writes the same bytes and says the same of every source on one thread as on many, and a second signing
/// leaves the manifest as it is.
#[test]
fn signing_does_not_depend_on_the_number_of_threads() {
    let d = scratch("sign-threads");
    let run = |threads: &str| {
        let addon = d.join(threads).join("addon");
        let mats = addon.join("materials");
        std::fs::create_dir_all(&mats).unwrap();
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            std::fs::write(mats.join(format!("{name}_color.png")), painted(i * 5)).unwrap();
            std::fs::write(mats.join(format!("{name}.vmat")), format!("Layer0\n{{\n\tshader \"hero.vfx\"\n\tTextureColor \"materials/{name}_color.png\"\n}}\n")).unwrap();
        }
        let sign = || {
            let o = Command::new(env!("CARGO_BIN_EXE_magician"))
                .args(["sign", &addon.to_string_lossy(), "--key", "Jane Example", "--mod", "threads", "--date", "2026-12-01"])
                .current_dir(&d)
                .env("MAGICIAN_MARK_SECRET", "one secret")
                .env("MAGICIAN_THREADS", threads)
                .env("MAGICIAN_CONFIG", d.join("config.txt"))
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(0), "{}", text(&o));
            String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.starts_with("signed")).map(String::from).collect::<Vec<_>>()
        };
        let rows = sign();
        assert_eq!(rows.len(), 3);
        let files = || ["materials/a_color.png", "materials/b_color.png", "materials/c_color.png", "magician.signed"].map(|f| std::fs::read(addon.join(f)).unwrap());
        let first = files();
        assert!(sign().is_empty());
        assert_eq!(files(), first, "signing again changed a file");
        (rows, first)
    };
    assert_eq!(run("1"), run("7"));
    let _ = std::fs::remove_dir_all(&d);
}

/// The RGBA8888 texture a compiler makes of a PNG.
fn compiled(png: &Path) -> Vec<u8> {
    let (w, h, px, _) = mark::png::read(&std::fs::read(png).unwrap()).unwrap();
    let mut t = resource::synth_with(&[], &[(*b"DATA", resource::texture::synth_header(w as u16, h as u16, 4))]);
    t.extend_from_slice(&px);
    t
}

/// A compiled model of a few triangles; `far` moves one corner.
fn small_model(far: f32) -> Vec<u8> {
    use mesh::synth::{model, SynthDraw, SynthMesh, SynthModel};
    let positions = vec![[0.0, 0.0, 0.0], [9.0, 1.0, 0.0], [2.0, 14.0, 3.0], [far, 2.0, 21.0], [5.0, 30.0, 11.0], [17.0, 8.0, 4.0]];
    let n = positions.len();
    let draw = SynthDraw {
        material: "materials/hero.vmat".into(),
        positions,
        normals: vec![[0.0, 0.0, 1.0]; n],
        uvs: vec![[0.5, 0.5]; n],
        joints: vec![[0; 4]; n],
        weights: vec![[1.0, 0.0, 0.0, 0.0]; n],
        tris: vec![[0, 1, 2], [0, 2, 3], [2, 4, 3], [1, 5, 3], [5, 4, 2]],
    };
    model(&SynthModel { name: "hero".into(), meshes: vec![SynthMesh { name: "body".into(), lod_mask: 1, draws: vec![draw], bones: vec![("root".into(), [0.0; 3])], no_uv: false }], skeleton: vec![("root".into(), -1, [0.0; 3])], raw: true, ..Default::default() })
}

/// `[mark] sign` in a mod.toml: `release` signs the sources before it compiles them and names each one it wrote, is
/// refused before anything runs without the secret, and never packages unsigned textures as signed ones. It also binds
/// the models of the pak it wrote, and `verify` tells an old binding from a good one.
#[test]
fn a_release_signs_its_sources_and_binds_its_models_or_is_refused() {
    let d = scratch("release-signs");
    let game = fake_install(&d, "6864", b"valve clip").to_string_lossy().into_owned();
    let csdk = d.join("csdk");
    let src = csdk.join("content").join("citadel_addons").join("a");
    let built = csdk.join("game").join("citadel_addons").join("a");
    let bin = csdk.join("game").join("bin").join("win64");
    for dir in [src.join("materials"), src.join("models"), src.join("particles"), built.join("materials"), built.join("models"), bin.clone()] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let png = src.join("materials").join("hero_color.png");
    std::fs::write(&png, painted(0)).unwrap();
    std::fs::write(src.join("materials").join("hero.vmat"), "Layer0\n{\n\tshader \"hero.vfx\"\n\tTextureColor \"materials/hero_color.png\"\n}\n").unwrap();
    std::fs::write(src.join("models").join("hero.vmdl"), "<!-- kv3 -->\n{ }\n").unwrap();
    std::fs::write(built.join("materials").join("hero.vmat_c"), resource::synth(&["materials/hero_color_png_12345678.vtex"])).unwrap();
    std::fs::write(built.join("models").join("hero.vmdl_c"), small_model(3.0)).unwrap();
    // a source the compiler can't read stops a real compile before resourcecompiler.exe would be run
    let bom = src.join("particles").join("x.vpcf");
    std::fs::write(&bom, "\u{feff}<!-- kv3 -->\n{ }\n").unwrap();
    std::fs::write(bin.join("resourcecompiler.exe"), b"never run").unwrap();
    let out = d.join("mod");
    std::fs::create_dir_all(&out).unwrap();
    let toml = out.join("mod.toml");
    let says = |sign: &str| std::fs::write(&toml, format!("[mod]\nslug = \"hero-skin\"\nauthor = \"Jane Example\"\n[mark]\n{sign}\n")).unwrap();
    let pak = out.join("pak10_dir.vpk");
    let run = |args: &[&str], secret: Option<&str>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_magician"));
        c.args(args).current_dir(&out).env_remove("MAGICIAN_POLICY").env_remove("MAGICIAN_MARK_SECRET").env("MAGICIAN_REFERENCE", d.join("reference")).env("MAGICIAN_CONFIG", d.join("config.txt"));
        if let Some(s) = secret {
            c.env("MAGICIAN_MARK_SECRET", s);
        }
        c.output().unwrap()
    };
    let release = |extra: &[&str], secret: Option<&str>| {
        let (c, p, t) = (csdk.to_string_lossy(), pak.to_string_lossy(), toml.to_string_lossy());
        let mut a = vec!["release", "a", "--hero", "hero_lash", "--csdk", &c, "--out", &p, "--game", &game, "--mod", &t];
        a.extend(extra);
        run(&a, secret)
    };
    let plain = std::fs::read(&png).unwrap();

    // it has to be signed and there is no secret: refused, and nothing was touched
    says("sign = true");
    let o = release(&[], None);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(text(&o).contains("MAGICIAN_MARK_SECRET is not set") && text(&o).contains("Nothing was compiled"), "{}", text(&o));
    // what was compiled from unsigned sources is not packaged as a signed release
    let o = release(&["--no-compile"], Some("one secret"));
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert!(text(&o).contains("its sources were never signed"), "{}", text(&o));
    assert_eq!(std::fs::read(&png).unwrap(), plain);
    assert!(!pak.exists());

    // with it, the sources are signed before the compiler is reached, and each file written is named
    let o = release(&[], Some("one secret"));
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("written: materials/hero_color.png") && text(&o).contains("byte-order mark"), "{}", text(&o));
    let signed = std::fs::read(&png).unwrap();
    assert_ne!(signed, plain);
    let manifest = std::fs::read(src.join("magician.signed")).unwrap();
    assert!(String::from_utf8_lossy(&manifest).contains("| mod hero_skin ("), "signed under the mod's slug");
    // and signing them again changes no file, so the compile that follows finds nothing new
    let o = release(&[], Some("one secret"));
    assert!(text(&o).contains("0 of 1 colour source(s) signed before this compile, 1 already signed"), "{}", text(&o));
    assert_eq!((std::fs::read(&png).unwrap(), std::fs::read(src.join("magician.signed")).unwrap()), (signed, manifest));
    std::fs::remove_file(&bom).unwrap();

    // the pak's own models are bound beside it, and the check after packaging sees the mark
    let texture = built.join("materials").join("hero_color_png_12345678.vtex_c");
    std::fs::write(&texture, compiled(&png)).unwrap();
    let o = release(&["--no-compile"], Some("one secret"));
    assert!(text(&o).contains("model bindings: 1 recorded") && text(&o).contains("signed: 1/1 colour textures"), "{}", text(&o));
    let bindings = std::fs::read_to_string(out.join("magician.signed")).unwrap();
    assert!(bindings.contains("# mesh\tmodels/hero.vmdl_c\t") && bindings.contains("\tpak10_dir.vpk"), "{bindings}");
    let v = run(&["verify", &pak.to_string_lossy()], Some("one secret"));
    assert!(text(&v).contains("mesh binding models/hero.vmdl_c: verified SE(3)"), "{}", text(&v));
    // no secret in anything it wrote
    assert!(!bindings.contains("one secret") && !String::from_utf8_lossy(&std::fs::read(src.join("magician.signed")).unwrap()).contains("one secret"));

    // a pak built since with another model, its bindings not recorded again: verify says which it is
    let entries = vec![("materials/hero_color.vtex_c".to_string(), compiled(&png)), ("models/hero.vmdl_c".to_string(), small_model(90.0)), ("models/new.vmdl_c".to_string(), small_model(3.0))];
    vpk::write(&pak, &entries).unwrap();
    let v = run(&["verify", &pak.to_string_lossy()], Some("one secret"));
    assert!(text(&v).contains("models/hero.vmdl_c: MISMATCH") && text(&v).contains("not the model it was recorded from"), "{}", text(&v));
    assert!(text(&v).contains("none on record for 1 model(s) of this pak: models/new.vmdl_c"), "{}", text(&v));

    // a texture compiled before its source was signed is no signed release: no pak is written
    let mut old = resource::synth_with(&[], &[(*b"DATA", resource::texture::synth_header(256, 256, 4))]);
    old.extend_from_slice(&mark::png::read(&plain).unwrap().2);
    std::fs::write(&texture, old).unwrap();
    std::fs::remove_file(&pak).unwrap();
    let o = release(&["--no-compile"], Some("one secret"));
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("don't carry the mark their sources do") && !pak.exists(), "{}", text(&o));

    // nothing said in the mod.toml: it releases, and the sources that lost their mark and the bindings that would be an
    // earlier pak's are both named
    says("# nothing");
    std::fs::write(&png, painted(9)).unwrap();
    std::fs::write(built.join("models").join("hero.vmdl_c"), small_model(90.0)).unwrap();
    let o = release(&["--no-compile"], None);
    assert!(text(&o).contains("1 source(s) changed since signing"), "{}", text(&o));
    assert!(text(&o).contains("model bindings: not recorded, because MAGICIAN_MARK_SECRET is not set. 1 in "), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}

/// Another mod's pak in the way of a proof is named, with the files it wins and gives, wherever the proof is asked for.
#[test]
fn a_proof_seen_beside_other_files_names_the_pak_in_its_way() {
    let d = scratch("proof-beside");
    let game = fake_rig_install(&d, "6865", &["pelvis", "head"], b"valve clip").to_string_lossy().into_owned();
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let toml = d.join("mod.toml");
    let ts = toml.to_string_lossy().into_owned();
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    // a clip, and a model that names Valve's skeleton
    let addons = PathBuf::from(&game).join("citadel/addons");
    let ours = addons.join("pak10_dir.vpk");
    let model = resource::synth_with(&["models/heroes/x/x.vnmskel"], &[(*b"DATA", resource::kv3::encode(&resource::kv3::parse_text("{ m_name = \"ours\" m_vecNmSkeletonRefs = [ \"models/heroes/x/x.vnmskel\" ] }").unwrap()))]);
    vpk::write(&ours, &[(CLIP.to_string(), kv3_file("{ m_name = \"ours\" }")), (MODEL.to_string(), model)]).unwrap();
    let crc = vpk::crc32(&std::fs::read(&ours).unwrap());
    std::fs::write(addons.join(".magician-installed.tsv"), format!("pak10_dir.vpk\t{crc:08x}\tmod_a\n")).unwrap();
    assert_eq!(magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-20"]).status.code(), Some(0));
    let (code, doc) = check_doc(&d, &ts, &game);
    assert_eq!(code, Some(0), "{doc}");

    // another mod below it takes its clip, and the skeleton its model names
    let theirs = addons.join("pak05_dir.vpk");
    vpk::write(&theirs, &[(CLIP.to_string(), kv3_file("{ m_name = \"theirs\" }")), (SKEL.to_string(), kv3_file("{ m_boneIDs = [ \"pelvis\", \"head\" ] }"))]).unwrap();
    let mine = std::fs::read_to_string(addons.join(".magician-installed.tsv")).unwrap();
    let crc = vpk::crc32(&std::fs::read(&theirs).unwrap());
    std::fs::write(addons.join(".magician-installed.tsv"), format!("pak05_dir.vpk\t{crc:08x}\tmod_b\n{mine}")).unwrap();
    let way = format!("pak05_dir.vpk (mod_b) wins 1 of its files ({CLIP}) and holds 1 other file(s) it loads ({SKEL})");
    let (code, doc) = check_doc(&d, &ts, &game);
    assert_eq!(code, Some(4), "{doc}");
    assert!(doc.contains(&format!("what the game loads for these bytes is not what the pass on 6865 saw: {way}")), "{doc}");
    assert!(doc.contains(&format!("\"others\":[{{\"pak\":\"pak05_dir.vpk\",\"owner\":\"mod_b\",\"wins\":[\"{CLIP}\"],\"gives\":[\"{SKEL}\"]}}]")), "{doc}");
    let o = magician(&d, &["patchday", "--game", &game, "--mod", &ts]);
    let out = text(&o);
    assert!(out.contains(&way) && out.contains("6865 (these bytes, with other files around them than now)") && !out.contains("claimed for other bytes"), "{out}");
    assert!(out.contains("its passes on 6865 saw other files than the game loads for it now"), "{out}");
    // a proof made with it there says so, and is lost again when it goes
    let o = magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-21"]);
    assert!(o.status.success() && text(&o).contains(&format!("note: seen while {way}")), "{}", text(&o));
    assert_eq!(check_doc(&d, &ts, &game).0, Some(0));
    std::fs::remove_file(d.join("proofs.tsv")).unwrap();
    assert!(magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-21"]).status.success());
    std::fs::remove_file(&theirs).unwrap();
    std::fs::write(addons.join(".magician-installed.tsv"), mine).unwrap();
    let (code, doc) = check_doc(&d, &ts, &game);
    assert_eq!(code, Some(4), "{doc}");
    assert!(doc.contains("no other installed pak has a file in it now, so the pass was seen with one that is gone since"), "{doc}");
    let _ = std::fs::remove_dir_all(&d);
}

/// What a pass filmed is held while its paks are in, and a proof with that pass as its evidence is of those files.
#[test]
fn a_proof_can_be_recorded_after_the_paks_are_out() {
    let d = scratch("proof-held");
    let toml = d.join("mod.toml");
    let ts = toml.to_string_lossy().into_owned();
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    let game = fake_rig_install(&d, "6865", &["pelvis"], b"valve clip").to_string_lossy().into_owned();
    let pass = d.join("pass");
    std::fs::create_dir_all(&pass).unwrap();
    std::fs::write(pass.join("index.md"), "# pass\n").unwrap();
    let ps = pass.to_string_lossy().into_owned();
    let pak = PathBuf::from(&game).join("citadel/addons/pak10_dir.vpk");
    let copy = d.join("copy").join("pak10_dir.vpk");
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::copy(&pak, &copy).unwrap();

    // held, and nothing recorded
    let o = magician(&d, &["prove", &ts, "--game", &game, "--hold", "--evidence", &ps, "--build", "6865"]);
    assert!(o.status.success() && text(&o).contains("held in"), "{}", text(&o));
    assert!(!d.join("proofs.tsv").exists() && std::fs::read_to_string(&toml).unwrap().contains("builds = []"));
    let held = std::fs::read_to_string(pass.join("filmed.tsv")).unwrap();
    assert!(held.starts_with("# magician filmed/1") && held.contains("It is no proof"), "{held}");
    // on another build, or with no folder to hold it in, it is refused
    let o = magician(&d, &["prove", &ts, "--game", &game, "--hold", "--evidence", &ps, "--build", "6864"]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert_eq!(magician(&d, &["prove", &ts, "--game", &game, "--hold"]).status.code(), Some(2));

    // the paks go out and another build of the mod goes in: the proof is of what the pass filmed
    let filmed = sha256_hex(&std::fs::read(&copy).unwrap());
    vpk::write(&pak, &[(CLIP.to_string(), b"another build".to_vec())]).unwrap();
    let crc = vpk::crc32(&std::fs::read(&pak).unwrap());
    std::fs::write(pak.with_file_name(".magician-installed.tsv"), format!("pak10_dir.vpk\t{crc:08x}\tmod_a\n")).unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game, "--evidence", &ps, "--date", "2026-11-21"]);
    assert!(o.status.success() && text(&o).contains("these are the files that pass filmed"), "{}", text(&o));
    let row = std::fs::read_to_string(d.join("proofs.tsv")).unwrap().lines().last().unwrap().to_string();
    let c: Vec<&str> = row.split('\t').collect();
    assert!(c.len() == 10 && c[6] == filmed && c[8] == sha256_hex(b"# pass\n"), "{row}");
    // naming the same paks from elsewhere is the same proof, with what the game loaded for them
    std::fs::remove_file(d.join("proofs.tsv")).unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game, "--pak", &copy.to_string_lossy(), "--evidence", &ps, "--date", "2026-11-21"]);
    assert!(o.status.success() && std::fs::read_to_string(d.join("proofs.tsv")).unwrap().contains(c[9]), "{}", text(&o));
    // on the build the pass was filmed on, and no other
    let o = magician(&d, &["prove", &ts, "--game", &game, "--pak", &copy.to_string_lossy(), "--evidence", &ps, "--build", "6861", "--date", "2026-11-21"]);
    let rows = std::fs::read_to_string(d.join("proofs.tsv")).unwrap();
    assert!(o.status.success() && rows.lines().any(|l| l.starts_with("6861\t") && l.split('\t').count() == 9), "{rows}");
    // paks the pass did not film are said to be others
    let o = magician(&d, &["prove", &ts, "--game", &game, "--pak", &pak.to_string_lossy(), "--evidence", &ps, "--date", "2026-11-21"]);
    assert!(text(&o).contains("filmed other files than the ones named here"), "{}", text(&o));

    // another build named, another mod's pass and a record that was edited are refused, with nothing written
    let before = std::fs::read_to_string(d.join("proofs.tsv")).unwrap();
    let refused = |args: &[&str], why: &str| {
        let o = magician(&d, &[&["prove", &ts, "--game", &game, "--evidence", &ps], args].concat());
        assert!(o.status.code() == Some(3) && text(&o).contains(why), "{}", text(&o));
        assert_eq!(std::fs::read_to_string(d.join("proofs.tsv")).unwrap(), before);
    };
    refused(&["--build", "6864"], "filmed on build 6865, not 6864");
    std::fs::write(pass.join("filmed.tsv"), held.replace("mod_a", "mod_b")).unwrap();
    refused(&[], "another mod");
    std::fs::write(pass.join("filmed.tsv"), held.replace(&filmed, &"0".repeat(64))).unwrap();
    refused(&[], "not as a pass wrote it");
    let _ = std::fs::remove_dir_all(&d);
}

/// A contract the bytes lost is refused while the paks are in, so no pass of them holds anything to prove later.
#[test]
fn a_held_pass_answers_for_the_drift_as_a_proof_does() {
    let d = scratch("proof-held-drift");
    let toml = d.join("mod.toml");
    let ts = toml.to_string_lossy().into_owned();
    std::fs::write(&toml, "[mod]\nslug = \"mod-a\"\n[proven]\nbuilds = []\n").unwrap();
    let game = fake_rig_install(&d, "6864", &["pelvis"], b"valve clip v1").to_string_lossy().into_owned();
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    assert_eq!(magician(&d, &["prove", &ts, "--game", &game, "--date", "2026-11-20"]).status.code(), Some(0));
    fake_rig_install(&d, "6865", &["pelvis"], b"valve clip v2");
    assert_eq!(magician(&d, &["baseline", "--game", &game]).status.code(), Some(0));
    let ps = d.join("pass").to_string_lossy().into_owned();
    std::fs::create_dir_all(&ps).unwrap();
    assert!(magician(&d, &["prove", &ts, "--game", &game, "--hold", "--evidence", &ps]).status.success());
    let addons = PathBuf::from(&game).join("citadel/addons");
    std::fs::remove_file(addons.join("pak10_dir.vpk")).unwrap();
    std::fs::write(addons.join(".magician-installed.tsv"), "").unwrap();
    let o = magician(&d, &["prove", &ts, "--game", &game, "--evidence", &ps, "--json"]);
    assert!(o.status.success() && text(&o).contains("\"drift\":{\"from\":\"6864\",\"to\":\"6865\",\"state\":\"re-prove\",\"changed\":1,\"rig\":0}"), "{}", text(&o));
    let _ = std::fs::remove_dir_all(&d);
}
