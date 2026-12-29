"""overlay.py on synthetic frames, and console.py's guard with a fake game: what is over the game, and what the harness
does about it. Offline, standard library only.

    python ingame/test_overlay.py
"""
import os
import shutil
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import capture  # noqa: E402
import console as C  # noqa: E402
import overlay  # noqa: E402

W, H = 960, 540   # half of 1080p: positions scale with the height


def frame(bg=(30, 60, 110), banner=False, hint=False, cap=(95, 94, 102), noise=0, chat=False, glow=False, coat=False):
    """BGRA rows: a flat background, optionally the pause banner's title and a menu's ESC BACK hint (as 6909 draws
    them, scaled to the frame), and a moving speck when `noise` is set."""
    s = H / 1080.0
    px = bytearray()
    for y in range(H):
        for x in range(W):
            c = bg
            if hint:
                X, Y = x / s, y / s
                if 1040 <= Y <= 1063 and 20 <= X <= 62 and not (28 <= X <= 54 and 1047 <= Y <= 1056 and int(X) % 3 == 0):
                    c = cap                      # the ESC cap, its dark letters striped through it
                elif 1043 <= Y <= 1058 and 72 <= X <= 127 and int(X) % 3 != 0:
                    c = cap                      # BACK in the cap's grey
            if banner:
                X, Y = x - W / 2, y / s
                if 360 <= Y <= 465 and -230 <= X / s <= 230:
                    c = (255, 239, 215) if int(X) % 4 == 0 else (33, 33, 47)
            if glow:   # a muzzle flash where the banner sits: a cream core fading into bright orange, no dark box
                X, Y = (x - W / 2) / s, y / s
                if 360 <= Y <= 400 and -150 <= X <= 150:
                    c = (255, 239, 215) if abs(X) <= 60 else (250, 180, 110)
            if coat:   # something cream with ink lines in it, just under the title's row, one corner of it in the row
                X, Y = (x - W / 2) / s, y / s
                if (400 <= Y <= 465 and -60 <= X <= 60) or (394 <= Y <= 398 and -4 <= X <= 4):
                    c = (255, 239, 215) if int(X) % 16 < 12 else (12, 10, 12)
            if chat:   # the chat input: a dark band at the bottom centre, "To (PARTY):" in white at its left
                X, Y = (x - W / 2) / s + 960, y / s
                if 785 <= X <= 1135 and 848 <= Y <= 880:
                    c = (240, 240, 240) if 795 <= X <= 870 and 857 <= Y <= 869 and int(X) % 4 == 0 else (31, 50, 68)
            if noise and (x - noise * 7) % 97 < 30 and y % 50 < 25:
                c = (200, 200, 200)
            px += bytes((c[2], c[1], c[0], 255))
    return bytes(px)


