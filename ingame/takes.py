"""Timed takes: keys go down and up on a clock, filmed live (a `.plan`) or staged for a SourceTV take filmed later in
playback (a `.stage`).

    python -I takes.py live  <plan.plan>  <out dir> [--key KEY] [--watch FILE]
    python -I takes.py stage <plan.stage> <out dir> [--key KEY] [--watch FILE]

A map the game loads that the plan did not ask for (a hero walking into a teleporter) stops it as it stops a console.py
script: every key is released, nothing more is typed and the run exits 11.

Why not console.py: its `@burst` grabs its frames and then encodes them, and a key held with `@down` stays down for
the whole encode (a run meant to last a second lasted four, left the sandbox street and ended in the hideout,
2026-11-23). Here the film runs in its own process and this one presses and releases on time, so a move is as long
as the plan says. A stage plan films nothing: each beat's wall-clock start goes into <out>/marks.tsv, and
cinema/replay.py films the take afterwards from free cameras, where a beat's demo tick is
(wall time - take start) * 64, calibrated once.

The caller holds the game seat (mod_session.py up, or launch.py) and the hero is selected; every key goes through
console.py's guard, so nothing reaches a game this holder did not launch.

Plan lines (blank lines and # comments skipped), both kinds:
    > console command                  typed through console.py's Console (about 1.5 s each)
    wait S
    shot NAME                          one capture.py frame into the out dir
    home [X Y Z PITCH YAW]             back to the home spot (the five numbers set it)
    home near X Y Z PITCH YAW          a spot near there with room to perform and to film from: `magician session` works
                                       it out before the plan is played (`magician camera home`). Played without a
                                       session, it is the spot typed
    cam SIDE|FRONT|BACK|Q3|LOW|HIGH|SIDE_L|TURN_A..D   the inspect orbit set to that angle (off for BACK)
`.plan` only:
    take NAME FRAMES FPS [full] : EVENT ...
`.stage` only:
    beat NAME SECONDS : EVENT ...      the events on a clock for SECONDS; nothing is captured
EVENT is T:ACTION, T seconds from the start, ACTION one of
    +key / -key        a real key down / up (w a s d space shift ctrl r e v f q ...; m1..m5 are mouse buttons)
    key                a tap (down, 60 ms, up)
    mDX,DY[,SECS]      a relative mouse move spread over SECS (default 0.25)
Every key still down at the end of a take or beat is released then, whatever the plan says.

A frozen hero is noticed: while a movement key (w a s d) has been held for over a second, two frames grabbed a
second apart that are the same picture mean the hero is not moving (a `setpos` spot inside collision held one hero
frozen for an hour of film, 2026-11-23). The take is marked FROZEN in its output and in <out>/frozen.tsv, and the
run exits 8 at the end.
"""
import math
import os
import re
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import clihelp  # noqa: E402
import names  # noqa: E402

MOVE_KEYS = ("w", "a", "s", "d")
MOUSE = {"m1": 1, "m2": 2, "m3": 3, "m4": 4, "m5": 5}   # left, right, middle, back, forward (gameos.py)
# degrees are approximate: the orbit's mouse units per degree vary by session (README: 15.5 one day, 23 another)
CAMS = {"SIDE": (2100, 0), "FRONT": (4200, 0), "Q3": (3150, 0), "LOW": (4200, -260), "HIGH": (0, 500), "SIDE_L": (-2100, 0),
        "TURN_A": (700, 0), "TURN_B": (1400, 0), "TURN_C": (2800, 0), "TURN_D": (3500, 0)}


# ---- pure parts (tested without a game: test_takes.py) ---------------------------------------------------------------

def parse_events(text):
    """`0:+w 1.5:-w 2:space 2.1:m300,0,0.5` -> [(0.0, '+w'), ...], sorted by time (stable)."""
    out = []
    for e in text.split():
        t, sep, a = e.partition(":")
        if not sep or not a:
            raise ValueError(f"an event is T:ACTION, got {e!r}")
        if a[0] == "m" and "," in a:
            v = a[1:].split(",")
            if len(v) > 3 or not all(re.fullmatch(r"[+-]?[0-9]+", x) for x in v[:2]):
                raise ValueError(f"a mouse move is mDX,DY[,SECONDS] in whole steps, got {a!r}")
            v[2:] and _number(v[2])
        else:
            name = a[1:] if a[0] in "+-" else a
            if name not in MOUSE:
                import console
                console.press_name(name)
        out.append((_number(t), a))
    return sorted(out, key=lambda x: x[0])


