"""Assemble a release from a bundle.json spec. Python stdlib plus Pillow (previews only).

    python bundle.py <bundle.json> [--out DIR] [--zip] [--target dmm|divine] [--magician EXE] [--no-valve-check]

One release, one zip, the same everywhere: the woflo.dev store and any DMM mod source serve it, a player can copy its
paks by hand, and Divine Skins takes it as the upload. So it holds only what all of them take (Divine refuses programs,
scripts, installers, archives, JSON and checksum files):

    pakNN_dir.vpk ...       the paks, at the top
    README.md  README.txt (the same text without Markdown marks)  CHANGELOG.md
    previews/*.png|jpg

What the zip once said about itself (DMM's mod-interchange.json, the draft mod.config.json, SHA256SUMS.txt) is written
beside it instead, as <zip>.release.json: the components (each mod: id, name, description, order, optional, its pak
with sha256 and size), the release, build, date and game build, the previews, and the zip's own name, size and sha256.
The store records it into its manifest (`store.py record`); a mod source (source.py) reads the components from the
spec. No mod manager reads those files from inside a zip: DMM installs every .vpk an archive holds, in the order a
source's plan gives.

Spec keys: name, slug, author, hero, category, description, version, game_build, out, readme (copied as README.md),
mods [{slug, name, description, order, files [{name, src}], gamebanana_id, optional, category, hero}],
previews [{src, out, crop [l,t,r,b], made, edited}], allowed_overlap [paths that may live in two paks; the lower-order mod wins],
warnings [strings].
What the spec says once can be used in its texts: {game_build}, {release}, {version} and {date}, in any other text of the
spec (warnings, out, zip, a description) and in the readme and the page descriptions, are put in from those keys. The
changelog is history and is copied as it is. A readme, a warning, a description or the changelog's section for this
release that names another game build than `game_build` is refused, and so is a readme that opens a line with another
Version than `release`. A sentence about a picture may name the build it was taken on.
A preview's `made` says how the picture was made (game, viewer, tools, sfm, blender, render, drawn, ai: source.py's
MADE), and `edited: true` that it was retouched or put together; the mod source shows it as a badge on the picture.
A mod's own `category` or `hero` overrides the spec's: give an add-on pak (a voice pak beside a skin) its own category,
e.g. "Voice Lines", or Deadlock Mod Manager sees two skins for one hero and offers to swap one out.
Community metadata (all optional): release (the public semver, e.g. "1.0.0"; `version` stays the internal build),
date (YYYY-MM-DD, also the zip's file times), nsfw (true/false: say it explicitly, DMM treats a missing value as
unknown and hides it with adult content), hero_id and content_type (DMM's taxonomy ids,
https://deadlockmods.app/v1/taxonomy.json, e.g. "lash" and "skins"), tags [strings], license (SPDX id), link (the
mod's page), thumbnail_url (an image URL), gamebanana_id, changelog (a file copied as CHANGELOG.md), zip (the zip's
base name for --zip).
Relative paths resolve against the spec's folder; `~/` means the folder that holds this repository.
scenes [{src, hero, about}]: the optional full hero-page scene, for what a pak cannot carry (the page map's lights).
src is a scene patch folder (`magician scene make`: scene-patch.txt + files/), about says in a sentence what the full
scene adds, hero must be the patch's. Each is built against this machine's game (scene_block.py): our files
go into the zip as hero-page-scene.vpk (paths under scene/, which no game loads), and the README gains a section with
two blocks of Windows PowerShell to paste, install and undo, that rebuild the map from the player's own game; no
script file ships. The old key `bundle_magician` is read and left out with a note: a release carries no program.

The player's README is the mod's own (`readme`): it says which pak number to use, what the mod conflicts with and how
to install by hand, which is what Divine asks of a readme.

choice {id, label, of [mod slugs], default}: mods a player picks one of, as four colours of one skin (mod-source.md, "One
listing, several versions of the mod"). They are never installed together, so they may share a path and a pak name. With
every mod naming its `zip` (a plain name ending in .zip), each zip is a download of its own: the bundle folder holds a
folder for each, all with the same readme, changelog and previews, and the facts list them as `zips` in place of `zip`.

--zip writes <zip>.zip beside the bundle folder: one top-level folder named like the zip, files in sorted order with
the spec's date, so the same inputs give the same zip. With a `divine` block it refuses a zip over Divine's 300 MB.
The newest earlier release of the mod is looked for beside it (by its .release.json, else by the zip's name with an
earlier version in it), and each pak is compared with the one it held: the files that are new, gone or different, by
kind, with everything named in <zip>.changes.txt.

Checks before it writes anything: the spec has every key it needs, each name is one plain file or folder name,
and every source exists; no path lives in two paks unless listed in `allowed_overlap`; no compiled file is
byte-identical to Valve's file at the same path (crc against pak01_dir.vpk), so a Valve file can never ride along;
no mod has a lint error (its paks as one, by its own magician.allow), so nothing ships that `magician install` refuses;
no two paks that can be installed together share a name; nothing goes in that a release zip does not take. The bundle is built in a new folder
beside `out` and swapped in when it is complete. What it put there is recorded beside it (<out>.made.json), and an
existing `out` is replaced only when it is empty, or all it holds is in that record, unchanged: anything else is named
and nothing is touched. The two checks against the installed game, Valve's files and lint, are what --no-valve-check
leaves out, for a machine without the game.

--target divine writes the Divine Skins page kit (docs/reference/divine-skins.md) from the spec's `divine` block: the
listing for the upload form, the thumbnail and gallery. The file to upload is the release zip itself, so build it
first with --zip; the kit names it with its size and sha256. Into `divine.out` (or --out):

    thumbnail.jpg    16:9, 1920x1080 when the source allows, never under 960x540
    gallery/NN-<name>.jpg   at least two in-game screenshots; renders only as extras, labelled
    description.md   the page text, for Divine's Markdown editor
    listing.txt      every form field in the form's order, ready to paste, with the AI answers and the zip to upload
    SHA256SUMS.txt   of the kit's own files (the kit is never uploaded as a whole)

divine keys: out, title, category (default "Hero Skins"), hero, theme, features [..], tags [..], license (default
"CC BY-NC 4.0"), file_name (default "Main"), thumbnail {src, crop}, gallery [{src, crop, out, caption,
kind: "game"|"render"}], youtube, short, description (a Markdown file), links [{label, url}],
changelog [{tag: added|fixed|changed|removed|improved, text}], ai {art, models, sound, voice, code, text, page:
none|helped|partly|mostly; tools [Divine's ids, e.g. "claude"]; tools_other; notes [..]}. The picture order is the
spec's, as given.
"""
import contextlib, hashlib, json, os, re, shutil, subprocess, sys, tempfile, time, zipfile, zlib

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ingame"))
import clihelp  # noqa: E402
import gamepaths  # noqa: E402  (the game as magician finds it)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import source  # noqa: E402  (how a picture was made: one list, the mod source's)

GAME_PAK = os.path.join(gamepaths.try_game(), "citadel", "pak01_dir.vpk")
TOOLS = os.path.dirname(os.path.abspath(__file__))


