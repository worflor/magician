"""Drive Deadlock's developer console from outside (retail has no netcon or -netconport).

    python -I console.py "map new_player_basics" "selecthero hero_haze"   # each argument is one command
    python -I console.py --wait-log "OnGameStateChanged: GameInProgress" 120 "map new_player_basics"
    python -I console.py --script scenario.txt                           # one command per line; see below
    python -I console.py --tail 30                                       # last lines of console.log

The game reads keyboard input through SDL raw scancodes, so pasted text and virtual-key events are ignored:
this sends hardware keys (SendInput scancodes on Windows, XTest key events on X11; gameos.py has both). The game
window is brought to the front first, and the
console is toggled with the key bound to it (--key, else MAGICIAN_CONSOLE_KEY, else the player's own bind read
from their Steam userdata or citadel/cfg/user_keys_0_slot0.vcfg, else grave). Output comes back
through console.log (launch with -condebug).

Scenario lines: a console command, or a directive:
    @wait 2.5                  sleep seconds
    @log <text> [timeout]      wait until console.log gains a line containing <text>
    @shot <name> [menu]        capture.py shot into the run folder (menu: a menu is meant to be in it, the shop)
    @burst <name> <frames> <fps> [full]   (full: full resolution, for judging detail)
    @key <name> [hold_s]       press a game key outside the console (w, space, q, e, r, f, mouse1, ...; `console`
                               is the console key, so a scenario can open the console without knowing its bind)
    @down <key[+key]>          game keys (mouse1 to mouse5 too) down and left down (release with @up): motion or a held
                               trigger for a screen recording
    @up <key[+key]>
    @hold, @mouse, @wheel, @entity, @turntable, @orbit: see ingame/README.md
    @newmap [name]             the next map the game loads is meant (a command like `map` says so by itself)
    @show <what>               what the stills after this are of, for `magician camera views`: a part (hat|crown), a
                               region of the mod's, `all`, or `nothing` for stills of something else (README.md)
    @walkunchecked             mod_session.py's walk check (walk.py) lets this scenario be
    # comment

One user of the game at a time: before typing, the game lock (gamelock.py) is taken for --holder NAME (else
$MAGICIAN_GAME_HOLDER, else "anonymous"); exit 3 while another holder has the game, or --wait-lock SECS to wait.
Nothing is typed into a game the holder did not launch: the window's process must be the one launch.py bound to
the seat (exit 3 otherwise, with the reason). --release-lock hands the seat back after the run with the game still up
(the next holder cannot drive it; otherwise the holder keeps the seat until stop_game.py).
Shots and failure evidence go to --out DIR, else <reference>/work/console.
A map the game loads that the script did not ask for (a hero walking into a teleporter) stops it: held keys are
released, nothing more is typed and the run exits 11. --watch FILE keeps which map is meant from one run to the next.
"""
import difflib
import json
import math
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import clihelp  # noqa: E402
import gameos  # noqa: E402
import gamepaths  # noqa: E402
import names  # noqa: E402
import overlay  # noqa: E402
import views  # noqa: E402

LOG = os.path.join(gamepaths.try_game(), "citadel", "console.log")

SC = gameos.SC   # the key names console.py knows (US layout)


def D():
    """The display backend (gameos.py), or exit 2 saying what this machine lacks."""
    return gameos.need_display()


SHIFTED = {'"': "'", "_": "-", "+": "=", ":": ";", "?": "/", ">": ".", "<": ",", "{": "[", "}": "]",
           "|": "\\", "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8",
           "(": "9", ")": "0", "~": "grave"}


def bound_console_key(vcfg_text):
    """The key bound to `toggleconsole` in a user_keys vcfg (`"F7"  "toggleconsole"`), as a SC name, or None."""
    import re
    m = re.search(r'"([^"]+)"\s+"toggleconsole"', vcfg_text or "")
    if not m:
        return None
    k = m.group(1).lower()
    k = {"`": "grave", "~": "grave"}.get(k, k)
    return k if k in SC else None


def console_key():
    """An explicit override, then the active install's Steam bindings, the game config, or grave."""
    explicit = os.environ.get("MAGICIAN_CONSOLE_KEY", "").strip()
    if explicit:
        return explicit.lower()
    game = gamepaths.try_game()
    candidates = [*gamepaths.steam_keys(game)]
    if game:
        candidates.append(os.path.join(game, "citadel", "cfg", "user_keys_0_slot0.vcfg"))
    for path in candidates:
        try:
            with open(path, encoding="utf-8", errors="replace") as f:
                key = bound_console_key(f.read())
        except OSError:
            continue
        if key:
            return key
    return "grave"


class GameGone(SystemExit):
    """The game this process was driving has exited (exit 1, with the reason)."""


class FocusLost(RuntimeError):
    pass


_FRONT = {"hwnd": 0}


BUTTONS = {"mouse1": 1, "mouse2": 2, "mouse3": 3, "mouse4": 4, "mouse5": 5}   # left, right, middle, back, forward (gameos.py)


def press_name(name):
    """`name`, when it is a key or a mouse button this can press; ValueError otherwise."""
    if name not in SC and name not in BUTTONS:
        raise ValueError(f"no key named {name!r}")
    return name


def press(name, up):
    """One key or mouse button down or up, as hardware sends it (so `@down mouse1` holds fire like a key)."""
    press_name(name)
    if not up and _FRONT["hwnd"] and not D().in_front(_FRONT["hwnd"]):
        raise FocusLost(f"the game is not in front ({_describe(D().foreground())} is); key {name} not sent")
    if name in BUTTONS:
        D().button(BUTTONS[name], up)
    else:
        D().key(name, up)


def tap(name, hold=0.03):
    press(name, False)
    time.sleep(hold)
    press(name, True)
    time.sleep(0.02)


def mouse(button, hold=0.05):
    if button not in BUTTONS:
        raise ValueError(f"no mouse button named {button!r}")
    n = BUTTONS[button]
    D().button(n, False)
    time.sleep(hold)
    D().button(n, True)


def caps_lock():
    """Whether Caps Lock is on, as the display backend reads it (off when it cannot say)."""
    read = getattr(D(), "caps_lock", None)
    try:
        return bool(read()) if read else False
    except OSError:
        return False


