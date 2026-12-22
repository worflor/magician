"""gamepaths.py: what Steam's own record of the game says before a launch.   python -m unittest test_gamepaths"""
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gamepaths as G  # noqa: E402


class SteamBusy(unittest.TestCase):
    def flags(self, text):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "appmanifest_1422450.acf")
            with open(p, "w", encoding="utf-8") as f:
                f.write(text)
            return G.steam_busy(p)

    def test_a_ready_game_has_nothing_to_wait_for(self):
        self.assertEqual(self.flags('"AppState"\n{\n\t"StateFlags"\t\t"4"\n}\n'), [])

    def test_a_flagged_game_says_why(self):
        self.assertEqual(self.flags('\t"StateFlags"\t\t"132"\n'), ["files corrupt"])
        self.assertEqual(self.flags('\t"StateFlags"\t\t"1030"\n'), ["an update waiting", "an update started"])

    def test_a_missing_or_strange_record_never_blocks_a_launch(self):
        self.assertEqual(G.steam_busy(os.path.join(HERE, "no such file")), [])
        self.assertEqual(self.flags("not a manifest"), [])


if __name__ == "__main__":
    unittest.main()
