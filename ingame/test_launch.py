"""launch.py: a game Steam starts late, after an update, is this launch's to close."""
import os
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import launch as L  # noqa: E402
import stop_game  # noqa: E402


class SteamUpdatesAfterTheLaunch(unittest.TestCase):
    def setUp(self):
        self.did = []
        clock = [1000.0]
        lock = mock.Mock()
        lock.holder_name.side_effect = lambda h: h or "anonymous"
        lock.acquire.return_value = True
        lock.bind.side_effect = lambda h, pid: self.did.append(("bind", h, pid)) or True
        lock.release.side_effect = lambda h, **k: self.did.append(("release", h)) or True
        self.lock = lock
        os_ = mock.Mock()
        os_.process_problem.return_value = os_.display_problem.return_value = None
        os_.steam_command.return_value = ["steam"]
        os_.APP_ID = "1"
        os_.spawn.side_effect = lambda a: self.did.append(("spawn",))
        os_.game_pids.side_effect = lambda: self.pids(clock[0])
        os_.process_started.side_effect = lambda pid: self.started
        self.started = 1200.0
        for p in (mock.patch.object(L, "gamelock", lock), mock.patch.object(L, "gameos", os_),
                  mock.patch.object(L.gamepaths, "steam_busy", side_effect=lambda: ["an update running"] if self.did else []),
                  mock.patch.object(L.gamepaths, "console_log", return_value=os.path.join(tempfile.gettempdir(), "no such log")),
                  mock.patch.object(stop_game, "main", side_effect=lambda a: self.did.append(("stop", *a)) or 0),
                  mock.patch.object(time, "time", side_effect=lambda: clock[0]),
                  mock.patch.object(time, "sleep", side_effect=lambda s: clock.__setitem__(0, clock[0] + s)),
                  mock.patch.object(L, "say"), mock.patch.dict(os.environ)):
            p.start()
            self.addCleanup(p.stop)

    def test_the_game_that_comes_up_when_the_update_is_in_is_bound_and_closed(self):
        self.pids = lambda now: [77] if now >= self.started else []
        self.assertEqual(L.main(["--holder", "skin"]), 5)
        self.assertEqual(self.did, [("spawn",), ("bind", "skin", 77), ("stop", "--holder", "skin", "--no-quit")])

    def test_the_seat_is_freed_when_no_game_ever_comes(self):
        self.pids = lambda now: []
        self.assertEqual(L.main(["--holder", "skin"]), 5)
        self.assertEqual(self.did, [("spawn",), ("release", "skin")])

    def test_a_waiting_update_is_refused_unless_it_was_asked_for(self):
        self.pids = lambda now: [77] if now >= self.started else []
        with mock.patch.object(L.gamepaths, "steam_busy", side_effect=lambda: [] if ("bind", "skin", 77) in self.did else ["update waiting"]):
            self.assertEqual(L.main(["--holder", "skin"]), 5)
            self.assertEqual(self.did, [("release", "skin")])
            self.did.clear()
            self.assertEqual(L.main(["--holder", "skin", "--update"]), 0)
            self.assertEqual(self.did, [("spawn",), ("bind", "skin", 77), ("stop", "--holder", "skin", "--no-quit")])

    def test_no_update_waiting_starts_nothing(self):
        self.assertEqual(L.main(["--holder", "skin", "--update"]), 0)
        self.assertEqual(self.did, [("release", "skin")])

    def test_a_game_from_before_the_launch_is_left_alone(self):
        self.started = 900.0
        self.pids = lambda now: [77] if now >= 1200 else []
        self.assertEqual(L.main(["--holder", "skin"]), 5)
        self.assertNotIn("stop", [d[0] for d in self.did])

    def test_remote_steam_session_auth_and_cloud_return_distinct_exit_codes(self):
        with tempfile.TemporaryDirectory() as d:
            logs_dir = os.path.join(d, "logs")
            os.makedirs(logs_dir)
            self.pids = lambda now: []
            disp = mock.Mock()
            disp.visible_windows.return_value = []
            with mock.patch.object(L.gamepaths, "steam_busy", return_value=[]), \
                 mock.patch.object(L.gamepaths, "steam_logs", return_value=logs_dir), \
                 mock.patch.object(L.gameos, "display", return_value=disp):
                with open(os.path.join(logs_dir, "connection_log.txt"), "w", encoding="utf-8") as f:
                    f.write("old line\n")
                # Simulate remote session conflict arriving after spawn
                def spawn_busy(_args):
                    self.did.append(("spawn",))
                    with open(os.path.join(logs_dir, "connection_log.txt"), "a", encoding="utf-8") as f:
                        f.write("PlayingBlocked: another computer is currently playing\n")
                L.gameos.spawn.side_effect = spawn_busy
                self.assertEqual(L.main(["--holder", "skin", "--timeout", "18"]), 26)

                # Non-Steam window title must NOT trigger a false auth blocker.
                disp.visible_windows.return_value = [("Sign in to Steam - Firefox", ["firefox"])]
                L.gameos.spawn.side_effect = lambda _a: self.did.append(("spawn",))
                self.assertEqual(L.main(["--holder", "skin", "--timeout", "6"]), 1)

                disp.visible_windows.return_value = [("Sign in to Steam", ["steamwebhelper"])]
                L.gameos.spawn.side_effect = lambda _a: self.did.append(("spawn",))
                self.assertEqual(L.main(["--holder", "skin", "--timeout", "18"]), 27)

                disp.visible_windows.return_value = [("Cloud Sync Conflict", ["steam"])]
                self.assertEqual(L.main(["--holder", "skin", "--timeout", "18"]), 28)

    def test_vulkan_renderer_flag_and_log_mark(self):
        with tempfile.TemporaryDirectory() as d:
            log = os.path.join(d, "console.log")
            with open(log, "wb") as f:
                f.write(b"previous launch GameInProgress\n")
            mark = L.log_mark(log)
            self.assertEqual(L.log_tail(log, mark=mark), "")
            with open(log, "ab") as f:
                f.write(b"new line\n")
            self.assertEqual(L.log_tail(log, mark=mark), "new line\n")
            # Truncated/replaced file resets mark to 0
            with open(log, "wb") as f:
                f.write(b"fresh\n")
            self.assertEqual(L.log_tail(log, mark=mark), "fresh\n")
            # Check MAGICIAN_RENDERER=vulkan adds -vulkan
            spawned = []
            L.gameos.spawn.side_effect = lambda a: spawned.append(a)
            self.pids = lambda now: []
            with mock.patch.dict(os.environ, {"MAGICIAN_RENDERER": "vulkan"}), \
                 mock.patch.object(L.gamepaths, "steam_busy", return_value=[]):
                L.main(["--holder", "skin", "--timeout", "3"])
            self.assertIn("-vulkan", spawned[0])

    def test_close_after_update_releases_promptly_once_steam_is_idle(self):
        self.pids = lambda now: []
        busy_calls = [0]

        def busy():
            busy_calls[0] += 1
            return ["an update running"] if busy_calls[0] <= 2 else []

        with mock.patch.object(L.gamepaths, "steam_busy", side_effect=busy):
            t_start = time.time()
            self.assertEqual(L.main(["--holder", "skin"]), 5)
            elapsed = time.time() - t_start
        self.assertLess(elapsed, 200.0)
        self.assertEqual(self.did[-1], ("release", "skin"))

    def test_shader_cache_precompile_pauses_launch_timeout(self):
        with tempfile.TemporaryDirectory() as d:
            logs_dir = os.path.join(d, "logs")
            os.makedirs(logs_dir)
            con = os.path.join(logs_dir, "console_log.txt")
            with open(con, "w", encoding="utf-8") as f:
                f.write("")
            calls = [0]

            def fake_shader(_dir, _marks):
                calls[0] += 1
                return calls[0] <= 3

            self.pids = lambda now: []
            with mock.patch.object(L.gamepaths, "steam_busy", return_value=[]), \
                 mock.patch.object(L.gamepaths, "steam_logs", return_value=logs_dir), \
                 mock.patch.object(L, "shader_cache_busy", side_effect=fake_shader), \
                 mock.patch.object(L, "steam_blocker", return_value=None):
                t0 = time.time()
                self.assertEqual(L.main(["--holder", "skin", "--timeout", "6"]), 1)
                self.assertGreaterEqual(time.time() - t0, 15.0)
            self.assertEqual(calls[0], 5)


if __name__ == "__main__":
    unittest.main()
