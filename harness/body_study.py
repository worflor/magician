"""Measure bind-pose mesh sections along the imported skeleton.

blender -b -t 4 --python-exit-code 1 -P body_study.py -- model.glb output
  [--rig NAME] [--mesh NAME] [--material NAME] [--span FROM TO] [--at FRACTION]

A .blend may also be used as input. Section planes are normal to joint spans.
The default spans are the rig's actual parent-child links. Names are identifiers,
so the same study measures tails, wings and digitigrade legs without a hero profile.
"""
import argparse
from collections import Counter, defaultdict
from itertools import product
import json
import math
from pathlib import Path
import sys

import bpy
import numpy as np


def cross(a, b, c):
    return (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])


def tape_perimeter(points):
    """A taut tape follows the convex hull of the selected contour."""
    points = sorted(set(points))
    hull = []
    for ordered in (points, reversed(points)):
        side = []
        for p in ordered:
            while len(side) >= 2 and cross(side[-2], side[-1], p) <= 0:
                side.pop()
            side.append(p)
        hull.extend(side[:-1])
    return sum(math.dist(a, b) for a, b in zip(hull, hull[1:] + hull[:1]))


def contains_origin(points):
    """Ray parity in the section plane, measured from the joint axis."""
    inside = False
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        if (ay > 0) != (by > 0) and ax + (bx - ax) * (-ay) / (by - ay) > 0:
            inside = not inside
    return inside


def contours(segments, tolerance):
    cells = defaultdict(list)
    points = []
    neighbors = defaultdict(set)
    edge_weights = {}

    def weld(point):
        key = tuple(math.floor(n / tolerance) for n in point)
        for dx, dy in product((-1, 0, 1), repeat=2):
            for index in cells.get((key[0] + dx, key[1] + dy), ()):
                if math.dist(points[index], point) <= tolerance:
                    return index
        index = len(points)
        points.append(point)
        cells[key].append(index)
        return index

    for a, b, weights in segments:
        u, v = weld(a), weld(b)
        if u != v:
            neighbors[u].add(v)
            neighbors[v].add(u)
            edge_weights.setdefault(tuple(sorted((u, v))), weights)

    unseen = set(neighbors)
    closed = []
    open_count = 0
    while unseen:
        first = min(unseen)
        stack = [first]
        component = {first}
        while stack:
            for n in neighbors[stack.pop()] - component:
                component.add(n)
                stack.append(n)
        unseen -= component
        if len(component) < 3 or any(len(neighbors[n]) != 2 for n in component):
            open_count += 1
            continue
        order = [first]
        prev, current = first, min(neighbors[first])
        while current != first:
            order.append(current)
            prev, current = current, next(iter(neighbors[current] - {prev}))
        influences = Counter()
        for a, b in zip(order, order[1:] + order[:1]):
            length = math.dist(points[a], points[b])
            for name, weight in edge_weights[tuple(sorted((a, b)))].items():
                influences[name] += length * weight
        closed.append(([points[i] for i in order], influences))
    return closed, open_count


def measure(vertices, triangles, origin, axis, epsilon, vertex_weights=None):
    ref = axis.orthogonal().normalized()
    across = axis.cross(ref)
    relative = vertices - tuple(origin)
    heights = np.einsum("ij,j->i", relative, tuple(axis))
    samples = heights[triangles]
    # Include actual coplanar edges from adjoining triangles. Faces resting
    # entirely in the plane have no single intersection segment.
    crosses = ((samples.min(axis=1) <= epsilon) &
               (samples.max(axis=1) >= -epsilon) &
               (np.abs(samples).max(axis=1) > epsilon))
    segments = []
    for ids, signed in zip(triangles[crosses], samples[crosses]):
        hits = [relative[i] for i, z in zip(ids, signed) if abs(z) <= epsilon]
        for a, b in ((0, 1), (1, 2), (2, 0)):
            za, zb = signed[a], signed[b]
            if (za < -epsilon and zb > epsilon) or (zb < -epsilon and za > epsilon):
                start, end = relative[ids[a]], relative[ids[b]]
                hits.append(start + (end - start) * (za / (za - zb)))
        if len(hits) == 2:
            a, b = [tuple(float(p @ v) for v in (ref, across)) for p in hits]
            weights = Counter()
            if vertex_weights is not None:
                for i in ids:
                    weights.update(vertex_weights[i])
                weights = {name: weight / 3 for name, weight in weights.items()}
            segments.append((a, b, weights))
    closed, open_count = contours(segments, epsilon * 4)
    enclosing = [(loop, influences) for loop, influences in closed if contains_origin(loop)]
    report = {"closed_contours": len(closed), "open_contours": open_count,
              "enclosing_contours": len(enclosing)}
    if len(enclosing) == 1:
        loop, influences = enclosing[0]
        perimeter = sum(math.dist(a, b) for a, b in zip(loop, loop[1:] + loop[:1]))
        report.update(status="measured", tape_girth=tape_perimeter(loop),
                      contour_perimeter=perimeter,
                      skin_weights={name: value / perimeter for name, value in influences.most_common()})
    elif enclosing:
        report["status"] = "ambiguous"
    else:
        report["status"] = "no_closed_contour_around_axis"
    return report


