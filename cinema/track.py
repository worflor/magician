"""Actor tracks: where every hero of a SourceTV take is at every tick, so a shot can follow an actor by name.

    python -I track.py extract <take.dem>          # Boon (its venv) -> work\\cinema\\tracks\\<take>.json
    python -I track.py list <take.dem>             # the actors in a take and the ticks they are seen at
    python -I track.py at <take.dem> <actor> <tick>  # position and heading of an actor at a tick
    python -I track.py ready                       # the Python that reads takes, or how to get one (exit 2)

The parser is Boon (`boon-deadlock`, MIT; Rust core, Python bindings) in its own venv, run as a subprocess, so the
kit itself stays stdlib-only. Boon's `player_ticks` gives the pawn origin (the feet) and the camera angles of every
hero pawn, players and bots alike, at every recorded tick; its tick numbers are the demo's own (`demo_gototick`).
SourceTV records a frame every 64 / tv_snapshotrate ticks (3 at the default rate; `session.py` launches with 64).

A run of the game's own server (`magician headless run` with a `@take` line in its script) is a take too: give its folder,
or the ticks.jsonl in it. It needs no Boon, its `@mark`s are its beats, and it holds every hero's bones besides, so a
camera sees them in the pose they were in.

Actors are named `<Hero>` (the first pawn of that hero in the take) or `<Hero>#<n>` (n from 0, by first appearance):
`Lash`, `Sinclair`, `Lash#1`. Hero names are Boon's display names (Sinclair is `hero_magician`).
"""
import bisect
import importlib.util
import json
import math
import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ingame"))
import gamepaths  # noqa: E402  (locations as magician.exe resolves them)

HERE = os.path.dirname(os.path.abspath(__file__))


def boon_python():
    """The Python that has Boon (pip install boon-deadlock): CINEMA_VENV_PY, else the venv the config's cinema_venv names,
    on either system, else the one running this when it has Boon itself."""
    if os.environ.get("CINEMA_VENV_PY"):
        return os.environ["CINEMA_VENV_PY"]
    venv = gamepaths.config("cinema_venv")
    if not venv and importlib.util.find_spec("boon"):
        return sys.executable
    return os.path.join(venv or "cinema-venv", *(("Scripts", "python.exe") if os.name == "nt" else ("bin", "python")))


VENV_PY = boon_python()
WORK = os.environ.get("CINEMA_WORK") or gamepaths.work("cinema")
REPLAYS = os.path.join(gamepaths.try_game(), "citadel", "replays")
TICK_RATE = 64

# Hero ids Boon reports, by the internal names the console uses (citadel_create_unit hero_<name>)
INTERNAL = {"Sinclair": "hero_magician", "Lash": "hero_lash"}

EXTRACT = r'''
import json, sys
from boon import Demo, hero_names
d = Demo(sys.argv[1], preload=False)
df = d.snapshots("player_ticks", every=1)
names = hero_names()
cols = ["tick", "hero_id", "steam_id", "x", "y", "z", "pitch", "yaw", "health", "is_alive"]
rows = df.select(cols).sort("tick").iter_rows()
out = {"take": sys.argv[1], "build": d.build, "map": d.map_name, "total_ticks": d.total_ticks,
       "tick_rate": d.tick_rate, "pawns": {}}
teams = {}
try:
    for hid, sid, tm in d.players.select(["hero_id", "steam_id", "team_num"]).iter_rows():
        if tm is not None:
            teams[f"{hid}:{sid}"] = int(tm)
except Exception:
    pass
for tick, hid, sid, x, y, z, p, yw, hp, alive in rows:
    # one pawn per (hero, steam id); bots of one hero share a null id, so split them by position continuity later
    key = f"{hid}:{sid}"
    pw = out["pawns"].setdefault(key, {"hero": names.get(hid, str(hid)), "hero_id": hid, "steam_id": sid, "team": teams.get(key), "samples": []})
    pw["samples"].append([tick, round(x, 3), round(y, 3), round(z, 3), round(p, 2), round(yw, 2), hp, bool(alive)])
# ability casts with their ticks (what a shot can be anchored to: tick = "cast down_strike")
out["abilities"] = [[t, names.get(h, str(h)), a] for t, h, a in d.abilities.select(["tick", "hero_id", "ability"]).sort("tick").iter_rows()]
json.dump(out, open(sys.argv[2], "w"))
print(len(out["pawns"]), "pawns")
'''


