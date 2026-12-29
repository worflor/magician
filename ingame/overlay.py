"""What is over the game: the pause banner, a menu, a frozen world. Standard library only.

The harness drives the game with keys and typed commands. A key that lands in the wrong place does more than nothing:
on 6909 a probe typed while the console was not taking input sent its letters to the game, `p` paused it ("GAME IS
PAUSED ... Press P to unpause") and `b` opened the Curiosity Catalog, and a whole pass filmed a frozen hero while its
reloads and clicks went into the shop. Nothing in the console log said so but one line. This module is how the
harness sees that state, live from a grab and afterwards from the frames a pass wrote:

    paused(log_text)          the game's own pause state, from console.log (`CCitadelGameRules:Pause = true`)
    blockers(get, w, h)       what covers the picture: the pause banner, or a menu's "ESC BACK" hint (the shop, its
                              build browser, every panorama page that Escape leaves); [] when nothing is
    frame_problems(png)       the same for a frame on disk
    frozen(burst_dir)         a burst whose frames are all one picture: a paused world (a live idle hero, snow and
                              particles move every frame)
    check_dir(dir, meant)     every frame of a scenario's folder: the problems, one line each

Positions are measured on 1920x1080 frames (6909) and scaled with the frame's height, the banner from the centre. Both
detectors were held against 38 frames of the paused pass (the banner in every frame where the HUD was drawn, the hint
in 35, the 3 others drawing no hint) and 600 frames of passes on 6868-6899 (none). The HUD hidden
(`citadel_hud_visible 0`) or panorama hidden (`r_drawpanorama 0`) hides both: a frame then cannot show a menu, which
is why the session checks with the HUD drawn before each scenario and reads the pause from the log.

    python -I overlay.py <png or folder>...     the problems found, exit 1 when there are any
"""
import os
import re
import sys
import zlib
import struct

PAUSE_RE = re.compile(r"CCitadelGameRules:Pause = (true|false)|CGameRules - (un)?paused on tick"
                      r"|Host activate: (Playing Demo)?|(Demo playback finished)")


def paused(log_text):
    """True when the game's last pause line says paused, False when it says unpaused, None with no line at all.
    A demo writes the same line when its playback is paused (`demo_pause`): that is no pause of the game."""
    return _state(log_text)[0]


def playing_demo(log_text):
    """True while a demo plays, by the game's whole log: its last host line is a demo's, and that demo has not ended."""
    return _state(log_text)[1]


def _state(log_text):
    state, demo = None, False
    for m in PAUSE_RE.finditer(log_text or ""):
        if m.group(0).startswith("Host activate") or m.group(4):   # a new map, a demo, or a demo's end: not paused
            state, demo = None, bool(m.group(3))
        elif not demo:
            state = m.group(1) == "true" if m.group(1) else m.group(2) is None
    return state, demo


def _frac(get, s, box, pred, cx=None):
    x0, y0, x1, y1 = box
    if cx is not None:   # positions from the frame's centre (a centred banner)
        x0, x1 = cx + (x0 - 960) * s, cx + (x1 - 960) * s
    else:
        x0, x1 = x0 * s, x1 * s
    y0, y1 = y0 * s, y1 * s
    n = hit = 0
    step = max(1, int(round(2 * s)))
    for y in range(int(y0), int(y1), step):
        for x in range(int(x0), int(x1), step):
            n += 1
            if pred(*get(x, y)):
                hit += 1
    return hit / max(n, 1)


def _cream(r, g, b):
    """The pause banner's title colour (255, 239, 215)."""
    return r >= 247 and abs(g - 239) <= 10 and abs(b - 215) <= 12


