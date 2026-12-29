"""Tests for takes.py's plan reader and frozen-hero check (no game needed): python test_takes.py"""
import os
import unittest

import names as N
import takes as T

PLAN = """
# a live plan
home 1300 -1450 20 4 54
> sv_cheats 1
cam SIDE
take run 20 10 full : 0:+w 1.5:-w 1.6:space
wait 0.5
shot after
home
"""

STAGE = """
home 1300 -1450 20 4 54
beat dash 3 : 0:+w 0.5:shift 2.5:-w 2.6:m300,0,0.5
"""


class Plans(unittest.TestCase):
    def test_a_live_plan_reads_every_line(self):
        steps = T.parse_plan(PLAN, "live")
        self.assertEqual([s[0] for s in steps], ["home", "cmd", "cam", "take", "wait", "shot", "home"])
        take = steps[3][1]
        self.assertEqual((take["name"], take["frames"], take["fps"], take["full"]), ("run", 20, 10, True))
        self.assertEqual(take["events"], [(0.0, "+w"), (1.5, "-w"), (1.6, "space")])

    def test_a_stage_plan_has_beats_not_takes(self):
        steps = T.parse_plan(STAGE, "stage")
        self.assertEqual(steps[1][1]["secs"], 3.0)
        with self.assertRaises(ValueError):
            T.parse_plan(STAGE, "live")
        with self.assertRaises(ValueError):
            T.parse_plan(PLAN, "stage")

    def test_a_bad_line_is_refused_before_anything_is_typed(self):
        for bad in ("jump 3", "take x 10 : 0:+w", "beat x : 0:+w", "cam NOWHERE", "home 1 2", "take r 5 5 : 0+w",
                    "take r 5 5 : 0:+ww", "take r 5 5 : x:+w", "take r 0 5 : 0:+w", "take r 5 5 : 0:m9", "take r 5 5 : 0:m3,x",
                    "wait soon", "home 1 2 3 4 x"):
            with self.assertRaises(ValueError, msg=bad):
                T.parse_plan("home 1 2 3 4 5\n" + bad, "live" if not bad.startswith("beat") else "stage")

    def test_a_home_near_a_spot_is_that_spot_until_somebody_finds_a_better_one(self):
        self.assertEqual(T.parse_plan("home near 1 2 3 4 5\n", "stage"), [("home", ["1", "2", "3", "4", "5"])])
        for bad in ("home near", "home near 1 2 3"):
            with self.assertRaises(ValueError):
                T.parse_plan(bad, "stage")

    def test_home_and_cam_need_a_spot_first(self):
        with self.assertRaises(ValueError):
            T.parse_plan("home\n", "live")
        with self.assertRaises(ValueError):
            T.parse_plan("cam SIDE\n", "live")

    def test_events_sort_by_time_and_keep_their_order_at_one_time(self):
        self.assertEqual(T.parse_events("2:-w 0:+w 0:space"), [(0.0, "+w"), (0.0, "space"), (2.0, "-w")])


class Frozen(unittest.TestCase):
    def test_held_movement_spans_merge_across_keys_and_run_to_the_end(self):
        ev = T.parse_events("0:+w 1:+a 2:-w 3:-a 4:space 5:+s")
        self.assertEqual(T.held_spans(ev, 8.0), [(0.0, 3.0), (5.0, 8.0)])
        self.assertEqual(T.held_spans(T.parse_events("0:+e 1:-e 2:shift"), 5.0), [], "not movement")

    def test_two_moments_a_second_apart_inside_each_long_enough_span(self):
        self.assertEqual(T.probe_times([(0.0, 3.0), (5.0, 6.5), (7.0, 10.0)]), [(1.0, 2.0), (8.0, 9.0)])

    def test_the_same_picture_is_noticed_and_a_moving_one_is_not(self):
        still = bytes(range(256)) * 400
        moved = bytes((b + 40) % 256 for b in still)
        self.assertTrue(T.same_picture(still, bytes(still)))
        noisy = bytearray(still)
        noisy[::997] = bytes(len(noisy[::997]))        # a few changed pixels: a blinking cursor, a HUD digit
        self.assertTrue(T.same_picture(still, bytes(noisy)))
        self.assertFalse(T.same_picture(still, moved))
        self.assertFalse(T.same_picture(still, still[:-4]), "frames of different sizes are not compared")
        self.assertFalse(T.same_picture(None, still))


