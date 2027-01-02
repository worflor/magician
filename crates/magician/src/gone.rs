//! What a pak no longer has that the one it takes the place of did: whole files, and the parts of a model that a
//! build can drop without a word (its cloth, a mesh, a face's shapes). `release` says it before anybody plays the pak,
//! `session` before it launches the game for one, and `diff --gone` for any two.
//!
//! Lint holds a pak against the game's own files, where less is often meant: a skin may drop a hero's cape. Only the mod's own last
//! pak knows what the mod had. Leaving something out is no fault either, so this fails nothing: it counts, and says so.

use std::collections::{BTreeMap, BTreeSet};

/// The kinds of file, by what a maker calls them (one, many).
const KINDS: [(&str, &str, &[&str]); 6] = [
    ("model", "models", &["vmdl_c", "vmesh_c"]),
    ("animation clip", "animation clips", &["vnmclip_c", "vanim_c", "vseq_c"]),
    ("material", "materials", &["vmat_c"]),
    ("texture", "textures", &["vtex_c"]),
    ("sound", "sounds", &["vsnd_c"]),
    ("effect", "effects", &["vpcf_c"]),
];
const OTHER: (&str, &str) = ("other file", "other files");

fn kind(path: &str) -> (&'static str, &'static str) {
    let ext = path.rsplit('.').next().unwrap_or("");
    KINDS.iter().find(|k| k.2.contains(&ext)).map_or(OTHER, |k| (k.0, k.1))
}

/// A path without the hash a compiled texture's name carries (`..._color_png_1a2b3c4d.vtex_c`): the same texture made
/// with another setting is not one that is gone.
fn unhashed(path: &str) -> &str {
    let Some(stem) = path.strip_suffix(".vtex_c") else { return path };
    let Some((head, hash)) = stem.rsplit_once('_') else { return path };
    let made = ["_png", "_tga", "_psd", "_jpg", "_exr"].iter().any(|e| head.ends_with(e));
    if made && (4..=8).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit()) { head } else { path }
}

/// The parts of one file that have names, by kind (one, many).
type Parts = BTreeMap<(&'static str, &'static str), BTreeSet<String>>;

const CLOTH: (&str, &str) = ("cloth node", "cloth nodes");

fn parts(path: &str, data: &[u8]) -> Option<Parts> {
    let mut out = Parts::new();
    if path.ends_with(".vsndevts_c") {
        let events = resource::kv3_block(data, b"DATA")?.ok()?;
        out.insert(("sound event", "sound events"), events.members().iter().map(|(k, _)| k.to_string()).collect());
        return Some(out);
    }
    if path.ends_with(".vxml_c") {
        if let Some(ids) = lint::layout::ids(data) {
            out.insert(("layout id", "layout ids"), ids);
        }
        if let Some(types) = lint::layout::panel_types(data) {
            out.insert(("panel type", "panel types"), types);
        }
        return (!out.is_empty()).then_some(out);
    }
    if path.ends_with(".vnmskel_c") {
        let bones: BTreeSet<String> = lint::carry::bone_names(data).into_iter().filter(|n| !n.is_empty()).collect();
        if !bones.is_empty() {
            out.insert(("bone", "bones"), bones);
            return Some(out);
        }
        return None;
    }
    if path.ends_with(".vnmgraph_c") {
        let g = resource::kv3_block(data, b"DATA")?.ok()?;
        let params: BTreeSet<String> = g
            .get("m_controlParameterIDs")
            .map(|v| v.as_array().iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(str::to_string).collect())
            .unwrap_or_default();
        if !params.is_empty() {
            out.insert(("control parameter", "control parameters"), params);
            return Some(out);
        }
        return None;
    }
    if path.ends_with(".vdata_c") {
        let d = resource::kv3_block(data, b"DATA")?.ok()?;
        let keys: BTreeSet<String> = d.members().iter().filter(|(k, _)| !k.starts_with('_')).map(|(k, _)| k.to_string()).collect();
        if !keys.is_empty() {
            out.insert(("data entry", "data entries"), keys);
            return Some(out);
        }
        return None;
    }
    if path.ends_with(".vpcf_c") {
        let d = resource::kv3_block(data, b"DATA")?.ok()?;
        let children: BTreeSet<String> = d
            .get("m_Children")
            .map(|v| v.as_array().iter().filter_map(|x| x.get("m_ChildRef").and_then(resource::kv3::Value::as_str)).filter(|s| !s.is_empty()).map(str::to_string).collect())
            .unwrap_or_default();
        if !children.is_empty() {
            out.insert(("child effect", "child effects"), children);
            return Some(out);
        }
        return None;
    }
    if !path.ends_with(".vmdl_c") {
        return None;
    }
    let m = mesh::parse(data).ok()?;
    let mut put = |k, names: BTreeSet<String>| {
        out.insert(k, names);
    };
    put(("mesh", "meshes"), m.meshes.iter().map(|x| x.name.clone()).collect());
    put(("mesh with face shapes", "meshes with face shapes"), m.meshes.iter().filter(|x| x.morph).map(|x| x.name.clone()).collect());
    put(("level of detail", "levels of detail"), (0..m.lod_switch.len()).map(|i| i.to_string()).collect());
    put(("body group choice", "body group choices"), m.mesh_groups.iter().cloned().collect());
    put(("material group", "material groups"), m.material_groups.iter().map(|g| g.0.clone()).collect());
    put(("hitbox", "hitboxes"), m.hitboxes.iter().map(|h| format!("{} {}", h.set, h.name)).collect());
    // the compiler gives a proxy sheet's points bones of their own (`$cloth_m0p12`), and the cloth below counts those
    put(("bone", "bones"), m.skeleton.names.iter().filter(|n| !n.starts_with("$cloth")).cloned().collect());
    if let Ok(r) = lint::carry::rig(data) {
        put(("attachment", "attachments"), r.attachment_names);
    }
    // what the cloth lint can't read it says itself
    if let Ok(c) = mesh::cloth::read(data) {
        put(CLOTH, c.map(|c| c.names.into_iter().collect()).unwrap_or_default());
    }
    Some(out)
}

