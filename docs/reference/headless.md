# The headless server

`magician headless` runs Deadlock's own server with no window, from a private folder, for tests. It is the game's real simulation: `server.dll` and `engine2.dll` as Steam installed them, loading the real models, skeletons, animation graphs and scripts, at 64 ticks a second of game time. It isn't the retail game: a separate process with its own name, started from its own folder, that never touches the player's game, its console or the game seat.

## What a server can't see

A server draws nothing and plays nothing. **Materials, colours, particles, sounds, flicker, the HUD, the hero page and everything else a player looks at or hears are the client's.** A clean headless run says that a mod loads and that the game runs with it. It doesn't say how the mod looks, it isn't a proof, and it never writes to `proofs.tsv`. That still takes a pass in the retail game ([../../ingame/README.md](../../ingame/README.md)).

## Using it

```
magician headless check <mod folder>                   # what the mod changes for the game's own server
magician headless run status 'echo done'               # up, two console commands, down again
magician headless run --script commands.txt --pak pak10_dir.vpk --out logs/
magician headless up --pak pak10_dir.vpk               # leave one running: prints its seat and its folder
magician headless send 0 'status'
magician headless status
magician headless down 0                               # or --all
```

A run's folder (`--out`, else `<headless>/runs/<time>`, the last 10 kept) holds:

| File | What |
|---|---|
| `console.txt` | Everything the server printed |
| `ticks.jsonl` | The record of the ticks (below) |
| `commands.txt` | The commands it was given. Append a line to give it another, from any language |
| `hook.txt` | `ok`, or why this build's update loop can't be hooked |
| `error.txt` | Why the script stopped, when it did |
| `state.txt` | `starting`, `up`, or `ended <exit code> <why>` |
| `stop.txt` | Create it to end the server |

Exit codes: 0 it did as asked, 1 the server died, had to be ended or its script failed, 2 usage, 3 refused (no free seat, or Steam is updating the game).

## Checking a mod

`magician headless check <mod folder | pak>... [--hero NAME]` plays one scene twice at once, with the mod and without, and says what is different. From inside a mod's folder it needs nothing after the verb. The hero is the `mod.toml`'s, else the one the pak's files point at, whether or not that hero can be picked in the game yet.

The game plays its own scene the same every time, so it is kept (`<headless>/stock`, about 3 MB a hero) and the next check of that hero plays only the mod's. It is played anew when the game's files, the script, Magician's version or the code that plays a scene have changed, and with `--fresh`.

The scene is the sandbox map with its four targets made that hero. They are told to shoot until they have reloaded, swing light and heavy, jump, and use each of the four abilities. The check reports:

