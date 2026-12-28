"""Where the camera and the hero were for each still of a scenario, so a pass can say which of them don't show what they
are of.

`spec_pos` (a cheat) prints the camera a player is really looking through, as a `spec_goto` line: the camera overrides
and the inspect orbit are in it. `getpos_exact` prints where their hero stands and looks (both measured on build 6965).
The two are typed in front of the next command the scenario types, so they cost no step of their own, move nothing and
are of one moment. A still whose view the mouse turned before anything was typed has none, and says so.

A SourceTV take knows where everybody stood too, but by the game's own time: slow motion in a scenario put one 22
seconds away from the clock the stills are kept by.

console.py keeps the record (<run folder>/views.json); `magician camera views` (cinema/look.py) reads it.
"""
import json
import math
import os
import re

FILE = "views.json"
SCHEMA = "magician.views/1"
ASK = "spec_pos;getpos_exact"
N = r" (-?[0-9]+(?:\.[0-9]+)?)"
CAMERA = re.compile("spec_goto" + N * 5)
STANDS = re.compile("setpos_exact" + N * 3 + ";setang_exact" + N * 2)
LENS = 90.0                    # degrees across a 4:3 picture: the player's and the spectator's, measured on film
NARROWEST, WIDEST = 50.0, 150.0   # citadel_camera_override_fov is held to these: 40 was measured to film as 50


def zoom(fov):
    """A lens as the zoom of the usual one: 1 at 90 degrees, 2.14 at 50."""
    return 1.0 / math.tan(math.radians(min(max(fov, NARROWEST), WIDEST)) / 2)


def numbers(words):
    try:
        n = [float(x) for x in words]
    except ValueError:
        return None
    return n if all(map(math.isfinite, n)) else None


class Views:
    def __init__(self, folder):
        self.folder = folder
        self.stills, self.waiting = [], []
        self.on, self.fov = False, LENS   # the camera overrides, as this scenario left them
        self.show = None                  # @show: what the stills from here are of
        self.bots, self.new, self.still = {}, [], False   # entity: its hero, place and heading; the ones not named yet, oldest first; do they stand still

    def took(self, name, menu=False):
        """A still was just taken."""
        if menu or self.show == "nothing":
            return
        bots = [{"hero": b["hero"], "at": b["at"] if self.still else None, "yaw": b["yaw"]} for b in [*self.bots.values(), *self.new]]
        s = {"name": name, "see": self.show, "zoom": zoom(self.fov) if self.on else 1.0, "bots": bots}
        self.stills.append(s)
        self.waiting.append(s)

    def moved(self):
        """The camera turned without a command: a still nothing was asked about has no camera now."""
        self.waiting = []

    def typing(self, line, log):
        """The line to type instead of `line`: it asks where everything is first when a still waits. `log`: the console
        log's size, after which the answer comes."""
        if self.waiting:
            for s in self.stills:
                if "log" in s:
                    s.setdefault("to", log)
        for s in self.waiting:
            s["log"] = log
        asked = ";".join(x for x in (ASK if self.waiting else "", line) if x)
        self.waiting = []
        for cmd in line.split(";"):
            self.follow(cmd.split())
        return asked

    def follow(self, w):
        """What a command does to the lens and the bots."""
        op, n = (w[0], len(w)) if w else ("", 0)
        if op == "citadel_camera_overrides_enabled" and n == 2:
            self.on = w[1] not in ("0", "false")
        elif op == "citadel_camera_override_fov" and n == 2:
            self.fov = (numbers(w[1:]) or [self.fov])[0]
        elif op == "citadel_bot_brain_disable_movement" and n == 2:
            self.still = w[1] not in ("0", "false")
        elif op == "citadel_create_unit" and n >= 2:
            self.new.append({"hero": w[1], "at": None, "yaw": None})
        elif op in ("ent_setpos", "ent_setang") and n >= 5 and numbers(w[2:5]):
            if w[1] not in self.bots and self.new:
                self.bots[w[1]] = self.new.pop(0)
            if w[1] in self.bots:
                b, at = self.bots[w[1]], numbers(w[2:5])
                b.update({"at": at} if op == "ent_setpos" else {"yaw": at[1]})
        elif op in ("ent_remove", "ent_kill") and n >= 2:
            self.bots.pop(w[1], None)

    def write(self, log_since):
        """Read the answers and keep the record. `log_since(offset, to)` is the console log between the two: a still's answer
        comes before the next one is asked for, and one that never came is not known."""
        if not self.stills:
            return None
        out = []
        for s in map(dict, self.stills):
            log, to = s.pop("log", None), s.pop("to", None)
            said = "" if log is None else log_since(log, to)
            cam, at, z = CAMERA.search(said), STANDS.search(said), round(s.pop("zoom"), 4)
            known = bool(cam and at)
            x, y, height, _, yaw = map(float, at.groups()) if at else [0.0] * 5
            out.append(dict(s, cam=[float(c) for c in cam.groups()] + [z] if known else None, at=[x, y, height, yaw] if known else None))
        path = os.path.join(self.folder, FILE)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            json.dump({"schema": SCHEMA, "stills": out}, f, indent=1)
        return path
