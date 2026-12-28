import os
import shutil
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import console as C  # noqa: E402

GAME, BROWSER = 7, 9


class Display:
    def __init__(self):
        self.front = GAME
        self.sent = []
        self.steal_after = None
        self.give_back_after = None
        self.polls = 0

    def in_front(self, hwnd):
        if self.give_back_after is not None and self.front == BROWSER:
            self.polls += 1
            if self.polls > self.give_back_after:
                self.front = GAME
        return self.front == hwnd

    def foreground(self):
        return self.front

    def describe(self, hwnd):
        return "Deadlock" if hwnd == GAME else "a browser"

    def find_window(self):
        return GAME

    def bring_forward(self, hwnd, tries):
        pass

    def key(self, name, up):
        self.sent.append((name if up or self.front == GAME else "LEAKED " + name, up))
        if up and self.steal_after is not None and len([k for k in self.sent if not k[1]]) >= self.steal_after:
            self.front = BROWSER
            self.steal_after = None

    def keys(self, names, up):
        for n in names:
            self.key(n, up)

    def stroke(self, events):
        self.strokes = getattr(self, "strokes", 0) + 1
        for n, up in events:
            self.key(n, up)

    def button(self, n, up):
        self.sent.append((f"button{n}", up))


class Focus(unittest.TestCase):
    def setUp(self):
        self.d = Display()
        self.saved = (C.D, C.guard, C.console_open, C.time.sleep, dict(C._FRONT))
        C.D = lambda: self.d
        C.guard = lambda: GAME
        self.open = [False]

        def toggled(name=None):
            return self.open[0]
        C.console_open = toggled
        C.time.sleep = lambda s: None
        C._FRONT["hwnd"] = GAME

    def tearDown(self):
        C.D, C.guard, C.console_open, C.time.sleep, front = self.saved
        C._FRONT.clear()
        C._FRONT.update(front)

    def downs(self):
        return [n for n, up in self.d.sent if not up]

    def typed(self, text, caps):
        """What the game's console reads from the keys type_text sends, with Caps Lock on or off."""
        self.d.caps_lock = lambda: caps
        self.d.sent.clear()
        C.type_text(text)
        unshift = {base: ch for ch, base in C.SHIFTED.items()}
        out, shift = [], False
        for name, up in self.d.sent:
            if name == "rshift":
                shift = not up
            elif up:
                continue
            elif name == "space":
                out.append(" ")
            elif name.isalpha() and len(name) == 1:
                out.append(name.upper() if shift != caps else name)
            else:
                out.append(unshift[name] if shift else name)
        return "".join(out)

    def test_letters_come_out_in_the_case_asked_for_whatever_caps_lock_is(self):
        for caps in (False, True):
            for text in ("magician_probe_23008_16487", "Ab1 setpos 1375 -1360 20", "@shot XOXO/selfie"):
                self.assertEqual(self.typed(text, caps), text, f"caps lock {'on' if caps else 'off'}")

    def test_each_character_goes_out_as_one_batch_with_its_shift(self):
        self.d.strokes = 0
        self.assertEqual(self.typed("sv_Cheats 1", False), "sv_Cheats 1")
        self.assertEqual(self.d.strokes, len("sv_Cheats 1"), "one stroke a character, shifts inside it")
        self.assertEqual(self.d.sent[4:8], [("rshift", False), ("-", False), ("-", True), ("rshift", True)])

    def test_typing_stops_when_another_window_comes_in_front(self):
        self.d.caps_lock = lambda: False
        self.d.steal_after = 3
        with self.assertRaises(C.FocusLost):
            C.type_text("noclip")
        self.assertEqual("".join(n for n, up in self.d.sent if not up), "noc", "nothing after the steal")
        self.assertFalse(any(n.startswith("LEAKED") for n, _ in self.d.sent))

    def test_a_key_down_is_refused_while_another_window_is_in_front_and_a_key_up_still_goes(self):
        self.d.front = BROWSER
        with self.assertRaises(C.FocusLost):
            C.press("a", False)
        C.press("a", True)
        self.assertEqual(self.d.sent, [("a", True)], "nothing typed into the browser; the key-up is sent")

    def test_waiting_for_the_game_says_so_and_returns_when_it_is_back(self):
        self.d.front = BROWSER
        self.d.give_back_after = 5
        self.assertEqual(C.wait_for_front(patience=60), GAME)
        self.assertEqual(self.d.sent, [], "nothing is typed while waiting")

    def test_a_person_who_never_hands_back_ends_the_wait(self):
        self.d.front = BROWSER
        clock = [0.0]
        saved = C.time.time
        C.time.time = lambda: clock.__setitem__(0, clock[0] + 1) or clock[0]
        try:
            with self.assertRaises(C.FocusLost):
                C.wait_for_front(patience=30)
        finally:
            C.time.time = saved

    def test_a_game_that_closes_ends_the_wait_at_once(self):
        saved = (C.gameos.process_started, dict(C._DRIVEN), self.d.find_window)
        self.d.find_window = lambda: 0
        C.gameos.process_started = lambda pid: None
        C._DRIVEN["pid"] = 4242
        try:
            with self.assertRaises(C.GameGone) as e:
                C.wait_for_front(patience=600)
        finally:
            C.gameos.process_started, self.d.find_window = saved[0], saved[2]
            C._DRIVEN.update(saved[1])
        self.assertIn("the game has closed", str(e.exception))
        self.assertEqual(self.d.sent, [])

    def test_a_command_cut_off_by_a_browser_is_wiped_and_typed_again_never_into_the_browser(self):
        con = C.Console.__new__(C.Console)
        con.key, con.blind = "grave", None

        def tap_console(name, hold=0.03):
            C.press(name, False)
            C.press(name, True)
            if name == "grave":
                self.open[0] = not self.open[0]
        saved_tap = C.tap
        C.tap = tap_console
        try:
            self.d.steal_after = 4
            self.d.give_back_after = 3
            con.run("god")
        finally:
            C.tap = saved_tap
        self.assertFalse(any(n.startswith("LEAKED") for n, _ in self.d.sent), self.d.sent)
        typed = "".join(n for n in self.downs() if len(n) == 1)
        self.assertTrue(typed.endswith("god"), typed)
        self.assertIn("backspace", self.downs(), "the half-typed line is wiped before the retry")
        self.assertEqual(self.downs()[-2:], ["enter", "grave"], "entered, then the console closed")


