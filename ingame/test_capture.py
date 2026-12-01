"""capture.py's pure parts, without a window: the burst's frame times.

    python -I test_capture.py
"""
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import capture  # noqa: E402
from prove_harness import frame_has_detail  # noqa: E402


class FrameTimes(unittest.TestCase):
    def test_a_solid_game_window_is_not_a_rendered_scene(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "frame.png")
            capture.write_png(path, 2, 2, b"\0" * 16)
            self.assertFalse(frame_has_detail(path))
            capture.write_png(path, 2, 2, b"\xff" * 4 + b"\0" * 12)
            self.assertTrue(frame_has_detail(path))

    def test_each_frame_has_its_offset_and_wall_clock(self):
        tsv = capture.frame_times([(0.0, b""), (0.125, b""), (0.2611, b"")], 1795700000.5)
        rows = [line.split("\t") for line in tsv.splitlines()]
        self.assertEqual(rows[0], ["file", "secs", "wall"])
        self.assertEqual(rows[1], ["f000.png", "0.0000", "1795700000.5000"])
        self.assertEqual(rows[3], ["f002.png", "0.2611", "1795700000.7611"])
        self.assertTrue(tsv.endswith("\n"))


if __name__ == "__main__":
    unittest.main()
