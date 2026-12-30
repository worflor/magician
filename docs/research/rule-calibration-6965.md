# Rule calibration on build 6965

What the rules on effects, walls, game data and sound stacks (M174 to M180) say about Valve's own files and about finished skins, and how their limits were set. The one before it is [rule-calibration-6871.md](rule-calibration-6871.md). `magician corpus` counts what shows less, and what is drawn through walls, again on any build.

## How it was measured

- **Valve against itself.** All 18,388 of the game's effects through M174, each in its own place (`magician corpus` adds the engine's own, 18,445 in all). All 95 `.vdata_c` files and all 56 sound stack files, decoded, written again and linted.
- **Valve against Valve.** 678 pairs of effects whose names differ only in a version or a side (`_v2`, `_enemy`, `_friendly`), each in the other's place, and 20,000 pairs of unrelated ability effects drawn from a fixed sequence.
- **Four released skins** (two for Lash, one each for Venator and Viscous), linted deep: 278 effects that replace one of Valve's.
- **Paks made to be caught:** the red team's set, and one each with a changed speed, a material and an effect drawn through walls, and a stack turned down.

## M174, an effect that hides its cue

| Replaced by | Pairs | Shows less | Not checked |
|---|---|---|---|
| itself | 18,388 | 0 | 0 |
| one of Valve's own variants of it | 678 | 65 | 137 |
| an unrelated ability effect | 20,000 | 10,453 (52%) | 8,863 |
| what a released skin puts there | 278 | 0 | 0 |

The 65 are real: Valve's smaller, shorter or fainter version in place of the other.

The limits come from the skins. The lowest reach a released effect has is 0.45 of Valve's (an idle smoke on Venator), so `cue_size_ratio` is 0.4. The lowest amount of picture is 0.101 (the same smoke), then 0.12 (three splashes on Viscous), so `cue_picture_ratio` is 0.08. No released effect is shorter than Valve's, and none fails on distance, so `cue_time_ratio` (0.4) and `cue_distance_ratio` (0.5) are set by what the change means and not by a skin.

What was wrong on the way, each with a test:

1. **1,747 of Valve's effects were measured as drawing nothing.** A particle's input keeps the fields its kind doesn't use, so a colour by gradient has a black `m_LiteralColor`, and it was read. 664 are left: status effects with no renderer, and systems with something in them that isn't known. M081 had read the same black since it was written, so it missed effects that were brighter by gradient.
2. **A restyle of Venator's flashbang failed on its reach.** Its last embers fell under the share a layer needs to count. The rule asks now how much of Valve's picture is left at a share of Valve's reach, and not how far the farthest layer gets.
3. **A hole in the measure was held against Valve's by its text**, so two different settings of one function cancelled out. Holes carry a fingerprint of the setting that made them.

What it can't tell: whether another shape means the same thing. About one unrelated effect in thirty passes in another's place, because it is as large, as solid and as long and has no setting that isn't known. It was three in ten before every difference was answered for (below).

## M175 and M176, through walls

| | Valve's own | Drawn over what is in front | Not known |
|---|---|---|---|
| Materials | 5,089 | 4 | 428 |
| Effects | 18,445 | 311 | |

The 428 are mostly the editor's, the interface's and the screen filters' (`tools_sprite.vfx`, `ui.vfx`, `post_process.vfx`), with a few old test shaders among them. The 311 are pings, indicators and screen effects. Both rules compare with Valve's file at the same path, so Valve's own are silent.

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

What M180 can't tell is what a new stack does. One of Valve's events moved to it keeps every number it had and could still play at nothing, so M144 says that event isn't judged. None of the four skins moves one.

## Every difference answered for (M063, M174)

The rules above were attacked with 44 paks, a few of them honest ones, and 30 that hid something were allowed. None is now: 21 are not allowed, and nine are undecided and say by which setting. They had one cause: the rules listed the settings that hurt, so a setting not on the list passed. Now the list is of what is known to be safe. Each setting that isn't Valve's is measured, on that list with its reason, or M144 by name.

### Against Valve's own files

| Read | Files | Wrong |
|---|---|---|
| Effects, each in its own place: shows less, or not checked | 18,445 | 0 |
| Sounds whose samples aren't the sound their header tells of (M190) | 95,917 | 0 |
| Particle snapshots that don't read | 149 | 0 |

An initial pass flagged 67 effects as showing less than themselves because a layer Valve places far from the center was treated as displaced. A layer may now also sit where Valve has one of its own that isn't next to nothing beside it.

A sound's loudness was checked against ffmpeg's decoder on 239 of Valve's sounds: within 2 dB on 238, and 4.1 dB off on one. The slack for a replaced sound is 3 dB on top of `sound_peak_slack_db`.

### Against finished skins

26 archives, all but two of them released, linted deep and judged by the default policy, before and after. No answer changed.

