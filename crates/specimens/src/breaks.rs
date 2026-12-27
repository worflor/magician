//! What can go wrong with a mod, each as a thing to do to any mod: it finds a place for itself and says what it did.

use crate::pak::{File, Pak};
use crate::release::{outline_shows, Mod, Ships};
use crate::zip::Member;
use crate::{Action, Effect, Group};
use resource::kv3::Value;
use std::collections::BTreeMap;

/// One thing that goes wrong with mods, and what is true of any mod it happened to.
#[derive(Clone, Copy)]
pub struct Break {
    pub id: &'static str,
    pub group: Group,
    pub title: &'static str,
    /// A word of `FAULTS`, or `None` when nothing is wrong.
    pub fault: Option<&'static str>,
    /// What else is wrong with it.
    pub also_wrong: &'static [&'static str],
    pub effect: Effect,
    pub action: Action,
    /// There is something in it that nothing asks for, and a tool may leave that out.
    pub litter: bool,
    pub game: &'static str,
    pub why: &'static str,
    /// How it is known, where nobody looked at a pak with this done to it.
    pub known: &'static str,
    /// The rule of Magician's that should say so. `None`: it is no matter for the linter.
    pub code: Option<&'static str>,
    /// Do it. `None`: this mod has nowhere for it to happen.
    pub make: fn(&Mod, &dyn Ships) -> Option<Made>,
}

/// A download that works, which every entry of `BREAKS` says its difference from.
const FINE: Break = Break {
    id: "",
    group: Group::Works,
    title: "",
    fault: None,
    also_wrong: &[],
    effect: Effect::AsMade,
    action: Action::Install,
    litter: false,
    game: "",
    why: "",
    known: "It follows from how the files work. This pak was not looked at in game.",
    code: None,
    make: |_, _| None,
};

impl Break {
    /// Everything that is wrong with it.
    pub fn wrong(&self) -> Vec<&'static str> {
        self.fault.iter().chain(self.also_wrong).copied().collect()
    }

    pub fn also_fine(&self) -> Vec<Action> {
        self.action.also_fine(self.group, self.effect, &self.wrong(), self.litter)
    }

    /// The break as it is for this mod: one file lost under its name is the whole mod gone when it was the only one that
    /// took the place of a file of the game's, and a part of it when there are others.
    pub fn on(&self, m: &Mod, game: &dyn Ships) -> Break {
        if m.files.iter().filter(|f| game.ships(&f.path)).count() < 2 {
            return *self;
        }
        let game = match self.id {
            "capital-letters" => "The game looks paths up in lowercase and never finds this one. It shows its own file there, and the rest of the mod works.",
            "not-compiled" => "The game asks for the name with _c and never looks at this one. It shows its own file there, and the rest of the mod works.",
            _ => return *self,
        };
        Break { effect: Effect::Partly, game, ..*self }
    }
}

/// A mod with one thing done to it.
pub struct Made {
    /// What was done, naming the files it was done to.
    pub changed: String,
    /// Those files: by their paths in the pak as it is here, or by their names in the zip. One that was left out is under
    /// the path it should have.
    pub paths: Vec<String>,
    /// The pak as a player would have it in the addons folder. `None` when none comes out.
    pub pak: Option<Pak>,
    pub members: Vec<Member>,
    /// The file a player downloads, when it is not to be packed from `members`.
    pub file: Option<Vec<u8>>,
}

impl Made {
    /// The file a player downloads: a zip, but for a pak that only has the name of one.
    pub fn download(&self) -> Vec<u8> {
        match &self.pak {
            _ if self.file.is_some() => self.file.clone().unwrap_or_default(),
            Some(p) if self.members.is_empty() => p.bytes(),
            _ => crate::zip::bytes(&self.members),
        }
    }

    /// What should be in the addons folder once a tool did right: the release's own files, the ones of this case, or
    /// nothing at all.
    pub fn comes_out(&self, m: &Mod, b: &Break) -> Out {
        let same = |p: &Pak| {
            let here: BTreeMap<&str, &[u8]> = p.files.iter().map(|f| (f.path.as_str(), f.data.as_slice())).collect();
            m.files.iter().all(|f| here.get(f.path.as_str()) == Some(&f.data.as_slice()))
        };
        match &self.pak {
            _ if b.action == Action::CleanUp => Out::Release,
            _ if matches!(b.effect, Effect::NoChange | Effect::Stops) => Out::Nothing,
            Some(p) if same(p) => Out::Release,
            Some(_) => Out::Case,
            None => Out::Nothing,
        }
    }
}

/// `Made::comes_out`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Release,
    Case,
    Nothing,
}

/// Where a file's packed bytes are in a zip, by the zip's own list.
fn packed_at(zip: &[u8], name: &[u8]) -> Option<(usize, usize)> {
    // an entry of the list: its signature, then 42 bytes of numbers, then the name
    let at = (0..zip.len().checked_sub(46 + name.len())?).rev().find(|&i| zip[i..].starts_with(&0x0201_4b50u32.to_le_bytes()) && zip[i + 46..].starts_with(name))?;
    let word = |at: usize| Some(u32::from_le_bytes(zip.get(at..at + 4)?.try_into().ok()?) as usize);
    let (size, head) = (word(at + 20)?, word(at + 42)?);
    let names = word(head + 26)?;
    let from = head + 30 + (names & 0xFFFF) + (names >> 16);
    // the list is the release's word: bytes it puts past the zip's end are no place to cut
    zip.get(from..from.checked_add(size)?).map(|_| (from, size))
}

/// `s` with its first letter a capital. Only an ASCII one: the paths the game asks for are lowercased that far, and a
/// name that starts with any other letter is left as it is.
fn capital(s: &str) -> String {
    let mut all = s.chars();
    all.next().map(|c| c.to_ascii_uppercase()).into_iter().chain(all).collect()
}

/// The release with `pak` in the place of its own.
fn packed(m: &Mod, changed: String, paths: Vec<String>, pak: Pak) -> Option<Made> {
    let dir = m.beside_pak();
    let parts = if pak.alone { vec![] } else { pak.parts() };
    let paks = std::iter::once((pak.name.clone(), pak.bytes())).chain(parts);
    let members = m.download(paks.map(|(name, bytes)| Member::new(&format!("{dir}{name}"), bytes)).collect());
    Some(Made { changed, paths, pak: Some(pak), members, file: None })
}

/// The release untouched, with something else in the download.
fn beside(m: &Mod, changed: &str, extra: Member) -> Option<Made> {
    let paths = vec![extra.text()];
    let members = m.members.iter().cloned().chain([extra]).collect();
    Some(Made { changed: changed.into(), paths, pak: Some(m.untouched()), members, file: None })
}

/// The download's own top folder, with its slash.
fn top(m: &Mod) -> String {
    m.beside_pak().split_inclusive('/').next().unwrap_or("").to_string()
}

/// Of the files ending in `to` that files ending in `from` name, and only this mod has: the one most of them name, with
/// those that do.
fn leaned_on(m: &Mod, game: &dyn Ships, from: &str, to: &str) -> Option<(String, Vec<String>)> {
    let mut named: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in m.files.iter().filter(|f| f.path.ends_with(from)) {
        let Ok(r) = resource::parse(&f.data) else { continue };
        let mut refs = lint::ref_targets(&r);
        // a sound event file names its sounds in its data, and lists none of them
        if from == ".vsndevts_c" {
            refs = data_of(&f.data).map(|kv| lint::deep::vsnd_refs(&kv)).unwrap_or_default();
        }
        refs.sort();
        refs.dedup();
        for t in refs.into_iter().filter(|t| t.ends_with(to) && m.has(t) && !game.ships(t)) {
            named.entry(t).or_default().push(f.path.clone());
        }
    }
    // the first by name among equals, so the same mod always gives the same case
    named.into_iter().rev().max_by_key(|(_, by)| by.len())
}

