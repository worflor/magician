# Made with Magician

Two of the skins built with this toolchain, and what Magician says about each. All of them are in [the store](https://woflo.dev/deadlock-skins/). Every block below is
what `magician check` or `magician grade` printed on Deadlock build 6965, less the lines that name files on the
author's disk. The proof ledgers are the skins' own `proofs.tsv`, cut to the pak's last proof on each build.

## Maid Lash

![Maid Lash in game](showcase/maid-lash.jpg)

A complete Lash skin: outfit, cloth, effects, HUD art, animation and sound. It is public: it installs through
Deadlock Mod Manager from [its page](https://woflo.dev/deadlock-skins/maid-lash/), which `magician source` wrote, and
`magician publish nexus` put it on [Nexus Mods](https://www.nexusmods.com/deadlock/mods/20).

```
maid-lash: ok  Costume (look, effects, sound) · fair play not checked  (build 6965)
  lint   warn   0 error(s), 67 warning(s), 3 allowed (deep; fair play not checked, 1 finding(s) accepted by its own magician.allow)
         on the hero    M113 uv-degenerate x11, M111 floating-shell x7, M108 z-fighting x6, M102 open-sheet-void x5, M106 cut-body-void x5, M104 normals-flipped x1, M105 degenerate-triangles x1, M107 backface-shading x1, M109 self-intersection x1, M110 shell-intersection x1, M117 skin-influences x1, M118 skin-distant-bone x1, M125 seam-crack x1, M136 albedo-range x1
         effects, sound M084 particle-unreached x2
         other heroes   M090 shared-file x12
         frame cost     M122 lod-budget x3, M123 mesh-budget x1
         the pak        M100 mesh-unchecked x1
         advisory       M081 particle-energy x4, M130 hitbox-envelope-wide x1 (fair play's advisories: reported, never a violation)
  grade  ok     Costume (look, effects, sound) · fair play not checked for Lash (Costume: the same character, a new model); release gate pass
  proof  ok     these bytes proven on 6965; 6864, 6865, 6866, 6868, 6875, 6880, 6897, 6909, 6913, 6942, 6950 (claimed for other bytes or never recorded)
  drift  ok     proven on 6965, the installed build
  scene  ok     lash: the stock map matches the patch
```

What stands behind each line:

- **The lint.** No errors: nothing the game will not load or play. The warnings are counted by rule and grouped by
  where a player meets them. Most measure the model against Valve's; `magician lint --deep` prints each site and
  `magician rules` says what each rule means in game.

- **The grade.** Lash is 2,629 files in the game's own data. The skin ships 770, and the grade says which parts of
  the hero they make its own:

  ```
  Costume: the same character, a new model (character rubric)
    look     model, materials, UI art 11 of 17, scenes 1 of 3
    effects  VFX for 4 of 4 abilities (1 in part) and part of the weapon, animation
    sound    kit sound, voice
  ```

- **Fair play.** The skirt is wider than Lash's hitboxes, which is a fair-play finding. It is accepted at that one
  site with a written reason and a measured size, and the grade record carries the numbers: 11.27 units at the worst
  point against a limit of 18, on 0.39% of the visible surface against a limit of 3.5%. The reason is the author's own,
  so it counts only in the skin's folder: the same pak checked anywhere else comes out `freeform`. The rules that can
  never be allowed (a smaller silhouette, a hidden cue) found nothing. `fair play not checked` is for one more file, the
  stylesheet that dresses the ability HUD: no rule reads those, so a person has to look.

- **The proofs.** A proof is of bytes, on a build, after someone looked at the frames. This is the skin's ledger:

  ```
  build  date        crc32
  6864   2026-11-21  3a6a5aff
  6865   2026-11-24  24994007
  6866   2026-11-24  24994007
  6868   2026-11-25  edfd3beb
  6875   2026-11-27  edfd3beb
  6880   2026-11-27  edfd3beb
  6897   2026-12-06  d3771fd1
  6909   2026-12-11  387150b7
  6913   2026-12-17  30edd299
  6942   2026-12-23  30edd299
  6950   2026-12-23  0f92f3a9
  6965   2026-12-28  d74f53cb
  ```

  Every rebuild of the pak is a new crc, and each has only the proofs of its own passes. The pak in the store is
  release 1.0.8 (`d74f53cb`), seen in game on 6965, so 6965 is the one build `check` gives it. The rest were proofs of
  earlier paks, which is why they read "claimed for other bytes": Magician will not lend them to bytes nobody saw on
  those builds.

- **Two game updates.** Builds 6866 and 6868 arrived within a day of each other. Each time `magician patchday` said
  what Valve had changed under the release then installed, `magician reprove` ran its in-game pass, and the proof was
  recorded after the contact sheets were read. The record of both is in [PATCH-DAY.md](PATCH-DAY.md#drills).

- **The hero page.** Its showcase scene is a map of 25 files, 22 of them Valve's. `magician scene` ships the three
  that are the skin's and builds the rest from the player's own game, so no Valve file is handed out.

## Lööps Viscous

![Lööps Viscous in game](showcase/loops-viscous.jpg)

Viscous, except a long-haired calico has got into the diving suit. The goo is milk and the skeleton is cereal. It is a
new character on Viscous's rig, 499 files. It has been public since 26 November 2026, on [its page](https://woflo.dev/deadlock-skins/loops-viscous/).

```
loops-viscous: ok  Echo (look, effects, sound) · ranked-safe  (build 6965)
  lint   warn   0 error(s), 14 warning(s), 39 allowed (deep; fair play ranked-safe)
         on the hero    M102 open-sheet-void x5, M136 albedo-range x2, M107 backface-shading x1, M113 uv-degenerate x1, M117 skin-influences x1
         frame cost     M122 lod-budget x2, M123 mesh-budget x1
         advisory       M183 silhouette-fair-play-angle x1 (fair play's advisories: reported, never a violation)
  grade  ok     Echo (look, effects, sound) · ranked-safe for Viscous (Echo: a new character); release gate pass
  proof  ok     these bytes proven on 6965; 6868, 6875, 6880, 6897, 6909, 6913, 6940, 6942, 6947, 6950 (claimed for other bytes or never recorded)
  drift  ok     proven on 6965, the installed build
  scene  ok     viscous: the stock map matches the patch
```

There is nothing to accept here for fair play. The one advisory says his outline is 4% smaller from a low angle in front,
which is worth knowing and doesn't fail him.

He has a standing pass (`[ingame] pass` in his `mod.toml`: the hero from every angle and in motion, each ability, the HUD).
A build that changes something under him turns the first line to `RE-PROVE` with exit code 4. `magician reprove` then runs
the pass, somebody reads the contact sheets, and the ledger gets its next row:

```
build  date        crc32
6868   2026-11-26  c4e6ad87
6875   2026-11-27  c4e6ad87
6880   2026-11-27  c4e6ad87
6897   2026-12-06  9928c40a
6909   2026-12-11  599446fd
6913   2026-12-16  599446fd
6940   2026-12-23  599446fd
6942   2026-12-23  599446fd
6947   2026-12-23  599446fd
6950   2026-12-23  590f883f
6965   2026-12-28  f47d05ea
```

```
Echo: a new character (character rubric)
  look     model, materials, UI art 13 of 17, scenes 1 of 3
  effects  ability VFX, animation
  sound    kit sound, Valve's voice
```

## Try it on your own mod

`magician check` in a mod's folder prints the same report for it. A mod made without Magician gets there with
`magician init` beside its pak, or on the download it came in; [moving-to-magician](../skills/moving-to-magician/SKILL.md)
is the whole route.
