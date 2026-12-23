"""Hold a tool's answers, and the paks it makes, against the labels of this set.

    python score.py --blind DIR              put the downloads in DIR under random numbers, with an answers.json to fill in
    python score.py DIR/answers.json         the score, and every answer that differs
    python score.py --fixed OUT --key DIR    the paks your tool would install, held against the mod's real files

    --split dev|test    only those cases (the index says which are which)
    --by case           a line for each kind of case instead of each group
    --with-crashers     for --blind: also the case that is expected to crash the game. It is left out without this
    --link              for --blind: hard links instead of copies. Quick, but a tool that writes into them changes the set

answers.json has an entry for each case, by its number from --blind or by its id. An answer is one of

    "install"   "install-with-warning"   "clean-up-and-install"   "refuse"

To be scored on what is wrong too, answer {"manager": "refuse", "fault": "cut-short"}. The words are in SCHEMA.md, null is
for nothing wrong, and a list is for more than one: it has to have the main fault and nothing that isn't there.

Of two mods, "wins" can say which one the game takes where both have a file: {"manager": ..., "wins": "first"}, or
"second", or null when neither does.

For --fixed, put what belongs in the addons folder in OUT/001, OUT/002 and so on, or without --key in OUT/<id of the case>.
Leave a folder empty or out when your tool refused. Every file in every pak is compared, with its checksum and the pak's
size, and anything beside the paks counts against it. Only maps/ui/hero_prefabs is left alone, where some mods put a scene.

What the numbers stand for is in DIR.key.json, beside DIR. Keep it from the tool. The exit code is 0 only when everything
is good.
"""
import argparse
import hashlib
import json
import os
import pathlib
import random
import re
import shutil
import struct
import sys
import zlib

HERE = pathlib.Path(__file__).resolve().parent
ANSWERS = ("install", "install-with-warning", "clean-up-and-install", "refuse")


def once(pairs):
    found = dict(pairs)
    if len(found) != len(pairs):
        names = [k for k, _ in pairs]
        raise ValueError("%r is in it twice" % next(k for k in names if names.count(k) > 1))
    return found


def read(path):
    try:
        found = json.loads(pathlib.Path(path).read_text(encoding="utf-8-sig"), object_pairs_hook=once)
    except OSError as e:
        sys.exit("%s: %s" % (path, e.strerror))
    except (ValueError, RecursionError) as e:
        sys.exit("%s can't be read as JSON: %s" % (path, e))
    if not isinstance(found, dict):
        sys.exit("%s: an object of cases and answers goes here, {\"001\": \"install\"}" % path)
    return found


def cases(split):
    return [c for c in read(HERE / "index.json")["cases"] if split in (None, c["split"])]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            h.update(block)
    return h.hexdigest()


def key_of(folder):
    return folder.with_name(folder.name + ".key.json")


def blind(a):
    into = a.blind.resolve()
    if into.exists() and any(into.iterdir()):
        sys.exit("%s has files in it: give an empty folder" % into)
    chosen = [c for c in cases(a.split) if a.with_crashers or c["effect"] != "game-stops"]
    files = {d["file"]: d["sha256"] for c in chosen for d in c["downloads"]}
    missing = [f for f in files if not (HERE / f).is_file()]
    if missing:
        sys.exit("%d of the %d downloads are not in %s (%s is the first). The repository holds only the labels: its README says how to get the downloads, and then use the score.py that is with them" % (len(missing), len(files), HERE, missing[0]))
    wrong = [f for f, sha in files.items() if sha256(HERE / f) != sha]
    if wrong:
        sys.exit("%s is not the file its label is about: make the set again" % wrong[0])
    random.SystemRandom().shuffle(chosen)
    key = {}
    for n, c in enumerate(chosen, 1):
        key["%03d" % n] = c["id"]
        for i, d in enumerate(c["downloads"], 1):
            to = into / ("%03d" % n) / ("download-%d%s" % (i, pathlib.Path(d["file"]).suffix))
            to.parent.mkdir(parents=True, exist_ok=True)
            (os.link if a.link else shutil.copyfile)(HERE / d["file"], to)
    (into / "answers.json").write_text(json.dumps(dict.fromkeys(key, ""), indent=2) + "\n", encoding="utf-8")
    key_of(into).write_text(json.dumps(key, indent=2) + "\n", encoding="utf-8")
    print("%d cases -> %s\nwhat they are -> %s" % (len(key), into, key_of(into)))
    if not a.with_crashers:
        print("The case that can crash the game is not among them (--with-crashers).")


