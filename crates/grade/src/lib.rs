//! Grading. `footprint` discovers what a hero is made of from the game's own data; `rubric` measures which of its
//! look, effects and sound a mod makes its own; `identity` decides what kind of mod it is; `compliance` reads fair
//! play from the lint run; `files` says what kind each shipped file is and whether a rule reads that kind; `record` puts the description, its flags, rights and the release gate into one
//! reproducible record and its label. `policy` holds every judgement number, defaulting to the constants in
//! `rubric.rs`.

#![forbid(unsafe_code)]

pub mod accept;
pub mod compliance;
pub mod evidence;
pub mod files;
pub mod footprint;
pub use footprint::{Cat, Footprint, Item, Sources};
pub mod identity;
pub mod json;
pub mod lintfacts;
pub mod manifest;
pub mod policy;
pub mod record;
pub mod rubric;
pub mod sha256;
pub mod toml;
pub use policy::Policy;
pub use rubric::{grade, Archetype, Group, ModFacts, Report, CRITERIA};