def _banner(get, s, cx):
    """"GAME IS PAUSED": cream title glyphs, centred, on a dark translucent box. The box takes the scene's tint, so
    its colour proves nothing; what does is that the glyphs are crisp: nearly every cream pixel of the title row has
    a dark box pixel within a stroke's width beside it. A muzzle flash or a glowing weapon can be just as cream in
    the same place, but its cream fades into bright glow (6909, a crossbow's flash: 0 of 477 cream pixels crisp;
    the banner 0.99, over a bright shop wall too). And the title fills its row: about a tenth of it is glyph. A cream
    coat with ink outlines under the row leaves a pixel or two in it, crisp every one (6965: 3 of 3)."""
    if _frac(get, s, (720, 360, 1200, 465), _cream, cx=cx) < 0.015:
        return False
    reach = max(2, int(round(8 * s)))
    step = max(1, int(round(2 * s)))
    lum = lambda p: 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2]
    row = n = crisp = 0
    for y in range(int(360 * s), int(398 * s), step):
        for x in range(int(cx - 240 * s), int(cx + 240 * s), step):
            row += 1
            if not _cream(*get(x, y)):
                continue
            n += 1
            if any(lum(get(xx, y)) <= 100 for d in range(1, reach + 1) for xx in (x - d, x + d)):
                crisp += 1
    return n >= 0.03 * row and crisp / n >= 0.6


def _lums(get, s, box):
    x0, y0, x1, y1 = (int(v * s) for v in box)
    step = max(1, int(round(2 * s)))
    out = []
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            r, g, b = get(x, y)
            out.append((0.299 * r + 0.587 * g + 0.114 * b, max(r, g, b) - min(r, g, b)))
    return out


