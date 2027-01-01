"""Patch day in game, in one command: every mod that needs a re-prove gets its pass, and one report says where to look.

    python -I reprove.py [--mod DIR|mod.toml]... [--out DIR] [--skip-vanilla] [--solo] [--full] [--plan] [--json]
    python -I reprove.py accept <pass dir>

It starts with `magician patchday --capture --json`. Without --mod it uses the mods patchday selects for re-proof.
The check captures a missing baseline and must succeed before any games are planned, including with --mod or
--full. Then, holding the game seat only while a game is up:

  1. the vanilla logs this build lacks, one for each hero and map, all in one game: every mod of that hero and map
     out, only the scenarios the build's baseline was not yet played with, nothing filmed (a baseline is a log, not
     pictures), the log added to the baseline, the paks put back exactly;
  2. the mods' passes (mod_session.py qa: the [ingame] pass list, contact sheets, crash dumps, warnings), in as few
     games as the heroes allow: mods for different heroes whose paks are the installed ones share a game
     (mod_session.py group), each with its own pass folder and its own part of the log; the rest get one each;
  3. each pass's console warnings against its hero's baseline (logdiff.py).

--solo gives every mod a game of its own, as before.

Each mod gets the short check or the whole pass. The short check is its mod.toml's [ingame] quick list (the angles
and a motion clip), filmed in game and looked at like any pass, and it is run when the update touched nothing under
the mod: patchday reads its installed bytes as proven on an earlier build, finds every one of its paks `ok` (no
original it replaces, stock file it leans on, rig or graph parameter changed since that proof, nothing broken),
nothing it replaces gone, the hero's data keeping every name a skin leans on, and the engine keeping what draws,
animates or loads a skin (the shader archives, the material, render, scene, mesh, animation, particle and resource
systems: an update that changes only the game's code, as most do, keeps them). Anything else, or a mod with no quick
list, is the whole pass ([ingame] pass). --full gives every mod the whole pass. The plan, the report and the pass's index.md say which each got and why.

Passes are kept under <reference>\\work\\passes\\<slug>\\<build>-<date>-<time>\\ (or under --out). The report
(reprove-<build>-<date>-<time>.md and .json beside them) gives each mod one of three states (--json also prints the .json document, alone, on stdout; everything else then
goes to stderr):

    ready    every scenario ran and the mod adds no warning over vanilla on this build
    look     it ran, and it adds warnings or they could not be compared: the report says which
    failed   a scenario failed, the game crashed, or the session could not run

None of the three proves a mod: the pictures are not judged here (docs/PATCH-DAY.md, "Why stills are not compared").
A person or an agent looks at the contact sheets; `look` says what to read first. Then `reprove.py accept <pass dir>`
records it: it checks the pass is a whole one, filmed on the installed build with the paks that are installed now,
runs `magician prove <mod.toml> --evidence <pass dir>` (the proof is recorded against the installed paks' bytes, with
the pass's index.md hashed as its evidence), and leaves an ACCEPTED note in the pass folder.

--plan says what would run (which mods, whether a vanilla pass is needed, which scenarios, where to) and launches
nothing. A mod whose packages are absent or different, or whose scenarios are missing or invalid, fails planning
before a game is launched for it. --plan exits 1 if any mod cannot run.

A vanilla pass that does not put the install back stops the whole run: nothing else is launched on an install that
is not as it was.

Exit codes: 0 every mod ready, 4 at least one to look at, 1 at least one failed, 2 usage, 3 the seat is someone else's.
"""
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import clihelp  # noqa: E402
import gamepaths  # noqa: E402
import logdiff  # noqa: E402
import mod_session as S  # noqa: E402
import walk  # noqa: E402

MARK = "ACCEPTED"


def say(*a):
    print("reprove:", *a, flush=True)


def passes_root(out=None):
    return os.path.abspath(out) if out else gamepaths.work("passes")


def pass_dir(root, slug, build, stamp, vanilla=False):
    return os.path.join(root, slug, f"{build}-{stamp}" + ("-vanilla" if vanilla else ""))