class TrackError(RuntimeError):
    pass


GET_BOON = ("Make it a venv: `python -m venv <folder>`, then `<folder>{0}pip install boon-deadlock`, then the line "
            "`cinema_venv = <folder>` in Magician's config file (`magician paths` says where that is)"
            ).format("\\Scripts\\" if os.name == "nt" else "/bin/")


def ready():
    """The Python that reads takes, once it has said that it has Boon."""
    if not os.path.exists(VENV_PY):
        raise TrackError(f"no Python at {VENV_PY}. {GET_BOON}")
    r = subprocess.run([VENV_PY, "-I", "-c", "import boon"], capture_output=True, text=True)
    if r.returncode:
        raise TrackError(f"{VENV_PY} hasn't got Boon. {GET_BOON}")
    return VENV_PY


def take_path(take):
    if os.path.isabs(take) and os.path.exists(take):
        return take
    for cand in (os.path.join(REPLAYS, take), os.path.join(REPLAYS, os.path.basename(take)), take):
        if os.path.exists(cand):
            return os.path.abspath(cand)
    raise TrackError(f"take {take!r}: not found (looked in {REPLAYS})")


def cache_path(take):
    return os.path.join(WORK, "tracks", os.path.splitext(os.path.basename(take))[0] + ".json")


def extract(take, force=False):
    take = take_path(take)
    out = cache_path(take)
    if os.path.exists(out) and not force and os.path.getmtime(out) >= os.path.getmtime(take):
        with open(out, encoding="utf-8") as f:
            cached = f.read()
        with open(take, "rb") as f:
            real_dem = f.read(7) == b"PBDEMS2"
        if '"abilities"' in cached and ('"team"' in cached or not real_dem):   # caches from before abilities or teams were kept are read again
            return out
    if not os.path.exists(VENV_PY):
        raise TrackError(f"reading a recording needs Boon, a small Python package, and there is no Python at {VENV_PY}. {GET_BOON}")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    env = dict(os.environ, PYTHONIOENCODING="utf-8")
    r = subprocess.run([VENV_PY, "-I", "-c", EXTRACT, take, out], capture_output=True, text=True, env=env)
    if r.returncode != 0:
        raise TrackError(f"Boon could not read {take}:\n{r.stderr[-1500:]}")
    return out


def _split_bots(pawn):
    """Bots of one hero share a steam id (null): split the sample stream into pawns by position continuity
    (several samples at the same tick are different units)."""
    by_tick = {}
    for s in pawn["samples"]:
        by_tick.setdefault(s[0], []).append(s)
    tracks = []   # each: list of samples
    for tick in sorted(by_tick):
        free = list(by_tick[tick])
        for tr in tracks:
            last = tr[-1]
            if not free or last[0] == tick:
                continue
            j = min(range(len(free)), key=lambda i: math.dist(free[i][1:4], last[1:4]))
            if math.dist(free[j][1:4], last[1:4]) < 64 * max(1, tick - last[0]) + 400:   # a teleport is a new life, still the unit
                tr.append(free.pop(j))
        tracks.extend([s] for s in free)
    return tracks