def plain_text(md):
    """README.md as plain text for README.txt: no **, backticks or # marks; headings underlined. A fenced code block
    keeps every line as written (a player copies it from either file); only its fences go."""
    out, code = [], False
    for line in md.splitlines():
        if line.startswith("```"):
            code = not code
            continue
        if code:
            out.append(line)
            continue
        h = re.match(r"^(#{1,6})\s+(.*)$", line)
        line = re.sub(r"\*\*(.+?)\*\*", r"\1", h.group(2) if h else line).replace("`", "")
        line = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r"\1 (\2)", line)
        out.append(line)
        if h:
            out.append(("=" if len(h.group(1)) == 1 else "-") * len(line))
    return "\r\n".join(out) + "\r\n"


def resolve(base, p):
    if p.startswith("~/"):
        return os.path.join(ROOT, p[2:])
    return p if os.path.isabs(p) else os.path.join(base, p)


IMAGE_EXT = (".png", ".jpg", ".jpeg", ".webp")
TOP_FILES = ("README.md", "README.txt", "CHANGELOG.md")


def build_scenes(spec, base, out):
    """The spec's scenes against this machine's game: [(hero, our files, the result's sha256)], with
    hero-page-scene.vpk written into `out`. Exits when a scene does not build the patch's tested result."""
    if not spec.get("scenes"):
        return []
    import scene_block, scene_install
    try:
        game = gamepaths.game()
    except LookupError as e:
        sys.exit(f"scenes are built against the game, which was not found: {e}")
    scenes = []
    for sc in spec["scenes"]:
        try:
            hero, ours, sha = scene_block.scene_release(resolve(base, sc["src"]), game)
        except scene_install.Refused as e:
            sys.exit(f"scene {sc['src']}: {e}")
        if sc.get("hero") and sc["hero"] != hero:
            sys.exit(f"scene {sc['src']} is for {hero}, and the spec says {sc['hero']}")
        if any(h == hero for h, _o, _s in scenes):
            sys.exit(f"two scenes for {hero}")
        scenes.append((hero, ours, sha))
        print(f"  scene {hero}: {len(ours)} files of ours, the map built from the game {sha[:12]}")
    with open(os.path.join(out, scene_block.DATA_NAME), "wb") as f:
        f.write(scene_block.data_vpk(scenes))
    return scenes


def retry(step, *args):
    """A file step that waits out another program: on Windows a folder written a moment ago can refuse to move or go
    while the indexer or a virus scanner still holds a handle in it."""
    for attempt in range(20):
        try:
            return step(*args)
        except PermissionError:
            if attempt == 19:
                raise
            time.sleep(0.25)


MADE = "magician-bundle-made"


def marker(folder):
    """The record of what bundle.py put in `folder`, kept beside it so the folder holds only the release."""
    return os.path.normpath(folder) + ".made.json"


def not_ours(folder, record):
    """Why `folder` may not be replaced, or None: it is missing or empty, or all it holds is listed in `record` as
    bundle.py wrote it. The first file or folder that is not is named."""
    if not os.path.lexists(folder):
        return None
    if not os.path.isdir(folder) or os.path.islink(folder):
        return f"{folder} is not a folder"
    if not os.listdir(folder):
        return None
    try:
        with open(record, encoding="utf-8") as f:
            made = json.load(f)
        files = dict(made["files"]) if made.get("format") == MADE else None
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        files = None
    if files is None:
        return (f"there is no record of what bundle.py put in it ({record}), so nothing in it can be told from your own "
                "files. If it is an earlier bundle and holds nothing you want, move it away or delete it yourself; or give --out another folder")
    folders = {"/".join(r.split("/")[:n]) for r in files for n in range(1, r.count("/") + 1)}
    for dp, ds, fs in os.walk(folder):
        ds.sort()
        for name in ds + sorted(fs):
            path = os.path.join(dp, name)
            rel = os.path.relpath(path, folder).replace(os.sep, "/")
            if name in ds:
                if rel in folders and not os.path.islink(path):
                    continue
            elif rel in files and not os.path.islink(path) and sha256(path) == files[rel]:
                continue
            what = "has changed since bundle.py wrote it" if rel in files else "was not made by bundle.py"
            return f"{rel} {what}. Move it out, or give --out another folder"
    return None


def refuse_unless_ours(folder):
    why = not_ours(folder, marker(folder))
    if why:
        sys.exit(f"refusing to replace {folder}: {why}")


def swap_in(built, final):
    """Put a finished folder where the last good one was, and record what it holds. The last one is moved aside and
    only the files its record lists are removed from it, so nothing bundle.py did not write is ever deleted."""
    refuse_unless_ours(final)
    record = marker(final)
    files = {rel: sha256(os.path.join(built, rel)) for rel in walk(built)}
    aside = None
    if os.path.isdir(final):
        old = []
        if os.listdir(final):
            with open(record, encoding="utf-8") as f:
                old = list(json.load(f)["files"])
        aside = tempfile.mkdtemp(prefix=os.path.basename(final) + ".old-", dir=os.path.dirname(final))
        os.rmdir(aside)
        retry(os.replace, final, aside)
    retry(os.replace, built, final)
    with open(record + ".tmp", "w", encoding="utf-8", newline="\n") as f:
        json.dump({"format": MADE, "version": 1, "files": files}, f, indent=2, ensure_ascii=False)
    retry(os.replace, record + ".tmp", record)
    if aside:
        for rel in old:
            if os.path.isfile(os.path.join(aside, rel)):
                retry(os.remove, os.path.join(aside, rel))
        for dp, _, _ in os.walk(aside, topdown=False):
            try:
                retry(os.rmdir, dp)
            except OSError:
                print(f"left {dp}: it holds something bundle.py did not make")


@contextlib.contextmanager
def building(final):
    """A new folder beside `final` to build in, removed if the build does not finish. It is made new every time, so
    no folder of that name that was there before (an earlier `.partial`, or yours) is ever written into or removed."""
    os.makedirs(os.path.dirname(final), exist_ok=True)
    out = tempfile.mkdtemp(prefix=os.path.basename(final) + ".partial-", dir=os.path.dirname(final))
    try:
        yield out
    finally:
        # still there only when the build stopped: everything in it is this run's
        if os.path.isdir(out):
            shutil.rmtree(out, ignore_errors=True)


def zip_name(spec):
    """The release zip's base name: the spec's zip, else <slug>-<release>."""
    return spec.get("zip") or f"{spec['slug']}-{spec.get('release') or spec['version']}"


def downloads(spec):
    """The release's zips, in the mods' order: [(its base name, its folder in the bundle, its mods)]. One, at the top of the
    bundle, unless the mods name theirs."""
    mods = sorted(spec["mods"], key=lambda m: m["order"])
    if not any(m.get("zip") for m in mods):
        return [(zip_name(spec), "", mods)]
    of = {}
    for m in mods:
        of.setdefault(m["zip"], []).append(m)
    return [(z[:-4], z[:-4], ms) for z, ms in of.items()]


def together(spec, a, b):
    """Whether a player can have both mods installed: not when they are two of a choice."""
    either = (spec.get("choice") or {}).get("of", [])
    return not (a != b and a in either and b in either)


def walk(folder):
    """Every file under `folder`, as sorted forward-slash paths relative to it."""
    return sorted(os.path.relpath(os.path.join(dp, f), folder).replace(os.sep, "/") for dp, _, fs in os.walk(folder) for f in fs)


def allowed_member(rel):
    """What a release zip may hold, so one zip serves the store, DMM and Divine Skins (which takes the paks, readme
    text and images, and refuses programs, scripts, installers, archives, JSON and checksum files): the paks at the
    top, README.md, README.txt and CHANGELOG.md, and images under previews/."""
    if "/" not in rel:
        return rel in TOP_FILES or rel.lower().endswith(".vpk")
    d, f = rel.split("/", 1)
    return d == "previews" and "/" not in f and f.lower().endswith(IMAGE_EXT)


