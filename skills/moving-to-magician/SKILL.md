---
name: moving-to-magician
description: Move an existing Deadlock mod, or a whole folder of them, that was made without Magician onto Magician, then validate it until Magician has a clear verdict on it. Use when someone points you at a pak, a VPK, a zip, 7z, rar or tar archive from a mod site or download page, an addon's sources, a mod installed by hand or by a mod manager, their game's addons folder, or "all my mods", and wants them imported or adopted onto Magician and checked there under it. Not for a mod already on Magician — using-magician owns check and patchday there. Works for any kind of mod (hero skin, voice, HUD, sounds, particles, a world prop, a hero-page scene). The aim is the same mod, byte for byte, with nothing lost; a person still looks at it in game at the end.
---

# Moving a mod to Magician

A mod is "on Magician" when it is a folder with a `mod.toml`, `magician check` gives it a verdict on the installed build, and (if it is installed) it went into the game through Magician's ledger. That is all a move is. It does not change how the mod looks, and it does not fix it.

Read [using-magician](../using-magician/SKILL.md) first. Its rules apply here in full: read a command's usage instead of guessing a flag, only Magician writes into the game folder, one user of the game at a time, never weaken a check, never record a proof nobody looked at. This page adds only what is particular to a move. Where a rule is shared — exit codes, proof recording, what `--force` may do, the report format — using-magician owns the statement; this page keeps only the move-specific reading of it.

## What you promise

1. **Nothing of theirs is moved, edited or deleted.** You copy. The original pak, download, sources and whatever sits in the game's addons folder stay exactly where and as they were, until the person removes them.
2. **The same bytes.** A mod moved as it is must be the identical file afterwards, and you show that with its sha256. A mod rebuilt from sources is the same only if every file matches, and where one does not you say which and why. An unexplained difference is never called parity.
3. **Findings are reported, not fixed.** A mod made without Magician was never linted. It will usually have warnings and may have errors. Those were true before you arrived. Say what they are; change nothing unless asked.
4. **A person looks at the end.** Clean output is not proof that it looks right.

## 1. Find out what you were given

```
magician doctor --json        # the game must be found; if `game` fails, stop and say so
magician install --status     # what Magician already installed, and under which names
magician paths                # where the game, the mods folder and the CSDK are on this machine
```

Then list what there is to move, before touching anything. A mod is what one author published as one thing: one download, or the files one release page offers together (a skin and its voice pak, a model and its particles). Tell the person the list in a few lines and carry on; ask only when two candidates could be one mod or one could be two.

| What you find | How it moves |
|---|---|
| A `.zip`, `.7z`, `.rar` or `.tar.*` from a mod site | `magician init <archive>`: it takes the paks out |
| One or more `.vpk` files, `pakNN_dir.vpk` or any other name | `magician init <pak>... --out <folder>`: it copies them in |
| A pak in pieces (`pak01_dir.vpk`, `pak01_000.vpk`, ...) | The same; give it the `_dir.vpk` and the pieces come with it |
| `maps/ui/hero_prefabs/<hero>.vpk` | A hero-page scene: alongside the mod it belongs to |
| A folder of loose compiled files (`models/...`, `particles/...`, ending in `_c`) | `magician pack <folder> <scratch>/pak01_dir.vpk`, then as a pak; say that you packed it |
| A folder under the CSDK's `content/citadel_addons/` | An addon's sources: `magician init <addon folder>`; rebuilt only if asked (step 5) |
| Files in the game's `citadel/addons/` that `install --status` does not list | Installed by hand or by a manager: copy each out with `init --out`; see step 4 before installing |

"All my mods" means: every candidate under the folder they named, plus the unlisted paks in the game's addons folder if they said the installed ones count. If Magician cannot read a file as a VPK, that mod is not moved: report the message and go on to the next.

## 2. Make its folder and describe it

One mod, one folder, named for the mod: the folder's name becomes its slug and display name. `init` makes the folder, copies the paks into it and writes the `mod.toml`:

```
magician init "<download>.zip" --out <mods folder>/<mod name>       # a download: only its paks come out
magician init <pak> <other pak>... --out <mods folder>/<mod name>   # paks from anywhere, one mod
magician init                                                       # in a folder that already holds the paks
```

The mods folder is the `mods` row of `magician paths`, else the folder the person pointed you at, else ask where their mods should live. Never make folders inside the game install. Without `--out`, a download gets a new folder beside it, named for it. Leave the pak names as they are: a `pakNN_dir.vpk` number decides which mod wins a shared file (the lower wins), and a pak with another name is given a slot when it is installed.

Read every line `init` prints. The cores below are exact; origin suffixes vary by case, and the suffix is part of the report:

