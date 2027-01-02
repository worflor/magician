//! One front door: `magician session ...`, `reprove ...`, `camera ...`, `bundle ...`, `source ...` and `publish ...` run the toolkit's Python
//! tools with the same arguments, the same stdin, stdout and stderr, and the same exit code, so a user or a script
//! names one program. The Python is not rewritten here: these verbs only find it and hand over.
//!
//! | Verb | Runs |
//! |---|---|
//! | `session` | `ingame/mod_session.py`: a mod's in-game session (`up`, `run`, `film`, `down`, `sheets`, `index`, `all`, `qa`, `sweep`, `where`, `join`, `group`) |
//! | `reprove` | `ingame/reprove.py`: patch day in game, every mod that needs a re-prove, one report; `accept` records one |
//! | `camera` | `cinema/look.py`: what a take's shots will show, where to stand instead, and what a film showed |
//! | `bundle` | `tools/bundle.py`: a player release bundle from a `bundle.json` |
//! | `source` | `tools/source.py`: a static Deadlock Mod Manager mod source from bundles |
//! | `publish` | `tools/publish.py`: a bundle's zip as a new version of a file on an existing Nexus Mods page |
//!
//! The toolkit folder and Python come from `paths::toolkit` and `paths::python`; when either is not there the verb says
//! what is missing and how to point at it, and exits 2. Everything after the verb is the tool's, `--help` included.

use crate::cli::Stop;
use std::path::PathBuf;
use std::process::ExitCode;

/// The pass-through verbs and the script each runs, relative to the toolkit folder.
pub const VERBS: &[(&str, &str)] =
    &[("session", "ingame/mod_session.py"), ("reprove", "ingame/reprove.py"), ("camera", "cinema/look.py"), ("bundle", "tools/bundle.py"), ("source", "tools/source.py"), ("publish", "tools/publish.py")];

/// The verbs alone: their arguments are their tool's own, so the option check leaves them alone (a test holds this to
/// `VERBS`).
pub const VERB_NAMES: &[&str] = &["session", "reprove", "camera", "bundle", "source", "publish"];

pub fn script_of(verb: &str) -> Option<&'static str> {
    VERBS.iter().find(|(v, _)| *v == verb).map(|(_, s)| *s)
}

/// The command line a verb runs: the program, then its arguments (`-I`, the script, the caller's arguments).
pub fn command_line(verb: &str, rest: &[String]) -> Result<(PathBuf, Vec<String>), Stop> {
    let script = script_of(verb).ok_or_else(|| Stop::Usage(format!("{verb} is not a front-door verb")))?;
    let home = crate::paths::toolkit().map_err(|e| Stop::Usage(format!("`magician {verb}` runs {script}: {e}")))?;
    let path = home.path.join(crate::build::native(script));
    if !path.is_file() {
        return Err(Stop::Usage(format!("`magician {verb}` runs {script}, and {} has none ({}): point MAGICIAN_HOME at a full magician folder", home.path.display(), home.source)));
    }
    let (py, pre) = crate::paths::python().map_err(|e| Stop::Usage(format!("`magician {verb}` runs {script} with Python 3: {e}")))?;
    let mut args = pre;
    // isolated, as the toolkit's own docs run them: the user's site-packages and PYTHON* variables can't change it
    args.push("-I".into());
    args.push(path.to_string_lossy().into_owned());
    args.extend(rest.iter().cloned());
    Ok((py.path, args))
}

/// Run a verb: the tool's own stdio and exit code. A tool killed without one is exit 1.
pub fn run(verb: &str, rest: &[String]) -> Result<ExitCode, Stop> {
    let (prog, args) = command_line(verb, rest)?;
    let mut cmd = std::process::Command::new(&prog);
    cmd.args(&args);
    // the tool's own `magician` calls (install, ls, footprint) go to this same binary, wherever it was built or put
    if std::env::var_os("MAGICIAN_EXE").is_none() {
        if let Ok(me) = std::env::current_exe() {
            cmd.env("MAGICIAN_EXE", me);
        }
    }
    let status = cmd.status().map_err(|e| Stop::Usage(format!("`magician {verb}`: {} did not start: {e}", prog.display())))?;
    Ok(ExitCode::from(status.code().map_or(1, |c| u8::try_from(c).unwrap_or(1))))
}
