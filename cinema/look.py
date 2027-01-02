"""What a take's cameras will see before anything is filmed, where to stand instead, and what a film showed after.

    magician camera check <shots.txt | scene.toml> --take <take.dem> [--marks marks.tsv] [--w0 auto|T] [--fix OUT.txt]
    magician camera find  "<what to see>" --take <take.dem> (--beat B [--at S] | --tick N) [--dur S] [--marks ...]
    magician camera cover "<what to see>" --take <take.dem> (--beat B [--at S] | --tick N) [--marks ...] [--count N]
    magician camera live  "<what to see>" --take <take.dem> (--beat B [--at S] | --tick N) [--dur S] [--marks ...]
                          [--mode universal|skill|tactical|drama|continuity]
    magician camera seen  <scene.toml> [<film folder>] [--mod DIR | --pak FILE]
    magician camera seen  <shots.txt> <film folder> --take <take.dem> [--marks ...] [--matte FOLDER] [--retakes N]
                          [--fix OUT.txt] [--pictures DIR]
    magician camera compare <shots.txt> <film folder> <other film folder> --take <take.dem> [--again <film folder>]
                          [--marks ...] [--pictures DIR]
    magician camera matte "<what to see>" --take <take.dem> --out <name_dir.vpk>
    magician camera views <views.json | scenario.txt>... --actor HERO --map NAME
    magician camera home  <plan.stage | plan.plan | X,Y,Z[,PITCH,YAW]> --actor HERO --map NAME [--within N] [--count N]
                          [--size WORD] [--fix OUT.stage]

    all of them: [--actor NAME] [--mod DIR|mod.toml]... [--pak FILE]... [--clip NAME[@S]] [--see "<what>"] [--size WORD|N]
               [--from front|left|back|right|any] [--name SHOT] [--count N] [--pictures DIR] [--json]

`check` works out every shot of the list (replay.py's, or a scene's) against the map's own geometry, the posed heroes
and where the take says they stood, and says which will not show what they are of, why, when, and what to film instead.
`find` takes what you want to see and gives the shot. `cover` gives the fewest still shots that show all of it between
them, each with how much has been shown by then: `cover changed` is everything a mod drew, from every side it can be
seen from. None of them starts the game.

A take is a SourceTV recording, or the folder of a run of the game's own server (`magician headless run`, with a `@take` line
in its script). A recording says where everyone stood, and one pose of the game's (or --clip's) stands in for how. A
server run says how too, bone by bone, so a cast is seen as it is cast. Its `@mark`s are its beats.

`seen` watches the film of each shot (<film folder>/<shot>.mkv, as `magician session film` leaves them) and holds it
against what was worked out: was it filmed from where it was meant to be, did something nobody accounts for fill the
picture, did the hero blink, is a material missing, did a region that must stay dark light up (`keep = "dark"` below).
For a film that isn't good it gives the retake, at most --retakes N of them (3), under a new name (<shot>_2): the first
film stays. --pictures saves the frame each flaw shows best in, with the place marked.

`compare` holds two films of the same shots of the same take against each other: with the mod and without it, or before
and after a change to it. A take plays back the same every time, so what differs is what was changed, or what the game
rolls anew each time: snow, and the sparks and smoke of an ability, which can cover a hero whole. --again names a
second film of what the first is of, and with it the two are told apart: where the game differs from itself, nothing is
said. --pictures puts the two side by side where they differ most. The exit code is 1 when a shot differs, 0 when they
are the same in all, 4 when a film couldn't be read well enough to say.

`matte` writes a copy of the mod's pak in which what you want to see is painted one flat colour and the rest of the
hero another. Film the same shots of the same take with it, and `seen --matte <that folder>` counts how much of the
target really showed, moment by moment, instead of taking the forecast's word. For films on this machine only.

`views` looks at the stills of a pass, which the player's own camera takes. Given a scenario it works them out before the
game is opened. Once one has run, it has kept where the camera and the hero were
for each (views.json in its folder), and this says which don't show what they are of, and what the whole pass leaves
out. `magician session` runs it by itself at the end of one. It needs no take, and it is advice: the exit code is 0.

`home` says how good a place to be filmed a hero stands in, and finds better ones near it: level ground, nothing in the
way of where the plan's keys take them, clear of teleporters and launch pads, and as many sides as can be from which a
camera sees all of them. They stay on the level they are on, at most --within N units away (800), and turn no more than
they have to. A spot in a corner has one side, whatever the camera does. Given a plan it reads the first `home` in it, and
--fix writes the plan with the best place put in. A plan that says `home near X Y Z PITCH YAW` has it done by the session
that plays it. The exit code is 1 when there is a much better place than the one typed.

What to see (`--see`, or `see=` on a shot line with commas for spaces): `all`, `upper`, `face`; `changed`, what the mod
drew otherwise than the game (with --mod or --pak); a word of a mesh's or
material's name (`hat|crown` for either); `bone hand_R 8`, what is within 8 units of a bone; `ahead 30 160`, the air in
front of the hero that shots and bolts fly through; or a region the mod names in its mod.toml:

    [regions]
    hat     = "hat|crown"
    mirror  = { see = "mirror_glass", keep = "dark" }      # nothing may light it up: `seen` watches

A shot line may also say how it wants to be found: `size=full|medium|close|N` (N: units from the top of the picture to
the bottom), `from=front|left|back|right|any`; and `clip=NAME[@S]`, the clip they are in by then (S seconds into it), when
that isn't their standing one: somebody lying down is framed lying down. A line that is found keeps its own beat, anchor and speed. A line that says
nothing of where the camera is (no `pos`, `bear`, `dist`, `height`, `look` or `off`) leaves it to `check`, which places it.

Exit codes: 0 every shot shows what it is of; 1 one doesn't; 2 usage; 4 compare could not read a film. The question
put to `magician sight`, and its answer, are in docs/reference/camera.md.
"""
import json
import math
import os
import re
import subprocess
import sys
from types import SimpleNamespace

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "ingame"))
import clihelp  # noqa: E402
import replay as R  # noqa: E402

# a side is a side: three-quarters round to it is the front, and the prettier picture, so it would win every time
FROM = {"any": (0, 180), "front": (0, 50), "left": (90, 30), "back": (180, 50), "right": (-90, 30)}
SIZES = {"full": 1.0, "medium": 0.7, "close": 0.45}
STEP = 0.2          # seconds between the moments of a shot that are looked at
LIVE_RATE = 16      # moments a second a live camera is given: it goes on from them 64 times a second itself
CAMERA = ("pos", "ang", "dist", "bear", "height", "look", "off")    # what on a shot line says where the camera is
HIDDEN = 0.5        # less of it than this in sight is a moment it is hidden (sight's plan::lines)
HIDDEN_FOR = 0.15   # hidden for more of a shot than this, it doesn't show it (the same)
TOGETHER = 3        # shots of one thing before a pass of them is spoken of as one
ONE_SIDE = 90       # degrees that hold every camera of a pass that shows one side
STEEP = 50          # degrees above or below that show a hero's hat or chin and little else
SIDES = {"in front": 0, "the left": 90, "behind": 180, "the right": -90}
SLIVER = 0.03       # a still shows a hero when this much of them is in the picture ...
SHUT = 0.5          # ... and no more than this of what is in it is behind something
LARGE = 0.1         # a part a still names may be cropped to less than half when it takes this much of the picture
RETAKES = 3         # how many a pass proposes when nobody says
TOLD = 0.002        # two films of a hero can be told apart where they take this much of the picture (115 cells of 320 by 180) ...
DIFFERS = 0.02      # ... and differ at a moment when this much of them does ...
LUCK = 0.3          # ... and this much of what two films of the same files differ by there: the third film's dice fall otherwise again
BESIDE = 0.002      # the picture round them differs when this much of it does, and more than between two films of the same files
CLOUDED = 0.5       # a hero can't be judged where the game's own dice draw this much of the picture on and close round them


class LookError(ValueError):
    """Something the caller has to put right (exit 2)."""


# ---- pure parts (test_look.py) -------------------------------------------------------------------------------------

def moments(dur, step=STEP):
    """The seconds of a shot that are looked at: its first and last, and evenly between them."""
    n = max(2, min(61, int(math.ceil(dur / step)) + 1))
    return [dur * i / (n - 1) for i in range(n)]


def regions(mod):
    """mod.toml's [regions] -> {name: {see, keep}}."""
    out = {}
    for name, v in (mod.get("regions") or {}).items():
        v = {"see": v} if isinstance(v, str) else v
        if not isinstance(v, dict) or not isinstance(v.get("see"), str) or v.get("keep", "dark") != "dark":
            raise LookError(f'[regions] {name}: a string, or {{ see = "...", keep = "dark" }}')
        out[name] = {"see": v["see"], "keep": v.get("keep")}
    return out


