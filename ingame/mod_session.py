"""One in-game session for any mod with a mod.toml: take the seat, install the mod's pak, launch, wait for the game,
select the hero, run scenarios and timed takes, film a SourceTV take from free cameras, stop the game, give the seat
back, cut contact sheets. Standard library only; no Git Bash.

    python -I mod_session.py up     --out DIR [--mod DIR|mod.toml] [--pak FILE [--as pakNN_dir.vpk]]... [--force] [--vanilla]
                                [--restore] [--without OWNER[,OWNER...]] [--as-installed] [--holder NAME] [--map NAME | --menu] [--hero HERO | --no-hero] [--no-tv] [--wait SECS]
                                [--size 1920x1080] [--timeout SECS] [--key KEY]
    python -I mod_session.py run    --out DIR <item>... [--no-probe]
    python -I mod_session.py film   --out DIR <shots.txt> [--take FILE.dem] [--marks marks.tsv] [--w0 SECS] [--load]
                                [--actor NAME] [--fps 30] [--retakes 3] [--no-check | --as-typed]
    python -I mod_session.py down   --out DIR
    python -I mod_session.py sheets --out DIR
    python -I mod_session.py index  --out DIR                         index.md again, the log read against vanilla anew
    python -I mod_session.py all    --out DIR [up options] <item>...      up, run, down, sheets; the seat always comes back
    python -I mod_session.py qa     --out DIR [up options] [<item>... | --quick]
                                                                      all, then crash dumps, the mod's warnings and
                                                                      logdiff.py into <out>/index.md
    python -I mod_session.py sweep  [DIR...] [--days N] [--dry-run]    clear old sessions' raw frames (sweep.py)
    python -I mod_session.py where  [--mod DIR] <item>                    which file an item resolves to
    python -I mod_session.py join   --out DIR --session DIR [--mod DIR]   another mod's pass in that session's game
    python -I mod_session.py group  --out DIR --mods A,B[,...] [up options] [--no-frames] [--quick]
                                                                      one game, each mod's qa pass into DIR/<slug>

The mod is --mod, else the mod.toml in the working folder or above it. From it: the hero to select ([mod] hero), the
ledger owner its paks install under (the slug with '-' as '_'), and an optional [ingame] table:

    [ingame]
    holder = "my-skin"                 # the game-seat holder (default: $MAGICIAN_GAME_HOLDER, else the slug)
    pass   = ["angles", "lv_look", "motion", "lv_kit"]   # what `qa` runs when no item is given
    quick  = ["angles", "motion"]      # the short check (`qa --quick`): what reprove runs when nothing under the mod
                                       # changed in a game update. No list: the whole pass, always
    map    = "new_player_basics"       # the map `up` loads (default new_player_basics; --menu for none)

An item is a console.py scenario (`.txt`), a live timed plan (`.plan`: keys on a clock while capture.py films) or a
stage plan (`.stage`: a SourceTV take's beats, filmed afterwards with `film`), see takes.py. It is a path, or a name
looked up in the mod's own folders first (source/ingame/scenarios, source/ingame/plans, source/ingame/takes,
ingame/scenarios, scenarios), then in this toolkit's ingame/scenarios (the stock-hero examples). Each item writes into
<out>/<name>/ with its console output (run_<name>.log) and its slice of console.log (console_<name>.txt).

State between the verbs is <out>/session.json. Every verb after `up` first checks that the seat is still this
session's and the running game the one its launch bound (gamelock.may_drive): if not, it does nothing and exits 9.
`up --pak` installs the pak over the mod's slot (`magician install --as`; a mod of several paks gives one --pak for each,
and each goes into its own --as or the slot its file is named for), `--vanilla` uninstalls the mod's paks for a
vanilla pass, and `--restore` puts back at `down` exactly the paks that were there (copies are kept in <out>/restore/;
`down` compares `magician install --status` with the one taken before); a --pak put into a slot that was free is
uninstalled again at `down`. Before anything goes out, `down` keeps what the pass filmed in <out>/filmed.tsv, so
`magician reprove accept <out>` can record its proof afterwards. `--force` (only with --pak and --restore) installs a pak that lint refuses, to look at
what the game does with it; the session still takes it out at the end. `--without` (only with --restore) takes other
mods' paks out for the pass, by ledger owner, and puts them back at `down`: a weapon or a recolour filmed over vanilla
while an outfit for the same hero is installed, then again without it, over that outfit. Without --pak or --vanilla
nothing is installed: what is in the addons folder is what is filmed (listed in <out>/installed_before.txt). The
mod's own paks ([mod] paks, else the pakNN_dir.vpk beside its mod.toml, as magician reads them) must then be the
installed bytes: when one is not, `up` refuses before launching (exit 4), because a pass on other bytes proves nothing
about them. A mod in a lower pak number that holds this mod's files with other bytes hides them, and `up` refuses the
same way, naming it for `--without`; so does the mod's own installed pak in a lower slot than the `--pak`, naming that slot
for `--as`. `--as-installed` films what is installed anyway, and `up` says so.

One game serves several mods when their heroes differ: `join` selects another mod's hero in a game a session holds,
after putting back what the last pass may have left (bots, slow motion, the camera), and gives it its own pass
folder; at `down` each folder gets the game's start and its own part of console.log. `group` does the whole of it
(up, the first mod's pass, join and pass for each other mod, down, every index): a launch costs from 25 s (a warm
disk cache) to 4.5 minutes (cold), and a game shared saves it, and the stop, for every mod after the first. With
--vanilla, group takes every mod's paks out (and puts them back). --no-frames (MAGICIAN_NO_FRAMES) films nothing:
for a pass that only needs the game's log, a vanilla baseline.

A pass says which of its stills don't show what they are of (`magician camera views`): the hero, or what the scenario's
`@show` named. `all`, `qa` and `group` say it before the game is launched, for the stills a scenario places with `setpos` and
`setang` (--no-check skips it), and index.md says it of all of them once they are taken. That is advice, and fails nothing.

`film` looks before it films (`magician camera check`, about ten seconds): a shot that won't show what it is of is filmed
from where it will, and one that says no camera is given one. The cameras it used are in film/shots.txt, for filming the
same again. --as-typed films the typed ones and only says what is wrong; --no-check says nothing. The take is loaded when the game isn't playing it.

Then it looks at the films (`magician camera seen`) while the game still has the take up, and films again what came out
wrong and another camera or another try can put right, at most --retakes of them (3; 0 for none), beside the first as
<shot>_2: a retake is seconds now and a whole launch once the game is closed. What is wrong with the mod itself is said and not filmed again.
A list that won't fit on the drive is refused before the take is loaded, with how much it needs (exit 7), and `up` wants 1 GB free.
film/seen.txt says what each film shows and what is wrong in it, film/again.txt has the retakes as they were filmed, and
film/flaws/ the frames to look at. `down` looks at whatever hasn't been looked at by then.

As a session ends it clears the raw frames of earlier sessions over three days old whose contact sheets are cut, and
the paks they kept to put back (sweep.py says what goes and what stays). `up --keep-frames` keeps this session's.

A plan whose spot is `home near X Y Z PITCH YAW` is played from a place near there that has room for it and can be filmed from
(`magician camera home`), worked out before anything is typed; the plan as played is kept beside its frames.

A walk that would take the hero into a teleporter, launch pad or kill volume of the map is refused before anything is
launched or typed (walk.py: exit 2, the scenario, line and volume named). A map the game loads that no scenario asked
for stops that scenario at once; the session loads its map again, selects the hero and goes on with the next.

Exit codes: 0 ok, 1 failed (said why), 2 usage or no mod, 3 the seat is someone else's, 4 install failed, 5 a game
this session did not start is running, 6 the demo ended before the film did, 7 the hero never loaded, the map never
reached GameInProgress, or no room for the film list, 8 a frozen hero (takes.py), 9 the seat or game is no longer this
session's.
"""
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import time
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLKIT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import clihelp  # noqa: E402
import gamelock  # noqa: E402
import gamepaths  # noqa: E402
import logdiff  # noqa: E402
import names  # noqa: E402
import overlay  # noqa: E402
import views  # noqa: E402
import walk  # noqa: E402

TV = ["+tv_enable", "1", "+tv_delay", "0", "+tv_transmitall", "1", "+tv_snapshotrate", "64"]
SCENARIO_DIRS = ("source/ingame/scenarios", "source/ingame/plans", "source/ingame/takes", "ingame/scenarios", "scenarios")
KINDS = (".txt", ".plan", ".stage")


class Stop(Exception):
    """A verb stops here with an exit code and a reason (said once, by main)."""

    def __init__(self, code, why):
        super().__init__(why)
        self.code = code


# The game's log can hold any character, and a console or a log file on Windows takes only its own code page: what it
# can't write is shown as `?`. A pass never stops over a line it wanted to print.
for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, 'reconfigure'):
        _stream.reconfigure(errors='replace')


def say(*a):
    print("session:", *a, flush=True)


# ---- the mod -------------------------------------------------------------------------------------------------------

def find_mod_toml(start):
    """`start` if it is a mod.toml, its mod.toml if a folder, else the first mod.toml in a folder above it."""
    p = os.path.abspath(start)
    if os.path.isfile(p):
        return p
    while True:
        if os.path.isfile(os.path.join(p, "mod.toml")):
            return os.path.join(p, "mod.toml")
        up = os.path.dirname(p)
        if up == p:
            return None
        p = up


def read_mod(path):
    import tomllib
    with open(path, "rb") as f:
        d = tomllib.loads(f.read().decode("utf-8-sig"))
    ing = d.get("ingame", {}) if isinstance(d.get("ingame"), dict) else {}
    passes = ing.get("pass", [])
    quick = ing.get("quick", [])
    here = os.path.dirname(os.path.abspath(path))
    result = subprocess.run([gamepaths.magician(), "project", "--mod", os.path.abspath(path), "--json"],
                            capture_output=True, text=True, encoding="utf-8")
    project = json.loads(result.stdout)
    if result.returncode != 0:
        raise ValueError(f"{path}: {project.get('error', result.stderr.strip())}")
    project["paks"] = [os.path.normpath(p) for p in project["paks"]]
    return dict(project, toml=os.path.abspath(path), dir=here, holder=ing.get("holder"), map=ing.get("map"),
                quick=[quick] if isinstance(quick, str) else list(quick),
                **{"pass": [passes] if isinstance(passes, str) else list(passes)})


def items_for(mod, quick=False):
    """What a mod's pass runs: its [ingame] pass list, or with `quick` its short check ([ingame] quick)."""
    if quick and not mod["quick"]:
        raise Stop(2, f"{mod['slug']}: --quick, but its mod.toml has no [ingame] quick list")
    return mod["quick"] if quick else mod["pass"]


def mark_quick(out, mod):
    """Say in the pass's state that it ran the short check, and what the whole pass would have run."""
    st = load(out)
    st["check"] = "quick"
    st["full_pass"] = list(mod["pass"])
    save(st)


