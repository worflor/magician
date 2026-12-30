# Magician's 115 rules

What each one says a player would see. Written by site/rules.py from `magician rules --json`. Fair-play findings are warnings until a policy enforces them.

## Fair play

### model-contract (M062)
Error where fair play is enforced.

A replaced model lost or reparented a bone of Valve's, lost an attachment, moved one too far, or changed or added a hitbox. A lost bone is judged by who still names it, since a full skin brings its own mesh, cloth and ragdoll: an error when the model itself still names it (an attachment riding it, a hitbox, a physics part, a cloth node, a mesh's bone list) or the game's client code holds its name and the model has no attachment of that name, the message naming which; otherwise a warning that says what Valve's model hung on it. The hero's anim graphs name bones too (IK and follow targets, root motion), but they pose the animation skeleton, not the model, and Valve's own models lack bones their graphs name (6880). Who names each bone is the bone users index `magician index` writes; without it a lost bone stays an error that says so. The hero's animation poses a bone by name, so a reparented bone its animation skeleton has moves as Valve's whatever its parent, and one it lacks follows its new parent: a reparent is an error only where what the mod hangs on the bone lands or moves a fair-play pixel or more from where Valve's would. A lost attachment is judged by who names it: an error when something the game runs for the model names it (the model's own game data, the vdata of its unit's abilities or of items any hero carries, an animation event in a clip its graphs play, or the client code for a name all of Valve's playable heroes carry), since what is placed there goes to the origin; otherwise a warning that says who does name it (a particle editor preview, another unit's data, nothing). A name Valve's game data gives a role this model's game data gives elsewhere is not looked up on it. Who names each attachment is the attachment users index `magician index` writes. A changed hitbox changes what bullets hit: a fair-play break. A moved attachment on a body bone that still sits near the body is a warning that says how far it moved: a skin with another body shape moves where its effects attach, and that is cosmetic. Near is within 9.4% of the model's size (the square root of its surface), just past the furthest any attachment sits off the body on Valve's 43 heroes (6873 and 6875). Further off, its effect visibly spawns away from the hero: an error. So is a moved attachment held in the hero's own frame (on the root bone, as Valve's camera poses, aim and zipline points are), and one whose place could not be measured. The camera attachments the game names (the model's AttachmentCameraData, and the pivots the client code names in the hero's frame) are held to 1e-4 of Valve's numbers: Valve's copies are bit-identical, a Source 2 Viewer round trip leaves 6.1e-5 at most, and an older viewer's -89.972 for -90 centres the camera. The contract also covers what Deadlock reads from the model beyond its skeleton: a missing or other animation skeleton or AnimGraph 2 reference (the A-pose), a unit-status block that is missing or a list (a CSDK 12 compile: the health bar at the feet): errors. A tagged-sound set Valve's model plays from and ours lacks silences the footsteps enemies listen for, and camera settings other than Valve's change what a player sees around the hero: both fair play, never allowable. A health bar placed elsewhere than Valve's, or another game-data block Valve's model has and ours lacks, is a warning that says what falls back to the game's defaults.

### sound-cue-reduced (M063)
Error where fair play is enforced.

A replaced sound event or file plays quieter, shorter, later, at another speed, over less distance, to fewer players, fewer at once, or not at all compared with Valve's, or many of Valve's cues become one and the same sound. An event is judged by the sounds it plays, measured from their samples, so sounds of the mod's own are fine where they are there, as loud and about as long. Every key of an event that isn't Valve's is measured, known to be harmless, or named as not checked (M144). Enemies rely on those cues: hiding them is a fair-play break. A changed base is read through the game's own base events: one Valve's base inherits from differs only by what lies between, and only a level or a reach there is a finding (louder is M064). A voice line (sounds/vo/), its file or its event, is not judged by its length: Valve's own voices fail that test against each other on 46% of shared lines (`magician corpus`).

### particle-energy (M081)
Warning.

A replaced particle is much brighter (colour x alpha x overbright) or larger than Valve's original. Bigger, brighter effects cover more of the screen and of the hero: Maid Lash's first pass hid him behind a dive streak with 3.4x the coverage and fired a 9x brighter muzzle flash.

### particle-light-caps (M082)
Error where fair play is enforced.

A replaced particle tree has more lights than Valve's, brighter or longer-range lights, a colour with more luminous output, or shadows switched on. Lights wash out the area around the hero and the people in it (Maid Lash's gobo at 2.7x).

### silhouette-fair-play (M124)
Error where fair play is enforced.

Our in-game silhouette is smaller than Valve's in a view: a target is harder to see than the original, a fair-play break. A target is what bullets can hit, a model Valve gives hitboxes (heroes, troopers, bosses, turrets, summons); a model with none (an ability's prop, a trooper's break-off pieces, a companion no one can shoot) is an effect, judged by its own measures.

### hitbox-envelope (M129)
Error where fair play is enforced.

Visible surface lies more than 18 units beyond every hitbox (capsule, sphere or box of the default set), or over 3.5% of it lies beyond 10 units, counting only what Valve's own model at this path does not already have in the same hitbox region: enemies aim at cloth that can't be hit and the silhouette reads as excessive, 'a bit much' (Magician's fair-play line, the defaults of a policy). Never allowable: an allowance does not waive it, and the grade reads the skin as freeform.

### hitbox-envelope-wide (M130)
Warning.

Over 2% of the surface lies more than 5 units beyond every hitbox, beyond what Valve's own model has there: enemies aim at cloth that can't be hit. Precedent: Lady Geist's long dress, 0.6% with a worst point of 5.8 units.

### status-proxy-missing (M131)
Error where fair play is enforced.

A hero material without F_USE_STATUS_EFFECTS_PROXY where every one of Valve's has it: the piece stays visible under invisibility and misses damage flashes.

### hitbox-envelope-taste (M140)
Warning.

Visible surface lies more than 10 units beyond every hitbox, beyond what Valve's own model has there and short of M129's line: enemies aim at cloth that can't be hit. Tasteful overflow is allowed: accept it with a written reason in magician.allow if the silhouette piece earns it.

### fair-play-unchecked (M144)
Warning.

A fair-play comparison could not run on this file: its data, or Valve's original at the same path, did not decode (a new format after a patch, a damaged file), or the model gave nothing to measure. Whether it hides a cue, shrinks the silhouette or overflows the hitboxes is unknown, and unknown is never a pass: the grade's fair play reads fair play not checked until it runs.

### material-flag-fair-play (M152)
Error where fair play is enforced.

A new material on a target (a model Valve gives hitboxes) switches on a feature Divine Skins' material reference marks Avoid for hero skins, and none of Valve's materials on that model has it: F_TRANSLUCENT, F_ADDITIVE_BLEND or F_ADVANCED_TRANSLUCENCY (see-through), F_SELF_ILLUM (glows), F_UNLIT (ignores light and shadow), F_OVERRIDE_BLOOM_AMOUNT (other bloom), F_OVERRIDE_NPR_OUTLINE (another outline) or F_DISABLE_NPR_OUTLINE (no outline). The hero reads differently in a fight. Fair play, never allowable: the skin loads and plays and is labelled freeform, never broken. Valve's own heroes use every one of these somewhere (on 6880, 101 of its 772 hero materials are translucent and 346 glow), so only a feature Valve's model at the same path never uses is said.

### effect-cue-reduced (M174)
Error where fair play is enforced.

A replaced effect shows a player far less than Valve's at the same path: it draws nothing, or draws somewhere else, or is seen later, or reaches much less far, puts up a small part of the picture (area covered x how solid or bright), lasts much shorter, is drawn from much nearer or for fewer players, or no longer follows the size the game gives it on a control point (the ring that shows how far an ability reaches). A replaced picture, material, model or snapshot that one of Valve's effects draws with is judged by what it leaves of that effect, wherever in the game's folders it lies, from far and from close by. A picture is measured on the frames of its sheet that are played, a model in the skin and level of detail it is drawn with. Measured on the compiled system with every child under it, against Valve's measured the same way; colours do not count, so a recolour is silent. A setting that isn't Valve's is measured, known to change nothing a player reads, or named as not checked (M144). The rule cannot tell a cue from a decoration: Valve's idle smoke taken off a hero is a finding too, and an allowance with a reason accepts it.

### material-through-walls (M175)
Error where fair play is enforced.

A material that is drawn over what is in front of it, so a player sees it through walls: a feature of its shader turns the depth test off (F_DISABLE_DEPTHTEST or F_REVERSE_DEPTH on spritecard.vfx, F_DISABLE_DEPTH_TEST on tools_generic.vfx, F_IGNOREZ on solidcolor.vfx), where Valve's material at the same path is hidden, or on a material of the mod's own; or a model or effect of the mod names one of Valve's materials that is, where Valve's file does not. The features were read from the game's compiled shaders (6965). A material only Panorama draws is not judged, and a shader whose depth test is not known is M144.

### effect-through-walls (M176)
Error where fair play is enforced.

An effect that is drawn over what is in front of it, so a player sees it through walls: a renderer with m_bDisableZBuffering or m_bReverseZBuffering, or a system laid over the picture (m_bScreenSpaceEffect), where Valve's effect at the same path has none (or none as large, as solid and as long), or in an effect of the mod's own that no effect of Valve's that does the same leads to. Valve does it in 311 of 18,445 effects (pings, indicators, screen effects).

### game-data-changed (M177)
Warning.

A replaced file of the game's rules (.vdata_c, .vrr_c, .vsurf_c) with values that are not Valve's: each by its path, with both. Either the mod changed them or Valve did after the copy was made. A skin needs no number or rule of the game's changed; which of them the player's own game acts on, and which only the server's, is not established. `magician changes` lists them all.

### sound-stack-changed (M180)
Error where fair play is enforced.

A sound stack of Valve's that the mod changes, drops or takes the name of. Every sound event runs through a stack, which sets how loud it is, how far it carries and who hears it, so one changed stack changes every sound that uses it, an enemy's included, and the sound events themselves say nothing of it (M063). Compared stack by stack with every stack Valve ships. A stack of the mod's own under a new name is nothing to say.

### sound-cue-boosted (M182)
Error where fair play is enforced.

One of Valve's sounds is heard much louder than Valve's, or carries further: footsteps, a reload or an ability come through a fight and from around corners where every other player hears them faintly or not at all. How loud it is heard is measured as a whole: the event's level, the levels of its parts and what is in its sounds, whichever of them was raised (`[fair_play] sound_louder_db`), and a sound where Valve's plays silence counts. An ear is not a level meter, and hears a pitch near 3 kHz far better than one near 150 Hz, so the samples are also weighed as an ear does: a swap that keeps the level and is heard twice as loud counts too (`sound_ear_db`). How far it carries is its distances against Valve's (`sound_reach_ratio`). A little louder, or longer, is M064.

### silhouette-fair-play-angle (M183)
Warning.

Our in-game silhouette is smaller than Valve's seen at an angle, above, below or from the other side, though not in the five straight views (M124): a target is harder to see from there.

## Files and paks

### path-case (M001)
Breaks the mod.

Source 2 looks paths up in lowercase. A path with capitals that the game would look for (it replaces a game file, or the mod names it) is never found, so the original asset shows instead: an error. One nothing looks for (a leftover '- Copy', an exported folder) or one with a lowercase twin in the mod is never read whatever its case: a warning to remove it. So is a font under panorama/fonts/: Panorama finds fonts through fontconfig, which scans folders on disk (Valve ships all 82 of its fonts loose, none in a pak, and names them by family in stylesheets, never by file), so a font in a pak is not read at all (UNVERIFIED in game). Not said of a file the game never reads by kind (M012).

### path-shape (M002)
Breaks the mod.

Backslashes, leading slashes or '..' in a VPK path never match an engine lookup; the file is dead weight. So is a path with a name no file can have (a drive's or stream's colon, a device such as CON), which can also make a tool that unpacks the pak write somewhere else.

### path-listed-twice (M192)
Breaks the mod.

The pak's list names one path twice (also counting case and slashes, which the game's lookup ignores). Only one entry can be the file at that path, and a tool that shows or checks the pak may show the other. Pack the pak again from the files. No packer in use writes such a list.

### uncompiled-source (M010)
Breaks the mod.

The game only loads compiled resources (*_c). A source .vmdl/.vmat/.vpcf in a VPK is ignored.

### loose-media (M011)
Warning.

Raw images and audio (.png, .tga, .wav, .mp3, .psd) are never read by the game; they must be compiled to .vtex_c/.vsnd_c.

### noise-file (M012)
Worth knowing.

Not read by Deadlock (addoninfo.txt, readmes, editor files). Harmless, but it adds size and conflict noise.

### crc-mismatch (M020)
Breaks the mod.

The stored checksum doesn't match the bytes: the VPK was patched by hand or damaged on the way. The game doesn't check it (an icon with a wrong checksum loads and shows, 6916), so nothing else will say that these are not the bytes the pak was made with: what loads may be a damaged copy, and install refuses it. If the bytes are what you meant, pack the VPK again; if not, download it again.

### not-a-resource (M021)
Breaks the mod.

A *_c file that isn't a valid compiled resource fails to load: error model, pink checkerboard, or silence. Worse, the game can take it for a corrupt install: a PNG renamed to .vtex_c made Steam verify the whole game at the next launch (6916), which puts gameinfo.gi back to Valve's and so switches every mod off. `install` refuses it even with --force.

### unreadable-data (M190)
Breaks the mod.

A compiled file has a good header and nothing usable behind it: pixel data or sound samples cut short, a data block that does not decode, a mesh buffer that does not open. The game cannot use it, and what the player gets in its place (nothing, an error model, a crash) is UNVERIFIED per type. A sound whose samples are not the sound its header tells of (silent, another length, far quieter) is the same: the game plays the samples. A cut download or a damaged copy: get the file again, or compile it again.

### data-not-checked (M191)
Worth knowing.

A part of a compiled file is in a form Magician does not read, so nothing here says whether it is sound. Nothing is known to be wrong with it; the check just did not happen.

### vpk-name (M050)
Warning.

Addon VPKs are mounted as pakNN_dir.vpk (NN = 01..99, lowest wins). Other names are skipped by the addons search path and by mod managers' load-order logic.

### vpk-chunked (M051)
Worth knowing.

The pak keeps its data in numbered parts beside it (pakNN_000.vpk). Valve's own paks are made that way and the game reads them. The parts have to travel with it and take its number when it is renamed, and a player who copies only the _dir file has a mod that does nothing. One file is simpler to ship, and `magician install` makes it one. A part that is missing is an error of its own: the pak can't be read.

### vpk-empty (M052)
Breaks the mod.

An empty VPK changes nothing.

### build-artifact (M013)
Warning.

A build input or toolchain byproduct (a panorama image list, a nested VPK, a raw .kv3, a compiler cache) that the game never loads from an addon. It adds size, and a vdata among them is noted in the grade. magician build leaves these out.

### shared-path (M155)
Warning.

Two paks linted together hold the same path with different bytes. The game reads the one in the pak with the lower number, and the other is never drawn or heard (seen on 6916). When every path of the lower-numbered pak is one the other has as well, and the other has more, it is an add-on made for it (a second colour) and this is a note. The same bytes in both are not reported: whichever is read, the result is the same.

### compiled-by (M170)
Worth knowing.

Which compiler built the mod's files: a compiled file's edit info names each compiler with a version it raises when what it writes changes, and the game's own files of each kind carry one version on a build (6880: models 3, clips 21, graphs 27, animation skeletons 14, particles 2, layouts 16, styles 11, sound events 11). Files of another version were built by an older compiler or kit, named where its effect is known (CSDK 12 compiles AnimGraph 2 files in an outdated form, the community pages say). A note, not a fault: whether the game reads an older version as it was made is UNVERIFIED.

### ships-settings-or-code (M179)
Warning.

A cfg, script, key bind list, settings file or compiled shader in the pak, with what it holds. A skin needs none. A .cfg in a pak is read: on 6965 the game's own server ran an addon's cfg/server.cfg by itself as it started, and ran any other when told to exec it; whether the client runs one by itself has not been seen. For scripts, shaders and other settings it is not known. A compiled Panorama script runs when a layout names it, and is a note.

## What a file asks for

### dangling-ref (M030)
Breaks the mod.

This resource depends on a file that exists in neither the mod nor the game build: missing material (pink checkerboard), error model, or missing effect. A file the game never reads (it replaces no game file, and no file the game reads names it) never asks for what it lacks: a warning that says so. A model's reference to an AnimGraph 1 graph (.vanmgrph) or include model (m_refAnimIncludeModels) is a warning: Deadlock ships no such graph and none of Valve's files names one, and no model of Valve's has an include model (6880), and the hero animates from its AnimGraph 2 references, which M062 judges.

### ships-protected-file (M070)
Breaks the mod.

Skeletons (.vnmskel), anim graphs (.vnmgraph) and game data (.vdata) replace the hero's real files. A copy that still holds what Valve's file on this build has (the same bones in the same order, every control parameter the game sets, every entry) plays today and breaks at the next patch that changes Valve's file, which patch day and drift report: a warning that says so. A copy that already lacks some of it is out of date now (the hero animates wrongly, ignores what the game sets, or heroes and items go missing: UNVERIFIED in game): an error that names what. One at a path Valve does not ship replaces nothing: a warning. A model replacement keeps Valve's skeleton and graph.

### replaces-engine-default (M071)
Breaks the mod.

resourcecompiler emits its own copies of the engine's default textures (materials/default/*) next to your materials, and they differ from Valve's. Shipped with other pixels than Valve's, they replace the fallback texture for every material in the game that uses one (an error). A copy that decodes to Valve's own pixels, or sits at a path Valve does not ship, changes nothing in the game and is a warning (seen on three published mods, 6868).

### dropped-dependency (M061)
Warning.

The game's original of this file referenced something that plays (a particle, a sound or sound event, an anim graph or clip, a sound snapshot) and your replacement no longer does: that effect or sound silently stops playing. A material or texture the original drew with and yours does not is a restyle, not a loss: the replacement draws with its own (and the compiler names a texture after its settings, so the same art recompiled has other names).

### stale-leftover (M032)
Breaks the mod.

A file the mod references has no source left in the addon: a compiled leftover of something deleted. It ships the old content (one release shipped five deleted effects this way, one a shock ring at 1.3x Valve's brightness) and no rebuild can ever change it.

### dev-leftover (M033)
Warning.

A particle, material or file whose path marks it as debug content (probe, debug, test, tmp, scratch...) ships in the release. It is a test aid, not art: a probe child spawned on every cast (one release shipped one), a placeholder swatch, an effect nobody meant to show. If it is also a dangling reference, M030/M032 already report that as an error. A material or texture the mod draws with is not reported: it is the art on screen, whatever the exporter named it.

### orphan-new-file (M031)
Warning.

The file doesn't replace anything in the game, and nothing in the mod references it, so it never loads. A reference counts from a compiled file's reference list or from Panorama's own text (a stylesheet's s2r:// url, a script's or layout's file://{images} or file://{resources} path, a layout's script). The model rules do not judge a model that never loads.

### layout-id-missing (M042)
Breaks the mod.

A replaced Panorama layout lacks an element id that Valve's layout at the same path has on this build: the mod's copy is of an older layout, and it masks Valve's new one. The game's code finds panels by id, so an id its client code names (read from the installed client library) is an error: the game stops at launch ('FATAL ERROR: Unable to find child', seen on 6880). An id the code does not name is a warning: Valve's scripts may still look it up. A layout that uses a panel type the game no longer registers (in neither Valve's layout nor the client or Panorama UI library) is an error too: the game cannot parse it, and a required layout such as hud.xml stops the game at launch ('FATAL ERROR: Unable to load layout file') and has Steam mark the install corrupt and verify it, which resets gameinfo.gi. Rebuild the layout from Valve's current file and apply the mod's change to it again.

### sound-events-not-loaded (M156)
Warning.

A sound event file that no manifest lists. The game loads the event files its soundevents/soundevents_manifest.vrman_c names, and those that the manifests in it name, so the events in this one do not exist: starting one plays nothing (seen on 6916 with soundevents/soundevents_addon.vsndevts_c, which other Source 2 games do load). Put the events into a file the game loads. Being in the game's own paks does not make a file loaded: Valve ships that one too, and 13 more in citadel that no manifest reaches.

### recolour-not-drawn (M157)
Warning.

A replacement of one of Valve's materials that nothing draws any more. The model that drew it is replaced as well, by this mod or by one linted with it, and the new model names other materials; no other model or effect of the same heroes, abilities and items names it either. The material is never asked for, so the recolour does not show (seen on 6916). Needs the users index.

### other-data-changed (M178)
Worth knowing.

What a replaced data file changes besides the game's rules: which models, materials, effects, pictures or sounds it names (how a skin points the game at its own files), or the settings of a screen filter, a sound mix, an animation variable or a map part. Listed, not judged: no fair-play rule says what such a change is worth.

### model-document-replaced (M060)
Worth knowing.

Replacing a .vmdl_c replaces the WHOLE model document: hitboxes, attachments, cloth, LODs and anim events come from your file. Run the contract check against the original.

## What Valve changed, and who else sees it

### drift-original-changed (M040)
Warning.

Valve changed the original of a file you replace since you built against it. Your copy may now be missing fixes, attachments or new animations.

### drift-original-removed (M041)
Breaks the mod.

The file you replace no longer exists in this build (moved or renamed), so your replacement does nothing.

### shared-file (M090)
Warning.

The game file this replaces is used by more than one hero, ability or item (Lash's Ground Strike icon is also Majestic Leap's). Replacing it changes all of them for everyone who installs the mod.

### other-hero-file (M092)
Warning.

A mod that replaces one hero's model also replaces a file only another hero uses (read from the build's users index): everyone who installs it sees the other hero changed, though the mod is not about them. A template's sample image left in the addon changes another hero's icons this way. Files shared by several heroes are M090's.

