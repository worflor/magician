"""Where the game, the reference folder and the game lock are, resolved exactly as the magician CLI resolves them.

The harness, the QA scripts, the bundler and the film kit all ask this module, so they agree with the CLI. Each
location is an environment variable, then a line in the config file, then discovery or a default (the CLI also takes
flags; `magician paths` prints the same answers with their sources):

    game       DEADLOCK_GAME        config `game`       else Deadlock found through Steam's library list
    reference  MAGICIAN_REFERENCE   config `reference`  else the platform's data folder: %LOCALAPPDATA%/magician/reference
                                                        on Windows, $XDG_DATA_HOME/magician/reference (~/.local/share/...)
    work       <reference>/work (harness, QA and film output)
    game_lock  MAGICIAN_GAME_LOCK   config `game_lock`  else <reference>/work/ingame-game.lock
    magician   MAGICIAN_EXE                             else this toolkit's target/release build, else `magician` on PATH

The config file is MAGICIAN_CONFIG, else %APPDATA%/magician/config.txt on Windows, $XDG_CONFIG_HOME/magician/config.txt
(~/.config/magician/config.txt) elsewhere: one `key = value` per line, `#` comments. From a shell:

    python -I gamepaths.py game        (also: citadel, console_log, reference, work, game_lock, vrf, csdk, config, magician)

prints the path, or exits 2 with the reason on stderr. Standard library only.
"""
import os
from pathlib import Path
import re
import shutil
import sys


def _env(name):
    v = os.environ.get(name, "").strip()
    return v or None


def config_file():
    if _env("MAGICIAN_CONFIG"):
        return _env("MAGICIAN_CONFIG")
    if os.name == "nt":
        return os.path.join(_env("APPDATA") or "", "magician", "config.txt") if _env("APPDATA") else None
    base = _env("XDG_CONFIG_HOME") or (os.path.join(_env("HOME"), ".config") if _env("HOME") else None)
    return os.path.join(base, "magician", "config.txt") if base else None


def config_lookup(text, key):
    """The last `key = value` line for key (case-insensitive); `#` lines are comments; quotes are optional."""
    found = None
    for line in text.splitlines():
        line = line.strip()
        if line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        if k.strip().lower() == key.lower():
            v = v.strip().strip('"').strip()
            found = v or None
    return found


def config(key):
    path = config_file()
    try:
        with open(path, encoding="utf-8-sig") as f:
            return config_lookup(f.read(), key)
    except (OSError, TypeError):
        return None


def _game_folder(p):
    """p if it is Deadlock's `game` folder, or its `game` child; else None."""
    for c in (p, os.path.join(p, "game")):
        if os.path.isfile(os.path.join(c, "citadel", "steam.inf")):
            return c
    return None


def library_paths(vdf):
    """Library roots in Steam's libraryfolders.vdf: the second quoted string of every "path" line."""
    out = []
    for line in vdf.splitlines():
        q = line.split('"')
        if len(q) >= 4 and q[1] == "path":
            out.append(q[3].replace("\\\\", "\\"))
    return out


def _steam_roots():
    roots = []
    steam_home = _env("MAGICIAN_STEAM_HOME") or config("steam_home")
    if steam_home:
        roots.append(os.path.expanduser(steam_home))
    if os.name == "nt":
        try:
            import winreg
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as k:
                roots.append(winreg.QueryValueEx(k, "SteamPath")[0].replace("/", "\\"))
        except OSError:
            pass
        for var in ("ProgramFiles(x86)", "ProgramFiles"):
            if _env(var):
                roots.append(os.path.join(_env(var), "Steam"))
    elif _env("HOME"):
        for rel in (".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam",
                    "snap/steam/common/.local/share/Steam"):
            roots.append(os.path.join(_env("HOME"), rel))
    return roots


def _libraries(steam):
    yield steam
    try:
        with open(os.path.join(steam, "steamapps", "libraryfolders.vdf"), encoding="utf-8", errors="replace") as f:
            yield from library_paths(f.read())
    except OSError:
        pass


def _steam_game():
    for s in _steam_roots():
        for lib in _libraries(s):
            g = _game_folder(os.path.join(lib, "steamapps", "common", "Deadlock"))
            if g:
                return g
    return None


def steam_root():
    """The Steam root directory owning Deadlock (or holding Steam logs/login state), else None."""
    g = try_game()
    if g:
        steamapps = next((p for p in Path(g).resolve().parents if p.name.lower() == "steamapps"), None)
        if steamapps is not None:
            for s in _steam_roots():
                if os.path.isdir(s) and any((Path(lib) / "steamapps").resolve() == steamapps for lib in _libraries(s) if os.path.isdir(lib)):
                    return s
    for s in _steam_roots():
        if os.path.isdir(os.path.join(s, "logs")) or os.path.isfile(os.path.join(s, "config", "loginusers.vdf")):
            return s
    return None


