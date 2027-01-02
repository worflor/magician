#!/usr/bin/env python3
"""Magician MCP server: the Deadlock mod toolkit as structured tools over stdio.

Python standard library only. Speaks MCP (JSON-RPC 2.0, one JSON message per line on stdin/stdout):
initialize, ping, tools/list, tools/call. Every tool runs the magician release binary as a subprocess with a
timeout; output goes to a log file whose path is returned, so nothing blocks forever and nothing is lost.

Safety: install, uninstall and anything that launches the game's client are not exposed. Only the sub-commands in
ALLOWED_SUBCOMMANDS can be run at all. headless_check runs the game's own server, with no window, from a private folder
of its own; it is the one `headless` form here.

Every tool runs with --json and its one JSON document is read from stdout; nothing here parses human text.
"""
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
LOG_DIR = os.environ.get("MAGICIAN_MCP_LOGS") or os.path.join(HERE, "logs")
SERVER_INFO = {"name": "magician", "version": "0.15.0"}
SUPPORTED_PROTOCOLS = ["2025-06-18", "2025-03-26", "2024-11-05"]

# Never install, uninstall, launch or write into the game from here.
ALLOWED_SUBCOMMANDS = {
    "lint", "mesh", "cloth", "grade", "release", "build", "ls", "refs", "dump", "verify", "rules",
    "drift", "patchday", "policy", "check", "doctor", "csdk", "diff", "init", "heroes", "paths",
    "changes", "new", "footprint", "pack", "unpack", "scan", "kv", "textures", "rubric", "expr", "project", "inspect",
}
# `material` only as its read-only sub-commands (export and apply write files)
MATERIAL_READS = {"inspect", "diff", "verify"}
INSTALL_STATUS_ARGS = ["install", "--status", "--json"]  # the one read-only form of `install`
SCENE_CHECK = ["scene", "check"]  # and of `scene`: make and compose write files, install writes in the game
HEADLESS_CHECK = ["headless", "check"]  # the one form of `headless`: it ends what it starts

DEFAULT_TIMEOUT = {"lint": 300, "mesh": 300, "cloth": 120, "grade": 600, "release": 1800, "build": 1800,
                   "ls": 60, "refs": 60, "dump": 60, "verify": 600, "rules": 30, "install_status": 30,
                   "drift": 300, "patchday": 600, "policy": 30, "check": 900,
                   "doctor": 60, "csdk": 60, "material": 300, "changes": 300, "diff": 300, "init": 300, "heroes": 60,
                   "headless_check": 900, "paths": 60,  # internal: game_folder()
                   "new": 300, "footprint": 300, "pack": 600, "unpack": 600,
                   "scan": 600, "kv": 300, "textures": 300, "rubric": 30, "expr": 60, "project": 60, "inspect": 120, "scene_check": 120}
# What each exit code means (`magician --help`): 0 clean, 1 broken, 2 usage error, 3 refused on purpose, 4 re-prove,
# 5 an update is available (`update --check` only, which no tool runs).
EXIT_MEANING = {0: "clean", 1: "broken", 2: "usage error", 3: "refused", 4: "re-prove", 5: "update available"}
TAIL_LINES = 30


EXE = "magician.exe" if os.name == "nt" else "magician"


def find_binary():
    env = os.environ.get("MAGICIAN_BIN")
    if env:
        return env
    shipped = os.path.join(REPO, EXE)
    if os.path.isfile(shipped):
        return shipped
    cands = [os.path.join(REPO, "target", "release", EXE), os.path.join(REPO, "target", "mcp-build", "release", EXE)]
    if os.environ.get("CARGO_TARGET_DIR"):   # a build outside the checkout, where cargo put it
        cands.append(os.path.join(os.environ["CARGO_TARGET_DIR"], "release", EXE))
    cands = [c for c in cands if os.path.isfile(c)]
    if not cands:
        return os.path.join(REPO, "target", "release", EXE)
    return max(cands, key=os.path.getmtime)  # the newest build wins


class ToolError(Exception):
    pass


def _kill_tree(proc):
    """End the command and whatever it started (the compiler a build runs)."""
    try:
        if os.name == "nt":
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(proc.pid)], capture_output=True, timeout=15)
        else:
            import signal
            os.killpg(proc.pid, signal.SIGKILL)   # its own process group, from start_new_session
    except Exception:
        pass
    try:
        proc.kill()
    except Exception:
        pass


def run_magician(tool, args, timeout=None, json_out=False):
    """Run the binary; return dict(exit_code, timed_out, seconds, log, tail, text, json).

    With json_out the command's stdout (its one JSON document) goes to a file of its own beside the log and is parsed
    into `json`; the log keeps stderr. Otherwise stdout and stderr share the log and `text`."""
    allowed = args and (args[0] in ALLOWED_SUBCOMMANDS or args[:3] == INSTALL_STATUS_ARGS or args[:2] in (HEADLESS_CHECK, SCENE_CHECK)
                        or (args[0] == "material" and len(args) > 1 and args[1] in MATERIAL_READS))
    if not allowed:
        raise ToolError("sub-command not allowed through MCP: %r" % (args[:1],))
    exe = find_binary()
    if not os.path.isfile(exe):
        raise ToolError("magician binary not found at %s (build it: cargo build --release, or set MAGICIAN_BIN)" % exe)
    timeout = check_timeout(timeout) or DEFAULT_TIMEOUT.get(tool, 300)
    os.makedirs(LOG_DIR, exist_ok=True)
    # mkstemp: two calls of one tool in the same second must not share a log, or the JSON beside it
    fd, log = tempfile.mkstemp(prefix="%s-%s-%d-" % (time.strftime("%Y%m%d-%H%M%S"), tool, os.getpid()), suffix=".log", dir=LOG_DIR)
    os.close(fd)
    out_path = log[:-len(".log")] + ".json"
    t0 = time.time()
    timed_out = False
    with open(log, "wb") as fh, open(out_path if json_out else os.devnull, "wb") as out:
        fh.write(("$ %s %s\n" % (exe, " ".join(args))).encode("utf-8", "replace"))
        fh.flush()
        output_at = fh.tell()   # past the echo, which is as many lines as the arguments have
        proc = subprocess.Popen([exe] + args, stdin=subprocess.DEVNULL, stdout=out if json_out else fh,
                                stderr=fh if json_out else subprocess.STDOUT, cwd=REPO,
                                start_new_session=os.name != "nt")
        try:
            code = proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            _kill_tree(proc)
            try:
                proc.wait(timeout=15)
            except Exception:
                pass
            code = None
            fh.write(("\n[mcp] timed out after %.0f s and was killed\n" % timeout).encode())
    with open(log, "rb") as fh:
        fh.seek(output_at)
        lines = fh.read().decode("utf-8", "replace").splitlines()
    data = read_json_file(out_path) if json_out else None
    return {"exit_code": code, "timed_out": timed_out, "seconds": round(time.time() - t0, 2),
            "log": log, "text": "\n".join(lines), "tail": lines[-TAIL_LINES:], "json": data}