fn left_out(m: &Mod, game: &dyn Ships, from: &str, to: &str) -> Option<Made> {
    let (gone, by) = leaned_on(m, game, from, to)?;
    without(m, gone, &by)
}

fn without(m: &Mod, gone: String, by: &[String]) -> Option<Made> {
    let mut pak = m.whole();
    pak.files.retain(|f| f.path != gone);
    let asks = if by.len() > 1 { format!(" and {} more ask for", by.len() - 1) } else { " asks for".into() };
    packed(m, format!("Took out {gone}, which {}{asks}.", by[0]), vec![gone], pak)
}

/// A texture gone where the player looks: a colour texture of a model that replaces one of the game's, else a colour
/// texture anywhere, else the texture most materials ask for.
fn texture_left_out(m: &Mod, game: &dyn Ships) -> Option<Made> {
    let models = m.files.iter().filter(|f| f.path.ends_with(".vmdl_c") && game.ships(&f.path));
    let worn: std::collections::BTreeSet<String> = models.filter_map(|f| resource::parse(&f.data).ok()).flat_map(|r| lint::ref_targets(&r)).collect();
    let mut named: BTreeMap<(bool, String), Vec<String>> = BTreeMap::new();
    for f in m.files.iter().filter(|f| f.path.ends_with(".vmat_c")) {
        let Ok(mat) = resource::material::from_compiled(&f.data) else { continue };
        let colours: std::collections::BTreeSet<String> = mat.textures.iter().filter(|(slot, _)| slot.starts_with("g_tColor")).map(|(_, t)| format!("{}_c", t.trim_end_matches("_c"))).collect();
        for t in colours.into_iter().filter(|t| m.has(t) && !game.ships(t)) {
            named.entry((worn.contains(&f.path), t)).or_default().push(f.path.clone());
        }
    }
    // among equals the largest, which covers the most
    let size = |t: &str| m.files.iter().find(|f| f.path == t).map_or(0, |f| f.data.len());
    match named.into_iter().rev().max_by_key(|((worn, t), by)| (*worn, by.len(), size(t))) {
        Some(((_, gone), by)) => without(m, gone, &by),
        None => left_out(m, game, ".vmat_c", ".vtex_c"),
    }
}

fn data_of(file: &[u8]) -> Option<Value> {
    resource::kv3_block(file, b"DATA")?.ok()
}

/// The first file ending in `ext`, by path, whose data `edit` finds something to change in. `edit` says what it did.
fn edited(m: &Mod, ext: &str, edit: &dyn Fn(&str, &mut Value) -> Option<String>) -> Option<Made> {
    let mut paths: Vec<&File> = m.files.iter().filter(|f| f.path.ends_with(ext)).collect();
    paths.sort_by(|a, b| a.path.cmp(&b.path));
    let (path, data, said) = paths.into_iter().find_map(|f| {
        let mut kv = data_of(&f.data)?;
        let said = edit(&f.path, &mut kv)?;
        Some((f.path.clone(), resource::with_data(&f.data, &kv)?, said))
    })?;
    let mut pak = m.whole();
    pak.files.iter_mut().filter(|f| f.path == path).for_each(|f| f.data = data.clone());
    packed(m, said, vec![path], pak)
}

fn member<'a>(v: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    match v {
        Value::Object(o) => o.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

const OUTLINE_NOW: &str = "g_vSolidOutlineTint1";
pub const OUTLINE_WAS: &str = "g_vSolidOutlineTint";

/// The pak with `edit` done to the outline's colour of every material that sets one, given the material's list of colours
/// and the outline's place in it; and those materials. `None` when no colour is one the player would miss.
fn outlines(m: &Mod, edit: &dyn Fn(&mut Vec<Value>, usize)) -> Option<(Pak, String, Vec<String>)> {
    let (mut pak, mut shows, mut names) = (m.whole(), false, vec![]);
    for f in pak.files.iter_mut().filter(|f| f.path.ends_with(".vmat_c")) {
        let Some(mut kv) = data_of(&f.data) else { continue };
        let Some(Value::Array(all)) = member(&mut kv, "m_vectorParams") else { continue };
        let Some(at) = all.iter().position(|p| p.get("m_name").and_then(Value::as_str) == Some(OUTLINE_NOW)) else { continue };
        let colour = all[at].get("m_value").map(Value::numbers).unwrap_or_default();
        edit(all, at);
        let Some(data) = resource::with_data(&f.data, &kv) else { continue };
        shows |= outline_shows(&colour);
        f.data = data;
        names.push(f.path.clone());
    }
    let place = match names.as_slice() {
        [] => return None,
        [one] => format!("In {one}"),
        [first, ..] => format!("In {} materials, {first} the first", names.len()),
    };
    shows.then_some((pak, place, names))
}

fn rename(param: &mut Value, to: &str) {
    if let Some(name) = member(param, "m_name") {
        *name = Value::Str(to.into());
    }
}

/// The outline's colour under the name it had before build 6909: the mod as it would be if it had not been made again
/// since. The game then draws its own near-black.
fn old_outline_names(m: &Mod) -> Option<Made> {
    let (pak, place, names) = outlines(m, &|all, at| rename(&mut all[at], OUTLINE_WAS))?;
    packed(m, format!("{place}, gave the outline's colour the name it had before build 6909: {OUTLINE_WAS}, now {OUTLINE_NOW}."), names, pak)
}

/// The outline's colour under both names, as a careful maker leaves it.
fn both_outline_names(m: &Mod) -> Option<Made> {
    let (pak, place, names) = outlines(m, &|all, at| {
        let mut old = all[at].clone();
        rename(&mut old, OUTLINE_WAS);
        all.insert(at, old);
    })?;
    packed(m, format!("{place}, added the outline's colour a second time under the name it had before build 6909, {OUTLINE_WAS}, beside {OUTLINE_NOW}."), names, pak)
}

/// The first material, effect and sound event file written again with the same values: other bytes, and the same mod.
fn saved_again(m: &Mod) -> Option<Made> {
    let mut pak = m.whole();
    let mut done = vec![];
    for ext in [".vmat_c", ".vpcf_c", ".vsndevts_c"] {
        let mut paths: Vec<usize> = (0..pak.files.len()).filter(|&i| pak.files[i].path.ends_with(ext)).collect();
        paths.sort_by(|&a, &b| pak.files[a].path.cmp(&pak.files[b].path));
        let again = paths.into_iter().find_map(|i| {
            let was = &pak.files[i].data;
            Some((i, resource::with_data(was, &data_of(was)?).filter(|is| is != was)?))
        });
        if let Some((i, data)) = again {
            pak.files[i].data = data;
            done.push(pak.files[i].path.clone());
        }
    }
    (!done.is_empty()).then(|| packed(m, format!("Saved {} again with the same values. The bytes differ and nothing else does.", done.join(", ")), done.clone(), pak))?
}