def _shifted(base):
    # Right Shift, never the left one: the game reads keys raw even while the console is open, and in a demo
    # the roaming spectator flies up on Left Shift ("Fly Up"); every underscore typed with it kicked the free
    # camera upward and spec_goto keeps the velocity (build 6864, cinema session 2026-11-21: the "drift" of
    # every typed camera path). Gameplay binds Left Shift too (Lash's dash). The console types the same.
    press("rshift", False)
    try:
        tap(base, 0.01)
    finally:
        press("rshift", True)


KEY_GAP = float(os.environ.get("MAGICIAN_KEY_GAP", "0") or 0)   # seconds between typed characters (0: none)


def _stroke(events):
    """One typed character as one batch of key events (gameos `stroke`: one SendInput), refused like `press` while
    another window is in front. Typing a key at a time with a sleep around each took 2 s for 60 characters; one batch
    a character takes 0.09 s, and 25 lines of 224 characters (five commands each, shifts and underscores) all arrived
    exact in the game's console (build 6913, 2026-12-16). MAGICIAN_KEY_GAP puts a pause back between characters."""
    for name, _ in events:
        if name not in SC:
            raise ValueError(f"no key named {name!r}")
    if _FRONT["hwnd"] and not D().in_front(_FRONT["hwnd"]):
        raise FocusLost(f"the game is not in front ({_describe(D().foreground())} is); key {events[0][0]} not sent")
    D().stroke(events)
    if KEY_GAP:
        time.sleep(KEY_GAP)


def _plain(base):
    return [(base, False), (base, True)]


def _with_shift(base):
    # Right Shift, as _shifted says why
    return [("rshift", False), (base, False), (base, True), ("rshift", True)]


def type_text(text):
    # Keys go in as scancodes, so Caps Lock flips the case of every letter: with it on, "magician_probe" arrived as
    # "MAGICIAN_PROBE" and the probe never matched (2026-12-08). A letter is shifted exactly when the case it needs
    # differs from Caps Lock; digits and symbols do not care.
    caps = caps_lock()
    for ch in text:
        if ch == " ":
            _stroke(_plain("space"))
        elif ch.isascii() and ch.isalpha():
            _stroke(_with_shift(ch.lower()) if ch.isupper() != caps else _plain(ch.lower()))
        elif ch in SC and len(ch) == 1:
            _stroke(_plain(ch))
        elif ch in SHIFTED:
            _stroke(_with_shift(SHIFTED[ch]))
        else:
            raise ValueError(f"no scancode for {ch!r}")


def _describe(hwnd):
    return D().describe(hwnd)


def game_window():
    return D().find_window()


def game_pid():
    hwnd = game_window()
    return D().window_pid(hwnd) if hwnd else 0


def game_started():
    """When the running game's process was created (Unix time); 0 when there is no game."""
    pid = game_pid()
    return (gameos.process_started(pid) or 0.0) if pid else 0.0


class NotOurGame(SystemExit):
    """The running game is not the one this holder launched: nothing may be typed into it (exit 3)."""


_DRIVEN = {"pid": 0}   # the game pid this process has been allowed to drive (re-checked when the window's pid changes)


def guard():
    """Refuse, before any key reaches it, a game that this holder did not launch: the seat must be this holder's
    ($MAGICIAN_GAME_HOLDER, or --holder) and the window's process the one launch.py bound to the seat. On 2026-11-24 a
    pipeline whose seat had been taken typed a stage plan into the next holder's game. The holder is re-read every time
    (cheap); the process start time only when the window's pid changes."""
    import gamelock
    pid = game_pid()
    lock = gamelock.read()
    holder = gamelock.holder_name()
    if lock is not None and lock["holder"] == holder and pid and pid == _DRIVEN["pid"] and lock.get("game_pid") == pid:
        return pid
    why = gamelock.may_drive(lock, holder, pid)
    if why:
        print(f"console: refused: {why}")
        raise NotOurGame(3)
    _DRIVEN["pid"] = pid
    return pid


FOCUS_WAIT = 12.0   # seconds focus_game keeps trying before it gives up


def focus_game():
    """Bring the game to the front and prove it is there. Called before a script and again before every command and
    key (ensure_focus): injected keys go to whatever window is in front, so a window that takes the foreground
    mid-script (a notification, the desktop app on the other monitor) would otherwise receive the rest of the scenario
    as typing."""
    hwnd = game_window()
    if not hwnd:
        sys.exit("console: no Deadlock window")
    guard()
    # A shell flyout (the Start menu, Quick settings, a notification's panel) holds the foreground against every
    # route and lets go by itself within seconds, so three quick tries gave up on a window that was about to leave.
    # Keep asking for FOCUS_WAIT seconds; nothing is typed until the game is in front.
    deadline, tries = time.time() + FOCUS_WAIT, 0
    while time.time() < deadline:
        if D().in_front(hwnd):
            break
        tries += 1
        D().bring_forward(hwnd, tries)
        time.sleep(0.4)
    if not D().in_front(hwnd):
        sys.exit("console: could not bring the Deadlock window to the front; in front: " + _describe(D().foreground()))
    _FRONT["hwnd"] = hwnd
    return hwnd


HELD = set()   # keys this run holds down through @down (released when the script ends, however it ends)
STUCK_KEYS = ("ctrl", "shift", "rshift", "alt", "w", "a", "s", "d", "space")


def release_stuck():
    """Send key-up for every modifier and movement key the system still reads as down. An injected key-down stays
    down for the whole desktop until its key-up: a scenario that died between `@down ctrl` and `@up ctrl` left Ctrl
    held (2026-11-20), so every later session typed Ctrl+letter chords into the console (nothing arrives, no hero is
    selected), Enter opened chat, and Esc became Ctrl+Esc, the Start menu, which then took the foreground."""
    stuck = D().keys_down(STUCK_KEYS)
    D().keys(stuck, True)
    if stuck:
        print(f"console: released keys left held down by an earlier run: {', '.join(stuck)}")
        time.sleep(0.1)
    return stuck


