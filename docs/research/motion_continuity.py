"""Offline hyper-multidual quaternion experiment. Requires NumPy.

CLI: python docs/research/motion_continuity.py [--cases 4000] [--seed 171]
       [--dmx-parser PATH --clip PATH ...]
Outputs one JSON report. No game or Magician state is modified.
"""

import argparse
from fractions import Fraction
import importlib.util
import json
from math import factorial
from pathlib import Path
import sys

import numpy as np


def qmul(a, b):
    """Hamilton product in (x, y, z, w) order, with broadcasting."""
    u, v = a[..., :3], b[..., :3]
    aw, bw = a[..., 3:], b[..., 3:]
    return np.concatenate((aw * v + bw * u + np.cross(u, v),
                           aw * bw - np.sum(u * v, axis=-1, keepdims=True)), axis=-1)


def conj(q):
    return q * [-1, -1, -1, 1]


def pure(p):
    return np.concatenate((p, np.zeros_like(p[..., :1])), axis=-1)


def product(a, b):
    """Truncated quaternion Taylor product. Index k stores derivative / k!."""
    terms = qmul(a[:, None, :], b[None, :, :])
    return np.stack([terms[np.arange(k+1), np.arange(k, -1, -1)].sum(axis=0) for k in range(len(a))])


def pose(q, p):
    return q, product(pure(p), q) / 2


def compose(a, b):
    ar, ad = a
    br, bd = b
    return product(ar, br), product(ar, bd) + product(ad, br)


def inverse(a):
    """Inverse of a unit dual-quaternion jet."""
    r, d = a
    ri = conj(r)
    return ri, -product(product(ri, d), ri)


def position(a):
    q, d = a
    return 2 * product(d, conj(q))[:, :3]


def angular_velocity(q):
    """Angular velocity Taylor coefficients in the output coordinate frame, rad/s."""
    derivative = np.vstack((np.arange(1, len(q))[:, None] * q[1:], np.zeros((1, 4))))
    return 2 * product(derivative, conj(q))[:-1, :3]


def motion_mismatch(a, b):
    """Rows are pose and derivative orders, columns are degrees and model units."""
    delta = qmul(conj(a[0][0]), b[0][0])
    turn = np.degrees(2 * np.arctan2(np.linalg.norm(delta[:3]), abs(delta[3])))
    angles = np.r_[turn, np.degrees(np.linalg.norm(angular_velocity(a[0]) - angular_velocity(b[0]), axis=1))]
    lengths = np.linalg.norm(position(a) - position(b), axis=1)
    # Angular velocity slot k-1 is the angular derivative at order k.
    return np.c_[angles, lengths] * np.array([(factorial(max(0, k-1)), factorial(k)) for k in range(len(angles))])


def judge_contract(mismatch, limits, error_bounds):
    """Compare certified metric intervals with declared inclusive limits. None means unknown."""
    measures = []
    for k, (limit_row, error_row) in enumerate(zip(limits, error_bounds, strict=True)):
        for channel, limit, error, value in zip(("angular", "linear"), limit_row, error_row, mismatch[k], strict=True):
            if limit is None:
                if error is not None:
                    raise ValueError("an error bound requires a declared limit")
                continue
            if not np.isfinite(limit) or limit < 0 or not np.isfinite(value) or value < 0:
                raise ValueError("limits and measured discrepancies must be finite and nonnegative")
            if error is None:
                status, interval = "undetermined", None
            else:
                if not np.isfinite(error) or error < 0:
                    raise ValueError("error bounds must be finite and nonnegative")
                v, e, bound = (Fraction.from_float(float(x)) for x in (value, error, limit))
                lower, upper = max(0, v-e), v+e
                interval = [float(lower), float(upper)]
                status = "violated" if lower > bound else "satisfied" if upper <= bound else "undetermined"
            measures.append({"order": k, "channel": channel, "limit": limit,
                             "measured": float(value), "interval": interval, "status": status})
    states = {row["status"] for row in measures}
    verdict = "violated" if "violated" in states else "satisfied" if states == {"satisfied"} else "undetermined"
    return {"status": verdict, "measurements": measures}


