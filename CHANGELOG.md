# Changelog

Newest first. Each release says whether the lint rules, the grading rubric or the built-in policy changed, since that is what `magician update --check` tells you to re-run `lint` and `grade` for. The measurements behind each judgement change are in [docs/research/rule-calibration-6871.md](docs/research/rule-calibration-6871.md) and
[docs/research/rule-calibration-6965.md](docs/research/rule-calibration-6965.md).

## Unreleased

**Judgement changed: lint rules (115, revision 15).** Rubric (3.6.0) and built-in policy as in 0.15.0.

- **New lint rule M185 (`clip-bone-thrown-hidden`) catches bones thrown far from bind while scaled near zero.** A compiled clip that moves a bone past 500 units while its own or an ancestor's scale is under 0.05 (seen on 1 of 13,021 stock clips on build 6965, at 16,866 units) is reported with its bone, distance, scale and frames.
- **Fewer false positives on M147 and M111, sharper messages on M073, M090 and M117.** M147 skips flat single-colour textures (such as the compiler's 4x4 inline constants), which have no variation to shimmer; M111 measures the area-weighted share of a shell lying against its substrate so hanging parts anchored at one small end (tassels, tufts, buttons) are told apart from resting shells; M073 names the nearest power-of-two size and M090 and M117 state the fix.
- **`magician sign` refreshes a mark weakened by later edits without `--force`.** When a previously signed source changes and its detected strength (`z`, `ln_e` or public `z` under v2) drops below 75% of what `magician.signed` recorded, `sign` lays a fresh mark instead of reporting `already`; minor edits that hold above 75% stay `already` while preserving the original signed baseline in the manifest.

- **The live camera keeps its place round the hero and measures what it sees.** Cue-T's old predictor, latch and rescue tiers are replaced by a spherical coverage core that measures sightlines, wall room and two-hero framing directly against the map, pulls in ahead of walls, lets thin posts pass only with clear camera wall room, cuts cleanly instead of crossing laterally through a wall (`wall_crossed`), and shrinks the director from 5,504 to 2,496 bytes. Its default angle scorer (`net_v9`, `CueT40_DistillL`: 28,059 immutable weights in `.rodata` distilled from a 3-model ensemble, zero bytes added to `CueT`, zero heap allocation, algebraic `f32::sqrt` activations with no `exp()` or `tanh()`) scores a 40-feature scale- and FOV-invariant view descriptor (`extract_view_features_v9`, live `body_sightline_clearance`, 6-ray hero silhouette, 2-ray lower frustum clearance, `ROOM`-calibrated `wall_hug_risk`, and 2-bit `BelnapF4` support/conflict state) through a semantically monotonic, raytrace-calibrated clarity gate over a strictly positive softplus style branch. Solo shots without an explicit side keep behind-the-hero bias (`>= 1.05`) while combat shots relax it smoothly by fight weight for two-shot framing. `plan::review_with_cuts` skips intentional `cut = true` boundaries when checking wall crossings so `sight` no longer flags clean live cuts as flying through walls. `distilled_v8` (488 bytes) and `collaborative_v8` remain intact for compatibility.
- **Better `looms` retakes and clearer retake verdicts in `cinema/look.py` and `ingame/mod_session.py`.** When a `looms` retake's `+100°` flip finds nothing worth filming, `look.py` measures the bearing at the moment the flaw began and tries the mirror `-100°` side; `mod_session.py` prints and appends a keep-vs-review verdict after judging the retakes.
- **Stack-resident BVH traversal in `geom`.** `Bvh::ray`, `ray_all`, `nearest`, `query` and `pairs` use a safe stack-resident buffer (depth up to 32, spilling to the heap only for deeper trees), avoiding per-query heap allocations during map queries.
- **Live shots keep teammates out of fight framing and preserve cuts in written scenes.** Recordings (through Boon) and headless `@take` runs carry team numbers (`m_iTeamNum`) into `magician sight`, and mid-shot cuts emit `cut = true` so `cinema/scene.py` holds and jumps cleanly instead of interpolating across the cut.
- **`camera home` checks headroom, level continuity and mid-path sightlines, runs about a third faster, and can render clay previews (`--pictures`).** Tall heroes are checked up to their crown against overhangs, ground legs check intermediate ground against pits, paths are judged by their tightest stop rather than an average that hides a tunnel, elevated spots stay on their level when open ground exists there, and a cramped floor beside an open yard is recognised as worth moving for.
- **Structured JSON output across every remaining CLI command and MCP tool.** `new`, `pack`, `unpack`, `kv` and `sign` now support `--json` (`magician.new/1`, `magician.pack/1`, `magician.unpack/1`, `magician.kv/1`, `magician.sign/1`), `init` and `patchday` include actionable `next` hints in JSON, `magician camera ... --json` emits `magician.error/1` on usage and reader failures, and all 35 tools in `mcp/server.py` return structured JSON.
- **A light lint no longer calls an M183 allowance unused.** That rule only runs deep, and the list of those had left it out.
- **Docs brought up to date:** grading without Source 2 Viewer, `mod.toml` as full TOML, and Linux as a platform.
- **`magician rubric` names the Weapon kind**, and `magician help` describes `specimens` correctly.

## 0.15.0 (2026-12-29)

**No judgement changed: the lint rules, the grading rubric and the built-in policy are as in 0.14.1.**

- **`check`, `grade` and `footprint` take about two seconds, not twenty.** To find out which files are a hero's, every name in each of
  their abilities was looked for from the top of the game's whole abilities file. That file is read through once now, and the
  answers are the same.
- **`magician init` takes the download in a folder.** With one zip there and no pak, it used to say how to ask. Now it takes the
  paks out beside it, so `init` and then `check` work on a mod as it was downloaded.
- **A release says what it lost.** A pak built without one of its `--with` folders lints clean and grades fine, and nobody
  noticed that a coat had no cloth any more until somebody watched it. `release` now holds the new pak against the
  one it replaces and names what it has fewer of: files, meshes, cloth, face shapes, hitboxes. `session up --pak` says the
  same before it launches the game, and `magician diff a.vpk b.vpk --gone` for any two.
- **A bad shot is filmed again while the game is still open.** `session film` used to leave the films for `down` to look at, so
  each retake cost another launch. It now looks at them right away and films the bad ones once more from a better place
  (`--retakes N`, 3 unless you say; 0 for none). A shot that already had the best place there is isn't filmed twice, and neither is one
  whose background is a row of identical windows, which used to pass for a camera in the wrong place.
- **`motion` hangs the hero from a rope and a zipline too.** Those clips have none of the weapon's own over them, so a mod that
  changes what the hero carries can go wrong there and nowhere else.
- **A mod that is in the way of a proof is named with what to do about it.** When taking `pak10` out would make the proof
  count again, `check` and `doctor` say so, and `check` gives that as the next step ahead of another pass in game.
- **A film that won't fit on the drive is refused before it starts.** `session film` works out what a list of shots needs, and
  `session up` wants 1 GB free. A drive that filled up used to cut the last film short, and the run said it was filmed.
- **A film that was cut off is filmed again, and the others are still looked at.** One film that couldn't be read made
  `camera seen` give up on all of them.
- **A hero in the forecast stands the way they do in the game.** They were held in the first frame of one idle, looking level.
  Somebody who looks 30 degrees down is bent well forward, and a camera placed on the side of their face found their ear. The take
  says where they look, so everybody is now bent to it with the hero's own aim clips, and a shot has to work through the whole of
  their idle and of the one they fall into when left alone.
- **A film from the right place is no longer called wrong** when the picture has a lot of level lines in it. It used to be filmed again for nothing.
- **A shot no longer needs a camera.** Say what it is of (`dash beat=dash dur=4 see=upper from=front`) and Magician puts a
  still camera where it can be seen, back far enough for everywhere the hero goes.
- **`session film` films from the places it finds.** It used to say that a typed camera was behind a wall and film the wall.
  The list it filmed is `film/shots.txt`, with your own lines kept in it, and `--as-typed` films those.
- **A shot is judged by its worst moment.** A dash that ended with the hero half out of the picture passed, because most of
  it was fine. `from=left` and `from=right` now give a side view instead of the front quarter, and `clip=NAME` on a shot
  line poses the hero as they are by then.
- **`camera home` finds the hero a better place to stand:** one that can be filmed from more sides, with room for the
  dashes and runs in the plan. Write `home near X Y Z PITCH YAW` in a plan and a session does it by itself
  ([camera.md](docs/reference/camera.md#a-place-to-stand)).
- **The live camera frames the hero it is given.** Cue-T framed everybody as if they were the size of the average hero, so a small one
  with a long tail was cut off, and it slid into a hero who stopped running. It now stands back until all of them fits, stops when
  they stop, and takes `--size` and `--from`. A shot opens with the camera at rest.
- **A session no longer films the old skin in place of the one you gave it.** `session up --pak new.vpk --as pak30_dir.vpk`
  with the mod already installed in pak14 played the installed one, since the lowest pak number wins, and nothing said
  so. `up` now refuses before it launches and names the slot to use.
- **A cream coat is no longer taken for the pause banner.** A pass could end with "FRAMES FAILED" because of two or three
  sharp cream pixels on a hero standing where "GAME IS PAUSED" is written.

## 0.14.1 (2026-12-29)

**No judgement changed: the lint rules, the grading rubric and the built-in policy are as in 0.14.0.**

- **The Linux download starts on any Linux since 2018 again.** From 0.13.0 on it needed glibc 2.43, which most systems
  don't have, and stopped with "version `GLIBC_2.43' not found". It is now built against glibc 2.28, whatever the machine
  that builds it runs.

## 0.14.0 (2026-12-29)

**No judgement changed: the lint rules, the grading rubric and the built-in policy are as in 0.13.2.**

- **A release can sign for you.** With `sign = true` under `[mark]` in the `mod.toml`, `magician release` puts your mark
  into every addon's colour sources before it compiles them, and names each file it writes. Without
  `MAGICIAN_MARK_SECRET` it is refused before anything is compiled. `sign = "public"` needs no secret. A mod that was
  signed once and says neither is told at the end of a release which sources have lost their mark
  ([mark.md](docs/reference/mark.md)).
- **Signing is five to eleven times as fast, and signing again takes seconds.** A skin with 55 colour sources took
  nearly ten minutes and takes 51 seconds, then 4 when nothing has changed. Every byte it writes is what 0.13.2 wrote.
- **`sign` says why a texture has no mark:** the mark keeps off it on purpose, there is too little in it to hold one, or
  the file needs fixing. The second gives the numbers, so a limit of the mark no longer reads as a fault in your art.
- **A release records which models it shipped.** Their bindings go in a `magician.signed` beside the pak, made from the
  pak itself, and `verify` says whether a mismatch is the model they were recorded from or a changed one.
- **A pass can be proven after its paks are out.** `session qa --restore` took the pak out before anybody could look, so
  recording the proof meant installing it again. The session now keeps what the pass filmed, and `reprove accept`
  records that. Somebody still has to look first ([proofs.md](docs/reference/proofs.md#a-proof-belongs-to-bytes)).
- **`check` names the mod in the way of a proof.** When another installed pak wins some of a mod's files, `check`,
  `patchday` and `doctor` say which pak, whose it is and which files. They said only that a digest differed.
- **A bundle says its build and version once.** `{game_build}`, `{release}`, `{version}` and `{date}` in the readme, a
  warning or a page description are put in from the `bundle.json`, and a text that names another Deadlock build is
  refused ([release.md](docs/reference/release.md)).
- **A bundle ends with what changed since the last release:** the models, clips, materials, textures, sounds and effects
  that are different, new or gone, with every file in `<zip>.changes.txt`.
- **One listing can offer several versions of a mod.** A skin in four colours is one listing with a choice in it. The
  `bundle.json` says which of its mods a player picks one of, `bundle --zip` writes a zip for each, and a mod source asks
  for the version in Deadlock Mod Manager and on the mod's page, so nobody downloads the other three. Each version is
  proven by itself ([mod-source.md](docs/reference/mod-source.md#one-listing-several-versions-of-the-mod)).
- **`session film` finds the stage its shots belong to.** After a pass with more than one `.stage`, it timed every shot by
  the last one, and stopped with a traceback when a shot named a beat of another. It uses the newest stage that has the
  shots' beats, and names the beats when none has.

## 0.13.2 (2026-12-28)

**No judgement changed: the lint rules, the grading rubric and the built-in policy are as in 0.13.1.**

- **`magician sign` marks glass.** It kept away from every see-through pixel, when only the edges need the room, so a
  material that is see-through all over went unsigned. Evenly see-through art now takes both marks, and its edges keep the
  margin they had.
- **The line for the game moves at once.** On Windows, a session that got the seat could stay first in line, and hold up
  whoever was next for as long as a minute.

## 0.13.1 (2026-12-28)

**No judgement changed: the lint rules, the grading rubric and the built-in policy are as in 0.13.0.**

- **Windows can tell what the programs are.** `magician.exe` and the headless host had no name, author or version in their
  Properties, and Defender twice took a fresh local build for a threat on a guess. They now say all three.
  [Setting up a machine](docs/reference/setup.md#what-each-part-needs) says what to do if it happens to a build of yours.
- [The showcase](docs/SHOWCASE.md) prints both skins as they are today, on build 6965, and [Cue-T's page](crates/cuet/README.md)
  starts with what it does.

## 0.13.0 (2026-12-28)

**Judgement changed in the lint rules (M183 and M184 are new, and M182 also weighs a sound as an ear does), in the grading
rubric (3.6.0, one more fair-play check, which only warns) and in the built-in policy (`sound_ear_db`).** Re-run `lint --deep`
on mods that replace sounds or ship normal maps of their own.

- **Grading needs nothing but the game.** `grade`, `check` and `footprint` ran Source 2 Viewer to turn the game's hero,
  ability and sound-event files into text, so without it a mod got no verdict: no kind, no `ranked-safe` or `freeform`.
  Magician now reads them itself, with the same footprint for all 43 playable heroes.
- **A mod that isn't linked into the CSDK says how to link it.** `build` and `release` named the folder that wasn't there
  and stopped. They now give the command.
- **A shot that names no hero is of one who is there.** On a match recording it took the first hero by name, who might not have
  joined yet, and failed. Now it takes the first who is there for the whole shot and says which; a hero who is named and
  absent is refused with who is there instead.
- **Your secret's mark survives a crop or a turn.** With `MAGICIAN_MARK_SECRET` set, the second mark is now Mark v2, laid
  over the public one: `verify --forensic` finds it in a cropped or turned copy, where the public mark is lost. Anyone who
  knows your name can still check the public mark, and the new one eases off flat paint, where a pattern would show.
  `--legacy-v1` signs with the old second mark ([mark.md](docs/reference/mark.md)).
- **`magician camera` keeps up with a dash.** A planned move was eased so much that a hero who burst forward ran past the lens. Now it is
  eased as far as it can be without being left behind: on six shots of a running, jumping and dashing hero the old answers had
  something wrong in every one, and the new ones in none. A face it saw 58% of the time in a dash it now sees all of it.
  - A move also goes for the better picture, not only for a clear one, and leaves room on the side the hero faces when they turn.
  - It never cuts through a wall between two moments, and `check` says when a shot you typed does.
  - A found move is saved with every moment it was judged at, where a long one kept thirteen.
- **`see=changed` aims the camera at what the mod changed.** It holds the hero against the game's own, triangle by triangle, by shape and
  by what is painted on them, so nobody has to name a part. A recompile or a renamed copy is no change.
- **`magician camera cover` finds the fewest stills that show all of something.** Each adds the most to those before it, and it says how much has
  been shown and how much nothing can see. `cover changed` is everything a mod drew, from every side.
- **`magician camera compare` says what differs between two films of one take:** with a mod and without, or before a change and after. A
  third film (`--again`) tells a change from the sparks and smoke the game draws anew each time.
- **A run of the game's server is a take.** `@take` in a `headless run` script writes down every hero bone by bone, and `magician camera` takes the run's folder in place of a
  recording. A shot of a cast is judged in the pose of every moment of the cast, where a recording has one still pose standing in, and nothing has to be recorded or launched.
- **Compiled material expressions read as text.** What drives a glow or a scroll was bytes once compiled. `material inspect`, `diff` and `export` now show it for
  any finished pak and for Valve's own materials, `magician expr --vmat` proves it, and compiling the text again gives the same bytes.
  - `material verify` holds each compiled expression to its source, and says when one can divide by zero, isn't a number, or uses a name nothing gives.
  - `magician expr` reads the compiler's whole language and refuses what the compiler refuses. It takes `--json`, and so does `scene check`; agents have both, and `inspect`, over MCP.
- **`magician diff` says what changed.** It named the block that wasn't the same. Now each file has a few lines: the parameter that went from 1 to 2, how far a
  texture's pixels are off, which bones a clip holds elsewhere, a model's surfaces, hitboxes and cloth. `--verbose` and `--json` have them all.
- **`magician cloth` shows what was typed, and what to type.** The way the compiler turns `goal_damping` into what the game uses is worked out exactly, so
  every joint of any finished model shows its `goal_strength` and `goal_damping`, Valve's too. `--zeta 0.35` gives the damping that swings once and settles. M141 says it as well.
- **A target that is only harder to see from an angle is said (M183).** The fair-play silhouette was compared straight on, from five sides. It's now also
  compared from seventeen angles above, below and across, and one that is under the limit only there is a warning. `magician mesh` shows the least of them.
- **M182 hears a swap to a pitch an ear hears better.** A thud made a shriek reads the same on a level meter and is heard far
  louder. Replaced sounds are now also weighed as an ear does (A-weighting), and one heard twice as loud that way counts
  (`sound_ear_db`, 10). None of 71 popular sound mods or the released skins is newly over it.
- **A live camera: `magician camera live`.** [Cue-T](crates/cuet/README.md) places the camera as a take plays, from what has
  happened so far, against the map and the other heroes. `sight` takes a shot marked `"live"`.
- **A hero's normal map made upside down is said (M184).** A map baked with green down, as DirectX reads it, lights the hero's relief from the
  wrong side: stitching looks sunk, grooves look raised. It's told from the map alone, with no mesh or reference. None of Valve's hero maps reads
  that way.
- **`headless check` keeps the game's own scenes across rebuilds.** They were keyed on the program's file, so any rebuild of Magician
  threw away every kept hero. They're now keyed on what plays a scene, so only a change to that does.
- **What a headless server says is evidence too.** When `headless check` hears a complaint about a mod's file that bears out one of
  lint's findings, it is kept in `witness.tsv` as `magician witness` keeps a pass, and `magician rules` counts it.
- **A broken mod is told sooner, and a moved hit area says which way.** When every complaint is about a file the game doesn't have, `headless
  check` no longer plays the game's own scene a second time to rule out chance. A moment whose shots changed now says whether the hit area
  sits higher or lower than the game's.
- **Cloth the body no longer stops is said (M160).** Where Valve's model has a group that collides with the body and yours doesn't, lint says so,
  whether or not the group flutters.
- **`magician build --json`.** One document with what the build did: which compiler and why, what compiled, the compiler's own lines when it didn't, what
  was left out, and the lint run inside. The MCP `build` tool gives it instead of the last lines of the text.
- **The console is read one way.** What counts as a complaint, and what never is the mod's, is one table that both the headless check and the in-game
  comparison read. A response rule's number no longer makes each of them its own warning.
- **A pass knows which stills will miss before the game opens.** `magician camera views` takes a scenario, works out the player's own camera for every still it
  places with `setpos` and `setang`, and names the line of one that will show a wall or an empty street. `magician session` says it before it launches. The
  camera comes from the points Valve put on each hero's model.
- **A pass starts and ends 20 seconds sooner.** It read everything a hero is made of to learn their name.
- **`magician camera` reads a scene's films too.** `seen scene.toml` and `compare` hold what `film.py` rendered against the forecast, and
  `film.py render` and `make` run `check` before and `seen` after by themselves. `make` keeps the frames of a film that isn't good. A shot in a scene
  can say what it is of (`see = "hat"`), is judged by the actor its camera goes by, and one of another take is said and no longer skipped in silence.
- **A camera that goes along with a hero rides softer.** Its path is the calmest one that stays as near to them, so a run or a dash shakes it less,
  and it is kept off walls and people while it is smoothed, where before it was only sent back.
- **`patchday` says what an update taught the game.** It reads the class tables in the game's own libraries, with nothing running, keeps
  them per build (`classes.tsv`), and names every class and field that came or went: particle operators, ability data, animation nodes.
  - It also says when a field the headless checks read is gone, before a server is started.
  - A ray whose answer contradicts itself is an error, where a layout that moved could have read as a hitbox.
- `sign` calls a mod by the slug in its `mod.toml`, including from inside the mod's folder, and reads a `mod.toml` given to
  `--mod` where it used to sign the path in as the name.
- The camera can be aimed at glass. A part that is seen through was left out altogether, so a glass gauntlet had nothing to see.
- A still whose place the game never printed is unknown. It was given the next still's.
- Two bots made before either is placed are both known to a pass.
- Numbers too large for the game are no curve. An effect's curve with one came out as a number that is none, or lost its peak.
- A sound event with a volume that is no number, or one that stands on more than 64 others, is said to be unread. It passed as the same.
- An allowance for a sound's `volume_falloff_floor` is measured where Valve's is 0 dB.
- `material --images` follows a link that leads into a mod, and keeps the images out of git there too.
- In `mod.toml`, a blank that TOML doesn't know (a non-breaking space, a form feed) is said, and a table named `"clip#1"` is not the first `[[clip]]`.
- A glTF index past 16,777,216 is read as itself, and one no index can be is refused.
- An infinite coordinate, a film too narrow to be placed, or a policy fingerprint that isn't plain letters no longer ends the program.
- The MCP server answers a message with no method. A whole number of 400 digits is a plain error everywhere, and an option after a
  `--` is left to the command it belongs to.

## 0.12.0 (2026-12-28)

**Judgement changed in the lint rules (M181 and M182 are new), in the grading rubric (3.5.0, one more fair-play rule) and in the
built-in policy (two new limits). A mod that replaces something of the map's is `fair play not checked`, where it used to read
as ranked-safe.** Re-run `lint --deep` on mods that ship animation clips or sounds.

- **`magician judge` is gone,** and with it a policy's `[accept]` section, `[gate] proof`, `policy --template`, `--no-mod-allow` and
  the MCP tool. `lint`, `check` and `grade` run the same rules, and `init` opens a download. A policy file with an `[accept]`
  section is a usage error that says so. Kinds of file taken without a check are now `[fair_play] unchecked = ["maps"]`.
- **A mod that changes the world is `fair play not checked`.** Magician knew a material from a sound, and not a hero's from a wall's.
  One of Valve's models, materials or textures that is no hero's, no effect's and no picture on the screen is now a kind of its
  own, `world`: invisible walls and clear leaves are a person's to look at.
- **Louder than Valve's is a fair-play finding: M182 sound-cue-boosted (error).** Enemy footsteps turned up to 20 dB were allowed.
  How loud a sound is heard is measured as a whole, its event's level, its parts' levels and its samples, so three small
  raises add up. How far it carries is held to Valve's too.
  - Two new policy limits: `sound_louder_db` (6) and `sound_reach_ratio` (1.1). No allowance waives it.
  - A sound event is compared with everything its bases give it, so a reach or a level changed on an inherited key is measured like any
    other. A sound where Valve's event names none, a second sound for an occasion, a level picked at random and a key set twice are read.
- A zip whose own list leaves out one of its paks is refused by `init`, which used to drop that pak without a word. A file under a
  wandering name (`./models/x`, `models/heroes/../x`) or in capitals is `fair play not checked`.
- `diff` names two paks of one name by the folders that tell them apart.
- **`patchday` checks every mod the game loads.** A mod put there by hand or by a mod manager was passed over, and the verdict still said
  that every installed pak holds. Now each is checked by its file and the heroes it changes, a manager's profile folders included,
  and a game with no mods in it is no longer broken for lacking a place to mount them.
- **`magician camera` finds a place on the full map in a third of the time**: 48 seconds became 14 for the same answers. It reads the map
  round each shot, and leaves out whoever is too far off to be in the way.
  - Ivy and Mina stand like everybody else. Their standing clips have names of their own, so both were filmed as they were modelled, arms out.
  - `doctor` says whether the camera can read a recording, and how to set it up. On Linux it looked for the Windows program.
- **The camera looks at a pass as a whole.** `camera check` and `camera seen` say when most of the shots of a thing don't show it and
  what is in the way, when they look at it from far above or below, and when they are all from one side. Advice, never a failure.
  - **A pass says which of its stills don't show the hero.** A camera offset with a slip in it films an empty street, and the pass
    called that ok. A scenario keeps where its camera and its hero were, and `index.md` names the stills with nobody in them or something
    in the way. `@show hat|crown` says what the next ones are of. `camera views` does the same for any pass.
  - `camera find --count` gives views that differ. The second and third used to be the first one a step to the side, or a poor picture.
- **`diff` compares bytes.** It went by the CRC each pak's directory states, so two paks with different files in them could be
  "the same".

- **A clip that sinks its hero is found: M181 clip-climb-lost (error).** Mantles, jumps, ropes and ziplines keep their climb
  apart from the pose. A decompiled clip has lost it, and a build that puts it back wrong drops the body by the whole
  climb: 7 feet on a zipline. Now the hips are held to the game's own clip wherever that one rises.

- **A pass puts back what was there, whatever today's rules think of it.** `session --restore` refused to start when a pak
  already in the game had a lint error, so one new rule could stop every pass. Now it says so and puts the pak back.
- **A scenario with a slip in it is refused before the game starts,** with its file, its line and what was meant: `@shoto`, a key
  that isn't one, a missing number, and the same in a `.plan` or a `.stage`. It used to stop the pass halfway through the filming.
  A name that isn't found stops `session run` before the first scenario too.
- **A session films a mod of several paks.** `--pak` can be given again, with an `--as` for each or a file named for its slot. The
  second used to replace the first without a word. A pak that isn't there, a `--size` or a `--wait` that isn't a number, is refused
  before the game's seat is taken.
- `session film` stops the session's own recording first. It used to fail on a take that was still being written.

**Materials**

- **A hero's material keeps its own path.** `material apply`, `inspect` and `diff` cut a path at its last `materials/`, so a preset
  put on `models/heroes_wip/<hero>/materials/x.vmat` wrote image paths that weren't there, and the compile failed.
- **`material export` carries the second albedo,** and the detail, jitter, glass and second coverage images. It dropped them
  without a word. A slot it can't carry is named, in the preset and on the way out.
- The tint mask is looked for where the compiler puts it: beside the rim light when the material draws one, by itself when not.
- `material verify` says which feature an input is waiting for. It takes a folder too.

**Saying what's wrong**

- **A `mod.toml` is read as TOML, and a slip in one is named with its line:** a key no command knows, a key given twice, a value of
  the wrong kind. A byte-order mark or a `#` inside quotes no longer changes what it says.
- **A mod that isn't there, or doesn't read, is never a clear day.** `patchday --mod` with a wrong path left it out and said all was well.
- **An argument more than a command reads is refused,** and so is a folder, a scene root or a users index that isn't there.
- **A damaged pak is never written out as a whole one.** `pack`, `unpack` and `install` hold every file to the bytes the pak was
  made with. `scan` lists the damaged ones and exits 1 for them, and an empty pak is an error.
- `check` says when a mod's target isn't in the build, and when its sources have changed since the last compile.
- `bundle` lints the paks it packs, and refuses a readme with the line `magician new` leaves for you to write.
- `dump` reads a sound: how long it is, whether it loops, how loud it is.
- The camera's own errors are one line each.

**Rules**

- M002 finds a path with a name no file can have: a colon, a device's name, a dot or space at its end.
- M144 finds a number that isn't one (NaN) in an effect or a sound. It used to pass every limit there is.
- M082 counts the lights the game makes: not a switched-off operator's or child's, and a child hung twice counts twice.
- M172 holds a clip of another length to the furthest the game's own goes. It compared moments that weren't the same moment.
- M154 names the nearest cell, M074 skips comments, M032 finds a source with `vmat` in its name, and M063 follows a sound's plain
  base names.
- An effect that states one end of its fade is undecided for M176: what the game takes for the other end isn't known.

**For agents**

- The MCP server has `new`, `footprint`, `pack`, `unpack`, `scan`, `kv`, `textures` and `rubric`. It holds every call to its tool's
  schema, and nothing it writes can go into the game's folder.
- `rules` works when the tool prints a warning. Calls in the same second keep a log each, and an argument of several lines no longer
  shows up in the answer. A notification is never answered, and arguments that aren't an object are refused.

**Reading files**

- **A `mod.toml` is held to the whole of TOML 1.0:** quotes right before a long text's end and quoted keys read as they should, and a
  key or table given twice, a malformed number or date and a stray control character are named with their line.
- **A path that a pak can't hold as it is written is refused by `pack`,** and so is one given twice.
- A damaged `.glb` is an error where it used to be read as other data. So is text after a KV3 value's end, and a `.vmat` with a value that
  isn't a finite number or a feature that isn't a number.
- The distance to a triangle with no area is a number.

**Numbers**

- **An effect's curve is read as the game draws it.** Between its points a curve bends by its slopes, and it can go past them: 59 of the
  94 curves in three finished skins do, by up to a fifth. Reach, size, brightness and time are measured on the bend now.
- `expr` says when an expression can give something that isn't a number: the root of a negative, or a negative to a broken power. A value
  that grew past what a number holds is no longer taken for a finite one.
- **An expression with the wrong number of arguments, or a swizzle letter that names nothing, is an error,** as it is in the game's
  compiler. `min(5)` was read as if the rest were zeros.
- A cloth rod of negative length no longer makes a chain shorter, and a count as big as a file can hold doesn't end the lint.
- M160 says it couldn't compare a model whose physics it can't read (M144). It used to say the cloth was dropped.

**In the game**

- **A name that leads out of its folder is refused before anything is written:** a picture, a take, a shot list, a shot file, an
  acting file, or an entry of the pak it is built on.
- `session --as` takes a pak slot in any letter case, and nothing but `pak01_dir.vpk` to `pak99_dir.vpk`.
- `reprove` writes its report when every mod fails before the filming. It used to end in a traceback.
- A byte in the console's log that isn't UTF-8 no longer makes a scenario read old map loads again.
- `@log build 1.2.3` waits for all of it. The version was read as the seconds to wait.
- A step that isn't whole, a time that isn't finite, a bar of no beats, a negative `--retakes` and a film with no frame rate are named.
- **`@turntable` and `@orbit` film every side the player can stand on.** The game says "setpos into world" of places where a hero then
  stands perfectly well, and each of those was skipped. One that takes no picture at all fails.
- A numbered pak is found when a folder above it has `_dir.vpk` in its name.
- **A capture, an encode or a splice that fails leaves the film that was there.** Each is written beside its own file and takes its place
  once it is whole. A capture whose ffmpeg had died waited on it for good.
- The Python tools name an option that is missing its value, and a number they can't use. A lock, a pak or a picture named without
  a folder is kept where you are.
- `crashdump.py` takes a folder and reads its newest dump, and names every kind of access. `heropage.py` loads on Linux.
- `orbit.py` names a heading just short of a full turn `000`, so it no longer has two names for one side.

**Installing**

- **`doctor` says when a mod folder is mounted below the game's own files,** where it loads nothing the game has too.
- `gameinfo.gi` is read by its blocks and keys, so a comment, a quoted name or the same key somewhere else can't be taken for the
  setting. A search path that only moved is a change.
- `install`, `patchday` and proofs agree on whose pak it is, however the name is spelled. A lock's holder is read from the lock itself.
- `--no-cache` reaches the commands that `release` runs.
- `material export --images` can't be led out of `source/reference` by a `..`, and a path in a folder that only begins with the material's
  name stays as it is.
- `init` takes a pak back with its numbered parts when the copy didn't hold.

**Under it**

- `update` follows no redirect from https to http. Old files a running program holds open no longer block the update after it.
- A build lock that can't be taken obeys `--no-wait` and `--timeout`. A proof of two files with the same bytes holds both.
- `headless` ends in a plain error when the game's own tables make no sense, and refuses a map or an argument with a line break in it.
- Files made to break a reader (textures, sounds, models, compressed blocks, expressions) end in an error.
- An install right after the game closes no longer thinks it is still open.

## 0.11.0 (2026-12-27)

**Judgement changed in the lint rules (M173 to M180 are new, M030 reads a model's game data, M081 and M082 read more), in the
grading rubric (3.4.0, five more fair-play rules) and in the grade: a mod that ships a kind of file no fair-play rule reads is
`fair play not checked`, where it used to read as ranked-safe. The built-in policy has nine new limits, and other new keys
whose defaults change nothing.** Re-run `lint --deep` and `grade` on mods that ship effects, materials, sound stacks or game
data, a model with effects or animation of their own, or anything but models, materials, textures, particles, sounds,
animation and text.

- **An effect that hides its cue is found: M174 effect-cue-reduced (error).** Swapping a warning ring for a tiny
  puff used to pass, because the check only asked whether an effect was brighter or bigger. Now it also asks whether a
  player still gets what Valve's effect says: how far it reaches, how much of it there is, how long it lasts, who sees it,
  and whether it follows the size the game gives it. It reads the effect with everything under it, and the pictures it
  draws with. Recolours and restyles pass. What can't be measured is called not checked, never fine.
  - Seven new policy limits: `cue_size_ratio`, `cue_picture_ratio`, `cue_time_ratio`, `cue_distance_ratio`,
    `cue_late_seconds`, `cue_place_units` and `effect_depth_bias`.
- **Nothing that differs from Valve's passes unread.** The effect and sound checks used to know which settings hurt, so
  a setting they didn't know passed. Now every setting that isn't Valve's is measured, known to be harmless, or
  named as not checked. An effect moved under the map, drawn late or drawn by a texture in some other folder is found.
- **Sounds are judged by what is in them.** Magician decodes the samples, so a file that says it is loud and holds
  silence is caught (M063, and M190 for the file that isn't what it says). A sound event is judged by the sounds it plays:
  swap in your own and it's fine, as long as they're there, as loud and about as long. Delays, pitch, fades, limits on how many
  play at once and what enemies hear are all read. The same sound for every cue is named.
  - Two new policy limits: `sound_late_seconds` and `sound_pitch_ratio`.
- **Pictures are judged by the frames a player sees.** Many of the game's textures are sheets of frames, and an effect
  plays some of them. A sheet with one empty frame, and an effect held on it, used to pass because the sheet as a whole
  looked full. Now M174 reads the sheet and measures the frames the effect plays, and a replaced sheet has to keep the
  frames that Valve's effects play. Where the file can't say which frame that is, and it matters, it says so (M144).
- **Models in effects are judged by what is drawn of them:** the skin and the level of detail the effect picks, measured
  on the triangles. One with an empty skin, or all but a speck of it clear, is caught.
- **Particle snapshots are read**, by lint and by `magician changes`.
- **Seeing through walls is a fair-play finding: M175 for materials, M176 for effects (errors).** A mod's material or effect
  that is drawn over whatever is in front of it, where Valve's at the same path isn't. A recolour of one
  of Valve's see-through effects passes, as long as it gives off no more light. No allowance waives these two. It
  is the first fair-play check materials have.
- **Changed game data is listed value by value: M177 (warning) and M178 (note).** A replaced `heroes.vdata_c` with
  other numbers in it was called a copy that plays today. Now each value that isn't Valve's is named by its path, with
  both numbers. M178 holds what else a data file changes: the models, pictures, effects and sounds it names,
  or the settings of a screen filter or a mix.
- **Sound stacks are read: M180 (error).** A stack is what sets how loud and how far a whole group of sounds plays. A mod that
  only adds one of its own is fine, and says so now. One that changes, drops or takes the name of one of Valve's is a
  fair-play finding, with the field and both values.
- **A sound event moved to another stack is not judged** (M144, for M063). An event could keep every number of Valve's and
  play through a silent stack of the mod's own, and that passed.
- **Settings and scripts in a pak are named: M179 (warning).** Every cfg, script, shader and settings file, with the binds
  and console commands in it. The game does read a `.cfg` out of a pak: its `exec` finds it there, and its
  server runs `cfg/server.cfg` by itself. For scripts and shaders that isn't known, and it says so.
- **New: `magician changes`**, which says what a mod changed in a file against Valve's: effects, sounds, sound events,
  animation clips and game data. For an effect it says what a player sees on both sides. Give it a pak and it goes
  through every such file the mod replaces. `--json` has all of it.
- **M081 reads colours set by a gradient** (they were taken for black, so a brighter one passed), and **M082 reads the
  strength of the plain lights** most of Valve's effects use. Mods that were quiet on these can have a finding now.

- **Deeply nested data is an error, not a crash.** A KV3 array nested 20,000 deep, in a pak under 200 KB, ran `lint`,
  `dump` and `sight` off the end of the stack. Every parser of nested data now stops at a depth no real file comes near.

- **`--help` is help wherever it stands** for `bundle`, `source`, `publish`, `session`, `reprove` and `camera`:
  `magician reprove accept --help` took `--help` as the pass folder.

- **The mesh rules hold to a memory budget.** A model with its parts stacked in one place could give the z-fighting and
  intersection search gigabytes of pairs to hold at once. They are now judged a batch at a time, with the same results.

- **A ledger that doesn't read stops everything.** An install ledger saved as UTF-16 or damaged read as empty:
  `patchday` said all clear, and the next install rewrote it without the other paks. Now nothing acts on it or rewrites
  it, and the message says what to do.
- **`install` and `uninstall` finish or put everything back.** One that failed part-way left a pak the ledger didn't
  know, or removed a pak the ledger still listed. One that is killed leaves what the next command reads right.

- **`unpack` no longer loses files.** A pak with `A.txt` and `a.txt` unpacked as "2 files" with one on disk. Paths a
  folder can't hold apart, and names it can't take at all, are now refused before anything is written (exit 1).

- **An archive writes only plain new files, and only as much as it says (`init`, `judge`).** A pak named
  `D:pak01_dir.vpk` in a zip was written over the file of that name in the folder you stood in, and a zip could inflate
  to gigabytes. A member's name must now be one plain file name, no file is ever written over, each member is held to the
  size the archive gives, and one archive gives up 8 GB at most. A `.7z` or `.rar` is held to the same.

- **A pak with nothing usable behind its headers is BROKEN (new rules M190 and M191).** `lint` read a compiled file's
  header and dependency list and little else, so textures with no pixels, sounds cut short and data blocks of noise
  passed, and `check` said nothing in the files breaks the mod. Every block it knows is now decoded and every stream
  held to what the header says (M190, an error). What it can't read is said (M191, or M144 where a fair-play comparison
  reads the file), never passed. KV3 version 4 files with zstd blobs, which Valve ships on some models' physics, now
  read. `magician corpus` counts M190 over every compiled file of the build. Re-run `lint` on your mods.
  Sixty-three of Valve's map models, in the older buffer form with flags in the element size, now decode.

- **A path a pak lists twice no longer crashes anything (new rule M192).** `lint`, `grade`, `check`, `install` and
  `drift` stopped with a panic on such a pak; it is now a finding, an error when the two entries hold other bytes.

- **`bundle` deletes only what it made.** A rebuild cleared any `--out` that looked like a bundle, taking your own paks,
  readmes and preview sources with it, and cleared `<out>.partial` unasked. It now records what it writes
  (`<out>.made.json`) and refuses, naming the file, when the folder holds anything else. A bundle folder made before
  this has no record: move it away or delete it once.

- **A wrong checksum is an error again (M020).** `lint` passed, and `install` took, a pak whose files were not the bytes
  it was packed with, while `check` called the same pak out. The game loads such a file (6916), so this is about damage
  nothing else would report: `install` refuses it, and `--force` still overrides.

- **New: `magician judge`, for people who run events.** Point it at a folder of downloads and every one is allowed, not
  allowed or undecided, with the rule, the file, the number and the limit behind it, on screen, as a sheet (`--csv`) or as
  JSON. Zips are taken as they came, two variants in one download are judged as two mods, and what a mod says about itself
  isn't read. What no rule can read is undecided, never a pass, and so is a file lying beside the paks that a player
  could copy in by hand. Every reason starts with one plain sentence for the player who sent the mod
  (Judging other people's mods, in judging.md).
- **New: your own rules in a policy.** `[accept]` says which kinds of file a mod may ship, for which heroes, how large, which
  paths are off limits, and which warnings refuse it; `[gate] proof = false` is for judging mods nobody has proven.
  `magician policy --template` writes a file to start from. By default everything is taken: the rules are yours.
- **A fair-play finding says its number and its limit**, and which policy key holds the limit, in `grade`'s record and in
  `judge`.
- **With fair play enforced, `lint` and `install` run the deep rules on a mod that replaces a model.** A light run said "0
  errors" about a hero nobody could hit, because the hitbox and silhouette rules are deep ones.
- `check` repeats what `headless check` found for the same bytes on the same build, counts the fair-play findings a mod's own
  `magician.allow` accepts, and sends a zip or a pak to `judge` or `init`. `lint` says when an accepted finding is an error
  that `check` and `grade` still count.
- In-game scenarios can press all five mouse buttons (`@key mouse4`, `@down mouse5`): melee sits on a side button for some
  players. A button that doesn't exist is an error; it used to press the right one.
- Two of Valve's hitboxes can share a name (Baba's bench), and the mod compiler numbers the second. The same hitbox under a
  number no longer reads as one hitbox missing and another added (M062), or as cloth past the hitboxes (M129).
- `patchday` no longer says that a mod which isn't installed is proven.
- `init`: two versions of a download (`skin_1.0.5.zip`, `skin_1.0.6.zip`) get two folders, and an init that is refused leaves
  nothing behind.
- **`refs` and `scan` find a file where `lint` does:** in the paks given (`--with` adds more), then in the game, and
  `refs` says where each one is. `scan` no longer calls a file in the pak unresolved, and `refs` no longer calls a file
  of the game's missing.
- **`--json` on `diff`, `policy`, `rubric`, `ls`, `refs`, `scan`, `dump`, `cloth`, `footprint`, `paths`, `textures`,
  `verify`, `init` and `mesh`**, one document each, errors included. `mesh`'s document now starts with its `schema`.
  [docs/reference/commands.md](docs/reference/commands.md) lists them.
- **`magician help --json`:** every command with its usage, purpose, options and exit codes, from the same source as
  the text. `magician help <command>` ends with the purpose and the exit codes.
- **MCP:** new tools `diff`, `init`, `heroes`, `headless_check` and `judge` (read-only, the `magician.judge/1`
  document); `release` and `build` take a `policy`; `lint` takes a list of allow files; `policy` returns
  `magician.policy/1` (the fingerprint is under `policy`); `check` takes a pak or a folder of paks; every tool with a
  JSON form reads it, none reads text.
- **`material export --images <DIR>`** writes each input image of a material as a `.png` under the name the preset asks
  for, cut back out of the compiled textures, and `material apply --images <DIR>` puts them in place for the new
  material. The images go only where git will not take them, and nothing is written over.
- **`check` with no proof to compare from** names the builds on record before the installed one and the
  `drift --from` command to run.
- **New: `magician headless`, Deadlock's own server with no window.** It runs from a private folder of hard links that is
  made for the run and removed after it, with the paks you name and no others. Several run at once, beside a running
  game, on loopback only, without your Steam login and without the Steam client. It shows that a mod loads and that the
  game runs with it, never how it looks. A script waits for, watches and marks things tick by tick, with every entity
  and field by its own name, and runs faster than real time. On Linux
  it runs under Wine, with no display and no Steam
  ([docs/reference/headless.md](docs/reference/headless.md)).
- **New: `magician headless check`, a mod against the game's own server.** The hero shoots, reloads, swings, jumps and uses
  each ability, with the mod and without, and the check says whether the mod loads, which console errors are new and
  whether any action moved by so much as a tick. From half a minute to a few minutes, with no game running. The game's
  own scene is kept, so the next mod of that hero needs only its own.
- **`headless check` compares hitboxes.** The first hero is shot at with rays through the server's own physics, at rest
  and during each action, from eighteen directions, which reach a head or an arm that a pose throws outside the box the
  engine keeps round a hero. A hitbox a mod's model adds, loses, resizes or moves fails the check; what the mod's own
  animations move is told and not judged. If the hitboxes couldn't be judged, the check exits 4 and says why: that is
  never a pass. Scripts can cast rays too (`@ray`, `@scan`).
  [docs/research/headless-roadmap.md](docs/research/headless-roadmap.md) says where this goes next.
- **New: `magician camera`, which knows what a shot will show before the game is started.** Give it a take and your shot
  list and it says which shots won't show their subject, who stands in the way, when, and by how much, with a place to
  film from instead. Or say what you want to see (`magician camera find "hat|crown"`) and it finds the shot. It works from
  the map's own geometry, the posed heroes and where the take says everyone stood
  ([docs/reference/camera.md](docs/reference/camera.md)).
- **New: `magician camera seen` reads a film for what went wrong in it.** A camera that wasn't where the shot put it,
  a film that stands still because the machine was busy, something that looms over the picture, a hero who blinks, a
  missing material or effect, and a region that must stay dark and didn't (`[regions]` in `mod.toml`). It gives the time and the place in the picture, and proposes a few retakes
  under new names. The first films stay.
- **New: `magician camera matte`** writes a copy of a mod's pak with what you want to see painted one flat colour. Film the
  same take with it and `seen` counts how much of it really showed.
- **`magician session film` looks first and reads after.** It prints what the shots will and won't show before it films
  them, loads the take by itself, and leaves `film/seen.txt` and `film/retakes.txt` once the game has closed
  (`--no-check` turns the first part off). A shot line takes `off=N` to turn the camera away from the subject.
- **New deep lint rule M173 attachment-not-on-model (error).** A mod that puts an effect on a named point its own model
  doesn't have. The compiler says nothing, and in game the effect plays at the hero's feet. It reads the model's game
  data (the ambient effect) and the clips the mod ships.
- **M030 finds a missing ambient effect.** A model names it in its game data, which the compiler leaves out of the
  model's references, so a pak that forgot the effect passed. It is an error now.
- **A damaged model can't take the machine down.** `lint --deep` on a model whose main block can't be read took every
  gigabyte the machine had. Such a model is refused now, and the table that grew so large is gone.
- **In-game sessions delete their raw frames after 3 days.** A pass films hundreds of full-size PNGs, and nothing ever
  removed them: on one machine they reached 100 GB. Now each session, as it ends, clears earlier ones over 3 days old:
  the burst and turntable frames and the lossless recordings whose contact sheets are cut, and the kept copies of paks
  that are back in place. Contact sheets, single shots, logs and reports stay.
  - Only sessions run with this version or later, in the work folder or the temp folder. What you filmed before stays
    until you run `magician session sweep <folder>` (`--dry-run` shows what would go).
  - To keep a session whole: `up --keep-frames`, or a file named `KEEP` in its folder. One whose folder a script or
    data file of its mod names is kept too. `keep_days = never` in the config (or `MAGICIAN_KEEP_DAYS`) turns it off.
- **A game that Steam starts late is closed.** When Steam updates Deadlock after a session asked for it, it still
  starts the game once the update is in. The session had left by then, so the game belonged to nobody and blocked every
  session after it. The launch now waits for it, closes it and says to install again. A session refused over someone
  else's game also says which paks it left in, and no longer holds the seat.
- **A slow launch keeps its seat.** A launch held the game seat for 5 minutes. On a busy machine the install and the
  start take longer, and the next session took the seat in the middle. The seat now stays held while the launching
  process runs. A session also checks its paks once the game is up, and stops if somebody installed over them.
- **A waiting session can't take the seat from one that is launching.** A launch rewrites the seat's lock file every few
  seconds, and a session that read it at that instant saw an empty file and took the seat. The game then came up as
  nobody's, and every session after it was refused. The file is now replaced whole, and one process at a time changes it.
- **Filming a take is much faster, and its last shots are kept.** After each shot the recorder decoded the whole video to
  count its frames (46 seconds for an 11-second shot), and the demo played on meanwhile. A shot near a take's end was
  thrown away because the demo had run out behind it. It counts packets now, in half a second.
- **A scenario can pause a demo.** The game writes the same log line for `demo_pause` as for a paused game, so a scenario
  that loaded a take always failed. A film also waits until its demo really runs before it touches it, and `@log`
  accepts quoted text.
- **`launch.py --update` brings in an update Steam has put off.** A waiting update refuses every launch until Steam gets
  round to it. This has Steam do it now, and closes the game Steam starts when it's through.
- **A session no longer types a scenario into the wrong map.** A hero who walked into the hideout booth changed map, the
  rest of the scenario was typed there, and it came back ok. Now the run stops at once, that scenario fails and says why,
  and the session loads its map again for the next one. Walks that would reach a teleporter, launch pad or kill volume
  are refused before anything is launched (`ingame/walk.py`). A game that closes ends the pass at once.
- **Two sessions of one mod keep apart.** A second `session up` under the same name used to walk into the first one's
  game and could close it. It now waits its turn, and a session's `run`, `film` and `down` leave another's game alone.
- **First come, first served.** Sessions waiting for the game stand in line. The seat used to go to whichever asked
  first after it came free, and with several waiting one could be passed over again and again. `gamelock.py status`
  lists the line, and a wait that ran out keeps its place for 5 minutes.
- **`shoot.py encode` removes its frames** once the lossless master holds them (`--keep-frames` keeps them).

## 0.10.1 (2026-12-23)

No change to the lint rules, the grading rubric or the built-in policy.

- **`source`: the Add button can be split with Shiv.** `page.add_source` takes `"shiv": true`: 70% adds the source to
  Deadlock Mod Manager as before, 30% copies the same address for Shiv, which takes it with Ctrl+V. The catalogue, the
  zips and the plan are the same for both. Off by default, since Shiv 0.33.1 lists no release with a `components` plan.
- **The mod source guide says what Shiv reads and what it doesn't**, and why a mod of one pak keeps its `components`
  plan: DMM fails the update of an installed mod whose plan turns `manual`.
- **Filming a take** hides the names and health bars over heads and shows them again however it ends, finds the
  recording's start by itself, and refuses marks from another take.

## 0.10.0 (2026-12-23)

**Judgement changed in the lint rules (99 rules: M155 to M158 are new; M020 is a warning, it was an error; M051 is a note, it was a warning).** Re-run `lint` on mods of more than one pak, on mods with sound events, and on mods that failed on a checksum alone.

- **New lint rule M155 shared-path (warning).** Two paks linted together that hold one path with different bytes: the
  lower number wins and the other copy is never read. It was a line of text no program could act on. The same bytes in
  both are silent, and a pak whose every path the other has too is noted as an add-on made for it.
- **New lint rule M156 sound-events-not-loaded (warning).** A sound event file that no manifest lists never loads, and
  its events don't exist. `soundevents_addon`, which other Source 2 games load for mods, is one of them.
- **New lint rule M157 recolour-not-drawn (warning).** A recolour of a material whose model is replaced by one that
  doesn't name it, found across paks as well as in one.
- **New lint rule M158 particle-format (error).** A particle effect that was taken apart and written again as generic
  data. The game drops it without a word in its log, so a mod that shows nothing also says nothing.
- **A missing part of a split pak is named.** It said that the system could not find the file, and not which.
- **A session whose game crashed puts every mod back.** When the game left between two of its checks, the hand-back
  took it for somebody else's and stopped, with the mods it had set aside still out of the install.
- **`install --status` lists a shared path only when the copies differ.** Two mods with the same file, byte for byte, were
  told that one of them does not show.
- **`install` puts a split pak in whole.** It copied the list and left the parts behind, which is a mod that can't be
  read. It now joins the parts into one file, or refuses when one is missing.
- **M051 no longer warns about a pak in numbered parts.** Valve's own are made that way.
- **M090 is silent on an engine default that is the same as Valve's.** It warned about 259 users of a picture that
  M071, in the same breath, called unchanged.
- **`build` compiles layouts and style sheets.** An `.xml` or a `.css` under `panorama/` was counted as a file it doesn't
  know and left out, without a word that the mod was missing its layout.
- **`init` knows what a Mac leaves in a zip.** `__MACOSX/._pak01_dir.vpk` has a pak's name and is no pak. It also names
  an entry that leads outside the folder, a link, a program, an archive in the archive and a gameinfo.gi, and says what
  a file that calls itself a zip really is.

- **`install` never lets a fake compiled file in, not even with `--force`.** A PNG renamed to `.vtex_c` made Steam verify
  the whole game at the next launch, which puts gameinfo.gi back to Valve's and so switches every mod off. M021 now
  says so too.
- **M020 crc-mismatch says what the game does with a wrong checksum: nothing.** An icon whose stored checksum is wrong
  loads and shows on 6916.
- **M083 is right about `C_OP_RenderMaterialProxy`.** It can tint the hero it is attached to; its material variables and
  its override material are the parts that do nothing.
- **A mod's second game session waits for its first** instead of joining it and filming over it.
- **Each mod after the first in a shared game starts on the session's own map.** A pass that ended in the hideout left
  the next mod there, where its scenarios set positions with no ground under them. `session join` and `reprove` load the
  map again first.
- **A pass stopped before its summary was written can still be accepted whole.** The proof was recorded without the
  summary's checksum, which a mod store asks for. `reprove accept` writes the summary first, and recording the same
  pass again with it replaces the row that had none.
- **A session no longer waits ten minutes on a frame encoder that was stopped** when Windows had given its process number
  to something else.
- **`magician specimens --mod RELEASE --out DIR`** makes a labelled set of broken mods out of working ones, for people
  who build mod managers, editors and compatibility tools. It finds by itself where each mod can go wrong (a texture, a
  material, an effect or a sound left out, half a sound event file, an outline from before 6909, capital letters, a pak
  cut short, awkward zips), does one thing to a copy of the whole download, and writes the label from what it did: what
  the game does with it, how that is known, what a manager should do, and what lint says. It makes harmless look-alikes
  too (a pak in two files, a checksum the game never reads), puts mods together two at a time, and pairs a release that
  an update broke with its fix. `score.py` marks a tool's answers, and holds a pak it repaired against the real one file
  by file. The same releases make the same bytes, and `--verify`
  holds a set against an index. The public set made with it is
  [deadlock-mod-specimens](https://github.com/worflor/deadlock-mod-specimens).
- **Seen on 6916 while making it**, and now in `docs/reference/engine.md`: the game does not check a pak entry's
  checksum, reads version 1 paks and preload bytes, and answers a `_c` file that is not a resource by telling Steam its
  files are corrupt, which verifies the whole game at the next launch and resets `gameinfo.gi`.

## 0.9.1 (2026-12-22)

**No judgement changed: the lint rules, the grading rubric and the built-in policy are as in 0.9.0.**

- **`source build`: a coming-soon page says what its button does.** The button adds the whole source, so the line under
  it now reads "Adds every mod here", then says whether this one is listed already or shows up the day it is out.

## 0.9.0 (2026-12-22)

**Judgement changed in the lint rules (95 rules: M154 is new). The grading rubric and the built-in policy are unchanged.** Re-run `lint` on mods with a sheet read through a texture transform.

- **New lint rule M154 texture-window-split (warning).** A `pbr.vfx` material that shows one cell of a sheet through
  a texture transform, with an offset that leaves the window across two cells, is reported with the offset that lands
  on one. The shader scales a sheet about its middle, so the first of eight columns is at -0.4375, not 0. A light
  tube showed half of one colour and half of its unlit column for months of passes. Only an aimed window is judged, an
  offset of whole cells or one an expression moves, so all 4,601 of Valve's materials on 6916 are silent.
- **A slow machine no longer fails a filmed scenario.** A burst's frames take their names only once they are whole,
  and the wait for them gives up when no frame has been written for ten minutes, where it used to give up ten
  minutes in, mid-frame, on a machine that was still writing.
- **A starved game's console is waited for.** Each press of the console key is a toggle, and four of them a second
  apart opened and shut a panel that took longer than that to draw. The key is pressed again only once
  it must have been lost.
- **A session refuses to film a mod that another one hides.** When a mod in a lower pak number holds the same files
  with other bytes, `session up` and `qa` stop before the launch, name it and give the `--without` that takes it out
  for the pass. `--as-installed` films the two together on purpose.
- **`made: drawn` reads "Digitally illustrated".** The badge on the picture said "Drawn", which sounds like pencil and
  paper. The sentence under a listing says "a digital illustration"; the word in the manifest stays `drawn`.

## 0.8.0 (2026-12-19)

**Judgement changed in the lint rules (94 rules: M172 is new, M171 reads flexion from the hand). The grading rubric and the built-in policy are unchanged.** Re-run `lint --deep` on mods that replace clips.

- **New deep lint rule M172 joint-past-human-range (warning).** A replacement clip in which an elbow or knee turns
  more than 13 degrees off its hinge, or a wrist goes past a relaxed body's reach (flexion 75, extension 65, toward
  the thumb 22, toward the little finger 35, the forearm's turn 90) by more than 10 degrees and further than the
  stock clip at the same frame, is reported with the joint, the measure and the frame. A hand placed by IK takes
  whatever turn is left at the wrist; a Venator skin's first hero page held its gun with the wrist bent back 88
  degrees and turned 157, and the elbow twisted 26 off its hinge. Additive clips and clips on a skeleton the mod
  replaces are not judged.
- **M171 reads which way a finger closes from the hand.** Where the skeleton has a hand and its fingers' first joints,
  a middle joint's flexion is the turn toward the palm (the thumb's side of the knuckles), not the stock clip's
  largest turn. A stock clip that only opens a finger, a trigger finger laid along a gun's frame, taught the opening
  as flexion, so a finger curled round a gun's stock read as bent backwards.
- **Patch day in a fraction of the games.** `reprove` takes every missing vanilla log in one game, with nothing filmed
  (a baseline is a log), then plays the mods for different heroes whose paks are installed together in one game,
  each with its own pass folder and its own part of console.log. Build 6909 took twelve games for six mods; 6913 took
  four. `--solo` gives each mod its own game, as before.
- **The short check.** A mod's `[ingame] quick` list (its angles and a motion clip) is what `reprove` runs when the
  update touched nothing under it: its installed bytes proven on an earlier build, every pak `ok` since, nothing it
  replaces gone, the hero's names kept, and the engine's renderer, shaders, animation, particles and loading the same
  (an update to the game's code alone, as most are). Anything else is the whole pass; `--full` forces it. Filmed,
  read against vanilla and looked at like any pass, and the report, `index.md` and `ACCEPTED` say which it was.
  `session qa --quick` and `session group --quick` run it by hand.
- A vanilla baseline lists the scenarios it was played with (`.scenarios` beside the log), and a second vanilla pass on
  the same build adds to it. `reprove` plays only what the build's baseline lacks, takes every mod of that hero and map
  out for it (two Lash skins: the other's pak no longer stays in Lash's baseline), and a pass with a scenario the
  baseline never played reads `look` and names it.
- `session join` runs another mod's pass in a game a session already holds, after putting back what the last pass may
  have left (bots, slow motion, the camera). `session group --mods A,B,...` does the whole of it.
- `@turntable` walks the camera round the bot, at the player's distance and pitch, instead of turning the bot: a bot's
  body only follows its aim by turn-in-place, so a turned bot drifted back, and eight frames showed three sides.
  The bot is aimed well away and back first: a small turn never starts turn-in-place, so a bot that roughly faced
  the yaw kept its own facing, and two passes of one mod were framed apart.
- `session index --out <pass>` writes a pass's `index.md` again, its log read against vanilla anew, and the index is
  dated by the game's launch. The log diff counts the map's spawn groups as one line whatever their number on a load
  (two passes of Maid Lash on 6913 showed vanilla's `spawngrouphandle(12)` as new at 3 and 6).
- A pass can film a candidate in the slot a `--without` mod frees (`qa --pak X --as pak10_dir.vpk --without
  lash_grey_sweatpants`): the mods are taken out before the candidate goes in, where it used to be refused.
  `--no-frames` (`MAGICIAN_NO_FRAMES=1`) films nothing.
- **Typing is twenty times faster.** Each character goes into the console as one batch of key events, and the console
  is watched open instead of waited for: a command costs about half a second, where a long camera line took 6 s.
  A scenario that leaned on the old slowness to hold an action must say its time with `@wait`.
- Bursts are written by a background encoder below normal priority, so the game is not kept waiting while PNGs are
  compressed; a session waits for them before it reads a scenario's frames. Contact sheets are three times faster
  and cut several at once.
- **A mod source's pictures can move.** A listing picture, a bundle preview or an upcoming card's image may be an
  animated WebP (at most 2 MiB, DMM's limit per picture, and 1920 px). It is served byte for byte, never re-encoded,
  with a JPEG of its first frame beside it. DMM plays it on the card, the mod's page and its source directory; the
  pages play it too, show the still to people who asked their system for less motion, use the still for link
  previews, and show stills in the thumbnail row so only the picked picture moves.
- A source icon with see-through pixels is also written as a PNG, and the descriptor and pages name it, so a round
  icon keeps its corners on DMM's dark cards instead of a white or black square. `icon.jpg` stays written.
- The mod-source reference says what DMM shows today, read from its code: the source directory, how a source gets
  listed there and re-checked (a publisher's ping), and the picture formats and sizes DMM takes.

## 0.7.1 (2026-12-11)

Lint rules, rubric and policy unchanged.

- `bundle` refuses a readme that describes some other zip: one that still points the player at `mod-interchange.json`,
  `mod.config.json`, `SHA256SUMS`, DMM's Open export file or a pak under `files/`, names a pak the release does not
  carry, or says it is built for another Deadlock build.
- `bundle` no longer fails now and then on Windows when the indexer or a scanner still holds the folder it just wrote.
- **The full hero-page scene comes back, pasted.** A spec's `scenes` (a scene patch, its hero and an `about` sentence)
  is built against the author's game: our files ride in the zip as `hero-page-scene.vpk` (paths under `scene/`, which
  no game loads), and the README gains two blocks of Windows PowerShell 5.1 to paste, install (58 lines) and undo
  (15). Install rebuilds the page map from the player's own game files and writes it only when it is byte for byte the
  scene the author tested; undo removes only that scene. No script file, no download. The release facts record each
  scene's sha256, and the mod source's listing points at the README instead of `install-scene.cmd`.
- `tools/scene_install.ps1` is gone: no release carries a script. `scene_install.py` stays as the scene-patch library.
- README.txt keeps a fenced code block exactly as written.
- `scene_lump.py` refuses a light cookie the engine would drop (not BGRA8888, or no 512x512 mip): the light drew
  nothing on 6909 with a 256 px one. Lint's M072 covers particle cookies only.
- `scene_lump.py`: a light whose spec sets `brightness_lumens` alone has its `brightness` and `brightness_legacy`
  follow, in proportion to its own old values. The engine draws with those, so a moved key light set to 2600 lm
  still drew at the map's 616.
- `ingame/heropage.py` films the screens that draw the hero: the hero page from the roster, and the Play page.
- A session's hand-back no longer stops with a traceback, seat held, when `stop_game.py` outlives its 360 s.
- `reprove accept` takes a pass that installed its pak with `up --pak`: a session records what it filmed
  (`installed_filmed`), and accept compares the install with that, not with what `up` found.
- `material verify` and `inspect` know that `F_ALPHA_TEST` sends `TextureMetalness` to `g_tMetalness` r, as
  `F_TRANSLUCENT` does: an alpha-tested material's metalness no longer fails verify for landing there.
- `material verify` judges a translucent or alpha-tested colour where it is drawn, each texel weighted by its
  coverage: BC7 lets the colour drift under coverage 0, and a smoke texture failed by 6 levels it never shows.

## 0.7.0 (2026-12-11)

**Judgement changed in drift (`drift`, `patchday`, `check`).** Lint rules, rubric and policy unchanged. Run `patchday` again on build 6909.

- **One zip per release, the same everywhere.** `magician bundle --zip` writes a zip that holds only the paks (at its
  top), README.md, README.txt, CHANGELOG.md and previews/, so the woflo.dev store, any Deadlock Mod Manager source and
  Divine Skins take the same file. Divine's review turned down a zip for carrying `mod-interchange.json`,
  `mod.config.json` and `SHA256SUMS.txt`, and no mod manager read them from a zip: DMM installs every `.vpk` an
  archive holds, on a mod source's install and on Divine's Install with DMM button alike. What they said goes beside
  the zip as `<zip>.release.json` (components, release, build, the zip's own sha256), which the store records from.
  No scene installer, script or program rides along: a spec's `scenes` and `bundle_magician` are left out with a
  note, and what of a hero-page scene a pak can carry is in docs/reference/release.md. `--target divine` writes only
  the page kit and names the release zip as the upload. `source.py` and `publish.py` read plain zips through the spec
  and the facts, and zips from before through their `mod-interchange.json`.
- **Drift tells a material input the shader stopped reading.** Build 6909's `pbr.vfx` renamed 37 of its inputs (`g_vSolidOutlineTint` became `g_vSolidOutlineTint1`), and every skin compiled before kept the old names: no file under the mods changed, the game loaded them without complaint, and the outline tint each had chosen fell to the shader's near-black default. Drift now compares the names Valve's materials of each shader set on the two builds (`<build>/material_params.tsv`) with the names the mod's materials set, lists each name that Valve's set on the old build and none sets on the new one, with the new name when there is a close one, and calls each a break that only new bytes fix (`material inputs the shader no longer reads`; `shader_inputs_lost` in `--json`; listed with the breaks under the pak in `patchday`). It was first a re-prove, and a proof on the new build answered it: the pass films the shader's default and reads fine, so `check` and `patchday` said `ok` for four skins whose outlines had gone dark. A proof never answers it now; `check` reads BROKEN until the mod's materials set the new names. `patchday --capture` keeps the build's material parameters with its baseline.
- M150 names the nearest name Valve's materials of the shader set on the build, within two edits: the fix for a typo, or what an update renamed the name to (`Valve's materials of it set g_vSolidOutlineTint1 for g_vSolidOutlineTint`).
- `lint` and `install` read the mod's own allowances when given no `--allow` or `--addon-root`: those of `install --project`'s mod, else of the `mod.toml` at or above the pak, found as `check` and `grade` find them. Installing a mod's pak showed findings its author had accepted per site as fresh warnings, and a policy that enforces fair play would have refused a pak `check` passes.
- **In-game sessions never send input into a pause or a menu, and never pass frames of one.** On 6909 a probe that missed the console reached the game during `up`: its `p` paused it and its `b` opened the shop, and a whole pass ran `ok` on a frozen world with its reloads and clicks going into the shop. The probe token is now spelt only in letters no game action is bound to. Before every scenario, and after `up`, the session unpauses the game when its console.log says paused (`citadel_pause`), draws the HUD and looks at the window for the pause banner or a menu's ESC BACK hint (`ingame/overlay.py`), closes a menu with Escape, and fails the scenario without running it when something stays up. A step after which the game paused stops the scenario. Afterwards every frame is read: the pause banner, a menu the scenario did not mean (`@shot <name> menu` marks one it did) or a burst that stood still fails it, so `reprove` reads `failed` and `reprove accept` refuses the pass.
- Drift names the new name of an input even when one of Valve's materials already used it before the update (6909's `g_flCloakBlurAmount1` was one material's dynamic input on 6899 and 753 materials' float on 6909): a name counts as the new one when Valve's materials took it up, new or set by at least twice as many.
- `check` and `doctor` no longer point at an installed owner that only shares a word with the mod's slug when something says whose it is: another mod's `mod.toml` beside it, above it or inside it claims the owner, or the owner's installed paks are clearly another hero's (two `grey-sweatpants` outfits for two heroes are two mods).
- `check` on a mod with no pak beside its `mod.toml` and none installed, but with proofs, names the bytes its last proof holds (file, crc, owner, sha256) instead of asking for a first build.

## 0.6.2 (2026-12-08)

Lint rules, rubric and policy unchanged.

- `tools/source.py` takes `page.front`, an HTML file put on the front page only, at the end of its top block: under the title, the intro and the Add to Deadlock Mod Manager button, or under the intro when `add_source` is false. `{root}` in it works as in `header` and `footer`. A source can say something before the cards (a notice, an offer) without restyling the header. [docs/reference/mod-source.md](docs/reference/mod-source.md#the-pages) has it with the other page files.
- The film kit installs a rebuilt cinema pak in its own slot. `film.py build` drops an acting build's slot note (`pak90_dir.vpk.install_as`) with the pak it described, and a note older than the pak is ignored, so a render no longer tries to install over the mod that holds that slot now.

## 0.6.1 (2026-12-08)

Lint rules, rubric and policy unchanged.

- `tools/source.py` counts a proof that also holds the bundle's hero-page scene. A scene is built on the player's machine from their own game files, so its map (`maps/ui/hero_prefabs/<hero>.vpk`) is never in the zip; 0.6.0 required a proof to hold exactly the zip's archives, so every listing proven with its scene installed (the pak and the scene map in one proof) lost its "proven on" builds. A proof now counts when it holds exactly the zip's paks, plus only the scene maps of the heroes the bundle's `scenes` declare. Paks are compared as a set, so a renumbered slot does not change the order.
- In-game sessions type correctly with Caps Lock on. Keys go to the game as scancodes, so Caps Lock flipped the case of every letter: the console probe (`magician_probe_…`) arrived in capitals, never matched, and the session stopped with "the console does not answer". `console.py` reads Caps Lock (`GetKeyState` on Windows, `XkbGetIndicatorState` on X11) and shifts a letter exactly when the case it needs differs from it.

## 0.6.0 (2026-12-08)

**Judgement changed in the lint rules (93 rules: M171 is new), the grading rubric (rules 3.3.0) and drift. The built-in policy is unchanged.** Run `magician index` once on each build (the users index is now revision 3; until it is rebuilt, lint says the shared-file checks could not run, M091, and grade's footprint leaves out what the index would attribute), then `lint`, `grade` and `check` on every mod.

### Judgement
- **New deep lint rule M171 finger-hinge-backbend (warning).** A replacement clip in which a finger's middle joint (`finger_index_1_L` and the like) bends more than 10 degrees past the furthest the stock clip at the same path extends it, against the curl the stock clip shows (at least 20 degrees, one way), is reported with the joint and the frame to review. Additive clips and clips on a skeleton the mod replaces are not judged. Re-run `lint --deep` on mods that replace clips.
- **Judgement changed in the grading rubric (rules 3.3.0).** "Valve's mesh kept", which tells a Variant from a Costume, is measured on surface: the smaller of the share of our LOD0 surface lying on Valve's mesh and the share of Valve's lying on ours. It was the share of our vertices on Valve's, so a subdivided copy of Valve's mesh read as a new one. The evidence gives both shares and the exact vertex count.
- Also in rules 3.3.0: a part the hero has nothing of (no scenes, ability effects, sounds or UI art in its footprint) is left out of the description instead of counting as covered. For a Variant, a draw of ours covers Valve's material slot when its surface matches that draw's (95% each way) and only one of our materials does, not when it has the same mesh and draw number.
- Also in rules 3.3.0: a declared weapon is measured on the part `[target] material` names in `mod.toml`. The weapon counts only when the mod ships that material and the hero model in effect (the mod's, else Valve's) draws it; without `[target] material` it measures nothing, and the `declared_part` evidence says why. New sounds under replaced hero sound events no longer count toward a weapon's sound.
- Also in rules 3.3.0: a hero's footprint follows what its hero and ability data use, whatever the files are called: sub-abilities, every effect, model and image an ability names, the materials and textures its models draw, and the chains the users index records (`footprint --list` shows each file's `via`). Before, a file counted only if it carried the hero's name.
- **Judgement changed in drift (`drift`, `patchday`, `check`).** A bone or anim graph parameter missing on the new build is reported as absent, its effect on the mod unverified; it no longer makes the mod broken, and drift no longer guesses a rename. Any changed stock file the mod references (crc or size) asks for a re-prove, not only rig files, and each is listed with the mod's files that reference it (`dependency_consumers` in `--json`). The verdict says "review on <build>" where it said "loads on <build>".

### Proof
- **A proof binds the whole mount.** `magician prove` on the installed mod records a `magician.proofs/2` id over its archives in mount order and, in a new tenth column of `proofs.tsv`, a digest of the winning resource bytes the mod's paths reach (its hero's model included) across everything mounted. A proof then holds only for the same set of archives: the same bytes, scene maps at the same paths, paks renumbered only if the same bytes still win. A pak proven beside a companion pak is no longer proven alone. A proof made with `--pak` binds the named files without the digest. Proofs from earlier releases still read and bind by the same whole-set rule.
- `check` says when the archives match a recorded pass but the effective resources do not, and its drift starts from the last build those exact archives were proven on.
- `tools/source.py` reads the new proofs (0.5.0 skipped rows with a tenth column), so a mod proven with this release shows its "proven on" builds. A build counts when one complete proof holds exactly the bundle's paks and scene maps; a proof of more or fewer archives does not.

### A mod's paks, together
- `magician lint` takes several paks and lints them as the game mounts them, the lower slot winning a shared path (shadowed paths are listed). A bare `lint`, `check` or `install` in a mod's folder takes all of its paks in one run, and `--json` works for a mod with several. `grade`, `drift` and `patchday` read paks the same way; `patchday` reads every pak in the addons folder, including ones another installer put there.
- `magician install` takes several paks: they are linted together and installed under one ledger lock, and if one fails, every slot, `gameinfo.gi` and the ledger are put back. `--project mod.toml` names each pak's owner from the mod. A slot holding another mod's pak is refused even when the bytes are identical (they read as already installed before), and a pak whose bytes are already in place is not rewritten.
- `lint --findings-out` binds the findings to the pak's bytes, the baseline, this Magician and its rules, the policy and the users index, and `grade --findings` refuses findings from any other run, those written by 0.5.0 included. `grade` takes `--sources` and `release` passes its content trees to it, so the grade's source checks match lint's.

### New
- `magician project [--mod mod.toml] [--json]` prints a mod's slug, owners, hero and paks as Magician resolves them. The in-game session reads its mod through it.
- `magician heroes [<hero>...] [--json]` lists the installed build's heroes with their model paths. `tools/rip_heroes.py` reads it.
- `magician inspect [--part NAME] [--over MOD]` shows which draws of the hero model in effect a part selects (a material path, a mesh name, `mesh#draw`, or the mod's `[target] material`, which `[target] part` can name), with their bones, their materials and the archive each file comes from. When the mod split a stock draw, candidates are matched on skin weight (80% on the stock part's bones) and reported with it. Exit 1 when nothing matches.
- `magician rehearse --out DIR [--part NAME] [--over MOD]...` renders the selected part through the offline QA kit (Source 2 Viewer and Blender) on stock and over each overlay (a mod or a pak), on the same clips and frames for each, without installing anything.
- `magician doctor` checks a mod's optional `[authoring]` table: each tool is found (on PATH, beside the mod or in the config), each input and step exists (`stock:<path>` on the installed build), each pin's file matches its sha256, and each output has been made. `magician new` writes the table commented out, and its `.gitignore` now keeps source art (`.blend`, `.fbx`, `.glb`) and ignores `source/generated/` and `source/reference/`.
- `magician dump <pak> <model> --hitboxes` prints the model's hitboxes as JSON (`magician.hitboxes/1`). The QA hitbox envelope reads it and measures box and sphere hitboxes as their own shapes, where all were capsules.
- `magician material diff --mode authored|layout|pixels`. Two source materials compare their authored values by default; `pixels` compares two compiled materials' textures by their decoded mips. Dynamic expressions are compared by their text.
- `tools/s2v-patches` adds staging tools to the Source 2 Viewer build `tools/s2v_mcp.py` runs. `place_model` puts a mod's model (its pak mounted ahead of the game's files) into a map, lit and shadowed by the map. `pose_model` holds it on a frame of a clip with chosen body groups, `place_light` adds real-time barn, omni2 and rect lights from entity keyvalues, and `remove_staged` clears them. A gallery shot can now be staged in the map instead of composited over a plate.
- A scenario can hold a mouse button like a key: `@down mouse1` / `@up mouse1` (and `mouse2`) hold the trigger across later directives, and it is let go when the script ends however it ends. Before, `@down mouse1` stopped the scenario with "no key named 'mouse1'".

### Changed
- `magician build` decides "up to date" from the bytes of the sources, of the compiler and the libraries beside it, and of the compiled output, not from sizes and modification times, and says why it recompiles. A source changed during the compile stops the build before packing. The first build after updating recompiles once.
- The temporary image list `build` writes for loose PSDs lives in a folder of its own and names only PSDs no image list in the tree names; a list of the artist's own is never touched.
- `magician build` and `release` pack a material's texture only while a live material names it. When a material changed a slot (a constant became an image, an image's settings changed), the slot's earlier texture stayed in the build tree beside the new one and shipped as an orphan (M031); it is now left out and listed as a material texture no live material names.
- `mod.toml` strings with escapes or single quotes and arrays over several lines read as TOML has them. A `[mod] paks` that is empty or not an array of strings is an error naming the field, where it was ignored, and a `mod.toml` that does not read stops a command run in its folder, where it was taken for no mod. `new` and `init` escape the values they write.
- In-game sessions: `--restore` lints the copy it keeps of each pak it takes out, and refuses before removing a pak the installer would not put back. The session's index says whether the hand-back was verified or failed.
- The release archive carries `cinema/` and `qa/`. The MCP server and the in-game harness run the `magician` in an unpacked toolkit folder before looking for a build.
- Offline QA (`qa/run_qa.py`): its caches are keyed on the bytes of the game's and the mod's paks, the tools and the scripts, so a changed exporter or game exports again. Valve's side is exported only when a step needs it, `--valve-from` refuses a run made on another game or with other settings, an unknown step is refused, and a failing Blender step fails the run.
- The QA motion report grades each pair of pieces on its own deciding observations and links three frames (largest, most visible, first defect). A finding is Valve's own only when every deciding frame has a stock observation within 2 cm on the same materials. Corners at one position with different skin weights are no longer welded into one, and a profile's `lining_coverage` limits grade lining holes.
- `harness/body_study.py` measures cross sections along the imported skeleton's joint spans for any rig (`--span`, `--at`, `--rig`, `--mesh`, `--material`) and reports a girth only for a single closed contour. `tools/rip_heroes.py` reuses an export only when its build, exporter, archive and script match the recorded ones, and exits non-zero when a requested hero fails.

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
