"""Old sessions' raw frames, cleared once their contact sheets are cut. Standard library only.

    python -I sweep.py [DIR...] [--days N] [--dry-run]     (also: magician session sweep ...)

A pass films hundreds of full-size PNGs and lossless recordings, and what is read afterwards is the contact sheet. The
frames stay for a few days to be looked at closely, then go: a burst's f000.png on, a turntable's or an orbit's
<tag>_000.png on, and the film folder's .mkv files, each only when its own sheet is there (a missing one is cut first).
The paks a session kept to put back (<out>/restore) go too, once it has checked that they are back. Sheets, single
shots, logs, frames.tsv, index.md and session.json always stay.

Every session does this as it ends, for the sessions on its list (<work>/sessions.txt): those run since this came in,
so nothing filmed before an update goes by itself. Only folders inside the work folder or the system's temp folder are
cleared that way, never one below a folder whose name starts with a dot: a folder you chose elsewhere is yours. Naming
DIR clears every session found below it, older ones too, wherever it is.

Kept: a session that is still up; one with a file named KEEP in its folder (`up --keep-frames` writes it); one that a
script or data file (.py, .json, .toml, .ps1) of its mod names, since a store page or a card may be made from its
frames; and all of them for --days N (MAGICIAN_KEEP_DAYS, config `keep_days`; 3 when unset, `never` turns the clearing
off).
"""
import os
import re
import shutil
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gamepaths  # noqa: E402

DAYS = 3.0
BURST = re.compile(r"f\d{3,}\.png")
TURN = re.compile(r"(.+)_(\d{3})\.png")


def keep_days(given=None):
    """How long frames stay, in days, or None for ever."""
    v = str(given if given is not None else os.environ.get("MAGICIAN_KEEP_DAYS") or gamepaths.config("keep_days") or DAYS)
    if v.strip().lower() in ("never", "off"):
        return None
    try:
        days = float(v)
    except ValueError:
        raise ValueError(f"keep_days is a number of days or `never`, not {v!r}")
    if not days >= 0:
        raise ValueError(f"keep_days is a number of days or `never`, not {v!r}")
    return days


# ---- which sessions ------------------------------------------------------------------------------------------------

def list_path():
    return os.path.join(os.path.dirname(gamepaths.game_lock()), "sessions.txt")


def remember(out):
    """Note a session's folder, so that a later one can clear it."""
    out = os.path.abspath(out)
    if out not in remembered():
        os.makedirs(os.path.dirname(os.path.abspath(list_path())), exist_ok=True)
        with open(list_path(), "a", encoding="utf-8") as f:
            f.write(out + "\n")


def remembered():
    try:
        with open(list_path(), encoding="utf-8") as f:
            return [line.strip() for line in f if line.strip()]
    except OSError:
        return []


def below(root):
    """Every session folder under `root` (one holding a session.json), links not followed."""
    found = []
    for d, dirs, files in os.walk(root):
        dirs[:] = [x for x in dirs if not x.startswith(".") and x != "restore"]
        if "session.json" in files:
            found.append(d)
    return found


def ours_to_clear(out):
    """A folder a session clears without being asked: inside the work or temp folder, below no dot folder."""
    p = os.path.normcase(os.path.realpath(out))
    for root in (gamepaths.work(), tempfile.gettempdir()):
        r = os.path.normcase(os.path.realpath(root))
        if p.startswith(r + os.sep):
            return not any(x.startswith(".") for x in p[len(r) + 1:].split(os.sep))
    return False


# ---- what goes -----------------------------------------------------------------------------------------------------

def raw(out):
    """[(contact sheet, the frames it was cut from)] for everything filmed under `out`."""
    found = []
    for d, dirs, files in os.walk(out):
        # a group's member below it is a session of its own, with its own KEEP
        dirs[:] = [x for x in dirs if x != "restore" and not os.path.isfile(os.path.join(d, x, "session.json"))]
        burst = [os.path.join(d, f) for f in files if BURST.fullmatch(f)]
        if burst and d != out:
            found.append((d + "_sheet.png", burst))
        turns = {}
        for f in files:
            m = TURN.fullmatch(f)
            if m and not BURST.fullmatch(f):
                turns.setdefault(m.group(1), []).append(os.path.join(d, f))
        found += [(os.path.join(d, t + "_sheet.png"), fs) for t, fs in turns.items() if len(fs) >= 3]
        if os.path.basename(d) == "film":
            found += [(os.path.join(d, f[:-4] + "_sheet.png"), [os.path.join(d, f)]) for f in files if f.endswith(".mkv")]
    return found


def cut(sheet):
    try:
        return os.path.getsize(sheet) > 0
    except OSError:
        return False


