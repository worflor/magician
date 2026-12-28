"""Tests for session.py's hand-back (no game needed): python -I test_session.py

The rule under test: the seat is released only after pak90 is uninstalled AND verified gone (`magician install
--status` and the addons folder), however long the game takes to stop. 2026-11-22: a hung `quit` outlasted the
fixed 300 s hold, the lock went stale as the game exited, a waiting session took the seat and installed pak90, and
the closing session's uninstall then removed it (the next render ran without the kit and showed the HUD).
"""
import os
import shutil
import subprocess
import sys
import tempfile
import time
import types
import unittest
from unittest.mock import patch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import acting as A  # noqa: E402
import session as S  # noqa: E402
import gamelock as G  # noqa: E402


class FakeWorld:
    """The game, the addons folder, magician's install state and the clock, all fake. Time advances on sleep."""

    def __init__(self, quit_hangs_s=0.0, uninstall_fails=0, other_pipeline=True):
        self.now = 1_000_000.0
        self.running = True
        self.installed = True                 # pak90 in addons and in magician's status
        self.quit_hangs_s = quit_hangs_s      # how long stop_game.py spends before the game exits
        self.uninstall_fails = uninstall_fails
        self.events = []                      # the order things happened in
        self.other_pipeline = other_pipeline          # a session waiting for the seat (it installs pak90 when it gets it)
        self.other_has_seat = False
        self.lock = os.path.join(tempfile.mkdtemp(), "game.lock")

    # --- the waiting pipeline: polls the seat; when it gets it, it launches and installs pak90 ---
    def poll_other(self):
        if not self.other_pipeline or self.other_has_seat:
            return
        if G.acquire("cinema-next", "next render", 0, path=self.lock, running=lambda: self.running,
                     say=lambda *_: None):
            self.other_has_seat = True
            self.installed = True
            self.events.append("OTHER took the seat and installed pak90")

    def sleep(self, s):
        self.now += s
        self.poll_other()

    def time(self):
        return self.now

    def run(self, cmd, capture_output=True, text=True, timeout=None):
        exe = os.path.basename(cmd[0]).lower()
        if exe in ("magician.exe", "magician") and cmd[1] == "install" and cmd[2] == "--status":
            out = "build 6864: addons search path present\n  pak10_dir.vpk  crc 1  for maid_lash  installed\n"
            if self.installed:
                out += "  pak90_dir.vpk  crc 2  for cinema  installed\n"
            return types.SimpleNamespace(returncode=0, stdout=out, stderr="")
        if exe in ("magician.exe", "magician") and cmd[1] == "uninstall":
            if self.uninstall_fails > 0:
                self.uninstall_fails -= 1
                self.events.append("uninstall failed (files busy)")
                return types.SimpleNamespace(returncode=1, stdout="", stderr="in use")
            self.installed = False
            self.events.append("SELF uninstalled pak90")
            return types.SimpleNamespace(returncode=0, stdout="uninstalled pak90_dir.vpk", stderr="")
        if any(str(c).endswith("stop_game.py") for c in cmd):   # stop_game.py --keep-lock: the quit hangs, then the game exits
            start = self.now
            while self.now < start + self.quit_hangs_s:
                if timeout is not None and self.now - start >= timeout:
                    raise subprocess.TimeoutExpired(cmd, timeout)
                self.sleep(5)
            self.running = False
            self.events.append("game exited")
            self.sleep(10)                 # stop_game waits for Windows to let go of the addon paks
            return types.SimpleNamespace(returncode=0, stdout="closed the game", stderr="")
        raise AssertionError(f"unexpected command {cmd}")

    def terminate(self, pid):
        self.running = False
        self.events.append("game killed")
        return True