def target_of(words, named):
    """`see=` as written on a shot line (commas for spaces) or a flag -> what `magician sight` is asked."""
    words = words.replace(",", " ").strip()
    return named[words]["see"] if words in named else words


def wish(k):
    """How a shot wants to be found, from its own options."""
    out = {}
    if "from" in k:
        if k["from"] not in FROM:
            raise LookError(f"from={k['from']}: one of {', '.join(FROM)}")
        out["from"] = list(FROM[k["from"]])
    if "size" in k:
        if k["size"] in SIZES:
            out["scale"] = SIZES[k["size"]]
        else:
            try:
                out["tall"] = [float(k["size"])]
            except ValueError:
                raise LookError(f"size={k['size']}: one of {', '.join(SIZES)}, or how many units tall the picture is") from None
    return out


def turn(a):
    return (a + 180.0) % 360.0 - 180.0


def shot_line(name, k, flags, cam, feet, heading):
    """The shot line that puts replay.camera at `cam` (x, y, z, pitch, yaw), told by where the actor stood (`feet`,
    `heading` at the shot's anchor), so it holds for another take of the same performance."""
    x, y, z, pitch, yaw = cam
    dx, dy = x - feet[0], y - feet[1]
    d = math.hypot(dx, dy)
    bear = turn(math.degrees(math.atan2(dy, dx)) - heading)
    keep = {a: b for a, b in k.items() if a not in ("pos", "ang", "dist", "bear", "height", "look", "off", "tick", "beat")}
    first = [f"{a}={k[a]}" for a in ("beat", "tick") if a in k]
    at_feet = math.degrees(math.atan2(-dy, -dx))
    # look at the actor's height the pitch reaches there; what is left of the yaw is `off`
    look = z - feet[2] - d * math.tan(math.radians(pitch))
    put = [f"bear=h{round(bear, 1):+g}", f"dist={d:.0f}", f"height={z - feet[2]:.0f}", f"look={look:.0f}"]
    off = turn(yaw - at_feet)
    if abs(off) >= 0.05:
        put.append(f"off={off:.1f}")
    return " ".join([name, *first, *(f"{a}={b}" for a, b in keep.items()), *put, *sorted(flags)])


def move_scene(name, take, tick, dur, path):
    """A found move as a scene (scene.py): a key for every moment it was looked at, so what is filmed is what was judged."""
    name = re.sub(r"[^A-Za-z0-9_]", "_", name)     # all scene.py takes
    zoom = path[0]["cam"][5] if len(path[0]["cam"]) > 5 else 1.0
    lens = f"zoom = {zoom:g}\n" if zoom > 1.005 else ""
    lines = [f'[scene]\nname = "{name}"\ntake = {json.dumps(take)}\nfps = 32\n',
             f'[[shot]]\nname = "{name}"\ntick = {tick}\nlength = {dur:g}\n{lens}[shot.camera]\ntype = "keys"\nease = "linear"\nkeys = [']
    yaw = None
    for p in path:
        c = p["cam"]
        cut = bool(p.get("cut"))
        yaw = c[4] if yaw is None or cut else yaw + turn(c[4] - yaw)
        at_cut = ", cut = true" if cut else ""
        lines.append(f"  {{ t = {p['t']:g}, pos = [{c[0]:g}, {c[1]:g}, {c[2]:g}], ang = [{c[3]:g}, {yaw:g}]{at_cut} }},")
    return "\n".join(lines + ["]", ""])


def verdict(shot):
    """One shot's answer in words."""
    v = shot["typed"]
    return f"{shot['name']:<14} {shot['see']}: {v['seen']:.0%} of it shows, {v['worst']:.0%} at its worst" + ("" if v["wrong"] else ": good")


def instead(shot, best):
    """What the found place gives, in words."""
    s = f"{best['seen']:.0%} shows, {best['worst']:.0%} at its worst"
    if best.get("picked_over_typed", 0) >= 0.5:
        s += f"; as a view of the hero, {best['picked_over_typed'] * 100:.0f} people in 100 would pick it over yours"
    return s


def gains(v, best):
    """Whether a found place is worth going to instead of the one looked at (`v`)."""
    return len(best["wrong"]) < len(v["wrong"]) or best["seen"] >= v["seen"] + 0.1


def first_home(text):
    """(whether it asks to be moved, [x, y, z, pitch, yaw]) of the first spot a plan sets, or None."""
    for raw in text.splitlines():
        w = raw.split()
        if w[:1] == ["home"] and len(w) >= 6:
            return w[1] == "near", [float(v) for v in w[-5:]]
    return None


def moved_home(text, at, yaw):
    """A plan with its first spot moved to `at`, facing `yaw`: every `home` that named the same spot goes with it, turned as
    much, and keeps its own pitch. The old lines stay as comments."""
    _, old = first_home(text)
    out = []
    for raw in text.splitlines():
        w = raw.split()
        if w[:1] == ["home"] and len(w) >= 6 and [float(v) for v in w[-5:-2]] == old[:3]:
            its = float(w[-1])
            out += ["# was: " + raw.strip(), "home " + " ".join(f"{v:g}" for v in (*(round(a, 1) for a in at), float(w[-2]), round(turn(yaw + its - old[4]), 1)))]
        else:
            out.append(raw)
    return "\n".join(out) + "\n"


def standing(h):
    """What is known of a place for a hero, in words."""
    return (f"a camera sees all of them from {h['open']:.0%} of the places round it, {h['front']:.0%} of those in front; {h['room']:.0f} units of clear floor"
            + (f"; {h['along']:.0%} where the plan takes them" if h["along"] < 1 else "") + ("" if h["fits"] else "; they have no room to do what the plan does"))


# ---- the take and the question ---------------------------------------------------------------------------------------

class Take:
    def __init__(self, path, marks, w0, actor):
        import track
        self.path = path
        self.tr = track.tracks_of(path)
        # a server run wrote its own beats, on its own clock
        self.beats = dict(getattr(self.tr, "beats", {}))
        if marks:
            with open(marks, encoding="utf-8") as f:
                self.beats = R.read_marks(f.read())
        try:
            self.w0 = R.take_start(os.path.getmtime(path), self.tr.total_ticks, self.beats) if w0 == "auto" and marks else float(0 if w0 == "auto" else w0)
        except ValueError as e:
            raise LookError(str(e)) from None
        names = self.tr.names()
        if not names:
            raise LookError(f"{path} has no actors")
        self.names = names
        self.chosen, self.said = bool(actor), set()
        self.actor = self.named(actor) if actor else names[0]

    def named(self, name):
        """The numbered name of an actor (`Haze` is `Haze#0`)."""
        a = self.tr.get(name)
        return next((n for n in self.names if self.tr.get(n) is a), self.names[0])

    def somebody(self, first, last):
        """Who a shot is of when it doesn't say: --actor, else the first who is in the take from its start to its end."""
        if self.chosen or len(self.names) == 1:
            return self.actor
        who = next((n for n in self.names if self.place(n, first) and self.place(n, last)), self.actor)
        if who not in self.said:
            self.said.add(who)
            print(f"note: no --actor, so this is of {who}", file=sys.stderr)
        return who

    def there(self, name, tick):
        """Refused, saying who is there instead, when somebody isn't in the take at a tick."""
        if self.place(name, tick):
            return
        first, last = self.tr.get(name).span()
        others = ", ".join(n for n in self.names if self.place(n, tick)) or "nobody"
        raise LookError(f"{name} isn't in the take at tick {int(tick)} (it has them from {int(first)} to {int(last)}). There then: {others}")

    def place(self, name, tick):
        """[x, y, z, the way it looks, how far down] at a tick, or None before it is seen."""
        a = self.tr.get(name)
        first, last = a.span()
        if not first - 64 <= tick <= last + 64:
            return None
        x, y, z = a.at(tick)[:3]
        i, s = a._index(tick)
        yaw = a.yaw[i] + (turn(a.yaw[i + 1] - a.yaw[i]) * s if s else 0.0)
        return [round(x, 2), round(y, 2), round(z, 2), round(yaw % 360, 2), round(turn(a.pitch[i]), 2)]

    def pose(self, name, tick):
        """How somebody's bones are at a tick, where the take knows it (a server run's does) and they are there."""
        bones = getattr(self.tr, "bones", None)
        return bones(name, tick) if bones and self.place(name, tick) else None


