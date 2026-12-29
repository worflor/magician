"""The mod-source writer's guards, offline: a spec is checked before anything is written, the tree is the same bytes
for the same inputs, the content revision moves exactly when what gets installed moves, files it did not write are
never touched, and downloads on another host are declared with the hosts they redirect to. Builds its own bundle zips
the way bundle.py lays them out; needs no game and no magician binary. With DMM_SOURCE_CHECK pointing at DMM's
examples/mod-source/check.mjs (and node on the PATH) it also runs DMM's own checker on the tree.

    python -I tools/test_source.py
"""
import contextlib, hashlib, io, json, os, re, shutil, subprocess, sys, tempfile, unittest, urllib.parse, zipfile
from unittest import mock

TOOLS = os.path.dirname(os.path.abspath(__file__))
CHECK = os.environ.get("DMM_SOURCE_CHECK")
sys.path.insert(0, TOOLS)
import source  # noqa: E402  (its pure helpers; the tool itself runs as a process)
try:
    from PIL import Image
except ImportError:
    Image = None


def png(color):
    buf = io.BytesIO()
    Image.new("RGB", (64, 40), color).save(buf, "PNG")
    return buf.getvalue()


def webp_loop(colors=("red", "blue", "green"), size=(64, 40)):
    buf = io.BytesIO()
    frames = [Image.new("RGB", size, c) for c in colors]
    frames[0].save(buf, "WEBP", save_all=True, append_images=frames[1:], duration=[400] + [80] * (len(frames) - 1),
                   loop=0, quality=80)
    return buf.getvalue()


class Help(unittest.TestCase):
    def test_help_anywhere_is_help_for_every_tool_behind_magician(self):
        """`--help` after other arguments was taken as a file name, a pass folder or nothing: help, and nothing done."""
        top = os.path.dirname(TOOLS)
        cases = [("tools/bundle.py", ["x.json", "more"]), ("tools/source.py", ["x.json", "more"]),
                 ("tools/publish.py", ["nexus", "x.json"]), ("ingame/reprove.py", ["accept"]),
                 ("ingame/mod_session.py", ["run", "x"]), ("cinema/look.py", ["check"])]
        with tempfile.TemporaryDirectory() as empty:
            for script, before in cases:
                for flag in ("--help", "-h"):
                    r = subprocess.run([sys.executable, "-I", os.path.join(top, script), *before, flag], cwd=empty,
                                       capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60,
                                       env=dict(os.environ, PYTHONUTF8="1"))
                    self.assertEqual(r.returncode, 0, f"{script} {before} {flag}: {r.stdout}{r.stderr}")
                    self.assertGreater(len(r.stdout), 100, f"{script} {flag}")
            self.assertEqual(os.listdir(empty), [])