def check_timeout(t):
    """A tool's `timeout` argument: seconds, a number from 1 to a day. Anything else is the caller's mistake, said
    before the binary starts (an infinite or negative wait would leave a process behind or kill it at once)."""
    if t is None:
        return None
    if isinstance(t, bool) or not isinstance(t, (int, float)) or not (1 <= t <= 86400):
        raise ToolError("timeout must be a number of seconds from 1 to 86400, got %r" % (t,))
    return float(t)


def tmp_json():
    fd, path = tempfile.mkstemp(prefix="magician-mcp-", suffix=".json")
    os.close(fd)
    return path


def read_json_file(path):
    try:
        with open(path, "r", encoding="utf-8") as fh:
            data = fh.read()
        return json.loads(data) if data.strip() else None
    except Exception:
        return None
    finally:
        try:
            os.remove(path)
        except OSError:
            pass


def need(args, key):
    v = args.get(key)
    if v is None or v == "":
        raise ToolError("missing required argument: %s" % key)
    if not isinstance(v, str):
        raise ToolError("%s must be a string" % key)
    return v


def value(args, key, required=True):
    v = need(args, key) if required else args.get(key)
    if v is None:
        return None
    if not isinstance(v, str):
        raise ToolError("%s must be a string" % key)
    if v.startswith("-"):
        raise ToolError("%s must not start with '-' (looks like a flag)" % key)
    return v


def existing_file(args, key):
    """A file argument, checked and passed on as an absolute path: the binary runs in the repository, not in the
    server's working folder, so a relative path would name another file there."""
    v = value(args, key)
    if not os.path.isfile(v):
        raise ToolError("%s: no such file: %s" % (key, v))
    return os.path.abspath(v)


def run_meta(r):
    return {"exit_code": r["exit_code"], "meaning": EXIT_MEANING.get(r["exit_code"]), "timed_out": r["timed_out"],
            "seconds": r["seconds"], "log": r["log"]}


def json_result(r, what):
    """The command's JSON document with `run` attached, or an error naming the log."""
    fail_unless_ran(r, what)
    data = r["json"]
    if isinstance(data, dict) and data.get("schema") == "magician.error/1":
        raise ToolError("%s stopped (exit %s, %s): %s; log: %s" % (what, r["exit_code"], data.get("kind"), data.get("error"), r["log"]))
    if not isinstance(data, dict) or "schema" not in data:
        raise ToolError("%s gave no JSON document (exit %s): %s; log: %s"
                        % (what, r["exit_code"], "\n".join(r["tail"]) or "no output", r["log"]))
    data["run"] = run_meta(r)
    return data


def strings(a, key):
    """An optional argument that is one string or a list of strings, as a list, each checked like `value`."""
    v = a.get(key)
    if v is None:
        return []
    if isinstance(v, str):
        v = [v]
    if not isinstance(v, list):
        raise ToolError("%s must be a string or a list of strings" % key)
    return [value({key: x}, key) for x in v]


def existing_files(a, key):
    out = strings(a, key)
    for p in out:
        if not os.path.isfile(p):
            raise ToolError("%s: no such file: %s" % (key, p))
    return [os.path.abspath(p) for p in out]


def fail_unless_ran(r, what):
    if r["timed_out"]:
        raise ToolError("%s timed out after %s s; log: %s" % (what, r["seconds"], r["log"]))


# ---------------------------------------------------------------------------------------------- tools

def t_rules(a):
    data = json_result(run_magician("rules", ["rules", "--json"], a.get("timeout"), json_out=True), "rules")
    data["count"] = len(data.get("rules", []))
    return data


def t_lint(a):
    vpk = existing_file(a, "vpk")
    argv = ["lint", vpk, "--json"]
    if a.get("deep"):
        argv.append("--deep")
    for f in existing_files(a, "allow"):
        argv += ["--allow", f]
    argv += policy_args(a)
    data = json_result(run_magician("lint", argv, a.get("timeout"), json_out=True), "lint")
    data["ok"] = data["counts"]["errors"] == 0
    return data


def t_mesh(a):
    vpk = existing_file(a, "vpk")
    model = value(a, "model")
    argv = ["mesh", vpk, model, "--no-png", "--against", value(a, "against", False) or "valve"]
    for w in strings(a, "with"):
        argv += ["--with", w]
    out = tmp_json()
    argv += ["--json-out", out]
    try:
        r = run_magician("mesh", argv, a.get("timeout"))
    finally:
        data = read_json_file(out)   # reads the verdict and removes the file, however the run ended
    fail_unless_ran(r, "mesh")
    if data is None:
        raise ToolError("mesh produced no verdict (exit %s); log: %s\n%s" % (r["exit_code"], r["log"], "\n".join(r["tail"])))
    data["run"] = run_meta(r)
    # the LOD table is text-only today (the silhouettes are in the file): pass the head of the report through
    head = []
    for line in r["text"].splitlines():
        if line.startswith("verdict:"):
            break
        head.append(line)
    data["report_head"] = head
    return data


def t_cloth(a):
    vpk = existing_file(a, "vpk")
    argv = ["cloth", vpk, value(a, "model"), "--against", value(a, "against", False) or "valve", "--json"]
    if a.get("shapes"):
        argv.append("--shapes")
    if a.get("zeta") is not None:
        argv += ["--zeta", str(a["zeta"])]
    data = json_result(run_magician("cloth", argv, a.get("timeout"), json_out=True), "cloth")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_grade(a):
    paks = existing_files(a, "vpks") or [existing_file(a, "vpk")]
    argv = ["grade"] + paks + ["--json"]
    if not a.get("hero") and not a.get("mod"):
        raise ToolError("grade needs hero, or mod (a mod.toml whose [mod] hero names it)")
    if a.get("hero"):
        argv += ["--hero", value(a, "hero")]
    if a.get("mod"):
        argv += ["--mod", existing_file(a, "mod")]
    if a.get("light"):
        argv.append("--light")
    if a.get("target"):
        argv += ["--target", value(a, "target")]
    for f in existing_files(a, "allow"):
        argv += ["--allow", f]
    argv += policy_args(a)
    data = json_result(run_magician("grade", argv, a.get("timeout"), json_out=True), "grade")
    data["ok"] = bool(data.get("release_gate", {}).get("pass"))
    return data


def t_release(a):
    argv = ["release", value(a, "addon"), "--hero", value(a, "hero"), "--no-wait", "--json"]
    for w in strings(a, "with"):
        argv += ["--with", w]
    if a.get("out"):
        argv += ["--out", out_path(a, "out")]
    if a.get("mod"):
        argv += ["--mod", existing_file(a, "mod")]
    if a.get("no_compile"):
        argv.append("--no-compile")
    argv += policy_args(a)
    r = run_magician("release", argv, a.get("timeout"), json_out=True)
    data = json_result(r, "release")
    data["ok"] = r["exit_code"] == 0
    return data


def t_drift(a):
    paks = existing_files(a, "vpks")
    if not paks:
        raise ToolError("missing required argument: vpks")
    argv = ["drift"] + paks + ["--from", value(a, "from"), "--json"]
    if a.get("to"):
        argv += ["--to", value(a, "to")]
    data = json_result(run_magician("drift", argv, a.get("timeout"), json_out=True), "drift")
    data["ok"] = data.get("state") == "clean"
    return data


