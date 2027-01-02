#!/usr/bin/env python3
"""Starts the MCP server, lists the tools, calls `rules`, `doctor`, `policy`, `lint`, `grade`, `check`, `patchday`, `ls`,
`install_status`, `csdk` and `material`, checks the JSON. A second server, on a small made-up game folder, calls `refs`,
`diff`, `init`, `check` on a pak, `verify`, `dump`, `cloth`, `heroes` and `headless_check`.

    python mcp/test_server.py [path\to\small\pakNN_dir.vpk]

Without a pak (argument or MAGICIAN_TEST_PAK) it packs a one-file pak of its own with `magician pack`. Linting needs
the game installed; without it the lint, grade, check and patchday checks are skipped and the rest still runs. Standard library only. Exit 0 when every check passes.
"""
import contextlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
EXPECTED = {"rules", "lint", "mesh", "cloth", "grade", "release", "build", "install_status", "refs", "ls", "dump", "verify",
            "drift", "patchday", "policy", "check", "doctor", "csdk", "material", "changes", "diff", "init", "heroes",
            "headless_check", "new", "footprint", "pack", "unpack", "scan", "kv", "textures", "rubric", "expr", "project", "inspect", "scene_check"}
FORBIDDEN = {"install", "uninstall", "launch"}

failures = []
SCRATCH = tempfile.mkdtemp(prefix="magician-mcp-test-")   # every folder made here, removed at the end


def folder(prefix):
    return tempfile.mkdtemp(prefix=prefix, dir=SCRATCH)


def check(cond, what):
    print(("ok    " if cond else "FAIL  ") + what)
    if not cond:
        failures.append(what)


class Client:
    def __init__(self, env=None):
        self.p = subprocess.Popen([sys.executable, "-I", os.path.join(HERE, "server.py")], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8",
                                  env=dict(os.environ, **(env or {})))
        self.n = 0

    def send(self, method, params=None, notify=False):
        msg = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        if not notify:
            self.n += 1
            msg["id"] = self.n
        self.p.stdin.write(json.dumps(msg) + "\n")
        self.p.stdin.flush()
        if notify:
            return None
        resp = json.loads(self.p.stdout.readline())
        assert resp.get("id") == self.n, resp
        return resp

    def call(self, name, args):
        return self.send("tools/call", {"name": name, "arguments": args})

    def close(self):
        self.p.stdin.close()
        self.p.wait(timeout=10)


def binary():
    sys.path.insert(0, HERE)
    import server   # the binary the server itself would run: MAGICIAN_BIN, else the newest release build cargo made
    return server.find_binary()


def game_found():
    """Does the CLI find the game? (`magician paths` prints `game<TAB>-` when it does not)"""
    try:
        out = subprocess.run([binary(), "paths"], capture_output=True, text=True, timeout=60).stdout
    except OSError:
        return False
    return not any(l.startswith("game\t-") for l in out.splitlines())


def synthetic_pak():
    """A one-file pak packed by the release binary, or None when it cannot be built."""
    exe = binary()
    d = folder("pak-")
    src = os.path.join(d, "src", "materials", "magician_test")
    os.makedirs(src)
    with open(os.path.join(src, "readme.txt"), "w") as f:
        f.write("synthetic file for mcp/test_server.py\n")
    pak = os.path.join(d, "pak99_dir.vpk")
    try:
        subprocess.run([exe, "pack", os.path.join(d, "src"), pak], capture_output=True, timeout=300)
    except OSError:
        return None
    return pak if os.path.isfile(pak) else None


