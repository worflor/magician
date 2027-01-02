"""The screens that draw the hero on `hero_ui`, inside a held `magician session` (MAGICIAN_GAME_HOLDER set by the
caller): the hero page (Esc, SWAP HERO, hover the hero's card) and the dashboard's Play pages.

    python -I heropage.py <out dir> (--card TEMPLATE.png | --card-at X,Y) [--from-match] [--page] [--play] [--tag NAME]

--from-match  the session is in a sandbox match: `disconnect` first, then wait for the hideout.
--page        the hero page: the roster, a neighbour hovered, then the hero (a burst from the hover, 8 fps for 3 s,
              2 fps for 10 s, then the held frame), twice; back to the hideout.
--play        the Play page (a ScenePanel on map ui/hero_select_b, which also stays up while queued): the ways in
              (the hideout's Play button, walked up to, then panorama events) are tried until the screen changes; a
              burst and the held frame; back to the hideout. Nothing is queued.
--card        the hero's card as the roster draws it (a crop of a roster capture), found by template match; or
--card-at     its centre in a 1920x1080 roster capture (columns x 111 + 83 n, rows y 213, 345, 478, 612, 745).
--tag         a subfolder of <out> for this run (several runs in one session: before and after a change).
Without --page or --play, both. The input is the harness's own (console.py: focus checked before every key; the cursor
placed absolutely).
"""
import ctypes
import ctypes.wintypes as wt
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import clihelp  # noqa: E402
import console as C  # noqa: E402
import capture as K  # noqa: E402

SWAP_HERO = (265, 765)


def opt(name):
    return clihelp.value(sys.argv, name)


def move(x, y):
    u = ctypes.windll.user32   # looked up here: the module imports on a system with no windll
    C.focus_game()
    hwnd = u.FindWindowW(None, "Deadlock")
    p = wt.POINT(int(x), int(y))
    if hwnd:
        u.ClientToScreen(hwnd, ctypes.byref(p))
    u.SetCursorPos(p.x, p.y)
    time.sleep(0.15)


def click(x, y):
    move(x, y)
    C.mouse("mouse1")


def shot(out, name):
    K.shot(os.path.join(out, name))


def burst(out, name, frames, fps):
    d = os.path.join(out, name)
    os.makedirs(d, exist_ok=True)
    t0 = time.time()
    for i in range(frames):
        K.shot(os.path.join(d, "f%03d.png" % i))
        dt = t0 + (i + 1) / fps - time.time()
        if dt > 0:
            time.sleep(dt)


def menu_open(png):
    """The Esc menu's red EXIT GAME button (some 3000-4000 red pixels in this box when open, none in the hideout).
    Not brightness: the hideout's snow fills the menu's text area once the hero has walked (6909, 2026-12-11)."""
    from PIL import Image
    im = Image.open(png).convert("RGB").resize((1920, 1080)).crop((80, 890, 250, 950))
    return sum(1 for r, g, b in im.getdata() if r > 120 and g < 90 and b < 90 and r > 1.8 * g) > 1500


def lit():
    from PIL import Image
    x, y, w, h, hwnd = K.window_or_die()
    im = Image.frombuffer("RGBA", (w, h), K.grab(x, y, w, h, hwnd), "raw", "BGRA", 0, 1).convert("L").resize((64, 36))
    return sum(im.getdata()) / (64 * 36)


def find_card(png, template, at, log):
    if at:
        return at
    import cv2
    img, tpl = cv2.imread(png), cv2.imread(template)
    if img is None or tpl is None:
        raise SystemExit(f"no roster capture or card template ({png}, {template})")
    if img.shape[1] != 1920:
        img = cv2.resize(img, (1920, 1080))
    r = cv2.matchTemplate(img[120:900, 40:880], tpl, cv2.TM_CCOEFF_NORMED)
    _, best, _, loc = cv2.minMaxLoc(r)
    cx, cy = 40 + loc[0] + tpl.shape[1] // 2, 120 + loc[1] + tpl.shape[0] // 2
    log.write("card match %.3f at %d %d\n" % (best, cx, cy))
    if best < 0.55:
        raise SystemExit(f"the card template matched nothing on the roster (best {best:.2f}); see {png}")
    return cx, cy


def esc(n=1, wait=1.5):
    for _ in range(n):
        C.focus_game()
        C.tap("esc", 0.08)
        time.sleep(wait)