def t_patchday(a):
    argv = ["patchday", "--json"]
    if a.get("capture"):
        argv.append("--capture")
    if a.get("from"):
        argv += ["--from", value(a, "from")]
    for m in existing_files(a, "mods"):
        argv += ["--mod", m]
    data = json_result(run_magician("patchday", argv, a.get("timeout"), json_out=True), "patchday")
    data["ok"] = data.get("verdict", {}).get("state") == "clear"
    return data


def paks_of_folder(folder):
    """The paks in a folder: every .vpk but the numbered chunks of a split pak."""
    names = sorted(n for n in os.listdir(folder) if n.lower().endswith(".vpk"))
    return [os.path.join(folder, n) for n in names if not re.search(r"_\d{3}\.vpk$", n, re.I)]


def t_check(a):
    """`magician check` on one mod: its folder or mod.toml, or a pak or a folder of paks with no mod.toml. For those,
    `init` writes one into a temporary folder (the paks copied into it), which is removed after the check."""
    m = value(a, "mod")
    argv_tail = ["--json"] + (["--light"] if a.get("light") else []) + policy_args(a)
    paks = []
    if os.path.isfile(m) and m.lower().endswith(".vpk"):
        paks = [os.path.abspath(m)]
    elif os.path.isdir(m) and not os.path.isfile(os.path.join(m, "mod.toml")):
        paks = paks_of_folder(os.path.abspath(m))
        if not paks:
            raise ToolError("mod: no mod.toml and no .vpk in %s" % m)
    elif not (os.path.isfile(m) or os.path.isfile(os.path.join(m, "mod.toml"))):
        raise ToolError("mod: no mod.toml or pak at %s" % m)
    tmp = None
    try:
        if paks:
            tmp = tempfile.mkdtemp(prefix="magician-mcp-check-")
            draft = os.path.join(tmp, "mod")
            argv = ["init"] + paks + ["--out", draft, "--json"]
            if a.get("hero"):
                argv += ["--hero", value(a, "hero")]
            made = json_result(run_magician("init", argv, a.get("timeout"), json_out=True), "init")
            target = draft
        else:
            target = os.path.abspath(m)
        data = json_result(run_magician("check", ["check", target] + argv_tail, a.get("timeout"), json_out=True), "check")
    finally:
        if tmp:
            shutil.rmtree(tmp, ignore_errors=True)
    if paks:
        data["drafted"] = {"paks": paks, "hero": made.get("hero"), "hero_note": made.get("hero_note")}
    data["ok"] = data.get("verdict") == "ok"
    return data


def t_doctor(a):
    argv = ["doctor", "--json"]
    if a.get("mod"):
        m = value(a, "mod")
        if not (os.path.isfile(m) or os.path.isfile(os.path.join(m, "mod.toml"))):
            raise ToolError("mod: no mod.toml at %s" % m)
        argv += ["--mod", os.path.abspath(m if os.path.isfile(m) else os.path.join(m, "mod.toml"))]
    data = json_result(run_magician("doctor", argv, a.get("timeout"), json_out=True), "doctor")
    data["ok"] = data.get("failing") == 0
    return data


def policy_args(a):
    return ["--policy", existing_file(a, "policy")] if a.get("policy") else []


def t_policy(a):
    argv = ["policy", "--json"] + policy_args(a)
    data = json_result(run_magician("policy", argv, a.get("timeout"), json_out=True), "policy")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_build(a):
    argv = ["build", value(a, "addon"), out_path(a, "out"), "--no-wait", "--json"]
    if a.get("no_compile"):
        argv.append("--no-compile")
    argv += policy_args(a)
    r = run_magician("build", argv, a.get("timeout"), json_out=True)
    data = json_result(r, "build")
    data["ok"] = data.get("ok", False) and r["exit_code"] == 0
    return data


def t_install_status(a):
    """`install --status --json` (magician.install-status/1): the ledger as the CLI reads it, nothing parsed from text."""
    data = json_result(run_magician("install_status", INSTALL_STATUS_ARGS, a.get("timeout"), json_out=True), "install_status")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_csdk(a):
    """`csdk --json` (magician.csdk/1): which CSDK this is, its compilers, the build its files came from, its gaps."""
    data = json_result(run_magician("csdk", ["csdk", "--json"], a.get("timeout"), json_out=True), "csdk")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def file_arg(a, key, required=True):
    """A material or another game file as the CLI names one: a file, <pak.vpk>:<path> or valve:<path>. A file, or a pak's own path, is made
    absolute (the binary runs in the repository); a path inside a pak or the game is passed as it is."""
    v = value(a, key, required)
    if v is None:
        return None
    if v.startswith("valve:"):
        return v
    i = v.lower().find(".vpk:")
    if i >= 0:
        pak = v[:i + 4]
        if not os.path.isfile(pak):
            raise ToolError("%s: no such pak: %s" % (key, pak))
        return os.path.abspath(pak) + v[i + 4:]
    if not os.path.exists(v):
        raise ToolError("%s: no such file: %s" % (key, v))
    return os.path.abspath(v)


def t_material(a):
    """`material inspect|diff|verify --json`: a material as data, two side by side, or an addon's compiled materials
    held to their sources. Read-only: export and apply, which write files, are not here."""
    action = value(a, "action")
    if action not in MATERIAL_READS:
        raise ToolError("action must be one of %s" % ", ".join(sorted(MATERIAL_READS)))
    if action == "verify":
        argv = ["material", "verify", value(a, "addon")]
        if a.get("pak"):
            argv += ["--pak", existing_file(a, "pak")]
    else:
        argv = ["material", action, file_arg(a, "material")]
        if action == "diff":
            if a.get("against_valve"):
                argv += ["--against", "valve"]
            else:
                argv.append(file_arg(a, "other"))
    r = run_magician("material", argv + ["--json"], a.get("timeout"), json_out=True)
    data = json_result(r, "material " + action)
    data["ok"] = r["exit_code"] == 0
    return data


def t_expr(a):
    """`expr --json`: the range, cost and mistakes of one expression, or of every one a material has."""
    if (a.get("expression") is None) == (a.get("material") is None):
        raise ToolError("give either expression or material")
    if a.get("material") is not None:
        argv = ["expr", "--vmat", file_arg(a, "material")]
    else:
        text = a["expression"]
        # an expression may start with a minus, which the CLI would take for an option
        argv = ["expr", "(%s)" % text if isinstance(text, str) and text.startswith("-") else value(a, "expression")]
    for flag, key in (("--attr", "attrs"), ("--cap", "caps")):
        for v in strings(a, key):
            argv += [flag, v]
    data = json_result(run_magician("expr", argv + ["--json"], a.get("timeout"), json_out=True), "expr")
    data["ok"] = data["wrong"] == 0
    return data


