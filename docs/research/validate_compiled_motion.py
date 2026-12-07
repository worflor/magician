"""Validate motion contracts on locally exported compiled clip tracks."""

import argparse
import ast
import json
from pathlib import Path
import re

import numpy as np

from motion_continuity import conj, judge_contract, motion_mismatch, pose, qmul


def open_trace(path):
    clips = json.loads(path.read_text(encoding="utf-8-sig"))
    return {row["clip"]: dict(row, frames=np.asarray(row["frames"])) for row in clips}


def unit(q):
    return q / np.linalg.norm(q, axis=-1, keepdims=True)


def rotation_vector(q):
    q = unit(q)
    q = np.where(q[..., 3:] < 0, -q, q)
    s = np.linalg.norm(q[..., :3], axis=-1, keepdims=True)
    return q[..., :3] * (2*np.arctan2(s, q[..., 3:])/np.maximum(s, 1e-15))


def tangent(q, angular_velocity):
    return qmul(np.r_[angular_velocity/2, 0.], q)


def endpoint(q, x, w, v):
    return pose(np.array([q, tangent(q, w)]), np.array([x, v]))


def validate_sampled_seams(row, bones):
    """Cuts in real clips with explicit C0/C1 contracts and controlled splices."""
    frames = row["frames"]
    n = len(frames)
    if row["additive"] or n < 3 or row["duration"] <= 0:
        return {"skipped": True}
    dt = row["duration"] / (n-1)
    results = {}
    for name in bones:
        j = row["bones"].index(name)
        q = unit(frames[:,j,:4])
        x = frames[:,j,4:7]
        # These one-sided tangents are for a declared SLERP/linear playback model.
        w = rotation_vector(qmul(q[1:], conj(q[:-1]))) / dt
        v = np.diff(x, axis=0) / dt
        risk = []
        legal = breaks = unknown = 0
        for i in range(1,n-1):
            left = endpoint(q[i], x[i], w[i-1], v[i-1])
            right = endpoint(q[i], x[i], w[i], v[i])
            measures = motion_mismatch(left, right)
            c0 = judge_contract(measures, [[.001,.001],[None,None]], [[1e-7,1e-7],[None,None]])
            assert c0["status"] == "satisfied", (name, i, c0)
            legal += 1
            risk.append(measures[1].tolist())
            # Known break: equal pose, imposed 3 rad/s angular jump on top of the real incoming tangent.
            # The same seam satisfies C0 because a change of speed alone is allowed there.
            if i % 4 == 0:
                injected = endpoint(q[i], x[i], w[i-1] + [0.,0.,3.], v[i-1])
                distances = motion_mismatch(left, injected)
                assert np.isclose(distances[1,0], np.degrees(3), atol=1e-7)
                assert judge_contract(distances, [[.001,.001],[None,None]], [[1e-7,1e-7],[None,None]])["status"] == "satisfied"
                assert judge_contract(distances, [[None,None],[1.,None]], [[None,None],[1e-7,None]])["status"] == "violated"
                assert judge_contract(distances, [[None,None],[1.,None]], [[None,None],[None,None]])["status"] == "undetermined"
                breaks += 1
                unknown += 1
        results[name] = {
            "c0_legal": legal, "c1_injected_detected": breaks, "no_c1_bound_undetermined": unknown,
            "natural_c1_p95_degrees_and_units_per_second": np.quantile(risk, .95, axis=0).tolist(),
        }
    return results


def load_authored_policy(file):
    # Read the existing mod's source-of-truth constants without executing the authoring tool.
    tree = ast.parse(file.read_text(encoding="utf-8"))
    values = next(ast.literal_eval(node.value) for node in tree.body if isinstance(node, ast.Assign)
                  and any(isinstance(t,ast.Name) and t.id == "OPEN_PAST_BIND" for t in node.targets))
    authored = next(node for node in tree.body if isinstance(node,ast.FunctionDef) and node.name == "backbends")
    return values, ast.literal_eval(authored.args.defaults[-1])


def backbend_probe(stock, ours, limits, slack):
    # Compare decoded poses on the same clock. This is a named authoring rule for this skeleton.
    if stock["additive"] or ours["additive"] or any(
        stock[key] != ours[key] for key in ("bones", "parents", "reference_rotations")
    ):
        return {"skipped": "incompatible skeleton or additive clip"}
    if stock["frames"].shape != ours["frames"].shape or stock["duration"] != ours["duration"]:
        return {"skipped": "different frame count or duration"}
    rotation = np.asarray(stock["reference_rotations"])
    base = rotation_vector(qmul(conj(rotation), stock["frames"][:,:,:4]))
    candidate = rotation_vector(qmul(conj(rotation), ours["frames"][:,:,:4]))
    # Same projected local flexion angle used by the authoring check.
    findings = []
    for i,bone in enumerate(stock["bones"]):
        match = re.fullmatch(r"finger_(thumb|index|middle|ring|pinky)_([012])_[LR]", bone)
        if not match:
            continue
        name, index = match[1], int(match[2])
        opening = limits.get((name,index),limits[index])
        floor = np.minimum(-opening, np.degrees(base[:,i,2])) - slack
        excess = floor - np.degrees(candidate[:,i,2])
        frame = int(np.argmax(excess))
        if excess[frame] > 1e-6:
            findings.append({"bone":bone,"frame":frame,"degrees_beyond_author_limit":float(excess[frame])})
    return {"violations": findings}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stock", required=True, type=Path)
    parser.add_argument("--trace", required=True, type=Path, action="append")
    parser.add_argument("--author-policy", required=True, type=Path)
    parser.add_argument("--bone", required=True, action="append")
    args = parser.parse_args()
    stock = open_trace(args.stock)
    limits, slack = load_authored_policy(args.author_policy)
    report = {}
    for path in args.trace:
        rows = open_trace(path)
        report[path.stem] = {
            name: {"declared_seams":validate_sampled_seams(row,args.bone),
                   "finger_policy":backbend_probe(stock[name],row,limits,slack)}
            for name,row in rows.items()
        }
    print(json.dumps(report,indent=2,allow_nan=False))


if __name__ == "__main__":
    main()