def _menu_hint(get, s):
    cap = _lums(get, s, (22, 1043, 60, 1060))
    ring = _lums(get, s, (22, 1026, 60, 1033)) + _lums(get, s, (4, 1043, 14, 1060)) + _lums(get, s, (130, 1043, 170, 1058))
    if not cap or not ring:
        return False
    level = sorted(l for l, _ in cap)[len(cap) // 2]
    around = sorted(l for l, _ in ring)[len(ring) // 2]
    near = lambda px: sum(1 for l, sat in px if abs(l - level) <= 14 and sat <= 24) / len(px)
    back = _lums(get, s, (72, 1043, 127, 1058))
    return (55 <= level <= 135 and level - around >= 35 and near(cap) >= 0.45 and 0.12 <= near(back) <= 0.7
            and near(_lums(get, s, (130, 1043, 170, 1058))) <= 0.1 and near(_lums(get, s, (22, 1026, 60, 1033))) <= 0.15)


def _chat_bar(get, s, cx):
    """The chat input ("To (PARTY):"), open at the bottom centre: an even dark band, its label in white at the left,
    an empty field after it, and a band edge the picture above does not share. Enter is Chat by default, so an Enter
    that misses the console opens it, and every key after it is typed into the chat line (seen on build 6909)."""
    def at(x0, y0, x1, y1):
        return _lums(get, s, (cx / s + (x0 - 960), y0, cx / s + (x1 - 960), y1))
    band = at(900, 852, 1128, 877)
    if not band:
        return False
    level = sorted(l for l, _ in band)[len(band) // 2]
    even = sum(1 for l, _ in band if abs(l - level) <= 8) / len(band)
    label = at(792, 855, 872, 872)
    white = sum(1 for l, sat in label if l >= 185 and sat <= 40) / max(1, len(label))
    above = at(900, 836, 1128, 845)
    edge = abs(sorted(l for l, _ in above)[len(above) // 2] - level) if above else 0
    return level <= 90 and even >= 0.9 and 0.06 <= white <= 0.5 and edge >= 12


def blockers(get, w, h):
    """What covers the game in a picture whose pixel (x, y) is `get(x, y)` -> (r, g, b)."""
    s = h / 1080.0
    out = []
    # "GAME IS PAUSED" in crisp cream glyphs over a dark box, centred: 4% of the box at 1080p
    if _banner(get, s, w / 2.0):
        out.append("the pause banner (GAME IS PAUSED)")
    # the menu hint at the bottom left: a key cap (ESC) of translucent grey, so its hue follows what is behind it,
    # far brighter than the ring around it and even across, with BACK beside it in the same grey
    if _menu_hint(get, s):
        out.append("a menu (its ESC BACK hint: the shop, its builds, or another page)")
    if _chat_bar(get, s, w / 2.0):
        out.append("the chat input (To (PARTY):): keys go into the chat line")
    return out


def from_bgra(px, w):
    """A `get` over capture.grab's BGRA rows."""
    def get(x, y):
        i = (y * w + x) * 4
        return px[i + 2], px[i + 1], px[i]
    return get


def read_png(path):
    """(w, h, get) for an 8-bit RGB or RGBA PNG with filter-0 rows: what capture.py writes."""
    with open(path, "rb") as f:
        data = f.read()
    pos, idat, w, h, ch = 8, b"", 0, 0, 3
    while pos < len(data):
        n = struct.unpack(">I", data[pos:pos + 4])[0]
        t, d = data[pos + 4:pos + 8], data[pos + 8:pos + 8 + n]
        if t == b"IHDR":
            w, h = struct.unpack(">II", d[:8])
            ch = {2: 3, 6: 4}.get(d[9], 3)
        elif t == b"IDAT":
            idat += d
        pos += 12 + n
    raw = zlib.decompress(idat)
    stride = w * ch + 1
    if any(raw[y * stride] for y in range(0, h, max(1, h // 16))):
        raise ValueError(f"{path}: rows use PNG filters; only capture.py's unfiltered frames are read")

    def get(x, y):
        i = y * stride + 1 + x * ch
        return raw[i], raw[i + 1], raw[i + 2]
    return w, h, get, raw


def frame_problems(path):
    w, h, get, _ = read_png(path)
    return blockers(get, w, h)


def mean_diff(a, b):
    """Mean absolute difference of two decoded frames' bytes, sampled: grey levels."""
    if len(a) != len(b):
        return 255.0
    step = max(1, len(a) // 300000) * 3 + 1
    total = n = 0
    for i in range(0, len(a), step):
        total += abs(a[i] - b[i])
        n += 1
    return total / max(n, 1)


FROZEN = 0.12   # a live idle burst moves at least 0.2 between frames (look_idle, 6880); the paused pass 0.01-0.095


def frozen(burst_dir, limit=12):
    """The largest frame-to-frame change of a burst's first frames, when every one is under FROZEN: the world stood
    still. None when it moved, or when the folder holds fewer than four frames."""
    fs = sorted(f for f in os.listdir(burst_dir) if re.fullmatch(r"f\d{3}\.png", f))[:limit]
    if len(fs) < 4:
        return None
    frames = [read_png(os.path.join(burst_dir, f))[3] for f in fs]
    worst = max(mean_diff(frames[i], frames[i + 1]) for i in range(len(frames) - 1))
    return worst if worst < FROZEN else None


def check_dir(d, meant=()):
    """Every frame under `d`: a line per frame that shows the pause banner or a menu (frames in `meant` may show a
    menu: a scenario that films the shop on purpose), and a line per burst that stood still."""
    meant = {os.path.normcase(os.path.abspath(m)) for m in meant}
    out = []
    for root, _, files in os.walk(d):
        if any(re.fullmatch(r"f\d{3}\.png", f) for f in files):
            w = frozen(root)
            if w is not None:
                out.append(f"{os.path.relpath(root, d)}: the burst stood still (frames differ by {w:.3f} grey levels at "
                           f"most; a live game moves more than {FROZEN}): the game was paused or a menu covered it")
        for f in sorted(files):
            if not f.endswith(".png") or f.endswith("_sheet.png") or f.startswith("harness_fail"):
                continue
            p = os.path.join(root, f)
            try:
                found = frame_problems(p)
            except (ValueError, OSError, zlib.error) as e:
                out.append(f"{os.path.relpath(p, d)}: could not be read ({e})")
                continue
            if os.path.normcase(os.path.abspath(p)) in meant:
                found = [x for x in found if not x.startswith("a menu")]
            out.extend(f"{os.path.relpath(p, d)}: {x}" for x in found)
    return out


if __name__ == "__main__":
    args = sys.argv[1:]
    if not args or args[0] in ("-h", "--help", "help"):
        print(__doc__)
        sys.exit(0)
    bad = []
    for a in args:
        bad += check_dir(a) if os.path.isdir(a) else [f"{a}: {x}" for x in frame_problems(a)]
    print("\n".join(bad) if bad else "no overlay, menu or frozen burst found")
    sys.exit(1 if bad else 0)
