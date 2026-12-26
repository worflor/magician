# The headless server

`magician headless` runs Deadlock's own server with no window, from a private folder, for tests. It is the game's real simulation: `server.dll` and `engine2.dll` as Steam installed them, loading the real models, skeletons, animation graphs and scripts, at 64 ticks a second of game time. It isn't the retail game: a separate process with its own name, started from its own folder, that never touches the player's game, its console or the game seat.

## What a server can't see

A server draws nothing and plays nothing. **Materials, colours, particles, sounds, flicker, the HUD, the hero page and everything else a player looks at or hears are the client's.** A clean headless run says that a mod loads and that the game runs with it. It doesn't say how the mod looks, it isn't a proof, and it never writes to `proofs.tsv`. That still takes a pass in the retail game ([../../ingame/README.md](../../ingame/README.md)).

## Using it

```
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

## Scripts and the record

Between two ticks nothing of the game is running. The server hands that moment over once a tick: what the tick changed is written down, then the script goes on. A script is console commands, one a tick, and lines that begin with `@`:

| Line | What |
|---|---|
| `@wait 64`, `@wait 2s` | Let that many ticks, or seconds of game time, pass (64 ticks are a second) |
| `@watch <who> <field>...` | Record these fields from now on |
| `@until <who> <field> <op> <value> [ticks]` | Go on when it is so (`<` `>` `=` `!=`; a number, `true`, `false`, `null`), or fail after that long (10 s) |
| `@mark <words>` | A note in the record at this tick |
| `@step 8` | Let 8 ticks pass, then stand still until there is another line |
| `@entities` | List every entity in the record |
| `@fields <class>` | List the fields of a class, and their types |

`<who>` is an entity's class (`CCitadelPlayerPawn`), what it is spawned as (`player`, `citadel_ability_lash_ultimate`), its name (`hero_lash`), its index (`#206`) or `*`. A field is a path of the game's own names, through pointers, handles and lists: `m_iHealth`, `m_CCitadelAbilityComponent.m_vecAbilities[0].m_flCooldownEnd`.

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

The server normally sleeps until its next tick is due. Here the sleep moves the server's clock instead, so it runs as fast as the machine computes, and every frame is exactly one tick however long it took. `--realtime` turns this off. A sandbox server with four heroes makes about 300 ticks a second on a desktop processor with nothing else to do, 4 to 5 times real time, and less when it is shared.

## After a game update

Nothing here holds an address, an offset or a byte pattern. The server is started, slowed, hooked and cut off through names the engine's DLLs export and import, and entities are found through the game's own class tables. So most updates change nothing. One that takes a name away is said plainly:

- **The update loop can't be hooked:** the server runs in real time and takes console commands, and `hook.txt` and the run say what is missing. A line with `@` fails.
- **The entities can't be found, or a field is gone:** the record's first line has `"world":false` and why, or the line that named the field fails with its name.
- **The network can't be cut, or the engine's entry point is gone:** no server is started.

## Windows only

It loads the game's Windows server into a process of its own. On Linux `run` and `up` say so and exit 3.