### shared-file-unchecked (M091)
Worth knowing.

Deep lint had no users index for this build (or one from an older Magician), so the files this mod replaces were not checked for other heroes, abilities or items that use them (M090). A shared file it replaces changes those too; unchecked is not clean. `magician index` builds the index, once per build.

## The model

### mesh-unchecked (M100)
Warning.

Part of the model could not be measured (a buffer that doesn't decode, a capped search). Silence there is not evidence: those rules did not run.

### mesh-non-finite (M101)
Breaks the mod.

Vertex positions that are NaN or infinite: triangles spike to infinity across the screen.

### open-sheet-void (M102)
Warning.

An opening in a single-sided piece lets you look at its inside, which the game culls: from that angle you see straight through it (a train, a hem, a sleeve).

### winding-inconsistent (M103)
Warning.

Neighbouring faces disagree on winding: one of them faces inward, so it is culled from outside or lit inside-out.

### normals-flipped (M104)
Warning.

Shading normals point against their faces: visible triangles shade dark or flat, as if lit from behind.

### degenerate-triangles (M105)
Warning.

Zero-area and sliver triangles far above Valve's rate: slivers shade and skin badly, zero-area ones flicker as dots.

### cut-body-void (M106)
Warning.

Body faces were cut away under a garment and nothing backs the cut: wherever the garment lifts or the camera finds a gap, you see through the hero (the bodice-back voids). A warning: it is seen, not a model that fails to work, and on a published mod (6868) nine openings behind the face and at the neck were not visible from the gameplay camera at any pitch or close behind the head.

### backface-shading (M107)
Warning.

Back faces of a two-sided material are what you see from outside: their normals face away, so they shade flat.

### z-fighting (M108)
Warning.

Two pieces share a plane closer than the depth buffer can separate (0.3 mm over 1 cm^2): shimmering stripes as the camera moves.

### self-intersection (M109)
Warning.

More of the model folds through itself at bind than any of Valve's heroes does (visible fold line in units of the model's size, the square root of its surface, against the most Valve's 43 playable heroes have, 6871): its layers flicker along the folds. One fold alone is not a finding: Valve's heroes have them too, and one cannot be told from Valve's construction.

### shell-intersection (M110)
Warning.

More of the model passes through itself at bind than any of Valve's heroes does (a garment through the body, a spool through the bodice; visible crossing line in units of the model's size, the square root of its surface, against the most Valve's 43 playable heroes have, 6871): clips that show along the lines. One crossing alone is not a finding: every Valve hero is built from pieces sunk into each other, about 250 pairs a hero, with the same spread of crossing length as a skin's.

### floating-shell (M111)
Warning.

A piece touches nothing it should rest on, or rests across a surface (at least 20% of its surface area within 0.25 units of it) but is skinned to other bones: it hovers with a gap, or lifts off as soon as the hero moves (the arm band). A gap under one fair-play pixel (6 mm) is not one a camera shows, a hanging part anchored at one small end (a tassel, tuft or button on a collar) is meant to move from its anchor, a piece that meets its substrate at the joint between their bones (a hand at its cuff, a finger on the next) turns about where it touches rather than lifting off, and a piece on a bone that carries nothing else (a ring on its ring bone, a pump on its pump) is a part the rig moves on purpose.

### coordinate-precision (M112)
Warning.

A piece sits so far from the origin that float32 snaps its vertices by an eighth of a pixel or more, and one of its dimensions is held in fewer than eight of those steps: it cannot hold its shape and collapses into flickering slivers. Near the origin, where every hero is, the steps are far under a pixel and a flat card's few quanta of thickness are float32 rounding a plane.

### uv-degenerate (M113)
Warning.

Textured triangles with no UV area inside real UV islands: one texel smears across each.

### uv-overlap (M114)
Worth knowing.

Texels claimed twice, beyond Valve's own rate: the same paint shows in two places (fine for deliberate mirroring).

### uv-stretch (M115)
Worth knowing.

UVs stretched over 4:1 on much of a material: the texture smears along the stretch.

### skin-unnormalised (M116)
Breaks the mod.

Vertex weights that don't sum to 1: those vertices shrink toward the model origin when the hero moves.

### skin-influences (M117)
Warning.

More influences than the mesh stores, or many noise-level weights: dropped influences pop, tiny ones jitter.

### skin-distant-bone (M118)
Warning.

Vertices weighted to a bone far beyond where Valve's model ever weights it: they stretch toward that bone when it moves.

### skin-unweighted (M119)
Breaks the mod.

Skinned vertices with no usable influence, or influences on bones the skeleton lacks: they stay behind while the body moves.

### lod-missing (M120)
Warning.

Fewer LOD levels than Valve's model: at range the engine keeps drawing the heavy mesh.

### lod-silhouette (M121)
Warning.

A lower LOD's silhouette departs from LOD0 more than Valve's does: the hero visibly pops at the switch distance.

### lod-budget (M122)
Warning.

Vertex economy per LOD worse than Valve's (vertices per triangle, LOD triangles, a lower LOD keeping over 1.5x the share of LOD0's vertices that Valve's keeps): GPU cost at range with no visible gain.

### mesh-budget (M123)
Warning.

LOD0 triangles, draw calls, bones or texture memory well over Valve's model: frame cost in team fights.

### seam-crack (M125)
Warning.

Boundary vertices of neighbouring pieces sit a hair apart without welding: a hairline crack shows the background along the seam.

### unreferenced-vertices (M127)
Worth knowing.

Vertices in LOD0's buffers that no triangle uses: memory with no picture.

### material-unused (M128)
Worth knowing.

The default material group lists a material no draw call uses: dead weight in the model's references.

### inside-out-shell (M145)
Warning.

A closed, single-sided piece whose signed volume is negative (and that is over a millimetre thick on average, twice its volume over its area): every face points inward. The game culls it from outside and draws its far inner wall instead, so it reads hollow or flat black (one skin's sleeves). An inverted-hull outline (a slightly larger copy around another piece, wound inside out to draw a line) is not culled into a line in game: it draws an opaque black shape over what it wraps, though Blender and Source 2 Viewer show the line; the finding names it and points to the material's own outline (F_SOLID_COLOR_OUTLINE, F_OVERRIDE_NPR_OUTLINE). Winding and normals agree with each other, so neither M103 nor M104 sees it. Valve's own inside-out pieces at the same place are not blamed.

### lod-inversion (M146)
Warning.

A material has more triangles at a lower LOD than at the one before it (over 1% and 32 triangles, unless Valve's does the same there), or a lower LOD reaches more than 0.5 units (two silhouette pixels) outside LOD0's bounding box, beyond Valve's own reach: the piece gains detail as it recedes, or a decimated vertex spikes out of the mesh, and either pops at the switch distance.

## How it moves

### cloth-flutter (M141)
Warning.

Crunchy fabric: a cloth group that rings for many swings at or above the body's own rhythm (the compiled goal, damping and gravity judged as a damped oscillator at the solver's step) flutters like paper-thin silk the moment the hero moves, however heavy the mesh looks, and with no collision radius or shape on its layers it passes through the body. A group with no damper at all (vertex attraction 0, what a goal-0 joint compiles to) keeps the whole of its swing every step and never settles, however slowly it sways. Valve's own numbers are not blamed unless the mod hangs a bigger mesh on them.

### physics-dropped (M160)
Warning.

Valve's model simulates cloth and ours has none, ours lets cloth through the body where Valve's is stopped by it, or Valve's carries physics parts (a hero's ragdoll, a prop's body) that ours lacks: the pieces Valve's cloth swings hang stiff, and when the model dies, falls or breaks the lost parts are not simulated: they keep their last pose (seen on 6880, a hero's gun left hanging in the air after his death). A model built from a Source 2 Viewer decompile has no cloth, and its ragdoll joints are lost the same way; the compile says nothing. A skin's own cloth with other node counts is its design (M141 judges how it moves); only cloth gone altogether is said. Fair-play neutral: accept it with a reason in magician.allow.

### finger-hinge-backbend (M171)
Warning.

A finger's middle joint in a replacement animation clip bends opposite the flexion seen in the stock clip. The stock clip must show a clear bend on the same skeleton. Absolute primary tracks only: additive clips, runtime blending and IK need separate checks. This is a pose-review warning.

### joint-past-human-range (M172)
Warning.

A wrist, elbow or knee in a replacement animation clip goes past what a body does, further than the stock clip at the same path: an elbow or knee turned off its hinge (twisted or bent sideways), or a wrist flexed, bent back, bent toward either edge of the hand or turned by the forearm past a relaxed body's reach. A hand placed by IK takes whatever turn is left at the wrist, and nothing in the compiler stops it. Absolute primary tracks on the stock skeleton only; runtime IK and constraints need a look in game. This is a pose-review warning.

### attachment-not-on-model (M173)
Breaks the mod.

The mod places something on a named point its own model does not have: an effect in the model's game data (the ambient effect's control points), or an animation event in a clip the mod ships. The game logs 'Unable to lookup attachment' and the effect goes to the model's origin, so it plays at the hero's feet (seen on 6962). The compiler says nothing. On 6880 none of Valve's 42 playable heroes names one its model lacks in its own game data or in a clip its graphs play. A name Valve's own file at the same path names too is left to M062.

### clip-climb-lost (M181)
Breaks the mod.

A replacement animation clip that does not rise as the stock clip at the same path does. A mantle, a jump, a rope and the wait on a zipline's tether carry the climb in the clip's root motion and the body against it. A decompiled clip has its root at rest and the compiler takes no vertical travel back from it, so the climb is lost; put back by taking it off the body as well, it sinks the hero by all of it (seen on 6965: 86 units on a zipline, 141 on a mantle). Read on the hips, and only where they follow the stock clip's rise the whole way: a pose that is merely different says nothing. Absolute clips on the stock skeleton with the stock clip's frames, and a rise of 3 units or more.

### clip-bone-thrown-hidden (M185)
Warning.

A bone in a compiled animation clip sits more than 500 units from its bind position while scaled near zero (under 0.05, on its own track or through a scaled-down ancestor): when animation blending brings the scale back up before the bone returns, geometry weighted to it stretches across the screen for a frame (seen on 6965 on one of Valve's 13,021 clips, a hidden balloon offset thrown 16,866 units away). Keep hidden bones near their parent while scaled down.

## Materials and textures

### light-cookie-texture (M072)
Breaks the mod.

A light cookie (gobo) the engine can't add to its light texture set, so the light renders without its pattern. The set takes BGRA8888 only ('Unable to AddTextureToSet(...): wrong format DXT1 - expected BGRA8888!') and copies a 512x512 mip ('... has no mip levels of size 512x512'). Valve's 15 cookies are all 512x512 BGRA8888: set m_outputFormat "BGRA8888" and author at 512.

### texture-not-pow2 (M073)
Warning.

A model or effect texture whose sides aren't powers of two. Valve ships none under models/ (4 of 12,598 outside panorama and UI, all particle sheets); the compiler refuses non-power-of-two roughness outright ('Cannot filter non-power-of-two texture 74x74'), and other slots lose mips and filter badly at distance.

### svg-path-unsupported (M074)
Breaks the mod.

A Panorama vector image (.vsvg_c, a hero's name logo, an icon) whose path data draws an elliptical arc (A/a). The game's SVG reader checks an arc's flags against an error number that earlier code left behind and never clears, so the whole image fails to load on some builds and not others: 'Error parsing SVG' and 'Unable to parse SVG' in the console, and no image (seen on 6897, a name logo whose umlaut rings were arcs, which loaded on 6875). Where it loads, the renderer skips every arc and says so in the console, 'Don't yet support elliptical arc rendering' (seen on 6875, twice for each of that logo's 16 arcs): what the arcs drew is missing. Quadratic curves (Q/q/T/t) load but the renderer skips them the same way ('Don't yet support quadratic bezier rendering', read from panorama.dll, UNVERIFIED in game): a warning. Draw curves as cubic Beziers (C): a circle is four. Valve's own image at the same path with the same commands is not judged (one of Valve's 655 has an arc, none a quadratic curve, 6897).

### texture-without-uv (M126)
Breaks the mod.

A draw call uses a textured material but has no UVs: the whole piece samples one texel.

### npr-lighting-missing (M132)
Warning.

An opaque hero material without F_USE_NPR_LIGHTING where Valve's all use it: the piece is lit differently from the rest of the hero.

### alpha-test-outline (M133)
Warning.

An alpha-tested material with a non-zero NPR outline mask: the outline traces every cut-out, turning lace into a mesh of dark lines.

### particle-prop-unlit (M134)
Warning.

A lit opaque pbr.vfx material drawn by a particle's C_OP_RenderModels without NPR or self-illum: particle models get no normal lighting, so it renders black.

### texture-parity (M135)
Warning.

A replaced texture shows worse where Valve draws it: smaller than Valve's (stretched up to Valve's size, it blurs), in a format that loses more than Valve's (block artefacts), or with fewer mips than Valve's where its size could hold them (drawn small, it shimmers). A larger image, or another format that keeps as much, shows nothing. A model's morph atlas (`_vmorf`) shipped with its own model is not judged: the compiler sizes it to that model's morphs, and only that model reads it.

### albedo-range (M136)
Warning.

Over 10% of the new materials' area sits outside Valve's own albedo range for this model: the piece reads brighter or darker than everything Valve drew, flattening or blooming in the game's lighting.

### albedo-absolute (M137)
Warning.

Over 5% of the new materials' area is absolute black (under 0.003 linear) or white (over 0.80): blacks lose every fold and read as holes, whites flatten and bloom (Valve's art guide: no absolute white or black). A look, not a fault: the game loads and draws the colours it is given, so it is a warning (6880).

### alpha-coverage-drift (M138)
Warning.

An alpha-tested material whose cut-out coverage changes by more than 30% on over 10% of its tiles at the mip the game samples at 8 m: lace turns solid or vanishes as it recedes, and sparkles in motion.

### alpha-coverage-gameplay (M139)
Warning.

The same coverage drift already at the gameplay distance (4 m): the lace, hair or lashes visibly change density on screen in normal play. A look, not a fault: the game draws every mip it is given, so it is a warning (6880). Author the alpha with coverage kept across mips, or a mip chain that holds it.

### distance-field-dropped (M142)
Warning.

Valve's model carries distance fields (one voxel grid per bone, the ambient occlusion the body casts on itself and the world) and ours has none or fewer: the model loses that occlusion and its contact shadowing, silently (a model built from a Source 2 Viewer decompile always drops them). Fair-play neutral: accept it with a reason in magician.allow.

### pbr-combo-invalid (M143)
Breaks the mod.

A pbr material whose static combo breaks the shader's own rules (F_SHEEN with F_DETAIL, F_GLASS, F_CLOAK, F_TRANSLUCENT, F_UNLIT; F_DETAIL with F_UNLIT; the status proxy without NPR, unlit or self-illum or with F_CLOAK; front-face normals without alpha test and backfaces): the compiler exits 0 and keeps the flags but silently drops the inputs of one feature (F_SHEEN + F_DETAIL loses g_tDetail), and the game has no such shader variant, so the material renders without it.

### texture-mip-starved (M147)
Warning.

A new texture on the model whose mip chain stops early: at 8 m its smallest stored mip still puts over 2 texels on each screen pixel (from the texture's size, its mip count and the UV density on the mesh), so the sampler skips texels and the surface shimmers as the hero or the camera moves. Flat single-colour textures (such as the compiler's 4x4 inline constants) have no variation to shimmer and are skipped.

### default-slot-literal (M148)
Warning.

A replaced material whose texture slot Valve leaves to an engine default (materials/default/...) now holds a one-colour texture more than half the range away from that default's value: the whole surface reads the new value instead. A Source 2 Viewer decompile prints such defaults as literal colours, often the wrong one, and the recompile bakes it in silently (a glass mask of 0 for Valve's 1 drew a summon solid with the hero invisible inside it). Valve's own file is never blamed; a slot the mod fills with a real texture is its own design.

