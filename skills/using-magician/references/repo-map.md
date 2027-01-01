# Where things are in the Magician repository

This file routes; it does not catalogue. The layout's canonical home is `docs/DEVELOPMENT.md` ("Map" — crates, tools, `ingame/`, `qa/`, `harness/`, `mcp/`, `docs/`), kept current with the code. If you are asked to *change* Magician itself, read that Map and DEVELOPMENT's build/test rules first, and `CONTRIBUTING.md` for submission policy (attribution, tone). What follows is only what the Map does not print, plus the pointers an agent driving a mod needs within arm's reach.

| You need | Owner |
|---|---|
| Which crate, tool or folder holds what | `docs/DEVELOPMENT.md`, "Map" |
| What the commands are, in prose (verbs, Python tools, exits, JSON, scripting/MCP) | `docs/reference/commands.md`; exact usage is `magician help <command>` (Rust verbs) or `<verb> --help` (Python tools — the help stub is abbreviated and may lag a checkout binary) |
| The `mod.toml` format: keys, what `new` vs `init` write, `proofs.tsv`, the two owner mechanisms | `docs/reference/mod-folder.md`; the key table itself is `KEYS` in `crates/magician/src/manifest.rs`, the proof columns `COLUMNS` in `crates/magician/src/proofs.rs` |
| Every patch-day message and its fix | `docs/PATCH-DAY.md` |
| What Deadlock, the CSDK compiler and Source 2 Viewer actually do | `docs/reference/engine.md`, with `camera.md`, `headless.md`, `mark.md`, `mod-source.md`, `scenes.md`, `setup.md`, `judging.md`, `proofs.md`, `release.md`, `divine-skins.md`, `nexus-mods.md` beside it |
| A lint rule's meaning in game, or a grading number | `magician rules <code>` (catalogue in `crates/lint/src/lib.rs`); `magician rubric` / `docs/reference/judging.md` (numbers in `crates/grade/src/rubric.rs`) |
| Where a specific new verb's code lives | `crates/magician/src/help.rs` prints the usage text; each `*cmd.rs` beside it is named in DEVELOPMENT's Map (`checkcmd`, `doctor`, `materialcmd`, `markcmd`, `headlesscmd`, `sightcmd`, `meshcmd`, `clothcmd`, `changescmd`, `heroes`, `rehearse`, `csdk`, …) |

Facts the Map does not print:

- `magician camera` is the Python `cinema/look.py` passthrough (DEVELOPMENT's `frontdoor.rs` line lists the other five Python verbs; `camera` runs the same door). `crates/sight` does the seeing `camera` asks for; `crates/cuet` is the live-director scoring behind `camera live`.
- The reference folder (what `magician paths` shows) holds per-build baselines and sidecars (`baseline.tsv`, `rig.tsv`, `engine.tsv`, `classes.tsv`), the users index, `corpus.tsv`/`witness.tsv` records, and `work/` (passes, releases, headless runs). Writes there are the normal exhaust of checking and filming; list them in reports.
- `skills/` holds these two skills. When Magician's behaviour changes, DEVELOPMENT's "Where knowledge lives" assigns who keeps them in step.
