"""Tests for replay.py's shot list and demo-end check, offline: python test_replay.py"""
import contextlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import replay as R

HERE = os.path.dirname(os.path.abspath(__file__))

MARKS = "1000.000\thome\t0.00\n1010.500\tdash\t3.00\n1020.000\tdash\t4.00\n"
SHOTS = """
# a comment
side   beat=dash at=0.5 dist=120 bear=h+90 half
fixed  tick=640 dur=2 pos=1,2,3 ang=10,90
"""


class Shots(unittest.TestCase):
    def test_marks_keep_the_last_beat_of_a_name(self):
        self.assertEqual(R.read_marks(MARKS)["dash"], (1020.0, 4.0))

    def test_a_beat_shot_starts_at_its_wall_time_from_tick_zero(self):
        beats = R.read_marks(MARKS)
        (name, k, flags), (name2, k2, _) = R.read_shots(SHOTS)
        self.assertEqual((name, flags), ("side", {"half"}))
        t0, tick, dur = R.shot_ticks(k, beats, 1000.0)
        self.assertEqual((t0, tick, dur), (1280, 1312, 4.0))
        self.assertEqual(R.shot_ticks(k2, beats, 0), (640, 640, 2.0))
        with self.assertRaises(KeyError):
            R.shot_ticks({"beat": "nope"}, beats, 0)

    def test_tick_zero_is_read_off_the_take_and_a_foreign_take_is_refused(self):
        beats = R.read_marks(MARKS)
        self.assertEqual(R.take_start(1030.0, 40 * 64, beats), 990.0)
        with self.assertRaises(ValueError):
            R.take_start(9000.0, 40 * 64, beats)       # copied later, or the marks of another take

    def test_a_camera_given_outright_needs_no_track(self):
        _, k, _ = R.read_shots(SHOTS)[1]
        self.assertEqual(R.camera(k, None, 0, 0, "Haze#0"), (1.0, 2.0, 3.0, 10.0, 90.0))

    def test_the_end_of_a_demo_is_read_from_the_log(self):
        # lines as build 6865 prints them
        self.assertTrue(R.demo_ended("11/24 07:33:55 [Demo] Demo playback finished ( 495.9 seconds, 83343 render frames, 168.06 fps).\n"))
        self.assertTrue(R.demo_ended("11/24 05:46:19 [Demo] Error - Not currently playing back a demo.\n"))
        self.assertFalse(R.demo_ended("11/24 07:25:33 [HostStateManager] Host activate: Playing Demo (replays/x.dem)\n"
                                      "[Demo] CDemoPlayer::SetIgnorePacketsForResourceLoading(false)\n"))
        # a take loaded over another (or over itself) ends that one: only what follows the last load counts
        ended, up = "[Demo] Demo playback finished ( 9.0 seconds, 90 render frames, 10.00 fps).\n", "[HostStateManager] Host activate: Playing Demo (replays/x.dem)\n"
        self.assertFalse(R.demo_ended(up + ended + up))
        self.assertTrue(R.demo_ended(up + ended + up + ended))


