"""Exercise the toolkit from an extracted archive, with an isolated game tree."""

import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib


def minimal_vpk(path, data=b"fixture"):
    tree = (b"vmdl_c\0models\0probe\0" +
            struct.pack("<IHHIIH", zlib.crc32(data), 0, 0x7fff, 0, len(data), 0xffff) + b"\0\0\0")
    path.write_bytes(struct.pack("<7I", 0x55aa1234, 2, len(tree), len(data), 0, 0, 0) + tree + data)


def run(root, work):
    exe = root / ("magician.exe" if os.name == "nt" else "magician")
    env = dict(os.environ, MAGICIAN_HOME=str(root), MAGICIAN_REFERENCE=str(work / "reference"),
               MAGICIAN_CONFIG=str(work / "settings"))
    for key in ("MAGICIAN_BIN", "MAGICIAN_EXE", "CARGO_TARGET_DIR"):
        env.pop(key, None)
    env["MAGICIAN_MCP_LOGS"] = str(work / "mcp-logs")
    cli = subprocess.run([str(exe), "--version"], cwd=work, env=env, timeout=30, check=True, capture_output=True, text=True)
    if not cli.stdout.startswith("magician "):
        raise RuntimeError(cli.stdout)
    requests = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                                                   "clientInfo": {"name": "release-smoke", "version": "1"}}},
        {"id": 2, "method": "tools/list", "params": {}},
        {"id": 3, "method": "tools/call", "params": {"name": "rules", "arguments": {"rule": "M050"}}},
    ]
    mcp = subprocess.run([sys.executable, "-I", str(root / "mcp/server.py")], cwd=work, env=env, timeout=45,
                         input="".join(json.dumps(dict(r, jsonrpc="2.0")) + "\n" for r in requests),
                         capture_output=True, text=True, check=True)
    replies = {row["id"]: row for row in (json.loads(line) for line in mcp.stdout.splitlines())}
    if not replies.get(2, {}).get("result", {}).get("tools") or replies.get(3, {}).get("result", {}).get("isError", True):
        raise RuntimeError(f"MCP rules/capabilities: {mcp.stdout}\n{mcp.stderr}")
    if not (root / "cinema/film.py").is_file() or not (root / "qa/qa_part.py").is_file():
        raise RuntimeError("the archive lacks a film or QA entry point")
    film = subprocess.run([sys.executable, "-I", str(root / "cinema/replay.py"), "film"], cwd=work, env=env,
                          timeout=30, capture_output=True, text=True)
    if film.returncode != 1 or "replay.py film" not in film.stderr:
        raise RuntimeError(f"the session film entry point did not reach its usage check: {film.stderr}")

    citadel = work / "game/citadel"
    citadel.mkdir(parents=True)
    (citadel / "steam.inf").write_text("ClientVersion=1234\n", encoding="utf-8")
    minimal_vpk(citadel / "pak01_dir.vpk")
    env["DEADLOCK_GAME"] = str(citadel.parent)
    scene = work / "probe.json"
    scene.write_text(json.dumps({"model": "models/probe.vmdl_c", "clip_sets": {}}), encoding="utf-8")
    mod = work / "pak10_dir.vpk"
    minimal_vpk(mod)
    marker = "QA subprocess reached"
    if os.name == "nt":
        standin = work / "blender.cmd"
        standin.write_text(f"@echo {marker}\n", encoding="ascii")
    else:
        standin = work / "blender"
        standin.write_text(f"#!/bin/sh\nprintf '%s\\n' '{marker}'\n", encoding="ascii")
        standin.chmod(0o755)
    env["BLENDER"] = str(standin)
    qa = [sys.executable, "-I", str(root / "qa/run_qa.py"), "--hero", str(scene), "--vpk", str(mod),
          "--work", str(work / "qa-work"), "--out", str(work / "qa-report")]
    bad = subprocess.run(qa + ["--steps", "motoin"], cwd=work, env=env, capture_output=True, text=True, timeout=30)
    if bad.returncode != 2 or "unknown QA step" not in bad.stderr:
        raise RuntimeError(f"the offline runner did not reject a misspelled stage: {bad.stderr}")
    subprocess.run(qa + ["--steps", "geo", "--who", "ours"], cwd=work, env=env, timeout=45, check=True)
    if marker not in (work / "qa-report/geo_ours.log").read_text(encoding="utf-8"):
        raise RuntimeError("the geometry analysis subprocess was not started")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("toolkit", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="magician-release-smoke-") as scratch:
        run(args.toolkit.resolve(), Path(scratch))
    print("Extracted release: CLI, MCP rules, film entry point, and offline QA launch passed")


if __name__ == "__main__":
    main()
