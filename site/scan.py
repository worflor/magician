"""The two recordings the landing page plays: the city and the hero, both felt out by Deadlock's own server.

    python site/scan.py city --magician target/release/magician          (magician.exe; Windows only, like the server)
    python site/scan.py body --magician ... --bigger-head A.vpk --no-hand B.vpk
    add --out DIR to keep the server's records, --from DIR to use kept ones and start no server

Both ask the server through `magician headless run`: no window, no graphics card, nothing of Valve's in the result but
distances (docs/reference/headless.md).

city  One ray straight down every 40 units of the map, from 2,100 up, so the tallest roofs are cut away. The heights are
      a grey picture, a cell a pixel: data/city.avif (0 is 400 under the ground, 255 is 2,100 up),
      and data/city.png, the same read back out of it, for a browser that has no avif.
body  The first Lash of the sandbox, scanned every fourth tick with the check's own grids (@scan, 3 units apart,
      eighteen directions) while he swings and uses his abilities. It is played four times: twice as the game ships it, once
      for each broken copy. data/body.bin.gz holds the first run's hits whole and, for the others, the rays that
      answered something else. The broken copies are a released skin with its own clips left out, one with the head's
      capsule half as big again and one with the right hand's taken out. `headless check` makes the paks without the
      clips itself: they are in the `no-clips` folder of its --out. With the clips in, the copies stand another way and
      nearly every ray differs.

Each also writes its numbers (rays, hits, build) to data/scan.json, which the page's words are checked against.
"""

import argparse
import gzip
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
DATA = HERE / "data"

COLS, ROWS, CELL, TOP, LOW = 512, 576, 40, 2100, -400

# the check's eighteen directions and its grid, as crates/headless/src/scan.rs has them: which way a view's rays go,
# and the directions of its columns and its rows
R = 0.5 ** 0.5
X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)
VIEWS = [
    ("+x", X, Y, Z), ("-x", (-1, 0, 0), Y, Z), ("+y", Y, X, Z), ("-y", (0, -1, 0), X, Z), ("+z", Z, X, Y), ("-z", (0, 0, -1), X, Y),
    ("+x-z", (R, 0, -R), Y, (R, 0, R)), ("-x-z", (-R, 0, -R), Y, (-R, 0, R)), ("+y-z", (0, R, -R), X, (0, R, R)), ("-y-z", (0, -R, -R), X, (0, -R, R)),
    ("+x+z", (R, 0, R), Y, (-R, 0, R)), ("-x+z", (-R, 0, R), Y, (R, 0, R)), ("+y+z", (0, R, R), X, (0, -R, R)), ("-y+z", (0, -R, R), X, (0, R, R)),
    ("+x+y", (R, R, 0), (-R, R, 0), Z), ("-x-y", (-R, -R, 0), (-R, R, 0), Z), ("+x-y", (R, -R, 0), (R, R, 0), Z), ("-x+y", (-R, R, 0), (R, R, 0), Z),
]
MIDDLE, HALF, REACH = 60, 120, 256
STEP = 3
EVERY = 4
ACTS = [  # a word for the page, the console command that starts it, the one that ends it, scans
    ("standing", None, None, 6),
    ("heavy melee", "citadel_bot_melee 2", "citadel_bot_melee 0", 20),
    ("Ground Strike", "citadel_bot_use_ability 1", "citadel_bot_use_ability 0", 20),
    ("Flog", "citadel_bot_use_ability 3", "citadel_bot_use_ability 0", 28),
    ("Death Slam", "citadel_bot_use_ability 4", "citadel_bot_use_ability 0", 26),
]
UNIT = 1  # what a distance is rounded to


def city_script():
    yield "@wait 64"
    for r in range(ROWS):
        for c in range(COLS):
            x, y = (c + 0.5 - COLS / 2) * CELL, (ROWS / 2 - r - 0.5) * CELL
            yield f"@ray {x:g} {y:g} {TOP} {x:g} {y:g} -3000"
    yield "quit"


def body_script():
    # as `headless check` warms up: the hero has landed, swung once and stands still by 30 seconds
    yield from """@until citadel_weapon_lash_set m_iClip > 0 1280
citadel_bot_give_all_abilities
citadel_bot_use_ability_rate 1
@at 24s
citadel_bot_jump 1
@wait 32
citadel_bot_jump 0
@wait 64
citadel_bot_melee 2
@wait 80
citadel_bot_melee 0
@at 30s""".splitlines()
    for name, on, off, scans in ACTS:
        yield f"@mark {name}"
        if on:
            yield on
        for _ in range(scans):
            yield f"@scan hero_lash {STEP}"
            yield f"@wait {EVERY}"
        if off:
            yield off
            yield "@wait 160"
    yield "quit"


