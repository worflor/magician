"""Where a scenario's walk ends, worked out before the game opens.

    python -I walk.py <map> <scenario.txt|.plan|.stage>... [--hero hero_haze]

A scenario that walks into a teleporter carries on typing in another map (the hideout booth in new_player_basics did
this: the hero died and respawned over and over and the scenario came back ok). The hero's path is swept from the
scenario's own `setpos`, `setang`, `+forward` and friends and `@wait` times, against the map's teleport, launch pad
and kill volumes. Those are read from the map file, so a map update moves them with the game.

It is geometry and nothing else: no walls, no slopes, no acceleration, no abilities that move a hero. Speeds are upper
bounds, and every path is walked twice (at a plain run and at a sprint), so a hit is a reason to look, not a proof.
Where the start or the direction isn't known (no `setpos` yet, the mouse turned the view, a `@log` wait while walking)
it says nothing until the next `setpos` or `setang`.

A scenario that means to leave the map says `@newmap` (the hideout booth is then let be), and one that means to use a
launch pad or a kill volume says `@walkunchecked`.
"""
import functools
import math
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "tools"))
import clihelp  # noqa: E402
import gamepaths  # noqa: E402

# The game's model units are inches (crates/lint/src/mesh/census.rs); hero stats in heroes.vdata are in metres.
UNITS_PER_METRE = 39.37
# metres a second, from scripts/heroes.vdata_c (m_mapStartingStats): the run speed EMaxMoveSpeed and the sprint bonus
# ESprintSpeed on top of it. These are used only when the game's own file can't be read: the fastest run of any hero
# and the fastest run with sprint (build 6965, hero_familiar 7.2 + 4.0).
FASTEST_RUN, FASTEST_SPRINT, DASH_METRES = 8.2, 11.2, 10.0
HERO_RADIUS = 28.0      # m_flCollisionRadius in heroes.vdata
HERO_HEIGHT = 80.0      # m_agentHeight in nav_hulls.vdata
FALL = 1000.0           # a hero set down in the air drops: volumes this far below the setpos still count
# seconds a typed line costs while the hero walks: the console opens and the line is typed, then the command takes
# hold, the console shuts and the script settles (console.py's own waits)
TYPE_IN, TYPE_OUT = 0.3, 0.7
SHOT_S, BURST_START_S, LEFT_WALKING_S = 1.0, 0.5, 10.0

# (forward, left) for the typed commands and for the keys held by @down, @hold, @key and plans
COMMANDS = {"forward": (1, 0), "back": (-1, 0), "moveleft": (0, 1), "moveright": (0, -1)}
KEYS = {"w": (1, 0), "s": (-1, 0), "a": (0, 1), "d": (0, -1)}
# commands after which the hero is somewhere this can't follow
LOSE_PLACE = ("map", "changelevel", "disconnect", "playdemo", "selecthero", "kill", "respawn", "noclip", "restart")


class Volume:
    def __init__(self, kind, name, origin, yaw, lo, hi):
        self.kind, self.name, self.origin, self.yaw, self.lo, self.hi = kind, name, origin, yaw, lo, hi

    def local(self, p):
        a = math.radians(-self.yaw)
        dx, dy = p[0] - self.origin[0], p[1] - self.origin[1]
        return dx * math.cos(a) - dy * math.sin(a), dx * math.sin(a) + dy * math.cos(a)

    def box(self):
        """(lowest, highest) corner in world units, of the upright box round the volume as turned."""
        a = math.radians(self.yaw)
        pts = [(self.origin[0] + x * math.cos(a) - y * math.sin(a), self.origin[1] + x * math.sin(a) + y * math.cos(a))
               for x in (self.lo[0], self.hi[0]) for y in (self.lo[1], self.hi[1])]
        return ((min(p[0] for p in pts), min(p[1] for p in pts), self.origin[2] + self.lo[2]),
                (max(p[0] for p in pts), max(p[1] for p in pts), self.origin[2] + self.hi[2]))

    def distance(self, p):
        """Flat distance from `p` to the volume."""
        q = self.local(p)
        return math.hypot(*(max(self.lo[i] - q[i], 0.0, q[i] - self.hi[i]) for i in (0, 1)))

    def enters(self, p, q, z):
        """The part of the way from `p` to `q` (0 to 1) at which a hero of this width, set down at height `z`, first
        touches the volume; None when it never does."""
        if self.origin[2] + self.lo[2] > z + HERO_HEIGHT or self.origin[2] + self.hi[2] < z - FALL:
            return None
        a, b = self.local(p), self.local(q)
        first, last = 0.0, 1.0
        for i in (0, 1):
            lo, hi, d = self.lo[i] - HERO_RADIUS, self.hi[i] + HERO_RADIUS, b[i] - a[i]
            if abs(d) < 1e-9:
                if not lo < a[i] < hi:
                    return None
                continue
            t0, t1 = sorted(((lo - a[i]) / d, (hi - a[i]) / d))
            first, last = max(first, t0), min(last, t1)
            if first >= last:
                return None
        return first