def said(r):
    """What a magician run said on its way out, on one line."""
    lines = [l.strip() for l in (r.stderr or r.stdout or "").splitlines() if l.strip()]
    return lines[-1].removeprefix("magician: ") if lines else f"exit {r.returncode}"


def listing(exe, vpk):
    try:
        r = subprocess.run([exe, "ls", vpk], capture_output=True, text=True, encoding="utf-8", errors="replace")
    except OSError as e:
        sys.exit(f"{exe} did not run: {e}")
    if r.returncode:
        sys.exit(f"{vpk} can't be read: {said(r)}")
    return {l.split("\t")[0]: l.split("\t")[1] for l in r.stdout.splitlines() if "\t" in l}


def lint_errors(doc):
    """The findings that stop `magician install`, from a `lint --json` document, each on a line of its own."""
    return [f"{f['code']} {f['path'] or ''}: {f['message']}" for f in doc["findings"] if f["severity"] == "error" and not f["allowed"]]


def lint(exe, spec_path, mod):
    """Refuse a mod `magician install` would refuse: its paks linted as one, by its own magician.allow."""
    args = [exe, "lint"] + [f["_src"] for f in mod["files"]] + ["--json"]
    folder = os.path.dirname(spec_path)
    while not os.path.isfile(os.path.join(folder, "mod.toml")):
        if os.path.dirname(folder) == folder:
            folder = None
            break
        folder = os.path.dirname(folder)
    r = subprocess.run(args + (["--project", os.path.join(folder, "mod.toml")] if folder else []), capture_output=True, text=True, encoding="utf-8", errors="replace")
    try:
        doc = json.loads(r.stdout)
    except ValueError:
        doc = {}
    if doc.get("schema") != "magician.lint/1":
        sys.exit(f"mod {mod['slug']} could not be linted: {doc.get('error') or said(r)}")
    errors = lint_errors(doc)
    if errors:
        more = f"\n  and {len(errors) - 5} more" if len(errors) > 5 else ""
        sys.exit(f"mod {mod['slug']}: lint finds {len(errors)} error(s), so `magician install` would refuse it:\n  " + "\n  ".join(errors[:5]) + more)
    print(f"lint {mod['slug']}: no error, {doc['counts']['warnings']} warning(s)")


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def plain_name(v):
    """One file or folder name: what the spec's names become inside the bundle, so never a path out of it."""
    return isinstance(v, str) and v not in ("", ".", "..") and not re.search(r'[/\\:\x00-\x1f]', v)


# What a folder bundle carried before 0.7.0 and a release zip no longer does. A readme that sends the player to one of
# these, or to a pak under files/, describes a zip they do not have.
TEMPLATE_LINE = "(Say what it is, in a few plain sentences.)"   # newcmd.rs writes it
OLD_LAYOUT = (("mod-interchange.json", "mod-interchange.json"), ("mod.config.json", "mod.config.json"),
              ("SHA256SUMS", "a SHA256SUMS file"), ("Open export file", "DMM's Open export file, which needs mod-interchange.json"))


def readme_problem(md, spec):
    """Why the player's readme does not match the zip it ships in, or None: it names a file the zip does not hold, or
    a pak by a path or a name the zip does not use, or a Deadlock build the release is not built for."""
    for needle, what in OLD_LAYOUT:
        if needle in md:
            return f"it names {what}; the release zip holds only the paks, the readme, the changelog and previews/"
    if TEMPLATE_LINE in md:
        return f"it still holds the line `magician new` left to be filled in: {TEMPLATE_LINE}"
    m = re.search(r"files/[0-9]{4}-[a-z0-9-]+/", md)
    if m:
        return f"it puts a pak under {m.group(0)}; the release zip has its paks at the top"
    paks = {f["name"] for mod in spec["mods"] for f in mod["files"]}
    named = set(re.findall(r"\bpak[0-9]{2}_dir\.vpk\b", md)) - {"pak01_dir.vpk", "pak99_dir.vpk"}
    # a file that is no pak is refused on its own, by the build
    if all(re.fullmatch(r"pak[0-9]{2}_dir\.vpk", p) for p in paks) and named - paks:
        return f"it names {', '.join(sorted(named - paks))}, which the release does not carry (it carries {', '.join(sorted(paks))})"
    said = other_build(md, spec)
    if said:
        return said
    release = str(spec.get("release") or "")
    for v in re.findall(r"^\W*Version ([0-9]+(?:\.[0-9]+)+)(?=\W*$|[,;:.]?\s*\(|[,;:.] )", md, re.M):
        if release and v != release:
            return f"it says Version {v}, and this is {release}: write {{release}} there, and it is always this one's"
    return None


PICTURED = re.compile(r"\b(screenshots?|screengrabs?|pictures?|images?|previews?|photos?|stills?|shots?|videos?|clips?|filmed)\b", re.I)


def other_build(text, spec, heading=False):
    """Why a text of the release names another game build than it is for, or None: a "Deadlock build" or "game build"
    (one, or a list without this one) that is not `game_build`, outside a sentence about a picture. `heading`: a bare
    "build 6899" counts too, as a changelog's heading writes it."""
    ours = spec.get("game_build")
    if ours is None:
        return None
    word = r"(?:(?:deadlock|game)\s+)?" if heading else r"(?:deadlock|game)\s+"
    for sentence in re.split(r"(?<=[.!?])\s+|\n\s*\n|\n(?=\s*[-*#|>])", text):
        if PICTURED.search(sentence):
            continue
        for m in re.finditer(r"\b" + word + r"builds?\s+([0-9]{3,}(?:(?:\s*,\s*|\s+)(?:and\s+|or\s+|to\s+)?[0-9]{3,})*)", sentence, re.I):
            if str(ours) not in re.findall(r"[0-9]+", m.group(1)):
                return (f"it says \"{' '.join(m.group(0).split())}\", and the release is for build {ours}: write "
                        "{game_build} there, and it is always this one's")
    return None


def changelog_problem(text, spec):
    """Why the changelog's section for this release does not match it, or None. Older sections keep their builds."""
    release = str(spec.get("release") or "")
    at = [m.start() for m in re.finditer(r"^#{1,3} ", text, re.M)] + [len(text)]
    for a, b in zip(at, at[1:]):
        head, _, body = text[a:b].partition("\n")
        if release and re.search(r"(?<![0-9.])" + re.escape(release) + r"(?![0-9.])", head):
            why = other_build(head, spec, heading=True) or other_build(body, spec)
            # its history is written once and stays, so nothing is put in for it
            return why and why.split(": write", 1)[0]
    return None


def put_in(text, spec, where):
    """A text with the spec's build, release and date put in where it asks for them."""
    try:
        return source.filled(text, spec)
    except ValueError as e:
        sys.exit(f"{where}: {e}")


