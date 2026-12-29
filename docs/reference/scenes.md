# Shipping a hero-page scene

Shipping only your own part of a scene and building the rest from the player's game.

A skin's hero-page scene is a map, `maps/ui/hero_prefabs/<hero>.vpk`, and it is mostly Valve's: of Maid Lash's 25 files, 22 are Valve's compiled map byte for byte. What is ours is the entity lump (the lights), a shadow-card model and, for Lash, the showcase model. Shipping the whole VPK would hand out Valve's files, so `magician scene` ships only ours and lets the player's own game supply the rest.

A **scene patch** is a folder: `scene-patch.txt` (the target map and, for every Valve file the scene keeps, its CRC) and `files/`, holding only our own files at their paths inside the scene. The stock map comes from the Deadlock on the machine, every Valve file it keeps is checked against the CRC the patch was made with, ours are added, and the scene VPK is written. An author does that with `magician scene`; a player pastes a block from the release's README, which does the same with nothing to install.

```
magician scene make <scene.vpk> --out <patch dir> [--mod NAME]   author: split a built scene into a patch
magician scene check   <patch dir>                               does this game's stock map match the patch? (reads only)
magician scene compose <patch dir> --out <file.vpk>              build the scene somewhere, install nothing
magician scene install <patch dir> [--mod NAME] [--force]        compose, then install it as `install` would
```

`make` is for the author. Every file of the scene that is byte-identical to Valve's at that path becomes a `keep` line (a CRC and a size, no bytes); every other file is copied into `files/`. Nothing Valve-made is ever written into a patch, and `magician bundle` checks that again when it assembles a release.

`compose`, `check` and `install` build the scene on the machine they run on. They read the stock `game/citadel/maps/ui/hero_prefabs/<hero>.vpk`, not the addons copy, and they refuse, writing nothing, when it is not what the patch expects: after a game update the message lists the files that changed or went missing and says the patch needs a new release. That is on purpose. A scene built on a changed Valve map could light a room that no longer exists. They also refuse a patch whose own files do not match the manifest's CRCs, and a composed scene whose CRC is not the `result` the author proved (`--force` writes it anyway); the pasted block refuses it too. The result is deterministic (the entries are sorted), so composing the same patch on any machine gives the same bytes, and the patch records the CRC of the scene its author proved so `compose` can say "identical to the one the author proved".

`install` goes through the same code as `magician install`: the seat check while the game runs, the ledger, the `gameinfo.gi` backup, and one slot per hero, so it will not overwrite another mod's scene without `--force`. Run `magician uninstall maps/ui/hero_prefabs/<hero>.vpk` to take it out.

A release holds no patch folder and no installer, so a store, DMM and Divine Skins take its zip alike: our files go in as `hero-page-scene.vpk`, and the README has the block that builds the full scene from them. What of a scene a skin's own pak can carry (props on a bone only the hero page shows, page-only props and the map's models by path; not the lights) is in [docs/reference/release.md](release.md), with how the block works. `magician scene` stays for building, checking and installing a patch on the author's own machine. The patch format is documented at the top of `crates/magician/src/scene.rs`.
