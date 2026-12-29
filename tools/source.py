"""Write a static Deadlock Mod Manager mod source from release bundles. Python stdlib plus Pillow (images only).

    python source.py <source.json> [--out DIR] [--base-url URL] [--taxonomy FILE] [--prune]

A mod source is a set of JSON documents on public HTTPS that Deadlock Mod Manager (DMM) reads into its Mods Store:
players add it once and get one-click installs and updates (the native source protocol,
https://docs.deadlockmods.app/developer-docs/build-a-mod-registry). This writes a complete static one, ready to put
on any static host (GitHub Pages is the worked case):

    dmm-source.json         the descriptor: the URL players add (also .well-known/dmm-source.json when the source
                            sits at the root of its origin)
    catalog.json            one page, every listing, a snapshotId that changes whenever anything listed changes
    mods/<id>.json          the full listing: metadata, images and the current release with its artifact and plan
    mods/<id>/releases.json release history, newest first (kept across runs: earlier releases are read back)
    media/<id>/*.jpg        the bundle's previews, as JPEG under the protocol's 2 MiB per image; an animated WebP is
                            served as itself (*.webp, under 2 MiB, at most 1920 px) beside a JPEG of its first frame
    files/<zip>             the release zip, when downloads live on the same host (see downloads_url)
    index.html              the front page: the Add to Deadlock Mod Manager button, a card per mod, what is coming
    <id>/index.html         a page per mod: its pictures, Install with DMM, the description DMM shows, every release
    feed.xml                an Atom feed of every release, for a reader that is not a mod manager
    sitemap.xml             the pages, each with the date of its newest release, for search engines
    .nojekyll               so GitHub Pages publishes .well-known and does not run Jekyll
    .dmm-source-files       what this tool wrote, so the next run replaces only its own files

Source spec (JSON): source_id (permanent; never reuse it), name, base_url (where the tree is served, https, e.g.
https://example.github.io/skins/; --base-url overrides it, so it is the one value to change), out (or --out),
mods [{bundle (a bundle.json), zip (the zip bundle.py --zip wrote) or bundle_dir (the bundle folder; the zip is found
beside it as bundle.py names it) or zips (a list, when the release is several downloads: each mod of the bundle then
says which one holds it, `zip`, by file name), id (the listing id, default the bundle's slug), sections (README sections copied
into the description, default none), preselect (optional mods ticked by default, default none),
homepage (the mod's page, default the landing page's entry), mod_toml (default the mod.toml beside the bundle's
folder: the builds its proof ledger, proofs.tsv beside it, proves the zip's own paks on are said in the listing, so a
re-prove after a game update shows without a new release; [proven] builds, which names no bytes, is not read)}].
Optional: homepage (default base_url), downloads_url (default base_url + "files/"; may hold {id} and {version}, e.g.
https://github.com/<user>/<repo>/releases/download/{id}-{version}/), media_url (default base_url + "media/"),
download_origins (more origins artifacts may come from or redirect to), icon (an image; a 256 px square JPEG, and a PNG
the descriptor names instead when the icon has see-through pixels, so a round icon keeps its corners),
description (one plain sentence about the source, up to 300 characters: DMM's source directory shows it under the
name, clamped to two lines),
taxonomy (DMM's taxonomy.json, to check hero and content-type ids), dmm_url (the Get DMM link).
Per mod, for the pages: tagline, blurb (the card's text, default the bundle's description; both take inline Markdown),
badge (a short label shown as a pill beside the version on the card and the page, e.g. "early"; DMM has no place for
one, so a listing that needs to say it says it in its description too) and links [{label, url, kind}] (a trailer, say): kind "same" says the link is this mod on another site (its Nexus
Mods page), "video" that it is a video of it, and the pages' structured data says so (sameAs, subjectOf); video links
are also a Videos section of the description. A bundle preview's made and edited (bundle.py) put a quiet badge on the
picture saying how it was made ("In game", "Blender render"), so a player can tell the skin as it looks in their game
from a staged picture; the description says it in one sentence for DMM, which shows pictures without badges.
pictures [{image, made, edited, of}] (per mod): the listing's own pictures (JPEG, PNG, or an animated WebP, which DMM
and the pages play; the pages show its first frame to people who asked for less motion, and link previews use it too),
shown on its page and in DMM in place of the bundle's previews, which stay in the zip and remain served at their original URLs. Changing listing pictures needs no new release and
DMM offers no update for it. `of` names one alternative of the bundle's choice: the page shows that picture while it is
the one picked.
authors {name: url}: an author's own site, for an author as bundle.json names them; the mod's page links it.
page {title, intro, css, head, header, footer, front}: the pages' own look. css is a stylesheet appended to the built-in
one (which is written on variables: --bg, --ink, --muted, --line, --accent, --font, --width ...), head, header and
footer are HTML files put in <head>, above the content and in the footer of every page; {root} in them is the way back
to the top of the tree, so the same chrome works on the front page and a mod's page. front is an HTML file put on the
front page only, at the end of its top block, under the title, the intro and the add-source button (a notice, an
offer, a sign-up). add_source (default on): the front page's header carries the button that adds the source to DMM,
with a line saying what it does; {label, note} change its words, false leaves only the address to add by hand at the
bottom. {shiv: true} splits it 70:30 with Shiv, which reads the same source: Shiv has no link that adds one, so its
half copies the address and says to press Ctrl+V there. Off by default: Shiv 0.33.1 lists no release whose plan is
"components", which is what this tool writes (docs/reference/mod-source.md, "The second reader: Shiv").
upcoming [{title, hero, when, note, image, made, edited, id, page, tagline, links, author, date, tags}]: cards under
"Coming" on the front page. With in_manager (and id, author, hero_id, nsfw) one is also a listing DMM shows and cannot
install (availability "unavailable": DMM has no "coming soon" state, so the description says it). With page (its copy,
the same simple HTML as a mod's page) and an id it gets its own page at <id>/, and its DMM description is that copy
rather than the card's note. Release the mod later under the same id and the listing turns installable, and its page
becomes the mod's page, at the same address.
Relative paths resolve against the spec's folder; `~/` means the folder that holds this repository.

From each bundle: one listing. Title, author, hero (hero_id), contentType (content_type), tags, isNsfw (nsfw, which
must be given), the release (release, date) and its changelog (the CHANGELOG.md section for that release, as plain
text) come from bundle.json and the zip. The zip is the one artifact, with its size and sha256; the plan is
"components": each mod of the bundle is a component naming its VPK inside the zip, in load order, the required ones
always installed, each optional one its own choice (minSelections 0). A bundle's `choice` {id, label, of [mod slugs],
default} says its player picks exactly one of those mods (a colour, say): one group with one selection, in one listing.
With each alternative in a zip of its own (`zips`), a player downloads the one they picked, and the page's picker makes
the Install button name it, so DMM installs it without asking again; without a script, DMM asks. A release zip (bundle.py) holds only the paks
at its top, README, CHANGELOG and previews, so the spec names each mod's pak: `pak` (a path under the zip's top
folder, with `sha256` and `size` to check it against, as the store records them) or its files' names. A zip from
before the release went plain, with its paks under files/ and a mod-interchange.json, is read from that file. The contentRevision is a hash of the artifact's
bytes and the plan's ids and paths, so it changes exactly when what gets installed changes; the release id is the
version plus the start of that hash, so new bytes are always a new release. A source cannot run scripts: an old
bundle's hero-page scene (`scenes`) is not installed by DMM, so the description says so and links the zip, which
carried the installers; a release now carries its scene in the pak.

URLs inside the tree are relative, so the tree works wherever base_url points; downloads or media elsewhere get
absolute URLs, and every origin used is declared in networkOrigins. GitHub release downloads redirect to
release-assets.githubusercontent.com (DMM follows artifact redirects only to declared origins), so that origin is
added and said. Only files this tool wrote are replaced or removed; a file already in `out` that it did not write is
never overwritten. Old release zips under files/ stay (in-progress downloads) until --prune.
Same inputs and same earlier tree, same bytes.
"""
import datetime, hashlib, html, io, json, os, posixpath, re, shutil, sys, urllib.parse, zipfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ingame"))
import clihelp  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
MANIFEST = ".dmm-source-files"
MAX_MEDIA = 2 * 1024 * 1024          # DMM's limit per image response
MAX_STORE = 64 * 1024 * 1024         # DMM's limit for a whole source: every listing and its pictures, held as text
MEDIA_TARGET = 1024 * 1024           # what we aim for: four images per listing are fetched on every refresh
MAX_ICON = 128 * 1024
PAGES_FILE_LIMIT = 100 * 1024 * 1024  # GitHub refuses a pushed file over 100 MiB; it warns over 50 MiB
CONTENT_TYPES = ("skins", "gameplay", "hud", "models", "music", "maps", "ability-sounds", "weapon-sounds",
                 "voice-lines", "kill-sounds", "killstreak-music", "other")
GITHUB_RELEASE_REDIRECT = "https://release-assets.githubusercontent.com"
DMM_URL = "https://deadlockmods.app/download"
SHIV_URL = "https://baxter-society.github.io/shiv/"


def die(msg):
    sys.exit(msg)


def resolve(base, p):
    if p.startswith("~/"):
        return os.path.join(ROOT, p[2:])
    return p if os.path.isabs(p) else os.path.join(base, p)


def iso_date(v):
    """`v` as a date when it is a real day written YYYY-MM-DD, else None. (`fromisoformat` alone also takes 20261227
    and 2026-W52-1, which nothing that reads these files does.)"""
    if not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", str(v)):
        return None
    try:
        return datetime.date.fromisoformat(str(v))
    except ValueError:
        return None


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def plain_text(md):
    """A Markdown changelog section as the plain text DMM shows: no #, **, backticks or link marks."""
    out = []
    for line in md.strip().splitlines():
        line = re.sub(r"^#{1,6}\s+", "", line)
        line = re.sub(r"\*\*(.+?)\*\*", r"\1", line).replace("`", "")
        out.append(re.sub(r"\[([^\]]+)\]\(([^)]+)\)", r"\1 (\2)", line))
    return "\n".join(out)


def sections(md):
    """README.md as (intro, {heading: body}): the intro is everything after the title before the first ## heading."""
    parts = re.split(r"^## +(.+?)\s*$", md, flags=re.M)
    intro = re.sub(r"^# .*\n", "", parts[0], count=1).strip()
    return intro, {parts[i]: parts[i + 1].strip() for i in range(1, len(parts) - 1, 2)}


def origin(url):
    p = urllib.parse.urlsplit(url)
    port = f":{p.port}" if p.port and p.port != {"https": 443, "http": 80}.get(p.scheme) else ""
    return f"{p.scheme}://{p.hostname}{port}"


def check_url(url, what):
    p = urllib.parse.urlsplit(url)
    local = p.hostname in ("localhost", "127.0.0.1")
    if p.scheme != "https" and not (p.scheme == "http" and local):
        die(f"{what} {url!r} must be https (DMM's release builds take nothing else)")
    if not p.hostname or p.username or p.password or p.query or p.fragment:
        die(f"{what} {url!r} needs a host and no credentials, query or fragment")
    return local


def folder_url(url, what):
    check_url(url, what)
    return url if url.endswith("/") else url + "/"


def safe_id(v):
    return isinstance(v, str) and re.fullmatch(r"[a-z0-9][a-z0-9-]{0,63}", v) is not None


def plain_name(v):
    return (isinstance(v, str) and v not in ("", ".", "..") and not re.search(r'[/\\:<>"|?*\x00-\x1f]', v)
            and not v.endswith((".", " ")))


def rel_url(from_doc, target):
    """`target` (a path in the tree) as a URL relative to the document at `from_doc` (also a path in the tree)."""
    rel = posixpath.relpath(target, posixpath.dirname(from_doc) or ".")
    return urllib.parse.quote(rel if rel.startswith("../") else "./" + rel)


def unwrap(md):
    """Hard-wrapped Markdown as one line per paragraph or list item, so no renderer turns a wrap into a break."""
    out, fence = [], False
    for line in md.splitlines():
        s = line.strip()
        if s.startswith("```"):
            fence = not fence
            out.append(line)
        elif fence or not s or not out or not out[-1].strip() or re.match(r"([-*+] |\d+[.)] |#|\||>)", s) \
                or out[-1].lstrip().startswith(("#", "|", "```")):
            out.append(line.rstrip())
        else:
            out[-1] = out[-1].rstrip() + " " + s
    return "\n".join(out)


class Tree:
    """Every file the run writes, held until all of them are known, then checked and written in publishing order."""

    def __init__(self, out):
        self.out = os.path.abspath(out)
        self.files = {}   # rel -> bytes, or ("copy", src path, sha256)

    def path(self, rel):
        if not rel or rel.startswith("/") or "\\" in rel or any(s in ("", ".", "..") for s in rel.split("/")):
            die(f"refusing to write {rel!r}: not a plain path inside the out folder")
        p = os.path.normpath(os.path.join(self.out, *rel.split("/")))
        real_out = os.path.realpath(self.out)
        real = os.path.realpath(os.path.dirname(p))
        if os.path.commonpath([os.path.normcase(real_out), os.path.normcase(real)]) != os.path.normcase(real_out):
            die(f"refusing to write {rel!r}: it would land outside {self.out}")
        return p

    def put(self, rel, data):
        self.path(rel)
        if rel in self.files:
            die(f"two outputs want {rel}")
        self.files[rel] = data.encode("utf-8") if isinstance(data, str) else data

    def json(self, rel, doc):
        self.put(rel, json.dumps(doc, indent=2, ensure_ascii=False) + "\n")

    def copy(self, rel, src, digest):
        self.path(rel)
        self.files[rel] = ("copy", src, digest)


def read_manifest(out):
    p = os.path.join(out, MANIFEST)
    if not os.path.isfile(p):
        return set()
    return {l.strip() for l in open(p, encoding="utf-8") if l.strip()}


def load_json(path, what):
    try:
        return json.load(open(path, encoding="utf-8-sig"))
    except (OSError, ValueError) as e:
        die(f"{what} {path}: {e}")


# What a bundle.json says once: each of these in braces, in any other text of the spec or in the readme and page
# descriptions it names, is put in from the spec, so moving a release to another game build is one edit.
SAID_ONCE = ("game_build", "release", "version", "date")


def filled(v, spec):
    """`v` (a text, or a spec with all its texts) with {game_build}, {release}, {version} and {date} put in. The four
    keys themselves stay as written. ValueError when a text asks for one the spec does not give."""
    if isinstance(v, dict):
        return {k: x if v is spec and k in SAID_ONCE else filled(x, spec) for k, x in v.items()}
    if isinstance(v, list):
        return [filled(x, spec) for x in v]
    if not isinstance(v, str):
        return v

    def put(m):
        said = spec.get(m.group(1))
        if said in (None, ""):
            raise ValueError(f"{{{m.group(1)}}} is used in its texts, and the spec has no {m.group(1)}")
        return str(said)
    return re.sub(r"\{(" + "|".join(SAID_ONCE) + r")\}", put, v)


def check_links(links, lid):
    """A mod's links [{label, url, kind}]: a trailer, the mod on another site."""
    if not isinstance(links, list):
        die(f"{lid}: links must be a list of {{label, url}}")
    for x in links:
        if not isinstance(x, dict) or not all(isinstance(x.get(k), str) and x[k] for k in ("label", "url")):
            die(f"{lid}: each link needs a label and a url: {x!r}")
        if "kind" in x:
            if x["kind"] not in LINK_KINDS:
                die(f"{lid}: link {x['label']!r} has kind {x['kind']!r}; a kind is one of {', '.join(LINK_KINDS)}")
            if urllib.parse.urlsplit(x["url"]).scheme != "https":
                die(f"{lid}: link {x['label']!r} is the mod elsewhere or a video, so it needs an https address")