def release_held():
    D().keys(sorted(HELD - BUTTONS.keys()), True)
    for b in sorted(HELD & BUTTONS.keys()):
        D().button(BUTTONS[b], True)
    HELD.clear()


FRONT_PATIENCE = float(os.environ.get("MAGICIAN_FOCUS_PATIENCE", "600"))


def wait_for_front(patience=None, poll=1.0, retake=15.0):
    patience = FRONT_PATIENCE if patience is None else patience
    start, said, asked = time.time(), False, 0.0
    while True:
        hwnd = game_window()
        if hwnd and D().in_front(hwnd):
            guard()
            _FRONT["hwnd"] = hwnd
            if said:
                print(f"console: the game is in front again after {time.time() - start:.0f} s; carrying on")
            return hwnd
        if not hwnd and _DRIVEN["pid"] and gameos.process_started(_DRIVEN["pid"]) is None:
            raise GameGone("the game has closed: there is no window left to wait for")
        if not said:
            print(f"console: waiting for the game window: {_describe(D().foreground())} is in front (someone using "
                  f"the computer?); nothing is typed until the game is back in front (up to {patience:.0f} s)")
            said = True
        if time.time() - start > patience:
            raise FocusLost(f"the game stayed behind {_describe(D().foreground())} for {patience:.0f} s")
        if hwnd and time.time() - asked > retake:
            asked = time.time()
            D().bring_forward(hwnd, 1)
        time.sleep(poll)


def ensure_focus():
    """Cheap check before each command or key: one call when the game is already in front."""
    hwnd = game_window()
    if hwnd and D().in_front(hwnd):
        guard()
        _FRONT["hwnd"] = hwnd
        return
    print(f"console: the game lost the foreground to {_describe(D().foreground())}; taking it back")
    if not hwnd:
        sys.exit("console: no Deadlock window")
    guard()
    deadline, tries = time.time() + FOCUS_WAIT, 0
    while time.time() < deadline and not D().in_front(hwnd):
        tries += 1
        D().bring_forward(hwnd, tries)
        time.sleep(0.4)
    if D().in_front(hwnd):
        _FRONT["hwnd"] = hwnd
        return
    wait_for_front()


def log_size():
    return os.path.getsize(LOG) if os.path.exists(LOG) else 0


def log_bytes(offset):
    """console.log from `offset` on; empty when there is no log (no game on this machine, as log_size reads it)."""
    try:
        with open(LOG, "rb") as f:
            f.seek(offset)
            return f.read()
    except OSError:
        return b""


def log_since(offset, to=None):
    """`log_bytes` as text, up to `to` when that is given. Its length is not the log's: a byte that is not UTF-8 reads as a three-byte `\ufffd`."""
    said = log_bytes(offset)
    return (said if to is None else said[:max(0, to - offset)]).decode("utf-8", "replace")


def wait_log(text, timeout, offset, watch=None):
    end = time.time() + timeout
    while time.time() < end:
        if watch:
            watch.check()
        if text in log_since(offset):
            return True
        time.sleep(0.5)
    return False


def wait_for_map(mark, timeout=300):
    """Wait until console.log after `mark` records the match entering GameInProgress."""
    import launch
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if "ChangeGameState: GameInProgress" in launch.log_tail(LOG, mark=mark):
            return True
        time.sleep(0.5)
    return False


# Letters no game action is bound to, by default (cfg/citadel_keys.lst, 6909) or in the binds of the player this was
# measured on (H is bound there): a probe typed while the console is not taking input then does nothing in the game.
# On 6909 the old token (`magician_probe_<pid>_<t>`) went to the game once: its `p` paused it, its `b` opened the
# Curiosity Catalog, and a whole pass was filmed frozen while its reloads and clicks went into the shop.
SAFE_LETTERS = "iklmou"


def probe_token(n=None):
    """A token that is not a command, unique to this run, spelt only in SAFE_LETTERS."""
    n = (os.getpid() * 100000 + int(time.time()) % 100000) if n is None else n
    out = ""
    while True:
        n, d = divmod(n, len(SAFE_LETTERS))
        out = SAFE_LETTERS[d] + out
        if not n:
            break
    return "mkl" + out


class UIBlocked(RuntimeError):
    """Something covers the game (the pause, a menu) and the harness could not clear it: no input goes in."""


