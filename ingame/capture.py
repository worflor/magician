"""Capture the Deadlock window from outside the game (retail has no screenshot or movie commands).

    python -I capture.py shot  <out.png>                      # one frame
    python -I capture.py burst <out_dir> --frames 24 --fps 12  # a sequence, for motion review (half res; --full),
                                                               # with frames.tsv: each frame's grab time
    python -I capture.py sheet <in_dir> <out.png> --cols 6     # contact sheet of a burst
                               [--prefix TAG_]                 # only the shots named TAG_<n>.png (a turntable)
    python -I capture.py crop  <in.png> <out.png> x0 y0 x1 y1 [--zoom 2]

On Windows it reads the window's own client area through PrintWindow, so a window on top of the game does not get
into the frame; when PrintWindow fails it copies the area off the desktop instead. On X11 it reads the window with
XGetImage (gameos.py). Works windowed and borderless; exclusive fullscreen can come back black, so launch.py starts the
game borderless. Standard library only: ctypes for the system's own capture, zlib for PNG. `sheet` and `crop` read
and write files only, and run anywhere.
"""
import os
import struct
import subprocess
import sys
import time
import zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import clihelp  # noqa: E402
import gameos  # noqa: E402


def find_window(title_part="Deadlock"):
    """The game's window (on Windows, class SDL_app; under Proton, class steam_app_1422450), or None."""
    return gameos.need_display().find_window(title_part)


def client_rect(hwnd):
    return gameos.need_display().client_rect(hwnd)


def grab(x, y, w, h, hwnd=None):
    """BGRA rows, top-down: the window's own content with hwnd, else a copy of the screen region."""
    return gameos.need_display().grab(x, y, w, h, hwnd)


def write_png(path, w, h, bgra):
    rows = []
    for y in range(h):
        row = bgra[y * w * 4:(y + 1) * w * 4]
        rgb = bytearray(w * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = row[2::4], row[1::4], row[0::4]
        rows.append(rgb)
    write_png_rgb(path, w, h, rows)


def write_png_rgb(path, w, h, rows):
    """An 8-bit RGB PNG from `h` rows of `w*3` bytes each. It takes its name only once it is whole: a burst is read
    while its encoder is still writing."""
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    raw = b"".join(b"\x00" + bytes(r) for r in rows)
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    part = f"{path}.{os.getpid()}.part"
    with open(part, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))
    os.replace(part, path)


def no_frames():
    """MAGICIAN_NO_FRAMES=1: a pass that only needs the game's log (a vanilla baseline) films nothing. Shots are
    skipped and a burst takes as long as it would have, so the scenario runs on the same clock."""
    return os.environ.get("MAGICIAN_NO_FRAMES", "") not in ("", "0")


ENCODING = ".encoding-"   # marker of a burst whose frames are still being written; holds the encoder's pid


def half(px, w, h, step):
    """BGRA pixels at 1/step size, nearest sample."""
    ow, oh = w // step, h // step
    rows = bytearray()
    for y in range(0, oh * step, step):
        row = px[y * w * 4:(y + 1) * w * 4]
        line = bytearray(ow * 4)
        for c in range(4):
            line[c::4] = row[c::4 * step][:ow]
        rows += line
    return bytes(rows), ow, oh


def encode_frames(out_dir, frames, w, h, step):
    """The burst's PNGs, f000.png on, from its grabbed BGRA frames."""
    for i, px in enumerate(frames):
        if step > 1:
            px, ow, oh = half(px, w, h, step)
        else:
            ow, oh = w, h
        write_png(os.path.join(out_dir, f"f{i:03d}.png"), ow, oh, px)


