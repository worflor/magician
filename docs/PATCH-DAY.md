# Patch day

Valve shipped a new Deadlock build, and every installed mod has to be checked against it. The game build is the era: a build is a baseline (`<build>/baseline.tsv`, every path and CRC of `pak01_dir.vpk`) plus a rig sidecar (`<build>/rig.tsv`, every skeleton's bones and every AnimGraph's control parameters) and an engine sidecar (`<build>/engine.tsv`, size and sha256 of every executable and library under `bin/win64` and `citadel/bin/win64`, every `shaders_*_dir.vpk`, and `gameinfo.gi` as shipped) and a class sidecar (`<build>/classes.tsv`, every class the game's libraries describe, with its size, bases and fields), all in the reference folder. Drift is what changed under a mod's paks between two eras.

The worked example throughout is Maid Lash (ledger owner `maid_lash`), with its hero-page scene, and a second mod, `example-skin` (`example_skin`, with a voice pak `example_voice`). Swap in your own mods; nothing below depends on those names.

Everything is offline except the in-game re-prove. `M` is `magician` (in a checkout, `target/release/magician`, `.exe` on Windows); `magician paths` says which game and reference folder it will use (`--reference DIR` or `MAGICIAN_REFERENCE` points any command elsewhere). `patchday` checks the mods `--mod <mod.toml>` names, else every mod under the mods folder (`MAGICIAN_MODS`, or `mods =` in the config file), else the mods of the nearest folder, from the working one upward, that has any one or two levels below it. So it finds a folder of mods from inside any of them, and an always-on machine names the folder once. For one mod in depth, `magician check <its folder>` adds its lint, grade and scene patches to its drift, as one verdict with the same exit codes.

The steps are written for a person or an agent working through them; "Unattended" maps them onto a scheduled job, and "Drills" at the end records what real patches and synthetic breakage showed.

## Unattended

What a script on an always-on machine can do without anyone, and where it has to hand over:

| Step | Command | Decide on |
|---|---|---|
| Notice the update | Steam (the client or SteamCMD) downloads it; the host's scheduler watches `ClientVersion` in `game/citadel/steam.inf` | Magician does not watch Steam |
| Check | `M patchday --capture` (add `--json` for one document) | exit 0: clear, stop here. Exit 4: everything loads, the mods in `loads, but re-prove in game: <mods>` (`verdict.reprove` in JSON) need an in-game pass. Exit 1: something is BROKEN, read the lines above `verdict`. Exit 2: could not run (stderr) |
| Contain | `M uninstall --mod <owner>` for each broken mod | players are not left with a broken hero while it waits for a fix |
| Detail | `M drift <pak> --from <old>` | the full lists, for whoever fixes it |
| Re-prove | `M reprove` (`--json` for one document), on a machine with a display for the game ([which](reference/setup.md#platforms)) | exit 0: every pass ran and adds no warning over vanilla. Exit 4: a pass has warnings to read. Exit 1: a pass failed. In every case the contact sheets still have to be looked at |
| Hand over | wake an agent or send a message with the per-mod lines and the report | a fix needs judgement, and a proof needs the sheets looked at: by a person, or an agent that can read images, who then runs `M reprove accept <pass>` |

`M patchday --json` prints the whole check as one document (`magician.patchday/1`): the baseline and rig state, the install state and ledger, per mod its state (`ok`, `re-prove`, `broken`), the build it was compared from and every pak's drift, the manifests, and the verdict. The text keeps one `<owner>: ok | RE-PROVE | BROKEN` line per mod and the `verdict` block. The fix and the look are the steps below, done by a person or an agent; the game needs a display: on Windows a logged-in session with the game in front, on Linux an X display, which can be a private one.

## The commands, in order

```
0.  python -I ingame/launch.py --update     only when Steam has the update waiting: brings it in now, then `M install`
1.  M install --status                      what is installed, is the addons path still in gameinfo.gi
2.  M patchday --capture                    THE entry point (below). Captures the new build's baseline + rig, then checks everything
3.  M patchday --from <build>               re-run with every mod compared from one older era (default: each mod's last proven build)
4.  M drift <pak> --from <old>              full lists for any pak patchday flagged (paks are in game/citadel/addons/)
5.  fix, rebuild, M release ...             only for BROKEN (next section); a clean patch skips this
6.  M reprove                               re-prove in game: every mod that needs it, one report (below). LOOK at the sheets
7.  M reprove accept <pass folder>          record a proof of the bytes it filmed on this build, per mod, then commit its
                                            proofs.tsv and mod.toml
```

`M patchday --capture` does, in order:

1. **Baseline** for the installed build (`ClientVersion` in `game/citadel/steam.inf`). Missing: written (`--capture`) or refused with the command to run. Present: compared with the live game, and a mismatch is reported as STALE (same build number, different bytes, so a hotfix). It never overwrites an existing baseline. With `--capture` it also writes a missing `rig.tsv`, `engine.tsv` and `classes.tsv` beside it; without, it only says a sidecar is missing. The engine sidecar hashes about 640 MB (a few seconds); the citadel `gameinfo.gi` is taken from this build's stock backup, or as it is when no install has edited it, and is recorded as not known otherwise. About 1 s for the baseline, a few seconds for the rig (107 skeletons, 1,972 graphs on 6864).
2. **Install state**: the `Game citadel/addons` line in `gameinfo.gi`, the per-build backup, and every ledger row against the file on disk (missing file, or a crc that is not ours). Then the paks that something else put there (`install.others` in `--json`): every one the game loads, from `addons/` and from any folder in it that `gameinfo.gi` mounts, which is where a mod manager keeps a profile. They are checked for drift like the rest, under their file's name and the heroes they change, from the newest older baseline. One whose originals changed is listed to be looked at in game (`verdict.look`, exit 4).
3. **Engine**, per era a mod is compared from (and the build before the installed one): `engine <from> -> <to>: data only` when every executable, library and shader archive is the same, or `engine too: n file(s) ...` naming them (`engine` in `--json`: `changed`, `added`, `removed`, `state` `data-only` / `engine-too` / `unknown`). It never changes a verdict: a mod still needs its re-prove. It says how hard to look: an update that replaced only the game's code (`client.dll`, `server.dll`, sometimes `engine2.dll`; most updates, 6868 to 6895 all of them) leaves the short check enough when nothing under the mod moved; one that replaced what draws, animates or loads a skin (the shader archives, `materialsystem2`, `rendersystem*`, `vfx_*`, `scenesystem`, `meshsystem`, `animationsystem`, `particles`, `resourcesystem`, `worldrenderer`; 6897, 6899 and 6909) gets the whole pass, the shaders and the effects most of all. `reprove` decides this per mod (below). An era captured before engine sidecars existed reads `no engine record for build N`, never a guess. **Classes**, for the same eras: `classes <from> -> <to>: 3 new, 1 gone, 5 with other fields, 40 only laid out anew`, and the names (`classes` in `--json`: `added`, `removed`, `changed` with `gained` and `lost`, `moved`). Particle operators, ability data, animation nodes and entities are all classes, and the keys of a compiled file are their fields. A field that went is one that files may still set and nothing reads; a new one is something a mod can now use. They are read from the DLLs themselves with nothing started. The same record says whether the fields the headless checks read are still there, and names the ones that aren't (`headless_unread`). **Drift** of every ledger pak (skin pak, pose pak, voice pak, hero-page scenes) from the last build a proof holds its mod's installed bytes on (the mod's `proofs.tsv`) to the installed one, grouped by mod, with the model-contract check (bones, attachments, hitboxes against Valve's current models). The ledger owner is matched to a `mod.toml` by its slug (`maid-lash` installs as `maid_lash`) or `[mod] owners = [...]` (a voice pak or a showcase scene installed under its own name); an owner no manifest claims is compared from the newest older baseline, and says so.
4. **Mods**: each mod's `mod.toml`: do its `[target]` model and skeleton still exist in the new build, and `its installed bytes proven on N of M builds`, with any build `[proven] builds` lists that no proof binds to these bytes said as `claimed for other bytes or never recorded`, and the file that differs from the proof of the installed build when one does. When the mod names its hero (`[mod] hero`) and the hero data was edited since the build the mod is compared from, a line says whether any name in the hero's block moved (the hero data is kept as text per build under `<build>/decompiled/scripts/heroes.vdata`; `--capture` writes it).
5. A **verdict**: `clear` (exit 0), `loads, but re-prove in game: <mods>` (exit 4), or `BROKEN: n problem(s)` (exit 1). Installed owners no `mod.toml` found claims are listed as `proofs not asked: <owners>` (`verdict.unclaimed`): their paks were drift-checked, but nobody asked whether they are proven, so `clear` then says only that every mod whose `mod.toml` was found is proven.

A mod whose installed bytes are proven on the installed build reads `ok (proven on 6864)`: there is nothing to re-film for it. When a proof holds the same bytes on an earlier build too, it is still compared from the last of those (`ok (proven on 6865; compared from 6864, proven before it)`, `proven_here` in `--json`): what changed since is answered by the proof, but a break is not, and the mod reads BROKEN until new bytes fix it. Proven means a recorded proof of that build holds the sha256 of every file installed for the mod; a pak rebuilt since is unproven, whatever `[proven] builds` lists. A mod whose last proven build has no baseline on record, or whose bytes no proof holds, is compared from the newest older one, and the line says so.

The whole check takes 2 to 15 s for two skins of about 110 MB each, depending on whether the disk cache is warm. Run it before launching anything.

Also useful: `M lint <pak>` (uses the cached baseline of the installed build; without one it reads the live game), `M refs <vpk> <path>`, `M grade`, `M verify` (the maker's mark, build-independent, so it never needs re-proving on a patch).

## What each failure means, and the fix

`patchday` prints the first eight problems per pak; `M drift <pak> --from <old>` prints 25 of each kind.

| Message | Meaning | Fix |
|---|---|---|
| `MISSING ...baseline.tsv` | No baseline for the installed build | `M patchday --capture` |
| `STALE: n file(s) differ ...` | Baseline has the right build number but not the game's bytes (a hotfix without a number bump, or a partial update) | Let Steam finish, verify files, and re-run. If it persists, capture to a new folder (`M baseline --out FILE`) and diff by hand. The check never overwrites a baseline |
| `addons search path MISSING` | The update (or Steam "verify files") reset `gameinfo.gi`. The paks are still in `addons/` but the game no longer mounts them: the skins silently vanish | `M install <any one of our paks>`: it re-applies the path (idempotent) and backs up the new stock file. For mods a mod manager installed, start the game from the manager once. Re-run `patchday` |
| `<pak> is now <other pak> (the same bytes; renamed by another tool ...)` | A mod manager renumbered `addons`. Not a problem: the pak is checked under its new name | Nothing; the next install or uninstall writes the new name into the ledger |
| `<pak>: missing from addons` / `crc ... something else replaced our file` | Ledger row without its file (and no other pak holds its bytes), or a file that is not the one we installed (a mod manager, a verify pass) | Reinstall that pak from its release copy (`release` writes it to `<reference>/work/release/<addon>/` unless `--out` says otherwise); if another tool owns the slot, install ours under a free one with `--as` |
| `replaced files whose Valve original changed: n` (RE-PROVE) | Valve changed an original our pak replaces (here: clips). Our copy still loads and still wins, but it may lack a new bone, a fix or a retime the original got | In-game re-prove (step 6). If the clip set is the animation Valve is iterating on, expect to re-derive it |
| `game files the mod uses that changed` (RE-PROVE) | A stock file our files reference (a skeleton, graph, model, material, sound, any type) has a new CRC or size. Each is listed with the mod files that reference it (`dependency_consumers` in `--json`) | Check the two lines below it: `skeleton bones absent on the new build` and `anim graph parameters absent on the new build`. With neither, re-prove in game only |
| `skeleton bones absent on the new build` (RE-PROVE) | `bone 'a' absent in the new skeleton; consumer impact unverified`: a bone the old skeleton had is not in the new one. Drift does not know whether our clips and weights use it, or whether Valve renamed it, so it does not call the mod broken | Re-prove in game. `M lint --deep` on the installed build says whether something the mod ships still names it (M062); if so, rebuild the mod's rig against the new skeleton, keeping Valve's bone names ([reference/engine.md](reference/engine.md), Rig). The bone list differences come from `rig.tsv`; `M dump <pak01_dir.vpk> models/.../x.vnmskel_c` shows the full new list |
| `anim graph parameters absent on the new build` (RE-PROVE) | `control parameter 'p' absent in the new graph; consumer impact unverified`. Not fatal to our files, but whatever drives it (an event, a clip selector) may go quiet | Look at the graph (`M dump <pak01_dir.vpk> animgraphs/animgraph2/hero/hero.vnmgraph+<hero>.vnmgraph_c`); re-prove the affected motion in game |
| `material inputs the shader no longer reads` (BROKEN; in `patchday`, `material input the shader no longer reads (only new bytes fix it): ...`) | `g_vSolidOutlineTint (pbr.vfx): set by 643 of Valve's materials on 6899 and by none on 6909, which set g_vSolidOutlineTint1 instead`: the update renamed or dropped an input of the shader, Valve recompiled its own materials, and ours still set the old name. The game loads the material and quietly uses the shader's default for that input. Needs both builds' `material_params.tsv` (`patchday --capture` keeps it) | Set the new name in whatever writes the mod's `.vmat` (keep the old one too if the mod must also run on the older build), rebuild, install, re-prove. A proof on the new build does not answer it: the pass films the default and reads fine, which is how four skins read `ok` in `check` and `patchday` on 6909 while their outlines had gone to a near-black line ([reference/engine.md](reference/engine.md), Materials) |
| `replaced files Valve removed` (BROKEN) | Our file replaces a path that no longer exists: it does nothing now, and the hero's new path is unreplaced | Find the new path (`M ls <pak01_dir.vpk> <prefix>`; `M footprint <hero>`), move the file to the new path, rebuild |
| `X is gone; n mod files point at it` (BROKEN) | A game file our files reference was removed or moved (grouped by target). Missing skeleton or material: error model, T-pose, pink | Same as above: find the new path, repoint the references (rebuild from source) |
| `contract breach(es)` (BROKEN) | Valve changed the model a replaced `.vmdl_c` stands in for between the two builds, and against the new one it lost a bone something still names, lost one of its attachments, or moved one off the body or in the hero's own frame (lint M062 shows the same; lint's warnings are not breaks, and a hitbox change is fair play, never a break). When Valve's model is the same bytes on both builds the mod's own contract errors are not drift's: they are counted as `N more are the mod's own` (`contract_own` in `--json`) and lint reports them | Rebuild the model against the new Valve model; do not weaken the rule |
| `model contract ... not checked` | `--to` is not the installed build: Valve's models are not available | Informational; only on synthetic or historical checks |
| `target model ...: not in build N` | `mod.toml [target]` names a model or skeleton Valve moved | Same as "Valve removed" |
| `magician scene check <patch>` exits 1 (and `scene compose` / `install` refuse, exit 3): "A game update changed Valve's map" | A Valve file a hero-page scene patch keeps or replaces changed in the update, so the composer refuses (by design) | Rebuild that mod's showcase scene against the new map, run `magician scene make <scene.vpk> --out <patch dir>`, re-prove the hero page in game, rebuild the bundle |
| `hero data: <hero> was edited since N; none of the n names a skin leans on moved` | Valve edited the hero's block in `heroes.vdata` (numbers, a table), and every file, ability, sound event and particle it names is the same | Nothing beyond the re-prove. A balance patch reads like this |
| `hero data: <hero> since N: n name(s) gone, n new`, with `-` and `+` lines | The hero's block names something else now: a moved model, a renamed ability or sound event, a new particle | `M footprint <hero>` for the full picture; a `-` line the mod replaces is a file that no longer does anything. Compare with `mod.toml` targets and the kit docs |
| `hero data: none on record for build N` | The older build's hero data was never kept, so there is no "before" | Compare by hand with `M footprint <hero>`. `patchday --capture` keeps it from then on |
| `<file> (<owner>): crc X is not the bytes proven on N` (RE-PROVE) | That file was rebuilt or replaced since the proof: the combination now installed was never seen in game | The in-game pass on the installed bytes, then `M prove --evidence <pass>` |
| `N (claimed for other bytes or never recorded)` | `[proven] builds` lists N, and no proof binds N to the bytes installed: a pak proven before a rebuild, or a build recorded before proofs were kept | Nothing to fix; it counts for nothing. Record a proof of the bytes that were really seen on N, if the evidence exists: `M prove <mod.toml> --build N --date D --evidence <that pass> [--pak <release copy>]` |
| `prove` (or `reprove accept`) exits 3: "these bytes were proven on N, and their contract broke between N and M" | The bytes' drift from the last build they were proven on is broken (an original removed, a reference gone, a contract lost). A look in game answers a re-prove, never a break, so no proof is recorded | New bytes: rebuild against the new build, install, run the pass, prove those. `check` reads BROKEN for the old bytes even where a proof of them on M exists |
| `proofs.tsv: line N: ...` / `proof X of build N has lost a row` | A hand merge left a line that does not read, or dropped a row of a proof | Fix the line by hand (rows stand alone: keep both sides of a conflict). `prove` refuses to rewrite the file until it reads |

Exit code 1 means at least one BROKEN line. RE-PROVE is exit 4: the mod loads, and the proof is in game. Exit 0 is clear.

When something is BROKEN, uninstall that mod while you fix it (next section) so players are not left with a broken hero. If other pipelines share the machine, check `python -I ingame/gamelock.py status` first.

## Re-proving in game, quickly

One command plays every mod that needs it and writes one report:

```
M reprove --plan       # what would run, and what cannot; launches nothing
M reprove              # the mods `patchday` says to re-prove (or --mod <folder> for each one you name)
```

It runs the patch-day check itself first (`patchday --capture --json`, so a build seen for the first time gets its baseline, and nothing is launched while something is BROKEN). Then, holding the game seat only while a game is up:

1. the vanilla logs the build lacks, one for each hero and map, all in one game: every mod of that hero and map out, only the scenarios the build's baseline was not yet played with, nothing filmed (a baseline is a log), each log added to `vanilla_<build>_<hero>_<map>.log` with the scenarios it covers listed beside it (`.scenarios`), the paks put back exactly (`install --status` is compared with before; a pass that cannot put them back stops the whole run);
2. the mods' passes, in as few games as the heroes allow: mods for different heroes whose paks are installed share one game (`session group`: the hero is swapped in the sandbox, after the last pass's bots, slow motion and camera are put back), each into its own `<reference>/work/passes/<slug>/<build>-<date>-<time>/` with contact sheets, crash dumps, `index.md` and its own part of console.log. Install any missing or mismatched paks first, or use `magician session qa --pak` to film them in a temporary install. `--solo` gives each runnable mod its own game;
3. each pass's console warnings against its hero's vanilla log (`logdiff.py`).

`M reprove --plan` prints each mod's check and the games before any is launched. It exits 1 if any requested mod cannot run. Add `--json` to read the failures and scheduled games as data. The patch-day check also runs with `--mod` and `--full`.

**The short check.** A mod whose `mod.toml` has an `[ingame] quick` list (the angles and a motion clip) runs that list instead of its whole pass when the update touched nothing under it:

- `patchday` reads its installed bytes as proven on an earlier build;
- every one of its paks is `ok` since that proof (no original it replaces, stock file it leans on, rig or graph parameter changed; nothing broken), and nothing it replaces is gone;
- the hero's data kept every name a skin leans on;
- the engine kept what draws, animates or loads a skin (above: an update to the game's code alone keeps it).

Anything else, a mod with no `quick` list, or no answer from `patchday`, is the whole pass. The short check is filmed in game, read against vanilla and looked at like any pass, and `accept` records it the same way (its `index.md` and `ACCEPTED` note say it was the short check). `M reprove --full` gives every mod the whole pass. The report says which each mod got and why.

The report (`reprove-<build>-<date>-<time>.md`, and `.json`, schema `magician.reprove/1`, in the passes folder) gives each mod a state:

| State | Means | Exit code |
|---|---|---|
| `ready` | every scenario ran and the mod adds no warning over vanilla on this build | 0 when every mod is |
| `look` | it ran, and it adds warnings or they could not be compared; the report lists them | 4 |
| `failed` | a scenario failed (a frozen hero is code 8), the game crashed, the session could not run, or the mod has no `[ingame] pass` | 1 |

None of the three proves a mod. The pictures are not judged (below), so someone looks at the contact sheets: a person, or an agent that can read images. Patch day changes animation clips and graphs first, so look at motion first: cloth following the new clips with no snap, no T-pose or error model, ability poses that still read. Compile-clean is not proof, and neither is `ready`.

Then record it:

```
M reprove accept <pass folder>
```

`accept` refuses a vanilla pass, a pass with a failed scenario, and a pass filmed on another build. Otherwise it runs `magician prove <mod.toml> --evidence <pass folder>` for the pass's mod, which records the proof against the bytes the pass filmed (kept in its `filmed.tsv` as the session ended, so the paks may be out again), and leaves an `ACCEPTED` note in the folder. A pass that kept none, from an older Magician or a session that never reached its `down`, is refused unless its paks are the ones installed now. Commit the mod's `mod.toml` and `proofs.tsv` afterwards.

Build 6913, six mods: one vanilla game for four heroes (13 minutes, nothing filmed), one game for the four mods whose paks were installed (21 minutes), then Maid Lash and the Ghost Gauntlet alone, each with its pak installed first (7 and 4 minutes): 44 minutes of game time where 6909 took twelve games and over three hours. The pieces can be run by hand: `M session qa --mod <mod folder> --out <dir> [--vanilla --restore]`, `python -I ingame/logdiff.py --build N --scene <hero>_<map> --mod <console log>`. `M reprove` is `ingame/reprove.py` and `M session` is `ingame/mod_session.py`; [ingame/README.md](../ingame/README.md) describes both. A scenario is looked up in the mod's own folders first, then in `ingame/scenarios` (the stock-hero examples `enter_haze.txt`, `angles.txt`, `motion.txt`).

What a pass does not cover: the hero-page scene is a map archive, re-proved by hovering the hero in the menu (the first hover can draw nothing for about 8 s; give it one warm-up hover). When drift touched geometry, a rig or hero data, run every scenario the mod keeps, not only its pass list (`reprove` already gives such a mod its whole pass, never the short check).

### Why stills are not compared

Comparing a pass's stills with the last accepted pass's was built, measured on build 6866 and taken out. Each 1920x1080 still was cut into a 32 by 18 grid and a cell counted as changed when it differed by more than 12 grey levels. Two passes of the same pak, minutes apart, differed in 3 to 13% of the cells of the same still. The skin against vanilla Lash, the largest change a pass can show, differed in 3 to 17%. Comparing each cell's average colour instead narrowed the first and not enough: cells over 30 levels apart were 0 to 2.1% between identical passes and 1.9 to 8.5% between skin and vanilla.

The scenarios fix the camera and the hero's place; they do not fix the moment. The idle sway moves every high-contrast edge of the hero by a few pixels, and the neon signs, the sky and the embers never hold still. No threshold separates that from a real change, and a comparison that passes a broken material would be worse than none. It would take scenarios that freeze the hero at a known frame of a known clip to make stills comparable; until then the look is a person's or an agent's.

Films of a recorded take can be compared: a take plays back the same moment every time. `magician camera compare` does ([reference/camera.md](reference/camera.md), "Two films of one take"). It needs one side filmed twice to tell a change from the game's own sparks, and it says what differs, not whether that is right.

## Rolling back

Rollback is removing our paks. Nothing else in the game folder is ours.

```
M install --status                    what the ledger holds
M uninstall --mod maid_lash           one mod (and its scene: --mod lash_showcase)
M uninstall --mod example_skin        owners are whatever --mod named at install; `install --status` lists them
M uninstall --all                     everything in the ledger
M uninstall pak10_dir.vpk             a single file
```

Only ledger files are removed; a pak someone else put in `addons/` stays. The commands refuse while `deadlock.exe` runs unless you hold the game lock (`--ignore-game` overrides; do not).

`gameinfo.gi` is left as it is: with no paks the `Game citadel/addons` mount points at an empty folder and costs nothing. To restore the stock file anyway: `game/citadel/gameinfo.gi.magician-backup-<build>` is the stock `gameinfo.gi` of that build, taken once, before our first edit, so it contains no addons line. Copy it over `gameinfo.gi` **only the one for the build that is installed now** (`steam.inf` `ClientVersion`). Never restore an older build's backup: Valve edits this file between builds (the 6861 and 6864 backups differ in `sv_minrate` and the net `min` rate). Steam "verify files" does the same restore for free. After a restore, reinstall means re-running `M install`, which re-applies the line.

## When the game updates mid-session

What the toolkit guarantees (tested in `install.rs`, scratch copies only):

- **A running game blocks install and uninstall.** They refuse while the game whose folder they would change is running, unless the caller holds the game lock (`MAGICIAN_GAME_HOLDER` or `--holder` equal to the lock's holder). Otherwise the message names the holder, or says someone is playing. `--ignore-game` overrides it. So a patch cannot be answered by swapping paks under a game someone is capturing.
- **The build is read from `steam.inf` on every command.** An install after the update lints against the new build (its cached baseline, or the live game if no baseline was captured yet) and takes its own backup. Lint at install time catches Valve removing a file we replace (M041), but only if you pass `--built-against <old baseline>`; `patchday` is the check that always compares eras.
- **`gameinfo.gi` is repaired by the next install, not by itself.** The update replaces it with the new stock file and drops our line; the paks stay in `addons/`. `install --status` and `patchday` say `MISSING (Steam reset gameinfo.gi?)`. The next `install` re-applies the line (idempotent) and writes `gameinfo.gi.magician-backup-<new build>` from the new stock file. The old build's backup stays.
- **Backups are always stock.** One backup per build, written only when the path is missing, so a backup never contains our line.

What Steam does: it does not replace files under a running game and applies the update after it quits (possibly with "update required" on next launch). A game running during the update keeps the old build's bytes in memory; its `steam.inf` on disk may already say the new build, so the harness's build number can disagree with the running game until a restart. After any update: `python -I ingame/stop_game.py`, run `patchday`, then launch. Steam can also apply an update at the moment a session launches the game, and the session then plays the new build: a pass records the build it ran on, and `reprove accept` refuses one from a build that is not the installed one.

The harness has one more guard: `launch.py` refuses (exit 4) to adopt a game it did not start, because it may carry other paks; run `stop_game.py`, check `install --status`, launch again.

## Drills

What real patches and deliberate breakage showed. History, kept because each line is why something above is the way it is.

**6861 to 6864, a content patch.** Two skins, six installed files. Both skins loaded; one flagged 45 changed original clips and one changed graph (`hero.vnmgraph+lash`), the other 23 clips and one graph. Scene, pose and voice paks: no drift. No bone or parameter detail came out of it, because build 6861 has no rig sidecar: a sidecar exists only for a build that was captured while it was installed.

**6865 to 6866 and 6866 to 6868, two small patches in one day.** The first changed seven files of the game's data, none under a skin, and replaced the engine's libraries; neither moved anything a skin replaces. Valve took a table of item weights out of every hero's block in `heroes.vdata`: half of each block went and no name a skin leans on moved, which is why `patchday` compares names and not text. The second update arrived while the first was being re-proved, applied by Steam at a session's launch. `reprove` ran the whole of it unattended: two skins, a vanilla and a modded pass each, about 50 minutes, every pak back in place by checksum. One session stopped because a Windows flyout held the foreground when the driver went to type; it handed the seat back and restored the install, which is why the driver keeps asking for the foreground for some seconds before it gives up.

**Synthetic breakage** (altered baselines under a scratch reference folder, the real files untouched):

| Altered build | Result |
|---|---|
| CRCs changed on one Lash clip, one clip of a second skin, `heroes.vdata` | RE-PROVE each, exit 4 |
| A clip removed | `replaced files Valve removed: 1`, BROKEN, exit 1 (lint M041 says the same: "existed in 6864, gone in 6865") |
| `lash.vnmskel` removed | `lash.vnmskel_c is gone; 95 mod files point at it`, BROKEN |
| Bone `spine_1` renamed in Lash's skeleton; `hand_L`, `hand_R` dropped from a second hero's; `crouch_fraction` dropped from both graphs | Each bone and parameter listed as absent, impact unverified; RE-PROVE, exit 4. Until 0.6.0 this read BROKEN with a guessed rename (`bone 'spine_1' is now 'spine_1_renamed'`); a missing name alone doesn't show the mod broke, and M062 on the installed build is what says whether something the mod ships still names the bone |
| Both skins' `.vmdl_c` removed | `replaced files Valve removed` per skin, BROKEN |

What a drill has to know:

- **Point a drill at a scratch reference folder.** Every command takes `--reference <scratch>`. A lint run against a fake baseline without it writes `particle_classes.tsv` into the real reference folder under the fake build number; remove a stray `<reference>/<fake build>` folder if you ever see one.
- **Not checkable offline:** an AnimGraph parameter a mod's clips are wired to through events (a skin's paks carry no graph), and what a changed clip does to the cloth. Those are what the in-game pass is for.

## Time

The check is seconds. The game is the cost, and it is mostly launches and typing: a launch is 25 s on a warm disk cache and up to 4.5 minutes cold, its stop about a minute, and a console command used to cost 1.5 to 6 s of typing (half a second since 2026-12-16). On 6913 a pass of four scenarios was under 7 minutes with its launch, and six mods with their vanilla logs were 44 minutes in four games (above). Reading the sheets and `accept` is 5 to 10 minutes a skin. A rebuild after a bone rename or a moved path adds the mod's `release` and a full pass: hours, and the creative work is the cost, not the toolkit.