def patchday_doc(tomls=(), cwd=None):
    """Read the patch-day verdict before planning any games."""
    cmd = [S.magician_exe(), "patchday", "--capture", "--json", *[a for t in tomls for a in ("--mod", t)]]
    try:
        r = subprocess.run(cmd, capture_output=True, encoding="utf-8", cwd=cwd)
    except (OSError, UnicodeError) as e:
        raise S.Stop(2, f"could not read the patchday verdict: {e}") from e
    try:
        doc = json.loads(r.stdout)
    except ValueError:
        doc = {}
    if not isinstance(doc, dict):
        doc = {}
    verdict = doc.get("verdict")
    if doc.get("schema") == "magician.patchday/1" and isinstance(verdict, dict):
        state = verdict.get("state")
        if state == "broken":
            n = verdict.get("problems", "?")
            raise S.Stop(1, f"patchday says BROKEN ({n} problem(s)): run `magician patchday` and fix that first")
        if (r.returncode, state) in ((0, "clear"), (4, "re-prove")):
            return doc
    detail = doc.get("error") or (r.stderr or r.stdout).strip()[-300:] or f"exit {r.returncode}"
    raise S.Stop(2, f"could not read a successful patchday verdict: {detail}")


def mods_to_reprove(cwd=None):
    """(mod.toml paths, patchday's document): the mods `magician patchday` says must be re-proven on the installed
    build. Nothing when it finds something BROKEN: a pass would film a broken mod."""
    doc = patchday_doc(cwd=cwd)
    want = set(doc["verdict"].get("reprove", []))
    return [m["path"] for m in doc.get("manifests", []) if m.get("slug") in want and m.get("installed")], doc


# The engine files that draw, animate or load a skin: an update that replaced one of them gets the whole pass. Most
# updates replace only the game's code (client.dll, server.dll, sometimes engine2.dll): 6868 to 6895 did nothing
# else, and 6909 to 6913 nothing more; 6897, 6899 and 6909 replaced the renderer, and 6909 the shaders too.
DRAWS = re.compile(r"shaders_|materialsystem|rendersystem|vfx_|scenesystem|meshsystem|animationsystem|particles\.dll"
                   r"|resourcesystem|worldrenderer", re.I)

# The hero data states that leave a skin's footing where it was (patchday: the file is the same, or it was edited and
# no name a skin leans on moved).
HERO_KEPT = (None, "unchanged", "names-unchanged")


def check_for(mod, doc, full=False):
    """("quick", why) when the short check will do, else ("full", why). The short check ([ingame] quick: the angles
    and a motion clip, filmed in game and looked at like any pass) is for an update that touched nothing under the
    mod: patchday read the installed bytes as proven on an earlier build, every one of its paks is `ok` (no original
    it replaces, stock file it leans on, rig or graph parameter changed since that proof; nothing broken), nothing it
    replaces is gone, the hero's data kept every name a skin leans on, and the engine kept everything that draws,
    animates or loads it (DRAWS: the game's own code may change, as it does in nearly every update). Anything else,
    or no patchday answer, is the whole pass."""
    if full:
        return "full", "--full"
    if not mod.get("quick"):
        return "full", "its mod.toml has no [ingame] quick list"
    if not doc:
        return "full", "patchday did not say what the update changed"
    man = next((m for m in doc.get("manifests", []) if m.get("slug") == mod["slug"]), None)
    if not man:
        return "full", "patchday did not read its mod.toml"
    if not man.get("proven"):
        return "full", "its installed bytes were never proven on an earlier build"
    if man.get("missing_targets"):
        return "full", "a file it replaces is gone from the game"
    hero = (man.get("hero_data") or {}).get("state")
    if hero not in HERO_KEPT:
        return "full", f"the hero's data changed ({hero})"
    paks = {m["owner"]: m for m in doc.get("mods", []) if m.get("owner") in mod["owners"]}
    if not paks:
        return "full", "patchday found none of its paks installed"
    moved = [f"{o} {m.get('state')}" for o, m in sorted(paks.items()) if m.get("state") != "ok"]
    if moved:
        return "full", "the update changed what it stands on: " + ", ".join(moved)
    eras = sorted({str(m.get("from")) for m in paks.values()})
    for era in eras:
        eng = next((e for e in doc.get("engine", []) if str(e.get("from")) == era), None)
        if eng is None or eng.get("state") == "unknown":
            return "full", f"no engine record from {era}: whether the renderer changed is not known"
        hit = [f for k in ("changed", "added", "removed") for f in eng.get(k, []) if DRAWS.search(f)]
        if hit:
            return "full", f"the update replaced what draws it since {era}: " + ", ".join(sorted(hit)[:4]) + (
                f" and {len(hit) - 4} more" if len(hit) > 4 else "")
    return "quick", f"nothing under it changed since {', '.join(eras)}, its last proof, and the renderer is the same"