class HandBack(unittest.TestCase):
    def setUp(self):
        self.saved = {}

    def patch(self, obj, name, value):
        self.saved.setdefault((obj, name), getattr(obj, name))
        setattr(obj, name, value)

    def tearDown(self):
        for (obj, name), v in self.saved.items():
            setattr(obj, name, v)

    def world(self, **kw):
        w = FakeWorld(**kw)
        self.patch(S.subprocess, "run", w.run)
        self.patch(S.gameos, "terminate", w.terminate)
        self.patch(S.gameos, "game_pids", lambda: [1234] if w.running else [])   # the fake game, on any system
        self.patch(S.time, "sleep", w.sleep)
        self.patch(S.time, "time", w.time)
        self.patch(G.time, "time", w.time)
        self.patch(G, "LOCK", w.lock)
        self.patch(G, "game_running", lambda: w.running)
        self.patch(S, "game_running", lambda: w.running)
        real_exists = os.path.exists
        self.patch(S.os.path, "exists", lambda p: w.installed if str(p).endswith("pak90_dir.vpk") else real_exists(p))
        # the heartbeat's thread would race the fake clock: beat on every fake sleep instead (same effect, in order)
        real_sleep = w.sleep
        beats = []

        def sleep_and_beat(s):
            for h in beats:
                if not h._stop.is_set() and h._thread is not None:
                    h.beat()
            real_sleep(s)
        w.sleep = sleep_and_beat
        self.patch(S.time, "sleep", sleep_and_beat)

        class Heart(S._Heartbeat):
            def start(self):
                if self._thread is not None:
                    return
                self.beat()
                self._thread = True
                beats.append(self)

            def stop(self):
                self._stop.set()
        self.patch(S, "_Heartbeat", Heart)
        # the session's own game, bound to its seat at launch: alive while the fake game runs
        self.patch(G, "process_alive", lambda pid, started=None: pid == 1234 and w.running)
        assert G.acquire(S.HOLDER, "cinema session", 0, path=w.lock, running=lambda: True)
        assert G.bind(S.HOLDER, 1234, path=w.lock, started=lambda pid: 1.0)
        return w

    def test_the_hard_stop_kills_only_this_sessions_own_game(self):
        w = self.world()
        killed = []
        real = w.terminate
        self.patch(S.gameos, "terminate", lambda pid: (killed.append(pid), real(pid))[1])
        self.assertTrue(S.kill_game())
        self.assertEqual(killed[-1], 1234, "the bound pid, never every deadlock.exe")
        # another holder's seat: nothing is killed
        w.running = True
        G.release(S.HOLDER, path=w.lock, leave_running=True)
        G.acquire("someone-else", "theirs", 0, path=w.lock, running=lambda: True)
        G.bind("someone-else", 1234, path=w.lock, started=lambda pid: 1.0)
        n = len(killed)
        self.assertFalse(S.kill_game())
        self.assertEqual(len(killed), n)
        self.assertTrue(w.running)

    def session(self):
        s = S.Session.__new__(S.Session)
        s.con, s.installed, s.held, s.fps_max, s.say = None, True, True, "180", (lambda *_: None)
        return s

    def test_a_hung_quit_never_frees_the_seat_before_the_uninstall(self):
        w = self.world(quit_hangs_s=330)          # the quit hangs past the old fixed 300 s hold
        s = self.session()
        s._close()
        self.assertFalse(s.held)
        self.assertFalse(w.installed and not w.other_has_seat, w.events)
        i_uninstall = w.events.index("SELF uninstalled pak90")
        others = [i for i, e in enumerate(w.events) if e.startswith("OTHER")]
        self.assertTrue(all(i > i_uninstall for i in others), w.events)
        self.assertFalse(w.installed and w.events[-1] == "SELF uninstalled pak90" and not w.other_has_seat)

    def test_the_old_fixed_hold_lost_the_race(self):
        # the bug, reproduced on the same fake world: a 300 s hold and no heartbeat
        w = self.world(quit_hangs_s=400)
        G.acquire(S.HOLDER, "cinema hand-back", 0, hold=300, path=w.lock, running=lambda: w.running)
        w.run([sys.executable, "-I", "stop_game.py"])    # the game exits after 400 s; the waiting pipeline polls meanwhile
        w.sleep(1)
        self.assertTrue(w.other_has_seat, "the old hold should have gone stale (the bug)")

    def test_a_stop_that_never_returns_is_cut_off_and_the_game_killed(self):
        w = self.world(quit_hangs_s=10_000)
        s = self.session()
        s._close()
        self.assertIn("game killed", w.events)
        self.assertFalse(w.installed or w.other_has_seat, w.events)
        self.assertFalse(s.held)
        self.assertLess(w.events.index("game killed"), w.events.index("SELF uninstalled pak90"))

    def test_a_failed_uninstall_is_retried_and_verified(self):
        w = self.world(uninstall_fails=1)
        s = self.session()
        s._close()
        self.assertFalse(w.installed, w.events)
        self.assertFalse(s.held)
        self.assertFalse(w.other_has_seat and w.events.index("OTHER took the seat and installed pak90")
                         < w.events.index("SELF uninstalled pak90"))

    def test_an_uninstall_that_never_works_keeps_the_seat(self):
        w = self.world(uninstall_fails=99)
        s = self.session()
        s._close()
        self.assertTrue(w.installed)
        self.assertTrue(s.held, "the seat must not be released while pak90 is installed")
        self.assertFalse(w.other_has_seat, w.events)
        w.sleep(3600)                              # an hour later the lock still holds (long hold)
        self.assertFalse(w.other_has_seat, w.events)

    def test_status_reads_pak90_only_from_its_own_line(self):
        w = self.world()
        w.installed = False
        self.assertEqual(S.pak_state(), (False, False))
        w.installed = True
        self.assertEqual(S.pak_state(), (True, True))


