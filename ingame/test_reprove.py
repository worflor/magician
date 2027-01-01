"""Tests for reprove.py, no game needed: python test_reprove.py

What a pass is called (ready, look, failed) and why, what the report says, and what `accept` refuses. The sessions themselves are mod_session.py's, tested there.
"""
import contextlib
import io
import json
import os
import shutil
import sys
import tempfile
import unittest
from subprocess import CompletedProcess
from unittest.mock import patch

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
        st = {"out": p, "slug": slug, "holder": slug, "hero": "hero_x", "runs": [{"name": "angles", "rc": 0}], "mod": os.path.join(self.d, slug + ".toml")}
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
            with open(os.path.join(p, "index.md"), encoding="utf-8") as f:    # a pass stopped before its summary gets it here
                self.assertIn("example-skin", f.read())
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

    def mod(self, slug, hero, pak=b"", passes='["angles"]', quick=None):
        m = os.path.join(self.d, slug)
        os.makedirs(m)
        with open(os.path.join(m, "mod.toml"), "w", encoding="utf-8") as f:
            f.write(f'[mod]\nslug = "{slug}"\nhero = "{hero}"\n[ingame]\npass = {passes}\n' + (f"quick = {quick}\n" if quick else ""))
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
        self.assertEqual([m["slug"] for m, _ in failed], ["maid"])
        self.assertIn("differ from the installed bytes", failed[0][1])
        self.assertEqual([m["slug"] for m, _, _ in vanilla], ["witch", "cat", "pants"], "one baseline a hero and map")
        self.assertEqual(vanilla[2][0]["also"], ["maid"], "the other Lash mod comes out for Lash's baseline too")
        self.assertEqual([[m["slug"] for m in g] for g in games], [["witch", "cat", "pants"]])
        self.assertEqual(alone, [], "the wrong pak never gets its own game")

    def test_a_mod_with_nothing_installed_is_not_filmed_as_the_hero_it_replaces(self):
        tomls = [self.mod("witch", "hero_baba", b"w"), self.mod("ghost", "hero_lash"), self.mod("cat", "hero_viscous", b"c")]
        rows = [self.row("witch", b"w"), self.row("cat", b"c")]
        failed, vanilla, games, alone = R.plan(tomls, "6913", self.d, "x", rows=rows)
        self.assertEqual([[m["slug"] for m in g] for g in games], [["witch", "cat"]])
        self.assertEqual([m["slug"] for m, _, _ in vanilla], ["witch", "cat"])
        self.assertEqual(alone, [])
        self.assertEqual([m["slug"] for m, _ in failed], ["ghost"])
        self.assertIn("no gameplay pak is installed", failed[0][1])

    def test_a_missing_ledger_file_is_not_an_installed_pak(self):
        toml = self.mod("witch", "hero_baba", b"w")
        row = (*self.row("witch", b"w")[:3], "missing")
        failed, vanilla, games, alone = R.plan([toml], "6913", self.d, "x", rows=[row])
        self.assertEqual([m["slug"] for m, _ in failed], ["witch"])
        self.assertEqual((vanilla, games, alone), ([], [], []))

    def test_solo_gives_every_mod_its_own_game_and_a_missing_scenario_fails_before_any(self):
        tomls = [self.mod("witch", "hero_baba", b"w"), self.mod("cat", "hero_viscous", b"c"),
                 self.mod("nope", "hero_haze", b"n", passes='["no_such_scenario"]')]
        rows = [self.row("witch", b"w"), self.row("cat", b"c"), self.row("nope", b"n")]
        failed, _, games, alone = R.plan(tomls, "6913", self.d, "x", solo=True, rows=rows)
        self.assertEqual([(m["slug"], "not found" in why) for m, why in failed], [("nope", True)])
        self.assertEqual((games, [m["slug"] for m in alone]), ([], ["witch", "cat"]))


    def doc(self, *slugs, **over):
        """patchday's answer: each mod proven on 6909, every pak ok since, the hero's names kept."""
        d = {"engine": [{"from": "6909", "to": "6913", "state": "engine-too", "added": [], "removed": [],
                         "changed": ["bin/win64/engine2.dll", "citadel/bin/win64/client.dll", "citadel/bin/win64/server.dll"]}],
             "mods": [{"owner": x.replace("-", "_"), "state": "ok", "from": "6909"} for x in slugs],
             "manifests": [{"slug": x, "proven": ["6909"], "missing_targets": [], "hero_data": {"state": "names-unchanged"}}
                           for x in slugs]}
        for k, v in over.items():
            slug, key = k.split("__")
            for row in d["mods"] if key == "state" else d["manifests"]:
                if row.get("slug", row.get("owner", "").replace("_", "-")) == slug.replace("_", "-"):
                    row[key] = v
        return d

    def test_the_short_check_only_when_the_update_touched_nothing_under_the_mod(self):
        quick = '["angles", "motion"]'
        tomls = [self.mod("witch", "hero_baba", b"w", passes='["angles", "look", "motion"]', quick=quick),
                 self.mod("cat", "hero_viscous", b"c", passes='["angles", "look", "motion"]', quick=quick),
                 self.mod("pants", "hero_lash", b"p", passes='["angles", "look"]')]
        rows = [self.row("witch", b"w"), self.row("cat", b"c"), self.row("pants", b"p")]
        _, _, games, _ = R.plan(tomls, "6913", self.d, "x", rows=rows, doc=self.doc("witch", "cat", "pants", cat__state="re-prove"))
        got = {m["slug"]: (m["check"], m["items"]) for g in games for m in g}
        self.assertEqual(got["witch"], ("quick", ["angles", "motion"]))
        self.assertEqual(got["cat"], ("full", ["angles", "look", "motion"]), "a changed original under it: the whole pass")
        self.assertEqual(got["pants"], ("full", ["angles", "look"]), "no quick list: the whole pass")
        _, _, games, _ = R.plan(tomls, "6913", self.d, "x", rows=rows, doc=self.doc("witch", "cat", "pants"), full=True)
        self.assertEqual({m["check"] for g in games for m in g}, {"full"}, "--full: every mod the whole pass")

    def test_each_doubt_about_the_update_is_the_whole_pass_and_says_why(self):
        mod = {"slug": "witch", "owners": ["witch"], "quick": ["angles"]}
        self.assertEqual(R.check_for(mod, self.doc("witch"))[0], "quick")
        for doc, why in [(None, "patchday did not say"),
                         (self.doc("witch", witch__proven=[]), "never proven"),
                         (self.doc("witch", witch__missing_targets=[{"key": "model"}]), "gone"),
                         (self.doc("witch", witch__hero_data={"state": "moved"}), "hero's data"),
                         (self.doc("witch", witch__state="broken"), "witch broken"),
                         (self.doc("other"), "did not read")]:
            check, said = R.check_for(mod, doc)
            self.assertEqual(check, "full", why)
            self.assertIn(why, said)
        self.assertEqual(R.check_for(mod, self.doc("witch", witch__hero_data=None))[0], "quick", "no hero data asked: same era")
        shaders = self.doc("witch")
        shaders["engine"][0]["changed"] += ["citadel/shaders_vulkan_dir.vpk", "bin/win64/rendersystemvulkan.dll"]
        self.assertIn("rendersystemvulkan.dll, citadel/shaders_vulkan_dir.vpk", R.check_for(mod, shaders)[1])
        self.assertEqual(R.check_for(mod, shaders)[0], "full", "the renderer or the shaders replaced: the whole pass")
        self.assertIn("no engine record", R.check_for(mod, dict(self.doc("witch"), engine=[]))[1])
        self.assertIn("no [ingame] quick", R.check_for(dict(mod, quick=[]), self.doc("witch"))[1])

    def test_a_vanilla_game_plays_only_what_this_builds_baseline_lacks(self):
        bases = os.path.join(self.d, "bases")
        listed = R.logdiff.save_vanilla(__file__, "6913", "baba_new_player_basics", bases, scenarios=["angles"])
        R.logdiff.save_vanilla(__file__, "6913", "viscous_new_player_basics", bases)      # no list: covers all
        R.logdiff.pick_base = lambda build, scene: (lambda p: (p, "6913", True) if os.path.isfile(p) else None)(
            R.logdiff.baseline_path(build, scene, bases))
        tomls = [self.mod("witch", "hero_baba", b"w", passes='["angles", "motion"]'),
                 self.mod("cat", "hero_viscous", b"c", passes='["angles", "motion"]')]
        rows = [self.row("witch", b"w"), self.row("cat", b"c")]
        _, vanilla, _, _ = R.plan(tomls, "6913", self.d, "x", rows=rows)
        self.assertEqual([(m["slug"], [S.item_name(p) for p in items]) for m, _, items in vanilla], [("witch", ["motion"])])
        self.assertTrue(os.path.isfile(listed))


