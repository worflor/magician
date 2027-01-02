# Commands

Every command, the Python tools behind the same program, the exit codes and the JSON.

Commands are written once for both systems: `magician` is the program, paths use `/` (Windows takes it too), and `python` is the Python 3 on PATH, which most Linux distributions call `python3`. On its own, `magician` says which game it found, which mod the folder holds and what to run next.

## All of them

| Command | Does |
|---|---|
| `magician doctor` | This machine's setup, one line per part, each with its fix |
| `magician new <hero> [--slug NAME] [--dir DIR] [--author NAME]` | Start a mod from nothing: a folder with the `mod.toml`, addon layout, package and starter scenarios for that hero |
| `magician init [<pak>... \| <archive>... \| <addon dir>]` | Write a `mod.toml` for paks, a download or an addon's sources (the hero from the files it replaces); paks from elsewhere are copied in and proven the same bytes |
| `magician check [<folder> \| <mod.toml>]` | One mod's verdict on the installed build: lint and grade together, drift since its last proven build, its scene patches, and what `headless check` last found for these bytes (exit 1 broken, 4 re-prove) |
| `magician patchday [--capture] [--from BUILD] [--mod mod.toml]...` | The patch-day check: baseline, install state, the drift of every mod the game loads, whoever installed it, from its last proven build, whether the engine changed, a verdict (exit 1 broken, 4 re-prove) |
| `magician baseline` | Snapshot the installed build to `<reference>/<build>/baseline.tsv`, with `rig.tsv`, `engine.tsv` and `classes.tsv` beside it |
| `magician drift <mod.vpk>... --from BUILD [--to BUILD]` | What a patch changed under a mod, down to bones and anim graph parameters (exit 1 broken, 4 re-prove) |
| `magician reprove [--mod FOLDER]... [--out DIR] [--skip-vanilla] [--solo] [--full] [--plan] [--json]` / `reprove accept <pass>` | Patch day in game: a pass for every mod that needs one and one report; `accept` records a pass that was looked at |
| `magician session up \| run \| film \| down \| sheets \| index \| all \| qa \| sweep \| where \| join \| group` | One in-game session for a mod: seat, pak, launch, scenarios, takes, stop, contact sheets |
| `magician camera check \| find \| cover \| live \| home \| views \| seen \| compare \| matte` | Whether a shot will show what it is of, worked out from the map, the posed heroes and where a take says they stood, before the game is started; a place that shows it when yours doesn't; and what is wrong in a film once it is made: a blocked or misplaced camera, something looming, a blink, a missing material, a part that lit up and mustn't ([camera.md](camera.md)) |
| `magician sight <question.json>` | The working-out behind `camera`: JSON in, JSON out |
| `magician prove <mod.toml> [--evidence DIR] [--hold] [--build BUILD] [--date DATE] [--pak FILE]...` | Record a proof of the mod's installed bytes (or the files the pass in `--evidence` filmed, or those `--pak` names) on a build in its `proofs.tsv`; refused when nothing is installed for it (exit 3). `--hold` records none and keeps what is installed in the pass folder for it |
| `magician lint <mod.vpk>` / `rules` | Every rule against the installed build (exit 1 on errors); the catalogue, with what each rule means in game and its record on this build |
| `magician witness <pak>... --log FILE [--vanilla FILE]` / `corpus [--only SECTION]` | A mod's findings held against what the game said in a pass (confirmed, contradicted, not reached); the rules calibrated on Valve's own content (`--only` runs selected sections without overwriting `corpus.tsv` unless `--out` is given). Both are kept per build and `rules` shows them |
| `magician specimens --mod RELEASE --out DIR` | Real mods broken on purpose, with labels, for people who build mod tools. Finds by itself every place a mod can go wrong, breaks a copy there, and writes down what it did, what the game does with it and what a manager should do. The only command that writes a broken mod. [A set made from released skins](https://github.com/worflor/deadlock-mod-specimens) is public |
| `magician mesh <vpk> <model>` / `cloth <vpk> <model>` | One compiled model's mesh verdict, or its cloth, beside Valve's model at the same path. Each chain row ends in how it moves: its rebound (frequency and damping ratio) and how hard the hero's fall presses it against its leash; below them, the `goal_strength` and `goal_damping` each joint was given, and with `--zeta` the damping to type |
| `magician grade <pak>... --hero HERO \| --mod mod.toml` / `rubric` / `footprint HERO` | Grade a hero mod (what it makes its own, identity, fair play, freshness, release gate); the rubric in force; everything a hero is made of |
| `magician heroes [HERO]...` / `project` / `inspect --part NAME` | The installed build's hero table with each hero's model; what a mod's folder says it is, owns and holds; one mesh or material of the mod's hero, and which pak it comes from |
| `magician rehearse [--mod mod.toml] [--part NAME] [--over MOD]... --out DIR` | Preview a project's parts offline against stock or other mods without launching the game |
| `magician policy` | Every judgement value in force, where it came from, and its fingerprint |
| `magician build <addon> <out.vpk>` | Compile an addon's real sources with Valve's resourcecompiler, pack deterministically, lint |
| `magician csdk` | Which CSDK this is (12 or 13), read from its own files: the evidence, every binary set and which hold a compiler, the game build its files came from beside the installed one, its gameinfo's ModelDoc features, and each known gap with what it breaks and whether `build` works round it |
| `magician material inspect \| diff \| export \| apply \| verify` | A material as data: shader, features, parameters and each texture slot with its format, mips and what each channel holds; two materials (or one and Valve's at its path) side by side; a portable preset of a setup, applied as a new `.vmat` with its paths rewritten; and every compiled material of an addon held to its source, down to its expressions and the pixels of each packed channel. A material is a file, `<pak.vpk>:<path>` or `valve:<path>` |
| `magician changes <a> [<b> \| --against valve]` | What a mod changed in an effect, a sound, a sound event file, a particle snapshot, an animation clip or a game data file, against Valve's at the same path (or a second file): every value that differs, by its path, with both; for an effect what a player reads from each side, for a sound its length and level as its samples have them, for a clip which bones move and by how much. A pak alone is every such file it replaces. `material diff` and `mesh` do the same for materials and models (exit 1 when they differ) |
| `magician release <addon> --hero HERO [--mod mod.toml]` | One VPK from every department, linted and graded, with a release report, the grade record and what it has fewer of than the pak it replaces |
| `magician install <pak>` / `install --status [--json]` / `uninstall <pak> \| --mod NAME \| --all` | The only write into the game install: lint first, back up `gameinfo.gi`, ledger every file (under a lock, written atomically, following a pak a mod manager renamed by its crc), roll back from the ledger, never removing bytes it did not install. An install or an uninstall that fails puts everything back, and after one that is killed the next command reads the pak right. A ledger that is there but does not read stops every command that needs it, and is never rewritten. `install --status --json` is the ledger as one document (`magician.install-status/1`) for tools that read it |
| `magician scene make \| check \| compose \| install` | Ship a hero-page scene as a patch of only our files and build it from the player's own game |
| `magician bundle <bundle.json>` / `source <source.json>` / `publish nexus <bundle.json>` | A player release bundle for Deadlock Mod Manager; a static mod source and its pages from bundles; a bundle's zip onto a Nexus Mods page, past the release gate |
| `magician sign <addon\|dir>` / `verify <vpk>` | Put an invisible authorship mark in a mod's colour textures, and detect it in a compiled pak. The public mark is made from the author's key (`--key`, else `[mark] key` or `[mod] author` in `mod.toml`). With `MAGICIAN_MARK_SECRET` set, a second mark keyed by the secret goes on top (`--profile stealth\|fortress`; `--legacy-v1` makes it the older kind), which `verify --forensic` can find in a cropped or turned copy. `[mark] sign = true` in `mod.toml` has every `release` sign first ([mark.md](mark.md)) |
| `magician update --check` / `update [--dry-run]` / `update --describe` | Whether a newer Magician exists (exit 5 if so), installing it on request, and this build's own `VERSION` ([Staying current](setup.md#staying-current)) |
| `magician headless check [<mod folder>]` | What a mod changes for the game's own server, with no window and no game running: does it load, do its model and animation graph resolve, which errors are new, and do the hero's shots, reload, melee and abilities fall on the ticks they did without it. Never how it looks ([docs/reference/headless.md](headless.md)) |
| `magician headless run` / `up` / `send` / `status` / `down` | Deadlock's own server with no window, from a private folder with the mods you name, offline and apart from your Steam: several at once, beside a running game ([docs/reference/headless.md](headless.md)). It shows that a mod loads and the game runs with it, never how it looks. Windows, and Linux under Wine |
| `magician paths` | Where every outside location resolved to, and why |
| `magician ls`, `diff`, `refs`, `scan`, `dump`, `kv`, `textures`, `index`, `expr`, `pack`, `unpack`, `cache` | Inspection (`diff`: whether two paks are the same mod, exit 1 when not), evidence queries, material expression proofs, raw packing (`pack` merges folders and paks into one, refusing a path two of them hold with different bytes; `unpack` takes a pak apart into a folder), the findings cache |

## One front door

Everything goes through `magician`. The parts written in Python run through it too, with your arguments, stdio and exit code passed through unchanged, so a script names one program:

| Verb | Runs | For |
|---|---|---|
| `magician session qa --mod <folder> --out <dir>` | `ingame/mod_session.py` | a mod's in-game session: seat, install, launch, scenarios, takes, stop, contact sheets (`up`, `run`, `film`, `down`, `sheets`, `index`, `all`, `qa`, `sweep`, `where`, `join`, `group`) |
| `magician reprove [--plan]`, `magician reprove accept <pass>` | `ingame/reprove.py` | patch day in game: every mod that needs a re-prove gets its pass, one report says where to look; `accept` records a pass that was looked at |
| `magician camera check <shots.txt> --take <take.dem>` | `cinema/look.py` | what a take's cameras will see before anything is filmed, a better place for the ones that won't show their subject, and afterwards what each film showed, with the retake (`check`, `find`, `cover`, `live`, `home`, `views`, `seen`, `compare`, `matte`; [camera.md](camera.md)) |
| `magician bundle <bundle.json> [--zip] [--out DIR] [--target dmm\|divine] [--no-valve-check]` | `tools/bundle.py` | the release: one zip of the paks, readme, changelog and pictures that the store, DMM and Divine Skins all take, with its facts and what changed since the last release beside it ([docs/reference/release.md](release.md)); `--target divine`, the Divine Skins page kit for that zip ([docs/reference/divine-skins.md](divine-skins.md)) |
| `magician source <source.json>` | `tools/source.py` | a static Deadlock Mod Manager mod source, with its pages, from bundles |
| `magician publish nexus <bundle.json> [--dry-run]` | `tools/publish.py` | a bundle's zip onto a Nexus Mods page made on the site (its first file, then a version per release; `--page` sets its text), past the release gate ([docs/reference/nexus-mods.md](nexus-mods.md)) |

Everything after the verb belongs to the tool (`magician bundle --help` is the bundler's help), and the tool's own calls to `magician` go to the same program that ran it. When the toolkit folder or Python is missing the verb says which and how to point at it, and exits 2; `magician doctor` has a line for both.

## Driving it from a script

Every exit code has one meaning:

| Exit code | Meaning |
|---|---|
| 0 | Clean: nothing to do. |
| 1 | Broken: a contract or rule failed and a person or agent must act (lint errors, a mesh FAIL, `drift` or `patchday` BROKEN, a scene patch that no longer fits the game, a release whose lint failed, `grade --gate` with a blocker). |
| 2 | Usage error: bad arguments, a missing file, a tool that is not there, a policy that does not read. |
| 3 | Refused on purpose, nothing changed: an install with lint errors, a game seat or build lock someone else holds, a pak slot another mod owns, an uninstall of a file the ledger doesn't hold or whose bytes are no longer the ones Magician installed, a proof of nothing installed, an update that could not be checked, fetched or verified, or whose checkout has local changes, a publish the release gate blocks, an install or uninstall on a ledger that does not read. |
| 4 | Nothing broken was found, and a person has to look: it must be proven in game on this build (`check`, `drift`, `patchday`), or part of it couldn't be judged (`headless check`). |
| 5 | An update is available (`update --check`, and nothing else). |

The reason for 1, 2 and 3 follows `magician:` on stderr. `--help` (or `-h`) after any command prints its usage and does nothing else, and `--version` names the toolchain and commit. An option the command does not take is a usage error before anything runs, whether it is a typo or another command's option: `install --dry-run` is refused, naming `sign` and `update`, which take it. So is an option without its value, and a single-valued option given twice.

With `--json` a command prints one JSON document on stdout and no human text. Each starts with a `schema` string, so a reader can tell what it holds. A command that stops (exit 1, 2 or 3 with a reason) prints the reason as that one document (`magician.error/1`: `command`, `exit`, `kind`, `error`), so stdout always parses.

| Command | Schema | What it holds |
|---|---|---|
| `help`, `help <command>` | `magician.help/1` | `exit_codes[]`, and per command its `usage`, `purpose`, `options[]`, `exit_codes`, `help` text |
| `check` | `magician.check/1` | `verdict`, `label`, `steps[]` (the proof step's `others[]` are the paks in its way), the grade record, `next[]` |
| `doctor` | `magician.doctor/1` | `checks[]`, `failing`, `todo` |
| `lint` | `magician.lint/1` | `vpk`, `build`, `depth`, `counts`, `unchecked[]`, `findings[]` (with `in_game`, optional `allow_line`), `stale_allowances[]` |
| `grade` | `magician.grade/3` | the grade record |
| `release` | `magician.release/1` | departments, `signs`, `signed_now[]` (the sources it signed), `mark[]`, `mark_missing[]` (textures without the mark their sources carry), the lint run, the grade record |
| `build` | `magician.build/1` | `ok`, `compile` (the compiler and why, fingerprints, counts, the compiler's error lines, distance fields), `left_out[]`, `mark[]`, the lint run |
| `drift`, `patchday` | `magician.drift/1`, `magician.patchday/1` | each pak's or mod's state and why; `patchday` adds `next[]` |
| `prove` | `magician.prove/1` | what was recorded |
| `rules` | `magician.rules/1` | every lint rule |
| `update` | `magician.update/1` | `state`, what changed in judgement |
| `install --status` | `magician.install-status/1` | the install ledger |
| `csdk` | `magician.csdk/1` | which CSDK, its compilers and gaps |
| `material` | `magician.material/1`, `magician.material-diff/1` and the others of its sub-commands | a material, or two side by side |
| `changes` | `magician.changes/1` | per file of the mod: `state`, what an effect or a sound `shows` on both sides, and every value that differs, by path with both |
| `headless` | `magician.headless-check/1` and the others of its sub-commands | what differed, what runs |
| `reprove` | `magician.reprove/1` | `build`, `stamp`, `mods[]` with each one's state |
| `scene check` | `magician.scene-check/1` | `build`, `map`, `hero`, `valve_files`, `own_files`, `ok` |
| `expr` | `magician.expr/1` | `wrong`, `expressions[]` (`verdict`, `range`, `cost`, `inputs`, what is `wrong`) |
| `project`, `inspect`, `heroes` | `magician.project/1`, `magician.part/1`, `magician.heroes/1` | a project, its archives, the hero table |
| `ls` | `magician.ls/1` | `prefix`, `paks[]`, `total`, `files[]` (`vpk`, `path`, `crc`, `size`) |
| `diff` | `magician.diff/1` | `state`, `a` and `b` (`vpk`, `sha256`, `files`), `counts`, `changes[]` (`path`, `change`, `why`, and for a changed file `differences[]`: `name`, `a`, `b`, with `not_listed`) |
| `refs` | `magician.refs/1` | `vpk`, `path`, `blocks[]`, `references[]` (`path`, `resolves`, `found`: pak, game, missing or unknown; `vpk`), `unresolved` |
| `scan` | `magician.scan/1` | `parsed`, `failed`, `parse_errors[]`, `references`, `unresolved`, `targets[]` |
| `dump` | `magician.dump/1` | `vpk`, `path`, `block` and `text`, or `texture`, or `sound` (its length, whether it loops, how loud it is). `--hitboxes` is `magician.hitboxes/1` |
| `textures` | `magician.textures/1` | `vpk`, `prefix`, `folders[]` (`folder`, `format`, `textures`, `non_pow2`), `non_pow2[]` |
| `mesh` | `magician.mesh/1` | `model`, `vpk`, `verdict`, `lods[]`, `stats`, `silhouettes[]` (the five straight views), `angled[]` (seventeen other angles), `findings[]`; `--json-out FILE` writes the same |
| `cloth` | `magician.cloth/1` | `vpk`, `model`, `cloth`, `valve`, `summary[]`, `chains`, `shapes` with `--shapes` |
| `footprint` | `magician.footprint/1` | `hero`, `tokens[]`, `abilities[]`, `groups[]`, `files[]` with `--list` |
| `rubric` | `magician.rubric/1` | `rules_version`, `policy`, `groups`, `criteria[]`, `kinds[]`, `fair_play` |
| `policy` | `magician.policy/1` | `policy` (`fingerprint`, `file`, `overrides`), `source`, `entries[]` |
| `paths` | `magician.paths/1` | `locations[]` (`name`, `path`, `source`), `mod` |
| `verify` | `magician.verify/1` | `vpk`, `key`, `textures`, `decoded`, `marked`, `pooled`, `results[]` without `--summary` |
| `sign` | `magician.sign/1` | `root`, `key`, `mod_name`, `engine`, `profile`, `dry_run`, `counts`, `entries[]`, `mesh_bindings[]`, `manifest`, `next[]` |
| `init` | `magician.init/1` | `toml`, `slug`, `name`, `hero`, `hero_note`, `paks[]`, `left_out[]`, `notes[]`, `next[]` |
| `new` | `magician.new/1` | `root`, `existed`, `hero`, `model`, `skeleton`, `slug`, `name`, `addon`, `author`, `wrote[]`, `kept[]`, `next[]` |
| `pack` | `magician.pack/1` | `out`, `files`, `only_kept`, `pulled[]`, `ok`, `lint` (`magician.lint/1`), `next[]` |
| `unpack` | `magician.unpack/1` | `vpk`, `out`, `prefix`, `files`, `damaged[]`, `ok` |
| `kv` | `magician.kv/1` | `vpk`, `prefix`, `key`, `block`, `files_decoded`, `failed`, `hits`, `values[]` |
| `index` | `magician.index/1` | `build`, `files`, `edges`, `owners`, `targets`, `users_out`, `unreached`, `unreached_out`, `bones`, `bones_out`, `attachments`, `attachments_out`, `seconds` |

Also written as files: `lint --json-out FILE`, `grade --record-out FILE` and `lint --findings-out FILE` (a lint run that `grade --findings` judges without linting again). Results are deterministic: `pack` writes byte-identical VPKs from identical input, lint findings come out in a fixed order, a grade record is byte-for-byte the same for the same paks, build, policy and toolchain, and the findings cache only ever returns what a fresh run would compute.

For coding agents there is an MCP server, [mcp/](../../mcp/README.md): tools that return the commands' own JSON documents. Installing, uninstalling and launching the game are deliberately not among them; those stay CLI calls that something has to choose to make.

An agent that drives the CLI itself can load a skill, in the Agent Skills format. [using-magician](../../skills/using-magician/SKILL.md) has the loops, the safety rules and how to report. [moving-to-magician](../../skills/moving-to-magician/SKILL.md) is for mods made without Magician: point an agent at a pak, a folder of mods or the game's addons folder and it brings each one under Magician as the same bytes, gets its verdict, and says what still needs a person.

What it leaves to the host:

- **Noticing the update.** Magician reads the installed build. Watching Steam, scheduling the check and sending the message are the scheduler's.
- **A display for the game.** The in-game pass types into the retail game and captures its window. On Windows that takes a logged-in session with the game in front, so it can't run as a service. On Linux it takes an X display (XWayland under a Wayland desktop), which can be a private one that a background service starts. What Linux needs is under [Platforms](setup.md#platforms).
- **The look.** A pass ends in contact sheets, and something that can see has to read them before a proof is recorded.
