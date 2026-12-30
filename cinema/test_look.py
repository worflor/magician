"""Tests for look.py's own part (shots in, words and shot lines out), offline: python test_look.py

What a camera sees is worked out by `magician sight` and tested in crates/sight; here a fake one answers."""
import contextlib
import io
import json
import math
import os
import shutil
import sys
import tempfile
import tomllib
import unittest
from types import SimpleNamespace
from unittest.mock import patch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "ingame"))
import look as L  # noqa: E402
import replay as R  # noqa: E402
import takes  # noqa: E402


class Actor:
    """Somebody who walks along x and looks along `yaw`."""

    def __init__(self, yaw=30.0, x=0.0, speed=0.0):
        self.way, self.x, self.speed, self.yaw, self.pitch = yaw, x, speed, [yaw, yaw], [350.0, 350.0]

    def at(self, tick):
        return self.x + self.speed * tick / 64, 50.0, 8.0, 100, True

    def heading(self, tick):
        return self.way

    def span(self):
        return 0, 6400

    def _index(self, tick):
        return 0, 0.0


class Tracks:
    map, total_ticks = "maps/somewhere.vpk", 6400

    def __init__(self, **actors):
        self.actors = actors or {"Haze#0": Actor()}

    def get(self, name):
        return self.actors[name if "#" in name else name + "#0"]

    def names(self):
        return list(self.actors)


def take(tracks=None):
    t = L.Take.__new__(L.Take)
    t.path, t.tr, t.w0, t.beats = "somewhere/t.dem", tracks or Tracks(), 0.0, {"dash": (10.0, 4.0)}
    t.names, t.actor = t.tr.names(), t.tr.names()[0]
    t.chosen, t.said = False, set()
    return t


def review(seen=1.0, wrong=(), **o):
    return dict({"seen": seen, "worst": seen, "hidden_for": 0.0, "people": 1.0, "wrong": list(wrong), "looks": []}, **o)


def film(flaws=(), camera="there", **o):
    return dict({"camera": camera, "flaws": list(flaws)}, **o)


def flaw(kind, says="x"):
    return {"kind": kind, "says": says, "from": 1.0, "to": 2.0, "look_at": 4.0, "share": 0.4, "place": [0.1, 0.1, 0.5, 0.5]}


class Lines(unittest.TestCase):
    def test_a_found_place_written_as_a_line_puts_the_camera_back_there(self):
        for heading in (0.0, 30.0, -140.0):
            tr = Tracks(**{"Haze#0": Actor(yaw=heading, x=700)})
            for cam in ([600.0, 120.0, 90.0, 12.0, -35.0], [760.0, -40.0, 30.0, -8.0, 200.0], [610.0, 50.0, 70.0, 0.0, 0.0]):
                line = L.shot_line("near", {"beat": "dash", "at": "0.5", "dist": "9", "pos": "1,2,3", "see": "all"}, {"half"}, cam, (700, 50, 8), heading)
                (name, k, flags), = R.read_shots(line)
                self.assertEqual((name, flags, k["beat"], k["at"], k["see"]), ("near", {"half"}, "dash", "0.5", "all"))
                x, y, z, pitch, yaw = R.camera(k, tr, 640, 672, "Haze#0")
                self.assertLess(math.dist((x, y, z), cam[:3]), 1.0, line)
                self.assertLess(abs(pitch - cam[3]), 0.7, line)
                self.assertLess(abs(L.turn(yaw - cam[4])), 0.2, line)

    def test_a_move_turns_the_short_way_and_keeps_its_ends(self):
        # test_scene.py plays such a scene
        path = [{"t": i * 0.2, "cam": [i, 2 * i, 60, 5, a]} for i, a in enumerate([170, 175, 179, -178, -170] * 4)]
        keys = tomllib.loads(L.move_scene("hero shot/1", "t.dem", 700, 3.8, path))["shot"][0]["camera"]["keys"]
        self.assertEqual([k["t"] for k in keys], [round(i * 0.2, 6) for i in range(20)], "every moment that was judged")
        turns = [abs(b["ang"][1] - a["ang"][1]) for a, b in zip(keys, keys[1:])]
        self.assertLess(max(turns), 30, "over the back of the compass the short way")

    def test_a_live_cut_is_kept_in_the_scene(self):
        path = [{"t": 0.0, "cam": [0, 0, 60, 10, 170]},
                {"t": 0.5, "cam": [10, 0, 60, 10, 175]},
                {"t": 1.0, "cam": [300, 200, 100, 15, -10], "cut": True},
                {"t": 1.5, "cam": [310, 200, 100, 15, -5]}]
        keys = tomllib.loads(L.move_scene("live", "t.dem", 700, 1.5, path))["shot"][0]["camera"]["keys"]
        self.assertNotIn("cut", keys[0])
        self.assertNotIn("cut", keys[1])
        self.assertTrue(keys[2].get("cut"))
        self.assertEqual(keys[2]["ang"][1], -10, "a cut starts its own yaw instead of unwrapping across the cut")
        self.assertEqual(keys[3]["ang"][1], -5)

    def test_the_bad_line_stays_as_a_comment(self):
        text = "# mine\nclose  beat=dash dist=60\nwide beat=dash dist=200\n"
        self.assertEqual(L.fixed(text, {"close": "close beat=dash dist=90", "wide": None}),
                         "# mine\n# was: close  beat=dash dist=60\nclose beat=dash dist=90\nwide beat=dash dist=200\n")

    def test_a_retake_never_takes_a_films_name(self):
        self.assertEqual(L.again("face", {"face"}), "face_2")
        self.assertEqual(L.again("face", {"face", "face_2", "face_3"}), "face_4")


PLAN = """# a stage
home near 100 200 20 30 54
beat toss 5 : 0.5:e
home 100 200 20 4 64
beat dash 4 : 0:+w 1:-w
home 900 900 0 0 0
home
"""