class Paths(unittest.TestCase):
    """What the acting build and the pak reader write and open."""

    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)

    def file(self, name, text=""):
        p = os.path.join(self.d, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(text)
        return p

    def test_an_acting_target_stays_in_the_pak(self):
        for to in ("../x.vclip_c", "/x", "C:/x", "a\\\\..\\\\..\\\\x"):
            with self.assertRaises(A.ActingError, msg=to) as e:
                A.load(self.file("a.toml", f'[[file]]\nfrom = "x"\nto = "{to}"\n'))
            self.assertIn("to:", str(e.exception))

    def test_an_entry_of_the_base_pak_that_leads_out_is_never_written(self):
        pak = self.file("work/pak90_dir.vpk")
        base = types.SimpleNamespace(names=lambda: ["../../escaped"], read=lambda n: b"x")
        with patch.object(A, "WORK", os.path.join(self.d, "work")), patch.object(A.vpkx, "Vpk", lambda p: base):
            with self.assertRaises(A.ActingError):
                A.build([], pak=pak)
        self.assertFalse(os.path.exists(os.path.join(self.d, "escaped")))

    def test_a_slot_is_two_ascii_digits(self):
        for name in ("pak\u00b2\u00b2_dir.vpk", "pak00_dir.vpk"):
            with self.assertRaises(A.ActingError, msg=name):
                A.install_as(self.file("a.toml", f'[pak]\ninstall_as = "{name}"\n'))
            pak = self.file("pak90_dir.vpk")
            self.file("pak90_dir.vpk.install_as", name)
            with patch.object(S, "PAK", pak), self.assertRaises(S.SessionError, msg=name):
                S.install_name()
        with patch.object(A, "ADDONS", self.d):
            self.file("pak\u00b2\u00b2_dir.vpk")
            self.assertEqual(A.installed_paks(0, 100), ["pak90_dir.vpk"])

    def test_a_numbered_archive_is_found_by_the_paks_own_ending(self):
        folder = os.path.join(self.d, "backup_dir.vpk_files")
        self.file("backup_dir.vpk_files/pak01_000.vpk", "body")
        pak = A.vpkx.Vpk.__new__(A.vpkx.Vpk)
        pak.path, pak.entries = os.path.join(folder, "pak01_dir.vpk"), {"a.txt": (0, 0, 0, 4, b"")}
        self.assertEqual(pak.read("a.txt"), b"body")
        pak.path = os.path.join(folder, "pak01.vpk")
        with self.assertRaises(A.vpkx.VpkError):
            pak.read("a.txt")


class BareNames(unittest.TestCase):
    def test_a_pak_named_without_a_folder_is_built_where_you_are(self):
        import cinema
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(d)
        done = subprocess.CompletedProcess([], 0)
        with patch.object(cinema, "link_addon"), patch.object(cinema.gamepaths, "csdk", return_value=d), \
                patch.object(cinema.subprocess, "run", return_value=done) as run:
            self.assertEqual(cinema.main(["build", "--out", "pak90_dir.vpk"]), 0)
        self.assertEqual(run.call_args.args[0][-1], "pak90_dir.vpk")

    def test_a_heading_measured_over_no_time_is_measured_over_a_tick(self):
        import track
        t = track.Track("Lash", "Lash", [[k, 5.0 * k, 0.0, 0.0, 0.0, 90.0, 0, True] for k in range(100)])
        self.assertEqual((t.heading(50, window=0), t.speed(50, window=0)), (t.heading(50, window=1), 320.0))
        self.assertEqual(t.heading(50, window=-8), 0.0, "a window the wrong way round must not turn the actor about")


if __name__ == "__main__":
    unittest.main()
