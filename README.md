# Magician

Magician is a headless toolchain for creating, validating, and maintaining Deadlock mods through automation, scripts, and autonomous agents.

It treats a mod the way a compiler treats a program, and each game build as the target. Give it a mod's sources and it builds them, then checks every file against the Deadlock you have installed. It plays the mod on the game's own server with no window, then in the real game, and films it for you to look at. When Valve ships an update, one command tells you what changed under each of your mods. All of it runs from a script or an agent while you're away, or from your own terminal.

**[See it work](https://woflo.dev/magician/)** · [How it compares](#how-it-compares) · [Getting started](#getting-started)

## Made with it

Before you pick a Deadlock toolkit, mine included, look at what its author has released with it.

I'm woflo. These seven are mine, and they're free in **[my store](https://woflo.dev/deadlock-skins/)**:

<table>
<tr>
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/venator-grey-sweatpants/"><img src="docs/showcase/store/venator-grey-sweatpants.jpg" alt="Venator in nothing but grey sweatpants"></a><br><b><a href="https://woflo.dev/deadlock-skins/venator-grey-sweatpants/">Venator in nothing but grey sweatpants</a></b><br>A new body, smoke for guns, 68 reworked animations</td>
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/maid-lash/"><img src="docs/showcase/store/maid-lash.jpg" alt="Maid Lash: N°7, Grand Service"></a><br><b><a href="https://woflo.dev/deadlock-skins/maid-lash/">Maid Lash: N°7, Grand Service</a></b><br>Layered outfit, cloth, effects, HUD art and sound</td>
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/loops-viscous/"><img src="docs/showcase/store/loops-viscous.jpg" alt="Lööps Viscous"></a><br><b><a href="https://woflo.dev/deadlock-skins/loops-viscous/">Lööps Viscous</a></b><br>A cat in a suit of milk, with every ability made breakfast</td>
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/fazclair-light-stick/"><img src="docs/showcase/store/fazclair-light-stick.jpg" alt="Fazclair Official Light Stick"></a><br><b><a href="https://woflo.dev/deadlock-skins/fazclair-light-stick/">Fazclair Official Light Stick</a></b><br>Sinclair's wand as a concert light stick with four looks</td>
</tr>
<tr>
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/lash-grey-sweatpants/"><img src="docs/showcase/store/lash-grey-sweatpants.jpg" alt="Lash in nothing but grey sweatpants"></a><br><b><a href="https://woflo.dev/deadlock-skins/lash-grey-sweatpants/">Lash in nothing but grey sweatpants</a></b><br>Glass gauntlet, gym chalk, a ghost rope and new HUD art</td>
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/xoxo-witch/"><img src="docs/showcase/store/xoxo-witch.jpg" alt="XOXO, Witch"></a><br><b><a href="https://woflo.dev/deadlock-skins/xoxo-witch/">XOXO, Witch</a></b><br>Baba's gun as a rhinestone flip phone that takes selfies</td>
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/lash-ghost-gauntlet/"><img src="docs/showcase/store/lash-ghost-gauntlet.jpg" alt="Lash's Ghost Gauntlet"></a><br><b><a href="https://woflo.dev/deadlock-skins/lash-ghost-gauntlet/">Lash's Ghost Gauntlet</a></b><br>The glass gauntlet by itself, for Valve's Lash</td>
</tr>
</table>

Between late November and Christmas 2026 that was 28 releases in five weeks, with in-game proofs on 15 different builds of Deadlock. [The showcase](docs/SHOWCASE.md) prints Magician's own report on two of the skins, warnings included.

The store plugs into Deadlock Mod Manager, so players add it once and get updates there. Its [catalog](https://github.com/worflor/deadlock-skins) lists the exact files I proved and the build I proved them on. A spare Linux machine watches Steam for new builds and checks every release against those proofs, using a tool of mine called Understudy that isn't public yet.

I also break my own mods on purpose. [Deadlock mod specimens](https://github.com/worflor/deadlock-mod-specimens) is 277 labelled cases made from those releases on build 6950, free for anyone testing a mod manager or a tool of their own.

Other people's mods get the same checks. I ran Magician over 75 of the most downloaded on GameBanana, 10.2 GB in 121 paks, and it got through all of them without a crash. It also raised some false alarms, and [the write-up](docs/research/rule-calibration-6871.md#the-community-corpus) lists them with their fixes.

## How it compares

### The usual way

Most Deadlock mods are made with Blender, Source 2 Viewer and the CSDK, which is the community's build of Valve's tools. Then they're packed and tested by hand. If that's how you work, keep your setup: you still make the art in your own tools, and Magician calls the same compiler.

What it adds is the checking. A missing texture is normally something you find in a match, and a patch can stop a mod working without showing an error. Magician names the file and says what a player would see, before you ship and again after each update.

### Other toolkits

Some of these will suit you better, depending on the job:

| You want to | Use |
|---|---|
| Turn a character model into a hero skin, one guided step at a time, in a Windows app with live previews. It also does guns, materials, cloth, animation, sounds, icons and recoloured effects | [Deadlock Mod Builder](https://github.com/OverseerAlbedo/deadlock-mod-builder) |
| Describe a mod to a coding agent on Windows and have it built, installed, packed for GameBanana and repaired after a patch. It also sets up the modding tools for you | [deadlock-ai-mod-kit](https://github.com/UnExploration/deadlock-ai-mod-kit) |
| Move and restyle the HUD live while the game runs, on Linux | [DeadlockMCP](https://github.com/johnsusek/DeadlockMCP) |
| Check a mod against the game itself, prove it, release it and look after it patch after patch | Magician |

I'm biased about that last row. I'm also the one who has to fix it when a patch breaks one of my seven mods, so Magician has had to be good at it. You can read [how it handled real patches](docs/PATCH-DAY.md#drills) and [what it still gets wrong](docs/STATUS.md#loose-ends).

I built Magician for my own mods and I'll keep building it for them, whoever else turns up. Think of it as a walled garden with the gate left open. It's MIT licensed and works on your mods the same way it works on mine.

## Getting started

You need Deadlock installed through Steam, on Windows 10 or 11 or on 64-bit Linux. Get [the latest release](https://github.com/worflor/magician/releases/latest), unpack it anywhere and put the folder on PATH. Deleting the folder uninstalls it.

Or build it with a stable Rust toolchain. There are no external crates to download:

```
git clone https://github.com/worflor/magician
cd magician
cargo build --release              # target/release/magician (magician.exe on Windows)
```

`magician doctor` checks your setup and gives the fix for anything missing. Building a mod also needs the CSDK, and grading one needs the Source 2 Viewer CLI; [the setup page](docs/reference/setup.md) has the rest.

### Try it on a mod you already have

Put the pak in a folder of its own:

```
cd my-lash-skin                    # holds pak33_dir.vpk
magician init                      # describes the mod in a mod.toml
magician check                     # one verdict, then the evidence
```

Neither command changes your game. The verdict starts like this:

```
my-lash-skin: RE-PROVE  Echo (look, effects, sound) · freeform · unproven  (build 6871)
  lint   warn   0 error(s), 39 warning(s), 0 allowed (deep; fair play freeform)
```

On a first look that's a good result. Nothing in the files breaks the mod, and nobody has recorded seeing it work in game on this build yet. [A mod's folder](docs/reference/mod-folder.md) explains the rest of the report.

To start a new skin, `magician new lash` lays out the folder from the game's own data.

## What it does to a mod

1. **Build the mod and pack it.** `magician build` compiles an addon's sources with the CSDK's compiler, packs what belongs in the mod into one VPK and lints it, working round the compiler's known quirks and naming anything it leaves out. Packing is deterministic: the same compiled files give the same pak, byte for byte, so a proof can name exact bytes.
2. **Check every file the way the game will read it.** Each file in the mod is set beside Valve's at the same path in the build you have installed, and the report says what a player would see if it shipped: a pink checkerboard where a material is missing, a hero that breaks at the next patch because the mod ships Valve's skeleton, a hem you can see through from below. What Valve's own file already does is never blamed on the mod.
3. **Fair play.** Some players don't mind what an enemy looks like as long as they know where to shoot. Others want a skin that changes nothing about how the hero reads in a fight. Magician compares the skin with the stock hero (its silhouette from every side, how far it reaches past the hitboxes, each ability's effect against Valve's) so those players can check before they install. If you make skins, the same numbers show how far a part goes past the limit and where, so you can pull it back in or keep it with a written reason.

   <p>
     <img src="site/img/sil-lash.png" alt="Maid Lash's silhouette over stock Lash, front and side: the skirt adds a bell at the hips" height="200">
     <img src="site/img/sil-viscous.png" alt="Lööps Viscous's silhouette over stock Viscous, front and side: almost unchanged" height="200">
   </p>

4. **Play it with no window.** Deadlock comes with a server that runs a whole match without drawing any of it. `magician headless check` starts it on your own PC, from a private folder and with nothing of your Steam login, and has the hero shoot, reload, swing, jump and cast, once with the mod and once without. Then it compares the two tick by tick. It also fires thousands of rays at the hero from eighteen directions, so a hitbox that a mod's model moved, resized or lost is found and named. It runs on Windows, and on Linux through Wine. It has no textures, effects or sound, which is what the next step is for.
5. **Look at it in the game.** A clean check is not the end. Magician launches the real game, plays the mod's own scenarios, and cuts each take into a contact sheet for a person, or an agent that reads images, to look at. This is what the look caught under Maid Lash's petticoat, before and after the fix:

   <p>
     <img src="site/img/hem-before.jpg" alt="Before: flaps of skin stand off both thighs under the petticoat" width="49%">
     <img src="site/img/hem-after.jpg" alt="After: the stockings sit clean under the petticoat" width="49%">
   </p>

   Filming has a check of its own. Give `magician camera` a recorded match and your shots, and it works out what each one will show before the game is started: who stands in the way, when the camera ends up in a wall, and a better place to put it. Afterwards it reads the films and says which to take again.

6. **Record the proof.** Once someone has looked at the frames, Magician records the game build and the exact bytes they saw.
7. **Survive the patch.** When Valve ships an update, one offline command says what changed under every installed mod: still fine, needs a look in game, or broken, and why.
8. **Sign your work.** `magician sign` puts your name in the mod's own textures, as a pattern too faint to see. It survives the game's texture compression and being shrunk to a quarter of the size, so if somebody posts your skin as their own, `magician verify` finds your name in their copy. Your name is the public key and anybody can check for it. A private key in `MAGICIAN_MARK_SECRET` adds a second pattern only you can find.

[Lint, grading and policy](docs/reference/judging.md) covers what the checks look for and which limits you can move. [The headless server](docs/reference/headless.md) and [the camera](docs/reference/camera.md) have pages of their own.

## A proof belongs to bytes

A clean check only says the files look right. Magician calls a mod proven once somebody has seen it working in the real game, and the proof names the build and the hash of every file they saw.

Rebuild the pak and it's unproven again, even if you only changed one byte. An old proof never carries over to new files, and a check that couldn't run is reported as not checked. [How proofs work](docs/reference/proofs.md) shows the ledger, which is plain text you can read yourself.

## Patch day

This is the job Magician is shaped around: a spare machine that's always on, with Deadlock and your mods installed. When Steam brings in a new build, your scheduler runs one command, offline:

```
magician patchday --capture
```

A few seconds later you know which mods are fine, which need another look in game, and which are broken and why. When Valve re-exported Lash's clips, it said:

```
maid_lash: RE-PROVE (last proven on 6861)
  pak10_dir.vpk: review on 6864: 45 changed original(s), 1 changed stock dependency file(s)
```

`magician reprove` then plays each mod that needs it and puts the pictures in one report. Somebody looks, and `magician reprove accept` records the proof. [The runbook](docs/PATCH-DAY.md) has every failure message and its fix.

## If you run an event

Players want to bring their skins, and somebody has to say which ones are fine. Put everybody's downloads in a folder, as they sent them, and ask:

```
magician policy --template > cup.toml        # every rule you can set, explained
magician judge entries --policy cup.toml --csv answers.csv
```

Each one is allowed, not allowed or undecided, with the rule, the file, the number and the limit, so you can tell the player exactly why. The rules are yours: which heroes, which kinds of file, how much of the silhouette has to stay. A mod can't vouch for itself. One that shows through walls, or shrinks an effect people need to see, is refused. One that hides a config or a script is undecided until you say otherwise, with the file named, and so is anything else no fair-play rule can read. That's never a pass. The answer carries the hash of every pak, so you can check that the skin on the day is the skin you approved.

[Judging other people's mods](docs/reference/judging.md#judging-other-peoples-mods) has the whole of it.

## For scripts and agents

Every command answers with an exit code, so a script knows what to do before it reads a word:

| Exit code | Meaning |
|---|---|
| 0 | Clean, nothing to do |
| 1 | Broken, someone has to act |
| 2 | Bad arguments, or something is missing |
| 3 | Refused on purpose, nothing changed |
| 4 | It loads, but needs proving in game on this build |
| 5 | An update is available (`update --check` only) |

Most of the checking commands take `--json`. The same input gives the same answer, in the same order, every time.

Agents get [an MCP server](mcp/README.md) and two skills: [using-magician](skills/using-magician/SKILL.md) for driving it, and [moving-to-magician](skills/moving-to-magician/SKILL.md) for bringing in mods made another way. The MCP server can't install a mod or launch the game. Those stay commands that something has to choose to run.

Magician never updates itself or checks for updates unless you ask, so the judge doesn't change between two grades. [Commands](docs/reference/commands.md) lists everything it can do.

## How it reads the game

Magician has its own readers for Deadlock's files: paks, textures, materials, and models down to every triangle, hitbox and cloth joint. They're written from scratch with no outside libraries, and checked against Source 2 Viewer's output. None of Valve's files are in this repository or in anything Magician ships. [The technical version](docs/reference/judging.md#reading-the-game-natively) has the formats.

## What it is not

- **Not a GUI.** No windows and no prompts. Commands read files and print text, and JSON where a machine consumes it.
- **Not a Blender add-on.** Blender appears only as an offline renderer for visual QA (`qa/`, `harness/`).
- **Not a mod loader or manager.** Deadlock has no runtime mod API: "loading" is a VPK in an addons folder plus one search-path line in `gameinfo.gi`, and [Deadlock Mod Manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager) already does that well. Magician's install step exists so an automated pipeline can put a mod in the game and take it out again. For players it writes what the manager reads: a release bundle (`magician bundle`) and a static mod source they add to the manager once (`magician source`, [docs/reference/mod-source.md](docs/reference/mod-source.md)).
- **Not an auto-updater.** It won't rewrite your mod for a new build. It tells you exactly what the build changed underneath the mod and whether that breaks it. The fix is still yours, or your agent's.

## Where it's going

I want a mod to get as far as it can before anyone has to open the game, and to get the same answer every time. The headless server is how, and there's a lot more it can be asked. It should play everything a hero does: dashes, slides, ziplines, dying, and the abilities that need somebody to hit. It poses everyone in the match with their real bones, so the camera could stop guessing at poses. And cloth can be worked out from a model's own files, to catch a skirt that explodes before anybody has to see it. [The roadmap](docs/research/headless-roadmap.md) has the order and what each step would let Magician check.

I'm also curious how far small local models can go on the judgements a fixed rule can't make. I mean under a billion parameters, small enough for an ordinary CPU.

The in-game pass needs a desktop, and someone has to look at the pictures before a proof is recorded. [STATUS.md](docs/STATUS.md#between-here-and-fully-unattended) lists what's still in the way of leaving all of it to a machine.

## Documentation

**Using it**

- [Setting up a machine](docs/reference/setup.md): what each part needs, where Magician looks for things, Windows and Linux, updating
- [A mod's folder](docs/reference/mod-folder.md): starting a mod, bringing one in, `mod.toml`, reading `check`
- [Commands](docs/reference/commands.md): every command, exit code and JSON document
- [Lint, grading and policy](docs/reference/judging.md) and [proofs](docs/reference/proofs.md)
- [The patch-day runbook](docs/PATCH-DAY.md)
- [The headless server](docs/reference/headless.md) and [the camera](docs/reference/camera.md)
- [The showcase](docs/SHOWCASE.md): two released skins, and what Magician says about each

**Publishing**

- [Release bundles](docs/reference/release.md) and [hero-page scenes](docs/reference/scenes.md)
- [Your own mod source for Deadlock Mod Manager](docs/reference/mod-source.md), [Nexus Mods](docs/reference/nexus-mods.md) and [Divine Skins](docs/reference/divine-skins.md)

**How it works**

- [What Magician is for](docs/PDD.md), [how it's built](docs/TDD.md) and [the Deadlock facts it relies on](docs/reference/engine.md)
- [Current state and loose ends](docs/STATUS.md), and the [changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md), which also says what's in each folder here

## Credits

Named for The Magnificent Sinclair, Deadlock's own magician. Its sibling, [Mycelium](https://github.com/worflor/mycelium), does the same job for Minecraft mods.

Magician's readers are checked against [Source 2 Viewer](https://github.com/ValveResourceFormat/ValveResourceFormat) (ValveResourceFormat, MIT licence), and `grade`, `footprint` and `index` run its CLI to decompile the game's files. No part of it ships with Magician.

## Licence

MIT: see [LICENSE](LICENSE).

Deadlock and Source 2 are Valve's. Magician is a fan-made tool, not affiliated with or endorsed by Valve.