class Recording(unittest.TestCase):
    """film_shots with the game and the recorder faked."""

    def test_a_list_is_sized_before_it_is_filmed(self):
        plan = R.read_shots("a tick=640 dur=2 pos=1,2,3 ang=0,0\nb tick=640 dur=2 scale=1 pos=1,2,3 ang=0,0\nlate tick=9999 dur=60 pos=1,2,3 ang=0,0\n")
        self.assertEqual(R.film_seconds(2, 0.5), 8.5)
        self.assertAlmostEqual(R.film_bytes(plan, {}, 0, 5000, 30, 1920, 1080), (8.5 + 5.0) * 30 * 1920 * 1080 * R.ROOM)

    def test_a_shot_the_recorder_failed_on_is_no_film(self):
        """2026-12-29: the drive filled up, a film was cut short after a second, and the run said it was filmed."""
        plan = R.read_shots("a tick=640 dur=2 pos=1,2,3 ang=0,0\nb tick=640 dur=2 pos=1,2,3 ang=0,0\n")
        for fails, rc, last in (((), 0, "FILM_DONE out"), (("b",), 1, "FILM_FAILED b in out")):
            def run(cmd, **_):
                bad = os.path.basename(cmd[3])[:-4] in fails
                return SimpleNamespace(returncode=int(bad), stdout="RECORD x\n", stderr="frame= 9\rError writing trailer: No space left on device\nConversion failed!\n" if bad else "")
            said = io.StringIO()
            con, C = SimpleNamespace(run=lambda c: None), SimpleNamespace(log_size=lambda: 0, wait_log=lambda *a: True)
            with patch.object(subprocess, "run", run), patch("time.sleep"), contextlib.redirect_stdout(said):
                self.assertEqual(R.film_shots(plan, {}, 0, SimpleNamespace(total_ticks=5000), "Haze", "out", "30", con, C, lambda: False), rc)
            self.assertEqual(said.getvalue().splitlines()[-1], last)
            self.assertEqual("No space left" in said.getvalue(), bool(fails))


class ShotNames(unittest.TestCase):
    def test_a_shot_is_a_film_inside_the_out_folder(self):
        for bad in ("../x beat=dash", "/tmp/x tick=1", "C:/x tick=1"):
            with self.assertRaises(ValueError, msg=bad) as e:
                R.read_shots(bad)
            self.assertIn("inside the output folder", str(e.exception))
        self.assertEqual(R.read_shots("maid/face tick=1")[0][0], "maid/face")

    def test_a_shot_files_name_stays_in_the_addon(self):
        import shoot
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        p = os.path.join(d, "s.json")
        for name in ("../x", ""):
            with open(p, "w", encoding="utf-8") as f:
                json.dump({"name": name}, f)
            with self.assertRaises(ValueError, msg=name):
                shoot.read_shot(p)
        with open(p, "w", encoding="utf-8") as f:
            json.dump({"name": "lash_orbit"}, f)
        self.assertEqual(shoot.read_shot(p)["name"], "lash_orbit")


class Frames(unittest.TestCase):
    def test_a_crop_is_given_corner_first_and_ffmpeg_wants_size_first(self):
        import frames as F
        self.assertEqual(F.crop_filter("100:50:640:360"), "crop=640:360:100:50,")
        self.assertEqual(F.crop_filter(None), "")
        self.assertEqual(F.sheet_filter(0, 6, 12, 4, 640), "fps=2.00000,scale=640:-1,tile=4x3")


class CommandLines(unittest.TestCase):
    """A command line that is wrong is answered in words, before anything is touched."""

    def refused(self, script, *args):
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, script), *args], capture_output=True, text=True,
                           timeout=60)
        self.assertNotEqual(r.returncode, 0)
        self.assertNotIn("Traceback", r.stderr)
        return r.stderr

    def test_a_number_that_is_divided_by_is_above_nought(self):
        self.assertIn("--seconds is more than 0", self.refused("record.py", "x.mkv", "--seconds", "0"))
        self.assertIn("--fps is at least 1", self.refused("shoot.py", "encode", "nowhere", "--fps", "0"))
        self.assertIn("--cols is at least 1", self.refused("frames.py", "sheet", "x.mkv", "x.png", "--cols", "0"))
        for line in ("a scale=0", "a fps=0", "a scale=fast"):
            with self.assertRaisesRegex(ValueError, "above 0"):
                R.read_shots(line)

    def test_an_option_without_its_word_is_named(self):
        self.assertIn("--looks needs a value", self.refused("grade.py", "stills", "x.mkv", "f.png", "--looks"))
        self.assertIn("--crop needs a value", self.refused("frames.py", "sheet", "x.mkv", "x.png", "--crop"))

    def test_an_encode_with_no_frames_says_so(self):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        self.assertIn("no frames to encode", self.refused("shoot.py", "encode", d))
        os.makedirs(os.path.join(d, "frames"))
        self.assertIn("no frames to encode", self.refused("shoot.py", "encode", d))


if __name__ == "__main__":
    unittest.main()
