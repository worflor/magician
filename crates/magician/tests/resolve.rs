//! `refs` and `scan` find a referenced file the way lint does: in the pak(s) given, then in the game. Each test is one
//! wrong answer they gave before they shared a resolver. A made-up game folder; nothing real is read.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use std::path::{Path, PathBuf};
use std::process::Command;

const IN_PAK: &str = "materials/mine/own.vtex_c";
const IN_GAME: &str = "materials/default/valve.vtex_c";
const NOWHERE: &str = "materials/mine/lost.vtex_c";
const MATERIAL: &str = "materials/mine/m.vmat_c";

/// A scratch folder with a game of one file and a mod pak whose material names one of its own files, one of the
/// game's and one that is nowhere.
fn scratch(name: &str) -> (PathBuf, PathBuf) {
    let d = std::env::temp_dir().join(format!("magician-resolve-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let game = d.join("game");
    for side in ["citadel", "core"] {
        std::fs::create_dir_all(game.join(side)).unwrap();
        let file = if side == "citadel" { IN_GAME } else { "materials/core.vtex_c" };
        vpk::write(&game.join(side).join("pak01_dir.vpk"), &[(file.to_string(), b"valve".to_vec())]).unwrap();
    }
    std::fs::write(game.join("citadel").join("steam.inf"), "ClientVersion=1234\n").unwrap();
    let pak = d.join("pak10_dir.vpk");
    vpk::write(&pak, &[
        (MATERIAL.to_string(), resource::synth_with(&["materials/mine/own.vtex", "materials/default/valve.vtex", "materials/mine/lost.vtex"], &[])),
        (IN_PAK.to_string(), b"ours".to_vec()),
    ]).unwrap();
    (d, pak)
}

fn magician(dir: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(args)
        .env("MAGICIAN_REFERENCE", dir.join("reference"))
        .env("MAGICIAN_CONFIG", dir.join("config.txt"))
        .env("DEADLOCK_GAME", dir.join("game"))
        .env("MAGICIAN_NO_CACHE", "1")
        .env_remove("MAGICIAN_POLICY")
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

#[test]
fn refs_looks_in_the_game_after_the_pak() {
    let (d, pak) = scratch("refs");
    let (code, out) = magician(&d, &["refs", pak.to_str().unwrap(), MATERIAL]);
    assert_eq!(code, 0, "{out}");
    let line = |p: &str| out.lines().find(|l| l.ends_with(p)).unwrap_or_else(|| panic!("no {p}: {out}")).split_whitespace().collect::<Vec<_>>();
    assert_eq!(line(IN_PAK)[..2], ["ok", "pak10_dir.vpk"], "{out}");
    // the wrong answer: a file the game has, called unresolved
    assert_eq!(line(IN_GAME)[..2], ["ok", "game"], "{out}");
    assert_eq!(line(NOWHERE)[..2], ["--", "missing"], "{out}");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn scan_looks_in_the_pak_before_the_game() {
    let (d, pak) = scratch("scan");
    let (code, out) = magician(&d, &["scan", pak.to_str().unwrap(), "materials/mine/m"]);
    assert_eq!(code, 0, "{out}");
    // the wrong answer: a file in the pak being scanned, called unresolved
    assert!(out.contains("1 unresolved targets") && out.contains(&format!("unresolved {NOWHERE}")), "{out}");
    assert!(!out.contains(&format!("unresolved {IN_PAK}")) && !out.contains(&format!("unresolved {IN_GAME}")), "{out}");
    assert!(out.contains("1 in pak10_dir.vpk") && out.contains("1 in the game"), "{out}");
    // a second pak given holds what the first lacks
    let more = d.join("pak11_dir.vpk");
    vpk::write(&more, &[(NOWHERE.to_string(), b"found".to_vec())]).unwrap();
    let (_, out) = magician(&d, &["scan", pak.to_str().unwrap(), "materials/mine/m", "--with", more.to_str().unwrap()]);
    assert!(out.contains("0 unresolved targets") && out.contains("1 in pak11_dir.vpk"), "{out}");
    std::fs::remove_dir_all(&d).unwrap();
}
