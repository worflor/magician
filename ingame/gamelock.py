"""One user of the game at a time.

Several pipelines drive the one retail game (launch, console scenarios, captures). They must not overlap: a second
`map` or `selecthero` mid-scenario wrecks the first one's shots. The lock is a small JSON file naming the holder
(a pipeline, a scenario, a caller):

    <reference>/work/ingame-game.lock   (MAGICIAN_GAME_LOCK overrides; gamepaths.py resolves it as magician does)

Rules:
- The holder is `--holder NAME`, else the MAGICIAN_GAME_HOLDER environment variable, else "anonymous" (all unnamed
  callers share one name, so they do not exclude each other; name your pipeline to be protected from the others).
- The game is bound to the lock: launch.py records the pid (and start time) of the deadlock.exe it started
  (`bind`). Only the holder, and only in that game, may type (console.py) or stop it (stop_game.py): a game the
  holder did not launch, or one left running by another pipeline, is never driven (`may_drive`). Adopting a game you
  started yourself is explicit (launch.py --adopt).
- The lock is stale when its bound game has exited and no deadlock.exe is running, so a closed or crashed game frees
  it. Exceptions: a launch in progress (`launching`, for as long as the process launching it runs, at most LAUNCH_MAX
  seconds, and LAUNCH_GRACE seconds without one), a lock taken moments ago (FRESH_GRACE), and a hold (`--hold`: a hand-back still working on the closed game's files).
- A holder's release is refused while the game it launched is still running or exiting: the seat is free only once
  the process is gone, so the next holder can never launch beside (or be killed by) a game that is closing.
  `--leave-running` hands the seat back over a live game on purpose; the next holder still cannot drive it.
- Callers that wait stand in line, first come first served: each leaves a ticket in `<lock>.queue`, and a free seat
  goes to the oldest one still waiting. A wait that ran out, or a waiter that was stopped, keeps its place for
  PLACE_KEPT seconds when the same holder asks again; meanwhile it holds nobody up. A caller that does not wait
  (`--wait 0`: a hand-back, a tool of the session itself) is not in the line.
- `stop_game.py` clears it. A caller that is not the holder is refused, and the lock names who holds it.

    python -I gamelock.py acquire [--holder NAME] [--what TEXT] [--wait SECS] [--launching] [--hold SECS]
    python -I gamelock.py bind [--holder NAME] [--pid N]      (the running deadlock.exe, or that one)
    python -I gamelock.py may-drive [--holder NAME]          (exit 0 when NAME holds the seat and the running game is
                                                              the one bound to it; 3 with the reason otherwise)
    python -I gamelock.py release [--holder NAME] [--leave-running] [--force]
    python -I gamelock.py status            (exit 0 free, 3 held; prints the holder, and who is waiting)

Exit codes: 0 ok, 3 held by someone else, the wait ran out, or refused (the reason is printed).
`--force` is for a person at the keyboard who has looked at the game; no script passes it.
"""
import contextlib
import json
import os
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # python -I leaves the script folder off the path
import gameos  # noqa: E402
import gamepaths  # noqa: E402

LOCK = gamepaths.game_lock()
LAUNCH_GRACE = 300.0
LAUNCH_MAX = 3600.0   # the longest a live launcher keeps a seat with no game running (a hung one must not keep it forever)
FRESH_GRACE = 120.0   # a lock taken moments ago is the holder about to launch, not a stale one
PLACE_KEPT = 300.0    # how long a waiter that stopped asking can come back to its place in the line
DEFAULT_HOLDER = "anonymous"


def game_pids():
    """The pids of every running game (gameos.py: tasklist on Windows, /proc on Linux)."""
    return gameos.game_pids()


def game_running():
    """Is the game running?"""
    return bool(game_pids())


def process_started(pid):
    """When process `pid` was created (Unix time), or None when it is not running (or cannot be asked)."""
    return gameos.process_started(pid)


def process_alive(pid, started=None):
    """Is `pid` the same live process that was created at `started`? (A pid is reused after its process exits: the
    start time tells a new process with an old number from the one the lock was bound to.)"""
    t = process_started(pid)
    if t is None:
        return False
    return started is None or not t or abs(t - started) < 2.0


