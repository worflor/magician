"""Tests for reprove.py, no game needed: python test_reprove.py

What a pass is called (ready, look, failed) and why, what the report says, and what `accept` refuses. The sessions themselves are mod_session.py's, tested there.
"""
import json
import os
import shutil
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import reprove as R  # noqa: E402
import mod_session as S  # noqa: E402


class Classify(unittest.TestCase):
    def good(self, **over):
        f = {"session_rc": 0, "runs": [("angles", 0), ("motion", 0)], "dumps": [], "base": True, "new_warnings": 0}
        f.update(over)
        return f

    def test_a_pass_that_ran_whole_and_adds_no_warning_is_ready(self):
        self.assertEqual(R.classify(self.good()), ("ready", []))

    def test_a_failed_scenario_a_crash_or_a_dead_session_is_failed(self):
        self.assertEqual(R.classify(self.good(runs=[("angles", 0), ("motion", 8)]))[0], "failed")
        self.assertIn("scenario motion failed (code 8)", R.classify(self.good(runs=[("motion", 8)]))[1])
        self.assertEqual(R.classify(self.good(dumps=["a.mdmp"]))[0], "failed")
        self.assertEqual(R.classify(self.good(session_rc=7))[0], "failed")
        self.assertEqual(R.classify(self.good(runs=[])), ("failed", ["no scenario ran"]))

    def test_anything_that_differs_or_could_not_be_compared_is_a_look_and_says_why(self):
        state, why = R.classify(self.good(new_warnings=2))
        self.assertEqual((state, why), ("look", ["2 warning(s) vanilla does not print"]))
        self.assertIn("older build", R.classify(self.good(base=False))[1][0])
        self.assertIn("no vanilla baseline", R.classify(self.good(base=None, new_warnings=None))[1][0])


class Holder(unittest.TestCase):
    def test_each_mod_sits_in_the_seat_under_its_own_name_unless_the_run_has_one(self):
        a = {"slug": "first-skin", "holder": "first"}
        b = {"slug": "second-skin", "holder": None}
        self.assertEqual((R.holder_for(a, None), R.holder_for(b, None)), ("first", "second-skin"))
        self.assertEqual((R.holder_for(a, "patchday"), R.holder_for(b, "patchday")), ("patchday", "patchday"))