class Tracks:
    """Every actor of a take: name -> Track."""

    def __init__(self, take):
        self.take = take_path(take)
        with open(extract(self.take), encoding="utf-8") as fh:
            data = json.load(fh)
        self.total_ticks = data["total_ticks"]
        self.map = data.get("map")
        self.abilities = [tuple(a) for a in data.get("abilities", [])]   # (tick, hero, ability)
        streams = []
        for pawn in data["pawns"].values():
            for samples in (_split_bots(pawn) if pawn["steam_id"] is None else [pawn["samples"]]):
                streams.append((samples[0][0], pawn["hero"], pawn.get("team"), samples))
        streams.sort(key=lambda s: s[0])
        self.actors, self.teams = {}, {}
        count = {}
        for first, hero, team, samples in streams:
            n = count.get(hero, 0)
            count[hero] = n + 1
            t = Track(f"{hero}#{n}", hero, samples)
            self.actors[t.name] = t
            if n == 0:
                self.actors[hero] = t
            if team is not None:
                self.teams[t.name] = team

    def get(self, name):
        if name in self.actors:
            return self.actors[name]
        low = {k.lower(): v for k, v in self.actors.items()}
        if name.lower() in low:
            return low[name.lower()]
        raise TrackError(f"actor {name!r} is not in {os.path.basename(self.take)}; it has: "
                         + ", ".join(sorted(k for k in self.actors if "#" in k)))

    def names(self):
        return sorted(k for k in self.actors if "#" in k)


def tracks_of(take):
    """The actors of a take, a SourceTV recording's or a server run's."""
    path = take_path(take)
    return ServerTracks(path) if os.path.isdir(path) or path.endswith(".jsonl") else Tracks(path)


class ServerTracks:
    """A headless run that wrote down its heroes (`@take`). Same face as Tracks (names, get, actors, abilities, total_ticks,
    map), and more: `beats` (its marks), `models`, and `bones`."""

    NODE = "m_CBodyComponent.m_skeletonInstance."
    TICKS = "ticks.jsonl"

    def __init__(self, take, display=None):
        """`display`: the game's name for a hero (`hero_lash` -> `Lash`); `magician heroes` when it isn't given."""
        self.take = take_path(take)
        path = os.path.join(self.take, self.TICKS) if os.path.isdir(self.take) else self.take
        self.map, self.abilities, self.actors, self.models, self.teams = None, [], {}, {}, {}
        now, names, samples, bones, marks, raw_teams, last = {}, {}, {}, {}, [], {}, 0
        try:
            with open(path, encoding="utf-8") as f:
                for line in f:
                    if not line.endswith("\n"):
                        break       # a run that was ended in the middle of a line
                    j = json.loads(line)
                    last = tick = j["tick"]
                    self.map = j.get("map", self.map)
                    if "mark" in j:
                        marks.append((tick, j["mark"]))
                    for i, e in j.get("new", {}).items():
                        now.setdefault(i, {})
                        names[i] = e.get("name") or names.get(i, "")
                    for i in map(str, j.get("gone", [])):
                        now.pop(i, None)
                    for i, s in j.get("set", {}).items():
                        now.setdefault(i, {}).update(s)
                        if s.get("bones"):
                            bones.setdefault(i, []).append((tick, s["bones"]))
                        if s.get("m_iTeamNum") is not None:
                            raw_teams[i] = int(s["m_iTeamNum"])
                    if "time" in j:
                        for i, s in now.items():
                            at, ang = s.get(self.NODE + "m_vecAbsOrigin"), s.get(self.NODE + "m_angAbsRotation") or [0, 0, 0]
                            if at:
                                samples.setdefault(i, []).append([tick, *at, ang[0], ang[1], 1, s.get("m_lifeState", 0) == 0])
                            if s.get(self.NODE + "m_modelState.m_ModelName"):
                                self.models[i] = s[self.NODE + "m_modelState.m_ModelName"]
        except (OSError, ValueError, KeyError, TypeError) as e:
            raise TrackError(f"{path}: not the record of a server run ({e})") from None
        if not samples:
            raise TrackError(f"{path}: nobody's place was written down in it: put `@take` in the script, once the heroes are there")
        self.total_ticks = last
        ends = [t for t, _ in marks[1:]] + [last]
        # a shot line has no spaces in it, so a mark of several words is a beat with underscores
        self.beats = {"_".join(name.split()): (t / TICK_RATE, max(1, end - t) / TICK_RATE) for (t, name), end in zip(marks, ends)}
        display = heroes() if display is None else display
        count, self._bones = {}, {}
        for i in sorted(samples, key=lambda i: (samples[i][0][0], int(i))):
            hero = display.get(names.get(i, ""), names.get(i) or "hero")
            n = count.get(hero, 0)
            count[hero] = n + 1
            t = Track(f"{hero}#{n}", hero, samples[i])
            self.actors[t.name] = t
            if n == 0:
                self.actors[hero] = t
            self.models[t.name] = self.models.pop(i, None)
            self._bones[t.name] = bones.get(i, [])
            if i in raw_teams:
                self.teams[t.name] = raw_teams[i]

    get, names = Tracks.get, Tracks.names

    def bones(self, name, tick):
        """How every bone of an actor is held against its parent, eight numbers each, from the record nearest a tick. None where none
        was written down."""
        t = self.get(name)
        all_ = self._bones[t.name]
        if not all_:
            return None
        k = bisect.bisect_right(all_, tick, key=lambda b: b[0])
        # one that isn't written again is unchanged, so the one before holds unless the next is nearer than half a step
        k = k if k < len(all_) and (k == 0 or all_[k][0] - tick < 2) else k - 1
        return all_[k][1]


