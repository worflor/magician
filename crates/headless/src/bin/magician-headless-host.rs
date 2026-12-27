//! The Windows program that becomes the server where `magician` itself is a Linux one (docs/reference/headless.md, "On
//! Linux"). On Windows `magician.exe` does this itself.

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use headless::launch::{HOST, START};
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [HOST, config] => headless::host::run(std::path::Path::new(config)),
        [START, config] => start(config),
        _ => Err(format!("this is the server of `magician headless`, which starts it: {HOST} <config>")),
    };
    match done {
        Ok(c) => std::process::ExitCode::from(c.clamp(0, 255) as u8),
        Err(e) => {
            eprintln!("magician-headless: {e}");
            std::process::ExitCode::from(headless::launch::NOT_STARTED)
        }
    }
}

/// Run this program again as the server, with a console of its own, and end with it.
#[cfg(windows)]
fn start(config: &str) -> Result<i32, String> {
    use headless::win;
    use std::os::windows::process::CommandExt;
    let _leash = win::Leash::on_this_process().map_err(|e| format!("could not tie the server to this process: {e}"))?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let s = std::process::Command::new(exe).arg(headless::launch::HOST).arg(config).creation_flags(win::CREATE_NO_WINDOW).status().map_err(|e| format!("the server's process: {e}"))?;
    s.code().ok_or_else(|| "the server gave no exit code".into())
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("magician-headless-host is a Windows program: build it with --target x86_64-pc-windows-gnu");
    std::process::ExitCode::from(2)
}
