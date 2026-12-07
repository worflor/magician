"""Render the selected surface on the clips that move it most relative to the rest of the model."""

import json
import os
from pathlib import Path
import sys

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import qa_lib as qa


def names(name):
    stem = name.replace("\\", "/").rsplit("/", 1)[-1].lower()
    return stem.removesuffix("_c").removesuffix(".vmat"), stem


def main():
    opts = qa.Opts(qa.args())
    source, out = opts.a[:2]
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    cfg = json.loads(Path(opts.get("--hero-cfg")).read_text(encoding="utf-8"))
    allow = {n for path in cfg["part_materials"] for n in names(path)}
    sc, rig, meshes = qa.open_model(source)
    model = qa.Model(sc, rig, meshes, cfg)
    names_by_index = np.array([bool(set(names(n)) & allow) for n in model.mat_names])
    selected = names_by_index[model.tri_mat]
    if not selected.any():
        raise SystemExit(f"selected compiled materials did not match any exported draw ({', '.join(sorted(allow))})")
    corners = np.unique(model.tris_raw[selected])
    probe = corners[np.linspace(0, len(corners) - 1, min(256, len(corners)), dtype=int)]
    rest = model.rest
    part_triangles = model.tris_raw[selected].tolist()
    rest_triangles = model.tris_raw[~selected].tolist()

    def contacts(pose):
        if not rest_triangles:
            return set()
        points = pose.tolist()
        part_bvh = BVHTree.FromPolygons(points, part_triangles, all_triangles=True)
        body_bvh = BVHTree.FromPolygons(points, rest_triangles, all_triangles=True)
        return {tuple(pair) for pair in part_bvh.overlap(body_bvh)}

    rest_contacts = contacts(rest)
    # Compare in the frame of the parent of the most influential bone in the selected part.
    # Motion of the whole character then cancels, while articulation on the part still registers.
    anchor = np.linspace(0, len(rest) - 1, min(128, len(rest)), dtype=int)
    indices = model.wbone[model.weld[corners]]
    valid = indices[indices >= 0]
    bone = rig.pose.bones.get(model.bone_names[np.bincount(valid).argmax()]) if len(valid) else None
    pivot = bone.parent if bone is not None and bone.parent is not None else bone

    def position(points, bind=False):
        if pivot is None:
            return points[probe] - points[anchor].mean(axis=0)
        frame = pivot.bone.matrix_local if bind else pivot.matrix
        transform = np.asarray((rig.matrix_world @ frame).inverted(), dtype=np.float64)
        return points[probe] @ transform[:3, :3].T + transform[:3, 3]

    rest_part = position(rest, bind=True)
    frames_per_clip = int(opts.get("--frames", "10"))
    sampled = {}
    external = opts.get("--poses-from")
    requested = None
    if external:
        record = json.loads(Path(external).read_text(encoding="utf-8"))
        requested = {row["clip"]: row["frame"] for row in record["rendered"] if row["clip"] != "bind"}
    all_clips = sorted(a.name for a in bpy.data.actions)
    for action in all_clips:
        if requested is not None and action not in requested:
            continue
        qa.clear_clip(rig)
        _, first, last = qa.set_clip(rig, action)
        records = []
        frames = qa.sample_frames(first, last, frames_per_clip) if requested is None else [requested[action]]
        for frame in frames:
            if not first <= frame <= last:
                continue
            sc.frame_set(frame)
            displacement = np.linalg.norm(position(model.posed()) - rest_part, axis=1)
            records.append({"frame": frame, "p90_displacement_m": float(np.quantile(displacement, 0.9))})
        if records:
            sampled[action] = records

    ranked = sorted(sampled, key=lambda c: (-max(e["p90_displacement_m"] for e in sampled[c]), c))
    selected_clips = ranked[:6] if requested is None else [clip for clip in requested if clip in sampled]
    qa.workbench(sc, "TEXTURE", res=int(opts.get("--res", "480")))
    rendered = []
    for i, name in enumerate([None, *selected_clips]):
        qa.clear_clip(rig)
        chosen = max(sampled[name], key=lambda e: e["p90_displacement_m"]) if name is not None else {"frame": 0}
        if name is not None:
            qa.set_clip(rig, name)
        sc.frame_set(chosen["frame"])
        pose = model.posed(rest=name is None)
        points = pose[corners]
        lo, hi = map(Vector, (points.min(axis=0), points.max(axis=0)))
        info = dict(chosen, clip=name or "bind", frames={})
        frame_contacts = contacts(pose)
        info["triangle_contacts"] = len(frame_contacts)
        info["contacts_absent_at_bind"] = len(frame_contacts - rest_contacts)
        for view in ("front", "below"):
            qa.place_camera(sc, view, lo, hi, res=int(opts.get("--res", "480")))
            filename = f"{i:02}-{view}.png"
            sc.render.filepath = str(out / filename)
            bpy.ops.render.render(write_still=True)
            info["frames"][view] = filename
        rendered.append(info)
    (out / "part.json").write_text(json.dumps({
        "selector": cfg["part_mesh"], "materials": cfg["part_materials"], "triangles": int(selected.sum()),
        "motion_frame_bone": pivot.name if pivot is not None else None,
        "rendered": rendered, "sampled_frames": sampled,
        "omitted_from_render": [c for c in all_clips if c not in selected_clips],
        "requested_poses_unavailable": [] if requested is None else [dict(clip=c, frame=f) for c, f in requested.items() if c not in sampled],
    }, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
