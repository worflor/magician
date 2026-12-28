"""Where the camera was for each still (views.py), and console.py's asking for it. No game: python test_views.py"""
import json
import os
import shutil
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import console as C  # noqa: E402
import views as V  # noqa: E402


class Kept(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d, True)

    def play(self, script, cameras=((1, 2, 3, 4, 5),), blocked=None):
        """What a scenario types, and the stills it keeps. The game answers each question with the next camera.
        `blocked`: every `setpos` is said to be into the world, and it puts the player that far off."""
        typed, log, left, at = [], [""], list(cameras), []

        def run(con, cmd):
            typed.append(cmd)
            if "setpos " in cmd and blocked is not None:
                at.append(cmd.split("setpos ")[1].split(";")[0].split())
                log[0] += "setpos into world, use noclip to unstick yourself!\n"
            if cmd == "getpos_exact":
                log[0] += f"setpos_exact {float(at[-1][0]) + blocked:.6f} {float(at[-1][1]):.6f} -0.187500;setang_exact 0 0 0\n"
            camera = left.pop(0) if cmd.startswith(V.ASK) and left else None
            if camera:
                log[0] += "12/27 21:06:31 spec_goto " + " ".join(f"{x:.1f}" for x in camera) + "\n" + (
                    "12/27 21:06:31 setpos_exact 7.500000 -8.000000 -0.187500;setang_exact -3.000000 54.000000 0.000000\n")
        with patch.object(C.Console, "__init__", lambda s, k: None), patch.object(C.Console, "run", run), \
                patch.object(C, "log_size", lambda: len(log[0])), patch.object(C, "log_since", lambda at, to=None: log[0][at:to]), \
                patch.object(C, "game_paused", lambda at: False), patch.object(C, "ensure_focus", lambda: True), \
                patch.object(C, "D", lambda: SimpleNamespace(mouse_move=lambda *a: None, wheel=lambda *a: None)), \
                patch.object(C.time, "sleep", lambda s: None), patch.object(C.subprocess, "run"), patch("builtins.print"):
            watch = SimpleNamespace(check=lambda: None, pause=lambda s: None, last=None, tripped=False)
            C._run_script(script.splitlines(), None, self.d, False, watch)
        path = os.path.join(self.d, V.FILE)
        if not os.path.exists(path):
            return typed, None
        with open(path, encoding="utf-8") as f:
            return typed, json.load(f)["stills"]

    def test_the_question_rides_on_the_next_command(self):
        typed, stills = self.play("setpos 1 2 3\n@shot a\n@wait 1\nsetang 0 90 0\n@shot b", [(1, 2, 3, 4, 5), (-6.5, 7, 8, -9, 10)])
        self.assertEqual(typed, ["setpos 1 2 3", "spec_pos;getpos_exact;setang 0 90 0", "spec_pos;getpos_exact"])
        self.assertEqual([(s["name"], s["cam"]) for s in stills], [("a", [1, 2, 3, 4, 5, 1]), ("b", [-6.5, 7, 8, -9, 10, 1])])
        self.assertEqual(stills[0]["at"], [7.5, -8.0, -0.1875, 54.0], "where the hero stands and the way they look")

    def test_two_stills_with_nothing_typed_between_share_a_camera(self):
        typed, stills = self.play("@shot a\n@shot b\nsv_cheats 1")
        self.assertEqual((typed, [s["cam"][0] for s in stills]), (["spec_pos;getpos_exact;sv_cheats 1"], [1, 1]))

    def test_a_camera_the_mouse_turned_is_not_known(self):
        typed, stills = self.play("@shot a\n@mouse 700 0\n@shot b\n@wheel 1\nsv_cheats 1")
        self.assertEqual((typed, [s["cam"] for s in stills]), (["sv_cheats 1"], [None, None]))

    def test_a_game_that_does_not_answer_gives_none(self):
        self.assertEqual([s["cam"] for s in self.play("@shot a", [])[1]], [None])

    def test_an_answer_that_never_came_is_not_the_next_stills(self):
        stills = self.play("@shot a\nsetang 0 90 0\n@shot b", [None, (1, 2, 3, 4, 5)])[1]
        self.assertEqual([(s["cam"], s["at"] and s["at"][0]) for s in stills], [(None, None), ([1, 2, 3, 4, 5, 1], 7.5)])

    def test_keeping_the_record_twice_keeps_the_same_record(self):
        v, log = V.Views(self.d), "spec_goto 1 1 1 0 0\nsetpos_exact 2 2 2;setang_exact 0 0\n"
        v.took("a")
        v.typing("x", 0)
        kept = []
        for _ in range(2):
            with open(v.write(lambda at, to: log[at:to]), encoding="utf-8") as f:
                kept.append(json.load(f))
        self.assertEqual(kept[0], kept[1])
        self.assertEqual(kept[0]["stills"][0]["at"], [2, 2, 2, 0])

    def test_two_bots_made_before_either_is_placed_are_both_known(self):
        s = self.play("citadel_create_unit hero_priest\ncitadel_create_unit hero_magician\n@shot new\ncitadel_bot_brain_disable_movement 1\n"
                      "ent_setpos 428 1 2 3\nent_setpos 429 4 5 6\n@shot put", [(0,) * 5] * 2)[1]
        self.assertEqual([[(b["hero"], b["at"]) for b in x["bots"]] for x in s],
                         [[("hero_priest", None), ("hero_magician", None)], [("hero_priest", [1, 2, 3]), ("hero_magician", [4, 5, 6])]])

    def test_the_lens_is_the_one_the_still_was_taken_with(self):
        s = self.play("citadel_camera_override_fov 60\n@shot off\ncitadel_camera_overrides_enabled 1\n@shot on\n"
                      "citadel_camera_override_fov 40\n@shot narrow\ncitadel_camera_overrides_enabled 0\n@shot back", [(0,) * 5] * 4)[1]
        self.assertEqual([x["cam"][5] for x in s], [1, 1.7321, 2.1445, 1])

    def test_a_bot_is_known_while_it_is_told_to_stand_still(self):
        s = self.play("citadel_create_unit hero_lash\n@shot new\ncitadel_bot_brain_disable_movement 1\nent_setpos 428 10 20 1\n@shot put\n"
                      "ent_setang 428 0 90 0\n@shot turned\ncitadel_bot_brain_disable_movement 0\n@shot walks\nent_remove 428\n@shot alone", [(0,) * 5] * 5)[1]
        lash = {"hero": "hero_lash", "at": None, "yaw": None}
        self.assertEqual([x["bots"] for x in s], [[lash], [dict(lash, at=[10, 20, 1])], [dict(lash, at=[10, 20, 1], yaw=90)], [dict(lash, yaw=90)], []])

    def test_what_the_stills_are_of(self):
        s = self.play("@shot a\n@show hat|crown\n@shot b\n@show nothing\n@shot c\n@shot shop menu\n@show all\n@shot d\n@shot shop menu")[1]
        self.assertEqual([(x["name"], x["see"]) for x in s], [("a", None), ("b", "hat|crown"), ("d", None)])

    def test_a_ring_is_filmed_from_where_the_player_really_stands(self):
        """The game says "setpos into world" of places a hero stands in perfectly well."""
        ring = "@orbit 4 100 0 0 20 5 r"
        typed, stills = self.play(ring, [(0,) * 5] * 4, blocked=0.4)
        self.assertEqual([s["name"] for s in stills], ["r/r_000", "r/r_090", "r/r_180", "r/r_270"])
        self.assertEqual(typed.count("getpos_exact"), 4)
        self.assertNotIn("getpos_exact", self.play(ring)[0], "it is only asked when the game says so")

    def test_a_ring_that_took_no_picture_fails(self):
        with self.assertRaisesRegex(RuntimeError, "every side is blocked"):
            self.play("@orbit 4 100 0 0 20 5 r", blocked=70)

    def test_a_scenario_without_stills_keeps_nothing(self):
        self.assertEqual(self.play("sv_cheats 1\n@wait 1"), (["sv_cheats 1"], None))

    def test_show_says_what_it_takes(self):
        self.assertEqual(C.mistakes("@show"), ["line 1: `@show`: @show takes <text>"])
        self.assertEqual(C.mistakes("@show bone hand_R 8"), [])

    def test_a_number_too_long_to_count_with_is_said_not_a_crash(self):
        self.assertIn("can't be a number of", C.mistakes("@orbit 1" + "0" * 400 + " 100 0 0 0 0 tag")[0])