def steam_logs():
    """Path to Steam's `logs/` directory, or None when absent."""
    root = steam_root()
    if not root:
        return None
    logs = os.path.join(root, "logs")
    return logs if os.path.isdir(logs) else None


def active_steam_user(steam=None):
    """Parse Steam's config/loginusers.vdf safely and return the active/most-recent user dict, or None."""
    root = steam or steam_root()
    if not root:
        return None
    path = os.path.join(root, "config", "loginusers.vdf")
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            text = f.read()
    except OSError:
        return None
    tokens = []
    i, n = 0, len(text)
    while i < n:
        ch = text[i]
        if ch in " \t\r\n":
            i += 1
        elif ch in "{}":
            tokens.append(ch)
            i += 1
        elif ch == '"':
            i += 1
            buf = []
            while i < n and text[i] != '"':
                if text[i] == "\\" and i + 1 < n:
                    buf.append(text[i + 1])
                    i += 2
                else:
                    buf.append(text[i])
                    i += 1
            i += 1
            tokens.append(("str", "".join(buf)))
        elif ch == "/" and i + 1 < n and text[i + 1] == "/":
            nl = text.find("\n", i)
            i = n if nl < 0 else nl + 1
        else:
            j = i
            while j < n and text[j] not in " \t\r\n{}":
                j += 1
            tokens.append(("str", text[i:j]))
            i = j
    users = {}
    stack = []
    pending_key = None
    for tok in tokens:
        if tok == "{":
            if pending_key is not None:
                node = {}
                if stack and isinstance(stack[-1][1], dict):
                    stack[-1][1][pending_key] = node
                stack.append((pending_key, node))
                pending_key = None
        elif tok == "}":
            pending_key = None
            if stack:
                key, node = stack.pop()
                if not stack and key.lower() == "users":
                    users = node
        else:
            val = tok[1]
            if pending_key is None:
                pending_key = val
            else:
                if stack and isinstance(stack[-1][1], dict):
                    stack[-1][1][pending_key.lower()] = val
                pending_key = None
    best = None
    for sid, props in users.items():
        if not isinstance(props, dict) or not sid.isdigit():
            continue
        most_recent = props.get("mostrecent") == "1"
        try:
            ts = int(props.get("timestamp", "0"))
        except ValueError:
            ts = 0
        cand = {
            "steam_id": sid,
            "account_name": props.get("accountname", ""),
            "persona_name": props.get("personaname", ""),
            "most_recent": most_recent,
            "allow_auto_login": props.get("allowautologin") == "1",
            "timestamp": ts,
        }
        key_rank = (1 if most_recent else 0, ts)
        if best is None or key_rank > best[0]:
            best = (key_rank, cand)
    return best[1] if best else None


def steam_keys(game_dir):
    """Local bindings for the Steam account that last launched this copy of the game."""
    if not game_dir:
        return
    steamapps = next((p for p in Path(game_dir).resolve().parents if p.name.lower() == "steamapps"), None)
    if steamapps is None:
        return
    try:
        manifest = (steamapps / "appmanifest_1422450.acf").read_text(encoding="utf-8", errors="replace")
    except OSError:
        return
    owner = re.search(r'(?im)^\s*"LastOwner"\s+"(\d{1,20})"', manifest)
    if not owner or not int(owner[1]):
        return
    account_id = str(int(owner[1]) & 0xffffffff)
    for steam in _steam_roots():
        if any((Path(lib) / "steamapps").resolve() == steamapps for lib in _libraries(steam)):
            yield Path(steam) / "userdata" / account_id / "1422450" / "local" / "cfg" / "user_keys_0_slot0.vcfg"


def game():
    """Deadlock's `game` folder. Raises LookupError with the fix when it cannot be found."""
    for source, value in (("DEADLOCK_GAME", _env("DEADLOCK_GAME")), ("config game", config("game"))):
        if value:
            g = _game_folder(value)
            if not g:
                raise LookupError(f"{source} {value}: no citadel/steam.inf there (point it at Deadlock's `game` folder)")
            return g
    g = _steam_game()
    if not g:
        raise LookupError("could not find Deadlock through Steam; set DEADLOCK_GAME or add `game = ...` to "
                          f"{config_file() or 'the config file'}")
    return g


def try_game():
    """game(), or a placeholder path that names the problem, for module-level constants that must not raise at import."""
    try:
        return game()
    except LookupError:
        return os.path.join("<Deadlock not found - set DEADLOCK_GAME>", "game")


def citadel():
    return os.path.join(game(), "citadel")


def build():
    """The installed game's build number (`ClientVersion` in citadel/steam.inf), as text; None when it can't be read."""
    try:
        with open(os.path.join(citadel(), "steam.inf"), encoding="utf-8", errors="replace") as f:
            for line in f:
                if line.startswith("ClientVersion="):
                    return line.split("=", 1)[1].strip() or None
    except (OSError, LookupError):
        pass
    return None


