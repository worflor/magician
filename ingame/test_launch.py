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


if __name__ == "__main__":
    unittest.main()
