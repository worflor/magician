//! Names the program for Windows (`crates/version_info.rs`).

include!("../version_info.rs");

fn main() {
    println!("cargo:rerun-if-changed=../version_info.rs");
    version_info("magician-headless-host", "Magician's host for Deadlock's own server, with no window");
}
