"""Tests for logdiff.py and the session index's warning list, no game needed: python -I test_logdiff.py

A vanilla baseline belongs to a build and a scene (the hero and the map). The picker never hands back another
scene's or a newer build's, says when the one it found is from an older build, and a vanilla pass saves a new one.
"""
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import logdiff as L  # noqa: E402
import mod_session as S  # noqa: E402

VANILLA = """11/24 17:16:56 [RenderSystem] returning error texture in CTextureManagerVulkan::GetTextureResource
11/24 17:16:56 [RenderSystem] returning error texture in CTextureManagerVulkan::GetTextureResource
11/24 17:17:04 [ResourceSystem] Failed loading resource "models/heroes/haze/clips/ui_hero_reveal.vnmclip_c" (ERROR_FILEOPEN: File not found)
11/24 17:17:05 Loaded hero 3/hero_haze
"""
MODDED = VANILLA.replace("17:16:56", "18:01:02") + """11/24 18:01:30 [GCClient] OnSteamServerConnectFailure(result=3, StillRetrying=1)
11/24 18:01:31 CClientSteamContext OnSteamServerConnectFailure logged on = 0
11/24 18:01:32 [SteamNetSockets] SteamNetworkingSockets lock held for 5.1ms.  (Performance warning.)  GetConnectionRealTimeStatus
11/24 18:02:00 [ResourceSystem] Failed loading resource "materials/example_skin/coat.vmat_c" (ERROR_FILEOPEN: File not found)
"""