def resolve_item(name, mod_dir=None):
    """The file an item names: a path, else the mod's own folders, else the toolkit's examples. None when absent."""
    if os.path.isfile(name):
        return os.path.abspath(name)
    roots = [os.path.join(mod_dir, d) for d in SCENARIO_DIRS] if mod_dir else []
    roots.append(os.path.join(HERE, "scenarios"))
    tries = [name] if name.endswith(KINDS) else [name + k for k in KINDS]
    for r in roots:
        for t in tries:
            p = os.path.join(r, t)
            if os.path.isfile(p):
                return os.path.abspath(p)
    return None


def item_name(path):
    return os.path.splitext(os.path.basename(path))[0]


# ---- the install ---------------------------------------------------------------------------------------------------

STATUS_ROW = re.compile(r"^\s+(\S+)\s+crc ([0-9a-f]{8})\s+for (\S+)\s+(\S+)", re.M)


def status_rows(text):
    """`magician install --status` -> [(name, crc, owner, state)]."""
    return STATUS_ROW.findall(text)


def slot_of(rows, owner):
    """The pak slot `owner` has installed (pakNN_dir.vpk), or None."""
    for name, _, own, _ in rows:
        if own == owner and names.slot_number(name) is not None:
            return name
    return None


def as_slot(name):
    """`--as` as the slot the game knows it by."""
    slot = name.lower()
    if not names.installable(slot):
        raise Stop(2, f"--as is a pak slot, pakNN_dir.vpk with NN from 01 to 99, got {name!r}")
    return slot


def slots_for(paks, slots, rows, owner, owners):
    """[(pak, slot, owner)] for a session's `--pak`s: the slot its `--as` names; else a lone pak goes over the one the
    mod has installed, and one of several into the slot its own file is named for. A slot another of the mod's owners
    holds (a music pak in the ledger under its own name) stays that owner's."""
    out = []
    slots = [as_slot(s) for s in slots]
    for k, pak in enumerate(paks):
        name = os.path.basename(pak).lower()
        own = name if len(paks) > 1 and names.installable(name) else None
        slot = slots[k] if k < len(slots) else own or (slot_of(rows, owner) if len(paks) == 1 else None)
        if not slot:
            raise Stop(2, f"{owner} has no pak installed: say which slot with --as pakNN_dir.vpk" if len(paks) == 1
                       else f"which slot {os.path.basename(pak)} goes in isn't known: give each --pak its --as pakNN_dir.vpk")
        held = {n: o for n, _, o, _ in rows}.get(slot)
        out.append((pak, slot, held if held in owners else owner))
    twice = [s for _, s, _ in out if [x[1] for x in out].count(s) > 1]
    if twice:
        raise Stop(2, f"two of the paks would go in {twice[0]}: give each --pak its own --as")
    return out


def crc_of(path):
    c = 0
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            c = zlib.crc32(chunk, c)
    return "%08x" % c


def not_installed(paks, rows, owners):
    held = [(n, c) for n, c, own, _ in rows if own in owners and names.slot_number(n) is not None]
    out = []
    for p in paks:
        if not os.path.isfile(p):
            continue
        crc = crc_of(p)
        if all(c != crc for _, c in held):
            out.append((p, crc, sorted(f"{n} {c}" for n, c in held)))
    return out


LS_ROW = re.compile(r"^(\S.*?)\t([0-9a-f]{8})\t\d+\s*$", re.M)


def covered(rows, owners, files):
    """What other mods' paks hide of ours: the lowest pak number holding a file is the one the game reads. `files(slot)`
    is a pak's {path: crc}. -> [(owner, slot, our files it hides)], a file of the same bytes not counted."""
    paks = sorted((n, own) for n, _, own, _ in rows if names.slot_number(n) is not None)
    held = {n: files(n) for n, _ in paks} if any(own in owners for _, own in paks) else {}
    hidden = {}
    for slot, own in paks:
        if own not in owners:
            continue
        for path, crc in held[slot].items():
            first = next((n, o) for n, o in paks if path in held[n])
            if first[1] not in owners and held[first[0]][path] != crc:
                hidden.setdefault((first[1], first[0]), []).append(path)
    return [(o, n, sorted(p)) for (o, n), p in sorted(hidden.items())]


def outranked(rows, owners, slots, files):
    """What an installed pak of the mod's own hides of the paks this session put in `slots`: the skin that was there before,
    in a lower slot than the candidate. As `covered`: a mod's own paks may stack, a candidate under its old self may not."""
    rows = [(n, c, "" if n in slots else own, state) for n, c, own, state in rows]
    return [h for h in covered(rows, [""], files) if h[0] in owners]


def pak_files(slot):
    rc, out = magician("ls", os.path.join(addons_dir(), slot))
    if rc != 0:
        raise Stop(1, f"magician ls {slot} failed: " + out.strip()[-300:])
    return dict(LS_ROW.findall(out))


def magician_exe():
    return gamepaths.magician()


