# Changelog

Newest first. Each release says whether the lint rules, the grading rubric or the built-in policy changed, since that is what `magician update --check` tells you to re-run `lint` and `grade` for. The measurements behind each judgement change are in [docs/research/rule-calibration-6871.md](docs/research/rule-calibration-6871.md).

## Unreleased

- `tools/s2v-patches` adds staging tools to the Source 2 Viewer build `tools/s2v_mcp.py` runs. `place_model` puts a mod's model (its pak mounted ahead of the game's files) into a map, lit and shadowed by the map. `pose_model` holds it on a frame of a clip with chosen body groups, `place_light` adds real-time barn, omni2 and rect lights from entity keyvalues, and `remove_staged` clears them. A gallery shot can now be staged in the map instead of composited over a plate. Lint rules, rubric and policy unchanged.
- `magician build` and `release` pack a material's texture only while a live material names it. When a material changed a slot (a constant became an image, an image's settings changed), the slot's earlier texture stayed in the build tree beside the new one and shipped as an orphan (M031); it is now left out and listed as a material texture no live material names. Lint rules, rubric and policy unchanged.
- A scenario can hold a mouse button like a key: `@down mouse1` / `@up mouse1` (and `mouse2`) hold the trigger across later directives, and it is let go when the script ends however it ends. Before, `@down mouse1` stopped the scenario with "no key named 'mouse1'".
- **New deep lint rule M171.** Warns when a finger's middle joint bends backward beyond the matching stock clip. Reports the joint and frame for review.

## 0.5.0 (2026-12-06)