class Homes(unittest.TestCase):
    def test_every_home_on_the_spot_goes_with_it(self):
        self.assertEqual(L.first_home(PLAN), (True, [100, 200, 20, 30, 54]))
        self.assertEqual((L.first_home("wait 3\nhome 1 2 3 4 5\n"), L.first_home("wait 3\n")), ((False, [1, 2, 3, 4, 5]), None))
        out = L.moved_home(PLAN, [300.04, 400, 8], 170)
        self.assertIn("# was: home near 100 200 20 30 54\nhome 300 400 8 30 170\n", out)
        self.assertIn("home 300 400 8 4 -180\n", out, "ten degrees round from the first, as it was, and its own pitch")
        self.assertIn("\nhome 900 900 0 0 0\nhome\n", out, "another spot stays")
        self.assertEqual([s[0] for s in takes.parse_plan(out, "stage")], [s[0] for s in takes.parse_plan(PLAN, "stage")])

    def ask(self, where, found, vols=(), **o):
        import walk
        asked = []

        def run(cmd, input=None, **_):
            if "heroes" in cmd:
                return SimpleNamespace(returncode=0, stdout=json.dumps({"heroes": [{"key": "hero_haze", "name": "Haze"}]}), stderr="")
            asked.append(json.loads(input))
            return SimpleNamespace(returncode=0, stdout=json.dumps({"notes": [], "shots": [], "home": {"typed": self.place([0, 0, 0], 0.4), "found": found}}), stderr="")
        said = io.StringIO()
        with patch("subprocess.run", run), patch.object(walk, "volumes", lambda _: list(vols)), patch.object(walk, "speeds", lambda hero=None: (200.0, 300.0, 400.0)), \
                contextlib.redirect_stdout(said):
            rc = L.home([where], dict({"paks": [], "regions": {}, "actor": "Haze", "map": "town"}, **o))
        return rc, said.getvalue(), asked[0]

    @staticmethod
    def place(at, open_, fits=True, yaw=0.0):
        return {"at": at, "yaw": yaw, "open": open_, "front": open_, "along": 1.0, "room": 100, "fits": fits}

    def test_a_better_place_is_said_and_written(self):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        plan, fix = os.path.join(d, "a.stage"), os.path.join(d, "b.stage")
        with open(plan, "w", encoding="utf-8") as f:
            f.write(PLAN)
        rc, said, q = self.ask(plan, [self.place([300, 400, 8], 1.0, yaw=90.0)], fix=fix)
        self.assertEqual((rc, q["home"]["near"]), (1, [100, 200, 20, 54]))
        self.assertEqual([p[-1] for p in q["home"]["paths"]], [[300.0, 0.0, 0.0]], "a second at a sprint, the way they face")
        self.assertIn("home 300 400 8 30 90", said)
        with open(fix, encoding="utf-8") as f:
            self.assertIn("home 300 400 8 30 90\n", f.read())
        # as good where it is: the plan is written as it was
        rc, said, _ = self.ask(plan, [self.place([300, 400, 8], 0.45)], fix=fix)
        self.assertEqual((rc, "as good a place as any" in said), (0, True))
        with open(fix, encoding="utf-8") as f:
            self.assertEqual(f.read(), PLAN)

    def test_a_place_the_plan_would_walk_into_a_teleporter_from_is_passed_over(self):
        import walk
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        plan = os.path.join(d, "a.stage")
        with open(plan, "w", encoding="utf-8") as f:
            f.write(PLAN)
        booth = walk.Volume("a teleporter", "trigger_teleport", [500, 400, 0], 0, [-40, -40, -10], [40, 40, 200])
        rc, said, _ = self.ask(plan, [self.place([300, 400, 8], 1.0), self.place([300, 900, 8], 0.9)], vols=[booth])
        self.assertEqual((rc, "home 300 900" in said, "home 300 400" in said), (1, True, False), said)

    def test_a_typed_place_needs_a_hero_and_a_map(self):
        rc, said, q = self.ask("10,20,30,5,90", [])
        self.assertEqual((rc, q["home"]["near"], "nowhere near it" in said), (0, [10, 20, 30, 90], True))
        for o in ({"actor": None}, {"map": None}, {"size": "huge"}):
            with self.assertRaises(L.LookError):
                self.ask("10,20,30", [], **o)

    def test_cramped_floor_with_an_open_yard_nearby_counts_as_better(self):
        cramped = {"at": [0, 0, 0], "yaw": 0, "open": 0.92, "front": 1.0, "along": 1.0, "room": 72, "fits": True}
        open_yard = {"at": [192, 0, 0], "yaw": 0, "open": 1.0, "front": 1.0, "along": 1.0, "room": 216, "fits": True}
        same_room = {"at": [192, 0, 0], "yaw": 0, "open": 0.96, "front": 1.0, "along": 1.0, "room": 72, "fits": True}
        self.assertTrue(L.better(cramped, open_yard))
        self.assertFalse(L.better(cramped, same_room))


class Server(unittest.TestCase):
    """A run of the game's own server as a take."""

    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d)
        node = "m_CBodyComponent.m_skeletonInstance."
        still = [0, 0, 0, 1, 0, 0, 0, 1]
        here = {node + "m_vecAbsOrigin": [100, 0, 8], node + "m_angAbsRotation": [0, 90, 0], "m_lifeState": 0, node + "m_modelState.m_ModelName": "models/lash.vmdl"}
        self.rows = [{"tick": 1, "world": True, "map": "somewhere"},
                     {"tick": 4, "time": 1.0, "new": {"7": {"name": ""}, "9": {"name": "hero_lash"}}, "set": {"7": dict(here, m_iTeamNum=3), "9": dict(here, m_iTeamNum=2, bones=still)}},
                     {"tick": 5, "time": 1.02, "new": {"7": {"name": "hero_haze"}}, "set": {"7": {node + "m_vecAbsOrigin": [300, 0, 8]}}},
                     {"tick": 5, "mark": "big one"},
                     {"tick": 8, "time": 1.06, "set": {"9": {"bones": [5, *still[1:]]}}},
                     {"tick": 69, "time": 2.0, "gone": [7]}]
        self.write()

    def write(self, tail=""):
        with open(os.path.join(self.d, "ticks.jsonl"), "w", encoding="utf-8") as f:
            f.write("".join(json.dumps(r) + "\n" for r in self.rows) + tail)

    def read(self):
        import track
        return track.ServerTracks(self.d, {"hero_lash": "Lash"})

    def test_who_where_and_when(self):
        self.write('{"tick": 70, "ti')
        t = self.read()
        self.assertEqual((t.names(), t.map, t.total_ticks), (["Lash#0", "hero_haze#0"], "somewhere", 69), "half a last line is no line; a hero without a name of its own keeps the game's")
        self.assertEqual(t.beats, {"big_one": (5 / 64, 1.0)})
        self.assertEqual((t.get("Lash").at(30), t.get("Lash").yaw[0], t.models["Lash#0"]), ([100, 0, 8], 90, "models/lash.vmdl"), "what doesn't change is written once, and holds")
        self.assertEqual(t.get("hero_haze").span(), (4, 8), "and is over when they are gone")

    def test_a_pose_is_the_nearest_one_written(self):
        t = self.read()
        self.assertEqual([t.bones("Lash", k)[0] for k in (1, 4, 5.5, 6.5, 8, 60)], [0, 0, 0, 5, 5, 5])
        self.assertIsNone(t.bones("hero_haze", 4), "none was written down")

    def test_it_says_what_is_missing(self):
        import track
        self.rows = [{"tick": 1, "world": True}, {"tick": 2, "did": "echo"}]
        self.write()
        with self.assertRaisesRegex(track.TrackError, "@take"):
            self.read()
        self.write("nonsense\n")
        with self.assertRaisesRegex(track.TrackError, "not the record"):
            self.read()

    def test_the_question_has_the_poses_unless_a_clip_is_named(self):
        import track
        asked = []

        def run(args, input=None, **o):
            asked.append(json.loads(input))
            return SimpleNamespace(returncode=0, stdout=json.dumps({"notes": [], "shots": [{}]}), stderr="")
        with patch.object(track, "heroes", return_value={"hero_lash": "Lash"}), patch.object(L.subprocess, "run", run):
            t = L.Take(self.d, None, "auto", "Lash")
            self.assertEqual(t.beats["big_one"][1], 1.0)
            s = {"name": "a", "see": "all", "actor": "Lash#0", "samples": [(0.0, 8, None)]}
            L.ask(t, [s], {"paks": []})
            L.ask(t, [s], {"paks": [], "clip": "x"})
        self.assertEqual((asked[0]["cast"][0]["model"], asked[0]["shots"][0]["samples"][0]["bones"][0][0]), ("models/lash.vmdl", 5))
        self.assertEqual([c.get("team") for c in asked[0]["cast"]], [2, 3])
        self.assertIsNone(asked[0]["shots"][0]["samples"][0]["bones"][1])
        self.assertNotIn("bones", asked[1]["shots"][0]["samples"][0])