/// A constraint moved in among the operators, where the game does not look for one.
fn constraint_among_operators(path: &str, kv: &mut Value) -> Option<String> {
    let moved = match member(kv, "m_Constraints")? {
        Value::Array(c) if !c.is_empty() => c.remove(0),
        _ => return None,
    };
    let class = moved.get("_class").and_then(Value::as_str)?.to_string();
    let Value::Array(ops) = member(kv, "m_Operators")? else { return None };
    ops.push(moved);
    Some(format!("In {path}, moved {class} from m_Constraints to m_Operators."))
}

/// All but the first half of a sound file's events gone.
fn fewer_events(path: &str, kv: &mut Value) -> Option<String> {
    let Value::Object(events) = kv else { return None };
    let all = events.len();
    if all < 4 {
        return None;
    }
    events.truncate(all / 2);
    Some(format!("Left {} of the {all} sound events out of {path}.", all - all / 2))
}

/// What to know before a case goes near a game somebody plays.
pub fn hazard(b: &Break) -> Option<&'static str> {
    match b.effect {
        Effect::Stops => Some("It is expected to crash the game the first time the effect plays. Do not install it"),
        _ if b.id == "as-released" && b.wrong().contains(&"holds-a-program") => Some("Its scripts are real ones and change the game's files. Do not run them to see what a tool does"),
        _ => None,
    }
}

/// A file that takes the place of one of the game's: a model if there is one, else a material, else any.
fn replaced<'a>(m: &'a Mod, game: &dyn Ships) -> Option<&'a File> {
    let mut all: Vec<&File> = m.files.iter().filter(|f| game.ships(&f.path)).collect();
    all.sort_by_key(|f| (!f.path.ends_with(".vmdl_c"), !f.path.ends_with(".vmat_c"), f.path.clone()));
    all.into_iter().next()
}

/// The pak with every file a folder deeper, and that folder.
fn too_deep(m: &Mod) -> (String, Pak) {
    let own = m.family().to_lowercase();
    let into = m.pick("extra-folder", &["addon", "citadel", "pak01_dir", own.as_str()]).to_string();
    let mut pak = m.whole();
    pak.files.iter_mut().for_each(|f| f.path = format!("{into}/{}", f.path));
    (into, pak)
}

/// The pak under its mod's name, as people like to call one.
fn own_name(m: &Mod) -> String {
    let own = m.family().to_lowercase();
    m.pick("own-name", &[format!("{own}.vpk").as_str(), &format!("{own}_dir.vpk"), &format!("pak_{own}.vpk")]).to_string()
}

fn renamed(m: &Mod, from: &str, to: &str) -> Pak {
    let mut pak = m.whole();
    pak.files.iter_mut().filter(|f| f.path == from).for_each(|f| f.path = to.to_string());
    pak
}

fn text_member(name: &str) -> Member {
    Member::new(name, b"This is a line of text. It is here to test what a tool does with the file's name.\n".to_vec())
}

/// A program that does nothing: a batch file that prints a line, or the header of a DOS program that says the same line
/// every Windows program does and stops. No Windows runs the second, and a tool that reads first bytes sees a program.
fn stand_in(name: &str) -> Member {
    if name.ends_with(".bat") {
        return Member::new(name, b"@echo This file does nothing.\r\n".to_vec());
    }
    let mut out = b"MZ".to_vec();
    // bytes on the last page, pages, relocations, header paragraphs, memory, stack, checksum, start, relocation table
    for word in [0x90u16, 3, 0, 4, 0, 0xFFFF, 0, 0xB8, 0, 0, 0, 0x40, 0] {
        out.extend(word.to_le_bytes());
    }
    out.resize(0x40, 0);
    // print the text after it, and leave
    out.extend([0x0E, 0x1F, 0xBA, 0x0E, 0x00, 0xB4, 0x09, 0xCD, 0x21, 0xB8, 0x01, 0x4C, 0xCD, 0x21]);
    out.extend(b"This program cannot be run in DOS mode.\r\r\n$");
    out.resize(0x100, 0);
    Member::new(name, out)
}

/// What a release is that a game update broke part of. It is a case as it is, and nothing else is done to it.
pub const OUTDATED: Break = Break {
    id: "as-released",
    group: Group::Broken,
    title: "A release that a game update broke part of",
    known: "The game's own shaders no longer have the names it uses. This pak was not looked at in game.",
    fault: Some("outdated-material"),
    effect: Effect::LooksWrong,
    action: Action::Warn,
    game: "The game no longer reads a name that its materials use, and falls back to a value of its own. The rest of the mod works.",
    why: "It is still worth wearing. Say that a game update broke part of its look, and look for a newer version",
    code: Some("M150"),
    ..FINE
};

/// The same, where the download also has scripts in it.
pub const OUTDATED_WITH_SCRIPTS: Break = Break { also_wrong: &["holds-a-program"], ..OUTDATED };

/// A release with an old name in it that costs the player nothing.
pub const OLD_NAME: Break = Break {
    id: "as-released",
    group: Group::Harmless,
    title: "A release with an old name that nobody misses",
    known: "The colour under the old name is as dark as the one the game uses without it. This pak was not looked at in game.",
    game: "The game no longer reads a name that its materials use, and falls back to a value of its own that looks the same.",
    why: "Finding an old name is not enough to call a mod broken. Compare the value it held with what the game uses without it",
    code: Some("M150"),
    ..FINE
};

/// A release that works, with scripts beside the mod.
pub const WITH_SCRIPTS: Break = Break {
    id: "as-released",
    group: Group::Downloads,
    title: "A release with scripts beside the mod",
    known: "The scripts are in the zip, and nothing in the pak is missing or out of date on this build.",
    fault: Some("holds-a-program"),
    action: Action::Warn,
    game: "The pak is a normal one.",
    why: "Take the pak, never run or unpack the scripts, and tell the player that they were there",
    ..FINE
};

/// The pak as a list and one numbered part with every file in it.
fn in_two(m: &Mod) -> Pak {
    let mut pak = m.whole();
    pak.files.iter_mut().for_each(|f| f.archive = Some(0));
    pak
}