def heroes():
    """{hero_lash: Lash, ...}: the game's names, from `magician heroes`."""
    r = subprocess.run([gamepaths.magician(), "heroes", "--json"], capture_output=True, text=True, encoding="utf-8")
    try:
        return {h["key"]: h["name"] for h in json.loads(r.stdout)["heroes"]}
    except (ValueError, KeyError, TypeError):
        raise TrackError(f"`magician heroes` could not name the heroes: {r.stderr.strip()[-300:]}") from None


class PlannedTracks:
    """A take that has not been shot: the scene's `[blocking]` table, the actors' planned paths, standing in for
    a SourceTV take so a scene can be checked and seen as an animatic before anything is staged. Same face as
    Tracks (names, get, actors, abilities, total_ticks, map).

        [blocking]
        map = "dl_midtown"
        length = 40.0                           # seconds of planned take (tick = 64 * seconds)
        casts = [[30.5, "maid", "ultimate"]]    # (seconds, actor, ability): for tick = "cast maid ultimate"
        [blocking.actors.maid]
        hero = "Lash"
        keys = [{ t = 0.0, pos = [x, y, z], yaw = 90 }, { t = 2.0, pos = [...] }]   # yaw held when omitted

    Between keys the feet follow a Catmull-Rom spline (positions) and the yaw turns the short way. Two keys at
    the same t are a teleport (an actor re-placed between takes)."""

    def __init__(self, blocking, label="blocking"):
        if not isinstance(blocking, dict) or not isinstance(blocking.get("actors"), dict) or not blocking["actors"]:
            raise TrackError("[blocking] needs [blocking.actors.<name>] tables with keys = [{t, pos, yaw}]")
        self.take = label
        self.map = blocking.get("map", "planned")
        length = float(blocking.get("length", 0))
        self.actors, self.teams = {}, {}
        last = 0.0
        for name, a in blocking["actors"].items():
            keys = a.get("keys") if isinstance(a, dict) else None
            if not isinstance(keys, list) or not keys:
                raise TrackError(f"[blocking.actors.{name}] needs keys = [{{t = 0, pos = [x, y, z]}}, ...]")
            ts, ps, ys = [], [], []
            yaw = float(keys[0].get("yaw", 0.0))
            for k in keys:
                if "t" not in k or not (isinstance(k.get("pos"), list) and len(k["pos"]) == 3):
                    raise TrackError(f"[blocking.actors.{name}] key {k!r}: t (seconds) and pos [x, y, z]")
                if ts and float(k["t"]) < ts[-1]:
                    raise TrackError(f"[blocking.actors.{name}]: key times must not go back ({k['t']} after {ts[-1]})")
                yaw = float(k.get("yaw", yaw))
                ts.append(float(k["t"]))
                ps.append([float(v) for v in k["pos"]])
                ys.append(yaw)
            last = max(last, ts[-1])
            self.actors[str(name)] = Track(str(name), str(a.get("hero", name)), _plan_samples(ts, ps, ys, length))
            if a.get("team") is not None:
                self.teams[str(name)] = a["team"]
        self.total_ticks = int(round(max(length, last) * TICK_RATE))
        self.abilities = []
        for c in blocking.get("casts", []):
            if not (isinstance(c, list) and len(c) == 3 and str(c[1]) in self.actors):
                raise TrackError(f"[blocking] casts entry {c!r}: [seconds, actor, ability] with an actor of [blocking.actors]")
            self.abilities.append((int(round(float(c[0]) * TICK_RATE)), self.actors[str(c[1])].hero, str(c[2])))
        self.abilities.sort()

    def get(self, name):
        if name in self.actors:
            return self.actors[name]
        raise TrackError(f"actor {name!r} is not in the blocking; it has: {', '.join(sorted(self.actors))}")

    def names(self):
        return sorted(self.actors)


