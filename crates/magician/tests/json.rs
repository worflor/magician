//! `--json` prints one JSON document on stdout in every outcome, with a `schema` first. Each command is run on small
//! made-up paks and a made-up game folder; nothing real is read.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use std::path::{Path, PathBuf};
use std::process::Command;

/// The end of the JSON value that starts at `i`, or None when it is not one.
fn value(b: &[u8], mut i: usize) -> Option<usize> {
    let ws = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    i = ws(i);
    match *b.get(i)? {
        b'"' => {
            i += 1;
            while *b.get(i)? != b'"' {
                if b[i] < 0x20 {
                    return None;
                }
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            Some(i + 1)
        }
        open @ (b'{' | b'[') => {
            let close = if open == b'{' { b'}' } else { b']' };
            i = ws(i + 1);
            if *b.get(i)? == close {
                return Some(i + 1);
            }
            loop {
                if open == b'{' {
                    i = ws(value(b, i)?);
                    if *b.get(i)? != b':' {
                        return None;
                    }
                    i += 1;
                }
                i = ws(value(b, i)?);
                match *b.get(i)? {
                    b',' => i += 1,
                    c if c == close => return Some(i + 1),
                    _ => return None,
                }
            }
        }
        _ => {
            let start = i;
            while b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)) {
                i += 1;
            }
            let word = std::str::from_utf8(&b[start..i]).ok()?;
            (matches!(word, "true" | "false" | "null") || word.parse::<f64>().is_ok_and(f64::is_finite)).then_some(i)
        }
    }
}