# ---- the map ---------------------------------------------------------------------------------------------------------

def dump(vpk, path, block=None):
    """`magician dump` of a file in a vpk, parsed."""
    from scene_lump import parse_text
    cmd = [gamepaths.magician(), "dump", vpk, path] + (["--block", block] if block else [])
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if r.returncode != 0:
        raise OSError(f"magician dump {path}: {(r.stderr or r.stdout).strip()[-200:]}")
    return parse_text(r.stdout)


def kind_of(values, connections):
    """What a trigger does to a hero, in words; None for a volume that leaves the hero where they are."""
    name = values.get("classname", "")
    if name == "citadel_trigger_hideout_teleport":
        return "the hideout teleport booth"
    if name.startswith(("citadel_trigger_", "trigger_")) and "teleport" in name:
        return "a teleporter"
    if name == "trigger_catapult":
        return "a launch pad"
    if name.startswith("trigger_hurt"):
        return "a kill volume"
    if name.startswith("trigger_") and any(dict(c).get("m_inputName") == "TeleportEntity" for c in connections):
        return "an out-of-bounds volume"
    return None


def bounds_of(phys):
    """The corners of everything solid in a trigger model's PHYS block, or None."""
    lows, highs = [], []
    for part in dict(phys).get("m_parts", []):
        shape = dict(dict(part).get("m_rnShape", []))
        for key, inner in (("m_hulls", "m_Hull"), ("m_meshes", "m_Mesh")):
            for item in shape.get(key, []):
                body = dict(dict(item).get(inner, []))
                b = dict(body.get("m_Bounds", [])) or body
                if "m_vMinBounds" in b or "m_vMin" in b:
                    lows.append(b.get("m_vMinBounds", b.get("m_vMin")))
                    highs.append(b.get("m_vMaxBounds", b.get("m_vMax")))
    if not lows:
        return None
    return [min(v[i] for v in lows) for i in range(3)], [max(v[i] for v in highs) for i in range(3)]


def read_volumes(vpk, map_name):
    lump = dict(dump(vpk, f"maps/{map_name}/entities/default_ents.vents_c"))
    out = []
    for ent in lump.get("m_entityKeyValues", []):
        ent = dict(ent)
        values = dict(dict(ent.get("keyValues3Data", [])).get("values", []))
        kind = kind_of(values, ent.get("m_connections", []))
        model = values.get("model")
        if not kind or not model or values.get("StartDisabled") in (True, "true", 1):
            continue
        b = bounds_of(dump(vpk, model + "_c", "PHYS"))
        if not b:
            continue
        scales = values.get("scales") or [1.0, 1.0, 1.0]
        out.append(Volume(kind, values.get("classname"), values.get("origin"), (values.get("angles") or [0, 0, 0])[1],
                          [b[0][i] * scales[i] for i in range(3)], [b[1][i] * scales[i] for i in range(3)]))
    return out


@functools.lru_cache(maxsize=None)
def _volumes(vpk, map_name, stamp):
    return read_volumes(vpk, map_name)


def volumes(map_name):
    """The map's volumes, or [] when there is no such map file or it can't be read (said once)."""
    try:
        vpk = os.path.join(gamepaths.citadel(), "maps", map_name + ".vpk")
        return _volumes(vpk, map_name, os.path.getmtime(vpk))
    except (OSError, ValueError, LookupError, IndexError, AssertionError) as e:
        print(f"walk: {map_name} was not read, so no walk in it is checked ({e})", flush=True)
        return []