def plain_member(rel):
    """What a plain release zip (bundle.py) holds under its top folder: the paks at the top, README.md, README.txt and
    CHANGELOG.md, and images under previews/. Nothing a mod source, DMM or Divine Skins would refuse or run."""
    if "/" not in rel:
        return rel in ("README.md", "README.txt", "CHANGELOG.md") or rel.lower().endswith(".vpk")
    d, f = rel.split("/", 1)
    return d == "previews" and "/" not in f and f.lower().endswith((".png", ".jpg", ".jpeg", ".webp"))


def open_zip(path, lid, spec_path):
    """A release zip, opened, with the one folder everything in it is under."""
    path = os.path.abspath(path)
    if not os.path.isfile(path):
        die(f"{lid}: no zip at {path} (python tools/bundle.py {spec_path} --zip)")
    name = os.path.basename(path)
    if not plain_name(name) or not name.endswith(".zip"):
        die(f"{lid}: {name!r} must be a plain file name ending in lowercase .zip")
    z = zipfile.ZipFile(path)
    names = set(z.namelist())
    tops = {n.split("/", 1)[0] for n in names}
    if len(tops) != 1:
        die(f"{path}: not a bundle zip (one top-level folder expected, found {len(tops)})")
    return {"path": path, "name": name, "z": z, "names": names, "top": tops.pop(), "id": None}


def read_choice(spec, where):
    """The bundle's one pick-one choice as {id, label, of, default}, with `of` empty when it has none."""
    c = spec.get("choice")
    if c is None:
        return {"id": None, "label": None, "of": [], "default": None}
    slugs = [m["slug"] for m in spec["mods"]]
    if not isinstance(c, dict) or set(c) != {"id", "label", "of", "default"}:
        die(f"{where}: choice is {{id, label, of, default}}")
    if not isinstance(c["id"], str) or not safe_id(c["id"]):
        die(f"{where}: choice id {c['id']!r} must be lowercase letters, digits and hyphens")
    if not isinstance(c["label"], str) or not c["label"].strip():
        die(f"{where}: choice label must be the word a player reads over the options, e.g. \"Colour\"")
    if not isinstance(c["of"], list) or len(c["of"]) < 2 or len(set(map(str, c["of"]))) != len(c["of"]):
        die(f"{where}: choice of must list two mods or more, each once")
    stray = [s for s in c["of"] if s not in slugs]
    if stray:
        die(f"{where}: choice of names {stray[0]!r}, which is not one of its mods")
    if c["default"] not in c["of"]:
        die(f"{where}: choice default must be one of {', '.join(c['of'])}")
    return c


def picks(b):
    """The alternatives of a bundle's choice, in the plan's order: each one's mod, the zip that holds it, and whether a
    link that names that zip leaves DMM nothing to ask (the zip holds that alternative and no other, nor an extra)."""
    out = []
    for c in b["components"]:
        if c["id"] not in b["choice"]["of"]:
            continue
        aid = c["files"][0]["artifactId"]
        shared = {o["id"] for o in b["components"] if any(f["artifactId"] == aid for f in o["files"])}
        out.append({"id": c["id"], "label": c["label"], "zip": next(x for x in b["zips"] if x["id"] == aid),
                    "direct": shared - set(b["required"]) == {c["id"]}})
    return out