def bound_alive(lock, alive=None):
    """The game bound to this lock is still running (or still exiting: a process is alive until its last thread ends)."""
    alive = alive or process_alive
    return lock is not None and isinstance(lock.get("game_pid"), int) and alive(lock["game_pid"], lock.get("game_started"))


def taker_alive(lock, alive=None):
    """The process that took this lock (a session, or the launcher) is still running."""
    alive = alive or process_alive
    return isinstance(lock.get("pid"), int) and alive(lock["pid"], lock.get("pid_started"))


def in_use(lock, alive=None):
    """A session of this lock is still going: its process runs, the game it launched does, or its hand-back does.
    Between a session's steps no process of it runs at all: the game it launched is what says it is there."""
    return taker_alive(lock, alive) or bound_alive(lock, alive) or time.time() < lock.get("busy_until", 0)


def _taker():
    """This process, as a lock names it: its pid, and its start time to tell it from a later process with that number."""
    return {"pid": os.getpid(), "pid_started": process_started(os.getpid())}


def holder_name(explicit=None):
    return explicit or os.environ.get("MAGICIAN_GAME_HOLDER") or DEFAULT_HOLDER


# The longest a lock's times may reach ahead of the clock: a start in the future, or a hold past this, is a corrupt
# or hostile file, and would otherwise keep the game held with no game running until someone forces it free.
MAX_AHEAD = 24 * 3600


def read(path=None):
    """The lock, or None for no lock or one that does not read: not JSON, no holder, or times that are not numbers
    (a lock that can't be judged is stale; a pipeline would otherwise crash reading it, or hold the game forever)."""
    try:
        d = json.loads(_patiently(lambda: _text(path or LOCK)))
    except (OSError, ValueError):
        return None
    if not isinstance(d, dict) or not isinstance(d.get("holder"), str) or not d["holder"]:
        return None
    now = time.time()
    for k in ("since", "busy_until"):
        v = d.get(k, 0)
        if isinstance(v, bool) or not isinstance(v, (int, float)) or v != v or abs(v) == float("inf") or v > now + MAX_AHEAD:
            return None
    pid = d.get("game_pid")
    if pid is not None and (isinstance(pid, bool) or not isinstance(pid, int) or pid <= 0):
        return None
    st = d.get("game_started")
    if st is not None and (isinstance(st, bool) or not isinstance(st, (int, float)) or st != st or abs(st) == float("inf")):
        return None
    owner_pid = d.get("pid")
    if owner_pid is not None and (isinstance(owner_pid, bool) or not isinstance(owner_pid, int) or owner_pid <= 0):
        return None
    owner_st = d.get("pid_started")
    if owner_st is not None and (isinstance(owner_st, bool) or not isinstance(owner_st, (int, float)) or owner_st != owner_st or abs(owner_st) == float("inf")):
        return None
    return d


def is_stale(lock, running, now=None, alive=None):
    """No lock content, or no game running (unless a launch is still booting it, or the lock was just taken:
    a pipeline that takes the lock and then launches must not lose it to another pipeline in between).
    A lock whose bound game is still alive is never stale, whatever the process list said a moment ago."""
    if lock is None:
        return True
    if running or bound_alive(lock, alive):
        return False
    now = time.time() if now is None else now
    if now < lock.get("busy_until", 0):   # the holder is still working on the closed game's files (an uninstall)
        return False
    age = now - lock.get("since", 0)
    if age < FRESH_GRACE:
        return False
    if not lock.get("launching"):
        return True
    if age < LAUNCH_GRACE:
        return False
    # 2026-12-25: on a loaded machine the install and the start took over 5 minutes; the seat read as free, another
    # session took it mid-launch, and the first one's pak stayed in the install
    return not (age < LAUNCH_MAX and taker_alive(lock, alive))


def describe(lock):
    ago = int(time.time() - lock.get("since", time.time()))
    return f"{lock['holder']} ({lock.get('what') or 'no scenario'}), for {ago // 60}m{ago % 60:02d}s"