class Maps(unittest.TestCase):
    def test_a_map_nothing_asked_for_stops_a_plan(self):
        import os
        import shutil
        import tempfile
        from unittest.mock import patch
        import console as C
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        log, ran = os.path.join(d, "console.log"), []
        open(log, "w").close()

        class Con:
            watch = None

            def run(self, cmd):
                ran.append(cmd)
                with open(log, "a") as f:
                    f.write('Loading map "dl_hideout"\n')
        nothing = lambda *a: None
        with patch.object(C, "LOG", log), patch.object(C, "Console", lambda key: Con()), patch.object(C, "release_stuck", nothing), \
                patch.object(C, "focus_game", nothing), patch.object(C, "release_held", nothing):
            driver = T.Driver(d, None, C.MapWatch("new_player_basics"))
            with self.assertRaises(C.MapChanged):
                driver.run([("cmd", "+forward"), ("cmd", "-forward")], "live")
        self.assertEqual(ran, ["+forward"])


class Names(unittest.TestCase):
    def test_a_name_stays_under_its_folder_and_may_use_subfolders(self):
        for good in ("a1", "angles/up45", "look_void\\look_000", "./x", "v1..2"):
            self.assertEqual(N.inside("out", good), os.path.join("out", good))
        for bad in ("", "..", "../x", "a/../../x", "a\\..\\x", "/tmp/x", "\\x", "C:/x", "C:x", ".. /x", "a/.../x", "a\0b"):
            with self.assertRaises(ValueError, msg=repr(bad)):
                N.inside("out", bad)

    def test_a_pak_slot_is_two_ascii_digits(self):
        self.assertEqual(N.slot_number("pak07_dir.vpk"), 7)
        for bad in ("pak\u00b2\u00b2_dir.vpk", "pak\u0661\u0662_dir.vpk", "pak7_dir.vpk", "pak123_dir.vpk", "PAK10_dir.vpk", "x/pak10_dir.vpk"):
            self.assertIsNone(N.slot_number(bad), repr(bad))
        self.assertFalse(N.installable("pak00_dir.vpk"))

    def test_a_shot_or_a_take_that_would_leave_the_out_dir_is_refused_with_the_plan(self):
        for bad in ("shot ../x", "shot /tmp/x", "take ../x 5 5 : 0:+w", "take C:/x 5 5 : 0:+w"):
            with self.assertRaises(ValueError, msg=bad) as e:
                T.parse_plan(bad, "live")
            self.assertIn("line 1", str(e.exception))
        self.assertEqual(T.parse_plan("shot a/b", "live"), [("shot", "a/b")])

    def test_a_mouse_move_is_whole_steps(self):
        for bad in ("0:m+-10,5", "0:m10,++20", "0:m\u00b2,5"):
            with self.assertRaises(ValueError, msg=bad) as e:
                T.parse_events(bad)
            self.assertIn("mouse move", str(e.exception))
        self.assertEqual(T.parse_events("0:m+10,-20"), [(0.0, "m+10,-20")])

    def test_home_takes_finite_numbers_only(self):
        for bad in ("home nan 0 0 0 0", "home 0 inf 0 0 0", "home 0 0 -inf 0 0"):
            with self.assertRaises(ValueError, msg=bad):
                T.parse_plan(bad, "live")

    def test_a_number_too_long_to_count_with_is_said_with_its_line(self):
        with self.assertRaisesRegex(ValueError, "line 1.*can't be a number of pictures"):
            T.parse_plan("take t 1" + "0" * 400 + " 30 : 0:w", "live")


if __name__ == "__main__":
    unittest.main()