@functools.lru_cache(maxsize=None)
def _speeds(vpk, stamp):
    heroes = dict(dump(vpk, "scripts/heroes.vdata_c"))
    stats = {n: dict(dict(h).get("m_mapStartingStats", [])) for n, h in heroes.items() if n.startswith("hero_")}
    base = stats.get("hero_base", {})
    out = {}
    for name, s in stats.items():
        m = dict(base, **s)
        run = float(m["EMaxMoveSpeed"])
        out[name] = (run, run + float(m.get("ESprintSpeed", 0)), float(m.get("EGroundDashDistanceInMeters", DASH_METRES)))
    return out


def speeds(hero=None):
    """(run, sprint, dash) in map units (a second, a second, a go) for `hero`; the fastest of them all for a hero the
    game's file doesn't name."""
    try:
        vpk = os.path.join(gamepaths.citadel(), "pak01_dir.vpk")
        table = _speeds(vpk, os.path.getmtime(vpk))
        row = table.get(hero) or tuple(max(v[i] for v in table.values()) for i in range(3))
    except (OSError, ValueError, KeyError, LookupError, IndexError, AssertionError):
        row = (FASTEST_RUN, FASTEST_SPRINT, DASH_METRES)
    return tuple(v * UNITS_PER_METRE for v in row)


# ---- the walk --------------------------------------------------------------------------------------------------------

class Hit(Exception):
    pass


class Walker:
    """A hero followed through a script at one speed. `pos` and `yaw` are None while they aren't known."""

    def __init__(self, vols, speed, dash):
        self.vols, self.speed, self.dash = vols, speed, dash
        self.pos = self.yaw = self.set_at = None
        self.set_line, self.walked = 0, 0.0
        self.typed, self.held = set(), set()

    def heading(self):
        """The unit vector the movement keys give, or None (standing)."""
        parts = [COMMANDS[c] for c in self.typed] + [KEYS[k] for k in self.held if k in KEYS]
        f, l = sum(p[0] for p in parts), sum(p[1] for p in parts)
        n = math.hypot(f, l)
        if not n or self.yaw is None:
            return None
        a = math.radians(self.yaw)
        return ((f * math.cos(a) - l * math.sin(a)) / n, (f * math.sin(a) + l * math.cos(a)) / n)

    def walking(self):
        return bool(self.typed or self.held & set(KEYS))

    def place(self, pos, line):
        self.pos, self.set_at, self.set_line, self.walked = pos, pos, line, 0.0
        self.move((pos[0], pos[1]), 0.0)

    def move(self, to, seconds):
        p = (self.pos[0], self.pos[1])
        length = math.dist(p, to)
        found = []
        for v in self.vols:
            t = v.enters(p, to, self.pos[2])
            if t is not None:
                found.append((t, v))
        if found:
            t, v = min(found, key=lambda x: x[0])
            raise Hit(v, v.distance(self.set_at), self.walked + t * length, t * seconds, self.set_line)
        self.pos = (to[0], to[1], self.pos[2])
        self.walked += length

    def wait(self, seconds):
        if not self.walking():
            return
        if self.yaw is None:           # walking some way that isn't known
            self.pos = None
            return
        d = self.heading()
        if self.pos is not None and d:
            step = self.speed * seconds
            self.move((self.pos[0] + d[0] * step, self.pos[1] + d[1] * step), seconds)

    def dash_now(self):
        d = self.heading()
        if self.pos is not None and d:
            self.move((self.pos[0] + d[0] * self.dash, self.pos[1] + d[1] * self.dash), 0.0)

    def key(self, name, down, line):
        if name in KEYS:
            (self.held.add if down else self.held.discard)(name)
        elif name == "shift" and down:
            self.dash_now()

    def command(self, text, line):
        """One typed line: the time it takes to go in, what it does, and the time after."""
        self.wait(TYPE_IN)
        dash = False
        for cmd in text.split(";"):
            w = cmd.split()
            if not w:
                continue
            op = w[0]
            if op[:1] in "+-" and op[1:] in COMMANDS:
                (self.typed.add if op[0] == "+" else self.typed.discard)(op[1:])
            elif op == "+in_innate1":
                dash = True
            elif op == "setpos":
                try:
                    spot = tuple(float(x) for x in w[1:4])
                except ValueError:
                    spot = ()
                if len(spot) == 3:
                    self.place(spot, line)
                else:
                    self.pos = None
            elif op == "setang" and len(w) >= 3:
                try:
                    self.yaw = float(w[2])
                except ValueError:
                    self.yaw = None
            elif op in LOSE_PLACE:
                self.pos = None
        if dash:
            self.dash_now()
        self.wait(TYPE_OUT)