def ask(take, shots, o):
    """Put shots ({name, see, actor, samples: [(t, tick, cam or None)], ...}) to `magician sight`. Shots of another actor
    or in another clip are another question: a question has one subject, in one pose. The answers come back in the shots' order."""
    import gamepaths
    answers = {}
    for who, posed in dict.fromkeys((s["actor"], s.get("clip") or o.get("clip")) for s in shots):
        cast = [who] + [n for n in take.names if n != who]
        mine = [s for s in shots if (s["actor"], s.get("clip") or o.get("clip")) == (who, posed)]
        if isinstance(take, Take):
            for tick in (tick for s in mine for _, tick, _ in s["samples"]):
                take.there(who, tick)
        clip, _, at = (posed or "").partition("@")
        models = getattr(take.tr, "models", {})
        teams = getattr(take.tr, "teams", {})
        # a clip somebody names is the pose they want
        held = {} if clip else {(n, tick): b for n in cast for s in mine for _, tick, _ in s["samples"] if (b := take.pose(n, tick))}
        q = {"schema": "magician.sight.question/1", "map": take.tr.map, "paks": o["paks"],
             "cast": [dict(name=n, hero=n.split("#")[0], **({"model": models[n]} if models.get(n) else {}), **({"team": teams[n]} if teams.get(n) is not None else {}), **({"clip": clip, "clip_at": float(at or 0)} if clip and n == who else {})) for n in cast],
             "shots": []}
        for s in mine:
            row = {k: v for k, v in s.items() if k not in ("samples", "actor", "clip")}
            row["samples"] = [dict({"t": round(t, 4), "at": [take.place(n, tick) for n in cast]},
                                   **({"bones": [held.get((n, tick)) for n in cast]} if held else {}),
                                   **({"player": dict(cam, who=cast.index(take.actor))} if isinstance(cam, dict) else {"cam": list(cam)} if cam else {}))
                              for t, tick, cam in s["samples"]]
            q["shots"].append(row)
        args = [gamepaths.magician(), "sight", "-"] + (["--pictures", o["pictures"]] if o.get("pictures") else [])
        args += ["--matte", o["matte_out"]] if o.get("matte_out") else []
        r = subprocess.run(args, input=json.dumps(q), capture_output=True, text=True, encoding="utf-8")
        if r.returncode:
            raise LookError(r.stderr.strip().replace("magician: ", "", 1) or f"magician sight failed ({r.returncode})")
        a = json.loads(r.stdout)
        for n in a["notes"]:
            print("note:", n, file=sys.stderr)
        for s, got in zip(mine, a["shots"]):
            answers[id(s)] = got
    return [answers[id(s)] for s in shots]


def listed(path, take, o, find):
    """The shots of a shots.txt, as `ask` wants them, each with what it was made from (`line`)."""
    with open(path, encoding="utf-8") as f:
        text = f.read()
    out = []
    for name, k, flags in R.read_shots(text):
        if o.get("name") and name != o["name"]:
            continue
        try:
            t0, tick, dur = R.shot_ticks(k, take.beats, take.w0)
        except KeyError as e:
            raise LookError(f"{name}: the marks have no beat {e}") from None
        if tick > take.tr.total_ticks:
            print(f"note: {name} starts past the take's end: left out", file=sys.stderr)
            continue
        placed = bool(o.get("place")) and not any(x in k for x in CAMERA)
        out.append(shot(name, k, flags, t0, tick, dur, take, o, find or placed, typed=not placed))
        if placed:
            out[-1]["ask"]["still"] = True      # a shot list has no moves
    if not out:
        raise LookError(f"{path} has no shots to look at")
    return out


def shot(name, k, flags, t0, tick, dur, take, o, find, typed):
    who = take.named(k["actor"]) if "actor" in k else take.somebody(tick, tick + dur * R.TICKS)
    cam = R.camera(k, take.tr, t0, tick, who) if typed else None
    hints = {**wish({**({"size": o["size"]} if o.get("size") else {}), **({"from": o["from"]} if o.get("from") else {}), **k})}
    words = k.get("see") or o.get("see") or "all"
    d = dict(name=name, see=target_of(words, o["regions"]), actor=who, find=find, count=whole(o, "count", 1, 1), **hints,
             samples=[(t, tick + t * R.TICKS, cam) for t in moments(dur)], **({"clip": k["clip"]} if "clip" in k else {}))
    return {"ask": d, "line": (name, k, flags), "t0": t0, "tick": tick, "dur": dur, "who": who, "said": words}


def is_scene(path):
    """A scene file (scene.py), where a shots.txt could stand."""
    return path.endswith((".toml", ".json"))


def shots_of(path, take, o, find=False):
    """The shots of a shots.txt or of a scene."""
    return (scened if is_scene(path) else listed)(path, take, o, find)


def subject(s, sh, take, o, first, last):
    """Who a scene's shot is of: the actor its camera goes by, else --actor or the first there for all of it."""
    import scene
    for name in [] if o.get("actor") else scene.Camera.actors_of(sh.cam):
        a = s.actor(name, sh)
        return next(n for n in take.names if take.tr.get(n) is a)
    return take.somebody(first, last)


def scened(path, take, o, find):
    """A scene's shots from this take, the layers among them: every camera is known frame by frame, moves and zooms included.
    A shot can say what it is of (`see = "hat"`), as a line of a shots.txt does."""
    import scene
    s = scene.load(path)
    out, other = [], {}
    here = os.path.abspath(take.path)
    ours = {k for k in s.takes if not s.planned(k) and os.path.abspath(s.take_path(k)) == here}
    s._tracks.update({k: take.tr for k in ours})
    for sh in s.all_shots():
        if o.get("name") and sh.name != o["name"] or sh.card is not None:
            continue
        if sh.take_key not in ours:
            other.setdefault(s.takes[sh.take_key], []).append(sh.name)
            continue
        frames = s.frames(sh)
        pick = [frames[round(i * (len(frames) - 1) / (max(2, min(61, len(frames))) - 1))] for i in range(max(2, min(61, len(frames))))]
        t = [(f.k - frames[0].k) / s.fps for f in pick]
        ticks = [f.ft if f.ft is not None else f.tick for f in pick]
        words, who = str(sh.d.get("see") or o.get("see") or "all"), subject(s, sh, take, o, ticks[0], ticks[-1])
        d = dict(name=sh.name, see=target_of(words, o["regions"]), actor=who, find=find, count=whole(o, "count", 1, 1),
                 samples=[(a, f.ft if f.ft is not None else f.tick, [*f.pos, f.pitch, f.yaw, f.zoom]) for a, f in zip(t, pick)])
        out.append({"ask": d, "line": None, "tick": frames[0].tick, "dur": t[-1], "who": who, "said": words, "scene": s})
    for t, names in other.items():
        print(f"note: {', '.join(names)}: of another take, so look at {'it' if len(names) == 1 else 'them'} with --take {t}", file=sys.stderr)
    if not out:
        raise LookError(f"{path} has no shots of {os.path.basename(take.path)} to look at")
    return out


def line_for(s, best, take):
    """The found place as a shot line, or the scene of a move."""
    name, k, flags = s["line"]
    if best["moves"]:
        return None
    ta = s["t0"] + int(round(float(k["anchor"]) * R.TICKS)) if "anchor" in k else s["tick"]
    a = take.tr.get(s["who"])
    return shot_line(name, k, flags, best["path"][0]["cam"], a.at(ta)[:3], a.heading(ta))


# ---- the verbs -----------------------------------------------------------------------------------------------------

def hides(a):
    """What keeps a shot from showing what it is of, in a word or two, or None for one that shows it: the most of it
    over the moments it is hidden."""
    v = a["typed"]
    shown = a.get("film", {}).get("hidden_for", v["hidden_for"])
    if shown <= HIDDEN_FOR:
        return None
    hid = [x for x in v["looks"] if x["seen"] < HIDDEN]
    why = {"it is out of the picture": sum(1 - x["framed"] for x in hid)}
    for x in hid:
        for b in x["hidden_by"]:
            why[f"behind {b['who']}"] = why.get(f"behind {b['who']}", 0) + b["share"]
    most = max(why, key=why.get)
    return most if why[most] > 0.1 * len(hid) else "that side of it doesn't show"


def arc(bearings):
    """(middle, width) of the narrowest arc that holds every bearing, in degrees."""
    b = sorted(x % 360 for x in bearings)
    gap, start = max(((b[(i + 1) % len(b)] - x) % 360 or (360 if len(b) == 1 else 0), (i + 1) % len(b)) for i, x in enumerate(b))
    wide = 360 - gap if gap else 0
    return turn(b[start] + wide / 2), wide