def _plan_samples(ts, ps, ys, length):
    """One sample a tick from planned keys: [tick, x, y, z, pitch, yaw, hp, alive], held before the first key and
    after the last up to `length` seconds."""
    def cat(p0, p1, p2, p3, s):
        s2, s3 = s * s, s * s * s
        return [0.5 * (2 * b + (-a + c) * s + (2 * a - 5 * b + 4 * c - d) * s2 + (-a + 3 * b - 3 * c + d) * s3)
                for a, b, c, d in zip(p0, p1, p2, p3)]

    end = int(round(max(length, ts[-1]) * TICK_RATE))
    out = []
    for tick in range(0, end + 1):
        t = tick / TICK_RATE
        if t <= ts[0] or len(ts) == 1:
            p, y = ps[0], ys[0]
        elif t >= ts[-1]:
            p, y = ps[-1], ys[-1]
        else:
            i = max(k for k in range(len(ts) - 1) if ts[k] <= t)
            while i + 1 < len(ts) and ts[i + 1] == ts[i]:
                i += 1
            span = ts[i + 1] - ts[i]
            s = (t - ts[i]) / span if span > 0 else 1.0
            p0 = ps[i - 1] if i > 0 and ts[i - 1] < ts[i] else ps[i]
            p3 = ps[i + 2] if i + 2 < len(ps) and ts[i + 2] > ts[i + 1] else ps[i + 1]
            p = cat(p0, ps[i], ps[i + 1], p3, s)
            y = ys[i] + ((ys[i + 1] - ys[i] + 180) % 360 - 180) * s
        out.append([tick, round(p[0], 3), round(p[1], 3), round(p[2], 3), 0.0, round(y % 360, 2), 100, True])
    return out