def t_project(a):
    """`project --json`: a mod project's declared identity, owners and local archives."""
    argv = ["project"]
    if a.get("mod"):
        argv += ["--mod", existing_file(a, "mod")]
    data = json_result(run_magician("project", argv + ["--json"], a.get("timeout"), json_out=True), "project")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_inspect(a):
    """`inspect --json`: which draws and materials make a part of the hero, and which pak each comes from."""
    argv = ["inspect"]
    if a.get("mod"):
        argv += ["--mod", existing_file(a, "mod")]
    if a.get("part"):
        argv += ["--part", value(a, "part")]
    if a.get("over"):
        over = value(a, "over")
        argv += ["--over", over if over == "stock" else existing_file(a, "over")]
    data = json_result(run_magician("inspect", argv + ["--json"], a.get("timeout"), json_out=True), "inspect")
    data["ok"] = data["part_match"] != "unresolved"
    return data


def t_scene_check(a):
    """`scene check --json`: whether a scene patch still fits the installed game's own map."""
    p = value(a, "patch")
    if not os.path.exists(p):
        raise ToolError("patch: no such file or folder: %s" % p)
    data = json_result(run_magician("scene_check", ["scene", "check", os.path.abspath(p), "--json"], a.get("timeout"), json_out=True), "scene check")
    return data


def t_changes(a):
    """`changes --json`: what a mod changed in a file, or in every file of a pak it can read, against Valve's."""
    argv = ["changes", file_arg(a, "file")]
    if a.get("other"):
        argv.append(file_arg(a, "other"))
    r = run_magician("changes", argv + ["--json"], a.get("timeout"), json_out=True)
    data = json_result(r, "changes")
    data["ok"] = r["exit_code"] == 0
    return data


def t_refs(a):
    argv = ["refs", existing_file(a, "vpk"), value(a, "path")]
    for w in existing_files(a, "with"):
        argv += ["--with", w]
    data = json_result(run_magician("refs", argv + ["--json"], a.get("timeout"), json_out=True), "refs")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def limited(a, data, key, default=500):
    """Keep the first `limit` of a long list, and say how long it was."""
    limit = int(a.get("limit") or default)
    items = data[key]
    data.update({"returned": min(limit, len(items)), "truncated": len(items) > limit, key: items[:limit]})


def t_ls(a):
    argv = ["ls", existing_file(a, "vpk")] + ([value(a, "prefix", False)] if a.get("prefix") else [])
    data = json_result(run_magician("ls", argv + ["--json"], a.get("timeout"), json_out=True), "ls")
    limited(a, data, "files")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_diff(a):
    argv = ["diff", existing_file(a, "a"), existing_file(a, "b"), "--json"]
    data = json_result(run_magician("diff", argv, a.get("timeout"), json_out=True), "diff")
    limited(a, data, "changes")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_heroes(a):
    argv = ["heroes"] + strings(a, "heroes") + ["--json"]
    data = json_result(run_magician("heroes", argv, a.get("timeout"), json_out=True), "heroes")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def game_folder():
    """The game folder `magician paths` resolves, or None."""
    data = json_result(run_magician("paths", ["paths", "--json"], 60, json_out=True), "paths")
    return next((x["path"] for x in data["locations"] if x["name"] == "game"), None)


def inside(path, folder):
    a, b = (os.path.normcase(os.path.realpath(p)) for p in (path, folder))
    return a == b or a.startswith(os.path.join(b, ""))


def t_init(a):
    """`init`: write a mod.toml for paks, archives or one addon folder. Writing into the game's folder is refused here:
    a pak copied into its addons folder would be installed."""
    sources = [os.path.abspath(p) for p in strings(a, "sources")]
    if not sources:
        raise ToolError("missing required argument: sources")
    for p in sources:
        if not os.path.exists(p):
            raise ToolError("sources: no such file or folder: %s" % p)
    out = os.path.abspath(value(a, "out")) if a.get("out") else None
    where = out or (sources[0] if os.path.isdir(sources[0]) else os.path.dirname(sources[0]))
    game = game_folder()
    if game and inside(where, game):
        raise ToolError("init through MCP does not write into the game's folder (%s): give `out` a folder of the mod's own" % where)
    argv = ["init"] + sources + (["--out", out] if out else [])
    for flag in ("hero", "slug", "name"):
        if a.get(flag):
            argv += ["--" + flag, value(a, flag)]
    if a.get("force"):
        argv.append("--force")
    data = json_result(run_magician("init", argv + ["--json"], a.get("timeout"), json_out=True), "init")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def out_path(a, key):
    """Where a command writes: absolute, from the server's own working folder (the binary runs in the repository), and
    never in the game's folder, where a pak would be installed."""
    out = os.path.abspath(value(a, key))
    game = game_folder()
    if game and inside(out, game):
        raise ToolError("%s: nothing is written into the game's folder through MCP (%s): `magician install` is a command a person runs" % (key, out))
    return out


def cap_by_chars(data, key, max_chars):
    """Keep the first items of `data[key]` whose serialized JSON fits within `max_chars`."""
    items = data.get(key)
    if not isinstance(items, list) or not max_chars:
        return
    kept = []
    used = 0
    for item in items:
        cost = len(json.dumps(item)) + (1 if kept else 0)
        if kept and used + cost > max_chars:
            break
        kept.append(item)
        used += cost
    truncated = len(kept) < len(items)
    data[key] = kept
    data["returned"] = len(kept)
    data["truncated"] = truncated


def t_new(a):
    where = out_path(a, "dir") if a.get("dir") else out_path({"dir": os.getcwd()}, "dir")
    argv = ["new", value(a, "hero"), "--dir", where]
    for flag in ("slug", "name", "author"):
        if a.get(flag):
            argv += ["--" + flag, value(a, flag)]
    data = json_result(run_magician("new", argv + ["--json"], a.get("timeout"), json_out=True), "new")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_pack(a):
    sources = [os.path.abspath(p) for p in strings(a, "sources")]
    if not sources:
        raise ToolError("missing required argument: sources")
    for p in sources:
        if not os.path.exists(p):
            raise ToolError("sources: no such file or folder: %s" % p)
    argv = ["pack"] + sources + [out_path(a, "out")]
    for p in strings(a, "only"):
        argv += ["--only", p]
    for f in existing_files(a, "allow"):
        argv += ["--allow", f]
    if a.get("deep"):
        argv.append("--deep")
    data = json_result(run_magician("pack", argv + policy_args(a) + ["--json"], a.get("timeout"), json_out=True), "pack")
    if a.get("max_chars") and isinstance(data.get("lint"), dict):
        cap_by_chars(data["lint"], "findings", int(a["max_chars"]))
    return data


def t_unpack(a):
    argv = ["unpack", existing_file(a, "vpk"), out_path(a, "out")] + strings(a, "prefix")
    return json_result(run_magician("unpack", argv + ["--json"], a.get("timeout"), json_out=True), "unpack")


def t_kv(a):
    argv = ["kv", existing_file(a, "vpk"), value(a, "prefix"), value(a, "key")]
    if a.get("block"):
        argv += ["--block", value(a, "block")]
    data = json_result(run_magician("kv", argv + ["--json"], a.get("timeout"), json_out=True), "kv")
    if a.get("max_chars"):
        cap_by_chars(data, "values", int(a["max_chars"]))
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def document(tool, argv, a):
    """A command's own JSON document, ok when it exits 0."""
    data = json_result(run_magician(tool, argv + ["--json"], a.get("timeout"), json_out=True), tool)
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_scan(a):
    argv = ["scan", existing_file(a, "vpk")] + strings(a, "prefix")
    for w in existing_files(a, "with"):
        argv += ["--with", w]
    return document("scan", argv, a)