- `magician dump` checks `.vtex_c` before reading a texture header, so a compiled vector image (`.vsvg_c`) prints its SVG and a plain-text resource (`.vcss_c`, `.vjs_c`) prints as text.
- `source.py` keeps a listing's replaced bundle previews served at their original URLs so `--previous` checks stay green when switching to curated `pictures`.
- `publish.py` keeps the first bullet of a release's changelog section after `source.changelog_section` began stripping the version heading.
- **New lint rule M074 svg-path-unsupported (error).** A Panorama vector image whose path data draws an elliptical arc can fail to load on one build and not the next (the game checks the arc's flags against a stale error number: `Unable to parse SVG`, seen on 6897), and where it loads the arc is not drawn. Quadratic curves load but are not drawn either: a warning. Re-run `lint` on mods that ship `.vsvg_c` images.
- **Judgement changed in the grading rubric (rules 3.2.0).** A new kind, Weapon: a mod declared `[mod] kind = "weapon"` that changes nothing of the hero beyond his weapon is graded on the weapon's own parts (the weapon, its card, its fire effects, its shot sounds), not as a Costume or a Variant. A declared weapon that ships more is graded by what it ships, and the evidence names what.
- `magician pack --only PATH` cuts a smaller mod out of a bigger one's pak: the files named, and everything they reference that the pak holds.
- `magician session qa --without OWNER,... --restore` films with other mods' paks taken out for the pass and put back at the end, so a weapon mod can be proven over vanilla while its parent skin stays installed.
- A session's hand-back answers for the slots it touched: another mod installed meanwhile into a slot of its own is reported, not a failure, and a failed hand-back releases the seat instead of keeping it.
- A mod in a source can carry its own `pictures`, shown on its page and in DMM in place of the bundle's previews. New pictures need no new release, and DMM offers no update for them.
- A listing gives DMM its first four pictures, the four DMM fetches, and the description's sentence on how the pictures were made numbers those four. The page still shows every picture, each with its badge, and no longer repeats the sentence.
- Release notes no longer start with a line naming the release: DMM's history shows the version and date above them. Notes already in a published history lose the line on the next run.
- The content revision covers an optional mod's default (`preselect`), as DMM does: a changed default under the same release and revision would fail every player's refresh.
- A source spec can carry `description`, one plain line up to 300 characters, which DMM's source directory shows under the source's name.
- A mod that is coming can have its own page. An `upcoming` entry with an `id` and a `page` (its copy, simple HTML like a mod's page) gets a page at `<id>/` with its picture, its tagline, its copy, its links and the button that adds the source; its DMM listing says the same copy, its videos and how its picture was made, and points at that page. Released later under the same id, the mod's own page takes the address over. The front page's card links to it, and the sitemap lists it.
- A mod's tagline opens its DMM description, once, whether or not its page copy opens with it (DMM has no place for a tagline), and a mod's page no longer says it twice: the header says it and the copy below does not.
- A pak given where a mod belongs (`magician check pak10_dir.vpk`, and every command that takes a mod's folder or `mod.toml`) is named as a pak, with the folder to give instead and `magician lint` for the pak alone, not reported as a manifest that is not UTF-8.
- The mod source says how each picture was made. A preview in `bundle.json` takes `made` (`game`, `viewer`, `tools`, `sfm`, `blender`, `render`, `drawn` or `ai`) and `edited`; the pages show it as a small badge on the picture and the card, in its alt text and in the structured data (`caption`, and the IPTC `digitalSourceType`), and the description DMM shows says it in one sentence, since DMM shows pictures without badges. A value outside the list is refused.
- A mod's video links are a Videos section of its description, so DMM shows them too, not only the page.
- A ranked-safe skin's grade label says `· ranked-safe`, as a freeform one says `· freeform`.
- `magician bundle --target divine` writes a Divine Skins upload kit from the same `bundle.json`.
- **Judgement changed in M111 (and every rule that reads the hero's skin).** A material that extends Valve's body material and keeps its name (`lash_body_ext`) is the hero's skin, so a skin's own cut-away shins no longer read as floating parts. Re-run `lint` on skins that add to the body.
- An in-game session refuses to film when the mod's own pak is not the installed one (`--as-installed` films it anyway), so a proof can no longer be recorded against bytes the pass never saw.
- The harness waits, typing nothing, while a person has another window in front, and types no key into it: a command cut off part-way is wiped and typed again.
- `@clean` and `@hud` in scenarios: frames with no HUD at all, the health dial included. The stock `angles` and `motion` passes use it.
- `magician pack` takes several folders and paks and merges them into one (a path two hold with different bytes is refused); `magician unpack` takes a pak apart into a folder. Folding an add-on pak into a release no longer needs a hand-written extractor.
- `film.py render` and `make` build the cinema pak themselves when it was built on another game build or for other scenes.

## 0.4.0 (2026-11-27)

**Judgement changed in the lint rules (91 rules, revision 9) and the grading rubric (M152 is fair play).** Run `magician index` once on each build, then `lint` and `check` on every mod.

### Judgement
- Rules calibrated on Valve's own content and 144 community mods, with what could be settled seen in game on 6880. Valve's files lint clean; on the community corpus, broken skins fell from 78 to 61 of 83.
- **Hero model contract (M062):** compares the model's game data and animation references with Valve's model. It names the A-pose, a missing or misplaced health bar, silent footsteps and a moved camera. Lost bones and lost attachments are judged by who still uses them, and camera attachments must match Valve's exactly.
- **Errors only for what breaks in game:** missing files nothing reads, old AnimGraph 1 references, fonts in a pak, harmless copies of Valve's files, and looks such as albedo and hair coverage are warnings now.
- **New rules:** outdated HUD layouts that crash or blank the HUD (M042), sound format (M065, a note), effects nothing plays (M084), another hero's files (M092), dropped cloth or ragdoll (M160), material settings the shader ignores (M150), a changed material shader (M151), material flags as fair play (M152), error-material draw calls (M153), and which compiler built a file (M170).
- `drift` blames only what a patch moved, never a mod's own choices.

### New
- `magician csdk` describes the installed CSDK: version, binary sets, the game build its files come from, and known gaps. `doctor` flags the ones nothing works around.
- `magician material` inspects, diffs, exports, applies and verifies materials, including Valve's.
- A `look` scenario films a mod's hero from four sides in three lights.
- The store's front page leads with an Add to Deadlock Mod Manager button.
- `install --status` lists paths that installed paks share, and `doctor` checks `gameinfo.gi` against the stock file.

### Fixed
- `build` no longer breaks the CSDK launcher's Create VPK, and `pack` refuses paks over 2 GiB.
- 37 rough edges found by running every command on 20 community mods: wrong counts, dead-end messages, slow cold lints on large paks, help text, and MCP tools (now 19).
- The in-game session learns the hero's abilities on 6880, and hands back a test pak cleanly.

## 0.3.0 (2026-11-27)

**Judgement changed in the lint rules (revisions 4 and 5).** Re-run `lint` and `check` on every mod with a replaced model.

- A moved attachment that stays near the body is a warning with the distance. Lost and reparented bones are judged by what hangs on them.
- The fair-play labels are now ranked-safe and freeform. Scripts keep reading `fair_play.state`.
- `mesh --fairplay` draws a view as lit and as fair play tests it, from one camera.
- `patchday --verify-engine` catches an engine replaced within a build.
- A first `check` says plainly that you can stop at lint; `rules <code>` shows one rule.
- Findings files keep each finding's severity.
- CI and release workflows moved to current GitHub actions.

## 0.2.1 (2026-11-26)

**Judgement changed in `check`.** Re-run `check` on mods proven on the installed build.

- A proof no longer hides a contract that broke between builds, and `prove` refuses to record one past such a break.

## 0.2.0 (2026-11-26)

**Judgement changed in the lint rules (81 rules, revision 3).** Re-run `lint`, and `magician index` once per build.

- Rules measured against Valve's 43 heroes and 75 community mods. Where a rule flagged how Valve itself builds heroes, it now measures against Valve. False alarms fixed in the fair-play rules M062 and M063.
- M124 judges only what can be shot. New note M091 says when the shared-file check couldn't run.
- `check` groups warnings by where a player meets them. `install --status --json`.
- `magician new` works in an existing folder, `cloth` reports how each chain moves, and the top-bar card check, turntable sheets and mesh JSON silhouettes are new.

## 0.1.0 (2026-11-25)

The first public release. **Judgement changed in the lint rules (80 rules, revision 2), the grading rubric (3.1.0) and the policy.** Re-run `lint`, `grade` and `check` on every mod.

- **Judging:** errors mean the game won't load or play something, checked against Valve's own content (`magician corpus`) and the game's log (`magician witness`). Fair play is a label and is enforced only when a policy asks. Grades describe what a mod makes its own and don't rank it. Every judgement number lives in a policy file.
- **Proof:** a proof belongs to exact bytes on a build. `check`, `patchday`, `drift` and the mod source all ask it of the bytes they judge.
- **A mod is a folder:** `new`, `init`, `check`, `diff`, `doctor`, and commands that need nothing after the verb inside a mod's folder.
- **Patch day:** `patchday` and `reprove`, with rig and engine sidecars that name renamed bones and engine changes.
- **The game, driven:** `session`, `witness` and the film kit, bound to the seat that launched the game.
- **Publishing:** `scene`, `bundle`, `source` for Deadlock Mod Manager, and `publish nexus`.
- **For scripts and agents:** one meaning per exit code, `--json` with schemas, strict options, `update`, an MCP server and Agent Skills.
- **Platforms:** Windows and Linux, including compiling under Wine.
- **Foundation:** native readers for VPK, KV3, textures, meshes and cloth, all fuzzed; a safe install ledger; the maker's mark.