def load_pose_jet(data):
    q = np.asarray(data["rotation"], dtype=float)
    p = np.asarray(data["position"], dtype=float)
    if q.ndim != 2 or not 1 <= len(q) <= 6 or q.shape[1] != 4 or p.shape != (len(q), 3):
        raise ValueError("expected order zero through five, with XYZW rotation and XYZ position per order")
    unit = np.zeros_like(q)
    unit[0, 3] = 1
    if not np.isfinite(p).all() or not np.allclose(product(q, conj(q)), unit, atol=1e-8, rtol=0):
        raise ValueError("expected finite positions and unit quaternion Taylor coefficients")
    return pose(q, p)


def check_contract(spec):
    kind = spec["kind"]
    if kind == "continuity":
        a, b = (load_pose_jet(spec[k]) for k in ("left", "right"))
    elif kind == "contact":
        anchor, subject, a = (load_pose_jet(spec[k]) for k in ("anchor", "subject", "target"))
        if not (len(anchor[0]) == len(subject[0]) == len(a[0])):
            raise ValueError("contact jets must have the same order")
        b = compose(inverse(anchor), subject)
    else:
        raise ValueError("expected a continuity or contact contract")
    if len(a[0]) != len(b[0]) or len(spec["limits"]) != len(a[0]):
        raise ValueError("jets and limit array must have the same order")
    errors = spec.get("error_bounds", [[None, None] for _ in spec["limits"]])
    return judge_contract(motion_mismatch(a, b), spec["limits"], errors)


def rotate(q, p):
    return qmul(qmul(q, pure(p)), conj(q))[..., :3]


def axis_jet(axis, angle, speed, order):
    """Exact jet of a fixed-axis rotation at time zero."""
    return np.array([np.r_[axis * np.sin(angle/2 + k*np.pi/2), np.cos(angle/2 + k*np.pi/2)]
                     * (speed/2)**k / factorial(k) for k in range(order+1)])


def motion_jet(rng, order):
    q = axis_jet(unit_axis(rng), rng.uniform(-np.pi, np.pi), rng.uniform(-6, 6), order)
    p = rng.normal(size=(order+1, 3)) / np.array([factorial(k) for k in range(order+1)])[:, None]
    return q, p


def unit_axis(rng):
    a = rng.normal(size=3)
    return a / np.linalg.norm(a)


def fuzz_algebra(rng, cases):
    largest = 0.0
    for _ in range(cases):
        order = int(rng.integers(0, 6))
        a, b, c = (pose(*motion_jet(rng, order)) for _ in range(3))
        ab = compose(a, b)
        lhs, rhs = compose(ab, c), compose(a, compose(b, c))
        identity = np.zeros_like(a)
        identity[0, 0, 3] = 1
        # Independent matrix-free forward kinematics at order zero.
        expected = position(a)[0] + rotate(a[0][0], position(b)[0])
        errors = [np.abs(np.array(lhs) - rhs).max(),
                  np.abs(np.array(compose(a, inverse(a))) - identity).max(),
                  np.abs(position(ab)[0] - expected).max(),
                  np.abs(np.array(compose(tuple(-v for v in a), b)) + ab).max()]
        largest = max(largest, *errors)
        assert max(errors) < 1e-8, (order, errors)
    return largest


def moving_frame_controls(rng):
    """A moving world root cancels out of the hand-to-prop transform through order five."""
    largest = 0.0
    for length in (1, 4, 12, 24):
        for _ in range(50):
            root = pose(*motion_jet(rng, 5))
            hand = root
            for _ in range(length):
                hand = compose(hand, pose(*motion_jet(rng, 5)))
            grip = pose(*motion_jet(rng, 5))
            grip = tuple(np.vstack((part[:1], np.zeros_like(part[1:]))) for part in grip)
            recovered = compose(inverse(hand), compose(hand, grip))
            largest = max(largest, np.max(np.abs(np.array(recovered) - grip)))
    assert largest < 1e-7, largest
    return float(largest)