def _text(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def _patiently(do, secs=5.0):
    """Windows refuses to open, replace or delete a file for the instant another process has it: ask again."""
    end = time.time() + secs
    while True:
        try:
            return do()
        except PermissionError:
            if time.time() >= end:
                raise
            time.sleep(0.005)


def _write(path, lock):
    """Written beside the lock and moved into place, so nobody ever reads half of one."""
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)   # the lock may be a bare file name
    tmp = f"{path}.{os.getpid()}-{threading.get_ident()}.tmp"
    try:
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(lock, f)
            f.flush()
            os.fsync(f.fileno())
        _patiently(lambda: os.replace(tmp, path))
    except BaseException:
        try:
            os.remove(tmp)
        except OSError:
            pass
        raise


def _remove(path):
    try:
        _patiently(lambda: os.remove(path))
    except OSError:
        pass


@contextlib.contextmanager
def _turn(path, secs=60.0):
    """One process at a time looks at the lock and changes it. The system lets go of `<lock>.turn` when its process
    ends, however it ends.
    2026-12-25: a launch refreshes its lock every few seconds, and used to empty the file to do it. A waiter that read
    it in that instant saw no lock, took the seat mid-launch, and the game came up as nobody's."""
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    fd = os.open(path + ".turn", os.O_RDWR | os.O_CREAT)
    try:
        end = time.time() + secs
        while True:
            try:
                if os.name == "nt":
                    import msvcrt
                    msvcrt.locking(fd, msvcrt.LK_NBLCK, 1)
                else:
                    import fcntl
                    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except OSError:
                if time.time() >= end:
                    raise
                time.sleep(0.005)
        try:
            yield
        finally:
            if os.name == "nt":
                os.lseek(fd, 0, os.SEEK_SET)
                msvcrt.locking(fd, msvcrt.LK_UNLCK, 1)
    finally:
        os.close(fd)


def line(path=None):
    """Everyone in the line for the seat, oldest first: [(ticket file, ticket)]. Tickets nobody came back to are cleared."""
    folder, out, now = (path or LOCK) + ".queue", [], time.time()
    try:
        names = [n for n in os.listdir(folder) if n.endswith(".json")]
    except OSError:
        return []
    for n in names:
        p = os.path.join(folder, n)
        t = read(p)
        seen = t.get("seen") if t else None
        if not isinstance(seen, (int, float)) or not isinstance(t.get("since"), (int, float)) or not -MAX_AHEAD < now - seen < PLACE_KEPT:
            try:
                os.remove(p)
            except OSError:
                pass
            continue
        out.append((p, t))
    return sorted(out, key=lambda x: (x[1]["since"], x[0]))


def waiting(path=None, alive=None):
    """The part of the line that is waiting right now: its process runs and asked within the last minute."""
    return [(p, t) for p, t in line(path) if taker_alive(t, alive) and time.time() - t["seen"] < 60]


def _join(path, holder, what, alive=None):
    """This process's ticket. The same holder's place from a wait that ended moments ago is taken up again."""
    since = time.time()
    for p, t in line(path):
        if t["holder"] == holder and not taker_alive(t, alive):
            since = t["since"]
            try:
                os.remove(p)
            except OSError:
                pass
            break
    mine = os.path.join(path + ".queue", f"{os.getpid()}-{time.time_ns()}.json")
    ticket = {"holder": holder, "what": what, "since": since, **_taker()}
    _stamp(mine, ticket)
    return mine, ticket


def _stamp(mine, ticket):
    """Say this waiter is still here. Written whole and moved into place, so no reader sees half a ticket."""
    ticket["seen"] = time.time()
    try:
        _write(mine, ticket)
    except OSError:
        pass   # a reader has it open: the next poll stamps it


def acquire(holder, what="", wait=0.0, launching=False, path=None, running=game_running,
            say=print, poll=2.0, hold=0.0, alive=None, fresh=False, session=None):
    """True when `holder` now holds the game: `_acquire`, standing in line while it waits. `session` (its folder) is
    written into the lock, so one session of a holder can tell its game from another's."""
    path = path or LOCK
    if wait <= 0:
        return _acquire(holder, what, 0.0, launching, path, running, say, poll, hold, alive, fresh, None, session)
    mine, ticket = _join(path, holder, what, alive)
    got = False
    try:
        got = _acquire(holder, what, wait, launching, path, running, say, poll, hold, alive, fresh, (mine, ticket), session)
        return got
    finally:
        if got:   # a wait that ran out leaves its ticket: the place is kept for the same holder's next try
            try:
                os.remove(mine)
            except OSError:
                pass