def read_bundle(entry, base, taxonomy):
    """One bundle.json and its zip: everything a listing needs, checked against each other."""
    if not isinstance(entry, dict) or not isinstance(entry.get("bundle"), str):
        die(f"each mod needs bundle (a bundle.json): {entry!r}")
    spec_path = os.path.abspath(resolve(base, entry["bundle"]))
    spec = load_json(spec_path, "bundle")
    try:
        spec = filled(spec, spec)
    except ValueError as e:
        die(f"{spec_path}: {e}")
    sbase = os.path.dirname(spec_path)
    for k in ("name", "slug", "author", "hero", "description", "release", "date", "hero_id", "content_type", "mods"):
        if spec.get(k) in (None, "", []):
            die(f"{spec_path}: a listing needs {k}")
    if not isinstance(spec.get("nsfw"), bool):
        die(f"{spec_path}: nsfw must be true or false (DMM hides an unknown classification with adult content)")
    if not iso_date(spec["date"]):
        die(f"{spec_path}: date {spec['date']!r} is not YYYY-MM-DD")
    if spec["content_type"] not in (taxonomy["contentTypes"] if taxonomy else CONTENT_TYPES):
        die(f"{spec_path}: content_type {spec['content_type']!r} is not a DMM content type")
    if taxonomy and spec["hero_id"] not in taxonomy["heroes"]:
        die(f"{spec_path}: hero_id {spec['hero_id']!r} is not in the taxonomy")
    if not safe_id(spec["hero_id"]):
        die(f"{spec_path}: hero_id {spec['hero_id']!r} is not a taxonomy id (lowercase, digits, hyphens)")
    tags = spec.get("tags", [])
    if not isinstance(tags, list) or len(tags) > 100 or not all(isinstance(t, str) and t for t in tags):
        die(f"{spec_path}: tags must be at most 100 strings")
    lid = entry.get("id", spec["slug"])
    if not safe_id(lid):
        die(f"listing id {lid!r} must be lowercase letters, digits and hyphens (it names files in the tree)")
    if lid in RESERVED_DIRS:
        die(f"listing id {lid!r} is a folder the tree already uses; give the mod another id")
    badge = entry.get("badge")
    if badge is not None and (not isinstance(badge, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9 .'-]{0,23}", badge)):
        die(f"{lid}: badge must be a short plain label (up to 24 letters, digits, spaces, . ' -), e.g. \"early\"")
    check_links(entry.get("links", []), lid)

    given = [k for k in ("zip", "zips", "bundle_dir") if entry.get(k)]
    if entry.get("zips"):
        if len(given) > 1 or not isinstance(entry["zips"], list) or not all(isinstance(p, str) and p for p in entry["zips"]):
            die(f"{lid}: zips is the list of the release's downloads, in place of zip and bundle_dir")
        zpaths = [resolve(base, p) for p in entry["zips"]]
    elif entry.get("zip"):
        zpaths = [resolve(base, entry["zip"])]
    elif entry.get("bundle_dir"):
        bdir = resolve(base, entry["bundle_dir"])
        zpaths = [os.path.join(os.path.dirname(os.path.abspath(bdir)), (spec.get("zip") or f"{spec['slug']}-{spec['release']}") + ".zip")]
    else:
        die(f"{lid}: give zip (the release zip), zips (its several downloads) or bundle_dir (the bundle folder the zip was "
            "written beside)")
    zips = [open_zip(p, lid, spec_path) for p in zpaths]
    several = len(zips) > 1
    if len({x["name"].lower() for x in zips}) != len(zips):
        die(f"{lid}: two of its zips share a file name")

    def member(x, rel, what):
        if f"{x['top']}/{rel}" not in x["names"]:
            die(f"{x['path']}: no {x['top']}/{rel} ({what})")
        return x["z"].read(f"{x['top']}/{rel}")

    # A zip from before the release went plain says what it holds in its mod-interchange.json; a plain one (paks,
    # readme, changelog, previews) says nothing of itself, and its paks are the spec's: each mod's `pak`, a path under
    # the zip's top folder (what the store records), else its files' names, which bundle.py puts at the top.
    legacy = [x for x in zips if f"{x['top']}/mod-interchange.json" in x["names"]]
    if legacy and several:
        die(f"{legacy[0]['path']}: a release of several downloads is plain zips, and this one is from before those")
    mods = sorted(spec["mods"], key=lambda m: m["order"])
    if legacy:
        zpath = legacy[0]["path"]
        inter = json.loads(member(legacy[0], "mod-interchange.json", "a bundle.py zip carries its mod-interchange.json"))
        built = (inter.get("mods") or [{}])[0].get("extensions", {}).get("magician", {}).get("release")
        if built != spec["release"]:
            die(f"{zpath} is release {built!r}, {spec_path} says {spec['release']!r}: rebuild the zip with bundle.py --zip")
        imods = {(m["order"], m["name"]): m for m in inter["mods"]}
        if len(imods) != len(mods):
            die(f"{zpath} holds {len(imods)} mod(s), {spec_path} has {len(mods)}: rebuild the zip")
    else:
        for x in zips:
            inside = [n[len(x["top"]) + 1:] for n in x["names"] if not n.endswith("/")]
            bad = sorted(n for n in inside if not plain_member(n))
            if bad:
                die(f"{x['path']}: a release zip holds paks, README, CHANGELOG and previews only, not {bad[0]}")
    components, required, groups = [], [], []
    pak_shas = []
    choice = read_choice(spec, spec_path)
    if choice["of"]:
        # First in the plan, so it is the first thing DMM's picker asks.
        groups.append({"id": choice["id"], "label": choice["label"], "minSelections": 1, "maxSelections": 1,
                       "componentIds": [m["slug"] for m in mods if m["slug"] in choice["of"]],
                       "defaultComponentIds": [choice["default"]]})
    preselect = entry.get("preselect", [])
    for m in mods:
        if not safe_id(m["slug"]):
            die(f"{spec_path}: mod slug {m['slug']!r} must be lowercase letters, digits and hyphens (a component id)")
        x = zips[0]
        if several:
            x = next((x for x in zips if x["name"] == m.get("zip")), None)
            if x is None:
                die(f"{spec_path}: mod {m['slug']!r} must say which of the release's zips holds it: zip, one of "
                    f"{', '.join(x['name'] for x in zips)}")
        zpath, z, top, names = x["path"], x["z"], x["top"], x["names"]
        # One zip keeps the id it has always had, so its revision does not move; several are named by what they hold.
        x["id"] = x["id"] or (m["slug"] if several else "release-zip")
        if legacy:
            im = imods.get((m["order"], m["name"]))
            if im is None:
                die(f"{zpath} has no mod {m['name']!r} at order {m['order']}: it was built from another spec")
            listed = [(f["path"], f["sha256"], f["size"]) for f in im["files"]]
            said = "its mod-interchange.json"
        else:
            paths = [m["pak"]] if m.get("pak") else [f["name"] for f in m.get("files", []) if isinstance(f, dict) and f.get("name")]
            if not paths:
                die(f"{spec_path}: mod {m['slug']!r} names no pak (pak, or files [{{name}}])")
            listed = [(p, m.get("sha256"), m.get("size")) for p in paths]
            said = spec_path
        files = []
        for path, want_sha, want_size in listed:
            data = f"{top}/{path}"
            if data not in names:
                die(f"{zpath}: no {data}, which {said} lists")
            h = hashlib.sha256()
            with z.open(data) as src:
                for b in iter(lambda: src.read(1 << 20), b""):
                    h.update(b)
            if (want_sha is not None and h.hexdigest() != want_sha) or (want_size is not None and z.getinfo(data).file_size != want_size):
                die(f"{zpath}: {data} does not match the sha256 and size in {said}")
            if data.lower().endswith(".vpk"):
                pak_shas.append((m["slug"], (path, h.hexdigest())))
            files.append({"artifactId": x["id"], "path": data})
        components.append({"id": m["slug"], "label": m["name"], "files": files})
        if m["slug"] in choice["of"]:
            if m.get("optional"):
                die(f"{spec_path}: mod {m['slug']!r} is one of the choice {choice['id']!r}, so it can't be optional too")
        elif m.get("optional"):
            groups.append({"id": f"optional-{m['slug']}", "label": m["name"], "minSelections": 0, "maxSelections": 1,
                           "componentIds": [m["slug"]], "defaultComponentIds": [m["slug"]] if m["slug"] in preselect else []})
        else:
            required.append(m["slug"])
    if not required and not choice["of"]:
        die(f"{spec_path}: every mod is optional; a listing needs one that is always installed")
    idle = [x["name"] for x in zips if not x["id"]]
    if idle:
        die(f"{spec_path}: no mod is in {idle[0]}")
    unknown = set(preselect) - {g["componentIds"][0] for g in groups if g["minSelections"] == 0}
    if unknown:
        die(f"{lid}: preselect names {sorted(unknown)}, which are not optional mods of the bundle")

    # The words and previews are the release's, the same in every zip: they are read from the one a player gets unasked.
    main = next((x for x in zips if x["id"] == choice["default"]), zips[0])
    top, names = main["top"], main["names"]
    readme = member(main, "README.md", "the player readme").decode("utf-8") if f"{top}/README.md" in names else ""
    changelog = member(main, "CHANGELOG.md", "the changelog").decode("utf-8") if f"{top}/CHANGELOG.md" in names else ""
    previews, made = [], []
    for p in spec.get("previews", []):
        previews.append((p["out"], member(main, f"previews/{p['out']}", "a preview bundle.json lists")))
        made.append(made_of(p, f"{spec_path}: preview {p['out']}"))
    legacy_previews, shows = [], [None] * len(previews)
    if "pictures" in entry:
        legacy_previews = previews
        previews, made = listing_pictures(entry["pictures"], base, lid)
        shows = [p.get("of") for p in entry["pictures"]]
        stray = [s for s in shows if s is not None and s not in choice["of"]]
        if stray:
            die(f"{lid}: a picture is of {stray[0]!r}, which is not one of the bundle's choice")
    # A player has one alternative at a time, so each is proven by itself, with whatever comes beside it, and the release
    # is proven on the builds that all of them are.
    installs = [[pak for slug, pak in pak_shas if slug == one or slug not in choice["of"]] for one in choice["of"] or [None]]
    seen = [set(proven_builds(entry, base, sbase, paks, [sc["hero"] for sc in spec.get("scenes", [])])) for paks in installs]
    for x in zips:
        x.pop("z").close()
        x["size"], x["sha256"] = os.path.getsize(x["path"]), sha256_file(x["path"])
    return {"id": lid, "spec": spec, "spec_path": spec_path, "zips": zips, "main": main, "choice": choice, "made": made,
            "shows": shows, "readme": readme, "changelog": changelog,
            "previews": previews, "legacy_previews": legacy_previews,
            "components": components, "required": required, "groups": groups,
            "scenes": [sc["hero"] for sc in spec.get("scenes", [])], "entry": entry,
            "proven": sorted(set.intersection(*seen)),
            "page": open(resolve(base, entry["page"]), encoding="utf-8").read() if entry.get("page") else None}


PROOF_COLUMNS = 9


def proof_id(build, pairs):
    """Magician's proof id (crates/magician/src/proofs.rs): the build and the proof's sorted (owner, sha256) pairs."""
    h = hashlib.sha256(build.encode())
    for owner, sha in sorted(set(pairs)):
        h.update(f"\n{owner}\t{sha}".encode())
    return h.hexdigest()[:16]


def mount_order(files):
    def mount(file):
        leaf = file.rsplit("/", 1)[-1].lower()
        if re.fullmatch(r"pak(?!00)\d{2}_dir\.vpk", leaf):
            return leaf, "pak"
        if "maps/ui/" in file:
            location = file[file.index("maps/ui/"):]
            return location, location
        return leaf, leaf
    return [(location, sha) for _, location, sha in sorted((*mount(file), sha) for file, sha in files)]


def mounted_proof_id(build, files, effective=None):
    h = hashlib.sha256(f"magician.proofs/2\n{build}".encode())
    for location, sha in mount_order(files):
        h.update(f"\n{location}\t{sha}".encode())
    if effective is not None:
        h.update(f"\nresources\t{effective}".encode())
    return h.hexdigest()[:16]


def proven_builds(entry, base, bundle_dir, shas, scenes=()):
    """The game builds the bytes being published were proven on in game. A proof belongs to bytes: the mod's proof
    ledger (`proofs.tsv` beside its mod.toml, the entry's mod_toml, else the mod.toml beside the bundle's folder,
    written by `magician prove`) holds, per proof, the build and the sha256 of every file seen in game. A build counts
    when one complete proof of it holds every pak in the zip (`shas`). `[proven] builds` in the mod.toml is a summary
    for any bytes and is not read: a rebuilt pak's release says nothing about proofs until it is proven itself. A
    listing says them, so after a game update and a re-prove the page and DMM show it without a new release. A
    hero-page scene the bundle declares (`scenes`) is built on the player's machine and is not in the zip, so a proof
    may also hold that scene's map (maps/ui/hero_prefabs/<hero>.vpk) and still prove the zip's paks."""
    path = resolve(base, entry["mod_toml"]) if entry.get("mod_toml") else os.path.join(os.path.dirname(bundle_dir), "mod.toml")
    if not os.path.isfile(path):
        if entry.get("mod_toml"):
            die(f"mod_toml {path} does not exist")
        return []
    ledger = os.path.join(os.path.dirname(path), "proofs.tsv")
    if not shas or not os.path.isfile(ledger):
        return []
    proofs = {}
    for line in open(ledger, encoding="utf-8"):
        c = line.rstrip("\r\n").split("\t")
        if line.startswith("#") or len(c) not in (PROOF_COLUMNS, PROOF_COLUMNS + 1) or not c[0].isdigit():
            continue
        effective = c[9] if len(c) > PROOF_COLUMNS else None
        if effective is not None and not re.fullmatch(r"[a-f0-9]{64}", effective):
            continue
        p = proofs.setdefault((c[0], c[2]), set())
        p.add((c[3], c[4], c[6], effective))
    builds = set()
    for (build, pid), rows in proofs.items():
        # a proof that lost a row in a merge no longer adds up to its id, and counts for nothing
        files = [(file, sha) for _, file, sha, _ in rows]
        fingerprints = {effective for _, _, _, effective in rows}
        if len(fingerprints) != 1:
            continue
        effective = fingerprints.pop()
        completed = mounted_proof_id(build, files, effective) == pid
        if effective is None:
            completed |= proof_id(build, [(owner, sha) for owner, _, sha, _ in rows]) == pid
        scene_maps = {f"maps/ui/hero_prefabs/{hero}.vpk" for hero in scenes}
        held = [(file, sha) for file, sha in files if mount_order([(file, sha)])[0][0] not in scene_maps]
        if completed and sorted(mount_order(shas)) == sorted(mount_order(held)):
            builds.add(int(build))
    return sorted(builds)


def join_and(items):
    items = [str(i) for i in items]
    return items[0] if len(items) == 1 else ", ".join(items[:-1]) + " and " + items[-1]


def jpeg(data, max_side, limit, square=False):
    """An image as JPEG within `limit` bytes, the long side at most `max_side`. Same input, same bytes."""
    from PIL import Image
    im = Image.open(io.BytesIO(data)).convert("RGB")
    if square:
        s = min(im.size)
        l, t = (im.size[0] - s) // 2, (im.size[1] - s) // 2
        im = im.crop((l, t, l + s, t + s))
    side = max_side
    while True:
        cur = im.copy()
        cur.thumbnail((side, side), Image.LANCZOS)
        for q in (88, 82, 76, 70):
            buf = io.BytesIO()
            cur.save(buf, "JPEG", quality=q, optimize=True)
            if buf.tell() <= limit:
                return buf.getvalue(), cur.size
        side = int(side * 0.8)
        if side < 64:
            die("an image does not fit its size limit even at 64 px")


def icon_png(data):
    """An icon with see-through pixels as a 256 px square PNG within DMM's icon limit; None for an opaque one."""
    from PIL import Image
    im = Image.open(io.BytesIO(data))
    if "A" not in im.getbands() and "transparency" not in im.info:
        return None
    im = im.convert("RGBA")
    if im.getextrema()[3][0] == 255:
        return None
    s = min(im.size)
    l, t = (im.size[0] - s) // 2, (im.size[1] - s) // 2
    im = im.crop((l, t, l + s, t + s))
    im.thumbnail((256, 256), Image.LANCZOS)
    for colours in (None, 256, 128, 64):
        cur = im if colours is None else im.quantize(colours, method=Image.Quantize.FASTOCTREE)
        buf = io.BytesIO()
        cur.save(buf, "PNG", optimize=True)
        if buf.tell() <= MAX_ICON:
            return buf.getvalue()
    die("the icon does not fit DMM's icon limit as a PNG even at 64 colours")


def animated_webp(data):
    """Whether the bytes are an animated WebP: a RIFF WEBP whose VP8X header sets the animation flag."""
    return (len(data) > 20 and data[:4] == b"RIFF" and data[8:12] == b"WEBP" and data[12:16] == b"VP8X"
            and bool(data[20] & 0x02))


def put_picture(tree, rel_stem, data, where, max_side=1920, target=MEDIA_TARGET):
    """Writes a picture into the tree and returns (rel, size): the rel DMM and the pages show, and its pixel size.

    A still becomes `<stem>.jpg` (jpeg). An animated WebP is served as itself, `<stem>.webp`, byte for byte, since it
    was encoded for its size and re-encoding a loop loses more than a still; beside it goes `<stem>.jpg`, its first
    frame, for what cannot move: link previews, and the pages' stand-in for people who asked for less motion. DMM plays
    an animated WebP as the picture (its limit is 2 MiB a picture; it fetches four per listing on every refresh)."""
    if not animated_webp(data):
        jpg, size = jpeg(data, max_side, target)
        tree.put(rel_stem + ".jpg", jpg)
        return rel_stem + ".jpg", size
    from PIL import Image
    if len(data) > MAX_MEDIA:
        die(f"{where}: an animated WebP of {len(data)} bytes is over DMM's {MAX_MEDIA} per picture; encode it smaller")
    try:
        im = Image.open(io.BytesIO(data))
        size, frames = im.size, getattr(im, "n_frames", 1)
    except Exception as ex:  # Pillow raises several kinds for a damaged file
        die(f"{where}: not a WebP Pillow can read ({ex})")
    if max(size) > max_side:
        die(f"{where}: an animated WebP is {size[0]}x{size[1]}; encode it at most {max_side} px on the long side")
    if frames < 2:
        die(f"{where}: says it is animated and has one frame; save a still as JPEG or PNG")
    tree.put(rel_stem + ".webp", data)
    tree.put(rel_stem + ".jpg", jpeg(data, max_side, target)[0])
    return rel_stem + ".webp", size


def still_src(src):
    """The still that stands in for a picture: an animated WebP's first frame, written beside it; a still is itself."""
    return src[:-5] + ".jpg" if src.lower().endswith(".webp") else src


def img_html(src, alt="", attrs=' loading="lazy"'):
    """An <img>; for an animated picture, a <picture> that shows its still to people who asked for less motion."""
    e = html.escape
    i = f'<img src="{e(src)}" alt="{e(alt)}"{attrs}>'
    if src == still_src(src):
        return i
    return f'<picture><source srcset="{e(still_src(src))}" media="(prefers-reduced-motion: reduce)">{i}</picture>'


def site_name(url):
    host = urllib.parse.urlsplit(url).hostname or url
    return {"gamebanana.com": "GameBanana", "www.nexusmods.com": "Nexus Mods", "nexusmods.com": "Nexus Mods"}.get(host, host)


def changelog_section(md, release):
    m = re.search(rf"^##\s+v?{re.escape(release)}\b.*?(?=^##\s|\Z)", md, flags=re.M | re.S)
    return without_heading(plain_text(unwrap(m.group(0))), release) if m else None


def without_heading(notes, release):
    """A release's notes without the line that names it: DMM's history shows the version and date above them, and
    the page beside the zip. Notes from before this rule (in a history already published) lose it the same way."""
    lines = notes.strip().split("\n")
    if lines and re.match(rf"v?{re.escape(release)}\b", lines[0]):
        lines = lines[1:]
    return "\n".join(lines).strip()


def page_markdown(html, drop=()):
    """A mod page written as simple HTML (headings, paragraphs, em/strong/s, blockquotes, lists, rules) as Markdown.
    Comments and images go (DMM shows a listing's images itself); a block headed by one of `drop` (a bold-only
    paragraph or a heading, e.g. "Install") is left out up to the next such head or rule."""
    html = re.sub(r"<!--.*?-->", "", html, flags=re.S)
    html = re.sub(r"<p>\s*<img\b[^>]*>\s*</p>|<img\b[^>]*>", "", html, flags=re.I)

    def inline(t):
        t = re.sub(r"<br\s*/?>\s*", "  \n", t, flags=re.I)
        t = re.sub(r"</?(strong|b)>", "**", t, flags=re.I)
        t = re.sub(r"</?(em|i)>", "*", t, flags=re.I)
        t = re.sub(r"</?(s|del|strike)>", "~~", t, flags=re.I)
        t = re.sub(r"</?code>", "`", t, flags=re.I)
        t = re.sub(r'<a\b[^>]*href="([^"]*)"[^>]*>(.*?)</a>', r"[\2](\1)", t, flags=re.I | re.S)
        t = re.sub(r"<[^>]+>", "", t)
        for k, v in (("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", '"'), ("&nbsp;", " ")):
            t = t.replace(k, v)
        lines = [" ".join(l.split()) + ("  " if l.endswith("  ") else "") for l in t.strip().split("\n")]
        return "\n".join(lines).strip()

    blocks = []
    for m in re.finditer(r"<(h[1-6]|p|blockquote|ul|ol)\b[^>]*>(.*?)</\1>|<hr\b[^>]*>", html, flags=re.I | re.S):
        tag, body = (m.group(1) or "hr").lower(), m.group(2) or ""
        if tag == "hr":
            blocks.append(("rule", "---"))
        elif tag[0] == "h":
            blocks.append(("head", "#" * min(int(tag[1]) + 1, 6) + " " + inline(body)))
        elif tag == "p":
            t = inline(body)
            if t:
                blocks.append(("head" if re.fullmatch(r"\*\*[^*]+\*\*", t) else "para", t))
        elif tag == "blockquote":
            t = "\n".join(inline(x) for x in re.findall(r"<p\b[^>]*>(.*?)</p>", body, flags=re.I | re.S)) or inline(body)
            blocks.append(("para", "\n".join("> " + l for l in t.split("\n"))))
        else:
            items = [inline(x).replace("\n", " ") for x in re.findall(r"<li\b[^>]*>(.*?)</li>", body, flags=re.I | re.S)]
            blocks.append(("para", "\n".join((f"{i + 1}. " if tag == "ol" else "- ") + x for i, x in enumerate(items))))
    dropped = {d.lower() for d in drop}
    out, skipping = [], False
    for kind, text in blocks:
        if kind == "head":
            skipping = text.strip("#* ").rstrip(".").lower() in dropped
        elif skipping and (kind == "rule" or re.match(r"\*\*[^*]+\*\*", text)):
            # a rule ends the dropped block, and so does a paragraph that opens with its own bold label
            skipping = False
            if kind == "rule":
                continue
        if not skipping:
            out.append(text)
    while out and out[-1] == "---":
        out.pop()
    return "\n\n".join(out)


def tagline_head(tagline):
    """The tagline as a description's first line: DMM has no place for one, so the description opens with it."""
    return f"#### *{tagline}*" if "*" not in tagline else f"#### {tagline}"


def without_tagline(md, tagline):
    """The Markdown without a heading at its top that says the tagline (page copy that opens with it): a page shows
    the tagline in its header, so the copy below must not say it again."""
    if not tagline:
        return md
    flat = lambda t: " ".join(re.sub(r"[#*_]", " ", t).split()).lower()
    m = re.match(r"\A(#+ [^\n]*)(?:\n+|\Z)", md)
    return md[m.end():] if m and flat(m.group(1)) == flat(tagline) else md


def with_tagline(md, tagline):
    """The description opened by its tagline, said once, whether or not the page copy opens with it already."""
    return f"{tagline_head(tagline)}\n\n{without_tagline(md, tagline)}" if tagline else md


def videos_md(links):
    """A description's Videos section, so DMM shows a mod's videos too, not only its page; nothing without one."""
    videos = [x for x in links if x.get("kind") == "video"]
    return ["", "## Videos", ""] + [f"- [{md_text(x['label'])}]({md_url(x['url'])})" for x in videos] if videos else []


# DMM fetches a listing's first four pictures and no more; the page shows them all.
DMM_PICTURES = 4


def description(b, download_url, zip_note, pictures=DMM_PICTURES):
    """A mod's words: its README's intro and sections as Markdown, what it installs, and a closing line. DMM shows
    `pictures` of its pictures with no badge, so the description says how those were made; the page badges each
    one and passes 0."""
    spec = b["spec"]
    intro, secs = sections(b["readme"]) if b["readme"] else (spec["description"], {})
    # The folder's own pointers (previews/, files/) mean nothing in DMM: it shows the images itself.
    paras = [p for p in re.split(r"\n\s*\n", intro) if "`previews/`" not in p]
    lead = "\n\n".join(paras) or spec["description"]
    if b.get("page"):
        # The mod's own page copy is the description; the readme's intro is written for the folder.
        lead = re.sub(r"\A#+ [^\n]*\n+", "", page_markdown(b["page"], b["entry"].get("page_drop", ["Install"])))
    out = [with_tagline(lead, b["entry"].get("tagline")), "", "## What you install", ""]
    optional = {g["componentIds"][0]: g for g in b["groups"] if g["minSelections"] == 0}
    by_slug = {m["slug"]: m for m in spec["mods"]}
    choice = b["choice"]
    if choice["of"]:
        out += [f"{choice['label']}, pick one:", ""]
        for c in b["components"]:
            if c["id"] in choice["of"]:
                first = " (picked unless you choose another)" if c["id"] == choice["default"] else ""
                out.append(f"- **{c['label']}**{first}{'' if c['label'][-1:] in '.!?' and not first else '.'} "
                           f"{by_slug[c['id']]['description']}")
        if len(b["components"]) > len(choice["of"]):
            out += ["", "With it:", ""]
    for c in b["components"]:
        if c["id"] in choice["of"]:
            continue
        d = by_slug[c["id"]]["description"]
        if c["id"] in optional:
            d = re.sub(r"^optional\.\s*", "", d, flags=re.I)
            when = "optional, ticked by default" if optional[c["id"]]["defaultComponentIds"] else "optional, choose it when you install"
        else:
            when = "always installed"
        out.append(f"- **{c['label']}** ({when}). {d}")
    if b["scenes"]:
        out += ["", "## The full hero-page scene (optional)", "",
                f"The skin dresses {spec['hero']}'s hero page by itself. The full scene also brings the page's own "
                f"lighting, which a mod can't ship as a file the game loads. To add it, download the zip "
                f"([{b['main']['name']}]({download_url}), {zip_note}), unzip it and follow \"The full hero-page scene\" in its "
                "README: you paste a short block into Windows PowerShell, and it builds the scene from your own game "
                "files. Turning the mod off in DMM leaves the scene in place; the README's second block removes it."]
    for name in b["entry"].get("sections", []):
        if name in secs:
            out += ["", f"## {name}", "", secs[name]]
    out += videos_md(b["entry"].get("links", []))
    pics = pictures_line(b.get("made", [])[:pictures]) if pictures else None
    if pics:
        out += ["", pics]
    tail = f"Version {spec['release']}" + (f", built for Deadlock build {spec['game_build']}" if spec.get("game_build") else "") + "."
    if b.get("proven"):
        tail += f" Proven in game on build{'s' if len(b['proven']) > 1 else ''} {join_and(b['proven'])}."
    if spec.get("link") and urllib.parse.urlsplit(spec["link"]).hostname != urllib.parse.urlsplit(download_url).hostname:
        tail += f" Also on [{site_name(spec['link'])}]({spec['link']})."
    out += ["", tail]
    return unwrap("\n".join(out)) + "\n"


def revision(artifacts, installation):
    """What gets installed, and nothing else: the artifacts' bytes and the plan's ids, paths, order and defaults,
    which is what DMM holds a release and revision to (a changed plan under the same pair fails its refresh). Labels
    and URLs are not part of it: a description edit or a moved URL is not a new version."""
    plan = {"components": [{"id": c["id"], "files": c["files"]} for c in installation["components"]],
            "required": installation["requiredComponents"],
            "groups": [{k: g[k] for k in ("id", "minSelections", "maxSelections", "componentIds", "defaultComponentIds")}
                       for g in installation["choiceGroups"]]}
    evidence = [dict({k: a[k] for k in ("id", "filename", "format", "size")}, sha256=a["hashes"]["sha256"]) for a in artifacts]
    blob = json.dumps({"artifacts": evidence, "installation": plan}, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(blob.encode()).hexdigest()[:32]


def check_tree(tree, base_url, descriptor):
    """The rules DMM applies to what we wrote, read back: every URL resolves to a declared origin for its role,
    artifact names, plans, sizes of media and text. The offline checker in DMM's repository takes only relative
    URLs, so this is the check for a tree whose downloads live elsewhere."""
    o = descriptor["networkOrigins"]

    def url(doc_rel, u, role):
        full = urllib.parse.urljoin(base_url + doc_rel, u)
        if origin(full) not in o[role]:
            die(f"{doc_rel} points at {full}, outside the declared {role} origins (an earlier release's download "
                "on a host the source no longer declares? remove it from that file's history)")
        return full

    def local(full):
        if full.startswith(base_url):
            return urllib.parse.unquote(full[len(base_url):])
        return None

    def doc(rel):
        data = tree.files[rel]
        if len(data) > 10 * 1024 * 1024:
            die(f"{rel} is over DMM's 10 MiB JSON limit")
        return json.loads(data)

    for rel in [r for r in tree.files if r.endswith("dmm-source.json")]:
        d = doc(rel)
        if d.get("iconUrl"):
            ic = local(url(rel, d["iconUrl"], "media"))
            if ic in tree.files and len(tree.files[ic]) > MAX_ICON:
                die(f"{ic} is over 128 KiB")
        cat = local(url(rel, d["catalog"]["indexUrl"], "api"))
        if cat not in tree.files:
            die(f"internal: {rel}'s catalog {cat} is not in the tree")
    page = doc("catalog.json")
    held = 0
    for item in page["items"]:
        rel = local(url("catalog.json", item["detailUrl"], "api"))
        listing = doc(rel)
        if listing["id"] != item["id"]:
            die(f"internal: {rel} has id {listing['id']}, the catalog says {item['id']}")
        for im in listing["images"]:
            r = local(url(rel, im, "media"))
            if r in tree.files and len(tree.files[r]) > MAX_MEDIA:
                die(f"{r} is over DMM's 2 MiB image limit")
        held += len(tree.files[rel]) + sum(4 * ((len(tree.files[r]) + 2) // 3) for r in (local(url(rel, im, "media")) for im in listing["images"][:DMM_PICTURES]) if r in tree.files)
        if held > MAX_STORE:
            die(f"the listings up to {listing['id']} come to {held / 2**20:.1f} MiB in DMM, over its {MAX_STORE >> 20} MiB for a whole source: "
                "it would keep showing players the last store that fit. Encode the pictures smaller, or list fewer")
        if len(listing["description"].encode()) > 512 * 1024 or len(listing["tags"]) > 100 or len(listing["images"]) > 32:
            die(f"{rel}: description, tags or images over DMM's limits")
        if listing["availability"] != "available":
            if listing.get("release") or listing.get("releaseHistoryUrl"):
                die(f"internal: {rel} is {listing['availability']} and carries a release")
            continue
        hist_rel = local(url(rel, listing["releaseHistoryUrl"], "api"))
        releases = [(rel, listing["release"])] + [(hist_rel, r) for r in doc(hist_rel)["items"]]
        for at, release in releases:
            if len((release.get("changelog") or "").encode()) > 64 * 1024:
                die(f"{at}: changelog over 64 KiB")
            ids = set()
            for a in release["artifacts"]:
                url(at, a["download"]["url"], "downloads")
                if not plain_name(a["filename"]) or not a["filename"].endswith("." + a["format"]):
                    die(f"{at}: artifact filename {a['filename']!r}")
                ids.add(a["id"])
            inst = release["installation"]
            seen = set()
            for c in inst["components"]:
                for f in c["files"]:
                    if f["artifactId"] not in ids or not f["path"].lower().endswith(".vpk") or "\\" in f["path"] or ":" in f["path"]:
                        die(f"{at}: component {c['id']} file {f!r}")
            for cid in inst["requiredComponents"] + [c for g in inst["choiceGroups"] for c in g["componentIds"]]:
                if cid in seen:
                    die(f"{at}: component {cid} is in two places")
                seen.add(cid)
            if seen != {c["id"] for c in inst["components"]}:
                die(f"{at}: every component must be required or in one choice group")


def main():
    args = sys.argv[1:]
    if clihelp.asked(args):
        print(__doc__)
        return
    if not args or args[0].startswith("--"):
        sys.exit(__doc__)

    def flag(k):
        if k not in args:
            return None
        i = args.index(k)
        if i + 1 >= len(args) or args[i + 1].startswith("--"):
            die(f"{k} needs a value")
        return args[i + 1]

    known = {"--out", "--base-url", "--taxonomy", "--prune"}
    for a in args[1:]:
        if a.startswith("--") and a not in known:
            die(f"unknown option {a} (options: {', '.join(sorted(known))})")
    spec_path = os.path.abspath(args[0])
    base = os.path.dirname(spec_path)
    src = load_json(spec_path, "source spec")
    if not isinstance(src, dict):
        die("the source spec is not a JSON object")
    for k in ("source_id", "name", "base_url"):
        if not isinstance(src.get(k), str) or not src[k].strip():
            die(f"the source spec needs {k}")
    if not re.fullmatch(r"[a-z0-9][a-z0-9._-]{0,127}", src["source_id"]):
        die(f"source_id {src['source_id']!r}: lowercase letters, digits, '.', '_' and '-' (and never change it)")
    if len(src["name"].encode()) > 256:
        die("name is over 256 bytes")
    if "description" in src and not (isinstance(src["description"], str) and src["description"].strip()
                                     and "\n" not in src["description"] and len(src["description"]) <= 300
                                     and not re.search(r"[<*_`\[]", src["description"])):
        die("description is one line of plain text up to 300 characters: DMM's directory shows it as it is")
    if not isinstance(src.get("mods"), list) or not src["mods"]:
        die("the source spec needs mods: [...]")
    out = flag("--out") or src.get("out")
    if not out:
        die("the source spec has no out and no --out was given")
    out = os.path.abspath(resolve(base, out))
    if os.path.isfile(out):
        die(f"out {out} is a file")
    if os.path.normcase(base + os.sep).startswith(os.path.normcase(out + os.sep)):
        die(f"refusing to write into {out}: it holds the source spec")

    base_url = folder_url(flag("--base-url") or src["base_url"], "base_url")
    homepage = src.get("homepage") or base_url
    check_url(homepage, "homepage")
    authors = src.get("authors", {})
    if not isinstance(authors, dict) or not all(isinstance(v, str) for v in authors.values()):
        die("authors must map an author's name (as bundle.json says it) to the address of their own site")
    for v in authors.values():
        check_url(v, "authors entry")
    media_url = folder_url(src.get("media_url") or base_url + "media/", "media_url")
    dl_template = src.get("downloads_url") or base_url + "files/"
    taxonomy = None
    tax_path = flag("--taxonomy") or src.get("taxonomy")
    if tax_path:
        t = load_json(resolve(base, tax_path), "taxonomy")
        if t.get("format") != "dmm-taxonomy" or t.get("version") != 1:
            die(f"{tax_path} is not DMM's taxonomy (format dmm-taxonomy, version 1)")
        taxonomy = {"heroes": {h["id"]: h["name"] for h in t["heroes"]}, "contentTypes": {c["id"]: c["name"] for c in t["contentTypes"]}}

    bundles = [read_bundle(e, base, taxonomy) for e in src["mods"]]
    if len({b["id"] for b in bundles}) != len(bundles):
        die("two mods share a listing id")
    zip_names = [x["name"].lower() for b in bundles for x in b["zips"]]
    if len(set(zip_names)) != len(zip_names):
        die("two mods share a zip name; their downloads would collide")

    tree = Tree(out)
    old = read_manifest(out)
    for rel in old:
        tree.path(rel)  # a manifest naming a path outside out is refused, not obeyed
    api_origin = origin(base_url)
    downloads, media = set(), set()
    notes, uploads = [], []
    for o in src.get("download_origins", []):
        check_url(o, "download_origins entry")
        if origin(o) != o.rstrip("/"):
            die(f"download_origins entry {o!r} must be an origin: scheme and host, no path")
        downloads.add(origin(o))

    entries, listings = [], []
    for b in bundles:
        spec = b["spec"]
        dl_base = folder_url(dl_template.replace("{id}", b["id"]).replace("{version}", spec["release"]), "downloads_url")
        for x in b["zips"]:
            x["url"] = dl_base + urllib.parse.quote(x["name"])
            downloads.add(origin(x["url"]))
            if urllib.parse.urlsplit(x["url"]).hostname == "github.com" and "/releases/download/" in x["url"]:
                if GITHUB_RELEASE_REDIRECT not in downloads:
                    notes.append(f"GitHub release downloads redirect to {GITHUB_RELEASE_REDIRECT}: declared as a download origin")
                downloads.add(GITHUB_RELEASE_REDIRECT)
            x["rel"] = urllib.parse.unquote(x["url"][len(base_url):]) if x["url"].startswith(base_url) else None
            if x["rel"]:
                if x["size"] > PAGES_FILE_LIMIT:
                    die(f"{x['name']} is {x['size'] / 2**20:.0f} MiB: over GitHub's 100 MiB file limit for a Pages "
                        "repository; host downloads elsewhere (downloads_url) or make the zip smaller")
                if x["size"] > 50 * 2**20:
                    notes.append(f"{x['name']} is {x['size'] / 2**20:.1f} MiB: git warns over 50 MiB and takes it")
                tree.copy(x["rel"], x["path"], x["sha256"])
            else:
                uploads.append((x["path"], x["url"]))
        dl_url, page_dl = b["main"]["url"], b["main"]["rel"] or b["main"]["url"]
        mrel = f"mods/{b['id']}.json"

        images, image_rels = [], []
        b["image_sizes"] = {}
        # Keep the bundle previews addressable when a listing switches to a curated gallery.
        listed_previews = [(name, data, True) for name, data in b["previews"]]
        legacy_previews = [(name, data, False) for name, data in b["legacy_previews"]]
        for name, data, listed in listed_previews + legacy_previews:
            stem = os.path.splitext(name)[0]
            target = media_url + f"{b['id']}/{stem}"
            if not re.fullmatch(r"[A-Za-z0-9._-]+", stem):
                die(f"{b['id']}: preview {name!r} needs a plain name (letters, digits, . _ -)")
            if target.startswith(base_url):
                rel_stem = target[len(base_url):]
                if not listed and (rel_stem + ".jpg" in tree.files or rel_stem + ".webp" in tree.files):
                    continue
                rel, size = put_picture(tree, rel_stem, data, f"{b['id']}: {name}")
                if listed:
                    image_rels.append(rel)
                    b["image_sizes"][rel] = size
                    images.append(rel_url(mrel, rel))
            else:
                die(f"media_url {media_url} is not under base_url {base_url}: media is written into the tree, so "
                    "it must be served from it")
            media.add(origin(target))

        artifacts = [{"id": x["id"], "filename": x["name"], "format": "zip", "download": {"url": None}, "size": x["size"],
                      "hashes": {"sha256": x["sha256"]}} for x in b["zips"]]
        installation = {"mode": "components", "components": b["components"],
                        "requiredComponents": b["required"], "choiceGroups": b["groups"]}
        rev = revision(artifacts, installation)
        published = published_of(spec)
        notes_text = changelog_section(b["changelog"], spec["release"]) if b["changelog"] else None
        if b["changelog"] and notes_text is None:
            die(f"{b['id']}: CHANGELOG.md has no '## {spec['release']}' section")

        def release_doc(doc_rel):
            r = {"id": f"{spec['release']}-{rev[:8]}", "contentRevision": rev, "version": spec["release"],
                 "publishedAt": published}
            if notes_text:
                r["changelog"] = notes_text
            r["artifacts"] = [dict(a, download={"url": rel_url(doc_rel, x["rel"]) if x["rel"] else x["url"]})
                              for a, x in zip(artifacts, b["zips"])]
            r["installation"] = installation
            return r

        hrel = f"mods/{b['id']}/releases.json"
        history = [release_doc(hrel)]
        if hrel in old and os.path.isfile(tree.path(hrel)):
            try:
                earlier = json.load(open(tree.path(hrel), encoding="utf-8"))["items"]
            except (OSError, ValueError, KeyError, TypeError) as e:
                die(f"{hrel} from the last run does not read ({e}); move it away to start the history again")
            for r in earlier:
                if r.get("id") == history[0]["id"]:
                    continue
                if isinstance(r.get("changelog"), str) and isinstance(r.get("version"), str):
                    r["changelog"] = without_heading(r["changelog"], r["version"])
                if r.get("version") == spec["release"]:
                    notes.append(f"{b['id']}: release {spec['release']} was published before with other bytes "
                                 f"({r.get('contentRevision')}); give a new build a new release number")
                history.append(r)
            history = history[:1] + sorted(history[1:], key=lambda r: (r.get("publishedAt") or "", r["id"]), reverse=True)
        tree.json(hrel, {"items": history, "nextCursor": None})

        dl_note = f"{b['main']['size'] / 1e6:.0f} MB"
        hero_name = taxonomy["heroes"][spec["hero_id"]] if taxonomy else spec["hero"]
        listing = {
            "id": b["id"], "title": spec["name"], "availability": "available", "isNsfw": spec["nsfw"],
            "description": description(b, dl_url, dl_note), "descriptionFormat": "markdown",
            "author": spec["author"], "hero": spec["hero_id"], "contentType": spec["content_type"],
            "tags": spec.get("tags", []), "images": images[:DMM_PICTURES],
            "homepageUrl": b["entry"].get("homepage") or f"{base_url}{b['id']}/",
            "updatedAt": published, "release": release_doc(mrel), "releaseHistoryUrl": rel_url(mrel, hrel),
        }
        tree.json(mrel, listing)
        b["prose"] = description(b, dl_url, dl_note, pictures=0)
        listings.append(listing)
        entries.append((b, listing, page_dl, image_rels, hero_name, history))

    # What is coming: a card on the landing page, and (in_manager) a listing DMM shows but cannot install. DMM has
    # no "coming soon" state; "unavailable" is its word for a listing with nothing to install yet, so the
    # description says what it is. Released later under the same id, the listing turns installable in place.
    upcoming = []
    for n, u in enumerate(src.get("upcoming", [])):
        if not isinstance(u, dict) or not isinstance(u.get("title"), str) or not u["title"].strip():
            die("each upcoming entry needs a title")
        u = dict(u)
        uid = u.get("id")
        if uid is not None and (not safe_id(uid) or uid in RESERVED_DIRS or uid in {b["id"] for b in bundles}):
            die(f"upcoming id {uid!r} must be a new listing id (lowercase letters, digits, hyphens)")
        u["made"] = made_of(u, f"upcoming {u['title']!r}")
        if u["made"] and not u.get("image"):
            die(f"upcoming {u['title']!r}: made says how its image was made, and it has no image")
        if u.get("image"):
            ip = resolve(base, u["image"])
            if not os.path.isfile(ip):
                die(f"upcoming image {ip} does not exist")
            rel_stem = f"media/{uid}/teaser" if uid else f"media/upcoming-{n + 1}"
            if not (media_url + rel_stem[len("media/"):]).startswith(base_url):
                die("an upcoming image is written into the tree, so media_url must be under base_url")
            u["image_rel"], u["image_size"] = put_picture(tree, rel_stem, open(ip, "rb").read(),
                                                          f"upcoming {u['title']!r}")
            media.add(origin(base_url))
        where = f"upcoming {u['title']!r}"
        u["links"] = u.get("links", [])
        check_links(u["links"], where)
        for k in ("tagline", "note", "hero", "when", "author"):
            if u.get(k) is not None and (not isinstance(u[k], str) or not u[k].strip()):
                die(f"{where}: {k} must be words")
        if u.get("date") is not None and not iso_date(u["date"]):
            die(f"{where}: date {u['date']!r} is not YYYY-MM-DD")
        # Its copy: the page it will have, cut to what can be said before it is out, or the card's note. With a
        # page it gets its own page at <id>/, the address its mod's page takes over when it is released.
        lead = (u.get("note") or "").strip()
        if u.get("page"):
            if not uid:
                die(f"{where}: a page needs an id (its address becomes the mod's own page when it is out)")
            pp = resolve(base, u["page"])
            if not os.path.isfile(pp):
                die(f"{where}: page {pp} does not exist")
            lead = re.sub(r"\A#+ [^\n]*\n+", "", page_markdown(open(pp, encoding="utf-8").read()))
            u["page_rel"] = f"{uid}/index.html"
        u["copy"] = with_tagline(lead, u.get("tagline"))
        if u.get("in_manager"):
            for k in ("id", "author", "hero_id"):
                if not isinstance(u.get(k), str) or not u[k]:
                    die(f"{where}: in_manager needs {k}")
            if not isinstance(u.get("nsfw"), bool):
                die(f"{where}: in_manager needs nsfw true or false")
            ctype = u.get("content_type", "skins")
            if ctype not in (taxonomy["contentTypes"] if taxonomy else CONTENT_TYPES):
                die(f"{where}: content_type {ctype!r} is not a DMM content type")
            if taxonomy and u["hero_id"] not in taxonomy["heroes"]:
                die(f"{where}: hero_id {u['hero_id']!r} is not in the taxonomy")
            mrel = f"mods/{uid}.json"
            words = ([u["copy"], ""] if u["copy"] else []) + [NOT_YET]
            words += videos_md(u["links"])
            pics = pictures_line([u["made"]]) if u.get("image_rel") else None
            if pics:
                words += ["", pics]
            listing = {"id": uid, "title": u["title"], "availability": "unavailable", "isNsfw": u["nsfw"],
                       "description": unwrap("\n".join(words)) + "\n", "descriptionFormat": "markdown",
                       "author": u["author"], "hero": u["hero_id"], "contentType": ctype, "tags": u.get("tags", []),
                       "images": [rel_url(mrel, u["image_rel"])] if u.get("image_rel") else [],
                       "homepageUrl": f"{base_url}{uid}/" if u.get("page_rel") else base_url}
            if u.get("date"):
                listing["updatedAt"] = f"{u['date']}T12:00:00Z"
            tree.json(mrel, listing)
            listings.append(listing)
        upcoming.append(u)

    icon_rel = None
    if src.get("icon"):
        ip = resolve(base, src["icon"])
        if not os.path.isfile(ip):
            die(f"icon {ip} does not exist")
        icon_target = media_url + "icon.jpg"
        if not icon_target.startswith(base_url):
            die("the icon is written into the tree, so media_url must be under base_url")
        icon_rel = icon_target[len(base_url):]
        icon_data = open(ip, "rb").read()
        tree.put(icon_rel, jpeg(icon_data, 256, MAX_ICON, square=True)[0])
        clear = icon_png(icon_data)
        if clear:
            # A round or cut-out icon keeps its see-through corners: a JPEG would fill them in white or black on
            # DMM's dark cards. icon.jpg stays written, so an address already handed out keeps working.
            icon_rel = icon_rel[:-len(".jpg")] + ".png"
            tree.put(icon_rel, clear)
        media.add(origin(icon_target))

    items = [{"id": l["id"], "title": l["title"], "availability": l["availability"], "isNsfw": l["isNsfw"],
              "hero": l["hero"], "contentType": l["contentType"], "detailUrl": rel_url("catalog.json", f"mods/{l['id']}.json")}
             for l in listings]
    snapshot = hashlib.sha256(json.dumps([items, listings], sort_keys=True).encode()).hexdigest()[:16]
    tree.json("catalog.json", {"snapshotId": snapshot, "items": items, "nextUrl": None})

    def descriptor(at):
        d = {"format": "dmm-source", "protocolVersion": "1.0", "sourceId": src["source_id"], "name": src["name"],
             **({"description": src["description"].strip()} if src.get("description") else {}), "gameId": "deadlock", "catalog": {"kind": "static", "indexUrl": rel_url(at, "catalog.json")},
             "networkOrigins": {"api": [api_origin], "downloads": sorted(downloads), "media": sorted(media)},
             "homepageUrl": homepage}
        if icon_rel:
            d["iconUrl"] = rel_url(at, icon_rel)
        d["capabilities"] = {"search": "local", "releaseHistory": True, "installationChoices": True}
        return d

    desc_url = base_url + "dmm-source.json"
    tree.json("dmm-source.json", descriptor("dmm-source.json"))
    if urllib.parse.urlsplit(base_url).path == "/":
        tree.json(".well-known/dmm-source.json", descriptor(".well-known/dmm-source.json"))
    tree.put(".nojekyll", b"")
    page = src.get("page") or {}
    if not isinstance(page, dict):
        die("page must be an object: title, intro, css, head, header, footer, front, add_source")
    add = page.get("add_source", True)
    if add is not True and add is not False and not (
            isinstance(add, dict) and set(add) <= {"label", "note", "shiv"} and isinstance(add.get("shiv", False), bool)
            and all(isinstance(v, str) and v.strip() and "<" not in v for k, v in add.items() if k != "shiv")
            and len(add.get("label", "")) <= 48 and len(add.get("note", "")) <= 200):
        die("page.add_source must be true, false or {label, note, shiv}: plain words, a label up to 48 characters, "
            "a note up to 200, and shiv true or false")
    theme = {k: fragment(base, page, k) for k in ("css", "head", "header", "footer", "front")}
    tree.put("index.html", landing(src, base_url, desc_url, entries, icon_rel, theme, upcoming))
    for en in entries:
        tree.put(f"{en[1]['id']}/index.html", mod_page(src, base_url, desc_url, en, icon_rel, theme))
    for u in upcoming:
        if u.get("page_rel"):
            tree.put(u["page_rel"], teaser_page(src, base_url, desc_url, u, icon_rel, theme))
    tree.put("feed.xml", atom(src, base_url, entries))
    tree.put("sitemap.xml", sitemap(base_url, entries, upcoming))
    check_tree(tree, base_url, descriptor("dmm-source.json"))

    # Nothing is written over a file this tool did not write (unless it already holds the same bytes).
    for rel, data in tree.files.items():
        p = tree.path(rel)
        if rel in old or not os.path.exists(p):
            continue
        if os.path.isdir(p):
            die(f"refusing to write {rel}: a folder of that name is in {out}")
        same = sha256_file(p) == (data[2] if isinstance(data, tuple) else hashlib.sha256(data).hexdigest())
        if not same:
            die(f"refusing to replace {p}: this tool did not write it (it is not in {MANIFEST})")

    # Artifacts and media first, then the release documents, the catalog, and the descriptor last, so a host that
    # serves the folder while it is written never lists a release whose bytes are not there yet.
    order = lambda rel: (0 if isinstance(tree.files[rel], tuple) or rel.startswith("media/") else
                         1 if rel.startswith("mods/") else 2 if rel == "catalog.json" else 3, rel)
    for rel in sorted(tree.files, key=order):
        data, p = tree.files[rel], tree.path(rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        if isinstance(data, tuple):
            if os.path.isfile(p) and os.path.getsize(p) == os.path.getsize(data[1]) and sha256_file(p) == data[2]:
                continue
            shutil.copyfile(data[1], p + ".tmp")
        else:
            if os.path.isfile(p) and open(p, "rb").read() == data:
                continue
            with open(p + ".tmp", "wb") as f:
                f.write(data)
        os.replace(p + ".tmp", p)

    kept = set()
    dl_prefix = dl_template[len(base_url):] if dl_template.startswith(base_url) and "{" not in dl_template else None
    for rel in sorted(old - set(tree.files) - {MANIFEST}):
        p = tree.path(rel)
        if dl_prefix and rel.startswith(dl_prefix) and rel.endswith(".zip") and "--prune" not in args and os.path.isfile(p):
            kept.add(rel)
            continue
        if os.path.isfile(p):
            os.remove(p)
            print("removed", rel)
        d = os.path.dirname(p)
        while d != tree.out and os.path.isdir(d) and not os.listdir(d):
            os.rmdir(d)
            d = os.path.dirname(d)
    with open(os.path.join(out, MANIFEST + ".tmp"), "w", encoding="utf-8", newline="\n") as f:
        f.write("".join(r + "\n" for r in sorted(set(tree.files) | kept | {MANIFEST})))
    os.replace(os.path.join(out, MANIFEST + ".tmp"), os.path.join(out, MANIFEST))

    for b, l, dl_url, _, _, _ in entries:
        r = l["release"]
        sizes = " + ".join(f"{x['size'] / 1e6:.1f}" for x in b["zips"])
        print(f"  {b['id']}: {r['version']} ({r['id']}), {sizes} MB, "
              f"{len(r['installation']['components'])} component(s), {len(l['images'])} image(s)")
    for rel in sorted(kept):
        print("kept", rel, "(an earlier release's download; --prune removes it)")
    for n in notes:
        print("note:", n)
    for path, url in uploads:
        print(f"upload {path} -> {url}")
    print("source ->", out)
    print("descriptor:", desc_url)
    print("add link:", dmm_link("add", url=desc_url))


def dmm_link(action, **params):
    return f"deadlock-mod-manager://sources/{action}?" + "&".join(f"{k}={urllib.parse.quote(v, safe='')}" for k, v in params.items())


PAGE_CSS = """
:root { --bg: #f6f4ef; --surface: #ffffff; --ink: #1d1b18; --muted: #6b665d; --line: #e2ddd3; --accent: #9a3b1f;
  --accent-ink: #ffffff; --soft: #efe9de; --font: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  --mono: ui-monospace, "Cascadia Mono", Consolas, monospace; --width: 58rem; --prose: 42rem; --radius: 8px;
  color-scheme: light dark; }
@media (prefers-color-scheme: dark) { :root { --bg: #15140f; --surface: #1f1d17; --ink: #ece7dc; --muted: #a29b8d;
  --line: #34312a; --accent: #e07a4f; --accent-ink: #15140f; --soft: #2a2720; } }
* { box-sizing: border-box; }
html { -webkit-text-size-adjust: 100%; }
body { margin: 0; background: var(--bg); color: var(--ink); font: 16px/1.55 var(--font); }
img { max-width: 100%; height: auto; display: block; }
picture { display: contents; }
a { color: inherit; text-underline-offset: 0.2em; }
a:focus-visible, summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
.wrap { width: 100%; max-width: var(--width); margin-inline: auto; padding-inline: clamp(1rem, 4vw, 1.5rem); }
main { padding-block: 2.5rem 4rem; }
.crumb { font-size: 0.9rem; color: var(--muted); margin: 0 0 1.25rem; }
.crumb a { text-decoration: none; }
.crumb a:hover { text-decoration: underline; }
.page-title { font-size: clamp(2rem, 1.5rem + 2vw, 3rem); line-height: 1.15; letter-spacing: -0.02em; margin: 0 0 0.35rem;
  text-wrap: balance; }
.tagline { font-size: 1.15rem; font-style: italic; margin: 0 0 0.5rem; }
.lede { color: var(--muted); max-width: var(--prose); margin: 0 0 0.5rem; }
.meta { color: var(--muted); font-size: 0.9rem; font-variant-numeric: tabular-nums; margin: 0; }
.sec { margin-top: 3rem; }
.sec-head { margin-bottom: 1rem; padding-bottom: 0.75rem; border-bottom: 1px solid var(--line); }
.sec-title { font-size: 0.78rem; font-weight: 600; letter-spacing: 0.12em; text-transform: uppercase; color: var(--muted); margin: 0; }
.card { display: flex; flex-wrap: wrap; gap: 1.5rem; padding-block: 1.5rem; }
.card + .card { border-top: 1px solid var(--line); }
.card-shot { position: relative; flex: 0 1 24rem; min-width: min(100%, 16rem); border-radius: var(--radius); overflow: hidden; background: var(--soft);
  aspect-ratio: 16 / 9; }
.card-shot img { width: 100%; height: 100%; object-fit: cover; object-position: 50% 20%; }
.card-body { flex: 1 1 18rem; min-width: 0; }
.card-line { margin: 0 0 0.5rem; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0.15rem 0.45rem; }
.card-title { font-weight: 600; font-size: 1.15rem; text-decoration: none; }
a.card-title:hover { text-decoration: underline; }
.card-text { color: var(--muted); margin: 0 0 1rem; max-width: 60ch; }
.pill { display: inline-flex; align-items: center; gap: 0.35em; padding: 0.1em 0.55em; border: 1px solid var(--line);
  border-radius: calc(var(--radius) * 0.5); font-size: 0.72rem; font-weight: 600; letter-spacing: 0.04em; color: var(--muted);
  white-space: nowrap; }
.pill.badge { border-color: var(--accent); color: var(--accent); }
.actions { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: center; margin: 1rem 0 0.5rem; }
.btn { display: inline-flex; align-items: center; gap: 0.5em; min-height: 2.75rem; padding: 0.55rem 1rem; border-radius: var(--radius);
  border: 1px solid var(--line); background: var(--surface); color: var(--ink); text-decoration: none; font-weight: 600;
  font-size: 0.95rem; }
.btn:hover { border-color: var(--muted); }
.btn.primary { background: var(--accent); border-color: var(--accent); color: var(--accent-ink); }
.btn .dim { font-weight: 400; opacity: 0.7; }
.pick { display: flex; flex-wrap: wrap; gap: 0.5rem; border: 0; margin: 1rem 0 0; padding: 0; min-width: 0; }
.pick[hidden] { display: none; }
.pick legend { padding: 0; margin: 0 0 0.4rem; font-size: 0.9rem; color: var(--muted); }
.pick label { position: relative; cursor: pointer; }
.pick input { position: absolute; inset: 0; opacity: 0; margin: 0; cursor: pointer; }
.pick span { display: block; padding: 0.45rem 0.9rem; border: 1px solid var(--line); border-radius: var(--radius); }
.pick input:checked + span { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); }
.pick input:focus-visible + span { outline: 2px solid var(--accent); outline-offset: 2px; }
.thumbs a[hidden] { display: none; }
.add-source { margin: 1.75rem 0 0; }
.add-btn { min-height: 3.25rem; padding: 0.7rem 1.4rem 0.7rem 1.1rem; gap: 0.6em; font-size: 1.05rem; font-weight: 700;
  letter-spacing: -0.005em; }
.add-glyph { flex: none; width: 1.25em; height: 1.25em; }
.add-note { color: var(--muted); font-size: 0.92rem; max-width: var(--prose); margin: 0.7rem 0 0; }
.add-split { display: inline-grid; grid-template-columns: 7fr 3fr; width: min(100%, 21rem); border-radius: var(--radius); }
.add-split .add-btn { justify-content: center; padding-inline: 0.5rem; white-space: nowrap; }
.add-split .add-btn:first-child { border-start-end-radius: 0; border-end-end-radius: 0; }
.add-split .add-btn:last-child { border-start-start-radius: 0; border-end-start-radius: 0; border-inline-start: 1px solid var(--accent-ink); }
.add-split .add-btn:focus-visible { position: relative; z-index: 1; }
.add-say { display: grid; }
.add-say > * { grid-area: 1 / 1; }
.add-say > :first-child:not(:only-child) { transition: opacity 120ms; }
.add-say.said > :first-child { opacity: 0; }
.add-say [role=status] { color: var(--ink); }
.add-get { color: var(--muted); font-size: 0.88rem; margin: 0.35rem 0 0; }
.add-get a { color: var(--muted); }
.add-get a:hover { color: var(--ink); }
@media (max-width: 30rem) { .add-btn { display: flex; width: 100%; justify-content: center; } .add-split { width: 100%; } }
.more { font-size: 0.95rem; padding: 0.55rem 0.25rem; }
.small { font-size: 0.88rem; color: var(--muted); margin: 0.5rem 0; max-width: var(--prose); }
.url { display: block; padding: 0.6rem 0.75rem; border-radius: var(--radius); background: var(--soft); border: 1px solid var(--line);
  font: 0.85rem/1.4 var(--mono); overflow-wrap: anywhere; user-select: all; max-width: var(--prose); }
code { font: 0.85em var(--mono); background: var(--soft); padding: 1px 5px; border-radius: 4px; overflow-wrap: anywhere; }
.gallery { margin: 1.5rem 0 0; }
.stage { position: relative; }
.made { position: absolute; left: 0.6rem; bottom: 0.6rem; padding: 0.1rem 0.5rem; border-radius: 999px; pointer-events: none;
  font-size: 0.72rem; line-height: 1.5; letter-spacing: 0.02em; color: #fff; background: rgb(0 0 0 / 0.5); }
.made[hidden] { display: none; }
.shot { display: block; border-radius: var(--radius); overflow: hidden; background: var(--soft); }
.shot img { width: 100%; max-height: 78vh; object-fit: contain; }
.thumbs { display: flex; gap: 0.5rem; margin-top: 0.5rem; overflow-x: auto; padding-bottom: 0.25rem; }
.thumbs a { flex: 0 0 auto; width: 6.5rem; aspect-ratio: 16 / 10; border-radius: calc(var(--radius) * 0.75); overflow: hidden;
  border: 1px solid var(--line); opacity: 0.6; }
.thumbs a:hover, .thumbs a[aria-current="true"] { opacity: 1; border-color: var(--muted); }
.thumbs img { width: 100%; height: 100%; object-fit: cover; object-position: 50% 20%; }
.prose { max-width: var(--prose); margin-top: 2.5rem; }
.prose h2 { font-size: 1.3rem; margin: 2.2rem 0 0.6rem; }
.prose h3 { font-size: 1.05rem; margin: 2rem 0 0.6rem; }
.prose h4 { font-size: 1.1rem; font-weight: 500; margin: 0 0 1rem; }
.prose p { margin: 0 0 1rem; }
.prose ul, .prose ol { margin: 0 0 1rem; padding-left: 1.3rem; }
.prose li { margin: 0 0 0.45rem; }
.prose blockquote { margin: 0 0 1rem; padding: 0.1rem 0 0.1rem 1rem; border-left: 2px solid var(--line); color: var(--muted); }
.prose blockquote p { margin: 0; }
.prose hr { border: 0; border-top: 1px solid var(--line); margin: 2rem 0; }
.prose a { text-decoration: underline; }
.releases { list-style: none; margin: 0; padding: 0; max-width: var(--prose); }
.releases > li { padding: 1rem 0; }
.releases > li + li { border-top: 1px solid var(--line); }
.rel-head { margin: 0 0 0.4rem; display: flex; flex-wrap: wrap; gap: 0.15rem 0.6rem; align-items: baseline; }
.rel-head strong { font-size: 1.05rem; }
.releases ul { margin: 0; padding-left: 1.2rem; color: var(--muted); }
.releases li li { margin: 0 0 0.25rem; }
.facts { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 0.4rem 1.25rem; margin: 0; max-width: var(--prose);
  font-size: 0.92rem; }
.facts dt { color: var(--muted); }
.facts dd { margin: 0; overflow-wrap: anywhere; }
.foot { margin-top: 1rem; padding-block: 1.5rem 3rem; font-size: 0.88rem; color: var(--muted); border-top: 1px solid var(--line); }
.foot p { margin: 0 0 0.5rem; max-width: var(--prose); }
@media (prefers-reduced-motion: reduce) { * { transition: none !important; animation: none !important; } }
"""

# The gallery without this script is a row of links to the pictures; with it, a thumbnail shows its picture in place.
GALLERY_JS = """
document.querySelectorAll('.gallery').forEach(function (g) {
  var shot = g.querySelector('.shot'), img = shot && shot.querySelector('img'), made = g.querySelector('.made');
  if (!img) return;
  g.querySelectorAll('.thumbs a').forEach(function (a) {
    a.addEventListener('click', function (ev) {
      ev.preventDefault();
      img.src = a.href; img.alt = a.querySelector('img').alt; shot.href = a.href;
      var still = shot.querySelector('source');
      if (still) still.srcset = a.getAttribute('data-still') || a.href;
      if (made) {
        var label = a.getAttribute('data-made-label');
        made.textContent = label || ''; made.hidden = !label; made.setAttribute('data-made', a.getAttribute('data-made') || '');
      }
      g.querySelectorAll('.thumbs a').forEach(function (b) { b.setAttribute('aria-current', b === a ? 'true' : 'false'); });
    });
  });
});
"""

# The picker over the buttons: the pick is what Install and Download point at, which pictures the gallery holds, and
# the page's address, so a link to one alternative opens on it.
PICK_JS = """
document.querySelectorAll('.pick').forEach(function (box) {
  var root = document.documentElement, actions = box.nextElementSibling, inputs = Array.from(box.querySelectorAll('input'));
  var install = actions.querySelector('.primary'), zip = actions.querySelector('[download]'), size = zip.querySelector('.dim');
  function show(input, turn) {
    var id = input.value;
    input.checked = true;
    install.href = input.getAttribute('data-install'); zip.href = input.getAttribute('data-zip');
    size.textContent = input.getAttribute('data-size');
    root.setAttribute('data-pick', id);
    var thumbs = Array.from(document.querySelectorAll('.thumbs a')), of = function (a) { return a.getAttribute('data-of'); };
    thumbs.forEach(function (a) { a.hidden = !!of(a) && of(a) !== id; });
    var own = thumbs.filter(function (a) { return of(a) === id; })[0];
    if (own && turn) own.click();
    document.dispatchEvent(new CustomEvent('pick', { detail: { id: id, asked: turn } }));
  }
  function named() { return inputs.filter(function (i) { return '#' + i.value === location.hash; })[0]; }
  box.addEventListener('change', function (ev) { show(ev.target, true); history.replaceState(null, '', '#' + ev.target.value); });
  addEventListener('hashchange', function () { if (named()) show(named(), true); });
  box.hidden = false;
  show(named() || inputs.filter(function (i) { return i.checked; })[0], !!named());
});
"""

# Shiv opens a source's address when it is pasted into its window, and has no link of its own. Without this script, or
# without the clipboard, its half of the button is a link to the address on the front page.
SHIV_JS = """
document.querySelectorAll('[data-copy]').forEach(function (a) {
  if (!navigator.clipboard) return;
  var box = a.closest('.add-source'), say = box.querySelector('.add-say'), told = say.querySelector('[role=status]');
  var word = a.querySelector('span'), name = word.textContent, key = /Mac/.test(navigator.platform) ? 'Cmd' : 'Ctrl', back;
  a.setAttribute('role', 'button');
  a.addEventListener('keydown', function (ev) { if (ev.key === ' ') { ev.preventDefault(); a.click(); } });
  a.addEventListener('click', function (ev) {
    ev.preventDefault();
    navigator.clipboard.writeText(a.getAttribute('data-copy')).then(function () {
      told.textContent = 'Address copied. Open Shiv and press ' + key + '+V.';
      say.classList.add('said');
      word.textContent = 'Copied';
      clearTimeout(back);
      back = setTimeout(function () { word.textContent = name; }, 2000);
    }, function () { location.href = a.href; });
  });
});
"""

MONTHS = ("January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
          "December")
RESERVED_DIRS = ("mods", "media", "files")
# A link's kind: "same" is this mod on another site (its Nexus Mods page), "video" is a video of it (a trailer).
# Without a kind a link is related material and appears on the page only.
LINK_KINDS = ("same", "video")
# What an upcoming listing says under its copy. DMM has no "coming soon" state, so the description says it.
NOT_YET = "**Not out yet.** This listing becomes the download when it is."
# How a picture was made, so a player can tell what the skin looks like in their game from what it looks like
# staged: the badge on the picture, the words for one and for several in a sentence, and the IPTC digital source
# type (http://cv.iptc.org/newscodes/digitalsourcetype/) the page's structured data gives it. A closed list: a new
# way of making pictures is a new entry here, never free text. "edited" on a picture adds ", edited" (retouched or
# put together from several); a picture an AI model changed is "ai", whatever it started as.
MADE = {
    "game": ("In game", "a screenshot from the game", "screenshots from the game", "screenCapture"),
    "viewer": ("Source 2 Viewer", "from Source 2 Viewer", "from Source 2 Viewer", "digitalCreation"),
    "tools": ("Workshop Tools", "from Valve's Workshop Tools", "from Valve's Workshop Tools", "digitalCreation"),
    "sfm": ("Source Filmmaker", "a Source Filmmaker render", "Source Filmmaker renders", "digitalCreation"),
    "blender": ("Blender render", "a Blender render", "Blender renders", "digitalCreation"),
    "render": ("3D render", "a 3D render", "3D renders", "digitalCreation"),
    "drawn": ("Digitally illustrated", "a digital illustration", "digital illustrations", "digitalCreation"),
    "ai": ("AI-generated", "AI-generated", "AI-generated", "trainedAlgorithmicMedia"),
}
IPTC_SOURCE = "http://cv.iptc.org/newscodes/digitalsourcetype/"


def listing_pictures(pictures, base, lid):
    """A listing's own pictures, shown on its page and in DMM in place of the bundle's previews, as (name, bytes) and
    their made. A picture is the listing's, not the release's: a new one needs no new zip, and DMM offers no update for
    it. The zip keeps its own previews for its README."""
    if not isinstance(pictures, list) or not pictures:
        die(f"{lid}: pictures is a list of {{image, made}}, at least one")
    out, made = [], []
    for n, p in enumerate(pictures):
        where = f"{lid}: pictures[{n}]"
        if not isinstance(p, dict) or not isinstance(p.get("image"), str):
            die(f"{where} needs an image: a JPEG, PNG or animated WebP file")
        path = resolve(base, p["image"])
        name = os.path.basename(path)
        if not re.fullmatch(r"[A-Za-z0-9._-]+\.(?:jpe?g|png|webp)", name, flags=re.I):
            die(f"{where}: {name!r} needs a plain name (letters, digits, . _ -) ending .jpg, .png or .webp")
        if any(os.path.splitext(name)[0].lower() == os.path.splitext(o)[0].lower() for o, _ in out):
            die(f"{where}: two pictures would both be media/{lid}/{os.path.splitext(name)[0]}.*")
        if not os.path.isfile(path):
            die(f"{where}: no {path}")
        with open(path, "rb") as f:
            data = f.read()
        if name.lower().endswith(".webp"):
            if not animated_webp(data):
                die(f"{where}: {name} is not an animated WebP; save a still as JPEG or PNG")
        elif not (data.startswith(b"\xff\xd8\xff") or data.startswith(b"\x89PNG\r\n\x1a\n")):
            die(f"{where}: {name} is not a JPEG or PNG")
        out.append((name, data))
        made.append(made_of(p, where))
    return out, made


def made_of(p, where):
    """A picture's `made` and `edited` as (kind, edited), or None when it does not say."""
    if p.get("made") is None:
        if p.get("edited") is not None:
            die(f"{where}: edited needs made beside it")
        return None
    if p["made"] not in MADE:
        die(f"{where}: made {p['made']!r} is not one of {', '.join(MADE)}")
    if not isinstance(p.get("edited", False), bool):
        die(f"{where}: edited is true or false")
    return (p["made"], bool(p.get("edited")))


def made_label(m):
    return MADE[m[0]][0] + (", edited" if m[1] else "") if m else ""


def made_words(m):
    """One picture's making in a phrase: "a Blender render", "a screenshot from the game, edited"."""
    return MADE[m[0]][1] + (", edited" if m[1] else "")


def made_source_type(m):
    if m[0] == "game" and m[1]:
        return IPTC_SOURCE + "compositeCapture"
    return IPTC_SOURCE + MADE[m[0]][3]


def pictures_line(made):
    """One sentence for the description, which DMM shows beside the pictures with no badge: how each was made, by
    its number. None when no picture says."""
    if not any(made):
        return None
    groups = {}
    for i, m in enumerate(made, 1):
        groups.setdefault(m, []).append(i)
    parts = []
    for m, nums in groups.items():
        runs, start = [], nums[0]
        for a, b in zip(nums, nums[1:] + [None]):
            if b != a + 1:
                runs.append(str(start) if start == a else f"{start} to {a}")
                start = b
        many = len(nums) > 1
        what = "unlabelled" if m is None else MADE[m[0]][2 if many else 1] + (", edited" if m[1] else "")
        parts.append(f"{join_and(runs)} {'are' if many else 'is'} {what}")
    return "How the pictures were made: " + "; ".join(parts) + "."


def long_date(iso):
    """2026-11-24 (or a timestamp that starts with it) as 24 November 2026."""
    iso = str(iso or "")
    d = iso_date(iso[:10])   # what is not a real day is shown as it was written
    return f"{d.day} {MONTHS[d.month - 1]} {d.year}" if d else iso


def md_text(t):
    """Words for a Markdown link's text: brackets would end it early."""
    return t.replace("[", "(").replace("]", ")")


def md_url(u):
    """An address for a Markdown link: a space or a bracket would end it early."""
    return u.replace(" ", "%20").replace("(", "%28").replace(")", "%29")


def md_inline(t):
    """The inline Markdown this tool writes (code, links, bold, italic, strike, a two-space break) as HTML."""
    t = html.escape(t, quote=False)
    t = re.sub(r"`([^`]+)`", r"<code>\1</code>", t)

    def link(m):
        u = m.group(2).replace("&amp;", "&")
        if not re.match(r"(https://|http://localhost|\.{0,2}/|#)", u):
            return m.group(0)
        return f'<a href="{html.escape(u)}">{m.group(1)}</a>'
    t = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", link, t)
    t = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", t)
    t = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", t)
    t = re.sub(r"~~(.+?)~~", r"<s>\1</s>", t)
    return re.sub(r" {2,}\n", "<br>\n", t)


def md_html(md):
    """A listing description (the Markdown `description` writes: headings, paragraphs, quotes, lists, rules) as HTML,
    so the web page and DMM show the same words. A paragraph that is one bold line reads as a heading."""
    out = []
    for block in re.split(r"\n\s*\n", md.strip()):
        lines = block.split("\n")
        h = re.match(r"(#{1,6})\s+(.*)", lines[0])
        if re.fullmatch(r"-{3,}", block.strip()):
            out.append("<hr>")
        elif h and len(lines) == 1:
            n = max(2, min(len(h.group(1)), 6))   # the page's one h1 is the mod's name
            out.append(f"<h{n}>{md_inline(h.group(2))}</h{n}>")
        elif all(l.startswith(">") for l in lines):
            body = "\n".join(re.sub(r"^> ?", "", l) for l in lines)
            out.append("<blockquote><p>" + re.sub(r"(?<!<br>)\n", "<br>\n", md_inline(body)) + "</p></blockquote>")
        elif all(re.match(r"[-*] ", l) for l in lines):
            out.append("<ul>" + "".join(f"<li>{md_inline(l[2:])}</li>" for l in lines) + "</ul>")
        elif all(re.match(r"\d+[.)] ", l) for l in lines):
            out.append("<ol>" + "".join("<li>" + md_inline(re.sub(r"^\d+[.)] ", "", l)) + "</li>" for l in lines) + "</ol>")
        elif re.fullmatch(r"\*\*[^*]+\*\*", block.strip()):
            out.append(f"<h3>{md_inline(block.strip()[2:-2])}</h3>")
        else:
            out.append("<p>" + md_inline(block) + "</p>")
    return "\n".join(out)


def changelog_html(text):
    """A release's plain-text notes: '- ' items as a list, other lines as paragraphs."""
    items, paras = [], []
    for line in (text or "").splitlines():
        line = line.strip()
        if line.startswith("- "):
            items.append(line[2:])
        elif line and items:
            items[-1] += " " + line
        elif line:
            paras.append(line)
    e = html.escape
    return "".join(f"<p>{e(p)}</p>" for p in paras) + ("<ul>" + "".join(f"<li>{e(i)}</li>" for i in items) + "</ul>" if items else "")


def fragment(base, page, key):
    """A file the spec's page block names (the site's own stylesheet or chrome), or nothing."""
    if not page.get(key):
        return ""
    p = resolve(base, page[key])
    if not os.path.isfile(p):
        die(f"page.{key} {p} does not exist")
    return open(p, encoding="utf-8").read().strip()


def ld_script(doc):
    """Structured data as a script element. JSON allows `<`, `>` and `&` only inside strings, where \\u escapes mean
    the same characters, so a name holding `</script>` or `<!--` cannot end or bend the element."""
    s = json.dumps(doc, indent=1, ensure_ascii=False)
    for c, u in (("&", "\\u0026"), ("<", "\\u003c"), (">", "\\u003e"), (" ", "\\u2028"), (" ", "\\u2029")):
        s = s.replace(c, u)
    return f'<script type="application/ld+json">\n{s}\n</script>'


def shell(title, desc, canonical, og_image, root, body, theme, icon_rel, og_size=None, alternate=None, ld=None):
    """One HTML document: the shared head, the theme's header and footer, and `body` between them. `root` is the
    way from this page to the top of the tree ("" or "../"); {root} in a theme fragment becomes it. `alternate` is
    (title, path in the tree) of the JSON the page is a view of; `ld` its schema.org structured data."""
    e = html.escape
    fill = lambda s: s.replace("{root}", root)
    head = [f'<meta property="og:image" content="{e(og_image)}">', '<meta name="twitter:card" content="summary_large_image">'] if og_image else []
    if og_image and og_size:
        head[1:1] = [f'<meta property="og:image:width" content="{og_size[0]}">',
                     f'<meta property="og:image:height" content="{og_size[1]}">']
    if icon_rel:
        head.append(f'<link rel="icon" href="{e(root + icon_rel)}">')
    head.append(f'<link rel="alternate" type="application/atom+xml" title="Releases" href="{root}feed.xml">')
    if alternate:
        head.append(f'<link rel="alternate" type="application/json" title="{e(alternate[0])}" href="{e(root + alternate[1])}">')
    if ld:
        head.append(ld_script(ld))
    if theme["head"]:
        head.append(fill(theme["head"]))
    nl = "\n"
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{e(title)}</title>
<meta name="description" content="{e(desc)}">
<link rel="canonical" href="{e(canonical)}">
<meta property="og:title" content="{e(title)}">
<meta property="og:description" content="{e(desc)}">
<meta property="og:url" content="{e(canonical)}">
<meta property="og:type" content="website">
{nl.join(head)}
<style>{PAGE_CSS}{theme['css']}</style>
</head>
<body>
{fill(theme['header'])}
<main class="wrap">
{body}
</main>
<footer class="foot wrap">
<p>Every download is a zip you can also install by hand; its README says how.</p>
{fill(theme['footer'])}
</footer>
<script>{GALLERY_JS}</script>
</body>
</html>
"""


def badge_html(b):
    """The mod's badge (an early release, say), a pill beside its version on the card and the page."""
    badge = b["entry"].get("badge")
    return f' <span class="pill badge">{html.escape(badge)}</span>' if badge else ""


def made_badge(m, hidden=False):
    """The quiet label on a picture saying how it was made. aria-hidden: the picture's alt text says the same."""
    if not m and not hidden:
        return ""
    kind = f' data-made="{m[0]}"' if m else ""
    return f'<span class="made"{kind} aria-hidden="true"{" hidden" if not m else ""}>{html.escape(made_label(m))}</span>'


def blurb_of(b):
    return b["entry"].get("blurb") or b["spec"]["description"]


def buttons(src, desc_url, b, l, dl_href):
    e = html.escape
    install = dmm_link("install", url=desc_url, source=src["source_id"], listing=l["id"])
    return (f'<a class="btn primary" href="{e(install)}">Install with Deadlock Mod Manager</a>'
            f'<a class="btn" href="{e(dl_href)}" download>Download zip <span class="dim">{b["main"]["size"] / 1e6:.0f} MB</span></a>')


def picker(src, desc_url, b, l, root):
    """The page's own pick-one, over the buttons: it points Install at the zip of the one picked, so DMM installs it
    without asking, and Download at the same zip. Hidden until its script runs: without one, Install opens DMM's own
    picker and every zip is listed under The files. The pick is in the address (#red), on <html data-pick> for a
    theme to dress the page by, and in a `pick` event."""
    e, c = html.escape, b["choice"]
    if not c["of"]:
        return ""
    rows = []
    for p in picks(b):
        to = dict(url=desc_url, source=src["source_id"], listing=l["id"], **({"artifact": p["zip"]["id"]} if p["direct"] else {}))
        rows.append(f'<label><input type="radio" name="{e(c["id"])}" value="{e(p["id"])}"{" checked" if p["id"] == c["default"] else ""} '
                    f'data-install="{e(dmm_link("install", **to))}" data-zip="{e(root + p["zip"]["rel"] if p["zip"]["rel"] else p["zip"]["url"])}" '
                    f'data-size="{p["zip"]["size"] / 1e6:.0f} MB"><span>{e(p["label"])}</span></label>')
    return f'<fieldset class="pick" hidden><legend>{e(c["label"])}</legend>{"".join(rows)}</fieldset>\n'


def add_source_block(page, desc_url, dmm, note=None, root=""):
    """The button that adds the source to DMM, and to Shiv when the page block asks for it, with a line saying what it
    does; or nothing when the block turns it off. `note` replaces the default line where a page has its own reason to
    add the source; `root` is the way to the front page, which holds the address."""
    e = html.escape
    add = page.get("add_source", True)
    if add is False:
        return ""
    words = add if isinstance(add, dict) else {}
    shiv = words.get("shiv", False)
    label = words.get("label") or ("Add to DMM" if shiv else "Add to Deadlock Mod Manager")
    note = note or words.get("note") or ("One click adds every mod here to the mod manager's store. It flags each update."
                                         if not shiv else "Adds every mod here to your mod manager, and it flags each update.")
    # A plain link to DMM's own URL scheme: one click, no script. The plus is drawn here, not DMM's artwork.
    button = (f'<a class="btn primary add-btn" href="{e(dmm_link("add", url=desc_url))}"><svg class="add-glyph" viewBox="0 0 20 20" '
              'width="20" height="20" aria-hidden="true" focusable="false"><path d="M10 4v12M4 10h12" fill="none" '
              f'stroke="currentColor" stroke-width="2.25" stroke-linecap="round"/></svg><span>{e(label)}</span></a>')
    if not shiv:
        return f"""
  <div class="add-source">
    {button}
    <p class="add-note">{md_inline(note)}</p>
    <p class="add-get"><a href="{e(dmm)}">Get the mod manager</a></p>
  </div>"""
    return f"""
  <div class="add-source">
    <div class="add-split" role="group" aria-label="Add these mods to a mod manager">{button}<a class="btn primary add-btn" href="{root}#source" data-copy="{e(desc_url)}" aria-label="Shiv: copy the address to add"><span>Shiv</span></a></div>
    <div class="add-say"><p class="add-note">{md_inline(note)}</p><p class="add-note" role="status"></p></div>
    <p class="add-get">Get <a href="{e(dmm)}">Deadlock Mod Manager</a> or <a href="{SHIV_URL}">Shiv</a></p>
    <script>{SHIV_JS}</script>
  </div>"""


def landing(src, base_url, desc_url, entries, icon_rel, theme, upcoming):
    """The front page: every mod as a card that leads to its own page, what is coming, and how to add the source."""
    e = html.escape
    page = src.get("page") or {}
    dmm = src.get("dmm_url") or DMM_URL
    title = page.get("title") or src["name"]
    intro = page.get("intro") or ("Install these with Deadlock Mod Manager: add this source once and its mods show up in "
                                  "the Mods Store, with updates when a new version is out.")
    cards = []
    for b, l, dl_url, image_rels, hero_name, history in entries:
        spec = b["spec"]
        img = (img_html(image_rels[0]) + made_badge(b["made"][0])) if image_rels else ""
        cards.append(f"""
<article class="card" id="{e(l['id'])}">
  <a class="card-shot" href="{e(l['id'])}/" tabindex="-1" aria-hidden="true">{img}</a>
  <div class="card-body">
    <p class="card-line"><a class="card-title" href="{e(l['id'])}/">{e(spec['name'])}</a>
      <span class="meta">{e(hero_name)} &middot; {e(long_date(spec['date']))}</span> <span class="pill">{e(spec['release'])}</span>{badge_html(b)}</p>
    <p class="card-text">{md_inline(blurb_of(b))}</p>
    <p class="actions">{buttons(src, desc_url, b, l, dl_url)}<a class="more" href="{e(l['id'])}/">Details</a></p>
  </div>
</article>""")
    soon = []
    for u in upcoming:
        img = (img_html(u["image_rel"]) + made_badge(u["made"])) if u.get("image_rel") else ""
        bits = " &middot; ".join(e(x) for x in (u.get("hero"), u.get("when")) if x)
        href = f"{u['id']}/" if u.get("page_rel") else None
        shot = (f'<a class="card-shot" href="{e(href)}" tabindex="-1" aria-hidden="true">{img}</a>' if href
                else f'<div class="card-shot">{img}</div>')
        name = (f'<a class="card-title" href="{e(href)}">{e(u["title"])}</a>' if href
                else f'<span class="card-title">{e(u["title"])}</span>')
        more = f'\n    <p class="actions"><a class="more" href="{e(href)}">Details</a></p>' if href else ""
        anchor = f' id="{e(u["id"])}"' if u.get("id") else ""
        soon.append(f"""
<article class="card soon"{anchor}>
  {shot}
  <div class="card-body">
    <p class="card-line">{name} <span class="meta">{bits}</span></p>
    <p class="card-text">{md_inline(u.get('note', ''))}</p>{more}
  </div>
</article>""")
    soon_sec = ('<section class="sec" aria-labelledby="coming"><div class="sec-head"><h2 class="sec-title" id="coming">Coming</h2></div>'
                + "".join(soon) + "</section>") if soon else ""
    add = page.get("add_source", True)
    add_cta = add_source_block(page, desc_url, dmm)
    # The theme's own block under the button, on this page only; at the top of the tree, {root} is "".
    front = "\n" + theme["front"].replace("{root}", "") if theme["front"] else ""
    get = f'<a href="{e(dmm)}">get the mod manager</a>'
    paste = "paste this address into <strong>Settings &gt; Mods &gt; Mod sources</strong>."
    by_hand = (f"If the button does nothing, {get} or update it to 2.4.0 or newer, then {paste}" if add is not False
               else f"In Deadlock Mod Manager 2.4.0 or newer ({get}), {paste} Everything here then shows up in its "
                    f"store.")
    if isinstance(add, dict) and add.get("shiv"):
        by_hand += f' In <a href="{SHIV_URL}">Shiv</a>, copy it and press <strong>Ctrl+V</strong>.'
    body = f"""<header class="top">
  <h1 class="page-title">{e(title)}</h1>
  <p class="lede">{md_inline(intro)}</p>{add_cta}{front}
</header>
<section class="sec" aria-labelledby="released">
  <div class="sec-head"><h2 class="sec-title" id="released">Released</h2></div>{''.join(cards)}
</section>
{soon_sec}
<section class="sec" aria-labelledby="install" id="source">
  <div class="sec-head"><h2 class="sec-title" id="install">Add it by hand</h2></div>
  <p class="small">{by_hand} Or download a zip: its README has the steps.</p>
  <code class="url">{e(desc_url)}</code>
</section>"""
    og = base_url + still_src(entries[0][3][0]) if entries and entries[0][3] else None
    og_size = entries[0][0]["image_sizes"].get(entries[0][3][0]) if og else None
    ld = {"@context": "https://schema.org", "@type": "CollectionPage", "@id": base_url, "url": base_url, "name": title,
          "description": plain_text(intro), "inLanguage": "en",
          "mainEntity": {"@type": "ItemList", "numberOfItems": len(entries), "itemListElement": [
              {"@type": "ListItem", "position": i + 1, "url": f"{base_url}{en[1]['id']}/", "name": en[0]["spec"]["name"]}
              for i, en in enumerate(entries)]}}
    return shell(title, plain_text(intro), base_url, og, "", body, theme, icon_rel, og_size,
                 ("Deadlock Mod Manager catalog", "catalog.json"), ld)


def gallery_html(name, srcs, made, shows=()):
    """A page's pictures: the first big with its badge, the rest as thumbnails the gallery script swaps in. `shows`
    says which alternative each is of, for the picker to turn to."""
    if not srcs:
        return ""
    e = html.escape
    alt = lambda i: name + (f", picture {i + 1}" if len(srcs) > 1 else "") + (f", {made_words(made[i])}" if made[i] else "")
    tip = lambda i: (f' data-made="{made[i][0]}" data-made-label="{e(made_label(made[i]))}" title="{e(made_label(made[i]))}"'
                     if made[i] else "")
    # A moving picture's thumbnail is its still: the row stays calm and light, and the stage plays the one picked.
    still = lambda r: f' data-still="{e(still_src(r))}"' if still_src(r) != r else ""
    of = lambda i: f' data-of="{e(shows[i])}"' if i < len(shows) and shows[i] else ""
    thumbs = "".join(f'<a href="{e(r)}" aria-current="{"true" if i == 0 else "false"}"{tip(i)}{still(r)}{of(i)}>'
                     f'<img src="{e(still_src(r))}" alt="{e(alt(i))}" loading="lazy"></a>' for i, r in enumerate(srcs))
    main = f'<img src="{e(srcs[0])}" alt="{e(alt(0))}">'
    if any(still_src(r) != r for r in srcs):
        # The stand-in for less motion is there whenever any picture moves, so the script can swap it with the shot.
        main = (f'<picture><source srcset="{e(still_src(srcs[0]))}" media="(prefers-reduced-motion: reduce)">'
                f'{main}</picture>')
    return (f'<figure class="gallery"><div class="stage"><a class="shot" href="{e(srcs[0])}">'
            f'{main}</a>{made_badge(made[0], hidden=any(made))}</div>'
            + (f'<div class="thumbs">{thumbs}</div>' if len(srcs) > 1 else "") + "</figure>")


def links_html(links):
    return "".join(f'<a class="more" href="{html.escape(x["url"])}">{html.escape(x["label"])}</a>' for x in links)


def tagline_html(tagline):
    return f'<p class="tagline">{md_inline(tagline)}</p>' if tagline else ""


def author_html(src, name):
    """The author's name, linked to their own site when the spec's authors block names one."""
    e = html.escape
    url = (src.get("authors") or {}).get(name)
    return f'<a href="{e(url)}" rel="author">{e(name)}</a>' if url else e(name)


def mod_page(src, base_url, desc_url, entry, icon_rel, theme):
    """A mod's own page: its pictures, the install buttons, the description DMM shows, every release, the checksum."""
    e = html.escape
    b, l, dl_url, image_rels, hero_name, history = entry
    spec, root = b["spec"], "../"
    up = lambda rel: rel if re.match(r"https?://", rel) else root + rel
    title = (src.get("page") or {}).get("title") or src["name"]
    gallery = gallery_html(spec["name"], [up(r) for r in image_rels], b["made"], b["shows"])
    links = links_html(b["entry"].get("links", []))
    tagline = tagline_html(b["entry"].get("tagline"))
    author = author_html(src, spec["author"])
    build = f" &middot; Deadlock build {e(str(spec['game_build']))}" if spec.get("game_build") else ""
    if b.get("proven"):
        build = f" &middot; proven on Deadlock build {e(str(b['proven'][-1]))}"
    rels = []
    for r in history:
        got = []
        for a in r["artifacts"]:
            href = urllib.parse.urljoin(base_url + f"mods/{l['id']}/releases.json", a["download"]["url"])
            if href.startswith(base_url):
                href = root + href[len(base_url):]
            got.append(f'<a class="meta" href="{e(href)}" download>{e(a["filename"])}</a>')
        rels.append(f'<li><p class="rel-head"><strong>{e(r["version"])}</strong> <span class="meta">{e(long_date(r.get("publishedAt")))}</span> '
                    f'{" ".join(got)}</p>{changelog_html(r.get("changelog"))}</li>')
    the_file = "The files" if len(b["zips"]) > 1 else "The file"
    facts = "\n  ".join(f"""<dt>Download</dt><dd>{f'<a href="{e(up(x["rel"] or x["url"]))}" download>{e(x["name"])}</a>' if len(b["zips"]) > 1 else e(x["name"])}, {x['size'] / 1e6:.1f} MB</dd>
  <dt>SHA-256</dt><dd><code>{e(x['sha256'])}</code></dd>""" for x in b["zips"])
    pick = picker(src, desc_url, b, l, root)
    body = f"""<nav class="crumb" aria-label="Breadcrumb"><a href="{root}">&larr; {e(title)}</a></nav>
<header class="top">
  <h1 class="page-title">{e(spec['name'])}</h1>
  {tagline}
  <p class="meta">{e(hero_name)} &middot; by {author} &middot; version {e(spec['release'])}{badge_html(b)} &middot; {e(long_date(spec['date']))}{build}</p>
</header>
{pick}<p class="actions">{buttons(src, desc_url, b, l, up(dl_url))}{links}</p>
<p class="small">One click needs a Deadlock Mod Manager with mod sources (<strong>Settings &gt; Mods &gt; Mod sources</strong>).
Without it, download the zip: its README has the steps, by hand or by import.</p>
{gallery}
<div class="prose">
{md_html(without_tagline(b["prose"], b["entry"].get("tagline")))}
</div>
<section class="sec" aria-labelledby="releases">
  <div class="sec-head"><h2 class="sec-title" id="releases">Releases</h2></div>
  <ol class="releases" reversed>{''.join(rels)}</ol>
</section>
<section class="sec" aria-labelledby="file">
  <div class="sec-head"><h2 class="sec-title" id="file">{the_file}</h2></div>
  <dl class="facts">{facts}</dl>
</section>{f"<script>{PICK_JS}</script>" if pick else ""}"""
    og = base_url + still_src(image_rels[0]) if image_rels else None
    ld = mod_ld(src, base_url, desc_url, entry)
    return shell(f"{spec['name']} | {title}", plain_text(blurb_of(b)), f"{base_url}{l['id']}/", og, root, body, theme,
                 icon_rel, b["image_sizes"].get(image_rels[0]) if image_rels else None,
                 ("Deadlock Mod Manager listing", f"mods/{l['id']}.json"), ld)


def teaser_page(src, base_url, desc_url, u, icon_rel, theme):
    """The page of a mod that is not out yet, at the address its own page takes over when it is: its picture, its
    copy, and the button that adds the source, so it lands in the mod manager the day it is out."""
    e = html.escape
    root, uid = "../", u["id"]
    page = src.get("page") or {}
    title = page.get("title") or src["name"]
    url = f"{base_url}{uid}/"
    meta = ([e(u["hero"])] if u.get("hero") else []) + (["by " + author_html(src, u["author"])] if u.get("author") else []) \
        + ([e(u["when"])] if u.get("when") else [])
    figure = gallery_html(u["title"], [root + u["image_rel"]], [u["made"]]) if u.get("image_rel") else ""
    links = links_html(u["links"])
    tagline = tagline_html(u.get("tagline"))
    note = ("Adds every mod here. This one is listed already, and installs the day it is out." if u.get("in_manager")
            else "Adds every mod here, and this one shows up the day it is out.")
    if isinstance(page.get("add_source"), dict) and page["add_source"].get("shiv"):
        note = "Adds every mod here. This one installs the day it is out."  # Shiv lists nothing that can't be installed
    add = add_source_block(page, desc_url, src.get("dmm_url") or DMM_URL, note, root)
    body = f"""<nav class="crumb" aria-label="Breadcrumb"><a href="{root}">&larr; {e(title)}</a></nav>
<header class="top">
  <h1 class="page-title">{e(u['title'])}</h1>
  {tagline}
  <p class="meta">{' &middot; '.join(meta)}{'' if u.get('when') else ' <span class="pill">coming</span>'}</p>{add}
</header>
{f'<p class="actions">{links}</p>' if links else ''}
{figure}
<div class="prose">
{md_html(without_tagline(u['copy'], u.get('tagline')))}
</div>"""
    blurb = plain_text(u.get("note") or u["copy"])
    images = [(u["image_rel"], u["image_size"], u["made"])] if u.get("image_rel") else []
    ld = page_ld(src, base_url, url, u["title"], blurb, u.get("author"), u.get("tags"), images, u["links"],
                 creativeWorkStatus="Upcoming")
    return shell(f"{u['title']} | {title}", blurb, url, base_url + still_src(u["image_rel"]) if u.get("image_rel") else None, root,
                 body, theme, icon_rel, u.get("image_size"),
                 ("Deadlock Mod Manager listing", f"mods/{uid}.json") if u.get("in_manager") else None, ld)


# Deadlock's own page, the game every listing is for (gameId "deadlock" in the descriptor).
DEADLOCK = {"@type": "VideoGame", "name": "Deadlock", "url": "https://store.steampowered.com/app/1422450/Deadlock/"}


def page_ld(src, base_url, url, name, description, author, tags, images, links, same=(), **props):
    """What a mod's page and a coming mod's page say alike, as schema.org structured data: the mod as a
    SoftwareApplication with its author, keywords, pictures (each [rel, size or None, made]: how it was made is its
    caption and IPTC digitalSourceType), the mod elsewhere (sameAs) and its videos (subjectOf), then `props`; and the
    page's breadcrumb."""
    author_url = (src.get("authors") or {}).get(author)
    app = {"@type": "SoftwareApplication", "@id": url + "#mod", "url": url, "name": name, "description": description}
    if author:
        app["author"] = dict({"@type": "Person", "name": author}, **({"url": author_url} if author_url else {}))
    app.update(props)
    app.update({"applicationCategory": "GameApplication", "softwareRequirements": DEADLOCK, "inLanguage": "en"})
    if tags:
        app["keywords"] = ", ".join(tags)
    if images:
        app["image"] = [dict({"@type": "ImageObject", "contentUrl": base_url + rel},
                             **({"width": size[0], "height": size[1]} if size else {}),
                             **({"caption": made_label(m), "digitalSourceType": made_source_type(m)} if m else {}))
                        for rel, size, m in images]
    same = [x["url"] for x in links if x.get("kind") == "same"] + [x for x in same if x]
    if same:
        app["sameAs"] = list(dict.fromkeys(same))
    videos = [{"@type": "VideoObject", "name": x["label"], "url": x["url"]} for x in links if x.get("kind") == "video"]
    if videos:
        app["subjectOf"] = videos
    crumbs = {"@type": "BreadcrumbList", "itemListElement": [
        {"@type": "ListItem", "position": 1, "name": (src.get("page") or {}).get("title") or src["name"], "item": base_url},
        {"@type": "ListItem", "position": 2, "name": name, "item": url}]}
    return {"@context": "https://schema.org", "@graph": [app, crumbs]}


def mod_ld(src, base_url, desc_url, entry):
    """A mod page's schema.org structured data, from what the listing already says.

    The mod is a SoftwareApplication: the type search engines read for something downloaded and installed, with
    the properties a release has (downloadUrl, fileSize, softwareVersion, releaseNotes, installUrl). The game is
    its softwareRequirements, a VideoGame (itself a SoftwareApplication). The zip is a MediaObject under encoding,
    the one type with a sha256 property. The same mod on another site is sameAs; a video of it is a VideoObject it
    is the subjectOf. Builds it was proven on are said on the page and not here: no schema.org property means
    "tested on", and softwareRequirements would claim the mod needs that build. The BreadcrumbList is the page's
    own breadcrumb."""
    b, l, _, image_rels, _, history = entry
    spec = b["spec"]
    links = b["entry"].get("links", [])
    # the bundle's own link, which the description says the mod is "also on"
    also = spec["link"] if spec.get("link") and not spec["link"].startswith(base_url) else None
    ld = page_ld(src, base_url, f"{base_url}{l['id']}/", spec["name"], plain_text(blurb_of(b)), spec["author"],
                 spec.get("tags"), [(r, b["image_sizes"].get(r), m) for r, m in zip(image_rels, b["made"])], links,
                 same=[also], softwareVersion=spec["release"],
                 datePublished=min(r.get("publishedAt") or published_of(spec) for r in history)[:10],
                 dateModified=spec["date"], isAccessibleForFree=True)
    app = ld["@graph"][0]
    app["downloadUrl"] = b["main"]["url"]
    app["fileSize"] = f"{b['main']['size'] / 1e6:.1f} MB"
    files = [{"@type": "MediaObject", "name": x["name"], "contentUrl": x["url"], "encodingFormat": "application/zip",
              "contentSize": f"{x['size'] / 1e6:.1f} MB", "sha256": x["sha256"]} for x in b["zips"]]
    app["encoding"] = files if len(files) > 1 else files[0]
    app["installUrl"] = dmm_link("install", url=desc_url, source=src["source_id"], listing=l["id"])
    if l["release"].get("changelog"):
        app["releaseNotes"] = l["release"]["changelog"]
    return ld


def published_of(spec):
    return f"{spec['date']}T12:00:00Z"


def sitemap(base_url, entries, upcoming=()):
    """The landing page and every mod's page, each last modified on its newest release (the landing page on the
    newest of all), and the page of each mod that is coming (on its date, when it has one), as the sitemaps.org
    protocol has it. It lists only pages under base_url, which a sitemap there may hold."""
    x = lambda t: html.escape(t, quote=False)
    pages = [(f"{base_url}{l['id']}/", b["spec"]["date"]) for b, l, *_ in entries]
    pages += [(f"{base_url}{u['id']}/", u.get("date")) for u in upcoming if u.get("page_rel")]
    rows = [(base_url, max((d for _, d in pages if d), default=None))] + pages
    out = ['<?xml version="1.0" encoding="UTF-8"?>', '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">']
    for loc, when in rows:
        out.append(f"<url><loc>{x(loc)}</loc>" + (f"<lastmod>{when}</lastmod>" if when else "") + "</url>")
    return "\n".join(out + ["</urlset>"]) + "\n"


def atom(src, base_url, entries):
    """Every release of every mod, newest first, as an Atom feed: updates for a reader that is not a mod manager."""
    x = lambda t: html.escape(t or "", quote=True)
    items = sorted(((r.get("publishedAt") or "", l, r) for _, l, _, _, _, history in entries for r in history),
                   key=lambda t: (t[0], t[1]["id"], t[2]["id"]), reverse=True)
    title = (src.get("page") or {}).get("title") or src["name"]
    out = ['<?xml version="1.0" encoding="utf-8"?>', '<feed xmlns="http://www.w3.org/2005/Atom">',
           f"<title>{x(title)}</title>", f'<link href="{x(base_url)}"/>', f'<link rel="self" href="{x(base_url)}feed.xml"/>',
           f"<id>{x(base_url)}</id>", f"<updated>{x(items[0][0] if items else '1970-01-01T00:00:00Z')}</updated>"]
    for when, l, r in items:
        out += ["<entry>", f"<title>{x(l['title'])} {x(r['version'])}</title>", f'<link href="{x(base_url + l["id"])}/"/>',
                f"<id>{x(base_url + l['id'])}/#{x(r['id'])}</id>", f"<updated>{x(when)}</updated>",
                f"<author><name>{x(l['author'])}</name></author>", f'<content type="text">{x(r.get("changelog"))}</content>', "</entry>"]
    return "\n".join(out + ["</feed>"]) + "\n"


if __name__ == "__main__":
    main()
