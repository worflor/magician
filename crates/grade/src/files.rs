//! What kind of thing each file of a mod is, by where it lies and what it is called.
//!
//! Fair play has rules for some kinds and none for others, and a verdict has to say which: a pak of nothing but a
//! `cfg` file has no finding, and "nothing found" there means "nobody looked". `Kind::reads` holds that difference.
//! A policy names the same kinds when it takes some without a check (`[fair_play] unchecked = ["maps"]`).

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Models,
    Materials,
    Textures,
    Particles,
    Sounds,
    Animation,
    Text,
    Ui,
    Scripts,
    Data,
    Config,
    /// Sound stacks (`soundstacks/*.vsndstck_c`): the one part of the mix a rule reads.
    Stacks,
    Mix,
    Post,
    Maps,
    /// One of Valve's models, materials or textures that is no hero's, no effect's and no picture on the screen: a wall, a
    /// bush, a trooper. It is known by the path and by its being Valve's (`in_the_world`).
    World,
    Other,
}

/// How far fair play can speak for a kind of file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reads {
    /// Fair-play rules read it.
    Judged,
    /// No fair-play rule reads it: how it looks, moves or reads is the mod's own business. Named, never decisive.
    Cosmetic,
    /// It can change what a player sees, hears or can do, and no rule reads it: fair play stays unknown.
    Unread,
}

pub const KINDS: &[Kind] = &[
    Kind::Models,
    Kind::Materials,
    Kind::Textures,
    Kind::Particles,
    Kind::Sounds,
    Kind::Animation,
    Kind::Text,
    Kind::Ui,
    Kind::Scripts,
    Kind::Data,
    Kind::Config,
    Kind::Stacks,
    Kind::Mix,
    Kind::Post,
    Kind::Maps,
    Kind::World,
    Kind::Other,
];

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Models => "models",
            Kind::Materials => "materials",
            Kind::Textures => "textures",
            Kind::Particles => "particles",
            Kind::Sounds => "sounds",
            Kind::Animation => "animation",
            Kind::Text => "text",
            Kind::Ui => "ui",
            Kind::Scripts => "scripts",
            Kind::Data => "data",
            Kind::Config => "config",
            Kind::Stacks => "stacks",
            Kind::Mix => "mix",
            Kind::Post => "post",
            Kind::Maps => "maps",
            Kind::World => "world",
            Kind::Other => "other",
        }
    }

    /// The kind in a sentence, as a player would say it.
    pub fn what(self) -> &'static str {
        match self {
            Kind::Models => "models",
            Kind::Materials => "materials",
            Kind::Textures => "textures and images",
            Kind::Particles => "effects",
            Kind::Sounds => "sounds and sound events",
            Kind::Animation => "animations",
            Kind::Text => "text and fonts",
            Kind::Ui => "interface layout or style",
            Kind::Scripts => "a script",
            Kind::Data => "game data",
            Kind::Config => "a config file",
            Kind::Stacks => "sound stacks",
            Kind::Mix => "the sound mix",
            Kind::Post => "a screen filter",
            Kind::Maps => "a map",
            Kind::World => "the look of something in the world",
            Kind::Other => "a file of no kind Magician knows",
        }
    }

    pub fn parse(id: &str) -> Option<Kind> {
        KINDS.iter().copied().find(|k| k.id() == id)
    }

    pub fn reads(self) -> Reads {
        match self {
            Kind::Models | Kind::Materials | Kind::Particles | Kind::Sounds | Kind::Stacks => Reads::Judged,
            Kind::Textures | Kind::Animation | Kind::Text => Reads::Cosmetic,
            // Data: M177 fails a replaced file whose numbers are not Valve's. A file that passes it is still unread: it can
            // name another model, effect or sound (M178), and one at a path of its own is held to nothing.
            Kind::Ui | Kind::Scripts | Kind::Data | Kind::Config | Kind::Mix | Kind::Post | Kind::Maps | Kind::World | Kind::Other => Reads::Unread,
        }
    }

    /// The kind of a file a mod ships at `path`; `valves` is whether the game has one there, which the mod's takes the place
    /// of. A new file in a folder of the map's is not in the map.
    pub fn shipped_as(path: &str, valves: bool) -> Kind {
        match Kind::of(path) {
            Kind::Models | Kind::Materials | Kind::Textures if valves && in_the_world(path) => Kind::World,
            k => k,
        }
    }

    /// The kind of the file at `path` (a path inside a pak).
    pub fn of(path: &str) -> Kind {
        let p = path.to_ascii_lowercase().replace('\\', "/");
        let name = p.rsplit('/').next().unwrap_or(&p);
        let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
        let under = |dir: &str| p.starts_with(dir);
        match ext {
            "vmdl_c" | "vmesh_c" | "vphys_c" => Kind::Models,
            "vmat_c" => Kind::Materials,
            "vtex_c" | "vsvg_c" | "svg" | "png" | "jpg" | "jpeg" | "webp" | "tga" | "webm" => Kind::Textures,
            "vpcf_c" | "vsnap_c" => Kind::Particles,
            "vsnd_c" | "vsndevts_c" | "wav" | "mp3" => Kind::Sounds,
            "vnmclip_c" | "vnmgraph_c" | "vnmskel_c" | "vnmvar_c" | "vanim_c" | "vseq_c" | "vagrp_c" | "vanmgrph_c" | "vcd_c" => Kind::Animation,
            "vxml_c" | "vcss_c" | "xml" | "css" => Kind::Ui,
            "vjs_c" | "vts_c" | "js" | "ts" | "lua" | "vpulse_c" | "nut" => Kind::Scripts,
            "vdata_c" | "vdata" | "vsmart_c" | "vrr_c" | "vrman_c" | "gameevents" | "vsurf_c" | "vpdi_c" => Kind::Data,
            "cfg" | "gi" | "ini" | "lst" | "rc" => Kind::Config,
            "vsndstck_c" if under("soundstacks/") => Kind::Stacks,
            "vsndstck_c" | "vmix_c" | "vdsp_c" | "sofa" => Kind::Mix,
            "vpost_c" => Kind::Post,
            "vmap_c" | "vwrld_c" | "vwnod_c" | "vents_c" | "vvis_c" | "vpk" => Kind::Maps,
            "ttf" | "otf" | "vfont" | "vfont_c" => Kind::Text,
            // Words where words belong: the game reads a .txt under cfg/ or scripts/ as settings.
            "txt" | "md" if !(under("cfg/") || under("scripts/")) => Kind::Text,
            "txt" | "kv3" | "res" | "json" => if under("cfg/") { Kind::Config } else { Kind::Data },
            _ => Kind::Other,
        }
    }
}