def holder_for(mod, pipeline):
    """Whose name a mod's sessions take the seat under: the pipeline's when the caller named one for the whole run
    (MAGICIAN_GAME_HOLDER), else the mod's own. Each session is told it outright: mod_session.py leaves its holder
    in the environment, and the next mod's sessions would otherwise sit in the seat under the last mod's name."""
    return pipeline or mod["holder"] or mod["slug"]


def classify(f):
    """One mod's findings as (state, reasons). `f`: session_rc, runs [(name, rc)], dumps, base (None | exact bool),
    new_warnings (int | None)."""
    bad = []
    if f.get("session_rc"):
        bad.append(f"the session ended with code {f['session_rc']}")
    bad += [f"scenario {n} failed (code {rc})" for n, rc in f.get("runs", []) if rc]
    if f.get("dumps"):
        bad.append(f"{len(f['dumps'])} crash dump(s)")
    if not f.get("runs") and not bad:
        bad.append("no scenario ran")
    if bad:
        return "failed", bad
    look = []
    if f.get("base") is None:
        look.append("no vanilla baseline for this hero and map: warnings not compared")
    elif not f["base"]:
        look.append("the vanilla baseline is from an older build: what the update changed reads as the mod's")
    if f.get("uncovered"):
        look.append("the vanilla baseline was not played with " + ", ".join(f["uncovered"]) + ": their warnings read as the mod's")
    if f.get("new_warnings"):
        look.append(f"{f['new_warnings']} warning(s) vanilla does not print")
    return ("look", look) if look else ("ready", [])


def findings(pdir, build, slug):
    """Read a finished pass folder back: what ran, what crashed, what it adds over vanilla."""
    st = S.load(pdir)
    f = {"pass": pdir, "slug": slug, "mod": st.get("mod"), "runs": [(r["name"], r["rc"]) for r in st.get("runs", [])],
         "dumps": [], "base": None, "new_warnings": None, "sheets": [os.path.relpath(s, pdir) for s in S.sheets_list(pdir)]}
    index = os.path.join(pdir, "index.md")
    if os.path.isfile(index):
        text = open(index, encoding="utf-8").read()
        if "## CRASH DUMPS" in text:
            f["dumps"] = [line[2:] for line in text.split("## CRASH DUMPS", 1)[1].split("\n## ")[0].splitlines() if line.startswith("- ")]
    log = os.path.join(pdir, "console_full.log")
    scene = logdiff.scene_name(st.get("hero"), st.get("map"))
    base = logdiff.pick_base(build, scene)
    if base and os.path.isfile(log):
        f["base"] = base[2]
        f["uncovered"] = logdiff.uncovered(base[0], [n for n, _ in f["runs"]])
        theirs, ours = logdiff.warnings(base[0]), logdiff.warnings(log)
        f["new"] = sorted(k for k in ours if k not in theirs)
        f["new_warnings"] = len(f["new"])
    return f


def report(build, results, stamp):
    """The run as Markdown: one section a mod, worst first, each ending in the command that records it."""
    order = {"failed": 0, "look": 1, "ready": 2}
    out = [f"# Re-prove on build {build} ({stamp})", "",
           "Nothing here proves a mod: the pictures are not judged. Look at the contact sheets; `look` says what to read first.", ""]
    for r in sorted(results, key=lambda r: (order[r["state"]], r["slug"])):
        out += [f"## {r['slug']}: {r['state']}", ""]
        out += [f"- {x}" for x in r["reasons"]] or ["- every scenario ran and it adds no warning over vanilla on this build"]
        if r.get("check") == "quick":
            out.append(f"- the short check: {r['why']} (`--full` runs the whole pass)")
        elif r.get("check"):
            out.append(f"- the whole pass: {r['why']}")
        if r.get("pass"):
            out.append(f"- pass: {r['pass']} (index.md, {len(r.get('sheets', []))} contact sheet(s))")
        for k in r.get("new", [])[:12]:
            out.append(f"    new warning: {k[:200]}")
        if r["state"] != "failed" and r.get("pass"):
            out.append(f"- when it has been looked at: `python -I ingame\\reprove.py accept \"{r['pass']}\"`")
        out.append("")
    return "\n".join(out)