class Console:
    # The console is a panorama panel: with r_drawpanorama 0 (the cinema kit's clean frame) it is invisible,
    # so its state can't be read off the screen. After a command that hides panorama the console is driven
    # blind (one tap per toggle, state tracked here) until a command shows panorama again.
    BLIND_ON = ("r_drawpanorama 0", "r_drawpanorama false", "cin_clean_full")
    BLIND_OFF = ("r_drawpanorama 1", "r_drawpanorama true", "cin_hud")

    STATE = os.path.join(HERE, ".console-blind")   # survives between console.py runs while panorama is hidden

    def __init__(self, key=None):
        self.key = key or console_key()
        # None: read the screen; True/False: the tracked state while panorama is hidden.
        # The state file belongs to one game process (its pid is the first word). A file left by an earlier game (a
        # session that ended, crashed or was killed with panorama hidden) says nothing about this one: a new game
        # starts with panorama shown and the console closed. Trusting it drove every later session blind from the
        # wrong state (2026-11-20: commands typed into the game, Enter opening party chat, no hero selected).
        self.blind = None
        if os.path.exists(self.STATE):
            words = open(self.STATE).read().split()
            # valid: written after this game started (and for this pid, when the file names one; a file from before
            # the pid was recorded holds the state alone)
            fresh = os.path.getmtime(self.STATE) > game_started()
            if fresh and words and words[-1] in ("open", "closed") and (len(words) == 1 or words[0] == str(game_pid())):
                self.blind = words[-1] == "open"
            else:
                print(f"console: dropped a stale blind-console state ({' '.join(words)!r}, game pid {game_pid()})")
                os.remove(self.STATE)

    def _track(self, state):
        self.blind = state
        if state is None:
            if os.path.exists(self.STATE):
                os.remove(self.STATE)
        else:
            with open(self.STATE, "w") as f:
                f.write(f"{game_pid()} {'open' if state else 'closed'}")

    def probe(self):
        """Prove that typed commands reach the game's console before a scenario spends its time: type a token that is
        not a command and find the game's "Unknown command: <token>" in console.log (`echo`, a convar query, `find`
        and `say` leave nothing in the log on build 6864). One resync by the screen and a second try, then a loud
        failure."""
        token = probe_token()
        for attempt in (1, 2):
            start = log_size()
            try:
                self.run(token)
            except RuntimeError as e:
                print(f"console: probe {attempt}: {e}")
            if wait_log(token, 3.0, start):
                return
            print(f"console: probe {attempt} did not reach the console (in front: "
                  f"{_describe(D().foreground())}, blind state {self.blind})")
            if attempt == 1:
                self._track(None)      # forget any tracked state and read the screen again
                release_stuck()
                ensure_focus()
        raise RuntimeError("commands do not reach the game's console (the probe never appeared in console.log)")

    PANEL_WAITS = (4.0, 8.0, 12.0)     # seconds to watch for the panel after each tap of the console key

    def set_open(self, want):
        """Toggle until the console's on-screen state matches; a lost keypress otherwise desyncs every later
        command (typed text lands in the game, shots get the console panel in them)."""
        if self.blind is not None:
            if self.blind != want:
                tap(self.key)
                time.sleep(0.6)
                self._track(want)
            return
        for patience in self.PANEL_WAITS:
            if console_open() == want:
                return
            tap(self.key)
            # The panel animates in. A fixed 0.6 s after every toggle was most of a command's cost; the screen reads
            # it open after about 0.12 s, and keys typed from that moment on all arrived (2026-12-16, build 6913, 90
            # lines). Watch for it, and tap again only when the key must have been lost: a tap is a toggle, and a
            # game starved of the GPU by a render drew the panel later than a second, and four
            # taps a second apart opened and shut it without ever being seen (2026-12-21).
            t = time.time()
            while time.time() - t < patience:
                time.sleep(0.02)
                if console_open() == want:
                    return
        if console_open() != want:
            raise RuntimeError(f"console would not {'open' if want else 'close'}")

    watch = None   # a MapWatch while a script runs: nothing is typed once the map has changed by itself

    def run(self, cmd):
        for attempt in range(3):
            if self.watch:
                self.watch.check()
                self.watch.typed(cmd)
            try:
                if attempt:
                    self._wipe(len(cmd) + 4)
                self._run(cmd)
                return
            except FocusLost as e:
                if attempt == 2:
                    raise
                print(f"console: {e}")
                wait_for_front()

    def _wipe(self, n):
        ensure_focus()
        self.set_open(True)
        for _ in range(n):
            tap("backspace", 0.005)

    def _run(self, cmd):
        ensure_focus()
        self.set_open(True)
        type_text(cmd)
        tap("enter")
        time.sleep(0.15)
        last = max(((cmd.rfind(s), True) for s in self.BLIND_ON), default=(-1, None))
        last = max([last] + [(cmd.rfind(s), False) for s in self.BLIND_OFF])
        if last[0] >= 0:
            # the panel is (in)visible from the next frame: hand over to the tracked state while it is open
            self._track(True if last[1] else None)
            time.sleep(0.2)
        self.set_open(False)


def console_open():
    """The developer console is a (35,35,35) panel with a (54,54,54) frame at the window's top-left."""
    sys.path.insert(0, HERE)
    from capture import find_window, client_rect, grab
    hwnd = find_window()
    x, y, w, h = client_rect(hwnd)
    px = grab(x, y, w, h, hwnd)
    return panel_visible(px, w, h)


def panel_visible(px, w, h):
    # positions measured at 1920x1080; Panorama scales the console with the window height (a larger window: the
    # cinema kit's supersampling), so the probe points scale with it
    sc = h / 1080.0
    rows = [int(yy * sc) for yy in range(120, 600, 10)]
    fx = int(round(20 * sc))
    frame = sum(1 for yy in rows if px[(yy * w + fx) * 4:(yy * w + fx) * 4 + 3] == b"\x36\x36\x36")
    if frame < 40:
        return False
    # A busy console can fill every sampled body column with text; its dark grey title bar stays above the log.
    title_y = int(28 * sc)
    title_points = [int(xx * sc) for xx in range(150, 850, 40) if int(xx * sc) < w]
    if len(title_points) >= 6 and sum(
        px[(title_y * w + xx) * 4:(title_y * w + xx) * 4 + 3] == b"\x34\x34\x34" for xx in title_points
    ) >= len(title_points) * 0.85:
        return True
    # the fill is counted per column and the three clearest columns are kept: a console full of long spam lines (the
    # sandbox's prediction-error flood, the renderer's error-texture lines) puts text under any fixed column, and an
    # open console then read as closed (2026-11-20: "console would not open" with the console on screen)
    cols = sorted((sum(1 for yy in rows if px[(yy * w + xx) * 4:(yy * w + xx) * 4 + 3] == b"###")
                   for xx in (int(v * sc) for v in range(300, 1000, 20))), reverse=True)
    fill = sum(cols[:3])
    return fill >= 60


def ui_blockers():
    """What covers the game window now (overlay.blockers on a grab): [] when nothing does. Panorama and the HUD must
    be drawn for a menu to show; clear_ui draws them first."""
    from capture import find_window, client_rect, grab
    hwnd = find_window()
    x, y, w, h = client_rect(hwnd)
    return overlay.blockers(overlay.from_bgra(grab(x, y, w, h, hwnd), w), w, h)


def game_paused(since=0):
    """The game's pause state by its own log (overlay.paused), from offset `since` on. A paused demo is not a paused game."""
    return bool(overlay.paused(log_since(since))) and not overlay.playing_demo(log_since(0))