def page(out, template, at, log):
    p = os.path.join(out, "01_menu.png")
    shot(out, "01_menu.png")
    tries = 0
    while not menu_open(p):                               # already open (a step before left it so): no Esc
        if tries == 4:
            raise SystemExit(f"the Esc menu did not open; see {p}")
        esc(1, 2.0)
        shot(out, "01_menu.png")
        tries += 1
    click(*SWAP_HERO)
    time.sleep(3)
    move(1700, 100)
    time.sleep(1)
    shot(out, "02_roster.png")
    x, y = find_card(os.path.join(out, "02_roster.png"), template, at, log)
    ox = x + 83 if x < 700 else x - 83
    for take in range(2):
        move(ox, y)
        time.sleep(3)
        move(x, y)
        burst(out, "page_take%d_serve" % take, 24, 8)
        burst(out, "page_take%d_settle" % take, 20, 2)
        shot(out, "page_take%d_held.png" % take)
    move(1700, 100)
    esc(2, 2.0)
    shot(out, "03_back.png")


def changed(a, b):
    """How far two captures differ (mean absolute difference of 64x36 greys, 0..255)."""
    from PIL import Image
    x = Image.open(a).convert("L").resize((64, 36))
    y = Image.open(b).convert("L").resize((64, 36))
    return sum(abs(p - q) for p, q in zip(x.getdata(), y.getdata())) / (64 * 36)


# Ways into the Play page, tried in turn until the screen changes. The Play button is the hideout's fountain, dead
# ahead of the spawn and some 15 m off; its interact needs the hero beside it, so the first way walks up to it in short
# steps (W held), trying the interact command after each. Then the panorama events, which did nothing on 6909.
WALK_STEPS, WALK_STEP_S = 10, 0.5
PLAY_EVENTS = ["CitadelShowPlayPage()", "CitadelNavigateToPlayPage()", "CitadelPartyOpenPlayPage()"]


def try_play(out, name, cmds, log, walk=0.0):
    """Walk (W held), then capture, run the commands, capture again: only what the commands did is compared."""
    if walk:
        C.focus_game()
        C.press("w", False)
        time.sleep(walk)
        C.press("w", True)
        time.sleep(1.0)
    shot(out, name + "_pre.png")
    for cmd in cmds:
        C.Console().run(cmd)
    time.sleep(2.5)
    shot(out, name + ".png")
    d = changed(os.path.join(out, name + "_pre.png"), os.path.join(out, name + ".png"))
    log.write("%s (%s%s): changed %.1f\n" % (name, "walk %.1f s; " % walk if walk else "", "; ".join(cmds), d))
    return d


# the interact: the use key's own command (+use, on K by default) and the hideout's button command
USE = ["+use", "-use", "citadel_hideout_use"]


def play(out, log):
    shot(out, "play_before.png")
    C.Console().run("citadel_hideout_button_interact_distance 300")
    tries = [("play_walk%d" % i, USE, WALK_STEP_S if i else 0.0) for i in range(WALK_STEPS)]
    tries += [("play_event%d" % i, ["panorama_dispatch_event " + e], 0.0) for i, e in enumerate(PLAY_EVENTS)]
    for name, cmds, walk in tries:
        if try_play(out, name, cmds, log, walk) > 12:     # the page covers the hideout; nothing else moved
            burst(out, "play", 12, 2)
            shot(out, "play_held.png")
            esc(1, 2.0)
            shot(out, "play_closed.png")
            if menu_open(os.path.join(out, "play_closed.png")):
                esc(1, 2.0)                               # Esc went past the page to the menu: close it
            return
    log.write("the Play page did not open\n")


def main():
    if clihelp.asked(sys.argv[1:]):
        print(__doc__.strip())
        return
    if len(sys.argv) < 2:
        sys.exit("usage: python -I heropage.py <out dir> (--card TEMPLATE.png | --card-at X,Y) [--from-match] [--page] [--play] [--tag NAME]")
    out = sys.argv[1]
    if opt("--tag"):
        out = os.path.join(out, opt("--tag"))
    os.makedirs(out, exist_ok=True)
    template = opt("--card")
    at = tuple(int(v) for v in opt("--card-at").split(",")) if opt("--card-at") else None
    if not template and not at:
        raise SystemExit("name the hero's card: --card TEMPLATE.png or --card-at X,Y")
    do_page = "--page" in sys.argv or "--play" not in sys.argv
    do_play = "--play" in sys.argv or "--page" not in sys.argv
    log = open(os.path.join(out, "heropage.log"), "a", encoding="utf-8")
    if "--from-match" in sys.argv:
        C.Console().run("disconnect")
        log.write("disconnect typed\n")
        time.sleep(10)
        t0 = time.time()
        while time.time() - t0 < 300 and lit() < 15:
            time.sleep(5)
        time.sleep(30)                                   # the hideout's preload
    shot(out, "00_hideout.png")
    if do_page:
        page(out, template, at, log)
    if do_play:
        play(out, log)
    log.write("HEROPAGE_DONE\n")
    print("HEROPAGE_DONE", out)


if __name__ == "__main__":
    main()
