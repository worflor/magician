# A mod's folder

How to start a mod or bring one in, what its `mod.toml` holds, and how to read `magician check`.

To start a skin from nothing, `magician new <hero>` writes that folder from the installed game's own data: a `mod.toml` whose `[target]` is the hero's real model and skeleton, an `addon/` laid out at the game's paths with `.gitignore` files that keep Valve-derived work out of git, a `package/` that `magician bundle` takes once there is a pak, two in-game scenarios for the hero, and a README with the next commands. It copies no Valve file. A folder that is there already, a skin that began as sketches and notes, is scaffolded in place: only the files it lacks are written, its own are kept and named (a `.gitignore` with the scaffold's lines it lacks), and a folder that is already a mod is refused.

```
magician new lash --author you     # lash-skin/: mod.toml, addon/, package/, source/ingame/scenarios/, README.md
cd lash-skin
magician                           # "no pak yet", and the command that builds the first one
magician release --out pak10_dir.vpk
```

If you have a pak and nothing else, `magician init` writes the `mod.toml`, taking the hero from the files the pak replaces; given a download (`magician init "Cool Skin.zip"`), it first takes the paks out of it into a folder of their own, each copy proven the same bytes. If that download is alone in a folder, a bare `magician init` there takes them out beside it. Either way, every command run in that folder (or below it) knows the mod, its paks, its hero and its allowances, and says on stderr what it used:

```
cd my-lash-skin                    # holds pak33_dir.vpk
magician init                      # writes mod.toml: hero_lash (Lash), 644 of 644 files are its own
magician check                     # lint + grade + drift + scene patches: one verdict, then the evidence
magician install                   # lints first, backs up gameinfo.gi, never under a running game
```

```
my-lash-skin: RE-PROVE  Echo (look, effects, sound) · freeform · unproven  (build 6871)
  lint   warn   0 error(s), 39 warning(s), 0 allowed (deep; fair play freeform)
         on the hero    M111 floating-shell x8, M102 open-sheet-void x6, M108 z-fighting x5, M113 uv-degenerate x3, ...
         other heroes   M090 shared-file x2
         frame cost     M122 lod-budget x2, M123 mesh-budget x1
         the pak        M031 orphan-new-file x1, M100 mesh-unchecked x1
         fair play      M140 hitbox-envelope-taste x1
         advisory       M081 particle-energy x3, M130 hitbox-envelope-wide x1 (fair play's advisories: reported, never a violation)
  grade  warn   Echo (look, effects, sound) · freeform · unproven for Lash (Echo: a new character); release gate blocked: freshness: not proven on 6871 (no proven build on record for these bytes)
  proof  warn   not proven on any build yet (a proof is recorded once someone has seen these bytes work in game)
  drift  skip   nothing to compare yet: drift starts from the first build these bytes are proven on
next: nothing in its files breaks the mod, and its warnings are what a player might notice (`magician lint --deep` lists them). That is as far as lint can see: if it is what you wanted to know, you can stop here, and RE-PROVE says only that nobody has seen the mod in game on 6871 yet. To prove it: the in-game pass (`magician session qa --mod /home/you/mods/my-lash-skin --out <dir>`, which launches the game on this machine), a look at its frames, then `magician prove --evidence <dir>`
```

`check` exits 1 when something is broken, 4 when the mod loads but is not proven on the installed build, 0 when it is proven here and not broken (warnings may remain; report the counts, don't call it clean). On a first look, 4 is the answer you hoped for: nothing in the files breaks the mod, and what is left is a look in game, which can wait until you want a proof. Under the lint line the findings are counted by rule, grouped by where a player meets them (the first row is cut short here); `magician lint --deep` prints each one (`check` lints deep, and a bare `lint` is the light run). The same bare verbs work for `lint`, `ls`, `grade`, `drift` (from the mod's last proven build), `release` (its addon), `uninstall`, `prove`, `footprint` and `scene check`; whatever you pass explicitly wins. `magician help` lists every command and option, `magician help <command>` shows one, and a mistyped command, option or hero is answered with what it most likely meant. A hero can be named the way you would say it: `lash`, `Lash`, `hero_lash`, `"Lady Geist"`, or its model's path.

