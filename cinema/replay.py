"""Film a staged SourceTV take from free cameras (the take staged with ingame/takes.py stage, or any take).

    python -I replay.py casts <take.dem>                                    # the take's casts (tick, hero, ability)
    python -I replay.py write <take.dem> <marks.tsv> <w0> <shots.txt> <out scenario.txt> [--load] [--actor NAME]
    python -I replay.py film  <take.dem> <marks.tsv> <w0> <shots.txt> <out dir> [--load] [--fps 30] [--actor NAME]

`write` makes a console.py scenario of PrintWindow bursts: exact frames, but a full-resolution burst costs two seconds
a frame to encode (a 50-frame shot took over two minutes, 2026-11-24). `film` drives the playback itself and records
each shot off the screen in real time through record.py (ffmpeg, lossless FFV1, <out>/<shot>.mkv): a shot takes
about its own length and 10 s. Each recording opens with the console on screen and the 1.5 s warm-up. The caller holds the game seat (the
game launched for it); the game window must be in front and uncovered. ingame/mod_session.py film runs this for a mod.

A film hides the HUD and the names and health bars over heads (they are not the HUD, and `r_drawpanorama 0` leaves them
up) and shows them again at the end, however it ends.

A film stops when the demo has ended: once the log says "Demo playback finished" (or a demo command answers "Not
currently playing back a demo"), every later shot would record the main menu (one run filmed the menu for three
shots, 2026-11-24). The shot that was recording when it ended is renamed <shot>.after_end.mkv, the rest are listed as
not filmed, and the run exits 6. A shot that starts past the take's last tick is skipped before seeking. A list that
won't fit on the disk is refused before the take is loaded (exit 7), and a shot the recorder failed on is said, with why,
and the run exits 1: a drive that filled up used to leave a film cut short that passed for a whole one (2026-12-29).

<marks.tsv> is takes.py stage's (wall time, beat, seconds). <w0> is the wall-clock time of the take's tick 0. `auto`
reads it off the take: the file is last written when the recording stops, so w0 = its modified time - its length (right
to about 0.1 s; a copy that did not keep the time, or marks from another take, is refused). To set it by hand, take one
cast whose beat and press time you know: w0 = wall time of the press - tick / 64 (the recording starts a few seconds
before the log's "Recording SourceTV replay" line, so do not derive it from the log). tick= shots need none.

<shots.txt>, one shot a line (blank lines and # skipped):
    NAME  beat=large_a | tick=12345   [at=0.5] [dur=6] [actor=Haze#0] [dist=110] [bear=h+90 | 144] [height=45]
          [look=40] [off=DEGREES] [fps=10] [scale=0.5] [half] [anchor=2.5] [pos=x,y,z ang=pitch,yaw]
at: seconds into the beat where the film starts (may be negative). dur: seconds of take filmed. The camera stands
<dist> units from the actor's feet at the shot's first tick (or `anchor` seconds into the beat), on bearing <bear>
(degrees; h+N is relative to the way the actor faces: h+0 in front, h+90 on its left, h+180 behind), lens <height>
above the feet, looking at a point <look> above them; `off` turns it that many degrees left of the actor (right when
negative), which puts the actor off the middle of the picture. pos/ang give the camera outright. scale is demo_timescale: a film is
at half speed unless the shot says scale=1, and opens on up to 1 s of the paused take and the 1.5 s before the shot;
frames are full resolution unless `half`. actor defaults to --actor, else the take's first actor. The spectator's
lens is fixed at 90 degrees: 110 units is a close view (ingame/README.md). `see=`, `size=` and `from=` are for look.py
(`magician camera check` says before filming which shots won't show what they are of). Every shot seeks 1.5 s early and plays up
to its first frame, so cloth arrives simulated (README.md).
"""
import math
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "ingame"))
import clihelp  # noqa: E402
import gamepaths  # noqa: E402
import names  # noqa: E402
import track as T  # noqa: E402

WARM = 1.5
LEAD = 1.0          # record.py films up to this long before it resumes the take ...
OPENS = 0.7         # ... and this long as a rule; look.py reads each film's own off its first movement
TICKS = 64
ROOM = 0.7          # bytes a lossless film takes for each pixel of a frame, at the most: 0.59 is usual, 0.66 with snow in the air
DEMO_UP = "Host activate: Playing Demo"   # the demo runs; "Playing Demo" alone comes seconds before, and a pause then crashed the client
DEMO_ENDED = ("Demo playback finished", "Not currently playing back a demo")


# ---- pure parts (test_replay.py) -----------------------------------------------------------------------------------

def read_marks(text):
    """marks.tsv -> {beat: (wall time, seconds)}; the last beat of a name wins."""
    beats = {}
    for line in text.splitlines():
        if line.strip():
            w, name, secs = line.split("\t")
            beats[name] = (float(w), float(secs))
    return beats