def _number(word, whole=False):
    try:
        n = int(word) if whole else float(word)
    except ValueError:
        raise ValueError(f"{word!r} is not a {'whole ' if whole else ''}number") from None
    if not clihelp.finite(n) or n < 0 or (whole and n == 0):
        raise ValueError(f"{word} can't be a number of {'pictures' if whole else 'seconds'}")
    return n


def _name(word):
    """A take or a shot: what its pictures are saved as under the out dir."""
    why = names.outside(word)
    if why:
        raise ValueError(why)
    return word


def parse_plan(text, kind):
    """The plan as steps: (op, args). kind is 'live' (.plan) or 'stage' (.stage). Raises ValueError on a line it does
    not know, before anything is typed into the game."""
    steps = []
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        try:
            steps.append(_step(line, kind))
        except ValueError as e:
            raise ValueError(f"line {n}: {e}") from None
    have_home = False
    for op, arg in steps:
        if op == "home":
            if arg is None and not have_home:
                raise ValueError("the first `home` must give X Y Z PITCH YAW")
            have_home = True
        elif op == "cam" and not have_home:
            raise ValueError("`cam` needs a `home X Y Z PITCH YAW` before it")
    return steps


def _step(line, kind):
    """One line of a plan as (op, args)."""
    w = line.split()
    if line.startswith(">"):
        return "cmd", line[1:].strip()
    if w[0] == "wait" and len(w) == 2:
        return "wait", _number(w[1])
    if w[0] == "shot" and len(w) == 2:
        return "shot", _name(w[1])
    if w[:2] == ["home", "near"]:
        w.pop(1)
        if len(w) != 6:
            raise ValueError("home near X Y Z PITCH YAW")
    if w[0] == "home" and len(w) in (1, 6):
        for x in w[1:]:
            try:
                finite = math.isfinite(float(x))
            except ValueError:
                finite = False
            if not finite:
                raise ValueError(f"{x!r} is not a number")
        return "home", w[1:] or None
    if w[0] == "cam" and len(w) == 2 and (w[1] == "BACK" or w[1] in CAMS):
        return "cam", w[1]
    if w[0] == ("take" if kind == "live" else "beat") and ":" in line:
        head, _, ev = line.partition(":")
        h = head.split()
        if kind == "live":
            if len(h) < 4 or h[4:] not in ([], ["full"]):
                raise ValueError("take NAME FRAMES FPS [full] : EVENT ...")
            return "take", {"name": _name(h[1]), "frames": _number(h[2], True), "fps": _number(h[3], True),
                            "full": "full" in h[4:], "events": parse_events(ev)}
        if len(h) != 3:
            raise ValueError("beat NAME SECONDS : EVENT ...")
        return "beat", {"name": h[1], "secs": _number(h[2]), "events": parse_events(ev)}
    raise ValueError(f"unknown plan line for a {'.plan' if kind == 'live' else '.stage'}: {line}")


def held_spans(events, end):
    """Where a movement key is held: [(start, stop)] in seconds from the take's start, merged across keys."""
    down, spans = {}, []
    for t, a in events:
        if a[:1] in "+-" and a[1:] in MOVE_KEYS:
            if a[0] == "+":
                down.setdefault(a[1:], t)
            elif a[1:] in down:
                spans.append((down.pop(a[1:]), t))
    spans += [(t, end) for t in down.values()]
    spans.sort()
    merged = []
    for s, e in spans:
        if merged and s <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(merged[-1][1], e))
        else:
            merged.append((s, e))
    return merged


def probe_times(spans, settle=1.0, gap=1.0):
    """For each held span long enough, the two moments to grab: `settle` after the key went down (the hero is up to
    speed), and `gap` later, both inside the span."""
    return [(s + settle, s + settle + gap) for s, e in spans if e - s >= settle + gap + 0.05]