class Pictures(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def look(self, px):
        return overlay.blockers(overlay.from_bgra(px, W), W, H)

    def test_a_game_frame_is_clear(self):
        self.assertEqual(self.look(frame()), [])
        # a bright wall where the hint would be is not a menu: nothing darker around it
        self.assertEqual(self.look(frame(bg=(95, 94, 102))), [])

    def test_the_pause_banner_and_a_menu_are_seen(self):
        self.assertEqual(len(self.look(frame(banner=True))), 1)
        self.assertIn("pause banner", self.look(frame(banner=True))[0])
        self.assertIn("a menu", self.look(frame(hint=True))[0])
        # the cap is translucent: its grey takes the hue of what is behind it (6899's shop over a warm dark wall)
        self.assertIn("a menu", self.look(frame(bg=(15, 18, 15), hint=True, cap=(84, 79, 72)))[0])
        self.assertEqual(len(self.look(frame(banner=True, hint=True))), 2)
        # a flash as cream as the banner, in its place, is not the banner: its cream fades into glow, not a dark box
        self.assertEqual(self.look(frame(glow=True)), [], "a muzzle flash is not the pause banner")
        # nor is a cream coat with inked seams that only just reaches the title's row
        self.assertEqual(self.look(frame(coat=True)), [], "a few crisp cream pixels are not a title")
        # the chat input an Enter that missed the console opens (6909): every key after it is typed into chat
        self.assertIn("chat input", self.look(frame(bg=(121, 183, 239), chat=True))[0])
        self.assertEqual(self.look(frame(bg=(31, 50, 68))), [], "a dark scene is not a chat line")

    def test_frames_on_disk_and_a_scenario_folder(self):
        sc = os.path.join(self.d, "baba_fire")
        os.makedirs(os.path.join(sc, "fire", "burst"))
        capture.write_png(os.path.join(sc, "fire", "clear.png"), W, H, frame())
        capture.write_png(os.path.join(sc, "fire", "paused.png"), W, H, frame(banner=True))
        capture.write_png(os.path.join(sc, "fire", "shop.png"), W, H, frame(hint=True))
        for i in range(6):   # a burst of one picture: the world stood still
            capture.write_png(os.path.join(sc, "fire", "burst", f"f{i:03d}.png"), W, H, frame())
        found = overlay.check_dir(sc)
        self.assertEqual(len(found), 3, found)
        self.assertTrue(any("burst" in f and "stood still" in f for f in found), found)
        self.assertTrue(any(f.startswith(os.path.join("fire", "paused.png")) for f in found), found)
        # a shot the scenario meant to show the shop is not a problem; the pause banner always is
        meant = [os.path.join(sc, "fire", "shop.png"), os.path.join(sc, "fire", "paused.png")]
        self.assertEqual(len(overlay.check_dir(sc, meant)), 2)
        # a burst that moves is a live game
        for i in range(6):
            capture.write_png(os.path.join(sc, "fire", "burst", f"f{i:03d}.png"), W, H, frame(noise=i + 1))
        self.assertIsNone(overlay.frozen(os.path.join(sc, "fire", "burst")))

    def test_the_pause_by_the_game_log(self):
        self.assertIsNone(overlay.paused("12/10 20:42:15 OnGameStateChanged: GameInProgress (7)\n"))
        log = "12/10 20:42:26 CCitadelGameRules:Pause = true PlayerId=0 fDelay=0.00\n12/10 20:42:26 CGameRules - paused on tick 5038\n"
        self.assertTrue(overlay.paused(log))
        self.assertFalse(overlay.paused(log + "12/10 20:43:00 CCitadelGameRules:Pause = false PlayerId=0 fDelay=0.00\n"))
        self.assertFalse(overlay.paused(log + "12/10 20:43:00 CGameRules - unpaused on tick 5100\n"))

    def test_a_paused_demo_is_not_a_paused_game(self):
        # lines as build 6965 prints them
        up = "12/25 17:39:26 [HostStateManager] Host activate: Playing Demo (replays/x.dem)\n"
        pause = "12/25 17:39:32 CGameRules - paused on tick 506\n"
        end = "12/25 17:41:32 [Demo] Demo playback finished ( 12.0 seconds, 900 render frames, 75.00 fps).\n"
        self.assertTrue(overlay.playing_demo(up + pause))
        self.assertFalse(overlay.paused(up + pause))
        self.assertFalse(overlay.playing_demo(up + pause + end))
        self.assertFalse(overlay.paused(pause + up), "a pause from before the demo is over")
        self.assertTrue(overlay.paused(up + end + "12/25 17:42:26 [HostStateManager] Host activate: Loading (dl_midtown)\n" + pause))


class Guard(unittest.TestCase):
    """console.clear_ui with the game faked: its log, its screen and the keys sent."""

    class Con:
        def __init__(self, game):
            self.game, self.ran = game, []

        def run(self, cmd):
            self.ran.append(cmd)
            if cmd == "citadel_pause" and self.game["unpauses"]:
                self.game["log"] += "CCitadelGameRules:Pause = false PlayerId=0\n"

    def setUp(self):
        self.game = {"log": "", "screen": [], "escapes_to_close": 0, "unpauses": True, "taps": []}
        g = self.game

        def tap(name, hold=0.03):
            # the real key table: a name it lacks raises in the game, so it fails here too
            assert name in C.SC or name in C.BUTTONS, f"no key named {name!r}"
            g["taps"].append(name)
            if name == "esc" and g["escapes_to_close"]:
                g["escapes_to_close"] -= 1
                if not g["escapes_to_close"]:
                    g["screen"] = []
        self.saved = (C.log_since, C.log_size, C.ui_blockers, C.tap, C.ensure_focus, C.time.sleep)
        C.log_since = lambda off: g["log"][off:]
        C.log_size = lambda: len(g["log"])
        C.ui_blockers = lambda: list(g["screen"])
        C.tap, C.ensure_focus, C.time.sleep = tap, (lambda: None), (lambda s: None)

    def tearDown(self):
        C.log_since, C.log_size, C.ui_blockers, C.tap, C.ensure_focus, C.time.sleep = self.saved

    def test_a_clear_game_gets_only_the_hud_drawn(self):
        con = self.Con(self.game)
        C.clear_ui(con)
        self.assertEqual(con.ran, ["r_drawpanorama 1;citadel_hud_visible 1"])
        self.assertEqual(self.game["taps"], [])

    def test_a_paused_game_is_unpaused_by_its_console_command(self):
        self.game["log"] = "CCitadelGameRules:Pause = true PlayerId=0 fDelay=0.00\n"
        con = self.Con(self.game)
        C.clear_ui(con)
        self.assertEqual(con.ran[0], "citadel_pause")
        self.game["unpauses"], self.game["log"] = False, "CCitadelGameRules:Pause = true PlayerId=0 fDelay=0.00\n"
        with self.assertRaises(C.UIBlocked):
            C.clear_ui(self.Con(self.game))

    def test_a_menu_is_closed_with_escape_or_the_run_stops(self):
        self.game["screen"], self.game["escapes_to_close"] = ["a menu (its ESC BACK hint)"], 2
        C.clear_ui(self.Con(self.game))
        self.assertEqual(self.game["taps"], ["esc", "esc"])
        self.game["screen"], self.game["escapes_to_close"], self.game["taps"] = ["a menu (its ESC BACK hint)"], 0, []
        with self.assertRaises(C.UIBlocked):
            C.clear_ui(self.Con(self.game))
        self.assertEqual(self.game["taps"], ["esc"] * 3, "three tries, then nothing more is sent")

    def test_a_step_that_pauses_the_game_stops_the_scenario(self):
        g = self.game

        class Con(self.Con):
            def run(self, cmd):
                super().run(cmd)
                if cmd == "say hi":
                    g["log"] += "CCitadelGameRules:Pause = true PlayerId=0 fDelay=0.00\n"
        con = Con(g)
        saved = (C.Console, C.release_stuck, C.focus_game, C.release_held)
        C.Console = lambda key: con
        C.release_stuck = C.focus_game = C.release_held = lambda: None
        try:
            with self.assertRaises(C.UIBlocked):
                C.run_script(["god", "say hi", "noclip"], "grave", ".", probe=False)
        finally:
            C.Console, C.release_stuck, C.focus_game, C.release_held = saved
        self.assertEqual(con.ran, ["god", "say hi"], "nothing after the pause is sent")

    def test_a_scenario_may_pause_a_demo(self):
        self.game["log"] = "Host activate: Playing Demo (replays/x.dem)\n"
        off = len(self.game["log"])
        self.game["log"] += "CGameRules - paused on tick 506\n"
        self.assertFalse(C.game_paused(off), "seen from the step that paused it")
        self.assertFalse(C.game_paused())

    def test_the_probe_is_spelt_in_letters_the_game_does_not_bind(self):
        for n in (0, 1, 46584 * 100000 + 53335, 999999999999):
            t = C.probe_token(n)
            self.assertTrue(t.startswith("mkl") and set(t) <= set(C.SAFE_LETTERS), t)
        self.assertNotEqual(C.probe_token(1), C.probe_token(2))
        self.assertFalse(set(C.SAFE_LETTERS) & set("pbewasdrqfvczxgtyjnh"), "Pause, OpenHeroSheet, abilities, moves")


if __name__ == "__main__":
    unittest.main()
