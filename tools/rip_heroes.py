"""Rip Deadlock hero models to Blender-ready .glb (materials and textures embedded) for reference work.

    python -I tools/rip_heroes.py                         every hero with a real model
    python -I tools/rip_heroes.py --hero lash,sinclair    by display name or internal key
    python -I tools/rip_heroes.py --hero lash --animations [--force] [--root DIR] [--game DIR] [--cli PATH]

Reads the live game data, never a hardcoded list: heroes.vdata gives each hero's model path,
citadel_gc_hero_names_english.txt its display name. Output is keyed by game build (steam.inf ClientVersion), so
references from different patches never mix:

    <root>/<build>/heroes/<display-slug>/<model>.glb      model, materials and textures (and clips with --animations)
    <root>/<build>/heroes/INDEX.md                        hero -> internal key -> VPK path -> glb

--root is the reference folder by default, --game the game's citadel folder and --cli the Source 2 Viewer CLI, each
found as the magician CLI finds them (ingame/gamepaths.py). Valve's assets: reference only. Never commit or
redistribute these files. Standard library only; runs wherever Source 2 Viewer's CLI does (Windows, Linux, macOS).
tools/rip-heroes.ps1 is the same with PowerShell's options.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ingame"))
import gamepaths  # noqa: E402

PLACEHOLDER = "models/heroes_wip/gen_man/gen_man.vmdl"


def slug(s):
    return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")


def groups(models, names):
    """[(model, keys, display, slug)]: hero keys grouped by model (several share placeholder models like gen_man).
    When several keys share one model, the owner is the key whose name matches the model file (hero_lash ->
    lash.vmdl); the others show in INDEX.md."""
    by_model = {}
    for k, m in models.items():
        by_model.setdefault(m, []).append(k)
    out = []
    for model in sorted(by_model):
        keys = sorted(by_model[model])
        base = os.path.splitext(os.path.basename(model))[0]
        owner = next((k for k in keys if k[len("hero_"):] == base), None)
        named = [k for k in keys if names.get(k)]
        if model == PLACEHOLDER:
            display = "Placeholder Body (gen_man)"
        elif owner and names.get(owner):
            display = names[owner]
        elif named:
            display = " + ".join(dict.fromkeys(names[k] for k in named))
        else:
            display = " + ".join(keys)
        out.append((model, keys, display, "_placeholder-gen-man" if model == PLACEHOLDER else slug(display)))
    return out


def digest(path):
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def glb_features(path):
    with open(path, "rb") as f:
        head = f.read(20)
        if len(head) != 20 or head[:4] != b"glTF" or head[16:20] != b"JSON":
            raise ValueError(f"invalid GLB header in {path}")
        data = json.loads(f.read(int.from_bytes(head[12:16], "little")))
    if not data.get("meshes"):
        raise ValueError(f"no meshes in {path}")
    return len(data.get("animations", []))


def main(argv):
    o = {"hero": None, "animations": False, "force": False, "root": None, "game": None, "cli": None}
    i = 0
    while i < len(argv):
        a = argv[i]
        if a in ("--help", "-h"):
            print(__doc__)
            return 0
        if a in ("--animations", "--force"):
            o[a[2:]] = True
        elif a in ("--hero", "--root", "--game", "--cli") and i + 1 < len(argv):
            o[a[2:]] = argv[i + 1]
            i += 1
        else:
            print(f"rip_heroes: unknown or incomplete argument {a!r}\n\n{__doc__}", file=sys.stderr)
            return 2
        i += 1
    try:
        game = o["game"] or gamepaths.citadel()
    except LookupError as e:
        print(f"rip_heroes: {e}", file=sys.stderr)
        return 2
    root = o["root"] or gamepaths.reference()
    cli = o["cli"] or gamepaths.vrf()
    cli = cli if os.path.isfile(cli) else (shutil.which(cli) or cli)
    vpk = os.path.join(game, "pak01_dir.vpk")
    for p in (vpk, cli):
        if not os.path.isfile(p):
            print(f"rip_heroes: missing: {p}", file=sys.stderr)
            return 2
    game, cli = os.path.abspath(game), os.path.abspath(cli)
    vpk = os.path.join(game, "pak01_dir.vpk")
    want = [h.strip() for h in o["hero"].split(",")] if o["hero"] else []
    table = subprocess.run([gamepaths.magician(), "heroes", *want, "--game", os.path.dirname(game), "--json"],
                           capture_output=True, text=True, encoding="utf-8")
    if table.returncode:
        print(table.stderr.strip(), file=sys.stderr)
        return table.returncode
    record = json.loads(table.stdout)
    build = record["build"]
    for hero in record["heroes"]:
        if want and not hero["model"]:
            print(f"rip_heroes: {hero['name']} has no model path on build {build}", file=sys.stderr)
            return 2
    models = {h["key"]: h["model"] for h in record["heroes"] if h["model"]}
    names = {h["key"]: h["name"] for h in record["heroes"]}
    out = os.path.join(root, build, "heroes")
    os.makedirs(out, exist_ok=True)
    identity = {"build": build, "exporter_sha256": digest(cli), "archive_index_sha256": digest(vpk),
                "script_sha256": digest(__file__)}

    rows = []
    failed = False
    for model, keys, display, sl in groups(models, names):
        dest = os.path.join(out, sl)
        glb_name = os.path.splitext(os.path.basename(model))[0] + ".glb"
        glb = os.path.join(dest, glb_name)
        sidecar = glb + ".json"
        inputs = dict(identity, model=model)
        try:
            with open(sidecar, encoding="utf-8") as f:
                prior = json.load(f)
            reuse = prior["inputs"] == inputs and prior["sha256"] == digest(glb) and (not o["animations"] or prior["animations"] > 0)
        except (OSError, ValueError, KeyError):
            reuse = False
        if reuse and not o["force"]:
            print(f"skip  {display} (verified matching export)")
        else:
            os.makedirs(dest, exist_ok=True)
            with tempfile.TemporaryDirectory(prefix="export-", dir=dest) as tmp:
                args = [cli, "-i", vpk, "-f", model + "_c", "-o", tmp, "--gltf_export_format", "glb",
                        "--gltf_export_materials", "--gltf_textures_adapt", "--quiet"]
                if o["animations"]:
                    args.append("--gltf_export_animations")
                rc = subprocess.run(args, stdout=subprocess.DEVNULL, cwd=tmp).returncode
                candidate = os.path.join(tmp, *model.split("/")[:-1], glb_name)
                try:
                    if rc:
                        raise ValueError(f"exporter exited {rc}")
                    animations = glb_features(candidate)
                    if o["animations"] and not animations:
                        raise ValueError("the exporter produced no animation clips for this model")
                except (OSError, ValueError) as e:
                    print(f"{display} ({model}): {e}", file=sys.stderr)
                    rows.append((display, ", ".join(keys), model, "(no export)", "-"))
                    failed |= bool(want) or bool(rc) or o["animations"]
                    continue
                for name in os.listdir(os.path.dirname(candidate)):
                    p = os.path.join(os.path.dirname(candidate), name)
                    if os.path.isfile(p):
                        os.replace(p, os.path.join(dest, name))
                saved = os.path.join(tmp, "reference.json")
                with open(saved, "w", encoding="utf-8") as f:
                    json.dump({"inputs": inputs, "sha256": digest(glb), "animations": animations,
                               "requested": {"animations": o["animations"], "materials": True}}, f, indent=2)
                os.replace(saved, sidecar)
            print(f"rip   {display:<28} {model}")
        size = f"{os.path.getsize(glb) / (1 << 20):,.0f} MB" if os.path.isfile(glb) else "?"
        rows.append((display, ", ".join(keys), model, f"{sl}/{glb_name}", size))

    if not want:
        md = [f"# Deadlock hero reference models, build {build}", "",
              "Ripped from `pak01_dir.vpk` with Source 2 Viewer. Reference only: never commit or redistribute.", "",
              "| Hero | Internal keys | VPK path | glb | Size |", "|---|---|---|---|---|"]
        md += [f"| {d} | {k} | `{v}` | `{g}` | {s} |" for d, k, v, g, s in sorted(rows)]
        with open(os.path.join(out, "INDEX.md"), "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(md) + "\n")
        print(f"index {os.path.join(out, 'INDEX.md')}")
    return int(failed)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