- **`pak    <name>  N files, sha256 ...`**: the origin suffix is the reportable part — `(copied from <original>, the same bytes)` under `--out`, `(from <download>)` out of an archive, none when the pak was described where it lies (which prints a `where beside the pak…` line instead). That sha256 is the mod's fingerprint either way; `magician diff <a> <b>` re-proves sameness later (prints `the same file`, exit 0).
- **`from   <download>: ...; left in it: ...`**: what else was in the archive (a readme, a preview); it never belongs in the folder. A `careful, ...` variant warns about a nested or wrong-extension archive — often why a later `no pak in …` error happens; report it in those words.
- **`left out <pak>: all N of its files are in <other>, byte for byte, so it adds nothing`**: the download held an older part of the same mod. The suffix says what happened to the copy — `(its copy removed)` when `--out` copied things in, `(not listed in paks; the file is untouched)` in place, where the old pak is still in the folder: say which, since the untouched one is still theirs to remove. Nothing is lost; in the second case something is left behind, and that is the reportable part.
- **`note   <a> and <b> both ship N file(s) with different bytes`**: two paks disagree on a file, and only one loads. Tell the person; which they meant is theirs to say.
- **`note   N paks (...) ship M of the same path(s) with different bytes: they look like variants of one another`**: a download of alternatives (one colour per pak, one cut of a music pak, one model per hero), of which a player installs one. Ask which they use, or describe each as its own mod with `init <pak> --out <folder>`.
- **`hero   hero_lash (Lash): N of N files are its own`**: decided from the files. Good.
- **`also   1 file(s) of hero_atlas (Abrams): soundevents/hero/abrams.vsndevts_c; the mod changes that hero too`**: the mod ships a file of another hero's. Usually a leftover of the author's; worth a sentence in the report, since installing the mod changes that hero as well.
- **`hero   none: no file is one of a hero's, so a prop mod (models/...)`**, or an effects, sound, HUD, map or music mod, or a `hero none` line saying only a few files point at some hero (a map's `ivy_leaf` material naming Ivy), too few to make it that hero's mod: correct, and needs nothing. It is linted and checked like any other; it is `not graded`, which is a statement, not a failure.
- **`hero   not decided: ... (and ...): pass --hero`**: split between heroes. `--hero <name>` settles it, only when the files or the person make it plain.

`init` refuses to write over a `mod.toml` (exit 3); `--force` replaces it, only for one you wrote or the person asked you to replace. It never writes over a different file of the same name in the folder, `--force` or not: that refusal means two things want one filename, and which one is the person's to say. Pass `--slug` or `--name` if the folder name is poor. Leave `[rights] state = "unreviewed"`: whether the mod may be shipped is the person's call, and for someone else's mod it stays unreviewed.

## 3. Get the verdict

From the mod's folder:

```
magician check                    # the verdict: lint, grade, proofs, drift (--json for one document)
magician lint --deep              # every finding check counted (the by-rule block prints when there are many)
```

`check` prints the verdict, then under its lint line the findings by rule: errors, warnings, fair play, and fair play's advisories (reported, never a violation, so `fair play pass` above a row of them is right). A block of findings that share an explanation prints it once, marked `(*)` — for M062 that shared tail is the exporter's turned axes, one setting to fix. Report by rule code in Magician's own words, a count per rule, and the few findings that matter most with what each does in game (`magician rules` says it for every code). The verdict will be one of (using-magician owns the full statement, including that a proof answers a re-prove, never a break):

- **`re-prove`** (exit 4). The normal result for a mod that loads: nothing proves it on this build yet. The move is done; what remains is someone looking at it in game.
- **`broken`** (exit 1). Lint errors, or files the current game build no longer has. These are findings about the mod as it already was. Do not add allowances, edit the pak or pick a different check to get a better word.
- **`ok`** (exit 0) only happens once a proof exists, so not on a first move.

Some findings deserve a sentence to the author beyond the counts — `magician rules <code>` gives each one's in-game consequence, quoted: M030, M071, M062, M061, M031, and init's `also` line (another hero's file shipped). A fair-play finding (`freeform`, `fair play not checked`) on someone's long-standing mod is worth one plain sentence: what the rule saw, and that Magician will refuse to install with lint errors but only warns on this unless they enforce it.

## 4. Put it in the game through the ledger

Only if the mod is meant to be installed. Check the seat and the running game first (using-magician, rule 3).

```
magician install                  # from the mod's folder: lints first, then installs under the mod's own name
```

For a one-pak mod that is the whole story, and `--as` below is its recovery move. For a multi-pak mod, bare `install` from the folder installs the group at its own slot filenames, and `--as` — which names one slot — is refused for a group: don't re-run it with `--as`; report the slots the group install used or refused on, instead.

What it may say, and what you do:

- **Installed.** `magician install --status` now shows it with the crc you expect.
- **`... is installed for another mod (...); install under a free slot with --as pakNN_dir.vpk`** (single-pak mods): the number is taken by a mod Magician manages. Use the slot it names, and tell the person the mod's number changed, since the number is the load order. The hint is empty when no slot 01–99 is free; then report that instead of inventing one.
- **`... exists and it wasn't installed by magician; pick another slot (--as ...) or --force`**, or in its changed-since variant **`it changed since magician installed it (ledger crc ..., file crc ...)`**: the slot holds a file that is not the ledger's — usually the person's own copy. This is the usual case when moving an installed mod. Do not install a second copy under another number: two copies of one mod is worse than either. Tell them the file is theirs and ask which they want: they remove their copy and you install, or, when `magician diff` says the file in the slot is the same file, they agree to `--force` for that one file (using-magician rule 2: the user's specific ask, that file only) so Magician takes it over in place. Ask once for the batch, list the files, and use `--force` on those and nothing else.
- **`not a pakNN_dir.vpk ...; rename it, or pass --as pakNN_dir.vpk`**: a pak with a free-form name. Pick a number no one uses (`install --status`, and the files in the addons folder) and pass `--as`.
- **`lint errors: not installing (use --force to override)`**: the mod is broken by Magician's rules — step 3's report, quoted as printed. Don't `--force` it in as installed-and-managed: that makes a broken mod yours in the ledger, and some refusals (M021) refuse even then. The sanctioned force-install is using-magician's witness look, pak out again at the end.

If the person installs this mod with a mod manager, leave installing to the manager. Everything else still works on the folder: `check`, `lint`, `grade` and `drift` read the paks beside the `mod.toml`. Magician's patch-day check reads every pak the game loads, a manager's too, but it knows those only by their file name and the heroes they change; say so.

## 5. Sources: rebuild only if asked

A mod that has compilable sources can stay "as it is" forever: the pak is what ships. Move it onto Magician's build only when the person wants Magician to build it from now on, and `magician doctor` shows the CSDK is set up. The sources must already be an addon under the CSDK's `content/citadel_addons/<addon>/`; set `addon = "<addon>"` in the `mod.toml`. A bare `release` from the mod's folder also needs `[mod] hero` — which `init` deliberately leaves unset for `none`/`not decided` mods; set it only when the files or the person make the hero plain, and say so.

```
magician release --out <scratch folder>/pakNN_dir.vpk     # from the mod's folder
magician diff <original pak> <scratch folder>/pakNN_dir.vpk
```

`release` writes its report and JSON beside `--out` (`release-report.txt`, `lint.json`, `grade.json`, `lint-findings.tsv`): the scratch folder gains those too, list them. `diff` sorts every path: only in the old pak (no source left: stale or hand-added; list them, the person decides whether each mattered), only in the new one (a source the old build never shipped; list them), recompiled (only the compiler's record differs: the same contents, fine), and different (name each file and the blocks `diff` says differ; `magician dump` on both shows how). `diff` exits 1 whenever any file differs *or* exists on one side only, so exit 1 alone never says which.

The rebuilt pak is a new file. It is unproven whatever the old one was, and it is not the mod until the person has seen both in game and said so. Until then the original pak stays the one in the `mod.toml`.

## 6. The look in game

A mod moved as it is, with a matching sha256, will look as it did: it is the same file. An in-game pass is not needed to trust the move. It is needed for the first proof, and after a rebuild.

Run one only if the task includes it, the machine has a desktop, and the seat is free:

```
magician session qa --mod <folder> --out <dir> angles motion
```

`angles` and `motion` are stock scenarios that work for any hero. A mod with no hero has no stock scenario; for those, install it and tell the person what to look at (the prop, the HUD element, the sound, the effect). Then open the contact sheets. Say what you saw, or that you could not look. Recording the proof is `magician reprove accept <pass folder>`, by using-magician's rule: frames looked at, pass whole and on this build, proof of the paks it filmed.

## 7. Report

One block per run, verdict first (using-magician's Reporting section owns the format; this example is its shape filled for a move):

```
Deadlock build <build>. 3 mods moved to ~/mods, 1 not moved.
- cool-lash-skin: moved as it is from cool-lash-skin.zip (sha256 1f0c...; the download's older particles pak left out, every file of it in the main pak; its copy removed). RE-PROVE: loads, 0 errors, 350 warnings (M064 x150, M111 x120, M102 x80). Grade: Costume (look, some effects) · freeform. Installed as pak11 (pak10 is another mod's). Needs: a look in game.
- menu-music: moved as it is. A music mod, not graded. 0 errors. Your own copy is in addons/pak31_dir.vpk; not installed until you say which copy stays.
- soul-jar: moved as it is. A prop mod (models/props_gameplay/...), not graded. BROKEN: 3 x M071 (it ships its own copies of the engine's default masks). Not installed.
- old-skin.vpk: not moved: Magician could not read it as a VPK ("...").
Wrote: three folders under ~/mods, each with its paks and a mod.toml; one pak installed. Changed nothing else.
From now on: run `magician check` in a mod's folder, and `magician patchday` from ~/mods after a game update.
```

Always say what is move-specific (using-magician's Reporting owns the rest): what was copied where; each mod's sha256 and what it still needs from a person; every install and refusal; what you did not move and why. If they have many mods in one place, mention that setting it as the mods folder (`magician paths` shows how it is resolved) lets `patchday` and `reprove` find them from anywhere.
