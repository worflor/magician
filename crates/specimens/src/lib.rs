//! Working mods, each broken on purpose in one known way and labelled, for people who build mod managers, editors and
//! compatibility tools. Nothing here is written for one mod: `breaks` finds in any mod every place where a thing can go
//! wrong, does it to a copy of the release, and says what it did.
//!
//! `pak` and `zip` write files that are wrong on purpose. Nothing outside this crate uses them.

pub mod breaks;
pub mod check;
pub mod conflicts;
pub mod label;
pub mod page;
pub mod pak;
pub mod release;
pub mod write;
pub mod zip;

/// The version in every label's provenance.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Works,
    Broken,
    Harmless,
    Downloads,
    Conflicts,
}

impl Group {
    pub const ALL: [(Group, &'static str); 5] = [
        (Group::Works, "a release as its maker put it out, and nothing is wrong"),
        (Group::Broken, "something in the pak is wrong, and the player loses by it"),
        (Group::Harmless, "something is unusual, and the player loses nothing. A tool that refuses these is too strict"),
        (Group::Downloads, "the pak is fine or missing, and the download around it is the problem"),
        (Group::Conflicts, "two downloads at once"),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Group::Works => "works",
            Group::Broken => "broken",
            Group::Harmless => "harmless",
            Group::Downloads => "downloads",
            Group::Conflicts => "conflicts",
        }
    }
}

/// What a player gets with the mod in the addons folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    AsMade,
    NoChange,
    LooksWrong,
    Missing,
    Partly,
    Stops,
}

impl Effect {
    pub const ALL: [(Effect, &'static str); 6] = [
        (Effect::AsMade, "the mod shows as its maker meant"),
        (Effect::NoChange, "the game looks as if the mod were not there"),
        (Effect::LooksWrong, "something is drawn, and it is wrong"),
        (Effect::Missing, "a sound the game or the mod should play is gone"),
        (Effect::Partly, "only part of what was installed shows"),
        (Effect::Stops, "the game crashes"),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Effect::AsMade => "as-made",
            Effect::NoChange => "no-change",
            Effect::LooksWrong => "looks-wrong",
            Effect::Missing => "missing",
            Effect::Partly => "partly",
            Effect::Stops => "game-stops",
        }
    }

    pub fn says(self) -> &'static str {
        Effect::ALL.iter().find(|(e, _)| *e == self).map_or("", |(_, t)| *t)
    }
}

/// What a mod manager should do with the download.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Warn,
    CleanUp,
    Refuse,
}

impl Action {
    /// Each with the rule for it. The rules are read in this order, and the first that fits is the answer.
    pub const ALL: [(Action, &'static str); 4] = [
        (Action::Refuse, "the player would get nothing or a crash, or the download can't be trusted, and nothing in the download puts that right"),
        (Action::CleanUp, "something is wrong with the mod or how it is packed, and a tool can put all of it right with what is in the download. It installs the result"),
        (Action::Warn, "the mod or most of it works, and there is something the player should know"),
        (Action::Install, "nothing is wrong. It installs and says nothing"),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Action::Install => "install",
            Action::Warn => "install-with-warning",
            Action::CleanUp => "clean-up-and-install",
            Action::Refuse => "refuse",
        }
    }

    /// Which other answers are good, by one rule for every case (`ALSO_FINE`): from what the player gets with the mod as
    /// it is, and from what is wrong. `litter`: there is something in the download that nothing asks for.
    pub fn also_fine(self, group: Group, effect: Effect, wrong: &[&str], litter: bool) -> Vec<Action> {
        let has = |any: &[&str]| wrong.iter().any(|w| any.contains(w));
        let harmful = has(&["unsafe-path", "holds-a-program"]);
        let gone = matches!(effect, Effect::NoChange | Effect::Partly | Effect::Missing) || has(&["file-left-out"]);
        let pair = group == Group::Conflicts;
        let fits = |a: Action| match a {
            // what a tool can put right in full, it should
            Action::Refuse if pair && litter => true,
            Action::Refuse => self != Action::CleanUp && (gone || harmful),
            Action::CleanUp => litter || harmful || has(&["same-pak-number"]),
            Action::Warn if pair && self == Action::CleanUp => false,
            Action::Warn => !wrong.is_empty() && !matches!(effect, Effect::NoChange | Effect::Stops),
            Action::Install => !wrong.is_empty() && group == Group::Harmless,
        };
        Action::ALL.into_iter().map(|(a, _)| a).filter(|&a| a != self && fits(a)).collect()
    }

    /// As words in a sentence.
    pub fn says(self) -> &'static str {
        match self {
            Action::Install => "install it",
            Action::Warn => "install it with a warning",
            Action::CleanUp => "clean it up and install it",
            Action::Refuse => "refuse it",
        }
    }
}

/// `Action::also_fine`, for people.
pub const ALSO_FINE: [(Action, &str); 4] = [
    (Action::Refuse, "a piece of the mod is gone or can't show beside the other mod, and nothing in the download puts that right. Or the download holds something that could do harm, or it is a second copy of what the player has"),
    (Action::CleanUp, "a part of it can be put right: leave out what doesn't belong there, or give a pak a free number"),
    (Action::Warn, "something is wrong with one download, and the player still gets the mod or most of it. The tool says what is wrong"),
    (Action::Install, "something is wrong, and neither the game nor the player notices"),
];

/// What can be wrong, a word for each: a tool that refuses the right case for another reason is still wrong, and this
/// is how a program can tell.
pub const FAULTS: [(&str, &str); 22] = [
    ("path-case", "a path in the pak has capital letters, so the game never finds the file"),
    ("path-depth", "every path in the pak is a folder too deep"),
    ("not-compiled", "a file has its source name, without the _c the game asks for"),
    ("file-left-out", "a file names another that is in neither the pak nor the game"),
    ("outdated-material", "a material stores a value under a name the game no longer reads"),
    ("misplaced-function", "a particle effect lists a function where it does not belong"),
    ("events-left-out", "a sound event file lacks events the game's own has"),
    ("pak-name", "the pak is not called pakNN_dir.vpk"),
    ("cut-short", "the pak or the zip ends before it should"),
    ("part-left-out", "the pak's files are in a numbered part that is not there"),
    ("checksum", "a checksum in the pak does not match its file"),
    ("shared-path", "two mods hold the same path with different bytes"),
    ("unused-file", "another mod means that the game no longer uses a file this one changes"),
    ("two-versions", "two versions of one mod"),
    ("same-pak-number", "two mods come as a pak of the same number, so one would overwrite the other"),
    ("unsafe-path", "an entry of the zip leads outside the folder it is unpacked into"),
    ("holds-a-program", "the download holds a program or a script"),
    ("wrong-extension", "the file is not the kind its name says"),
    ("zip-in-a-zip", "the mod is in a zip inside the zip"),
    ("password", "the zip is encrypted"),
    ("loose-files", "the mod's files are there and nobody packed them"),
    ("no-pak", "there is no mod in the download"),
];
