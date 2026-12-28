//! `material export --images` then `material apply --images`: the setup and its images reach a new material with no
//! other program, the images go only where git will not take them, and nothing is written over.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use resource::kv3::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn magician(dir: &Path, args: &[&str]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_magician"))
        .args(args)
        .current_dir(dir)
        .env("MAGICIAN_REFERENCE", dir.join("reference"))
        .env("MAGICIAN_CONFIG", dir.join("config.txt"))
        .env("DEADLOCK_GAME", dir.join("no-game"))
        .env("MAGICIAN_NO_CACHE", "1")
        .output()
        .unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

fn texture(rgba: [u8; 4]) -> Vec<u8> {
    let image = mark::image::Image::new(8, 8, rgba.repeat(64));
    mark::bc::vtex_c(std::slice::from_ref(&image), mark::bc::Format::Bc7)
}

/// A compiled material of three slots, compiled from `image` among others, and its textures.
fn pak(dir: &Path, image: &str) -> PathBuf {
    pak_with(dir, image, &[], &[])
}

/// The same with more features on and more slots filled, each from a texture of its own.
fn pak_with(dir: &Path, image: &str, features: &[&str], more: &[(&str, &str)]) -> PathBuf {
    let s = |v: &str| Value::Str(v.into());
    let obj = |v: Vec<(&str, Value)>| Value::Object(v.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
    let slot = |name: &str, tex: &str| obj(vec![("m_name", s(name)), ("m_pValue", s(tex))]);
    let mut slots = vec![slot("g_tColor", "materials/a/c.vtex"), slot("g_tNormalRoughness", "materials/a/n.vtex"), slot("g_tAmbientOcclusion", "materials/default/default_ao.vtex")];
    slots.extend(more.iter().map(|(name, tex)| slot(name, tex)));
    let data = obj(vec![
        ("m_materialName", s("materials/a/cloth.vmat")),
        ("m_shaderName", s("pbr.vfx")),
        ("m_intParams", Value::Array(features.iter().map(|f| obj(vec![("m_name", s(f)), ("m_nValue", Value::Int(1))])).collect())),
        ("m_textureParams", Value::Array(slots)),
    ]);
    let red = obj(vec![("m_ArgumentDependencies", Value::Array(vec![obj(vec![("m_ParameterType", s("ImageArg")), ("m_ParameterName", s(image))])]))]);
    let material = resource::synth_with(&[], &[(*b"DATA", resource::kv3::encode(&data)), (*b"RED2", resource::kv3::encode(&red))]);
    let at = dir.join("pak10_dir.vpk");
    let mut files = vec![
        ("materials/a/cloth.vmat_c".to_string(), material),
        ("materials/a/c.vtex_c".to_string(), texture([200, 100, 50, 30])),
        // hemi-octahedral (0.5, 0.5) is the flat normal; blue is roughness
        ("materials/a/n.vtex_c".to_string(), texture([128, 128, 180, 255])),
    ];
    files.extend(more.iter().map(|(_, tex)| (format!("{tex}_c"), texture([90, 60, 30, 220]))));
    vpk::write(&at, &files).unwrap();
    at
}

fn png(at: &Path) -> (usize, usize, Vec<u8>) {
    let (w, h, rgba, _) = mark::png::read(&std::fs::read(at).unwrap()).unwrap();
    (w, h, rgba)
}

fn near(got: &[u8], want: [u8; 3]) -> bool {
    got[..3].iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3)
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("magician-images-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("mod/source/reference")).unwrap();
    std::fs::write(d.join("mod/mod.toml"), "[mod]\nslug = \"probe\"\n").unwrap();
    d
}

#[test]
fn export_then_apply_leaves_nothing_to_make() {
    let d = scratch("flow");
    pak(&d, "materials/a/cloth_color.tga");
    let spec = "pak10_dir.vpk:materials/a/cloth.vmat";
    let (code, out) = magician(&d, &["material", "export", spec, "--out", "mod/source/reference/setup.preset", "--images", "mod/source/reference/cloth"]);
    assert_eq!(code, 0, "{out}");
    let dir = d.join("mod/source/reference/cloth/materials/a");
    // the compile's own image name, as a png; the rest are named after the material
    let (w, h, color) = png(&dir.join("cloth_color.png"));
    assert!((w, h) == (8, 8) && near(&color, [200, 100, 50]), "{color:?}");
    assert!(near(&png(&dir.join("cloth_metal.png")).2, [30, 30, 30]), "metalness is the colour's alpha");
    assert!(near(&png(&dir.join("cloth_rough.png")).2, [180, 180, 180]));
    assert!(near(&png(&dir.join("cloth_normal.png")).2, [128, 128, 255]), "a flat normal");
    assert!(!dir.join("cloth_ao.png").exists(), "the engine's default is not an image of the material");
    let preset = std::fs::read_to_string(d.join("mod/source/reference/setup.preset")).unwrap();
    assert!(preset.contains("input\tTextureColor1\t{base}_color.png"), "{preset}");

    let (code, out) = magician(&d, &["material", "apply", "mod/source/reference/setup.preset", "--to", "mod/addon/materials/new/silk.vmat", "--images", "mod/source/reference/cloth"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("4 input(s), 0 still to make"), "{out}");
    let new = d.join("mod/addon/materials/new");
    assert!(new.join("silk_color.png").is_file() && new.join("silk_normal.png").is_file());
    let ignored = std::fs::read_to_string(new.join(".gitignore")).unwrap();
    for f in ["silk_color.png", "silk_metal.png", "silk_rough.png", "silk_normal.png"] {
        assert!(ignored.lines().any(|l| l == f), "{ignored}");
    }
    // the images are there: a second apply would write over them
    std::fs::write(new.join("silk_color.png"), b"mine now").unwrap();
    std::fs::remove_file(new.join("silk.vmat")).unwrap();
    let (code, out) = magician(&d, &["material", "apply", "mod/source/reference/setup.preset", "--to", "mod/addon/materials/new/silk.vmat", "--images", "mod/source/reference/cloth"]);
    assert_eq!(code, 3, "{out}");
    assert_eq!(std::fs::read(new.join("silk_color.png")).unwrap(), b"mine now");
    assert!(!new.join("silk.vmat").exists(), "refused before anything is written");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_second_albedo_is_carried_and_a_slot_that_is_not_is_named() {
    let d = scratch("albedo");
    pak_with(
        &d,
        "models/heroes/x/cloth_color.png",
        &["F_USE_NPR_LIGHTING", "F_USE_STATUS_EFFECTS_PROXY"],
        &[("g_tAltColor_Reveal", "materials/a/alt.vtex"), ("g_tSomethingNew", "materials/a/new.vtex")],
    );
    let (preset, images) = ("mod/source/reference/setup.preset", "mod/source/reference/cloth");
    let (code, said) = magician(&d, &["material", "export", "pak10_dir.vpk:materials/a/cloth.vmat", "--out", preset, "--images", images]);
    assert_eq!(code, 0, "{said}");
    // the shader reads the colour with its layer and the reveal without
    let text = std::fs::read_to_string(d.join(preset)).unwrap();
    assert!(text.contains("input\tTextureAltColor1\t{base}_altcolor.png") && text.contains("input\tTextureAltTextureReveal\t{base}_reveal.png"), "{text}");
    assert!(text.contains("# not carried g_tSomethingNew: materials/a/new.vtex") && !text.contains("not carried g_tAlt"), "{text}");
    assert!(said.contains("g_tSomethingNew is not in the preset"), "{said}");
    let dir = d.join(images).join("materials/a");
    assert!(near(&png(&dir.join("cloth_altcolor.png")).2, [90, 60, 30]) && near(&png(&dir.join("cloth_reveal.png")).2, [220, 220, 220]));
    // a preset with the note in it applies as before
    let (code, said) = magician(&d, &["material", "apply", preset, "--to", "mod/addon/materials/new/silk.vmat", "--images", images]);
    assert!(code == 0 && said.contains("0 still to make"), "{said}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn images_go_only_where_git_will_not_take_them_and_stay_inside() {
    let d = scratch("guard");
    pak(&d, "materials/a/cloth_color.png");
    let spec = "pak10_dir.vpk:materials/a/cloth.vmat";
    let export = |to: &str| magician(&d, &["material", "export", spec, "--out", "p.preset", "--images", to]);
    // in the mod, outside the ignored folders
    let (code, out) = export("mod/addon");
    assert!(code == 3 && out.contains("source"), "{out}");
    assert!(!d.join("mod/addon").exists());
    // and by way of one of them
    std::fs::create_dir_all(d.join("mod/source/reference")).unwrap();
    let (code, out) = export("mod/source/reference/../textures");
    assert!(code == 3 && !d.join("mod/source/textures").exists(), "{out}");
    // outside a mod: a new folder is ignored whole, and a second export does not write over the first
    let (code, out) = export("loose");
    assert_eq!(code, 0, "{out}");
    assert!(std::fs::read_to_string(d.join("loose/.gitignore")).unwrap().lines().any(|l| l == "*"));
    let (code, out) = export("loose");
    assert!(code == 3 && out.contains("already exists"), "{out}");
    // a folder that holds other things is not one to fill
    std::fs::create_dir_all(d.join("work")).unwrap();
    std::fs::write(d.join("work/notes.txt"), "x").unwrap();
    assert_eq!(export("work").0, 3);
    // a material that names an image outside the folder
    pak(&d, "materials/../../../escape_color.png");
    let (code, out) = export("escape");
    assert!(code == 1 && out.contains("not a path inside"), "{out}");
    assert!(!d.join("escape_color.png").exists());
    // and a preset that does, on apply
    std::fs::write(d.join("bad.preset"), "magician-material-preset\t1\nshader\tpbr.vfx\ninput\tTextureColor1\t../../../x.png\n").unwrap();
    let (code, out) = magician(&d, &["material", "apply", "bad.preset", "--to", "mod/addon/materials/new/silk.vmat"]);
    assert!(code == 1 && out.contains("not a path inside"), "{out}");
    assert!(!d.join("mod/addon").exists());
    std::fs::remove_dir_all(&d).unwrap();
}
