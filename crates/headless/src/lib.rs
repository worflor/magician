//! Deadlock with no window: the game's own server, run from a private folder, driven and read by a test.
//!
//! A **seat** is one private folder and the one server in it. Its paks, DLLs and programs are hard links to the
//! installed game's (no disk, no copy), everything the engine writes is a file of the seat's own, and it is removed
//! when its server ends. Several seats run at once, each on its own loopback port with its own mods.
//!
//! - `seat`: the folder. What is linked, copied and left out, who owns it, and clearing what a crash left.
//! - `win` (Windows): the few system calls the rest needs, each behind a safe function.
//! - `host` (Windows): what runs inside the seat's process. It loads the engine, keeps it offline, types its console
//!   commands, and starts it.
//!
//! The server draws nothing and plays nothing. It loads models, skeletons, animation graphs and scripts and simulates
//! them; materials, colours, particles, sounds and flicker are the client's, and nothing here says anything of them.

pub mod seat;

/// The file of a run's folder a server takes its commands from, one a line, as they are appended.
pub const COMMANDS: &str = "commands.txt";

#[cfg(windows)]
pub mod host;
#[cfg(windows)]
pub mod win;
