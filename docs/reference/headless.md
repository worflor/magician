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
| `commands.txt` | The commands it was given. Append a line to give it another, from any language |
| `state.txt` | `starting`, `up`, or `ended <exit code> <why>` |
| `stop.txt` | Create it to end the server |

Exit codes: 0 it did as asked, 1 the server died or had to be ended, 2 usage, 3 refused (no free seat, or Steam is updating the game).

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

The server normally sleeps until its next tick is due. Here the sleep moves the server's clock instead, so it runs as fast as the machine computes, and every frame is exactly one tick however long it took. `--realtime` turns this off.

## Windows only

It loads the game's Windows server into a process of its own. On Linux `run` and `up` say so and exit 3.
