"""Launch Deadlock for in-game testing and wait until the main menu is live.

    python -I launch.py                                  # windowed borderless 1920x1080
    python -I launch.py --size 3840x2160                 # ask for a larger window (capped at the monitor's resolution; cinema/README.md)
    python -I launch.py --extra "+map new_player_basics" [--holder NAME] [--wait [SECS]] [--timeout SECS] [--adopt]
    python -I launch.py --update [--holder NAME] [--wait [SECS]]     # let Steam bring in a waiting update now

The game starts through Steam (`-applaunch 1422450`; gameos.steam_command says which Steam) with -condebug, which
writes game/citadel/console.log for console.py to read back. No -dev: on build 6864 it crashes client.dll (null read)
when hero_testing loads. MAGICIAN_RENDERER=vulkan asks for Source 2's Vulkan renderer.

One user of the game at a time (gamelock.py): the launch takes the game lock for --holder (default
MAGICIAN_GAME_HOLDER, else "anonymous") and refuses, exit 3, while another holder has it; --wait waits (up to SECS,
default 1800) instead. The game it starts is bound to the seat (its pid and start time), so only this holder types into
or stops it. The lock is cleared by stop_game.py once the game has exited, and is stale when no game is running.

A game already running was started by someone else's launch, with whatever paks were installed then (a dev pak, another
mod's build). Testing in it is invalid, so it is refused (exit 4) unless the caller knowingly adopts it (--adopt), e.g.
its own instance, which binds it.

Exit codes: 0 launched, 1 timed out, 2 this machine can't drive the game (said why), 3 someone else holds the game,
4 a game it did not start is running, 5 Steam has to verify or update the game first (which resets gameinfo.gi: install again),
26 the Steam account is in use on another machine, 27 Steam wants a sign-in, 28 a Steam Cloud conflict is in the way.

Steam can find that out after it was asked, and then it still starts the game once the update is in. That game has no
mods on and belongs to nobody, so the launch keeps the seat, waits for it (up to UPDATE_WAIT), closes it, and only then
exits 5.

--update does that on purpose, for an update Steam has put off until later: nothing to do, or done, is exit 0, and 5 means
Steam still isn't through. Afterwards `magician install` puts the addons path back and `magician patchday` checks the mods.
"""
import os
import re
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gamelock  # noqa: E402
import gameos  # noqa: E402
import gamepaths  # noqa: E402

UPDATE_WAIT = 1800.0   # seconds a launch waits for the game Steam starts after an update
IDLE_AFTER_UPDATE = 60.0  # seconds to wait once Steam stops updating before releasing the seat
SHADER_WAIT = 900.0    # extra seconds allowed while Steam compiles Vulkan shaders (fossilize_replay)
LOADED = re.compile(r"ChangeGameState|PRE-LOADING|Hideout|Created physics")


def say(msg):
    print(msg, flush=True)


def log_mark(path):
    """Remember the end of a log so polls ignore previous launches even across truncate/replace."""
    try:
        with open(path, "rb") as f:
            stat = os.fstat(f.fileno())
            f.seek(max(0, stat.st_size - 128))
            return stat.st_ino, stat.st_size, f.read(min(128, stat.st_size))
    except FileNotFoundError:
        return None


def log_offset(f, mark):
    if mark:
        inode, size, suffix = mark
        stat = os.fstat(f.fileno())
        if stat.st_ino == inode and stat.st_size >= size:
            f.seek(size - len(suffix))
            if f.read(len(suffix)) == suffix:
                return size
    return 0


def log_tail(path, size=2 << 20, *, mark=None):
    """The end of console.log. Long on purpose: a heroless pawn in the sandbox can print 64 'OnPostPredictionError ...
    teleporting' lines a second (2026-11-21); a short tail lost the loaded line between two polls and the launch timed
    out on a loaded game."""
    try:
        with open(path, "rb") as f:
            f.seek(max(log_offset(f, mark), os.fstat(f.fileno()).st_size - size))
            return f.read().decode("utf-8", "replace")
    except OSError:
        return ""