class Passes(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def a_pass(self, slug, name, **state):
        p = os.path.join(self.d, slug, name)
        os.makedirs(p)
        st = {"out": p, "slug": slug, "runs": [{"name": "angles", "rc": 0}], "mod": os.path.join(self.d, slug + ".toml")}
        st.update(state)
        with open(os.path.join(p, "session.json"), "w", encoding="utf-8") as f:
            json.dump(st, f)
        return p

    def test_a_pass_folder_is_named_for_the_mod_the_build_and_the_time(self):
        self.assertEqual(R.pass_dir(self.d, "example-skin", "6866", "20261124-1000", vanilla=True),
                         os.path.join(self.d, "example-skin", "6866-20261124-1000-vanilla"))
        self.assertEqual(R.pass_dir(self.d, "example-skin", "6866", "20261124-1000"),
                         os.path.join(self.d, "example-skin", "6866-20261124-1000"))

    def test_the_report_puts_the_worst_first_and_ends_each_mod_with_how_to_record_it(self):
        results = [{"slug": "b-ready", "state": "ready", "reasons": [], "pass": r"D:\p\b", "sheets": ["a_sheet.png"]},
                   {"slug": "a-look", "state": "look", "reasons": ["2 warning(s) vanilla does not print"], "pass": r"D:\p\a",
                    "sheets": [], "new": ["Failed loading resource x"]},
                   {"slug": "c-failed", "state": "failed", "reasons": ["scenario motion failed (code 8)"], "pass": r"D:\p\c", "sheets": []}]
        text = R.report("6866", results, "20261124-1000")
        self.assertLess(text.index("## c-failed: failed"), text.index("## a-look: look"))
        self.assertLess(text.index("## a-look: look"), text.index("## b-ready: ready"))
        self.assertIn("new warning: Failed loading resource x", text)
        self.assertIn('reprove.py accept "D:\\p\\a"', text)
        self.assertNotIn('accept "D:\\p\\c"', text, "a failed pass is not offered for acceptance")
        self.assertIn("Nothing here proves a mod", text)

    def test_accept_refuses_what_is_not_a_good_pass_of_the_mod(self):
        def code(path):
            try:
                R.accept(path)
            except S.Stop as e:
                return e.code, str(e)
            return 0, ""
        self.assertEqual(code(os.path.join(self.d, "nothing"))[0], 2)
        toml = os.path.join(self.d, "example-skin.toml")
        open(toml, "w").close()
        c, why = code(self.a_pass("example-skin", "v", vanilla=True))
        self.assertEqual(c, 2)
        self.assertIn("vanilla pass", why)
        c, why = code(self.a_pass("example-skin", "f", runs=[{"name": "motion", "rc": 8}]))
        self.assertEqual(c, 1)
        self.assertIn("motion", why)
        self.assertEqual(code(self.a_pass("example-skin", "n", runs=[]))[0], 1)

    def test_accept_compares_with_what_the_pass_filmed_not_what_up_found(self):
        """`up --pak` installs the pak after installed_before is taken; the pass filmed installed_filmed."""
        toml = os.path.join(self.d, "example-skin.toml")
        open(toml, "w").close()
        row = "  pak20_dir.vpk  crc %s  for example_skin  installed\n"
        before, filmed = row % "c4cf556b", row % "599446fd"
        calls = []
        saved = (S.install_status, S.magician, R.gamepaths.build)
        S.install_status = lambda: filmed
        S.magician = lambda *a: (calls.append(a), (0, "proved"))[1]
        R.gamepaths.build = lambda: "6909"
        try:
            p = self.a_pass("example-skin", "pak", build="6909", owners=["example_skin"], installed_before=before,
                            installed_filmed=filmed)
            self.assertEqual(R.accept(p), 0)
            self.assertEqual(calls[0][0], "prove")
            old = self.a_pass("example-skin", "old", build="6909", owners=["example_skin"], installed_before=before)
            with self.assertRaises(S.Stop, msg="a pass from before installed_filmed: up installed nothing"):
                R.accept(old)
        finally:
            S.install_status, S.magician, R.gamepaths.build = saved


class Plan(unittest.TestCase):
    """How a run is cut into games: no game launched, the mods and the install made up here."""

    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.saved = (R.logdiff.pick_base,)
        R.logdiff.pick_base = lambda build, scene: None   # no vanilla log on this build for anyone

    def tearDown(self):
        (R.logdiff.pick_base,) = self.saved
        shutil.rmtree(self.d, ignore_errors=True)

    def mod(self, slug, hero, pak=b"", passes='["angles"]'):
        m = os.path.join(self.d, slug)
        os.makedirs(m)
        with open(os.path.join(m, "mod.toml"), "w", encoding="utf-8") as f:
            f.write(f'[mod]\nslug = "{slug}"\nhero = "{hero}"\n[ingame]\npass = {passes}\n')
        if pak:
            with open(os.path.join(m, "pak10_dir.vpk"), "wb") as f:
                f.write(pak)
        return os.path.join(m, "mod.toml")

    def row(self, slug, pak):
        import zlib
        return ("pak%02d_dir.vpk" % (10 + len(slug)), "%08x" % zlib.crc32(pak), slug.replace("-", "_"), "installed")

    def test_mods_for_different_heroes_share_a_game_and_their_baselines_another(self):
        tomls = [self.mod("witch", "hero_baba", b"w"), self.mod("cat", "hero_viscous", b"c"),
                 self.mod("pants", "hero_lash", b"p"), self.mod("maid", "hero_lash", b"m")]
        rows = [self.row("witch", b"w"), self.row("cat", b"c"), self.row("pants", b"p"), self.row("maid", b"OTHER")]
        failed, vanilla, games, alone = R.plan(tomls, "6913", self.d, "x", rows=rows)
        self.assertEqual(failed, [])
        self.assertEqual([m["slug"] for m, _ in vanilla], ["witch", "cat", "pants"], "one baseline a hero and map")
        self.assertEqual([[m["slug"] for m in g] for g in games], [["witch", "cat", "pants"]])
        self.assertEqual([m["slug"] for m in alone], ["maid"], "its pak is not the installed one: a game of its own")

    def test_a_mod_with_nothing_installed_is_not_filmed_as_the_hero_it_replaces(self):
        tomls = [self.mod("witch", "hero_baba", b"w"), self.mod("ghost", "hero_lash"), self.mod("cat", "hero_viscous", b"c")]
        rows = [self.row("witch", b"w"), self.row("cat", b"c")]
        _, _, games, alone = R.plan(tomls, "6913", self.d, "x", rows=rows)
        self.assertEqual([[m["slug"] for m in g] for g in games], [["witch", "cat"]])
        self.assertEqual([m["slug"] for m in alone], ["ghost"])
        self.assertTrue(alone[0]["stale"])

    def test_solo_gives_every_mod_its_own_game_and_a_missing_scenario_fails_before_any(self):
        tomls = [self.mod("witch", "hero_baba", b"w"), self.mod("cat", "hero_viscous", b"c"),
                 self.mod("nope", "hero_haze", b"n", passes='["no_such_scenario"]')]
        rows = [self.row("witch", b"w"), self.row("cat", b"c"), self.row("nope", b"n")]
        failed, _, games, alone = R.plan(tomls, "6913", self.d, "x", solo=True, rows=rows)
        self.assertEqual([(m["slug"], "not found" in why) for m, why in failed], [("nope", True)])
        self.assertEqual((games, [m["slug"] for m in alone]), ([], ["witch", "cat"]))


if __name__ == "__main__":
    unittest.main()
