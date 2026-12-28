"""The harness's small scripts given a command line or a picture they cannot use: offline, no game.

  python test_harness_cli.py
"""
import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


def has(*modules):
    return all(importlib.util.find_spec(m) for m in modules)


class Scripts(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)

    def refused(self, script, *args):
        r = subprocess.run([sys.executable, os.path.join(HERE, script), *args], capture_output=True, text=True,
                           timeout=60, cwd=self.d)
        self.assertNotEqual(r.returncode, 0)
        self.assertNotIn("Traceback", r.stderr)
        return r.stderr

    def picture(self, name, box=None):
        from PIL import Image, ImageDraw
        im = Image.new("RGB", (40, 40), (10, 10, 10))
        if box:
            ImageDraw.Draw(im).rectangle(box, fill=(200, 200, 200))
        im.save(os.path.join(self.d, name))
        return name

    @unittest.skipUnless(has("PIL"), "needs Pillow")
    def test_a_contact_sheet_wants_a_frame_and_a_column(self):
        self.assertIn("at least one frame", self.refused("contact_sheet.py", "out.png"))
        self.assertIn("--cols is at least 1", self.refused("contact_sheet.py", "out.png", self.picture("a.png"), "--cols", "0"))

    @unittest.skipUnless(has("PIL", "numpy"), "needs Pillow and numpy")
    def test_a_squint_at_no_figure_says_so(self):
        self.assertIn("no figure", self.refused("squint_test.py", self.picture("flat.png"), "out.png"))
        line = self.picture("line.png", [5, 20, 30, 20])
        self.assertIn("one pixel thin", self.refused("squint_test.py", line, "out.png"))

    @unittest.skipUnless(has("PIL", "numpy", "cv2"), "needs Pillow, numpy and OpenCV")
    def test_an_ability_alone_on_the_bar_has_no_neighbour(self):
        sys.path.insert(0, HERE)
        import numpy as np
        import hud_native_scale as h
        icon = np.eye(48, dtype=np.float32)
        self.assertEqual(h.nearest([icon], 0), 0.0)
        self.assertAlmostEqual(h.nearest([icon, icon], 0), 1.0, places=4)


if __name__ == "__main__":
    unittest.main()
