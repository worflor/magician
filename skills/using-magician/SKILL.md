---
name: using-magician
description: Drive Magician, the toolchain for Deadlock (Valve, Source 2) mods, to validate, build, release, install, patchday, re-prove, grade, bundle, publish, film a take, or start a mod. Use when a task mentions Deadlock mods, VPKs or paks, lint rules (the M codes) in a mod, a new Deadlock build or patch day, drift, proving a mod on a build, grading an overhaul, hero-page scenes, camera shots and takes, headless server checks without launching the game, materials, whether a finding is true, what a mod changed, changing Magician itself, updating Magician, or a prompt like "validate the lash skins for the newest Deadlock release". Covers which loop to use, the safe order of operations, and how to report. Rust verbs: `magician help <command>` owns flags and exits; Python tools: `<verb> --help` does.
---

# Using Magician

Magician treats a Deadlock mod as a program and each game build as a compiler target. It builds mods reproducibly, lints them against the installed build (rules that each say their in-game consequence; `magician rules` lists them), works out what a new build changed under a mod, grades a hero mod (what it makes its own, identity, fair play, freshness, release gate) as one reproducible record, drives the retail game to film a mod, records which bytes were proven on which build, and installs or rolls back paks through a ledger. Its judgements are deterministic — same files, same build, same verdict — and each command's exit code means something, so you can act on results without a person watching.