def held_files(pdir):
    """What the pass kept of the files it filmed, {(file, crc, owner)}, or None: `magician prove` reads the rest."""
    try:
        with open(os.path.join(pdir, "filmed.tsv"), encoding="utf-8") as f:
            rows = [line.rstrip("\r\n").split("\t") for line in f if line[:1].isdigit()]
    except FileNotFoundError:
        return None
    return {(r[4], r[5], r[3]) for r in rows if len(r) > 5}


def accept(pdir):
    """Record a pass someone has looked at: `magician prove` for its mod, and a note in the pass folder. The pass may
    have taken its paks out as it ended (`session qa --restore`): what it filmed is in its filmed.tsv."""
    pdir = os.path.abspath(pdir)
    st = S.load(pdir)
    if not st.get("mod") or not os.path.isfile(st["mod"]):
        raise S.Stop(2, f"{pdir} is not a pass folder (no session.json naming a mod.toml)")
    if st.get("vanilla"):
        raise S.Stop(2, "that is a vanilla pass: it proves nothing about the mod")
    bad = [r["name"] for r in st.get("runs", []) if r["rc"]]
    if bad or not st.get("runs"):
        raise S.Stop(1, "not accepting a pass with failed or no scenarios: " + (", ".join(bad) or "none ran"))
    build = st.get("build") or gamepaths.build()
    if build != gamepaths.build():
        raise S.Stop(1, f"the pass was filmed on build {build}; the installed game is {gamepaths.build()}: film it again")
    filmed = st.get("installed_filmed") or st.get("installed_before", "")    # older passes: up installed nothing
    then = {(n, c, o) for n, c, o, _ in S.status_rows(filmed) if o in st.get("owners", [])}
    held = held_files(pdir)
    if held is None:    # nothing kept as the pass ended: the proof is of what is installed, so that must be what it filmed
        now = {(n, c, o) for n, c, o, _ in S.status_rows(S.install_status()) if o in st.get("owners", [])}
        if now != then:
            raise S.Stop(1, "the mod's installed paks are not the ones this pass filmed: " + ", ".join(sorted(f"{n} {c}" for n, c, _ in now ^ then))
                         + (f" ({st['held_error']})" if st.get("held_error") else ""))
    elif held != then:
        raise S.Stop(1, "filmed.tsv is not of the paks this pass filmed: " + ", ".join(sorted(f"{n} {c}" for n, c, _ in held ^ then)))
    if not os.path.isfile(os.path.join(pdir, "index.md")):    # a session stopped before its summary: the proof names it
        log = os.path.isfile(os.path.join(pdir, "console_full.log"))
        S.write_index(st, S.qa_findings(st) if log else [])
    rc, text = S.magician("prove", st["mod"], "--evidence", pdir)
    say(text.strip().splitlines()[-1] if text.strip() else f"prove rc {rc}")
    if rc != 0:
        raise S.Stop(1, "magician prove failed")
    with open(os.path.join(pdir, MARK), "w", encoding="utf-8", newline="\n") as f:
        f.write(f"build {build}\n" + (f"check quick\n" if st.get("check") == "quick" else "")
                + "".join(f"{n} {c} {o}\n" for n, c, o in sorted(then)))
    say(f"accepted: {st['slug']} on build {build}" + (" (the short check)" if st.get("check") == "quick" else "") + f", from {pdir}")
    return 0


def run(o):
    """The run. With --json, stdout carries the one document and nothing else: everything said on the way (ours, the
    sessions', the tools they start) goes to stderr, at the file-descriptor level so a child process's lines go too."""
    if not o.get("json"):
        return _run(o)
    sys.stdout.flush()
    real = os.dup(1)
    os.dup2(2, 1)
    doc = {}
    try:
        rc = _run(o, doc)
    finally:
        sys.stdout.flush()
        os.dup2(real, 1)
        os.close(real)
    print(json.dumps(doc.get("doc") or {"schema": "magician.reprove/1", "build": gamepaths.build(), "mods": []}, indent=1))
    return rc


