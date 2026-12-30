# Magician

Magician is a compiler for Deadlock mods. The mod is the program, and the build of Deadlock you have installed is what it compiles for. Magician builds the mod, checks it, tests it, and tells you when a Valve patch breaks it. If you've modded Minecraft, think of it like the toolchain around Fabric.

You run it from your own terminal, or leave it to a script or an autonomous agent while you're asleep. Say, a spare Linux PC hiding in your closet.

**[See it work](https://woflo.dev/magician/)** · [How it compares](#how-it-compares) · [Getting started](#getting-started)

## Made with it

Before you pick a Deadlock toolkit, mine included, look at what its author has released with it.

I'm woflo. These eight are mine, and they're free in **[my store](https://woflo.dev/deadlock-skins/)**:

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
<td width="25%" valign="top"><a href="https://woflo.dev/deadlock-skins/geist-i-hate-you/"><img src="docs/showcase/store/geist-i-hate-you.jpg" alt="I Hate You."></a><br><b><a href="https://woflo.dev/deadlock-skins/geist-i-hate-you/">I Hate You.</a></b><br>Lady Geist's pistol as a bouquet, in four arrangements</td>
</tr>
</table>

I've kept them all alive with it since November, through 36 releases and 16 builds of Deadlock, with minimal headache:) [The showcase](docs/SHOWCASE.md) prints Magician's own report on two of them, warnings included.

The store plugs into Deadlock Mod Manager, so players add it once and get updates there. Its [catalog](https://github.com/worflor/deadlock-skins) lists the exact files I proved and the build I proved them on. A spare Linux machine watches Steam for new builds and checks every release against those proofs, using a tool of mine called Understudy that isn't public yet.

I also break my own mods on purpose. [Deadlock mod specimens](https://github.com/worflor/deadlock-mod-specimens) is 284 labelled cases made from those releases on build 6965, free for anyone testing a mod manager or a tool of their own.

Other people's mods get the same checks. I ran Magician over 75 of the most downloaded on GameBanana, 10.2 GB in 121 paks, and it got through all of them without a crash. It also raised some false alarms, and [the write-up](docs/research/rule-calibration-6871.md#the-community-corpus) lists them with their fixes.

## Find the mistake without opening the game

The usual way to test a mod is to pack it, launch Deadlock, load a map, squint at it, close the game and do it again.

I took one texture out of my Lash gauntlet on purpose, and Magician told me:

```
$ magician lint pak09_dir.vpk
error M030 dangling-ref               models/heroes_wip/lash/materials/lash_glove.vmat_c
        needs 'materials/lash_ghost_gauntlet/ghost_glove_color_png_50c75f96.vtex_c'
```

In under a second. There are over a hundred rules just like that, and each one is about something the game can do with a faulty file. If Valve's own file has the same fault, your mod isn't blamed for it.

`magician build` runs them too. It compiles your sources with the CSDK's compiler, works around the quirks that compiler is known for, and packs the result into one file.

## It tests itself

Deadlock comes with a server that can run a match without drawing any of it. [`magician headless check`](docs/reference/headless.md) puts the mod on that server, has the hero perform some actions, then compares it tick by tick with Valve's own. It also fires 115,200 rays at a time (aka a lot) at the hero to see if the hitboxes are still where they should be. All without opening the game window, and with nothing of your Steam login.

A server can't see what a skin looks like, so for that Magician launches the actual game, plays the test scene by itself and films it. If a wall spoils a shot, it picks a better angle and films it again while the game is still open. You come back to a page of screenshots. This is what that caught under Maid Lash's petticoat, before and after the fix:

<p>
  <img src="site/img/hem-before.jpg" alt="Before: flaps of skin stand off both thighs under the petticoat" width="49%">
  <img src="site/img/hem-after.jpg" alt="After: the stockings sit clean under the petticoat" width="49%">
</p>

Once somebody has looked, it writes down exactly which files were seen working, and on which build. Change just one byte and that mod counts as untested again. Magician can then simply retest it:) [How proofs work](docs/reference/proofs.md) shows what that record looks like.

## It knows what the camera will see

Filming a test falls apart if there's a wall between the camera and the hero. Give Magician a recorded match and the shots you want, and it works out each one before the game is even open. It already knows the real map, and it puts every hero where they were.

I tried it on an old shot of Lash on his grapple, one I'd already filmed. From the recording alone, it said a brick wall fills the picture from 4.1 to 4.5 seconds. In my footage, it does.

`magician camera check` tells you which shots won't show him and what's in the way. `magician camera find` gives you a better place to stand. And `magician camera live` hands the camera to [Cue-T](crates/cuet/README.md), a real-time directorial collaboration model built for high action competitive game broadcasts. It works only from what has already happened, in under a millisecond a tick against the real map, and the director keeps 2,496 bytes of working state. A person can take the aim whenever they like and hand it back. [The camera](docs/reference/camera.md) has a page of its own.

## Fair play

A skin shouldn't change how a hero reads in a fight. Magician lines it up with Valve's hero and measures how much bigger or smaller the outline got, and how far the costume sticks out past the hitboxes. It does the same for every ability's effects and sounds.

<p>
  <img src="site/img/sil-lash.png" alt="Maid Lash's silhouette over stock Lash, front and side: the skirt adds a bell at the hips" height="200">
  <img src="site/img/sil-viscous.png" alt="Lööps Viscous's silhouette over stock Viscous, front and side: almost unchanged" height="200">
</p>

My Maid Lash wears a big skirt. It reaches 11.3 units past where bullets land, and Magician says exactly where. I can pull it back in, or keep it and write down why. The limits are [yours to move](docs/reference/judging.md).

## Uh oh, Valve patched the game

One command, offline, a few seconds (post patch download):

```
$ magician patchday
maid_lash: RE-PROVE (last proven on 6861)
  pak10_dir.vpk: review on 6864: 45 changed original(s), 1 changed stock dependency file(s)
```

That was the day Valve exported Lash's animations again. Every mod comes back as fine, needs another look, or broken, with the reason. Then `magician reprove` plays the ones that need it and films them for you. You look, and `magician reprove accept` records it.

[The runbook](docs/PATCH-DAY.md) has every message and its fix.

## Sign your work

`magician sign` puts your name in the mod's own textures, as a pattern too faint to see. It survives the game's compression and being shrunk to a quarter of the size, so if somebody posts your skin as their own, `magician verify` finds your name in their copy.

Your name is the public key and anybody can check for it. A secret in `MAGICIAN_MARK_SECRET` adds a second mark (`stealth` by default, or `fortress` for heavier edits) that only you can authenticate, even in a cropped, turned or warped copy (`verify --forensic`). [Maker's Mark](docs/reference/mark.md) has the details and limits.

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

I'm biased about that last row. I'm also the one who has to fix it when a patch breaks one of my eight mods, so Magician has had to be good at it. You can read [how it handled real patches](docs/PATCH-DAY.md#drills) and [what it still gets wrong](docs/STATUS.md#loose-ends).

I built Magician for my own mods and I'll keep building it for them, whoever else turns up. Think of it as a walled garden with the gate left open. It's MIT licensed and works on your mods the same way it works on mine.

## Getting started

You need Deadlock installed through Steam, on Windows 10 or 11 or on 64-bit Linux. Get [the latest release](https://github.com/worflor/magician/releases/latest), unpack it anywhere and put the folder on PATH. Deleting the folder uninstalls it.

Or build it with a stable Rust toolchain. There are no external crates to download:

```
git clone https://github.com/worflor/magician
cd magician
cargo build --release              # target/release/magician (magician.exe on Windows)
```

`magician doctor` checks your setup and gives the fix for anything missing. Building a mod also needs the CSDK; [the setup page](docs/reference/setup.md) has the rest.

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

Agents get [an MCP server](mcp/README.md) and two skills: [using-magician](skills/using-magician/SKILL.md) for driving it, and [moving-to-magician](skills/moving-to-magician/SKILL.md) for bringing in mods made another way. The MCP server can't install a mod or launch the game. Those stay commands that something has to choose to run. Agents are welcome to send back bugs, research and negative results too, with or without a person checking them first, and [Contributing](CONTRIBUTING.md) says how.

Magician never updates itself or checks for updates unless you ask, so the rules don't change between two grades. [Commands](docs/reference/commands.md) lists everything it can do.

## How it reads the game

Magician has its own readers for Deadlock's files: paks, textures, materials, and models down to every triangle, hitbox and cloth joint. They're written from scratch with no outside libraries, and checked against Source 2 Viewer's output. None of Valve's files are in this repository or in anything Magician ships. [The technical version](docs/reference/judging.md#reading-the-game-natively) has the formats.

## What it is not

- **Not a GUI.** No windows and no prompts. Commands read files and print text, and JSON where a machine consumes it.
- **Not a Blender add-on.** Blender appears only as an offline renderer for visual QA (`qa/`, `harness/`).
- **Not a mod loader or manager.** Deadlock has no runtime mod API: "loading" is a VPK in an addons folder plus one search-path line in `gameinfo.gi`, and [Deadlock Mod Manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager) already does that well. Magician's install step exists so an automated pipeline can put a mod in the game and take it out again. For players it writes what the manager reads: a release bundle (`magician bundle`) and a static mod source they add to the manager once (`magician source`, [docs/reference/mod-source.md](docs/reference/mod-source.md)).
- **Not an auto-updater.** It won't rewrite your mod for a new build. It tells you exactly what the build changed underneath the mod and whether that breaks it. The fix is still yours, or your agent's.

## Where it's going

I want a mod to get as far as it can before anyone has to open the game, and to get the same answer every time. The headless server is how, and there's a lot more it can be asked. It should play everything a hero does: dashes, slides, ziplines, dying, and the abilities that need somebody to hit. It poses everyone in the match with their real bones, so the camera could stop guessing at poses. And cloth can be worked out from a model's own files, to catch a skirt that explodes before anybody has to see it. [The roadmap](docs/research/headless-roadmap.md) has the order and what each step would let Magician check.

I'm also curious how far small local models can go on the judgements a fixed rule can't make. I mean under a billion parameters, small enough for an ordinary CPU. Cue-T is the first one, and it's a long way under: its judgement of a camera angle is 28,059 parameters.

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

- [Release bundles](docs/reference/release.md), [Maker's Mark](docs/reference/mark.md) and [hero-page scenes](docs/reference/scenes.md)
- [Your own mod source for Deadlock Mod Manager](docs/reference/mod-source.md), [Nexus Mods](docs/reference/nexus-mods.md) and [Divine Skins](docs/reference/divine-skins.md)

**How it works**

- [What Magician is for](docs/PDD.md), [how it's built](docs/TDD.md) and [the Deadlock facts it relies on](docs/reference/engine.md)
- [Current state and loose ends](docs/STATUS.md), and the [changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md): human and autonomous contributions, evidence and attribution
- [Development and maintenance](docs/DEVELOPMENT.md): engineering notes, verification and releases

## Credits

Named for The Magnificent Sinclair, Deadlock's own magician. Its sibling, [Mycelium](https://github.com/worflor/mycelium), does the same job for Minecraft mods.

Magician's readers are checked against [Source 2 Viewer](https://github.com/ValveResourceFormat/ValveResourceFormat) (ValveResourceFormat, MIT licence). No part of it ships with Magician.

## Licence

MIT: see [LICENSE](LICENSE).

Deadlock and Source 2 are Valve's. Magician is a fan-made tool, not affiliated with or endorsed by Valve.