def _acquire(holder, what="", wait=0.0, launching=False, path=None, running=game_running,
             say=print, poll=2.0, hold=0.0, alive=None, fresh=False, place=None, session=None):
    """True when `holder` now holds the game. False when someone else does (after waiting `wait` seconds).
    `place`: this waiter's ticket; a free seat is left to an older one that is still waiting.
    `hold`: the lock stays held for that many seconds even with no game running (a hand-back that closes the game
    and then uninstalls a pak keeps the seat until it releases it).
    `fresh`: a session that starts from nothing. When one under the same name is still going (`in_use`), that is
    another session of the same mod, still filming: it is waited for like anybody else's."""
    path = path or LOCK
    deadline = time.time() + wait
    said = 0.0
    while True:
        ahead = []
        if place:
            _stamp(*place)
            ahead = [t for p, t in waiting(path, alive) if (t["since"], p) < (place[1]["since"], place[0])]
        up = running()   # asked outside the turn: it can take a second, and a game it missed is in the lock (bound_alive)
        with _turn(path):
            lock = read(path)
            stale = is_stale(lock, up, alive=alive)
            if stale and not ahead:
                if lock is not None:
                    say(f"game lock: clearing a stale lock of {describe(lock)} (no deadlock.exe running)")
                mine = {"holder": holder, "what": what, "since": time.time(), "launching": launching, **_taker()}   # pid: the taker, not the game
                if hold:
                    mine["busy_until"] = time.time() + hold
                if session:
                    mine["session"] = session
                _write(path, mine)
                return True
            if not stale and lock["holder"] == holder and not (fresh and lock.get("pid") != os.getpid() and in_use(lock, alive)):
                lock.update({"what": what or lock.get("what", ""), "launching": launching})
                if fresh or (launching and not taker_alive(lock, alive)):   # a launcher takes over from a caller that has gone
                    lock.update(_taker())
                if session:
                    lock["session"] = session
                if hold:
                    lock["busy_until"] = time.time() + hold
                _write(path, lock)
                return True
        by = "free, and next in line is " + describe(ahead[0]) if stale else "in use by " + describe(lock)
        if time.time() >= deadline:
            say(f"game lock: the game is {by}. Wait for it, or ask them to run stop_game.py "
                f"(you are '{holder}'; set MAGICIAN_GAME_HOLDER to name your pipeline)")
            return False
        if time.time() - said >= 30:
            say(f"game lock: waiting, the game is {by}" + (f"; ahead in line: {', '.join(t['holder'] for t in ahead)}" if ahead else ""))
            said = time.time()
        time.sleep(poll)


def release_refusal(lock, holder, leave_running=False, force=False, alive=None):
    """Why `holder` may not clear this lock, or None when it may."""
    if lock is None or force:
        return None
    if lock["holder"] != holder:
        return f"held by {describe(lock)}, not by '{holder}'"
    if not leave_running and bound_alive(lock, alive):
        return (f"the game '{holder}' launched (pid {lock['game_pid']}) is still running or exiting; the seat is free "
                f"only once it is gone (stop_game.py waits for that; --leave-running hands it back over a live game)")
    return None


def release(holder, force=False, path=None, leave_running=False, alive=None, say=None):
    """Clear the lock if `holder` holds it and the game it launched has exited (or `leave_running`, or `force`).
    Returns False, and says why, when the lock stays."""
    path = path or LOCK
    with _turn(path):
        lock = read(path)
        why = release_refusal(lock, holder, leave_running, force, alive)
        if why:
            if say:
                say(f"game lock: not released: {why}")
            return False
        if lock is not None:
            _remove(path)
    return True