def t_textures(a):
    return document("textures", ["textures", existing_file(a, "vpk")] + strings(a, "prefix") + (["--list"] if a.get("list") else []), a)


def t_footprint(a):
    return document("footprint", ["footprint", value(a, "hero")] + (["--list"] if a.get("list") else []), a)


def t_rubric(a):
    return document("rubric", ["rubric"] + policy_args(a), a)


def t_headless_check(a):
    """`headless check --json`: the same scene on the game's own server with the mod and without."""
    argv = list(HEADLESS_CHECK)
    for t in strings(a, "targets"):
        if not os.path.exists(t):
            raise ToolError("targets: no such file or folder: %s" % t)
        argv.append(os.path.abspath(t))
    for p in existing_files(a, "paks"):
        argv += ["--pak", p]
    for flag in ("hero", "map"):
        if a.get(flag):
            argv += ["--" + flag, value(a, flag)]
    if a.get("seats"):
        argv += ["--seats", str(int(a["seats"]))]
    if a.get("limit"):
        argv += ["--limit", str(int(a["limit"]))]
    if a.get("fresh"):
        argv.append("--fresh")
    r = run_magician("headless_check", argv + ["--json"], a.get("timeout"), json_out=True)
    data = json_result(r, "headless check")
    data["ok"] = r["exit_code"] == 0
    return data


def t_dump(a):
    vpk, path = existing_file(a, "vpk"), value(a, "path")
    argv = ["dump", vpk, path]
    if a.get("block"):
        argv += ["--block", value(a, "block")]
    data = json_result(run_magician("dump", argv + ["--json"], a.get("timeout"), json_out=True), "dump")
    if "text" in data:
        limit = int(a.get("max_chars") or 40000)
        text = data["text"]
        data.update({"chars": len(text), "truncated": len(text) > limit, "text": text[:limit]})
    data["ok"] = data["run"]["exit_code"] == 0
    return data


def t_verify(a):
    argv = ["verify", existing_file(a, "vpk"), "--json"]
    if a.get("key"):
        argv += ["--key", value(a, "key")]
    if a.get("summary", True):
        argv.append("--summary")
    data = json_result(run_magician("verify", argv, a.get("timeout"), json_out=True), "verify")
    if "results" in data:
        limited(a, data, "results")
    data["ok"] = data["run"]["exit_code"] == 0
    return data


# --------------------------------------------------------------------------------------- tool table

STRINGS_PROP = {"type": ["string", "array"], "items": {"type": "string"}}
POLICY_PROP = {"type": "string", "description": "A policy file (default: the built-in lines, or MAGICIAN_POLICY)."}
TIMEOUT_PROP = {"type": "integer", "description": "Seconds before the command is killed (the log is kept)."}
COUNT_PROP = {"type": "integer", "minimum": 1}
VPK_PROP = {"type": "string", "description": "Absolute path to a mod .vpk (pakNN_dir.vpk)."}


def schema(props, required):
    return {"type": "object", "properties": props, "required": required, "additionalProperties": False}