### material-texture-dropped (M149)
Warning.

A replaced material lacks a texture slot Valve's material at the same path sets (a decompile and recompile drops one it did not understand): the game's code still samples it, logs 'Texture g_tAltColor_Reveal doesn't exist in ...vmat!' and 'returning error texture', and draws the error texture wherever that slot is used. Seen in game on a published mod's bow (50 error textures in one pass, none in vanilla), which no other rule reported.

### material-param-unread (M150)
Warning.

A material sets a feature or parameter that none of Valve's materials of the same shader sets on this build. The compiler keeps any name it is given, a typo or another shader's parameter included, and exits 0, so the setting is in the compiled file and does nothing in game. A rim-light strength is the scene's (the game's light rig), not the material's. Valve's materials are the evidence of what the shader reads: a name only one Valve material sets still counts as read.

### material-shader-changed (M151)
Warning.

A replaced material draws with another shader than Valve's material at the same path. A hero's look (its NPR lighting, outline and status-effect overlay) is features of pbr.vfx, so a hero material on any other shader loses them, and the inputs it was given mean something else or nothing. The CSDK's Material Editor starts a new material on environment_texture_set (the DefaultShader in its gameinfo), which is how a skin ends up there.

### draw-error-material (M153)
Breaks the mod.

A draw call at LOD0 has no material, the engine's error material, or a bare name with no folder that is no material in the mod or the game (a modelling tool's slot exported without one, a .001 duplicate): the game draws its error material there, the solid red or checkered piece the community pages report (UNVERIFIED here). None of Valve's hero models has one (6880); Valve's error and dev materials sit on effect models particles draw with their own material, and a draw Valve's model at the same path makes is not said.