def fake_game_tools():
    """The tools that need a game, on a made-up one: a folder with a build number and two one-file paks."""
    exe = binary()
    d = folder("game-")
    env = dict(os.environ, DEADLOCK_GAME=os.path.join(d, "game"), MAGICIAN_REFERENCE=os.path.join(d, "reference"),
               MAGICIAN_CONFIG=os.path.join(d, "config.txt"), MAGICIAN_NO_CACHE="1")

    def pak(name, files):
        src = os.path.join(d, "src-" + name.replace(os.sep, "-"))
        for rel, data in files.items():
            os.makedirs(os.path.dirname(os.path.join(src, rel)), exist_ok=True)
            with open(os.path.join(src, rel), "wb") as f:
                f.write(data)
        out = os.path.join(d, name)
        os.makedirs(os.path.dirname(out), exist_ok=True)
        subprocess.run([exe, "pack", src, out], capture_output=True, timeout=300, env=env)
        return out

    for side in ("citadel", "core"):
        pak(os.path.join("game", side, "pak01_dir.vpk"), {"materials/%s.txt" % side: b"valve"})
    with open(os.path.join(d, "game", "citadel", "steam.inf"), "w") as f:
        f.write("ClientVersion=1234\n")
    one = pak(os.path.join("mod", "pak10_dir.vpk"), {"materials/mine/a.txt": b"one"})
    two = pak(os.path.join("other", "pak10_dir.vpk"), {"materials/mine/a.txt": b"two"})
    c = Client(env)
    c.send("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})

    def doc(name, args, schema):
        r = c.call(name, args)["result"]
        got = r["structuredContent"]
        check(r["isError"] is False and got.get("schema") == schema, "%s: %s (%s)" % (name, schema, got.get("error", "ok")))
        return got

    got = doc("diff", {"a": one, "b": two}, "magician.diff/1")
    check(got.get("ok") is False and got["counts"]["changed"] == 1, "diff: one file differs")
    got = doc("changes", {"file": one}, "magician.changes/1")
    check(got.get("ok") is True and got["files"] == [], "changes: a pak that replaces nothing it reads")
    got = doc("ls", {"vpk": one}, "magician.ls/1")
    check(got.get("total") == 1 and got["returned"] == 1, "ls: the counts")
    out = os.path.join(d, "made")
    got = doc("init", {"sources": [one], "out": out}, "magician.init/1")
    check(os.path.isfile(os.path.join(out, "mod.toml")) and got.get("paks"), "init: a mod.toml and its pak in `out`")
    addons = os.path.join(d, "game", "citadel", "addons")
    r = c.call("init", {"sources": [one], "out": addons})["result"]
    check(r["isError"] is True and "game's folder" in r["structuredContent"]["error"], "init: never into the game's folder")
    check(not os.path.exists(addons), "init: nothing written there")
    got = doc("check", {"mod": one, "light": True}, "magician.check/1")
    check(got.get("drafted", {}).get("paks") == [os.path.abspath(one)], "check: a pak with no mod.toml")
    check(os.listdir(os.path.dirname(one)) == ["pak10_dir.vpk"], "check: nothing written beside the pak")
    got = doc("check", {"mod": os.path.dirname(two), "light": True}, "magician.check/1")
    check(len(got.get("drafted", {}).get("paks", [])) == 1, "check: a folder of paks")
    # a misspelt argument, a wrong kind of value and a count below one stop the call before anything runs
    for name, args, why in [("lint", {"vpk": one, "polcy": "x"}, "no argument 'polcy'"), ("lint", {"vpk": one, "deep": "yes"}, "deep must be a boolean"),
                            ("ls", {"vpk": one, "limit": -1}, "limit must be 1 or more"), ("ls", {"vpk": one, "limit": True}, "limit must be an integer"),
                            ("mesh", {"vpk": one, "model": "m", "against": "me"}, "against must be one of"), ("grade", {"vpks": [one, 3]}, "vpks item 2 must be a string")]:
        r = c.call(name, args)["result"]
        check(r["isError"] is True and why in r["structuredContent"]["error"], "%s: %s (%s)" % (name, why, r["structuredContent"].get("error")))
    check(c.call("ls", {"vpk": one, "prefix": None})["result"]["isError"] is False, "ls: an argument given as null is one not given")
    # pack and unpack hand back structured JSON and the same files, and neither writes into the game's folder
    packed, loose = os.path.join(d, "packed", "pak11_dir.vpk"), os.path.join(d, "loose")
    got = doc("pack", {"sources": [os.path.dirname(os.path.dirname(os.path.dirname(os.path.join(d, "src-mod-pak10_dir.vpk", "materials", "mine", "a.txt"))))], "out": packed}, "magician.pack/1")
    check(os.path.isfile(packed) and got.get("files") == 1 and got.get("ok") is True and got.get("lint", {}).get("schema") == "magician.lint/1", "pack: a pak and its lint JSON")
    got = doc("unpack", {"vpk": packed, "out": loose}, "magician.unpack/1")
    check(got.get("files") == 1 and got.get("ok") is True and got.get("damaged") == [] and os.path.isfile(os.path.join(loose, "materials", "mine", "a.txt")), "unpack: the files at their paths")
    for name, args in [("pack", {"sources": loose, "out": os.path.join(addons, "pak11_dir.vpk")}), ("unpack", {"vpk": packed, "out": os.path.join(addons, "x")}),
                       ("build", {"addon": "x", "out": os.path.join(addons, "pak11_dir.vpk")}), ("new", {"hero": "lash", "dir": addons})]:
        r = c.call(name, args)["result"]
        check(r["isError"] is True and "game's folder" in r["structuredContent"]["error"] and not os.path.exists(addons), "%s: never into the game's folder" % name)
    check(doc("scan", {"vpk": packed}, "magician.scan/1").get("ok") is not None, "scan: the document")
    doc("textures", {"vpk": packed}, "magician.textures/1")
    check(len(json.dumps(doc("rubric", {}, "magician.rubric/1"))) > 1000, "rubric: the criteria")
    got = doc("kv", {"vpk": packed, "prefix": "materials/", "key": "x"}, "magician.kv/1")
    check(got.get("ok") is True and got.get("values") == [] and got.get("hits") == 0, "kv: structured JSON")
    r = c.call("new", {"hero": "nobody", "dir": folder("new-")})["result"]
    check(r["isError"] is True and "stopped (exit" in r["structuredContent"].get("error", ""), "new: stops with a reason from magician.error/1")
    got = doc("verify", {"vpk": one, "key": "test"}, "magician.verify/1")
    check(got.get("textures") == 0 and "results" not in got, "verify: the summary")
    for name, args in [("refs", {"vpk": one, "path": "materials/none.vmat_c"}), ("dump", {"vpk": one, "path": "no/such"}),
                       ("cloth", {"vpk": one, "model": "no.vmdl_c"}), ("heroes", {}), ("headless_check", {"targets": [one]})]:
        # a made-up game has no hero table and no server: each says why it stopped, from the CLI's own error document
        r = c.call(name, args)["result"]
        got = r["structuredContent"]
        check(r["isError"] is True and "stopped (exit" in got.get("error", ""), "%s: stops with a reason (%s)" % (name, got.get("error", got.get("schema"))))
    c.close()


def server_itself():
    """What a real binary won't do on demand: warn on stderr, take an argument of several lines, fail to start."""
    sys.path.insert(0, HERE)
    import server
    saved = (server.subprocess.Popen, server.find_binary, server.LOG_DIR, server.time.strftime, server.tmp_json)

    class Run:
        def __init__(self, argv, stdout, stderr, **_):
            stderr = stdout if stderr == subprocess.STDOUT else stderr
            stderr.write(b"warning: something on stderr\n")
            stdout.write(b'{"schema": "magician.rules/1", "rules": [{"code": "M001"}]}\n')

        def wait(self, timeout=None):
            return 0

    def cannot_start(*a, **k):
        raise OSError("cannot start")
    try:
        server.subprocess.Popen, server.find_binary, server.LOG_DIR = Run, lambda: sys.executable, folder("logs-")
        server.time.strftime = lambda fmt: "20260101-000000"   # two calls in one second
        r = server.call_tool("rules", {})
        check(r["isError"] is False and r["structuredContent"]["count"] == 1, "rules: a warning on stderr is not part of the JSON")
        first, second = (server.run_magician("rules", ["rules"]) for _ in range(2))
        check(first["log"] != second["log"], "two calls in one second keep a log each")
        r = server.run_magician("kv", ["kv", "a\nleaked echo"])
        check("leaked echo" not in r["text"] and r["text"].startswith("warning:"), "the command echo is not the output (%r)" % r["text"][:40])
        for bad in (["not", "an", "object"], "x", 0):
            r = server.call_tool("rules", bad)
            check(r["isError"] is True and "arguments must be an object" in r["structuredContent"]["error"], "arguments %r are refused" % (bad,))
        check(server.call_tool("rules", None)["isError"] is False, "no arguments at all is an empty object")
        made = []
        server.tmp_json = lambda: made.append(saved[4]()) or made[-1]
        server.subprocess.Popen = cannot_start
        r = server.call_tool("mesh", {"vpk": os.path.abspath(__file__), "model": "m.vmdl_c"})
        check(r["isError"] is True and len(made) == 1 and not os.path.exists(made[0]), "mesh: its temporary file goes however the run ends")
        for msg in ({"jsonrpc": "2.0", "method": "ping"}, {"jsonrpc": "2.0", "method": "tools/list"},
                    {"jsonrpc": "2.0", "method": "ping", "params": 3}, {"jsonrpc": "2.0", "method": "no/such"}):
            said = io.StringIO()
            with contextlib.redirect_stdout(said):
                server.handle(msg)
            check(said.getvalue() == "", "a notification is never answered: %s" % json.dumps(msg))
    finally:
        server.subprocess.Popen, server.find_binary, server.LOG_DIR, server.time.strftime, server.tmp_json = saved


def main():
    server_itself()
    pak = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("MAGICIAN_TEST_PAK") or synthetic_pak() or ""
    c = Client()
    r = c.send("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}})
    cargo = os.path.join(os.path.dirname(HERE), "Cargo.toml")
    want_ver = None
    if os.path.isfile(cargo):
        import re
        m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', open(cargo, encoding="utf-8").read())
        want_ver = m.group(1) if m else None
    got_ver = r["result"]["serverInfo"].get("version")
    check(r["result"]["serverInfo"]["name"] == "magician" and "tools" in r["result"]["capabilities"]
          and (want_ver is None or got_ver == want_ver),
          "initialize (version %s%s)" % (got_ver, f", Cargo.toml {want_ver}" if want_ver else ""))
    c.send("notifications/initialized", notify=True)
    check(c.send("ping")["result"] == {}, "ping")

    tools = c.send("tools/list")["result"]["tools"]
    names = {t["name"] for t in tools}
    check(names == EXPECTED, "tools/list has exactly %s" % sorted(EXPECTED))
    check(not (names & FORBIDDEN), "no install/uninstall/launch tool is exposed")
    check(all(t["inputSchema"]["type"] == "object" and t["description"] for t in tools), "every tool has a schema and description")

    r = c.call("rules", {})["result"]
    d = r["structuredContent"]
    check(r["isError"] is False and d["count"] > 50 and len(d["rules"]) == d["count"], "rules: %d rules" % d["count"])
    shape = {"code", "name", "severity", "fair_play", "in_game"}
    # with the game found, each rule also carries its record on the installed build
    check(d["schema"] == "magician.rules/1" and set(d["rules"][0]) in (shape, shape | {"corpus", "witness"}), "rules: schema and object shape")
    check(any(x["code"] == "M129" and x["severity"] == "error" for x in d["rules"]), "rules: M129 is an error")
    check(json.loads(r["content"][0]["text"]) == d, "rules: text content equals structuredContent")

    if os.path.isfile(pak) and game_found():
        r = c.call("lint", {"vpk": pak})["result"]
        d = r["structuredContent"]
        check(r["isError"] is False, "lint: ran")
        check({"vpk", "build", "depth", "counts", "findings", "stale_allowances", "ok", "run"} <= set(d), "lint: top-level keys")
        check(set(d["counts"]) == {"errors", "warnings", "notes", "allowed", "stale"}, "lint: counts keys")
        check(d["depth"] == "light" and isinstance(d["build"], str) and os.path.isfile(d["run"]["log"]), "lint: depth, build, log path")
        check(d["schema"] == "magician.lint/1" and d["run"]["meaning"] in ("clean", "broken"), "lint: schema and exit meaning")
        check(isinstance(d["findings"], list) and all({"code", "name", "severity", "path", "message", "allowed"} <= set(f) for f in d["findings"]),
              "lint: findings are objects (%d)" % len(d["findings"]))
        check(d["ok"] == (d["counts"]["errors"] == 0), "lint: ok matches error count")
        r = c.call("lint", {"vpk": pak, "deep": True})["result"]
        check(r["structuredContent"]["depth"] == "deep", "lint deep: depth deep")
        # the grade record of a pak that touches nothing of the hero: not graded, said so, never a made-up description
        r = c.call("grade", {"vpk": pak, "hero": "lash"})["result"]
        d = r["structuredContent"]
        check(r["isError"] is False and d.get("schema") == "magician.grade/3", "grade: the record (%s)" % d.get("error", "ok"))
        check(d.get("label", "").startswith("not graded"), "grade: a pak with nothing of the hero is not graded (%s)" % d.get("label"))
        check({"broken", "description", "identity", "fair_play", "freshness", "rights", "release_gate", "policy", "label"} <= set(d) and "depth" not in d, "grade: record keys")
        check(d.get("release_gate", {}).get("pass") is False and d.get("ok") is False, "grade: the gate blocks an unproven, unreviewed mod")
        # check on a mod folder whose mod.toml names the pak: one verdict, the steps behind it
        m = folder("mod-")
        with open(os.path.join(m, "mod.toml"), "w") as f:
            f.write('[mod]\nslug = "mcp-probe"\npaks = ["%s"]\n' % os.path.abspath(pak).replace("\\", "/"))
        r = c.call("check", {"mod": m, "light": True})["result"]
        d = r["structuredContent"]
        check(r["isError"] is False and d.get("schema") == "magician.check/1" and d.get("verdict") in ("ok", "re-prove", "broken"),
              "check: one verdict (%s)" % d.get("verdict", d.get("error")))
        check([x["step"] for x in d.get("steps", [])][:2] == ["lint", "grade"] and d.get("ok") == (d.get("verdict") == "ok"), "check: the steps behind it")
        r = c.call("patchday", {})["result"]
        d = r["structuredContent"]
        check(r["isError"] is False and d.get("schema") == "magician.patchday/1" and d["verdict"]["state"] in ("clear", "re-prove", "broken"),
              "patchday: the report (%s)" % d.get("verdict", d.get("error")))
    elif os.path.isfile(pak):
        print("skip  lint: Deadlock not found (magician paths)")
    if os.path.isfile(pak):
        r = c.call("ls", {"vpk": pak})["result"]["structuredContent"]
        check(r["total"] >= 1 and {"vpk", "path", "crc", "size"} == set(r["files"][0]), "ls: files")
    else:
        print("skip  lint/ls: no pak (%s)" % (pak or "magician pack failed"))

    r = c.call("doctor", {})["result"]
    d = r["structuredContent"]
    check(d.get("schema") == "magician.doctor/1" and isinstance(d.get("checks"), list) and d["checks"]
          and all({"name", "state", "detail"} <= set(x) for x in d["checks"]) and d.get("ok") == (d.get("failing") == 0),
          "doctor: one check per part (%d)" % len(d.get("checks") or []))

    # the ledger as the CLI's own document, nothing read from its text
    r = c.call("install_status", {})["result"]
    d = r["structuredContent"]
    if r["isError"]:
        check("game" in d.get("error", "").lower() or "steam" in d.get("error", "").lower(), "install_status: without a game, an error that says so (%s)" % d.get("error"))
    else:
        check(d.get("schema") == "magician.install-status/1" and isinstance(d.get("paks"), list) and "shared_paths" in d, "install_status: the ledger document")
    r = c.call("csdk", {})["result"]
    d = r["structuredContent"]
    check((r["isError"] and "CSDK" in d.get("error", "")) or d.get("schema") == "magician.csdk/1", "csdk: the kit, or why there is none (%s)" % d.get("error", "ok"))
    r = c.call("material", {"action": "export", "material": "x.vmat"})["result"]
    check(r["isError"] is True and "action must be one of" in r["structuredContent"]["error"], "material: export, which writes, is not reachable")
    r = c.call("material", {"action": "inspect", "material": os.path.join(tempfile.gettempdir(), "magician-no-such.vmat_c")})["result"]
    check(r["isError"] is True and "no such file" in r["structuredContent"]["error"], "material: a missing file is an error")
    if os.path.isfile(pak):
        r = c.call("material", {"action": "verify", "addon": os.path.abspath(pak)})["result"]
        check(r["isError"] is True and "is a pak" in r["structuredContent"]["error"], "material: a pak given as an addon says so (%s)" % r["structuredContent"].get("error"))

    r = c.call("expr", {"expression": "return 4*sin(2*time())+5;"})["result"]
    d = r["structuredContent"]
    check(r["isError"] is False and d["schema"] == "magician.expr/1" and d["ok"] and d["expressions"][0]["range"] == [1, 9], "expr: a range, proved")
    d = c.call("expr", {"expression": "-1/$AmmoPercent"})["result"]["structuredContent"]
    check(d.get("ok") is False and any("divide by zero" in w for w in d["expressions"][0]["wrong"]), "expr: a mistake is named, and a leading minus is no option")
    r = c.call("expr", {})["result"]
    check(r["isError"] is True and "either expression or material" in r["structuredContent"]["error"], "expr: one of the two")
    r = c.call("scene_check", {"patch": os.path.join(tempfile.gettempdir(), "magician-no-such-patch")})["result"]
    check(r["isError"] is True and "no such file" in r["structuredContent"]["error"], "scene_check: a missing patch is an error")
    r = c.call("project", {"mod": os.path.join(tempfile.gettempdir(), "magician-no-such.toml")})["result"]
    check(r["isError"] is True and "no such file" in r["structuredContent"]["error"], "project: a missing mod.toml is an error")
    r = c.call("inspect", {"mod": os.path.join(tempfile.gettempdir(), "magician-no-such.toml")})["result"]
    check(r["isError"] is True and "no such file" in r["structuredContent"]["error"], "inspect: a missing mod.toml is an error")

    r = c.call("policy", {})["result"]
    d = r["structuredContent"]
    check(r["isError"] is False and len(d["policy"]["fingerprint"] or "") == 64 and len(d["entries"]) > 50, "policy: %d values and a fingerprint" % len(d["entries"]))
    check(any(e["key"] == "fair_play.hitbox_egregious_units" and e["value"] == "18" for e in d["entries"]), "policy: the M129 line")
    bad = os.path.join(folder("policy-"), "bad.toml")
    with open(bad, "w") as f:
        f.write("[fair_play]\nhitbox_units = 3\n")
    r = c.call("policy", {"policy": bad})["result"]
    check(r["isError"] is True and "unknown key fair_play.hitbox_units" in r["structuredContent"]["error"], "policy: a bad file is an error naming the key")

    r = c.call("lint", {"vpk": r"C:\no\such.vpk"})["result"]
    check(r["isError"] is True and "no such file" in r["structuredContent"]["error"], "lint: missing file is an error result")
    r = c.call("lint", {"vpk": "--deep"})["result"]
    check(r["isError"] is True, "flag-looking argument refused")
    r = c.send("tools/call", {"name": "install", "arguments": {}})
    check("error" in r and r["error"]["code"] == -32602, "unknown tool 'install' is a protocol error")
    check(c.send("nope")["error"]["code"] == -32601, "unknown method")

    # requests that make no sense are error replies, and the server keeps serving after each
    def raw(line):
        c.p.stdin.buffer.write(line if isinstance(line, bytes) else line.encode("utf-8"))
        c.p.stdin.buffer.write(b"\n")
        c.p.stdin.flush()
        return json.loads(c.p.stdout.readline())
    for line, code, what in [
        ('{"jsonrpc":"2.0","id":91,"method":"tools/call","params":"x"}', -32602, "params that are not an object"),
        ('{"jsonrpc":"2.0","id":92,"method":"tools/call","params":[1]}', -32602, "params that are a list"),
        ('{"jsonrpc":"2.0","id":93,"method":"tools/call","params":{"name":[]}}', -32602, "a tool name that is a list"),
        ('{"jsonrpc":"2.0","id":94,"method":"tools/call","params":{"name":{"a":1}}}', -32602, "a tool name that is an object"),
        (b"\xff\xfe not utf-8 at all", -32700, "a line that is not UTF-8"),
        ("[]", -32600, "an empty batch"),
        ('{"jsonrpc":"2.0"}', -32600, "no method and no id"),
        ('{"params":{}}', -32600, "only params"),
        ('{"jsonrpc":"2.0","method":123}', -32600, "a method that is a number"),
    ]:
        r = raw(line)
        check(r.get("error", {}).get("code") == code, "%s: error %s (%s)" % (what, code, r.get("error")))
    check(c.send("ping")["result"] == {}, "the server is still serving")
    for t in ["inf", 1e999, -5, True, 10 ** 12]:
        r = c.call("rules", {"timeout": t})["result"]
        check(r["isError"] is True and "timeout must be" in r["structuredContent"]["error"], "timeout %r is refused before anything runs" % (t,))
    r = c.call("mesh", {"vpk": os.path.abspath(__file__), "model": "m.vmdl_c", "with": "abc"})["result"]
    check(r["isError"] is True and "a b c" not in json.dumps(r), "mesh: `with` is a list of strings, not characters")
    r = c.call("cloth", {"vpk": pak, "model": "no.vmdl_c", "zeta": 0.35})["result"]
    check("KeyError" not in json.dumps(r), "cloth: numeric zeta is accepted by schema validation")
    for bad_z in (True, "0.35", 10 ** 400):
        r = c.call("cloth", {"vpk": pak, "model": "no.vmdl_c", "zeta": bad_z})["result"]
        check(r["isError"] is True and "zeta must be a number" in r["structuredContent"]["error"],
              "cloth: invalid zeta %r is refused" % (bad_z,))
    c.close()

    # a relative path means the server's working folder, not the repository the binary runs in
    if os.path.isfile(pak):
        here = os.getcwd()
        os.chdir(os.path.dirname(os.path.abspath(pak)))
        try:
            rel = Client()
            rel.send("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}})
            r = rel.call("ls", {"vpk": os.path.basename(pak)})["result"]
            check(r["isError"] is False and r["structuredContent"]["total"] >= 1, "ls: a path relative to the server's folder is that file (%s)" % r["structuredContent"].get("error", "ok"))
            rel.close()
        finally:
            os.chdir(here)
    fake_game_tools()
    print("\n%s" % ("ALL PASSED" if not failures else "%d FAILED" % len(failures)))
    return 1 if failures else 0


if __name__ == "__main__":
    try:
        code = main()
    finally:
        shutil.rmtree(SCRATCH, ignore_errors=True)
    sys.exit(code)