class HeldButtons(Focus):
    def test_a_console_that_draws_late_is_waited_for_and_not_toggled_shut(self):
        con = C.Console.__new__(C.Console)
        con.key, con.blind = "grave", None
        clock, drawn, state = [0.0], [], [False]
        saved = C.tap, C.time.time

        def tap_late(name, hold=0.03):      # the panel changes on screen 1.5 s after its key
            state[0] = not state[0]
            drawn.append((clock[0] + 1.5, state[0]))
        C.tap = tap_late
        C.time.time = lambda: clock[0]
        C.time.sleep = lambda s: clock.__setitem__(0, clock[0] + s)
        C.console_open = lambda name=None: next((up for at, up in reversed(drawn) if at <= clock[0]), False)
        try:
            con.set_open(True)
            clock[0] += 10
            self.assertTrue(C.console_open(), "no second tap is on its way to shut it")
        finally:
            C.tap, C.time.time = saved

    def test_a_mouse_button_holds_like_a_key_and_is_let_go_when_the_script_ends(self):
        C.press("mouse1", False)
        C.HELD.update({"mouse1", "w"})
        C.release_held()
        self.assertEqual(self.d.sent, [("button1", False), ("w", True), ("button1", True)])
        self.assertFalse(C.HELD)
        with self.assertRaises(ValueError):
            C.press("mouse9", False)
        with self.assertRaises(ValueError):
            C.mouse("mouse9", 0)

    def test_the_side_buttons_are_buttons_of_their_own(self):
        C.mouse("mouse4", 0)
        C.press("mouse5", False)
        self.assertEqual(self.d.sent, [("button4", False), ("button4", True), ("button5", False)])


class Clean(unittest.TestCase):
    class Con:
        def __init__(self, fail_on=None):
            self.ran, self.fail_on = [], fail_on

        def run(self, cmd):
            if cmd == self.fail_on:
                raise RuntimeError("the scenario broke here")
            self.ran.append(cmd)

    def script(self, lines, con):
        saved = (C.Console, C.release_stuck, C.focus_game, C.release_held, C.time.sleep)
        C.Console = lambda key: con
        C.release_stuck = C.focus_game = C.release_held = lambda: None
        C.time.sleep = lambda s: None
        try:
            C.run_script(lines, "grave", ".", probe=False)
        finally:
            C.Console, C.release_stuck, C.focus_game, C.release_held, C.time.sleep = saved

    def test_clean_then_hud_draws_it_again_once(self):
        con = self.Con()
        self.script(["@clean", "god", "@hud"], con)
        self.assertEqual(con.ran, ["citadel_hud_visible 0;r_drawpanorama 0", "god", "r_drawpanorama 1;citadel_hud_visible 1"])

    def test_a_script_that_ends_or_breaks_under_clean_puts_the_hud_back(self):
        con = self.Con()
        self.script(["@clean", "god"], con)
        self.assertEqual(con.ran[-1], "r_drawpanorama 1")
        broken = self.Con(fail_on="noclip")
        with self.assertRaises(RuntimeError):
            self.script(["@clean", "noclip", "god"], broken)
        self.assertEqual(broken.ran, ["citadel_hud_visible 0;r_drawpanorama 0", "r_drawpanorama 1"])