def bind(holder, pid, path=None, alive=None, started=None):
    """Record the game `holder` launched (or knowingly adopted) in its lock: from now on only that game is driven.
    False when `holder` does not hold the seat or `pid` is no running process."""
    path = path or LOCK
    started = started or process_started
    with _turn(path):
        lock = read(path)
        if lock is None or lock["holder"] != holder:
            return False
        t = started(pid)
        if t is None:
            return False
        lock.update({"game_pid": pid, "game_started": t, "launching": False})
        _write(path, lock)
        return True


def running_game(lock, pids=None):
    """The deadlock.exe to judge: the lock's bound game when it is among the running ones, else the first running
    one (0 for none). Two games at once happen (another player's own instance); only the bound one is ever ours."""
    pids = game_pids() if pids is None else pids
    if lock is not None and lock.get("game_pid") in pids:
        return lock["game_pid"]
    return pids[0] if pids else 0


def may_drive(lock, holder, pid, alive=None):
    """Why `holder` may not type into, or stop, the running game `pid` (0: none found), or None when it may: the
    seat must be the holder's, and the game the one bound to the seat at launch."""
    alive = alive or process_alive
    if lock is None:
        return f"nobody holds the game seat; take it with launch.py (or mod_session.py up), which binds the game it starts"
    if lock["holder"] != holder:
        return f"the game is in use by {describe(lock)} (you are '{holder}')"
    if not pid:
        return "no Deadlock window is running"
    if not isinstance(lock.get("game_pid"), int):
        return (f"'{holder}' holds the seat but no game is bound to it: this game (pid {pid}) was not launched by this "
                f"holder. Launch through launch.py, or adopt your own instance with launch.py --adopt")
    if lock["game_pid"] != pid or not alive(pid, lock.get("game_started")):
        return (f"the running game (pid {pid}) is not the one '{holder}' launched (pid {lock['game_pid']}); "
                f"it belongs to someone else, or the seat's game has exited")
    return None


def main(a):
    if a[:1] and a[0] in ("--help", "-h", "help"):
        print(__doc__)
        return 0
    if not a or a[0] not in ("acquire", "release", "status", "bind", "may-drive"):
        sys.exit(__doc__)

    def opt(name, default=None):
        if name not in a:
            return default
        i = a.index(name)
        if i + 1 >= len(a) or a[i + 1].startswith("--"):
            sys.exit(f"{name} needs a value")
        return a[i + 1]

    def seconds(name):
        v = opt(name, "0")
        try:
            x = float(v)
        except ValueError:
            x = -1.0
        if not 0 <= x <= MAX_AHEAD:
            sys.exit(f"{name} wants seconds from 0 to {MAX_AHEAD}, got {v}")
        return x

    holder = holder_name(opt("--holder"))
    if a[0] == "status":
        lock = read()
        free = is_stale(lock, game_running())
        print("free" if free else f"held by {describe(lock)}")
        for n, (_, t) in enumerate(waiting(), 1):
            print(f"  {n} in line: {describe(t)}")
        return 0 if free else 3
    if a[0] == "release":
        return 0 if release(holder, force="--force" in a, leave_running="--leave-running" in a, say=print) else 3
    if a[0] == "bind":
        if opt("--pid") is not None:
            if not opt("--pid").isdecimal():
                sys.exit(f"--pid wants a process id, got {opt('--pid')}")
            pid = int(opt("--pid"))
        else:
            pids = game_pids()
            if len(pids) != 1:
                print(f"game lock: not bound: {len(pids)} deadlock.exe running; name one with --pid")
                return 3
            pid = pids[0]
        if bind(holder, pid):
            print(f"game lock: {holder} bound to deadlock.exe pid {pid}")
            return 0
        print(f"game lock: not bound: '{holder}' does not hold the seat, or pid {pid} is not running")
        return 3
    if a[0] == "may-drive":
        lock = read()
        pid = running_game(lock)
        why = may_drive(lock, holder, pid)
        if why:
            print(f"refused: {why}")
            return 3
        print(f"ok: {holder} drives deadlock.exe pid {pid}")
        return 0
    return 0 if acquire(holder, opt("--what", ""), seconds("--wait"), "--launching" in a, hold=seconds("--hold")) else 3


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