class Late(Actor):
    """Somebody who joins at tick 3200."""

    def span(self):
        return 3200, 6400


class Somebody(unittest.TestCase):
    def test_a_shot_that_names_nobody_is_of_somebody_who_is_there(self):
        t = take(Tracks(**{"Bebop#0": Late(), "Lash#0": Actor()}))
        noted = io.StringIO()
        with contextlib.redirect_stderr(noted):
            self.assertEqual((t.somebody(640, 1280), t.somebody(640, 1280), t.somebody(4000, 4600)), ("Lash#0", "Lash#0", "Bebop#0"))
        self.assertEqual(noted.getvalue().count("this is of Lash#0"), 1)
        t.chosen = True
        self.assertEqual(t.somebody(640, 1280), "Bebop#0")
        with self.assertRaisesRegex(L.LookError, r"Bebop#0 isn't in the take at tick 640 \(it has them from 3200 to 6400\). There then: Lash#0"):
            t.there("Bebop#0", 640)


class Words(unittest.TestCase):
    def test_a_take_that_does_not_read_is_one_line_and_exit_2(self):
        def main(error):
            err = io.StringIO()
            with patch.dict(L.VERBS, {"check": lambda a, o: (_ for _ in ()).throw(error)}), contextlib.redirect_stderr(err):
                return L.main(["check", "x.txt"]), err.getvalue()
        Invalid = type("InvalidDemoError", (Exception,), {"__module__": "_boon"})
        for error, said in ((L.R.T.TrackError("no such take"), "no such take"), (Invalid("bad magic"), "does not read")):
            code, err = main(error)
            self.assertEqual(code, 2)
            self.assertIn(said, err)
            self.assertEqual(err.count("\n"), 1, err)
        with self.assertRaises(KeyError):     # a bug here is not a bad take
            main(KeyError("x"))

    def test_regions(self):
        got = L.regions({"regions": {"a": "x|y", "b": {"see": "z", "keep": "dark"}}})
        self.assertEqual(got, {"a": {"see": "x|y", "keep": None}, "b": {"see": "z", "keep": "dark"}})
        self.assertEqual(L.target_of("b", got), "z")
        self.assertEqual(L.target_of("ahead,30,160", got), "ahead 30 160")
        for bad in ({"a": 3}, {"a": {"keep": "dark"}}, {"a": {"see": "x", "keep": "bright"}}):
            with self.assertRaises(L.LookError):
                L.regions({"regions": bad})

    def test_how_a_shot_wants_to_be_found(self):
        self.assertEqual(L.wish({"from": "left", "size": "close"}), {"from": [90, 30], "scale": 0.45})
        self.assertEqual(L.wish({"size": "80"}), {"tall": [80.0]})
        for bad in ({"from": "above"}, {"size": "big"}):
            with self.assertRaises(L.LookError):
                L.wish(bad)

    def test_moments_hold_both_ends(self):
        for dur in (0.05, 0.2, 3.2, 90):
            m = L.moments(dur)
            self.assertEqual((m[0], m[-1]), (0, dur))
            self.assertLessEqual(len(m), 61)

    def test_options(self):
        self.assertEqual(L.options(["shots.txt", "--json", "--pak", "a", "--pak", "b", "--name", "x"]),
                         (["shots.txt"], {"mod": [], "pak": ["a", "b"], "json": True, "name": "x"}))
        for bad in (["--what"], ["--take"]):
            with self.assertRaises(L.LookError):
                L.options(bad)


class Verdicts(unittest.TestCase):
    """What a retake can cure is kept apart from what is wrong with the mod and from what the film can't settle."""

    def test_a_good_film(self):
        self.assertEqual(L.judged({"see": "all", "typed": review(), "film": film()}), ([], [], []))

    def test_the_matte_overrules_the_forecast_on_what_is_hidden(self):
        blocked = review(0.3, ["behind a wall all the way through", "Haze#1 stands in front and fills up to 30% of the picture"])
        retake, _, _ = L.judged({"see": "hat", "typed": blocked, "film": film(shown=0.95, shown_worst=0.9, hidden_for=0.0)})
        self.assertEqual(len(retake), 1)
        self.assertIn(" in front ", retake[0])
        retake, _, _ = L.judged({"see": "hat", "typed": review(), "film": film(shown=0.4, shown_worst=0.0, hidden_for=0.5)})
        self.assertIn("hat showed 40%", retake[0])
        self.assertEqual(len(L.judged({"see": "hat", "typed": blocked, "film": film()})[0]), 2, "no matte: the forecast's word")

    def test_who_has_to_put_it_right(self):
        a = {"see": "all", "typed": review(), "film": film([flaw("looms"), flaw("blinks"), flaw("lit")], camera="can't tell")}
        retake, mod, unsure = L.judged(a)
        self.assertEqual((len(retake), len(mod), len(unsure)), (1, 2, 1))
        # what looms in a pak with a texture missing is the pak's: no place would be better
        a["film"]["flaws"].append(flaw("error checkers"))
        retake, mod, _ = L.judged(a)
        self.assertEqual((len(retake), len(mod)), (0, 4))

    def test_a_film_that_stands_still_is_filmed_again_from_the_same_place(self):
        a = {"see": "all", "typed": review(), "film": film(stuck=[[5.0, 5.5], [6.0, 7.0]], began=1.0)}
        retake, _, unsure = L.judged(a)
        self.assertIn("stands still 2 times, 1.5 s in all", retake[0])
        self.assertEqual(unsure, [])
        self.assertTrue(L.as_it_is(a))
        # where the place was wrong too, it gets the better place
        self.assertFalse(L.as_it_is(dict(a, typed=review(0.1, ["behind a wall"]))))
        self.assertFalse(L.as_it_is({"typed": review(), "film": film(stuck=[])}))

    def test_a_film_with_no_beginning_says_its_times_are_loose(self):
        _, _, unsure = L.judged({"see": "all", "typed": review(), "film": film(began=None, stuck=[], matte_read=False)})
        self.assertEqual(len(unsure), 2)
        self.assertIn("began to run", unsure[0])
        self.assertIn("matte", unsure[1])

    def test_a_dark_region_is_said_once_with_the_films_that_could_tell(self):
        a = {"name": "far", "film": film(dark=[{"name": "mirror", "told": False, "why": "too small"}])}
        b, c = ({"name": n, "film": film(dark=[{"name": "mirror", "told": True, "lit": k}])} for n, k in (("near", 0), ("nearer", 2)))
        self.assertEqual(L.kept_dark([a, b]), ["mirror: watched in near: it stayed dark (1 other film can't tell)"])
        self.assertEqual(L.kept_dark([b, c]), ["mirror: watched in near, nearer: it lit up in nearer"])
        self.assertEqual(L.kept_dark([a]), ["can't tell whether mirror stayed dark: no film here shows it well enough (far: too small)"])
        self.assertEqual(L.kept_dark([{"name": "x", "film": film()}]), [])