### texture-window-split (M154)
Warning.

A pbr material shows one cell of a sheet through a texture transform (a scale of 1/n), and its offset leaves the window across two cells: half of each is drawn. The shader scales a sheet about its middle, so the first cell of n is not at offset 0 but at -(n-1)/2n. Seen in game on 6897 and 6916: a light tube on an eight-column sheet, scale 0.125 and offset 0, drew half of its fourth column and half of its fifth. Only an aimed window is judged: an offset of whole cells, or an expression that moves a window of three cells or more. A pattern stretched to a fraction with no offset is Valve's own habit (ten materials on 6916), so a first cell left at offset 0 with nothing driving it is not seen. Where an expression drives the offset, the static value is what is judged: keep it on the cell the expression starts from, and take the same shift in the expression.

### normal-map-upside-down (M184)
Warning.

A hero's normal map is lit from the wrong side up and down: what should stick out looks pressed in, and grooves look raised. It was made with green down, as DirectX reads it, and Deadlock's hero shader reads green up; flip the green channel of the map it is built from. The two are told apart by the map itself: across a surface, the slope one way changes down the map as the other slope changes across it, so the two agree all over, with opposite sign once green is flipped.

## Effects and sound

### sound-louder (M064)
Warning.

A replaced sound plays a little louder, longer or further than Valve's. It pushes the hero over the game's mix and masks other players' cues. Much louder or further is M182.

