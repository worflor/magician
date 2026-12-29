"""The bundler's guards, offline: a spec is checked before anything is written, `out` is replaced only when it is a
bundle, a failed build leaves the last good bundle where it was, and the release zip holds only what the store, DMM
and Divine Skins all take. Needs the release magician (it lists the paks); needs no game (--no-valve-check).

    python -I tools/test_bundle.py
"""
import base64, hashlib, json, os, re, shutil, subprocess, sys, tempfile, unittest, zipfile, zlib

TOOLS = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, TOOLS)
import bundle  # noqa: E402
import scene_install  # noqa: E402  (its VPK writer makes the test paks)

sys.path.insert(0, os.path.join(TOOLS, "..", "ingame"))
import gamepaths  # noqa: E402  (MAGICIAN_BIN, else the release build where cargo put it)

EXE = gamepaths.magician()


class Bundle(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp(prefix="magician-bundle-")
        self.spec_dir = os.path.join(self.d, "package")
        os.makedirs(self.spec_dir)
        self.pak = os.path.join(self.d, "pak10_dir.vpk")
        scene_install.write_vpk(self.pak, {"particles/x.vpcf_c": b"ours"})
        self.out = os.path.join(self.d, "bundle")
        self.side = os.path.join(self.d, "test-1.0.0.release.json")
        self.zip = os.path.join(self.d, "test-1.0.0.zip")

    def text(self, *rel):
        with open(os.path.join(*rel), encoding="utf-8") as f:
            return f.read()

    def bytes(self, path):
        with open(path, "rb") as f:
            return f.read()

    def facts(self):
        return json.loads(self.text(self.side))

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def spec(self, **over):
        from PIL import Image
        Image.new("RGB", (64, 36), (10, 20, 30)).save(os.path.join(self.spec_dir, "shot.png"))
        for name, text in (("README.md", "# Test\n\nCopy pak10_dir.vpk into addons.\n"), ("CHANGELOG.md", "## 1.0.0\n\n- First.\n")):
            with open(os.path.join(self.spec_dir, name), "w", encoding="utf-8") as f:
                f.write(text)
        s = {"name": "Test", "slug": "test", "author": "me", "hero": "Lash", "description": "d", "version": "b1",
             "release": "1.0.0", "date": "2026-11-22", "out": self.out, "readme": "README.md", "changelog": "CHANGELOG.md",
             "previews": [{"src": "shot.png", "out": "01-shot.png", "made": "game"}],
             "mods": [{"slug": "test", "name": "Test", "description": "d", "order": 0, "files": [{"name": "pak10_dir.vpk", "src": self.pak}]}]}
        s.update(over)
        return s

    def run_bundle(self, spec, *extra, game=None):
        p = os.path.join(self.spec_dir, "bundle.json")
        with open(p, "w", encoding="utf-8") as f:
            json.dump(spec, f)
        env = dict(os.environ, DEADLOCK_GAME=game) if game else None
        return subprocess.run([sys.executable, "-I", os.path.join(TOOLS, "bundle.py"), p, "--no-valve-check", "--magician", EXE] + list(extra),
                              capture_output=True, text=True, env=env)

    def scene_game(self):
        """A scratch game with Lash's page map, and a scene patch for it in the package folder (`scene`)."""
        g = os.path.join(self.d, "game")
        os.makedirs(os.path.join(g, "citadel", "maps", "ui", "hero_prefabs"))
        for name, body in (("gameinfo.gi", b"Game citadel/addons"), ("steam.inf", b"ClientVersion=6909")):
            with open(os.path.join(g, "citadel", name), "wb") as f:
                f.write(body)
        m = "maps/ui/hero_prefabs/lash"
        valve = {m + ".vmap_c": b"valve map", m + "/entities/default_ents.vents_c": b"valve lump"}
        scene_install.write_vpk(os.path.join(g, "citadel", *m.split("/")) + ".vpk", valve)
        d = os.path.join(self.spec_dir, "scene")
        os.makedirs(os.path.join(d, "files", *m.split("/"), "entities"))
        with open(os.path.join(d, "files", *m.split("/"), "entities", "default_ents.vents_c"), "wb") as f:
            f.write(b"OUR lump")
        crc = lambda b: "%08x" % (zlib.crc32(b) & 0xFFFFFFFF)
        rows = ["magician-scene-patch\t1", "map\tmaps/ui/hero_prefabs/lash.vpk", "mod\tlash_showcase", "built_for\t6909",
                f"keep\t{m}.vmap_c\t{crc(b'valve map')}\t9",
                f"replace\t{m}/entities/default_ents.vents_c\t{crc(b'valve lump')}\t{crc(b'OUR lump')}\t8"]
        with open(os.path.join(d, "scene-patch.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(rows) + "\n")
        return g

    def test_the_zip_holds_only_what_the_store_dmm_and_divine_all_take(self):
        r = self.run_bundle(self.spec(bundle_magician=True), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        self.assertIn("bundle_magician left out", r.stdout)
        with zipfile.ZipFile(self.zip) as z:
            self.assertEqual(sorted(z.namelist()), ["test-1.0.0/CHANGELOG.md", "test-1.0.0/README.md", "test-1.0.0/README.txt",
                                                    "test-1.0.0/pak10_dir.vpk", "test-1.0.0/previews/01-shot.png"],
                             "the paks at the top, the readme, the changelog and the pictures: no JSON, no sums, no scripts")
        f = self.facts()
        self.assertEqual(f["format"], "magician-release")
        self.assertEqual((f["release"], f["build"], f["folder"]), ("1.0.0", "b1", "bundle"))
        c = f["components"][0]
        self.assertEqual((c["id"], c["pak"], c["order"], c["optional"]), ("test", "pak10_dir.vpk", 0, False))
        import hashlib
        self.assertEqual(c["sha256"], hashlib.sha256(self.bytes(self.pak)).hexdigest())
        self.assertEqual(f["zip"]["name"], "test-1.0.0.zip")
        self.assertEqual(f["zip"]["sha256"], hashlib.sha256(self.bytes(self.zip)).hexdigest())
        self.assertEqual(f["previews"], ["01-shot.png"])

    def test_a_scene_rides_as_data_and_the_readme_carries_its_blocks(self):
        g = self.scene_game()
        about = "Valve's lights give way to the atelier's."
        r = self.run_bundle(self.spec(scenes=[{"src": "scene", "hero": "lash", "about": about}]), "--zip", game=g)
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        with zipfile.ZipFile(self.zip) as z:
            names = sorted(z.namelist())
            readme = z.read("test-1.0.0/README.md").decode("utf-8")
            text = z.read("test-1.0.0/README.txt").decode("utf-8")
            data = z.read("test-1.0.0/hero-page-scene.vpk")
        self.assertIn("test-1.0.0/hero-page-scene.vpk", names)
        self.assertFalse([n for n in names if n.lower().endswith((".ps1", ".py", ".cmd", ".bat", ".json", ".txt")) and not n.endswith("README.txt")])
        self.assertIn(about, readme)
        blocks = re.findall(r"```powershell\n(.*?)\n```", readme, re.S)
        self.assertEqual(len(blocks), 2, "install and undo")
        for b in blocks:
            self.assertIn(b.replace("\n", "\r\n"), text, "README.txt keeps each block as written")
        f = self.facts()
        self.assertEqual(f["scene_data"], "hero-page-scene.vpk")
        self.assertEqual([s["hero"] for s in f["scenes"]], ["lash"])
        if shutil.which("powershell"):
            rel = os.path.join(self.d, "unzipped")
            os.makedirs(rel)
            with open(os.path.join(rel, "hero-page-scene.vpk"), "wb") as fh:
                fh.write(data)
            # Windows PowerShell 5.1 as a player opens it: started from PowerShell 7 (CI's step shell), it inherits 7's
            # PSModulePath, cannot load its own Microsoft.PowerShell.Utility and has no Get-FileHash
            env = {k: v for k, v in os.environ.items() if k.upper() != "PSMODULEPATH"}
            env["DEADLOCK_GAME"] = g
            run = lambda block, cwd: subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-EncodedCommand",
                                                     base64.b64encode(block.encode("utf-16-le")).decode()],
                                                    cwd=cwd, capture_output=True, text=True, env=env)
            rr = run(blocks[0], rel)
            self.assertEqual(rr.returncode, 0, rr.stdout + rr.stderr)
            target = os.path.join(g, "citadel", "addons", "maps", "ui", "hero_prefabs", "lash.vpk")
            self.assertEqual(hashlib.sha256(self.bytes(target)).hexdigest(), f["scenes"][0]["sha256"])
            rr = run(blocks[1], self.d)
            self.assertEqual(rr.returncode, 0, rr.stdout + rr.stderr)
            self.assertFalse(os.path.exists(target))
        # a scene that no longer builds against the game is refused before anything is written
        good = self.text(self.side)
        scene_install.write_vpk(os.path.join(g, "citadel", "maps", "ui", "hero_prefabs", "lash.vpk"), {"maps/ui/hero_prefabs/lash.vmap_c": b"new map"})
        r = self.run_bundle(self.spec(scenes=[{"src": "scene", "hero": "lash", "about": about}]), "--zip", game=g)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("scene", r.stderr)
        self.assertEqual(self.text(self.side), good)
        r = self.run_bundle(self.spec(scenes=[{"src": "scene", "hero": "lash"}]), game=g)
        self.assertIn("needs `about`", r.stderr)

    def test_a_good_spec_builds_and_rebuilds_the_same_bytes(self):
        r = self.run_bundle(self.spec(), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        first = self.bytes(self.zip), self.text(self.side)
        r = self.run_bundle(self.spec(), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual((self.bytes(self.zip), self.text(self.side)), first, "the same inputs, the same zip and facts")
        self.assertFalse(os.path.exists(self.out + ".partial"))

    def test_a_mod_can_carry_its_own_category(self):
        # a voice pak beside a skin: two "Skins" for one hero make a mod manager offer to swap one out
        s = self.spec()
        s["mods"][0]["category"] = "Voice Lines"
        r = self.run_bundle(s)
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        self.assertEqual(self.facts()["components"][0]["category"], "Voice Lines")

    def test_two_paks_of_one_name_or_a_file_that_is_no_pak_are_refused(self):
        other = os.path.join(self.d, "voice", "pak10_dir.vpk")
        os.makedirs(os.path.dirname(other))
        scene_install.write_vpk(other, {"sounds/x.vsnd_c": b"voice"})
        s = self.spec()
        s["mods"].append({"slug": "voice", "name": "Voice", "description": "v", "order": 1, "files": [{"name": "pak10_dir.vpk", "src": other}]})
        r = self.run_bundle(s)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("share a name", r.stderr)
        s = self.spec(mods=[dict(self.spec()["mods"][0], files=[{"name": "install.cmd", "src": self.pak}])])
        r = self.run_bundle(s)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("are paks", r.stderr)
        self.assertFalse(os.path.exists(self.out))

    def test_out_is_never_a_folder_that_is_not_a_bundle(self):
        # the spec's own folder (out: "."), and a folder of someone's files
        r = self.run_bundle(self.spec(out="."))
        self.assertNotEqual(r.returncode, 0)
        self.assertTrue(os.path.isfile(os.path.join(self.spec_dir, "bundle.json")), "the spec's folder is untouched")
        os.makedirs(self.out)
        with open(os.path.join(self.out, "notes.txt"), "w") as f:
            f.write("mine")
        r = self.run_bundle(self.spec())
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("no record", r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.out, "notes.txt")))

    def test_only_what_the_bundler_made_is_ever_replaced(self):
        def put(path, text):
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as f:
                f.write(text)

        self.assertEqual(self.run_bundle(self.spec()).returncode, 0)
        record = self.out + ".made.json"
        self.assertTrue(os.path.isfile(record))
        # names a release zip takes are no proof that the bundler wrote them
        mine = ["pak77_dir.vpk", "README.old.md", "previews/mine.png", "previews/mine.psd", "work/scene.blend"]
        for rel in ["pak77_dir.vpk", "previews/mine.png", "mine.psd", "work/scene.blend"]:
            put(os.path.join(self.out, rel), "mine")
            r = self.run_bundle(self.spec())
            self.assertNotEqual(r.returncode, 0, rel)
            self.assertIn(rel.split("/")[0], r.stderr)
            self.assertEqual(self.text(self.out, rel), "mine", rel)
            shutil.rmtree(os.path.join(self.out, "work")) if rel.startswith("work") else os.remove(os.path.join(self.out, rel))
        # a file it made and you changed is yours now
        put(os.path.join(self.out, "README.md"), "edited by hand")
        r = self.run_bundle(self.spec())
        self.assertIn("README.md has changed", r.stderr)
        self.assertEqual(self.text(self.out, "README.md"), "edited by hand")
        os.remove(os.path.join(self.out, "README.md"))
        # a file it made and you removed is no harm
        self.assertEqual(self.run_bundle(self.spec()).returncode, 0)
        # without the record nothing can be told apart: it says so and what to do
        os.remove(record)
        r = self.run_bundle(self.spec())
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("no record", r.stderr)
        self.assertIn("move it away", r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.out, "pak10_dir.vpk")))
        # a folder called .partial is not the bundler's to clear
        shutil.rmtree(self.out)
        put(os.path.join(self.out + ".partial", "keep.txt"), "mine")
        self.assertEqual(self.run_bundle(self.spec()).returncode, 0)
        self.assertEqual(self.text(self.out + ".partial", "keep.txt"), "mine")
        self.assertEqual([n for n in os.listdir(self.d) if ".partial-" in n or ".old-" in n], [])

    def test_a_spec_that_would_fail_halfway_is_refused_before_the_last_bundle_goes(self):
        self.assertEqual(self.run_bundle(self.spec()).returncode, 0)
        good = self.text(self.side)
        bad = self.spec()
        del bad["author"]
        for spec, why in ((bad, "needs author"),
                          (self.spec(mods=[dict(self.spec()["mods"][0], files=[{"name": "../escape.vpk", "src": self.pak}])]), "plain, unique name"),
                          (self.spec(readme="missing.md"), "does not exist"),
                          (self.spec(date="22/11/2026"), "YYYY-MM-DD"),
                          (self.spec(date="20261122"), "YYYY-MM-DD"),
                          (self.spec(date="1979-12-31"), "1980 to 2107"),
                          (self.spec(previews=[{"src": "shot.png", "out": "notes.json", "made": "game"}]), "an image")):
            r = self.run_bundle(spec)
            self.assertNotEqual(r.returncode, 0, why)
            self.assertIn(why, r.stderr)
            self.assertEqual(self.text(self.side), good, why)
            self.assertTrue(os.path.isfile(os.path.join(self.out, "pak10_dir.vpk")), why)
        self.assertFalse(os.path.exists(os.path.join(self.d, "escape.vpk")))

    def test_a_readme_that_describes_some_other_zip_is_refused(self):
        stale = (("Import mod-interchange.json in this folder.\n", "mod-interchange.json"),
                 ("Check SHA256SUMS.txt first.\n", "SHA256SUMS"),
                 ("Copy files/0000-test/pak10_dir.vpk into addons.\n", "files/0000-test/"),
                 ("Copy pak14_dir.vpk into addons.\n", "pak14_dir.vpk, which the release does not carry"),
                 ("Built for Deadlock build 6899.\n", "release is for build 6909"))
        for text, why in stale:
            spec = self.spec(game_build=6909)
            with open(os.path.join(self.spec_dir, "README.md"), "w", encoding="utf-8") as f:
                f.write("# Test\n\n" + text)
            r = self.run_bundle(spec)
            self.assertNotEqual(r.returncode, 0, why)
            self.assertIn(why, r.stderr)
            self.assertFalse(os.path.exists(self.out), why)
        spec = self.spec(game_build=6909)
        with open(os.path.join(self.spec_dir, "README.md"), "w", encoding="utf-8") as f:
            f.write("# Test\n\nCopy pak10_dir.vpk into addons. Any free number from pak01 to pak99 works.\n\nBuilt for Deadlock build 6909.\n")
        r = self.run_bundle(spec)
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)

    def readme(self, text):
        with open(os.path.join(self.spec_dir, "README.md"), "w", encoding="utf-8") as f:
            f.write("# Test\n\nCopy pak10_dir.vpk into addons.\n\n" + text)

    def test_the_build_and_the_version_are_said_once(self):
        s = self.spec(game_build=6965, warnings=["Built for Deadlock build {game_build}."], zip="Test_{release}",
                      out=os.path.join(self.d, "test-{release}"))
        s["mods"][0]["description"] = "For build {game_build}."
        self.readme("Built for Deadlock build {game_build}.\n\nVersion {release} (build {version}), {date}. `{ release }` stays.\n")
        r = self.run_bundle(s, "--zip")
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        with open(os.path.join(self.d, "Test_1.0.0.release.json"), encoding="utf-8") as f:
            facts = json.load(f)
        self.assertEqual((facts["warnings"], facts["folder"]), (["Built for Deadlock build 6965."], "test-1.0.0"))
        self.assertEqual(facts["components"][0]["description"], "For build 6965.")
        with zipfile.ZipFile(os.path.join(self.d, "Test_1.0.0.zip")) as z:
            for name in ("README.md", "README.txt"):
                text = z.read(f"Test_1.0.0/{name}").decode("utf-8")
                self.assertIn("Built for Deadlock build 6965.", text)
                self.assertIn("Version 1.0.0 (build b1), 2026-11-22.", text)
        # a text that asks for what the spec does not give
        s = self.spec()
        self.readme("Built for Deadlock build {game_build}.\n")
        r = self.run_bundle(s)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("the spec has no game_build", r.stderr)

    def test_a_text_that_names_another_build_is_refused(self):
        r = self.run_bundle(self.spec(game_build=6950, warnings=["Built for Deadlock build 6913."]))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("warning 'Built for Deadlock build 6913.': it says \"Deadlock build 6913\", and the release is for build 6950", r.stderr)
        for text in ("Version 1.0.0 (build b54), 2026-12-28, game build 6913.\n", "Tested in the sandbox on Deadlock\nbuild 6913.\n",
                     "Tested on Deadlock builds 6909, 6911 and 6913.\n"):
            s = self.spec(game_build=6950)
            self.readme(text)
            r = self.run_bundle(s)
            self.assertNotEqual(r.returncode, 0, text)
            self.assertIn("the release is for build 6950", r.stderr)
        s = self.spec(game_build=6950)
        self.readme("Version 0.9.0, 2026-12-01.\n")
        self.assertIn("it says Version 0.9.0, and this is 1.0.0", self.run_bundle(s).stderr)
        # the changelog's own section for this release, and not its history
        for log, ok in (("## 1.0.0 (build 6913)\n\n- First.\n", False), ("## 1.0.0\n\n- Tested on Deadlock build 6913.\n", False),
                        ("## 1.0.0 (build 6950)\n\n- New.\n\n## 0.9.0 (build 6913)\n\n- Tested on Deadlock build 6913.\n", True)):
            s = self.spec(game_build=6950)
            with open(os.path.join(self.spec_dir, "CHANGELOG.md"), "w", encoding="utf-8") as f:
                f.write(log)
            r = self.run_bundle(s)
            self.assertEqual(r.returncode == 0, ok, log + r.stderr)
            if not ok:
                self.assertIn("6913\", and the release is for build 6950", r.stderr)
                self.assertNotIn("{game_build}", r.stderr, "nothing is put into the changelog")
        # what a picture was taken on is history, and so is a list this build is in
        s = self.spec(game_build=6950)
        self.readme("Version 1.0.0, for a mod manager of\nVersion 2.0 or later. Tested on Deadlock builds 6913 and 6950. The screenshots are from Deadlock build 6899.\n\n- `previews/`: stills from the build 6899 pass.\n")
        r = self.run_bundle(s)
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_it_says_what_changed_since_the_last_release(self):
        scene_install.write_vpk(self.pak, {"particles/x.vpcf_c": b"ours", "sounds/old.vsnd_c": b"hum", "materials/a.vmat_c": b"kept"})
        r = self.run_bundle(self.spec(), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("no earlier release of test", r.stdout)
        first = {n: self.bytes(os.path.join(self.d, n)) for n in ("test-1.0.0.zip", "test-1.0.0.release.json")}
        scene_install.write_vpk(self.pak, {"particles/x.vpcf_c": b"OURS", "materials/a.vmat_c": b"kept", "models/a/b.vmdl_c": b"new", "models/a/walk.vnmclip_c": b"new"})
        self.assertEqual(self.run_bundle(self.spec(release="1.0.9"), "--zip").returncode, 0)
        r = self.run_bundle(self.spec(release="1.0.10", mods=[
            dict(self.spec()["mods"][0], files=[{"name": "pak12_dir.vpk", "src": self.pak}]),
            {"slug": "voice", "name": "Voice", "description": "v", "order": 1, "files": [{"name": "pak13_dir.vpk", "src": self.pak}]}],
            allowed_overlap=["particles/x.vpcf_c", "materials/a.vmat_c", "models/a/b.vmdl_c", "models/a/walk.vnmclip_c"], readme=None), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr)
        # 1.0.9 came before 1.0.10, and its pak is known by the mod it is, whatever number it has now
        self.assertIn("since 1.0.9 (test-1.0.9.zip):\n  pak12_dir.vpk: nothing changed\n  pak13_dir.vpk (Voice) is new", r.stdout.replace("\r", ""))
        r = self.run_bundle(self.spec(release="1.0.9"), "--zip")
        out = r.stdout.replace("\r", "")
        self.assertIn("since 1.0.0 (test-1.0.0.zip):", out)
        self.assertIn("pak10_dir.vpk: 1 different, 2 new, 1 gone; 1 the same", out)
        for line in ("models: 1 new: b.vmdl_c", "clips: 1 new: walk.vnmclip_c", "sounds: 1 gone: old.vsnd_c", "effects: 1 different: x.vpcf_c"):
            self.assertIn("\n    " + line, out)
        full = self.text(self.d, "test-1.0.9.changes.txt")
        for line in ("Test 1.0.9 against 1.0.0", "different particles/x.vpcf_c (different bytes", "gone      sounds/old.vsnd_c"):
            self.assertIn(line, full)
        self.assertEqual({n: self.bytes(os.path.join(self.d, n)) for n in first}, first, "the last release is only read")
        # a texture compiled again has another hash in its name, and is one texture all the same
        lines, more = bundle.changes_by_kind({"counts": {"same": 1, "recompiled": 0, "changed": 0, "only_a": 2, "only_b": 1}, "changes": [
            {"path": "materials/a_png_11aa22bb.vtex_c", "change": "only_a"}, {"path": "materials/a_png_33cc44d.vtex_c", "change": "only_b"},
            {"path": "materials/b_png_11aa22bb.vtex_c", "change": "only_a"}]})
        self.assertEqual(lines, ["1 different, 1 gone; 1 the same", "textures: 1 different, 1 gone: a_png.vtex_c, b_png.vtex_c"])
        self.assertIn("a_png_33cc44d.vtex_c (compiled under another name, a_png_11aa22bb.vtex_c before)", more[1])
        with zipfile.ZipFile(os.path.join(self.d, "test-1.0.9.zip")) as z:
            self.assertFalse([n for n in z.namelist() if "changes" in n])
        # a zip from before the facts were written beside it is known by its name; another mod's is not this one's
        os.remove(self.side)
        os.rename(os.path.join(self.d, "test-1.0.9.zip"), os.path.join(self.d, "other-1.0.9.zip"))
        with open(os.path.join(self.d, "other.release.json"), "w", encoding="utf-8") as f:
            json.dump({"slug": "other", "release": "1.0.8", "zip": {"name": "other-1.0.9.zip"}, "components": []}, f)
        r = self.run_bundle(self.spec(release="1.1.0"), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("since 1.0.10", r.stdout)
        for f in ("test-1.0.10.zip", "test-1.0.10.release.json"):
            os.remove(os.path.join(self.d, f))
        self.assertIn("since 1.0.0 (test-1.0.0.zip)", self.run_bundle(self.spec(release="1.1.0"), "--zip").stdout)

    def two_colours(self, **over):
        """A release a player picks one version of, each in a zip of its own."""
        mods = []
        for n, (slug, inside) in enumerate((("red", b"red"), ("blue", b"blue"))):
            pak = os.path.join(self.d, slug + ".vpk")
            scene_install.write_vpk(pak, {"particles/x.vpcf_c": inside})
            mods.append({"slug": slug, "name": slug.title(), "description": "d", "order": n, "zip": f"test-{slug}-{{release}}.zip",
                         "files": [{"name": "pak10_dir.vpk", "src": pak}]})
        return self.spec(**{"mods": mods, "choice": {"id": "colour", "label": "Colour", "of": ["red", "blue"], "default": "red"}, **over})

    def test_versions_a_player_picks_one_of_get_a_zip_each(self):
        r = self.run_bundle(self.two_colours(), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr)
        f = self.facts()
        self.assertEqual([(z["component"], z["name"]) for z in f["zips"]], [("red", "test-red-1.0.0.zip"), ("blue", "test-blue-1.0.0.zip")])
        self.assertNotIn("zip", f)
        self.assertEqual(f["choice"]["default"], "red")
        self.assertEqual([(c["id"], c["zip"], c["pak"]) for c in f["components"]],
                         [("red", "test-red-1.0.0.zip", "pak10_dir.vpk"), ("blue", "test-blue-1.0.0.zip", "pak10_dir.vpk")])
        inside = {}
        for z in f["zips"]:
            path, top = os.path.join(self.d, z["name"]), z["name"][:-4]
            self.assertEqual((hashlib.sha256(self.bytes(path)).hexdigest(), os.path.getsize(path)), (z["sha256"], z["size"]))
            with zipfile.ZipFile(path) as x:
                inside[z["component"]] = {n.removeprefix(top + "/"): x.read(n) for n in x.namelist()}
                self.assertTrue(all(n.startswith(top + "/") for n in x.namelist()))
        paks = {k: v.pop("pak10_dir.vpk") for k, v in inside.items()}
        self.assertEqual(sorted(inside["red"]), ["CHANGELOG.md", "README.md", "README.txt", "previews/01-shot.png"])
        self.assertEqual(inside["red"], inside["blue"], "the words and the pictures are the release's")
        self.assertEqual({k: hashlib.sha256(v).hexdigest() for k, v in paks.items()}, {c["id"]: c["sha256"] for c in f["components"]})
        again = [self.bytes(os.path.join(self.d, z["name"])) for z in f["zips"]]
        self.assertEqual(self.run_bundle(self.two_colours(), "--zip").returncode, 0)
        self.assertEqual([self.bytes(os.path.join(self.d, z["name"])) for z in f["zips"]], again)

        # each is compared with the same version of the last release, and a version that is new is said to be
        green = os.path.join(self.d, "green.vpk")
        scene_install.write_vpk(green, {"particles/x.vpcf_c": b"green"})
        spec = self.two_colours(release="1.0.1")
        spec["mods"].append(dict(spec["mods"][1], slug="green", name="Green", order=2, zip="test-green-{release}.zip", files=[{"name": "pak10_dir.vpk", "src": green}]))
        spec["choice"]["of"].append("green")
        scene_install.write_vpk(spec["mods"][1]["files"][0]["src"], {"particles/x.vpcf_c": b"navy"})
        r = self.run_bundle(spec, "--zip")
        out = r.stdout.replace("\r", "")
        self.assertIn("since 1.0.0 (test-red-1.0.0.zip):\n  pak10_dir.vpk: nothing changed", out)
        self.assertIn("since 1.0.0 (test-blue-1.0.0.zip):\n  pak10_dir.vpk: 1 different", out)
        self.assertIn("different particles/x.vpcf_c", self.text(self.d, "test-blue-1.0.1.changes.txt"))
        self.assertIn("new in this release: Green", out)

    def test_what_can_be_installed_together_still_has_to_fit_together(self):
        good = self.two_colours()
        plain = [{k: v for k, v in m.items() if k != "zip"} for m in good["mods"]]
        voice = {"slug": "voice", "name": "Voice", "description": "v", "order": 2, "optional": True, "zip": "test-voice.zip",
                 "files": [{"name": "pak10_dir.vpk", "src": self.pak}]}
        elsewhere = os.path.join(self.d, "voice.vpk")
        scene_install.write_vpk(elsewhere, {"sounds/v.vsnd_c": b"hi"})
        for over, says in (
                ({"choice": None}, "particles/x.vpcf_c is in both red/pak10_dir.vpk and blue/pak10_dir.vpk"),
                ({"mods": plain}, "two paks share a name, pak10_dir.vpk"),
                ({"mods": good["mods"] + [voice]}, "particles/x.vpcf_c is in both red/pak10_dir.vpk and voice/pak10_dir.vpk"),
                ({"mods": good["mods"] + [dict(voice, files=[{"name": "pak10_dir.vpk", "src": elsewhere}])]}, "two paks share a name"),
                ({"mods": [good["mods"][0], plain[1]]}, "mod blue: zip is the plain name"),
                ({"mods": [good["mods"][0], dict(good["mods"][1], zip="../blue.zip")]}, "mod blue: zip is the plain name"),
                ({"mods": [good["mods"][0], dict(good["mods"][1], zip="TEST-red-1.0.0.zip")]}, "one name but for capitals"),
                ({"choice": dict(good["choice"], default="green")}, "choice default must be one of red, blue")):
            r = self.run_bundle(self.two_colours(**over), "--zip")
            self.assertNotEqual(r.returncode, 0, says)
            self.assertIn(says, r.stderr)
            self.assertFalse(os.path.exists(self.out), says)
        # an extra beside the choice, under its own number, is one more download
        r = self.run_bundle(self.two_colours(mods=good["mods"] + [dict(voice, files=[{"name": "pak11_dir.vpk", "src": elsewhere}])]), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual([z["name"] for z in self.facts()["zips"]], ["test-red-1.0.0.zip", "test-blue-1.0.0.zip", "test-voice.zip"])
        # and versions under different pak numbers can share one zip
        plain[1]["files"] = [dict(plain[1]["files"][0], name="pak11_dir.vpk")]
        r = self.run_bundle(self.two_colours(mods=plain), "--zip")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual((self.facts()["zip"]["name"], self.facts()["choice"]["of"]), ("test-1.0.0.zip", ["red", "blue"]))

    def divine_spec(self, **over):
        from PIL import Image
        for name, size in (("wide.png", (2560, 1440)), ("tall.png", (1000, 1800)), ("big.png", (3840, 2160))):
            Image.new("RGB", size, (200, 120, 40)).save(os.path.join(self.spec_dir, name))
        with open(os.path.join(self.spec_dir, "divine.md"), "w", encoding="utf-8") as f:
            f.write("# Test\n\nA skin.\n")
        d = {"out": os.path.join(self.d, "divine"), "title": "Test Lash", "short": "A skin.", "description": "divine.md",
             "thumbnail": {"src": "tall.png"},
             "gallery": [{"src": "big.png", "kind": "game", "out": "front"}, {"src": "wide.png", "kind": "game"},
                         {"src": "tall.png", "kind": "render", "caption": "A render"}],
             "ai": {"art": "mostly", "models": "partly", "page": "helped", "tools": ["claude"]}}
        d.update(over)
        return self.spec(divine=d)

    def test_a_pak_that_does_not_read_is_named_and_nothing_is_built(self):
        s = self.spec()
        for body in (b"", b"not a pak at all, only text"):
            with open(self.pak, "wb") as f:
                f.write(body)
            r = self.run_bundle(s)
            self.assertEqual(r.returncode, 1, r.stderr)
            self.assertIn("pak10_dir.vpk", r.stderr)
            self.assertNotIn("Traceback", r.stderr)
            self.assertFalse(os.path.exists(self.out))

    def test_the_line_new_leaves_to_be_filled_in_never_ships(self):
        s = self.spec()
        with open(os.path.join(self.spec_dir, "README.md"), "w", encoding="utf-8") as f:
            f.write("# Test\n\nA hero skin for Lash. (Say what it is, in a few plain sentences.)\n")
        r = self.run_bundle(s)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("left to be filled in", r.stderr)
        with open(os.path.join(TOOLS, "..", "crates", "magician", "src", "newcmd.rs"), encoding="utf-8") as f:
            self.assertIn(bundle.TEMPLATE_LINE, f.read(), "the template's own words")

    def test_only_an_error_nobody_accepted_stops_a_bundle(self):
        find = lambda sev, allowed: {"code": "M020", "path": "a.vmat_c", "message": "damaged", "severity": sev, "allowed": allowed}
        self.assertEqual(bundle.lint_errors({"findings": [find("warn", False), find("error", True)]}), [])
        self.assertEqual(bundle.lint_errors({"findings": [find("error", False)]}), ["M020 a.vmat_c: damaged"])

    def test_the_divine_kit_names_the_release_zip_and_makes_none_of_its_own(self):
        from PIL import Image
        r = self.run_bundle(self.divine_spec(thumbnail={"src": "big.png"}), "--target", "divine")
        self.assertNotEqual(r.returncode, 0, "no release zip yet")
        self.assertIn("build the release zip first", r.stderr)
        self.assertEqual(self.run_bundle(self.divine_spec(thumbnail={"src": "big.png"}), "--zip").returncode, 0)
        r = self.run_bundle(self.divine_spec(thumbnail={"src": "big.png"}), "--target", "divine")
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        kit = os.path.join(self.d, "divine")
        self.assertEqual(sorted(os.listdir(kit)), ["SHA256SUMS.txt", "description.md", "gallery", "listing.txt", "thumbnail.jpg"],
                         "page fields only: the upload is the release zip")
        with Image.open(os.path.join(kit, "thumbnail.jpg")) as im:
            self.assertEqual(im.size, (1920, 1080))
        self.assertEqual(sorted(os.listdir(os.path.join(kit, "gallery"))), ["01-front.jpg", "02-wide.jpg", "03-tall.jpg"])
        listing = self.text(kit, "listing.txt")
        for line in ("Mod name: Test Lash", "Art: Mostly AI-made", "Models: Partly AI-made", "Voice: No AI",
                     "AI tools: Claude", "Is this mod NSFW (18+)? No", "render, say so in its caption): A render",
                     "Upload: test-1.0.0.zip", self.facts()["zip"]["sha256"]):
            self.assertIn(line, listing)
        first = self.text(kit, "SHA256SUMS.txt")
        r = self.run_bundle(self.divine_spec(thumbnail={"src": "big.png"}), "--target", "divine")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.text(kit, "SHA256SUMS.txt"), first, "the same inputs, the same kit")
        # a zip built from other paks than the spec now names is not the upload
        scene_install.write_vpk(self.pak, {"particles/x.vpcf_c": b"newer"})
        r = self.run_bundle(self.divine_spec(thumbnail={"src": "big.png"}), "--target", "divine")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("other paks", r.stderr)

    def test_the_thumbnail_is_cropped_to_16_9_and_refused_when_too_small(self):
        from PIL import Image
        self.assertEqual(self.run_bundle(self.divine_spec(), "--zip").returncode, 0)
        r = self.run_bundle(self.divine_spec(), "--target", "divine")     # 1000x1800 -> 1000x562
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        with Image.open(os.path.join(self.d, "divine", "thumbnail.jpg")) as im:
            self.assertEqual(im.size, (1000, 562))
        r = self.run_bundle(self.divine_spec(thumbnail={"src": "tall.png", "crop": [0, 0, 800, 800]}), "--target", "divine")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("at least 960x540", r.stderr)

    def test_divine_refuses_what_its_form_or_review_would(self):
        g = self.divine_spec()["divine"]["gallery"]
        for over, why in (({"gallery": [g[0], g[2]]}, "at least two in-game"),
                          ({"ai": {"art": "lots"}}, "divine ai art"),
                          ({"ai": {"art": "mostly"}}, "needs the tools"),
                          ({"ai": {"art": "partly", "tools": ["other"]}}, "tools_other"),
                          ({"changelog": [{"tag": "new", "text": "x"}]}, "divine changelog")):
            r = self.run_bundle(self.divine_spec(**over), "--target", "divine")
            self.assertNotEqual(r.returncode, 0, why)
            self.assertIn(why, r.stderr)
        self.assertFalse(os.path.exists(os.path.join(self.d, "divine")))
        self.assertEqual(self.run_bundle(self.divine_spec(), "--zip").returncode, 0)
        os.makedirs(os.path.join(self.d, "divine"))
        with open(os.path.join(self.d, "divine", "notes.txt"), "w") as f:
            f.write("mine")
        r = self.run_bundle(self.divine_spec(), "--target", "divine")
        self.assertIn("no record", r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.d, "divine", "notes.txt")))
        r = self.run_bundle(self.spec(), "--target", "gamebanana")
        self.assertIn("--target gamebanana", r.stderr)

    def test_a_flag_without_its_value_is_an_error(self):
        r = self.run_bundle(self.spec(), "--out")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("--out needs a value", r.stderr)


if __name__ == "__main__":
    if not os.path.isfile(EXE):
        print(f"skipped: no magician at {EXE} (cargo build --release)")
        sys.exit(0)
    unittest.main()
