"""Where the camera was for each still of a scenario, so a pass can say which of them don't show what they are of.

`spec_pos` (a cheat) prints the camera a player is really looking through, as a `spec_goto` line: the camera overrides
and the inspect orbit are in it, where `getpos_exact` gives the hero and `setpos` the place that was asked for
(measured on build 6965). It is typed in front of the next command the scenario types, so it costs no step of its own
and moves nothing: what was filmed is what would have been. A still whose camera moved before anything was typed (the
mouse, the wheel) has none, and says so.

console.py keeps the record (<run folder>/views.json); `magician camera views` (cinema/look.py) reads it.
"""
import json
import math
import os
import re
import time

FILE = "views.json"
SCHEMA = "magician.views/1"
ASK = "spec_pos"
SAID = re.compile(r"spec_goto" + r" (-?[0-9]+(?:\.[0-9]+)?)" * 5)
LENS = 90.0                    # degrees across a 4:3 picture: the player's and the spectator's, measured on film
NARROWEST, WIDEST = 50.0, 150.0   # citadel_camera_override_fov is held to these: 40 was measured to film as 50


def zoom(fov):
    """A lens as the zoom of the usual one: 1 at 90 degrees, 2.14 at 50."""
    return 1.0 / math.tan(math.radians(min(max(fov, NARROWEST), WIDEST)) / 2)


class Views:
    def __init__(self, folder, clock=time.time):
        self.folder, self.clock = folder, clock
        self.stills, self.waiting = [], []
        self.on, self.fov = False, LENS   # the camera overrides, as this scenario left them
        self.show = None                  # @show: what the stills from here are of

    def took(self, name, menu=False):
        """A still was just taken."""
        if menu or self.show == "nothing":
            return
        s = {"name": name, "t": self.clock(), "see": self.show, "zoom": zoom(self.fov) if self.on else 1.0, "asked": None}
        self.stills.append(s)
        self.waiting.append(s)

    def moved(self):
        """The camera turned without a command: a still nothing was asked about has no camera now."""
        self.waiting = []

    def typing(self, line, log):
        """The line to type instead of `line`: it asks for the camera first when a still waits. `log`: the console
        log's size, after which the answer comes."""
        if self.waiting:
            t = self.clock()
            for s in self.waiting:
                s["asked"], s["log"] = t, log
            self.waiting = []
            asked = ASK + ";" + line if line else ASK
        else:
            asked = line
        for cmd in line.split(";"):
            w = cmd.split()
            if len(w) == 2 and w[0] == "citadel_camera_overrides_enabled":
                self.on = w[1] not in ("0", "false")
            elif len(w) == 2 and w[0] == "citadel_camera_override_fov":
                try:
                    self.fov = float(w[1])
                except ValueError:
                    pass
        return asked

    def write(self, log_since):
        """Read the answers (`log_since(offset)` is the console log from there) and keep the record."""
        if not self.stills:
            return None
        out = []
        for s in self.stills:
            m = SAID.search(log_since(s.pop("log"))) if "log" in s else None
            z = s.pop("zoom")
            out.append(dict(s, cam=[float(x) for x in m.groups()] + [round(z, 4)] if m else None))
        path = os.path.join(self.folder, FILE)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            json.dump({"schema": SCHEMA, "stills": out}, f, indent=1)
        return path
