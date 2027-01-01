# Magician loops in full

Load the section you need. `magician` is `target/release/magician` in a checkout (`magician.exe` on Windows). Run a mod's commands from its folder, and `patchday` and `reprove` from the folder that holds the mods (or from inside any one of them). `<toolkit>` is the `toolkit` row of `magician paths`.

## Contents

- [The all-mods prompt, start to finish](#the-all-mods-prompt-start-to-finish)
- [Validate a mod](#validate-a-mod)
- [Patch day](#patch-day)
- [Headless check and run](#headless-check-and-run)
- [Build and release](#build-and-release)
- [Install and roll back](#install-and-roll-back)
- [Install a pak for someone to look at](#install-a-pak-for-someone-to-look-at)
- [In-game proof](#in-game-proof)
- [Hero-page scenes](#hero-page-scenes)
- [Release bundles](#release-bundles)

## The all-mods prompt, start to finish

Two modes. Unattended: the prompt is one line, say *"validate the lash skins for the newest Deadlock release"*, and nobody will answer questions. Paired: do the same, but ask before anything that writes outside the reference folder.

1. `magician doctor --json`. A check whose `state` is `fail` (most often `game`): report its `detail` and `fix`, and stop. The `build` check names the installed build; "newest release" means the build Steam has installed (Magician never downloads one).
2. Find the mods. "The lash skins" means every mod whose hero is Lash: of the mods `patchday` checks (the `manifests` of its JSON; `magician paths` shows a `mods` folder when one is set), the ones whose `mod.toml` has `[mod] hero = "hero_lash"` (or `lash`, `Lash`: Magician reads a hero any way), and `magician install --status` for what is installed and under which owner. If nothing matches, say what you searched.
3. `magician patchday --capture --json`. It writes the new build's baseline and its rig, engine and classes sidecars into the reference folder if they are missing (never into the game), then checks every installed mod: `mods[].state`, `mods[].from` (the build each was compared from), `engine` (data only, or the files that changed) and `verdict`. If it says there is no older baseline on record, drift could not be checked: say so.
4. For each mod in scope, `magician check <its folder> --json`: its paks (from its `mod.toml`: `[mod] paks`, else the paks beside it, else the ones the ledger holds for its owners, which is what the game loads) linted deep and graded together, its drift since its last proven build, its scene patches against the stock maps. Report `verdict` (`ok`, `re-prove`, `broken`), `label`, the `lint` step's counts and every `next` line. stderr names every file it used and where it found it. If a `next` line says the ledger holds files for owners the mod.toml does not claim (a voice pak, a scene), report it: the grade left them out, and only the author can say they belong (`[mod] owners`).
5. For anything broken, `magician drift --json` from inside the mod's folder (it compares from the last proven build) or `magician lint <pak>` for the full findings. Do not uninstall unless the prompt or a standing instruction says to contain broken mods.
6. Stop before anything that needs judgement or the game: no fixes, no installs, no proofs, no launch. If the prompt does ask for in-game proof, that is [In-game proof](#in-game-proof), and its last step still needs the frames looked at.
7. Report (format in SKILL.md): build, each mod's verdict and label, lint counts with rule codes, every write you made (a captured baseline), what remains (in-game re-prove for `re-prove` mods, a fix for broken mods).

## Validate a mod

```
magician check <mod folder or mod.toml> [--light] [--baseline FILE] [--json]   the one verdict: lint + grade + drift + scenes
magician lint <pak>                          light
magician lint <pak> --deep                   plus the deep families (mesh and what reads inside compiled files)
magician lint <pak> --json                  one JSON document on stdout, same findings (--json-out FILE writes it beside the report)
magician rules                               the catalogue: code, name, severity, in-game consequence (`rules <code>` shows one)
```

Inside a mod's folder every command here can drop its pak (and `grade` its `--mod`): the mod.toml supplies them, and stderr says which files were used. Explicit arguments win.

A finding line reads `<severity>  <code> <name>  <path>`, with a hint indented under it, and the run ends with `N error(s), N warning(s), N note(s), N allowed, N stale`. Exit 1 means at least one error that is not allowed.

- Findings are judged against Valve's file at the same path; what Valve's own file does is never a finding. A mod is blamed only for references it introduced. `magician rules <code>` gives each code's in-game consequence — quote that with the count, rather than paraphrasing from memory.
- **Allowances** live in the addon's `magician.allow` (one site, one rule, a written reason). Allowed findings still print, as `allowed`. `stale` means an allowance no longer matches anything: report it, the author should remove it.
- Fair-play findings are not style notes. Fair play is lenient unless the policy in force enforces it (a policy file, `--policy`/`MAGICIAN_POLICY`; in `mod.toml`, `[fair_play]` carries only `notes`): until then these print as warnings, lint exits 0 on them alone and install goes ahead — and a warning there is not a clean bill. Report them anyway, with their codes.
- If lint says the shared-file rule did not run (its M091 note), `magician index` builds the users index it needs.
- One model in detail: `magician mesh <pak> <model path>` (verdict PASS / ATTENTION / FAIL, silhouettes, an x-ray sheet in `--out`), `magician cloth <pak> <model path>` (the compiled cloth beside Valve's).

**Grade** (hero mods; a mod that touches nothing of the hero is "not graded", and says so):

```
magician grade <pak>... --mod <mod.toml> [--allow <magician.allow>]... [--json] [--gate] [--record-out FILE]   # without --allow it finds the mod's own magician.allow
magician grade <pak> --hero <hero> [--light | --findings <file>]   # the file a lint --findings-out wrote
```

Give every pak of the mod at once (a skin pak and its voice pak grade as one; alone, the skin pak lacks the voice). The label reads `<Kind> (<groups>)[ · broken] · <fair-play mark>[ · stale(N) | · unproven]`; an ungraded mod reads `not graded (<kind>)` with the same trailing segments. Quote it as printed.

- the fair-play mark is one every graded label carries: `ranked-safe` (inside every limit), `freeform` (a measurement went past a fair-play limit), or `fair play not checked` (a check could not run; a `--light` lint over a model reads this way — grade lints deep by default). Neither freeform nor not-checked ever changes the description, and `broken` is lint errors that are not fair play, the same word `check` uses;
- `stale(N)` means these paks are not proven on this build, last proven on N; `unproven`, no proof holds these bytes (a rebuilt pak, whatever `[proven] builds` lists);
- kinds, groups and what counts inside them are the rubric's (`magician rubric`; `docs/reference/judging.md`). The label describes the mod, it does not rank it: don't present it as a quality verdict or a score. The record's lines under the label say what was counted.

In the record (`--json`) the part the loops consume is the release gate: `release_gate.blockers` (what stops publishing — lint errors that are not fair play, Valve's own files, not proven, rights denied; and fair play not checked or freeform when the policy enforces fair play, unreviewed rights when it enforces rights — two separate policy switches; otherwise those are warnings). `allowance_files` says which `magician.allow` the grade read, or that none was found: an unexplained freeform is often a missing one. The rest of the record's fields are the judge's own; `docs/reference/judging.md` ("Grading") owns them. `rights: unreviewed` is a person's call: never set `[rights] state` yourself. `--gate` exits 1 when the gate blocks.

## Patch day

```
magician patchday --capture           the check; writes a missing baseline and its sidecars
magician patchday --verify-engine     installed engine files against the build's engine sidecar (a hotfix inside one build number)
magician patchday --from <build>      compare against a specific older build
magician patchday --mod <mod.toml>    check named mods (otherwise the mods folder, or the mods found from the working folder)
magician drift <pak>... --from <old> [--to <new>]
```

Sections: `[1] baseline` (MISSING, ok, or STALE: same build number, different bytes, a hotfix), `[2] install state` (is `Game citadel/addons` still in `gameinfo.gi`; ledger rows against disk), `[3] drift` per mod from the last build a proof holds its bytes on, with an `engine` line (`data only`, or `engine too` and the files), `[4] mods` (`[target]` paths, `its installed bytes proven on N of M builds`, and whether any name in the hero's data moved), then `verdict`: `clear` (exit 0), `loads, but re-prove in game: <mods>` (exit 4), or `BROKEN: n problem(s)` (exit 1). `--json` gives all of it as one document. Owners no `mod.toml` claims are drift-checked like the rest and listed separately: `look` (exit 4) when their originals changed, and `proofs not asked` (`verdict.unclaimed`) — `clear` then speaks only for claimed mods, and `reprove` cannot take the `look` list.

What to do with each, briefly (the full table is `docs/PATCH-DAY.md`, "What each failure means, and the fix"):

| You see | It means | Your move |
|---|---|---|
| `addons search path MISSING` | Steam reset `gameinfo.gi`; mods silently don't load | Report. The fix is `magician install` of any installed pak (idempotent), which is a write: only if asked |
| `RE-PROVE` | Loads; Valve changed something the mod replaces or uses | Needs an in-game pass. Headless: report as pending |
| `material inputs the shader no longer reads` | BROKEN: the update renamed or dropped a shader input ours still sets; the game loads the material and quietly uses the default | Rename it in whatever generates the `.vmat`, rebuild, re-prove. A proof does not answer this: the pass films the default and reads fine |
| `bone 'a' absent in the new skeleton`, `control parameter 'p' absent in the new graph` | RE-PROVE: Valve's skeleton or graph lost a name; whether the mod uses it is unverified | Report the names with the re-prove. If `lint --deep` on the installed build flags it, the rig must be rebuilt by the author |
| `replaced files Valve removed`, `X is gone; n mod files point at it` | BROKEN: a path moved | Report; `magician ls <game pak> <prefix>` can find the new path |
| `contract breach(es)` | BROKEN: Valve changed the model between the builds and the mod's replacement no longer fits it (a bone something names, an attachment). The mod's own long-standing choices are `contract_own`, which lint reports | Report; never weaken the rule |
| `STALE` | Baseline differs from the game under the same build number (hotfix or partial update) | `magician patchday --verify-engine` for a hotfix inside one build number; otherwise let Steam finish, verify files, re-run — and if it persists, capture to a new folder (`baseline --out FILE`) and diff by hand. Never overwrite a baseline by hand |
| `A game update changed Valve's map` (scene `check` exit 1; compose/install refuse 3) | A Valve file a hero-page scene patch keeps or replaces changed | Re-make the scene against the new map (`scene make`), re-prove the hero page, rebuild the bundle. Per hero |

A pak whose owner no `mod.toml` claims (a voice pak, a showcase scene installed under its own name) is compared from the newest older baseline, and its line says so; a `mod.toml` claims such owners with `[mod] owners = [...]`.

## Headless check and run

The game's own server with no window: no seat, no launched game (on Linux it needs Wine; it refuses while Steam updates the game). This is the gate before spending a pass — `check` surfaces its last result for these bytes, when it has run.

```
magician headless check <mod folder> --json   does it load, new console errors, did any shot/reload/swing/cast move
magician headless run [--script FILE] [--pak FILE]... [--map NAME]   the same server, scripted; `@take` in the script makes the run a take for `camera`
magician headless up|send|status|down   the same server left running between commands (`magician headless --help` owns the forms)
```

Exit 1 is a real difference from the game's own server: fix it before spending a pass. Exit 4 means nothing differed but the hitboxes could not be judged: report not fully judged. Exit 0 is never a proof and says nothing about how the mod looks — materials, colours, particles, sounds and flicker are the client's. Script directives (`@take`, `@mark`, `@watch`, …) and every option are `magician headless --help`'s and `docs/reference/headless.md`'s.

## Build and release

Needs the CSDK (`magician paths` shows `csdk`). Addon sources live in `<csdk>/content/citadel_addons/<addon>/`.

```
magician build <addon> <out/pakNN_dir.vpk>        compile real sources, pack outputs that map to live sources, lint
magician release <addon> --hero <hero> [--with <addon>]... [--out FILE]
```

- One build per addon at a time: a second waits for the lock; `--no-wait` fails at once instead (use it when unattended).
- A text source with a UTF-8 BOM is refused by name; the fix is to rewrite the file without one, not to bypass the check.
- `magician.exclude` in the addon keeps listed paths out of the pak (when another pak owns them).
- `release` writes `release-report.txt`, `lint.json`, `grade.json` and `lint-findings.tsv` beside the pak (and `magician.signed` when the release signs; `--mod <mod.toml>` gives the grade its proof and rights) and exits 1 if lint failed. When its last line says the pak has less in it than the one it replaces, `magician diff <old> <new> --gone` names what was lost — usually a missing `--with` or a failed step: find it before anybody films the pak. `--json` prints the whole release as one document. Default output is under `<reference>/work/release/<addon>/`.

## Install and roll back

```
magician install --status
magician install <pak>... [--mod NAME] [--as pakNN_dir.vpk] [--project mod.toml]
magician uninstall <file> | --mod NAME | --all
```

- Install lints first and refuses (exit 3) on lint errors, unless fair play is the only trouble and the policy does not enforce it. It lints light by default; give it the same `--deep` you linted with if a deep-only error must refuse.
- It refuses while `deadlock.exe` runs unless you hold the game lock (`--holder NAME` or `MAGICIAN_GAME_HOLDER` equal to the lock's holder).
- It never replaces another mod's file, a file it didn't install, or one changed since; the message names the owner and a free slot for `--as`. Don't reach for `--force` (or `--ignore-game`): rule 2 in SKILL.md.
- It backs up `gameinfo.gi` once per build and adds the addons line idempotently. Uninstall removes only ledger files; a pak someone else put in `addons/` stays.
- After installing, `install --status` should show the crc you meant. Deadlock Mod Manager renumbers paks it didn't install; Magician follows a moved pak by its crc and `install --status` says `(the ledger says pakNN_dir.vpk: renamed by another tool)`. Report the move. An update of a moved pak is refused with the `--as` that replaces it in place: use that rather than installing a second copy.
- A running Source 2 Viewer MCP session keeps the addon paks mapped and install fails (on Windows, `os error 1224`); stop the viewer (`python -I <toolkit>/tools/s2v_mcp.py stop`) first.

## Install a pak for someone to look at

The person says "I rebuilt my pak, check it and put it in the game so I can look."

1. Lint it (light, and `--deep` if it replaces a model). Errors: report them and stop. Note install lints light by default, so pass `--deep` to install too if your deep lint found what must refuse.
2. `magician install --status`: is a version of this mod installed, under which owner and file name?
3. `python -I <toolkit>/ingame/gamelock.py status` and whether `deadlock.exe` is running. A running game you don't hold: ask them to close it (a running game holds the paks and install refuses).
4. `magician install <pak> --mod <the owner from step 2>` (same file name, so it replaces their previous build of the same mod). If it refuses because another mod owns that slot, report the free slot it suggests and ask before using `--as`.
5. `magician install --status` again: the crc should be the new pak's.
6. Tell them it is installed and that they can launch. Don't launch for them unless asked; if asked, follow [In-game proof](#in-game-proof) and give the seat back when they're done looking.

## In-game proof

Only when the task asks for it, the machine has a desktop the game is shown on (an interactive Windows session, or an X display on Linux; `magician reprove --plan` says what cannot run on this machine and why), and you can look at the frames (or a person will). The harness types into the game like a player and captures its window; `<toolkit>/ingame/README.md` has the details.

After a game update, for every mod that needs it:

```
magician reprove --plan                  preflight + what would run, and what cannot; exit 1 if any mod cannot run; launches nothing
magician reprove [--full] [--solo] [--skip-vanilla] [--json]   the patch-day check, then each mod's passes
magician reprove accept <pass folder>    record a pass that was looked at
```

- Run `headless check` on each mod first (exit 1 stops here, seat-free). Then: it starts with the patch-day check (capturing a missing baseline), which must succeed before any game is planned — including with `--mod` or `--full`. A mod whose packages are absent or different from the installed bytes, or whose scenarios are missing or invalid, fails planning; `--plan` exits 1 and names it.
- It takes the game seat only while a game is up (`MAGICIAN_GAME_HOLDER` names one holder for the whole run), and exits 3 at once if someone else holds it.
- A build's first vanilla logs are grouped per hero and map in one game: every mod of that hero and map out, only the scenarios the baseline was not yet played with, nothing filmed (a baseline is a log, not pictures), the paks put back exactly. A vanilla pass that cannot put the install back stops the whole run. `--skip-vanilla` skips logs the build already has.
- Each mod then gets the short check or the whole pass: the short check is its `[ingame] quick` list, run when the update touched nothing under the mod (its installed bytes still proven on an earlier build, nothing it replaces gone or changed, the engine keeping what draws, animates or loads a skin); anything else — or no quick list — is the whole `[ingame] pass`. `--full` gives every mod the whole pass; `--solo` gives every mod a game of its own instead of sharing one across heroes. The plan, the report and each pass's `index.md` say which each mod got and why.
- The report (`reprove-<build>-<date>-<time>.md`, with a `.json` beside it, under `<reference>/work/passes/`; passes themselves under `passes/<slug>/<build>-<date>-<time>/`) gives each mod `ready` (every scenario ran, no warning over vanilla), `look` (it adds warnings, or they could not be compared: listed) or `failed` (a scenario failed, a crash dump, or the session could not run). Exit 0, 4, 1.
- None of those is proof. Open the pass's contact sheets (`*_sheet.png`, listed in its `index.md`). Say what you saw (a T-pose, a pink material, cloth snapping, an ability that reads wrong), not that the run exited 0. If you cannot see images, stop here and report the pass folders for a person.
- `accept` refuses a vanilla pass, a pass with a failed scenario, and a pass on another build. It checks the bytes the pass filmed are the bytes now installed for its owners — or still held in the pass folder (`--hold`, or a `--restore` session, keeps them) — then records the proof (`magician prove <mod.toml> --evidence <pass folder>`) of those bytes with the pass as evidence. The mod's `mod.toml` and `proofs.tsv` change: say so, and commit them only if that is the task.

One mod, or a pak that is not installed yet:

```
magician session qa --mod <mod folder> --out <dir> [scenario ...]        the mod's [ingame] pass, or the scenarios named
magician session qa --mod <mod folder> --out <dir> --quick               the short check ([ingame] quick), when the mod declares one
magician session qa --mod <mod folder> --out <dir> --pak <pak> --restore  a candidate pak over the mod's slot, the old one back at the end;
                                                                           its proof can still be recorded with reprove accept <dir>
magician session qa --mod <mod folder> --out <dir> --without OWNER,... --restore   filmed with other mods' paks taken out (a weapon mod over vanilla while its parent skin is installed), put back at down
magician session up | run | film | down --out <dir> ...                    the same session in parts, steered between (`session --help` owns the full verb list)
```

- A session's exits are its own set (`session --help`, 0–9): never map session 4 (install failed) to the global re-prove, or session 3 (seat held) to a generic refusal. 5 means a game this session did not start is running (it may carry other paks): don't adopt it, report. 9 means the seat or the game stopped being its own: nothing was done.
- `python -I <toolkit>/ingame/gamelock.py status` says whether the seat is free (0) or held (3). Check it before saying the game is free.

## Hero-page scenes

```
magician scene check <patch dir>                          read-only: does this game's stock map match the patch?
magician scene compose <patch dir> --out <file.vpk>       build it somewhere, install nothing
magician scene install <patch dir> [--mod NAME]           compose and install (same rules as install)
magician scene make <scene.vpk> --out <patch dir>         author side: split a built scene into a patch
```

After a game update, `check` exiting 1 (and `compose` or `install` refusing with 3) with "A game update changed Valve's map" is the design working: the patch must be re-made against the new map with `scene make`, the hero page re-proven, and the bundle rebuilt. Report it per hero.

## Release bundles

```
magician bundle <bundle.json> --out <dir> [--zip] [--target divine]
magician source <source.json> [--out <dir>] [--prune]
magician publish nexus <bundle.json> --dry-run        what would go to Nexus Mods; sends nothing
```

1. `bundle --zip` builds the release: paks, readme, changelog and previews in the zip, facts beside it (`<zip>.release.json`; a `choice` release — alternatives a player picks one of — writes one zip per alternative, listed as `zips`, sharing paths by design and never co-installed). It refuses a mod with a lint error, and (unless `--no-valve-check`, which you don't reach for) a path in two paks outside `choice`/`allowed_overlap`, or a file byte-identical to Valve's. `--target divine` writes the Divine kit from that zip and refuses a release with more than one.
2. `publish nexus --dry-run` says what sending would do; show its output to the operator.
3. `publish nexus` (with `--zip FILE` to pick among a choice release's zips) only on the operator's instruction for that release. Exit 3 is the release gate refusing: reported, not overridden by you (`--ignore-gate` is the operator's deliberate override).

`source` writes a static mod source from bundles: the catalogue the manager reads, a page per mod, a release feed. It states only the builds a proof holds the zip's own paks on. Write to a scratch `--out` unless told where releases go; never overwrite a published bundle or site, and never push one: publishing is the user's step. The canonical homes: `docs/reference/mod-source.md` (including `choice`), `docs/reference/nexus-mods.md` (the dry run and the upload), `docs/reference/divine-skins.md`.
