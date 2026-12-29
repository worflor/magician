"""Tests for mod_session.py, no game needed: python test_session.py

The mod and item lookup are pure. The install and its exact restore run the real magician binary against a scratch
game folder (a two-file fake Deadlock made here), never the live install; they skip when the binary is not built.
"""
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "tools"))
os.environ["MAGICIAN_KEEP_DAYS"] = "never"   # a hand-back here must not clear this machine's own old sessions
import mod_session as S  # noqa: E402

STATUS = """build 6865: addons search path present
backup: none for this build
  maps/ui/hero_prefabs/haze.vpk  crc d287ca64  for example_showcase  installed
  pak06_dir.vpk  crc 0a0455ab  for example_voice  installed
  pak12_dir.vpk  crc c7387a19  for example_skin  installed
  pak20_dir.vpk  crc bac13441  for other_mod  installed
"""


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


class Mod(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.mod = os.path.join(self.d, "example-skin")
        write(os.path.join(self.mod, "mod.toml"), '[mod]\nslug = "example-skin"\nhero = "hero_haze"\nowners = ["example_voice"]\n'
              '[ingame]\nholder = "example-qa"\npass = ["angles", "own_pass"]\n')
        write(os.path.join(self.mod, "source", "ingame", "scenarios", "own_pass.txt"), "sv_cheats 1\n")
        write(os.path.join(self.mod, "source", "ingame", "scenarios", "angles.txt"), "# the mod's own angles\n")
        write(os.path.join(self.mod, "source", "ingame", "takes", "a.stage"), "home 1 2 3 4 5\n")

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def test_the_mod_is_found_from_a_folder_below_it_and_read(self):
        deep = os.path.join(self.mod, "source", "ingame")
        toml = S.find_mod_toml(deep)
        self.assertEqual(toml, os.path.join(self.mod, "mod.toml"))
        m = S.read_mod(toml)
        self.assertEqual((m["slug"], m["owner"], m["hero"], m["holder"]), ("example-skin", "example_skin", "hero_haze", "example-qa"))
        self.assertEqual(m["owners"], ["example_skin", "example_voice"])
        self.assertEqual(m["pass"], ["angles", "own_pass"])
        self.assertIsNone(S.find_mod_toml(os.path.join(self.d, "elsewhere")), "no mod.toml in it or above it")

    def test_the_short_check_is_the_mods_own_quick_list_and_none_is_not_the_whole_pass(self):
        m = S.read_mod(os.path.join(self.mod, "mod.toml"))
        self.assertEqual((m["quick"], S.items_for(m)), ([], ["angles", "own_pass"]))
        with self.assertRaises(S.Stop):
            S.items_for(m, quick=True)
        with open(os.path.join(self.mod, "mod.toml"), "a", encoding="utf-8") as f:
            f.write('quick = ["angles"]\n')
        m = S.read_mod(os.path.join(self.mod, "mod.toml"))
        self.assertEqual(S.items_for(m, quick=True), ["angles"])
        out = os.path.join(self.d, "pass")
        os.makedirs(out)
        S.save({"out": out, "slug": "example-skin", "holder": "h", "hero": "hero_haze", "runs": []})
        S.mark_quick(out, m)
        S.write_index(S.load(out))
        with open(os.path.join(out, "index.md"), encoding="utf-8") as f:
            self.assertIn("the short check ([ingame] quick), not the whole pass (angles, own_pass)", f.read())
        self.assertEqual(S.main(["qa", "--out", out, "--mod", self.mod, "--quick", "angles"]), 2, "--quick takes no items")

    def test_an_item_is_a_path_or_the_mods_own_file_before_the_toolkits(self):
        own = S.resolve_item("angles", self.mod)
        self.assertEqual(own, os.path.join(self.mod, "source", "ingame", "scenarios", "angles.txt"), "the mod's own wins")
        self.assertEqual(S.resolve_item("angles"), os.path.join(HERE, "scenarios", "angles.txt"), "then the toolkit's example")
        self.assertEqual(S.resolve_item("a", self.mod), os.path.join(self.mod, "source", "ingame", "takes", "a.stage"))
        self.assertEqual(S.resolve_item("own_pass.txt", self.mod), os.path.join(self.mod, "source", "ingame", "scenarios", "own_pass.txt"))
        self.assertEqual(S.resolve_item(own), own)
        self.assertIsNone(S.resolve_item("nowhere", self.mod))
        self.assertEqual(S.item_name(own), "angles")

    def test_a_scenario_that_names_the_hero_is_written_for_the_session(self):
        src = os.path.join(self.mod, "source", "ingame", "scenarios", "bots.txt")
        write(src, "citadel_create_unit {hero} enemy\n")
        out = os.path.join(self.d, "out")
        os.makedirs(out)
        got = S.with_hero(src, "hero_haze", out)
        with open(got, encoding="utf-8") as f:
            self.assertEqual(f.read(), "citadel_create_unit hero_haze enemy\n")
        plain = os.path.join(self.mod, "source", "ingame", "scenarios", "own_pass.txt")
        self.assertEqual(S.with_hero(plain, None, out), plain, "a scenario without {hero} runs as it is")
        with self.assertRaises(S.Stop):
            S.with_hero(src, None, out)

    def test_a_heros_name_comes_from_the_hero_table(self):
        said = json.dumps({"heroes": [{"key": "hero_priest", "name": "Venator"}]}) + "\nmagician: a note"
        with patch.object(S, "magician", lambda *a: (0, said) if a[0] == "heroes" else self.fail(a)):
            self.assertEqual((S.hero_display("hero_priest"), S.hero_display("hero_x"), S.hero_display(None)), ("Venator", None, None))

    def test_stills_are_foreseen_only_where_there_is_something_to_see(self):
        asked = []
        with patch.object(S, "look", lambda st, verb, args, take, marks, actor: asked.append((st["vanilla"], verb, args, actor))):
            S.foresee(["a.txt", "b.plan", "a.txt"], {"toml": "mod.toml"}, "town", "hero_lash", {})
            S.foresee(["a.txt"], {}, "town", "hero_lash", {})
            for paths, game_map, hero, o in ((["b.plan"], "town", "hero_lash", {}), (["a.txt"], None, "hero_lash", {}), (["a.txt"], "town", None, {}), (["a.txt"], "town", "hero_lash", {"no-check": True})):
                S.foresee(paths, {"toml": "mod.toml"}, game_map, hero, o)
        self.assertEqual(asked, [(False, "views", ["a.txt", "--map", "town"], "hero_lash"), (True, "views", ["a.txt", "--map", "town"], "hero_lash")])

    def test_the_toolkit_examples_are_on_a_stock_hero_and_parse(self):
        import takes as T
        for n in ("enter_haze", "angles", "motion"):
            self.assertIsNotNone(S.resolve_item(n), n)
        with open(S.resolve_item("enter_haze"), encoding="utf-8") as f:
            self.assertIn("selecthero hero_haze", f.read())
        self.assertTrue(T.parse_events("0:+w 1:-w"))


class Films(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)
        self.shots, self.take = (os.path.join(self.d, n) for n in ("shots.txt", "t.dem"))
        for p in (self.shots, self.take):
            open(p, "w").close()
        self.st = {"out": self.d, "holder": "x", "mod": os.path.join(self.d, "mod.toml"), "hero": None, "paks": ["C:/a/pak11_dir.vpk"]}
        S.save(self.st)

    def film(self, rcs, **o):
        """(what film() ran, its exit code), with each command's exit code from `rcs`: the look, then the filming."""
        ran = []

        def run(cmd, **_):
            ran.append(cmd)
            return SimpleNamespace(returncode=rcs[os.path.basename(cmd[2])], stdout="", stderr="")
        with patch.object(S.subprocess, "run", run), patch.object(S, "ours"):
            rc = S.film(dict({"out": self.d, "take": self.take, "actor": "Haze"}, **o), self.shots)
        return ran, rc

    def test_a_take_is_loaded_once_and_a_bad_forecast_does_not_stop_the_film(self):
        ran, rc = self.film({"look.py": 1, "replay.py": 0})
        self.assertEqual([(os.path.basename(c[2]), c[3]) for c in ran if c[2].endswith("look.py")], [("look.py", "check"), ("look.py", "seen")])
        self.assertEqual([os.path.basename(c[2]) for c in ran], ["look.py", "replay.py", "look.py"], "nothing to film again: it isn't")
        self.assertEqual(rc, 0)
        self.assertIn("--load", ran[1])
        self.assertEqual(ran[0][ran[0].index("--pak") + 1], "C:/a/pak11_dir.vpk")
        ran, _ = self.film({"replay.py": 0}, **{"no-check": True})
        self.assertEqual(len(ran), 1)
        self.assertNotIn("--load", ran[0], "the game is playing it already")
        ran, rc = self.film({"look.py": 2, "replay.py": 1})        # a camera check that can't look, and a film that failed
        self.assertEqual(rc, 1)
        self.assertIn("--load", self.film({"look.py": 0, "replay.py": 0})[0][1], "after a failure it isn't known what the game plays")

    def looked(self, line, **o):
        """film() with a camera check that writes the list it is told to, with `line` in it: (the check, the filming)."""
        def run(cmd, **_):
            if "seen" in cmd:                       # the films are good
                return SimpleNamespace(returncode=0, stdout="", stderr="")
            ran.append(cmd)
            if "--fix" in cmd:
                with open(cmd[cmd.index("--fix") + 1], "w", encoding="utf-8") as f:
                    f.write(line)
            return SimpleNamespace(returncode=int("# was" in line) if "look.py" in cmd[2] else 0, stdout="", stderr="")
        ran = []
        with patch.object(S.subprocess, "run", run), patch.object(S, "ours"), patch.object(S, "marks_for", lambda *_: None):
            self.assertEqual(S.film(dict({"out": self.d, "take": self.take, "actor": "Haze"}, **o), o.pop("shots", self.shots)), 0)
        return ran

    def test_a_shot_that_wont_show_it_is_filmed_from_where_it_will(self):
        used = os.path.join(self.d, "film", "shots.txt")
        check, filming = self.looked("# was: a beat=x\na beat=x dist=90\n")
        self.assertEqual((filming[7], "--no-find" in check), (used, False))
        self.assertEqual([(f["typed"], f["shots"]) for f in S.load(self.d)["filmed"]], [(self.shots, used)], "and it is these cameras the films are held to after")
        # another list has a file of its own, and the first its own again
        other = os.path.join(self.d, "other.txt")
        open(other, "w").close()
        second = os.path.join(self.d, "film", "shots2.txt")
        self.assertEqual(self.looked("b beat=x\n", shots=other)[1][7], second)
        self.assertEqual(self.looked("a beat=x\n")[1][7], used)
        self.assertEqual(self.looked("b beat=x\n", shots=other)[1][7], second)
        self.assertEqual(len(S.load(self.d)["filmed"]), 2)
        # filmed again from the list of cameras used: read before it is written, so it is not its own
        self.assertNotEqual(self.looked("a beat=x\n", shots=used)[1][7], used)
        check, filming = self.looked("", **{"as-typed": True})
        self.assertEqual((filming[7], "--no-find" in check), (self.shots, True))

    def test_a_plan_near_a_spot_is_played_from_the_place_found(self):
        plan = os.path.join(self.d, "p.stage")
        for text, moves in (("home near 1 2 3 4 5\n", True), ("home 1 2 3 4 5\n", False)):
            with open(plan, "w", encoding="utf-8") as f:
                f.write(text)

            def look(st, verb, args, *_):
                self.assertEqual((verb, args[:3]), ("home", [plan, "--map", "town"]))
                with open(args[args.index("--fix") + 1], "w", encoding="utf-8") as f:
                    f.write("home 9 9 9 4 5\n")
                return 1, ""
            with patch.object(S, "look", look):
                got = S.with_home(plan, dict(self.st, map="town"))
            self.assertEqual(got, os.path.join(self.d, "p", "p.stage") if moves else plan)
            os.path.isdir(os.path.join(self.d, "p")) and shutil.rmtree(os.path.join(self.d, "p"))
        with open(plan, "w", encoding="utf-8") as f:
            f.write("home near 1 2 3 4 5\n")
        with patch.object(S, "look", lambda *_: None):
            self.assertEqual(S.with_home(plan, dict(self.st, map="town")), plan, "where it can't be worked out")

    def again(self, said, **o):
        """film() where the films come out as `said`, a verdict per look at them (1: one wants a retake): the commands."""
        said, ran = list(said), []

        def run(cmd, **_):
            ran.append(cmd)
            if "seen" not in cmd:
                return SimpleNamespace(returncode=0, stdout="", stderr="")
            bad = said.pop(0)
            if bad and "--fix" in cmd:
                with open(cmd[cmd.index("--fix") + 1], "w", encoding="utf-8") as f:
                    f.write("# was: a beat=x\na_2 beat=x dist=90\n")
            return SimpleNamespace(returncode=bad, stdout=f"look {len(ran)}: {'bad' if bad else 'good'}\n", stderr="")
        with patch.object(S.subprocess, "run", run), patch.object(S, "ours"), patch.object(S, "marks_for", lambda *_: None):
            self.assertEqual(S.film(dict({"out": self.d, "take": self.take, "actor": "Haze"}, **o), self.shots), 0)
        return ran

    def test_a_bad_film_is_made_again_before_the_game_is_given_back(self):
        fix = os.path.join(self.d, "film", "again.txt")
        for second, why in ((0, "the retake is good"), (1, "the retake is no better, and there is no third")):
            ran = self.again([1, second])
            films = [c for c in ran if c[2].endswith("replay.py")]
            self.assertEqual([(c[7], "--load" in c) for c in films], [(self.shots, second == 0), (fix, False)], why)
            self.assertEqual([c[c.index("--retakes") + 1] for c in ran if "seen" in c], ["3", "0"])
            st = S.load(self.d)
            self.assertEqual([(f["shots"], f.get("of")) for f in st["filmed"]], [(self.shots, None), (fix, self.shots)], "filmed again, a list takes its retakes with it")
        with patch.object(S, "look", lambda *_: self.fail("looked at twice")):
            S.watch(self.d)
        with open(os.path.join(self.d, "film", "seen.txt"), encoding="utf-8") as f:
            self.assertEqual(f.read().count("bad"), 2)

    def test_films_are_left_for_after_the_game_when_no_retakes_are_wanted(self):
        self.assertEqual([c[3] for c in self.again([], retakes="0") if c[2].endswith("look.py")], ["check"])
        asked = []
        with patch.object(S, "look", lambda st, verb, args, *_: asked.append(args) or (1, "bad")):
            S.watch(self.d)
        self.assertEqual(asked[0][asked[0].index("--fix") + 1], os.path.join(self.d, "film", "retakes.txt"))
        with self.assertRaises(S.Stop):
            S.parse(["film", "--out", self.d, "--retakes", "some", self.shots])

    def test_a_pak_with_less_in_it_is_said_before_the_game_starts(self):
        rows, asked, said = [("pak14_dir.vpk", "aa", "my_mod", "ok"), ("pak10_dir.vpk", "bb", "other", "ok")], [], []

        def magician(*a):
            asked.append(a)
            return int(a[2] == "short.vpk"), "  a.vmdl_c has lost all of its cloth\n"
        with patch.object(S, "magician", magician), patch.object(S, "addons_dir", lambda: "addons"), patch.object(S, "say", said.append):
            for pak, slot, owner in (("short.vpk", "pak14_dir.vpk", "my_mod"), ("whole.vpk", "pak14_dir.vpk", "my_mod"),
                                     ("short.vpk", "pak09_dir.vpk", "my_mod"), ("short.vpk", "pak09_dir.vpk", "new_mod")):
                S.less_than_installed(rows, pak, slot, owner)
        mine = os.path.join("addons", "pak14_dir.vpk")
        self.assertEqual(asked, [("diff", mine, "short.vpk", "--gone"), ("diff", mine, "whole.vpk", "--gone"), ("diff", mine, "short.vpk", "--gone")])
        self.assertEqual(len(said), 2)
        self.assertIn("lost all of its cloth", said[0])

    def test_a_take_still_recording_is_stopped_before_it_is_filmed(self):
        typed = []

        def close(line):
            typed.append(line)
            with open(self.take, "wb") as f:
                f.write(b"PBDEMS2\0" + b"\x45\x9d\x1a\0")
        with open(self.take, "wb") as f:
            f.write(b"PBDEMS2\0" + bytes(4))
        self.assertTrue(S.recording(self.take))
        with patch.dict(sys.modules, console=SimpleNamespace(Console=lambda key: SimpleNamespace(run=close))), \
                patch.object(S.time, "sleep"):
            _, rc = self.film({"look.py": 0, "replay.py": 0})
            self.assertEqual((typed, rc), (["tv_stoprecord"], 0))
            self.film({"look.py": 0, "replay.py": 0})
        self.assertEqual(typed, ["tv_stoprecord"], "a finished take is left alone")

    def test_the_shots_are_timed_by_the_stage_that_has_their_beats(self):
        marks = []
        for stage, beats in (("faces", ("fire", "nap")), ("nap", ("nap", "toss"))):
            marks.append(os.path.join(self.d, stage, "marks.tsv"))
            os.makedirs(os.path.dirname(marks[-1]))
            with open(marks[-1], "w", encoding="utf-8") as f:
                f.write("".join(f"{n}.0\t{b}\t5.00\n" for n, b in enumerate(beats)))
        S.save(dict(self.st, marks=marks[1], stages=marks))

        def shots(*beats):
            with open(self.shots, "w", encoding="utf-8") as f:
                f.write("".join(f"s{n} beat={b} at=0 pos=0,0,0\n" for n, b in enumerate(beats)))
            ran, _ = self.film({"look.py": 0, "replay.py": 0})
            return ran[1][5]
        self.assertEqual(shots("fire"), marks[0], "the newest stage has no such beat")
        self.assertEqual(shots("nap"), marks[1], "both do: the newest")
        with self.assertRaises(S.Stop) as c:
            shots("fire", "jump")
        self.assertIn("jump", str(c.exception))
        self.assertIn("faces: fire, nap; nap: nap, toss", str(c.exception))

    def test_a_vanilla_pass_is_not_dressed_in_the_mod(self):
        S.save(dict(self.st, vanilla=True, pak=None))
        ran, _ = self.film({"look.py": 0, "replay.py": 0})
        self.assertNotIn("--mod", ran[0])
        self.assertNotIn("--pak", ran[0])

    def test_what_the_films_show_is_kept_beside_them(self):
        self.film({"look.py": 0, "replay.py": 0}, retakes="0")
        asked = []

        def run(cmd, **_):
            asked.append(cmd)
            return SimpleNamespace(returncode=1, stdout="idle: 40% of it showed\n", stderr="")
        with patch.object(S.subprocess, "run", run):
            S.watch(self.d)
        self.assertEqual(asked[0][3:6], ["seen", self.shots, os.path.join(self.d, "film")])
        with open(os.path.join(self.d, "film", "seen.txt"), encoding="utf-8") as f:
            self.assertEqual(f.read(), "idle: 40% of it showed\n")


class Sheets(unittest.TestCase):
    def test_a_turntable_shot_frame_by_frame_gets_a_contact_sheet(self):
        import capture
        d = tempfile.mkdtemp()
        try:
            run = os.path.join(d, "turntable_run")
            os.makedirs(run)
            px = lambda b: bytes([b, 0, 0, 255]) * (12 * 8)
            for k, deg in enumerate(range(0, 360, 45)):
                capture.write_png(os.path.join(run, f"turntable_{deg:03d}.png"), 12, 8, px(30 * k))
            capture.write_png(os.path.join(run, "close.png"), 12, 8, px(0))           # a single shot: not a sequence
            capture.write_png(os.path.join(run, "pair_000.png"), 12, 8, px(0))        # two frames: not a turntable
            capture.write_png(os.path.join(run, "pair_090.png"), 12, 8, px(0))
            self.assertEqual(S.turn_sets(d), [(run, "turntable", 8)])
            made = S.sheets(d)
            sheet = os.path.join(run, "turntable_sheet.png")
            self.assertEqual(made, [sheet])
            w, h, _ = capture.read_png_rgb(sheet)
            self.assertEqual((w, h), (4 * 12, 2 * 8), "eight views, four to a row")
            self.assertEqual(S.turn_sets(d), [(run, "turntable", 8)], "the sheet itself is not a frame")
        finally:
            shutil.rmtree(d, ignore_errors=True)


class Status(unittest.TestCase):
    def test_rows_and_the_mods_slot(self):
        rows = S.status_rows(STATUS)
        self.assertEqual(rows[0], ("maps/ui/hero_prefabs/haze.vpk", "d287ca64", "example_showcase", "installed"))
        self.assertEqual(S.slot_of(rows, "example_skin"), "pak12_dir.vpk")
        self.assertIsNone(S.slot_of(rows, "example_showcase"), "a scene map is not a pak slot")
        self.assertIsNone(S.slot_of(rows, "nobody"))

    def test_the_mods_own_paks_are_its_list_else_the_ones_beside_it(self):
        d = tempfile.mkdtemp()
        try:
            write(os.path.join(d, "mod.toml"), '[mod]\nslug = "example-skin"\n')
            write(os.path.join(d, "pak33_dir.vpk"), "beside")
            write(os.path.join(d, "notes.vpk"), "not a pak slot")
            self.assertEqual(S.read_mod(os.path.join(d, "mod.toml"))["paks"], [os.path.join(d, "pak33_dir.vpk")])
            write(os.path.join(d, "mod.toml"), '[mod]\nslug = "example-skin"\npaks = ["build/pak10_dir.vpk"]\n')
            self.assertEqual(S.read_mod(os.path.join(d, "mod.toml"))["paks"], [os.path.join(d, "build", "pak10_dir.vpk")],
                             "a [mod] paks list wins over what lies beside it")
        finally:
            shutil.rmtree(d, ignore_errors=True)

    def test_a_mod_pak_that_is_not_the_installed_one_is_named(self):
        d = tempfile.mkdtemp()
        try:
            mine = os.path.join(d, "pak12_dir.vpk")
            write(mine, "the build in the folder")
            rows = S.status_rows(STATUS)
            stale = S.not_installed([mine], rows, ["example_skin", "example_voice"])
            self.assertEqual(stale, [(mine, S.crc_of(mine), ["pak06_dir.vpk 0a0455ab", "pak12_dir.vpk c7387a19"])])
            same = rows[:2] + [("pak12_dir.vpk", S.crc_of(mine), "example_skin", "installed")] + rows[3:]
            self.assertEqual(S.not_installed([mine], same, ["example_skin", "example_voice"]), [])
            self.assertEqual(S.not_installed([], rows, ["example_skin"]), [], "a mod with no pak of its own has nothing to check")
            self.assertEqual(S.not_installed([os.path.join(d, "missing_dir.vpk")], rows, ["example_skin"]), [],
                             "a listed pak that is not built yet is doctor's business, not the session's")
        finally:
            shutil.rmtree(d, ignore_errors=True)

    def test_the_command_line_refuses_what_it_does_not_know(self):
        for argv in (["up"], ["bogus"], ["up", "--out"], ["up", "--out", "x", "--frobnicate"], ["up", "--out", "x", "--pak", "a", "--vanilla"],
                     ["up", "--out", "x", "--as", "pak12_dir.vpk"], ["up", "--out", "x", "--size", "big"], ["up", "--out", "x", "--wait", "a minute"]):
            with self.assertRaises(S.Stop, msg=argv) as e:
                S.parse(argv)
            self.assertEqual(e.exception.code, 2)
        verb, o, rest = S.parse(["all", "--out", "x", "--hero", "haze", "--no-tv", "angles", "motion"])
        self.assertEqual((verb, o, rest), ("all", {"out": "x", "hero": "haze", "no-tv": True}, ["angles", "motion"]))

    def test_as_names_a_slot_in_any_case_and_nothing_else(self):
        rows = S.status_rows(STATUS)
        one = S.slots_for(["a/skin.vpk"], ["PAK10_dir.vpk"], rows, "example_skin", ["example_skin"])
        self.assertEqual(one[0][1], "pak10_dir.vpk")
        with self.assertRaises(S.Stop, msg="one slot, written two ways"):
            S.slots_for(["a.vpk", "b.vpk"], ["PAK10_dir.vpk", "pak10_dir.vpk"], rows, "example_skin", ["example_skin"])
        for bad in ("../other.vpk", "pak00_dir.vpk", "pak1_dir.vpk", "pak\u00b2\u00b2_dir.vpk", "x/pak10_dir.vpk"):
            argv = ["up", "--out", "x", "--pak", "a.vpk", "--as", bad]
            for call in (lambda: S.parse(argv), lambda: S.slots_for(["a.vpk"], [bad], rows, "example_skin", ["example_skin"])):
                with self.assertRaises(S.Stop, msg=bad) as e:
                    call()
                self.assertEqual(e.exception.code, 2)
                self.assertIn("pakNN_dir.vpk", str(e.exception))
        self.assertEqual(S.parse(["up", "--out", "x", "--pak", "a.vpk", "--as", "Pak12_Dir.vpk"])[1]["as"], ["pak12_dir.vpk"])

    def test_a_verb_after_up_does_nothing_in_a_game_that_is_not_ours(self):
        import gamelock as G
        d = tempfile.mkdtemp()
        saved = (G.LOCK, G.game_pids, G.read)
        try:
            G.game_pids = lambda: [4242]
            G.read = lambda path=None: {"holder": "someone-else", "since": 0, "game_pid": 4242}
            with self.assertRaises(S.Stop) as e:
                S.ours({"holder": "example-qa", "out": d})
            self.assertEqual(e.exception.code, 9)
            self.assertIn("NOT OURS", str(e.exception))
        finally:
            G.LOCK, G.game_pids, G.read = saved


class SharedGame(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def test_each_pass_of_a_shared_game_gets_the_start_and_its_own_part_of_the_log(self):
        log = b"boot\nmap loaded\n" + b"A: hero_baba\n" + b"B: hero_lash\n" + b"C: hero_viscous\nquit\n"
        head = len(b"boot\nmap loaded\n")
        a, b, c = (os.path.join(self.d, n) for n in "abc")
        for p in (a, b, c):
            os.makedirs(p)
        with open(os.path.join(a, "console_full.log"), "wb") as f:
            f.write(log)
        prim = {"out": a, "log_map": head}
        members = [{"out": b, "log_from": log.index(b"B:")}, {"out": c, "log_from": log.index(b"C:")}]
        S.split_log(prim, members)
        read = lambda p: open(os.path.join(p, "console_full.log"), "rb").read()
        self.assertEqual(read(a), b"boot\nmap loaded\nA: hero_baba\n")
        self.assertEqual(read(b), b"boot\nmap loaded\nB: hero_lash\n")
        self.assertEqual(read(c), b"boot\nmap loaded\nC: hero_viscous\nquit\n")

    def test_group_refuses_two_mods_for_one_hero_before_launching(self):
        mods = []
        for slug in ("one", "two"):
            m = os.path.join(self.d, slug)
            write(os.path.join(m, "mod.toml"), f'[mod]\nslug = "{slug}"\nhero = "hero_lash"\n[ingame]\npass = ["angles"]\n')
            mods.append(m)
        rc = S.main(["group", "--out", os.path.join(self.d, "out"), "--mods", ",".join(mods)])
        self.assertEqual(rc, 2)
        self.assertFalse(os.path.exists(os.path.join(self.d, "out")), "nothing made, nothing launched")

    def test_join_needs_a_session_with_its_game_up(self):
        prim = os.path.join(self.d, "prim")
        os.makedirs(prim)
        S.save({"out": prim, "holder": "x", "up": False, "held": False, "slug": "p"})
        with self.assertRaises(S.Stop) as e:
            S.join({"session": prim, "out": os.path.join(self.d, "m")})
        self.assertEqual(e.exception.code, 2)


class Running(unittest.TestCase):
    """`run` with a fake console.py and game: what a changed map and a closed game do to the rest of the pass."""

    def setUp(self):
        import capture
        import console as C
        self.C = C
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)
        self.items = [os.path.join(self.d, n + ".txt") for n in ("first", "second")]
        for p in self.items:
            write(p, "god\n")
        self.log = os.path.join(self.d, "console.log")
        write(self.log, "")
        self.st = {"out": self.d, "holder": "x", "hero": "hero_haze", "mod_dir": None, "map": "new_player_basics", "runs": []}
        S.save(self.st)
        self.did, self.typed, self.running, self.behaviour = [], [], True, {}

        class Con:
            def __init__(_, key=None):
                pass

            def run(_, cmd):
                self.typed.append(cmd)

        def script(cmd, stdout=None, **_):
            name = os.path.basename(cmd[cmd.index("--script") + 1])
            self.did.append(name)
            return SimpleNamespace(returncode=self.behaviour.get(name, lambda out: 0)(stdout))
        for target, name, new in ((S, "ours", lambda st: None), (S.subprocess, "run", script), (C, "LOG", self.log),
                                  (C, "Console", Con), (C, "clear_ui", lambda con: None), (C, "game_paused", lambda *a: False),
                                  (capture, "wait_encoded", lambda d: (True, [])), (S.overlay, "check_dir", lambda d, m: []),
                                  (S.gamelock, "game_running", lambda: self.running),
                                  (S, "load_map", lambda st, con: self.did.append("load_map")),
                                  (S, "enter_hero", lambda st, con, reset=False: self.did.append("enter_hero"))):
            p = patch.object(target, name, new)
            p.start()
            self.addCleanup(p.stop)
        S.watch_map(self.st)

    def load(self, name="dl_hideout"):
        with open(self.log, "a") as f:
            f.write(f'Loading map "{name}"\n')

    def test_a_scenario_that_cannot_be_read_or_found_stops_the_pass_before_the_first_one(self):
        write(self.items[1], "god\n@wait\n@shoot face\n@key spcae\n@burst run 12 0\n@wait 1.5\n@shot face menu\n")
        with self.assertRaises(S.Stop) as e:
            S.run({"out": self.d}, self.items)
        for said in ("second.txt line 2: `@wait`: @wait takes <seconds>", "line 3: unknown directive @shoot; did you mean @shot?",
                     "line 4: `@key spcae`: no key named 'spcae'", "line 5: `@burst run 12 0`: 0 can't be a number of pictures a second"):
            self.assertIn(said, str(e.exception))
        self.assertNotIn("line 6", str(e.exception))
        self.assertNotIn("line 7", str(e.exception))
        with self.assertRaises(S.Stop) as e:
            S.run({"out": self.d}, [self.items[0], "nowhere"])
        self.assertIn("'nowhere'", str(e.exception))
        self.assertEqual(self.did, [], "nothing ran")

    def test_a_changed_map_fails_that_scenario_and_the_next_runs_in_the_map_again(self):
        def walked_off(out):
            self.load()
            return self.C.MAP_EXIT
        self.behaviour["first.txt"] = walked_off
        self.assertEqual(S.run({"out": self.d}, self.items), 1)
        self.assertEqual(self.did, ["first.txt", "load_map", "enter_hero", "second.txt"])
        self.assertEqual(self.typed, [S.RELEASE_TYPED])
        self.assertEqual([r["rc"] for r in S.load(self.d)["runs"]], [self.C.MAP_EXIT, 0])

    def test_a_map_that_loads_after_a_scenario_ended_is_that_scenarios_failure(self):
        def charging(out):
            self.load()
            return 0
        self.behaviour["first.txt"] = charging
        self.assertEqual(S.run({"out": self.d}, self.items), 1)
        self.assertEqual(self.did, ["first.txt", "load_map", "enter_hero", "second.txt"])
        self.assertEqual([r["rc"] for r in S.load(self.d)["runs"]], [1, 0])

    def test_a_closed_game_ends_the_pass_at_once(self):
        def closed(out):
            out.write("the game has closed: there is no window left to wait for\n")
            return 1
        self.behaviour["first.txt"] = closed
        with self.assertRaises(S.Stop) as e:
            S.run({"out": self.d}, self.items)
        self.assertIn("the game has closed", str(e.exception))
        self.assertEqual(self.did, ["first.txt"])


EXE = S.magician_exe()


@unittest.skipUnless(os.path.isfile(EXE), "the magician binary is not built (cargo build --release)")
class InstallAndRestore(unittest.TestCase):
    """--pak and --vanilla with --restore put back exactly what was there, in a scratch game."""

    def setUp(self):
        import scene_install
        self.d = tempfile.mkdtemp()
        game = os.path.join(self.d, "game")
        for sub in ("citadel", "core"):
            os.makedirs(os.path.join(game, sub, "addons" if sub == "citadel" else ""), exist_ok=True)
            scene_install.write_vpk(os.path.join(game, sub, "pak01_dir.vpk"), {f"scripts/{sub}_stub.txt": b"stub"})
        write(os.path.join(game, "citadel", "steam.inf"), "ClientVersion=6865\nPatchVersion=6865\n")
        write(os.path.join(game, "citadel", "gameinfo.gi"), '"GameInfo"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n'
              '\t\t\tGame\tcitadel\n\t\t\tGame\tcore\n\t\t}\n\t}\n}\n')
        self.env = dict(os.environ, DEADLOCK_GAME=game, MAGICIAN_REFERENCE=os.path.join(self.d, "ref"),
                        MAGICIAN_GAME_LOCK=os.path.join(self.d, "lock"), MAGICIAN_CONFIG=os.path.join(self.d, "none.txt"))
        self.saved_env = dict(os.environ)
        os.environ.update(self.env)
        self.paks = {}
        for name, body in (("old", b"the installed build"), ("new", b"a candidate build"), ("voice", b"a voice pak")):
            p = os.path.join(self.d, name, "pak50_dir.vpk")
            os.makedirs(os.path.dirname(p))
            scene_install.write_vpk(p, {f"sounds/example/{name}.txt": body})
            self.paks[name] = p
        for pak, slot, owner in ((self.paks["old"], "pak12_dir.vpk", "example_skin"), (self.paks["voice"], "pak06_dir.vpk", "example_voice")):
            r = subprocess.run([EXE, "install", pak, "--as", slot, "--mod", owner, "--holder", "drill"], capture_output=True, text=True)
            if r.returncode != 0:
                self.fail("magician install on the scratch game: " + (r.stdout + r.stderr)[-400:])
        self.st = {"out": os.path.join(self.d, "out"), "owner": "example_skin", "owners": ["example_skin", "example_voice"],
                   "installed_before": S.install_status()}
        os.makedirs(self.st["out"])

    def tearDown(self):
        os.environ.clear()
        os.environ.update(self.saved_env)
        shutil.rmtree(self.d, ignore_errors=True)

    def test_a_candidate_pak_goes_over_the_mods_slot_and_the_old_one_comes_back(self):
        rows = S.status_rows(self.st["installed_before"])
        self.assertEqual(S.slot_of(rows, "example_skin"), "pak12_dir.vpk")
        S.install_for(self.st, self.paks["new"], "pak12_dir.vpk", "drill", restore=True)
        now = S.status_rows(S.install_status())
        self.assertIn(("pak12_dir.vpk", S.crc_of(self.paks["new"]), "example_skin", "installed"), now)
        S.restore_installs(self.st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows), "the same bytes in the same slots (ledger order aside)")

    def test_a_pak_somebody_put_over_the_sessions_own_stops_the_pass(self):
        self.st["installed_filmed"] = filmed = self.st["installed_before"]
        S.same_as_filmed(self.st)
        crc = S.crc_of(self.paks["old"])
        with patch.object(S, "install_status", return_value=filmed.replace(crc, "0badc0de")):
            with self.assertRaisesRegex(S.Stop, "other bytes.*0badc0de"):
                S.same_as_filmed(self.st)
        other = filmed + "\n  pak30_dir.vpk  crc 11111111  for other_mod  installed\n"
        with patch.object(S, "install_status", return_value=other):
            S.same_as_filmed(self.st)      # another mod in a slot of its own is said, not refused

    def test_a_pak_lint_now_refuses_still_goes_back(self):
        # a rule newer than the installed pak: the pass runs, and what was there is there again after it
        rows, real = S.status_rows(self.st["installed_before"]), S.magician
        asked = []

        def newer_rule(*args, **kw):
            asked.append(args)
            if args[0] == "lint" or (args[0] == "install" and "restore" in args[1] and "--force" not in args):
                return 1, "error M999 synthetic lint failure"
            return real(*args, **kw)
        with patch.object(S, "magician", side_effect=newer_rule):
            S.install_for(self.st, self.paks["new"], "pak12_dir.vpk", "drill", restore=True)
            self.assertTrue(self.st["restore"][0]["force"])
            S.restore_installs(self.st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows))
        self.assertIn(("lint", os.path.join(self.st["out"], "restore", "pak12_dir.vpk")), asked)

    def test_index_reports_a_failed_hand_back(self):
        st = dict(self.st, slug="example", holder="drill", hero="hero_lash",
                  restore=[{"name": "pak12_dir.vpk"}], restore_error="pak12_dir.vpk is missing")
        S.write_index(st)
        with open(os.path.join(st["out"], "index.md"), encoding="utf-8") as f:
            text = f.read()
        self.assertIn("restoration failed: pak12_dir.vpk is missing", text)
        self.assertNotIn("restoration verified", text)

    def test_a_test_pak_put_over_another_mods_slot_comes_out_and_that_mod_goes_back(self):
        # a scratch mod's session (owner verify_drill) puts a test build over the skin's slot, as `up --pak --as
        # pak12_dir.vpk --restore --force` does; the hand-back once refused to put the skin's copy back over it
        rows = S.status_rows(self.st["installed_before"])
        st = dict(self.st, owner="verify_drill", owners=["verify_drill"])
        S.install_for(st, self.paks["new"], "pak12_dir.vpk", "drill", restore=True, force=True)
        self.assertIn(("pak12_dir.vpk", S.crc_of(self.paks["new"]), "verify_drill"), {r[:3] for r in S.status_rows(S.install_status())})
        S.restore_installs(st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows), "the skin's own pak is back in its slot")

    def test_another_owners_install_meanwhile_is_said_and_not_blamed_on_the_hand_back(self):
        st = dict(self.st, owner="example_weapon", owners=["example_weapon"])
        S.install_for(st, self.paks["new"], "pak40_dir.vpk", "drill", restore=True)
        # another agent rebuilds its own mod into its own slot while this session's game is down
        r = subprocess.run([EXE, "install", self.paks["old"], "--as", "pak20_dir.vpk", "--mod", "example_other", "--holder", "other"], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        S.restore_installs(st, "drill")   # no Stop: its own slot is free again
        now = {r[0]: r[2] for r in S.status_rows(S.install_status())}
        self.assertEqual(now, {"pak12_dir.vpk": "example_skin", "pak06_dir.vpk": "example_voice", "pak20_dir.vpk": "example_other"})

    def test_a_candidate_can_go_into_the_slot_a_without_mod_freed(self):
        # Maid Lash filmed in pak10, the slot the sweatpants skin holds: `--without` takes it out, `--pak --as` puts the
        # candidate there, and down puts the skin back (the slot was copied once, by the --without step)
        rows = S.status_rows(self.st["installed_before"])
        st = dict(self.st, owner="example_other", owners=["example_other"])
        S.uninstall_mod(st, "drill", True, owners=["example_skin"])
        S.install_for(st, self.paks["new"], "pak12_dir.vpk", "drill", restore=True)
        self.assertIn(("pak12_dir.vpk", S.crc_of(self.paks["new"]), "example_other"), {r[:3] for r in S.status_rows(S.install_status())})
        self.assertEqual([r["name"] for r in st["restore"]], ["pak12_dir.vpk"], "one kept copy of the slot")
        self.assertNotIn("pak12_dir.vpk", st.get("added", []), "the slot was not free before the session")
        S.restore_installs(st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows))

    def test_a_skin_and_its_voice_pak_go_in_together_each_over_its_own(self):
        rows = S.status_rows(self.st["installed_before"])
        own = ["example_skin", "example_voice"]
        put = S.slots_for([self.paks["new"], self.paks["old"]], ["pak12_dir.vpk", "pak06_dir.vpk"], rows, "example_skin", own)
        self.assertEqual([p[1:] for p in put], [("pak12_dir.vpk", "example_skin"), ("pak06_dir.vpk", "example_voice")])
        for pak, slot, owner in put:
            S.install_for(self.st, pak, slot, "drill", restore=True, owner=owner)
        self.assertEqual({r[:3] for r in S.status_rows(S.install_status())}, {(s, S.crc_of(p), o) for p, s, o in put})
        S.restore_installs(self.st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows))
        # by name, when nothing says which: a release folder's paks are named for their slots
        named = S.slots_for(["a/pak12_dir.vpk", "a/pak06_dir.vpk"], [], rows, "example_skin", own)
        self.assertEqual([p[1:] for p in named], [("pak12_dir.vpk", "example_skin"), ("pak06_dir.vpk", "example_voice")])
        self.assertEqual(S.slots_for(["a/pak50_dir.vpk"], [], rows, "example_skin", own)[0][1], "pak12_dir.vpk", "a lone pak goes over the mod's")
        for paks, slots in ((["a/pak12_dir.vpk", "b/pak12_dir.vpk"], []), (["a/skin.vpk", "a/pak06_dir.vpk"], [])):
            with self.assertRaises(S.Stop) as e:
                S.slots_for(paks, slots, rows, "example_skin", own)
            self.assertEqual(e.exception.code, 2)

    def test_a_vanilla_pass_uninstalls_every_pak_of_the_mod_and_restores_them(self):
        rows = S.status_rows(self.st["installed_before"])
        S.uninstall_mod(self.st, "drill", restore=True)
        self.assertEqual(S.status_rows(S.install_status()), [])
        S.restore_installs(self.st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows))

    def test_a_failed_launch_that_gave_the_seat_back_still_puts_the_paks_back(self):
        rows = S.status_rows(self.st["installed_before"])
        S.install_for(self.st, self.paks["new"], "pak12_dir.vpk", "drill", restore=True)
        self.st.update(holder="drill", held=True)
        with patch.object(S.gamelock, "read", return_value=None), patch.object(S.gamelock, "game_running", return_value=False), \
                patch.object(S.gamelock, "acquire", return_value=False):
            with self.assertRaisesRegex(S.Stop, "NOT put back"):
                S.down_state(self.st)          # someone else took it: their game, so nothing is moved under it
        with patch.object(S.gamelock, "read", return_value=None), patch.object(S.gamelock, "game_running", return_value=False), \
                patch.object(S.gamelock, "acquire", return_value=True), patch.object(S.gamelock, "release", return_value=True), \
                patch.object(S.gamelock, "bound_alive", return_value=False), patch.object(S.gamelock, "is_stale", return_value=True):
            self.assertEqual(S.down_state(self.st), 0)
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows), "the skin's own pak is back in its slot")

    def test_a_pass_whose_paks_went_out_as_it_ended_is_proven_by_what_it_filmed(self):
        import reprove
        rows = S.status_rows(self.st["installed_before"])
        toml = os.path.join(self.d, "mod", "mod.toml")
        os.makedirs(os.path.dirname(toml))
        write(toml, '[mod]\nslug = "example-skin"\n\n[proven]\nbuilds = []\n')
        S.install_for(self.st, self.paks["new"], "pak12_dir.vpk", "drill", restore=True)
        self.st.update(holder="drill", held=True, mod=toml, slug="example-skin", hero="hero_x", build="6865", runs=[{"name": "angles", "rc": 0}],
                       installed_filmed=S.install_status(), owners=["example_skin"])
        failed = dict(self.st, out=os.path.join(self.d, "failed"), runs=[{"name": "angles", "rc": 8}], restore=[], added=[])
        os.makedirs(failed["out"])
        S.hold_filmed(failed)
        self.assertEqual(os.listdir(failed["out"]), [], "a pass that can't be accepted keeps nothing")
        down = (patch.object(S.gamelock, "read", return_value=None), patch.object(S.gamelock, "game_running", return_value=False),
                patch.object(S.gamelock, "acquire", return_value=True), patch.object(S.gamelock, "release", return_value=True),
                patch.object(S.gamelock, "bound_alive", return_value=False), patch.object(S.gamelock, "is_stale", return_value=True))
        for p in down:
            p.start()
            self.addCleanup(p.stop)
        self.assertEqual(S.down_state(self.st), 0)
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows), "the skin's own pak is back in its slot")
        ledger = os.path.join(self.d, "mod", "proofs.tsv")
        self.assertFalse(os.path.exists(ledger), "nobody has looked yet")
        self.assertEqual(reprove.accept(self.st["out"]), 0)
        with open(ledger, encoding="utf-8") as f:
            row = f.read().strip().splitlines()[-1].split("\t")
        self.assertEqual((row[0], row[3], row[4], row[5]), ("6865", "example_skin", "pak12_dir.vpk", S.crc_of(self.paks["new"])))
        self.assertEqual((len(row), len(row[9])), (10, 64), "with what the game loaded for it")
        # one whose record is of other files, and one that was edited, prove nothing
        with open(os.path.join(self.st["out"], "session.json"), encoding="utf-8") as f:
            st = json.load(f)
        write(os.path.join(self.st["out"], "session.json"), json.dumps(dict(st, installed_filmed=self.st["installed_before"])))
        with self.assertRaisesRegex(S.Stop, "not of the paks this pass filmed"):
            reprove.accept(self.st["out"])
        write(os.path.join(self.st["out"], "session.json"), json.dumps(st))
        kept = os.path.join(self.st["out"], "filmed.tsv")
        with open(kept, encoding="utf-8") as f:
            text = f.read()
        write(kept, text.replace(row[6], "0" * 64))
        with self.assertRaisesRegex(S.Stop, "magician prove failed"):
            reprove.accept(self.st["out"])
        S.forget_filmed(self.st["out"])     # another pass in this folder
        with self.assertRaisesRegex(S.Stop, "not the ones this pass filmed"):
            reprove.accept(self.st["out"])

    def test_a_hand_back_leaves_the_game_of_another_session_of_the_same_mod(self):
        self.st.update(holder="drill", held=True)
        seat = {"holder": "drill", "session": os.path.join(self.d, "another"), "game_pid": 7}
        with patch.object(S.gamelock, "read", return_value=seat), patch.object(S.gamelock, "acquire", return_value=False), \
                patch.object(S.gamelock, "may_drive", return_value=None), patch.object(S.gamelock, "release") as release, patch.object(S, "tool") as tool:
            self.assertEqual(S.down_state(self.st), 0)
            with self.assertRaisesRegex(S.Stop, "another session's"):
                S.ours(self.st)
            S.ours(dict(self.st, primary=seat["session"]))      # a pass that joined that session's game
            tool.assert_not_called()
            release.assert_not_called()

    def test_a_game_that_crashed_away_during_the_hand_back_still_gets_its_paks_back(self):
        rows = S.status_rows(self.st["installed_before"])
        S.install_for(self.st, self.paks["new"], "pak12_dir.vpk", "drill", restore=True)
        self.st.update(holder="drill", held=True)
        refused = subprocess.CompletedProcess([], 3, "refused\nnot stopping the game (you are 'drill')\n", "")
        seat = {"holder": "drill"}
        common = (patch.object(S.gamelock, "read", return_value=seat), patch.object(S.gamelock, "acquire", return_value=True),
                  patch.object(S.gamelock, "release", return_value=True), patch.object(S.gamelock, "bound_alive", return_value=False),
                  patch.object(S.gamelock, "is_stale", return_value=True), patch.object(S, "tool", return_value=refused),
                  patch.object(S, "sheets"))
        for c in common:
            c.start()
            self.addCleanup(c.stop)
        # another player's own game: nothing is moved under it, and the message says what is still to do
        with patch.object(S.gamelock, "game_running", return_value=True), patch.object(S, "game_gone", return_value=False):
            with self.assertRaisesRegex(S.Stop, "not this session's.*NOT put back"):
                S.down_state(self.st)
            S.gamelock.release.assert_not_called()
            with patch.object(S.gamelock, "read", return_value=None):   # the seat was taken only to put the paks back
                with self.assertRaisesRegex(S.Stop, "NOT put back"):
                    S.down_state(self.st)
            S.gamelock.release.assert_called_once_with("drill", leave_running=True)
        # ours, gone by the time stop_game looked
        with patch.object(S.gamelock, "game_running", side_effect=[True, True, False, False]):
            self.assertEqual(S.down_state(self.st), 0)
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows))

    def test_a_pak_the_closing_game_still_holds_is_asked_for_again(self):
        busy = (1, "magician: pak17_dir.vpk: The process cannot access the file (os error 32)")
        with patch.object(S, "magician", side_effect=[busy, busy, (0, "removed")]) as m:
            self.assertEqual(S.magician_when_free("uninstall", "pak17_dir.vpk", step=0), (0, "removed"))
            self.assertEqual(m.call_count, 3)
        with patch.object(S, "magician", return_value=busy):
            self.assertEqual(S.magician_when_free("uninstall", "x", patience=0), busy, "patience is bounded")
        with patch.object(S, "magician", return_value=(1, "lint failed")) as m:
            self.assertEqual(S.magician_when_free("install", "x")[0], 1)
            self.assertEqual(m.call_count, 1, "another failure is not asked again")

    def test_another_mods_paks_come_out_for_the_pass_and_go_back(self):
        # a weapon filmed over vanilla while an outfit for its hero is installed: `up --without example_skin --restore`
        rows = S.status_rows(self.st["installed_before"])
        st = dict(self.st, owner="example_weapon", owners=["example_weapon"])
        S.install_for(st, self.paks["new"], "pak40_dir.vpk", "drill", restore=True)
        S.uninstall_mod(st, "drill", True, owners=["example_skin"])
        now = {r[0]: r[2] for r in S.status_rows(S.install_status())}
        self.assertEqual(now, {"pak40_dir.vpk": "example_weapon", "pak06_dir.vpk": "example_voice"}, "only the outfit came out")
        S.restore_installs(st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows), "the outfit is back and the weapon out")

    def test_without_takes_out_paks_and_leaves_a_scene_map_alone(self):
        rows = [("pak12_dir.vpk", "aa", "example_skin", "installed"), ("maps/ui/hero_prefabs/x.vpk", "bb", "example_scene", "installed")]
        self.assertEqual(S.sort_without(rows, ["example_skin", "example_scene", "gone"]), (["example_skin"], ["example_scene"], ["gone"]))

    def test_a_lower_pak_of_another_mod_hides_ours(self):
        rows = [("pak17_dir.vpk", "aa", "example_weapon", "installed"), ("pak12_dir.vpk", "bb", "example_skin", "installed"),
                ("pak20_dir.vpk", "cc", "example_card", "installed"), ("maps/ui/hero_prefabs/x.vpk", "dd", "example_scene", "installed")]
        held = {"pak17_dir.vpk": {"a": "1", "b": "2", "c": "3"}, "pak12_dir.vpk": {"a": "9", "b": "2", "z": "5"},
                "pak20_dir.vpk": {"c": "8"}}
        self.assertEqual(S.covered(rows, ["example_weapon"], held.__getitem__), [("example_skin", "pak12_dir.vpk", ["a"])],
                         "the same bytes hide nothing, and neither does a higher number")
        self.assertEqual(S.covered(rows, ["example_weapon", "example_skin"], held.__getitem__), [], "a mod's own paks may stack")
        self.assertEqual(S.covered(rows, ["example_skin"], held.__getitem__), [])
        self.assertEqual(S.covered(rows, ["gone"], held.__getitem__), [], "nothing of ours installed, nothing to hide")

    def test_the_mods_own_installed_pak_in_a_lower_slot_hides_a_candidate(self):
        rows = [("pak14_dir.vpk", "aa", "example_skin", "installed"), ("pak15_dir.vpk", "bb", "example_music", "installed"),
                ("pak30_dir.vpk", "cc", "example_skin", "installed"), ("pak09_dir.vpk", "dd", "other", "installed")]
        held = {"pak14_dir.vpk": {"a": "1", "b": "2"}, "pak15_dir.vpk": {"m": "4"}, "pak30_dir.vpk": {"a": "9", "b": "2", "o": "5"},
                "pak09_dir.vpk": {"o": "6"}}
        own = ["example_skin", "example_music"]
        self.assertEqual(S.outranked(rows, own, ["pak30_dir.vpk"], held.__getitem__), [("example_skin", "pak14_dir.vpk", ["a"])],
                         "the old skin is named, another mod's pak is `covered`'s to name")
        self.assertEqual(S.outranked(rows, own, ["pak14_dir.vpk"], held.__getitem__), [], "over the old one, nothing hides it")
        self.assertEqual(S.outranked(rows, own, ["pak14_dir.vpk", "pak30_dir.vpk"], held.__getitem__), [],
                         "two paks given together may stack")

    def test_ls_rows(self):
        text = "2 files\nmaterials/a b.vmat_c\t028eafd5\t6143\r\nmodels/x.vmdl_c\teff3ae2d\t10\n"
        self.assertEqual(dict(S.LS_ROW.findall(text)), {"materials/a b.vmat_c": "028eafd5", "models/x.vmdl_c": "eff3ae2d"})

    def test_without_is_only_for_a_pass_that_puts_them_back(self):
        with self.assertRaises(S.Stop) as e:
            S.parse(["up", "--out", "x", "--without", "example_skin"])
        self.assertEqual(e.exception.code, 2)
        self.assertEqual(S.parse(["up", "--out", "x", "--without", "a,b", "--restore"])[1]["without"], "a,b")

    def test_a_pak_put_into_a_free_slot_is_taken_out_again(self):
        rows = S.status_rows(self.st["installed_before"])
        S.install_for(self.st, self.paks["new"], "pak40_dir.vpk", "drill", restore=True)
        self.assertIn("pak40_dir.vpk", {r[0] for r in S.status_rows(S.install_status())})
        S.restore_installs(self.st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows), "the free slot is free again")

    def test_force_installs_a_pak_lint_refuses_and_restore_still_takes_it_out(self):
        import scene_install
        bad = os.path.join(self.d, "bad", "pak50_dir.vpk")
        os.makedirs(os.path.dirname(bad))
        # a compiled model under its source name. (A file that only claims to be compiled stays out, forced or not)
        scene_install.write_vpk(bad, {"models/example/hat.vmdl": struct.pack("<IHHII", 16, 12, 1, 8, 0)})
        rows = S.status_rows(self.st["installed_before"])
        with self.assertRaises(S.Stop) as e:
            S.install_for(dict(self.st), bad, "pak41_dir.vpk", "drill", restore=True)
        self.assertEqual(e.exception.code, 4, "lint refuses it without --force")
        S.install_for(self.st, bad, "pak41_dir.vpk", "drill", restore=True, force=True)
        self.assertIn(("pak41_dir.vpk", S.crc_of(bad)), {(r[0], r[1]) for r in S.status_rows(S.install_status())})
        S.restore_installs(self.st, "drill")
        self.assertEqual(sorted(S.status_rows(S.install_status())), sorted(rows))

    def test_force_is_only_for_a_look_that_is_put_back(self):
        for argv in (["up", "--out", "x", "--force"], ["up", "--out", "x", "--pak", "a", "--force"]):
            with self.assertRaises(S.Stop, msg=argv) as e:
                S.parse(argv)
            self.assertEqual(e.exception.code, 2)
        self.assertTrue(S.parse(["up", "--out", "x", "--pak", "a", "--restore", "--force"])[1]["force"])

    def test_a_restore_that_does_not_match_says_so(self):
        S.install_for(self.st, self.paks["new"], "pak12_dir.vpk", "drill", restore=False)
        with self.assertRaises(S.Stop) as e:
            S.restore_installs(self.st, "drill")
        self.assertIn("not as it was", str(e.exception))


if __name__ == "__main__":
    unittest.main()