def magician(*args):
    r = subprocess.run([magician_exe(), *args], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr


def magician_when_free(*args, patience=30.0, step=0.5):
    """`magician` on a pak the game has only just let go of: Windows holds a closing process's files for a moment after it
    is gone from the process list, and the answer then is "in use by another process" (os error 32). Asked again until
    the file is free, `patience` seconds at most; any other failure is returned as it is."""
    end = time.monotonic() + patience
    while True:
        rc, out = magician(*args)
        if rc == 0 or "os error 32" not in out or time.monotonic() >= end:
            return rc, out
        time.sleep(step)


def install_status():
    rc, out = magician("install", "--status")
    if rc != 0:
        raise Stop(1, "magician install --status failed: " + out.strip()[-300:])
    return out


def addons_dir():
    return os.path.join(gamepaths.citadel(), "addons")


def less_than_installed(rows, pak, slot, owner):
    """Say what the pak about to be filmed has less of than the one the mod has installed, before anything is launched
    for it: a build that lost its cloth or its clips is a pass wasted. Said and not refused, since less may be meant."""
    name = slot if any(n == slot and own == owner for n, _, own, _ in rows) else slot_of(rows, owner)
    if not name:
        return
    rc, out = magician("diff", os.path.join(addons_dir(), name.replace("/", os.sep)), pak, "--gone")
    if rc == 1:
        say(f"LESS: {os.path.basename(pak)} has less in it than the {name} installed for {owner}. If that isn't meant, stop here and build it again\n" + out.strip())


def install_for(st, pak, slot, holder, restore, force=False, owner=None):
    """Install `pak` as `slot` for `owner`, else the mod's own; with `restore`, keep a copy of what that slot held first, or, for
    a slot that was free, remember to take it out again at `down`. `force` installs past lint errors."""
    before = status_rows(st["installed_before"])
    if restore:
        held = [r for r in before if r[0] == slot]
        if slot not in {r["name"] for r in st.get("restore", [])}:   # a slot --without emptied was copied then
            keep_copies(st, held)
        if not held:
            st.setdefault("added", []).append(slot)
    want = crc_of(pak)
    st.setdefault("touched", []).append(slot)
    rc, out = magician("install", pak, "--as", slot, "--mod", owner or st["owner"], "--holder", holder, *(["--force"] if force else []))
    say(out.strip().splitlines()[-1] if out.strip() else f"install rc {rc}")
    now = status_rows(install_status())
    if not any(r[0] == slot and r[1] == want for r in now):
        raise Stop(4, f"install failed: {slot} does not hold {want} ({os.path.basename(pak)})")


def keep_copies(st, rows):
    """Keep exact copies for `down`. One that lint has errors on goes back all the same: it is what was there, and a
    rule newer than the pak is no reason to leave a player's mod out or to refuse the pass. Said, so it isn't missed."""
    d = os.path.join(st["out"], "restore")
    os.makedirs(d, exist_ok=True)
    kept = []
    for name, crc, owner, _ in rows:
        src = os.path.join(addons_dir(), name.replace("/", os.sep))
        dst = os.path.join(d, name.replace("/", "__"))
        shutil.copy2(src, dst)
        if crc_of(dst) != crc:
            raise Stop(4, f"the copy of {name} kept for --restore does not match its ledger crc {crc}")
        rc, output = magician("lint", dst)
        if rc:
            lines = output.strip().splitlines()
            errors = [line for line in lines if line.startswith("error ")]
            reason = "\n".join((errors or lines)[-4:])
            say(f"{name} ({owner}), installed before this session, has lint errors; it goes back as it was at `down`\n{reason}")
        kept.append({"name": name, "crc": crc, "owner": owner, "copy": dst, **({"force": True} if rc else {})})
    st.setdefault("restore", []).extend(kept)


def sort_without(rows, without):
    """`--without` owners, in order: those with a pak installed (taken out), those holding only a UI scene map (left:
    no pass films the hero page), those not installed at all."""
    paks = {r[2] for r in rows if names.slot_number(r[0]) is not None}
    held = {r[2] for r in rows}
    return ([w for w in without if w in paks], [w for w in without if w in held and w not in paks],
            [w for w in without if w not in held])


def uninstall_mod(st, holder, restore, owners=None):
    """Take out every pak of `owners` (the mod's own by default) for the pass; with `restore`, keep copies for `down`."""
    owners = st["owners"] if owners is None else owners
    rows = [r for r in status_rows(st["installed_before"]) if r[2] in owners and names.slot_number(r[0]) is not None]
    if restore:
        keep_copies(st, rows)
    for name, _, _, _ in rows:
        st.setdefault("touched", []).append(name)
        rc, out = magician("uninstall", name, "--holder", holder)
        say(out.strip().splitlines()[-1] if out.strip() else f"uninstall rc {rc}")
    left = [r for r in status_rows(install_status()) if r[0] in {x[0] for x in rows}]
    if left:
        raise Stop(4, "uninstall failed: still installed: " + ", ".join(r[0] for r in left))


def same_as_filmed(st):
    """The game is up: the paks this session answers for are still the ones it meant to film. An install is allowed
    while no game runs, so somebody else's can land between this session's own and the game's start (2026-12-25: a
    pass filmed another build of the mod)."""
    want = {(n, c, o) for n, c, o, _ in status_rows(st["installed_filmed"])}
    have = {(n, c, o) for n, c, o, _ in status_rows(install_status())}
    changed = want ^ have
    if not changed:
        return
    said = "; ".join(f"{n} {c} ({o}) {'gone' if (n, c, o) in want else 'new'}" for n, c, o in sorted(changed))
    if any(o in st["owners"] or n in st.get("touched", []) for n, _, o in changed):
        raise Stop(4, "somebody installed over this session's paks while the game was starting, so this pass would film "
                      "other bytes: " + said)
    say("CHANGED BY OTHERS while the game was starting (none of this mod's): " + said)


def forget_filmed(out):
    """A new pass in a folder an earlier one used: what that one filmed is not what this one will."""
    if os.path.exists(os.path.join(out, "filmed.tsv")):
        os.remove(os.path.join(out, "filmed.tsv"))


def hold_filmed(st):
    """What this pass filmed, kept in its folder (filmed.tsv) while the paks are still in, so a proof can be recorded once
    somebody has looked, wherever the paks are by then. It is no proof, and never the reason a session fails."""
    if st.get("vanilla") or not st.get("mod") or not st.get("runs") or any(r["rc"] for r in st["runs"]):
        return   # none of these can be accepted
    if {tuple(r[:3]) for r in status_rows(install_status())} != {tuple(r[:3]) for r in status_rows(st["installed_filmed"])}:
        st["held_error"] = "the installed paks are not the ones it filmed any more"
    else:
        rc, out = magician("prove", st["mod"], "--hold", "--evidence", st["out"], "--build", str(st["build"]))
        st["held_error"] = None if rc == 0 else (last_line(out) or f"prove --hold rc {rc}")
    if st["held_error"]:
        say(f"no proof can be made of this pass once its paks are out: {st['held_error']}")
    else:
        say(f"when it has been looked at: magician reprove accept \"{st['out']}\"")


def restore_installs(st, holder):
    """Take out a --pak put into a free slot, put back every pak kept at `up` (as the same slot, for the same owner),
    then compare the status with before."""
    for slot in st.get("added", []):
        rc, out = magician_when_free("uninstall", slot, "--holder", holder)
        say("restore: " + (out.strip().splitlines()[-1] if out.strip() else f"uninstall rc {rc}"))
    for r in st.get("restore", []):
        # a --pak put over a slot another mod held is this session's own install: take it out before the kept copy goes back
        if any(x[0] == r["name"] and (x[1], x[2]) != (r["crc"], r["owner"]) for x in status_rows(install_status())):
            rc, out = magician_when_free("uninstall", r["name"], "--holder", holder)
            say("restore: " + (out.strip().splitlines()[-1] if out.strip() else f"uninstall rc {rc}"))
        rc, out = magician_when_free("install", r["copy"], "--as", r["name"], "--mod", r["owner"], "--holder", holder, *(["--force"] if r.get("force") else []))
        say("restore: " + (out.strip().splitlines()[-1] if out.strip() else f"rc {rc}"))
    want = {(n, c, o) for n, c, o, _ in status_rows(st["installed_before"])}
    have = {(n, c, o) for n, c, o, _ in status_rows(install_status())}
    # the session answers for the slots it touched; another owner may install into a slot of its own while the game
    # is down (before the launch, after the close), and that is said, not blamed on this hand-back
    touched = set(st.get("added", [])) | set(st.get("touched", [])) | {r["name"] for r in st.get("restore", [])}
    ours = lambda rows: {r for r in rows if r[0] in touched}
    if ours(want) != ours(have):
        raise Stop(1, "the install is not as it was: missing " + ", ".join(sorted(f"{n} {c}" for n, c, _ in ours(want) - ours(have)))
                   + "; extra " + ", ".join(sorted(f"{n} {c}" for n, c, _ in ours(have) - ours(want))))
    if want != have:
        say("restore: this session's slots are as they were; changed meanwhile by others, in slots it never touched: "
            + ", ".join(sorted(f"{n} {c} ({o})" for n, c, o in have - want)) + "; gone: "
            + (", ".join(sorted(f"{n} {c} ({o})" for n, c, o in want - have)) or "nothing"))
        return
    say("restore: the install is exactly as it was before the session")


# ---- state ---------------------------------------------------------------------------------------------------------

def state_path(out):
    return os.path.join(out, "session.json")


def load(out):
    try:
        with open(state_path(out), encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        raise Stop(2, f"no session in {out} (run `mod_session.py up --out {out}` first)")


def save(st):
    tmp = state_path(st["out"]) + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(st, f, indent=1)
    os.replace(tmp, state_path(st["out"]))


def anothers(st, lock):
    """The seat is somebody else's: another holder's, or another session's under the same name (2026-12-25: one mod's
    queued sessions shut down each other's game)."""
    return lock is None or lock["holder"] != st["holder"] or lock.get("session") not in (None, st["out"], st.get("primary"))


def ours(st):
    """Raise Stop(9) unless the seat is this session's and the running game the one its launch bound."""
    lock = gamelock.read()
    why = gamelock.may_drive(lock, st["holder"], gamelock.running_game(lock))
    if not why and anothers(st, lock):
        why = f"the game is another session's of '{st['holder']}' ({lock['session']})"
    if why:
        raise Stop(9, f"NOT OURS: {why}; nothing done")


def tool(script, *args, timeout=None):
    """One of this folder's tools (launch.py, stop_game.py) in this Python, its output kept."""
    return subprocess.run([sys.executable, "-I", os.path.join(HERE, script)] + [str(a) for a in args],
                          capture_output=True, text=True, timeout=timeout)


def last_line(text, default="(no output)"):
    lines = [x for x in (text or "").strip().splitlines() if x.strip()]
    return lines[-1] if lines else default


# ---- the verbs -----------------------------------------------------------------------------------------------------

def up(o):
    toml = find_mod_toml(o.get("mod") or os.getcwd())
    if not toml:
        raise Stop(2, "no mod.toml here or above (give --mod DIR)")
    mod = read_mod(toml)
    gone = [p for p in o.get("pak") or [] if not os.path.isfile(p)]
    if gone:   # before the seat is taken
        raise Stop(2, "no such pak: " + ", ".join(gone))
    holder = o.get("holder") or os.environ.get("MAGICIAN_GAME_HOLDER") or mod["holder"] or mod["slug"]
    os.environ["MAGICIAN_GAME_HOLDER"] = holder
    out = os.path.abspath(o["out"])
    short = gamepaths.short_of_room(out, ROOM)
    if short:   # before the seat is taken: a drive that fills up in the middle of a pass costs the pass
        raise Stop(4, f"no room for a session: {short} for its frames, its take and its log. Make room, or give --out on another drive")
    os.makedirs(out, exist_ok=True)
    hero = None if o.get("no-hero") else (o.get("hero") or mod["hero"])
    if hero and not hero.startswith("hero_"):
        hero = "hero_" + hero.lower()
    st = {"out": out, "holder": holder, "mod": mod["toml"], "mod_dir": mod["dir"], "slug": mod["slug"],
          "owner": mod["owner"], "owners": mod["owners"], "hero": hero, "key": o.get("key"), "runs": [], "up": False}
    say(f"mod {mod['slug']} ({mod['toml']}), holder {holder}, hero {hero or 'none'}")
    import gameos
    why = gameos.process_problem() or gameos.display_problem()
    if why:   # before the seat is taken or anything is installed: a session that can't type or look is no session
        raise Stop(2, f"can't drive the game on this machine: {why}")
    try:
        gameos.steam_command()
    except gameos.Unsupported as e:
        raise Stop(2, f"can't launch the game on this machine: {e}")
    if not gamelock.acquire(holder, f"session {mod['slug']}", float(o.get("wait", 1800)), launching=True, say=say, fresh=True, session=out):
        raise Stop(3, "the game seat is someone else's (see above)")
    st["held"] = True
    save(st)
    note_folder(out, o.get("keep-frames"))
    try:
        _up(st, o, mod)
    except BaseException:
        if st.get("held"):
            say("up failed: handing the seat back")
            try:
                down_state(st)
            except Stop as e:
                say(f"hand-back: {e}")
        raise
    return 0


def note_folder(out, keep):
    """Put the session on the list a later one clears (sweep.py), and mark it when its frames are to stay."""
    import sweep
    try:
        sweep.remember(out)
        if keep:
            open(os.path.join(out, "KEEP"), "a").close()
        days = sweep.keep_days()
        if not keep and days is not None and sweep.ours_to_clear(out):
            say(f"this session's raw frames go after {days:g} days, its contact sheets stay (--keep-frames keeps them)")
    except (OSError, ValueError) as e:
        say(f"this session's frames will not be cleared by a later one ({e})")


def clear_old(st):
    """Old sessions' raw frames, as this one ends. Never the reason a session fails."""
    import sweep
    try:
        sweep.sweep(skip=[st["out"]] + list(st.get("members", [])), say=say)
    except (OSError, ValueError, Stop) as e:
        say(f"old frames not cleared: {e}")


def _up(st, o, mod):
    holder = st["holder"]
    t = time.time()
    while gamelock.game_running() and time.time() - t < 60:   # a previous holder's game still exiting
        time.sleep(2)
    if gamelock.game_running():
        gamelock.release(holder)
        st["held"] = False
        save(st)
        raise Stop(5, "a game this session did not start is running (stop it first, or wait for its holder)")
    st["installed_before"] = install_status()
    forget_filmed(st["out"])
    with open(os.path.join(st["out"], "installed_before.txt"), "w", encoding="utf-8") as f:
        f.write(st["installed_before"])
    rows = status_rows(st["installed_before"])
    for name, crc, owner, state in rows:
        say(f"installed {name} {crc} {owner}")
    # --without first: a mod taken out frees its slot, which --pak --as may name (a skin filmed in the slot of
    # another skin of the same hero)
    without = [w for w in (o.get("without") or "").split(",") if w]
    if without:
        taken, unpaked, missing = sort_without(rows, without)
        if missing:
            say("WITHOUT: not installed, nothing to take out: " + ", ".join(missing))
        if unpaked:
            say("WITHOUT: no pak to take out, left as they are: " + ", ".join(unpaked) + " (a UI scene map: the passes never film the hero page)")
        uninstall_mod(st, holder, True, owners=taken)
        st["without"] = taken
        say("WITHOUT: filming with " + ", ".join(st["without"] or ["nothing"]) + " taken out; put back at down")
    st["paks"], st["vanilla"] = [os.path.abspath(p) for p in o.get("pak") or []], bool(o.get("vanilla"))
    tried = []                                       # the slots this session's --pak went in
    if st["paks"]:
        for pak, slot, owner in slots_for(st["paks"], o.get("as") or [], rows, st["owner"], st["owners"]):
            less_than_installed(rows, pak, slot, owner)
            install_for(st, pak, slot, holder, bool(o.get("restore")), bool(o.get("force")), owner)
            tried.append(slot)
    elif o.get("vanilla"):
        uninstall_mod(st, holder, bool(o.get("restore")))
        st["vanilla"] = True
    else:
        stale = not_installed(mod["paks"], rows, st["owners"])
        if stale and not o.get("as-installed"):
            raise Stop(4, "the mod's own pak is not the one installed, so this pass would film other bytes: "
                       + "; ".join(f"{os.path.basename(p)} crc {c} (installed for {', '.join(st['owners'])}: "
                                   f"{', '.join(h) or 'nothing'})" for p, c, h in stale)
                       + ". Install it (magician install <pak> --mod " + st["owner"] + "), film it once with --pak, "
                       "or pass --as-installed to film what is installed on purpose")
        for p, c, h in stale:
            say(f"AS INSTALLED: {os.path.basename(p)} crc {c} is not installed; filming {', '.join(h) or 'nothing of the mod'}")
        st["stale"] = [{"pak": p, "crc": c, "installed": h} for p, c, h in stale]
    # what this pass films: the install after --pak, --vanilla and --without (installed_before is the state up found)
    st["installed_filmed"] = install_status()
    save(st)
    hidden = [] if o.get("vanilla") else covered(status_rows(st["installed_filmed"]), st["owners"], pak_files)
    for owner, slot, paths in hidden:
        say(f"HIDDEN: {slot} ({owner}) wins {len(paths)} of this mod's files, so the game reads that mod's: {paths[0]}"
            + (" ..." if len(paths) > 1 else ""))
    if hidden and not o.get("as-installed"):
        raise Stop(4, "this pass would film another mod's files. Take it out for the pass with --restore --without "
                   + ",".join(dict.fromkeys(h[0] for h in hidden)) + ", or pass --as-installed to film the two together on purpose")
    older = outranked(status_rows(st["installed_filmed"]), st["owners"], tried, pak_files) if tried else []
    for owner, slot, paths in older:
        say(f"HIDDEN: {slot} ({owner}), installed before this session, wins {len(paths)} of the --pak's files: {paths[0]}"
            + (" ..." if len(paths) > 1 else ""))
    if older and not o.get("as-installed"):
        raise Stop(4, "this pass would film the mod's installed pak, not the one given. Put it over that one with --as "
                   + older[0][1] + ", or pass --as-installed to film the two together on purpose")
    extra = [] if o.get("no-tv") or o.get("menu") else list(TV)
    game_map = None if o.get("menu") else (o.get("map") or mod["map"] or "new_player_basics")
    if game_map:
        extra += ["+map", game_map]
    st["map"] = game_map
    st["build"] = gamepaths.build()
    w, h = (o.get("size") or "1920x1080").lower().split("x")
    st["launched_at"] = time.time()
    import launch
    mark = launch.log_mark(gamepaths.console_log())
    save(st)
    say("launching " + " ".join(extra))
    r = tool("launch.py", "--holder", holder, "--timeout", o.get("timeout", 900), "--size", f"{w}x{h}",
             *(["--extra", " ".join(extra)] if extra else []))
    say(last_line(r.stdout))
    if r.returncode == 3:
        st["held"] = False
        save(st)
        undone = kept_back(st) if st.get("restore") or st.get("added") else ""
        raise Stop(3, "the seat was taken during the launch" + undone
                   + (f"; once it is free, run `down --out {st['out']}`" if undone else ""))
    if r.returncode == 4:
        st["held"] = False
        save(st)
        undone = kept_back(st) if st.get("restore") or st.get("added") else ""
        raise Stop(5, "a game this session did not start is running" + undone
                   + (f"; once it is closed, run `down --out {st['out']}`" if undone else ""))
    lock = gamelock.read()
    st["game_pid"] = lock.get("game_pid") if lock and lock.get("holder") == holder else None
    save(st)
    if r.returncode == 26:
        raise Stop(26, "Steam account is active on another computer")
    if r.returncode == 27:
        raise Stop(27, "Steam sign-in or Steam Guard is required")
    if r.returncode == 28:
        raise Stop(28, "Steam Cloud sync conflict or dialog blocked launch")
    if r.returncode != 0:
        raise Stop(1, f"launch failed (rc {r.returncode})")
    ours(st)
    same_as_filmed(st)
    import console as C
    if game_map:
        if not C.wait_for_map(mark):
            raise Stop(1, "the map never reached GameInProgress")
        time.sleep(3)
    con = C.Console(st["key"])
    deadline = time.time() + 120
    while True:
        C.release_stuck()
        C.ensure_focus()
        try:
            con.probe()
            break
        except C.FocusLost as e:
            raise Stop(1, f"the game never came back to the front: {e}")
        except RuntimeError:
            if time.time() > deadline:
                raise Stop(1, "the console does not answer")
            say("the console does not answer yet; waiting")
            time.sleep(10)
    st["log_map"] = C.log_size()   # the game's start, up to the map: the part every pass of a shared game has in common
    if st["hero"] and game_map:
        enter_hero(st, con)
    else:
        clear(st, con)
    watch_map(st)
    st["take"] = newest_take(st["launched_at"]) if not (o.get("no-tv") or o.get("menu")) else None
    st["up"] = True
    save(st)
    say(f"UP: holder {holder}, game pid {st['game_pid']}" + (f", take {st['take']}" if st["take"] else ""))


def load_map(st, con):
    """The session's map from its start. A pass can end anywhere: two of ours leave for the hideout, and the next
    mod's scenarios set positions that are only ground on the sandbox."""
    import console as C
    if not st.get("map"):
        return
    start = C.log_size()
    con.run("disconnect")
    time.sleep(2)
    con.run("map " + st["map"])
    if not C.wait_log("ChangeGameState: GameInProgress", 300, start):
        shot(os.path.join(st["out"], "harness_fail_map.png"))
        raise Stop(7, f"{st['map']} never reached GameInProgress again")
    time.sleep(3)


def watch_file(st):
    return os.path.join(st["out"], "map_watch.json")


def watch_map(st):
    """From here on the game is meant to be in the session's map: any other one it loads by itself is noticed. A session
    started at the menu has no map of its own, so its scenarios may go where they like."""
    import console as C
    watch = C.MapWatch(st.get("map"))
    watch.anywhere = not st.get("map")
    watch.write(watch_file(st))


# the moves a scenario types: the game holds them until their release is typed, a new map or not
RELEASE_TYPED = ";".join("-" + x for x in ("forward", "back", "moveleft", "moveright", "jump", "duck", "attack", "attack2",
                                            "in_innate1", "in_ability1", "in_ability2", "in_ability3", "in_ability4"))


def back_to_map(st, con):
    """The session's map again, with its hero, after the game left it."""
    say(f"loading {st['map']} again")
    load_map(st, con)
    con.run(RELEASE_TYPED)
    if st.get("hero"):
        enter_hero(st, con, reset=True)
    else:
        clear(st, con)
    watch_map(st)


def moved_between(st):
    """The reason when the game changed map since the last scenario ended (a teleporter still charging), else None."""
    import console as C
    path = watch_file(st)
    if not os.path.exists(path):
        return None
    watch = C.MapWatch.read(path)
    try:
        watch.check()
    except C.MapChanged as e:
        return str(e)
    watch.write(path)
    return None


def game_closed(log_path):
    """The game this session drives is gone: its scenario said so (console.GameGone), or no game process is left."""
    try:
        with open(log_path, encoding="utf-8", errors="replace") as f:
            if "the game has closed" in f.read():
                return True
    except OSError:
        pass
    return not gamelock.game_running()


def enter_hero(st, con, reset=False):
    """Select the session's hero in the sandbox, wait until the game has loaded it, learn every ability, and clear
    the screen. `reset` (a hero after another in one game) first puts back what an earlier pass may have left: bots,
    slow motion, the camera overrides and inspect mode."""
    import console as C
    start = C.log_size()
    con.run("sv_cheats 1")
    if reset:
        con.run("bot_kick_all;host_timescale 1;citadel_camera_inspect_mode 0;citadel_camera_overrides_enabled 0;"
                "citadel_camera_override_x_offset -135;citadel_camera_override_y_offset -34;"
                "citadel_camera_override_z_offset 0;citadel_camera_override_fov 90")
    con.run("selecthero " + st["hero"])
    loaded = re.compile(r"Loaded hero \d+/" + re.escape(st["hero"]) + r"\b")
    t = time.time()
    while time.time() - t < 360 and not loaded.search(C.log_since(start)):   # a cold load took 4 minutes
        time.sleep(1)
    if not loaded.search(C.log_since(start)):
        shot(os.path.join(st["out"], "harness_fail_enter.png"))
        raise Stop(7, f"{st['hero']} never loaded")
    say(f"{st['hero']} loaded")
    # from 6880 the sandbox hero spawns with no ability learned, and +in_abilityN casts nothing until one is:
    # the testing tools' All Upgrades (their own console command) learns and upgrades every ability
    con.run("giveallupgrades")
    clear(st, con)


def clear(st, con):
    """Nothing may cover the game before the first scenario: a probe that missed the console paused 6909 here once."""
    import console as C
    try:
        C.clear_ui(con)
    except C.UIBlocked as e:
        shot(os.path.join(st["out"], "harness_fail_ui.png"))
        raise Stop(1, f"the game is not clear to drive: {e}")


def shot(path):
    subprocess.run([sys.executable, "-I", os.path.join(HERE, "capture.py"), "shot", path], capture_output=True)


def newest_take(since):
    files = [f for f in glob.glob(os.path.join(gamepaths.citadel(), "replays", "*.dem")) if os.path.getmtime(f) >= since - 5]
    files.sort(key=os.path.getmtime)
    return files[-1] if files else None


def with_hero(path, hero, d):
    """A scenario that names `{hero}` (the session's hero key, `hero_lash`) as written for this session, in `d`; any
    other scenario as it is. So one stock scenario can spawn a bot of whatever hero the mod is for."""
    with open(path, encoding="utf-8") as f:
        text = f.read()
    if "{hero}" not in text:
        return path
    if not hero:
        raise Stop(2, f"{os.path.basename(path)} names {{hero}} and this session selected no hero")
    out = os.path.join(d, os.path.basename(path))
    with open(out, "w", encoding="utf-8") as f:
        f.write(text.replace("{hero}", hero))
    return out


def with_home(path, st):
    """A plan whose first spot is `home near ...`, with that spot worked out (`magician camera home`) and written in the
    session's folder; any other as it is. Where none can be found it is played from the spot typed."""
    if not path.endswith((".plan", ".stage")):
        return path
    with open(path, encoding="utf-8-sig") as f:
        text = f.read()
    if not re.search(r"(?m)^[ \t]*home[ \t]+near\b", text):
        return path
    d = os.path.join(st["out"], item_name(path))
    os.makedirs(d, exist_ok=True)
    out = os.path.join(d, os.path.basename(path))
    got = look(st, "home", [path, "--map", st.get("map") or "", "--fix", out], None, "", hero_display(st.get("hero")))
    if got and os.path.isfile(out):
        return out
    say(f"{os.path.basename(path)}: no place was worked out, so it is played from the spot typed")
    return path


def run(o, items):
    st = load(o["out"])
    os.environ["MAGICIAN_GAME_HOLDER"] = st["holder"]
    import console as C
    worst = 0
    found = [resolve_item(it, st["mod_dir"]) for it in items]
    lost = [it for it, p in zip(items, found) if not p]
    if lost:
        raise Stop(2, f"no scenario, plan or stage {', '.join(map(repr, lost))} (looked in the mod's own folders and "
                      f"{os.path.join(HERE, 'scenarios')}); nothing was run")
    refuse_mistakes(found)
    found = [with_home(p, st) for p in found]
    refuse_walks(found, st.get("map"), st.get("hero"))
    for it, path in zip(items, found):
        ours(st)
        try:
            worst = max(worst, left_map(st, C))
        except C.GameGone as e:
            raise Stop(1, str(e))
        n = item_name(path)
        d = os.path.join(st["out"], n)
        os.makedirs(d, exist_ok=True)
        off = C.log_size()
        key = ["--key", st["key"]] if st.get("key") else []
        if path.endswith((".plan", ".stage")):
            cmd = [sys.executable, "-I", os.path.join(HERE, "takes.py"), "live" if path.endswith(".plan") else "stage", path, d] + key
        else:
            path = with_hero(path, st.get("hero"), d)
            cmd = ([sys.executable, "-I", os.path.join(HERE, "console.py"), "--holder", st["holder"], "--script", path, "--out", d]
                   + key + (["--no-probe"] if o.get("no-probe") else []))
        if os.path.exists(watch_file(st)):
            cmd += ["--watch", watch_file(st)]
        log_path = os.path.join(st["out"], f"run_{n}.log")
        # no input goes into a pause or a menu: clear it first, or fail the scenario without running it
        blocked = None
        if not o.get("menu"):
            try:
                C.clear_ui(C.Console(st.get("key")))
            except C.GameGone as e:
                raise Stop(1, str(e))
            except (C.UIBlocked, RuntimeError) as e:
                blocked = str(e)
                shot(os.path.join(d, "harness_fail_ui.png"))
        if blocked:
            with open(log_path, "w", encoding="utf-8") as f:
                f.write(f"NOT RUN: the game is not clear to drive: {blocked}\n")
            rc = 1
        else:
            with open(log_path, "w", encoding="utf-8") as f:
                rc = subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT).returncode
        with open(os.path.join(st["out"], f"console_{n}.txt"), "w", encoding="utf-8") as f:
            f.write(C.log_since(off))
        # the frames themselves: a pause banner, a menu nobody meant, or a burst that stood still fails the scenario.
        # Bursts are written in the background (capture.py encode_later): wait for them before reading them.
        if not blocked:
            import capture
            ok, problems = capture.wait_encoded(d)
            if not ok:
                with open(log_path, "a", encoding="utf-8") as f:
                    f.write("".join(f"  {x}\n" for x in problems) + "FRAMES NOT WRITTEN\n")
                rc = rc or 1
            meant = []
            if os.path.exists(os.path.join(d, C.MENU_SHOTS)):
                with open(os.path.join(d, C.MENU_SHOTS), encoding="utf-8") as f:
                    meant = [x.strip() for x in f if x.strip()]
            seen = overlay.check_dir(d, meant)
            if C.game_paused(off):
                seen.insert(0, "console.log: the game paused during the scenario")
            if seen:
                with open(log_path, "a", encoding="utf-8") as f:
                    f.write("".join(f"  {x}\n" for x in seen) + f"FRAMES FAILED: {len(seen)} problem(s) above\n")
                rc = rc or 1
        with open(log_path, encoding="utf-8", errors="replace") as f:
            tail = last_line(f.read())
        say(f"== {n}: {'ok' if rc == 0 else f'rc {rc}'}: {tail}")
        st = load(o["out"])
        st["runs"].append({"item": path, "name": n, "rc": rc})
        if path.endswith(".stage"):
            st["marks"] = os.path.join(d, "marks.tsv")
            st["stages"] = [m for m in st.get("stages", []) if m != st["marks"]] + [st["marks"]]
        save(st)
        if rc == 3:
            raise Stop(9, f"{n}: the game refused this holder (see run_{n}.log)")
        worst = max(worst, 8 if rc == 8 else (1 if rc else 0))
        # nothing to wait for and nothing to type into: the hand-back comes now
        if rc and game_closed(log_path):
            raise Stop(1, f"the game has closed (during {n}; see run_{n}.log): the rest is not run")
        if rc == C.MAP_EXIT:
            ours(st)
            try:
                back_to_map(st, C.Console(st.get("key")))
            except C.GameGone as e:
                raise Stop(1, str(e))
    try:
        ours(st)
        worst = max(worst, left_map(st, C))
    except C.GameGone as e:
        raise Stop(1, str(e))
    return worst


def left_map(st, C):
    """A map that loaded after the last scenario ended is that scenario's failure: say so and go back. 1 then, else 0."""
    why = moved_between(st)
    if not why:
        return 0
    st.update(load(st["out"]))
    last = st["runs"][-1] if st.get("runs") else None
    name = last["name"] if last else "the session's start"
    say(f"== {name}: rc 1: after it ended, {why}")
    if last:
        last["rc"] = last["rc"] or 1
        save(st)
        with open(os.path.join(st["out"], f"run_{name}.log"), "a", encoding="utf-8") as f:
            f.write(f"after the scenario ended: {why}\n")
    back_to_map(st, C.Console(st.get("key")))
    return 1


def misread(paths):
    """What the scenarios, plans and stages have wrong in their own lines, each with its file and line."""
    import console
    import takes
    out = []
    for p in paths:
        with open(p, encoding="utf-8-sig", errors="replace") as f:
            text = f.read()
        if p.endswith((".plan", ".stage")):
            try:
                takes.parse_plan(text, "live" if p.endswith(".plan") else "stage")
            except ValueError as e:
                out.append(f"{os.path.basename(p)}: {e}")
        else:
            out += [f"{os.path.basename(p)} {why}" for why in console.mistakes(text)]
    return out


def refuse_mistakes(paths):
    """Stop before anything is launched or typed when a scenario can't be read to its end."""
    found = misread(paths)
    if found:
        raise Stop(2, "not run: " + "; ".join(found))


def refuse_walks(paths, game_map, hero):
    """Stop before anything is launched or typed when a scenario walks into something (walk.py)."""
    found = walk.problems(paths, game_map, hero)
    if found:
        raise Stop(2, "not run, the walk would leave its spot: " + "; ".join(found))


def foresee(paths, info, game_map, hero, o):
    """Say, before anything is launched, which stills of these scenarios won't show what they are of. Advice: a still can be of
    something this doesn't know."""
    scenarios = list(dict.fromkeys(p for p in paths if p.endswith(".txt")))
    if hero and game_map and not o.get("no-check"):
        dressed = {"vanilla": o.get("vanilla") or not info.get("toml"), "mod": info.get("toml"), "paks": o.get("pak") or [], "out": os.getcwd()}
        if scenarios:
            look(dressed, "views", [*scenarios, "--map", game_map], None, "", hero)
        for p in dict.fromkeys(p for p in paths if p.endswith(".stage")):
            with open(p, encoding="utf-8-sig") as f:
                spot = re.search(r"(?m)^[ \t]*home[ \t]+([^\s#].*)$", f.read())
            if spot and not spot.group(1).startswith("near"):       # `home near` is worked out when it is played
                got = look(dressed, "home", [p, "--map", game_map, "--count", "1"], None, "", hero_display(hero) or hero)
                if got and got[0] == 1:
                    say(f"{os.path.basename(p)}: there is a better place to film from near its `home`; `home near {spot.group(1).strip()}` has it used")


def recording(take):
    """The take is still being written: a SourceTV demo's header gets the place of its last part only when it stops."""
    try:
        with open(take, "rb") as f:
            head = f.read(12)
    except OSError:
        return False
    return head[:7] == b"PBDEMS2" and head[8:] == bytes(4)


def finish(st, take, patience=20.0):
    """Stop this session's own take before it is read or played: an open one can be neither."""
    if not recording(take):
        return
    say("the take is still recording: tv_stoprecord")
    import console as C
    C.Console(st.get("key")).run("tv_stoprecord")
    end = time.monotonic() + patience
    while recording(take):
        if time.monotonic() >= end:
            raise Stop(1, f"{take} is still being written after tv_stoprecord: nothing to film yet")
        time.sleep(0.5)
    time.sleep(1.0)


def marks_for(shots, st):
    """The marks a film's shots are timed by: the newest stage of the session that has every beat they name."""
    sys.path.insert(0, os.path.join(TOOLKIT, "cinema"))
    import replay
    try:
        with open(shots, encoding="utf-8") as f:
            named = {k["beat"] for _, k, _ in replay.read_shots(f.read()) if "beat" in k and "tick" not in k}
    except (OSError, ValueError):
        return st.get("marks")      # replay.py says what is wrong with them
    has, stages = {}, [m for m in st.get("stages") or [st.get("marks")] if m and os.path.isfile(m)]
    for m in stages:
        with open(m, encoding="utf-8") as f:
            has[m] = set(replay.read_marks(f.read()))
    for m in reversed(stages):
        if named <= has[m]:
            return m
    if stages:
        raise Stop(2, f"{os.path.basename(shots)}: no stage of this session has the beat(s) {', '.join(sorted(named - has[stages[-1]]))}. "
                   + "; ".join(f"{os.path.basename(os.path.dirname(m))}: {', '.join(sorted(has[m]))}" for m in stages))
    return st.get("marks")


def film(o, shots):
    st = load(o["out"])
    os.environ["MAGICIAN_GAME_HOLDER"] = st["holder"]
    ours(st)
    take = o.get("take") or st.get("take")
    if not take:
        raise Stop(2, "no take: give --take (this session recorded none)")
    finish(st, take)
    marks = o.get("marks") or marks_for(shots, st) or os.path.join(st["out"], "marks.tsv")
    actor = o.get("actor") or hero_display(st["hero"])
    typed = shots
    if not o.get("no-check"):
        shots = lined_up(st, shots, take, marks, actor, o.get("w0"), o.get("as-typed"))
    # a game that isn't playing this take films its map: the first film of a take loads it
    loaded = os.path.normcase(os.path.abspath(take))
    if os.path.exists(watch_file(st)):
        os.remove(watch_file(st))   # a demo loads its own map: what comes after starts its own watch
    cmd = [sys.executable, "-I", os.path.join(TOOLKIT, "cinema", "replay.py"), "film", take, marks, str(o.get("w0", "auto")),
           shots, os.path.join(st["out"], "film")] + (["--actor", actor] if actor else []) + (["--load"] if o.get("load") or st.get("loaded") != loaded else [])
    cmd += ["--fps", str(o.get("fps", 30))] + (["--key", st["key"]] if st.get("key") else [])
    rc = subprocess.run(cmd).returncode
    if rc == 7:
        raise Stop(7, "nothing filmed: no room for it (see above)")
    st["loaded"] = None if rc else loaded
    this = {"shots": shots, "typed": typed, "take": take, "marks": marks, "actor": actor, "w0": str(o.get("w0", "auto"))}
    st["filmed"] = [f for f in st.get("filmed", []) if f["shots"] != shots and typed not in (f.get("typed"), f.get("of"))] + [this]
    save(st)
    most = 0 if o.get("no-check") else whole(o, "retakes", 3)
    if rc == 0 and most:
        film_again(st, this, cmd, most)
    if rc == 6:
        raise Stop(6, "the demo ended before the film did (see above)")
    return 0 if rc == 0 else 1


def film_again(st, this, cmd, most):
    """Look at the films just made while the game still plays their take, and film what came out wrong once more, at
    most `most` of them. A second try that is no better is left at that: the first film is kept, and seen.txt says so."""
    folder = os.path.join(st["out"], "film")
    n = sum("of" in f for f in st["filmed"]) + 1
    fix = os.path.join(folder, f"again{n if n > 1 else ''}.txt")
    if os.path.isfile(fix):
        os.remove(fix)
    if not seen(st, this, "--retakes", str(most), "--fix", fix) or not os.path.isfile(fix):
        return
    with open(fix, encoding="utf-8") as f:
        names = [line.split()[0] for line in f if line.strip() and not line.startswith("#")]
    say(f"filming {', '.join(names)} while the game has the take up")
    again = dict(this, shots=fix, typed=None, of=this["typed"])
    if subprocess.run([fix if c == this["shots"] else c for c in cmd if c != "--load"]).returncode:
        st["loaded"] = None         # it isn't known what the game plays now
        say("the retakes could not all be filmed (above)")
    st["filmed"].append(again)
    second_rc = seen(st, again, "--retakes", "0")
    if second_rc == 0:
        verdict = f"keep {', '.join(names)} (retake cleared what was wrong)"
    elif second_rc == 1:
        verdict = f"review {', '.join(names)} against original (retake still has issues; check seen.txt)"
    else:
        verdict = f"could not judge {', '.join(names)}"
    again["said"] = (again.get("said") or "") + ("\n" if again.get("said") else "") + verdict
    say(verdict)
    save(st)


def seen(st, f, *args):
    """Whether a list's films are good, kept with it for film/seen.txt: 1 when one isn't, 0 when all are, None when they
    couldn't be looked at."""
    folder = os.path.join(st["out"], "film")
    got = look(st, "seen", [f["shots"], folder, *args, "--pictures", os.path.join(folder, "flaws")], f["take"], f["marks"], f["actor"], f["w0"])
    if not got:
        return None
    f["said"] = got[1]
    save(st)
    return got[0]


def whole(o, name, default):
    """A count from the command line."""
    if not re.fullmatch(r"\d+", str(o.get(name, default))):
        raise Stop(2, f"--{name} is a whole number, got {o[name]!r}")
    return int(o.get(name, default))


def lined_up(st, shots, take, marks, actor, w0, as_typed=False):
    """The shot list to film: the one given, with a camera that shows what the shot is of wherever the typed one won't. It is
    written to film/shots.txt, one for each list of the session. Never refused: a shot can be of something the forecast
    doesn't know, and then --as-typed films it."""
    if as_typed:
        look(st, "check", [shots, "--no-find"], take, marks, actor, w0)
        return shots
    folder = os.path.join(st["out"], "film")
    os.makedirs(folder, exist_ok=True)
    mine = {f.get("typed"): f["shots"] for f in st.get("filmed", []) if f["shots"] != f.get("typed")}
    taken = {os.path.normcase(os.path.abspath(p)) for p in (*mine.values(), shots)}
    out = mine.get(shots) or next(p for n in range(1, len(taken) + 2) if os.path.normcase(os.path.abspath(p := os.path.join(folder, f"shots{n if n > 1 else ''}.txt"))) not in taken)
    got = look(st, "check", [shots, "--fix", out], take, marks, actor, w0)
    if not got or not os.path.isfile(out):
        return shots
    with open(out, encoding="utf-8") as f:
        moved = sum(line.startswith("# was: ") for line in f)
    if moved:
        say(f"{moved} of them filmed from where it says instead ({out}); --as-typed films the cameras you typed")
    return out


def look(st, verb, args, take, marks, actor, w0=None):
    """`magician camera` on this session's shots: (exit code, what it said), or None when it couldn't look."""
    dressed = [] if st.get("vanilla") else ["--mod", st["mod"]] + [a for p in st.get("paks", []) for a in ("--pak", p)]
    cmd = [sys.executable, "-I", os.path.join(TOOLKIT, "cinema", "look.py"), verb, *args, *(["--take", take, "--w0", str(w0 or "auto")] if take else []),
           *dressed] + (["--marks", marks] if os.path.isfile(marks) else []) + (["--actor", actor] if actor else [])
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900, cwd=st["out"])
    except (OSError, subprocess.TimeoutExpired) as e:
        say(f"camera {verb}: {e}")
        return None
    said = r.stdout.rstrip()
    print(said if r.returncode < 2 else f"camera {verb}: {r.stderr.strip()}", flush=True)
    if verb == "check" and "--no-find" in args and r.returncode == 1:
        say("some of these shots won't show what they are of (above); without --as-typed they are filmed from where they will")
    return (r.returncode, said) if r.returncode < 2 else None


