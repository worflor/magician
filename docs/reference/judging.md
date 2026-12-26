# Lint, grading and policy

What Magician checks in a mod, how it describes one, and which of its numbers you can move.

`magician lint <mod.vpk>` runs 100 rules (M001 to M173) against the installed build. Every rule says what happens in the game when it fires, not just that something is "wrong", and an error means the game will not load or play something. `magician rules` prints the catalogue, and under each rule its record on this build: how often its test fires on Valve's own content, which works by definition (`magician corpus`), and what the game's own log confirmed or contradicted when a mod with that finding was played (`magician witness`). Findings are judged against Valve's own file at the same path, so what Valve already does is Valve's design, not a finding, and a mod is blamed only for references it introduced. Fair play is a category: a silhouette smaller than Valve's, a hidden VFX cue or a dropped sound is a finding, and a fair-play comparison that could not run (a file, or Valve's original, that did not decode) is said, M144, never passed in silence. Fair play is lenient by default and enforced with one switch: until a policy sets `[fair_play] enforce = true`, its findings are warnings, so `lint` doesn't fail and `install` doesn't refuse on them alone; enforced, they are errors. Every other error (a broken reference, a protected file) is an error either way. `--deep` adds the mesh family (M100 to M148), which decodes every triangle of a replaced model and compares it with Valve's.

A finding can be accepted only per site, in the addon's `magician.allow`, with a written reason. Allowed findings stay in the report, and an allowance that no longer matches anything is reported as stale. `grade --mod mod.toml` finds the mod's own file without `--allow`: `addon/magician.allow` or `magician.allow` beside the `mod.toml`, then the CSDK addon named by its slug and its `[mod] owners`. The record lists the files it read, or says none was found, and `magician paths --mod mod.toml` shows where they are.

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

- **The kind** is identity, decided from what is in the paks: Echo (a new character), Costume (the same character, a new model), Variant (Valve's mesh kept, new materials), Kit (no model), Weapon (the hero's weapon alone). A weapon is declared (`[mod] kind = "weapon"`), because bytes can't tell which of a hero's surfaces is his weapon, and it holds only while the mod changes nothing of the hero beyond the weapon: no ability effects or sounds, no clips, no voice, no art but the weapon card, no scenes, Valve's head kept. Its groups are the weapon's own: look is the weapon and its card, effects its fire effects, sound its shot sounds. A declared weapon that ships more is graded by what it ships, and the identity evidence names what. A new character takes two signals out of a replaced head, a new name, new portrait and card art, and a new voice, which counts for half and is declared in the `mod.toml` (`[identity] voice = "new"`), because bytes can't tell a new voice from a treatment of the old one. Maid Lash keeps Valve's head and is still Lash: a Costume.
- **The groups** are measured against the hero's footprint, every file the hero is made of, discovered from the game's own data (2,201 files for Lash on build 6864). **look** is the model, materials, UI art and showcase scenes; **effects** the ability VFX and animation; **sound** the kit sound, and the voice once the mod treats it. A group is named when the mod covers it, `some <group>` when it has begun it, and left out while it is still Valve's. Coverage is per ability and per moment, not per file, and below the label the report says what was counted, in the game's terms (`look     model, materials, UI art 11 of 13, scenes 1 of 3`).
- **The flags** never change the description. `broken` is lint errors that are not fair play, the same test `magician check` uses. `freeform` means a measurement went past a fair-play limit: the skin took liberties with how the hero reads, which is often the point, and it still builds, installs and ships. A skin inside every limit is ranked-safe and carries no flag. `fair play not checked` is a fair-play check that should have run and could not: unknown never becomes pass. A fair-play finding accepted at one site holds only within its rule's limit, and the record lists it with its measured value. `stale(<last proven build>)` and `unproven` say the paks graded are not proven on the build they are judged for, which is asked [of the bytes](proofs.md#a-proof-belongs-to-bytes).

The **release gate** is separate from the label: it decides whether automated packaging or publishing may go ahead. Its blockers are lint errors that are not fair play, files byte-identical to Valve's at the same path, not proven on the target build, and rights denied. Fair play and rights are lenient by default: freeform, fair play not checked and unreviewed rights are listed as gate warnings, and a policy turns each into a blocker with one switch (`[fair_play] enforce = true`, `[rights] enforce = true`). Rights are a person's call, never Magician's: `[rights] state = "cleared"` (or `"denied"`, default `"unreviewed"`) in the `mod.toml`. `grade` exits 0 whatever the grade; `--gate` makes it exit 1 when the gate has a blocker.

`--json` prints the record (`magician.grade/3`): the toolchain and commit, the build, fingerprints of the baseline, the policy and every pak, each group and criterion with its measured coverage, the identity signals with what was measured for each, every fair-play check run or not run with what went past a limit and its allowances, freshness, rights, the gate, and the next steps. Whoever reads it later can explain the grade from it alone, or weigh the criteria their own way. `grade` lints deep unless `--light` (fair play then reads `fair play not checked` for a mod with a model). `magician rubric` prints the criteria, their groups and the weights in force, and [docs/TDD.md](../TDD.md#grading) says how each part is decided. There are rubrics for hero mods only: a map, HUD, music, prop, effects or sound mod for no hero is `not graded`, and says which.

## Policy

Every number that encodes a judgement can be moved without rebuilding Magician: the fair-play limits (silhouette, the three hitbox-envelope tiers, the particle, light and sound cue limits), the allowance limits and which rules are never allowable or advisory, whether fair play and rights are enforced, the weights within each group, the two lines that name a group (`[groups] covered`, `touched`), the identity requirements and the coverage targets. With no policy every value is the built-in default from its one home (`crates/grade/src/rubric.rs`, and the constants block in `crates/lint/src/mesh/rules.rs`).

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

## Reading the game natively

Everything Magician knows about a build it reads itself, with zero external crates: VPK read and write; the Source 2 resource block table and reference lists; binary KV3 (v4 and v5, LZ4 and zstd blocks) read and written; texture headers and pixels (BC7, DXT, ATI); compiled model meshes down to every triangle (meshoptimizer codecs v0 and v1), skeletons, hitboxes and the cloth FeModel. The decoders are checked against Source 2 Viewer's output: meshes through `mesh --glb`, cloth to within 4e-7, KV3 writes line for line. Valve's files themselves are never part of this repository, and nothing Magician ships contains them.