def play(magician, out, script, *args):
    """Run a script on a server of its own and return its ticks.jsonl."""
    out.mkdir(parents=True, exist_ok=True)
    f = out / "script.txt"
    f.write_text("\n".join(script) + "\n", encoding="ascii")
    p = subprocess.run([magician, "headless", "run", "--script", str(f), "--limit", "600", "--out", str(out), *args], capture_output=True, text=True, encoding="utf-8")
    print(p.stdout.splitlines()[0] if p.stdout else p.stderr)
    if p.returncode:
        sys.exit(f"magician headless run: exit {p.returncode}\n{p.stderr}")
    (out / "said.txt").write_text(p.stdout, encoding="utf-8")
    return out / "ticks.jsonl"


def facts(out, **more):
    """data/scan.json, one key a recording."""
    f = DATA / "scan.json"
    doc = json.loads(f.read_text(encoding="utf-8")) if f.exists() else {}
    said = (out / "said.txt").read_text(encoding="utf-8")
    m = re.search(r"build (\d+), (\w+): up in ([\d.]+) s, ([\d.]+) s in all", said)
    key = more.pop("key")
    doc[key] = {"build": int(m[1]), "map": m[2], "seconds": float(m[4]), **more}
    f.write_text(json.dumps(doc, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(key, doc[key])


def city(a, out):
    ticks = out / "city" / "ticks.jsonl" if a.kept else play(a.magician, out / "city", city_script(), "--map", "dl_midtown")
    rx = re.compile(r'"point":\[[^,]*,[^,]*,([^\]]*)\].*"class":"([^"]*)".*"inside":(\w+)')
    z = np.full(ROWS * COLS, float(LOW))
    who = np.zeros(ROWS * COLS, bool)
    i = 0
    for line in ticks.open(encoding="utf-8"):
        if '"ray"' not in line:
            continue
        m = rx.search(line)
        if m:
            z[i] = TOP if m[3] == "true" else float(m[1])
            who[i] = m[2].startswith("CNPC_")
        i += 1
    if i != ROWS * COLS:
        sys.exit(f"{i} rays answered, {ROWS * COLS} asked")
    g = np.clip((z - LOW) / (TOP - LOW) * 255, 0, 255).round().astype(np.uint8).reshape(ROWS, COLS)
    Image.fromarray(g).save(DATA / "city.avif", quality=90, speed=1)
    Image.open(DATA / "city.avif").convert("L").save(DATA / "city.png", optimize=True)
    # who stands guard: the guardians, walkers and patrons the rays met, one mark for each clump of cells
    who = who.reshape(ROWS, COLS)
    marks, seen = [], np.zeros_like(who)
    for r, c in zip(*np.where(who)):
        if seen[r, c]:
            continue
        r0, r1, c0, c1 = max(0, r - 8), r + 14, max(0, c - 10), c + 14
        rr, cc = np.where(who[r0:r1, c0:c1])
        seen[r0:r1, c0:c1] |= who[r0:r1, c0:c1]
        marks.append([int(round(cc.mean() + c0)), int(round(rr.mean() + r0))])
    facts(out / "city", key="city", rays=i, cols=COLS, rows=ROWS, cell=CELL, top=TOP, low=LOW, marks=marks)


def scans(ticks):
    """[(what he is doing, origin, {(view, ray): (hitbox, distance)})]"""
    out, cue, rays = [], None, 0
    for line in ticks.open(encoding="utf-8"):
        if '"mark"' in line:
            cue = json.loads(line)["mark"]
        elif '"scan"' in line:
            s = json.loads(line)
            hits = {}
            for v, (name, *_) in enumerate(VIEWS):
                for h in s["views"][name].split():
                    r, b, d = map(int, h.split(":")[:3])
                    hits[v, r] = (s["names"][b], d)
            if s["rim"] or list(s["views"]) != [n for n, *_ in VIEWS]:
                sys.exit(f"{cue}: {s['rim']} hits where the scan ends, or not the views of this file")
            rays += s["rays"]
            out.append((cue, s["origin"], hits))
    return out, rays


def planes(rows, names):
    """Rows of (frame, view, ray, hitbox or None, distance), in order, as byte planes a gzip can do something with."""
    ray, box, dist = [], [], []
    last, pr, pd = None, 0, 0
    for f, v, r, b, d in rows:
        if (f, v) != last:
            last, pr = (f, v), 0
        ray.append(r - pr)
        pr = r
        box.append(255 if b is None else names.index(b))
        q = pd if b is None else round(d / 100 / UNIT)
        dist.append(q - pd)
        pd = q
    ray = np.array(ray, np.uint16)
    dist = np.array(dist, np.int32)
    zig = ((dist << 1) ^ (dist >> 31)).astype(np.uint16)
    parts = [(ray & 255), (ray >> 8), np.array(box, np.uint16), (zig & 255), (zig >> 8)]
    return b"".join(p.astype(np.uint8).tobytes() for p in parts)


def body(a, out):
    lash = ["--set", "citadel_hero_testing_dummy_target 31", "--set", "citadel_breakable_prop_breakable_enabled 0"]
    runs = {}
    for name, pak in (("game", None), ("again", None), ("head", a.bigger_head), ("hand", a.no_hand)):
        d = out / name
        if not a.kept:
            play(a.magician, d, body_script(), *lash, *(["--pak", pak] if pak else []))
        runs[name], rays = scans(d / "ticks.jsonl")
    game = runs["game"]
    names = sorted({b for _, _, h in game for b, _ in h.values()})
    counts, rows = [], []
    for f, (_, _, hits) in enumerate(game):
        for v in range(len(VIEWS)):
            mine = sorted((r, *hits[v, r]) for vv, r in hits if vv == v)
            counts.append(len(mine))
            rows += [(f, v, r, b, d) for r, b, d in mine]
    head = {"names": names, "frames": len(game), "every": EVERY, "step": STEP, "unit": UNIT,
            "rays": rays // len(game), "middle": MIDDLE, "half": HALF, "reach": REACH, "views": [[[round(x, 5) for x in d] for d in v[1:]] for v in VIEWS],
            "acts": [[n, s] for n, _, _, s in ACTS], "origins": [[round(x, 1) for x in o] for _, o, _ in game], "runs": {}}
    parts = [np.array(counts, "<u2").tobytes(), planes(rows, names)]
    total = len(rows)
    for name in ("again", "head", "hand"):
        cnt, diff, apart = [], [], 0
        for f, ((_, _, x), (_, _, y)) in enumerate(zip(game, runs[name])):
            for v in range(len(VIEWS)):
                k = sorted(r for vv, r in {q for q in x.keys() | y.keys() if x.get(q) != y.get(q)} if vv == v)
                cnt.append(len(k))
                diff += [(f, v, r, *(y.get((v, r)) or (None, 0))) for r in k]
            apart += any(cnt[-len(VIEWS):])
        head["runs"][name] = {"differ": len(diff), "moments": apart}
        if name != "again":
            parts += [np.array(cnt, "<u2").tobytes(), planes(diff, names)]
    h = json.dumps(head, separators=(",", ":")).encode()
    h += b" " * (-len(h) % 4)
    raw = len(h).to_bytes(4, "little") + h + b"".join(parts)
    (DATA / "body.bin.gz").write_bytes(gzip.compress(raw, 9, mtime=0))
    print(f"body.bin.gz: {(DATA / 'body.bin.gz').stat().st_size:,} bytes, {len(raw):,} unpacked")
    facts(out / "game", key="body", rays=rays, hits=total, scans=len(game), **{k: v["differ"] for k, v in head["runs"].items()})


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("what", choices=("city", "body"))
    ap.add_argument("--magician", default="magician")
    ap.add_argument("--bigger-head", metavar="PAK")
    ap.add_argument("--no-hand", metavar="PAK")
    ap.add_argument("--out", help="where the server's records go (default: a temporary folder)")
    ap.add_argument("--from", dest="kept", help="a folder of records kept with --out")
    a = ap.parse_args()
    if a.what == "body" and not a.kept and not (a.bigger_head and a.no_hand):
        sys.exit("body: --bigger-head and --no-hand, the two broken copies")
    with tempfile.TemporaryDirectory() as t:
        (city if a.what == "city" else body)(a, Path(a.kept or a.out or t))


if __name__ == "__main__":
    main()