class Preflight(unittest.TestCase):
    def test_broken_patchday_stops_even_explicit_or_full_reprove(self):
        answer = {"schema": "magician.patchday/1", "installed": "6913", "verdict": {"state": "broken", "problems": 2}}
        response = CompletedProcess([], 1, json.dumps(answer), "")
        for mods, full in [([], False), (["example"], False), (["example"], True)]:
            with self.subTest(mods=mods, full=full), patch.object(R.gamepaths, "build", return_value="6913"), \
                    patch.object(S, "find_mod_toml", return_value="mod.toml"), \
                    patch.object(R.subprocess, "run", return_value=response) as run, patch.object(R, "plan") as plan:
                with self.assertRaisesRegex(S.Stop, r"BROKEN \(2 problem"):
                    R._run({"mods": mods, "full": full})
                self.assertIn("--capture", run.call_args.args[0])
                self.assertEqual("--mod" in run.call_args.args[0], bool(mods))
                plan.assert_not_called()

    def test_patchday_usage_error_produces_json_and_never_reaches_planning(self):
        answer = {"schema": "magician.error/1", "error": "could not read baseline"}
        response = CompletedProcess([], 2, json.dumps(answer), "")
        stdout = io.StringIO()
        with patch.object(R.gamepaths, "build", return_value="6913"), \
                patch.object(R.subprocess, "run", return_value=response), patch.object(R, "plan") as plan, \
                contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(R.main(["--json"]), 2)
            plan.assert_not_called()
        self.assertEqual(json.loads(stdout.getvalue())["schema"], "magician.error/1")
        self.assertIn("could not read baseline", json.loads(stdout.getvalue())["error"])

    def test_plan_exit_and_json_include_preflight_failures(self):
        failed = [({"slug": "witch"}, "no gameplay pak is installed")]
        result = {}
        with patch.object(R.gamepaths, "build", return_value="6913"), \
                patch.object(R, "mods_to_reprove", return_value=(["mod.toml"], {"installed": "6913"})), \
                patch.object(R, "plan", return_value=(failed, [], [], [])), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(R._run({"mods": [], "plan": True}, result), 1)
        self.assertEqual(result["doc"]["mods"][0]["slug"], "witch")
        self.assertEqual(result["doc"]["mods"][0]["state"], "failed")
        self.assertEqual(result["doc"]["plan"], {"vanilla": [], "games": []})


class NothingToFilm(unittest.TestCase):
    def test_a_run_whose_every_mod_fails_the_plan_still_writes_its_report(self):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        failed = [({"slug": "witch"}, "witch: a scenario is not found")]
        with patch.object(R.gamepaths, "build", lambda: "6913"), patch.dict(os.environ), \
                patch.object(R, "mods_to_reprove", lambda: (["mod.toml"], {"installed": "6913"})), \
                patch.object(R, "plan", lambda *a, **k: (failed, [], [], [])), contextlib.redirect_stdout(io.StringIO()):
            os.environ.pop("MAGICIAN_GAME_HOLDER", None)
            self.assertEqual(R._run({"mods": [], "out": d}), 1)
        report = [f for f in os.listdir(d) if f.endswith(".json")]
        with open(os.path.join(d, report[0]), encoding="utf-8") as f:
            self.assertEqual(json.load(f)["mods"][0]["state"], "failed")


if __name__ == "__main__":
    unittest.main()
