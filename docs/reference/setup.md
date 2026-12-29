# Setting up a machine

What each part of Magician needs, where it looks for things, what runs on which system, and how to update it.

## What each part needs

| You want to | You need |
|---|---|
| Inspect a pak (`ls`, `diff`, `refs`, `dump`, `kv`, `textures`, `verify`), prove an expression (`expr`) | nothing else |
| `init`, `check`, lint, mesh and cloth reports, `pack` (it lints what it packs), `witness`, `corpus`, drift, `patchday`, `install`, `scene`, `new` | Deadlock installed |
| `index` | Deadlock |
| `footprint`, `grade` | Deadlock. Magician reads the game's data files itself and keeps them per build in the reference folder |
| `build`, `release`, `sign` | Valve's CSDK 13, the community-distributed build that carries `resourcecompiler.exe` (setup notes in [docs/reference/engine.md](engine.md#the-compiler-csdk-13)); on Linux, Wine to run it |
| `headless` | Deadlock. On Linux also Wine 11.20 or newer and three Windows libraries of Steam's ([headless](headless.md#on-linux)) |
| `session`, `reprove` | Python 3.11 or newer, standard library only, and the desktop the game is shown on. On Linux that is an X display (XWayland under a Wayland desktop) with libX11 and libXtst (`libx11-6`, `libxtst6` on Debian and Ubuntu), and libXRes (`libxres1`) when Steam is sandboxed, as the Flatpak is; `python ingame/gameos.py` says what this machine has, and a harness tool that lacks a piece names it before it takes the game seat or launches anything |
| `bundle`, `source`, `publish nexus`, the MCP server | Python 3.9 or newer, standard library only; `bundle` and `source` use Pillow for preview images, and `publish nexus` needs a Nexus Mods API key |
| Offline visual QA (`qa/`, `harness/`) | Blender 5.2 and the Source 2 Viewer CLI; some scripts use Pillow, numpy and scipy |
| `camera check`, `camera find`, `camera cover`, `camera live` | Deadlock, and a Python venv with [Boon](https://pypi.org/project/boon-deadlock/), which reads the recording: `python -m venv <folder>`, `<folder>\Scripts\pip install boon-deadlock` (`<folder>/bin/pip` on Linux), then `cinema_venv = <folder>` in the config file. `doctor` says when it is there. `camera seen` and `camera compare` also need ffmpeg |
| The film kit (`cinema/`) | the same, ffmpeg and the CSDK; see its README |

Windows Defender now and then takes a program built minutes ago for a threat, on a guess (the name it gives ends in `!ml`). If a `magician.exe` you built is gone, Windows Security's protection history lists it and can restore it. [The release](https://github.com/worflor/magician/releases/latest) is the same program, and is scanned before anybody is told about it.

## Where it finds things

Magician finds Deadlock through Steam's own library list. Everything it derives from a build (baselines, sidecars, indexes, in-game passes) goes to a reference folder. Each location is a flag, then an environment variable, then a line in a config file, then discovery:

| Location | Flag | Variable | Config key | Otherwise |
|---|---|---|---|---|
| Deadlock's `game` folder | `--game` | `DEADLOCK_GAME` | `game` | found through Steam |
| Reference folder | `--reference` | `MAGICIAN_REFERENCE` | `reference` | `magician/reference` in the data folder (below) |
| Findings cache | `--no-cache` turns it off | `MAGICIAN_CACHE` | | the cache folder (below) |
| Valve's CSDK | `--csdk` | `MAGICIAN_CSDK` | `csdk` | none: `build`, `release` and `sign` ask for it |
| Wine and its prefix, for Valve's compiler on Linux | | `MAGICIAN_WINE`, `WINEPREFIX` | `wine`, `wine_prefix` | `wine` on PATH; `magician/wine` in the data folder |
| Source 2 Viewer CLI | `--vrf` | `MAGICIAN_VRF` | `vrf` | `Source2Viewer-CLI` on PATH |
| The mods `patchday` checks | `--mod` (each one) | `MAGICIAN_MODS` | `mods` | the nearest folder, from the working one upward, with mods one or two levels below it |
| Policy ([judging](judging.md#policy)) | `--policy` | `MAGICIAN_POLICY` | `policy` | the built-in defaults |
| Days a session's raw frames stay | | `MAGICIAN_KEEP_DAYS` | `keep_days` | `3` (`never` keeps them) |
| Game lock | | `MAGICIAN_GAME_LOCK` | `game_lock` | `<reference>/work/ingame-game.lock` |
| Headless servers' folders and logs, on the game's own drive | | `MAGICIAN_HEADLESS` | `headless` | `<reference>/work/headless` |
| Steam's client library, for a headless server | | `MAGICIAN_STEAM_LIBRARY` | `steam_library` | Steam's own folder ([on Linux it needs naming](headless.md#on-linux)) |
| The Windows half of a headless server, on Linux | | `MAGICIAN_HEADLESS_HOST` | `headless_host` | beside `magician` |
| Steam, for the in-game harness to launch the game | | `MAGICIAN_STEAM` | `steam` | Windows: the `SteamExe` Steam records; Linux: `steam` on PATH, else the Flatpak's |
| The toolkit folder | | `MAGICIAN_HOME` | `home` | the folder above the program that holds `ingame/mod_session.py`, else the checkout it was built from |
| The Python that has Boon, for the camera | | `CINEMA_VENV_PY` (the program itself) | `cinema_venv` (the venv's folder) | the Python above, when it has Boon itself |
| Python | | `MAGICIAN_PYTHON` | `python` | `python` or `python3` on PATH (or `py -3` on Windows) |
| Update source ([below](#staying-current)) | `--source` | `MAGICIAN_UPDATE_SOURCE` | `update_source` | the latest release of this build's repository |

Each system's own folders are the defaults:

| | Windows | Linux |
|---|---|---|
| Config file (`MAGICIAN_CONFIG` overrides) | `%APPDATA%\magician\config.txt` | `$XDG_CONFIG_HOME/magician/config.txt` (`~/.config/...`) |
| Data folder (the reference folder lives in it) | `%LOCALAPPDATA%` | `$XDG_DATA_HOME` (`~/.local/share`) |
| Cache folder | `%LOCALAPPDATA%\magician\cache` | `$XDG_CACHE_HOME/magician` (`~/.cache/magician`) |
| Steam's library list | the registry's `SteamPath`, then Program Files | `~/.steam/steam`, `~/.local/share/Steam`, the Flatpak's and the Snap's |

The config file is one `key = value` per line, written as the machine writes paths (on Linux, `game = /srv/steam/steamapps/common/Deadlock/game`):

```
# where Magician finds things on this machine
game      = E:\Games\SteamLibrary\steamapps\common\Deadlock\game
reference = E:\deadlock-reference
csdk      = E:\Tools\Reduced_CSDK_13
vrf       = E:\Tools\Source2Viewer-21.1\cli\Source2Viewer-CLI.exe
mods      = E:\mods
```

`magician paths` prints every location and where the answer came from, except Steam, which only the in-game harness uses (`python ingame/gameos.py` prints it). The Python tools around the game read the same file through `ingame/gamepaths.py`, so the harness and the CLI always agree on where the game and the game lock are.

The first command run on a new build captures that build's baseline into the reference folder, as `magician baseline` would, so later drift checks have it. It does that only for this machine's own game (found through Steam or named in the config file), never for one a flag or `DEADLOCK_GAME` points at, which is often a drill's copy.

## Platforms

Magician is the same program on Windows and Linux. Deadlock is a Windows game that Linux runs through Proton, and a mod is the same thing on both: a VPK in the game's `citadel/addons` and one search-path line in `gameinfo.gi`. So everything that reads or writes files behaves the same, and the systems differ only where the system itself is asked something: where things live, whether the game is running, and how the in-game harness types and looks. The Linux release starts on any x86-64 system with glibc 2.28 or newer.

| | Windows | Linux |
|---|---|---|
| The build and its tests | proven | proven, on Ubuntu 24.04 |
| Reading the game: `doctor`, `paths`, `check`, `lint`, `drift`, `patchday`, `grade`, `footprint`, `index`, the MCP server | proven | proven against a real install. Maid Lash's grade record is byte for byte the Windows one |
| Writing: `install`, `uninstall`, `prove`, `scene install`, `update` | proven | proven on scratch game folders and toolkits. The game is found in Steam's native, Flatpak and Snap homes |
| `bundle`, `source` | proven | proven: a bundle of a real release is byte for byte the Windows one, preview images aside (the same pixels, encoded by that system's Pillow) |
| `build`, `release` | proven | proven under Wine, which runs Valve's compiler: Maid Lash's addon compiles to the same bytes as on Windows in 550 of its 551 files, and the one left differs between any two compiles |
| The in-game harness and the film kit: `session`, `reprove`, `cinema/` | proven | the harness launches the game, types into it, captures it and closes it on Fedora 44, under Proton. `cinema/` has been tried on a test window |

On Linux the harness runs the game on Fedora 44, with Flatpak Steam and Proton. On build 6965 its own check (`python ingame/prove_harness.py`: launch, seat, console, capture, stop) passes there with an Nvidia card and Nvidia's driver, run by a script that sets up Steam and a display of its own first. Earlier tries on build 6891 ended in graphics driver faults, on an Intel card and on the open Nouveau driver. On another Linux desktop or a Steam Deck, run that check first; it writes a report. Steam and the harness must be on the same display, and a sandboxed Steam needs libXRes for the harness to tell which process owns the game's window.

## Staying current

Magician never updates itself and never looks for an update. It touches the network only when you run `magician update` or pass `--updates` to `doctor` (or run `magician publish nexus`, whose job is an upload): a grade is worth something only while the judge stays the same, and Magician writes into a game install.

```
magician update --check            # exit 0 current or ahead, 5 an update is available, 3 could not check
magician update --dry-run          # what applying it would do, changing nothing
magician update                    # apply it
```

`--check` also says whether updating would change judgement (the lint rules, the grading rubric, the built-in policy), so you know to re-run `lint` and `grade` on your mods afterwards. `update` acts on what the folder is. A release install checks the archive against the release's `SHA256SUMS`, swaps the files in and deletes the old ones (on Windows the program that was running stays in `.magician-previous` until the next update); a step that fails puts every file back (exit 1). A git checkout fast-forwards its branch and rebuilds, and refuses local changes. Either is refused (exit 3, nothing changed) while a game session holds the seat.

The update source is the repository's latest release unless you name another: an https URL, or a folder holding a release's files, which is how a machine with no internet, or a fleet, updates from one copy. The checksum catches a damaged download; it is not a signature, so the trust is the address, or the folder, you named. Updating replaces the toolkit's own files, so keep your scenarios and mods outside it.