TOOLS = [
    ("rules", "The lint rule catalogue: code, name, severity and what each rule costs in game.",
     schema({"timeout": TIMEOUT_PROP}, []), t_rules),
    ("lint", "Lint a mod VPK against the installed Deadlock build (schema magician.lint/1). Returns every finding as an "
             "object (code, name, severity, path, message, allowed, reason) plus counts. deep=true adds the mesh "
             "geometry rules (slow: seconds cold per hero model; default timeout 300 s).",
     schema({"vpk": VPK_PROP, "deep": {"type": "boolean"}, "allow": dict(STRINGS_PROP, description="magician.allow files (one path or a list)."),
             "policy": POLICY_PROP,
             "timeout": TIMEOUT_PROP}, ["vpk"]), t_lint),
    ("mesh", "Full mesh verdict (PASS / ATTENTION / FAIL) for one compiled model in a VPK against Valve's model "
             "at the same path, with every M1xx finding. No images are written.",
     schema({"vpk": VPK_PROP, "model": {"type": "string", "description": "Path in the VPK, e.g. models/heroes_staging/x/x.vmdl_c"},
             "against": {"type": "string", "enum": ["valve", "none"]},
             "with": {"type": "array", "items": {"type": "string"}, "description": "Extra VPKs that hold the model's materials."},
             "timeout": TIMEOUT_PROP}, ["vpk", "model"]), t_mesh),
    ("cloth", "What the compiler made of a model's cloth (compiled FeModel), ours beside Valve's (schema magician.cloth/1): "
              "the summary table, every chain's figures and rebound, the goal_strength and goal_damping each joint was given, with zeta the "
              "goal_damping to type for that damping ratio, and with shapes=true every collision shape.",
     schema({"vpk": VPK_PROP, "model": {"type": "string"}, "against": {"type": "string", "enum": ["valve", "none"]},
             "shapes": {"type": "boolean"}, "zeta": {"type": "number", "description": "The damping ratio wanted: 0.35 swings once and settles."},
             "timeout": TIMEOUT_PROP}, ["vpk", "model"]), t_cloth),
    ("grade", "Grade a hero mod (every pak it ships, together) and return the grade record (schema magician.grade/3): "
              "the label (e.g. 'Echo (look, some effects) · stale(6864)'), broken (lint errors that are not fair play), "
              "description (kind, rubric, the groups look, effects and sound with state covered/some/valve and what "
              "was counted, every criterion's coverage, notes), identity (kind, signals, evidence), fair_play (pass/fail/unknown, checks run, violations, allowances "
              "with value and limit, advisories), freshness, rights, release_gate (blockers, warnings), next_steps and "
              "the policy fingerprint. Lints deep unless light=true (fair play then stays unknown for a model). ok is "
              "true when the release gate passes.",
     schema({"vpk": VPK_PROP, "vpks": {"type": "array", "items": {"type": "string"}, "description": "Every pak of the mod (instead of vpk)."},
             "hero": {"type": "string", "description": "Any way a person names one: lash, Lash, hero_lash, or the model's path."}, "mod": {"type": "string", "description": "The mod's mod.toml (hero, proven builds, rights)."},
             "light": {"type": "boolean"}, "target": {"type": "string", "description": "The build to judge freshness against (default: installed)."},
             "allow": {"type": "array", "items": {"type": "string"}, "description": "magician.allow files."},
             "policy": {"type": "string", "description": "A policy file (default: the built-in lines, or MAGICIAN_POLICY)."},
             "timeout": TIMEOUT_PROP}, []), t_grade),
    ("release", "Long-running. Build every department's addon into one VPK, lint (deep), grade, and write "
                "release-report.txt, lint.json and grade.json beside it. Does NOT install into the game. Returns the "
                "release document (schema magician.release/1) with the lint run and the grade record inside. Default "
                "timeout 1800 s; never waits on another build's lock.",
     schema({"addon": {"type": "string"}, "hero": {"type": "string"},
             "with": {"type": "array", "items": {"type": "string"}, "description": "Extra addons (e.g. an animation addon)."},
             "out": {"type": "string"}, "mod": {"type": "string", "description": "The mod's mod.toml, for the grade."},
             "no_compile": {"type": "boolean"}, "policy": POLICY_PROP, "timeout": TIMEOUT_PROP}, ["addon", "hero"]), t_release),
    ("drift", "What a game build changed under mod paks since the build they were proven on (schema magician.drift/1): "
              "per pak its state (clean, re-prove, broken), changed and removed originals, broken references, rig "
              "changes, lost bones and graph parameters, model contract breaches.",
     schema({"vpks": {"type": "array", "items": {"type": "string"}}, "from": {"type": "string", "description": "The build the paks were proven on."},
             "to": {"type": "string"}, "timeout": TIMEOUT_PROP}, ["vpks", "from"]), t_drift),
    ("patchday", "The patch-day check on the installed game (schema magician.patchday/1): baseline, install state, every "
                 "installed mod's drift from its last proven build, the mods' manifests and a verdict (clear, re-prove, "
                 "broken). capture=true writes a missing baseline and rig sidecar into the reference folder, never the "
                 "game.",
     schema({"capture": {"type": "boolean"}, "from": {"type": "string"},
             "mods": {"type": "array", "items": {"type": "string"}, "description": "mod.toml files (default: found above the repository)."},
             "timeout": TIMEOUT_PROP}, []), t_patchday),
    ("check", "Everything Magician can say about one mod on the installed build, as one verdict (schema "
              "magician.check/1): its paks (from its mod.toml: [mod] paks, the paks beside it, or the ones installed "
              "for it) linted and graded together, drift since its last proven build, its scene patches; verdict ok, "
              "re-prove (loads, not proven on this build) or broken, the grade record inside, and next steps. A pak, or "
              "a folder of paks with no mod.toml, is checked as `init` would describe it (nothing is written beside "
              "it). The first call on a new build may capture its baseline into the reference folder (never the game).",
     schema({"mod": {"type": "string", "description": "The mod's folder or its mod.toml, or a pak or a folder of paks."},
             "hero": {"type": "string", "description": "For a pak with no mod.toml: the hero, when the files do not say."},
             "light": {"type": "boolean"}, "policy": POLICY_PROP, "timeout": TIMEOUT_PROP}, ["mod"]), t_check),
    ("doctor", "Read-only: is this machine ready (schema magician.doctor/1)? One check per part (config, game, build, "
               "addons mount, baseline, viewer, CSDK, policy, and the mod given), each ok, todo, skip or fail with "
               "the command or config line that fixes it.",
     schema({"mod": {"type": "string", "description": "A mod's folder or mod.toml to check too."}, "timeout": TIMEOUT_PROP}, []), t_doctor),
    ("policy", "Every judgement value in force (fair-play limits, allowance limits, gate, weights, group lines, identity, "
               "coverage), where each came from, and the fingerprint a grade records (schema magician.policy/1).",
     schema({"policy": {"type": "string"}, "timeout": TIMEOUT_PROP}, []), t_policy),
    ("build", "Long-running. Compile an addon and pack it into one VPK, then lint with the addon's magician.allow "
              "(schema magician.build/1: the compiler and why, what compiled or failed with its lines, the lint run). "
              "Does NOT install into the game. Default timeout 1800 s.",
     schema({"addon": {"type": "string"}, "out": {"type": "string", "description": "Output pakNN_dir.vpk path."},
             "no_compile": {"type": "boolean"}, "policy": POLICY_PROP, "timeout": TIMEOUT_PROP}, ["addon", "out"]), t_build),
    ("install_status", "Read-only: the install ledger as one document (schema magician.install-status/1): the build, "
                       "whether gameinfo.gi mounts the addons folder, the backup, each pak Magician installed (name, "
                       "crc, owner, state, renamed_from), the paths installed paks share and the one the game reads "
                       "them from, and paks in the addons folder nothing installed. Cannot install or uninstall.",
     schema({"timeout": TIMEOUT_PROP}, []), t_install_status),
    ("csdk", "Read-only: which CSDK is configured (12 or 13) and on what evidence, its binary sets and compilers, the "
             "game build its own files came from beside the installed one, and each known gap with what it breaks "
             "and whether build works round it (schema magician.csdk/1).",
     schema({"timeout": TIMEOUT_PROP}, []), t_csdk),
    ("material", "Read-only materials as data. action=inspect: one material's shader, features, parameters and each "
                 "texture slot with its format, mips and channel meanings (magician.material/1). action=diff: two "
                 "side by side, or one against Valve's at its path with against_valve=true (magician.material-diff/1; "
                 "ok when nothing differs). action=verify: every compiled material of an addon held to its source, "
                 "down to the pixels of each packed channel (ok when all hold). A material is a file (.vmat, "
                 ".vmat_c), <pak.vpk>:<path>, or valve:<path>.",
     schema({"action": {"type": "string", "enum": ["inspect", "diff", "verify"]},
             "material": {"type": "string", "description": "inspect, diff: the material."},
             "other": {"type": "string", "description": "diff: the second material (or against_valve)."},
             "against_valve": {"type": "boolean"},
             "addon": {"type": "string", "description": "verify: the addon's name, or its content folder."},
             "pak": {"type": "string", "description": "verify: the built pak to read the compiled side from."},
             "timeout": TIMEOUT_PROP}, ["action"]), t_material),
    ("expr", "Prove a material expression (DynamicParams): the range it can give over every value its inputs have, its "
             "cost, and what is wrong in it (a divide by zero, a root of a negative, a name nothing gives), before a "
             "compile (magician.expr/1; ok when bounded and nothing is wrong). Give the expression, or a material for "
             "every one it has: a file (.vmat, .vmat_c), <pak.vpk>:<path> or valve:<path>. Compiled ones are read back as text.",
     schema({"expression": {"type": "string", "description": "e.g. return 4*sin(2*time())+5;"},
             "material": {"type": "string"},
             "attrs": dict(STRINGS_PROP, description="Each input's range, as name=lo:hi."),
             "caps": dict(STRINGS_PROP, description="The most a parameter may give, as PARAM=max."),
             "timeout": TIMEOUT_PROP}, []), t_expr),
    ("project", "Read-only: a mod project's declared identity, owners and local archives (magician.project/1).",
     schema({"mod": {"type": "string", "description": "The mod.toml."}, "timeout": TIMEOUT_PROP}, []), t_project),
    ("inspect", "Read-only: the draws and materials that make a part of a mod's hero, the bones that carry them, and the pak "
                "each file comes from (magician.part/1; ok when the part was found).",
     schema({"mod": {"type": "string", "description": "The mod.toml."}, "part": {"type": "string"},
             "over": {"type": "string", "description": "What it is laid over: stock (default), another mod.toml or a pak."},
             "timeout": TIMEOUT_PROP}, ["mod"]), t_inspect),
    ("scene_check", "Read-only: whether a hero scene patch still fits the installed game's own map, every Valve file held "
                    "to its crc (magician.scene-check/1; ok when it fits). Builds and installs nothing.",
     schema({"patch": {"type": "string", "description": "The patch folder, or its scene-patch.txt."}, "timeout": TIMEOUT_PROP}, ["patch"]), t_scene_check),
    ("changes", "Read-only: what a mod changed in an effect, a sound, a sound event or stack file, a particle snapshot, an "
                "animation clip or a game data file, against Valve's at the same path or against `other` (schema magician.changes/1): "
                "every value that differs, by its path, with both, and for an effect what shows on each side. A pak "
                "alone is every such file it replaces. ok when nothing differs.",
     schema({"file": {"type": "string", "description": "<pak.vpk>:<path>, valve:<path>, a compiled file, or a pak."},
             "other": {"type": "string", "description": "The file to compare with, instead of Valve's."},
             "timeout": TIMEOUT_PROP}, ["file"]), t_changes),
    ("refs", "A compiled resource's block list and dependencies, each with where it was found: in a pak given, then in "
             "the installed game, as lint resolves (schema magician.refs/1).",
     schema({"vpk": VPK_PROP, "path": {"type": "string"}, "with": dict(STRINGS_PROP, description="More paks to look in."),
             "timeout": TIMEOUT_PROP}, ["vpk", "path"]), t_refs),
    ("diff", "Whether two paks are the same mod, each path that differs, and what differs in it: parameters, pixels, "
             "surfaces, bones, cloth, values (schema magician.diff/1; ok when no file "
             "differs in what it holds).",
     schema({"a": VPK_PROP, "b": VPK_PROP, "limit": {"type": "integer", "minimum": 1, "description": "Max changes returned (default 500)."},
             "timeout": TIMEOUT_PROP}, ["a", "b"]), t_diff),
    ("init", "Write a mod.toml for paks, downloaded archives or one addon folder (schema magician.init/1). Without `out` "
             "it goes beside the pak; with `out` the paks are copied into that folder. Never writes into the game's folder.",
     schema({"sources": dict(STRINGS_PROP, description="Paks, archives, or one addon folder."), "out": {"type": "string"},
             "hero": {"type": "string"}, "slug": {"type": "string"}, "name": {"type": "string"},
             "force": {"type": "boolean", "description": "Replace a mod.toml that is there."}, "timeout": TIMEOUT_PROP},
            ["sources"]), t_init),
    ("heroes", "The installed build's hero table: each hero's key, name, model and whether it is playable "
               "(schema magician.heroes/1).",
     schema({"heroes": dict(STRINGS_PROP, description="Only these (lash, Lash, hero_lash, or a model path)."),
             "timeout": TIMEOUT_PROP}, []), t_heroes),
    ("headless_check", "Long-running. What a mod changes for the game's own server: the same scene with the mod and "
                       "without, on a server with no window in a private folder of its own (the game's client is never "
                       "started and nothing is installed). Says nothing about how a mod looks. ok when nothing differs.",
     schema({"targets": dict(STRINGS_PROP, description="The mod's folder, mod.toml or paks."),
             "paks": dict(STRINGS_PROP, description="More paks to mount."), "hero": {"type": "string"}, "map": {"type": "string"},
             "seats": {"type": "integer", "minimum": 1}, "limit": {"type": "integer", "minimum": 1, "description": "Seconds before a server is ended."},
             "fresh": {"type": "boolean"}, "timeout": TIMEOUT_PROP}, []), t_headless_check),
    ("ls", "List the files in a VPK (path, crc, size), optionally under a prefix (schema magician.ls/1).",
     schema({"vpk": VPK_PROP, "prefix": {"type": "string"}, "limit": {"type": "integer", "minimum": 1, "description": "Max files returned (default 500)."},
             "timeout": TIMEOUT_PROP}, ["vpk"]), t_ls),
    ("dump", "A compiled file's KV3 block as text (DATA by default; CTRL, MDAT, PHYS...), a texture's header, or a sound's length and level (schema magician.dump/1).",
     schema({"vpk": VPK_PROP, "path": {"type": "string"}, "block": {"type": "string", "description": "4-letter block tag."},
             "max_chars": {"type": "integer", "minimum": 1}, "timeout": TIMEOUT_PROP}, ["vpk", "path"]), t_dump),
    ("verify", "Detect the maker's mark in a VPK's compiled textures (summary mode by default). The key is the author's "
               "name: `key`, else the mod.toml beside the pak ([mark] key, else [mod] author); with neither it refuses "
               "(schema magician.verify/1).",
     schema({"vpk": VPK_PROP, "key": {"type": "string", "description": "The author's mark key."}, "summary": {"type": "boolean"},
             "limit": {"type": "integer", "minimum": 1, "description": "Max textures returned without summary (default 500)."},
             "timeout": TIMEOUT_PROP}, ["vpk"]), t_verify),
    ("new", "Start a skin from nothing: a mod folder (<dir>/<slug>, by default <hero>-skin) with a mod.toml whose [target] is the "
            "hero's real model and skeleton, an addon folder at the game's paths, a package and a README. Never over a mod (schema magician.new/1).",
     schema({"hero": {"type": "string"}, "dir": {"type": "string", "description": "The folder the mod folder goes in (default: the server's)."},
             "slug": {"type": "string"}, "name": {"type": "string"}, "author": {"type": "string"}, "timeout": TIMEOUT_PROP}, ["hero"]), t_new),
    ("footprint", "Everything a hero is made of, from the game's own data (schema magician.footprint/1). The first run on a build "
                  "decompiles, about 30 s.",
     schema({"hero": {"type": "string"}, "list": {"type": "boolean", "description": "Every file, not only the counts."},
             "timeout": TIMEOUT_PROP}, ["hero"]), t_footprint),
    ("pack", "Pack folders laid out at the game's paths, and paks, into one VPK, then lint it. A path two sources hold with "
             "different bytes is refused. `only` keeps the files it names and what they reference (schema magician.pack/1); ok when lint passed.",
     schema({"sources": dict(STRINGS_PROP, description="Folders and paks."), "out": {"type": "string", "description": "Output pakNN_dir.vpk path."},
             "only": dict(STRINGS_PROP, description="A path in the sources, or a folder ending in /."),
             "allow": dict(STRINGS_PROP, description="magician.allow files."), "deep": {"type": "boolean"}, "policy": POLICY_PROP,
             "max_chars": COUNT_PROP, "timeout": TIMEOUT_PROP}, ["sources", "out"]), t_pack),
    ("unpack", "Every file of a pak (or those under `prefix`) into a new or empty folder, at its paths. A file whose bytes are not the "
               "ones the pak was made with is left out and named (schema magician.unpack/1).",
     schema({"vpk": VPK_PROP, "out": {"type": "string"}, "prefix": {"type": "string"}, "timeout": TIMEOUT_PROP}, ["vpk", "out"]), t_unpack),
    ("scan", "Parse every compiled resource in a pak: parse failures, damaged files, and references found neither in the paks given "
             "nor in the game (schema magician.scan/1).",
     schema({"vpk": VPK_PROP, "prefix": {"type": "string"}, "with": dict(STRINGS_PROP, description="More paks to look in."),
             "timeout": TIMEOUT_PROP}, ["vpk"]), t_scan),
    ("kv", "Every scalar under a key containing `key`, across the compiled files under `prefix` (schema magician.kv/1): what values Valve or a mod uses.",
     schema({"vpk": VPK_PROP, "prefix": {"type": "string"}, "key": {"type": "string"}, "block": {"type": "string", "description": "4-letter block tag."},
             "max_chars": COUNT_PROP, "timeout": TIMEOUT_PROP}, ["vpk", "prefix", "key"]), t_kv),
    ("textures", "A pak's texture formats and the sizes that are not a power of two, per top folder (schema magician.textures/1).",
     schema({"vpk": VPK_PROP, "prefix": {"type": "string"}, "list": {"type": "boolean"}, "timeout": TIMEOUT_PROP}, ["vpk"]), t_textures),
    ("rubric", "The grading criteria, their groups and weights, the lines that name a group, and the fair-play classes of the policy in "
               "force (schema magician.rubric/1).",
     schema({"policy": POLICY_PROP, "timeout": TIMEOUT_PROP}, []), t_rubric),
]
TOOL_FUNCS = {name: fn for name, _d, _s, fn in TOOLS}
SCHEMAS = {name: s for name, _d, s, _f in TOOLS}
def _is_number(v):
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return False
    try:
        return math.isfinite(v)
    except OverflowError:
        return False


