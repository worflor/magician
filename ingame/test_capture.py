"""capture.py's pure parts, without a window: the burst's frame times.

    python -I test_capture.py
"""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import capture  # noqa: E402
import clihelp  # noqa: E402


class FrameTimes(unittest.TestCase):
    def test_each_frame_has_its_offset_and_wall_clock(self):
        tsv = capture.frame_times([(0.0, b""), (0.125, b""), (0.2611, b"")], 1795700000.5)
        rows = [line.split("\t") for line in tsv.splitlines()]
        self.assertEqual(rows[0], ["file", "secs", "wall"])
        self.assertEqual(rows[1], ["f000.png", "0.0000", "1795700000.5000"])
        self.assertEqual(rows[3], ["f002.png", "0.2611", "1795700000.7611"])
        self.assertTrue(tsv.endswith("\n"))


def frame(w, h, seed):
    """A BGRA test picture that differs in every pixel and channel."""
    return bytes(((x * 7 + y * 13 + c * 29 + seed * 31) % 256) for y in range(h) for x in range(w) for c in range(4))


class Encoding(unittest.TestCase):
    def setUp(self):
        import tempfile
        self.dir = tempfile.mkdtemp()

    def tearDown(self):
        import shutil
        shutil.rmtree(self.dir, ignore_errors=True)

    def test_frames_written_later_match_frames_written_in_place(self):
        frames = [frame(32, 18, k) for k in range(3)]
        now, later = os.path.join(self.dir, "now"), os.path.join(self.dir, "later")
        os.makedirs(now)
        os.makedirs(later)
        capture.encode_frames(now, frames, 32, 18, 2)
        capture.encode_later(later, frames, 32, 18, 2)
        ok, problems = capture.wait_encoded(later, timeout=60)
        self.assertTrue(ok, problems)
        self.assertEqual(capture.pending(later), [])
        for i in range(3):
            with open(os.path.join(now, f"f{i:03d}.png"), "rb") as a, open(os.path.join(later, f"f{i:03d}.png"), "rb") as b:
                self.assertEqual(a.read(), b.read(), f"frame {i}")

    def test_an_encoder_that_died_is_reported_not_waited_for(self):
        marker = os.path.join(self.dir, capture.ENCODING + "x")
        with open(marker, "w") as f:
            f.write("999999")   # no such process
        ok, problems = capture.wait_encoded(self.dir, timeout=30)
        self.assertFalse(ok)
        self.assertIn("died", problems[0])

    def test_a_dead_encoders_pid_given_to_another_process_does_not_pass_for_it(self):
        marker = os.path.join(self.dir, capture.ENCODING + "x")
        with open(marker, "w") as f:
            f.write(f"{os.getpid()} 1000.000")   # alive, but started long after that encoder did
        ok, problems = capture.wait_encoded(self.dir, timeout=30)
        self.assertFalse(ok)
        self.assertIn("died", problems[0])

    def test_no_frames_skips_shots_and_keeps_a_bursts_time(self):
        os.environ["MAGICIAN_NO_FRAMES"] = "1"
        try:
            import time
            t = time.perf_counter()
            capture.burst(os.path.join(self.dir, "b"), 4, 10)
            took = time.perf_counter() - t
            capture.shot(os.path.join(self.dir, "s.png"))
        finally:
            del os.environ["MAGICIAN_NO_FRAMES"]
        self.assertGreaterEqual(took, 0.29)
        self.assertEqual(os.listdir(self.dir), [], "nothing written")