class Ahead(unittest.TestCase):
    """The stills of a scenario nobody has run."""

    def of(self, script, hero="hero_haze"):
        return {s["name"]: s for s in V.ahead(script, hero)}

    def test_a_placed_hero_is_known_until_the_mouse_or_a_key(self):
        s = self.of("# x\n@shot none\nsetpos 1 2 3;setang -5 54 0\n@shot a\n@mouse 700 0\n@shot b\nsetang 0 90 0\n@shot c\n+forward\nsetpos 4 5 6\n@shot d\n"
                    "-forward\nsetpos 4 5 6\n@shot e\n@key r\n+attack\n@shot f\n@key w\n@shot g")
        self.assertEqual({n: x["why"] for n, x in s.items()}, {
            "none": "nothing puts the hero anywhere", "a": None, "b": "the mouse turns the view", "c": None, "d": "a key moves the hero",
            "e": None, "f": None, "g": "a key moves the hero"})
        self.assertEqual((s["a"]["at"], s["a"]["player"], s["a"]["line"]), ([1, 2, 3, 54], {"view": [-5, 54], "zoom": 1.0}, 4))
        self.assertEqual((s["c"]["at"], s["e"]["at"]), ([1, 2, 3, 90], [4, 5, 6, 90]))

    def test_the_camera_overrides_and_the_inspect_orbit(self):
        s = self.of("setpos 1 2 3;setang 0 0 0\ncitadel_camera_override_x_offset -60;citadel_camera_override_fov 60\n@shot off\ncitadel_camera_overrides_enabled 1\n@shot on\n"
                    "citadel_camera_inspect_mode 1\n@shot round\ncitadel_camera_inspect_mode 0\nbot_mimic 1\n@shot copied\n@show nothing\n@shot menu")
        self.assertNotIn("offset", s["off"]["player"])
        self.assertEqual((s["on"]["player"]["offset"], round(s["on"]["player"]["zoom"], 3)), ([-60, -34, 0], 1.732))
        self.assertEqual([s[n]["why"] for n in ("round", "copied")], ["the inspect orbit is on", "a bot copies the player"])
        self.assertNotIn("menu", s)

    def test_a_turntable_goes_round_the_bot_and_comes_back(self):
        s = self.of("citadel_create_unit {hero}\n@entity {hero}\ncitadel_bot_brain_disable_movement 1\nent_setpos {entity} 100 0 0\nsetpos 0 0 0;setang 5 0 0\n"
                    "@turntable 4 180 t\n@shot after\n@orbit 4 50 100 0 20 8 o")
        self.assertEqual([(round(x["at"][0]), round(x["at"][1]), round(x["at"][3]) % 360) for n, x in s.items() if n[0] == "t"], [(0, 0, 0), (100, -100, 90), (200, 0, 180), (100, 100, 270)])
        self.assertEqual((s["after"]["at"][:3], s["after"]["bots"]), ([0, 0, 0], [{"hero": "hero_haze", "at": [100, 0, 0], "yaw": 180.0}]))
        self.assertEqual(([round(v) for v in s["o/o_090"]["at"]], s["o/o_090"]["player"]["view"]), ([100, 50, 20, 270], [8, 270]))


if __name__ == "__main__":
    unittest.main()