def clear_ui(con, attempts=3):
    """Before any input goes to the game: unpause it (when its log says paused), draw panorama and the HUD so a menu
    can be seen, and close what covers the game with Escape until nothing does. Raises UIBlocked when it stays
    covered, so the caller fails what it was about to run instead of sending keys into a menu."""
    if game_paused():
        print("console: the game is paused (its log says so); unpausing it with citadel_pause")
        start = log_size()
        con.run("citadel_pause")
        t = time.time()
        while time.time() - t < 4 and game_paused():
            time.sleep(0.25)
        if game_paused():
            raise UIBlocked("the game is paused and `citadel_pause` did not unpause it (console.log after it: "
                            f"{log_since(start).strip()[-200:]!r})")
    con.run("r_drawpanorama 1;citadel_hud_visible 1")
    time.sleep(0.5)
    for attempt in range(attempts):
        found = ui_blockers()
        if not found:
            return
        if any("pause" in f for f in found) and not game_paused():
            raise UIBlocked(f"the screen shows {'; '.join(found)} but the game's log says it is not paused: "
                            "a picture the harness does not know")
        print(f"console: {'; '.join(found)} covers the game; pressing Escape ({attempt + 1}/{attempts})")
        ensure_focus()
        tap("esc")
        time.sleep(0.9)
    found = ui_blockers()
    if found:
        raise UIBlocked(f"{'; '.join(found)} still covers the game after {attempts} Escapes: no input goes in")


# ---- the map the script is in ----------------------------------------------------------------------------------------

# Every change of map, asked for or not, starts with the old one's server going: "Spawn Server: <empty>". That is no map.
MAP_LOADED = re.compile(r'Loading map "([^"<]+)"|Spawn Server: ([^<\s]\S*)')
MAP_COMMANDS = ("map", "changelevel", "map_workshop")           # they say where they go
LEAVING = ("disconnect", "connect", "playdemo", "tv_playdemo")  # they go somewhere the line does not name
MAP_EXIT = 11


class MapChanged(Exception):
    """The game loaded a map nothing asked for (a hero walked into a teleporter): nothing more may be typed."""


def map_name(path):
    return os.path.splitext(os.path.basename(path.replace("\\", "/")))[0].lower()


def current_map():
    """The last map console.log says was loaded, or None."""
    found = MAP_LOADED.findall(log_since(0))
    return map_name(found[-1][0] or found[-1][1]) if found else None


class MapWatch:
    """Which map the script is meant to be in, held against every load console.log reports after `offset`. A load
    is meant when a typed command or `@newmap` asked for it; any other one raises MapChanged."""

    def __init__(self, game_map=None, offset=None):
        self.offset = log_size() if offset is None else offset
        self.map = game_map or current_map()
        self.asked, self.anywhere, self.once = set(), False, False
        self.last, self.tripped = None, False

    @classmethod
    def read(cls, path):
        with open(path, encoding="utf-8") as f:
            d = json.load(f)
        w = cls(d.get("map"), d.get("offset"))
        w.asked, w.anywhere, w.once = set(d.get("asked", [])), d.get("anywhere", False), d.get("once", False)
        return w

    def write(self, path):
        with open(path, "w", encoding="utf-8") as f:
            json.dump({"map": self.map, "offset": self.offset, "asked": sorted(self.asked),
                       "anywhere": self.anywhere, "once": self.once}, f)

    def typed(self, line):
        """A console line about to be typed: what it asks of the map."""
        self.last = line
        for cmd in line.split(";"):
            w = cmd.split()
            if len(w) > 1 and w[0].lower() in MAP_COMMANDS:
                self.asked.add(map_name(w[1].strip('"')))
                self.anywhere = False
            elif w and w[0].lower() in LEAVING:
                self.anywhere = True

    def meant(self, name=None):
        """`@newmap [name]`: the next map (or `name`) is loaded on purpose."""
        if name:
            self.asked.add(map_name(name))
        else:
            self.once = True

    def check(self):
        if log_size() < self.offset:      # a new game started a new log
            self.offset = 0
        data = log_bytes(self.offset)
        data = data[:data.rfind(b"\n") + 1]   # whole lines only
        self.offset += len(data)
        text = data.decode("utf-8", "replace")
        for found in MAP_LOADED.finditer(text):
            name = map_name(found[1] or found[2])
            if name == self.map:
                continue
            if self.anywhere or self.once or name in self.asked or self.map is None:
                self.map, self.once = name, False
                self.asked.discard(name)
                continue
            self.tripped = True
            raise MapChanged(f"MAP CHANGED: the game loaded {name} while this scenario is in {self.map}; nothing "
                             f"more is typed (last command: {self.last or 'none'})")

    def pause(self, seconds):
        """Sleep, looking at the log as the time goes."""
        end = time.time() + seconds
        while True:
            self.check()
            left = end - time.time()
            if left <= 0:
                return
            time.sleep(min(0.25, left))


# what each directive takes, for `mistakes`: a kind for each word (a trailing ? marks one that can be left out)
DIRECTIVES = {
    "wait": "seconds", "log": "text ...", "shot": "name full|menu? full|menu?", "burst": "name count fps full?",
    "hold": "keys name count fps", "down": "keys", "up": "keys", "entity": "bot", "turntable": "count number name",
    "orbit": "count number number number number number name", "clean": "", "hud": "", "show": "text ...",
    "mouse": "whole whole seconds?", "wheel": "whole", "key": "key seconds?", "newmap": "map?", "walkunchecked": ""}


def _wrong(kind, word):
    """What is wrong with `word` where a `kind` belongs, or None."""
    if kind in ("seconds", "fps", "number", "whole", "count"):
        try:
            n = int(word) if kind in ("whole", "count") else float(word)
        except ValueError:
            return f"{word!r} is not a {'whole ' if kind in ('whole', 'count') else ''}number"
        if not clihelp.finite(n) or (kind == "seconds" and n < 0) or (kind in ("fps", "count") and n <= 0):
            return f"{word} can't be a number of {'pictures' if kind == 'count' else 'pictures a second' if kind == 'fps' else kind}"
    elif kind in ("key", "keys"):
        for k in word.split("+") if kind == "keys" else [word]:
            if k not in SC and k not in BUTTONS and not (kind == "key" and k == "console"):
                return f"no key named {k!r}"
    elif kind == "name":   # a picture, or a folder of them, under the run's output folder
        return names.outside(word)
    elif "|" in kind and word not in kind.split("|"):
        return f"{word!r} is not {' or '.join(kind.split('|'))}"
    return None