def check_spec(spec, base, args, target="dmm"):
    """Everything the bundle will read, before anything is written: a spec that fails later would leave a half-built
    bundle where the last good one was."""
    if not isinstance(spec, dict):
        sys.exit("the spec is not a JSON object")
    for k in ("name", "slug", "author", "hero", "description", "version"):
        if not isinstance(spec.get(k), (str, int)) or spec.get(k) == "":
            sys.exit(f"the spec needs {k}")
    if not plain_name(spec["slug"]):
        sys.exit(f"slug {spec['slug']!r} must be a plain name")
    if not isinstance(spec.get("mods"), list) or not spec["mods"]:
        sys.exit("the spec needs mods: [...]")
    for m in spec["mods"]:
        if not isinstance(m, dict) or not all(k in m for k in ("slug", "name", "description", "order", "files")):
            sys.exit(f"each mod needs slug, name, description, order and files: {m!r}")
        if not plain_name(m["slug"]) or not isinstance(m["order"], int) or not isinstance(m["files"], list) or not m["files"]:
            sys.exit(f"mod {m.get('slug')!r}: a plain slug, an integer order and a list of files")
        names = [f.get("name") for f in m["files"] if isinstance(f, dict)]
        if len(names) != len(m["files"]) or not all(plain_name(n) for n in names) or len(set(names)) != len(names) or not all(isinstance(f.get("src"), str) for f in m["files"]):
            sys.exit(f"mod {m['slug']}: every file needs a plain, unique name and a src")
    source.read_choice(spec, "the spec")
    zips = [m.get("zip") for m in spec["mods"]]
    if any(zips):
        for m in spec["mods"]:
            if not plain_name(m.get("zip")) or not m["zip"].lower().endswith(".zip") or len(m["zip"]) < 5:
                sys.exit(f"mod {m['slug']}: zip is the plain name of the download it is in, ending in .zip; once one mod says it, all do")
        if len({z.lower() for z in zips}) != len(set(zips)):
            sys.exit("two zips have one name but for capitals, which Windows takes for one file")
        if target == "divine" and len(set(zips)) > 1:
            sys.exit(f"Divine Skins gets one zip, and this release is {len(set(zips))}: give it a spec of its own")
    for sc in spec.get("scenes", []):
        if not isinstance(sc, dict) or not isinstance(sc.get("src"), str) or not os.path.isfile(os.path.join(resolve(base, sc["src"]), "scene-patch.txt")):
            sys.exit(f"each scene needs a src: a scene patch folder (scene-patch.txt and files/): {sc!r}")
        if not isinstance(sc.get("about"), str) or not sc["about"].strip():
            sys.exit(f"each scene needs `about`: a sentence for the README on what the full scene adds: {sc!r}")
        if not re.fullmatch(r"[a-z0-9_]+", str(sc.get("hero", ""))):
            sys.exit(f"each scene needs its hero (lowercase letters, digits and underscores; the mod source reads it): {sc!r}")
    if spec.get("scenes") and not spec.get("readme"):
        sys.exit("a spec with scenes needs a readme: the scene's install block is a section of it")
    for pv in spec.get("previews", []):
        if not isinstance(pv, dict) or not plain_name(pv.get("out")) or not os.path.isfile(resolve(base, str(pv.get("src", "")))):
            sys.exit(f"each preview needs a src that exists and a plain out name: {pv!r}")
        source.made_of(pv, f"preview {pv['out']}")
    for k in ("readme", "changelog"):
        if spec.get(k) and not os.path.isfile(resolve(base, spec[k])):
            sys.exit(f"{k} {resolve(base, spec[k])} does not exist")
    for k, problem_of in (("readme", readme_problem), ("changelog", changelog_problem)):
        if spec.get(k):
            path = resolve(base, spec[k])
            with open(path, encoding="utf-8") as f:
                text = f.read()
            problem = problem_of(put_in(text, spec, path) if k == "readme" else text, spec)
            if problem:
                sys.exit(f"{k} {path}: {problem}")
    texts = [(f"warning {w!r}", w) for w in spec.get("warnings", [])] + [("the description", spec["description"])]
    texts += [(f"mod {m['slug']}'s description", m["description"]) for m in spec["mods"]]
    for what, text in texts:
        why = other_build(str(text), spec)
        if why:
            sys.exit(f"{what}: {why}")
    if spec.get("zip") is not None and not plain_name(spec["zip"]):
        sys.exit(f"zip {spec['zip']!r} must be a plain name")
    if spec.get("date") is not None:
        day = source.iso_date(spec["date"])
        if not day:
            sys.exit(f"date {spec['date']!r} is not YYYY-MM-DD")
        if not 1980 <= day.year <= 2107:
            sys.exit(f"date {spec['date']!r} is outside 1980 to 2107, the years a zip can record")
    out = spec.get("divine", {}).get("out") if target == "divine" and isinstance(spec.get("divine"), dict) else spec.get("out")
    if out is None and "--out" not in args:
        sys.exit("the spec has no out and no --out was given")


# Divine Skins, read from its wiki, Content Rules and upload form (2026-11-27): docs/reference/divine-skins.md.
DIVINE_MAX_ZIP = 300 * 1000 * 1000          # "up to 300 MB"; the decimal reading, so a kit never sits on the edge
DIVINE_THUMB_MIN = (960, 540)
DIVINE_GALLERY_MAX = 5 * 1024 * 1024        # the form refuses a gallery image over 5 MB, other images over 10 MB
DIVINE_THUMB_MAX = 10 * 1024 * 1024
DIVINE_AREAS = (("art", "Art"), ("models", "Models"), ("sound", "Sound"), ("voice", "Voice"), ("code", "Code"),
                ("text", "Text"), ("page", "Mod page"))
DIVINE_LEVELS = {"none": "No AI", "helped": "AI helped", "partly": "Partly AI-made", "mostly": "Mostly AI-made"}
DIVINE_TOOLS = {"chatgpt": "ChatGPT", "claude": "Claude", "gemini": "Gemini", "copilot": "GitHub Copilot",
                "cursor": "Cursor", "midjourney": "Midjourney", "stable_diffusion": "Stable Diffusion / Flux",
                "firefly": "Adobe Firefly / Generative Fill", "nano_banana": "Nano Banana", "leonardo": "Leonardo",
                "meshy": "Meshy", "tripo": "Tripo", "hunyuan3d": "Hunyuan3D", "topaz": "Topaz",
                "upscayl": "Upscayl / ESRGAN", "elevenlabs": "ElevenLabs", "rvc": "RVC", "suno": "Suno",
                "stable_audio": "Stable Audio", "other": "Other"}
DIVINE_TAGS = ("added", "fixed", "changed", "removed", "improved")


