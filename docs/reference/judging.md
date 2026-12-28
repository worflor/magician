# Lint, grading and policy

What Magician checks in a mod, how it describes one, and which of its numbers you can move.

`magician lint <mod.vpk>` runs its rules (`magician rules` lists them) against the installed build. Every rule says what happens in the game when it fires, not just that something is "wrong", and an error means the game will not load or play something. `magician rules` prints the catalogue, and under each rule its record on this build: how often its test fires on Valve's own content, which works by definition (`magician corpus`), and what the game's own log confirmed or contradicted when a mod with that finding was played (`magician witness`). Findings are judged against Valve's own file at the same path, so what Valve already does is Valve's design, not a finding, and a mod is blamed only for references it introduced. Fair play is a category: a silhouette smaller than Valve's, a hidden VFX cue, a dropped sound, a material or an effect seen through walls or a changed number in the game's data is a finding, and a fair-play comparison that could not run (a file, or Valve's original, that did not decode) is said, M144, never passed in silence. Fair play is lenient by default and enforced with one switch: until a policy sets `[fair_play] enforce = true`, its findings are warnings, so `lint` doesn't fail and `install` doesn't refuse on them alone; enforced, they are errors, and a mod that replaces a model is always linted deep, since the hitbox and silhouette rules are deep ones. Every other error (a broken reference, a protected file) is an error either way. `--deep` adds the mesh family (M100 to M148), which decodes every triangle of a replaced model and compares it with Valve's.

Every compiled file is also read through, with or without `--deep` (M190, M191): each KV3 block is decoded, each model's mesh buffers opened, a texture's mips and a sound's samples counted against what its header says, MP3 frames followed one to the next, a sound's samples decoded and held to the length and loudness its header gives, a particle snapshot's points read, and Panorama's text held to its checksum where the compiler stores one of the text (images and layouts). It is a test of whether the bytes can be read, not of what they hold: pixels overwritten with others of the right length are not found here (M174 finds them where one of Valve's effects draws them). A part in a form Magician does not read (a map's visibility data, an older compiler's block) is M191.

A finding can be accepted only per site, in the addon's `magician.allow`, with a written reason. Allowed findings stay in the report, and an allowance that no longer matches anything is reported as stale. An allowance is a reason, it doesn't make a file load: `lint` passes a mod whose errors are all accepted, and says that `check` and `grade` still call it broken. `--no-mod-allow` judges a mod without its own file. `grade --mod mod.toml` finds the mod's own file without `--allow`: `addon/magician.allow` or `magician.allow` beside the `mod.toml`, then the CSDK addon named by its slug and its `[mod] owners`. The record lists the files it read, or says none was found, and `magician paths --mod mod.toml` shows where they are.

## Grading

`magician grade` in a mod's folder (or `magician grade <pak>... --hero <hero>` anywhere) grades every pak of one mod together, as the game loads them: where two paks ship a path, the lower pak number wins. A grade says what kind of mod it is and which of the hero's look, effects and sound it makes its own. It describes; it does not rank. The label is a short projection of the record behind it:

```
Echo (look, effects, sound)              a new character, its look, effects and sound all its own
Costume (look, some effects) · freeform  the same character in a new model, effects begun, measured past a fair-play limit
Kit (sound) · stale(6864)                no model, its own sound, last proven on 6864
Variant (look) · broken                  Valve's mesh in new materials, with lint errors: something won't load
Weapon (look, effects, sound)            the hero's weapon alone: its model or materials, fire effects, shot sounds, card
not graded (prop mod)                    no rubric for it, and it says so
```

- **The kind** is identity, decided from what is in the paks: Echo (a new character), Costume (the same character, a new model), Variant (Valve's mesh kept, new materials), Kit (no model), Weapon (the hero's weapon alone). A weapon is declared (`[mod] kind = "weapon"`), because bytes can't tell which of a hero's surfaces is his weapon, and it holds only while the mod changes nothing of the hero beyond the weapon: no ability effects or sounds, no clips, no voice, no art but the weapon card, no scenes, Valve's head kept. Its groups are the weapon's own: look is the weapon and its card, effects its fire effects, sound its shot sounds. A declared weapon that ships more is graded by what it ships, and the identity evidence names what. A new character takes two signals out of a replaced head, a new name, new portrait and card art, and a new voice, which counts for half and is declared in the `mod.toml` (`[identity] voice = "new"`), because bytes can't tell a new voice from a treatment of the old one. A new body that keeps Valve's head and is still the same character is a Costume.
- **The groups** are measured against the hero's footprint, every file the hero is made of, discovered from the game's own data (2,201 files for Lash on build 6864). **look** is the model, materials, UI art and showcase scenes; **effects** the ability VFX and animation; **sound** the kit sound, and the voice once the mod treats it. A group is named when the mod covers it, `some <group>` when it has begun it, and left out while it is still Valve's. Coverage is per ability and per moment, not per file, and below the label the report says what was counted, in the game's terms (`look     model, materials, UI art 11 of 13, scenes 1 of 3`).
- **The flags** never change the description. `broken` is lint errors that are not fair play, the same test `magician check` uses. `freeform` means a measurement went past a fair-play limit: the skin took liberties with how the hero reads, which is often the point, and it still builds, installs and ships. A skin inside every limit is ranked-safe and carries no flag. `fair play not checked` is a fair-play check that should have run and could not, or a kind of file in the mod that no fair-play rule reads (a config, a script, game data): unknown never becomes pass. A fair-play finding accepted at one site holds only within its rule's limit, and the record lists it with its measured value. `stale(<last proven build>)` and `unproven` say the paks graded are not proven on the build they are judged for, which is asked [of the bytes](proofs.md#a-proof-belongs-to-bytes).

The **release gate** is separate from the label: it decides whether automated packaging or publishing may go ahead. Its blockers are lint errors that are not fair play, files byte-identical to Valve's at the same path, not proven on the target build (unless a policy sets `[gate] proof = false`), rights denied, and anything a policy's `[accept]` refuses. Fair play and rights are lenient by default: freeform, fair play not checked and unreviewed rights are listed as gate warnings, and a policy turns each into a blocker with one switch (`[fair_play] enforce = true`, `[rights] enforce = true`). Rights are a person's call, never Magician's: `[rights] state = "cleared"` (or `"denied"`, default `"unreviewed"`) in the `mod.toml`. `grade` exits 0 whatever the grade; `--gate` makes it exit 1 when the gate has a blocker.

`--json` prints the record (`magician.grade/3`): the toolchain and commit, the build, fingerprints of the baseline, the policy and every pak, each group and criterion with its measured coverage, the identity signals with what was measured for each, every fair-play check run or not run with what went past a limit and its allowances, freshness, rights, the gate, and the next steps. Whoever reads it later can explain the grade from it alone, or weigh the criteria their own way. `grade` lints deep unless `--light` (fair play then reads `fair play not checked` for a mod with a model). `magician rubric` prints the criteria, their groups and the weights in force, and [docs/TDD.md](../TDD.md#grading) says how each part is decided. There are rubrics for hero mods only: a map, HUD, music, prop, effects or sound mod for no hero is `not graded`, and says which.

## What the fair-play checks read

| Rule | Reads | Doesn't read |
|---|---|---|
| M063 sound-cue-reduced | Every key of a replaced sound event: which sounds it plays, how loud and for whom, how late, how long, how far, at what speed, how many at once. The sounds themselves, from their samples: whether they are there, as loud, about as long, and heard as soon. Many of Valve's cues that become one sound | Whether another sound means the same: a scream swapped for a song as loud and as long passes. What another sound stack or mix group does with one of Valve's events (M144 says so). Samples that are neither MP3 nor 16-bit PCM (M144) |
| M182 sound-cue-boosted | How loud one of Valve's sounds is heard, as a whole: its event's level, the levels of its parts and what is in its sounds, on average and for the loudest. How far it carries | Which of the sounds tell a player something: an enemy's footstep is held to the same line as a taunt, and no allowance waives either |
| M081 particle-energy, M082 particle-light-budget | A replaced effect that is brighter, bigger or lit harder than Valve's | |
| M174 effect-cue-reduced | A replaced effect that shows far less than Valve's: where it draws, how far it reaches, how much picture it puts up, when it starts and how long it lasts, from how far and by whom it is seen, and whether it still follows the size the game gives it. Read from the compiled systems with all their children. A picture is measured on the frames of its sheet that are played, a model in the skin and level of detail it is drawn with. The same for a picture, a material, a model or a snapshot that Valve's effects draw with, in whatever folder it lies | How a model's animation moves it, and a frame or a part of a picture that only the game picks (M144 says so, unless all of it shows about as much). Whether another shape means the same: a ring swapped for a cloud of the same size and strength reads as a restyle. A colour that is hard to see against the map |
| M175 material-through-walls | A material whose shader feature turns the depth test off, where Valve's at that path doesn't | A shader that states no depth test (M144 says so) |
| M176 effect-through-walls | An effect's renderer that ignores what is in front of it, where Valve's effect doesn't. Where Valve's does, each such layer has to be one of Valve's: no larger, stronger or longer | A layer that can't be measured beside Valve's (M144 says so) |
| M177 game-data-changed | Every value of a replaced rules file (`.vdata_c`, `.vrr_c`, `.vsurf_c`) that isn't Valve's. M178 (a note) lists what else a data file changes: the models, pictures, effects and sounds it names, a screen filter's or a mix's settings | Whether the game server reads the player's copy. A file with no number changed is still undecided: it can name another model, and a data file at a path of its own is held to nothing |
| M180 sound-stack-changed | Every stack in `soundstacks/`: one of Valve's that is changed, gone or has its name taken by the mod. A stack the mod adds under its own name is fine | Mix graphs (`.vmix_c`) and DSP presets |
| M179 ships-settings-or-code | A `cfg`, a script, a shader or a settings file in a pak, by name, with the binds and console commands it holds | What it does to a match. A `.cfg` in a pak can be run (`exec` finds it there, and a server runs `cfg/server.cfg` by itself); for a script, a shader or another settings file nobody has seen, and it says so |

M174 measures what a player gets out of an effect. Every renderer in the tree becomes a layer: how many particles are alive at once, how wide each is, how far from the middle they get, how solid (or, for light added to the screen, how bright) the picture is with its texture, and for how long. The replacement fails when it draws nothing, or when no more than `cue_picture_ratio` of Valve's picture is left at `cue_size_ratio` of Valve's reach, `cue_time_ratio` of its time and `cue_distance_ratio` of its draw distance. So a small glow left at the edge doesn't pass for a ring, and a restyle with fewer sparks doesn't fail. A layer counts where Valve's is: one moved further than `cue_place_units` past both Valve's reach and its own size is somewhere else. It counts when Valve's is, too: an effect seen `cue_late_seconds` later than Valve's fails.

**Every difference is answered for.** M063 and M174 walk the mod's file and Valve's side by side, and each setting that differs is one of three things: measured, and judged by what was measured; of a kind known to change nothing a player sees or hears, with the reason beside it in the source; or M144, by its name. A setting nobody has met is M144, never a pass, unless Valve's own file has the same in the same place. So is a function that sets a size, a child in neither pak, and a texture that doesn't decode. `magician changes` shows both sides.

M175, M176 and M180 can't be accepted in `magician.allow`. M174 and M177 can, with a reason: blanking a decorative puff is a hidden cue by measure and a choice by intent, and only a person can tell the two apart.

## Policy

Every number that encodes a judgement can be moved without rebuilding Magician: the fair-play limits (silhouette, the three hitbox-envelope tiers, the particle, light and sound cue limits), the allowance limits and which rules are never allowable or advisory, whether fair play and rights are enforced, [what an organiser takes at all](#your-own-rules), the weights within each group, the two lines that name a group (`[groups] covered`, `touched`), the identity requirements and the coverage targets. With no policy every value is the built-in default from its one home (`crates/grade/src/rubric.rs`, and the constants block in `crates/lint/src/mesh/rules.rs`).

A policy is a plain-text file in the shape `mod.toml` uses; a key left out keeps its default:

```
# a stricter house line
[fair_play]
enforce = true
hitbox_egregious_units = 15
[compliance]
m140_max_worst_units = 12
[rights]
enforce = true
```

It is found like every other location: `--policy FILE`, then `MAGICIAN_POLICY`, then `policy = ...` in the config file, else the built-in defaults. `magician policy` prints every value in force and where it came from (`default`, or `house.toml line 3`), and every grade record carries the policy's fingerprint and the keys it moved, so a grade is reproducible. A key the reader does not know, a value of the wrong kind or out of range, or a touched line at or above the covered one are a usage error (exit 2) naming the line and the key. The findings cache keys on the limits in force.

## Judging other people's mods

An event, a league or a server that lets players bring mods has to answer the same question for each one: may this be used here? `magician judge` answers it for a whole folder of downloads, as they came.

```
magician judge entries --policy cup.toml --csv answers.csv
```

Everything in `entries` that a player could install is one entry, a zip, a pak or a folder, and gets one of three answers:

| Answer | Meaning |
|---|---|
| ALLOWED | Nothing in it fails to load, it is inside every fair-play limit, and it meets your own rules. |
| NOT ALLOWED | One of those fails. |
| UNDECIDED | Something in it couldn't be judged: a kind of file no rule reads, a file lying beside the paks, an archive that doesn't open, a check that didn't finish. A person has to look. It is never counted as a pass. |

Under each answer is the reason. First one plain sentence, for the player who sent it, and then what it rests on: the rule, the file, what was measured, the limit, and whose limit it is.

```
NOT ALLOWED  invisible-hat.zip  (Lash)
  From below, only 79.9% of the hero's outline is left, and at least 97% has to stay.
    models/heroes_wip/lash/lash.vmdl_c: below view: our in-game silhouette is 79.9% of Valve's (...) [M124; silhouette_share_of_valves 0.799, limit 0.97; fair_play.silhouette_min, the default]
  changes Ivy (soundevents/hero/ivy.vsndevts_c), and the heroes taken are Lash, Venator [accept.heroes, cup.toml line 4]
```

`--json` has every reason (`magician.judge/1`) and `--csv` is a sheet with a row per entry: the plain sentences in one column, every reason in full in the next. Both carry the build, the policy's fingerprint and the SHA-256 of every pak, so the file that was judged can be told from the file that is played. Two entries with the same bytes are pointed out. The exit code is 0 when everything is allowed, 1 when something isn't, 4 when the rest is undecided.

What it does with a stranger's file:

- **Everything in it is answered for.** A `cfg` or an effect lying beside the paks can be copied into the game by hand, and nothing here judges it there, so it leaves the entry undecided, by name. A readme, a preview picture or a licence doesn't.
- **A mod's own word isn't read.** A `magician.allow`, a cleared right or a recorded proof in the entry counts for nothing. An exception is yours to write, in a file you pass with `--allow`, and an entry it let something through for says so, with your reason.
- **Fair play is enforced** unless your policy file says `[fair_play] enforce = false`. An entry it lets by for that says what it would have been.
- **A pak is known by its bytes, not its name.** One that calls itself a Mac's note or a numbered part of another pak is judged like any other, and an archive that two programs would unpack differently is undecided.
- **Variants are judged one by one.** When an entry holds two paks that change the same file, each is judged as the one a player installs.
- **Each entry is judged in a process of its own**, with a time limit (`--timeout`, 900 seconds). One that breaks its check is undecided, and the others go on. Nothing in an archive is ever run.

### Your own rules

`magician policy --template > cup.toml` writes a policy with every rule in it, explained and commented out. Magician has no rules of its own about what a mod may be: out of the box `[accept]` takes everything.

```
[accept]
files = ["materials", "textures"]        # recolours only
heroes = ["Lash", "Venator"]
not_paths = ["sounds/vo/", "*/banner_*"] # a folder, or a pattern
stop_on = ["M070"]                       # refuse on a rule that is only a warning
max_mb = 200
unchecked = ["ui"]                       # take these without a check

[fair_play]
silhouette_min = 0.9
```

A hero is called by name or by key, and one the game doesn't have is an error with its line.

The kinds of file are `models`, `materials`, `textures`, `particles`, `sounds`, `animation`, `text`, `ui`, `scripts`, `data`, `config`, `stacks`, `mix`, `post`, `maps`, `world` and `other`. `world` is one of Valve's own models, materials or textures that is no hero's, no effect's and no picture on the screen: a wall, a bush, a trooper. Fair play has rules for models, materials, particles, sounds and sound stacks. How a mod looks, moves and reads is its own business, so textures, animation and text pass and are listed as what no rule has a say on. No rule decides the rest (for `data` one speaks when a number is changed, and nothing says that an unchanged one is fine), so a mod that ships one of them is undecided until `unchecked` names it.

The same rules work on your own mod: `check` and `grade` take the policy too. `check` says `NOT ALLOWED` (exit 1) for what it refuses, and `grade` lists it among the release gate's blockers.

## Reading the game natively

Everything Magician knows about a build it reads itself, with zero external crates: VPK read and write; the Source 2 resource block table and reference lists; binary KV3 (v4 and v5, LZ4 and zstd blocks) read and written; texture headers and pixels (BC7, DXT, ATI); compiled model meshes down to every triangle (meshoptimizer codecs v0 and v1), skeletons, hitboxes and the cloth FeModel. The decoders are checked against Source 2 Viewer's output: meshes through `mesh --glb`, cloth to within 4e-7, KV3 writes line for line. Valve's files themselves are never part of this repository, and nothing Magician ships contains them.