def _number(text, default=None):
    try:
        return float(text)
    except ValueError:
        return default


def script_steps(text):
    """A console.py scenario as (line number, line, action) steps; the action is run on a Walker."""
    for n, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if not line.startswith("@"):
            yield n, line, lambda w, t=line, n=n: w.command(t, n)
            continue
        p = line[1:].split()
        op, args = (p[0], p[1:]) if p else ("", [])
        if op == "wait" and args:
            yield n, line, lambda w, s=_number(args[0], 0.0): w.wait(s)
        elif op == "shot":
            yield n, line, lambda w: w.wait(SHOT_S)
        elif op == "burst" and len(args) >= 3:
            secs = (_number(args[1], 0.0) / (_number(args[2], 1.0) or 1.0)) + BURST_START_S
            yield n, line, lambda w, s=secs: w.wait(s)
        elif op in ("down", "up") and args:
            def go(w, keys=args[0].split("+"), down=op == "down", n=n):
                for k in keys:
                    w.key(k, down, n)
            yield n, line, go
        elif op == "hold" and len(args) >= 4:
            def go(w, keys=args[0].split("+"), secs=_number(args[2], 0.0) / (_number(args[3], 1.0) or 1.0), n=n):
                for k in keys:
                    w.key(k, True, n)
                w.wait(secs + BURST_START_S)
                for k in keys:
                    w.key(k, False, n)
            yield n, line, go
        elif op == "key" and args:
            def go(w, k=args[0], secs=_number(args[1], 0.05) if len(args) > 1 else 0.05, n=n):
                w.key(k, True, n)
                w.wait(secs)
                w.key(k, False, n)
            yield n, line, go
        elif op == "mouse" and len(args) >= 2:
            def go(w, dx=_number(args[0], 0.0), secs=_number(args[2], 0.0) if len(args) > 2 else 0.0):
                if dx:
                    w.yaw = None      # the view turned by an amount that depends on the player's sensitivity
                w.wait(secs)
            yield n, line, go
        elif op == "log":
            def go(w):
                if w.walking():
                    w.pos = None      # how long this waits is up to the game
            yield n, line, go
        elif op in ("orbit", "newmap"):
            def go(w):
                w.pos = None
            yield n, line, go


def plan_steps(text, kind):
    """A .plan or .stage as the same steps."""
    import takes
    lines = [(n, r.strip()) for n, r in enumerate(text.splitlines(), 1) if r.strip() and not r.strip().startswith("#")]
    home = [None]
    for (n, line), (op, arg) in zip(lines, takes.parse_plan(text, kind)):
        def go(w, op=op, arg=arg, n=n):
            if op == "cmd":
                w.command(arg, n)
            elif op == "wait":
                w.wait(arg)
            elif op == "shot":
                w.wait(SHOT_S)
            elif op in ("home", "cam"):
                if op == "home" and arg:
                    home[0] = arg
                x, y, z, pitch, yaw = home[0]
                w.command(f"setpos {x} {y} {z};setang {pitch} {yaw} 0", n)
                if op == "cam" and arg != "BACK":
                    w.yaw = None
            else:
                length = arg["frames"] / arg["fps"] if op == "take" else arg["secs"]
                now = 0.0
                for t, a in arg["events"]:
                    w.wait(max(0.0, min(t, length) - now))
                    now = max(now, t)
                    if a[0] in "+-":
                        w.key(a[1:], a[0] == "+", n)
                    elif a[0] == "m" and "," in a:
                        if _number(a[1:].split(",")[0], 1.0):
                            w.yaw = None
                    else:
                        w.key(a, True, n)
                        w.key(a, False, n)
                w.wait(max(0.0, length - now))
                for k in list(w.held):
                    w.key(k, False, n)
        yield n, line, go


def steps_of(path, text):
    ext = os.path.splitext(path)[1].lower()
    if ext in (".plan", ".stage"):
        return list(plan_steps(text, "live" if ext == ".plan" else "stage"))
    return list(script_steps(text))


