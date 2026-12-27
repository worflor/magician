//! Deadlock with no window: the game's own server, run from a private folder, driven and read by a test.
//!
//! A **seat** is one private folder and the one server in it. Its paks, DLLs and programs are hard links to the
//! installed game's (no disk, no copy), everything the engine writes is a file of the seat's own, and it is removed
//! when its server ends. Several seats run at once, each on its own loopback port with its own mods.
//!
//! - `seat`: the folder. What is linked, copied and left out, who owns it, and clearing what a crash left.
//! - `win` (Windows): the few system calls the rest needs, each behind a safe function.
//! - `host` (Windows): what runs inside the seat's process. It loads the engine, keeps it offline, owns its clock, and
//!   starts it.
//! - `unix`: a server's leash where Wine runs it. `launch`: what the starter and the server tell each other.
//! - `driver`: what happens at the top of the server's update loop, once a tick: the record of what changed, and a
//!   script's next step (`script`).
//! - `trace`, `scan`, `rtti`: rays through the engine's own physics, at the server's hitboxes as they are posed.
//! - `world`, `schema`, `mem`: the server's entities and their fields, found by name through the game's own tables.
//!
//! The server draws nothing and plays nothing. It loads models, skeletons, animation graphs and scripts and simulates
//! them; materials, colours, particles, sounds and flicker are the client's, and nothing here says anything of them.

pub mod driver;
pub mod launch;
pub mod mem;
pub mod rtti;
pub mod scan;
pub mod schema;
pub mod script;
pub mod seat;
pub mod trace;
pub mod world;

/// The file of a run's folder a server takes its commands from, one a line, as they are appended.
pub const COMMANDS: &str = "commands.txt";

#[cfg(unix)]
pub mod unix;

#[cfg(windows)]
pub mod host;
#[cfg(windows)]
pub mod win;

/// The files of a run's folder a server writes: the record of its ticks, whether the update loop is hooked (`ok`, or
/// why not), and why its script stopped.
pub const TICKS: &str = "ticks.jsonl";
pub const HOOK: &str = "hook.txt";
pub const ERROR: &str = "error.txt";