def steam_says(busy):
    return ("STEAM FIRST: Steam has the game down as " + " and ".join(busy) + ". It checks the whole install before it starts the "
            "game, and puts its own gameinfo.gi back, so mods stay off until the next `magician install`. Let it finish, "
            "install again, then launch.")


def started_game(t0, need_window):
    """The pid of a game that started with this launch (at most 2 s before it), with its window up when asked."""
    win_pid = 0
    if need_window:
        d = gameos.display()
        w = d.find_window() if d else None
        win_pid = d.window_pid(w) if w else 0
    for pid in gameos.game_pids():
        t = gameos.process_started(pid)
        if t is not None and (not t or t >= t0 - 2) and (not need_window or pid == win_pid):
            return pid
    return 0


def close_after_update(holder, t0, steam_logs_dir=None, steam_marks=None):
    """Steam was asked for the game and is updating it first: wait for the game it starts when it is done, and close it.
    2026-12-25: a launch that left at this point freed the seat, the game came up minutes later as nobody's, and every
    session after it was refused. Once Steam is idle again with no game for IDLE_AFTER_UPDATE, release the seat."""
    import stop_game
    end = time.time() + UPDATE_WAIT
    idle_since = None
    while time.time() < end:
        if not gamelock.acquire(holder, "launch (Steam is updating the game)", 0, hold=600, say=lambda *_: None):
            say("the seat was taken while Steam updated the game")
            return None
        pid = started_game(t0, need_window=False)
        if pid:
            say(f"Steam is done and started the game (pid {pid}): closing it, it runs without mods")
            if gamelock.bind(holder, pid):
                time.sleep(5)
                stop_game.main(["--holder", holder, "--no-quit"])   # frees the seat once the game is gone
            return None
        if steam_logs_dir and steam_marks:
            blocker = steam_blocker(steam_logs_dir, steam_marks)
            if blocker:
                code_b, reason = blocker
                gamelock.release(holder)
                say(reason)
                return code_b
        if gamepaths.steam_busy():
            idle_since = None
        else:
            now = time.time()
            if idle_since is None:
                idle_since = now
            elif now - idle_since >= IDLE_AFTER_UPDATE:
                say(f"Steam finished updating and started no game within {IDLE_AFTER_UPDATE:.0f}s; freeing seat")
                gamelock.release(holder)
                return None
        time.sleep(3)
    say(f"Steam started no game in {UPDATE_WAIT / 60:.0f} minutes; if one comes up later it is this launch's")
    gamelock.release(holder)
    return None


def parse(argv):
    o = {"extra": "", "timeout": 420.0, "holder": None, "wait": 0.0, "adopt": False, "update": False, "size": "1920x1080"}
    i = 0
    while i < len(argv):
        a = argv[i]
        if a in ("--help", "-h"):
            print(__doc__)
            sys.exit(0)
        if a == "--adopt":
            o["adopt"] = True
        elif a == "--update":
            o["update"] = True
        elif a == "--wait":
            o["wait"] = 1800.0
            if i + 1 < len(argv) and not argv[i + 1].startswith("-"):
                o["wait"] = float(argv[i + 1])
                i += 1
        elif a in ("--extra", "--timeout", "--holder", "--size"):
            if i + 1 >= len(argv):
                sys.exit(f"launch: {a} needs a value")
            o[a[2:]] = argv[i + 1]
            i += 1
        else:
            sys.exit(f"launch: unknown argument {a!r}\n\n{__doc__}")
        i += 1
    o["timeout"] = float(o["timeout"])
    if not re.fullmatch(r"\d+x\d+", o["size"]):
        sys.exit(f"launch: --size wants WIDTHxHEIGHT, got {o['size']!r}")
    return o


_STEAM_LOG_FILES = ("connection_log.txt", "cloud_log.txt", "steamui_login.txt", "console_log.txt")


def _steam_log_marks():
    logs_dir = getattr(gamepaths, "steam_logs", lambda: None)()
    if not logs_dir:
        return None, {}
    return logs_dir, {name: log_mark(os.path.join(logs_dir, name)) for name in _STEAM_LOG_FILES}