def watch(out):
    """What this session's films show, into film/seen.txt. The ones `film` hasn't looked at are looked at now that the
    game is closed, and the retakes they need go into film/retakes.txt (`magician camera seen`)."""
    try:
        st = load(out)
    except Stop:
        return
    said, folder = [], os.path.join(out, "film")
    for i, f in enumerate(st.get("filmed", [])):
        if not os.path.isfile(f["shots"]) or not os.path.isfile(f["take"]):
            continue
        if "said" not in f:
            seen(st, f, "--fix", os.path.join(folder, f"retakes{i + 1 if i else ''}.txt"))
        if "said" in f:
            said.append(f["said"])
    if said:
        with open(os.path.join(folder, "seen.txt"), "w", encoding="utf-8", newline="\n") as h:
            h.write("\n\n".join(said) + "\n")
        say(f"what the films show: {os.path.join(folder, 'seen.txt')}")


def hero_display(hero):
    """The hero's display name as track.py names actors (Haze, Lash ...), from `magician heroes`."""
    if not hero:
        return None
    rc, out = magician("heroes", "--json")
    try:
        table, _ = json.JSONDecoder().raw_decode(out)   # what it notes on stderr comes after
        return next((h["name"] for h in table["heroes"] if h["key"] == hero), None) if rc == 0 else None
    except (ValueError, KeyError, TypeError):
        return None