def same_picture(a, b, tolerance=0.5):
    """Two frames (raw pixel bytes of one size) are the same picture: their mean absolute difference, sampled, is
    under `tolerance` grey levels. A moving hero under a following camera changes the street behind it by far more."""
    if not a or not b or len(a) != len(b):
        return False
    step = max(1, len(a) // 200000) * 4 + 1     # odd stride: every channel gets sampled
    total = n = 0
    for i in range(0, len(a), step):
        total += abs(a[i] - b[i])
        n += 1
    return total / max(n, 1) < tolerance


# ---- driving the game ----------------------------------------------------------------------------------------------

class Driver:
    def __init__(self, out, key=None, watch=None):
        import console as C
        self.C = C
        self.out = out
        self.con = C.Console(key)
        self.watch = self.con.watch = watch or C.MapWatch()
        self.down = set()
        self.home = None
        self.frozen = []

    # input
    def key(self, name, up):
        if name in MOUSE:
            self.C.D().button(MOUSE[name], up)
        else:
            self.C.press(name, up)
        (self.down.discard if up else self.down.add)(name)

    def move(self, dx, dy, secs=0.25):
        """A relative mouse move in steps of at most 3 counts. Windows' pointer acceleration multiplies an injected move
        of 6 counts or more ("enhance pointer precision") by an amount that depends on how the events fall in time: the
        same 2100-count orbit was a side view in one session and a three-quarter back view in the next (2026-11-23).
        Steps under the threshold are not accelerated, so the same counts are the same angle."""
        n = max(1, int(max(abs(dx), abs(dy)) / 3) + 1)
        step = max(secs / n, 0.0015)
        ax = ay = 0
        t = time.perf_counter()
        for k in range(1, n + 1):
            tx, ty = round(dx * k / n), round(dy * k / n)
            if tx != ax or ty != ay:
                self.C.D().mouse_move(tx - ax, ty - ay)
            ax, ay = tx, ty
            t += step
            while time.perf_counter() < t:
                pass

    def release_all(self):
        for k in list(self.down):
            self.key(k, True)

    def act(self, a):
        if a[0] == "+":
            self.key(a[1:], False)
        elif a[0] == "-":
            self.key(a[1:], True)
        elif a[0] == "m" and "," in a:
            v = a[1:].split(",")
            threading.Thread(target=self.move, args=(int(v[0]), int(v[1]), float(v[2]) if len(v) > 2 else 0.25),
                             daemon=True).start()
        else:
            self.key(a, False)
            time.sleep(0.06)
            self.key(a, True)

    # the clock
    def play(self, name, events, length, t0):
        """Fire `events` on the clock from t0 (perf_counter) for `length` s, watching for a frozen hero."""
        watch = FrozenWatch(self.C, probe_times(held_spans(events, length), 1.0, 1.0), t0)
        watch.start()
        self.watch.last = f"{name}'s keys"
        looked = [0.0]

        def until(t, step):
            while time.perf_counter() < t0 + t:
                if time.perf_counter() - looked[0] > 0.5:   # the log is not read on every turn of the clock
                    looked[0] = time.perf_counter()
                    self.watch.check()
                time.sleep(step)
        try:
            for t, a in events:
                until(t, 0.002)
                self.act(a)
            until(length, 0.005)
        finally:
            self.release_all()
            watch.join()
        if watch.frozen:
            self.frozen.append((name, watch.frozen))
            print(f"FROZEN {name}: two frames {watch.frozen[0][1] - watch.frozen[0][0]:.1f} s apart are the same "
                  f"picture at {watch.frozen[0][0]:.1f} s while a movement key is held (a spot inside collision?)",
                  flush=True)

    def take(self, spec):
        self.C.ensure_focus()
        cmd = [sys.executable, "-I", os.path.join(HERE, "capture.py"), "burst", os.path.join(self.out, spec["name"]),
               "--frames", str(spec["frames"]), "--fps", str(spec["fps"])] + (["--full"] if spec["full"] else [])
        p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL)
        t0 = time.perf_counter() + 0.30          # the capture process needs about this long to start grabbing
        try:
            self.play(spec["name"], spec["events"], spec["frames"] / spec["fps"], t0)
        finally:
            p.wait()

    def beat(self, spec, mark):
        self.C.ensure_focus()
        mark(spec["name"], spec["secs"])
        self.play(spec["name"], spec["events"], spec["secs"], time.perf_counter())

    def place(self, home):
        self.con.run("citadel_camera_inspect_mode 0;setpos %s %s %s;setang %s %s 0" % tuple(home))

    def run(self, steps, kind):
        C = self.C
        C.release_stuck()
        C.focus_game()
        marks = open(os.path.join(self.out, "marks.tsv"), "a", encoding="utf-8") if kind == "stage" else None

        def mark(name, secs=0.0):
            marks.write("%.3f\t%s\t%.2f\n" % (time.time(), name, secs))
            marks.flush()
        try:
            for op, arg in steps:
                self.watch.check()
                if op == "cmd":
                    self.con.run(arg)
                    time.sleep(0.25)
                elif op == "wait":
                    self.watch.pause(arg)
                elif op == "shot":
                    C.ensure_focus()
                    subprocess.run([sys.executable, "-I", os.path.join(HERE, "capture.py"), "shot",
                                    os.path.join(self.out, arg + ".png")], stdout=subprocess.DEVNULL)
                elif op == "home":
                    if arg:
                        self.home = arg
                    self.place(self.home)
                    time.sleep(0.8)
                    if marks:
                        mark("home")
                    # ("setpos into world" is printed on good spots too; it is not a test: the frozen-hero watch is)
                elif op == "cam":
                    self.place(self.home)
                    time.sleep(0.6)
                    if arg != "BACK":
                        self.con.run("citadel_camera_inspect_mode 1")
                        time.sleep(0.7)
                        dx, dy = CAMS[arg]
                        if dx:
                            self.move(dx, 0, 0.8)
                            time.sleep(0.2)
                        if dy:
                            self.move(0, dy, 0.5)
                            time.sleep(0.2)
                elif op == "take":
                    self.take(arg)
                    print("take", arg["name"], flush=True)
                elif op == "beat":
                    self.beat(arg, mark)
                    print("beat", arg["name"], flush=True)
            self.watch.check()
        finally:
            self.release_all()
            C.release_held()
            if marks:
                marks.close()
        if self.frozen:
            with open(os.path.join(self.out, "frozen.tsv"), "a", encoding="utf-8") as f:
                for name, hits in self.frozen:
                    f.write("%s\t%s\n" % (name, " ".join("%.1f-%.1f" % h for h in hits)))