def fuzz_contracts(rng, count):
    """An independent injected-event oracle, plus overlap and missing-evidence controls."""
    counts = {kind: {state: 0 for state in ("satisfied", "violated", "undetermined")}
              for kind in ("continuity", "contact")}
    for i in range(count):
        kind = ("continuity", "contact")[i % 2]
        mode = ("legal", "broken", "overlap", "missing", "undeclared")[(i//2) % 5]
        order = int(rng.integers(0, 4))
        anchor = pose(axis_jet(unit_axis(rng), rng.uniform(-np.pi,np.pi), rng.uniform(-24,24), order),
                      rng.uniform(-60,60,(order+1,3)))
        base_q, base_p = motion_jet(rng, order)
        if kind == "contact":
            base_q[1:] = base_p[1:] = 0
        base = pose(base_q, base_p)
        angular = bool(rng.integers(2))
        axis = unit_axis(rng)
        tolerance = rng.uniform(.01, 10)
        magnitude = {"broken": 2*tolerance, "overlap": tolerance}.get(mode, 0)
        declared_order = order
        if mode == "legal" and order and i % 3 != 0:
            # Wild discontinuity in an order the contract explicitly leaves free.
            declared_order = order-1
            magnitude = rng.uniform(30, 240)
        wrong_q, wrong_p = base_q.copy(), base_p.copy()
        if angular:
            perturbation = np.zeros_like(base_q)
            if order:
                perturbation[0,3] = 1
                perturbation[-1,:3] = axis * np.radians(magnitude) / (2*factorial(order))
            else:
                perturbation = axis_jet(axis, np.radians(magnitude), 0, 0)
            wrong_q = product(base_q, perturbation)
        else:
            wrong_p[-1] += axis * magnitude / factorial(order)
        other = pose(wrong_q, wrong_p)
        if kind == "contact":
            other = compose(inverse(anchor), compose(anchor, other))
        # Antipodal encodings represent the same entire physical jet.
        if i % 3 == 0:
            other = tuple(-v for v in other)
        limits = [[None, None] for _ in base_q]
        errors = [[None, None] for _ in base_q]
        channel = 0 if angular else 1
        if mode != "undeclared":
            limits[declared_order][channel] = tolerance
        if mode not in ("missing", "undeclared"):
            # Numerical allowance for this bounded synthetic domain. Real captures need their own bound.
            errors[declared_order][channel] = .1*tolerance if mode == "overlap" else 1e-6
        metrics = motion_mismatch(base, other)
        assert np.isclose(metrics[-1,channel], magnitude, rtol=1e-8, atol=1e-7), (i, order, metrics)
        result = judge_contract(metrics, limits, errors)["status"]
        expected = {"legal": "satisfied", "broken": "violated"}.get(mode, "undetermined")
        assert result == expected, (i, kind, mode, expected, result)
        counts[kind][result] += 1
    # Perturb observations anywhere within their error bounds, including near the threshold.
    for _ in range(count):
        limit = rng.uniform(.01, 10)
        error = rng.uniform(0, .005)
        truth = limit + rng.uniform(-2, 2) * error
        observed = truth + rng.uniform(-1, 1) * error
        verdict = judge_contract([[observed, 0]], [[limit, None]], [[error, None]])["status"]
        assert verdict != ("violated" if truth <= limit else "satisfied"), (truth, observed, limit, error)
    # Binary rounding can make a boundary interval appear to have zero width.
    rounded_edge = judge_contract([[1., 0]], [[1., None]], [[2.**-60, None]])
    assert rounded_edge["status"] == "undetermined"
    return {"jets": counts, "bounded_observations": count}


def sampling_ambiguity():
    """A smooth track and a right-sided rotation can agree at every stored frame."""
    fps, amplitude = 60, .01
    omega = 2*np.pi*fps
    t = np.arange(8) / fps
    difference = np.max(np.abs(amplitude*np.sin(omega*t)))
    assert difference < 1e-12
    return {"fps": fps, "sample_difference_rad": float(difference),
            "hidden_right_velocity_rad_per_s": float(amplitude * omega)}


def fit_normalized(q):
    """Project the fitted component series onto the unit quaternion manifold."""
    norm2 = product(q, conj(q))[:, 3]
    root = np.zeros(len(q))
    scale = np.zeros(len(q))
    root[0] = np.sqrt(norm2[0])
    if not np.isfinite(root[0]) or root[0] < 1e-8:
        raise ValueError("degenerate quaternion fit")
    scale[0] = 1 / root[0]
    for k in range(1, len(q)):
        root[k] = (norm2[k] - sum(root[j]*root[k-j] for j in range(1, k))) / (2*root[0])
        scale[k] = -sum(root[j]*scale[k-j] for j in range(1, k+1)) / root[0]
    return np.stack([sum(q[j]*scale[k-j] for j in range(k+1)) for k in range(len(q))])


def fit_track(samples, weights, dt):
    aligned = samples.copy()
    for i in range(1, len(aligned)):
        if aligned[i-1, :4] @ aligned[i, :4] < 0:
            aligned[i, :4] *= -1
    coefficients = (weights @ aligned) / dt**np.arange(len(weights))[:, None]
    return pose(fit_normalized(coefficients[:, :4]), coefficients[:, 4:])


def seam_vectors(left, right, dt, degree=3):
    """Fit each side, including its endpoint. Compare jets in the left pose frame."""
    x = np.arange(len(left), dtype=float)
    left_weights = np.linalg.pinv(np.polynomial.polynomial.polyvander(-x[::-1], degree))
    right_weights = np.linalg.pinv(np.polynomial.polynomial.polyvander(x, degree))
    a = fit_track(left, left_weights, dt)
    b = fit_track(right, right_weights, dt)
    # Hold the seam coordinate system fixed, instead of differentiating the frame it moves in.
    frame = tuple(np.vstack((v[:1], np.zeros_like(v[1:]))) for v in a)
    ai = inverse(frame)
    a, b = compose(ai, a), compose(ai, b)
    positions = position(b) - position(a)
    angular_delta = np.degrees(angular_velocity(b[0]) - angular_velocity(a[0]))
    return np.stack((angular_delta, positions[1:]), axis=1) * np.array(
        [(factorial(k), factorial(k+1)) for k in range(degree)])[:, :, None]


def seam(left, right, dt, degree=3):
    return np.linalg.norm(seam_vectors(left, right, dt, degree), axis=2)


def verify_known_discontinuities():
    """Polynomial translations and single-axis rotations with exact endpoint derivatives."""
    dt = 1 / 120
    t = np.arange(6)*dt
    left = np.zeros((6, 7))
    left[:, 3] = 1
    for order in (1, 2, 3):
        offset = 3 * t**order / factorial(order)
        right = left.copy()
        right[:, 2] = np.sin(offset/2)
        right[:, 3] = np.cos(offset/2)
        right[:, 4] = offset
        score = seam(left, right, dt)[order-1]
        assert np.isclose(score[0], np.degrees(3), rtol=.002), (order, score)
        assert np.isclose(score[1], 3, atol=1e-8), (order, score)


def sampled_case(rng, fps, order, noise, samples=6):
    x = np.arange(samples) / fps
    t = np.r_[-x[::-1], x]
    # One axis with smooth velocity and acceleration plus a second rotating local frame.
    # The injected break is a right-sided polynomial in local rotation and position.
    axis, parent_axis = unit_axis(rng), unit_axis(rng)
    coeff = rng.uniform([-1, -3, -5, -7], [1, 3, 5, 7])
    angle = np.polynomial.polynomial.polyval(t, coeff)
    p = np.polynomial.polynomial.polyval(t, rng.normal(size=(4, 3))).T
    if order:
        k = order
        step = x**k / factorial(k)
        angle[samples:] += 3 * step
        p[samples:] += 3 * step[:, None] * axis
    parent = rng.uniform(-3, 3) * t + rng.uniform(-1, 1)
    q = qmul(np.c_[np.sin(parent/2)[:, None]*parent_axis, np.cos(parent/2)],
             np.c_[np.sin(angle/2)[:, None]*axis, np.cos(angle/2)])
    track = np.c_[q, p]
    track += rng.normal(scale=noise, size=track.shape)
    track[:, :4] /= np.linalg.norm(track[:, :4], axis=1, keepdims=True)
    track[:, :4] *= rng.choice([-1, 1], len(track))[:, None]
    return seam(track[:samples], track[samples:], 1/fps)


def summarize_controls(rng, count, fps, noise, samples=6):
    def group(order):
        return np.stack([sampled_case(rng, fps, order, noise, samples) for _ in range(count)])

    threshold = np.quantile(group(0), .99, axis=0)
    holdout = group(0)
    discontinuities = [group(k) for k in (1, 2, 3)]
    return {
        "fps": fps, "samples_per_side": samples, "component_noise_sigma": noise, "cases_per_group": count,
        "orders": ["velocity", "acceleration", "jerk"],
        "threshold_deg_and_units_per_second_power": threshold.tolist(),
        "holdout_false_positive_rate_by_order": (holdout > threshold).any(axis=2).mean(axis=0).tolist(),
        "rotation_recall_at_injected_order": [float((a[:, k, 0] > threshold[k, 0]).mean()) for k, a in enumerate(discontinuities)],
        "position_recall_at_injected_order": [float((a[:, k, 1] > threshold[k, 1]).mean()) for k, a in enumerate(discontinuities)],
    }


def locally_adaptive_probe(track, dt):
    """Screen a C1 rotational break with nearby controls and agreement across window lengths."""
    injected_speed = 3.0  # rad/s, a calibration stimulus rather than a production tolerance
    radii = tuple(max(3, round(seconds / dt)) for seconds in (4/30, .2, .3))
    outer = radii[-1]
    frames = np.arange(outer, len(track)-outer)
    if len(frames) == 0 or len(set(radii)) != len(radii):
        return None
    q = track[:, :4]
    distance = 2*np.arccos(np.clip(np.abs(np.sum(q[1:]*q[:-1], axis=1)), 0, 1)) / dt
    activity_radius = max(1, round(.1 / dt))
    activity = np.array([np.median(distance[f-activity_radius:f+activity_radius]) for f in frames])

    def vectors(f, injected=False):
        result = []
        for radius in radii:
            right = track[f:f+radius+1].copy()
            if injected:
                h = (injected_speed / 2) * np.arange(radius+1) * dt
                right[:, :4] = qmul(right[:, :4], np.c_[np.zeros((len(h), 2)), np.sin(h), np.cos(h)])
            result.append(seam_vectors(track[f-radius:f+1], right, dt)[0, 0])
        return np.array(result)

    reference = np.array([vectors(f) for f in frames])
    scores = np.linalg.norm(reference, axis=2)
    decisions = {"eligible": 0, "unscored": 0, "threshold_below_stimulus": 0,
                 "unmodified_alerts": 0, "injections": 0, "detected": 0}

    def agrees(candidate, threshold):
        norm = np.linalg.norm(candidate, axis=1)
        significant = norm > threshold
        # Require adjacent scales to agree on the jump direction as well as its size.
        return bool(np.any(significant[:-1] & significant[1:] & (
            np.sum(candidate[:-1]*candidate[1:], axis=1) > .8*norm[:-1]*norm[1:])))

    for i, f in enumerate(frames):
        gap = np.abs(frames - f)
        local = (gap > 2*outer) & (gap*dt <= 2.5)
        # Smooth the speed ratio near a stationary hold, where speed alone cannot identify phase.
        ratio = (activity + .1) / (activity[i] + .1)
        controls = scores[local & (ratio >= .5) & (ratio <= 2)]
        if len(controls) < 12:
            decisions["unscored"] += 1
            continue
        decisions["eligible"] += 1
        median = np.median(controls, axis=0)
        mad = np.median(np.abs(controls - median), axis=0)
        threshold = np.maximum(median + 6 * 1.4826 * mad, 1e-6)
        sensitive = threshold < np.degrees(injected_speed)
        decisions["threshold_below_stimulus"] += int(np.any(sensitive[:-1] & sensitive[1:]))
        decisions["unmodified_alerts"] += int(agrees(reference[i], threshold))
        if i % 5 == 0:
            decisions["injections"] += 1
            decisions["detected"] += int(agrees(vectors(f, injected=True), threshold))
    return decisions


def sample_bone(clip, bone):
    chain = [bone]
    while chain[-1] in clip.parent:
        chain.append(clip.parent[chain[-1]])
    track = []
    for i in range(clip.num_frames):
        q, x = np.array([0., 0., 0., 1.]), np.zeros(3)
        for member in reversed(chain):
            t = i / clip.frame_rate
            x = x + rotate(q, clip.sample(member, t, "position"))
            q = qmul(q, clip.sample(member, t))
        track.append(np.r_[q, x])
    return np.array(track), len(chain)


def clip_probe(parser_path, clips, bones, anchor=None):
    spec = importlib.util.spec_from_file_location("motion_probe_dmx", parser_path)
    parser = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = parser
    spec.loader.exec_module(parser)
    clips = [parser.AnimDMX(str(path)) for path in clips]
    out = []
    for clip in clips:
        dt = 1/clip.frame_rate
        reference = None
        if anchor:
            if anchor not in clip.bind_rot:
                raise ValueError(f"{clip.path}: unknown anchor {anchor!r}")
            reference, _ = sample_bone(clip, anchor)
        for bone in bones:
            if bone not in clip.bind_rot or clip.num_frames < 13:
                continue
            track, chain_length = sample_bone(clip, bone)
            if reference is not None:
                inverse_anchor = conj(reference[:, :4])
                track = np.c_[qmul(inverse_anchor, track[:, :4]),
                              rotate(inverse_anchor, track[:, 4:] - reference[:, 4:])]
            probes = [seam(track[f-5:f+1], track[f:f+6], dt) for f in range(5, len(track)-5)]
            metrics = np.stack(probes)
            threshold = np.quantile(metrics, .95, axis=0)
            injected = []
            for order in (1, 2):
                found, total = 0, 0
                for f in range(5, len(track)-5, 5):
                    right = track[f:f+6].copy()
                    half_angle = 1.5 * (np.arange(6)*dt)**order / factorial(order)
                    delta = np.c_[np.zeros((6, 2)), np.sin(half_angle), np.cos(half_angle)]
                    right[:, :4] = qmul(right[:, :4], delta)
                    score = seam(track[f-5:f+1], right, dt)[order-1, 0]
                    found += int(score > threshold[order-1, 0])
                    total += 1
                injected.append({"derivative_order": order, "injected_rad_per_second_power": 3,
                                 "above_clip_p95": found, "injected_seams": total})
            adaptive = locally_adaptive_probe(track, dt)
            out.append({"clip": str(clip.path), "bone": bone, "anchor": anchor, "frames": len(track),
                        "fps": clip.frame_rate, "chain_bones": chain_length,
                        "interior_seam_p95_deg_and_units_per_second_power": threshold.tolist(),
                        "max_per_order": metrics.max(axis=0).tolist(), "clip_injections": injected,
                        "adaptive_c1": adaptive})
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed", type=int, default=171)
    parser.add_argument("--cases", type=int, default=4000)
    parser.add_argument("--dmx-parser", type=Path)
    parser.add_argument("--clip", type=Path, action="append", default=[])
    parser.add_argument("--bone", action="append", default=[])
    parser.add_argument("--anchor", help="measure the selected bones relative to this bone")
    task = parser.add_mutually_exclusive_group()
    task.add_argument("--contract", type=Path, help="evaluate a JSON continuity or contact contract")
    task.add_argument("--contract-fuzz", type=int, help="run only the declared-contract oracle tests")
    args = parser.parse_args()
    if args.cases < 1 or (args.clip and not (args.dmx_parser and args.bone)):
        parser.error("use a positive case count and pass --dmx-parser and --bone with --clip")
    rng = np.random.default_rng(args.seed)
    if args.contract:
        print(json.dumps(check_contract(json.loads(args.contract.read_text(encoding="utf-8-sig"))), indent=2, allow_nan=False))
        return
    if args.contract_fuzz is not None:
        if args.contract_fuzz < 1:
            parser.error("--contract-fuzz must be positive")
        print(json.dumps(fuzz_contracts(rng, args.contract_fuzz), indent=2))
        return
    span_rng = np.random.default_rng(args.seed + 1000)
    verify_known_discontinuities()
    count = max(100, args.cases//20)
    report = {"seed": args.seed, "algebra_cases": args.cases,
              "max_algebra_residual": fuzz_algebra(rng, args.cases),
              "max_moving_frame_residual": moving_frame_controls(rng),
              "sampling_ambiguity": sampling_ambiguity(),
              "sampled_controls": [summarize_controls(rng, count, fps, noise)
                                   for fps in (30, 60, 120) for noise in (0, 2e-5, 2e-4)],
              "matched_span_controls": [summarize_controls(span_rng, count, fps, 2e-4, 1 + fps//6)
                                         for fps in (30, 60, 120)]}
    if args.clip:
        report["clip_probes"] = clip_probe(args.dmx_parser, args.clip, args.bone, args.anchor)
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
