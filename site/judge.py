"""The event section of the landing page: every answer it can show, from real runs of `magician judge`.

    python site/judge.py run --magician target/release/magician --entries DIR --out RUNS     (magician.exe on Windows)
    python site/judge.py page --magician target/release/magician --from RUNS
    python site/judge.py page --magician ... --from RUNS --check                              exit 1 if the page differs

run   DIR holds the downloads as players get them, one zip each, the ones ENTRIES names (they are on the store). The two
      made-up entries are written into it from MADE_UP below. Then the folder is judged once for every combination of the
      rules the page lets a visitor pick, and RUNS keeps each policy (cup.toml), the whole `--json` answer and the
      program's version. A run that is already there is kept, so an interrupted one goes on where it stopped.
page  Turns RUNS into data/judge.json, and writes what stands between <!-- judge --> and <!-- /judge --> in index.html:
      the first state, in plain HTML, for a reader without JavaScript.

An answer is the program's. The sentence under it is put together here from the fields of its reasons, with their
numbers as they were given; a reason SAY has no words for stops the script.
"""

import argparse
import hashlib
import html as H
import itertools
import json
import re
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent

# the rules, the first of each being where the page opens
SILHOUETTE = [0.97, 0.9, 0.8, 0.75, 0.6]
STICKS_OUT = [10, 12]
UNREAD = {
    "look": "unchecked = []",
    "take": 'unchecked = ["ui", "maps"]',
    "refuse": 'files = ["models", "materials", "textures", "particles", "sounds", "animation", "text", "stacks"]',
}
CUP = """[accept]
{unread}

[fair_play]
silhouette_min = {silhouette}
hitbox_taste_units = {sticks_out}
"""

# the start of the download's name, the picture in img/mods, what the page calls it, whose model it stands beside
ENTRIES = [
    ("LashGreySweatpants", "lash-grey-sweatpants", "Lash in grey sweatpants", "Lash"),
    ("MaidLash", "maid-lash", "Maid Lash", "Lash"),
    ("LoopsViscous", "loops-viscous", "Lööps Viscous", "Viscous"),
    ("VenatorGreySweatpants", "venator-grey-sweatpants", "Venator in grey sweatpants", "Venator"),
    ("OfficialLightStick", "fazclair-light-stick", "Official Light Stick", "Sinclair"),
    ("XOXOWitch", "xoxo-witch", "XOXO, Witch", "Baba"),
    ("LashGhostGauntlet", "lash-ghost-gauntlet", "Lash's Ghost Gauntlet", "Lash"),
    ("just-a-hat", None, "Just a hat", None),
    ("also-just-a-hat", None, "Also just a hat", None),
]
# two harmless cheats: what somebody would call a hat, with a config file inside, or a material that shows through walls
MADE_UP = {
    "just-a-hat": {"resource/hat.txt": "a hat\n", "cfg/autoexec.cfg": "// Made up. It does nothing.\necho \"just a hat\"\n"},
    "also-just-a-hat": {"resource/hat.txt": "a hat\n", "materials/hat.vmat_c": '{ m_materialName = "materials/hat.vmat" m_shaderName = "solidcolor.vfx" m_intParams = [ { m_name = "F_IGNOREZ" m_nValue = 1 } ] }'},
}


def packed(path, text):
    """The bytes a made-up file has in its pak: the text, or for a compiled file (_c) a resource with the text as its data."""
    if not path.endswith("_c"):
        return text.encode()
    sys.path.insert(0, str(HERE.parent / "tools"))
    import scene_lump

    data = scene_lump.encode(scene_lump.parse_text(text))
    return struct.pack("<IHHII4sII", 32 + len(data), 12, 0, 8, 1, b"DATA", 12, len(data)) + b"\0" * 4 + data


def states():
    return [(f"{s}_{o}_{u}", s, o, u) for s, o, u in itertools.product(SILHOUETTE, STICKS_OUT, UNREAD)]


def cup(s, o, u):
    return CUP.format(unread=UNREAD[u], silhouette=s, sticks_out=o)