def down(o):
    st = load(o["out"])
    return down_state(st)


def kept_back(st):
    """What a hand-back that stopped early leaves undone, for its message."""
    said = f": the kept paks in {os.path.join(st['out'], 'restore')} were NOT put back" if st.get("restore") else ""
    return said + (f"{', and' if said else ':'} {', '.join(st['added'])} was NOT taken out" if st.get("added") else "")


def game_gone(seconds):
    """No game is running any more, or none is within `seconds`."""
    end = time.time() + seconds
    while gamelock.game_running():
        if time.time() >= end:
            return False
        time.sleep(0.5)
    return True


def down_state(st):
    holder = st["holder"]
    os.environ["MAGICIAN_GAME_HOLDER"] = holder
    lock = gamelock.read()
    pending = st.get("restore") or st.get("added")
    took = anothers(st, lock)   # the seat is taken here only for the paks: not kept over a refusal
    # a launch that failed gave the seat back already (2026-12-22: Steam verifying the game): when nobody took it since,
    # take it again, so the paks this session moved still go back
    if took and not (pending and gamelock.acquire(holder, "session hand-back", 0, hold=600, say=say, fresh=True, session=st["out"])):
        st["held"] = False
        save(st)
        if pending:
            raise Stop(9, f"the seat is no longer {holder}'s" + kept_back(st))
        say("the seat is not this session's any more; nothing to stop")
        return 0
    try:
        shutil.copy2(gamepaths.console_log(), os.path.join(st["out"], "console_full.log"))
    except OSError:
        pass
    members = []
    for m in st.get("members", []):
        try:
            members.append(load(m))
        except (OSError, Stop, ValueError):
            say(f"note: could not load member session {m} during hand-back")
    if members:
        try:
            split_log(st, members)
        except (OSError, Stop, ValueError) as e:
            say(f"note: could not split member logs during hand-back ({e})")
    if not gamelock.acquire(holder, "session hand-back", 0, hold=600, say=say):
        raise Stop(9, "the seat was taken during the hand-back")
    if gamelock.game_running():
        try:
            r = tool("stop_game.py", "--holder", holder, "--keep-lock", timeout=360)
            say(last_line(r.stdout))
            # a game that crashed can leave between the look above and stop_game's own, which then answers "not this
            # holder's game" of a process that is on its way out (2026-12-23: six paks stayed out of the install). So
            # the answer is only final when a game is still running that is not the one bound to the seat
            if r.returncode == 3 and not game_gone(20):
                if took:
                    gamelock.release(holder, leave_running=True)
                    st["held"] = False
                    save(st)
                raise Stop(9, "stop_game refused: the running game is not this session's (left alone)" + kept_back(st))
        except subprocess.TimeoutExpired:
            # 2026-12-11: stop_game outlived its 360 s once, and the traceback left the seat held over a game that
            # had already exited; whether the game is gone is the check below, not stop_game's word
            say("stop_game did not finish in 360 s; checking the game itself")
    t = time.time()
    while gamelock.bound_alive(gamelock.read()) and time.time() - t < 120:
        gamelock.acquire(holder, "session hand-back", 0, hold=600, say=say)
        time.sleep(3)
    if gamelock.bound_alive(gamelock.read()):
        raise Stop(1, "GAME STILL RUNNING: the seat is kept; stop it with stop_game.py --holder " + holder)
    for s in [st] + members:
        try:
            hold_filmed(s)
        except (OSError, Stop, KeyError, ValueError) as e:
            say(f"note: what this pass filmed could not be kept for its proof ({e})")
    failed = None
    if st.get("restore") or st.get("added"):
        try:
            restore_installs(st, holder)
            st["restore_verified"] = True
        except Stop as e:
            failed = e   # said after the seat is released: a failed hand-back must not keep the seat
            st["restore_error"] = str(e)
    if not gamelock.release(holder, say=say):
        raise Stop(1, "the seat was not released (see above)")
    st["held"] = False
    st["up"] = False
    save(st)
    say(f"DOWN: game closed, seat released ({'free' if gamelock.is_stale(gamelock.read(), gamelock.game_running()) else 'taken by another holder'})")
    sheets(st["out"])
    for m in members:
        m = load(m["out"])
        m["up"] = False
        save(m)
        sheets(m["out"])
    clear_old(st)
    if failed:
        raise failed
    return 0