def plan(tomls, build, root, stamp, skip_vanilla=False, solo=False, rows=None, doc=None, full=False):
    """What the run will do, before anything is launched: (failed, vanilla, games, alone).

    Each mod gets its check first (check_for: mod["check"] "quick" or "full", mod["why"]) and with it the list it
    runs (mod["items"]: [ingame] quick or [ingame] pass).

    - failed: [(mod, why)] for mods that cannot run (wrong or missing paks, or no usable scenarios).
    - vanilla: [(mod, scene, [scenario file])] one for each hero and map whose vanilla log on this build lacks a
      scenario some mod of that scene will run: only those scenarios are played (a baseline is added to, see
      logdiff.save_vanilla), with every mod of that scene out, in one game, nothing filmed (MAGICIAN_NO_FRAMES).
    - games: [[mod, ...]] mods for different heroes whose own paks are the installed ones, one game each list.
    - alone: [mod] the rest, each in a game of its own.

    A launch is 25 s to 4.5 minutes and its stop about a minute, so the six mods of 6909's patch day, each with a
    vanilla pass, took twelve games and over three hours; this asks for as few as the heroes allow."""
    if not tomls:
        return [], [], [], []
    rows = S.status_rows(S.install_status()) if rows is None else rows
    rows = [r for r in rows if r[3] == "installed"]
    failed, selected, ready, need = [], [], [], {}
    for toml in tomls:
        mod = S.read_mod(toml)
        mod["scene"] = logdiff.scene_name(mod["hero"], mod["map"] or "new_player_basics")
        selected.append(mod)
        mine = [r for r in rows if r[2] in mod["owners"] and r[0].endswith("_dir.vpk")]
        stale = S.not_installed(mod["paks"], rows, mod["owners"])
        if not mine or stale:
            problem = "no gameplay pak is installed for it" if not mine else "its local paks differ from the installed bytes"
            failed.append((mod, f"{problem}: install the intended paks, or film them with `magician session qa --pak`"))
            continue
        mod["check"], mod["why"] = check_for(mod, doc, full)
        mod["items"] = mod["quick"] if mod["check"] == "quick" else mod["pass"]
        paths = [(i, S.resolve_item(i, mod["dir"])) for i in mod["items"]]
        missing = [i for i, p in paths if not p]
        why = ("its mod.toml has no [ingame] pass list: nothing to run" if not mod["items"]
               else "not found: " + ", ".join(missing) if missing else None)
        if not why:
            why = ("; ".join(S.misread([p for _, p in paths])
                             or walk.problems([p for _, p in paths], mod["map"] or "new_player_basics", mod["hero"])) or None)
        if why:
            failed.append((mod, why))
            continue
        if not skip_vanilla:
            base = logdiff.pick_base(build, mod["scene"])
            have = (logdiff.covers(base[0]) if base and base[2] else set())
            lack = [] if have is None else [p for _, p in paths if S.item_name(p) not in have]
            entry = need.setdefault(mod["scene"], [mod, {}])
            for p in lack:
                entry[1].setdefault(S.item_name(p), p)
        ready.append(mod)
    vanilla = [(m, scene, list(lack.values())) for scene, (m, lack) in need.items() if lack]
    for m, _, _ in vanilla:
        # every mod of the scene comes out for its baseline, not only the one whose session takes it
        m["also"] = sorted({o for r in selected if r["hero"] == m["hero"] and r is not m for o in r["owners"]})
    games, alone = [], []
    for mod in ready:
        if solo:
            alone.append(mod)
            continue
        for g in games:
            if all(m["hero"] != mod["hero"] and (m["map"] or "") == (mod["map"] or "") for m in g):
                g.append(mod)
                break
        else:
            games.append([mod])
    alone += [g[0] for g in games if len(g) == 1]
    games = [g for g in games if len(g) > 1]
    return failed, vanilla, games, alone