# appmanifest_1422450.acf's StateFlags: what Steam does before it will start the game again
STEAM_BUSY = {2: "an update waiting", 32: "files missing", 128: "files corrupt", 256: "an update running", 512: "an update paused", 1024: "an update started"}


def steam_busy(manifest=None):
    """What Steam still has to do to the game's files before it starts it, in words; [] when nothing (or it can't be
    read). The game itself asks for "files corrupt" when a mod's file can't be read as what its path says (a picture
    renamed to .vtex_c, seen on 6916): Steam then verifies the whole install and puts its own gameinfo.gi back, which
    turns every mod off until the next `magician install`."""
    try:
        path = manifest or os.path.join(os.path.realpath(game()), "..", "..", "..", "appmanifest_1422450.acf")
        with open(path, encoding="utf-8", errors="replace") as f:
            m = re.search(r'"StateFlags"\s+"(\d+)"', f.read())
    except (OSError, LookupError):
        return []
    if not m:
        return []
    flags = int(m[1])
    reasons = [w for bit, w in STEAM_BUSY.items() if flags & bit]
    if not (flags & 4) and not reasons:
        reasons.append("not fully installed")
    return reasons


def console_log():
    """The log the game writes with -condebug."""
    return os.path.join(citadel(), "console.log")


def reference():
    v = _env("MAGICIAN_REFERENCE") or config("reference")
    if v:
        return v
    if os.name == "nt":
        base = _env("LOCALAPPDATA") or ""
    else:
        base = _env("XDG_DATA_HOME") or os.path.join(_env("HOME") or "", ".local", "share")
    return os.path.join(base, "magician", "reference")


def short_of_room(folder, need):
    """What is wrong when the drive `folder` is on has less than `need` bytes free, else None. The folder need not exist yet."""
    here = os.path.abspath(folder)
    while not os.path.isdir(here) and os.path.dirname(here) != here:
        here = os.path.dirname(here)
    try:
        free = shutil.disk_usage(here).free
    except OSError:
        return None
    if free >= need:
        return None
    return f"{os.path.splitdrive(here)[0] or here} has {free / 1e9:.1f} GB free and this needs about {need / 1e9:.1f} GB"


def work(*parts):
    """<reference>/work, where harness, QA and film output goes (joined with any parts given)."""
    return os.path.join(reference(), "work", *parts)


def vrf():
    """The Source 2 Viewer CLI: MAGICIAN_VRF, config `vrf`, else Source2Viewer-CLI from PATH."""
    return _env("MAGICIAN_VRF") or config("vrf") or "Source2Viewer-CLI"


def csdk():
    """Valve's CSDK folder: MAGICIAN_CSDK, else config `csdk`. Raises LookupError when neither is set."""
    v = _env("MAGICIAN_CSDK") or config("csdk")
    if not v:
        raise LookupError("no CSDK: set MAGICIAN_CSDK or add `csdk = ...` to " + (config_file() or "the config file"))
    return v


def game_lock():
    return _env("MAGICIAN_GAME_LOCK") or config("game_lock") or work("ingame-game.lock")


EXE = "magician.exe" if os.name == "nt" else "magician"


def magician():
    """The magician binary the Python tools run: MAGICIAN_EXE (the front door sets it to itself, so `magician session`
    drives the same binary that was called), else this toolkit's release build, else `magician` on PATH."""
    if _env("MAGICIAN_EXE") or _env("MAGICIAN_BIN"):   # MAGICIAN_BIN: the name the MCP server and the tests read
        return _env("MAGICIAN_EXE") or _env("MAGICIAN_BIN")
    shipped = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), EXE)
    if os.path.isfile(shipped):
        return shipped
    for built in release_builds():
        if os.path.isfile(built):
            return built
    import shutil
    return shutil.which("magician") or release_builds()[0]


def release_builds():
    """Where cargo puts this checkout's release build: CARGO_TARGET_DIR when it is set, else the checkout's target/."""
    here = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "target")
    targets = [_env("CARGO_TARGET_DIR"), here] if _env("CARGO_TARGET_DIR") else [here]
    return [os.path.join(t, "release", EXE) for t in targets]


def main(argv):
    what = argv[1] if len(argv) > 1 else ""
    table = {"game": game, "citadel": citadel, "console_log": console_log, "reference": reference, "work": work,
             "game_lock": game_lock, "vrf": vrf, "csdk": csdk, "config": lambda: config_file() or "", "magician": magician}
    if what not in table:
        print("usage: gamepaths.py " + " | ".join(table), file=sys.stderr)
        return 2
    try:
        print(table[what]())
    except LookupError as e:
        print(f"gamepaths: {e}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