def split_log(st, members):
    """One game, several mods' passes: each pass folder gets the game's start (launch to the map, before any hero) and
    its own part of console.log, so its warnings and the vanilla baseline it is read against cover only its hero."""
    path = os.path.join(st["out"], "console_full.log")
    with open(path, "rb") as f:
        full = f.read()
    head = full[:st.get("log_map", 0)]
    starts = [m["log_from"] for m in members] + [len(full)]
    with open(path, "wb") as f:
        f.write(full[:starts[0]])
    for m, a, b in zip(members, starts, starts[1:]):
        with open(os.path.join(m["out"], "console_full.log"), "wb") as f:
            f.write(head + full[a:b])


def burst_dirs(out):
    """Folders under `out` holding a capture.py burst (f000.png ...)."""
    found = []
    for root, dirs, files in os.walk(out):
        if "restore" in os.path.relpath(root, out).split(os.sep):
            continue
        if any(re.fullmatch(r"f\d{3,}\.png", f) for f in files):
            found.append(root)
    return sorted(found)


def turn_sets(out):
    """Shot sequences under `out` that a turntable or an orbit wrote one frame at a time (`@shot <tag>_<degrees>`, as
    turntable.py and orbit.py print them): (folder, tag, frames), for those of three frames or more."""
    found = []
    for root, dirs, files in os.walk(out):
        if "restore" in os.path.relpath(root, out).split(os.sep):
            continue
        tags = {}
        for f in files:
            m = re.fullmatch(r"(.+)_(\d{3})\.png", f)
            if m and not re.fullmatch(r"f\d{3,}\.png", f):
                tags.setdefault(m.group(1), []).append(f)
        found += [(root, t, len(fs)) for t, fs in sorted(tags.items()) if len(fs) >= 3]
    return sorted(found)