def _vanilla(vanilla, root, build, stamp, holder):
    """The baselines: one game for all of them (a single one runs as before). Returns (ok, results for failures)."""
    if not vanilla:
        return True, []
    if len(vanilla) == 1 or len({m["hero"] for m, _, _ in vanilla}) != len(vanilla):
        out = []
        for mod, scene, items in vanilla:
            vdir = pass_dir(root, mod["slug"], build, stamp, vanilla=True)
            say(f"{mod['slug']}: the vanilla log for {scene} on build {build} lacks "
                f"{', '.join(S.item_name(p) for p in items)}: taking it into {vdir} (nothing filmed)")
            os.environ["MAGICIAN_NO_FRAMES"] = "1"
            try:
                rc = S.main(["qa", "--vanilla", "--restore", "--holder", holder, "--mod", mod["dir"], "--out", vdir,
                             *(["--without", ",".join(mod["also"])] if mod.get("also") else []), *items])
            finally:
                os.environ.pop("MAGICIAN_NO_FRAMES", None)
            if rc == 3:
                raise S.Stop(3, "the game seat is someone else's")
            if rc != 0:
                out.append(vanilla_failed(mod, vdir, rc))
                return False, out
        return True, out
    specs = [(m["toml"], pass_dir(root, m["slug"], build, stamp, vanilla=True), items) for m, _, items in vanilla]
    say("vanilla logs for " + ", ".join(sc for _, sc, _ in vanilla) + f" on build {build}: one game, those mods' paks out, "
        "nothing filmed")
    out_too = {w for m, _, _ in vanilla[1:] for w in m["owners"]} | {w for m, _, _ in vanilla for w in m.get("also", [])}
    o = {"holder": holder, "vanilla": True, "restore": True, "no-frames": True, "without": ",".join(sorted(out_too))}
    try:
        rcs = S.group(o, specs)
    finally:
        os.environ.pop("MAGICIAN_NO_FRAMES", None)
    first = S.load(specs[0][1]) if os.path.isfile(S.state_path(specs[0][1])) else {}
    if first.get("restore_error") or (first.get("restore") and not first.get("restore_verified")):
        return False, [vanilla_failed(vanilla[0][0], specs[0][1], rcs.get(specs[0][1], 1))]
    bad = [(m, d) for (m, _, _), (_, d, _) in zip(vanilla, specs) if rcs.get(d)]
    for m, d in bad:
        say(f"{m['slug']}: the vanilla pass failed (code {rcs[d]}); its warnings will not be compared")
    return True, []


def vanilla_failed(mod, vdir, rc):
    return {"slug": mod["slug"], "state": "failed", "pass": vdir, "sheets": [],
            "reasons": [f"the vanilla pass ended with code {rc}: check `magician install --status` against "
                        f"{vdir}\\installed_before.txt before anything else"]}