def together(shots, answers, take, why_not=hides):
    """What no one shot says: what most of the shots of one thing miss, and the sides none of them is from. Advice about
    a pass, never a fault of it: a pass of one side can be what was wanted."""
    of, out = {}, []
    for s, a in zip(shots, answers):
        if "typed" in a:
            of.setdefault((s["who"], s["said"]), []).append((s, a))
    for (who, said), group in of.items():
        n = len(group)
        if n < TOGETHER:
            continue
        name = f"{said} of {who}" if len({w for w, _ in of}) > 1 else said
        why = [w for w in (why_not(a) for _, a in group) if w]
        if len(why) * 2 >= n:
            count = sorted(((why.count(w), w) for w in set(why)), key=lambda x: (-x[0], x[1]))
            out.append(f"{name}: {len(why)} of its {n} shots don't show it (" + "; ".join(f"{w}: {c}" for c, w in count[:3]) + ")")
        # where each camera starts and ends
        cams = [(s, x) for s, _ in group for x in (s["ask"]["samples"][0], s["ask"]["samples"][-1]) if x[2]]
        steep = [s for s, _ in group if (c := [abs(x[2][3]) for x in s["ask"]["samples"] if x[2]]) and min(c) > STEEP]
        if len(steep) * 2 >= n:
            out.append(f"{name}: {len(steep)} of its {n} shots look at it from more than {STEEP} degrees above or below")
        # a face has one side, and the air in front of a hero none
        if cams and said != "face" and not said.startswith("ahead"):
            middle, wide = arc([bearing(s, take, x) for s, x in cams])
            if wide <= ONE_SIDE:
                side = min(SIDES, key=lambda x: abs(turn(middle - SIDES[x])))
                out.append(f"{name}: all {n} shots are from {side}, inside {max(wide, 1):.0f} degrees: if it has other sides, nothing here shows them")
    return out


def report(shots, answers, take, o):
    """Print what was found, shot by shot; the replacement lines by shot name, and how many shots are wrong."""
    better, wrong = {}, 0
    for s, a in zip(shots, answers):
        if "typed" not in a:        # a line that leaves the camera to this
            name, best = s["ask"]["name"], next((f for f in a["found"] if not f["moves"]), None)
            wrong += not best or bool(best["wrong"])
            if not best:
                print(f"{name:<14} {s['said']}: nowhere round it can a camera stand and see it")
                continue
            print(f"{name:<14} {s['said']}: placed; " + instead(a, best) + "".join("\n    " + w for w in best["wrong"]))
            better[name] = given(s, best, take, o, "    ")
            continue
        v = a["typed"]
        print(verdict(dict(a, see=s["said"])))
        for w in v["wrong"]:
            print("    " + w)
        wrong += bool(v["wrong"])
        if not v["wrong"] or not a.get("found"):
            if v["wrong"]:
                print("    no place round it does better" if "found" in a else "")
            continue
        best = a["found"][0]
        if not gains(v, best):
            print("    no place round it does better")
            continue
        print("    instead: " + instead(a, best))
        better[s["ask"]["name"]] = given(s, best, take, o, "    ")
        still = next((f for f in a["found"][1:] if best["moves"] and not f["moves"] and (len(f["wrong"]) < len(v["wrong"]) or f["seen"] >= v["seen"] + 0.1)), None)
        if still:       # what a shot list can say, and `session film` films
            print("    or, standing still: " + instead(a, still))
            better[s["ask"]["name"]] = given(s, still, take, o, "    ")
        for f in a["found"][1:]:
            if f["moves"] and not best["moves"]:
                print("    or, from the side you asked for: " + instead(a, f))
                given(s, f, take, o, "    ")
    return better, wrong