class Asked(unittest.TestCase):
    """The verbs, with a `magician sight` that answers from a list."""

    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)
        self.shots = os.path.join(self.d, "shots.txt")
        with open(self.shots, "w", encoding="utf-8") as f:
            f.write("good beat=dash dur=1\nbad beat=dash dur=1 bear=h+90 dist=100\nworse beat=dash dur=1 see=hat\nlast beat=dash dur=1\n")
        self.asked = []

    def go(self, verb, args, answers, **o):
        """(exit code, what it printed). `answers`: shot name -> its answer; a shot to be found gets one place."""
        def run(cmd, input=None, **_):
            if "sight" not in cmd:
                return SimpleNamespace(returncode=0, stdout="1920,1080,60/1\n", stderr="")
            q = json.loads(input)
            self.asked.append(q)
            out = []
            for s in q["shots"]:
                a = dict({"name": s["name"], "see": s["see"], "typed": review()}, **answers.get(s["name"], {}))
                if s["find"] and "found" not in a:
                    a["found"] = [dict(review(), lovely=0.6, moves=False, path=[{"t": 0, "cam": [100, 50, 60, 5, 180]}], picked_over_typed=0.7)]
                if "film" not in s:
                    a.pop("film", None)
                if s.get("still") and s["find"]:
                    a.pop("typed")
                out.append(a)
            return SimpleNamespace(returncode=0, stdout=json.dumps({"notes": [], "shots": out}), stderr="")
        said = io.StringIO()
        with patch.object(L.subprocess, "run", run), patch.object(L, "opened", lambda _: take(Tracks(**{"Haze#0": Actor(), "Lash#0": Actor(x=300)}))), \
                contextlib.redirect_stdout(said):
            rc = getattr(L, verb)(args, dict({"paks": [], "regions": {}}, **o))
        return rc, said.getvalue()

    def test_check_looks_for_another_place_only_for_what_is_wrong(self):
        fix = os.path.join(self.d, "fix.txt")
        rc, said = self.go("check", [self.shots], {"bad": {"typed": review(0.2, ["behind a wall"])}}, fix=fix)
        self.assertEqual(rc, 1)
        self.assertEqual([[s["name"] for s in q["shots"]] for q in self.asked], [["good", "bad", "worse", "last"], ["bad"]])
        self.assertEqual(self.asked[0]["cast"][1]["hero"], "Lash")
        self.assertEqual(len(self.asked[0]["shots"][0]["samples"][0]["at"]), 2, "everybody in the take can be in the way")
        with open(fix, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("# was: bad beat=dash dur=1 bear=h+90 dist=100\nbad beat=dash dur=1 bear=h", text)
        self.assertIn("4 shots, 1 that won't show what it is of", said)
        rc, said = self.go("check", [self.shots], {"bad": {"typed": review(0.2, ["behind a wall"])}}, json=True)
        self.assertEqual((rc, json.loads(said)["shots"][1]["name"]), (1, "bad"), "a script gets the same exit code")
        rc, said = self.go("check", [self.shots], {})
        self.assertEqual((rc, "all good" in said), (0, True))

    def test_a_line_with_no_camera_is_given_one(self):
        fix = os.path.join(self.d, "fix.txt")
        rc, said = self.go("check", [self.shots], {}, fix=fix)
        first = self.asked[0]["shots"]
        self.assertEqual([(s["find"], s.get("still"), "cam" in s["samples"][0]) for s in first[:2]], [(True, True, False), (False, None, True)])
        with open(fix, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("# was: good beat=dash dur=1\ngood beat=dash dur=1 bear=h", text)
        self.assertIn("\nbad beat=dash dur=1 bear=h+90 dist=100\n", text, "a camera somebody typed that shows it stays")
        self.assertEqual((rc, "good           all: placed; 100% shows" in said), (0, True), said)
        # nowhere to stand is a shot that won't show it, and its line stays
        rc, said = self.go("check", [self.shots], {"last": {"found": []}}, fix=fix)
        self.assertEqual((rc, "last           all: nowhere round it" in said), (1, True), said)
        # as they are typed: replay.py's own camera is what is judged
        self.go("check", [self.shots], {}, **{"no-find": True})
        self.assertTrue(all("cam" in s["samples"][0] and not s["find"] for s in self.asked[-1]["shots"]))

    def test_a_shot_can_say_how_they_are_held_in_it(self):
        with open(self.shots, "w", encoding="utf-8") as f:
            f.write("up beat=dash dur=1\ndown beat=dash dur=1 clip=sleep_idle@2.5\nagain beat=dash dur=1\n")
        fix = os.path.join(self.d, "fix.txt")
        _, said = self.go("check", [self.shots], {}, fix=fix)
        self.assertEqual([([s["name"] for s in q["shots"]], q["cast"][0].get("clip"), q["cast"][0].get("clip_at"), q["cast"][1].get("clip")) for q in self.asked],
                         [(["up", "again"], None, None, None), (["down"], "sleep_idle", 2.5, None)], "a question for each pose")
        self.assertNotIn("clip", self.asked[1]["shots"][0])
        self.assertLess(said.index("down "), said.index("again "), "told in the list's own order")
        with open(fix, encoding="utf-8") as f:
            self.assertIn("\ndown beat=dash dur=1 clip=sleep_idle@2.5 bear=h", f.read(), "and it goes with the line")

    def test_a_shot_list_gets_a_still_where_a_move_does_better(self):
        fix = os.path.join(self.d, "fix.txt")
        place = lambda y, moves, seen, wrong=(): dict(review(seen, wrong), lovely=0.6, moves=moves, path=[{"t": t, "cam": [100, y, 60, 5, 180]} for t in range(1 + moves)])   # noqa: E731
        bad = {"typed": review(0.2, ["behind a wall", "too far"]), "found": [place(50, True, 0.99), place(-50, False, 0.8, ["it is far"])]}
        with contextlib.chdir(self.d):
            _, said = self.go("check", [self.shots], {"bad": bad}, fix=fix)
        self.assertIn("or, standing still: 80% shows", said)
        with open(fix, encoding="utf-8") as f:
            self.assertIn("\nbad beat=dash dur=1 bear=h", f.read().replace("# was: bad", ""))

    def test_cover_gives_numbered_stills_and_how_much_they_show(self):
        place = lambda y: dict(review(), lovely=0.6, moves=False, path=[{"t": 0, "cam": [100, y, 60, 5, 180]}])   # noqa: E731
        rc, said = self.go("cover", ["changed"], {"found": {"found": [place(50), place(-50)], "shown": [0.7, 0.96], "never": 0.05}}, beat="dash", dur="1")
        s = self.asked[0]["shots"][0]
        self.assertEqual((rc, s["cover"], s["see"], s["count"]), (0, True, "changed", 6))
        lines = said.splitlines()
        self.assertEqual((lines[0], lines[2], lines[4]), ("70% of it shown", "96% of it shown with this one too", "5% of it no camera round it sees"))
        self.assertTrue(lines[1].strip().startswith("found_1 ") and lines[3].strip().startswith("found_2 "), said)
        self.assertEqual(self.go("cover", ["changed"], {"found": {"found": [], "shown": [], "never": 1.0}}, beat="dash")[0], 1)
        with self.assertRaises(L.LookError):
            self.go("cover", ["changed"], {})

    def seen(self, answers, films=("good", "bad", "worse"), **o):
        d = os.path.join(self.d, "film")
        os.makedirs(d, exist_ok=True)
        for n in films:
            open(os.path.join(d, n + ".mkv"), "w").close()
        self.asked.clear()
        return self.go("seen", [self.shots, d], {n: dict({"film": film()}, **a) for n, a in dict({f: {} for f in films}, **answers).items()}, **o)

    def test_a_scenes_shots_are_of_who_their_cameras_go_by_and_its_films_are_found(self):
        path = os.path.join(self.d, "s.json")
        orbit = {"type": "orbit", "radius": 90, "height": 40, "from": 0, "to": 40}
        with open(path, "w", encoding="utf-8") as f:
            json.dump({"scene": {"name": "s", "take": "main.dem", "fps": 32}, "takes": {"b": "other.dem"}, "actors": {"him": "Lash#0"}, "shot": [
                {"name": "his", "tick": 640, "length": 1.0, "camera": dict(orbit, actor="him"), "see": "hat"},
                {"name": "zoomed", "tick": 640, "length": 1.0, "zoom": 2.0, "camera": dict(orbit, actor="Haze")},
                {"name": "place", "tick": 640, "length": 1.0, "camera": {"type": "fixed", "pos": [100, 0, 60], "ang": [0, 180]}},
                {"name": "title", "length": 1.0, "card": {"title": "x"}},
                {"name": "far", "take": "b", "tick": 640, "length": 1.0, "camera": {"type": "fixed", "pos": [0, 0, 0], "ang": [0, 0]}}]}, f)
        films = os.path.join(self.d, "films")
        for n in ("his", "zoomed"):
            os.makedirs(os.path.join(films, "shots", n))
            open(os.path.join(films, "shots", n, "shot.mkv"), "w").close()
        import scene
        noted = io.StringIO()
        smooth = lambda s, tick, n: list(s.at(tick)[:3])   # noqa: E731
        with patch.object(scene.Scene, "take_path", lambda s, key="main": os.path.join("somewhere", "t.dem" if key == "main" else "u.dem")), \
                patch.object(scene.Scene, "tracks_for", lambda s, key: s._tracks.get(key) or Tracks()), patch.object(Actor, "smooth", smooth, create=True), contextlib.redirect_stderr(noted):
            rc, said = self.go("check", [path], {}, take="x")
            asked = {s["name"]: s for q in self.asked for s in q["shots"]}
            who = {s["name"]: q["cast"][0]["name"] for q in self.asked for s in q["shots"]}
            self.assertEqual((rc, who), (0, {"his": "Lash#0", "zoomed": "Haze#0", "place": "Haze#0"}))
            self.assertEqual((asked["his"]["see"], asked["zoomed"]["see"], asked["zoomed"]["samples"][0]["cam"][5]), ("hat", "all", 2.0))
            self.assertIn("far: of another take, so look at it with --take other.dem", noted.getvalue())
            self.asked.clear()
            rc, said = self.go("seen", [path, films], {"his": {"film": film(stuck=[[0.2, 0.8]])}, "zoomed": {"film": film()}}, take="x")
        got = {s["name"]: s for q in self.asked for s in q["shots"]}
        self.assertEqual((rc, sorted(got)), (1, ["his", "zoomed"]))
        f = got["zoomed"]["film"]
        self.assertEqual((f["zero"], f["speed"], "warm" in f, os.path.basename(os.path.dirname(f["file"]))), (0.0, 1.0, False, "zoomed"))
        self.assertEqual(got["zoomed"]["samples"][0]["cam"][5], 1.0, "the zoom is a crop the encode makes")
        self.assertIn("render it again as it is (film.py render ... --shots his)", said)
        self.assertIn("not filmed: place", said)

    def test_two_films_are_the_same_or_say_where_they_part(self):
        def at(t, on, off, chance=0.0, own=(0, 0), size=0.02):
            return {"t": t, "size": size, "look_at": [4.0 + t, 4.5 + t], "on": on, "off": off, "chance": chance, "own": own, "place": [0.4, 0.4, 0.5, 0.6]}

        def says(*m):
            return L.apart({"read": True, "moments": list(m)})
        self.assertEqual(says(at(0, 0, 0), at(1, 0.01, 0), at(2, 0, 0.0004)), (False, "the same on the hero at the 3 moments they can be judged at", None))
        d, words, look = says(at(0, 0, 0), at(1, 0.4, 0.02), at(2, 0.1, 0), at(3, 0, 0), at(4, 1.0, 0, size=0.0006))
        self.assertTrue(d)
        self.assertIn("differs at 2 of the 4 moments they can be judged at, by 40% of them at most (1.0 s in); round them, up to 2.0%", words)
        self.assertEqual(look["t"], 1)
        # a sign that changed in the street
        d, words, look = says(at(0, 0, 0), at(1, 0, 0.05))
        self.assertEqual((d, look["t"]), (True, 1))
        self.assertIn("round them, up to 5.0%", words)
        # as measured: a skin against itself, and no skin, a moment into a burst of sparks
        self.assertFalse(says(at(2.0, 0.06, 0.0003, 0.18, (0.29, 0.0013)), at(2.6, 0, 0.006, 0, (0, 0.0088)))[0])
        self.assertTrue(says(at(2.0, 0.12, 0.0004, 0.18, (0.29, 0.0013)))[0])
        # behind sparks nothing is said of them, and with nothing else to go by nothing at all
        d, words, look = says(at(0, 0, 0), at(1, 0.9, 0, chance=0.8))
        self.assertEqual((d, look), (False, None))
        self.assertIn("at 1 they are behind", words)
        self.assertIsNone(says(at(1, 0.9, 0, chance=0.8))[0])
        self.assertIn("never in the picture, or too small", says(at(1, 1.0, 0, size=0.001))[1])
        # two films can't tell a change from chance, and it says so
        self.assertIn("--again", says(at(1, 0.9, 0, None, None))[1])
        self.assertNotIn("--again", says(at(1, 0, 0, None, None))[1])
        self.assertEqual(L.apart({"read": False})[0], None)

    def test_compare_answers_with_its_exit_code(self):
        with tempfile.TemporaryDirectory() as d:
            one, other = os.path.join(d, "a"), os.path.join(d, "b")
            os.makedirs(one)
            os.makedirs(other)
            for folder in (one, other):
                open(os.path.join(folder, "s.mkv"), "w").close()
            open(os.path.join(one, "only.mkv"), "w").close()
            asked = []

            def answered(on):
                def ask(take, q, o):
                    asked.extend(q)
                    m = [{"t": 0, "size": 0.1, "look_at": [4, 4], "on": on or 0, "off": 0, "chance": None, "place": [0, 0, 1, 1]}]
                    return [{"name": "s", "film": {"camera": "there", "against": {"read": on is not None, "moments": m}}} for _ in q]
                return ask
            shots = [{"ask": {"name": n}, "line": (n, {})} for n in ("s", "only")]
            for on, code in ((0.0, 0), (0.5, 1), (None, 4)):
                with patch.object(L, "opened", lambda o: SimpleNamespace(path="t.dem")), patch.object(L, "listed", lambda *a: [dict(s, ask=dict(s["ask"])) for s in shots]), \
                        patch.object(L, "probe", lambda p: (1920, 1080, 30.0)), patch.object(L, "ask", answered(on)), contextlib.redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(L.compare(["shots.txt", one, other], {}), code)
                self.assertIn("not filmed in both: only", out.getvalue())
            self.assertEqual(asked[0]["film"]["against"], os.path.abspath(os.path.join(other, "s.mkv")))
            self.assertNotIn("twin", asked[0]["film"])
            with patch.object(L, "opened", lambda o: SimpleNamespace(path="t.dem")), patch.object(L, "listed", lambda *a: [dict(shots[0], ask={"name": "s"})]), \
                    patch.object(L, "probe", lambda p: (1920, 1080, 30.0)), patch.object(L, "ask", answered(0.0)), contextlib.redirect_stdout(io.StringIO()):
                L.compare(["shots.txt", one, other], {"again": one})
            self.assertEqual(asked[-1]["film"]["twin"], os.path.abspath(os.path.join(one, "s.mkv")))
            for wrong in ((["shots.txt", one], {}), (["shots.txt", one, other], {"again": os.path.join(d, "none")})):
                with self.assertRaises(L.LookError):
                    L.compare(*wrong)

    def test_seen_proposes_retakes_inside_the_budget_and_keeps_the_first_films(self):
        fix = os.path.join(self.d, "again.txt")
        answers = {"bad": {"film": film([flaw("looms")])}, "worse": {"typed": review(0.1, ["behind a wall", "a speck"])}}
        rc, said = self.seen(answers, fix=fix, retakes="1")
        self.assertEqual(rc, 1)
        self.assertIn("over the budget", said)
        self.assertIn("not filmed: last", said)
        with open(fix, encoding="utf-8") as f:
            self.assertEqual([ln.split()[0] for ln in f.read().splitlines()], ["worse_2"], "the one that shows least")
        rc, said = self.seen(answers, fix=fix)
        with open(fix, encoding="utf-8") as f:
            self.assertEqual([ln.split()[0] for ln in f.read().splitlines()], ["bad_2", "worse_2"])
        # what loomed isn't in the forecast, so another side is looked from
        bad = next(s for q in self.asked for s in q["shots"] if s["name"] == "bad" and s["find"])
        self.assertAlmostEqual(abs(L.turn(bad["from"][0] - 90)), 100, delta=1)
        self.assertNotIn("film", bad)

    def test_looms_retake_tries_mirror_side_when_first_flip_is_blocked(self):
        fix = os.path.join(self.d, "again.txt")
        alt = dict(review(0.95, []), lovely=0.8, moves=False, path=[{"t": 0, "cam": [160, 50, 60, 5, 290]}], picked_over_typed=0.9)
        d = os.path.join(self.d, "film")
        os.makedirs(d, exist_ok=True)
        for n in ("good", "bad", "worse"):
            open(os.path.join(d, n + ".mkv"), "w").close()
        seen_from = []

        def run(cmd, input=None, **_):
            if "sight" not in cmd:
                return SimpleNamespace(returncode=0, stdout="1920,1080,60/1\n", stderr="")
            q = json.loads(input)
            self.asked.append(q)
            out = []
            for s in q["shots"]:
                if s.get("find") and "from" in s:
                    seen_from.append(round(L.turn(s["from"][0] - 90)))
                    found = [alt] if len(seen_from) == 2 else []
                    out.append({"name": s["name"], "see": s["see"], "typed": review(0.8, []), "found": found})
                elif s["name"] == "bad":
                    out.append({"name": s["name"], "see": s["see"], "typed": review(0.8, []), "film": film([flaw("looms")])})
                else:
                    out.append({"name": s["name"], "see": s["see"], "typed": review(), "film": film()})
            return SimpleNamespace(returncode=0, stdout=json.dumps({"notes": [], "shots": out}), stderr="")

        said = io.StringIO()
        with patch.object(L.subprocess, "run", run), patch.object(L, "opened", lambda _: take(Tracks(**{"Haze#0": Actor(), "Lash#0": Actor(x=300)}))), \
                contextlib.redirect_stdout(said):
            rc = L.seen([self.shots, d], {"paks": [], "regions": {}, "fix": fix, "retakes": "2"})
        self.assertEqual(rc, 1)
        with open(fix, encoding="utf-8") as f:
            self.assertEqual([ln.split()[0] for ln in f.read().splitlines()], ["bad_2"])
        self.assertEqual(seen_from, [100, -100], "tries +100 then falls back to mirror -100")

    def test_a_shot_nowhere_does_better_for_is_not_filmed_again(self):
        fix = os.path.join(self.d, "again.txt")
        same = dict(review(0.6, ["hidden"]), lovely=0.6, moves=False, path=[{"t": 0, "cam": [100, 50, 60, 5, 180]}], picked_over_typed=0.5)
        # the one that shows least has nowhere better to go: the only retake is the other's
        answers = {"worse": {"typed": review(0.55, ["hidden"]), "found": [same]}, "bad": {"typed": review(0.8, ["hidden"])}}
        rc, said = self.seen(answers, fix=fix, retakes="1")
        self.assertEqual((rc, "no place round it does better" in said, "over the budget" in said), (1, True, False), said)
        with open(fix, encoding="utf-8") as f:
            self.assertEqual([ln.split()[0] for ln in f.read().splitlines()], ["bad_2"])
        os.remove(fix)
        self.seen({"worse": answers["worse"]}, fix=fix)
        self.assertFalse(os.path.exists(fix), "nothing to film")
        # what only the film shows can't be weighed: another place will do, the same one won't
        s = {"ask": {"samples": [(0.0, 0, [100, 50, 60, 5, 180])]}}
        loomed = {"typed": review(), "film": film([flaw("looms")])}
        self.assertFalse(L.worth_filming(s, dict(loomed, found=[same])))
        self.assertTrue(L.worth_filming(s, dict(loomed, found=[dict(same, path=[{"t": 0, "cam": [160, 50, 60, 5, 180]}])])))

    def test_a_count_below_its_lowest_is_refused(self):
        for o in ({"retakes": "-1"}, {"retakes": "two"}):
            with self.assertRaises(L.LookError, msg=o) as e:
                self.seen({}, **o)
            self.assertIn("--retakes is a whole number from 0", str(e.exception))
        with self.assertRaises(L.LookError):
            self.go("check", [self.shots], {}, count="-1")
        rc, said = self.seen({"bad": {"typed": review(0.1, ["behind a wall"])}}, retakes="0")
        self.assertIn("over the budget (--retakes 0)", said)

    def test_a_film_with_no_frame_rate_is_said_so(self):
        with patch.object(L.subprocess, "run", lambda *a, **k: SimpleNamespace(returncode=0, stdout="1920,1080,0/0\n", stderr="")):
            with self.assertRaises(L.LookError) as e:
                L.probe("cut.mkv")
        self.assertIn("frame rate", str(e.exception))

    def test_a_camera_that_was_elsewhere_is_filmed_again_as_it_is(self):
        fix = os.path.join(self.d, "again.txt")
        self.seen({"bad": {"film": film(camera="elsewhere")}}, fix=fix)
        with open(fix, encoding="utf-8") as f:
            self.assertEqual(f.read(), "bad_2 beat=dash dur=1 bear=h+90 dist=100\n")
        self.assertEqual(len(self.asked), 1, "no other place is looked for")

    def test_a_film_that_was_cut_off_is_filmed_again_and_the_others_are_still_judged(self):
        """2026-12-29: the drive filled up during the last of seven films, and none of them was looked at."""
        fix = os.path.join(self.d, "again.txt")
        rc, said = self.seen({"bad": {"film": film(camera="can't tell", ends_early=2.5)}}, fix=fix)
        self.assertEqual(rc, 1)
        self.assertIn("ends 2.5 s of the take before the shot does", said)
        self.assertIn("1 not good", said)
        with open(fix, encoding="utf-8") as f:
            self.assertEqual(f.read(), "bad_2 beat=dash dur=1 bear=h+90 dist=100\n", "from the same place")

    def test_what_is_the_mods_gets_no_retake(self):
        rc, said = self.seen({"good": {"film": film([flaw("lit", "mirror: it must stay dark")])}}, regions={"mirror": {"see": "glass", "keep": "dark"}})
        self.assertEqual(rc, 1)
        self.assertIn("it is the mod's", said)
        self.assertEqual(self.asked[0]["shots"][0]["film"]["dark"], [{"name": "mirror", "see": "glass"}])
        self.assertEqual(self.seen({})[0], 0)

    def test_a_films_clock_is_replays(self):
        self.seen({})
        f = self.asked[0]["shots"][0]["film"]
        self.assertEqual((f["zero"], f["warm"], f["speed"], f["fps"]), (R.OPENS + 1.5 / 0.5, 1.5 / 0.5, 0.5, 60.0))


class Together(unittest.TestCase):
    """What a pass misses that no one shot of it says."""

    def said(self, *shots, see="hat"):
        """`shots`: (bearing, pitch, answer)."""
        tk, asked, answers = take(), [], []
        for i, (b, pitch, a) in enumerate(shots):
            way = math.radians(30.0 + b)     # the actor looks along 30 degrees
            cam = [100 * math.cos(way), 50 + 100 * math.sin(way), 60, pitch, 0]
            asked.append({"ask": {"samples": [(0.0, 0, cam), (1.0, 64, cam)]}, "who": "Haze#0", "said": see})
            answers.append({"name": str(i), "typed": a})
        return L.together(asked, answers, tk)

    def hidden(self, *by, framed=1.0):
        return review(0.1, ["hidden"], hidden_for=1.0, looks=[{"seen": 0.1, "framed": framed, "hidden_by": [{"who": w, "share": s} for w, s in by]}])

    def test_a_pass_that_mostly_misses_it_says_what_was_in_the_way(self):
        bot, out = self.hidden(("Bebop#0", 0.8), ("wall", 0.2)), self.hidden(framed=0.1)
        self.assertEqual(self.said((0, 0, bot), (120, 0, bot), (240, 0, out), (60, 0, review())),
                         ["hat: 3 of its 4 shots don't show it (behind Bebop#0: 2; it is out of the picture: 1)"])
        self.assertEqual(self.said((0, 0, bot), (120, 0, review()), (240, 0, review())), [], "one bad shot is that shot's to say")
        self.assertEqual(self.said((0, 0, bot), (120, 0, bot)), [], "two are no pass")
        self.assertIn("that side of it doesn't show: 2", self.said((0, 0, self.hidden()), (120, 0, self.hidden()), (240, 0, review()))[0])

    def test_a_matte_overrules_the_forecast(self):
        a = dict(typed=self.hidden(("Bebop#0", 0.8)), film={"hidden_for": 0.0})
        self.assertIsNone(L.hides(a))

    def test_a_pass_of_one_side_says_which(self):
        ok = review()
        self.assertEqual(self.said((170, 0, ok), (-170, 0, ok), (180, 0, ok)),
                         ["hat: all 3 shots are from behind, inside 20 degrees: if it has other sides, nothing here shows them"])
        self.assertIn("from the left, inside 1 degrees", self.said(*[(90, 0, ok)] * 3)[0])
        self.assertEqual(self.said((0, 0, ok), (120, 0, ok), (240, 0, ok)), [])
        self.assertEqual(self.said(*[(0, 0, ok)] * 3, see="face"), [], "a face is only ever seen from in front")

    def test_a_pass_from_high_up_says_so(self):
        ok = review()
        self.assertEqual(self.said((0, 70, ok), (120, 65, ok), (240, 5, ok)), ["hat: 2 of its 3 shots look at it from more than 50 degrees above or below"])

    def test_the_narrowest_arc(self):
        self.assertEqual(L.arc([350, 10]), (0.0, 20))
        self.assertEqual(L.arc([90]), (90.0, 0))
        self.assertEqual(L.arc([90, 90, 90]), (90.0, 0))
        self.assertEqual(L.arc([0, 90, 180, 270])[1], 270)

    def test_it_is_advice(self):
        """A pass with a note and no bad shot is a good pass: `check` says it and still exits 0."""
        v = Asked("test_check_looks_for_another_place_only_for_what_is_wrong")
        v.setUp()
        try:
            with open(v.shots, "w", encoding="utf-8") as f:
                f.write("".join(f"{n} beat=dash dur=1 bear=h+90 dist=100\n" for n in ("a", "b", "c")))
            rc, said = v.go("check", [v.shots], {})
            self.assertEqual((rc, "note: all: all 3 shots are from the left" in said, "3 shots, all good" in said), (0, True, True), said)
            rc, said = v.go("check", [v.shots], {}, json=True)
            self.assertEqual((rc, len(json.loads(said)["together"])), (0, 1))
        finally:
            v.doCleanups()


class Views(unittest.TestCase):
    """The stills of a pass."""

    def setUp(self):
        self.v = Asked("test_check_looks_for_another_place_only_for_what_is_wrong")
        self.v.setUp()
        self.addCleanup(self.v.doCleanups)
        os.makedirs(os.path.join(self.v.d, "angles"))
        self.path = os.path.join(self.v.d, "angles", "views.json")
        L.NAMES.update(hero_haze="Haze", hero_bebop="Bebop")

    def of(self, seen, framed, *by, size=0.05):
        return {"typed": review(seen, looks=[{"seen": seen, "framed": framed, "size": size, "hidden_by": [{"who": w, "share": s} for w, s in by]}])}

    def still(self, name, see=None, known=True, bots=()):
        return {"name": name, "see": see, "cam": [100, 0, 60, 0, 180, 1] if known else None, "at": [0, 0, 0, 0] if known else None, "bots": list(bots)}

    def go(self, stills, answers, **o):
        with open(self.path, "w", encoding="utf-8") as f:
            json.dump({"schema": "magician.views/1", "stills": stills}, f)
        return self.v.go("views", [self.path], {f"angles/{k}": a for k, a in answers.items()}, actor="Haze", map="somewhere", **o)

    def test_it_names_the_stills_without_the_hero_in_them(self):
        good, gone, behind = self.of(0.9, 0.95), self.of(0, 0), self.of(0.1, 0.9, ("wall", 0.6), ("Bebop#0", 0.2))
        rc, said = self.go([self.still(n) for n in "abcd"], {"a": good, "b": gone, "c": gone, "d": behind})
        self.assertEqual((rc, said.splitlines()), (0, ["Haze doesn't show in angles/b, angles/c: out of the picture",
                                                       "Haze doesn't show in angles/d: behind wall", "4 stills, 3 that don't show what they are of"]))
        self.assertEqual(self.v.asked[0]["map"], "somewhere")
        self.assertEqual(self.v.asked[0]["shots"][0]["samples"], [{"t": 0.0, "at": [[0, 0, 0, 0]], "cam": [100, 0, 60, 0, 180, 1]}])

    def test_a_close_up_crops_on_purpose(self):
        self.assertIn("1 still, all good", self.go([self.still("a")], {"a": self.of(0.2, 0.22)})[1])
        self.assertIn("1 still, all good", self.go([self.still("a", "pants")], {"a": self.of(0.47, 0.47, size=0.35)})[1])
        self.assertIn("pants doesn't show in angles/a: out of the picture", self.go([self.still("a", "pants")], {"a": self.of(0.3, 0.3, size=0.02)})[1])
        self.assertIn("pants doesn't show in angles/a: behind wall", self.go([self.still("a", "pants")], {"a": self.of(0.1, 0.9, ("wall", 0.8), size=0.3)})[1])

    def test_a_still_nobody_can_place_is_counted_and_not_guessed(self):
        self.assertIn("no still to look at; where the camera was isn't known for 1 more", self.go([self.still("mouse", known=False)], {})[1])
        self.assertEqual(self.v.asked, [], "nothing is asked for nothing")

    def test_a_bot_of_the_same_hero_can_be_who_it_is_of(self):
        bot = {"hero": "hero_haze", "at": [0, 50, 1], "yaw": None}
        self.go([self.still("a", bots=[dict(bot, hero="hero_bebop"), bot])], {"a": self.of(0.9, 0.95)})
        self.assertEqual([[c["name"] for c in q["cast"]] for q in self.v.asked], [["Haze#0", "Haze#1"], ["Haze#1", "Haze#0"]])
        self.assertEqual(self.v.asked[1]["shots"][0]["samples"][0]["at"], [[0, 50, 1, 270.0], [0, 0, 0, 0]], "it faces the player when nobody turned it")

    def test_a_bot_that_walks_about_may_be_who_it_is_of(self):
        bot = {"hero": "hero_haze", "at": None, "yaw": None}
        gone, good = self.of(0, 0), self.of(0.9, 0.95)
        self.assertIn("no still to look at; where the camera was isn't known for 1 more", self.go([self.still("a", bots=[bot])], {"a": gone})[1])
        self.assertIn("1 still, all good", self.go([self.still("a", bots=[bot])], {"a": good})[1])

    def test_a_pass_of_one_part_is_spoken_of_as_one(self):
        rc, said = self.go([self.still(n, "hat") for n in "abc"], {n: self.of(0.9, 0.95) for n in "abc"}, json=True)
        got = json.loads(said)
        self.assertEqual((rc, len(got["together"]), [r["missed"] for r in got["stills"]], got["not_known"]), (0, 1, [None] * 3, 0))
        said = self.go([self.still(n, "hat") for n in "abc"], {n: self.of(0, 0) for n in "abc"})[1]
        self.assertIn("note: hat: 3 of its 3 shots don't show it (out of the picture: 3)", said)

    def test_a_scenario_is_looked_at_before_it_is_run(self):
        path = os.path.join(self.v.d, "angles.txt")
        with open(path, "w", encoding="utf-8") as f:
            f.write("setpos 0 0 20;setang 5 90 0\n@shot a\nsetang 5 270 0\n@shot b\n@mouse 300 0\n@shot c\n")
        good, gone = self.of(0.9, 0.95), self.of(0, 0)
        for x in (good, gone):
            x["typed"]["looks"][0]["cam"] = [1, 2, 3, 5, 90]
        rc, said = self.v.go("views", [path], {"angles/a (line 2)": good, "angles/b (line 4)": gone}, actor="Haze", map="somewhere")
        self.assertEqual((rc, said.splitlines()), (0, ["Haze doesn't show in angles/b (line 4): out of the picture",
                                                       "2 stills, 1 that doesn't show what it is of; can't be told ahead: 1 where the mouse turns the view"]))
        self.assertEqual(self.v.asked[0]["shots"][0]["samples"], [{"t": 0.0, "at": [[0, 0, 20, 90]], "player": {"view": [5, 90], "zoom": 1.0, "who": 0}}])

    def test_another_file_is_refused(self):
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("[]")
        with self.assertRaisesRegex(L.LookError, "is not a scenario's views.json"):
            self.v.go("views", [self.path], {}, actor="Haze", map="somewhere")
        with self.assertRaisesRegex(L.LookError, "--map"):
            self.v.go("views", [self.path], {}, actor="Haze")


class Off(unittest.TestCase):
    def test_off_turns_the_camera_and_leaves_it_where_it_is(self):
        tr = Tracks()
        a, b = (R.camera({"dist": "100", "bear": "h+0", **o}, tr, 0, 0, "Haze#0") for o in ({}, {"off": "10"}))
        self.assertEqual(a[:4], b[:4])
        self.assertAlmostEqual(b[4] - a[4], 10.0)


class JsonErrors(unittest.TestCase):
    def test_errors_with_json_flag_emit_magician_error(self):
        for argv in (["nope", "--json"], ["home", "--json"]):
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                rc = L.main(argv)
            self.assertEqual(rc, 2)
            doc = json.loads(out.getvalue())
            self.assertEqual(doc["schema"], "magician.error/1")
            self.assertEqual(doc["command"], "camera")
            self.assertEqual(doc["exit"], 2)
            self.assertEqual(doc["kind"], "usage")
            self.assertTrue(doc["error"])
            self.assertTrue(err.getvalue().startswith("camera: "))


if __name__ == "__main__":
    unittest.main()