class Maps(unittest.TestCase):
    """A map the game loads that nothing asked for stops the script."""

    def setUp(self):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        saved = (C.LOG, C.Console, C.release_stuck, C.focus_game, C.release_held, C.time.sleep, C.game_paused)
        self.addCleanup(lambda: [setattr(C, n, v) for n, v in zip(
            ("LOG", "Console", "release_stuck", "focus_game", "release_held", "time.sleep", "game_paused"), saved)
            if "." not in n] + [setattr(C.time, "sleep", saved[5])])
        C.LOG = os.path.join(d, "console.log")
        self.log('SV:  Spawn Server: new_player_basics\n')
        self.ran, self.released, self.loads = [], [], {}
        C.release_stuck = C.focus_game = lambda: None
        C.release_held = lambda: self.released.append(1)
        C.time.sleep = lambda s: None
        C.game_paused = lambda since=0: False
        test = self

        class Con:
            def run(self, cmd):
                if self.watch:
                    self.watch.check()
                    self.watch.typed(cmd)
                test.ran.append(cmd)
                if cmd in test.loads:
                    test.log("[Server] SV:  Spawn Server: <empty>\n"
                             f'Loading map "{test.loads[cmd]}"\n'
                             f"[Server] SV:  Spawn Server: {test.loads[cmd]}\n")
        C.Console = lambda key: Con()

    def log(self, text):
        with open(C.LOG, "a", encoding="utf-8") as f:
            f.write(text)

    def script(self, *lines):
        C.run_script(list(lines), "grave", ".", probe=False)

    def test_a_map_nothing_asked_for_releases_the_keys_and_types_nothing_more(self):
        self.loads["+back"] = "dl_hideout"
        with self.assertRaises(C.MapChanged) as e:
            self.script("+forward", "+back", "-back", "god")
        self.assertEqual(self.ran, ["+forward", "+back"])
        self.assertEqual(self.released, [1])
        for part in ("dl_hideout", "new_player_basics", "last command: +back"):
            self.assertIn(part, str(e.exception))

    def test_a_clean_screen_is_not_restored_in_a_map_that_changed(self):
        self.loads["god"] = "dl_hideout"
        with self.assertRaises(C.MapChanged):
            self.script("@clean", "god")
        self.assertEqual(self.ran, ["citadel_hud_visible 0;r_drawpanorama 0", "god"])

    def test_a_load_during_a_wait_ends_it(self):
        clock = [0.0]
        saved = C.time.time
        self.addCleanup(setattr, C.time, "time", saved)
        C.time.time = lambda: clock[0]

        def sleep(s):
            clock[0] += s
            if clock[0] > 2 and clock[0] - s <= 2:
                self.log('SV:  Spawn Server: dl_hideout\n')
        C.time.sleep = sleep
        with self.assertRaises(C.MapChanged):
            self.script("@wait 600", "god")
        self.assertLess(clock[0], 4)
        self.assertEqual(self.ran, [])

    def test_a_change_the_script_asks_for_goes_through(self):
        for command, lines in (("map dl_hideout", ["map dl_hideout"]), ("disconnect", ["disconnect"]),
                               ("playdemo replays/a", ["playdemo replays/a"]), ("god", ["@newmap dl_hideout", "god"]),
                               ("god", ["@newmap", "god"])):
            self.ran.clear()
            self.log('SV:  Spawn Server: new_player_basics\n')
            self.loads = {command: "dl_hideout"}
            self.script(*lines, "god 2")
            self.assertEqual(self.ran[-1], "god 2", lines)

    def test_what_a_run_leaves_is_read_by_the_next(self):
        path = os.path.join(os.path.dirname(C.LOG), "watch.json")
        C.MapWatch("new_player_basics").write(path)
        self.log('Loading map "dl_hideout"\n')
        with self.assertRaises(C.MapChanged):
            C.MapWatch.read(path).check()


    def test_a_byte_that_is_not_utf8_does_not_move_the_watch_past_the_log(self):
        watch = C.MapWatch("new_player_basics")
        with open(C.LOG, "ab") as f:
            f.write(b'chat \x93hello\x94\nLoading map "new_player_basics"\nhalf a li')
        watch.check()
        with open(C.LOG, "rb") as f:
            whole = f.read().rfind(b"\n") + 1
        self.assertEqual(watch.offset, whole, "the byte after the last whole line")
        self.log('ne\nLoading map "dl_hideout"\n')
        with self.assertRaises(C.MapChanged):
            watch.check()

    def test_the_last_word_of_a_log_wait_is_seconds_only_when_it_is_a_number(self):
        for words, got in ((["build", "1.2.3"], ("build 1.2.3", 60.0)), (["build", "1.2.3", "5"], ("build 1.2.3", 5.0)),
                           (["120"], ("120", 60.0)), (['"Playing', 'Demo"', "120"], ("Playing Demo", 120.0)),
                           (["room", "\u00b2"], ("room \u00b2", 60.0)), (["ver", "."], ("ver .", 60.0))):
            self.assertEqual(C.log_wait(words), got, words)
        self.log("build 1.2.3\n")
        saved = C.wait_log
        self.addCleanup(setattr, C, "wait_log", saved)
        asked = []
        C.wait_log = lambda text, timeout, offset, watch=None: asked.append((text, timeout)) or True
        self.script("@log build 1.2.3")
        self.assertEqual(asked, [("build 1.2.3", 60.0)])

    def test_a_picture_named_outside_the_out_dir_is_found_before_the_game_is_opened(self):
        for line in ("@shot ../x", "@shot /tmp/x menu", "@burst a/../../x 5 5", "@hold w C:/x 5 5",
                     "@turntable 8 90 ../t", "@orbit 8 100 0 0 0 0 .."):
            wrong = C.mistakes(line)
            self.assertEqual(len(wrong), 1, line)
            self.assertIn("inside the output folder", wrong[0])
        self.assertEqual(C.mistakes("@shot angles/up45\n@burst run 18 9"), [])
        with self.assertRaises(ValueError):
            self.script("@shot ../x")
        self.assertEqual(self.ran, [])