def given(s, best, take, o, pad):
    """Print a found place as something to film; its shot line, or None for a move."""
    line = line_for(s, best, take) if s["line"] else None
    if line:
        print(pad + line)
        return line
    text = move_scene(s["ask"]["name"], os.path.basename(take.path), s["tick"], s["dur"], best["path"] if best["moves"] else best["path"] * 2)
    if o.get("fix"):
        p = os.path.splitext(o["fix"])[0] + f".{s['ask']['name']}.toml"
        with open(p, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        print(f"{pad}a move, as a scene: {p}")
    else:
        print(pad + "a move; as a scene (cinema/film.py):")
        print("\n".join(pad + x for x in text.splitlines()))
    return None


def fixed(text, better):
    """A shot list with the found lines in place of the ones that don't show it, the old ones kept as comments."""
    out = []
    for raw in text.splitlines():
        w = raw.split()
        if w and not w[0].startswith("#") and w[0] in better and better[w[0]]:
            out += ["# was: " + raw.strip(), better[w[0]]]
        else:
            out.append(raw)
    return "\n".join(out) + "\n"


def its_take(path, o):
    """The options with the take a scene names, where none was given."""
    if not is_scene(path) or o.get("take"):
        return o
    import scene
    return dict(o, take=scene.load(path).take_path())


def check(a, o):
    if len(a) != 1:
        raise LookError("check <shots.txt | scene.toml>")
    scene_file = is_scene(a[0])
    take = opened(its_take(a[0], o))
    shots = shots_of(a[0], take, dict(o, place=not o.get("no-find")))
    answers = ask(take, [s["ask"] for s in shots], o)
    # only what is wrong is looked for: a search is most of the time
    bad = [i for i, x in enumerate(answers) if x.get("typed", {}).get("wrong")]
    if bad and not o.get("no-find"):
        for i, x in zip(bad, ask(take, [dict(shots[i]["ask"], find=True) for i in bad], o)):
            answers[i] = x
    if o.get("json"):
        print(json.dumps({"schema": "magician.camera/1", "take": take.path, "shots": answers, "together": together(shots, answers, take)}))
        return 1 if bad or any("typed" not in x and (not x["found"] or x["found"][0]["wrong"]) for x in answers) else 0
    better, wrong = report(shots, answers, take, o)
    if o.get("fix") and not scene_file:
        with open(a[0], encoding="utf-8") as f:
            text = fixed(f.read(), better)
        with open(o["fix"], "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        print(f"written: {o['fix']}")
    for w in together(shots, answers, take):
        print("note: " + w)
    print(f"{len(shots)} shot{'s' * (len(shots) != 1)}, {wrong} that won't show what {'it is' if wrong == 1 else 'they are'} of" if wrong else f"{len(shots)} shot{'s' * (len(shots) != 1)}, all good")
    return 1 if wrong else 0


def find(a, o, round_it=False):
    if len(a) != 1:
        raise LookError(f'{"cover" if round_it else "find"} "<what to see>"')
    take = opened(o)
    k = {x: o[x] for x in ("beat", "tick", "at", "dur", "anchor", "scale") if o.get(x) is not None}
    if ("beat" in k) == ("tick" in k):
        raise LookError(f"{'cover' if round_it else 'find'} needs --beat or --tick: the moment to see it at")
    try:
        t0, tick, dur = R.shot_ticks(k, take.beats, take.w0)
    except KeyError as e:
        raise LookError(f"the marks have no beat {e}") from None
    s = shot(o.get("name") or "found", dict(k, see=a[0].replace(" ", ",")), set(), t0, tick, dur, take, dict(o, count=whole(o, "count", 6 if round_it else 3, 1)), True, typed=False)
    if round_it:
        s["ask"]["cover"] = True
    got = ask(take, [s["ask"]], o)[0]
    if o.get("json"):
        print(json.dumps({"schema": "magician.camera/1", "take": take.path, "shots": [got]}))
    good = [f for f in got["found"] if not f["wrong"]]
    if not o.get("json"):
        name, k, flags = s["line"]
        for i, f in enumerate(got["found"], 1):
            if round_it:
                print(f"{got['shown'][i - 1]:.0%} of it shown" + (" with this one too" if i > 1 else ""))
                s["line"] = (f"{name}_{i}", k, flags)
            else:
                print(f"{instead(got, f)}; picture {f['lovely']:.0%}" + "".join("\n    " + w for w in f["wrong"]))
            given(s, f, take, o, "    ")
        if round_it and got["never"] >= 0.01:
            print(f"{got['never']:.0%} of it no camera round it sees")
        if not got["found"]:
            print("nowhere round it can a camera stand and see it")
    return 0 if (got["found"] if round_it else good) else 1


def cover(a, o):
    return find(a, o, round_it=True)


def live(a, o):
    """The camera a live director has as the take plays: at each moment made from what had happened by then."""
    if len(a) != 1:
        raise LookError('live "<what to see>"')
    take = opened(o)
    k = {x: o[x] for x in ("beat", "tick", "at", "dur", "anchor") if o.get(x) is not None}
    if ("beat" in k) == ("tick" in k):
        raise LookError("live needs --beat or --tick: the moment it starts at")
    try:
        t0, tick, dur = R.shot_ticks(k, take.beats, take.w0)
    except KeyError as e:
        raise LookError(f"the marks have no beat {e}") from None
    s = shot(o.get("name") or "live", dict(k, see=a[0].replace(" ", ",")), set(), t0, tick, dur, take, o, False, typed=False)
    s["ask"]["live"] = o.get("mode") or True
    s["ask"]["samples"] = [(i / LIVE_RATE, tick + i * R.TICKS / LIVE_RATE, None) for i in range(int(round(dur * LIVE_RATE)) + 1)]
    got = ask(take, [s["ask"]], o)[0]
    wrong = got["typed"]["wrong"]
    if o.get("json"):
        print(json.dumps({"schema": "magician.camera/1", "take": take.path, "shots": [got]}))
    else:
        print(verdict(got) + "".join("\n    " + w for w in wrong))
        given(s, {"moves": True, "path": got["path"]}, take, o, "    ")
    return 1 if wrong else 0


def whole(o, key, default, lowest):
    """An option that counts something."""
    v = o.get(key)
    if v is None:
        return default
    if not re.fullmatch(r"[0-9]+", str(v)) or int(v) < lowest:
        raise LookError(f"--{key} is a whole number from {lowest}, got {v!r}")
    return int(v)


def probe(path):
    """(width, height, frames a second) of a film."""
    r = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,r_frame_rate", "-of", "csv=p=0", path],
                       capture_output=True, text=True)
    m = re.match(r"(\d+),(\d+),(\d+)/(\d+)", r.stdout.strip())
    if not m:
        raise LookError(f"{path}: not a film ffprobe reads ({r.stderr.strip() or r.stdout.strip()})")
    w, h, a, b = map(int, m.groups())
    if not a or not b:
        raise LookError(f"{path}: ffprobe reads no frame rate from it ({a}/{b}): not a whole film?")
    return w, h, a / b


def film_of(s, folder):
    """Where the film of a shot is in a folder, or None: a shots.txt's is <name>.mkv, and a scene's what film.py rendered."""
    name = s["ask"]["name"]
    ways = [("shots", name, "shot.mkv"), (name, "shot.mkv")] if s.get("scene") else [(name + ".mkv",)]
    return next((p for w in ways if os.path.isfile(p := os.path.join(folder, *w))), None)


def footage(s, folder, matte, dark):
    """The film of a shot as `magician sight` wants it, or None when the folder has none."""
    path = film_of(s, folder)
    if not path:
        return None
    w, h, fps = probe(path)
    out = {"file": os.path.abspath(path), "width": w, "height": h, "fps": fps}
    if s.get("scene"):
        # a render is the shot and nothing else, and its zoom is a crop the encode makes later
        out.update(zero=0.0, speed=1.0)
        s["ask"]["samples"] = [(t, tick, [*cam[:5], 1.0]) for t, tick, cam in s["ask"]["samples"]]
    else:
        zero, warm, speed = R.film_clock(float(s["line"][1].get("scale", 0.5)))
        out.update(zero=zero, warm=warm, speed=speed)
    if dark:
        out["dark"] = dark
    painted = film_of(s, matte) if matte else None
    if painted:
        out.update(matte=os.path.abspath(painted), matte_fps=probe(painted)[2])
    return out


def judged(a):
    """What a watched shot comes to: (what is wrong with how it was filmed, what is wrong with what was filmed, what the
    film can't settle), each a list of sentences. The first is a retake's to put right; the second is the mod's."""
    v, f = a["typed"], a["film"]
    retake, mod, unsure = [], [], []
    if f.get("ends_early"):
        # what isn't on the film can't be judged, and what is on it would be judged as the whole
        return [f"the film ends {f['ends_early']:.1f} s of the take before the shot does: the recording was cut off"], [], []
    if f["camera"] == "elsewhere":
        retake.append("the camera was not where the shot put it, or something covers the picture")
    elif f["camera"] == "can't tell":
        unsure.append("whether the camera was where the shot put it: hardly any of the set is in the picture")
    if f.get("stuck"):
        s = sum(b - a for a, b in f["stuck"])
        retake.append(f"the film stands still {len(f['stuck'])} time{'s' * (len(f['stuck']) != 1)}, {s:.1f} s in all: the game or the recorder couldn't keep up")
    if f.get("began", 0) is None:
        unsure.append("when the take began to run in this film: the times into the shot may be a second or so out")
    if f.get("matte_read") is False:
        unsure.append("how much of it showed: the matte's film can't be timed or stands still, so film the matte again")
    if "shown" in f:
        if f["hidden_for"] > HIDDEN_FOR:
            retake.append(f"{a['see']} showed {f['shown']:.0%} of itself, {f['shown_worst']:.0%} at its worst, and was hidden for {f['hidden_for']:.0%} of the shot")
        # the matte is what happened: the forecast's own word on what is hidden falls to it
        retake += [w for w in v["wrong"] if " in front " in w or "won't stay the size" in w or "speck" in w]
    else:
        retake += v["wrong"]
    # a pak with a texture missing draws its flying things as big checkered cards: another side shows them too
    broken = any(x["kind"] == "error checkers" for x in f["flaws"])
    for x in f["flaws"]:
        said = f"{x['says']} ({x['from']:.1f} to {x['to']:.1f} s in; film {x['look_at']:.2f} s)"
        (retake if x["kind"] == "looms" and not broken else mod).append(said)
    return retake, mod, unsure


def as_it_is(a):
    """Whether a shot has to be filmed again from the same place: the place wasn't what was wrong with it."""
    f = a["film"]
    return bool(f.get("ends_early")) or f["camera"] == "elsewhere" or bool(f.get("stuck")) and not a["typed"]["wrong"] and not any(x["kind"] == "looms" for x in f["flaws"])


def worth_filming(s, a):
    """Whether the best place found for a retake is another one than was filmed, and does better. What only the film showed (a
    thing that loomed, what the matte counted) the forecast can't weigh, so there any other place will do."""
    best = a["found"][0]
    if "shown" in a["film"] or any(x["kind"] == "looms" for x in a["film"]["flaws"]):
        was, now = s["ask"]["samples"][0][2], best["path"][0]["cam"]
        return math.dist(was[:3], now[:3]) > 4.0 or abs(turn(was[4] - now[4])) > 3.0
    return gains(a["typed"], best)


def kept_dark(answers):
    """For each region that must stay dark, which films could be read for it: most shots don't show it well enough."""
    out, names = [], {d["name"]: None for a in answers for d in a["film"].get("dark", [])}
    for n in names:
        each = [(a["name"], d) for a in answers for d in a["film"].get("dark", []) if d["name"] == n]
        told = [who for who, d in each if d["told"]]
        if not told:
            out.append(f"can't tell whether {n} stayed dark: no film here shows it well enough (" + "; ".join(f"{who}: {d['why']}" for who, d in each[:2])
                       + ("; ..." if len(each) > 2 else "") + ")")
        else:
            lit = [who for who, d in each if d["told"] and d["lit"]]
            out.append(f"{n}: watched in {', '.join(told)}: " + (f"it lit up in {', '.join(lit)}" if lit else "it stayed dark")
                       + (f" ({len(each) - len(told)} other film{'s' * (len(each) - len(told) != 1)} can't tell)" if len(told) < len(each) else ""))
    return out


def again(name, taken):
    """A name for a retake that no film or shot has: the first film is kept."""
    n = 2
    while f"{name}_{n}" in taken:
        n += 1
    return f"{name}_{n}"


def stills(shots, answers, folder):
    """The frame each flaw shows best in, its place marked."""
    os.makedirs(folder, exist_ok=True)
    for s, a in zip(shots, answers):
        for i, x in enumerate(a["film"]["flaws"]):
            l, t, r, b = x["place"]
            f = s["ask"]["film"]
            w, h = f["width"], f["height"]
            pad = 0.01
            box = (max(0, int((l - pad) * w)), max(0, int((t - pad) * h)), min(w, int((r - l + 2 * pad) * w)), min(h, int((b - t + 2 * pad) * h)))
            out = os.path.join(folder, f"{s['ask']['name']}.{x['kind'].replace(' ', '_')}{i + 1}.png")
            subprocess.run(["ffmpeg", "-y", "-nostdin", "-v", "error", "-ss", f"{x['look_at']:.4f}", "-i", f["file"], "-frames:v", "1", "-vf",
                            "drawbox=x={}:y={}:w={}:h={}:color=yellow:t=3".format(*box), out])
            print(f"    picture: {out}")


def seen(a, o):
    if len(a) != 2 and not (len(a) == 1 and is_scene(a[0])):
        raise LookError("seen <shots.txt> <film folder>, or seen <scene.toml> [<film folder>]")
    if len(a) == 1:
        import film
        import scene
        a = [a[0], film.out_dir(scene.load(a[0]))]
    folder = a[1]
    if not os.path.isdir(folder):
        raise LookError(f"{folder} is not a folder of films")
    budget = whole(o, "retakes", RETAKES, 0)
    take = opened(its_take(a[0], o))
    shots, unfilmed = [], []
    # a region that must stay dark is watched in every film, whatever that shot is of
    dark = [{"name": n, "see": r["see"]} for n, r in o["regions"].items() if r["keep"] == "dark"]
    for s in shots_of(a[0], take, o):
        f = footage(s, folder, o.get("matte"), dark)
        if f:
            s["ask"]["film"] = f
            shots.append(s)
        else:
            unfilmed.append(s["ask"]["name"])
    if not shots:
        raise LookError(f"{folder} has no film of any of these shots ({', '.join(unfilmed)})")
    answers = ask(take, [s["ask"] for s in shots], o)
    said = [judged(x) for x in answers]
    # the shots that show least come first in the budget
    worst = sorted((i for i, (r, _, _) in enumerate(said) if r), key=lambda i: answers[i]["film"].get("shown", answers[i]["typed"]["seen"]) - len(said[i][0]))
    lines = {}
    again_asked = [i for i in worst if not as_it_is(answers[i])] if budget else []
    if again_asked:
        tries = []
        for i in again_asked:
            q = dict(shots[i]["ask"], find=True)
            q.pop("film")
            looms = [f for f in answers[i]["film"]["flaws"] if f["kind"] == "looms"]
            if looms:
                # it is not in the forecast, so the forecast can't step round it: look from another side at that moment
                smp = min(shots[i]["ask"]["samples"], key=lambda x: abs(x[0] - float(looms[0].get("from", 0.0))))
                q["from"] = [turn(bearing(shots[i], take, smp) + 100.0), 45.0]
            tries.append(q)
        for i, x in zip(again_asked, ask(take, tries, dict(o, pictures=None))):
            answers[i]["found"] = x["found"]
        mirror = [
            i for i in again_asked
            if any(f["kind"] == "looms" for f in answers[i]["film"]["flaws"])
            and not (answers[i].get("found") and worth_filming(shots[i], answers[i]))
        ]
        if mirror:
            mtries = []
            for i in mirror:
                q = dict(shots[i]["ask"], find=True)
                q.pop("film")
                looms = [f for f in answers[i]["film"]["flaws"] if f["kind"] == "looms"]
                smp = min(shots[i]["ask"]["samples"], key=lambda x: abs(x[0] - float(looms[0].get("from", 0.0))))
                q["from"] = [turn(bearing(shots[i], take, smp) - 100.0), 45.0]
                mtries.append(q)
            for i, x in zip(mirror, ask(take, mtries, dict(o, pictures=None))):
                if x.get("found"):
                    answers[i]["found"] = x["found"]
    # one that no place would do better for takes nobody's turn
    better = [i for i in worst if not budget or as_it_is(answers[i]) or answers[i].get("found") and worth_filming(shots[i], answers[i])]
    go, left = better[:budget], better[budget:]
    if o.get("json"):
        print(json.dumps({"schema": "magician.camera/1", "take": take.path, "shots": answers, "not_filmed": unfilmed, "together": together(shots, answers, take)}))
        return 1 if any(r or m for r, m, _ in said) else 0
    taken = {s["ask"]["name"] for s in shots} | {os.path.splitext(n)[0] for n in os.listdir(folder)}
    for i, (s, x) in enumerate(zip(shots, answers)):
        r, m, u = said[i]
        f = x["film"]
        how = f"{f['shown']:.0%} of it showed, {f['shown_worst']:.0%} at its worst (counted in the matte)" if "shown" in f else \
              f"{x['typed']['seen']:.0%} of it should show (worked out, not counted: no matte)"
        print(f"{s['ask']['name']:<14} {s['said']}: {how}" + ("" if r or m else ": good"))
        for w in r + m:
            print("    " + w)
        for w in u:
            print("    can't tell " + w)
        if i in go:
            name = again(s["ask"]["name"], taken)
            taken.add(name)
            if as_it_is(x) and s.get("scene"):
                print(f"    render it again as it is (film.py render ... --shots {s['ask']['name']})")
            elif as_it_is(x):
                print("    film it again as it is")
                lines[name] = " ".join([name, *open_line(s)])
            else:
                print("    retake: " + instead(x, x["found"][0]))
                t = dict(s, line=s["line"] and (name, *s["line"][1:]), ask=dict(s["ask"], name=name))
                lines[name] = given(t, x["found"][0], take, o, "    ")
        elif i in left:
            print(f"    a retake is over the budget (--retakes {budget})")
        elif r:
            print("    no place round it does better, so it isn't filmed again: ask for another side (from=) or moment (at=)")
        elif m:
            print("    filming it again won't change that: it is the mod's")
    for w in kept_dark(answers):
        print(w)
    for w in together(shots, answers, take):
        print("note: " + w)
    if o.get("pictures"):
        stills(shots, answers, o["pictures"])
    if unfilmed:
        print("not filmed:", ", ".join(unfilmed))
    text = [x for x in lines.values() if x]
    if o.get("fix") and text:
        with open(o["fix"], "w", encoding="utf-8", newline="\n") as h:
            h.write("\n".join(text) + "\n")
        print(f"written: {o['fix']}, {len(text)} retake{'s' * (len(text) != 1)}; the first films stay")
    bad = sum(bool(r or m) for r, m, _ in said)
    print(f"{len(shots)} film{'s' * (len(shots) != 1)}, " + (f"{bad} not good" if bad else "all good"))
    return 1 if bad else 0


def open_line(s):
    """A shot's own words, without its name."""
    _, k, flags = s["line"]
    return [f"{a}={b}" for a, b in k.items()] + sorted(flags)


def bearing(s, take, sample=None):
    """The side a shot is taken from, degrees left of the way the actor faces: at its start, or at a sample of it."""
    _, tick, cam = sample or s["ask"]["samples"][0]
    a = take.tr.get(s["who"])
    x, y = a.at(tick)[:2]
    return turn(math.degrees(math.atan2(cam[1] - y, cam[0] - x)) - a.heading(tick))


def apart(h):
    """What two films of a shot come to: (whether they differ, what to say, the moment to look at or None)."""
    if not h["read"]:
        return None, "can't tell: one of the films stands still, or is of another moment", None
    m = h["moments"]
    twin = any(x.get("own") for x in m)
    own = lambda x: x.get("own") or (0, 0)   # noqa: E731
    here = [x for x in m if x["size"] >= TOLD]
    told = [x for x in here if (x.get("chance") or 0) < CLOUDED]
    on = [x for x in told if x["on"] >= max(DIFFERS, LUCK * own(x)[0])]
    off = [x for x in m if x["off"] >= max(BESIDE, own(x)[1])]
    worst = max(on, key=lambda x: x["on"], default=None)
    rest = max(off, key=lambda x: x["off"], default=None)
    says = []
    if worst:
        says.append(f"the hero differs at {len(on)} of the {len(told)} moments they can be judged at, by {worst['on']:.0%} of them at most ({worst['t']:.1f} s in)")
    elif told:
        says.append(f"the same on the hero at the {len(told)} moments they can be judged at")
    if rest:
        says.append(f"round them, up to {rest['off']:.1%} of the picture differs ({rest['t']:.1f} s in)")
    if len(told) < len(here):
        says.append(f"at {len(here) - len(told)} they are behind what the game never draws the same twice")
    if not here:
        says.append("they are never in the picture, or too small in it to judge")
    if (worst or rest) and not twin:
        says.append("some of it may be chance: --again <a second film of the first> tells")
    return True if worst or rest else False if told else None, "; ".join(says), worst or rest


def side_by_side(name, film, x, folder):
    """The two films at the moment they differ most, the place marked on both."""
    os.makedirs(folder, exist_ok=True)
    out = os.path.join(folder, f"{name}.png")
    l, t, r, b = x["place"]
    box = f"drawbox=x=iw*{max(0, l - 0.01):.4f}:y=ih*{max(0, t - 0.01):.4f}:w=iw*{r - l + 0.02:.4f}:h=ih*{b - t + 0.02:.4f}:color=yellow:t=3"
    w, h = film["width"], film["height"]
    one = f"scale={w}:{h},{box}"
    ran = subprocess.run(["ffmpeg", "-y", "-nostdin", "-v", "error", "-ss", f"{x['look_at'][0]:.4f}", "-i", film["file"],
                          "-ss", f"{x['look_at'][1]:.4f}", "-i", film["against"], "-filter_complex",
                          f"[0:v]{one}[a];[1:v]{one}[b];[a][b]hstack", "-frames:v", "1", out], capture_output=True, text=True)
    return out if ran.returncode == 0 else None


def compare(a, o):
    if len(a) != 3:
        raise LookError("compare <shots.txt | scene.toml> <film folder> <other film folder>")
    for folder in filter(None, (*a[1:], o.get("again"))):
        if not os.path.isdir(folder):
            raise LookError(f"{folder} is not a folder of films")
    take = opened(its_take(a[0], o))
    shots, left = [], []
    for s in shots_of(a[0], take, o):
        one, other, twin = (footage(s, folder, None, []) if folder else None for folder in (*a[1:], o.get("again")))
        if one and other:
            s["ask"]["film"] = dict(one, against=other["file"], against_fps=other["fps"], **(dict(twin=twin["file"], twin_fps=twin["fps"]) if twin else {}))
            shots.append(s)
        else:
            left.append(s["ask"]["name"])
    if not shots:
        raise LookError(f"no shot has a film in both folders ({', '.join(left)})")
    answers = ask(take, [s["ask"] for s in shots], dict(o, pictures=None))
    said = [apart(x["film"]["against"]) for x in answers]
    if o.get("json"):
        print(json.dumps({"schema": "magician.camera/1", "take": take.path, "not_filmed": left, "shots": [
            {"name": x["name"], "differs": d, "says": w, "camera": x["film"]["camera"], **x["film"]["against"]} for x, (d, w, _) in zip(answers, said)]}))
    for s, (_, words, at) in zip(shots, said):
        name = s["ask"]["name"]
        if not o.get("json"):
            print(f"{name:<14} {words}")
        if at and o.get("pictures"):
            out = side_by_side(name, s["ask"]["film"], at, o["pictures"])
            print(f"    picture: {out}" if out else f"    no picture: ffmpeg couldn't make one of {name}", file=sys.stderr if o.get("json") else sys.stdout)
    if left and not o.get("json"):
        print(f"note: not filmed in both: {', '.join(left)}")
    is_ = [d for d, _, _ in said]
    return 1 if True in is_ else 4 if None in is_ else 0


def matte(a, o):
    if len(a) != 1 or not o.get("out"):
        raise LookError('matte "<what to see>" --out <name_dir.vpk>')
    if not o["paks"]:
        raise LookError("a matte is a copy of a mod's pak: --mod or --pak")
    take = opened(o)
    who = take.actor
    tick = take.tr.get(who).span()[0]
    s = dict(name="matte", see=target_of(a[0], o["regions"]), actor=who, find=False, samples=[(0.0, tick, None)])
    ask(take, [s], dict(o, matte_out=os.path.abspath(o["out"])))
    print(f"written: {o['out']}: {a[0]} in one flat colour, the rest of the hero in another; film the same shots with it "
          "(magician session up --pak it, then film --take)")
    return 0


def opened(o):
    if not o.get("take"):
        raise LookError("--take <take.dem | server run folder>: the performance the shots are of")
    marks = o.get("marks")
    if not marks:
        near = os.path.join(os.path.dirname(os.path.abspath(o["take"])), "marks.tsv")
        marks = near if os.path.isfile(near) else None
    return Take(o["take"], marks, o.get("w0") or "auto", o.get("actor"))


VALUES = ("take", "marks", "w0", "fix", "beat", "tick", "at", "dur", "anchor", "scale", "actor", "clip", "see", "size", "from", "name", "count",
          "pictures", "retakes", "matte", "out", "map", "again", "mode", "within")
LISTS = ("mod", "pak")
SWITCHES = ("json", "no-find")


def options(argv):
    """argv -> (positional, options)."""
    pos, o = [], {"mod": [], "pak": []}
    it = iter(argv)
    for a in it:
        if not a.startswith("--"):
            pos.append(a)
            continue
        n = a[2:]
        if n in SWITCHES:
            o[n] = True
        elif n in VALUES or n in LISTS:
            v = next(it, None)
            if v is None:
                raise LookError(f"{a} wants a value")
            if n in LISTS:
                o[n].append(v)
            else:
                o[n] = v
        else:
            raise LookError(f"unknown option {a}")
    return pos, o


def with_mods(o):
    """The paks a hero is dressed from and the regions the mods name: --mod's, --pak's, else the mod.toml this folder
    is in."""
    import mod_session as M
    o = dict(o, paks=[os.path.abspath(p) for p in o["pak"]], regions={})
    tomls = [M.find_mod_toml(m) for m in o["mod"]]
    if None in tomls:
        raise LookError(f"no mod.toml at {o['mod'][tomls.index(None)]}")
    here = M.find_mod_toml(os.getcwd()) if not tomls and not o["pak"] else None
    for t in tomls + ([here] if here else []):
        import tomllib
        with open(t, "rb") as f:
            o["regions"].update(regions(tomllib.loads(f.read().decode("utf-8-sig"))))
        if not o["pak"]:
            o["paks"] += [p for p in M.read_mod(t)["paks"] if os.path.isfile(p)]
    return o


def missed(a, said):
    """Why a still doesn't show what it is of, or None. Stills are close-ups, and a close-up crops on purpose: so a hero
    is missed when next to nothing of them is in the picture, and a part that was named when less than half of it is and
    it is small there too."""
    x = a["typed"]["looks"][0]
    if x["framed"] < SLIVER or (said and x["framed"] < HIDDEN and x["size"] < LARGE):
        return "out of the picture"
    if x["seen"] >= SHUT * x["framed"]:
        return None
    return "behind " + max(x["hidden_by"], key=lambda b: b["share"])["who"] if x["hidden_by"] else "that side of it doesn't show"


class Pass:
    """The stills of a scenario as a take: every still is a moment of its own (its number is the tick), at which the hero
    and the bots stood where the scenario kept them."""

    def __init__(self, hero, game_map):
        self.actor, self.names, self.at = f"{hero}#0", [f"{hero}#0"], []
        self.tr = self
        self.map = game_map

    def pose(self, name, tick):
        return None         # a pass keeps where they stood, not how

    def place(self, name, tick):
        i = self.names.index(name)
        return self.at[tick][i] if i < len(self.at[tick]) else None

    def get(self, name):
        def at(tick):
            return self.place(name, tick)[:3]
        return SimpleNamespace(at=at, heading=lambda tick: self.place(name, tick)[3])


def kept(path, hero):
    """The stills of a views.json, or of a scenario before it is run: (its name, the stills)."""
    with open(path, encoding="utf-8-sig") as f:
        text = f.read()
    if path.endswith(".txt"):
        import views as V
        return os.path.splitext(os.path.basename(path))[0], V.ahead(text, hero)
    j = json.loads(text)
    if not isinstance(j, dict) or j.get("schema") != "magician.views/1":
        raise LookError(f"{path} is not a scenario's views.json")
    return os.path.basename(os.path.dirname(os.path.abspath(path))), j["stills"]


def stills_of(paths, hero, game_map, o):
    """The stills of some views.json or scenarios: (the Pass, [(name, what it is of, one of theirs isn't known, [shot, ...])],
    {why: how many can't be told}). A pass films its own hero and a bot of the same, so each is asked of every one of
    them that stood in it."""
    take, out, lost = Pass(hero, game_map), [], {}
    for path in paths:
        run, stills = kept(path, o["actor"])
        for v in stills:
            name = f"{run}/{v['name']}" + (f" (line {v['line']})" if "line" in v else "")
            cam = v.get("player") or v.get("cam")
            if not (cam and v.get("at")):
                why = v.get("why") or UNKNOWN
                lost[why] = lost.get(why, 0) + 1
                continue
            x, y = v["at"][:2]
            # a bot nobody turned is taken to face the player, as a bot on the other side does
            bots = [b["at"] + [b["yaw"] if b["yaw"] is not None else math.degrees(math.atan2(y - b["at"][1], x - b["at"][0])) % 360]
                    for b in v["bots"] if b["at"] and display(b["hero"]) == hero]
            tick = len(take.at)
            take.at.append([v["at"], *bots])
            take.names += [f"{hero}#{i}" for i in range(len(take.names), len(bots) + 1)]
            see = target_of(v["see"] or "all", o["regions"])
            unseen = any(not b["at"] and display(b["hero"]) == hero for b in v["bots"])   # one is about, and nobody knows where
            out.append((name, v["see"], unseen, [
                {"ask": dict(name=name, see=see, actor=who, find=False, count=1, samples=[(0.0, tick, cam)]), "who": who, "said": v["see"] or "all"}
                for who in take.names[:len(bots) + 1]]))
    return take, out, lost


def display(hero):
    """hero_priest -> Venator, the name the cast goes by."""
    import mod_session as M
    if hero not in NAMES:
        NAMES[hero] = M.hero_display(hero)
    return NAMES[hero]


NAMES = {}
UNKNOWN = "where everybody was isn't known"


def views(a, o):
    if not a or not o.get("actor") or not o.get("map"):
        raise LookError("views <views.json | scenario.txt>... --actor HERO --map NAME")
    hero = display(o["actor"]) if o["actor"].startswith("hero_") else o["actor"]
    take, stills, lost = stills_of(a, hero, o["map"], o)
    asked = [s for *_, shots in stills for s in shots]
    got = iter(ask(take, [s["ask"] for s in asked], o) if asked else [])
    # a question has one subject, so the answers of a bot come after the hero's: back to each still's own
    answers = {id(s): next(got) for s in asked}
    for s in asked:   # a player's camera is worked out with the answer
        s["ask"]["samples"] = [(t, tick, [*answers[id(s)]["typed"]["looks"][0]["cam"], cam["zoom"]] if isinstance(cam, dict) else cam) for t, tick, cam in s["ask"]["samples"]]
    told, rows = [], []
    for name, said, unseen, shots in stills:
        s = max(shots, key=lambda s: answers[id(s)]["typed"]["seen"])   # it is of whoever it shows best
        x = answers[id(s)]
        why = missed(x, said)
        if why and unseen:
            lost[UNKNOWN] = lost.get(UNKNOWN, 0) + 1
            continue
        told.append((s, x))
        rows.append({"still": name, "of": said or hero, "seen": x["typed"]["seen"], "missed": why})
    named = [(s, x) for s, x in told if s["said"] != "all"]
    notes = together([s for s, _ in named], [x for _, x in named], take, lambda a: missed(a, True))
    if o.get("json"):
        print(json.dumps({"schema": "magician.camera/1", "stills": rows, "together": notes, "not_known": sum(lost.values()), "not_known_why": lost}))
        return 0
    bad = {}
    for r in rows:
        if r["missed"]:
            bad.setdefault((r["of"], r["missed"]), []).append(r["still"])
    for (of, why), names in bad.items():
        print(f"{of} doesn't show in {', '.join(names)}: {why}")
    for w in notes:
        print("note: " + w)
    n = sum(map(len, bad.values()))
    print((f"{len(rows)} still{'s' * (len(rows) != 1)}, " + (f"{n} that do{'es' * (n == 1)}n't show what {'it is' if n == 1 else 'they are'} of" if n else "all good") if rows else "no still to look at")
          + (f"; where the camera was isn't known for {was} more" if (was := lost.pop(UNKNOWN, 0)) else "")
          + ("; can't be told ahead: " + ", ".join(f"{n} where {why}" for why, n in lost.items()) if lost else ""))
    return 0


def key_of(hero):
    """Venator -> hero_priest; a name the game doesn't have as it is."""
    import mod_session as M
    rc, out = M.magician("heroes", "--json")
    try:
        table, _ = json.JSONDecoder().raw_decode(out)
        return next((h["key"] for h in table["heroes"] if hero in (h["key"], h["name"])), hero) if rc == 0 else hero
    except (ValueError, KeyError, TypeError):
        return hero


def homes(where, o):
    """(the plan's text or None, the place typed, the places found) for a plan or a typed place."""
    import gamepaths
    import walk
    hero, game_map = o.get("actor"), o.get("map")
    if not hero or not game_map:
        raise LookError("home needs --actor HERO and --map NAME")
    text, paths = None, []
    if re.fullmatch(r"-?[0-9.]+(,-?[0-9.]+){2,4}", where):
        v = [float(x) for x in where.split(",")]
        spot = v[:3] + [v[3] if len(v) > 3 else 0.0, v[4] if len(v) > 4 else 0.0]
    else:
        with open(where, encoding="utf-8-sig") as f:
            text = f.read()
        got = first_home(text)
        if not got:
            raise LookError(f"{where} sets no `home`")
        spot, paths = got[1], walk.travels(where, text, key_of(hero))
    if "size" in o and o["size"] not in SIZES:
        raise LookError(f"--size {o['size']}: one of {', '.join(SIZES)}")
    want = whole(o, "count", 3, 1)
    q = {"schema": "magician.sight.question/1", "map": game_map, "paks": o["paks"], "cast": [{"name": hero, "hero": hero}], "shots": [],
         "home": {"near": [*spot[:3], spot[4]], "within": float(o.get("within") or 800), "paths": paths, "count": want + 4, **({"scale": SIZES[o["size"]]} if o.get("size") in SIZES else {})}}
    cmd = [gamepaths.magician(), "sight", "-"]
    if o.get("pictures"):
        cmd += ["--pictures", o["pictures"]]
    r = subprocess.run(cmd, input=json.dumps(q), capture_output=True, text=True, encoding="utf-8")
    if r.returncode:
        raise LookError(r.stderr.strip().replace("magician: ", "", 1) or f"magician sight failed ({r.returncode})")
    a = json.loads(r.stdout)
    for n in a["notes"]:
        print("note:", n, file=sys.stderr)
    # the walk through the plan from there, against the map's teleporters and launch pads
    vols, (_, sprint, dash) = walk.volumes(game_map), walk.speeds(key_of(hero))
    kind = where if text else "x.stage"
    clear = [h for h in a["home"]["found"]
             if not walk.first_hit(walk.steps_of(kind, moved_home(text, h["at"], h["yaw"]) if text else "home %g %g %g 0 %g" % (*h["at"], h["yaw"])), vols, sprint, dash)]
    return text, spot, a["home"]["typed"], clear[:want]


def better(typed, best):
    """Whether a found place is worth moving a hero for."""
    def score(h):
        return h["open"] + h["front"] + h["along"] + 0.3 * min(h.get("room", 0), 300) / 300
    if best["fits"] != typed["fits"]:
        return best["fits"] > typed["fits"]
    if score(best) > score(typed) + 0.2:
        return True
    # cramped floor near a wall or kiosk (under 120 u) with an open yard of at least 96 u more and no visibility loss
    sides = lambda h: h["open"] + h["front"] + h["along"]
    return typed.get("room", 0) < 120 and best.get("room", 0) >= typed.get("room", 0) + 96 and sides(best) >= sides(typed) - 0.02


def home(a, o):
    if len(a) != 1:
        raise LookError("home <plan.stage | X,Y,Z[,PITCH,YAW]>")
    text, spot, typed, found = homes(a[0], o)
    move = bool(found) and better(typed, found[0])
    if o.get("json"):
        print(json.dumps({"schema": "magician.camera/1", "typed": typed, "found": found, "better": move}))
    else:
        print(f"there: {standing(typed)}" + (f"  [{typed['picture']}]" if typed.get("picture") else ""))
        for h in found:
            pic = f"  [{h['picture']}]" if h.get("picture") else ""
            print(f"{standing(h)}{pic}\n    home {h['at'][0]:g} {h['at'][1]:g} {h['at'][2]:g} {spot[3]:g} {h['yaw']:g}")
        if not found:
            print("nowhere near it can they stand")
        elif not move:
            print("it is as good a place as any near it")
    if o.get("fix") and text is not None:
        with open(o["fix"], "w", encoding="utf-8", newline="\n") as f:
            f.write(moved_home(text, found[0]["at"], found[0]["yaw"]) if move else text)
        if not o.get("json"):
            print(f"written: {o['fix']}")
    return 1 if move else 0


VERBS = {"home": home, "check": check, "find": find, "cover": cover, "live": live, "seen": seen, "compare": compare, "matte": matte, "views": views}


def _emit_error(argv, msg):
    print(f"camera: {msg}", file=sys.stderr)
    if "--json" in argv:
        print(json.dumps({"schema": "magician.error/1", "command": "camera", "exit": 2, "kind": "usage", "error": str(msg)}))
    return 2


def main(argv):
    if not argv or clihelp.asked(argv):
        print(__doc__)
        return 0
    if argv[0] not in VERBS:
        return _emit_error(argv, f"unknown verb {argv[0]!r}: {', '.join(VERBS)}")
    try:
        a, o = options(argv[1:])
        return VERBS[argv[0]](a, with_mods(o))
    except (LookError, OSError, ValueError, RuntimeError) as e:     # RuntimeError: every reader's own error here
        return _emit_error(argv, e)
    except Exception as e:
        if type(e).__module__.split(".")[0] not in ("boon", "_boon"):
            raise
        return _emit_error(argv, f"a take's demo does not read ({type(e).__name__}: {e}): an empty, cut-off or damaged file, or one still being recorded")


if __name__ == "__main__":
    for _s in (sys.stdout, sys.stderr):
        _s.reconfigure(errors="replace")
    sys.exit(main(sys.argv[1:]))