def clear(out, dry=False):
    """(bytes freed, files removed, [sheets that could not be cut: their frames stay]) for one session."""
    import mod_session as S
    sets = raw(out)
    if not dry and any(not cut(s) for s, _ in sets):
        S.sheets(out)
    freed = gone = 0
    uncut = []
    for sheet, frames in sets:
        if not cut(sheet):
            uncut.append(sheet)
            if not dry:
                continue
        for f in frames:
            try:
                size = os.path.getsize(f)
                if not dry:
                    os.remove(f)
                freed, gone = freed + size, gone + 1
            except OSError:
                pass   # open in a viewer: the next session gets it
    kept = os.path.join(out, "restore")
    if os.path.isdir(kept) and S.load(out).get("restore_verified"):
        for d, _, files in os.walk(kept):
            for f in files:
                freed, gone = freed + os.path.getsize(os.path.join(d, f)), gone + 1
        if not dry:
            shutil.rmtree(kept, ignore_errors=True)
    return freed, gone, uncut


def sources(mod_dir, seen={}):
    """The text of a mod's own scripts and data files, read once."""
    if mod_dir not in seen:
        text = []
        for d, dirs, files in os.walk(mod_dir or ""):
            dirs[:] = [x for x in dirs if not x.startswith(".")]
            for f in files:
                p = os.path.join(d, f)
                if f.lower().endswith((".py", ".json", ".toml", ".ps1")) and os.path.getsize(p) < 2_000_000:
                    with open(p, encoding="utf-8", errors="replace") as fh:
                        text.append(fh.read())
        seen[mod_dir] = "\n".join(text)
    return seen[mod_dir]


def named(out, mod_dir):
    """The session's folder is a part of some path, or a whole string, in its mod's files."""
    name = re.escape(os.path.basename(out))
    return re.search(r"""[\\/"']""" + name + r"""[\\/"']""", sources(mod_dir)) is not None


def due(out, days, now=None):
    """Why a session's frames stay for now, or None when they can go."""
    import gamelock
    import mod_session as S
    try:
        st = S.load(out)
        age = ((now or time.time()) - os.path.getmtime(S.state_path(out))) / 86400
    except (S.Stop, OSError):
        return "no session there"
    if os.path.exists(os.path.join(out, "KEEP")):
        return "KEEP"
    lock = gamelock.read()
    if (st.get("up") or st.get("held")) and lock and lock["holder"] == st.get("holder"):
        return "still up"
    if age < days:
        return f"{age:.1f} days old"
    if named(out, st.get("mod_dir")):
        return "its mod names it"
    return None


def sweep(roots=(), days=None, dry=False, skip=(), say=print):
    """Clear every session that is due. Returns the bytes freed."""
    days = keep_days(days)
    if days is None:
        return 0
    if roots:
        outs = [o for r in roots for o in below(os.path.abspath(r))]
    else:
        outs = [o for o in remembered() if ours_to_clear(o)]
    skip = {os.path.normcase(os.path.abspath(s)) for s in skip}
    total = files = sessions = 0
    for out in sorted({os.path.normcase(os.path.abspath(o)): o for o in outs}.values()):
        if os.path.normcase(os.path.abspath(out)) in skip:
            continue
        why = due(out, days)
        if why:
            if roots and why in ("KEEP", "its mod names it"):
                say(f"kept ({why}): {out}")
            continue
        freed, gone, uncut = clear(out, dry)
        for s in uncut:
            say(f"no sheet yet: {s}" if dry else f"frames kept, their sheet could not be cut: {s}")
        if gone:
            total, files, sessions = total + freed, files + gone, sessions + 1
            if dry or roots:
                say(f"{freed / 1e6:8.0f} MB  {gone:5d} files  {out}")
    if files:
        say(f"{'would clear' if dry else 'cleared'} {total / 1e9:.2f} GB of raw frames and kept paks "
            f"({files} files, {sessions} session(s) over {days:g} days old); their contact sheets stay")
    elif dry or roots:
        say(f"nothing to clear: no session over {days:g} days old has raw frames")
    if not roots and not dry:   # forget the folders that are gone
        left = [o for o in remembered() if os.path.isdir(o)]
        if left != remembered():
            with open(list_path(), "w", encoding="utf-8") as f:
                f.write("".join(o + "\n" for o in left))
    return total


def main(argv):
    roots, days, dry, i = [], None, False, 0
    while i < len(argv):
        a = argv[i]
        if a in ("--help", "-h", "help"):
            print(__doc__)
            return 0
        if a == "--days" and i + 1 < len(argv):
            days, i = argv[i + 1], i + 1
        elif a == "--dry-run":
            dry = True
        elif a.startswith("-"):
            print(f"sweep: unknown option {a}\n{__doc__}")
            return 2
        elif not os.path.isdir(a):
            print(f"sweep: no folder {a}")
            return 2
        else:
            roots.append(a)
        i += 1
    try:
        sweep(roots, days, dry)
    except ValueError as e:
        print(f"sweep: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