def sheets(out):
    import capture
    ok, problems = capture.wait_encoded(out)
    for p in problems:
        say(f"frames: {p}")
    jobs = [(d.rstrip("\\/") + "_sheet.png", [d, d.rstrip("\\/") + "_sheet.png", "--cols", "6"]) for d in burst_dirs(out)]
    jobs += [(os.path.join(d, f"{tag}_sheet.png"), [d, os.path.join(d, f"{tag}_sheet.png"), "--cols", "4" if n <= 8 else "6",
                                                    "--prefix", f"{tag}_"]) for d, tag, n in turn_sets(out)]
    made = []
    # one process a sheet, several at once (the game is closed by now): a pass's 40 sheets took minutes one by one
    width = max(2, min(8, (os.cpu_count() or 4) // 2))
    running = []
    for sheet, args in jobs:
        running.append((sheet, subprocess.Popen([sys.executable, "-I", os.path.join(HERE, "capture.py"), "sheet", *args],
                                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)))
        while len([p for _, p in running if p.poll() is None]) >= width:
            time.sleep(0.05)
    for sheet, p in running:
        if p.wait() == 0:
            made.append(sheet)
    films = sorted(glob.glob(os.path.join(out, "film", "*.mkv")))
    if films and shutil.which("ffmpeg"):
        sys.path.insert(0, os.path.join(TOOLKIT, "cinema"))
        import frames
        for mkv in films:
            sheet = os.path.splitext(mkv)[0] + "_sheet.png"
            try:
                frames.sheet(mkv, sheet)
                made.append(sheet)
            except (subprocess.CalledProcessError, ValueError) as e:
                say(f"no sheet for {os.path.basename(mkv)} ({e})")
    if films:
        watch(out)
    if made:
        say(f"{len(made)} contact sheet(s): " + ", ".join(os.path.relpath(m, out) for m in made))
    return made


def write_index(st, extra=()):
    restored = st.get("restore_verified", False)
    when = time.localtime(st["launched_at"]) if isinstance(st.get("launched_at"), (int, float)) else None
    lines = [f"# In-game session: {st['slug']} ({time.strftime('%Y-%m-%d %H:%M', when) if when else time.strftime('%Y-%m-%d %H:%M')})", "",
             f"- holder `{st['holder']}`, hero `{st['hero']}`, take `{st.get('take') or 'none'}`",
             "- installed: see installed_before.txt" + (" (restoration verified)" if restored else ""),
             *([f"- filmed without: {', '.join(st['without'])}"] if st.get("without") else []),
             *([f"- the short check ([ingame] quick), not the whole pass ({', '.join(st.get('full_pass', []))})"]
               if st.get("check") == "quick" else []),
             *([f"- restoration failed: {st['restore_error']}"] if st.get("restore_error") else []), ""]
    for r in st.get("runs", []):
        lines.append(f"- {r['name']}: {'ok' if r['rc'] == 0 else 'FROZEN HERO' if r['rc'] == 8 else 'rc %d' % r['rc']}")
    for s in sheets_list(st["out"]):
        lines.append(f"- sheet: {os.path.relpath(s, st['out'])}")
    lines += list(extra)
    with open(os.path.join(st["out"], "index.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")


def sheets_list(out):
    return sorted(glob.glob(os.path.join(out, "**", "*_sheet.png"), recursive=True))


def all_(o, items, qa=False, quick_of=None):
    up(o)
    if quick_of:
        mark_quick(o["out"], quick_of)
    rc = 0
    try:
        rc = run(o, items)
    finally:
        st = load(o["out"])
        if st.get("held"):
            try:
                down_state(st)
            except Stop as e:
                say(f"hand-back: {e}")
                rc = rc or e.code
    st = load(o["out"])
    extra = qa_findings(st) if qa else still_findings(st)
    write_index(st, extra)
    say(f"index: {os.path.join(st['out'], 'index.md')}")
    return rc


def still_findings(st):
    """Which stills don't show what they are of, for the index: worked out from where the camera and the hero were
    (views.py) and the map's own geometry. Advice."""
    kept = [f for r in st.get("runs", []) if os.path.isfile(f := os.path.join(st["out"], r["name"], views.FILE))]
    if not kept or not st.get("map") or not st.get("hero"):
        return []
    got = look(st, "views", [*dict.fromkeys(kept), "--map", st["map"]], None, "", hero_display(st["hero"]))
    return ["", "## What the stills show", ""] + [f"- {x}" for x in got[1].splitlines()] if got else []


def qa_findings(st):
    """Crash dumps since the launch, warnings naming the mod's files, and what logdiff.py says the mod adds."""
    out = []
    dumps = [f for f in glob.glob(os.path.join(gamepaths.game(), "bin", "win64", "*.mdmp")) if os.path.getmtime(f) >= st.get("launched_at", 0) - 5]
    if dumps:
        out += ["", "## CRASH DUMPS", ""] + [f"- {d}" for d in dumps]
    log = os.path.join(st["out"], "console_full.log")
    tokens = {t for t in re.split(r"[-_]", st["slug"]) if len(t) >= 4}
    if os.path.exists(log):
        pat = re.compile(r'Failed loading resource "[^"]*(' + "|".join(map(re.escape, sorted(tokens) or [st["slug"]]))
                         + r')|AddTextureToSet|error texture|Missing|ERROR', re.I)
        build, scene = st.get("build") or gamepaths.build() or "0", logdiff.scene_name(st.get("hero"), st.get("map"))
        if st.get("vanilla"):
            # A pass with the mod's paks out is the baseline every later pass on this build is read against.
            played = [r["name"] for r in st.get("runs", [])]
            dst = logdiff.save_vanilla(log, build, scene, scenarios=played)
            return out + ["", "## Vanilla baseline", "", f"- saved for build {build}, scene `{scene}`, "
                          f"scenarios {', '.join(played) or 'none'}: {dst}"]
        base = logdiff.pick_base(build, scene)
        vanilla = logdiff.warnings(base[0]) if base else {}
        bare = logdiff.uncovered(base[0], [r["name"] for r in st.get("runs", [])]) if base else []
        if bare:
            out += ["", "## Not in the vanilla baseline", "",
                    f"- {', '.join(bare)}: the baseline was not played with them; their warnings read as the mod's"]
        with open(log, encoding="utf-8", errors="replace") as f:
            hits = [line.rstrip() for line in f if pat.search(line) and "PredictionError" not in line]
        out += ["", "## Console warnings touching the mod's files or rendering", ""] + warning_lines(hits, vanilla, bool(base))
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "logdiff.py"), "--mod", log, "--build", build, "--scene", scene],
                           capture_output=True, text=True)
        out += ["", "## Warnings the mod adds over vanilla (logdiff.py)", ""] + [f"    {x}" for x in (r.stdout + r.stderr).splitlines()]
    return out + still_findings(st)


def warning_lines(hits, vanilla, have_base, limit=40):
    """Console lines for the index: each distinct warning once with how often it came, in first-seen order. With a
    vanilla baseline only the ones vanilla does not print are listed (the mod's to answer for), and the rest are
    counted: they are the game's own. Without one, every line is listed and nothing is claimed about whose it is."""
    seen = {}
    for line in hits:
        k = logdiff.norm(line)
        if k not in seen:
            seen[k] = [0, line]
        seen[k][0] += 1
    if not seen:
        return ["    none"]
    ours = [(n, line) for k, (n, line) in seen.items() if not (have_base and k in vanilla)]
    out = [f"    x{n:<3} {line}" for n, line in ours[:limit]]
    if len(ours) > limit:
        out.append(f"    ... {len(ours) - limit} more distinct line(s) in console_full.log")
    if have_base:
        theirs = len(seen) - len(ours)
        if not ours:
            out.append("    none that vanilla does not print too")
        if theirs:
            out.append(f"    ({theirs} distinct warning(s) vanilla prints too are left out: the game's own)")
    return out


# ---- several mods in one game --------------------------------------------------------------------------------------

def join(o):
    """Another mod's pass in a game a session already holds (`--session` names that session's folder): no launch of
    its own. Its hero is selected after a reset of what an earlier pass may have left, it gets a pass folder and
    session.json of its own (so `reprove accept` reads it like any other), and its part of console.log is cut out
    for it at the session's `down`. The mod's paks must be in the game as launched (none of them in a vanilla
    session): a game cannot take a pak in after it has started."""
    prim = load(os.path.abspath(o["session"]))
    if prim.get("primary"):
        prim = load(prim["primary"])
    if not prim.get("up") or not prim.get("held"):
        raise Stop(2, f"{prim['out']} is not a session with the game up (its `up` first)")
    toml = find_mod_toml(o.get("mod") or os.getcwd())
    if not toml:
        raise Stop(2, "no mod.toml here or above (give --mod DIR)")
    mod = read_mod(toml)
    os.environ["MAGICIAN_GAME_HOLDER"] = prim["holder"]
    out = os.path.abspath(o["out"])
    os.makedirs(out, exist_ok=True)
    hero = o.get("hero") or mod["hero"]
    if hero and not hero.startswith("hero_"):
        hero = "hero_" + hero.lower()
    filmed = prim.get("installed_filmed") or prim.get("installed_before", "")
    rows = status_rows(filmed)
    vanilla = bool(prim.get("vanilla"))
    if vanilla:
        left = [f"{n} {c}" for n, c, own, _ in rows if own in mod["owners"] and names.slot_number(n) is not None]
        if left:
            raise Stop(4, f"a vanilla pass for {mod['slug']}, but its paks are in this game: {', '.join(left)} "
                          "(take them out at the session's up: --without)")
    else:
        stale = not_installed(mod["paks"], rows, mod["owners"])
        if stale and not o.get("as-installed"):
            raise Stop(4, f"{mod['slug']}: its own pak is not the one in this game: "
                       + "; ".join(f"{os.path.basename(p)} crc {c}" for p, c, _ in stale))
    st = {"out": out, "holder": prim["holder"], "mod": mod["toml"], "mod_dir": mod["dir"], "slug": mod["slug"],
          "owner": mod["owner"], "owners": mod["owners"], "hero": hero, "key": prim.get("key"), "runs": [],
          "up": True, "held": False, "primary": prim["out"], "map": prim.get("map"), "build": prim.get("build"),
          "launched_at": prim.get("launched_at"), "game_pid": prim.get("game_pid"), "take": prim.get("take"),
          "installed_before": prim.get("installed_before"), "installed_filmed": filmed,
          "stale": [] if vanilla else [{"pak": p, "crc": c, "installed": h} for p, c, h in not_installed(mod["paks"], rows, mod["owners"])]}
    if vanilla:
        st["vanilla"] = True
    forget_filmed(out)
    with open(os.path.join(out, "installed_before.txt"), "w", encoding="utf-8") as f:
        f.write(st["installed_before"] or "")
    ours(st)
    import console as C
    con = C.Console(st["key"])
    say(f"JOIN: {mod['slug']} as {hero} in {prim['slug']}'s game (pid {prim.get('game_pid')})")
    load_map(st, con)
    st["log_from"] = C.log_size()
    save(st)
    enter_hero(st, con, reset=True)
    save(st)
    watch_map(st)
    prim = load(prim["out"])
    prim.setdefault("members", []).append(out)
    save(prim)
    note_folder(out, o.get("keep-frames") or os.path.exists(os.path.join(prim["out"], "KEEP")))
    return 0