def read_surface(meshes, materials, deform_joints):
    vertices, triangles, vertex_weights, used = [], [], [], set()
    for obj in meshes:
        mesh = obj.data
        mesh.calc_loop_triangles()
        names = [slot.material.name if slot.material else None for slot in obj.material_slots]
        selected = []
        for tri in mesh.loop_triangles:
            name = names[tri.material_index] if tri.material_index < len(names) else None
            if not materials or name in materials:
                selected.append(tri.vertices[:])
                if name:
                    used.add(name)
        if selected:
            offset = sum(len(points) for points in vertices)
            vertices.append(np.asarray([tuple(obj.matrix_world @ v.co) for v in mesh.vertices]))
            triangles.append(np.asarray(selected) + offset)
            groups = {g.index: g.name for g in obj.vertex_groups if g.name in deform_joints}
            for vertex in mesh.vertices:
                weights = {groups[g.group]: g.weight for g in vertex.groups if g.group in groups and g.weight > 0}
                total = sum(weights.values())
                vertex_weights.append({name: value / total for name, value in weights.items()})
    if not triangles:
        raise ValueError("no triangles matched the selected meshes and materials")
    missing = set(materials) - used
    if missing:
        raise ValueError(f"materials not found on selected faces: {', '.join(sorted(missing))}")
    return np.concatenate(vertices), np.concatenate(triangles), vertex_weights, sorted(used)


def run(args):
    if args.model.suffix.lower() == ".blend":
        bpy.ops.wm.open_mainfile(filepath=str(args.model))
    else:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=str(args.model))
    scene = bpy.context.scene
    rigs = [o for o in scene.objects if o.type == "ARMATURE"]
    armatures = [o for o in rigs if not args.rig or o.name == args.rig]
    if len(armatures) != 1:
        raise ValueError(f"select one armature with --rig. Available: {', '.join(o.name for o in rigs)}")
    rig = armatures[0]
    rig.data.pose_position = "REST"
    bpy.context.view_layer.update()
    bound = [o for o in scene.objects if o.type == "MESH"
             and any(m.type == "ARMATURE" and m.object == rig for m in o.modifiers)]
    meshes = [o for o in bound if o.name in args.mesh] if args.mesh else [o for o in bound if not o.hide_render]
    missing = set(args.mesh) - {o.name for o in meshes}
    if missing or not meshes:
        raise ValueError(f"select rig-bound meshes with --mesh. Available: {', '.join(o.name for o in bound)}")
    vertices, triangles, weights, materials = read_surface(
        meshes, args.material, {b.name for b in rig.data.bones if b.use_deform})
    extent = float(np.linalg.norm(np.ptp(vertices[np.unique(triangles)], axis=0)))
    if not math.isfinite(extent) or extent == 0:
        raise ValueError("selected surface has invalid or zero extent")
    eps = extent * 1e-7
    joints = {b.name: rig.matrix_world @ b.head_local for b in rig.data.bones}
    graph = {b.name: b.parent.name if b.parent else None for b in rig.data.bones}
    spans = args.span or [(parent, child) for child, parent in graph.items() if parent]
    unknown = {name for a, b in spans for name in (a, b) if name not in joints}
    if unknown:
        raise ValueError(f"unknown joints: {', '.join(sorted(unknown))}")
    sections = []
    for a, b in spans:
        direction = joints[b] - joints[a]
        length = direction.length
        span = {"from": a, "to": b, "length": length, "samples": []}
        sections.append(span)
        if length <= eps:
            span["status"] = "coincident_joints"
            continue
        span["status"] = "sampled"
        axis = direction.normalized()
        for f in args.at or (0.25, 0.5, 0.75):
            point = joints[a] + direction * f
            sample = measure(vertices, triangles, point, axis, eps, weights)
            if "skin_weights" in sample:
                sample["span_weight_fraction"] = sum(sample["skin_weights"].get(n, 0.0) for n in (a, b))
            span["samples"].append(dict(sample, fraction=f, center=list(point), normal=list(axis)))
    report = {
        "schema": "magician.body-study/1",
        "space": "Blender world units in bind pose",
        "rig": rig.name,
        "surface": {"meshes": [m.name for m in meshes], "materials": materials,
                    "material_filter": args.material},
        "joints": [{"name": n, "parent": graph[n], "position": list(p)} for n, p in joints.items()],
        "spans": sections,
    }
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / "body_study.json").write_text(json.dumps(report, indent=2, allow_nan=False) + "\n", encoding="utf8")
    if args.save_blend:
        bpy.ops.wm.save_as_mainfile(filepath=str(args.out / "body_study.blend"))
    print("STUDY_SAVED", args.out / "body_study.json")


def fraction(value):
    f = float(value)
    if not 0 < f < 1:
        raise argparse.ArgumentTypeError("fractions must be strictly between zero and one")
    return f


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=lambda p: Path(p).resolve())
    parser.add_argument("out", type=lambda p: Path(p).resolve())
    parser.add_argument("--rig")
    parser.add_argument("--mesh", action="append", default=[])
    parser.add_argument("--material", action="append", default=[])
    parser.add_argument("--span", action="append", nargs=2, metavar=("FROM", "TO"))
    parser.add_argument("--at", action="append", type=fraction)
    parser.add_argument("--save-blend", action="store_true", help="save an untrimmed bind-pose reference")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    try:
        run(args)
    except ValueError as e:
        parser.error(str(e))


if __name__ == "__main__":
    main()