def read_shots(text):
    """shots.txt -> [(name, {key: value}, flags)]."""
    out = []
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        w = line.split()
        why = names.outside(w[0])   # the shot's film is <out dir>/<name>.mkv
        if why:
            raise ValueError(f"shot {why}")
        k = dict(x.split("=", 1) for x in w[1:] if "=" in x)
        for key, cast, kind in (("scale", float, "a number"), ("fps", int, "a whole number")):   # both are divided by
            try:
                ok = key not in k or 0 < cast(k[key]) < float("inf")
            except ValueError:
                ok = False
            if not ok:
                raise ValueError(f"shot {w[0]}: {key} is {kind} above 0, got {k[key]!r}")
        out.append((w[0], k, {x for x in w[1:] if "=" not in x}))
    return out


def shot_ticks(k, beats, w0):
    """(first tick of the beat or tick=, the shot's first tick, seconds filmed)."""
    if "tick" in k:
        t0 = int(k["tick"])
    else:
        if k.get("beat") not in beats:
            raise KeyError(f"no beat {k.get('beat')!r} in the marks")
        t0 = int(round((beats[k["beat"]][0] - w0) * TICKS))
    tick = t0 + int(round(float(k.get("at", 0)) * TICKS))
    dur = float(k.get("dur", beats.get(k.get("beat"), (0, 6))[1]))
    return t0, tick, dur


def film_seconds(dur, scale):
    """How long the recording of a shot is."""
    return LEAD + (WARM + dur) / scale + 0.5


def film_bytes(plan, beats, w0, last, fps, width, height):
    """What a list of shots takes on the disk, at the most: the ones past the take's `last` tick aren't filmed."""
    at = [(shot_ticks(k, beats, w0), float(k.get("scale", 0.5))) for _, k, _ in plan]
    return sum(film_seconds(dur, scale) for (_, tick, dur), scale in at if tick <= last) * fps * width * height * ROOM


def take_start(modified, total_ticks, beats):
    """The wall time of tick 0, from when the take's file was last written; refused if a beat falls outside the take."""
    w0 = modified - total_ticks / TICKS
    out = [n for n, (t, _) in beats.items() if not w0 - 1 <= t <= modified + 1]
    if out:
        raise ValueError(f"these beats are not inside this take: {', '.join(sorted(out))} (its file's modified time is "
                         "not when it was recorded, or the marks are another take's): give w0 yourself")
    return w0


def demo_ended(log_text):
    """Whether the take that plays now has ended. Loading a take ends the one before it, so what the log says before the
    last take came up is not about this one."""
    return any(s in log_text.rpartition(DEMO_UP)[2] for s in DEMO_ENDED)


def camera(k, tr, t0, tick, default_actor):
    if "pos" in k:
        x, y, z = (float(v) for v in k["pos"].split(","))
        pitch, yaw = (float(v) for v in k["ang"].split(","))
        return x, y, z, pitch, yaw
    act = tr.get(k.get("actor", default_actor))
    ta = t0 + int(round(float(k["anchor"]) * TICKS)) if "anchor" in k else tick
    px, py, pz = act.at(ta)[:3]
    b = k.get("bear", "h+90")
    if b.startswith("h"):
        b = act.heading(ta) + float(b[1:] or 0)
    b = math.radians(float(b))
    d, h, lk = float(k.get("dist", 110)), float(k.get("height", 45)), float(k.get("look", 40))
    x, y, z = px + d * math.cos(b), py + d * math.sin(b), pz + h
    yaw = math.degrees(math.atan2(py - y, px - x)) + float(k.get("off", 0))
    pitch = math.degrees(math.atan2(z - (pz + lk), d))
    return x, y, z, pitch, yaw


def film_clock(scale):
    """(second of the film where the shot's first second is as a rule, film seconds the take plays before it, seconds of
    the shot to a second of film): a recording opens on the paused take, which then plays WARM seconds up to the shot
    at the shot's own speed."""
    return OPENS + WARM / scale, WARM / scale, scale


# ---- the game ------------------------------------------------------------------------------------------------------

def film_shots(plan, beats, w0, tr, actor, out, rfps, con, C, ended):
    """Record every shot off the screen; the game is paused in the take, with the HUD and the names hidden."""
    import subprocess
    import time
    failed = []
    for i, (name, k, flags) in enumerate(plan):
        t0, tick, dur = shot_ticks(k, beats, w0)
        scale = float(k.get("scale", 0.5))
        if tick > tr.total_ticks:
            print(f"{name}: skipped, tick {tick} is past the take's last ({tr.total_ticks})", flush=True)
            continue
        x, y, z, pitch, yaw = camera(k, tr, t0, tick, actor)
        if ended():
            left = [n for n, _, _ in plan[i:]]
            print(f"DEMO ENDED before {name}: not filmed: {', '.join(left)}", flush=True)
            return 6
        con.run("demo_pause")
        off = C.log_size()
        con.run("demo_gototick %d" % max(1, tick - int(WARM * TICKS)))
        C.wait_log("Skipping finished", 90, off)
        time.sleep(1.5)
        con.run("spec_goto %.1f %.1f %.1f %.1f %.1f" % (x, y, z, pitch, yaw))
        time.sleep(0.4)
        secs = film_seconds(dur, scale)
        mkv = os.path.join(out, name + ".mkv")
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "record.py"), mkv, "--seconds", "%.1f" % secs,
                            "--fps", rfps, "--then", "demo_timescale %g;demo_resume" % scale], capture_output=True, text=True)
        if ended():
            # the demo ran out while this shot was recording: what it holds after the end is the menu
            if os.path.exists(mkv):
                os.replace(mkv, os.path.join(out, name + ".after_end.mkv"))
            left = [n for n, _, _ in plan[i + 1:]]
            print(f"DEMO ENDED during {name} (kept as {name}.after_end.mkv)"
                  + (f"; not filmed: {', '.join(left)}" if left else ""), flush=True)
            return 6
        con.run("demo_pause")
        if r.returncode:
            failed.append(name)
            said = [x.strip() for x in re.split(r"[\r\n]+", r.stderr) if x.strip()]
            print(f"{name} NOT FILMED (what there is of it is cut short): {next((x for x in said if 'No space' in x), (said or ['the recorder gave no reason'])[-1])}", flush=True)
            continue
        print(name, (r.stdout.strip().splitlines() or ["?"])[-1], flush=True)
    print("FILM_DONE" if not failed else "FILM_FAILED " + ", ".join(failed) + " in", out)
    return int(bool(failed))