**Good for:** checking a mod against the installed build; patch day (did Valve's update break anything, and what must be re-filmed); the in-game pass that re-proves a mod; building and releasing from an addon's sources; installing and removing paks safely; filming a take and knowing it shows what it is of; checking a mod on the game's own server without launching the game; starting a mod folder for a hero; shipping hero-page scenes without Valve's bytes; packaging releases and a mod source for Deadlock Mod Manager; signing a release.

**Not for:** making the art. Magician scaffolds folders, compiles, signs and writes the files you asked for, but fixing a finding in your sources is yours (or the user's) to make. Not for gameplay mods (fair play is a lint category, so a mod that hides or shrinks a hero is a finding, by design); managing a player's mods (that is Deadlock Mod Manager); proving a mod works by itself. Compile-clean is not proof: only frames from the running game, looked at, prove a mod.

## Orient first

One program does everything: `magician` (`target/release/magician` in a checkout, `magician.exe` on Windows; if the Rust binary is missing or older than the source, `cargo build --release`, no network needed). The parts written in Python (`session`, `reprove`, `camera`, `bundle`, `source`, `publish`) run through it too, executing the checkout's scripts — so they are current whenever the checkout is, and a rebuild does nothing for them. You never need to know which is which, except for ownership of the truth: a Rust verb's flags and exits are `magician help <command>`'s, a Python tool's are its own `--help`'s (the `magician help <tool>` stub is abbreviated and may lag a checkout binary). Python itself is found by Magician (`MAGICIAN_PYTHON`, the config's `python =`, else `python`, `python3`, or `py -3` on Windows). Commands read the same on Windows and Linux: paths use `/`. Toolkit-relative paths below (`<toolkit>/ingame/...`) anchor at the `toolkit` row of `magician paths`, not at the mod folder you run from.

```
magician                  # the game it found, the mod of this folder, and what to run next
magician doctor --json    # every part of the setup: state and fix, line by line
magician paths            # where the game, reference folder, toolkit, CSDK, viewer, cache, config, game lock and mods folder resolved and from what; for the mod here, its hero, paks, addon, allowances and scene patches
magician help <command>   # a Rust verb's usage, options and exit codes; Python tools: <verb> --help; `magician help` lists them all
magician install --status # what is installed, by which mod, whether the game still mounts it, and which paks share paths (read-only)
```

If `doctor` fails `game`, stop and say so: nearly everything judges a mod against the installed game. Override with `--game DIR` or `DEADLOCK_GAME` only if the user gave you the location.

A mod is a folder with a `mod.toml`. Run from inside it (or name it: `magician check <folder>`) and `check`, `ls`, `lint`, `grade`, `drift`, `release`, `install`, `uninstall`, `prove`, `footprint` and `scene check|install` need nothing after the verb: the paks, hero, addon, owners, allowances, last proven build and scene patches come from the `mod.toml`, and stderr names every file used and where it was found. Quote those lines when you report what was checked. Explicit arguments always win. A hero can be named any way (`lash`, `Lash`, `hero_lash`, a model path); a misspelt command, option or hero is answered with the nearest real one.

Several mods: `patchday` and `reprove` take the ones `--mod` names, else every mod under the mods folder (`MAGICIAN_MODS`, `mods =` in the config, else what `magician paths` shows), else the nearest folder, from the working one upward, that has mods one or two levels below it. Run them from the folder that holds the mods, or from inside any one of them.

Every report names the installed build number. Quote it.

## Rules that are never bent

1. **Read the usage, don't guess.** `magician help <command>` prints a Rust verb's usage, every option it takes, and its exit codes, and runs nothing; a Python tool's own `--help` does the same for it (the `magician help <tool>` stub is abbreviated — trust the tool's). An option the command does not take is refused before anything runs (exit 2), a typo or another command's option alike, and the message names the commands that do take it. There is no `--dry-run` on a command whose help does not list one. Never probe a command by trying flags on it.
2. **Only `magician install`, `uninstall`, `scene install` and the sessions they run inside write into the game folder.** Never copy, edit or delete anything under the Deadlock install yourself, `gameinfo.gi` included. Never pass `--force` or `--ignore-game` unless the user asked for it on those named files (a batch takeover in moving-to-magician step 4, or a witness look below) — never as a general unlock. Writes to the reference folder (a new build's baseline and sidecars, indexes, caches, in-game passes) are fine; list them in your report. `magician new` and `magician init` write a mod folder or a `mod.toml`: only when the task is to set a mod up.
3. **One user of the game at a time.** The game seat is a lock: `python -I <toolkit>/ingame/gamelock.py status` (exit 0 free, 3 held). If someone holds it, wait or report; never take it from them. If `deadlock.exe` is running and the seat isn't yours, install refuses: ask the person to close the game, don't override. The one legitimate way through is holding the seat yourself: `--holder NAME` (or `MAGICIAN_GAME_HOLDER`) naming the lock's holder. Drive the game only through `magician session` or `magician reprove`: they take the seat under a name, bind the game they launch to it, and nothing in the harness will type into or stop a game that is not bound to you. A refused step is a stop: never fall back to killing `deadlock.exe` or forcing the lock.
4. **Don't launch the game unless the task asks for in-game proof**, the machine has an interactive desktop, and the seat is free.
5. **Never weaken a check to make a mod pass.** No editing rules, no blanket allowances. A finding is accepted only per site, in the addon's `magician.allow`, with a written reason, and only when the user agrees. (Changing a rule itself, in the toolkit repo, when that *is* the task is a different job: [references/repo-map.md](references/repo-map.md) routes it.)
6. **Never record a proof (`magician prove`, `magician reprove accept`) unless the frames for that build were actually looked at**, by the user, or by you if you can see images and did. A green lint is not proof, and neither is a pass that ran. `reprove accept` checks the pass is whole, on the installed build, and that the bytes it filmed are the bytes now installed or still held in the pass folder, then records the proof of those bytes with the pass as evidence; `prove --evidence` records the files a pass filmed. Either way a proof belongs to specific bytes: a rebuilt pak is unproven whatever `[proven] builds` lists. Never edit `proofs.tsv` or `[proven] builds` by hand.
7. **Don't edit the user's mod sources, `mod.toml` or `bundle.json`** unless that is the task.
8. **Nothing extracted from Valve's files goes into a repository**: no VPKs, `*_c` files, decompiled sources, textures or captures.

## Exit codes

The global codes; each command's own help (Rust: `help <command>`, Python: `<verb> --help`) lists any additions, so read that list before acting on a code you don't know.

| Code | Meaning | What you do |
|---|---|---|
| 0 | The command's success condition was met — for `check`, proven here and not broken. Warnings may remain; never report those as "clean" | Report the condition as printed, with counts |
| 1 | Broken: a contract or rule failed | This is a result, not a crash. Report the findings; don't retry |
| 2 | Usage error: bad arguments, a missing file, a tool that is not there | Read the `magician:` line on stderr (with `--json`, the error document on stdout says the same) and fix your call |
| 3 | Refused on purpose: nothing changed | A decision, not a bug: report it, don't route around it |
| 4 | Re-prove: it loads, but must be proven in game on this build (`check`, `drift`, `patchday`); from `reprove`, at least one mod's pass needs a look; from `headless check`, part of it couldn't be judged. Owners no `mod.toml` claims exit 4 as *look/proofs-not-asked*, not as reprove candidates (loops, Patch day) | Report which mods need an in-game pass, or which passes to read |
| 5 | An update is available (`update --check` only) | Report it. Apply it only on the operator's standing instruction (below) |

`session` has its own full set (0–9, in `magician session --help`) and they collide with the global meanings: session **3** is the seat held by someone else, session **4** is install failed — never read those as re-prove. `reprove` uses the global codes plus 3 for the seat. `camera compare` can exit 4 when a film couldn't be read well enough to say.

`--json`, where a command offers it — most Rust verbs, plus `reprove` and `camera` among the Python tools; each tool's help says — prints one JSON document (with a `schema` string) and nothing else. `magician help --json` is the Rust commands as data; `docs/reference/commands.md`, "Driving it from a script", and the MCP server (`mcp/README.md`) own the scripting surface. Prefer `--json` to reading text. Progress lines and colour appear only on a terminal, never in what you read.

## The loops

Each is a short recipe here; the full versions, with what to read in the output, are in [references/loops.md](references/loops.md).

**Validate a mod** (the default reading of "check", "validate", "lint" a mod):
```
magician check <mod folder> --json       # the one verdict: lint + grade together, drift since its last proven build, its proofs, scene patches
magician lint <pak> [--deep]             # one pak's findings in full; --deep adds the deep families (`magician rules` owns the catalogue; lint --timings shows what the time went on)
magician grade <pak>... --mod <mod.toml> --json   # the grade record: label, description, identity, fair play, freshness, gate
```
`check` exits 0 (`ok`: proven on this build, not broken — warnings may remain), 4 (`re-prove`: loads, not proven on this build) or 1 (`broken`), and its `next` lines say what remains. It also surfaces what `headless check` last found for these bytes, when that has run. A proof answers a re-prove, never a break: a drift that broke since the build these bytes were proven on stays `broken` after a proof on this build (the check's JSON says whether these bytes were proven here), and only new bytes fix it. Under its lint line it counts the findings by rule: report those, and read `magician lint --deep` for the sites (`check` lints deep; a bare `lint` is light and lists less). On a first look at a mod nobody has proven, `re-prove` with no errors is the good answer: the files hold nothing that breaks it, and its `next` line says so before it offers the in-game pass.

**Patch day** (a new Deadlock build landed):
```
magician patchday --capture              # writes the new build's baseline and sidecars if missing, then checks every installed mod
magician patchday --verify-engine        # installed engine against the build's sidecar: a hotfix inside one build number re-proves every installed mod
magician drift <pak> --from <old build> [--to <new build>]   # the full list for any mod flagged
```
Per mod it prints `ok`, `RE-PROVE` or `BROKEN`, then a `verdict`; it exits 0 clear, 4 re-prove, 1 broken. `--capture` writes only to the reference folder, never the game. The brief table — every message, what it means, what to do — is in [references/loops.md](references/loops.md#patch-day); every message and its fix in full: [../../docs/PATCH-DAY.md](../../docs/PATCH-DAY.md).

**Re-prove in game** (the verdict was re-prove and the task includes in-game proof; rules 3 and 4 first):
```
magician reprove --plan                  # preflight: patch-day check, then what would run and what cannot; exit 1 if any mod cannot run; launches nothing
magician reprove [--full] [--solo] [--skip-vanilla] [--json]   # vanilla logs the build lacks, then each mod's pass, one report
magician reprove accept <pass folder>    # only after the contact sheets were looked at (rule 6)
```
Run `headless check` on each mod first (below): exit 1 stops here, seat-free. The plan's patch-day check must succeed before any game is planned. Vanilla logs, the quick/full choice, grouping and `--solo`: [references/loops.md](references/loops.md#in-game-proof). It holds the seat only while a game is up, puts back what it took out, and gives each mod `ready`, `look` or `failed` (exit 0, 4, 1). None of the three is proof: open the contact sheets and say what you saw, or say that you could not look. One mod by hand: `magician session qa --mod <folder> --out <dir>`.

**Is a finding true?** (a mod is BROKEN and someone asks whether it really is; rules 3 and 4 first):
```
magician session qa --mod <folder> --out <dir> --pak <pak> --as pak02_dir.vpk --restore [--force] witness   # the mod in, the stock probe, the pak out again
magician session qa --mod <folder> --out <vanilla dir> witness                                              # the same probe without the mod (a mod already installed for that hero: --vanilla --restore)
magician witness <pak> --log <dir>/console_witness.txt --vanilla <vanilla dir>/console_witness.txt
```
Each finding comes back confirmed (the game said it), contradicted, not reached (with what would reach it), a frame's (look at the frames it names) or a file fact, then the game's complaints no finding predicted; `witness` records the outcomes beside the build's baseline (`--pass NAME` labels the run) — a reference-folder write, list it. `--force` here is rule 2's exception made explicit by the task: it installs a pak lint refuses, only for that look; say that you used it. Some refusals no flag overrides. `magician rules <code>` shows one rule's record on this build.

**Before an in-game pass, without the game** (on Linux through Wine; takes no seat, launches no game, refuses while Steam updates the game):
```
magician headless check <mod folder> --json   # does it load, new console errors, and did any shot, reload, swing or cast move
magician headless run --script script.txt [--pak <pak>]...   # the game's server with no window; `@take` makes the run a take for `camera`
```
Exit 1 is a real difference from the game's own server: fix it before spending a pass. Exit 4 means nothing differed but the hitboxes could not be judged: report it as not fully judged, not clean. Exit 0 is never a proof, and says nothing about how the mod looks: materials, colours, particles, sounds and flicker are the client's. The full loop, and `headless up|send|status|down`: [references/loops.md](references/loops.md#headless-check-and-run).

**Build, release, install** (only when asked to ship or test in game; check the seat first, rule 3):
```
magician build <addon> <out/pakNN_dir.vpk>   # compile one addon and lint it, without grade or release
magician release <addon> --hero <hero>   # compile with the CSDK, one pak, lint, grade, release-report.txt
magician install <pak> --mod <owner>     # lints first; refuses lint errors (fair play only when enforced), a running game you don't hold, another mod's slot
magician uninstall --mod <owner>         # rolls back only what the ledger says that mod installed
```
Two owner mechanisms, often confused: install's owner is `--mod`, else the folder the pak sits in; patch day groups by slug-underscored plus `[mod] owners`. They differ — `install --status` shows the first, `check`'s stderr names the files it used. When `release` says its pak has less than the one it replaces, `magician diff <old> <new> --gone` names what was lost; the usual cause is a missing `--with` or a failed step: find it before anybody films the pak. With `sign = true` under `[mark]`, `release` exits 3 without `MAGICIAN_MARK_SECRET` (`sign = "public"` needs none). Standalone signing, profiles and the forensic read: `magician help sign`, `docs/reference/mark.md`. When someone wants to look at a mod in game, install it and tell them it is in; launch only if they asked you to: [references/loops.md](references/loops.md#install-a-pak-for-someone-to-look-at).

**Start a mod:** `magician new <hero> [--slug NAME] [--dir DIR] [--name NAME] [--author NAME]` writes a mod folder from the installed game's own data: a `mod.toml` with the hero's real model and skeleton, the addon folders with the ignore files that keep Valve-derived files out of git, a package folder, two starter scenarios. It copies no Valve file and never writes over a mod: into a folder that is there it writes only the files it lacks and names the rest. `magician init` writes only the `mod.toml`, for a pak or an addon that already exists: a pak is described where it lies, with its `mod.toml` beside it; with `--out` the paks are copied into the mod's folder first, each proven the same bytes, and a download's paks are taken out (with `--out`, else into a new folder named for the download). A mod made without Magician: [moving-to-magician](../moving-to-magician/SKILL.md). A mod already on Magician belongs here, not there.

**Staying current** (Magician touches the network only in `update`, `doctor --updates` and `publish`; nothing else checks):
```
magician update --check --json           # state current|behind|ahead|unknown, whether judgement would change; exit 0, 5 an update is available, 3 could not check
magician update --dry-run                # what applying would do, changing nothing
magician update                          # apply it
```
Checking is always fine to do and to report ("behind: 0.2.0 is out"; "could not check" is a note, not a failure). **Apply an update only when the operator's standing instruction says to**, never because a check said one exists: a grade is only worth something while the judge stays the same, and the update replaces the toolkit you are running. It refuses (exit 3, nothing changed) while a game session holds the seat, so never force past it. When an update would change judgement, grades and lint from before it were made by a different judge: after updating, re-run `magician check` (or `lint` and `grade`) on every mod you report on, and say that you did. Exit 1 means the update failed and was rolled back; report the `magician:` line.

**Materials** (someone wants a material's settings, wants one carried to another mod, or asks whether a compile kept what the source asked for):
```
magician material inspect <x.vmat | x.vmat_c | pak.vpk:path | valve:path> --json   # shader, features, params, each slot's format, mips and channel meanings
magician material diff <a> --against valve [--mode authored|layout|pixels]   # a material beside Valve's at its path; exit 1 when they differ in that mode
magician material export <material> --out setup.preset --images source/reference/x  # the setup, and its images as .png (git-ignored)
magician material apply setup.preset --to <content>/materials/<x>/new.vmat --images source/reference/x   # the setup and images for a new material
magician material verify <addon>                                                   # after a build: every compiled material against its source, down to the packed channels' pixels
```
`export --images` writes only into a new or empty folder and `apply` never overwrites: both refuse with exit 3 rather than clobber; `--force` is the stated exception, for files the user owns. `material verify` (not the mark `verify` above) exits 1 when a compiled material does not hold what its source asked for, and `magician expr` proves a material expression's range and cost when verify or a shader question points at one. For a name no Valve material of the shader sets (M150), `magician rules M150` says the in-game consequence; fix it in whatever generates the `.vmat`, never by hand in a compiled file. A preset from a compiled file guesses its inputs from the images it was compiled from and says so on each line; say that when you hand one over. `magician csdk` says which kit compiles here and what it cannot do; read it before blaming the mod for a compile that a kit gap explains.

**Film a take, and know that it shows what it is of** (`check` and `find` need no seat; the rest is rules 3 and 4):
```
magician camera check <shots.txt> --take <take.dem> --fix better.txt   # exit 1: a shot won't show its subject; who is in the way, when, and a line to film instead
magician camera views <pass>/*/views.json --actor <Hero> --map <map>   # stills of a pass that don't show the hero, or what `@show` said; `session` runs it
magician camera find "<what to see>" --take <take.dem> --beat <beat>   # all, upper, face, a word of a material (hat|crown), a [regions] name of mod.toml
magician camera cover changed --take <take.dem> --beat <beat> --mod <mod>   # the fewest stills that show everything the mod drew otherwise
magician camera live "<what to see>" --take <take.dem> --beat <beat>   # a camera that follows the hero as the take plays
magician camera seen <shots.txt> <film folder> --take <take.dem>       # re-read what a film showed, without a session (session film already runs this)
magician camera find face --take <run folder> --beat <mark>            # no recording? a `headless run` with `@take` in its script is a take, every pose the real one
magician camera home <plan> --actor <Hero> --map <map> --fix better.stage   # exit 1: a better place near where the plan starts, with room for its moves
magician session film --out <dir> shots.txt                            # films every shot from where it can be seen (film/shots.txt; --as-typed for typed cameras), half speed unless scale=1, retakes bad shots in-session, then reads the films back
```
Don't work out cameras by hand. A shot line needs only what it is of (`dash beat=dash dur=4 see=upper from=front`), and a plan that starts with `home near X Y Z PITCH YAW` is played from the best place near there. `find`, `cover` and `live` also take `--tick N` in place of `--beat`; `home --pictures DIR` previews candidate spots as stills before any game, and `compare --pictures DIR` writes the side-by-sides that prove a change — `magician camera --help` owns the full forms. `session film` retakes a bad shot in-session (`--retakes N`, default 3; 0 for none), trying a mirror side where that is the flaw, and prints a `keep …` / `review … against original` verdict per shot: read `film/seen.txt` for what is still wrong and `film/again.txt` for the retakes as filmed. "should show" is a forecast worked out from the take; "showed" is counted only on a matte film (`seen --matte`); `good` means none of the things it looks for were found: look at the sheets all the same (rule 6). To see what a change to the mod did, film the same take before it (twice) and after it, the later ones from the first one's `film/shots.txt` with `--as-typed`: `magician camera compare <before>/film/shots.txt <before>/film <after>/film --again <before2>/film --take <take.dem>`, exit 0 the same, 1 different, 4 can't say. [../../docs/reference/camera.md](../../docs/reference/camera.md).

**What a mod changed** (a player asks why their mod was called unfair, or an author what a file really does):
```
magician changes <pak.vpk> --json                     # every effect, sound, event file, particle snapshot, clip and data file it replaces, against Valve's
magician changes <pak.vpk>:<path> --verbose           # one of them, every value that differs, with both
```
For an effect the record says what a player reads from each side, and why the fair-play rule spoke. Quote that before the list of values.

**Hero-page scenes:** `magician scene make | check | compose | install`. `check` is read-only and tells you whether the player's stock map still matches a patch after an update. `magician scene --help` owns the flags (`--out`, `--mod`, the seat flags install takes).

**Publishing:** the sequence lives in [references/loops.md](references/loops.md#release-bundles) — `bundle --zip` (in a `choice` release, one zip per alternative; `--target divine` refuses more than one), then `publish nexus --dry-run`, shown, then publish only on the operator's instruction for that release. Bundle and source publish nothing; `publish` does, and refuses with 3 when the release gate blocks (`--ignore-gate` is the operator's deliberate override, never yours). Nexus asks authors to declare generative-AI use on the page itself; that setting is the author's, never the tool's or yours.

**Inspecting:** `doctor`, `paths`, `install --status`, `ls`, `diff`, `refs`, `scan`, `dump`, `kv`, `textures`, `mesh`, `cloth`, `rules [<code>]`, `rubric`, `policy`, `csdk`, `heroes`, `project`, `footprint`, `changes`, `material inspect|diff` and `expr` only read. Some write or render instead: `inspect` shows a material or mesh of the effective hero (stock, or with a mod over it), `rehearse` renders parts that way into `--out`, and `pack` writes a deterministic, linted pak (`--only` cuts a smaller mod from sources) while `unpack` extracts one. `specimens --mod RELEASE --out DIR` writes labelled broken mods to try your own tools on — a few can crash the game: read a case's `hazard` before installing one. `sight` is the machinery under `camera`: drive `camera`, not `sight`. `baseline`, `index` and `corpus` maintain the reference sidecars the checks above read (`patchday --capture` writes the baseline); `cache stats|clear`, or `--no-cache` on any command, is the escape hatch when findings look stale. `grade` needs the game, or a recorded lint run / baseline to judge against instead.

## Reporting

Lead with the verdict, then the evidence, then what needs a person. Keep it to what the reader can act on:

```
Deadlock build <new> (was <old>), data only. 3 mods checked.
- example-skin: RE-PROVE. Loads; some of the hero's clips and his anim graph changed since <old>. Pass run: ready, no warnings over vanilla; sheets read, cloth follows the new clips. Proof recorded. Grade: Costume (look, effects, sound) · ranked-safe.
- broken-skin: BROKEN. Valve removed a file the mod points at; many mod files point at it. Still installed: the rig needs rebuilding by the author.
- another-skin: ok.
Wrote: baseline and sidecars for <new>, two passes under work/passes (reference folder); example-skin proofs.tsv and mod.toml (uncommitted).
```

Always say: the build number; each mod's patch-day label and grade label (quoted as printed, marker included); the release-gate blockers if a release was asked about; error counts with rule codes (`M062`, not "a model problem" — `magician rules <code>` gives the consequence to quote with the count); what you saw in the frames, or that nobody looked; every write you made (a baseline captured, a pak installed or removed, a proof recorded, files created) and every refusal you hit; what you did not do and why. Quote Magician's own words for findings rather than paraphrasing them. When a command exits 1, 2 or 3, give its `magician:` line verbatim.

## Where things are

To explain a finding, read the rule (`magician rules <code>`); changing Magician itself routes through [references/repo-map.md](references/repo-map.md) (DEVELOPMENT first, CONTRIBUTING for submission). Every patch-day message is in `docs/PATCH-DAY.md`; the command reference is `docs/reference/commands.md`; game and compiler facts are in `docs/reference/engine.md`, with `camera.md`, `headless.md` and `mark.md` beside it. The rest of the repository, and the `mod.toml` format: [references/repo-map.md](references/repo-map.md).