/// `8 bones (a, b, c, ...)`.
fn count(k: (&str, &str), names: &[&String]) -> String {
    let n = names.len();
    // a sheet of cloth is one thing with a hundred points
    let names = if k == CLOTH { by_chain(names) } else { names.iter().map(|n| n.to_string()).collect() };
    format!("{} {} ({}{})", n, if n == 1 { k.0 } else { k.1 }, names.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if names.len() > 3 { ", ..." } else { "" })
}

fn by_chain(names: &[&String]) -> Vec<String> {
    names.iter().map(|n| mesh::cloth::chain_key(n)).collect::<BTreeSet<_>>().into_iter().collect()
}

/// What is missing from `now`, of the kinds it has fewer of. Something under another name is not missing.
fn fewer(then: &Parts, now: &Parts) -> Vec<String> {
    then.iter()
        .filter_map(|(k, had)| {
            let has = now.get(k)?;
            if has.len() >= had.len() {
                return None;
            }
            let lost: Vec<&String> = had.difference(has).collect();
            Some(if has.is_empty() && *k == CLOTH { format!("all of its cloth, {}", count(*k, &lost)) } else if has.is_empty() { format!("every {}: {}", k.0, count(*k, &lost)) } else { count(*k, &lost) })
        })
        .collect()
}

#[derive(Debug, Default, PartialEq)]
pub struct Gone {
    /// Every path that is not there any more, a texture under another hash aside.
    pub files: Vec<String>,
    /// The kinds of file there are fewer of: (what they are called, how many there were, how many there are).
    pub kinds: Vec<(&'static str, usize, usize)>,
    /// What a file that is still there no longer has.
    pub parts: Vec<(String, Vec<String>)>,
}

impl Gone {
    /// Whether the pak has less in it, rather than something else in it: a file that was renamed or split is neither.
    pub fn less(&self) -> bool {
        !self.kinds.is_empty() || !self.parts.is_empty()
    }

    /// In one line, for the end of a run: `12 animation clips fewer (33, was 45); familiar.vmdl_c has lost all of its cloth, 129 cloth nodes (...)`.
    pub fn short(&self) -> String {
        let kinds = self.kinds.iter().map(|(k, had, has)| format!("{} fewer {k} ({has}, was {had})", had - has));
        let parts = self.parts.iter().map(|(p, l)| format!("{} has lost {}", p.rsplit('/').next().unwrap_or(p), l.join(" and ")));
        kinds.chain(parts).collect::<Vec<_>>().join("; ")
    }