def key_beside(folder):
    key = key_of(folder.resolve())
    return read(key) if key.is_file() else {}


def answer(where, value, faults):
    """The answer as {"manager": word} and, when it was given, {"fault": the words in a list}."""
    value = value if isinstance(value, dict) else {"manager": value}
    odd = sorted(set(value) - {"manager", "fault", "wins"})
    if odd:
        sys.exit("%s has %r in it. An answer has \"manager\" and, if you like, \"fault\" and \"wins\"" % (where, odd[0]))
    said = value.get("manager")
    if said not in (None, "", *ANSWERS):
        sys.exit("%s is answered %r. The answers are %s" % (where, said, ", ".join(ANSWERS)))
    out = {"manager": said or None}
    if "fault" in value:
        named = value["fault"]
        named = named if isinstance(named, list) else [] if named is None else [named]
        for f in named:
            if not isinstance(f, str) or f not in faults:
                sys.exit("%s has the fault %r, which is not a word from SCHEMA.md. Nothing wrong is null" % (where, f))
        out["fault"] = named
    if "wins" in value:
        if value["wins"] not in (None, "first", "second"):
            sys.exit("%s has %r for \"wins\". It is first, second or null" % (where, value["wins"]))
        out["wins"] = value["wins"]
    return out


def score(a):
    chosen = cases(a.split)
    everything = cases(None)
    ids = {c["id"] for c in everything}
    faults = set(re.findall(r"^\| `([a-z-]+)` \|", (HERE / "SCHEMA.md").read_text(encoding="utf-8").split("| `fault` |")[1].split("\n\n")[0], re.M))
    key = key_beside(a.answers.resolve().parent)
    if key:
        chosen = [c for c in chosen if c["id"] in key.values()]
    answers = {}
    for name, value in read(a.answers).items():
        case = key.get(name, name)
        if case not in ids:
            sys.exit("%s: no case is called %s" % (a.answers, name))
        if case in answers:
            sys.exit("%s: %s is answered twice, by its number and by its id" % (a.answers, case))
        answers[case] = answer("%s: %s" % (a.answers, name), value, faults)
    rows, wrong, let, turned, silent, pairs, picked = {}, [], 0, 0, 0, 0, 0
    with_faults = any("fault" in v for v in answers.values())
    for c in chosen:
        v = answers.get(c["id"], {"manager": None})
        said, good = v["manager"], [c["manager"], *c["also_fine"]]
        main = [c["fault"]] if c["fault"] else []
        named = "fault" in v and set(main) <= set(v["fault"]) <= {*main, *c["also_wrong"]}
        if "wins" in v and len(c["downloads"]) == 2:
            real = None if c["wins"] is None else "first" if c["wins"] == c["mods"][0] else "second"
            pairs += 1
            picked += v["wins"] == real
            if v["wins"] != real:
                wrong.append("%s: %s wins, not %s" % (c["id"], real or "neither", v["wins"] or "neither"))
        row = rows.setdefault(c["case" if a.by == "case" else "group"], [0, 0, 0, 0])
        row[0] += 1
        row[1] += said == c["manager"]
        row[2] += said in good
        row[3] += named
        if not said:
            silent += 1
            wrong.append("%s: no answer, and it is %s" % (c["id"], c["manager"]))
        elif said not in good:
            wrong.append("%s: %s, and it is %s" % (c["id"], said, " or ".join(good)))
            let += c["manager"] == "refuse"
            turned += said == "refuse"
        elif with_faults and not named:
            wrong.append("%s: the fault is %s, not %s" % (c["id"], c["fault"] or "nothing", ", ".join(v.get("fault") or []) or "nothing"))
    n = max(len(chosen), 1)
    line = "%-26s %9s %9s" + ("%9s" if with_faults else "%.0s")
    print(line % (a.by, "best", "good", "fault"))
    for name, r in [*rows.items(), ("all", [sum(x) for x in zip(*rows.values())] or [0] * 4)]:
        print(line % (name, "%d/%d" % (r[1], r[0]), "%d/%d" % (r[2], r[0]), "%d/%d" % (r[3], r[0])))
    print("\nWith the same answer every time you would get")
    for w in ANSWERS:
        print("  %-24s %3d%% best %3d%% good" % (w, 100 * sum(c["manager"] == w for c in chosen) // n, 100 * sum(w in (c["manager"], *c["also_fine"]) for c in chosen) // n))
    if pairs:
        print("\nwhich of two mods wins: %d/%d" % (picked, pairs))
    print("\ninstalled, and should have been refused: %d\nrefused, and should have been installed: %d\nnot answered: %d" % (let, turned, silent))
    print("\n" + "\n".join(wrong) if wrong else "\nEvery answer is good.")
    return bool(wrong)


def files_of(pak, checksums=True):
    """{path: SHA-256} of every file in a pak, with the numbered parts beside it. An error when it can't be read whole, or
    says something about itself that isn't so."""
    data = pak.read_bytes()
    magic, version, tree = struct.unpack_from("<III", data)
    if magic != 0x55AA1234 or version not in (1, 2):
        raise ValueError("not a VPK")
    at, parts, found, end_of = 12 if version == 1 else 28, {}, {}, {}
    body = at + tree

    def word():
        nonlocal at
        end = data.index(b"\0", at)
        text, at = data[at:end].decode("utf-8"), end + 1
        return text

    while ext := word():
        while folder := word():
            while name := word():
                crc, early, part, start, size, _ = struct.unpack_from("<IHHIIH", data, at)
                at += 18
                head, at = data[at:at + early], at + early
                if part == 0x7FFF:
                    rest = data[body + start:body + start + size]
                else:
                    if part not in parts:
                        parts[part] = pak.with_name("%s_%03d.vpk" % (pak.name[:-8], part)).read_bytes()
                    rest = parts[part][start:start + size]
                if len(rest) != size:
                    raise ValueError("%s runs past the end" % name)
                if checksums and zlib.crc32(head + rest) != crc:
                    raise ValueError("the checksum it gives for %s is not the file's" % name)
                end_of[part] = max(end_of.get(part, 0), start + size)
                path = "%s%s%s" % ("" if folder == " " else folder + "/", "" if name == " " else name, "" if ext == " " else "." + ext)
                found[path] = hashlib.sha256(head + rest).hexdigest()
    # a version 2 header gives the size of the data, and of the checksums and signature that can come after it
    after = sum(struct.unpack_from("<IIII", data, 12)) if version == 2 else end_of.get(0x7FFF, 0)
    if at != body or len(data) != body + after or end_of.get(0x7FFF, 0) > (struct.unpack_from("<I", data, 12)[0] if version == 2 else after):
        raise ValueError("its size is not the one its header gives")
    return found


REFUSED = "refused"


def held(folder, case):
    """What is wrong with what a tool left in `folder`, or None. REFUSED: nothing came out, and that is only good enough."""
    label = read(HERE / case["id"] / "case.json")
    want = label["truth"]["result"]
    here = [p for p in folder.rglob("*") if p.is_file()] if folder.is_dir() else []
    here = [p for p in here if not p.relative_to(folder).as_posix().lower().startswith("maps/ui/hero_prefabs/")]
    paks = sorted(p for p in here if p.parent == folder and p.suffix.lower() == ".vpk" and not re.search(r"_\d{3}\.vpk$", p.name, re.I))
    if not here:
        return None if case["manager"] == "refuse" else REFUSED if "refuse" in case["also_fine"] else "nothing came out"
    parts = [p for p in here if p.parent == folder and any(re.fullmatch(re.escape(k.name[:-8]) + r"_\d{3}\.vpk", p.name, re.I) for k in paks)]
    stray = sorted(set(here) - set(paks) - set(parts))
    if stray:
        return "%s does not belong in the addons folder" % stray[0].relative_to(folder).as_posix()
    if want is None:
        return "a pak came out of a download with no good one in it"
    left = {m: read(HERE / m / "files.json")["files"] for m in want}
    for pak in paks:
        if not re.fullmatch(r"pak(0[1-9]|[1-9]\d)_dir\.vpk", pak.name, re.I):
            return "%s has a name the game leaves alone" % pak.name
        try:
            # where the checksum is what is wrong, the pak is good as it is
            files = files_of(pak, case["fault"] != "checksum")
        except (OSError, ValueError, struct.error) as e:
            return "%s can't be read: %s" % (pak.name, e)
        # what was added to the pak on purpose, and does no harm, may stay
        spare = {p for p in files if p.lower() in {x.lower() for x in label["paths"]}} if case["group"] == "harmless" else set()
        differ = {m: sorted(p for p in {*files, *real} if files.get(p) != real.get(p) and not (p in spare and p not in real)) for m, real in left.items()}
        match = next((m for m, d in differ.items() if not d), None)
        if match is None:
            if not left:
                return "%s is one more than there should be" % pak.name
            near = min(differ.values(), key=len)
            return "%s%s in %s: not as the mod has it" % (near[0], " and %d more" % (len(near) - 1) if len(near) > 1 else "", pak.name)
        # a second copy of a mod may stay beside the first
        if case["case"] == "same-mod-twice" and len(paks) == 2:
            return None if files_of(paks[0]) == files_of(paks[1]) else "the two copies differ"
        del left[match]
    return "%s did not come out" % " and ".join(left) if left else None


def fixed(a):
    key = key_beside(a.key) if a.key else {}
    by_id = {c["id"]: c for c in cases(a.split)}
    chosen = {n: by_id[i] for n, i in (key or {i: i for i in by_id}).items() if i in by_id}
    # the player has to pick one of two mods: there is nothing to hold it against
    picks = [n for n, c in chosen.items() if c["fault"] in ("shared-path", "unused-file")]
    for n in picks:
        del chosen[n]
    if not a.fixed.is_dir():
        sys.exit("%s is not a folder" % a.fixed)
    if not key and any(re.fullmatch(r"\d{3}", p.name) for p in a.fixed.iterdir()):
        sys.exit("%s has numbered folders in it: say what the numbers are with --key and the folder that --blind made" % a.fixed)
    rows, wrong = {}, []
    for n, c in chosen.items():
        bad = held(a.fixed / n, c)
        row = rows.setdefault(c["case" if a.by == "case" else "group"], [0, 0, 0])
        row[0] += 1
        row[1] += bad is None
        row[2] += bad is REFUSED
        if bad and bad is not REFUSED:
            wrong.append("%s: %s" % (c["id"], bad))
    print("%-26s %9s %9s" % (a.by, "right", "refused"))
    for name, r in [*rows.items(), ("all", [sum(x) for x in zip(*rows.values())] or [0] * 3)]:
        print("%-26s %9s %9d" % (name, "%d/%d" % (r[1], r[0]), r[2]))
    print("\nrefused: turning it away is good enough, and most of the mod could have been installed")
    print("A tool that puts out nothing at all has %d right." % sum(c["manager"] == "refuse" for c in chosen.values()))
    if picks:
        print("Not compared, as the player has to pick one of two mods: %d" % len(picks))
    print("\n" + "\n".join(wrong) if wrong else "\nEvery pak that came out is the right one.")
    return bool(wrong)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter, usage=argparse.SUPPRESS)
    p.add_argument("answers", nargs="?", type=pathlib.Path)
    p.add_argument("--blind", type=pathlib.Path, metavar="DIR")
    p.add_argument("--fixed", type=pathlib.Path, metavar="OUT")
    p.add_argument("--key", type=pathlib.Path, metavar="DIR", help="the folder --blind made")
    p.add_argument("--split", choices=("dev", "test"))
    p.add_argument("--by", choices=("group", "case"), default="group")
    p.add_argument("--with-crashers", action="store_true")
    p.add_argument("--link", action="store_true")
    a = p.parse_args()
    if sum(map(bool, (a.blind, a.answers, a.fixed))) != 1:
        p.error("give an answers.json, --blind DIR or --fixed OUT")
    if a.key and not key_of(a.key.resolve()).is_file():
        p.error("%s is not there: --key wants the folder that --blind made" % key_of(a.key.resolve()))
    sys.exit(blind(a) if a.blind else fixed(a) if a.fixed else score(a))