def encode_later(out_dir, frames, w, h, step):
    """Hand the grabbed frames to an encoder process and return at once: the game is not kept waiting while PNGs are
    compressed (a 14-frame full-size burst was about 3 s of it). The frames go to a spool file in the temp folder,
    the encoder runs below normal priority, and a `.encoding-<id>` marker (made before the encoder starts, holding its
    pid and start time once it runs) sits in the burst's folder until every frame is written; `wait_encoded` waits for it.
    MAGICIAN_SYNC_ENCODE=1 encodes in place, as before."""
    import tempfile
    token = f"{os.getpid()}-{time.time_ns()}"
    spool = os.path.join(tempfile.gettempdir(), f"magician-burst-{token}.raw")
    marker = os.path.join(out_dir, ENCODING + token)
    with open(spool, "wb") as f:
        f.write(struct.pack("<IIII", w, h, step, len(frames)))
        for px in frames:
            f.write(px)
    open(marker, "w").close()
    flags = 0x00004000 | 0x08000000 if os.name == "nt" else 0   # BELOW_NORMAL_PRIORITY_CLASS | CREATE_NO_WINDOW
    p = subprocess.Popen([sys.executable, "-I", os.path.abspath(__file__), "encode", spool, out_dir, marker],
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         creationflags=flags, close_fds=True)
    try:   # the pid goes in only while the marker is there: an encoder already done has removed it
        fd = os.open(marker, os.O_WRONLY | os.O_APPEND)
        os.write(fd, f"{p.pid} {gameos.process_started(p.pid) or 0:.3f}".encode())
        os.close(fd)
    except FileNotFoundError:
        pass
    return p.pid


def encode_spool(spool, out_dir, marker):
    """The encoder's half of encode_later: read the spool, write the frames, remove spool and marker."""
    try:
        with open(spool, "rb") as f:
            w, h, step, n = struct.unpack("<IIII", f.read(16))
            frames = [f.read(w * h * 4) for _ in range(n)]
        encode_frames(out_dir, frames, w, h, step)
    except BaseException as e:
        with open(os.path.join(out_dir, "encode_failed.txt"), "a", encoding="utf-8") as f:
            f.write(f"{spool}: {e!r}\n")
        raise
    finally:
        for p in (spool, marker):
            try:
                os.remove(p)
            except OSError:
                pass


def pending(root):
    """Markers of bursts under `root` whose frames are still being written: [(marker path, encoder pid or 0, when it started
    or None)]. The start time tells the encoder from a later process that was given a dead one's pid."""
    found = []
    for d, _, files in os.walk(root):
        for f in files:
            if f.startswith(ENCODING):
                try:
                    with open(os.path.join(d, f), encoding="utf-8") as fh:
                        pid, _, started = fh.read().strip().partition(" ")
                except OSError:
                    continue   # gone between the listing and the read: written
                try:
                    started = float(started) or None
                except ValueError:
                    started = None
                found.append((os.path.join(d, f), int(pid) if pid.isdigit() else 0, started))
    return found


def wait_encoded(root, timeout=600):
    """Wait until every burst under `root` is written. A marker whose encoder has died is reported, and so is one
    whose burst gained no frame for `timeout` seconds: (ok, [problems]). A loaded machine writes slowly (15 s a
    full-size frame with a compile and a render beside it), so it is the standstill that is timed, not the whole."""
    end, written = time.time() + timeout, -1
    while True:
        left = pending(root)
        if not left:
            failed = []
            for d, _, files in os.walk(root):
                if "encode_failed.txt" in files:
                    with open(os.path.join(d, "encode_failed.txt"), encoding="utf-8") as f:
                        failed += [f"{d}: {line.strip()}" for line in f if line.strip()]
            return not failed, failed
        dead = [(m, pid) for m, pid, started in left if pid and not gameos.process_alive(pid, started)]
        if dead:
            time.sleep(0.3)   # it may have finished between the two looks
            dead = [(m, pid) for m, pid in dead if os.path.exists(m)]
            if dead:
                return False, [f"{os.path.dirname(m)}: the encoder (pid {pid}) died before writing every frame"
                               for m, pid in dead]
        now = sum(f.endswith(".png") for m, _, _ in left for f in os.listdir(os.path.dirname(m)))
        if now != written:
            end, written = time.time() + timeout, now
        if time.time() > end:
            return False, [f"{os.path.dirname(m)}: no frame written for {timeout} s" for m, _, _ in left]
        time.sleep(0.2)