def first_hit(steps, vols, speed, dash):
    """(line number, line, seconds into that step that still miss, the Hit's details) for the first volume touched."""
    w = Walker(vols, speed, dash)
    last = (0, "")
    try:
        for n, line, act in steps:
            last = (n, line)
            act(w)
        if w.typed:                    # left walking when the script ends: nothing types the release
            last = (last[0], last[1] + " (the script ends with a move still on)")
            w.wait(LEFT_WALKING_S)
    except Hit as h:
        return last[0], last[1], h.args
    return None


def travels(path, text, hero=None):
    """Where a plan's keys take the hero, at a sprint: for each time they are set down and then move, the places they go
    through as [ahead, left, up] of where they were set down and the way they faced. A path whose direction isn't known
    is left out from there on."""
    _, sprint, dash = speeds(hero)
    out = []

    class Traveller(Walker):
        def place(self, pos, line):
            self.start, self.faced = pos, None
            out.append([])
            super().place(pos, line)

        def move(self, to, seconds):
            super().move(to, seconds)
            if seconds == 0.0 and to == (self.start[0], self.start[1]):
                return      # set down: the way they face is typed after it
            if self.faced is None:
                self.faced = self.yaw or 0.0
            dx, dy, a = to[0] - self.start[0], to[1] - self.start[1], math.radians(self.faced)
            out[-1].append([dx * math.cos(a) + dy * math.sin(a), dy * math.cos(a) - dx * math.sin(a), 0.0])

    w = Traveller([], sprint, dash)
    for _, _, act in steps_of(path, text):
        act(w)
    return [[[round(v, 1) + 0.0 for v in p] for p in path] for path in out if any(math.hypot(p[0], p[1]) > 1 for p in path)]


def problem(path, map_name, hero=None):
    """Why this scenario must not run, or None. A plan that doesn't parse is left to takes.py to refuse."""
    try:
        with open(path, encoding="utf-8-sig") as f:
            text = f.read()
        steps = steps_of(path, text)
    except (OSError, ValueError, TypeError, ZeroDivisionError):
        return None
    words = [line.split() for line in (x.strip() for x in text.splitlines()) if line.startswith("@")]
    ops = {w[0] for w in words}
    if "@walkunchecked" in ops:
        return None
    # a plain walk through a plan is only worth reading the map for when something in it moves
    if not any(k in text for k in ("setpos", "home ")):
        return None
    vols = volumes(map_name)
    if "@newmap" in ops:
        vols = [v for v in vols if v.name != "citadel_trigger_hideout_teleport"]
    if not vols:
        return None
    run, sprint, dash = speeds(hero)
    for speed in (sprint, run):
        hit = first_hit(steps, vols, speed, dash)
        if hit:
            return describe(path, map_name, speed, *hit)
    return None


def describe(path, map_name, speed, number, line, details):
    volume, away, walked, seconds, set_line = details
    lo, hi = volume.box()
    where = f"{os.path.basename(path)} line {number} (`{line}`)"
    what = (f"{volume.kind} ({volume.name} in {map_name}, x {lo[0]:.0f} to {hi[0]:.0f}, y {lo[1]:.0f} to {hi[1]:.0f})")
    if walked < 1.0:
        return f"{where} puts the hero in {what}: setpos somewhere outside it"
    safe = seconds - 0.1
    fix = (f"cut this wait to {math.floor(safe * 10) / 10:.1f} s or less, or `setpos` back before walking on"
           if line.startswith("@wait") and safe >= 0.1 else
           "`setpos` farther from it before this move, or `setpos` where the walk was meant to end")
    return (f"{where} walks the hero into {what}: it is {away:.0f} units from the setpos on line {set_line} and the walk "
            f"reaches it after {walked:.0f} units at up to {speed:.0f} units a second; {fix}")


def problems(paths, map_name, hero=None):
    """A reason for each of `paths` that walks into something in `map_name`."""
    if not map_name:
        return []
    return [p for p in (problem(path, map_name, hero) for path in paths) if p]


def main(a):
    hero = None
    if "--hero" in a:
        i = a.index("--hero")
        hero = clihelp.value(a, "--hero")
        del a[i:i + 2]
    if len(a) < 2:
        print(__doc__)
        return 2
    found = problems(a[1:], a[0], hero)
    for p in found:
        print(p)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