def _run(o, keep=None):
    build = gamepaths.build()
    if not build:
        raise S.Stop(1, "the installed game's build could not be read")
    root = passes_root(o.get("out"))
    if o["mods"]:
        tomls = [S.find_mod_toml(m) for m in o["mods"]]
        if None in tomls:
            raise S.Stop(2, "a --mod has no mod.toml")
        doc = patchday_doc(tomls)
    else:
        tomls, doc = mods_to_reprove()
    if doc.get("installed") != build:
        raise S.Stop(1, "the game build changed during patchday: run reprove again")
    if not tomls:
        say(f"nothing to re-prove on build {build}")
        if not o.get("plan"):
            return 0
    stamp = time.strftime("%Y%m%d-%H%M")
    pipeline = os.environ.get("MAGICIAN_GAME_HOLDER")
    failed, vanilla, games, alone = plan(tomls, build, root, stamp, o.get("skip-vanilla"), o.get("solo"), doc=doc,
                                         full=o.get("full"))
    results = [{"slug": m["slug"], "state": "failed", "reasons": [why], "sheets": []} for m, why in failed]
    if o.get("plan"):
        for mod, why in failed:
            say(f"{mod['slug']}: WOULD FAIL, {why}")
        for m in [m for g in games for m in g] + alone:
            say(f"{m['slug']}: {'the short check' if m['check'] == 'quick' else 'the whole pass'}, {m['why']}")
        if vanilla:
            say(f"game 1, vanilla logs, nothing filmed: " + ", ".join(
                f"{m['slug']} ({sc}: {', '.join(S.item_name(p) for p in items)})" for m, sc, items in vanilla))
        for k, g in enumerate(games, 2 if vanilla else 1):
            say(f"game {k}: " + "; ".join(f"{m['slug']} as {m['hero']}: {', '.join(m['items'])}" for m in g))
        for k, m in enumerate(alone, (2 if vanilla else 1) + len(games)):
            say(f"game {k}: {m['slug']} as {m['hero']}: {', '.join(m['items'])}")
        say(f"passes into {os.path.join(root, '<slug>', f'{build}-{stamp}')}")
        if keep is not None:
            keep["doc"] = {"schema": "magician.reprove/1", "build": build, "mods": results, "plan": {
                "vanilla": [{"slug": m["slug"], "scene": sc, "scenarios": [S.item_name(p) for p in items]}
                            for m, sc, items in vanilla],
                "games": [[{"slug": m["slug"], "check": m["check"], "scenarios": m["items"]} for m in g]
                          for g in games + [[m] for m in alone]],
            }}
        return 1 if failed else 0
    for m, why in failed:
        say(f"{m['slug']}: failed: {why}")
    first = [m for m, _, _ in vanilla] + [m for g in games for m in g] + alone   # none: every mod failed the plan
    holder = pipeline or (first[0]["holder"] if first else None) or "reprove"
    ok, bad = _vanilla(vanilla, root, build, stamp, holder)
    results += bad
    if not ok:
        say("the vanilla pass did not put the install back as it was: stopping here")
        games, alone = [], []
    for g in games:
        specs = [(m["toml"], pass_dir(root, m["slug"], build, stamp), "quick" if m["check"] == "quick" else None) for m in g]
        say("one game for " + ", ".join(f"{m['slug']} ({m['hero']}, {'short check' if m['check'] == 'quick' else 'whole pass'})" for m in g))
        rcs = S.group({"holder": pipeline or holder}, specs)
        for m, (_, pdir, _) in zip(g, specs):
            results.append(result(pdir, build, m["slug"], rcs.get(pdir, 1), m))
        if 3 in rcs.values():
            raise S.Stop(3, "the game seat is someone else's")
    for m in alone:
        pdir = pass_dir(root, m["slug"], build, stamp)
        say(f"{m['slug']}: {'the short check' if m['check'] == 'quick' else 'the whole pass'} into {pdir}")
        rc = S.main(["qa", "--holder", holder_for(m, pipeline), "--mod", m["dir"], "--out", pdir,
                     *(["--quick"] if m["check"] == "quick" else [])])
        if rc == 3:
            raise S.Stop(3, "the game seat is someone else's")
        results.append(result(pdir, build, m["slug"], rc, m))
    os.makedirs(root, exist_ok=True)
    base_name = os.path.join(root, f"reprove-{build}-{stamp}")
    with open(base_name + ".md", "w", encoding="utf-8", newline="\n") as fh:
        fh.write(report(build, results, stamp) + "\n")
    doc = {"schema": "magician.reprove/1", "build": build, "stamp": stamp, "mods": results}
    with open(base_name + ".json", "w", encoding="utf-8", newline="\n") as fh:
        json.dump(doc, fh, indent=1)
    if keep is not None:
        keep["doc"] = doc
    say(f"report: {base_name}.md")
    states = {r["state"] for r in results}
    return 1 if "failed" in states else 4 if "look" in states else 0


def result(pdir, build, slug, rc, mod=None):
    f = findings(pdir, build, slug) if os.path.isfile(S.state_path(pdir)) else {"pass": pdir, "slug": slug, "runs": [], "sheets": []}
    f["session_rc"] = rc
    if mod:
        f["check"], f["why"] = mod["check"], mod["why"]
    f["state"], f["reasons"] = classify(f)
    say(f"{slug}: {f['state']}" + (": " + "; ".join(f["reasons"]) if f["reasons"] else ""))
    return f


def main(argv):
    try:
        if argv[:1] == ["help"] or clihelp.asked(argv):
            raise S.Stop(0, __doc__)
        if argv[:1] == ["accept"]:
            if len(argv) != 2:
                raise S.Stop(2, "accept <pass dir>")
            return accept(argv[1])
        o, i = {"mods": []}, 0
        while i < len(argv):
            a = argv[i]
            if a in ("--mod", "--out"):
                if i + 1 >= len(argv):
                    raise S.Stop(2, f"{a} needs a value")
                if a == "--mod":
                    o["mods"].append(argv[i + 1])
                else:
                    o["out"] = argv[i + 1]
                i += 2
            elif a in ("--skip-vanilla", "--json", "--plan", "--solo", "--full"):
                o[a[2:]] = True
                i += 1
            else:
                raise S.Stop(2, __doc__)
        return run(o)
    except S.Stop as e:
        if "--json" in argv and e.code:
            print(f"reprove: {e}", file=sys.stderr, flush=True)
            kind = {1: "broken", 2: "usage", 3: "refused"}.get(e.code, "failed")
            print(json.dumps({"schema": "magician.error/1", "command": "reprove", "exit": e.code,
                              "kind": kind, "error": str(e)}))
        else:
            print(str(e) if str(e) == __doc__ else f"reprove: {e}", flush=True)
        return e.code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