class Track:
    def __init__(self, name, hero, samples):
        self.name, self.hero = name, hero
        self.ticks = [s[0] for s in samples]
        self.pos = [s[1:4] for s in samples]
        self.pitch = [s[4] for s in samples]
        self.yaw = [s[5] for s in samples]
        self.alive = [s[7] for s in samples]

    def span(self):
        return self.ticks[0], self.ticks[-1]

    def _index(self, tick):
        lo, hi = 0, len(self.ticks) - 1
        if tick <= self.ticks[0]:
            return 0, 0.0
        if tick >= self.ticks[-1]:
            return hi, 0.0
        while hi - lo > 1:
            mid = (lo + hi) // 2
            if self.ticks[mid] <= tick:
                lo = mid
            else:
                hi = mid
        return lo, (tick - self.ticks[lo]) / (self.ticks[lo + 1] - self.ticks[lo])

    def at(self, tick):
        """Feet position at a (fractional) tick: Catmull-Rom through the samples (a jump between samples of more
        than 300 units, a teleport or a respawn, is not smoothed across)."""
        i, s = self._index(tick)
        n = len(self.pos)
        p1 = self.pos[i]
        if s == 0.0 or i + 1 >= n:
            return list(p1)
        p2 = self.pos[i + 1]
        if math.dist(p1, p2) > 300:
            return list(p1 if s < 0.5 else p2)
        p0 = self.pos[i - 1] if i > 0 and math.dist(self.pos[i - 1], p1) < 300 else p1
        p3 = self.pos[i + 2] if i + 2 < n and math.dist(self.pos[i + 2], p2) < 300 else p2
        s2, s3 = s * s, s * s * s
        return [0.5 * (2 * b + (-a + c) * s + (2 * a - 5 * b + 4 * c - d) * s2 + (-a + 3 * b - 3 * c + d) * s3)
                for a, b, c, d in zip(p0, p1, p2, p3)]

    def smooth(self, tick, window):
        """The position averaged over +-window ticks (a steadier subject for a camera to follow)."""
        if window <= 0:
            return self.at(tick)
        k = 9
        pts = [self.at(tick + window * (2 * j / (k - 1) - 1)) for j in range(k)]
        w = [1 - abs(2 * j / (k - 1) - 1) + 0.25 for j in range(k)]
        tw = sum(w)
        return [sum(p[c] * ww for p, ww in zip(pts, w)) / tw for c in range(3)]

    def heading(self, tick, window=16, still_speed=40.0):
        """Direction of travel in degrees (yaw), from the velocity over +-window ticks; standing still (under
        still_speed units/s), the pawn's camera yaw."""
        window = window if window > 0 else 1   # the velocity needs some time either side to be measured over
        a, b = self.at(tick - window), self.at(tick + window)
        dx, dy = b[0] - a[0], b[1] - a[1]
        speed = math.hypot(dx, dy) / (2 * window / TICK_RATE)
        if speed < still_speed:
            i, _ = self._index(tick)
            return self.yaw[i] % 360
        return math.degrees(math.atan2(dy, dx)) % 360

    def speed(self, tick, window=8):
        window = window if window > 0 else 1
        a, b = self.at(tick - window), self.at(tick + window)
        return math.dist(a, b) / (2 * window / TICK_RATE)


def main(a):
    if a == ["ready"]:
        try:
            print(ready())
        except TrackError as e:
            print(e, file=sys.stderr)
            sys.exit(2)
        return
    if len(a) < 2:
        sys.exit(__doc__)
    if a[0] == "extract":
        print(extract(a[1], force="--force" in a))
    elif a[0] == "list":
        tr = tracks_of(a[1])
        print(f"{os.path.basename(tr.take)}: {tr.total_ticks} ticks ({tr.total_ticks / TICK_RATE:.0f} s), map {tr.map}")
        for n in tr.names():
            t = tr.actors[n]
            a0, a1 = t.span()
            print(f"  {n:<16} ticks {a0}-{a1}  first at ({t.pos[0][0]:.0f}, {t.pos[0][1]:.0f}, {t.pos[0][2]:.0f})"
                  f"  {len(t.ticks)} samples")
    elif a[0] == "at":
        t = tracks_of(a[1]).get(a[2])
        tick = float(a[3])
        p = t.at(tick)
        print(f"{t.name} at tick {tick:g}: ({p[0]:.1f}, {p[1]:.1f}, {p[2]:.1f}) heading {t.heading(tick):.0f} "
              f"speed {t.speed(tick):.0f} u/s")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
