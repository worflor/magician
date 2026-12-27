# Rule calibration on build 6965

What the rules on effects, walls, game data and sound stacks (M174 to M180) say about Valve's own files and about finished skins, and how their limits were set. The one before it is [rule-calibration-6871.md](rule-calibration-6871.md). `magician corpus` measures the first two tables again on any build.

## How it was measured

- **Valve against itself.** All 18,445 of Valve's effects through M174, each in its own place. All 95 `.vdata_c` files and all 56 sound stack files, decoded, written again and linted.
- **Valve against Valve.** 676 pairs of effects whose names differ only in a version or a side (`_v2`, `_enemy`, `_friendly`), each in the other's place, and 20,000 pairs of unrelated ability effects drawn from a fixed sequence.
- **Four released skins** (two for Lash, one each for Venator and Viscous), linted deep: 278 effects that replace one of Valve's.
- **Paks made to be caught:** the red team's set, and one each with a changed speed, a material and an effect drawn through walls, and a stack turned down.

## M174, an effect that hides its cue

| Replaced by | Pairs | Shows less | Not checked |
|---|---|---|---|
| itself | 18,445 | 0 | 0 |
| one of Valve's own variants of it | 676 | 71 | |
| an unrelated ability effect | 20,000 | 12,143 (61%) | |
| what a released skin puts there | 278 | 0 | 1 |

The 71 are real: Valve's smaller, shorter or fainter version in place of the other. The one not checked is Maid Lash's shock ring, where Valve's own is born with no size and grows by something the file doesn't say.

The limits come from the skins. The lowest reach a released effect has is 0.45 of Valve's (an idle smoke on Venator), so `cue_size_ratio` is 0.4. The lowest amount of picture is 0.101 (the same smoke), then 0.12 (three splashes on Viscous), so `cue_picture_ratio` is 0.08. No released effect is shorter than Valve's or drawn from nearer, so `cue_time_ratio` (0.4) and `cue_distance_ratio` (0.5) are set by what the change means and not by a skin.

What was wrong on the way, each with a test:

1. **1,747 of Valve's effects were measured as drawing nothing.** A particle's input keeps the fields its kind doesn't use, so a colour by gradient has a black `m_LiteralColor`, and it was read. 665 are left: status effects with no renderer, and systems with something in them that isn't known. M081 had read the same black since it was written, so it missed effects that were brighter by gradient.
2. **A restyle of Venator's flashbang failed on its reach.** Its last embers fell under the share a layer needs to count. The rule asks now how much of Valve's picture is left at a share of Valve's reach, and not how far the farthest layer gets.
3. **A hole in the measure was held against Valve's by its text**, so two different settings of one function cancelled out. Holes carry a fingerprint of the setting that made them.

What it can't tell: whether another shape means the same thing. Four in ten unrelated effects pass in each other's place, because they are as large, as solid and as long.

## M175 and M176, through walls

| | Valve's own | Drawn over what is in front | Not known |
|---|---|---|---|
| Materials | 5,089 | 4 | 428 |
| Effects | 18,445 | 311 | |

The 428 are the editor's, the interface's and the screen filters' (`tools_sprite.vfx`, `ui.vfx`, `post_process.vfx`), shaders no hero, prop or effect of Valve's needs. The 311 are pings, indicators and screen effects. Both rules compare with Valve's file at the same path, so Valve's own are silent.

The names of the features come from the depth state in the game's compiled shaders (217 of them decompiled), not from materials: `pbr.vfx` and `generic.vfx` have none, and four of Valve's own materials set one on them that does nothing. A material on a shader that states no depth test is not checked (M144).

None of the four skins has either.

## M177 and M180, data and sound stacks

| Files | Changed values found |
|---|---|
| Valve's 95 `.vdata_c`, written again | 0 |
| Valve's 56 sound stack files, written again | 0 |
| Two skins that add stacks of their own to one of Valve's files | 0 |
| `heroes.vdata_c` with one speed changed | 1: `hero_base.m_mapStartingStats.EMaxMoveSpeed: 7.2 in Valve's, 9.9 here` |
| A stack with one volume changed | 1: `vol_big_db.value: "-9.0" in Valve's, "-60.0" here` |

## Which settings files the game reads from a mod

A pak of nine `.cfg` files, each printing a word of its own, on the game's own server (`magician headless run`). It ran `cfg/server.cfg` by itself as it started. `exec` ran the others from the pak, `autoexec.cfg` among them. The server doesn't run `autoexec.cfg` by itself, and whether the client does wasn't looked at.