def shader_cache_busy(logs_dir, marks):
    """True while Steam is compiling Vulkan shaders (fossilize_replay) before starting Deadlock."""
    if not gameos.WINDOWS and os.path.isdir("/proc"):
        uid = os.getuid()
        for entry in os.listdir("/proc"):
            if not entry.isdecimal():
                continue
            try:
                if os.stat(f"/proc/{entry}").st_uid != uid:
                    continue
                with open(f"/proc/{entry}/comm", "r", encoding="utf-8", errors="ignore") as f:
                    if f.read().strip().startswith("fossilize"):
                        return True
            except OSError:
                continue
    if logs_dir and marks and "console_log.txt" in marks:
        tail = log_tail(os.path.join(logs_dir, "console_log.txt"), mark=marks["console_log.txt"])
        last_shader = tail.rfind("ProcessingShaderCache")
        if last_shader >= 0:
            after = tail[last_shader:]
            if "WaitingGameWindow" not in after and "changed task to Completed" not in after:
                return True
    return False


_STEAM_WINDOW_CLASSES = {"steam", "steamwebhelper", "sdl_app", "steam_app_0"}


def steam_blocker(logs_dir, marks):
    """Inspect Steam logs (since launch marks) and visible Steam windows for non-timeout blockers.
    Returns (exit_code, reason) or None. Exit codes: 26=remote session in use, 27=auth required, 28=cloud conflict."""
    disp = gameos.display()
    raw_visible = getattr(disp, "visible_windows", lambda: ())() if disp else ()
    visible = raw_visible if isinstance(raw_visible, (list, tuple)) else ()
    win_texts = []
    for title, cls in visible:
        cls_lower = {c.lower() for c in cls}
        if not cls_lower or (cls_lower & _STEAM_WINDOW_CLASSES):
            win_texts.append(f"{title} {' '.join(cls)}".lower())
    logs_text = ""
    if logs_dir and marks:
        logs_text = "\n".join(
            log_tail(os.path.join(logs_dir, name), mark=mark) for name, mark in marks.items()
        ).lower()
    win_joined = "\n".join(win_texts)
    combined = win_joined + "\n" + logs_text
    if any(tok in combined for tok in (
        "already playing", "playingblocked", "alreadyloggedinel", "alreadyloggedinelsewhere",
        "another computer", "play anyway", "disconnect the other session",
    )):
        return 26, "STEAM BUSY: account is already playing or active on another computer; refusing to steal Steam"
    if any(tok in win_joined for tok in (
        "sign in to steam", "steam guard", "confirm it's you", "enter the code from your", "steam mobile app",
    )) or any(tok in logs_text for tok in (
        "k_eresultinvalidpassword", "accountlogondenied", "clientneeds2fa", "login failed", "not logged in",
    )):
        return 27, "STEAM AUTH: Steam sign-in or Steam Guard confirmation is required on this seat"
    if any(tok in win_joined for tok in (
        "cloud sync conflict", "cloud conflict", "unable to sync",
    )) or ("conflict" in logs_text and "pendingcloudsessions" in logs_text):
        return 28, "STEAM CLOUD: Steam Cloud sync conflict or dialog is blocking the launch"
    return None