class Turntable(unittest.TestCase):
    """@turntable walks the camera round the bot: where the script put the player and the bot, and the ring."""

    def test_the_script_s_setpos_setang_and_the_bot_s_ent_setpos_are_remembered(self):
        where = {}
        C.track("setpos 1375 -1360 20;setang 6 54 0", "420", where)
        C.track("ent_setpos 420 1494 -1196 1", "420", where)
        C.track("ent_setpos 421 0 0 0", "420", where)          # another entity's move is not the bot's
        C.track("citadel_camera_override_x_offset 20", "420", where)
        self.assertEqual(where, {"me": (1375.0, -1360.0, 20.0), "ang": (6.0, 54.0, 0.0), "bot": (1494.0, -1196.0, 1.0)})

    def test_the_ring_starts_where_the_player_stands_and_keeps_the_distance_facing_the_bot(self):
        import math
        places = C.ring((0.0, 0.0), (100.0, 0.0), 4)
        self.assertEqual([p[0] for p in places], [0.0, 90.0, 180.0, 270.0])
        for turn, x, y, yaw in places:
            self.assertAlmostEqual(math.hypot(x, y), 100.0, places=6)
            # facing the centre: the yaw points from (x, y) back to (0, 0)
            self.assertAlmostEqual(math.cos(math.radians(yaw)), -x / 100.0, places=6)
            self.assertAlmostEqual(math.sin(math.radians(yaw)), -y / 100.0, places=6)
        self.assertAlmostEqual(places[1][1], 0.0, places=6)
        self.assertAlmostEqual(places[1][2], 100.0, places=6)   # counter-clockwise

    def test_panel_visible_reads_busy_title_bar_and_rejects_missing_frame(self):
        w, h = 1920, 1080
        px = bytearray(w * h * 4)
        self.assertFalse(C.panel_visible(px, w, h))
        for yy in range(120, 600, 10):
            off = (yy * w + 20) * 4
            px[off:off + 3] = b"\x36\x36\x36"
        self.assertFalse(C.panel_visible(px, w, h))
        for xx in range(150, 850, 40):
            off = (28 * w + xx) * 4
            px[off:off + 3] = b"\x34\x34\x34"
        self.assertTrue(C.panel_visible(px, w, h))


class Orbit(unittest.TestCase):
    def test_a_heading_just_short_of_a_full_turn_is_named_000(self):
        import subprocess
        here = os.path.dirname(os.path.abspath(__file__))
        for extra in ([], ["--self"]):
            r = subprocess.run([sys.executable, "-I", os.path.join(here, "orbit.py"), "--start", "359.7", "--steps", "1",
                                "--tag", "t", *extra], capture_output=True, text=True, timeout=60)
            self.assertIn("@shot t_000", r.stdout, r.stderr)


if __name__ == "__main__":
    unittest.main()