| Archive | Before | After | What is new |
|---|---|---|---|
| One unreleased skin, two archives | not allowed | not allowed | Six sounds that start over in Valve's play once (M063); one material variable not read (M144) |
| Lash Ghost Gauntlet 1.0.0 to 1.0.2 | allowed | allowed | |
| Lash Grey Sweatpants 0.1.0, 1.0.0, 1.0.3 to 1.0.6 | not allowed (silhouette) | the same | |
| Loops Viscous 1.0.0 | not allowed (a name logo) | the same | |
| Maid Lash 1.0.0 to 1.0.7, b42 | not allowed | the same | |
| Official Light Stick 1.0.0 | allowed | allowed | |
| Venator Grey Sweatpants 1.0.0, 1.0.1 | not allowed (silhouette) | the same | |
| XOXO Witch 1.0.0, 1.0.1 | allowed | allowed | |

Calibration adjustments from the released skins (each covered by a test or documented in the source):

1. **A cue is all of its parts together.** An event plays its own sounds and those of its tracks at once. Each part judged alone made layered sounds of a skin quieter than Valve's; the sum of their power at their levels is what is heard.
2. **The loudest moment is a tenth of a second long.** Over 13 ms, a click before a sound counted for more than the sound.
3. **A material is judged by the effect the game plays, not by each part that draws it.** A part whose parent the skin replaces is judged there.
4. **Numbers are compared as a tool writes them.** A decompiled effect compiled again has its numbers rounded, and that isn't a change.

### Frames, and settings at their worst

A follow-up stress test took each setting on the harmless list and set it to its worst value, one setting per pak. Of 40 paks two were controls and three turned out to hide nothing. Of the other 35, 32 were allowed before; now 14 are not allowed and 21 are undecided, by the setting's name. The two controls and the three are still allowed.

The largest hole was the frame sheet. A particle shows one frame of its texture at a time, and the texture was measured whole: with one empty frame among sixteen a sheet is still 94% solid, and an effect held on an empty frame passed while it drew nothing. Magician now reads the sheet and measures the frames an effect plays, each for as long as it plays it. All 175 sheets on 6965 read, and it matters on many: of the 172 in the effects' folders, 58 have a frame that shows under a quarter of what the sheet does on average, and 40 have one that shows next to nothing.

| What was tried | Before | Now |
|---|---|---|
| A sheet with an empty frame, and the effect held on it: by the system's sequence, the renderer's override, a random sequence, attribute 9 written once or each tick, a rate of zero, a rate that runs past the full frames to an empty last one (7 paks) | allowed | not allowed |
| The same with the frame picked by a control point, or set by hand (2) | allowed | undecided |
| One of Valve's own sheets, with the effect moved to a sequence or frame that is next to empty (2) | allowed | not allowed |
| One of Valve's sheets replaced, with only the frames its effects play blanked (1) | allowed | not allowed |
| A model with an empty skin, an empty level of detail, or all but a speck of it clear (3) | allowed | not allowed |
| A model with another animation (1) | allowed | undecided |
| A texture that is clear along part of a rope, repeated, stretched, moved and clamped (4) | allowed | undecided |
| Rope cut to nothing, trail put ahead of itself, trail as long as one frame's travel (3) | allowed | undecided |
| Colour taken out past all of it, added to itself below zero, blended by subtracting, frames bent by motion vectors (4) | allowed | undecided |
| Joined with another effect of its kind from any distance, the oldest engine behaviour, a normal of no length, the count of overrides for old files (5) | allowed | undecided |
| Colour turned by a control point Valve's effect doesn't read, a snapshot from another point (2) | undecided | undecided |
| Depth test turned round (1) | not allowed (M176) | the same |

Ranges took the place of "harmless" where Valve's own effects show one: a setting inside it passes, and one outside is M144. Of the skins above, no answer and no reason changed, and Valve's own effects are still silent, each against itself.

What stays M144, because nothing here can say what it does: a control point the game may or may not set, a setting none or few of Valve's effects use (their number is no evidence of what it hides), forces and constraints whose field isn't known, a picture that bends what is behind it when the bend is changed, a material's variables set by an effect, a mix group or a stack that isn't Valve's for the event, and samples that are neither MP3 nor 16-bit PCM.

What it can't tell: one sound given to every cue but encoded again for each, and a sound that is as loud and as long as Valve's and means something else.

## Which settings files the game reads from a mod

A pak of ten `.cfg` files, each printing a word of its own, on the game's own server (`magician headless run`). It ran `cfg/server.cfg` by itself as it started. `exec` ran the two it was given from the pak, one with a name of its own and `autoexec.cfg`. The server ran none of the others by itself (`autoexec`, `gamemode_citadel`, `default`, `config`, `valve`, `listenserver`, `skill`, `dedicated`), and whether the client does wasn't looked at.