class Source(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp(prefix="magician-source-")
        self.out = os.path.join(self.d, "site")
        self.skin, self.voice = b"skin pak bytes", b"voice pak bytes"

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def bundle(self, release="1.0.0", readme_extra="", plain=False, extra_members=None, **over):
        """A bundle.json and the zip bundle.py --zip would write for it: a skin and an optional voice pak. plain: the
        zip as bundle.py writes it now (the paks at the top, nothing that says what it holds); else as it wrote it
        before, with mod-interchange.json and the paks under files/."""
        spec = {"name": "Test Skin", "slug": "test-skin", "author": "me", "hero": "Lash", "hero_id": "lash",
                "content_type": "skins", "tags": ["lash", "skin"], "nsfw": False, "release": release,
                "date": "2026-11-22", "game_build": 6864, "description": "A test skin.", "version": "b1",
                "zip": f"TestSkin_{release}", "scenes": [{"src": "scene", "hero": "lash"}],
                "mods": [{"slug": "skin", "name": "Test Skin", "description": "The skin.", "order": 0,
                          "files": [{"name": "pak10_dir.vpk", "src": "x"}]},
                         {"slug": "voice", "name": "Test Skin, voice", "description": "Optional. A voice.", "order": 1,
                          "optional": True, "files": [{"name": "pak11_dir.vpk", "src": "x"}]}]}
        if Image:
            spec["previews"] = [{"src": "x", "out": "cover.jpg"}, {"src": "x", "out": "back.png"}]
        if plain:
            spec.pop("scenes")
        spec.update(over)
        top = spec["zip"]
        paks = ({"pak10_dir.vpk": self.skin, "pak11_dir.vpk": self.voice} if plain
                else {"files/0000-skin/pak10_dir.vpk": self.skin, "files/0001-voice/pak11_dir.vpk": self.voice})
        inter = {"mods": [{"name": m["name"], "order": m["order"],
                           "files": [{"path": p, "sha256": hashlib.sha256(b).hexdigest(), "size": len(b)}
                                     for p, b in paks.items() if p.startswith(f"files/{i:04d}-")],
                           "extensions": {"magician": {"release": release}}}
                          for i, m in enumerate(spec["mods"])]}
        members = dict(paks)
        if not plain:
            members["mod-interchange.json"] = json.dumps(inter).encode()
        members.update(extra_members or {})
        members["README.md"] = (f"# {spec['name']}\n\nIntro line one\nwrapped here.\n\nPreviews are in `previews/`.\n\n"
                                f"## Quick start\n\nCopy it.\n\n## The voice box\n\nOff by default.{readme_extra}\n").encode()
        members["CHANGELOG.md"] = (f"# Changelog\n\n## {release} (2026-11-22)\n\n- **New** `thing`\n  wrapped.\n\n"
                                   "## 0.9.0\n\n- Old.\n").encode()
        if Image:
            for i, p in enumerate(spec.get("previews", [])):
                members[f"previews/{p['out']}"] = png((200 - 30 * i, 40, 40 + 30 * i))
        os.makedirs(os.path.join(self.d, "package"), exist_ok=True)
        zpath = os.path.join(self.d, top + ".zip")
        with zipfile.ZipFile(zpath, "w") as z:
            for rel in sorted(members):
                z.writestr(zipfile.ZipInfo(f"{top}/{rel}", date_time=(2026, 11, 22, 12, 0, 0)), members[rel])
        with open(os.path.join(self.d, "package", "bundle.json"), "w", encoding="utf-8") as f:
            json.dump(spec, f)
        return zpath

    def source(self, zpath, **over):
        s = {"source_id": "test-source", "name": "Test source", "base_url": "https://example.github.io/skins/",
             "out": self.out, "mods": [{"bundle": "package/bundle.json", "zip": zpath}]}
        s.update(over)
        p = os.path.join(self.d, "source.json")
        with open(p, "w", encoding="utf-8") as f:
            json.dump(s, f)
        return p

    def run_source(self, spec, *extra):
        return subprocess.run([sys.executable, "-I", os.path.join(TOOLS, "source.py"), spec] + list(extra),
                              capture_output=True, text=True)

    def ok(self, spec, *extra):
        r = self.run_source(spec, *extra)
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        return r

    def doc(self, *rel):
        with open(os.path.join(self.out, *rel), encoding="utf-8") as f:
            return json.load(f)

    def text(self, *rel):
        with open(os.path.join(self.out, *rel), encoding="utf-8") as f:
            return f.read()

    def snapshot(self):
        got = {}
        for dp, _, fs in os.walk(self.out):
            for f in fs:
                with open(os.path.join(dp, f), "rb") as h:
                    got[os.path.relpath(os.path.join(dp, f), self.out)] = h.read()
        return got

    def test_a_plain_zip_says_nothing_of_itself_and_the_spec_names_its_paks(self):
        # the release zip as it is now: the store, DMM and Divine Skins take the same one, so no JSON rides in it
        z = self.bundle(plain=True)
        self.ok(self.source(z))
        listing = self.doc("mods", "test-skin.json")
        inst = listing["release"]["installation"]
        self.assertEqual([c["files"][0]["path"] for c in inst["components"]],
                         ["TestSkin_1.0.0/pak10_dir.vpk", "TestSkin_1.0.0/pak11_dir.vpk"])
        self.assertEqual(inst["requiredComponents"], ["skin"])
        self.assertNotIn("hero-page scene", listing["description"], "a release without scenes says nothing of one")
        # the store's own spec names each pak by path, with the sha256 it recorded
        with open(os.path.join(self.d, "package", "bundle.json"), encoding="utf-8") as f:
            spec = json.load(f)
        for m, b in zip(spec["mods"], (self.skin, self.voice)):
            m.pop("files")
            m.update(pak=f"pak1{m['order']}_dir.vpk", sha256=hashlib.sha256(b).hexdigest(), size=len(b))
        with open(os.path.join(self.d, "package", "bundle.json"), "w", encoding="utf-8") as f:
            json.dump(spec, f)
        self.ok(self.source(z))
        spec["mods"][1]["sha256"] = "0" * 64
        with open(os.path.join(self.d, "package", "bundle.json"), "w", encoding="utf-8") as f:
            json.dump(spec, f)
        r = self.run_source(self.source(z))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("does not match the sha256", r.stderr)

    def test_a_date_is_a_real_day(self):
        self.assertEqual(source.iso_date("2026-11-22").day, 22)
        for bad in ("2026-02-30", "2026-13-01", "20261122", "2026-W47-7", "\u0662\u0660\u0662\u0666-11-22", None):
            self.assertIsNone(source.iso_date(bad), repr(bad))
        self.assertEqual([source.long_date(d) for d in ("2026-12-28T05:00:00Z", 20261228, None)], ["28 December 2026", "20261228", ""])
        self.assertIn("is not YYYY-MM-DD", self.run_source(self.source(self.bundle(date="2026-02-30"))).stderr)

    def test_a_long_date_is_written_only_for_a_real_day(self):
        self.assertEqual(source.long_date("2026-11-04T10:00:00Z"), "4 November 2026")
        for bad in ("2026-00-15", "2026-13-15", "2026-02-30", "soon", ""):
            self.assertEqual(source.long_date(bad), bad)

    def test_a_plain_zip_with_anything_divine_or_dmm_would_refuse_is_refused(self):
        for rel in ("mod.config.json", "SHA256SUMS.txt", "install-scene.cmd", "tools/magician.exe", "previews/x.zip"):
            z = self.bundle(plain=True, extra_members={rel: b"x"})
            r = self.run_source(self.source(z))
            self.assertNotEqual(r.returncode, 0, rel)
            self.assertIn("paks, README, CHANGELOG and previews only", r.stderr, rel)

    def test_a_bundle_becomes_a_listing_with_its_zip_and_a_component_plan(self):
        z = self.bundle()
        self.ok(self.source(z))
        d = self.doc("dmm-source.json")
        self.assertEqual((d["format"], d["protocolVersion"], d["gameId"]), ("dmm-source", "1.0", "deadlock"))
        self.assertEqual(d["networkOrigins"]["downloads"], ["https://example.github.io"])
        self.assertFalse(os.path.exists(os.path.join(self.out, ".well-known")), "not at the origin's root")
        self.assertTrue(os.path.isfile(os.path.join(self.out, ".nojekyll")))
        listing = self.doc("mods", "test-skin.json")
        self.assertIs(listing["isNsfw"], False)
        self.assertEqual((listing["hero"], listing["contentType"]), ("lash", "skins"))
        rel = listing["release"]
        art = rel["artifacts"][0]
        with open(z, "rb") as f:
            data = f.read()
        self.assertEqual((art["size"], art["hashes"]["sha256"]), (len(data), hashlib.sha256(data).hexdigest()))
        self.assertEqual(art["download"]["url"], "../files/TestSkin_1.0.0.zip")
        with open(os.path.join(self.out, "files", "TestSkin_1.0.0.zip"), "rb") as f:
            self.assertEqual(f.read(), data)
        inst = rel["installation"]
        self.assertEqual(inst["mode"], "components")
        self.assertEqual(inst["requiredComponents"], ["skin"])
        self.assertEqual(inst["components"][1]["files"][0]["path"], "TestSkin_1.0.0/files/0001-voice/pak11_dir.vpk")
        self.assertEqual(inst["choiceGroups"], [{"id": "optional-voice", "label": "Test Skin, voice", "minSelections": 0,
                                                 "maxSelections": 1, "componentIds": ["voice"], "defaultComponentIds": []}])
        self.assertEqual(rel["changelog"], "- New thing wrapped.", "DMM shows the version and date above it")
        self.assertIn("The full hero-page scene", listing["description"], "the scene can't come through DMM; say how")
        self.assertIn("Windows PowerShell", listing["description"])
        self.assertNotIn("install-scene", listing["description"], "no script file to point at")
        self.assertIn("Intro line one wrapped here.", listing["description"])
        self.assertNotIn("previews/", listing["description"])
        self.assertNotIn("The voice box", listing["description"], "README sections are copied only when the spec names them")
        self.assertEqual(self.doc("mods", "test-skin", "releases.json")["items"][0]["id"], rel["id"])
        page = self.text("index.html")
        self.assertIn("deadlock-mod-manager://sources/install?url=https%3A%2F%2Fexample.github.io%2Fskins%2Fdmm-source.json"
                      "&amp;source=test-source&amp;listing=test-skin", page)
        if Image:
            self.assertEqual(listing["images"], ["../media/test-skin/cover.jpg", "../media/test-skin/back.jpg"])
            with open(os.path.join(self.out, "media", "test-skin", "back.jpg"), "rb") as f:
                self.assertEqual(f.read(3), b"\xff\xd8\xff", "a PNG preview is served as JPEG")
        if CHECK and shutil.which("node"):
            r = subprocess.run(["node", CHECK, self.out], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)

    def test_the_build_and_the_release_are_put_into_the_bundles_texts(self):
        self.ok(self.source(self.bundle(description="A test skin for build {game_build}, {release}.")))
        self.assertIn("A test skin for build 6864, 1.0.0.", self.text("index.html"))
        r = self.run_source(self.source(self.bundle(description="For build {game_build}.", game_build=None)))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("{game_build} is used in its texts, and the spec has no game_build", r.stderr)

    def test_the_same_inputs_give_the_same_tree(self):
        spec = self.source(self.bundle())
        self.ok(spec)
        first = self.snapshot()
        self.ok(spec)
        self.assertEqual(self.snapshot(), first)

    def test_the_revision_moves_with_the_bytes_and_only_with_them(self):
        spec = self.source(self.bundle())
        self.ok(spec)
        r1 = self.doc("mods", "test-skin.json")["release"]
        self.bundle(readme_extra=" And a new sentence.")    # words change, paks don't, but the zip's bytes do
        self.ok(spec)
        r2 = self.doc("mods", "test-skin.json")["release"]
        self.assertNotEqual(r1["contentRevision"], r2["contentRevision"], "the zip is the artifact: new zip, new revision")
        self.ok(spec)
        self.assertEqual(self.doc("mods", "test-skin.json")["release"], r2)
        # a description in the source spec alone is not a new release
        z = os.path.join(self.d, "TestSkin_1.0.0.zip")
        spec = self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "sections": []}])
        self.ok(spec)
        r3 = self.doc("mods", "test-skin.json")
        self.assertEqual(r3["release"]["contentRevision"], r2["contentRevision"])
        self.assertNotIn("Off by default", r3["description"])

    def test_a_new_release_keeps_the_old_one_in_the_history_and_its_zip_until_prune(self):
        spec = self.source(self.bundle())
        self.ok(spec)
        old_id = self.doc("mods", "test-skin.json")["release"]["id"]
        hist = os.path.join(self.out, "mods", "test-skin", "releases.json")
        with open(hist, encoding="utf-8") as f:
            doc = json.load(f)
        doc["items"][0]["changelog"] = "1.0.0 (2026-11-22)" + chr(10) * 2 + doc["items"][0]["changelog"]
        with open(hist, "w", encoding="utf-8") as f:
            json.dump(doc, f)   # as a history published before notes lost their heading
        self.skin = b"new skin pak bytes"
        z2 = self.bundle(release="1.1.0")
        spec = self.source(z2)
        r = self.ok(spec)
        self.assertIn("kept files/TestSkin_1.0.0.zip", r.stdout)
        items = self.doc("mods", "test-skin", "releases.json")["items"]
        self.assertEqual([i["version"] for i in items], ["1.1.0", "1.0.0"])
        self.assertEqual(items[1]["id"], old_id)
        self.assertEqual(items[1]["changelog"], "- New thing wrapped.")
        self.ok(spec, "--prune")
        self.assertFalse(os.path.exists(os.path.join(self.out, "files", "TestSkin_1.0.0.zip")))
        self.assertTrue(os.path.exists(os.path.join(self.out, "files", "TestSkin_1.1.0.zip")))
        self.assertEqual(len(self.doc("mods", "test-skin", "releases.json")["items"]), 2, "history outlives the zip")

    def test_github_release_downloads_declare_the_host_they_redirect_to(self):
        spec = self.source(self.bundle(), downloads_url="https://github.com/me/skins/releases/download/{id}-{version}/")
        r = self.ok(spec)
        d = self.doc("dmm-source.json")
        self.assertEqual(d["networkOrigins"]["downloads"], ["https://github.com", "https://release-assets.githubusercontent.com"])
        self.assertEqual(d["networkOrigins"]["api"], ["https://example.github.io"])
        art = self.doc("mods", "test-skin.json")["release"]["artifacts"][0]
        self.assertEqual(art["download"]["url"], "https://github.com/me/skins/releases/download/test-skin-1.0.0/TestSkin_1.0.0.zip")
        self.assertFalse(os.path.exists(os.path.join(self.out, "files")), "the zip is uploaded there, not copied here")
        self.assertIn("upload ", r.stdout)
        self.assertIn("release-assets.githubusercontent.com", r.stdout)

    def test_a_source_at_the_root_of_its_origin_also_has_a_well_known_descriptor(self):
        self.ok(self.source(self.bundle(), base_url="https://mods.example.org"))
        self.assertEqual(self.doc(".well-known", "dmm-source.json")["catalog"]["indexUrl"], "../catalog.json")
        self.assertEqual(self.doc("dmm-source.json")["catalog"]["indexUrl"], "./catalog.json")

    def test_a_bad_spec_is_refused_before_anything_is_written(self):
        z = self.bundle()
        cases = [
            (dict(nsfw=None), "nsfw must be true or false"),
            (dict(content_type="Skins"), "not a DMM content type"),
            (dict(hero_id="Lash"), "not a taxonomy id"),
        ]
        for over, why in cases:
            z = self.bundle(**over)
            r = self.run_source(self.source(z))
            self.assertNotEqual(r.returncode, 0, why)
            self.assertIn(why, r.stderr)
            self.assertFalse(os.path.exists(self.out), why)
        z = self.bundle()
        for over, why in ((dict(base_url="http://example.org/"), "must be https"),
                          (dict(source_id="My Source"), "source_id"),
                          (dict(mods=[{"bundle": "package/bundle.json", "zip": z, "id": "../up"}]), "listing id")):
            r = self.run_source(self.source(z, **over))
            self.assertNotEqual(r.returncode, 0, why)
            self.assertIn(why, r.stderr)
            self.assertFalse(os.path.exists(self.out), why)

    def test_a_zip_that_does_not_match_its_spec_or_its_manifest_is_refused(self):
        z = self.bundle()
        spec = self.source(z)
        with open(os.path.join(self.d, "package", "bundle.json"), encoding="utf-8") as f:
            b = json.load(f)
        b["release"] = "2.0.0"
        with open(os.path.join(self.d, "package", "bundle.json"), "w", encoding="utf-8") as f:
            json.dump(b, f)
        r = self.run_source(spec)
        self.assertIn("rebuild the zip", r.stderr)
        self.bundle()
        with zipfile.ZipFile(z) as src:
            members = {i.filename: src.read(i) for i in src.infolist()}
        members["TestSkin_1.0.0/files/0000-skin/pak10_dir.vpk"] = b"tampered"
        with zipfile.ZipFile(z, "w") as dst:
            for k, v in members.items():
                dst.writestr(k, v)
        r = self.run_source(spec)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("does not match the sha256", r.stderr)
        self.assertFalse(os.path.exists(self.out))

    def test_files_it_did_not_write_are_never_touched(self):
        spec = self.source(self.bundle())
        os.makedirs(self.out)
        for name, text in (("README.md", "the repo's own readme"), ("CNAME", "skins.example.org")):
            with open(os.path.join(self.out, name), "w") as f:
                f.write(text)
        self.ok(spec)
        with open(os.path.join(self.out, "index.html"), "w") as f:
            f.write("hand-made")
        os.remove(os.path.join(self.out, ".dmm-source-files"))  # as if it never wrote it
        r = self.run_source(spec)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("did not write it", r.stderr)
        self.assertEqual(self.text("index.html"), "hand-made")
        self.assertEqual(self.text("README.md"), "the repo's own readme")
        self.assertEqual(self.text("CNAME"), "skins.example.org")

    def test_a_manifest_naming_a_path_outside_out_is_refused(self):
        spec = self.source(self.bundle())
        self.ok(spec)
        victim = os.path.join(self.d, "victim.txt")
        with open(victim, "w") as f:
            f.write("keep me")
        with open(os.path.join(self.out, ".dmm-source-files"), "a") as f:
            f.write("../victim.txt\n")
        r = self.run_source(spec)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not a plain path", r.stderr)
        self.assertTrue(os.path.exists(victim))

    def test_each_mod_has_its_own_page_and_the_listing_points_at_it(self):
        self.ok(self.source(self.bundle(), mods=[{"bundle": "package/bundle.json", "zip": os.path.join(self.d, "TestSkin_1.0.0.zip"),
                                                  "tagline": "A *line*.", "blurb": "Short blurb.", "sections": ["The voice box"],
                                                  "links": [{"label": "Trailer", "url": "https://example.com/t"}]}]))
        listing = self.doc("mods", "test-skin.json")
        self.assertEqual(listing["homepageUrl"], "https://example.github.io/skins/test-skin/")
        page = self.text("test-skin", "index.html")
        self.assertIn("<em>line</em>", page)
        self.assertIn('href="https://example.com/t"', page)
        self.assertIn('href="../files/TestSkin_1.0.0.zip"', page, "downloads are relative to the mod's own folder")
        self.assertIn("<h2>The voice box</h2>", page, "the page shows the description DMM shows")
        self.assertIn("<li>New thing wrapped.</li>", page, "and every release's notes")
        self.assertIn("&amp;source=test-source&amp;listing=test-skin", page)
        self.assertIn('<link rel="canonical" href="https://example.github.io/skins/test-skin/">', page)
        front = self.text("index.html")
        self.assertIn('href="test-skin/"', front)
        self.assertIn("Short blurb.", front)
        feed = self.text("feed.xml")
        self.assertIn("<title>Test Skin 1.0.0</title>", feed)
        self.assertIn("https://example.github.io/skins/test-skin/#" + listing["release"]["id"], feed)

    def test_a_badge_is_a_pill_beside_the_version_on_the_card_and_the_page(self):
        self.ok(self.source(self.bundle(), mods=[{"bundle": "package/bundle.json", "zip": os.path.join(self.d, "TestSkin_1.0.0.zip"),
                                                  "badge": "early"}]))
        pill = '<span class="pill badge">early</span>'
        self.assertIn(pill, self.text("index.html"))
        self.assertIn(pill, self.text("test-skin", "index.html"))
        self.assertNotIn("early", json.dumps(self.doc("mods", "test-skin.json")), "DMM has no badge; the listing is unchanged")

    def test_a_badge_is_a_short_plain_label(self):
        for bad in ("<b>early</b>", "x" * 25, ""):
            r = self.run_source(self.source(self.bundle(), mods=[{"bundle": "package/bundle.json", "badge": bad,
                                                                  "zip": os.path.join(self.d, "TestSkin_1.0.0.zip")}]))
            self.assertNotEqual(r.returncode, 0, bad)
            self.assertIn("badge must be a short plain label", r.stderr + r.stdout)

    @unittest.skipUnless(Image, "previews need Pillow")
    def test_each_picture_says_how_it_was_made_on_the_page_in_the_data_and_in_the_description(self):
        z = self.bundle(previews=[{"src": "x", "out": "cover.jpg", "made": "blender"},
                                  {"src": "x", "out": "back.png", "made": "game", "edited": True}])
        self.ok(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z,
                                      "links": [{"label": "The [making] of", "url": "https://example.com/v(1)", "kind": "video"}]}]))
        page = self.text("test-skin", "index.html")
        self.assertIn('<span class="made" data-made="blender" aria-hidden="true">Blender render</span>', page)
        self.assertIn('data-made="game" data-made-label="In game, edited" title="In game, edited"', page)
        self.assertIn('alt="Test Skin, picture 1, a Blender render"', page)
        self.assertIn('alt="Test Skin, picture 2, a screenshot from the game, edited"', page)
        self.assertIn('Blender render</span>', self.text("index.html"), "the card's cover carries its badge too")
        app = self.ld("test-skin", "index.html")[0][0]["@graph"][0]
        self.assertEqual([(i.get("caption"), i.get("digitalSourceType")) for i in app["image"]],
                         [("Blender render", "http://cv.iptc.org/newscodes/digitalsourcetype/digitalCreation"),
                          ("In game, edited", "http://cv.iptc.org/newscodes/digitalsourcetype/compositeCapture")])
        desc = self.doc("mods", "test-skin.json")["description"]
        self.assertIn("How the pictures were made: 1 is a Blender render; 2 is a screenshot from the game, edited.", desc,
                      "DMM shows the pictures without a badge, so the description says it")
        self.assertIn("## Videos\n\n- [The (making) of](https://example.com/v%281%29)", desc)
        self.assertIn('<a href="https://example.com/v%281%29">The (making) of</a>', page)

    def test_the_source_can_say_what_it_is_in_one_plain_line(self):
        z = self.bundle()
        self.ok(self.source(z, description="Hero skins for Deadlock."))
        self.assertEqual(self.doc("dmm-source.json")["description"], "Hero skins for Deadlock.")
        self.ok(self.source(z))
        self.assertNotIn("description", self.doc("dmm-source.json"))
        for bad in ("Two\nlines", "**Bold**", "x" * 301, "  "):
            r = self.run_source(self.source(z, description=bad))
            self.assertNotEqual(r.returncode, 0, bad)
            self.assertIn("description is one line", r.stderr + r.stdout)

    def test_dmm_gets_the_first_four_pictures_and_the_page_every_one(self):
        if not Image:
            self.skipTest("needs Pillow")
        outs = [f"p{i}.jpg" for i in range(6)]
        self.ok(self.source(self.bundle(previews=[{"src": "x", "out": o, "made": "game" if i < 5 else "blender"}
                                                  for i, o in enumerate(outs)])))
        listing = self.doc("mods", "test-skin.json")
        self.assertEqual([u.rsplit("/", 1)[1] for u in listing["images"]], outs[:4], "DMM fetches four and no more")
        self.assertIn("How the pictures were made: 1 to 4 are screenshots from the game.", listing["description"],
                      "the line is about the pictures DMM shows")
        page = self.text("test-skin", "index.html")
        self.assertIn("media/test-skin/p5.jpg", page)
        self.assertNotIn("How the pictures were made", page, "each picture on the page has its badge")

    def test_a_listing_can_hold_its_own_pictures_and_the_release_stays_the_same(self):
        if not Image:
            self.skipTest("needs Pillow")
        z = self.bundle(previews=[{"src": "x", "out": "dev-still.jpg", "made": "game"}])
        self.ok(self.source(z))
        before = self.doc("mods", "test-skin.json")
        legacy = "media/test-skin/dev-still.jpg"
        with open(os.path.join(self.out, legacy), "rb") as f:
            legacy_bytes = f.read()
        for name, color in (("hero.png", "red"), ("detail.png", "blue")):
            with open(os.path.join(self.d, name), "wb") as f:
                f.write(png(color))
        pics = [{"image": "hero.png", "made": "blender"}, {"image": "detail.png", "made": "blender", "edited": True}]
        self.ok(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "pictures": pics}]))
        after = self.doc("mods", "test-skin.json")
        self.assertEqual([u.rsplit("/", 1)[1] for u in after["images"]], ["hero.jpg", "detail.jpg"])
        self.assertEqual(after["release"], before["release"], "a new picture is no new release: DMM offers no update")
        self.assertIn("How the pictures were made: 1 is a Blender render; 2 is a Blender render, edited.",
                      after["description"])
        page = self.text("test-skin", "index.html")
        self.assertIn("media/test-skin/hero.jpg", page)
        self.assertNotIn("dev-still", page, "the listing's pictures stand in for the zip's")
        self.assertIn(legacy, self.text(source.MANIFEST).splitlines())
        with open(os.path.join(self.out, legacy), "rb") as f:
            self.assertEqual(f.read(), legacy_bytes)
        for bad in ([], [{"image": "missing.png", "made": "blender"}], [{"image": "hero.png", "made": "photoshop"}],
                    [{"image": "hero.png"}, {"image": "hero.jpg"}], [{"made": "blender"}]):
            if bad and bad[-1].get("image") == "hero.jpg":
                with open(os.path.join(self.d, "hero.jpg"), "wb") as f:
                    f.write(png("green"))
            r = self.run_source(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "pictures": bad}]))
            self.assertNotEqual(r.returncode, 0, bad)

    def test_a_moving_picture_is_served_as_itself_with_its_still_beside_it(self):
        if not Image:
            self.skipTest("needs Pillow")
        z = self.bundle()
        loop = webp_loop()
        with open(os.path.join(self.d, "cover.webp"), "wb") as f:
            f.write(loop)
        with open(os.path.join(self.d, "detail.png"), "wb") as f:
            f.write(png("blue"))
        pics = [{"image": "cover.webp", "made": "blender"}, {"image": "detail.png", "made": "game"}]
        self.ok(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "pictures": pics}]))
        listing = self.doc("mods", "test-skin.json")
        self.assertEqual([u.rsplit("/", 1)[1] for u in listing["images"]], ["cover.webp", "detail.jpg"],
                         "DMM gets the loop itself and plays it")
        with open(os.path.join(self.out, "media", "test-skin", "cover.webp"), "rb") as f:
            self.assertEqual(f.read(), loop, "a loop is served byte for byte, never re-encoded")
        with Image.open(os.path.join(self.out, "media", "test-skin", "cover.jpg")) as still:
            self.assertEqual((still.format, still.size), ("JPEG", (64, 40)))
            self.assertGreater(still.getpixel((32, 20))[0], 200, "the still is the first frame")
        page = self.text("test-skin", "index.html")
        self.assertIn('<picture><source srcset="../media/test-skin/cover.jpg" media="(prefers-reduced-motion: reduce)">'
                      '<img src="../media/test-skin/cover.webp"', page)
        self.assertIn('data-still="../media/test-skin/cover.jpg"><img src="../media/test-skin/cover.jpg"', page,
                      "the thumbnail is the still; the stage plays the loop")
        self.assertIn('<meta property="og:image" content="https://example.github.io/skins/media/test-skin/cover.jpg">',
                      page, "link previews get a still")
        front = self.text("index.html")
        self.assertIn('<source srcset="media/test-skin/cover.jpg" media="(prefers-reduced-motion: reduce)">', front)
        manifest = self.text(source.MANIFEST).splitlines()
        self.assertIn("media/test-skin/cover.webp", manifest)
        self.assertIn("media/test-skin/cover.jpg", manifest)

    def test_a_webp_picture_must_move_and_fit_what_dmm_fetches(self):
        if not Image:
            self.skipTest("needs Pillow")
        z = self.bundle()
        still = io.BytesIO()
        Image.new("RGB", (64, 40), "red").save(still, "WEBP")
        big = webp_loop(size=(2000, 1000))
        for name, data, says in (("still.webp", still.getvalue(), "is not an animated WebP"),
                                 ("wide.webp", big, "at most 1920 px")):
            with open(os.path.join(self.d, name), "wb") as f:
                f.write(data)
            r = self.run_source(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z,
                                                      "pictures": [{"image": name, "made": "blender"}]}]))
            self.assertNotEqual(r.returncode, 0, name)
            self.assertIn(says, r.stderr + r.stdout)
        self.assertTrue(source.animated_webp(webp_loop()))
        self.assertFalse(source.animated_webp(still.getvalue()))
        self.assertFalse(source.animated_webp(png("red")))

    def test_a_store_dmm_would_not_hold_is_refused(self):
        spec = self.source(self.bundle())
        self.ok(spec)
        with mock.patch.object(sys, "argv", ["source.py", spec]), mock.patch.object(source, "MAX_STORE", 500), \
                contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(SystemExit) as refused:
                source.main()
        self.assertIn("for a whole source", str(refused.exception.code))

    def test_a_see_through_icon_keeps_its_corners_as_a_png(self):
        if not Image:
            self.skipTest("needs Pillow")
        z = self.bundle()
        round_icon = Image.new("RGBA", (150, 150), (0, 0, 0, 0))
        round_icon.paste((255, 140, 0, 255), (25, 25, 125, 125))
        with open(os.path.join(self.d, "icon.png"), "wb") as f:
            round_icon.save(f, "PNG")
        self.ok(self.source(z, icon="icon.png"))
        self.assertEqual(self.doc("dmm-source.json")["iconUrl"], "./media/icon.png")
        with Image.open(os.path.join(self.out, "media", "icon.png")) as im:
            self.assertEqual(im.convert("RGBA").getpixel((0, 0))[3], 0, "the corner stays see-through")
        self.assertTrue(os.path.isfile(os.path.join(self.out, "media", "icon.jpg")), "the old address keeps working")
        self.assertIn('<link rel="icon" href="media/icon.png">', self.text("index.html"))
        with open(os.path.join(self.d, "icon.png"), "wb") as f:
            f.write(png("red"))
        self.ok(self.source(z, icon="icon.png"))
        self.assertEqual(self.doc("dmm-source.json")["iconUrl"], "./media/icon.jpg", "an opaque icon stays a JPEG")

    def test_pictures_that_do_not_say_get_no_badge_and_a_number_run_reads_as_one(self):
        self.assertEqual(source.pictures_line([("blender", False), ("game", False), ("game", False), ("game", False),
                                               ("blender", False)]),
                         "How the pictures were made: 1 and 5 are Blender renders; 2 to 4 are screenshots from the game.")
        self.assertIsNone(source.pictures_line([None, None]))
        if Image:
            z = self.bundle()
            self.ok(self.source(z))
            self.assertNotIn('class="made"', self.text("test-skin", "index.html"))
            self.assertNotIn("How the pictures were made", self.doc("mods", "test-skin.json")["description"])
            z = self.bundle(previews=[{"src": "x", "out": "cover.jpg"}, {"src": "x", "out": "back.png", "made": "sfm"}])
            self.ok(self.source(z))
            self.assertIn('<span class="made" aria-hidden="true" hidden></span>', self.text("test-skin", "index.html"),
                          "an empty badge the script fills when a picture that says is shown")

    def test_how_a_picture_was_made_is_one_of_a_closed_list(self):
        for bad in ({"made": "photoshop"}, {"made": "Game"}, {"edited": True}, {"made": "game", "edited": "yes"}):
            pv = [dict({"src": "x", "out": "cover.jpg"}, **bad)]
            r = self.run_source(self.source(self.bundle(previews=pv)))
            self.assertNotEqual(r.returncode, 0, bad)
        r = self.run_source(self.source(self.bundle(), upcoming=[{"title": "Next", "made": "game"}]))
        self.assertIn("has no image", r.stderr + r.stdout)

    def proofs(self, *proofs):
        """A proof ledger beside the mod.toml, as `magician prove` writes it: (build, [(owner, bytes)]) per proof."""
        rows = ["# magician proofs/1", "build\tdate\tproof\towner\tfile\tcrc32\tsha256\tevidence\tevidence_sha256"]
        for build, files in proofs:
            pairs = sorted({(o, hashlib.sha256(b).hexdigest()) for o, b in files})
            h = hashlib.sha256(build.encode())
            for o, s in pairs:
                h.update(f"\n{o}\t{s}".encode())
            for o, s in pairs:
                slot = "pak10_dir.vpk" if o == "test_skin" else "pak11_dir.vpk"
                rows.append(f"{build}\t2026-11-24\t{h.hexdigest()[:16]}\t{o}\t{slot}\t00000000\t{s}\t-\t-")
        with open(os.path.join(self.d, "proofs.tsv"), "w", encoding="utf-8") as f:
            f.write("\n".join(rows) + "\n")

    def test_the_proof_id_is_magicians(self):
        sys.path.insert(0, TOOLS)
        import source
        self.assertEqual(source.proof_id("6866", [("voice", "b" * 64), ("skin", "a" * 64)]), "7b1c92d29e5922d8",
                         "the value crates/magician/src/proofs.rs pins")

    def test_a_proof_with_the_bundles_hero_page_scene_proves_its_paks(self):
        # Maid Lash's case: the zip ships the pak, the player's machine builds the scene, the proof holds both
        sys.path.insert(0, TOOLS)
        import source
        pak, scene, other = "a" * 64, "b" * 64, "c" * 64
        rows = ["build\tdate\tproof\towner\tfile\tcrc32\tsha256\tevidence\tevidence_sha256"]
        for build, files in (("6897", [("skin", "pak10_dir.vpk", pak), ("showcase", "maps/ui/hero_prefabs/lash.vpk", scene)]),
                             ("6898", [("skin", "pak10_dir.vpk", pak), ("other", "pak11_dir.vpk", other)])):
            pid = source.mounted_proof_id(build, [(f, s) for _, f, s in files])
            rows += [f"{build}\t2026-12-08\t{pid}\t{o}\t{f}\t00000000\t{s}\t-\t-" for o, f, s in files]
        with open(os.path.join(self.d, "proofs.tsv"), "w", encoding="utf-8") as f:
            f.write("\n".join(rows) + "\n")
        with open(os.path.join(self.d, "mod.toml"), "w", encoding="utf-8") as f:
            f.write('[mod]\nslug = "test-skin"\n')
        entry, shas = {"mod_toml": "mod.toml"}, [("files/0000-skin/pak10_dir.vpk", pak)]
        self.assertEqual(source.proven_builds(entry, self.d, self.d, shas, ["lash"]), [6897])
        self.assertEqual(source.proven_builds(entry, self.d, self.d, shas), [], "without the scene, the proof holds more")
        self.assertEqual(source.proven_builds(entry, self.d, self.d, shas, ["bebop"]), [], "another hero's scene")

    def test_the_builds_the_zips_own_paks_were_proven_on_are_said_without_a_new_release(self):
        z = self.bundle()
        self.ok(self.source(z))
        before = self.doc("mods", "test-skin.json")
        self.assertNotIn("Proven in game", before["description"])
        # the summary alone names no bytes: it says nothing
        with open(os.path.join(self.d, "mod.toml"), "w", encoding="utf-8") as f:
            f.write('[mod]\nslug = "test-skin"\n\n[proven]\n# filled by prove\nbuilds = [6864, 6866, 6865]\n\n[other]\nbuilds = [1]\n')
        self.ok(self.source(z))
        self.assertNotIn("Proven in game", self.doc("mods", "test-skin.json")["description"])
        # proofs of these bytes (both paks, one proof each build), of other bytes (6864), and one of the skin alone
        old = b"the pak before this release"
        self.proofs(("6864", [("test_skin", old), ("test_voice", self.voice)]),
                    ("6865", [("test_skin", self.skin), ("test_voice", self.voice)]),
                    ("6866", [("test_skin", self.skin), ("test_voice", self.voice)]),
                    ("6867", [("test_skin", self.skin)]))
        self.ok(self.source(z))
        after = self.doc("mods", "test-skin.json")
        self.assertIn("Proven in game on builds 6865 and 6866.", after["description"])
        self.assertNotIn("6864", after["description"].split("Proven in game")[1], "6864 was proven for other bytes")
        self.assertEqual(after["release"]["id"], before["release"]["id"], "a re-prove is not an update")
        self.assertIn("proven on Deadlock build 6866", self.text("test-skin", "index.html"))
        # a proof that lost a row in a merge counts for nothing
        with open(os.path.join(self.d, "proofs.tsv"), encoding="utf-8") as f:
            lines = f.read().splitlines()
        drop = next(i for i, l in enumerate(lines) if l.startswith("6866\t") and "\ttest_voice\t" in l)
        with open(os.path.join(self.d, "proofs.tsv"), "w", encoding="utf-8") as f:
            f.write("\n".join(lines[:drop] + lines[drop + 1:] + ["<<<<<<< HEAD"]) + "\n")
        self.ok(self.source(z))
        self.assertIn("Proven in game on build 6865.", self.doc("mods", "test-skin.json")["description"])
        # a rebuilt release: its paks have no proof, so the listing says nothing about proofs
        self.skin = b"skin pak bytes, rebuilt"
        z = self.bundle(release="1.0.1")
        self.ok(self.source(z))
        self.assertNotIn("Proven in game", self.doc("mods", "test-skin.json")["description"])
        self.assertNotIn("proven on Deadlock build", self.text("test-skin", "index.html"))
        r = self.run_source(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "mod_toml": "nope.toml"}]))
        self.assertNotEqual(r.returncode, 0)

    def test_the_page_block_dresses_every_page_in_the_sites_own_chrome(self):
        for name, body in (("t.css", ".x { color: red; }"), ("h.html", '<a href="{root}">home</a>'), ("f.html", "<p>foot</p>")):
            with open(os.path.join(self.d, name), "w", encoding="utf-8") as f:
                f.write(body)
        self.ok(self.source(self.bundle(), page={"title": "My skins", "intro": "Hello **there**.", "css": "t.css",
                                                 "header": "h.html", "footer": "f.html"}))
        front, mod = self.text("index.html"), self.text("test-skin", "index.html")
        for page in (front, mod):
            self.assertIn(".x { color: red; }", page)
            self.assertIn("<p>foot</p>", page)
        self.assertIn("<title>My skins</title>", front)
        self.assertIn("Hello <strong>there</strong>.", front)
        self.assertIn('<a href="">home</a>', front)
        self.assertIn('<a href="../">home</a>', mod, "{root} is the way back to the top from each page")
        r = self.run_source(self.source(self.bundle(), page={"css": "missing.css"}))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("page.css", r.stderr)

    def test_the_front_block_goes_under_the_add_source_button_on_the_front_page_only(self):
        with open(os.path.join(self.d, "front.html"), "w", encoding="utf-8") as f:
            f.write('\n<aside class="offer"><a href="{root}#offer">Open for commissions</a></aside>\n')
        z = self.bundle()
        self.ok(self.source(z, page={"front": "front.html"}))
        front = self.text("index.html")
        header = front[front.index('<header class="top">'):front.index("</header>")]
        self.assertIn('<aside class="offer"><a href="#offer">Open for commissions</a></aside>', header,
                      "it sits in the front page's top block, {root} filled in")
        self.assertLess(header.index('class="add-get"'), header.index('class="offer"'), "under the add-source button")
        self.assertEqual(front.count('class="offer"'), 1)
        self.assertNotIn('class="offer"', self.text("test-skin", "index.html"), "a mod's page does not carry it")

        self.ok(self.source(z, page={"front": "front.html", "add_source": False}))
        header = self.text("index.html")[:self.text("index.html").index("</header>")]
        self.assertLess(header.index('class="lede"'), header.index('class="offer"'), "without the button, under the intro")

        self.ok(self.source(z))
        self.assertNotIn('class="offer"', self.text("index.html"))
        r = self.run_source(self.source(z, page={"front": "missing.html"}))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("page.front", r.stderr)

    def test_the_add_source_button_leads_the_front_page_and_the_bottom_keeps_the_address(self):
        z = self.bundle()
        self.ok(self.source(z))
        front = self.text("index.html")
        add = 'href="deadlock-mod-manager://sources/add?url=https%3A%2F%2Fexample.github.io%2Fskins%2Fdmm-source.json"'
        header = front[front.index('<header class="top">'):front.index("</header>")]
        self.assertIn(add, header, "the button sits in the header, under the title and the lede")
        self.assertLess(header.index('class="lede"'), header.index(add))
        self.assertIn("<span>Add to Deadlock Mod Manager</span>", header)
        self.assertIn('<svg class="add-glyph"', header)
        self.assertIn('aria-hidden="true"', header)
        self.assertIn("One click adds every mod here", header)
        self.assertIn("Get the mod manager", header)
        self.assertEqual(front.count(add), 1, "one button; the bottom is the manual fallback")
        bottom = front[front.index('id="source"'):]
        self.assertIn("https://example.github.io/skins/dmm-source.json</code>", bottom)
        self.assertIn("If the button does nothing", bottom)
        self.assertNotIn("deadlock-mod-manager://sources/add", bottom)
        self.assertNotIn('class="add-source"', self.text("test-skin", "index.html"), "a mod's page keeps its own install button")

        self.ok(self.source(z, page={"add_source": {"label": "Add my skins", "note": "Every **skin** here, one click."}}))
        front = self.text("index.html")
        self.assertIn("<span>Add my skins</span>", front)
        self.assertIn("Every <strong>skin</strong> here, one click.", front)

        self.ok(self.source(z, page={"add_source": False}))
        front = self.text("index.html")
        self.assertNotIn("deadlock-mod-manager://sources/add", front)
        self.assertNotIn("If the button does nothing", front)
        self.assertIn("https://example.github.io/skins/dmm-source.json</code>", front)

        for bad in ("yes", {"label": "<b>x</b>"}, {"label": "x" * 49}, {"colour": "red"}, {"note": ""}, {"shiv": "yes"}):
            r = self.run_source(self.source(z, page={"add_source": bad}))
            self.assertNotEqual(r.returncode, 0, bad)
            self.assertIn("page.add_source", r.stderr + r.stdout)

    def test_the_button_splits_with_shiv_and_both_halves_lead_to_the_one_source(self):
        z = self.bundle()
        address = "https://example.github.io/skins/dmm-source.json"
        coming = {"title": "Next Skin", "id": "next-skin", "hero": "Abrams", "hero_id": "abrams", "author": "me",
                  "nsfw": False, "note": "Soon.", "in_manager": True, "page": os.path.join(self.d, "coming.html")}
        with open(coming["page"], "w", encoding="utf-8") as f:
            f.write("<h1>Next Skin</h1>\n<p>Soon.</p>\n")
        self.ok(self.source(z, upcoming=[coming]))
        plain = {n: self.text(n) for n in ("dmm-source.json", "catalog.json")}
        self.assertNotIn("Shiv", self.text("index.html"), "Shiv is offered only when the source asks for it")
        self.assertNotIn("data-copy=", self.text("index.html"))

        self.ok(self.source(z, page={"add_source": {"shiv": True}}, upcoming=[coming]))
        front, teaser = self.text("index.html"), self.text("next-skin", "index.html")
        for page, home in ((front, ""), (teaser, "../")):
            block = page[page.index('<div class="add-source">'):page.index("</header>")]
            halves = re.findall(r'<a class="btn primary add-btn" href="([^"]+)"', block)
            self.assertEqual(halves, ["deadlock-mod-manager://sources/add?url=" + urllib.parse.quote(address, safe=""),
                                      home + "#source"], "DMM's link, then the way to the address without a script")
            self.assertIn(f'data-copy="{address}"', block, "the script copies the address DMM's half adds")
            self.assertIn("<span>Add to DMM</span>", block)
            self.assertIn("<span>Shiv</span>", block)
            self.assertIn('role="status"', block, "a screen reader hears that it was copied")
            self.assertIn(source.SHIV_URL, block)
            self.assertIn(source.DMM_URL, block)
        self.assertIn('id="source"', front)
        self.assertIn("press <strong>Ctrl+V</strong>", front[front.index('id="source"'):])
        self.assertNotIn("listed already", teaser, "Shiv lists nothing that can't be installed")
        self.assertEqual({n: self.text(n) for n in plain}, plain, "one catalogue: the button changes no document")
        self.assertEqual(sorted(n for n in os.listdir(self.out) if n.endswith(".json")), ["catalog.json", "dmm-source.json"])

        self.ok(self.source(z, page={"add_source": {"shiv": True, "label": "Get my skins"}}))
        self.assertIn("<span>Get my skins</span>", self.text("index.html"))

    def test_what_is_coming_is_a_card_and_if_asked_a_listing_with_nothing_to_install(self):
        z = self.bundle()
        self.ok(self.source(z, upcoming=[{"title": "Next Skin", "hero": "Abrams", "note": "Soon."}]))
        self.assertIn("Next Skin", self.text("index.html"))
        self.assertEqual([i["id"] for i in self.doc("catalog.json")["items"]], ["test-skin"], "a card alone is not a listing")
        self.ok(self.source(z, upcoming=[{"title": "Next Skin", "id": "next-skin", "hero": "Abrams", "hero_id": "abrams",
                                          "author": "me", "nsfw": False, "note": "Soon.", "in_manager": True}]))
        self.assertEqual([(i["id"], i["availability"]) for i in self.doc("catalog.json")["items"]],
                         [("test-skin", "available"), ("next-skin", "unavailable")])
        coming = self.doc("mods", "next-skin.json")
        self.assertNotIn("release", coming, "DMM refuses an unavailable listing that pretends to install")
        self.assertIn("Not out yet", coming["description"])
        if CHECK and shutil.which("node"):
            r = subprocess.run(["node", CHECK, self.out], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
        for bad in ({"title": "x", "in_manager": True}, {"title": "x", "id": "test-skin"}, {"title": "x", "id": "mods"}, {"note": "n"}):
            r = self.run_source(self.source(z, upcoming=[bad]))
            self.assertNotEqual(r.returncode, 0, bad)

    def test_the_tagline_opens_the_description_once_and_the_page_shows_it_once(self):
        z = self.bundle()
        copy = os.path.join(self.d, "page.html")
        for opens_with_it in (True, False):
            with open(copy, "w", encoding="utf-8") as f:
                f.write("<h1>Test Skin</h1>\n" + ("<h3><em>Dressed to kill.</em></h3>\n" if opens_with_it else "")
                        + "<p>He looks good.</p>\n")
            self.ok(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "page": copy,
                                          "tagline": "Dressed to kill."}]))
            d = self.doc("mods", "test-skin.json")["description"]
            self.assertTrue(d.startswith("#### *Dressed to kill.*\n\nHe looks good."), d[:80])
            self.assertEqual(d.count("Dressed to kill."), 1, "DMM has no tagline field: the description says it once")
            page = self.text("test-skin", "index.html")
            self.assertEqual(page.count("Dressed to kill."), 1 + page.count('content="Dressed'),
                             "the header says the tagline; the copy below does not say it again")

    def test_what_is_coming_can_have_its_own_page_which_its_release_takes_over(self):
        z = self.bundle()
        copy = os.path.join(self.d, "coming.html")
        with open(copy, "w", encoding="utf-8") as f:
            f.write("<h1>Next Skin</h1>\n<h3><em>Wait for it.</em></h3>\n<blockquote><p><strong>Him:</strong> \"Soon.\"</p>"
                    "</blockquote>\n<p>Something is <em>coming</em>.</p>\n")
        coming = {"title": "Next Skin", "id": "next-skin", "hero": "Abrams", "hero_id": "abrams", "author": "me",
                  "nsfw": False, "note": "Short note.", "page": copy, "tagline": "Wait for it.", "when": "Soon",
                  "date": "2026-12-05", "in_manager": True, "tags": ["abrams", "skin"],
                  "links": [{"label": "Teaser", "url": "https://example.com/v", "kind": "video"}]}
        if Image:
            img = os.path.join(self.d, "teaser.png")
            with open(img, "wb") as f:
                f.write(png((10, 10, 10)))
            coming.update(image=img, made="blender")
        self.ok(self.source(z, upcoming=[coming]))
        listing = self.doc("mods", "next-skin.json")
        self.assertEqual(listing["homepageUrl"], "https://example.github.io/skins/next-skin/")
        d = listing["description"]
        self.assertTrue(d.startswith("#### *Wait for it.*\n\n> **Him:** \"Soon.\"\n\nSomething is *coming*."), d[:120])
        self.assertNotIn("Short note.", d, "the copy is the description; the note is the card's")
        self.assertIn("Not out yet", d)
        self.assertIn("- [Teaser](https://example.com/v)", d)
        page = self.text("next-skin", "index.html")
        self.assertIn("Abrams &middot; by me &middot; Soon</p>", page, "its when says it is coming, once")
        self.assertNotIn('<span class="pill">coming</span>', self.text("index.html"), "the section says it")
        self.assertIn("Something is <em>coming</em>.", page)
        self.assertEqual(page.count("<p class=\"tagline\">Wait for it.</p>"), 1)
        self.assertNotIn("<h4><em>Wait for it.</em></h4>", page, "the tagline is said once, in the header")
        self.assertIn("deadlock-mod-manager://sources/add?url=", page, "the way to get it the day it is out")
        self.assertIn('"creativeWorkStatus": "Upcoming"', page)
        self.assertNotIn("downloadUrl", page, "nothing to download yet")
        if Image:
            self.assertIn("Blender render", page)
            self.assertIn("1 is a Blender render", d)
        front = self.text("index.html")
        self.assertIn('href="next-skin/"', front)
        self.assertIn("Short note.", front)
        self.assertIn("<loc>https://example.github.io/skins/next-skin/</loc><lastmod>2026-12-05</lastmod>",
                      self.text("sitemap.xml"))
        if CHECK and shutil.which("node"):
            r = subprocess.run(["node", CHECK, self.out], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
        # Released under the same id, the listing installs and the page at the same address is the mod's own.
        z2 = self.bundle(slug="next-skin", name="Next Skin", hero="Abrams", hero_id="abrams", zip="NextSkin_1.0.0")
        self.ok(self.source(z2, mods=[{"bundle": "package/bundle.json", "zip": z2}]))
        self.assertEqual(self.doc("mods", "next-skin.json")["availability"], "available")
        self.assertIn("Install with Deadlock Mod Manager", self.text("next-skin", "index.html"))
        # a page needs an address
        r = self.run_source(self.source(z, upcoming=[{"title": "x", "page": copy}]))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("a page needs an id", r.stderr + r.stdout)

    def ld(self, *rel):
        """Every schema.org script element of a page, parsed, and the raw text of each."""
        page = self.text(*rel)
        raw = re.findall(r'<script type="application/ld\+json">\n(.*?)\n</script>', page, flags=re.S)
        return [json.loads(r) for r in raw], raw

    def test_each_page_carries_structured_data_from_what_the_listing_says(self):
        z = self.bundle()
        self.ok(self.source(z, authors={"me": "https://me.example.org/"}, mods=[{
            "bundle": "package/bundle.json", "zip": z, "blurb": "Short blurb.",
            "links": [{"label": "Trailer", "url": "https://www.youtube.com/watch?v=x", "kind": "video"},
                      {"label": "Nexus Mods", "url": "https://www.nexusmods.com/deadlock/mods/1", "kind": "same"},
                      {"label": "Notes", "url": "https://example.com/notes"}]}]))
        (doc,), _ = self.ld("test-skin", "index.html")
        app, crumbs = doc["@graph"]
        self.assertEqual(doc["@context"], "https://schema.org")
        self.assertEqual((app["@type"], app["name"], app["url"]),
                         ("SoftwareApplication", "Test Skin", "https://example.github.io/skins/test-skin/"))
        self.assertEqual(app["author"], {"@type": "Person", "name": "me", "url": "https://me.example.org/"})
        self.assertEqual((app["softwareVersion"], app["datePublished"], app["dateModified"]), ("1.0.0", "2026-11-22", "2026-11-22"))
        self.assertEqual(app["softwareRequirements"]["name"], "Deadlock")
        with open(z, "rb") as f:
            sha = hashlib.sha256(f.read()).hexdigest()
        self.assertEqual(app["downloadUrl"], "https://example.github.io/skins/files/TestSkin_1.0.0.zip")
        self.assertEqual((app["encoding"]["sha256"], app["encoding"]["contentUrl"]), (sha, app["downloadUrl"]))
        self.assertEqual(app["sameAs"], ["https://www.nexusmods.com/deadlock/mods/1"], "a plain link is not the same work")
        self.assertEqual(app["subjectOf"], [{"@type": "VideoObject", "name": "Trailer", "url": "https://www.youtube.com/watch?v=x"}])
        self.assertEqual(app["releaseNotes"], "- New thing wrapped.")
        self.assertIn("listing=test-skin", app["installUrl"])
        self.assertNotIn("6864", json.dumps(doc), "the build it was made for is no proof, and is not said here")
        self.assertEqual([i["item"] for i in crumbs["itemListElement"]],
                         ["https://example.github.io/skins/", "https://example.github.io/skins/test-skin/"])
        page = self.text("test-skin", "index.html")
        for href in ("https://www.youtube.com/watch?v=x", "https://www.nexusmods.com/deadlock/mods/1", "https://example.com/notes"):
            self.assertIn(f'href="{href}">', page, "every link is a plain anchor")
        self.assertNotIn("nofollow", page)
        self.assertIn('by <a href="https://me.example.org/" rel="author">me</a>', page)
        self.assertIn('<link rel="alternate" type="application/json" title="Deadlock Mod Manager listing" href="../mods/test-skin.json">', page)
        (front,), _ = self.ld("index.html")
        self.assertEqual(front["@type"], "CollectionPage")
        self.assertEqual(front["mainEntity"]["itemListElement"],
                         [{"@type": "ListItem", "position": 1, "url": "https://example.github.io/skins/test-skin/", "name": "Test Skin"}])
        self.assertIn('<link rel="alternate" type="application/json" title="Deadlock Mod Manager catalog" href="catalog.json">',
                      self.text("index.html"))
        if Image:
            self.assertEqual(app["image"][0], {"@type": "ImageObject", "contentUrl": "https://example.github.io/skins/media/test-skin/cover.jpg",
                                               "width": 64, "height": 40})
            self.assertIn('<meta property="og:image:width" content="64">\n<meta property="og:image:height" content="40">', page)
        # a second release keeps the first one's date as the mod's
        self.skin = b"new skin pak bytes"
        z2 = self.bundle(release="1.1.0", date="2026-12-01")
        self.ok(self.source(z2))
        (doc,), _ = self.ld("test-skin", "index.html")
        self.assertEqual((doc["@graph"][0]["datePublished"], doc["@graph"][0]["dateModified"]), ("2026-11-22", "2026-12-01"))

    def test_a_hostile_name_cannot_leave_the_structured_data(self):
        name = 'Evil </script><script>alert(1)</script> <!-- & "quoted"  '
        self.ok(self.source(self.bundle(name=name, description="</SCRIPT> & <b>x</b>")))
        for rel in (("test-skin", "index.html"), ("index.html",)):
            docs, raw = self.ld(*rel)
            self.assertEqual(len(docs), 1, rel)
            self.assertFalse(re.search(r"[<>& ]", raw[0]), "markup characters are escaped inside the element")
            self.assertEqual(self.text(*rel).count("<script"), 2, "the JSON-LD and the gallery's, nothing injected")
        app = self.ld("test-skin", "index.html")[0][0]["@graph"][0]
        self.assertEqual(app["name"], name)
        self.assertEqual(app["description"], "</SCRIPT> & <b>x</b>")

    def test_the_sitemap_lists_every_page_with_its_newest_release(self):
        import xml.etree.ElementTree as ET
        z = self.bundle()
        self.ok(self.source(z, upcoming=[{"title": "Next Skin", "note": "Soon."}]))
        ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9"}
        root = ET.fromstring(self.text("sitemap.xml").encode())
        rows = [(u.find("s:loc", ns).text, u.find("s:lastmod", ns).text) for u in root.findall("s:url", ns)]
        self.assertEqual(rows, [("https://example.github.io/skins/", "2026-11-22"),
                                ("https://example.github.io/skins/test-skin/", "2026-11-22")])
        self.assertIn("sitemap.xml", self.text(".dmm-source-files"))

    def test_a_spec_without_the_new_keys_renders_its_links_and_author_as_before(self):
        z = self.bundle(readme_extra="\n\n# A loud heading")
        self.ok(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "sections": ["The voice box"],
                                      "links": [{"label": "Trailer", "url": "https://example.com/t"}]}]))
        page = self.text("test-skin", "index.html")
        self.assertIn('<a class="more" href="https://example.com/t">Trailer</a></p>', page)
        self.assertIn("Lash &middot; by me &middot; version 1.0.0", page)
        app = self.ld("test-skin", "index.html")[0][0]["@graph"][0]
        self.assertNotIn("sameAs", app)
        self.assertNotIn("subjectOf", app)
        self.assertEqual(app["author"], {"@type": "Person", "name": "me"})
        self.assertEqual(page.count("<h1"), 1, "a heading in the description is not a second h1")
        self.assertIn("<h2>A loud heading</h2>", page)
        for bad, why in (([{"label": "x", "url": "https://e.org/", "kind": "mirror"}], "a kind is one of"),
                         ([{"label": "x", "url": "http://e.org/", "kind": "same"}], "needs an https address"),
                         ([{"label": "x"}], "needs a label and a url")):
            r = self.run_source(self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "links": bad}]))
            self.assertNotEqual(r.returncode, 0, why)
            self.assertIn(why, r.stderr)
        r = self.run_source(self.source(z, authors={"me": "ftp://me.example.org/"}))
        self.assertNotEqual(r.returncode, 0)

    COLOURS = {"green": b"green pak bytes", "red": b"red pak bytes", "blue": b"blue pak bytes"}

    def colours(self, extra=None, one_zip=False, **choice):
        """A bundle whose player picks one of three colours, each in a zip of its own (or all in one), and its source."""
        mods = [{"slug": c, "name": c.title(), "description": f"In {c}.", "order": i, "pak": "pak10_dir.vpk",
                 "zip": f"TestSkin_1.0.0_{c}.zip", "files": [{"name": "pak10_dir.vpk", "src": "x"}]}
                for i, c in enumerate(self.COLOURS)] + (extra or [])
        paks = dict(self.COLOURS, sheath=b"sheath pak bytes")
        self.bundle(plain=True, mods=mods, previews=[],
                    choice=dict({"id": "colour", "label": "Colour", "of": list(self.COLOURS), "default": "green"}, **choice))
        if one_zip:
            for m in mods:
                m["pak"], m["zip"] = f"pak1{m['order']}_dir.vpk", "TestSkin_1.0.0.zip"
            self.edit_bundle(lambda b: b.update(mods=mods))
        zips = {}
        for m in mods:
            zips.setdefault(m["zip"], []).append((m["pak"], paks[m["slug"]]))
        for name, held in zips.items():
            with zipfile.ZipFile(os.path.join(self.d, name), "w") as z:
                for rel, data in held + [("README.md", b"# Test Skin\n\nIntro.\n"),
                                         ("CHANGELOG.md", b"# Changelog\n\n## 1.0.0\n\n- New.\n")]:
                    z.writestr(zipfile.ZipInfo(f"{name[:-4]}/{rel}", date_time=(2026, 11, 22, 12, 0, 0)), data)
        entry = {"bundle": "package/bundle.json", "zips": [os.path.join(self.d, n) for n in zips]}
        return self.source(None, mods=[entry])

    def edit_bundle(self, change):
        p = os.path.join(self.d, "package", "bundle.json")
        with open(p, encoding="utf-8") as f:
            spec = json.load(f)
        change(spec)
        with open(p, "w", encoding="utf-8") as f:
            json.dump(spec, f)

    def test_a_choice_is_one_listing_with_a_pick_one_group_and_a_download_each(self):
        self.ok(self.colours())
        release = self.doc("mods", "test-skin.json")["release"]
        self.assertEqual([(a["id"], a["filename"]) for a in release["artifacts"]],
                         [(c, f"TestSkin_1.0.0_{c}.zip") for c in self.COLOURS])
        for a, data in zip(release["artifacts"], self.COLOURS):
            self.assertEqual(a["download"]["url"], f"../files/TestSkin_1.0.0_{data}.zip")
            self.assertTrue(os.path.isfile(os.path.join(self.out, "files", a["filename"])))
        plan = release["installation"]
        self.assertEqual(plan["requiredComponents"], [])
        self.assertEqual(plan["choiceGroups"], [{"id": "colour", "label": "Colour", "minSelections": 1, "maxSelections": 1,
                                                 "componentIds": list(self.COLOURS), "defaultComponentIds": ["green"]}])
        self.assertEqual([c["files"] for c in plan["components"]],
                         [[{"artifactId": c, "path": f"TestSkin_1.0.0_{c}/pak10_dir.vpk"}] for c in self.COLOURS])
        said = self.doc("mods", "test-skin.json")["description"]
        self.assertIn("Colour, pick one:", said)
        self.assertIn("- **Green** (picked unless you choose another). In green.", said)
        self.assertIn("- **Red**. In red.", said)
        self.assertEqual(len(self.doc("catalog.json")["items"]), 1)
        if CHECK:
            r = subprocess.run(["node", CHECK, self.out], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_a_choice_is_proven_where_each_of_its_alternatives_is(self):
        # They share a pak number, so no proof ever holds two of them: each has its own.
        spec = self.colours()
        with open(os.path.join(self.d, "mod.toml"), "w", encoding="utf-8") as f:
            f.write('[mod]\nslug = "test-skin"\n')
        each = [("6965", [("test_skin", data)]) for data in self.COLOURS.values()]
        self.proofs(*each, ("6964", [("test_skin", self.COLOURS["green"])]))
        self.ok(spec)
        said = self.doc("mods", "test-skin.json")["description"]
        self.assertIn("Proven in game on build 6965.", said)
        self.assertNotIn("6964", said, "one colour of three was proven there")
        self.proofs(*each[1:])
        self.ok(spec)
        self.assertNotIn("Proven in game", self.doc("mods", "test-skin.json")["description"])

    def test_the_page_picks_and_its_install_link_names_the_download_picked(self):
        self.ok(self.colours())
        page = self.text("test-skin", "index.html")
        self.assertIn('<fieldset class="pick" hidden><legend>Colour</legend>', page)
        for c in self.COLOURS:
            self.assertIn(f"&amp;listing=test-skin&amp;artifact={c}", page)
            self.assertIn(f'data-zip="../files/TestSkin_1.0.0_{c}.zip"', page)
            self.assertIn(f'<a href="../files/TestSkin_1.0.0_{c}.zip" download>', page)
        # Without the script nothing is picked: Install names no download, so DMM asks.
        self.assertRegex(page, r'<a class="btn primary" href="[^"]*&amp;listing=test-skin">')
        self.assertIn(">The files</h2>", page)
        files = self.ld("test-skin", "index.html")[0][0]["@graph"][0]["encoding"]
        self.assertEqual([f["name"] for f in files], [f"TestSkin_1.0.0_{c}.zip" for c in self.COLOURS])

    def test_alternatives_that_share_a_zip_leave_the_question_to_dmm(self):
        self.ok(self.colours(one_zip=True))
        page = self.text("test-skin", "index.html")
        self.assertIn('<fieldset class="pick" hidden>', page)
        self.assertNotIn("artifact=", page)
        self.assertEqual([a["id"] for a in self.doc("mods", "test-skin.json")["release"]["artifacts"]], ["release-zip"])

    def test_an_extra_beside_a_choice_is_its_own_download_and_its_own_group(self):
        sheath = {"slug": "sheath", "name": "Sheath", "description": "Optional. A sheath.", "order": 3, "optional": True,
                  "pak": "pak13_dir.vpk", "zip": "TestSkin_1.0.0_sheath.zip", "files": [{"name": "pak13_dir.vpk", "src": "x"}]}
        self.ok(self.colours(extra=[sheath]))
        listing = self.doc("mods", "test-skin.json")
        self.assertEqual([(g["id"], g["minSelections"]) for g in listing["release"]["installation"]["choiceGroups"]],
                         [("colour", 1), ("optional-sheath", 0)])
        self.assertIn("With it:\n\n- **Sheath** (optional, choose it when you install). A sheath.", listing["description"])

    def test_the_default_pick_is_part_of_what_gets_installed(self):
        """DMM holds a release to its plan, defaults included: another default is another revision."""
        self.ok(self.colours())
        before = self.doc("mods", "test-skin.json")["release"]["contentRevision"]
        self.ok(self.colours(default="red"))
        self.assertNotEqual(self.doc("mods", "test-skin.json")["release"]["contentRevision"], before)

    def test_a_choice_that_does_not_add_up_is_refused(self):
        for choice, said in (({"of": ["green"]}, "two mods or more"), ({"of": ["green", "teal"]}, "'teal'"),
                             ({"default": "teal"}, "default must be one of"), ({"label": " "}, "label"),
                             ({"id": "Colour"}, "lowercase")):
            r = self.run_source(self.colours(**choice))
            self.assertNotEqual(r.returncode, 0, choice)
            self.assertIn(said, r.stderr, choice)
        spec = self.colours()
        self.edit_bundle(lambda b: b["mods"][1].update(optional=True))
        self.assertIn("can't be optional too", self.run_source(spec).stderr)
        self.edit_bundle(lambda b: b["mods"][1].update(optional=False, zip="elsewhere.zip"))
        self.assertIn("which of the release's zips holds it", self.run_source(spec).stderr)
        self.assertFalse(os.path.exists(self.out))

    @unittest.skipUnless(Image, "needs Pillow")
    def test_a_picture_can_belong_to_one_alternative(self):
        p = self.colours()
        with open(p, encoding="utf-8") as f:
            src = json.load(f)
        for n in ("01-all.png", "02-red.png"):
            with open(os.path.join(self.d, n), "wb") as f:
                f.write(png("red"))
        src["mods"][0]["pictures"] = [{"image": "01-all.png"}, {"image": "02-red.png", "of": "red"}]
        with open(p, "w", encoding="utf-8") as f:
            json.dump(src, f)
        self.ok(p)
        page = self.text("test-skin", "index.html")
        self.assertEqual(re.findall(r'data-of="(\w+)"', page), ["red"])
        src["mods"][0]["pictures"][1]["of"] = "teal"
        with open(p, "w", encoding="utf-8") as f:
            json.dump(src, f)
        self.assertIn("'teal', which is not one of the bundle's choice", self.run_source(p).stderr)

    def test_a_mod_dropped_from_the_spec_takes_its_files_with_it(self):
        z = self.bundle()
        self.ok(self.source(z))
        self.assertTrue(os.path.exists(os.path.join(self.out, "mods", "test-skin.json")))
        spec = self.source(z, mods=[{"bundle": "package/bundle.json", "zip": z, "id": "renamed"}])
        self.ok(spec, "--prune")
        self.assertFalse(os.path.exists(os.path.join(self.out, "mods", "test-skin.json")))
        self.assertFalse(os.path.exists(os.path.join(self.out, "mods", "test-skin")))
        self.assertEqual([i["id"] for i in self.doc("catalog.json")["items"]], ["renamed"])
        self.assertFalse(os.path.exists(os.path.join(self.out, "test-skin")), "its page goes too")
        self.assertTrue(os.path.exists(os.path.join(self.out, "renamed", "index.html")))


if __name__ == "__main__":
    unittest.main()