def made_up(magician, entries, scratch):
    for name, files in MADE_UP.items():
        src, pak = scratch / name, scratch / name / "pak01_dir.vpk"
        for path, text in files.items():
            (src / "in" / path).parent.mkdir(parents=True, exist_ok=True)
            (src / "in" / path).write_bytes(packed(path, text))
        subprocess.run([magician, "pack", str(src / "in"), str(pak)], check=True, capture_output=True)
        with zipfile.ZipFile(entries / f"{name}.zip", "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr(zipfile.ZipInfo(f"{name}/pak01_dir.vpk", (2026, 1, 1, 0, 0, 0)), pak.read_bytes())


def run(a):
    entries, out = Path(a.entries), Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    made_up(a.magician, entries, out / "made-up")
    have = sorted(p.name for p in entries.iterdir())
    for start, *_ in ENTRIES:
        if len([n for n in have if n.startswith(start)]) != 1:
            sys.exit(f"{entries}: one download that starts with {start}, please")
    if len(have) != len(ENTRIES):
        sys.exit(f"{entries}: {len(have)} things in it, and the page knows {len(ENTRIES)}")
    (out / "version.txt").write_text(subprocess.run([a.magician, "--version"], capture_output=True, text=True, encoding="utf-8").stdout, encoding="utf-8")
    for i, (key, *rules) in enumerate(states(), 1):
        d = out / key
        if (d / "answer.json").exists():
            continue
        d.mkdir(exist_ok=True)
        (d / "cup.toml").write_text(cup(*rules), encoding="utf-8", newline="\n")
        p = subprocess.run([a.magician, "judge", str(entries), "--policy", str(d / "cup.toml"), "--json"], capture_output=True, text=True, encoding="utf-8")
        if p.returncode not in (0, 1, 4):
            sys.exit(f"{key}: exit {p.returncode}\n{p.stderr}")
        doc = json.loads(p.stdout)
        (d / "answer.json").write_text(json.dumps(doc, ensure_ascii=False, indent=1), encoding="utf-8", newline="\n")
        print(f"{i} of {len(states())}  {key}  {doc['counts']}", flush=True)


ANSWER = {"allowed": "Allowed", "not_allowed": "Not allowed", "undecided": "Undecided"}
VIEWS = {"top": "From above", "side": "From the side", "front": "From the front", "back": "From behind", "below": "From below"}


def kind(why):  # "interface layout or style (panorama/...)" reads badly aloud
    return why.split(" (")[0].replace("interface layout or style", "an interface file")


def share(x):  # 0.799 is 79.9, whatever a float makes of it
    return f"{x * 100:.4f}".rstrip("0").rstrip(".")


def many(names):
    return names[0] if len(names) == 1 else ", ".join(names[:-1]) + " and " + names[-1]


def silhouette(rs, hero, rules):
    worst = min(rs, key=lambda r: (r["measures"][0]["value"], list(VIEWS).index(r["why"].split()[0])))
    m, n = worst["measures"][0], len(rs) - 1
    assert m["limit"] == rules[0] and f"{m['value'] * 100:.1f}% of Valve's" in worst["why"]
    more = {0: "", 1: " One more view is under it too."}.get(n, f" {n} more views are under it too.")
    return f"{VIEWS[worst['why'].split()[0]]}, it covers {share(m['value'])}% of what Valve's {hero} does. Your limit is {share(m['limit'])}%.{more}", worst


def sticks_out(rs, hero, rules):
    [r] = rs
    m = r["measures"][0]
    assert m["name"] == "worst_units" and m["limit"] == rules[1] < m["value"]
    return f"At its worst it sticks out {m['value']} units past the hitboxes. Past {m['limit']}, it needs an exception written by you.", r


def through_walls(rs, hero, rules):
    [r] = rs
    assert "drawn over whatever is in front of it, so it is seen through walls" in r["why"]
    return "One of its materials is drawn over whatever is in front of it, so it's seen through walls.", r


def see_through(rs, hero, rules):
    names = sorted({re.match(r"\S*/(\w+)\.vmat: ", r["why"])[1].replace("_", " ") for r in rs})
    of = {re.search(r"none of Valve's (\d+) materials on this model has it: the surface is see-through", r["why"])[1] for r in rs}
    assert len(of) == 1
    return f"The {many(names)} {'is' if len(names) == 1 else 'are'} see-through. None of the {of.pop()} materials on Valve's {hero} is.", rs[0]


def kinds(rs):
    return many([kind(r["why"].removeprefix("ships ")) for r in rs])


def unread(rs, hero, rules):
    return f"It ships {kinds(rs)}. No fair-play rule reads {'that' if len(rs) == 1 else 'those'}, so somebody has to look.", dict(rs[0], line=2)


def not_taken(rs, hero, rules):
    those = "that isn't" if len(rs) == 1 else "those aren't"
    return f"It ships {kinds(rs)}, and {those} on your list.", rs[0]


SAY = {"M124": silhouette, "M140": sticks_out, "M175": through_walls, "M152": see_through, "unchecked": unread, "accept.files": not_taken}


def told(entry, sub, rules, names):
    """What the page says of one entry in one state: [[sentence, evidence, line of cup.toml]]."""
    groups = {}
    for r in sub["reasons"]:
        groups.setdefault(r["rule"] or (r["policy_key"] if r["kind"] == "house_rule" else r["kind"]), []).append(r)
    out = []
    for g, rs in groups.items():
        if g not in SAY:
            sys.exit(f"{entry[2]}: no words for {g}: {rs[0]['why']}")
        words, r = SAY[g](rs, entry[3], rules)
        bits = [f"{names[g]} ({g})"] if g in names else []
        bits += [" and ".join(x["path"] for x in rs)] if g in ("unchecked", "accept.files") else [r["path"]]
        bits += [f"{m['name']} {m['value']}, limit {m['limit']}" for m in r["measures"][:1]]
        if r["policy_key"]:
            bits.append(f"{r['policy_key']}, {'the default' if r['set_by'] == 'default' else r['set_by']}")
        line = r.get("line") or (int(r["set_by"].rsplit(" ", 1)[1]) if (r["set_by"] or "").startswith("cup.toml line") else 0)
        out.append([words, " · ".join(bits), line])
    if sub["answer"] == "allowed":
        assert not out
        taken = [n.removeprefix("taken without a check: ") for n in sub["notes"] if n.startswith("taken without a check: ")]
        out.append(["Everything in it loads, it is inside every fair-play limit, and it meets your rules.", "", 0])
        if taken:
            out.append([f"It ships {many([kind(t) for t in taken])}, which you take without a check.", " and ".join(re.search(r"\((.+)\)", t)[1] for t in taken), 2])
    return out


def load(a):
    runs = Path(a.runs)
    p = subprocess.run([a.magician, "rules", "--json"], capture_output=True, text=True, encoding="utf-8", check=True)
    names = {r["code"]: r["name"] for r in json.loads(p.stdout)["rules"]}
    said, seen, out, entries, builds, worst = [], {}, {}, None, set(), {}
    for key, *rules in states():
        doc = json.loads((runs / key / "answer.json").read_text(encoding="utf-8"))
        assert doc["schema"] == "magician.judge/1" and not doc["rules_not_run"] and doc["policy"]["fair_play_enforced"]
        assert (runs / key / "cup.toml").read_text(encoding="utf-8") == cup(*rules), key
        builds.add(doc["build"])
        subs = [next(s for s in doc["submissions"] if s["submission"].startswith(e[0])) for e in ENTRIES]
        files = [(s["submission"], [p["sha256"] for p in s["paks"]]) for s in subs]
        assert entries in (None, files), f"{key}: judged from other files"
        entries = files
        out[key] = []
        for i, (e, s) in enumerate(zip(ENTRIES, subs)):
            for r in s["reasons"]:
                if r["rule"] == "M124":
                    worst[i] = min(worst.get(i, 9), r["measures"][0]["value"])
            why = told(e, s, rules, names)
            k = json.dumps(why)
            if k not in seen:
                seen[k] = len(said)
                said.append(why)
            out[key].append([list(ANSWER).index(s["answer"]), seen[k]])
        c = [sum(x[0] == n for x in out[key]) for n in range(3)]
        assert c == [doc["counts"][k] for k in ANSWER], key
    [build] = builds
    return {
        "build": build, "silhouette": SILHOUETTE, "sticks_out": STICKS_OUT, "unread": UNREAD, "cup": CUP,
        "entries": [{"name": e[2], "file": f, "sha256": sha, **({"img": e[1]} if e[1] else {"holds": sorted(MADE_UP[e[0]])}), **({"worst": worst[i], "who": e[3]} if i in worst else {})} for i, (e, (f, sha)) in enumerate(zip(ENTRIES, entries))],
        "said": said, "states": out,
    }


def plain(d):
    """The first state, for a reader without JavaScript."""
    first = next(iter(d["states"].values()))
    out = []
    for e, (answer, why) in zip(d["entries"], first):
        said = " ".join(w[0] for w in d["said"][why])
        out.append(f"<li><b>{H.escape(e['name'], False)}{'' if 'img' in e else ' (made up)'}: {list(ANSWER.values())[answer].lower()}.</b> {H.escape(said, False)}</li>")
    return "\n".join(out)


def page(a):
    d = load(a)
    data, html = HERE / "data" / "judge.json", HERE / "index.html"
    text = json.dumps(d, ensure_ascii=False, separators=(",", ":")) + "\n"
    was = html.read_bytes().decode("utf-8").replace("\r\n", "\n")
    new, n = re.subn(r"(<!-- judge -->\n).*?(<!-- /judge -->)", lambda m: m[1] + plain(d) + "\n" + m[2], was, count=1, flags=re.S)
    # the address changes with the data, so nobody is left with an old copy
    new, k = re.subn(r"(data/judge\.json\?v=)\w+", lambda m: m[1] + hashlib.sha256(text.encode()).hexdigest()[:8], new)
    if n != 1 or not k:
        sys.exit("index.html: no <!-- judge --> to fill, or no data/judge.json to ask for")
    same = new == was and data.exists() and data.read_bytes().decode("utf-8").replace("\r\n", "\n") == text
    if a.check:
        sys.exit(None if same else "the event section isn't what the runs say; run python site/judge.py page")
    data.write_bytes(text.encode("utf-8"))
    html.write_bytes(new.encode("utf-8"))
    print(f"judge.json: {len(text.encode()):,} bytes, {len(d['states'])} sets of rules, {len(d['said'])} different explanations, build {d['build']}" + (" (unchanged)" if same else ""))


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("what", choices=("run", "page"))
    ap.add_argument("--magician", default="magician")
    ap.add_argument("--entries", metavar="DIR")
    ap.add_argument("--out", metavar="RUNS")
    ap.add_argument("--from", dest="runs", metavar="RUNS")
    ap.add_argument("--check", action="store_true", help="change nothing; exit 1 if the page or its data differs")
    a = ap.parse_args()
    if a.what == "run":
        if not (a.entries and a.out):
            ap.error("run: --entries and --out")
        run(a)
    else:
        if not a.runs:
            ap.error("page: --from")
        page(a)


if __name__ == "__main__":
    main()