JSON_TYPES = {"string": lambda v: isinstance(v, str), "boolean": lambda v: isinstance(v, bool), "array": lambda v: isinstance(v, list),
              "integer": lambda v: isinstance(v, int) and not isinstance(v, bool), "number": _is_number}


def misfit(v, prop):
    """What is wrong with a value for one property of a tool's schema, or None."""
    kinds = prop["type"] if isinstance(prop["type"], list) else [prop["type"]]
    if not any(JSON_TYPES[k](v) for k in kinds):
        return "must be %s, got %s" % (" or ".join(("an " if k[0] in "aeiou" else "a ") + k for k in kinds), json.dumps(v)[:80])
    if "enum" in prop and v not in prop["enum"]:
        return "must be one of %s, got %s" % (", ".join(prop["enum"]), json.dumps(v)[:80])
    if "minimum" in prop and v < prop["minimum"]:
        return "must be %d or more, got %s" % (prop["minimum"], v)
    if isinstance(v, list):
        return next(("item %d %s" % (i + 1, w) for i, w in enumerate(misfit(x, prop["items"]) for x in v) if w), None)
    return None


def check_arguments(name, args):
    """Hold a call to the schema its tool gives: a misspelt argument was dropped in silence, and the answer read as if it
    had been obeyed. An argument given as null is one not given; `timeout` has a check of its own."""
    props = SCHEMAS[name]["properties"]
    for k in args:
        if k not in props:
            raise ToolError("%s takes no argument %r (it takes %s)" % (name, k, ", ".join(sorted(props))))
        why = misfit(args[k], props[k]) if k != "timeout" and args[k] is not None else None
        if why:
            raise ToolError("%s %s" % (k, why))
    return {k: v for k, v in args.items() if v is not None}