def read_png_rgb(path):
    """Minimal reader for the PNGs this tool writes (8-bit RGB, filter 0 rows)."""
    with open(path, "rb") as f:
        data = f.read()
    pos, idat, w, h = 8, b"", 0, 0
    while pos < len(data):
        n = struct.unpack(">I", data[pos:pos + 4])[0]
        t = data[pos + 4:pos + 8]
        d = data[pos + 8:pos + 8 + n]
        if t == b"IHDR":
            w, h = struct.unpack(">II", d[:8])
        elif t == b"IDAT":
            idat += d
        pos += 12 + n
    raw = zlib.decompress(idat)
    stride = w * 3 + 1
    return w, h, [raw[y * stride + 1:(y + 1) * stride] for y in range(h)]


def window_or_die():
    hwnd = find_window()
    if not hwnd:
        sys.exit("capture: no Deadlock game window is open")
    return (*client_rect(hwnd), None if "--screen" in sys.argv else hwnd)


def shot(out):
    if no_frames():
        print(f"CAPTURE {out} skipped (MAGICIAN_NO_FRAMES)")
        return
    x, y, w, h, hwnd = window_or_die()
    write_png(out, w, h, grab(x, y, w, h, hwnd))
    print(f"CAPTURE {out} {w}x{h}")


def frame_times(grabbed, wall0):
    """`frames.tsv`: one line a frame, its file, seconds from the burst's first grab, and the wall clock (Unix time)
    it was grabbed at, so a burst can be lined up with anything else that keeps time (a key log, another
    recording). `grabbed` is [(seconds since the first grab, pixels)], `wall0` the wall clock of the first grab."""
    lines = ["file\tsecs\twall"]
    for i, (t, _) in enumerate(grabbed):
        lines.append(f"f{i:03d}.png\t{t:.4f}\t{wall0 + t:.4f}")
    return "\n".join(lines) + "\n"


def burst(out_dir, frames, fps):
    if no_frames():
        time.sleep(max(0, frames - 1) / fps)
        print(f"BURST {out_dir} skipped (MAGICIAN_NO_FRAMES), {frames} frames' time")
        return
    x, y, w, h, hwnd = window_or_die()
    os.makedirs(out_dir, exist_ok=True)
    grabbed, t0, wall0 = [], time.perf_counter(), time.time()
    for i in range(frames):   # grab everything first, encode after: encoding would wreck the frame timing
        target = t0 + i / fps
        while time.perf_counter() < target:
            time.sleep(0.001)
        grabbed.append((time.perf_counter() - t0, grab(x, y, w, h, hwnd)))
    step = 1 if "--full" in sys.argv else 2   # bursts feed contact sheets: half resolution is 4x less disk (D: is tight)
    with open(os.path.join(out_dir, "frames.tsv"), "w", encoding="utf-8") as f:
        f.write(frame_times(grabbed, wall0))
    pixels = [px for _, px in grabbed]
    if os.environ.get("MAGICIAN_SYNC_ENCODE", "") not in ("", "0"):
        encode_frames(out_dir, pixels, w, h, step)
        how = "written"
    else:
        how = f"encoding in pid {encode_later(out_dir, pixels, w, h, step)}"
    print(f"BURST {out_dir} {frames} frames {w // step}x{h // step}, {grabbed[-1][0]:.2f}s, {how}")


