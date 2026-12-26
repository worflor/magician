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

    def test_steam_root_logs_keys_and_active_user(self):
        from unittest import mock
        with tempfile.TemporaryDirectory() as d:
            steam = os.path.join(d, "steam")
            game_dir = os.path.join(d, "lib", "steamapps", "common", "Deadlock", "game")
            cfg_dir = os.path.join(steam, "userdata", "1000", "1422450", "local", "cfg")
            os.makedirs(os.path.join(steam, "steamapps"))
            os.makedirs(os.path.join(steam, "logs"))
            os.makedirs(os.path.join(steam, "config"))
            os.makedirs(cfg_dir)
            os.makedirs(game_dir)
            with open(os.path.join(steam, "steamapps", "libraryfolders.vdf"), "w", encoding="utf-8") as f:
                lib = os.path.join(d, "lib").replace("\\", "\\\\")
                f.write(f'"libraryfolders"\n{{\n\t"1"\n\t{{\n\t\t"path"\t\t"{lib}"\n\t}}\n}}\n')
            with open(os.path.join(d, "lib", "steamapps", "appmanifest_1422450.acf"), "w", encoding="utf-8") as f:
                f.write('"AppState"\n{\n\t"LastOwner"\t\t"76561197960266728"\n}\n')
            bind = os.path.join(cfg_dir, "user_keys_0_slot0.vcfg")
            with open(bind, "w", encoding="utf-8") as f:
                f.write('"config"\n{\n\t"bindings"\n\t{\n\t\t"F7"\t\t"toggleconsole"\n\t}\n}\n')
            with open(os.path.join(steam, "config", "loginusers.vdf"), "w", encoding="utf-8") as f:
                f.write(
                    '"users"\n{\n'
                    '\t"76561197960266728"\n\t{\n\t\t"AccountName"\t\t"alt"\n\t\t"PersonaName"\t\t"Alt"\n'
                    '\t\t"MostRecent"\t\t"0"\n\t\t"Timestamp"\t\t"100"\n\t}\n'
                    '\t"76561198000000001"\n\t{\n\t\t"AccountName"\t\t"mainuser"\n\t\t"PersonaName"\t\t"Main"\n'
                    '\t\t"MostRecent"\t\t"1"\n\t\t"AllowAutoLogin"\t\t"1"\n\t\t"Timestamp"\t\t"200"\n\t}\n'
                    '}\n'
                )
            with mock.patch.dict(os.environ, {"MAGICIAN_STEAM_HOME": steam, "DEADLOCK_GAME": game_dir}):
                self.assertEqual(G.steam_root(), steam)
                self.assertEqual(G.steam_logs(), os.path.join(steam, "logs"))
                self.assertEqual([str(p) for p in G.steam_keys(game_dir)], [bind])
                user = G.active_steam_user()
                self.assertIsNotNone(user)
                self.assertEqual(user["steam_id"], "76561198000000001")
                self.assertEqual(user["account_name"], "mainuser")
                self.assertTrue(user["most_recent"])
                self.assertTrue(user["allow_auto_login"])


if __name__ == "__main__":
    unittest.main()