/// Whether the game's model, material or texture at `path` is part of the world a match is played in: the map's walls and
/// plants, what stands in it, who walks through it. Everything under `models/` and `materials/` is, but for the folders
/// that hold heroes, what they carry, their abilities' effects and what is drawn on the screen. So a folder the game adds is
/// taken for the world's until it is listed here. An invisible wall or a small bush shows a player what others can't see,
/// and no rule measures that.
pub fn in_the_world(path: &str) -> bool {
    const NOT: [&str; 19] = [
        // heroes and what is theirs
        "models/heroes/", "models/heroes_staging/", "models/heroes_wip/", "models/weapons/", "models/abilities/", "materials/models/heroes/", "materials/models/heroes_staging/", "materials/models/heroes_wip/", "materials/models/weapons/",
        // what effects are drawn with
        "models/particle/", "materials/particle/", "materials/particles/", "materials/models/particle/", "materials/models/statuseffects/", "materials/status/",
        // what is on the screen, not in the world
        "models/ui/", "materials/ui/", "materials/vgui/", "materials/voting/",
    ];
    let p = as_looked_up(path);
    (p.starts_with("models/") || p.starts_with("materials/")) && !NOT.iter().any(|d| p.starts_with(d))
}

/// A path as the game looks it up: lowercase, folders parted by one forward slash, none in front, `.` and `..` followed.
pub fn as_looked_up(path: &str) -> String {
    let p = path.trim().to_ascii_lowercase().replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    let mut out = parts.join("/");
    if p.ends_with('/') && !out.is_empty() {
        out.push('/');
    }
    out
}

/// How many files of one kind a mod ships, and one of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Shipped {
    pub kind: Kind,
    pub files: usize,
    pub example: String,
}

impl Shipped {
    /// `a config file (cfg/autoexec.cfg)`, `game data (scripts/heroes.vdata_c and 2 more)`.
    pub fn says(&self) -> String {
        format!("{} ({}{})", self.kind.what(), self.example, if self.files > 1 { format!(" and {} more", self.files - 1) } else { String::new() })
    }
}