def tool_list():
    return [{"name": n, "description": d, "inputSchema": s} for n, d, s, _f in TOOLS]


def call_tool(name, args):
    fn = TOOL_FUNCS.get(name)
    if fn is None:
        return None
    try:
        args = {} if args is None else args
        if not isinstance(args, dict):
            raise ToolError("arguments must be an object of named values, got %s" % json.dumps(args)[:80])
        data = fn(check_arguments(name, args))
        return {"content": [{"type": "text", "text": json.dumps(data, indent=2)}], "structuredContent": data, "isError": False}
    except ToolError as e:
        data = {"ok": False, "error": str(e)}
    except Exception as e:  # a bug here must not kill the server
        data = {"ok": False, "error": "%s: %s" % (type(e).__name__, e)}
    return {"content": [{"type": "text", "text": json.dumps(data, indent=2)}], "structuredContent": data, "isError": True}


# ----------------------------------------------------------------------------------------- protocol

def reply(id_, result=None, error=None):
    msg = {"jsonrpc": "2.0", "id": id_}
    if error is not None:
        msg["error"] = error
    else:
        msg["result"] = result
    sys.stdout.write(json.dumps(msg) + "\n")
    sys.stdout.flush()


def handle(msg):
    """One message. A request the server can't make sense of is an error reply, never the end of the server."""
    try:
        dispatch(msg)
    except Exception as e:  # a malformed request, or a bug here: say so and keep serving
        reply(msg.get("id") if isinstance(msg, dict) else None, error={"code": -32603, "message": "internal error: %s: %s" % (type(e).__name__, e)})


def notification(msg):
    """A method with no id: JSON-RPC 2.0 says it is never answered. (No method and no id is an invalid request.)"""
    return isinstance(msg.get("method"), str) and "id" not in msg


def dispatch(msg):
    if not isinstance(msg, dict):
        reply(None, error={"code": -32600, "message": "invalid request"})
        return
    if notification(msg):
        return   # notifications/initialized, cancelled, ...: nothing here acts on one
    method, id_, params = msg.get("method"), msg.get("id"), msg.get("params")
    if not isinstance(method, str):
        reply(id_, error={"code": -32600, "message": "invalid request: it names no method"})
        return
    if params is None:
        params = {}
    if not isinstance(params, dict):
        reply(id_, error={"code": -32602, "message": "params must be an object"})
        return
    if method == "initialize":
        want = params.get("protocolVersion")
        reply(id_, {"protocolVersion": want if want in SUPPORTED_PROTOCOLS else SUPPORTED_PROTOCOLS[0],
                    "capabilities": {"tools": {"listChanged": False}}, "serverInfo": SERVER_INFO,
                    "instructions": "Magician toolkit for Deadlock mods. Read-only and build tools; install/uninstall and launching the game are CLI-only."})
    elif method == "ping":
        reply(id_, {})
    elif method == "tools/list":
        reply(id_, {"tools": tool_list()})
    elif method == "tools/call":
        if not isinstance(params.get("name"), str):
            reply(id_, error={"code": -32602, "message": "tools/call needs a tool name (a string)"})
            return
        res = call_tool(params.get("name"), params.get("arguments"))
        if res is None:
            reply(id_, error={"code": -32602, "message": "unknown tool: %s" % params.get("name")})
        else:
            reply(id_, res)
    else:
        reply(id_, error={"code": -32601, "message": "method not found: %s" % method})


def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            msg = json.loads(line)
        except ValueError:
            reply(None, error={"code": -32700, "message": "parse error"})
            continue
        if isinstance(msg, list):  # batch
            if not msg:
                reply(None, error={"code": -32600, "message": "invalid request: an empty batch"})
            for m in msg:
                handle(m)
        else:
            handle(msg)


if __name__ == "__main__":
    if hasattr(sys.stdin, "reconfigure"):
        # a byte that is not UTF-8 becomes a parse error for its line, not the end of the server
        sys.stdin.reconfigure(encoding="utf-8", errors="replace")
        sys.stdout.reconfigure(encoding="utf-8")
    main()