def main(argv):
    o = parse(argv)
    holder = gamelock.holder_name(o["holder"])
    os.environ["MAGICIAN_GAME_HOLDER"] = holder
    # refuse before the seat is taken or Steam is asked: a launch that can't be driven or bound is half a session
    why = gameos.process_problem() or gameos.display_problem()
    if why:
        say(f"REFUSED: can't drive the game on this machine: {why}")
        return 2
    try:
        steam = gameos.steam_command()
    except gameos.Unsupported as e:
        say(f"REFUSED: {e}")
        return 2
    if not gamelock.acquire(holder, "launch", o["wait"], launching=True):
        return 3
    busy = gamepaths.steam_busy()    # asked once the seat is ours: the last holder's game may be what flagged it
    if o["update"] and not busy:
        gamelock.release(holder)
        say("Steam has nothing to do: the game is up to date")
        return 0
    if busy and not o["update"]:
        gamelock.release(holder)
        say(steam_says(busy) + " `launch.py --update` has Steam do it now.")
        return 5
    try:
        log = gamepaths.console_log()
    except LookupError as e:
        say(f"launch: {e}")
        gamelock.release(holder)
        return 2
    pids = gameos.game_pids()
    if pids:
        if o["adopt"] and not o["update"]:
            # knowingly adopting your own instance binds it to your seat; refused if the seat or the binding fails
            if not gamelock.acquire(holder, "launch (adopted)"):
                return 3
            if len(pids) != 1 or not gamelock.bind(holder, pids[0]):
                say(f"game lock: not bound: {len(pids)} game(s) running")
                gamelock.release(holder, leave_running=True)
                return 4
            say("deadlock already running: adopted")
            return 0
        gamelock.release(holder)
        say("REFUSED: a Deadlock instance this launch didn't start is running (it may carry other paks). Run "
            "stop_game.py, check 'magician install --status', then launch again; --adopt only for your own instance.")
        return 4
    w, h = o["size"].lower().split("x")
    args = ["-applaunch", gameos.APP_ID, "-novid", "-console", "-condebug", "-windowed", "-noborder", "-w", w, "-h", h]
    extra_tokens = [x for x in o["extra"].split(" ") if x]
    if os.environ.get("MAGICIAN_RENDERER", "").strip().lower() == "vulkan" and "-vulkan" not in extra_tokens:
        args.append("-vulkan")
    args += extra_tokens
    mark = log_mark(log)
    steam_logs_dir, steam_marks = _steam_log_marks()
    t0 = time.time()
    gameos.spawn(steam + args)
    if o["update"]:
        say(f"Steam has been asked for the game ({' and '.join(busy)}): waiting until it is through")
        blocker_rc = close_after_update(holder, t0, steam_logs_dir, steam_marks)
        if blocker_rc:
            return blocker_rc
        busy = gamepaths.steam_busy()
        say(steam_says(busy) if busy else "UPDATED: now `magician install`, then `magician patchday`")
        return 5 if busy else 0
    t = 0
    shader_t = 0
    shader_noted = False
    while t < o["timeout"]:
        time.sleep(3)
        if shader_t < SHADER_WAIT and not gameos.game_pids() and shader_cache_busy(steam_logs_dir, steam_marks):
            shader_t += 3
            if not shader_noted:
                say("Steam is compiling Vulkan shaders; pausing launch timeout")
                shader_noted = True
        else:
            t += 3
        gamelock.acquire(holder, "launch", launching=True, say=lambda *_: None)   # ours to the end, if the caller has gone
        # only this launch counts: the previous session's console.log can still hold a matching line
        if LOADED.search(log_tail(log, mark=mark)):
            pid = started_game(t0, need_window=True)
            if pid:
                # bind the game this launch started to the seat: from here on only this holder drives it, and only it
                if not gamelock.bind(holder, pid):
                    say(f"LAUNCHED, but the seat is no longer held by {holder} (not driving it)")
                    return 3
                if not gamelock.acquire(holder, "launched", say=lambda *_: None):
                    return 3
                say(f"LAUNCHED after {t}s (pid {pid})")
                return 0
        if t >= 6 and t % 6 == 0 and not gameos.game_pids():
            blocker = steam_blocker(steam_logs_dir, steam_marks)
            if blocker:
                code_b, reason = blocker
                gamelock.release(holder)
                say(reason)
                return code_b
        if t % 30 == 0 and not gameos.game_pids() and (busy := gamepaths.steam_busy()):
            say(steam_says(busy))
            blocker_rc = close_after_update(holder, t0, steam_logs_dir, steam_marks)
            if blocker_rc:
                return blocker_rc
            say("STEAM FIRST: Steam had to update or verify the game before it started. Install again, then launch.")
            return 5
    # A game this launch started but that never reached the menu is still ours: bind it and keep the seat, so its
    # stop (stop_game.py) is allowed and nobody launches beside it.
    pid = started_game(t0, need_window=False)
    if pid:
        gamelock.bind(holder, pid)
        say(f"TIMEOUT waiting for the game (pid {pid} started: stop it with stop_game.py --holder {holder})")
        return 1
    blocker = steam_blocker(steam_logs_dir, steam_marks)
    if blocker:
        code_b, reason = blocker
        gamelock.release(holder)
        say(reason)
        return code_b
    gamelock.release(holder)
    say("TIMEOUT waiting for the game")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