def mistakes(text):
    """What a scenario's own directives have wrong, a line each: found by reading it, before a game is opened for it."""
    out = []
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line.startswith("@"):
            continue
        op, *words = line[1:].split() or [""]
        if op not in DIRECTIVES:
            near = difflib.get_close_matches(op, DIRECTIVES, 1)
            out.append(f"line {n}: unknown directive @{op}" + (f"; did you mean @{near[0]}?" if near else ""))
            continue
        kinds = DIRECTIVES[op].split()
        if kinds[-1:] == ["..."]:
            kinds, words = kinds[:1], words[:1]
        takes = " ".join(f"[{k[:-1]}]" if k.endswith("?") else f"<{k}>" for k in kinds) or "nothing"
        if not sum(not k.endswith("?") for k in kinds) <= len(words) <= len(kinds):
            out.append(f"line {n}: `{line}`: @{op} takes {takes}")
            continue
        out += [f"line {n}: `{line}`: {why}" for k, w in zip(kinds, words) if (why := _wrong(k.rstrip("?"), w))]
    return out


def log_wait(words):
    """`@log <text ...> [seconds]` as (text, seconds). The last word is the wait only when it is a plain number after
    some text: `@log build 1.2.3` waits for all of it."""
    seconds = 60.0
    if len(words) > 1 and re.fullmatch(r"[0-9]+(\.[0-9]*)?|\.[0-9]+", words[-1]):
        words, seconds = words[:-1], float(words[-1])
    text = " ".join(words)
    if len(text) > 1 and text[0] == text[-1] == '"':   # @log "Playing Demo" 120: the quotes are not in the log
        text = text[1:-1]
    return text, seconds


def run_script(lines, key, out_dir, probe=True, watch=None):
    wrong = mistakes("\n".join(lines))
    if wrong:
        raise ValueError("; ".join(wrong))
    release_stuck()
    focus_game()
    try:
        _run_script(lines, key, out_dir, probe, watch or MapWatch())
    finally:
        release_held()   # never leave a key down for the next run, or for the person at the keyboard


def _run_script(lines, key, out_dir, probe, watch):
    con = Console(key)
    con.watch = watch
    state = {"probed": not probe}

    def proven():
        # before the first command of a script (not at its start: a script may first wait for the map to load)
        if state["probed"]:
            return
        state["probed"] = True
        try:
            con.probe()
        except RuntimeError:
            # leave the evidence: the game window, and the whole desktop (which window is where)
            from capture import write_png, grab, find_window, client_rect
            try:
                hwnd = find_window()
                x, y, w, h = client_rect(hwnd)
                write_png(os.path.join(out_dir, "harness_fail_game.png"), w, h, grab(x, y, w, h, hwnd))
                vx, vy, vw, vh = D().desktop_rect()
                write_png(os.path.join(out_dir, "harness_fail_desktop.png"), vw, vh, grab(vx, vy, vw, vh))
            except Exception as e:   # the evidence is a courtesy; the failure is what matters
                print(f"console: could not save the failure shots ({e})")
            raise
    try:
        _directives(lines, con, state, proven, out_dir, watch)
    finally:
        if state.get("clean") and not watch.tripped:
            try:
                con.run(UNCLEAN)
                print("console: the HUD is drawn again (the script ended under @clean)")
            except RuntimeError as e:
                print(f"console: could not draw the HUD again ({e}); `r_drawpanorama 1` puts it back")


def track(line, entity, where):
    """Remember where a script put things, from the commands it typed (one line, `;`-separated, variables already
    filled in): the player's `setpos` and `setang` as where["me"] / where["ang"], and `ent_setpos <entity> x y z` of
    the @entity bot as where["bot"]. @turntable reads them."""
    for cmd in line.split(";"):
        w = cmd.split()
        try:
            if len(w) >= 4 and w[0] == "setpos":
                where["me"] = tuple(float(x) for x in w[1:4])
            elif len(w) >= 4 and w[0] == "setang":
                where["ang"] = tuple(float(x) for x in w[1:4])
            elif len(w) >= 5 and w[0] == "ent_setpos" and entity is not None and w[1] == entity:
                where["bot"] = tuple(float(x) for x in w[2:5])
        except ValueError:
            continue


def ring(centre, start, steps):
    """A turntable as a camera move: `steps` places on the circle round `centre` (x, y) through `start` (x, y), from
    `start` counter-clockwise. Returns [(turn degrees, x, y, yaw facing the centre)]."""
    import math
    dx, dy = start[0] - centre[0], start[1] - centre[1]
    r, a0 = math.hypot(dx, dy), math.atan2(dy, dx)
    out = []
    for k in range(steps):
        turn = 360.0 * k / steps
        a = a0 + math.radians(turn)
        out.append((turn, centre[0] + r * math.cos(a), centre[1] + r * math.sin(a), (math.degrees(a) + 180.0) % 360.0))
    return out


CLEAN, UNCLEAN = "r_drawpanorama 0", "r_drawpanorama 1"
MENU_SHOTS = "menu_shots.txt"   # the shots a scenario took with a menu meant to be in them (`@shot <name> menu`)


def _directives(lines, con, state, proven, out_dir, watch):
    seen = views.Views(out_dir)
    try:
        _follow(lines, con, state, proven, out_dir, watch, seen)
        if seen.waiting:
            con.run(seen.typing("", log_size()))
            time.sleep(0.3)
    finally:
        seen.write(log_since)


STOOD = re.compile(r"setpos_exact (-?[0-9.]+) (-?[0-9.]+)")


def stands(con, at, since, patience=1.5):
    """Whether the player is where `setpos` was told to put them. The game says "setpos into world" of places a hero then
    stands in perfectly well (all six sides of a turntable, 2026-12-27), so the word is a reason to look, not an answer."""
    if "setpos into world" not in log_since(since):
        return True
    asked = log_size()
    con.run("getpos_exact")
    end = time.monotonic() + patience
    while not (got := STOOD.search(log_since(asked))) and time.monotonic() < end:
        time.sleep(0.1)
    return bool(got) and math.dist([float(x) for x in got.groups()], at) < 16