def check_divine(spec, base):
    """The `divine` block, before anything is written: what Divine's form or review would refuse is refused here."""
    d = spec.get("divine")
    if not isinstance(d, dict):
        sys.exit("--target divine needs a divine block in the spec")
    for k in ("title", "short", "description", "thumbnail", "gallery", "ai"):
        if not d.get(k):
            sys.exit(f"divine needs {k}")
    page = resolve(base, d["description"])
    if not os.path.isfile(page):
        sys.exit(f"divine description {page} does not exist")
    with open(page, encoding="utf-8-sig") as f:
        why = other_build(put_in(f.read(), spec, page), spec)
    if why:
        sys.exit(f"divine description {page}: {why}")
    if d.get("zip") is not None and not plain_name(d["zip"]):
        sys.exit(f"divine zip {d['zip']!r} must be a plain name")
    release = str(spec.get("release") or spec["version"])
    if len(release) > 32 or re.search(r"[<>\x00-\x1f]", release):
        sys.exit(f"version {release!r}: Divine takes 32 characters at most, without < or >")
    imgs = [d["thumbnail"]] + list(d["gallery"])
    for im in imgs:
        if not isinstance(im, dict) or not os.path.isfile(resolve(base, str(im.get("src", "")))):
            sys.exit(f"each divine image needs a src that exists: {im!r}")
    for g in d["gallery"]:
        if g.get("kind") not in ("game", "render"):
            sys.exit(f"each gallery image is kind game or render: {g!r}")
        if g.get("out") is not None and not plain_name(g["out"]):
            sys.exit(f"gallery out {g['out']!r} must be a plain name")
    if sum(g["kind"] == "game" for g in d["gallery"]) < 2:
        sys.exit("divine gallery needs at least two in-game screenshots (kind game): Divine sends nothing to review "
                 "with fewer, and renders count only as extras")
    ai = d["ai"]
    for area, _ in DIVINE_AREAS:
        if ai.get(area, "none") not in DIVINE_LEVELS:
            sys.exit(f"divine ai {area}: one of {', '.join(DIVINE_LEVELS)}")
    tools = ai.get("tools", [])
    if any(t not in DIVINE_TOOLS for t in tools):
        sys.exit(f"divine ai tools: Divine's ids only ({', '.join(DIVINE_TOOLS)})")
    if any(ai.get(a) in ("partly", "mostly") for a, _ in DIVINE_AREAS) and not tools:
        sys.exit("divine ai: a part that is partly or mostly AI-made needs the tools")
    if "other" in tools and not (0 < len(str(ai.get("tools_other", "")).strip()) <= 80):
        sys.exit("divine ai: tool other needs tools_other, 80 characters at most")
    cl = d.get("changelog", [{"tag": "added", "text": "First release."}])
    if not 0 < len(cl) <= 30 or any(c.get("tag") not in DIVINE_TAGS or not 0 < len(str(c.get("text", "")).strip()) <= 200 for c in cl):
        sys.exit(f"divine changelog: 1 to 30 lines, each a tag ({', '.join(DIVINE_TAGS)}) and 200 characters at most")