class Sheets(unittest.TestCase):
    def test_the_fast_path_samples_exactly_as_the_pixel_loop_does(self):
        rows = [bytes(((x * 5 + y * 3 + c) % 256) for x in range(48) for c in range(3)) for y in range(30)]
        fast = [bytearray(16 * 3 * 2) for _ in range(10)]
        capture.place(fast, 16, 0, 16, 10, 48, 30, rows)
        slow = [bytearray(16 * 3 * 2) for _ in range(10)]
        saved = capture.place
        # the pixel loop, forced: a cell size the frame is not a whole multiple of takes it, so compare against the
        # loop's own arithmetic written out here
        for yy in range(10):
            src = rows[int(yy * 3.0)]
            for xx in range(16):
                p = int(xx * 3.0) * 3
                slow[yy][(16 + xx) * 3:(16 + xx) * 3 + 3] = src[p:p + 3]
        self.assertIs(capture.place, saved)
        self.assertEqual(fast, slow)

    def test_a_sheet_of_odd_sized_frames_still_comes_out(self):
        import tempfile
        d = tempfile.mkdtemp()
        try:
            capture.write_png(os.path.join(d, "f000.png"), 50, 30, frame(50, 30, 1))
            capture.write_png(os.path.join(d, "f001.png"), 37, 23, frame(37, 23, 2))
            capture.sheet(d, os.path.join(d, "s_sheet.png"), 2, 1)
            w, h, _ = capture.read_png_rgb(os.path.join(d, "s_sheet.png"))
            self.assertEqual((w, h), (100, 30))
        finally:
            import shutil
            shutil.rmtree(d, ignore_errors=True)

    def test_frame_has_detail_rejects_solid_black_frames(self):
        import shutil
        import tempfile
        d = tempfile.mkdtemp()
        try:
            solid = os.path.join(d, "solid.png")
            varied = os.path.join(d, "varied.png")
            capture.write_png(solid, 16, 16, b"\x00\x00\x00\xff" * (16 * 16))
            capture.write_png(varied, 16, 16, frame(16, 16, 1))
            self.assertFalse(capture.frame_has_detail(solid))
            self.assertTrue(capture.frame_has_detail(varied))
        finally:
            shutil.rmtree(d, ignore_errors=True)


class CommandLines(unittest.TestCase):
    def test_a_sheet_scale_that_leaves_nothing_is_said_not_divided_by(self):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        capture.write_png(os.path.join(d, "f000.png"), 8, 4, frame(8, 4, 1))
        with self.assertRaisesRegex(SystemExit, "leaves nothing of a 8x4 frame"):
            capture.sheet(d, os.path.join(d, "out_sheet.png"), 1, 100)

    def test_an_option_is_read_or_refused_in_words(self):
        self.assertEqual(clihelp.number(["--n", "3"], "--n", 1, int, lowest=1), 3)
        self.assertEqual(clihelp.value([], "--out", "x"), "x")
        for args, said in ((["--n"], "needs a value"), (["--n", "--full"], "needs a value"),
                           (["--n", "x"], "wants a whole number"), (["--n", "0"], "is at least 1")):
            with self.assertRaisesRegex(SystemExit, said):
                clihelp.number(args, "--n", 1, int, lowest=1)
        with self.assertRaisesRegex(SystemExit, "wants a number"):
            clihelp.number(["--s", "nan"], "--s", 1.0, above=0)
        with self.assertRaisesRegex(SystemExit, "wants a whole number"):
            clihelp.number(["--n", "1" + "0" * 400], "--n", 0, int)
        self.assertEqual(clihelp.value(["cmd", "--", "--key", "grave"], "--key", "x"), "x", "what follows a -- is someone else's")

    def test_every_tool_names_an_option_given_nothing(self):
        for script, args in (("capture.py", ["sheet", "d", "o.png", "--cols"]), ("capture.py", ["sheet", "d", "o.png", "--cols", "0"]),
                             ("logdiff.py", ["--mod"]), ("orbit.py", ["--steps"]), ("orbit.py", ["--target", "1", "2"]),
                             ("turntable.py", ["--me", "1"])):
            r = subprocess.run([sys.executable, "-I", os.path.join(HERE, script), *args], capture_output=True, text=True,
                               timeout=60)
            self.assertNotEqual(r.returncode, 0, args)
            self.assertNotIn("Traceback", r.stderr, args)


if __name__ == "__main__":
    unittest.main()