- **loads**: the server came up with the paks and played the scene to its end.
- **model**, **graph**: what the hero's model and animation graph resolved to, and whether they are the ones it has without the mod.
- **complaints**: warnings and errors in the console that the game's own run hasn't, and any other line it hasn't that names a file of the mod's. A model, graph or clip that is missing or can't be read is one of these, whatever words the engine finds for it.
- **each action**: shots, reload, swings, casts, channel and cooldown, on the same ticks as the game's own or not. The first difference is named, with both ticks.
- **poses**: at how many ticks the animation graph plays the same clips, as far in and blended the same way. A mod may change this on purpose (a clip of another length), so it is told and not judged.
- **hitboxes**: whether a shot at the mod's hero lands where one at the game's does ([below](#rays-and-hitboxes)).

Exit 0 when nothing but poses and the mod's own animation differ, 1 when something else does. `--json` gives `magician.headless-check/1`. The answer is also kept for the exact bytes it was of (`<reference>/<build>/headless.tsv`), and `magician check` repeats it.

Where a complaint bears out one of `lint`'s findings on the mod, such as a file it names that the server failed to load, that is kept in `<reference>/<build>/witness.tsv` as `magician witness` keeps a pass, under `headless:<build>`. A server plays no sound and draws nothing, so its silence counts for nothing.

**Why it can be exact.** The first of the four heroes stands still, and does the same on every tick of every run: twelve runs of twelve on build 6965, eight without a mod and four with one. One of the others walks about and bumps into the rest, and those differ from run to run with no mod at all, so they aren't judged. If something does differ, the game's own scene is played once more first, and what the game doesn't repeat isn't put on the mod. A complaint naming a file the game doesn't have, one the mod ships or its files name, needs no second play.

**What it catches.** The four released skins it was first run on (two for Lash, one each for Venator and Viscous) are clean; Venator's light melee shows 216 of 290 poses the same, because the skin has its own punch. Two copies of a skin broken on purpose are not: with its model's bytes spoiled the hero has no animation graph, no pose and five missing attachments, and with one clip spoiled the engine names that clip. With the hitbox comparison, the same four skins and a pak that changes nothing are still clean, a copy with the head box half as big again is `MOVED` at 17 moments of 17 (up to 10.6 units), and so is a copy with the right hand's box taken out.

**What it leaves open.** A bot uses an ability as it stands: one that needs a target or a place (Lash's grapple) isn't cast, and the report says it did nothing with the mod or without. A pose that is the same says the same clips ran, not that the mod's versions of them look right. And everything under "What a server can't see" is still to be seen in the game.

## Rays and hitboxes

The server can be asked what lies along a line: `check` uses it to compare the two heroes' hitboxes, and a script can use it on the map.

At 17 moments (at rest, and 16 and 48 ticks into each action) the first hero is shot at with grids of rays 3 units apart, from eighteen directions, looking only at its own hitboxes: 115,200 rays a moment. Each ray records the box it hits, by the model's own name for it (`head_capsule`), the bone it follows and its hit group, and how far along. Two boxes are the same one when the bone and the group are, whatever a compiler named them. The two runs' grids are compared ray for ray. The server answers the same on every run: two runs of 108,269 rays that met the hero agreed to a hundredth of a unit on every one, so there is no tolerance to tune, and anything over a tenth of a unit is a difference. A ray that only skims a hitbox, at under 3 degrees, is left out: the last bit of a bone's place decides between a hit and a miss there, and the engine can answer with the skim over a solid hit in front of it. A box that really moved is met square by hundreds of others.

The directions are the six faces of a cube and its twelve edges, and the slanting ones are there for a reason. The engine keeps a box round each hero, the size of the model's own bounds, and looks at the hitboxes only along a line that crosses it. The box doesn't follow the pose: Lash's ends 112 units up, and in Flog his head is at 140 and his arms reach 70 in front of him. A level ray at that height meets nothing. One that comes down through the head and into the box does, so whatever a pose throws past the box is still seen, from its sides and from above.

The map is left out of the question. With the floor in it, a slanting ray stops there, and the engine doesn't look at a hero whose box it would only have entered further on. A skirt makes that box wider, so rays past the ankles that count for the skin wouldn't for the game's own hero, and two identical pairs of feet would differ.

Each grid is 240 units square round a point 60 above the hero's feet, more than twice what a hero fills. If one reaches the end of it all the same, the check says at which moment, and that what is past it wasn't compared.

A mod's animations move its hitboxes, under the same clip names as the game's. So when something differs, the mod is run once more without the clips the game ships itself, and the two causes are told apart:

- **With the game's animations playing**, a difference is the model's: a hitbox added, gone, resized or moved, or other bounds. That is `MOVED`, and exit 1.
- **Only with the mod's clips in**, it is the mod's animation. It is told with its numbers (which boxes, how many rays, how far) and not judged. A skin that stands another way is hit another way, and whether that is fair is not for a ray to say.
- **A box only one of the heroes has** is the model's whatever plays, since no animation takes one off: exit 1, and the box by name.

What this is and isn't. In a match the server runs Valve's files, so **a client-side mod does not change what a real opponent can hit.** It changes what the player sees against what can be hit: a difference here is a visible hero that no longer matches the boxes. On a server that loads the mod (a custom server), it is the boxes themselves. A ray is also not a bullet: no bullet radius, penetration or lag compensation.

The bind position of a bone that the game's clips animate is overwritten by the clips, so moving it in the model changes nothing here. The check is silent on that because the server is.

## Scripts and the record

Between two ticks nothing of the game is running. The server hands that moment over once a tick: what the tick changed is written down, then the script goes on. A script is console commands, one a tick, and lines that begin with `@`:

| Line | What |
|---|---|
| `@wait 64`, `@wait 2s` | Let that many ticks, or seconds of game time, pass (64 ticks are a second) |
| `@watch <who> <field>...` | Record these fields from now on |
| `@take [<who>]` | Record what a camera needs of every hero, or of one: its model, where it stands, which way it faces, its team and its `bones` ([below](#a-run-as-a-take)) |
| `@at 10s` | Go on when the game's own clock is there, and fail if it is past it: two runs that begin together this way stay together |
| `@until <who> <field> <op> <value> [ticks]` | Go on when it is so (`<` `>` `=` `!=`; a number, `true`, `false`, `null`), or fail after that long (10 s) |
| `@mark <words>` | A note in the record at this tick |
| `@step 8` | Let 8 ticks pass, then stand still until there is another line |
| `@ray <x y z> <x y z>` | Record what is first along a line through the world: the point, the surface's normal, the entity, the hitbox and bone if it is one |
| `@scan <who> [step]` | Record eighteen grids of rays at one entity's hitboxes, `step` units apart (2). `rim` counts hits where a grid ends: more than 0 says there may be more of it than was seen |
| `@entities` | List every entity in the record |
| `@fields <class>` | List the fields of a class, and their types |

`<who>` is an entity's class (`CCitadelPlayerPawn`), what it is spawned as (`player`, `citadel_ability_lash_ultimate`), its name (`hero_lash`), its index (`#206`) or `*`. A field is a path of the game's own names, through pointers, handles and lists: `m_iHealth`, `m_CCitadelAbilityComponent.m_vecAbilities[0].m_flCooldownEnd`. `pose` is a field too: what the animation graph is playing, as text that is the same when the pose is. The server only makes one while SourceTV is on (`--set 'tv_enable 1' --set 'tv_delay 0' --set 'tv_snapshotrate 64'`).

`bones` is one more: every bone against its parent, in the order of the model's skeleton, eight numbers each (place, size, turn as x y z w), every fourth tick. It is what the
animation graph made of the whole body, fingers included, blends, aim and all; chained from the hero's own place it puts the bones the hitboxes hang on within 0.03 units of where the server has them (264 poses of
two of Lash's actions). What a client moves by itself, cloth and the twist of a forearm, isn't in it. The engine doesn't describe where these are kept, so they are known by what they look like, and a build where nothing
does records none.

`ticks.jsonl` has one JSON object a line, each with its `tick`. A field is written when it changes, so a reader keeps the last value:

```
{"tick":258,"time":5.125,"new":{"206":{"class":"CCitadelPlayerPawn","kind":"player","name":"hero_lash"}},"set":{"206":{"m_iHealth":740}}}
{"tick":321,"did":"citadel_bot_shoot 1"}
{"tick":323,"time":6.1406,"set":{"292":{"m_iClip":28}}}
{"tick":321,"mark":"shoot"}
```

`time` is the game's own. `gone` lists entities that left, `met` an `@until` that came true, `error` why a script stopped. Tick 1 is the map's first.

**From another program, tick by tick.** `up` with a last line of `@step 1` holds the server after a tick. Read `ticks.jsonl` to its end, decide, append commands and another `@step 1` to `commands.txt`, and read on. No library is needed; from Python this goes round about 90 times a second.

**A hero that acts.** On the sandbox map the four target dummies become any hero with `--set 'citadel_hero_testing_dummy_target <hero id>'` (31 is Lash), with its real model, animation graph and abilities. These commands drive them: `citadel_bot_shoot 1`, `citadel_bot_melee 1` (light; 2 is heavy), `citadel_bot_jump 1`, `citadel_bot_parry 1`, `citadel_bot_give_all_abilities`, then `citadel_bot_use_ability_rate 1` and `citadel_bot_use_ability 1` to `4`.

### A run as a take

With `@take` in the script, the folder of a run is a take for [`magician camera`](camera.md): the marks are its beats, and a shot is judged with everybody in the pose they were in at every moment of
it. Nothing is recorded in the game and nothing of it is started.

```
@until hero_lash m_iHealth > 0 900
@take
citadel_bot_give_all_abilities
citadel_bot_use_ability_rate 1
@mark ultimate
citadel_bot_use_ability 4
@wait 4s
```

```
magician headless run --script ult.txt --out ult --pak pak10_dir.vpk --set 'citadel_hero_testing_dummy_target 31'
magician camera find face --take ult --beat ultimate --at 0.2 --dur 2 --actor Lash --pak pak10_dir.vpk
```

A take of the four heroes is about 0.4 MB for each second of the game.

## The seat

Each server has a seat: a folder under `<headless>/seats/` that looks like the game folder.

- The game's paks, DLLs and programs are **hard links**: about 600 of them, no disk used. The engine only reads them. Everything else (configs and the like, about 11 MB) is a **copy**, so nothing the server writes reaches the game folder. After each run the linked files are compared with how they were, and a change is an error.
- The player's addons, settings, demos and logs are left out. The mods are the ones `--pak` names, in that order.
- It is made in about a second and **removed when the server ends**. A hard link would otherwise keep an old build's 38 GB on the disk after an update. Since every run makes its own, a run always uses the build that is installed.
- The server belongs to the process that started it, through a Windows job, and ends with it however it ends. A killed run leaves only its folder, and the next `headless` command clears that.
- Hard links only work within one drive, so the headless folder has to be on the game's. The default is `work/headless` in the reference folder; `MAGICIAN_HEADLESS` or `headless =` moves it.

Three servers run at once by default (`--seats N`). Each needs about 1 GB of memory on the sandbox map, more on the full one.

## Apart from Steam and the network

- **Offline.** The server gets loopback sockets and nothing else: any other connection fails and no name resolves. It never logs on to Steam, never reaches Deadlock's matchmaking and nobody can join it. It always runs `-insecure`. This is done in the import tables of the modules that open sockets, and a server whose network can't be cut isn't started.
- **Apart from the player's Steam.** The server process can't see where Steam is installed or who is signed in; it uses the seat's own copy of three of Steam's libraries (`steamclient64.dll`, `tier0_s64.dll`, `vstdlib_s64.dll`). Steam doesn't have to be running. Without a Steam folder on the machine, point `MAGICIAN_STEAM_LIBRARY` or `steam_library =` at a folder with those three.
- **Out of an update's way.** A server holds the game's files open, which could make a Steam update fail. No server starts while Steam is updating the game, and one that is running ends itself within a second or so of an update beginning.

## How fast it runs

The server normally sleeps until its next tick is due. Here the sleep moves the server's clock instead, so it runs as fast as the machine computes, and every frame is exactly one tick however long it took. The first two seconds of a map keep to the wall clock, because a hero arrives when its files are read, which takes real time; so does an `@until` for something that isn't in the world yet, so a hero may take as long to load as the wait's limit allows. `--realtime` turns this off. On a 12-thread desktop that was 75 to 80% busy with other work (build 6965), a sandbox server whose four heroes stood idle made 550 to 740 ticks a second, 9 to 11 times real time, with one, two or three servers up. With the heroes acting and every tick recorded, as in a check, it was about 300, and a whole check took 33 seconds. A hitbox scan (115,200 rays) takes about 0.1 seconds, so the 17 of a check are one or two seconds of a run. A mod that differs brings up to two more runs, and on a busy machine checks have taken one and a half to five minutes. Starting up is the slow part and depends on the disk: 4 to 12 seconds when the files are in memory, more than a minute when they aren't and the disk is busy.

## After a game update

Nothing here holds an address or a byte pattern. The server is started, slowed, hooked and cut off through names the engine's DLLs export and import, and entities are found through the game's own class tables. Rays are the exception: the engine's trace function is found by the name of its class (`CNavPhysicsInterface`, from the C++ type information in `server.dll`), but its place in that class's table (slot 3) and the layout of what it is asked and answers are fixed numbers, checked on build 6965. So most updates change nothing. One that takes something away is said plainly:

- **Rays can't be asked, or the answer makes no sense** (every hit says how far along its ray it is and where it is, and the two are held against each other): the check says the hitboxes were not judged and why, and compares everything else. What wasn't looked at is no pass: with nothing broken elsewhere it is exit 4, and the game itself has to show it. The same goes for a run that failed when it was needed to tell the model from its animations.

- **The update loop can't be hooked:** the server runs in real time and takes console commands, and `hook.txt` and the run say what is missing. A line with `@` fails.
- **The entities can't be found, or a field is gone:** the record's first line has `"world":false` and why, or the line that named the field fails with its name.
- **Before a server is started:** `magician patchday --capture` reads the same class tables from the DLLs on the disk, and names any field of these checks that is gone ([PATCH-DAY.md](../PATCH-DAY.md)).
- **The network can't be cut, or the engine's entry point is gone:** no server is started.

## On Linux

The server is the game's Windows one, and Wine runs it: no display, no graphics card, no Steam and no Proton. Every command is the same. It needs:

- **Wine 11.20 or newer**, on PATH or named by `MAGICIAN_WINE` or `wine =`. Older ones can't load Steam's library and are refused. Distributions are often behind; [WineHQ](https://gitlab.winehq.org/wine/wine/-/wikis/Download) has current packages.
- **Deadlock's Windows files**, which Steam for Linux installs anyway, on the same drive as the headless folder (it is made of hard links). Inside a Flatpak or Steam's own container the two can count as separate drives even when they are one. A Windows drive seen from WSL (`/mnt/c`) won't do: Wine can't run a program from there, and Magician says so.
- **Three Windows libraries of Steam's**: `steamclient64.dll`, `tier0_s64.dll` and `vstdlib_s64.dll`. Steam for Linux doesn't carry them. Valve's [SteamCMD for Windows](https://developer.valvesoftware.com/wiki/SteamCMD) does: unpack it, run `wine steamcmd.exe +quit` once so that it fetches the rest of itself (no login), and point `MAGICIAN_STEAM_LIBRARY` or `steam_library =` at its folder.
- **`magician-headless-host.exe`**, the small Windows program that becomes the server. A Linux release has it beside `magician`. In a checkout: `cargo build --release -p magician-headless --target x86_64-pc-windows-gnu`, with MinGW installed.

The first run has Wine set up a folder of Magician's own (`WINEPREFIX`, `wine_prefix =`, else `magician/wine` in the data folder). It copies its Windows files there, which can take a few minutes, once for each version of Wine. The player's own `~/.wine` is never used.
