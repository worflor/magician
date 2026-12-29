# Releasing a mod: one zip

A release is one zip, and the same zip goes everywhere: the woflo.dev store and any Deadlock Mod Manager source serve
it, a player can copy its paks by hand, and Divine Skins takes it as the upload. `magician bundle package/bundle.json
--zip` builds it.

```
<Zip>/                  one top folder, named like the zip
  pak14_dir.vpk ...     the paks
  README.md
  README.txt            the same text without Markdown marks (Windows opens .txt on a double-click)
  CHANGELOG.md
  previews/*.png|jpg    the pictures, in the spec's order
  hero-page-scene.vpk   only with a full hero-page scene: its data, for the README's pasted block (below)
```

Nothing else goes in: no JSON, no checksum file, no script, installer or program, no archive. `bundle.py` refuses to
write anything else, the store's `check` fails a release zip that holds more, and so does `source.py`.

A mod a player picks one version of, such as a skin in four colours, is one release of several zips, each made like this
one with the same readme, changelog and pictures: the spec's `choice` names the versions and each mod says its `zip`
([One listing, several versions of the mod](mod-source.md#one-listing-several-versions-of-the-mod)).

The readme has to describe that zip. `bundle.py` refuses one that still sends the player to the old folder layout
(`mod-interchange.json`, `mod.config.json`, `SHA256SUMS`, DMM's Open export file, a pak under `files/NNNN-.../`), names
a `pakNN_dir.vpk` the release does not carry, a Deadlock build other than the spec's `game_build` or a Version other
than its `release`, or still holds the line `magician new` leaves for you to write. A warning, a description and the
changelog's section for this release are held to the same build; a sentence about a picture may name the build it was
taken on. Write the numbers once, in the spec: `{game_build}`, `{release}`, `{version}` and `{date}` in the readme, in a
page description or in any other text of `bundle.json` (`warnings`, `out`, `zip`) are put in from it. The changelog is
copied as it is. A pak with a lint error is refused too.
For a mod manager, the readme says: in Mods Library, open **Add mods** and drop the zip on it. That
dialog runs the same steps as Divine's Install with DMM button (extract the zip, install every `.vpk`).

The bundle ends with what changed since the last release. It finds the mod's newest earlier zip beside the new one and
compares the paks, however they are numbered now: how many models, clips, materials, textures, sounds, effects and
interface files are different, new or gone. `<zip>.changes.txt`, beside the zip, names every file and what differs in it
(`magician diff`).

`magician release` does the short version of that for the pak it has just made, against the one the pak takes the place of:
the mod's own in the game, or the one that was at `--out`. It says what there is fewer of now, down to a model's cloth, meshes and face shapes, in the
report and as the last line of the run. A forgotten `--with` shows up there; `with = ["my_anims"]` under `[mod]` in the `mod.toml` means nobody has to type it.

## What a rebuild replaces

`bundle.py` records what it put in `out` in `<out>.made.json`, beside the folder. A rebuild replaces the folder only
when everything in it is in that record and unchanged. Anything else (your own pak, a readme you edited there, a
preview's source) is named and nothing is touched. A folder with no record, such as one built by an earlier Magician, is
refused too: if you want nothing in it, move it away or delete it, or give `--out` another folder. The build happens in a
new `<out>.partial-*` folder, so no folder that was already there is cleared. The Divine kit (`--target divine`) is held
to the same.

## Why it holds so little

Divine Skins takes "the .vpk files and readme text or images" and refuses programs, scripts, installers, archives
inside archives, JSON and checksum files ([divine-skins.md](divine-skins.md)). Its review turned an earlier zip down for
carrying `mod-interchange.json`, `mod.config.json` and `SHA256SUMS.txt`.

None of those files was ever read from a zip by a mod manager. DMM (main at 7572548) extracts an archive and takes every
`.vpk` in it, at any depth, on both its install paths:

- a mod source's install (`queue_download`, `download_native_artifact`, `ArchiveExtractor`, `find_files_recursive(..,
  "vpk")`); a `components` plan names each pak by its path inside the zip;
- Divine's Install with Deadlock Mod Manager button (`install_sources.rs`), which fetches the file from Divine's CDN,
  checks its size and sha256 against Divine's manifest and adds the paks as a local mod.

Hashes, sizes, version, changelog and pictures come from the mod source's JSON on both, and DMM numbers the paks
itself. `mod-interchange.json` is read only by DMM's manual import wizard.

## What the zip no longer says, and where it went

`bundle.py` writes `<zip>.release.json` beside the zip, never in it: the release, build, date and game build, each
component (id, name, description, load order, optional, its pak with sha256 and size, category and hero when the mod
has its own), the previews, and the zip's own name, size and sha256.

- **The store** records a release from it: `store.py record --mod <id> --zip <zip> --baseline <baseline.tsv>` finds
  the facts beside the zip (or `--release FILE`), checks every pak in them against the zip byte for byte, and writes the
  manifest entry. From then on the manifest is the record, and `store.py check` checks the zip against it.
- **A mod source** (`source.py`) reads each mod's pak from the spec: `pak` (a path under the zip's top folder, with the
  `sha256` and `size` to check it against, which is what the store's replay passes) or the mod's files' names.
- **Divine**: `magician bundle <spec> --target divine` writes the page kit (listing, thumbnail, gallery, description)
  and names the release zip as the file to upload, with its size and sha256. It refuses when the release zip is
  missing or was built from other paks than the spec names.

Zips built before this (paks under `files/NNNN-<id>/`, a `mod-interchange.json`) are still read by the store and by
`source.py`, so the store's release history replays as it is.

## A hero-page scene: the pak first, the rest pasted

A release carries no script file. The scene goes into the pak as far as a pak can take it, so every player gets it by
default. What only the page map's own entity lump can hold (its lights) is an optional extra: the full scene, built on
the player's machine from a block they paste.

What a pak itself can carry, measured on Viscous on build 6909 (Lööps Viscous 1.0.3, loops-viscous
`source/showcase/hero_bone/build.py`; Maid Lash 1.0.5, `source/showcase/heropage_pak.py`):

- **Props on a bone only the hero page shows.** The props are skinned whole to a bone the hero's skeleton has and no
  clip animates (Viscous: `root_attachment`; Lash: `attachWorld`), authored at 1/10000 size. The hero-page clip
  (`ui_hero_select`) gains one scale channel that holds that bone at 10000. Every gameplay clip, the reference pose and
  the rest pose hold it at 1, so in play the props are a speck at the feet. Authored small, not given a scaled bind: a
  scaled bind writes the scale into the rest pose, and anything that falls back to it (a ragdoll's loose bones) would
  draw them full size. Cost on Lööps: one bone, one draw call, +8.5% LOD0 triangles, props in LOD0 only. Every panel
  that draws the hero on `hero_ui` plays that clip, so the props would show there too, placed for the hero page's
  camera. On 6909 the hero page is the one seen to: the hideout (the main menu) draws the hero on the gameplay graph,
  props at speck size, and its Play page (the mode select, reached by the hideout's Play button) draws no hero (both
  filmed 2026-12-11 with Lööps and Maid Lash). The client also has a ScenePanel on map `ui/hero_select_b` for the
  queue, not filmed, since that takes a real queue. The match-start reveal and the post-game screens draw no 3D hero
  (the team-reveal maps are gone; the post-game panels play rank particles).
- **Page-only props by path.** A prop the hero-page map takes from the main pak (Viscous's `viscous_bg`) is replaced
  like any model and costs nothing in play.
- **The map's own models by path.** A loose file in an addon pak at the path of a model inside the hero-page map
  (`maps/ui/hero_prefabs/<hero>/worldnodes/...`) wins over the map's copy.
- **Not the lights.** A loose entity lump is ignored: the page keeps Valve's lights and their colour. Light painted into
  our own textures is the stand-in (Lööps paints its window onto the wall, self-lit through a mask).

**The full scene, pasted.** A spec's `scenes` entry is a scene patch (`magician scene make`: scene-patch.txt and
files/, only our files) with the hero and a sentence, `about`, on what the full scene adds. `bundle.py` builds each
against the author's game (`tools/scene_block.py`) and:

- puts our files into the zip as `hero-page-scene.vpk`, every path under `scene/`. It is a .vpk, which Divine takes;
  it is not a `pakNN_dir`, so a mod source never installs it; and a mod manager that installs every .vpk of a zip as
  an addon (DMM's Install with DMM from Divine) gives the game nothing it would load;
- appends "The full hero-page scene (optional)" to the README: two blocks of Windows PowerShell 5.1 to paste, install
  (58 lines) and undo (15). Install finds the game (`$env:DEADLOCK_GAME`, else Steam's library list), builds the map
  from the player's own `maps/ui/hero_prefabs/<hero>.vpk` and the scene data (every stock file, ours over them, in
  Magician's VPK layout, by a small C# class through `Add-Type`) and writes it to
  `citadel/addons/maps/ui/hero_prefabs/<hero>.vpk` only when its sha256 is the scene the author tested; a changed
  map writes nothing. Undo removes that file when it is the scene, and leaves anything else there. Nothing is
  downloaded and no Valve file is changed. README.txt keeps the blocks as written;
- records each scene's hero and sha256 in the release facts (`scenes`, `scene_data`).

A patch whose `keep` lines miss a file of the stock map would make the pasted block build a different scene from the
patch's, so bundle refuses it; so it does a patch that no longer builds its tested result against the game.
`magician scene` still makes, checks and installs patches on the author's own machine.

Lint judges the bind pose, where the props are tiny, so expect its seam and mip warnings on them; fair play is
unaffected (the hitboxes are Valve's).