A `mod.toml` is [TOML](https://toml.io) in flat tables of strings, numbers and lists, the shape `new` and `init` write. A line that doesn't read, a key given twice, a key no command knows and a value of the wrong kind are each named with their line, by every command that opens the file. The keys a mod usually carries:

```
[mod]
slug  = "maid-lash"                 # the install-ledger owner is the slug with - as _
name  = "Maid Lash"
author = "you"                      # also the key of the maker's mark (`sign`, `verify`)
hero  = "hero_lash"
paks  = ["pak10_dir.vpk"]           # optional: else the paks beside it, else the ones installed for it
addon = "maid_lash"                 # optional: the CSDK addon `release` builds (default: the slug with _)
owners = ["lash_showcase"]          # other ledger names its paks or scenes install under
[target]
model    = "models/heroes_wip/lash/lash.vmdl"      # patch day checks these still exist in a new build
skeleton = "models/heroes_wip/lash/lash.vnmskel"
[proven]
builds = [6864]                     # the summary `magician prove` keeps; the proofs themselves are in proofs.tsv
[rights]
state = "cleared"                   # unreviewed | cleared | denied: a person's call
[mark]
sign = true                         # `release` signs the textures first (mark.md); "public" for the public mark alone
[ingame]
pass = ["lash_angles", "lash_motion"]   # the scenarios an in-game pass of this mod runs
[regions]                           # optional: names for parts of the hero, for `magician camera` (camera.md)
hat    = "hat|crown"
mirror = { see = "mirror_glass", keep = "dark" }   # films are watched for it lighting up
```

`new` writes that shape. `init` writes a subset: slug, name, hero (or a comment when none is decided), `paks`, `addon` when the folder is an addon, `[target]` model only, `[proven]`, and `[rights] state`. The full key table — including keys neither writer emits — is `KEYS` in `crates/magician/src/manifest.rs`. The rest a mod may carry:

- `[mod] kind` (identity kind where it is not the default model replacement, e.g. `"weapon"`), `with` (extra addons a `release` builds alongside), `scenes` (hero-page scene patches)
- `[target] material`, `part` (a material or part instead of a whole model)
- `[proven] evidence` (where a recorded proof's pass lives)
- `[identity] name`, `voice` (a declared new character or voice identity; a treatment of existing lines is not one)
- `[rights] policy`, `notes` (a person's call, never an agent's to set)
- `[mark] key` (the maker's-mark key, else `[mod] author`)
- `[fair_play] notes` (anything that changes the outline, and why it earns its place; enforcement itself is a policy-file setting, see `magician policy`)
- `[authoring] tools`, `inputs`, `steps`, `outputs`, `pins` (what the sources were made with and from)
- `[ingame] holder` (the seat name its sessions use), `map` (default `new_player_basics`), `quick` (the short-check scenarios `reprove` runs when an update touched nothing under the mod)

## Proofs and owners

`proofs.tsv` beside the `mod.toml` is the proof ledger: one row per file per proof — build, date, proof, owner, file, crc32, sha256, evidence, evidence_sha256 (the header in `crates/magician/src/proofs.rs` owns the columns). Read it; never edit it. `[proven] builds` is only the summary `magician prove` keeps.

Two owner mechanisms, often confused. Install's owner is `--mod`, else the folder the pak sits in — that is what `uninstall --mod` and the ledger use. Patch day groups installed paks by the mod.toml: its slug with `-` as `_`, plus `[mod] owners` for paks or scenes installed under their own names. They can differ (`maid_lash` against `maid-lash`); `install --status` shows the install side, and `check`'s stderr names the files it used.
