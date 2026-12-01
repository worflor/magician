"""Regression cases from a retail Proton rehearsal."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import console
import gamepaths
import launch


class Console(unittest.TestCase):
    def test_only_this_launch_can_signal_a_loaded_map(self):
        marker = b"ChangeGameState: GameInProgress"
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / "console.log"
            self.assertIsNone(launch.log_mark(log))
            log.write_bytes(marker)
            mark = launch.log_mark(log)
            with log.open("ab") as f:
                f.write(b"\nnew session")
            self.assertEqual(launch.log_tail(log, mark=mark), "\nnew session")
            log.write_bytes(b"rewritten header\n" + marker)
            self.assertIn(marker.decode(), launch.log_tail(log, mark=mark))
            mark = launch.log_mark(log)
            replacement = log.with_suffix(".new")
            replacement.write_bytes(b"fresh")
            replacement.replace(log)
            self.assertEqual(launch.log_tail(log, mark=mark), "fresh")

    def test_panel_with_an_unreadable_body_still_has_a_title_and_frame(self):
        w, h = 1920, 1048
        px = bytearray(w * h * 4)
        def pixel(x, y, colour):
            pos = (w * y + x) * 4
            px[pos:pos + 3] = bytes([colour]) * 3

        for y in range(19, 700):
            pixel(19, y, 54)
        self.assertFalse(console.panel_visible(px, w, h))
        for x in range(20, 988):
            pixel(x, int(28 * h / 1080), 52)
        self.assertTrue(console.panel_visible(px, w, h))
        for y in range(19, 700):
            pixel(19, y, 0)
        self.assertFalse(console.panel_visible(px, w, h))

    def test_console_uses_the_matching_library_and_steam_account(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            steam, lib = root / "Steam", root / "library"
            game = lib / "steamapps/common/Deadlock/game"
            game.mkdir(parents=True)
            (steam / "steamapps").mkdir(parents=True)
            (steam / "steamapps/libraryfolders.vdf").write_text(f'"path" "{lib}"')
            (lib / "steamapps/appmanifest_1422450.acf").write_text('"LastOwner" "76561197960265729"')
            def keys(account, value):
                p = steam / "userdata" / str(account) / "1422450/local/cfg/user_keys_0_slot0.vcfg"
                p.parent.mkdir(parents=True)
                p.write_text(f'"{value}" "toggleconsole"')
                return p
            keys(2, "F8")
            chosen = keys(1, "F7")
            with patch.object(gamepaths, "_steam_roots", return_value=[steam]), \
                    patch.object(gamepaths, "try_game", return_value=str(game)), \
                    patch.dict(os.environ, {"MAGICIAN_CONSOLE_KEY": ""}):
                self.assertEqual(console.console_key(), "f7")
                with patch.dict(os.environ, {"MAGICIAN_CONSOLE_KEY": "F6"}):
                    self.assertEqual(console.console_key(), "f6")
                chosen.unlink()
                self.assertEqual(console.console_key(), "grave")


if __name__ == "__main__":
    unittest.main()
