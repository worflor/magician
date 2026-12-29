"""Tests for walk.py, no game needed: python test_walk.py

The volumes here are made up in the shape the map file gives them; the booth is where new_player_basics has it.
"""
import os
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import mod_session as S  # noqa: E402
import walk as W  # noqa: E402

BOOTH = W.Volume("the hideout teleport booth", "citadel_trigger_hideout_teleport", [1407.5, -1582.6, 5.3], 270.0,
                 [-44.2, -73.0, -2.8], [50.7, 55.6, 130.3])
PAD = W.Volume("a launch pad", "trigger_catapult", [2624.0, -640.0, 16.0], 0.0, [-28.0, -28.0, -16.0], [28.0, 28.0, 0.0])
SPEEDS = (322.8, 385.8, 393.7)
START = "setpos 1300 -1450 20;setang 4 54 0\n"
FAR = "setpos 700 -1580 20;setang 4 90 0\n"       # facing north, the booth some 600 units to the right


class Walks(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)

    def why(self, text, name="walk.txt", vols=(BOOTH, PAD)):
        path = os.path.join(self.d, name)
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)
        with patch.object(W, "volumes", lambda m: list(vols)), patch.object(W, "speeds", lambda hero=None: SPEEDS):
            return W.problem(path, "new_player_basics", "hero_haze")

    def test_the_booth_turns_with_its_entity(self):
        lo, hi = BOOTH.box()
        self.assertEqual([round(v) for v in (*lo[:2], *hi[:2])], [1334, -1633, 1463, -1538])

    def test_a_walk_into_the_booth_names_the_line_the_volume_and_a_way_out(self):
        why = self.why(FAR + "+moveright\n@wait 3\n-moveright\n")
        for part in ("walk.txt line 3 (`@wait 3`)", "the hideout teleport booth", "units from the setpos on line 1",
                     "cut this wait to", "`setpos` back"):
            self.assertIn(part, why)
        self.assertIn("`setpos` farther", self.why(START + "+moveright\n-moveright\n"), "no wait to cut: a typed line alone")

    def test_a_short_hold_and_a_reset_pass(self):
        self.assertIsNone(self.why(START + "+forward\n@wait 1\n-forward\n" + START + "+back\n@wait 0.1\n-back\n"))

    def test_time_builds_up_over_moves_until_the_next_setpos(self):
        hop = "+moveright\n-moveright\n"
        self.assertIsNone(self.why(FAR + hop))
        self.assertIsNotNone(self.why(FAR + hop * 2))
        self.assertIsNone(self.why(FAR + hop + FAR + hop + FAR + hop))

    def test_held_keys_and_a_move_left_on_count_too(self):
        self.assertIn("booth", self.why(START + "@down d\n@wait 1\n@up d\n"))
        self.assertIn("booth", self.why(START + "@key d 1.5\n"))
        self.assertIn("still on", self.why(FAR + "+moveright\n"))

    def test_nothing_is_said_where_the_place_or_the_direction_is_not_known(self):
        self.assertIsNone(self.why("+moveright\n@wait 5\n-moveright\n"), "no setpos")
        self.assertIsNone(self.why("setpos 1300 -1450 20\n+forward\n@wait 5\n"), "no setang")
        self.assertIsNone(self.why(START + "@mouse 900 0\n+moveright\n@wait 5\n"), "the mouse turned the view")
        self.assertIsNone(self.why(START + "+forward\n@log Loaded 30\n@wait 5\n"), "a wait the game decides")

    def test_a_setpos_inside_a_volume_is_refused(self):
        self.assertIn("puts the hero in", self.why("setpos 1400 -1580 20\n"))

    def test_where_a_plan_goes_is_told_from_where_it_starts(self):
        text = "home 100 200 0 0 90\nbeat a 3 : 0:+w 1:shift 1.5:-w\nhome 100 200 0 0 90\nbeat b 3 : 0:e\nhome 0 0 0 0 0\nbeat c 2 : 0:+a 1:-a\n"
        with patch.object(W, "speeds", lambda hero=None: (200.0, 300.0, 400.0)):
            got = W.travels("x.stage", text)
        self.assertEqual([p[-1] for p in got], [[850.0, 0.0, 0.0], [0.0, 300.0, 0.0]], "a run and a dash ahead, then a run to the left")

    def test_a_scenario_may_say_it_means_it(self):
        walk = START + "+moveright\n@wait 1\n-moveright\n"
        self.assertIsNone(self.why("@newmap dl_hideout\n" + walk))
        self.assertIsNone(self.why("@walkunchecked\n" + walk))

    def test_a_dash_goes_the_way_the_hero_is_walking(self):
        away = "setpos 1300 -1100 20;setang 0 270 0\n"
        self.assertIsNone(self.why(away + "+forward\n-forward\n", vols=(BOOTH,)))
        self.assertIsNotNone(self.why(away + "+forward;+in_innate1\n-forward\n", vols=(
            W.Volume("a teleporter", "citadel_trigger_teleport", [1300, -1900, 0], 0, [-56, -56, -16], [56, 56, 112]),)))

    def test_plans_and_stages_are_walked_too(self):
        plan = "home 1300 -1450 20 4 54\ntake run 30 10 : 0:+d 2:-d\n"
        self.assertIn("booth", self.why(plan, "a.plan"))
        self.assertIn("booth", self.why(plan.replace("take run 30 10", "beat run 3"), "a.stage"))
        self.assertIsNone(self.why("home 1300 -1450 20 4 54\ntake run 30 10 : 0:+w 1:-w\n", "b.plan"))

    def test_the_scenarios_that_ship_pass_the_booth_and_the_pad(self):
        for name in sorted(os.listdir(os.path.join(HERE, "scenarios"))):
            with patch.object(W, "volumes", lambda m: [BOOTH, PAD]), patch.object(W, "speeds", lambda hero=None: SPEEDS):
                self.assertIsNone(W.problem(os.path.join(HERE, "scenarios", name), "new_player_basics"), name)

    def test_the_volumes_and_their_boxes_come_from_the_map_file(self):
        def ent(cls, **more):
            values = [("classname", cls), ("origin", [10.0, 0.0, 0.0]), ("angles", [0.0, 0.0, 0.0]), ("model", "m.vmdl")]
            return [("m_connections", more.get("connections", [])), ("keyValues3Data", [("values", values)])]
        lump = [("m_entityKeyValues", [ent("citadel_trigger_hideout_teleport"), ent("trigger_multiple"),
                                       ent("trigger_multiple", connections=[[("m_inputName", "TeleportEntity")]]),
                                       ent("citadel_tunnel_trigger")])]
        bounds = [("m_vMinBounds", [-1.0, -2.0, -3.0]), ("m_vMaxBounds", [1.0, 2.0, 3.0])]
        phys = [("m_parts", [[("m_rnShape", [("m_hulls", [[("m_Hull", [("m_Bounds", bounds)])]])])]])]
        with patch.object(W, "dump", lambda vpk, path, block=None: phys if block else lump):
            got = W.read_volumes("x.vpk", "m")
        self.assertEqual([v.kind for v in got], ["the hideout teleport booth", "an out-of-bounds volume"])
        self.assertEqual(got[0].box(), ((9.0, -2.0, -3.0), (11.0, 2.0, 3.0)))


class BeforeLaunch(unittest.TestCase):
    def test_all_refuses_a_walk_into_the_booth_before_anything_is_launched(self):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        scenario = os.path.join(d, "walk.txt")
        with open(scenario, "w", encoding="utf-8") as f:
            f.write(START + "+moveright\n@wait 1\n")
        launched = []
        with patch.object(W, "volumes", lambda m: [BOOTH]), patch.object(W, "speeds", lambda hero=None: SPEEDS), \
                patch.object(S, "find_mod_toml", lambda start: None), patch.object(S, "all_", lambda *a, **k: launched.append(1) or 0):
            self.assertEqual(S.main(["all", "--out", os.path.join(d, "out"), scenario]), 2)
            self.assertEqual(launched, [])
            self.assertEqual(S.main(["all", "--out", os.path.join(d, "out"), "--menu", scenario]), 0, "no map, nothing to walk into")


if __name__ == "__main__":
    unittest.main()