    pub fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self.kinds.iter().map(|(k, had, has)| format!("{} fewer {k}: {has}, was {had}", had - has)).collect();
        out.extend(self.parts.iter().flat_map(|(p, l)| l.iter().map(move |x| format!("{p} has lost {x}"))));
        const SHOWN: usize = 12;
        out.extend(self.files.iter().take(SHOWN).map(|p| format!("gone: {p}")));
        if self.files.len() > SHOWN {
            out.push(format!("gone: {} more files (`magician diff` lists them)", self.files.len() - SHOWN));
        }
        out
    }

    pub fn json(&self) -> String {
        use crate::jsonout::{arr, Obj};
        Obj::new()
            .bool("less", self.less())
            .strs("files", &self.files)
            .raw("fewer", arr(self.kinds.iter().map(|(k, had, has)| Obj::new().str("kind", k).int("had", *had as i64).int("has", *has as i64).build())))
            .raw("parts", arr(self.parts.iter().map(|(p, l)| Obj::new().str("path", p).strs("lost", l).build())))
            .build()
    }
}

/// What `then` had and `now` has not. `now` answers for a path, and lists its own.
pub fn since(then: &vpk::Vpk, paths: &[&str], now: &(dyn Fn(&str) -> Option<Vec<u8>> + Sync)) -> Result<Gone, String> {
    let had: BTreeSet<&str> = then.entries.iter().map(|e| e.path.as_str()).collect();
    let has: BTreeSet<&str> = paths.iter().copied().collect();
    let still: BTreeSet<&str> = has.iter().map(|p| unhashed(p)).collect();
    let tally = |s: &BTreeSet<&str>| s.iter().fold(BTreeMap::<&'static str, usize>::new(), |mut m, p| {
        *m.entry(kind(p).1).or_default() += 1;
        m
    });
    let (a, b) = (tally(&had), tally(&has));
    let inspectable = |p: &str| {
        [".vmdl_c", ".vsndevts_c", ".vxml_c", ".vnmskel_c", ".vnmgraph_c", ".vdata_c", ".vpcf_c"]
            .iter()
            .any(|ext| p.ends_with(ext))
    };
    let read: Vec<&vpk::Entry> = then.entries.iter().filter(|e| has.contains(e.path.as_str()) && inspectable(&e.path)).collect();
    let parts = lint::par::map(&read, |e| -> Result<Option<(String, Vec<String>)>, String> {
        let x = then.read(e).map_err(|err| format!("{}: {}: {err}", then.dir_path.display(), e.path))?;
        let Some(y) = now(&e.path).filter(|y| *y != x) else { return Ok(None) };
        let (Some(p), Some(q)) = (parts(&e.path, &x), parts(&e.path, &y)) else { return Ok(None) };
        let l = fewer(&p, &q);
        Ok((!l.is_empty()).then(|| (e.path.clone(), l)))
    });
    Ok(Gone {
        files: had.iter().filter(|p| !still.contains(unhashed(p))).map(|p| p.to_string()).collect(),
        kinds: a.into_iter().map(|(k, n)| (k, n, b.get(k).copied().unwrap_or(0))).filter(|(_, n, m)| m < n).collect(),
        parts: parts.into_iter().collect::<Result<Vec<_>, _>>()?.into_iter().flatten().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pak(name: &str, files: &[(&str, &[u8])]) -> (std::path::PathBuf, vpk::Vpk) {
        let dir = std::env::temp_dir().join(format!("magician-gone-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pak10_dir.vpk");
        let files: Vec<(String, Vec<u8>)> = files.iter().map(|(p, d)| (p.to_string(), d.to_vec())).collect();
        vpk::write(&path, &files).unwrap();
        (dir, vpk::Vpk::open(&path).unwrap())
    }

    #[test]
    fn a_release_that_forgot_an_addon_says_what_it_is_short_of() {
        let (dir, then) = pak("forgot", &[("models/a.vmdl_c", b"m"), ("models/clips/run.vnmclip_c", b"r"), ("models/clips/idle.vnmclip_c", b"i"), ("particles/x.vpcf_c", b"x")]);
        let g = since(&then, &["models/a.vmdl_c", "models/clips/idle.vnmclip_c"], &|_| None).unwrap();
        assert_eq!(g.files, ["models/clips/run.vnmclip_c", "particles/x.vpcf_c"]);
        assert_eq!(g.kinds, [("animation clips", 2, 1), ("effects", 1, 0)]);
        assert!(g.less());
        assert_eq!(g.short(), "1 fewer animation clips (1, was 2); 1 fewer effects (0, was 1)");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_was_renamed_or_split_is_listed_and_is_not_less() {
        let (dir, then) = pak("renamed", &[("particles/notes.vpcf_c", b"x"), ("materials/coat_color_png_1a2b3c4d.vtex_c", b"t")]);
        let g = since(&then, &["particles/note_1.vpcf_c", "particles/note_2.vpcf_c", "materials/coat_color_png_99887766.vtex_c"], &|_| None).unwrap();
        assert_eq!(g.files, ["particles/notes.vpcf_c"]);
        assert!(!g.less());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_model_that_lost_its_cloth_is_said_and_one_whose_chains_were_renamed_is_not() {
        let of = |cloth: &[&str], meshes: &[&str]| -> Parts {
            [(CLOTH, cloth.iter().map(|s| s.to_string()).collect()), (("mesh", "meshes"), meshes.iter().map(|s| s.to_string()).collect())].into_iter().collect()
        };
        let then = of(&["coat_a", "coat_b", "coat_c", "tail"], &["body", "coat"]);
        assert_eq!(fewer(&then, &of(&[], &["body", "coat"])), ["all of its cloth, 4 cloth nodes (coat_a, coat_b, coat_c, ...)"]);
        assert_eq!(fewer(&then, &of(&["coat_a", "coat_b", "coat_c"], &["body", "coat"])), ["1 cloth node (tail)"]);
        assert!(fewer(&then, &of(&["hem_1", "hem_2", "hem_3", "hem_4"], &["body", "coat"])).is_empty());
    }

    #[test]
    fn structured_losses_are_read_for_layouts_skeletons_graphs_data_and_effects() {
        let make = |tag: &[u8; 4], kv: &str| resource::synth_with(&[], &[(*tag, resource::kv3::encode(&resource::kv3::parse_text(kv).unwrap()))]);
        let laco = |nodes: &str| make(b"LaCo", &format!("{{ m_AST = [ {nodes} ] }}"));
        let lost = |path: &str, a: &[u8], b: &[u8]| fewer(&parts(path, a).unwrap(), &parts(path, b).unwrap());
        let l = lost(
            "panorama/layout/hud.vxml_c",
            &laco(r#"{ eType = "PANEL" name = "KeepPanel" } { eType = "PANEL" name = "OldPanel" } { eType = "PANEL_ATTRIBUTE" name = "id" child = { name = "KeepId" } } { eType = "PANEL_ATTRIBUTE" name = "id" child = { name = "OldId" } }"#),
            &laco(r#"{ eType = "PANEL" name = "KeepPanel" } { eType = "PANEL_ATTRIBUTE" name = "id" child = { name = "KeepId" } }"#),
        );
        assert!(l.iter().any(|s| s.contains("layout id (OldId)")) && l.iter().any(|s| s.contains("panel type (OldPanel)")), "{l:?}");
        let skel = |bones: &str| make(b"DATA", &format!("{{ m_boneIDs = [ {bones} ] }}"));
        assert_eq!(lost("models/x.vnmskel_c", &skel("\"root\", \"cape\""), &skel("\"root\"")), ["1 bone (cape)"]);
        let graph = |p: &str| make(b"DATA", &format!("{{ m_controlParameterIDs = [ {p} ] }}"));
        assert_eq!(lost("models/x.vnmgraph_c", &graph("\"speed\", \"aim\""), &graph("\"speed\"")), ["1 control parameter (aim)"]);
        let data = |d: &str| make(b"DATA", &format!("{{ _class = \"X\" {d} }}"));
        assert_eq!(lost("scripts/x.vdata_c", &data("a = 1 b = 2"), &data("a = 1")), ["1 data entry (b)"]);
        let pcf = |c: &str| make(b"DATA", &format!("{{ m_Children = [ {c} ] }}"));
        assert_eq!(lost("particles/x.vpcf_c", &pcf("{ m_ChildRef = \"a.vpcf\" }, { m_ChildRef = \"b.vpcf\" }"), &pcf("{ m_ChildRef = \"a.vpcf\" }")), ["1 child effect (b.vpcf)"]);
    }
}