def group(o, specs):
    """Several mods' passes in one game: `up` for the first, `join` and its pass for each of the others, one `down`,
    then each pass folder's index as `qa` writes it. `specs`: [(mod folder or mod.toml, pass folder, items or None for
    the mod's [ingame] pass, or "quick" for its short check)]. Mods for different heroes only (a hero is one player's at a time); each mod's paks must
    be the installed ones, or, with --vanilla, all of them out (--without for every mod after the first). A member
    that cannot join or fails is that member's result; the others carry on. Returns {pass folder: exit code}."""
    if o.get("no-frames"):
        os.environ["MAGICIAN_NO_FRAMES"] = "1"
    rcs = {}
    first_mod, first_out, first_items = specs[0]
    o1 = dict(o, mod=first_mod, out=first_out)
    up(o1)
    try:
        for i, (mod, out, items) in enumerate(specs):
            info = read_mod(find_mod_toml(mod))
            quick = items == "quick"
            if items is None or quick:
                items = items_for(info, quick)
            try:
                if i:
                    join(dict(o, mod=mod, out=out, session=first_out))
                if quick:
                    mark_quick(out, info)
                rcs[out] = run(dict(o, out=out), items)
            except Stop as e:
                say(f"{os.path.basename(out)}: {e}")
                rcs[out] = e.code
                if e.code == 9:
                    break   # the game is no longer ours: nothing more goes in
    finally:
        st = load(first_out)
        if st.get("held"):
            try:
                down_state(st)
            except Stop as e:
                say(f"hand-back: {e}")
                rcs[first_out] = rcs.get(first_out) or e.code
    for _, out, _ in specs:
        if os.path.isfile(state_path(out)):
            st = load(out)
            write_index(st, qa_findings(st) if os.path.isfile(os.path.join(out, "console_full.log")) else [])
    return rcs


# ---- the command line ----------------------------------------------------------------------------------------------

ROOM = 1e9          # bytes a pass wants free before the game is launched; a list of films is worked out for itself (replay.py)
VALUED = {"--out", "--mod", "--pak", "--as", "--holder", "--map", "--hero", "--wait", "--size", "--timeout", "--key",
          "--take", "--marks", "--w0", "--actor", "--fps", "--retakes", "--without", "--session", "--mods"}
FLAGS = {"--vanilla", "--restore", "--force", "--menu", "--no-hero", "--no-tv", "--load", "--no-check", "--as-typed", "--no-probe", "--as-installed",
         "--no-frames", "--quick", "--keep-frames"}
VERBS = ("up", "run", "film", "down", "sheets", "index", "all", "qa", "where", "join", "group")


def parse(argv):
    if argv[:1] == ["help"] or clihelp.asked(argv):
        raise Stop(0, __doc__)
    if not argv or argv[0] not in VERBS:
        raise Stop(2, __doc__)
    o, rest = {}, []
    i = 1
    while i < len(argv):
        a = argv[i]
        if a in VALUED:
            if i + 1 >= len(argv):
                raise Stop(2, f"{a} needs a value")
            if a in ("--pak", "--as"):
                o.setdefault(a[2:], []).append(argv[i + 1])
            else:
                o[a[2:]] = argv[i + 1]
            i += 2
        elif a in FLAGS:
            o[a[2:]] = True
            i += 1
        elif a.startswith("--"):
            raise Stop(2, f"unknown option {a} (mod_session.py has: {', '.join(sorted(VALUED | FLAGS))})")
        else:
            rest.append(a)
            i += 1
    if argv[0] != "where" and "out" not in o:
        raise Stop(2, "--out DIR is required")
    if o.get("pak") and o.get("vanilla"):
        raise Stop(2, "--pak and --vanilla are two different passes: give one")
    if len(o.get("as") or []) > len(o.get("pak") or []):
        raise Stop(2, "--as says which slot the --pak beside it goes in: give one for each --pak, or none")
    if o.get("as"):
        o["as"] = [as_slot(s) for s in o["as"]]
    if o.get("size") and not re.fullmatch(r"[1-9]\d*x[1-9]\d*", o["size"].lower()):
        raise Stop(2, f"--size is WIDTHxHEIGHT, as in 1920x1080, got {o['size']!r}")
    whole(o, "retakes", 3)
    for name in ("wait", "timeout"):
        if name in o and not re.fullmatch(r"\d+(\.\d+)?", o[name]):
            raise Stop(2, f"--{name} is a number of seconds, got {o[name]!r}")
    if o.get("force") and not (o.get("pak") and o.get("restore")):
        raise Stop(2, "--force installs a pak lint refuses only for a look: give it with --pak and --restore")
    if o.get("without") and not o.get("restore"):
        raise Stop(2, "--without takes other mods' paks out only for the pass: give it with --restore, so they go back")
    return argv[0], o, rest


def main(argv):
    try:
        if argv[:1] == ["sweep"]:
            import sweep
            return sweep.main(argv[1:])
        verb, o, rest = parse(argv)
        if verb == "where":
            if not rest:
                raise Stop(2, "where <item>")
            toml = find_mod_toml(o.get("mod") or os.getcwd())
            p = resolve_item(rest[0], read_mod(toml)["dir"] if toml else None)
            if not p:
                raise Stop(2, f"no scenario, plan or stage {rest[0]!r}")
            print(p)
            return 0
        if verb == "up":
            if o.get("no-frames"):
                os.environ["MAGICIAN_NO_FRAMES"] = "1"
            return up(o)
        if verb == "join":
            if not o.get("session"):
                raise Stop(2, "join needs --session <the folder of the session whose game it joins>")
            return join(o)
        if verb == "group":
            mods = [m for m in (o.get("mods") or "").split(",") if m]
            if len(mods) < 2:
                raise Stop(2, "group needs --mods A,B[,...]: two or more mods, for different heroes")
            tomls = [find_mod_toml(m) for m in mods]
            if None in tomls:
                raise Stop(2, "no mod.toml for " + ", ".join(m for m, t in zip(mods, tomls) if not t))
            infos = [read_mod(t) for t in tomls]
            heroes = [i["hero"] for i in infos]
            if len(set(heroes)) != len(heroes):
                raise Stop(2, "group: two mods for one hero (" + ", ".join(heroes) + "): one game holds one of each")
            lists = [items_for(i, o.get("quick")) for i in infos]
            missing = [f"{i['slug']}: {x}" for i, li in zip(infos, lists) for x in li if not resolve_item(x, i["dir"])]
            if missing or not all(lists):
                raise Stop(2, "not found before launching: " + (", ".join(missing) or "a mod with no [ingame] pass"))
            refuse_mistakes([resolve_item(x, i["dir"]) for i, li in zip(infos, lists) for x in li])
            if not o.get("menu"):
                for i, li in zip(infos, lists):
                    at = o.get("map") or i["map"] or "new_player_basics"
                    refuse_walks([resolve_item(x, i["dir"]) for x in li], at, i["hero"])
                    foresee([resolve_item(x, i["dir"]) for x in li], i, at, i["hero"], o)
            if o.get("vanilla"):
                o["restore"] = True
                o["without"] = ",".join(sorted({w for i in infos[1:] for w in i["owners"]}))
            out = os.path.abspath(o["out"])
            rcs = group(o, [(t, os.path.join(out, i["slug"]), "quick" if o.get("quick") else None) for t, i in zip(tomls, infos)])
            for d, rc in rcs.items():
                say(f"{os.path.basename(d)}: {'ok' if rc == 0 else f'rc {rc}'}")
            return max(rcs.values(), default=1)
        if verb == "run":
            if not rest:
                raise Stop(2, "run needs at least one item")
            return run(o, rest)
        if verb == "film":
            if len(rest) != 1:
                raise Stop(2, "film <shots.txt>")
            return film(o, os.path.abspath(rest[0]))
        if verb == "down":
            return down(o)
        if verb == "sheets":
            sheets(os.path.abspath(o["out"]))
            return 0
        if verb == "index":                              # after a logdiff fix, a filmed pass's report without refilming
            st = load(os.path.abspath(o["out"]))
            write_index(st, qa_findings(st) if os.path.isfile(os.path.join(st["out"], "console_full.log")) else [])
            say(f"index: {os.path.join(st['out'], 'index.md')}")
            return 0
        if verb in ("all", "qa"):
            items, quick_of = rest, None
            if o.get("quick") and (verb != "qa" or rest):
                raise Stop(2, "--quick runs the mod's [ingame] quick list: give it to qa, with no items")
            if verb == "qa" and not items:
                toml = find_mod_toml(o.get("mod") or os.getcwd())
                info = read_mod(toml) if toml else None
                items = items_for(info, o.get("quick")) if info else []
                quick_of = info if o.get("quick") else None
                if not items:
                    raise Stop(2, "qa: no items given and the mod.toml has no [ingame] pass")
            if not items:
                raise Stop(2, "all needs at least one item")
            toml = find_mod_toml(o.get("mod") or os.getcwd())
            missing = [i for i in items if not resolve_item(i, read_mod(toml)["dir"] if toml else None)]
            if missing:
                raise Stop(2, "not found before launching: " + ", ".join(missing))
            refuse_mistakes([resolve_item(i, read_mod(toml)["dir"] if toml else None) for i in items])
            if not o.get("menu"):
                info = read_mod(toml) if toml else {}
                hero = o.get("hero") or info.get("hero")
                if hero and not hero.startswith("hero_"):
                    hero = "hero_" + hero.lower()
                found = [resolve_item(i, info.get("dir")) for i in items]
                at, hero = o.get("map") or info.get("map") or "new_player_basics", None if o.get("no-hero") else hero
                refuse_walks(found, at, hero)
                foresee(found, info, at, hero, o)
            return all_(o, items, qa=verb == "qa", quick_of=quick_of)
    except Stop as e:
        print(str(e) if str(e) == __doc__ else f"session: {e}", flush=True)
        return e.code
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