def main(a):
    if not a or a[0] not in ("casts", "write", "film") or (a[0] != "casts" and len(a) < 6):
        sys.exit(__doc__)
    tr = T.Tracks(a[1])
    if a[0] == "casts":
        for c in tr.abilities:
            print(*c)
        print("actors:", ", ".join(tr.names()))
        return 0
    take, marks, shots, out = a[1], a[2], a[4], a[5]
    actor = clihelp.value(a, "--actor", (tr.names() or ["?"])[0])
    beats = read_marks(open(marks, encoding="utf-8").read()) if os.path.exists(marks) else {}
    try:
        w0 = take_start(os.path.getmtime(take), tr.total_ticks, beats) if a[3] == "auto" else float(a[3])
    except ValueError as e:
        sys.exit(f"replay: {e}")
    try:
        plan = read_shots(open(shots, encoding="utf-8").read())
    except ValueError as e:
        sys.exit(f"replay: {e}")
    film = a[0] == "film"
    name_of_take = os.path.splitext(os.path.basename(take))[0]
    o = []
    if film:
        import time
        import console as C
        os.makedirs(out, exist_ok=True)
        rfps = str(clihelp.number(a, "--fps", 30, int, lowest=1))
        from capture import client_rect, find_window
        window = find_window()
        size = client_rect(window)[2:] if window else (1920, 1080)
        short = gamepaths.short_of_room(out, film_bytes(plan, beats, w0, tr.total_ticks, int(rfps), *size))
        if short:
            print(f"replay: nothing filmed: {short}. Make room, or give --out on another drive", flush=True)
            return 7
        con = C.Console(clihelp.value(a, "--key"))
        C.release_stuck()
        C.focus_game()
        started = C.log_size()     # demo-end lines are looked for from here on

        def ended():
            return demo_ended(C.log_since(started))
    if "--load" in a:
        o += ["playdemo replays/" + name_of_take, "@log " + DEMO_UP + " 240", "@wait 6"]
        if film:
            con.run("playdemo replays/" + name_of_take)
            if not C.wait_log(DEMO_UP, 240, started):
                print(f"replay: the demo {name_of_take} did not start within 240 s", flush=True)
                return 1
            time.sleep(6)
    o += ["citadel_hud_visible 0", "demo_pause", "spec_mode 6"]
    if film:
        for c in o[-3:]:
            con.run(c)
        con.run("citadel_unit_status_enabled 0")
        try:
            return film_shots(plan, beats, w0, tr, actor, out, rfps, con, C, ended)
        finally:
            con.run("citadel_unit_status_enabled 1;citadel_hud_visible 1")
    for i, (name, k, flags) in enumerate(plan):
        t0, tick, dur = shot_ticks(k, beats, w0)
        scale, fps = float(k.get("scale", 0.5)), int(k.get("fps", 10))
        if tick > tr.total_ticks:
            print(f"{name}: skipped, tick {tick} is past the take's last ({tr.total_ticks})", flush=True)
            continue
        x, y, z, pitch, yaw = camera(k, tr, t0, tick, actor)
        frames = int(round(dur / scale * fps))
        o += ["# " + name + " " + " ".join(f"{a_}={b_}" for a_, b_ in k.items()),
              "demo_pause", "demo_gototick %d" % max(1, tick - int(WARM * TICKS)), "@log Skipping finished 90", "@wait 2",
              "spec_goto %.1f %.1f %.1f %.1f %.1f" % (x, y, z, pitch, yaw), "@wait 0.5",
              "demo_timescale 1;demo_resume", "@wait %.2f" % max(0.1, WARM - 1.4),      # the next command costs about 1.4 s
              "demo_timescale %g" % scale,
              "@burst %s %d %d%s" % (name, frames, fps, "" if "half" in flags else " full"),
              "demo_pause"]
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(o) + "\n")
    print(out, len(o), "lines")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