def sheet(in_dir, out, cols, scale, prefix=""):
    files = sorted(f for f in os.listdir(in_dir) if f.endswith(".png") and f.startswith(prefix) and not f.endswith("_sheet.png") and (not prefix or f[len(prefix):-4].isdigit()))
    if not files:
        sys.exit(f"capture: no {prefix}*.png frames in {in_dir}")
    imgs = [read_png_rgb(os.path.join(in_dir, f)) for f in files]
    scale = scale or max(1, imgs[0][0] // 480)   # default: ~480 px cells whatever the frame size
    w, h = imgs[0][0] // scale, imgs[0][1] // scale
    if not w or not h:
        sys.exit(f"capture: --scale {scale} leaves nothing of a {imgs[0][0]}x{imgs[0][1]} frame")
    rows_n = (len(imgs) + cols - 1) // cols
    W, H = w * cols, h * rows_n
    canvas = [bytearray(W * 3) for _ in range(H)]
    for k, (iw, ih, rows) in enumerate(imgs):
        place(canvas, (k % cols) * w, (k // cols) * h, w, h, iw, ih, rows)
    write_png_rgb(out, W, H, canvas)
    print(f"SHEET {out} {len(imgs)} frames")


def place(canvas, ox, oy, w, h, iw, ih, rows):
    """Sample a frame (`ih` RGB rows of `iw` pixels) into the `w`x`h` cell at (ox, oy), nearest sample. A frame whose
    size is a whole multiple of the cell's is sampled by slicing whole rows (a 14-frame sheet: 0.2 s, not 2.9 s);
    any other size (crops from different shots) a pixel at a time, by its own scale."""
    if iw % w == 0 and ih % h == 0:
        s, t = iw // w, ih // h
        for yy in range(h):
            src = rows[yy * t]
            line = canvas[oy + yy]
            for c in range(3):
                line[ox * 3 + c:(ox + w) * 3:3] = src[c::3 * s][:w]
        return
    sx, sy = iw / w, ih / h
    for yy in range(h):
        src = rows[min(ih - 1, int(yy * sy))]
        line = canvas[oy + yy]
        for xx in range(w):
            p = min(iw - 1, int(xx * sx)) * 3
            line[(ox + xx) * 3:(ox + xx) * 3 + 3] = src[p:p + 3]


def frame_has_detail(path):
    """True when `path` decoded to a non-empty RGB image with more than one solid pixel color."""
    w, h, rows = read_png_rgb(path)
    if not w or not h or not rows:
        return False
    solid = rows[0][:3] * w
    return any(row != solid for row in rows)


if __name__ == "__main__":
    a = sys.argv[1:]
    if a[:1] and a[0] in ("--help", "-h", "help"):
        print(__doc__)
        sys.exit(0)

    def opt(name, default, lowest=1):
        return clihelp.number(a, name, default, int, lowest=lowest)

    if not a:
        sys.exit(__doc__)
    if a[0] == "shot":   # shot <out.png> or shot --out <out.png> (the flag used to be taken as the file name)
        rest = [v for v in a[1:] if v != "--screen"]
        if "--out" in rest:
            rest = rest[rest.index("--out") + 1:]
        if not rest or rest[0].startswith("-"):
            sys.exit("capture: shot needs an output path: capture.py shot <out.png> (or --out <out.png>)")
        shot(rest[0])
    elif a[0] == "burst":
        burst(a[1], opt("--frames", 24), opt("--fps", 12))
    elif a[0] == "crop":   # crop <in.png> <out.png> x0 y0 x1 y1 [--zoom 2]
        w, h, rows = read_png_rgb(a[1])
        x0, y0, x1, y1 = (int(v) for v in a[3:7])
        z = opt("--zoom", 2)
        out_rows = []
        for y in range(y0, y1):
            src = rows[y][x0 * 3:x1 * 3]
            line = bytearray()
            for x in range(0, len(src), 3):
                line += src[x:x + 3] * z
            out_rows += [line] * z
        W, H = (x1 - x0) * z, (y1 - y0) * z
        bgra = bytearray()
        for line in out_rows:
            px = bytearray(W * 4)
            px[0::4], px[1::4], px[2::4] = line[2::3], line[1::3], line[0::3]
            bgra += px
        write_png(a[2], W, H, bytes(bgra))
        print(f"CROP {a[2]} {W}x{H}")
    elif a[0] == "sheet":
        sheet(a[1], a[2], opt("--cols", 6), opt("--scale", 0, 0), clihelp.value(a, "--prefix", ""))
    elif a[0] == "encode":   # encode <spool> <out_dir> <marker>: the background half of a burst (encode_later starts it)
        encode_spool(a[1], a[2], a[3])
    elif a[0] == "wait":     # wait <dir> [--timeout S]: until every burst under it is written
        ok, problems = wait_encoded(a[1], opt("--timeout", 600, 0))
        for p in problems:
            print("capture:", p)
        sys.exit(0 if ok else 1)
    else:
        sys.exit(__doc__)
