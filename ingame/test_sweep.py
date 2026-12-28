"""sweep.py: which sessions lose their raw frames, and what stays."""
import os
import shutil
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capture  # noqa: E402
import gamelock  # noqa: E402
import mod_session as S  # noqa: E402
import sweep  # noqa: E402


def frame(path):
    capture.write_png_rgb(path, 8, 4, [bytes(24)] * 4)


class Sweep(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.work = os.path.join(self.d, "work")
        env = {"MAGICIAN_REFERENCE": self.d, "MAGICIAN_GAME_LOCK": os.path.join(self.work, "game.lock"),
               "MAGICIAN_KEEP_DAYS": ""}
        p = mock.patch.dict(os.environ, env)
        p.start()
        self.addCleanup(p.stop)
        self.addCleanup(shutil.rmtree, self.d, True)
        self.said = []

    def session(self, *at, days=10, restored=True, **more):
        out = os.path.normpath(os.path.join(self.work, *at))   # Linux won't walk through a missing work/..
        for i in range(3):
            frame(os.path.join(out, "angles", "walk", f"f{i:03d}.png"))
            frame(os.path.join(out, "angles", f"turn_{i * 90:03d}.png"))
        frame(os.path.join(out, "angles", "look.png"))
        frame(os.path.join(out, "angles", "walk_sheet.png"))
        frame(os.path.join(out, "angles", "turn_sheet.png"))
        for p in (("angles", "walk", "frames.tsv"), ("restore", "pak09_dir.vpk"), ("film", "a.mkv"), ("film", "a_sheet.png")):
            os.makedirs(os.path.join(out, p[0]), exist_ok=True)
            with open(os.path.join(out, *p), "w") as f:
                f.write("x")
        S.save({"out": out, "slug": "example", "holder": "h", "runs": [], "restore_verified": restored, **more})
        then = time.time() - days * 86400
        os.utime(S.state_path(out), (then, then))
        return out

    def left(self, out):
        return sorted(os.path.relpath(os.path.join(d, f), out).replace("\\", "/") for d, _, fs in os.walk(out) for f in fs)

    def sweep(self, *a, **k):
        return sweep.sweep(*a, say=self.said.append, **k)

    STAYS = ["angles/look.png", "angles/turn_sheet.png", "angles/walk/frames.tsv", "angles/walk_sheet.png",
             "film/a_sheet.png", "session.json"]

    def test_an_old_sessions_raw_frames_go_and_what_was_read_stays(self):
        out = self.session("passes", "example", "1")
        S.note_folder(out, False)
        self.assertGreater(self.sweep(), 0)
        self.assertEqual(self.left(out), self.STAYS)
        self.assertIn("1 session(s)", self.said[-1])

    def test_a_pass_from_before_the_list_goes_only_when_its_folder_is_named(self):
        out = self.session("passes", "example", "1")
        self.assertEqual(self.sweep(), 0)
        self.assertIn("film/a.mkv", self.left(out))
        self.assertGreater(self.sweep([self.work]), 0)
        self.assertEqual(self.left(out), self.STAYS)

    def test_a_session_whose_frames_its_mod_uses_is_kept(self):
        mod = os.path.join(self.d, "mod", "package")
        os.makedirs(mod)
        with open(os.path.join(mod, "bundle.json"), "w") as f:
            f.write('{"previews": ["../passes/example/6880-1/angles/walk/f001.png"]}')
        with open(os.path.join(mod, "notes.md"), "w") as f:
            f.write("passes/example/6880-2/index.md was looked at")
        used, noted = (self.session("passes", "example", n, mod_dir=os.path.dirname(mod)) for n in ("6880-1", "6880-2"))
        self.sweep([self.work])
        self.assertIn("angles/walk/f001.png", self.left(used))
        self.assertEqual(self.left(noted), self.STAYS)

    def test_a_session_run_anywhere_in_the_work_folder_is_remembered_and_forgotten_once_gone(self):
        out = self.session("some-skin", "try")
        gone = os.path.join(self.work, "gone")
        S.note_folder(out, False)
        S.note_folder(out, False)
        S.note_folder(gone, False)
        self.assertEqual(sweep.remembered(), [out, gone])
        self.sweep()
        self.assertEqual(self.left(out), self.STAYS)
        self.assertEqual(sweep.remembered(), [out])

    def test_new_kept_and_running_sessions_keep_everything(self):
        new = self.session("passes", "example", "new", days=1)
        keep = self.session("passes", "example", "keep")
        S.note_folder(keep, True)
        up = self.session("passes", "example", "up", up=True)
        S.note_folder(new, False)
        S.note_folder(up, False)
        with mock.patch.object(gamelock, "read", return_value={"holder": "h"}):
            self.assertEqual(self.sweep(), 0)
        for out in (new, keep, up):
            self.assertIn("angles/walk/f000.png", self.left(out))
        self.sweep()                                         # its seat is nobody's any more: a session that died
        self.assertNotIn("angles/walk/f000.png", self.left(up))

    def test_a_folder_chosen_elsewhere_or_below_a_dot_folder_is_only_cleared_when_named(self):
        with mock.patch.object(tempfile, "gettempdir", return_value=os.path.join(self.d, "tmp")):
            outs = [self.session("..", "videos", "ep"), self.session(".private", "ep")]
            for o in outs:
                S.note_folder(o, False)
            self.assertEqual(self.sweep(), 0)
            for o in outs:
                self.assertIn("film/a.mkv", self.left(o))
            self.assertGreater(self.sweep([outs[0]]), 0)
            self.assertEqual(self.left(outs[0]), self.STAYS)

    def test_frames_without_a_sheet_get_one_first_and_stay_when_it_cannot_be_cut(self):
        out = self.session("passes", "example", "1")
        os.remove(os.path.join(out, "angles", "walk_sheet.png"))
        os.remove(os.path.join(out, "film", "a_sheet.png"))   # a.mkv is no film: ffmpeg cannot cut it
        self.sweep([out])
        left = self.left(out)
        self.assertIn("angles/walk_sheet.png", left)
        self.assertNotIn("angles/walk/f000.png", left)
        self.assertIn("film/a.mkv", left)
        self.assertTrue(any("a_sheet.png" in s for s in self.said))

    def test_kept_paks_stay_until_the_hand_back_was_checked(self):
        out = self.session("passes", "example", "1", restored=False)
        self.sweep([out])
        self.assertIn("restore/pak09_dir.vpk", self.left(out))

    def test_a_groups_member_is_a_session_of_its_own(self):
        out = self.session("passes", "group")
        inner = self.session("passes", "group", "other-skin")
        S.note_folder(inner, True)
        self.sweep([out])
        self.assertNotIn("angles/walk/f000.png", self.left(out))
        self.assertIn("angles/walk/f000.png", self.left(inner))

    def test_a_dry_run_and_never_remove_nothing(self):
        out = self.session("passes", "example", "1")
        S.note_folder(out, False)
        before = self.left(out)
        self.assertGreater(self.sweep(dry=True), 0)
        self.assertEqual(self.sweep(days="never"), 0)
        self.assertEqual(self.left(out), before)
        self.assertEqual(S.main(["sweep", "--days", "soon"]), 2)
        self.assertEqual(S.main(["sweep", os.path.join(self.d, "nowhere")]), 2)


class BareLock(unittest.TestCase):
    def test_the_list_of_sessions_beside_a_lock_with_no_folder(self):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(d)
        with mock.patch.dict(os.environ, {"MAGICIAN_GAME_LOCK": "game.lock"}):
            sweep.remember("run")
            self.assertEqual(sweep.remembered(), [os.path.abspath("run")])


if __name__ == "__main__":
    unittest.main()