fn one_document(out: &str) -> bool {
    value(out.as_bytes(), 0).is_some_and(|end| out[end..].trim().is_empty())
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("magician-json-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let game = d.join("game");
    for side in ["citadel", "core"] {
        std::fs::create_dir_all(game.join(side)).unwrap();
        vpk::write(game.join(side).join("pak01_dir.vpk"), &[(format!("materials/{side}.vtex_c"), b"valve".to_vec())]).unwrap();
    }
    std::fs::write(game.join("citadel").join("steam.inf"), "ClientVersion=1234\n").unwrap();
    d
}

/// Exit code and stdout.
fn magician(dir: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(args)
        .current_dir(dir)
        .env("MAGICIAN_REFERENCE", dir.join("reference"))
        .env("MAGICIAN_CONFIG", dir.join("config.txt"))
        .env("DEADLOCK_GAME", dir.join("game"))
        .env("MAGICIAN_NO_CACHE", "1")
        .env_remove("MAGICIAN_POLICY")
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Run with `--json`, expect the exit code and exactly one document of that schema.
fn doc(dir: &Path, args: &[&str], code: i32, schema: &str) -> String {
    let mut a = args.to_vec();
    a.push("--json");
    let (got, out) = magician(dir, &a);
    assert!(one_document(&out), "{args:?}: not one JSON document:\n{out}");
    assert!(out.starts_with(&format!("{{\"schema\":\"magician.{schema}\"")), "{args:?}: {out}");
    assert_eq!(got, code, "{args:?}: {out}");
    out
}

#[test]
fn every_outcome_is_one_document() {
    let d = scratch("all");
    let image = mark::image::Image::new(8, 8, vec![128; 8 * 8 * 4]);
    let texture = mark::bc::vtex_c(std::slice::from_ref(&image), mark::bc::Format::Bc7);
    let model = mesh::cloth::synth_model(mesh::cloth::fixture());
    let files = vec![
        ("materials/a \"quoted\".vtex_c".to_string(), texture),
        ("materials/m.vmat_c".to_string(), resource::synth_with(&["materials/core.vtex", "materials/lost.vtex"], &[])),
        ("models/c.vmdl_c".to_string(), model),
    ];
    vpk::write(d.join("pak10_dir.vpk"), &files).unwrap();
    vpk::write(d.join("pak11_dir.vpk"), &files[..2]).unwrap();
    // a second pak of the same mod, with a file of its own
    vpk::write(d.join("pak12_dir.vpk"), &[("materials/extra.txt".to_string(), b"extra".to_vec())]).unwrap();
    let out = doc(&d, &["ls", "pak10_dir.vpk"], 0, "ls/1");
    assert!(out.contains("\"total\":3") && out.contains("materials/a \\\"quoted\\\".vtex_c"), "{out}");
    doc(&d, &["diff", "pak10_dir.vpk", "pak10_dir.vpk"], 0, "diff/1");
    let out = doc(&d, &["diff", "pak10_dir.vpk", "pak11_dir.vpk"], 1, "diff/1");
    assert!(out.contains("\"only_a\":1") && out.contains("\"change\":\"only_a\""), "{out}");
    let out = doc(&d, &["refs", "pak10_dir.vpk", "materials/m.vmat_c"], 0, "refs/1");
    assert!(out.contains("\"unresolved\":1") && out.contains("\"found\":\"game\""), "{out}");
    doc(&d, &["scan", "pak10_dir.vpk", "materials/"], 0, "scan/1");
    let out = doc(&d, &["textures", "pak10_dir.vpk"], 0, "textures/1");
    assert!(out.contains("\"format\":\"BC7\""), "{out}");
    let out = doc(&d, &["dump", "pak10_dir.vpk", "materials/a \"quoted\".vtex_c"], 0, "dump/1");
    assert!(out.contains("\"width\":8"), "{out}");
    let out = doc(&d, &["dump", "pak10_dir.vpk", "models/c.vmdl_c", "--block", "PHYS"], 0, "dump/1");
    assert!(out.contains("m_pFeModel"), "{out}");
    let out = doc(&d, &["cloth", "pak10_dir.vpk", "models/c.vmdl_c", "--shapes"], 0, "cloth/1");
    assert!(out.contains("\"cloth\":true") && out.contains("\"valve\":\"no file\"") && out.contains("\"chain\":\"skirt\""), "{out}");
    let out = doc(&d, &["verify", "pak10_dir.vpk", "--key", "test"], 0, "verify/1");
    assert!(out.contains("\"textures\":1") && out.contains("\"payload\":null"), "{out}");
    doc(&d, &["policy"], 0, "policy/1");
    let out = doc(&d, &["policy", "--template"], 0, "policy/1");
    assert!(out.contains("\"template\""), "{out}");
    let out = doc(&d, &["rubric"], 0, "rubric/1");
    assert!(out.contains("\"rules_version\""), "{out}");
    let out = doc(&d, &["paths"], 0, "paths/1");
    assert!(out.contains("\"name\":\"game\"") && out.contains("\"mod\":null"), "{out}");
    let out = doc(&d, &["init", "pak10_dir.vpk", "--out", "mod"], 0, "init/1");
    assert!(out.contains("\"files\":3"), "{out}");
    // two paks named by the mod folder's mod.toml: `ls` there is still one document
    doc(&d, &["init", "pak10_dir.vpk", "pak12_dir.vpk", "--out", "both"], 0, "init/1");
    let out = doc(&d.join("both"), &["ls"], 0, "ls/1");
    assert!(out.contains("pak10_dir.vpk") && out.contains("pak12_dir.vpk") && out.contains("\"total\":4"), "{out}");
    let out = doc(&d.join("both"), &["paths"], 0, "paths/1");
    assert!(out.contains("\"mod\":{\"toml\""), "{out}");

    // what stops a command is a document too
    doc(&d, &["init", "pak10_dir.vpk", "--out", "mod"], 3, "error/1");
    for args in [&["ls", "none.vpk"][..], &["diff", "pak10_dir.vpk"], &["refs", "pak10_dir.vpk", "no/such.vmat_c"], &["mesh", "pak10_dir.vpk", "no.vmdl_c"], &["footprint", "nobody"], &["textures"], &["verify", "none.vpk"], &["cloth", "pak10_dir.vpk", "materials/m.vmat_c"], &["dump"], &["ls", "pak10_dir.vpk", "--bogus"], &[]] {
        doc(&d, args, 2, "error/1");
    }
    std::fs::remove_dir_all(&d).unwrap();
}
