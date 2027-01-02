# Magician MCP server

Magician's CLI as structured tools for AI agents: call a function, get JSON, instead of parsing CLI text. It is the agent-facing half of Magician's headless contract ([commands](../docs/reference/commands.md#driving-it-from-a-script)). It is Python standard library only (3.8 or newer; CI runs it on 3.11), implements MCP itself (JSON-RPC 2.0 over stdio: `initialize`, `ping`, `tools/list`, `tools/call`), and every tool runs the release binary as a subprocess.

## Register it

Add this to the `.mcp.json` of the project (or to the `mcpServers` object of your user MCP settings), with the path to your checkout (on Windows, a path such as `C:/path/to/magician/mcp/server.py` works as written, and `python3` is the command on most Linux systems):

```json
{
  "mcpServers": {
    "magician": {
      "command": "python",
      "args": ["/path/to/magician/mcp/server.py"]
    }
  }
}
```

From a terminal the same server is `python <magician>/mcp/server.py`; any MCP client that speaks stdio can run it. Nothing in the repository edits a settings file: registering it is yours to do.

The server runs `target/release/magician` (`magician.exe` on Windows), or the one in `target/mcp-build/release/` or in `$CARGO_TARGET_DIR/release/`, whichever is newest; `MAGICIAN_BIN` in the entry's `"env"` pins another binary. Build it with `cargo build --release`. Each call's output goes to a log file under `mcp/logs` (`MAGICIAN_MCP_LOGS` moves them).

## Tools

| Tool | Arguments | Returns |
|---|---|---|
| `check` | `mod` (its folder or `mod.toml`, or a pak or a folder of paks), `hero`, `light`, `policy` | the mod's one verdict on the installed build (`magician.check/1`): `verdict` (ok, re-prove, broken), `label`, `steps[]` (lint, grade, drift, scene, each with its state), the grade record, `next[]`; `ok` when the verdict is ok. For paks with no `mod.toml`, `init` writes one in a temporary folder that is removed after, and `drafted` says what it took them for. The first call on a new build may capture its baseline into the reference folder |
| `doctor` | `mod` | read-only: is this machine ready (`magician.doctor/1`): `checks[]` (name, state ok, todo, skip or fail, detail, fix), `failing`, `todo`; `ok` when nothing fails |
| `rules` | | every lint rule: code, name, severity, fair_play, in_game (`magician.rules/1`) |
| `lint` | `vpk`, `deep`, `allow` (one or a list), `policy` | the lint run (`magician.lint/1`): `findings[]` (code, name, severity, path, message, `in_game`, allowed, reason, optional `allow_line`), `unchecked[]`, `counts`, `stale_allowances`, `depth`, `build`; `ok` when no error |
| `mesh` | `vpk`, `model`, `against`, `with[]` | `verdict` (PASS / ATTENTION / FAIL), `lods[]`, `stats` (bones, shells, textures, envelope, symmetry, shape families), `silhouettes[]` (each straight view against Valve's: `percent_of_valve`, IoU, pixels added and lost), `angled[]` (the same from seventeen other angles), `findings[]` with `in_game`. No PNG is written |
| `cloth` | `vpk`, `model`, `against`, `shapes`, `zeta` | `magician.cloth/1`: `summary[]` (name, ours, valve), every chain's figures and what its joints were given, the damping to type with `zeta`, the shapes with `shapes` |
| `grade` | `vpk` or `vpks[]`, `hero` (lash, Lash, hero_lash or a model path) or `mod`, `light`, `target`, `allow[]`, `policy` | the grade record (`magician.grade/3`): `label`, `broken`, `description` (kind, rubric, `groups[]` with state and what was counted, `criteria[]` with their measured coverage, `notes[]`), `identity`, `fair_play` (state, checks run and not run, violations, allowances with value and limit, advisories), `freshness`, `rights`, `release_gate` (blockers, warnings), `next_steps`, `policy` fingerprint; `ok` when the gate passes |
| `release` | `addon`, `hero`, `with[]`, `out`, `mod`, `no_compile`, `policy` | long-running: the release (`magician.release/1`): departments, the lint run and the grade record inside, the report path; `ok` when lint passed |
| `drift` | `vpks[]`, `from`, `to` | per pak (`magician.drift/1`): state (clean, re-prove, broken), changed and removed originals, broken references, lost bones and graph parameters, contract breaches |
| `patchday` | `capture`, `from`, `mods[]` | the patch-day check (`magician.patchday/1`): baseline, install state, each mod's drift from its last proven build, manifests, `verdict` (clear, re-prove, broken). `capture` writes only to the reference folder |
| `policy` | `policy` | every judgement value in force (`magician.policy/1`): `entries[]` (key, value, source), and under `policy` the `fingerprint` a grade records |
| `build` | `addon`, `out`, `no_compile`, `policy` | long-running: the build (`magician.build/1`): `ok`, `compile` (with the compiler's error lines when it failed), `left_out[]` and the lint run inside |
| `install_status` | | read-only: the ledger (`magician.install-status/1`): `build`, `addons_search_path`, `backup`, `paks[]` (name, crc, owner, state, renamed_from), `shared_paths`, `unread_paks` |
| `csdk` | | read-only: which CSDK this is (`magician.csdk/1`): its version and the evidence, every binary set and which hold a compiler, the build its own files came from, each known gap and whether `build` works round it |
| `material` | `action` (inspect, diff, verify), `material`, `other`, `against_valve`, `addon`, `pak` | read-only: a material as data (`magician.material/1`), two side by side or one against Valve's (`magician.material-diff/1`, `ok` when nothing differs), or an addon's compiled materials held to their sources (`ok` when all hold). `export` and `apply` write files and are not here |
| `expr` | `expression` or `material`, `attrs[]`, `caps[]` | read-only: a material expression's range, cost and mistakes (`magician.expr/1`), or every one a material has, compiled ones read back as text; `ok` when each is bounded and nothing is wrong |
| `project` | `mod` | read-only: a mod project's declared identity, owners and local archives (`magician.project/1`) |
| `inspect` | `mod`, `part`, `over` | read-only: the draws, materials and bones that make a part of a mod's hero, and the pak each file comes from (`magician.part/1`) |
| `scene_check` | `patch` | read-only: whether a hero scene patch still fits the installed game's map (`magician.scene-check/1`) |
| `changes` | `file` (`<pak.vpk>:<path>`, a compiled file, or a pak), `other` | read-only: what a mod changed in an effect, a sound, a stack, a clip or a data file against Valve's (`magician.changes/1`): `files[]`, each with every value that differs and both values; `ok` when nothing differs |
| `refs` | `vpk`, `path`, `with` | `magician.refs/1`: `blocks`, `references[]` (path, resolves, found: pak, game, missing or unknown), `unresolved`, as lint resolves |
| `diff` | `a`, `b`, `limit` | `magician.diff/1`: whether two paks are the same mod, `counts`, `changes[]`, each changed file with what differs in it (`differences[]`); `ok` when no file differs in what it holds |
| `init` | `sources` (paks, archives or one addon folder), `out`, `hero`, `slug`, `name`, `force` | writes a `mod.toml` (`magician.init/1`); with `out` the paks are copied there. Refuses to write into the game's folder |
| `heroes` | `heroes` | the installed build's hero table (`magician.heroes/1`) |
| `headless_check` | `targets` (mod folder, `mod.toml` or paks), `paks`, `hero`, `map`, `seats`, `limit`, `fresh` | long-running: what a mod changes for the game's own server, run with no window (`magician.headless-check/1`); `ok` when nothing differs |
| `ls` | `vpk`, `prefix`, `limit` | `magician.ls/1`: `files[]` (vpk, path, crc, size), `total`, `truncated` |
| `dump` | `vpk`, `path`, `block`, `max_chars` | `magician.dump/1`: a KV3 block's text, a texture's header or a sound's length and level, `truncated` |
| `new` | `hero`, `dir`, `slug`, `name`, `author` | a mod folder from nothing (`magician.new/1`): a `mod.toml` naming the hero's real model, an addon folder, a package and a README. Never over a mod, never in the game's folder |
| `footprint` | `hero`, `list` | everything a hero is made of, from the game's own data (`magician.footprint/1`): counts by kind, every file with `list` |
| `scan` | `vpk`, `prefix`, `with[]` | `magician.scan/1`: files that don't parse, damaged ones, and references found in neither the paks given nor the game |
| `textures` | `vpk`, `prefix`, `list` | `magician.textures/1`: a pak's texture formats, and the sizes that are not a power of two |
| `kv` | `vpk`, `prefix`, `key`, `block`, `max_chars` | `magician.kv/1`: every value under a key holding `key`, in the compiled files under `prefix` |
| `rubric` | `policy` | `magician.rubric/1`: the grading criteria with their groups and weights, and the fair-play classes in force |
| `pack` | `sources[]`, `out`, `only[]`, `allow[]`, `deep`, `policy`, `max_chars` | folders and paks as one pak, then its lint (`magician.pack/1`); `ok` when lint passed. Never into the game's folder |
| `unpack` | `vpk`, `out`, `prefix` | a pak's files in a new or empty folder (`magician.unpack/1`); a damaged one is named and left out |
| `verify` | `vpk`, `key`, `summary`, `limit` | `magician.verify/1`: `decoded`, `marked`, `pooled` (z, log10_p, payload); each texture without `summary` |

Every tool takes an optional `timeout` (seconds). A call is held to the tool's schema before anything runs: an argument the tool doesn't have, one that is missing and a value of the wrong kind are each named. Results carry `run` (`exit_code`, `meaning`: clean, broken, usage error, refused, re-prove or update available, `timed_out`, `seconds`, `log`). Failures come back as `isError: true` with `{"ok": false, "error": ...}`; a lint with errors is a normal result with `ok: false`.

## Long-running commands

Every tool runs with a timeout (defaults: `release` and `build` 1800 s, `check` and `headless_check` 900 s, `grade` and `patchday` 600 s, `lint` 300 s). On timeout the whole process tree is killed and the call returns an error naming the log. `release` and `build` never wait on another build's lock (`--no-wait`): they fail at once and say who holds it. The full output is always in the log file; the result carries the summary and the path.

## Safety

No tool installs, uninstalls or starts the game's client, and the server refuses any sub-command outside its allow-list (`install` is reachable only as the read-only `--status`, `material` only as `inspect`, `diff` and `verify`, `scene` only as `check`, and `headless` only as `check`, which runs the game's server in a private folder of its own and ends it). `init`, `new`, `build`, `release`, `pack` and `unpack` will not write into the game's folder. Installing stays a CLI call that a person or a pipeline makes on purpose: `magician install`, `magician uninstall`, `magician session`, `magician reprove`. An argument that starts with `-` is refused, so a path cannot smuggle in a flag.

## JSON from the CLI

Every tool runs its command with `--json` and reads that one document from stdout; stderr goes to the log. `mesh` reads the file `--json-out` writes.

## Test

```
python mcp/test_server.py [path/to/small/pakNN_dir.vpk]
```

Starts the server, lists the tools, calls `rules`, `doctor`, `policy` (a good one and a bad file), `lint` (light and deep), `grade` (a pak with nothing of the hero: not graded, the gate blocked), `check`, `patchday`, `ls`, `install_status`, `csdk` and `material`, then on a small made-up game folder `diff`, `init`, `check` on a pak, `verify` and the errors of the rest, and checks the JSON shape, the error paths and that no install tool exists. Without an argument (or `MAGICIAN_TEST_PAK`) it packs a one-file pak of its own; the lint, grade, check and patchday calls need the game and are skipped, with a line saying so, when it isn't found.