def divine_image(src, crop, dst, max_bytes, thumb=False):
    """One picture as Divine takes it: JPEG, the thumbnail cropped to 16:9 and no wider than 1920, a gallery image no
    longer than 2560 on its long side; quality stepped down until it fits the form's limit. Returns the size."""
    from PIL import Image
    with Image.open(src) as f:
        im = f.convert("RGB")
    if crop:
        im = im.crop(tuple(crop))
    if thumb:
        w, h = im.size
        if w * 9 > h * 16:
            nw = h * 16 // 9
            im = im.crop(((w - nw) // 2, 0, (w - nw) // 2 + nw, h))
        elif w * 9 < h * 16:
            nh = w * 9 // 16
            im = im.crop((0, (h - nh) // 2, w, (h - nh) // 2 + nh))
        if im.size[0] < DIVINE_THUMB_MIN[0] or im.size[1] < DIVINE_THUMB_MIN[1]:
            sys.exit(f"thumbnail {src}: {im.size[0]}x{im.size[1]} after the 16:9 crop; Divine wants at least 960x540")
        if im.size[0] > 1920:
            im = im.resize((1920, 1080), Image.LANCZOS)
    elif max(im.size) > 2560:
        im.thumbnail((2560, 2560), Image.LANCZOS)
    for q in (92, 88, 84, 80, 75, 70):
        im.save(dst, "JPEG", quality=q, optimize=True, progressive=False)
        if os.path.getsize(dst) <= max_bytes:
            return im.size
    sys.exit(f"{src}: over {max_bytes // (1024 * 1024)} MB even at quality 70")


def divine_listing(spec, d, zname, zip_size, zip_sha, thumb, gallery, description, zpath):
    """listing.txt: Divine's upload form, field by field in its order, with the text to paste."""
    release = spec.get("release") or spec["version"]
    ai = d["ai"]
    used = [a for a, _ in DIVINE_AREAS if ai.get(a, "none") != "none"]
    L = [f"Divine Skins listing: {d['title']}",
         "Written by magician bundle --target divine. Paste field by field; nothing here has been submitted.", "",
         "== New mod", "Game: Deadlock", f"Mod name: {d['title']}", "",
         "== Basic info", f"Category: {d.get('category', 'Hero Skins')}", f"Hero: {d.get('hero', spec['hero'])}",
         f"Theme: {d['theme']}" if d.get("theme") else "Theme: (pick one on the form if one fits)",
         f"Feature: {', '.join(d['features'])}" if d.get("features") else "Feature: (pick on the form)",
         f"Tags (type each, press Enter): {', '.join(d.get('tags', spec.get('tags', [])))}",
         f"License: {d.get('license', 'CC BY-NC 4.0')}", "",
         "== Files", f"File name: {d.get('file_name', 'Main')}",
         f"Upload: {zname} ({zip_size / 1e6:.1f} MB, sha256 {zip_sha}): the release zip, {zpath}",
         f"Version (if the form asks): {release}",
         "Changelog (if the form asks):"]
    L += [f"  {c['tag'].capitalize()}: {c['text']}" for c in d.get("changelog", [{"tag": "added", "text": "First release."}])]
    L += ["", "== Media", f"Thumbnail: thumbnail.jpg ({thumb[0]}x{thumb[1]})", "Gallery, in this order:"]
    L += [f"  {name} ({w}x{h}, {'in-game screenshot' if g['kind'] == 'game' else 'render, say so in its caption'})"
          + (f": {g['caption']}" if g.get("caption") else "") for name, (w, h), g in gallery]
    L += [f"YouTube: {d['youtube']}" if d.get("youtube") else "YouTube: (none)", "",
          "== Content labels", f"Is this mod NSFW (18+)? {'Yes' if spec.get('nsfw') else 'No'}",
          f"Did AI make or help make any part of this mod or its page? {'Yes' if used else 'No'}"]
    if used:
        L += [f"  {label}: {DIVINE_LEVELS[ai.get(a, 'none')]}" for a, label in DIVINE_AREAS]
        tools = [DIVINE_TOOLS[t] for t in ai.get("tools", [])]
        L += [f"  AI tools: {', '.join(tools)}" if tools else "  AI tools: (none asked)"]
        if "other" in ai.get("tools", []):
            L.append(f"  Other tool: {ai['tools_other']}")
    L += ["  Notes for whoever fills the form (not a form field):"] + [f"    {n}" for n in ai.get("notes", [])] if ai.get("notes") else []
    L += ["", "== Description", "Short (no field for it on the documented form; for a post, or a field the form adds):",
          d["short"], "", "Links:"]
    L += [f"  {l['label']}: {l['url']}" for l in d.get("links", [])] or ["  (none)"]
    L += ["", "Description (description.md, between the lines; Markdown):", "-" * 72, description.rstrip("\n"), "-" * 72]
    return "\n".join(L) + "\n"


def build_divine(spec, base, out, lists):
    """The Divine kit: the page and listing fields for the upload form, built beside `out` and swapped in when
    complete. The file uploaded is the release zip itself (bundle.py --zip), the same one the store and DMM serve:
    the kit names it, with its size and sha256, from the release facts written beside it."""
    d = spec["divine"]
    name = zip_name(spec)
    side = os.path.join(os.path.dirname(os.path.abspath(resolve(base, spec["out"]))), name + ".release.json") if spec.get("out") else None
    rel = json.load(open(side, encoding="utf-8")) if side and os.path.isfile(side) else {}
    z = rel.get("zip")
    if not z or rel.get("release") != str(spec.get("release") or spec["version"]):
        sys.exit(f"build the release zip first (bundle.py {spec.get('slug')} spec --zip): the kit names the zip Divine "
                 f"gets, and {side or 'the spec has no out'} has no zip of this release")
    zpath = os.path.join(os.path.dirname(side), z["name"])
    if not os.path.isfile(zpath) or sha256(zpath) != z["sha256"]:
        sys.exit(f"{zpath} is not the zip {side} describes: rebuild it with --zip")
    paks = sorted(c["sha256"] for c in rel["components"])
    if paks != sorted(sha256(f["_src"]) for m in spec["mods"] for f in m["files"]):
        sys.exit(f"{z['name']} holds other paks than the spec names: rebuild it with --zip")
    if z["size"] > DIVINE_MAX_ZIP:
        sys.exit(f"{z['name']} is {z['size'] / 1e6:.1f} MB; Divine takes 300 MB at most")
    final = out
    with building(final) as out:
        kit_into(spec, base, out, z, zpath)
        swap_in(out, final)
    print("divine kit ->", final)


def kit_into(spec, base, out, z, zpath):
    """The kit's files, written into `out`."""
    d = spec["divine"]
    os.makedirs(os.path.join(out, "gallery"))
    sums = []
    t = d["thumbnail"]
    thumb = divine_image(resolve(base, t["src"]), t.get("crop"), os.path.join(out, "thumbnail.jpg"), DIVINE_THUMB_MAX, thumb=True)
    sums.append(f"{sha256(os.path.join(out, 'thumbnail.jpg'))}  thumbnail.jpg")
    gallery = []
    for i, g in enumerate(d["gallery"], 1):
        stem = os.path.splitext(g.get("out") or os.path.basename(g["src"]))[0]
        gname = f"{i:02d}-{stem}.jpg"
        size = divine_image(resolve(base, g["src"]), g.get("crop"), os.path.join(out, "gallery", gname), DIVINE_GALLERY_MAX)
        gallery.append((f"gallery/{gname}", size, g))
        sums.append(f"{sha256(os.path.join(out, 'gallery', gname))}  gallery/{gname}")
    description = put_in(open(resolve(base, d["description"]), encoding="utf-8-sig").read().replace("\r\n", "\n"), spec, resolve(base, d["description"]))
    with open(os.path.join(out, "description.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(description)
    sums.append(f"{sha256(os.path.join(out, 'description.md'))}  description.md")
    with open(os.path.join(out, "listing.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(divine_listing(spec, d, z["name"], z["size"], z["sha256"], thumb, gallery, description, zpath))
    sums.append(f"{sha256(os.path.join(out, 'listing.txt'))}  listing.txt")
    with open(os.path.join(out, "SHA256SUMS.txt"), "w", newline="\n") as f:
        f.write("\n".join(sorted(sums, key=lambda s: s.split("  ", 1)[1])) + "\n")
    print(f"upload  {zpath} ({z['size'] / 1e6:.1f} MB): the release zip")
    print(f"thumbnail {thumb[0]}x{thumb[1]}, gallery {len(gallery)} ({sum(g['kind'] == 'game' for _, _, g in gallery)} in game)")


def main():
    args = sys.argv[1:]
    if clihelp.asked(args):
        print(__doc__)
        return
    if not args:
        sys.exit(__doc__)
    spec_path = os.path.abspath(args[0])
    base = os.path.dirname(spec_path)
    try:
        spec = json.load(open(spec_path, encoding="utf-8-sig"))
    except (OSError, ValueError) as e:
        sys.exit(f"{spec_path}: {e}")

    def flag(k):
        if k not in args:
            return None
        i = args.index(k)
        if i + 1 >= len(args) or args[i + 1].startswith("--"):
            sys.exit(f"{k} needs a value")
        return args[i + 1]

    if isinstance(spec, dict):
        spec = put_in(spec, spec, spec_path)
    target = flag("--target") or "dmm"
    if target not in ("dmm", "divine"):
        sys.exit(f"--target {target}: dmm (the default, a Deadlock Mod Manager bundle) or divine (a Divine Skins kit)")
    check_spec(spec, base, args, target)
    if target == "divine":
        check_divine(spec, base)
    exe = flag("--magician") or gamepaths.magician()
    out = os.path.abspath(resolve(base, flag("--out") or (spec["divine"]["out"] if target == "divine" else spec["out"])))
    # `out` is replaced at the end: never one that holds the spec, and never one that holds anything bundle.py did not
    # write there, which is said before anything is touched
    if os.path.normcase(base + os.sep).startswith(os.path.normcase(out + os.sep)):
        sys.exit(f"refusing to build into {out}: it holds the spec")
    refuse_unless_ours(out)

    lists = {}
    for m in spec["mods"]:
        for f in m["files"]:
            f["_src"] = resolve(base, f["src"])
            if not os.path.isfile(f["_src"]):
                sys.exit(f"missing {f['_src']}")
            lists[(m["slug"], f["name"])] = listing(exe, f["_src"])
    owner, allowed = {}, set(spec.get("allowed_overlap", []))
    for (slug, name), files in lists.items():
        for p in files:
            had = next((o for o in owner.get(p, []) if together(spec, o[0], slug)), None)
            if had and p not in allowed:
                sys.exit(f"{p} is in both {'/'.join(had)} and {slug}/{name}")
            owner.setdefault(p, []).append((slug, name))
    if "--no-valve-check" not in args:
        valve = listing(exe, GAME_PAK)
        for (slug, name), files in lists.items():
            same = [p for p, c in files.items() if valve.get(p) == c]
            if same:
                sys.exit(f"{slug}/{name} carries {len(same)} file(s) byte-identical to Valve's, e.g. {same[0]}")
        print("valve check: no file is byte-identical to the game's")
        for m in spec["mods"]:
            lint(exe, spec_path, m)
    for pth in sorted(allowed):
        print("overlap allowed (lower order wins):", pth)
    if target == "divine":
        build_divine(spec, base, out, lists)
        return

    if spec.get("bundle_magician"):
        print("bundle_magician left out: a release zip carries no programs")
    gb_ids = [m.get("gamebanana_id") for m in spec["mods"] if m.get("gamebanana_id")]
    if spec.get("gamebanana_id") and len(spec["mods"]) != 1:
        sys.exit("a spec-level gamebanana_id needs a one-mod bundle; give each mod its own gamebanana_id")
    if len(set(map(str, gb_ids))) != len(gb_ids):
        sys.exit("two mods share a gamebanana_id")
    if "nsfw" in spec and not isinstance(spec["nsfw"], bool):
        sys.exit("nsfw must be true or false")
    mods = sorted(spec["mods"], key=lambda m: m["order"])
    paks = [(m, f) for m in mods for f in m["files"]]
    zips = downloads(spec)
    folder_of = {m["slug"]: folder for _, folder, ms in zips for m in ms}
    for i, (m, f) in enumerate(paks):
        for n, g in paks[:i]:
            if f["name"].lower() == g["name"].lower() and (folder_of[m["slug"]] == folder_of[n["slug"]] or together(spec, m["slug"], n["slug"])):
                sys.exit(f"two paks share a name, {f['name']}: a player who has both would have them side by side in one folder")
    if not all(f["name"].lower().endswith(".vpk") for _, f in paks):
        sys.exit("a mod's files are paks (.vpk): the release zip carries nothing else of the mod")
    for p in spec.get("previews", []):
        if not p["out"].lower().endswith(IMAGE_EXT):
            sys.exit(f"preview {p['out']}: an image ({', '.join(IMAGE_EXT)})")
    name, several = zip_name(spec), len(zips) > 1

    # Built beside `out` and swapped in when complete, so a failure leaves the last good bundle where it was.
    final = out
    components = []
    with building(final) as out:
        for _, folder, _ in zips:
            os.makedirs(os.path.join(out, folder), exist_ok=True)
        for m, f in paks:
            dst = os.path.join(out, folder_of[m["slug"]], f["name"])
            shutil.copyfile(f["_src"], dst)
            crc = zlib.crc32(open(dst, "rb").read()) & 0xFFFFFFFF
            components.append({"id": m["slug"], "name": m["name"], "description": m["description"], "order": m["order"],
                               "optional": bool(m.get("optional", False)), "pak": f["name"], "sha256": sha256(dst),
                               "size": os.path.getsize(dst)})
            for k in ("category", "hero", "gamebanana_id"):
                if m.get(k) is not None:
                    components[-1][k] = m[k]
            if several:
                components[-1]["zip"] = m["zip"]
            print(f"  {folder_of[m['slug']] + '/' if several else ''}{f['name']}  {os.path.getsize(dst) / 1e6:.1f} MB  crc32 {crc:08x}  {len(lists[(m['slug'], f['name'])])} files")
        # What every zip holds is made once, in the first, and copied into the others.
        top, own = os.path.join(out, zips[0][1]), {f["name"] for m, f in paks if folder_of[m["slug"]] == zips[0][1]}
        if spec.get("previews"):
            from PIL import Image
            os.makedirs(os.path.join(top, "previews"))
            for p in spec["previews"]:
                im = Image.open(resolve(base, p["src"])).convert("RGB")
                if p.get("crop"):
                    im = im.crop(tuple(p["crop"]))
                jpg = p["out"].lower().endswith((".jpg", ".jpeg"))
                im.save(os.path.join(top, "previews", p["out"]), optimize=True, **({"quality": 90} if jpg else {}))
                print("  preview", p["out"], im.size)
        scenes = build_scenes(spec, base, top)
        if spec.get("readme"):
            md = put_in(open(resolve(base, spec["readme"]), encoding="utf-8").read(), spec, spec["readme"])
            if scenes:
                import scene_block
                about = " ".join(sc["about"].strip() for sc in spec["scenes"])
                md = md.rstrip("\n") + "\n\n" + scene_block.readme_section(scenes, about)
            with open(os.path.join(top, "README.md"), "w", encoding="utf-8", newline="\n") as f:
                f.write(md)
            # Windows opens .txt on a double-click; .md asks which app to use.
            with open(os.path.join(top, "README.txt"), "w", encoding="utf-8", newline="") as f:
                f.write(plain_text(md))
        if spec.get("changelog"):
            shutil.copyfile(resolve(base, spec["changelog"]), os.path.join(top, "CHANGELOG.md"))
        for rel in [r for r in walk(top) if r not in own]:
            for _, folder, _ in zips[1:]:
                os.makedirs(os.path.dirname(os.path.join(out, folder, rel)), exist_ok=True)
                shutil.copyfile(os.path.join(top, rel), os.path.join(out, folder, rel))
        bad = [r for _, folder, _ in zips for r in walk(os.path.join(out, folder)) if not allowed_member(r)]
        if bad:
            sys.exit(f"the release would carry {bad[0]}, which a release zip does not take")
        swap_in(out, final)
    out = final
    print("bundle ->", out)

    # What the zip no longer says about itself (DMM's interchange, the draft package manifest, SHA256SUMS): the store
    # records it from here, beside the zip, never in it.
    release = {"format": "magician-release", "version": 1, "name": spec["name"], "slug": spec["slug"],
               "author": spec["author"], "hero": spec["hero"], "release": str(spec.get("release") or spec["version"]),
               "build": str(spec["version"]), "date": spec.get("date"), "game_build": spec.get("game_build"),
               "folder": os.path.basename(out), "components": components,
               "previews": [p["out"] for p in spec.get("previews", [])],
               "readme": bool(spec.get("readme")), "changelog": bool(spec.get("changelog")),
               "warnings": spec.get("warnings", [])}
    if scenes:
        import scene_block
        release["scenes"] = [{"hero": h, "sha256": sha} for h, _ours, sha in scenes]
        release["scene_data"] = scene_block.DATA_NAME
    if spec.get("choice"):
        release["choice"] = spec["choice"]
    if "--zip" in args:
        stamp = tuple(map(int, spec["date"].split("-"))) + (12, 0, 0) if spec.get("date") else (1980, 1, 1, 0, 0, 0)
        most = DIVINE_MAX_ZIP if isinstance(spec.get("divine"), dict) else None
        made = [write_zip(os.path.join(out, folder), os.path.join(os.path.dirname(out), zname + ".zip"), stamp, most)
                for zname, folder, _ in zips]
        if several:
            release["zips"] = [{"component": ms[0]["slug"], **z} for z, (_, _, ms) in zip(made, zips)]
        else:
            release["zip"] = made[0]
    side = os.path.join(os.path.dirname(out), name + ".release.json")
    with open(side, "w", encoding="utf-8", newline="\n") as f:
        json.dump(release, f, indent=2, ensure_ascii=False)
        f.write("\n")
    print("release facts ->", side)
    new = []
    for zname, folder, ms in zips:
        mine = [(c, f["_src"]) for c, (m, f) in zip(components, paks) if folder_of[m["slug"]] == folder]
        if not what_changed(exe, os.path.dirname(out), zname, dict(release, components=[c for c, _ in mine]), [src for _, src in mine]):
            new.append(", ".join(m["name"] for m in ms))
    if len(new) == len(zips):
        print(f"no earlier release of {spec['slug']} beside it, so nothing to compare with")
    elif new:
        print(f"new in this release: {'; '.join(new)}")


def write_zip(folder, dst, stamp, most=None):
    """`folder` as the zip `dst`, in one top-level folder named like it, and what the facts say of it."""
    name = os.path.basename(dst)
    with zipfile.ZipFile(dst + ".tmp", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for rel in walk(folder):
            info = zipfile.ZipInfo(f"{name[:-4]}/{rel}", date_time=stamp)
            info.compress_type = zipfile.ZIP_DEFLATED
            setattr(info, "compress_level" if hasattr(info, "compress_level") else "_compresslevel", 9)  # renamed in 3.13
            info.external_attr = 0o100644 << 16
            with open(os.path.join(folder, rel), "rb") as src, z.open(info, "w") as w:
                shutil.copyfileobj(src, w, 1 << 20)
    size = os.path.getsize(dst + ".tmp")
    if most and size > most:
        os.remove(dst + ".tmp")
        sys.exit(f"{name} would be {size / 1e6:.1f} MB; Divine takes 300 MB at most, and this spec has a divine block")
    os.replace(dst + ".tmp", dst)
    print(f"zip -> {dst} ({size / 1e6:.1f} MB)")
    return {"name": name, "sha256": sha256(dst), "size": size}


def number(release):
    """1.0.10 as (1, 0, 10), so releases sort as a person counts them; None for anything else."""
    return tuple(map(int, release.split("."))) if re.fullmatch(r"[0-9]+(\.[0-9]+)+", str(release)) else None


def last_release(folder, name, release):
    """The newest earlier release of the same mod in `folder`: (its number, its zip, {component id: pak}, or None when
    only the zip's name says it is one)."""
    ours = number(release["release"])
    if not ours:
        return None
    found = {}
    stem = re.escape(name).replace(re.escape(release["release"]), r"([0-9]+(?:\.[0-9]+)+)", 1)
    for f in sorted(os.listdir(folder)):
        path = os.path.join(folder, f)
        m = re.fullmatch(stem + r"\.zip", f)
        if m and m.groups() and number(m.group(1)):
            found.setdefault(number(m.group(1)), (m.group(1), path, None))
        if f.endswith(".release.json"):
            try:
                with open(path, encoding="utf-8") as fh:
                    d = json.load(fh)
                ids = {c["id"] for c in release["components"]}      # of several zips, the one that held these
                was = d["zip"] if "zip" in d else next((z for z in d["zips"] if z["component"] in ids), None)
                if was is None:
                    continue
                old, zpath = number(d["release"]), os.path.join(folder, was["name"])
                if d["slug"] == release["slug"] and old and os.path.isfile(zpath):
                    found[old] = (d["release"], zpath, {c["id"]: c["pak"] for c in d["components"] if c.get("zip", was["name"]) == was["name"]})
            except (OSError, ValueError, KeyError, TypeError):
                continue
    earlier = [v for v in found if v < ours]
    return found[max(earlier)] if earlier else None


KINDS = (("models", ("vmdl_c", "vmesh_c", "vphys_c")), ("clips", ("vnmclip_c", "vnmskel_c", "vnmgraph_c", "vanim_c", "vseq_c")),
         ("materials", ("vmat_c",)), ("textures", ("vtex_c",)), ("sounds", ("vsnd_c", "vsndevts_c", "vsndstck_c")),
         ("effects", ("vpcf_c", "vsnap_c")))


def kind_of(path):
    """What a player would call a file of a pak."""
    if path.startswith("panorama/"):
        return "interface"
    return next((k for k, exts in KINDS if path.rsplit(".", 1)[-1] in exts), "other")


def what_changed(exe, folder, name, release, srcs):
    """Say what differs from the mod's last release: printed by kind, and every file with what differs in it in
    <name>.changes.txt. False when there is none beside it. Nothing here can fail a bundle that is already built."""
    record = os.path.join(folder, name + ".changes.txt")
    if os.path.isfile(record):
        os.remove(record)
    last = last_release(folder, name, release)
    if not last:
        return False
    said, zpath, by_id = last
    print(f"since {said} ({os.path.basename(zpath)}):")
    full = [f"{release['name']} {release['release']} against {said} ({os.path.basename(zpath)})", ""]
    with tempfile.TemporaryDirectory(prefix="magician-last-") as tmp:
        try:
            with zipfile.ZipFile(zpath) as z:
                old = {}
                for n in z.namelist():
                    base = n.rsplit("/", 1)[-1]
                    if re.fullmatch(r"pak[0-9]{2}_dir\.vpk", base):
                        old[base] = os.path.join(tmp, base)
                        with z.open(n) as r, open(old[base], "wb") as w:
                            shutil.copyfileobj(r, w, 1 << 20)
        except (OSError, zipfile.BadZipFile) as e:
            print(f"  {zpath} can't be read: {e}")
            return True
        kept = set()
        for comp, src in zip(release["components"], srcs):
            was = (by_id or {}).get(comp["id"], "").rsplit("/", 1)[-1] or comp["pak"]
            if was not in old:
                full.append(f"{comp['pak']}: not in {said}")
                print(f"  {comp['pak']} ({comp['name']}) is new")
                continue
            kept.add(was)
            r = subprocess.run([exe, "diff", old[was], src, "--json"], capture_output=True, text=True, encoding="utf-8", errors="replace")
            try:
                d = json.loads(r.stdout)
                lines, more = changes_by_kind(d)
            except (ValueError, KeyError) as e:
                print(f"  {comp['pak']} could not be compared: {said_or(r, e)}")
                continue
            print(f"  {comp['pak']}: " + lines[0])
            for l in lines[1:]:
                print("    " + l)
            full += [f"{comp['pak']}: {lines[0]}"] + more + [""]
        for gone in sorted(set(old) - kept):
            full.append(f"{gone}: only in {said}")
            print(f"  {gone} was in {said} and is not in this one")
    with open(record, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(full).rstrip("\n") + "\n")
    print("  every file ->", record)
    return True


def said_or(r, e):
    return said(r) if r.returncode not in (0, 1) else str(e)


SHOWN = 5
HASHED = re.compile(r"_(?:png|tga|psd|jpg|exr)_([0-9a-f]{4,8})(?=\.vtex_c$)")   # a texture's name carries a hash of how it was compiled


def renamed(changes, n):
    """The changes, with a texture that is gone under one hash and new under another as the one texture it is."""
    of = {}
    for c in changes:
        m = HASHED.search(c["path"])
        if m and c["change"] in ("only_a", "only_b"):
            of.setdefault(c["path"][:m.start(1)], []).append(c)
    pairs = [v for v in of.values() if sorted(c["change"] for c in v) == ["only_a", "only_b"]]
    gone = {id(c) for v in pairs for c in v if c["change"] == "only_a"}
    came = {id(b): a for v in pairs for a, b in [sorted(v, key=lambda c: c["change"])]}
    k = len(pairs)
    n = dict(n, only_a=n["only_a"] - k, only_b=n["only_b"] - k, changed=n["changed"] + k)
    out = []
    for c in changes:
        if id(c) in came:
            c = dict(c, change="changed", why=f"compiled under another name, {came[id(c)]['path'].rsplit('/', 1)[-1]} before")
        elif id(c) in gone:
            continue
        out.append(c)
    return out, n


def changes_by_kind(d):
    """A `magician diff --json` as ([its sum, a line for each kind of file with the first few names], [every file, with
    what differs in it])."""
    if not d["changes"]:
        return ["nothing changed"], []
    changes, n = renamed(d["changes"], d["counts"])
    word = {"changed": "different", "only_b": "new", "only_a": "gone"}
    head = ", ".join(f"{n[k]} {w}" for k, w in word.items() if n[k]) or "the same contents"
    head += f"; {n['same']} the same" + (f", {n['recompiled']} compiled again with the same contents" if n["recompiled"] else "")
    kinds, more = {}, []
    for c in changes:
        if c["change"] == "recompiled":
            continue
        kinds.setdefault(kind_of(c["path"]), []).append(c)
    lines = [head]
    for kind in [k for k, _ in KINDS] + ["interface", "other"]:
        these = kinds.get(kind)
        if not these:
            continue
        counts = ", ".join(f"{sum(c['change'] == k for c in these)} {w}" for k, w in word.items() if any(c["change"] == k for c in these))
        names = [HASHED.sub(lambda m: m.group(0)[:4], c["path"].rsplit("/", 1)[-1]) for c in these]
        lines.append(f"{kind}: {counts}: " + ", ".join(names[:SHOWN]) + (f" and {len(names) - SHOWN} more" if len(names) > SHOWN else ""))
        more.append(f"  {kind}")
        for c in these:
            more.append(f"    {word[c['change']]:<9} {c['path']}" + (f" ({c['why']})" if c.get("why") else ""))
            for x in c.get("differences", []):
                more.append(f"              {x['name']}: {x.get('a') or 'none'} -> {x.get('b') or 'none'}")
            if c.get("not_listed"):
                more.append(f"              and {c['not_listed']} more")
    return lines, more


if __name__ == "__main__":
    main()