/// The kinds a set of paths holds, in `KINDS` order; `valves` is whether the game has a file at a path.
pub fn shipped<'a>(paths: impl IntoIterator<Item = &'a str>, valves: impl Fn(&str) -> bool) -> Vec<Shipped> {
    let mut by: BTreeMap<Kind, Shipped> = BTreeMap::new();
    for p in paths {
        let kind = Kind::shipped_as(p, valves(p));
        let s = by.entry(kind).or_insert_with(|| Shipped { kind, files: 0, example: p.to_string() });
        s.files += 1;
        if p < s.example.as_str() {
            s.example = p.to_string();
        }
    }
    by.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_looked_up_in_lowercase_with_plain_slashes() {
        for p in ["models/a.vmdl_c", " Models//A.vmdl_c ", "\\models\\a.VMDL_C", "/models/a.vmdl_c"] {
            assert_eq!(as_looked_up(p), "models/a.vmdl_c", "{p}");
        }
        for (p, plain) in [("./models/./a", "models/a"), ("models/x/../a", "models/a"), ("../models/a", "models/a"), ("models/x/..", "models"), ("cfg/", "cfg/"), ("./cfg//", "cfg/"), ("models/a..b", "models/a..b"), ("/", "")] {
            assert_eq!(as_looked_up(p), plain, "{p}");
        }
        assert!(in_the_world("models/heroes/../foliage/bush_01.vmdl_c") && in_the_world("./models/foliage/bush_01.vmdl_c") && in_the_world("models/heroes_of_the_map/bush.vmdl_c"));
        assert!(!in_the_world("models/heroes_staging/lash/lash.vmdl_c") && !in_the_world("materials/models/heroes_wip/lash/a.vmat_c"));
    }

    #[test]
    fn a_file_is_what_the_game_reads_it_as() {
        for (path, kind) in [
            ("models/heroes_wip/lash/lash.vmdl_c", Kind::Models),
            ("particles/abilities/lash/a.vpcf_c", Kind::Particles),
            ("soundevents/hero/lash.vsndevts_c", Kind::Sounds),
            ("panorama/images/heroes/lash.vtex_c", Kind::Textures),
            ("panorama/styles/hud.vcss_c", Kind::Ui),
            ("panorama/scripts/hud.js", Kind::Scripts),
            ("scripts/heroes.vdata_c", Kind::Data),
            ("cfg/autoexec.cfg", Kind::Config),
            ("soundstacks/soundstacks_core.vsndstck_c", Kind::Stacks),
            ("soundstacks/base.vmix_c", Kind::Mix),
            ("CFG/Video_Defaults_0.txt", Kind::Config),
            ("scripts/items.txt", Kind::Data),
            ("resource/localization/citadel_gc_english.txt", Kind::Text),
            ("readme.txt", Kind::Text),
            ("postprocess/night.vpost_c", Kind::Post),
            ("maps/ui/hero.vpk", Kind::Maps),
            ("something", Kind::Other),
            ("a.exe", Kind::Other),
        ] {
            assert_eq!(Kind::of(path), kind, "{path}");
        }
    }

    #[test]
    fn a_wall_is_the_worlds_and_a_hero_or_an_effect_is_not() {
        for p in ["models/foliage/bush_01.vmdl_c", "models/props_nature/bush_street_01.vmdl_c", "materials/brick/brick_01.vmat_c", "Materials/Models/Props_Nature/ivy_01.vmat_c", "materials/default/default_ao_tga_559f1ac6.vtex_c", "models/npc_units/trooper/trooper.vmdl_c", "materials/minimap/2bases_2lanes.vmat_c"] {
            assert_eq!(Kind::shipped_as(p, true), Kind::World, "{p}");
            assert_ne!(Kind::shipped_as(p, false), Kind::World, "a file of the mod's own is in no map: {p}");
        }
        for p in ["models/heroes_wip/lash/lash.vmdl_c", "models/heroes_staging/lash_v2/lash.vmat_c", "models/weapons/engineer/x.vtex_c", "materials/particle/a.vtex_c", "materials/models/particle/lash_flog_cone.vmat_c", "panorama/images/heroes/lash.vtex_c", "models/ui/glyphs/a.vtex_c"] {
            assert_ne!(Kind::shipped_as(p, true), Kind::World, "{p}");
        }
        assert_eq!(Kind::shipped_as("cfg/a.cfg", true), Kind::Config);
    }

    #[test]
    fn a_kind_no_rule_reads_is_never_called_judged_and_every_id_reads_back() {
        for k in KINDS {
            assert_eq!(Kind::parse(k.id()), Some(*k));
        }
        for k in [Kind::Config, Kind::Scripts, Kind::Data, Kind::Ui, Kind::Mix, Kind::Post, Kind::Maps, Kind::World, Kind::Other] {
            assert_eq!(k.reads(), Reads::Unread, "{}", k.id());
        }
        let s = shipped(["cfg/b.cfg", "cfg/a.cfg", "models/x.vmdl_c"], |_| false);
        assert_eq!(s.iter().map(|x| (x.kind, x.files)).collect::<Vec<_>>(), vec![(Kind::Models, 1), (Kind::Config, 2)]);
        assert_eq!(s[1].says(), "a config file (cfg/a.cfg and 1 more)");
    }
}