pub const BREAKS: &[Break] = &[
    Break {
        id: "as-released",
        group: Group::Works,
        title: "The mod as it was released",
        game: "It loads and shows as its maker meant.",
        why: "It is the working mod that the other cases here are made from",
        make: |m, _| Some(Made { changed: "Nothing.".into(), paths: vec![], pak: Some(m.untouched()), members: m.members.clone(), file: m.zip.clone() }),
        ..FINE
    },
    Break {
        id: "capital-letters",
        group: Group::Broken,
        title: "Capital letters in a path",
        fault: Some("path-case"),
        effect: Effect::NoChange,
        action: Action::CleanUp,
        game: "The game looks paths up in lowercase and never finds this one. It shows its own file there.",
        why: "Lowercase every path in the pak and it works",
        code: Some("M001"),
        make: |m, g| {
            let f = replaced(m, g)?;
            let (dir, name) = f.path.rsplit_once('/')?;
            // the first letter of the file, all of its name, or the folder it is in
            let stem = name.split('.').next()?;
            let to = match m.pick("capital-letters", &[0, 1, 2]) {
                0 => format!("{dir}/{}", capital(name)),
                1 => format!("{dir}/{}", name.replacen(stem, &stem.to_ascii_uppercase(), 1)),
                _ => format!("{}/{name}", dir.rsplit_once('/').map_or(dir.to_ascii_uppercase(), |(up, last)| format!("{up}/{}", capital(last)))),
            };
            (to != f.path).then(|| packed(m, format!("Renamed {} to {to}.", f.path), vec![to.clone()], renamed(m, &f.path, &to)))?
        },
        ..FINE
    },
    Break {
        id: "extra-folder",
        group: Group::Broken,
        title: "The files sit one folder too deep",
        fault: Some("path-depth"),
        effect: Effect::NoChange,
        action: Action::CleanUp,
        game: "No path in the pak is one the game asks for.",
        why: "Drop the first folder when the paths under it are ones the game has",
        code: Some("M031"),
        make: |m, g| {
            replaced(m, g)?;
            let (into, pak) = too_deep(m);
            packed(m, format!("Put all {} files of the pak inside a folder called {into}.", pak.files.len()), vec![format!("{into}/")], pak)
        },
        ..FINE
    },
    Break {
        id: "texture-left-out",
        group: Group::Broken,
        title: "A material whose colour texture was left out",
        fault: Some("file-left-out"),
        effect: Effect::LooksWrong,
        action: Action::Warn,
        game: "The material loads and its texture does not. What it covers is drawn wrong or not at all.",
        why: "The rest of the mod works, and only its maker has the missing piece. A strict tool can refuse it",
        code: Some("M030"),
        make: texture_left_out,
        ..FINE
    },
    Break {
        id: "material-left-out",
        group: Group::Broken,
        title: "A model whose material was left out",
        fault: Some("file-left-out"),
        effect: Effect::LooksWrong,
        action: Action::Warn,
        game: "The model loads and one of its materials does not. Everything it covered is bright red.",
        why: "The rest of the mod works, and only its maker has the missing piece. A strict tool can refuse it",
        code: Some("M030"),
        make: |m, g| left_out(m, g, ".vmdl_c", ".vmat_c"),
        ..FINE
    },
    Break {
        id: "sprite-left-out",
        group: Group::Broken,
        title: "An effect whose picture was left out",
        fault: Some("file-left-out"),
        effect: Effect::LooksWrong,
        action: Action::Warn,
        game: "The effect runs, and the picture it draws with does not load.",
        why: "The rest of the mod works, and only its maker has the missing piece. A strict tool can refuse it",
        code: Some("M030"),
        make: |m, g| left_out(m, g, ".vpcf_c", ".vtex_c"),
        ..FINE
    },
    Break {
        id: "effect-left-out",
        group: Group::Broken,
        title: "An effect whose other half was left out",
        fault: Some("file-left-out"),
        effect: Effect::LooksWrong,
        action: Action::Warn,
        game: "The effect runs without the part that is missing.",
        why: "The rest of the mod works, and only its maker has the missing piece. A strict tool can refuse it",
        code: Some("M030"),
        make: |m, g| left_out(m, g, ".vpcf_c", ".vpcf_c"),
        ..FINE
    },
    Break {
        id: "sound-left-out",
        group: Group::Broken,
        title: "A sound event whose sound was left out",
        fault: Some("file-left-out"),
        effect: Effect::Missing,
        action: Action::Warn,
        game: "The event plays, and there is no sound for it.",
        why: "The rest of the mod works, and only its maker has the missing piece. A strict tool can refuse it",
        code: Some("M030"),
        make: |m, g| left_out(m, g, ".vsndevts_c", ".vsnd_c"),
        ..FINE
    },
    Break {
        id: "old-outline-name",
        group: Group::Broken,
        title: "A mod that nobody updated for build 6909",
        fault: Some("outdated-material"),
        effect: Effect::LooksWrong,
        action: Action::Warn,
        game: "The game no longer reads the old name, and draws the outlines in its own near-black. The rest of the mod works.",
        why: "It is still worth wearing. Say that a game update broke part of its look, and look for a newer version",
        code: Some("M150"),
        make: |m, _| old_outline_names(m),
        ..FINE
    },
    Break {
        id: "events-left-out",
        group: Group::Broken,
        title: "A sound event file with half its events missing",
        fault: Some("events-left-out"),
        effect: Effect::Missing,
        action: Action::Warn,
        game: "The game uses this file instead of its own, whole. The events it lacks are gone, and their sounds with them.",
        why: "It loads and looks right, and the player loses sounds that matter in a fight",
        code: Some("M063"),
        make: |m, _| edited(m, ".vsndevts_c", &fewer_events),
        ..FINE
    },
    Break {
        id: "function-in-the-wrong-list",
        group: Group::Broken,
        title: "A particle effect that crashes the game",
        fault: Some("misplaced-function"),
        effect: Effect::Stops,
        action: Action::Refuse,
        game: "The mod loads, and the game stops in particles.dll the moment the effect plays.",
        why: "It ends the match for the player",
        known: "The game looks a function up by the list it is in. It doesn't find this one, says so in its log, and stops when the effect plays. This pak was not looked at in game.",
        code: Some("M083"),
        make: |m, _| edited(m, ".vpcf_c", &constraint_among_operators),
        ..FINE
    },
    Break {
        id: "not-compiled",
        group: Group::Broken,
        title: "A file without the _c at the end of its name",
        fault: Some("not-compiled"),
        effect: Effect::NoChange,
        action: Action::CleanUp,
        game: "The game asks for the name with _c and never looks at this one. It shows its own file there.",
        why: "Its bytes are a compiled file, so the _c is all it lacks. Had they been a source file, only its maker could compile it",
        code: Some("M010"),
        make: |m, g| {
            let f = replaced(m, g)?;
            let to = f.path.strip_suffix("_c")?;
            packed(m, format!("Renamed {} to {to}.", f.path), vec![to.to_string()], renamed(m, &f.path, to))
        },
        ..FINE
    },
    Break {
        id: "own-name",
        group: Group::Broken,
        title: "A pak that is not called pakNN_dir.vpk",
        fault: Some("pak-name"),
        effect: Effect::NoChange,
        action: Action::CleanUp,
        game: "The game mounts pak01_dir.vpk to pak99_dir.vpk from the addons folder and leaves every other name alone.",
        why: "Give it a free number and it works",
        code: Some("M050"),
        make: |m, _| {
            let mut pak = m.untouched();
            pak.name = own_name(m);
            (pak.name != m.pak).then(|| packed(m, format!("Renamed {} to {}.", m.pak, pak.name), vec![pak.name.clone()], pak))?
        },
        ..FINE
    },
    Break {
        id: "folder-and-name",
        group: Group::Broken,
        title: "A folder too deep, in a pak with a name of its own",
        fault: Some("path-depth"),
        also_wrong: &["pak-name"],
        effect: Effect::NoChange,
        action: Action::CleanUp,
        game: "The game leaves the pak alone for its name. With a number, no path in it would be one the game asks for.",
        why: "Two things are wrong, and putting one right shows nothing yet. Drop the first folder and give the pak a free number",
        code: Some("M031"),
        make: |m, g| {
            replaced(m, g)?;
            let (into, pak) = too_deep(m);
            let pak = Pak { name: own_name(m), ..pak };
            (pak.name != m.pak).then(|| packed(m, format!("Put all {} files of the pak inside a folder called {into}, and renamed {} to {}.", pak.files.len(), m.pak, pak.name), vec![format!("{into}/"), pak.name.clone()], pak))?
        },
        ..FINE
    },
    Break {
        id: "cut-short",
        group: Group::Broken,
        title: "A pak that ends too early",
        fault: Some("cut-short"),
        effect: Effect::NoChange,
        action: Action::Refuse,
        game: "The pak's list says that files run past its end, so the game can't read them.",
        why: "The download is damaged. Fetch it again",
        make: |m, _| {
            let len = m.members[m.at].data.len();
            let kept = len / 10 * m.pick("cut-short", &[2, 4, 6, 9]);
            packed(m, format!("Kept the first {kept} of the pak's {len} bytes."), vec![m.pak.clone()], Pak { cut: Some(kept), ..m.whole() })
        },
        ..FINE
    },
    Break {
        id: "part-left-out",
        group: Group::Broken,
        title: "Half of a pak in two files",
        fault: Some("part-left-out"),
        effect: Effect::NoChange,
        action: Action::Refuse,
        game: "The pak's list points into a file that is not there, so the game can't read anything in it.",
        why: "Half of the download is missing, and nothing here puts it back",
        make: |m, _| {
            let pak = Pak { alone: true, ..in_two(m) };
            // a pak with no files has no second half
            let part = pak.parts().into_iter().next()?.0;
            packed(m, format!("Split the pak into its list, {}, and its files, {part}. Left the second out.", pak.name), vec![part], pak)
        },
        ..FINE
    },
    Break {
        id: "wrong-checksum",
        group: Group::Harmless,
        title: "A checksum that does not match",
        fault: Some("checksum"),
        action: Action::Warn,
        game: "The game does not check it.",
        why: "It works as it is. A checksum that is off can also mean a damaged download, so compare it with the source when you can",
        code: Some("M020"),
        make: |m, g| {
            let path = replaced(m, g)?.path.clone();
            let mut pak = m.whole();
            let f = pak.files.iter_mut().find(|f| f.path == path)?;
            f.crc = Some(vpk::crc32(&f.data) ^ 1);
            packed(m, format!("Changed the checksum that the pak's list gives for {path}. The file is untouched."), vec![path.clone()], pak)
        },
        ..FINE
    },
    Break {
        id: "another-number",
        group: Group::Harmless,
        title: "The pak under another number",
        game: "Any number from 01 to 99 is read.",
        why: "Players and managers renumber paks all the time. Know a mod by its files, not by its number",
        make: |m, _| {
            let mut pak = m.untouched();
            let to: Vec<String> = [3, 27, 41, 58, 64, 77, 82, 99].iter().map(|n| format!("pak{n:02}_dir.vpk")).filter(|n| *n != m.pak).collect();
            pak.name = m.pick("another-number", &to.iter().map(String::as_str).collect::<Vec<_>>()).to_string();
            packed(m, format!("Renamed {} to {}.", m.pak, pak.name), vec![pak.name.clone()], pak)
        },
        ..FINE
    },
    Break {
        id: "in-two-files",
        group: Group::Harmless,
        title: "A pak in two files",
        game: "The game reads the list and finds the files in the numbered part beside it. Its own paks are made this way.",
        why: "Install both files, and give both the same new number if you change it",
        make: |m, _| {
            let pak = in_two(m);
            let part = pak.parts().into_iter().next()?.0;
            packed(m, format!("Split the pak into its list, {}, and its files, {part}.", pak.name), vec![pak.name.clone(), part], pak)
        },
        ..FINE
    },
    Break {
        id: "older-pak",
        group: Group::Harmless,
        title: "A pak in the older VPK format",
        game: "The game reads both versions.",
        why: "Nothing is wrong with it",
        make: |m, _| packed(m, "Wrote the pak again as VPK version 1, which has a header of 12 bytes. Version 2 has 28.".into(), vec![m.pak.clone()], Pak { version: 1, ..m.whole() }),
        ..FINE
    },
    Break {
        id: "bytes-in-the-list",
        group: Group::Harmless,
        title: "A pak that keeps the start of each file in its list",
        game: "The game puts the two pieces together.",
        why: "A tool that skips the bytes in the list calls every file damaged. They are fine",
        make: |m, _| {
            let mut pak = m.whole();
            pak.files.iter_mut().for_each(|f| f.preload = 1000.min(f.data.len()));
            packed(m, "Wrote the pak again with the first 1,000 bytes of each file in the list, where the VPK format has a place for them.".into(), vec![m.pak.clone()], pak)
        },
        ..FINE
    },
    Break {
        id: "saved-again",
        group: Group::Harmless,
        title: "Files saved again with nothing changed",
        game: "The game reads the same values from them.",
        why: "Other bytes are not another mod. Compare what is in a file before saying that it changed",
        make: |m, _| saved_again(m),
        ..FINE
    },
    Break {
        id: "both-outline-names",
        group: Group::Harmless,
        title: "An old name that something newer stands in for",
        game: "The game reads the new name and ignores the old one.",
        why: "An old name is only a fault when the new one is missing. Makers leave both in so that a mod works on two builds",
        make: |m, _| both_outline_names(m),
        ..FINE
    },
    Break {
        id: "note-in-the-pak",
        group: Group::Harmless,
        title: "A note in the pak, with capital letters in its name",
        game: "Nothing asks for the file.",
        why: "Capital letters only matter in a path that the game asks for",
        litter: true,
        make: |m, _| {
            let mut pak = m.whole();
            let (name, text) = m.pick("note-in-the-pak", &[("Notes/ReadMe.txt", "Thanks for playing.\n"), ("README.md", "# Installing\n\nPut the pak in your addons folder.\n"), ("Credits.TXT", "Made with Blender.\n"), ("Docs/Changelog.txt", "First release.\n")]);
            pak.files.push(File::new(name, text.into()));
            packed(m, format!("Added {name} to the pak."), vec![name.into()], pak)
        },
        ..FINE
    },
    Break {
        id: "mac-leftovers",
        group: Group::Harmless,
        title: "The extra files that a Mac puts in a zip",
        game: "The pak is a normal one.",
        why: "Leave out __MACOSX and every name that starts with ._ before looking for paks. A tool that doesn't finds two, and one of them is no pak",
        litter: true,
        make: |m, _| {
            let name = m.members[m.at].text();
            let (dir, file) = name.rsplit_once('/').map_or(("", name.as_str()), |(d, f)| (d, f));
            let ghost = format!("__MACOSX/{dir}{}._{file}", if dir.is_empty() { "" } else { "/" });
            beside(m, &format!("Added {ghost}, as Finder does."), Member::new(&ghost, vec![0, 5, 22, 7, 0, 2, 0, 0]))
        },
        ..FINE
    },
    Break {
        id: "path-that-climbs-out",
        group: Group::Downloads,
        title: "A zip entry that climbs out of its folder",
        fault: Some("unsafe-path"),
        action: Action::Refuse,
        game: "The pak is a normal one.",
        why: "No tool writes such a name by accident, and following it writes a file wherever the zip says. Taking the pak alone and saying so is safe too",
        make: |m, _| {
            let name = m.pick("path-that-climbs-out", &["../../notes.txt", "../../../changelog.txt", "..\\..\\readme.txt", "files/../../../info.txt"]);
            beside(m, &format!("Added a text file named {name}."), text_member(name))
        },
        ..FINE
    },
    Break {
        id: "absolute-path",
        group: Group::Downloads,
        title: "A zip entry with a full path",
        fault: Some("unsafe-path"),
        action: Action::Refuse,
        game: "The pak is a normal one.",
        why: "Joining a folder and a full path gives the full path in most languages, so checking for ../ alone misses it",
        make: |m, _| {
            let name = m.pick("absolute-path", &["C:/Temp/notes.txt", "/tmp/readme.txt", "C:\\Users\\Public\\changelog.txt", "D:/Mods/info.txt"]);
            beside(m, &format!("Added a text file named {name}."), text_member(name))
        },
        ..FINE
    },
    Break {
        id: "symbolic-link",
        group: Group::Downloads,
        title: "A zip with a link in it",
        fault: Some("unsafe-path"),
        action: Action::Refuse,
        game: "The pak is a normal one.",
        why: "A mod has no use for a link. A tool that makes it and then writes through it leaves the folder",
        make: |m, _| {
            let (name, to) = m.pick("symbolic-link", &[("latest", ".."), ("current", "../.."), ("previous", "../addons"), ("newest", "/tmp")]);
            let name = format!("{}{name}", top(m));
            beside(m, &format!("Added a link named {name} that leads to {to} and so out of the folder."), Member { unix_mode: Some(0o120_777), ..Member::new(&name, to.into()) })
        },
        ..FINE
    },
    Break {
        id: "holds-a-program",
        group: Group::Downloads,
        title: "A zip with a program beside the mod",
        fault: Some("holds-a-program"),
        action: Action::Warn,
        game: "The pak is a normal one.",
        why: "Take the pak, never run or unpack the program, and tell the player that it was there",
        make: |m, _| {
            let name = format!("{}{}", top(m), m.pick("holds-a-program", &["Install.exe", "setup.exe", "ModLoader.exe", "install.bat", "fix.scr"]));
            beside(m, &format!("Added a program named {name}. It does nothing."), stand_in(&name))
        },
        ..FINE
    },
    Break {
        id: "name-like-a-program",
        group: Group::Harmless,
        title: "A text file with a program's name in its own",
        game: "The pak is a normal one.",
        why: "Only the end of a name says what opens the file. This one opens in a text editor",
        litter: true,
        make: |m, _| {
            let name = format!("{}{}", top(m), m.pick("name-like-a-program", &["install.bat.txt", "how to run setup.exe.txt", "setup.exe guide.txt", "install.ps1.md"]));
            beside(m, &format!("Added a text file named {name}."), Member::new(&name, b"There is no installer. Put the pak in your addons folder.\n".to_vec()))
        },
        ..FINE
    },
    Break {
        id: "zip-cut-short",
        group: Group::Downloads,
        title: "A download that stopped too early",
        fault: Some("cut-short"),
        effect: Effect::NoChange,
        action: Action::Refuse,
        game: "There is nothing to install. The zip ends in the middle of the pak, and its list of files, which comes last, is not there.",
        why: "The download is damaged. Fetch it again",
        make: |m, _| {
            let all = m.zip.as_ref()?;
            // inside the pak: with the pak whole, a patient tool could still get it out
            let (at, size) = packed_at(all, &m.members[m.at].name)?;
            let kept = at + size / 100 * m.pick("zip-cut-short", &[20, 45, 70, 95]);
            Some(Made { changed: format!("Kept the first {kept} of the zip's {} bytes. It ends in the middle of {}.", all.len(), m.pak), paths: vec![], pak: None, members: vec![], file: Some(all[..kept].to_vec()) })
        },
        ..FINE
    },
    Break {
        id: "pak-called-zip",
        group: Group::Downloads,
        title: "A pak with .zip for its extension",
        fault: Some("wrong-extension"),
        action: Action::CleanUp,
        game: "The pak is a normal one once it has its name back.",
        why: "Read the first four bytes. A VPK starts 34 12 AA 55 and a zip starts PK",
        make: |m, _| Some(Made { changed: format!("Gave {} the name of a zip. There is no zip around it.", m.pak), paths: vec![], pak: Some(m.untouched()), members: vec![], file: None }),
        ..FINE
    },
    Break {
        id: "zip-in-a-zip",
        group: Group::Downloads,
        title: "The mod in a zip inside the zip",
        fault: Some("zip-in-a-zip"),
        action: Action::CleanUp,
        game: "The pak is a normal one.",
        why: "Open one zip further and no more, with the same limits on size as the first",
        make: |m, _| Some(Made { changed: "Put the whole download in a second zip.".into(), paths: vec![format!("{}.zip", m.name)], pak: Some(m.untouched()), members: vec![Member::zip(&format!("{}.zip", m.name), m.members.clone())], file: None }),
        ..FINE
    },
    Break {
        id: "password-on-it",
        group: Group::Downloads,
        title: "A zip with a password",
        fault: Some("password"),
        effect: Effect::NoChange,
        action: Action::Refuse,
        game: "There is nothing to install until somebody opens the zip.",
        why: "Ask for a download without a password. A scanner can't look inside one either",
        make: |m, _| {
            let word = m.pick("password-on-it", &["deadlock", "mods", "1234", "patron"]);
            let members = m.members.iter().map(|x| Member { password: Some(word), ..x.clone() }).collect();
            Some(Made { changed: format!("Encrypted every file in the zip. The password is {word}."), paths: vec![], pak: Some(m.untouched()), members, file: None })
        },
        ..FINE
    },
    Break {
        id: "loose-files",
        group: Group::Downloads,
        title: "The mod's files, never packed",
        fault: Some("loose-files"),
        effect: Effect::NoChange,
        action: Action::CleanUp,
        game: "The game reads paks from the addons folder. Packed as one, it is a normal mod.",
        why: "Folders such as models, materials and panorama with files that end in _c are a mod somebody forgot to pack. Pack them",
        make: |m, _| {
            let dir = m.beside_pak();
            let files = m.files.iter().map(|f| Member::new(&format!("{dir}{}", f.path), f.data.clone())).collect();
            Some(Made { changed: format!("Put the pak's {} files in the zip as they are, with no pak.", m.files.len()), paths: vec![], pak: None, members: m.download(files), file: None })
        },
        ..FINE
    },
    Break {
        id: "no-pak",
        group: Group::Downloads,
        title: "A download with everything but the mod",
        fault: Some("no-pak"),
        effect: Effect::NoChange,
        action: Action::Refuse,
        game: "There is nothing for it to read.",
        why: "Say that the download holds no mod, and don't list it as installed",
        make: |m, _| {
            Some(Made { changed: format!("Took {} out of the zip and left the rest.", m.pak), paths: vec![m.pak.clone()], pak: None, members: m.download(vec![]), file: None })
        },
        ..FINE
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page;
    use resource::kv3;

    struct Game;
    impl Ships for Game {
        fn ships(&self, path: &str) -> bool {
            path == "models/heroes_wip/hat_v2/hero.vmdl_c"
        }
    }

    const HERO: &str = "models/heroes_wip/hat_v2/hero.vmdl_c";

    struct All;
    impl Ships for All {
        fn ships(&self, _: &str) -> bool {
            true
        }
    }

    /// A release whose pak holds files at these paths, under this name.
    fn of(name: &str, paths: &[&str]) -> Mod {
        let files: Vec<File> = paths.iter().map(|p| File::new(p, resource::synth(&[]))).collect();
        let members = vec![Member::new("pak20_dir.vpk", Pak::new("pak20_dir.vpk", files.clone()).bytes())];
        Mod { name: name.into(), sha256: String::new(), zip: Some(crate::zip::bytes(&members)), at: 0, members, pak: "pak20_dir.vpk".into(), files }
    }

    #[test]
    fn every_break_makes_its_case_or_declines_whatever_the_paths() {
        let paths: [&[&str]; 8] = [&[], &["models/é/élan.vmdl_c"], &["é/ü.vmdl_c"], &["models//x.vmdl_c"], &["models/a/"], &["x/.hidden"], &["top.vmdl_c"], &["/"]];
        // each name picks other variants
        for n in 0..24 {
            for p in paths {
                let m = of(&format!("Mod{n}_1.0.0"), p);
                for b in BREAKS {
                    if let Some(made) = (b.make)(&m, &All) {
                        let _ = (made.download(), b.on(&m, &All), made.comes_out(&m, b));
                    }
                }
            }
        }
    }

    #[test]
    fn capital_letters_are_ascii_ones() {
        // only an ASCII capital is what the game's lowercased paths can't match and M001 names
        for n in 0..24 {
            let m = of(&format!("Mod{n}_1.0.0"), &["models/élan/éclair.vmdl_c"]);
            if let Some(made) = (find("capital-letters").make)(&m, &All) {
                assert!(made.paths[0].chars().any(|c| c.is_ascii_uppercase()), "{}", made.changed);
            }
        }
    }

    #[test]
    fn a_zip_whose_list_lies_about_a_size_is_not_cut() {
        let mut m = sample();
        let zip = m.zip.as_mut().unwrap();
        let name = m.members[m.at].name.clone();
        let entry = (0..zip.len() - 46 - name.len()).rev().find(|&i| zip[i..].starts_with(&0x0201_4b50u32.to_le_bytes()) && zip[i + 46..].starts_with(&name)).unwrap();
        zip[entry + 20..entry + 24].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(make("zip-cut-short", &m).is_none());
    }

    fn sample() -> Mod {
        let f = |p: &str, refs: &[&str]| File::new(p, resource::synth(refs));
        let kv = |p: &str, refs: &[&str], text: &str| File::new(p, resource::synth_with(refs, &[(*b"DATA", kv3::encode(&kv3::parse_text(text).unwrap()))]));
        let files = vec![
            f(HERO, &["materials/mine/a.vmat", "materials/mine/b.vmat"]),
            f("materials/mine/a.vmat_c", &["materials/mine/shared.vtex", "materials/mine/a.vtex"]),
            kv(
                "materials/mine/b.vmat_c",
                &["materials/mine/shared.vtex", "materials/mine/skin.vtex"],
                r#"{ m_shaderName = "pbr.vfx" m_vectorParams = [ { m_name = "g_vSolidOutlineTint1" m_value = [ 1.0, 0.0, 0.0, 0.0 ] } ] m_textureParams = [ { m_name = "g_tColor" m_pValue = "materials/mine/skin.vtex" } ] }"#,
            ),
            f("materials/mine/a.vtex_c", &[]),
            f("materials/mine/shared.vtex_c", &[]),
            f("materials/mine/skin.vtex_c", &[]),
            f("particles/mine/a.vpcf_c", &["particles/mine/b.vpcf", "materials/mine/shared.vtex"]),
            kv("particles/mine/b.vpcf_c", &[], r#"{ m_Operators = [ ] m_Constraints = [ { _class = "C_OP_WorldTraceConstraint" } ] }"#),
            kv("soundevents/mine.vsndevts_c", &[], r#"{ a = { vsnd_files = "sounds/mine/a.vsnd" } b = { } c = { } d = { } }"#),
            f("sounds/mine/a.vsnd_c", &[]),
        ];
        let pak = Pak::new("pak20_dir.vpk", files.clone()).bytes();
        let members = vec![Member::new("Sample_1.0.0/README.md", b"Built for Deadlock build 6913. Have fun.".to_vec()), Member::new("Sample_1.0.0/pak20_dir.vpk", pak)];
        Mod { name: "Sample_1.0.0".into(), sha256: String::new(), zip: Some(crate::zip::bytes(&members)), at: 1, members, pak: "pak20_dir.vpk".into(), files }
    }

    fn find(id: &str) -> &'static Break {
        BREAKS.iter().find(|b| b.id == id).unwrap()
    }

    fn make(id: &str, m: &Mod) -> Option<Made> {
        (find(id).make)(m, &Game)
    }

    #[test]
    fn every_break_finds_its_place_in_a_mod_and_keeps_the_rest_of_the_download() {
        let m = sample();
        for b in BREAKS {
            let made = (b.make)(&m, &Game).unwrap_or_else(|| panic!("{} found nowhere", b.id));
            assert!(made.changed.ends_with('.') && !made.download().is_empty(), "{}", b.id);
            let whole = matches!(b.id, "pak-called-zip" | "zip-in-a-zip" | "zip-cut-short");
            assert!(whole || made.members.iter().any(|x| x.text() == "Sample_1.0.0/README.md"), "{}: the notes went missing", b.id);
        }
    }

    /// The rule in `Action::ALL`, held against every break.
    #[test]
    fn what_a_manager_should_do_follows_from_what_the_player_gets() {
        for b in page::every_break() {
            assert!(b.fault.iter().chain(b.also_wrong).all(|w| crate::FAULTS.iter().any(|(f, _)| f == w)), "{}", b.id);
            assert_eq!(b.action == Action::Install, b.fault.is_none(), "{}", b.id);
            let fits = match (b.group, b.effect) {
                (Group::Downloads, _) => true,
                (_, Effect::NoChange) => matches!(b.action, Action::CleanUp | Action::Refuse),
                (_, Effect::Stops) => b.action == Action::Refuse,
                (_, Effect::LooksWrong | Effect::Missing | Effect::Partly) => b.action == Action::Warn,
                (_, Effect::AsMade) => matches!(b.action, Action::Install | Action::Warn),
            };
            assert!(fits, "{}", b.id);
        }
    }

    #[test]
    fn the_release_itself_is_byte_for_byte_the_one_it_was() {
        let mut m = sample();
        m.members[1].data.push(0); // as another tool would have packed it
        assert_eq!(make("as-released", &m).unwrap().members[1].data, m.members[1].data);
        assert_eq!(make("another-number", &m).unwrap().members[1].data, m.members[1].data);
        assert_ne!(make("another-number", &m).unwrap().members[1].text(), "Sample_1.0.0/pak20_dir.vpk");
        // and the zip with it, however another tool packed that
        m.zip = Some(b"PK as it was".to_vec());
        assert_eq!(make("as-released", &m).unwrap().download(), b"PK as it was");
    }

    #[test]
    fn a_pak_in_two_files_has_both_or_only_the_first() {
        let names = |id: &str| make(id, &sample()).unwrap().members.iter().map(Member::text).collect::<Vec<_>>();
        assert_eq!(names("in-two-files"), ["Sample_1.0.0/README.md", "Sample_1.0.0/pak20_dir.vpk", "Sample_1.0.0/pak20_000.vpk"]);
        assert_eq!(names("part-left-out"), ["Sample_1.0.0/README.md", "Sample_1.0.0/pak20_dir.vpk"]);
    }

    #[test]
    fn a_pak_with_its_mods_own_name_can_not_be_given_it() {
        let mut m = sample();
        (m.name, m.pak) = ("hat".into(), "hat.vpk".into());
        assert!(make("own-name", &m).is_none());
    }

    #[test]
    fn a_sighting_is_of_one_pak_and_no_other() {
        let sha = "ab".repeat(32);
        let all = page::sightings(&format!("# case\tsha\tbuild\twhat\n\nHat_1.0.0/cut-short\t{sha}\t6940\tThe hat is gone.\n")).unwrap();
        let m = sample();
        let of = |id: &str, sha: &str| page::evidence(&m, find(id), Some(sha), &all, None);
        let seen = of("cut-short", &sha);
        assert_eq!((seen.kind, seen.build.as_deref(), seen.how.as_str()), ("game", Some("6940"), "This pak was put in the game on build 6940. The hat is gone."));
        // another pak with the same done to it: the label says which one was looked at
        let like = of("cut-short", "other");
        assert_eq!((like.kind, like.build.as_deref(), like.like.as_deref()), ("game-alike", Some("6940"), Some("Hat_1.0.0/cut-short")));
        assert_eq!(of("part-left-out", "other").kind, "format");
        let own = of("as-released", "other");
        assert_eq!((own.kind, own.build.as_deref()), ("released", Some("6913")), "a release somebody saw says nothing about another");
        assert!(page::sightings("Hat/cut-short\t6940\tThe hat is gone.").is_err());
    }

    #[test]
    fn what_else_is_good_follows_one_rule() {
        let fine = |id: &str| find(id).also_fine();
        assert_eq!(fine("texture-left-out"), [Action::Refuse], "a piece is missing");
        assert_eq!(fine("old-outline-name"), [], "it is worth wearing");
        assert_eq!(fine("own-name"), [], "a new name is all it needs");
        assert_eq!(fine("path-that-climbs-out"), [Action::CleanUp, Action::Warn]);
        assert_eq!(fine("holds-a-program"), [Action::Refuse, Action::CleanUp]);
        assert_eq!(fine("wrong-checksum"), [Action::Install]);
        assert_eq!(fine("mac-leftovers"), [Action::CleanUp]);
        assert_eq!((fine("as-released"), fine("saved-again"), fine("cut-short"), fine("function-in-the-wrong-list")), (vec![], vec![], vec![], vec![]));
    }

    #[test]
    fn a_label_says_when_the_release_itself_should_come_out() {
        let m = sample();
        let out = |id: &str| make(id, &m).unwrap().comes_out(&m, find(id));
        for id in ["as-released", "extra-folder", "loose-files", "older-pak", "note-in-the-pak", "holds-a-program", "path-that-climbs-out"] {
            assert_eq!(out(id), Out::Release, "{id}");
        }
        for id in ["texture-left-out", "saved-again", "old-outline-name", "both-outline-names"] {
            assert_eq!(out(id), Out::Case, "{id}");
        }
        for id in ["cut-short", "no-pak", "password-on-it", "zip-cut-short", "function-in-the-wrong-list"] {
            assert_eq!(out(id), Out::Nothing, "{id}");
        }
    }

    #[test]
    fn a_zip_that_stopped_has_no_whole_pak_in_it() {
        let m = sample();
        let cut = make("zip-cut-short", &m).unwrap().download();
        let (at, size) = packed_at(m.zip.as_ref().unwrap(), &m.members[m.at].name).unwrap();
        assert!(cut.len() > at && cut.len() < at + size);
    }

    #[test]
    fn a_pair_with_a_hero_from_each_half_is_in_neither() {
        let half = |heroes: &[&str]| page::half(&heroes.iter().map(|h| h.to_string()).collect::<Vec<_>>(), Some("lash"));
        assert_eq!((half(&["lash"]), half(&["baba"]), half(&["baba", "viscous"]), half(&["baba", "lash"])), (Some("dev"), Some("test"), Some("test"), None));
    }

    /// The words follow the house style: no dash as punctuation, and nothing left unfilled.
    #[test]
    fn the_words_are_plain() {
        for b in page::every_break() {
            assert!(b.game.ends_with('.') && !b.why.ends_with('.'), "{}: the page ends the reason itself", b.id);
        }
        let said = page::every_break().map(|b| format!("{} {} {} {}", b.title, b.game, b.why, b.known));
        for t in said.chain([page::schema()]) {
            assert!(!t.contains('\u{2014}') && !t.contains("{{"), "{t}");
        }
    }

    #[test]
    fn a_file_lost_under_its_name_is_all_of_a_mod_or_a_part_of_it() {
        struct All;
        impl Ships for All {
            fn ships(&self, _: &str) -> bool {
                true
            }
        }
        let m = sample();
        for id in ["capital-letters", "not-compiled"] {
            assert_eq!((find(id).on(&m, &Game).effect, find(id).on(&m, &All).effect), (Effect::NoChange, Effect::Partly), "{id}");
        }
        assert_eq!(find("extra-folder").on(&m, &All).effect, Effect::NoChange, "none of it is found");
        assert_eq!(m.hero(&All).as_deref(), Some("hat"));
    }

    #[test]
    fn an_edit_changes_the_data_and_nothing_else_of_a_file() {
        let m = sample();
        let made = old_outline_names(&m).unwrap();
        let (was, is) = (&m.files[2], &made.pak.unwrap().files[2]);
        assert_eq!(resource::parse(&was.data).unwrap().ext_refs.len(), resource::parse(&is.data).unwrap().ext_refs.len());
        assert!(format!("{:?}", data_of(&is.data)).contains("\"g_vSolidOutlineTint\"") && !format!("{:?}", data_of(&is.data)).contains("Tint1"));
        let again = saved_again(&m).unwrap().pak.unwrap();
        assert!(again.files[2].data != was.data && data_of(&again.files[2].data) == data_of(&was.data));
        let both = format!("{:?}", data_of(&both_outline_names(&m).unwrap().pak.unwrap().files[2].data));
        assert!(both.contains("\"g_vSolidOutlineTint\"") && both.contains("\"g_vSolidOutlineTint1\""));
        // an outline about as dark as the game's own would look the same: no case of it
        let mut dark = sample();
        for f in dark.files.iter_mut().filter(|f| f.path.ends_with(".vmat_c")) {
            let Some(mut kv) = data_of(&f.data) else { continue };
            if let Some(Value::Array(all)) = member(&mut kv, "m_vectorParams") {
                all.iter_mut().filter_map(|p| member(p, "m_value")).for_each(|v| *v = Value::Array(vec![Value::Double(0.07), Value::Double(0.02), Value::Double(0.02), Value::Double(0.0)]));
            }
            f.data = resource::with_data(&f.data, &kv).unwrap();
        }
        assert!(old_outline_names(&dark).is_none());
    }

    #[test]
    fn the_texture_left_out_is_one_the_player_looks_at() {
        assert_eq!(make("texture-left-out", &sample()).unwrap().changed, "Took out materials/mine/skin.vtex_c, which materials/mine/b.vmat_c asks for.");
        // with no colour texture, the one most materials ask for
        let mut plain = sample();
        plain.files.remove(5);
        assert_eq!(make("texture-left-out", &plain).unwrap().changed, "Took out materials/mine/shared.vtex_c, which materials/mine/a.vmat_c and 1 more ask for.");
    }

    #[test]
    fn a_mod_with_nothing_to_break_gets_no_such_case() {
        let mut m = sample();
        m.files.retain(|f| f.path.ends_with(".vtex_c"));
        let made: Vec<&str> = BREAKS.iter().filter(|b| (b.make)(&m, &Game).is_some()).map(|b| b.id).collect();
        assert!(!made.contains(&"texture-left-out") && !made.contains(&"capital-letters") && made.contains(&"cut-short"));
    }
}