class FrozenWatch(threading.Thread):
    """Grabs the game window at each probe pair's two moments (in memory, no encode) and compares them."""

    def __init__(self, C, pairs, t0):
        super().__init__(daemon=True)
        self.C, self.pairs, self.t0 = C, pairs, t0
        self.frozen = []

    def grab(self):
        from capture import find_window, client_rect, grab
        hwnd = find_window()
        if not hwnd:
            return None
        x, y, w, h = client_rect(hwnd)
        return grab(x, y, w, h, hwnd)

    def at(self, t):
        while time.perf_counter() < self.t0 + t:
            time.sleep(0.003)
        return self.grab()

    def run(self):
        for a, b in self.pairs:
            first, second = self.at(a), self.at(b)
            if same_picture(first, second):
                self.frozen.append((a, b))


def main(a):
    if len(a) < 3 or a[0] not in ("live", "stage"):
        sys.exit(__doc__)
    kind, plan, out = a[0], a[1], a[2]
    key = clihelp.value(a, "--key")   # console.py's console_key()
    try:
        steps = parse_plan(open(plan, encoding="utf-8-sig").read(), kind)
    except (OSError, ValueError) as e:
        print(f"takes: {plan}: {e}")
        return 2
    os.makedirs(out, exist_ok=True)
    import console as C
    watch_file = clihelp.value(a, "--watch")
    watch = C.MapWatch.read(watch_file) if watch_file and os.path.exists(watch_file) else C.MapWatch()
    d = Driver(out, key, watch)
    try:
        d.run(steps, kind)
    except C.MapChanged as e:
        C.release_stuck()
        print(f"takes: {e}")
        return C.MAP_EXIT
    finally:
        if watch_file:
            watch.write(watch_file)
    print(("STAGE_DONE " if kind == "stage" else "TAKES_DONE ") + out)
    return 8 if d.frozen else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