def _follow(lines, con, state, proven, out_dir, watch, seen):
    def typed(cmd):
        con.run(seen.typing(cmd, log_size()))

    variables = {}
    where = {}
    script_start = log_size()
    for raw in lines:
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        watch.check()
        start = log_size()
        if line.startswith("@"):
            if not line.startswith(("@wait", "@log", "@shot", "@burst")):
                watch.last = line
            parts = line[1:].split()
            op = parts[0]
            if op in ("turntable", "orbit"):
                proven()
            if op == "wait":
                watch.pause(float(parts[1]))
            elif op == "newmap":
                watch.meant(parts[1] if len(parts) > 1 else None)
            elif op == "walkunchecked":
                pass   # read by walk.py before the game opens
            elif op == "show":
                seen.show = None if parts[1:] == ["all"] else " ".join(parts[1:])
            elif op == "log":
                text, timeout = log_wait(parts[1:])
                print(f"@log {text!r}: {'seen' if wait_log(text, timeout, start, watch) else 'TIMEOUT'}")
            elif op == "shot":   # @shot <name> [full] [menu]: `menu` when a menu is meant to be in it (the shop's card)
                path = os.path.join(out_dir, parts[1] + ".png")
                subprocess.run([sys.executable, "-I", os.path.join(HERE, "capture.py"), "shot", path], check=True)
                seen.took(parts[1], "menu" in parts[2:])
                if "menu" in parts[2:]:
                    with open(os.path.join(out_dir, MENU_SHOTS), "a", encoding="utf-8") as f:
                        f.write(os.path.abspath(path) + "\n")
            elif op == "burst":
                subprocess.run([sys.executable, "-I", os.path.join(HERE, "capture.py"), "burst",
                                os.path.join(out_dir, parts[1]), "--frames", parts[2], "--fps", parts[3]]
                               + (["--full"] if parts[4:5] == ["full"] else []), check=True)
            elif op == "hold":   # @hold <key[+key]> <name> <frames> <fps>: keys down for the whole burst
                keys = parts[1].split("+")
                for k in keys:
                    press(k, False)
                try:
                    subprocess.run([sys.executable, "-I", os.path.join(HERE, "capture.py"), "burst",
                                    os.path.join(out_dir, parts[2]), "--frames", parts[3], "--fps", parts[4]], check=True)
                finally:
                    for k in keys:
                        press(k, True)
            elif op in ("down", "up") and (ensure_focus() or True):   # @down <key[+key]> / @up <key[+key]>: hold game keys across later directives
                for k in parts[1].split("+"):   # (a real key held while @mouse turns the view: no console on screen)
                    press(k, op == "up")
                    (HELD.discard if op == "up" else HELD.add)(k)
            elif op == "entity":   # @entity <name>: the bot the last citadel_create_unit made -> {entity}
                import re
                found = re.findall(r"Created bot (\d+)/" + re.escape(parts[1]) + "/", log_since(script_start))
                if not found:
                    raise RuntimeError(f"@entity: no 'Created bot N/{parts[1]}' line since the script started")
                variables["entity"] = found[-1]
                print(f"@entity {parts[1]} -> {variables['entity']}")
            elif op == "turntable":   # @turntable <steps> <yaw facing the camera> <tag>
                # A bot cannot be turned: ent_setang turns only its aim, and its body follows by turn-in-place, so a
                # turned bot drifts back (on 6913 an eight-frame turntable of Maid Lash was three sides). So the
                # camera goes round instead: the bot is aimed at <yaw> once and given time to turn its body, then
                # the player walks the circle through where it stands, at the same distance and pitch, facing the
                # bot (the camera overrides of the scenario keep framing it). Frame <tag>_<deg>: deg is how far the
                # camera has gone round, counter-clockwise, which shows the bot as turned by that much.
                steps, face, tag = int(parts[1]), float(parts[2]), parts[3]
                if "bot" not in where or "me" not in where or "entity" not in variables:
                    raise RuntimeError("@turntable: needs @entity, then `ent_setpos {entity} x y z` and the player's "
                                       "`setpos x y z` before it")
                # a small turn does not move the body (turn-in-place starts past some angle), so a bot that roughly
                # faced <yaw> kept its own facing, a different one each run: swing the aim well away first, then back
                typed(f"ent_setang {variables['entity']} 0 {(face + 150) % 360:.1f} 0")
                time.sleep(1.5)
                typed(f"ent_setang {variables['entity']} 0 {face % 360:.1f} 0")
                time.sleep(2.5)                                  # the body's turn-in-place
                pitch = where.get("ang", (0.0, 0.0, 0.0))[0]
                me, taken = where["me"], 0
                for turn, x, y, yaw in ring(where["bot"][:2], me[:2], steps):
                    step = log_size()
                    typed(f"setpos {x:.1f} {y:.1f} {me[2]:.1f};setang {pitch:.1f} {yaw:.1f} 0")
                    time.sleep(0.9)
                    if not stands(con, (x, y), step):
                        print(f"@turntable {turn:.0f}: blocked by world geometry, skipped")
                        continue
                    taken += 1
                    subprocess.run([sys.executable, "-I", os.path.join(HERE, "capture.py"), "shot",
                                    os.path.join(out_dir, tag, f"{tag}_{int(turn):03d}.png")], check=True)
                    seen.took(f"{tag}/{tag}_{int(turn):03d}")
                typed(f"setpos {me[0]:.1f} {me[1]:.1f} {me[2]:.1f}")
                if not taken:
                    raise RuntimeError(f"@turntable {tag}: every side is blocked by world geometry: no picture was taken; "
                                       "move the bot or come nearer")
            elif op == "orbit":   # @orbit <steps> <radius> <cx> <cy> <z> <pitch> <tag>: walk the player round a point
                steps, radius, cx, cy, z, pitch, tag = int(parts[1]), *map(float, parts[2:7]), parts[7]
                taken = 0
                for k in range(steps):
                    deg = 360.0 * k / steps
                    r = math.radians(deg)
                    x, y, step = cx + radius * math.cos(r), cy + radius * math.sin(r), log_size()
                    typed(f"setpos {x:.1f} {y:.1f} {z:.1f};setang {pitch:.1f} {(deg + 180) % 360:.1f} 0")
                    time.sleep(0.9)
                    if not stands(con, (x, y), step):
                        print(f"@orbit {deg:.0f}: blocked by world geometry, skipped")
                        continue
                    taken += 1
                    subprocess.run([sys.executable, "-I", os.path.join(HERE, "capture.py"), "shot",
                                    os.path.join(out_dir, tag, f"{tag}_{int(deg):03d}.png")], check=True)
                    seen.took(f"{tag}/{tag}_{int(deg):03d}")
                if not taken:
                    raise RuntimeError(f"@orbit {tag}: every side is blocked by world geometry: no picture was taken")
            elif op == "clean":
                proven()
                typed("citadel_hud_visible 0;" + CLEAN)
                state["clean"] = True
            elif op == "hud":
                typed(UNCLEAN + ";citadel_hud_visible 1")
                state["clean"] = False
            elif op == "mouse":   # @mouse <dx> <dy> [seconds]: relative move, spread over the time (inspect orbit)
                ensure_focus()
                dx, dy = int(parts[1]), int(parts[2])
                seen.moved()
                secs = float(parts[3]) if len(parts) > 3 else 0.0
                steps = max(1, int(secs * 60))
                done_x = done_y = 0
                for k in range(1, steps + 1):
                    sx, sy = dx * k // steps - done_x, dy * k // steps - done_y
                    done_x += sx; done_y += sy
                    D().mouse_move(sx, sy)
                    if steps > 1:
                        time.sleep(secs / steps)
            elif op == "wheel":   # @wheel <notches>: mouse wheel, + away from you
                ensure_focus()
                D().wheel(int(parts[1]))
                seen.moved()
            elif op == "key":
                ensure_focus()
                hold = float(parts[2]) if len(parts) > 2 else 0.05
                name = con.key if parts[1] == "console" else parts[1]
                mouse(name, hold) if name.startswith("mouse") else tap(name, hold)
            else:
                raise ValueError(f"unknown directive {line}")
        else:
            for k, v in variables.items():
                line = line.replace("{" + k + "}", v)
            track(line, variables.get("entity"), where)
            proven()
            typed(line)
            time.sleep(0.3)
            new = log_since(start).strip()
            print(f"> {line}" + (f"\n  {new[-400:]}" if new else ""))
        watch.check()
        # a step that paused the game (a key, or a typed letter that reached the game instead of the console): stop
        # before anything more is sent or filmed; the session fails the scenario
        if game_paused(start):
            raise UIBlocked(f"the game paused during `{line}` (console.log: CCitadelGameRules:Pause = true): "
                            "nothing more of this scenario is sent or filmed")


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[:1] and a[0] in ("--help", "-h", "help"):
        print(__doc__)
        sys.exit(0)
    key = None   # console_key(): MAGICIAN_CONSOLE_KEY, else the player's own bind, else grave
    if "--key" in a:
        i = a.index("--key"); key = clihelp.value(a, "--key"); del a[i:i + 2]
    watch, watch_file = None, None
    if "--watch" in a:
        i = a.index("--watch"); watch_file = clihelp.value(a, "--watch"); del a[i:i + 2]
    # shots and the probe's failure evidence go to --out, else <reference>\work\console (never the caller's folder:
    # a failed probe once left harness_fail_*.png in the repository root)
    out = gamepaths.work("console")
    if "--out" in a:
        i = a.index("--out"); out = clihelp.value(a, "--out"); del a[i:i + 2]
    os.makedirs(out, exist_ok=True)
    if not a:
        sys.exit(__doc__)
    # One user of the game at a time (gamelock.py): take the game lock for --holder (else MAGICIAN_GAME_HOLDER, else
    # "anonymous") before typing anything. Exit 3 when another holder has the game; --wait-lock SECS waits instead.
    # The lock stays with the holder across runs until stop_game.py (or --release-lock on the last run).
    holder, wait_lock, release_lock = None, 0.0, "--release-lock" in a
    if "--holder" in a:
        i = a.index("--holder"); holder = clihelp.value(a, "--holder"); del a[i:i + 2]
    if "--wait-lock" in a:
        i = a.index("--wait-lock"); wait_lock = clihelp.number(a, "--wait-lock", 0.0, lowest=0); del a[i:i + 2]
    if release_lock:
        a.remove("--release-lock")
    PROBE = "--no-probe" not in a   # the probe before a run's first command (off: a harness self-test)
    if not PROBE:
        a.remove("--no-probe")
    sys.path.insert(0, HERE)
    import gamelock
    holder = gamelock.holder_name(holder)
    os.environ["MAGICIAN_GAME_HOLDER"] = holder   # guard() checks every key against this holder's bound game
    if a[0] != "--tail" and gameos.display_problem():   # refuse before the seat is taken, not halfway into a script
        print(f"console: can't drive the game here: {gameos.display_problem()}", file=sys.stderr)
        sys.exit(2)
    if a and a[0] != "--tail" and not gamelock.acquire(
            holder, os.path.basename(a[1]) if a[0] == "--script" and len(a) > 1 else "console", wait_lock):
        sys.exit(3)
    if a[0] == "--tail":
        n = int(a[1]) if len(a) > 1 else 30
        print("\n".join(log_since(max(0, log_size() - 200000)).splitlines()[-n:]))
    elif a[0] == "--script":
        watch = MapWatch.read(watch_file) if watch_file and os.path.exists(watch_file) else MapWatch()
        try:
            run_script(open(a[1], encoding="utf-8-sig").read().splitlines(), key, out, PROBE, watch)
        except MapChanged as e:
            release_stuck()
            print(f"console: {e}")
            sys.exit(MAP_EXIT)
        finally:
            if watch_file:
                watch.write(watch_file)
    elif a[0] == "--wait-log":
        text, timeout, cmds = a[1], float(a[2]), a[3:]
        start = log_size()
        run_script(cmds, key, out, PROBE)
        ok = wait_log(text, timeout, start)
        print(f"wait-log {text!r}: {'seen' if ok else 'TIMEOUT'}")
        if release_lock:
            gamelock.release(holder, leave_running=True)
        sys.exit(0 if ok else 1)
    else:
        run_script(a, key, out, PROBE)
    if release_lock:
        gamelock.release(holder, leave_running=True)