class Baselines(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def put(self, name, text=VANILLA):
        p = os.path.join(self.d, name)
        with open(p, "w", encoding="utf-8") as f:
            f.write(text)
        return p

    def test_a_scene_is_the_hero_and_the_map(self):
        self.assertEqual(L.scene_name("hero_haze", "new_player_basics"), "haze_new_player_basics")
        self.assertEqual(L.scene_name("hero_lady-geist", None), "lady_geist")
        self.assertEqual(L.scene_name(None, None), "menu")

    def test_the_baseline_is_this_builds_or_the_newest_older_one_of_the_same_scene(self):
        self.assertIsNone(L.pick_base("6866", "haze_new_player_basics", self.d))
        old = self.put("vanilla_6864_haze_new_player_basics.log")
        self.put("vanilla_6861_haze_new_player_basics.log")
        self.put("vanilla_6865_abrams_new_player_basics.log")   # another hero's says nothing about this one
        self.put("vanilla_6870_haze_new_player_basics.log")     # a newer build's is not a "before"
        self.assertEqual(L.pick_base("6866", "haze_new_player_basics", self.d), (old, "6864", False))
        exact = L.save_vanilla(old, "6866", "haze_new_player_basics", self.d)
        self.assertEqual(os.path.basename(exact), "vanilla_6866_haze_new_player_basics.log")
        self.assertEqual(L.pick_base("6866", "haze_new_player_basics", self.d), (exact, "6866", True))
        self.assertIsNone(L.pick_base("6866", "haze_street_test", self.d))

    def test_a_baseline_says_what_it_was_played_with_and_a_second_pass_adds_to_it(self):
        short = self.put("short.log", VANILLA)
        more = self.put("more.log", "11/24 19:00:00 [Particles] unable to find system foo\n")
        dst = L.save_vanilla(short, "6913", "lash_new_player_basics", self.d, scenarios=["lash_angles", "lash_motion"])
        self.assertEqual(L.covers(dst), {"lash_angles", "lash_motion"})
        self.assertEqual(L.uncovered(dst, ["lash_angles", "lash_abilities"]), ["lash_abilities"])
        L.save_vanilla(more, "6913", "lash_new_player_basics", self.d, scenarios=["lash_abilities"])
        self.assertEqual(L.covers(dst), {"lash_angles", "lash_motion", "lash_abilities"})
        both = L.warnings(dst)
        self.assertTrue(any("unable to find system foo" in k for k in both) and any("error texture" in k for k in both),
                        "both games' warnings are vanilla's")
        old = L.save_vanilla(short, "6913", "haze_new_player_basics", self.d)
        self.assertIsNone(L.covers(old), "no list: a baseline from before the lists, read as covering everything")
        self.assertEqual(L.uncovered(old, ["anything"]), [])
        L.save_vanilla(more, "6913", "haze_new_player_basics", self.d, scenarios=["look"])
        self.assertIsNone(L.covers(old), "adding to one that covers everything still covers everything")

    def test_the_command_says_when_the_baseline_is_an_older_builds_and_when_there_is_none(self):
        mod = self.put("modded.log", MODDED)
        env = dict(os.environ, MAGICIAN_REFERENCE=self.d)
        bases = os.path.join(self.d, "work", "ingame-baselines")
        os.makedirs(bases)

        def run(*a):
            return subprocess.run([sys.executable, "-I", os.path.join(HERE, "logdiff.py"), "--mod", mod] + list(a),
                                  capture_output=True, text=True, env=env)
        r = run("--build", "6866", "--scene", "haze_new_player_basics")
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        self.assertIn("NOT COMPARED", r.stdout)
        shutil.copyfile(self.put("v.log"), os.path.join(bases, "vanilla_6864_haze_new_player_basics.log"))
        r = run("--build", "6866", "--scene", "haze_new_player_basics")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("this one is from build 6864", r.stdout)
        self.assertIn("NEW warnings with the mod (1)", r.stdout)
        self.assertIn("materials/example_skin/coat.vmat_c", r.stdout)
        self.assertNotIn("ui_hero_reveal", r.stdout.split("NEW warnings")[1].split("warnings the baseline")[0])
        r = run("--save-vanilla", "--build", "6866", "--scene", "haze_new_player_basics")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        r = run("--build", "6866", "--scene", "haze_new_player_basics")
        self.assertNotIn("NOTE:", r.stdout)
        self.assertEqual(r.returncode, 0, "a log compared with itself adds nothing")

    def test_json_output_is_structured_and_untruncated(self):
        import json
        long_path = "materials/" + ("deep_folder/" * 22) + "missing_shader_input.vmat_c"
        long_line = f'11/24 18:02:00 [ResourceSystem] Failed loading resource "{long_path}" (ERROR_FILEOPEN: File not found)'
        gone_line = f'11/24 17:02:00 [ResourceSystem] Failed loading resource "models/{("x/" * 95)}gone.vmdl_c" (ERROR_FILEOPEN: File not found)'
        self.assertGreater(len(long_line), 260)
        self.assertGreater(len(gone_line), 190)
        mod = self.put("long_mod.log", VANILLA + long_line + "\n" + long_line + "\n")
        env = dict(os.environ, MAGICIAN_REFERENCE=self.d)
        bases = os.path.join(self.d, "work", "ingame-baselines")
        os.makedirs(bases)

        def run(*a):
            return subprocess.run([sys.executable, "-I", os.path.join(HERE, "logdiff.py"), "--mod", mod, "--json"] + list(a),
                                  capture_output=True, text=True, env=env)
        r = run("--build", "6866", "--scene", "haze_new_player_basics")
        self.assertEqual(r.returncode, 3, r.stdout + r.stderr)
        d = json.loads(r.stdout)
        self.assertEqual((d["schema"], d["compared"], d["baseline"]), ("magician.logdiff/1", False, None))
        shutil.copyfile(self.put("v2.log", VANILLA + gone_line + "\n"), os.path.join(bases, "vanilla_6864_haze_new_player_basics.log"))
        r = run("--build", "6866", "--scene", "haze_new_player_basics")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        d = json.loads(r.stdout)
        self.assertEqual((d["schema"], d["compared"], d["base_build"], d["exact"]), ("magician.logdiff/1", True, "6864", False))
        self.assertEqual((d["new_count"], d["gone_count"]), (1, 1))
        self.assertEqual(d["new"][0]["count"], 2)
        self.assertIn(long_path, d["new"][0]["line"])
        self.assertIn("gone.vmdl_c", d["gone"][0]["line"])
        r = run("--save-vanilla", "--build", "6866", "--scene", "haze_new_player_basics")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(os.path.isfile(json.loads(r.stdout)["saved"]))
        r = run("--save-vanilla")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("error", json.loads(r.stdout))

    def test_the_index_lists_what_vanilla_does_not_print_and_counts_the_rest(self):
        vanilla = L.warnings(self.put("v.log"))
        modded = [l for l in MODDED.strip().splitlines() if "Steam" not in l]
        hits = modded[:3] + modded[4:] + modded[4:]
        lines = S.warning_lines(hits, vanilla, True)
        self.assertEqual(len(lines), 2, lines)
        self.assertTrue(lines[0].strip().startswith("x2 ") and "coat.vmat_c" in lines[0], lines[0])
        self.assertIn("2 distinct warning(s) vanilla prints too", lines[1])
        self.assertIn("none that vanilla does not print too", S.warning_lines(modded[:3], vanilla, True)[0])
        every = S.warning_lines(hits, {}, False)
        self.assertEqual(len(every), 3, "with no baseline every line is listed and nothing is said about whose it is")
        self.assertTrue(every[0].strip().startswith("x2 ") and "error texture" in every[0], every[0])
        self.assertEqual(S.warning_lines([], vanilla, True), ["    none"])

class Norm(unittest.TestCase):
    def test_a_spawn_group_numbered_differently_on_another_load_is_the_same_line(self):
        w = "[SpawnGroup] WARNING: Received SpawnGroup_LoadCompleted for an unknown spawngrouphandle({}) from client 'x'"
        self.assertEqual(L.norm(w.format(3)), L.norm(w.format(12)))

    def test_one_table_says_what_a_complaint_is_to_this_and_to_the_headless_check(self):
        with open(os.path.join(os.path.dirname(os.path.abspath(L.__file__)), "console.tsv"), encoding="utf-8") as f:
            rows = [r.rstrip("\n").split("\t") for r in f if r.startswith(("same\t", "other\t"))]
        self.assertGreater(len(rows), 4)
        for kind, a, b in rows:
            self.assertTrue(L.WARN.search(a) and L.WARN.search(b), (a, b))
            self.assertEqual(L.norm(a) == L.norm(b), kind == "same", (a, b))
        self.assertTrue(L.WARN.search("Bad pose") and not L.WARN.search("a forbad thing"))
        self.assertTrue(L.NOISE.search("PredictionError 3") and not L.NOISE.search("sound event missing"), "the client's own noise, not the server's")

def minidump(path, access):
    """A dump holding one access violation and nothing else."""
    head = struct.pack("<4sIII", b"MDMP", 0, 1, 16)
    directory = struct.pack("<III", 6, 168, 28)
    record = struct.pack("<IIIIQQII", 7, 0, 0xC0000005, 0, 0, 0x1000, 2, 0) + struct.pack("<15Q", access, 0x20, *[0] * 13)
    with open(path, "wb") as f:
        f.write(head + directory + record + struct.pack("<II", 0, 0))


class Crashdump(unittest.TestCase):
    """crashdump.py, which reads what a game that died left behind."""

    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)

    def run_it(self, *args):
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "crashdump.py"), *args], capture_output=True,
                           text=True, timeout=60)
        self.assertNotIn("Traceback", r.stderr)
        return r

    def test_an_access_the_table_does_not_know_is_still_reported(self):
        for access, said in ((0, "read of 0x20"), (8, "execute of 0x20"), (9, "access 9 of 0x20")):
            minidump(os.path.join(self.d, "a.mdmp"), access)
            self.assertIn(said, self.run_it(os.path.join(self.d, "a.mdmp")).stdout)

    def test_a_folder_gives_its_newest_dump(self):
        self.assertIn("no *.mdmp in", self.run_it(self.d).stderr)
        for name, when in (("old", 1000), ("new", 2000)):
            minidump(os.path.join(self.d, name + ".mdmp"), 1)
            os.utime(os.path.join(self.d, name + ".mdmp"), (when, when))
        self.assertIn("new.mdmp", self.run_it(self.d).stdout.splitlines()[0])

    def test_a_file_that_is_no_dump_is_said_to_be_none(self):
        with open(os.path.join(self.d, "not.mdmp"), "wb") as f:
            f.write(b"hello")
        self.assertIn("not a minidump", self.run_it(os.path.join(self.d, "not.mdmp")).stderr)


if __name__ == "__main__":
    unittest.main()