### sound-format-parity (M065)
Worth knowing.

A replaced sound file has another sample rate or channel count than Valve's file at the same path (most of Valve's are mono, 44,100 Hz), said with both lengths and the pitch and volume the game's event plays it at. Heard in game on 6880, it plays right: a 48,000 Hz file and a stereo file play at their own speed and pitch, a stereo file through a hero's 3D event is placed and as loud as a mono one, and played flat (`play`) it keeps its channels apart. So it is a note, not a fault: a replacement that sounds sped up or quiet comes from its own content or its event (M063, M064), not its format. CSDK 13 resamples a 48,000 Hz WAV to 44,100 Hz when it compiles one.

### particle-class-list (M083)
Breaks the mod.

A particle function sits in a list whose registry doesn't have its class: the game logs 'Function "..." not found while loading particle system'. A constraint (C_OP_WorldTraceConstraint) in m_Operators crashed the game outright: an access violation executing a null pointer in particles.dll the first time the effect played. Valve's 133 uses of that class all sit in m_Constraints.

### particle-unreached (M084)
Warning.

A replaced particle that nothing in the game names: no hero, ability or item data, no model, clip, map, layout or other particle references it, the client code does not name it, and nothing in the mod does. The game never plays it, so the change does not show (a recolour of an unused file, found today with `dumpparticlelist` in a match). Valve ships thousands of such particles, many of them effects of older versions of abilities: 3,758 of 18,043 on 6877. The list is built by `magician index` with the users index; a particle the code built a name for at run time would not be seen here, but none was found: on 6880 every particle `dumpparticlelist` showed live across seven heroes' abilities, melee and deaths (335 systems) is one the game names.

### particle-format (M158)
Breaks the mod.

A particle effect whose data names the generic format. A compiled effect names the particle format and its version (all 18,369 of Valve's do on 6942, in seven versions), and the game drops one that says generic: nothing is drawn and nothing is logged. Seen on 6942: a weapon whose light, badge and shots are particles went dark, its values unchanged. It is what is left of an effect that a tool took apart and wrote again. Compile it, or keep the sixteen bytes after the data's first four as they were.
