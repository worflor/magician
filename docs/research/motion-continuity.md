# Higher-order motion continuity

The offline prototype is [motion_continuity.py](motion_continuity.py). It uses NumPy and leaves production lint alone. Its input is a pair of short windows around a candidate seam. Each window includes its own endpoint. The sampled test requires equally spaced frames within each window and a common sampling interval across the seam.

## Algebra and controls

- A rigid transform is a unit dual quaternion. Its two quaternion parts have Taylor coefficients through order n, storing derivative k divided by k!. The prototype composes and inverts those series with truncated Hamilton products, then recovers translation and angular velocity in a common fixed coordinate frame.
- Across 10,000 random tests at orders zero through five, the largest residual was 3.3e-13. The tests cover composition, associativity, inverse, quaternion sign, and agreement with separate rotation and translation at order zero. Another 400 moving-frame trials used chains of one, four, 12 or 24 transforms. A fixed hand-to-prop relation stayed fixed through order five, with maximum coefficient residual 2.4e-9.
- Exact single-axis and translation cases check that velocity, acceleration and jerk go in the correct report slots. The sampled tests flip quaternion signs, perturb rotations and positions with independent Gaussian component noise, and include one piecewise polynomial discontinuity with a continuous pose. Fit noise is synthetic and is independent of Source 2's track compression model.

## What survived sampling

The two seeds, 171 and 983, ran 30,000 sampled-window comparisons. Each condition has separate threshold calibration, smooth holdout, and three injected-order sets of 250 windows per seed. The injection magnitude is 3 radians or 3 model units per second raised to the tested derivative order. Thresholds are the 99th percentile of each calibration channel separately. In the fixed six-sample sweep, the combined per-order hit rate on smooth holdout ranged from 0.4% to 6.8%, so that threshold is not a guarantee of a 1% alert rate.

- Angular and linear velocity found every injected first-order jump at the tested magnitude and noise levels. Subtle slips may be below these thresholds.
- At the highest noise level, angular acceleration recall with six samples per side averaged 56%, 3%, and 2% at 30, 60, and 120 fps. Holding the time span at about 167 ms gave 51%, 77%, and 93%. The two 30 fps measurements use independent draws with the same window. A longer fit can also cross neighboring action beats, which this synthetic control does not model.
- With that matched time span, angular jerk recall was at most 2.8% at the highest noise level. Exact higher-order arithmetic does not recover derivatives lost during sampling.
- One constructed 60 fps pair agrees at every stored frame to 5e-17 radians and differs by 3.77 rad/s in right-side velocity at the seam. An interpolator or subframe pose trace is required to distinguish those curves.

## Animation probe

The optional DMX adapter sampled stock, old-curl and corrected authored hero-page emote tracks, and a corrected knockdown track. It composed each wrist or finger through its parent chain and took interior cuts as test seams. These are authoring/decompile samples, with the local DMX sampler's interpolation, rather than captured game transforms or verified blend boundaries.

In the hand track for the corrected knockdown, 17 of 17 injected angular-velocity jumps exceeded the clip's unmodified 95th percentile. On the corrected emote hand, four of 30 did. The old-curl and corrected emote hand track had the same results. The corresponding index finger's 95th-percentile angular-velocity mismatch was about 2,794 deg/s for old curl and 2,104 deg/s after correction, against 818 deg/s for the stock emote. This is a measure of the fitted seams, not a judgment of which keys are faulty.

## Adaptive local probe

The optional clip probe also tests first-order angular continuity near the candidate frame. It fits three time spans per side, from about 133 to 300 ms. Each span gets a median and MAD threshold from nearby nonoverlapping cuts in the same clip with similar angular activity. A hit requires a jump above threshold at two adjacent scales and agreement on the jump direction. A cut with fewer than 12 controls remains unscored. The report also counts cuts with adjacent thresholds below the injected stimulus. A threshold above the stimulus means low sensitivity, even when the two fits look stable. These tests are heuristic. Overlapping control windows and selection by activity prevent interpreting the score as a calibrated probability.

Passing an anchor bone measures the selected joint in its moving frame. For the index finger relative to the wrist, the emote's 95th-percentile mismatch fell to about 442 deg/s for stock, 468 for old curl, and 454 for the corrected source. Much of the whole-arm signal vanished, while the backwards pose itself remains the concern of the spatial rule. This does not establish that a temporal discontinuity caused the original visual fault.

The adaptive test caught 15 of 15 injected jumps in the eligible corrected knockdown hand cuts, with zero alerts in 65 unmodified eligible cuts. In the corrected emote hand it caught one of 25 injections and marked six of 124 unmodified eligible cuts. The same emote's wrist-relative finger track had eight alerts in 115 unmodified eligible cuts and zero of 23 injections detected. Interior cuts have no manual ground truth, so these alert counts are not false-positive labels. This is insufficient for scanning every frame with a single automatic rule.

At the tested 3 rad/s stimulus, all 65 eligible knockdown hand cuts had thresholds below the target at adjacent scales. None of the 124 eligible emote hand cuts did. This is an explicit sensitivity diagnostic, not a detection guarantee. Stationary tracks at 30, 60 and 120 fps caught 144 of 144 injected jumps with zero unmodified alerts.

## Declared motion contracts

The contract evaluator judges only specified quantities. Continuity compares endpoint jets in the same frame. Contact compares the subject's pose and derivatives in an anchor's moving frame with a declared relative target. Each angular or linear component can have a limit or be left free. A cut can therefore require continuous pose while permitting a velocity jump. Fast or unusual movement can also satisfy every declared limit without qualification.

A measurement comes with an absolute error bound covering sampling, transform evaluation, and numerical error. The verdict is violated only if the entire feasible discrepancy interval is above the inclusive limit. It is satisfied if every requested interval is contained within its limit. An interval that straddles a limit, or a measurement with no bound, yields undetermined unless a different component establishes a violation. Unrestricted orders are ignored. A case with no requirements is undetermined. Bounds are inputs to the evaluator, not confidence scores derived from the adaptive probe.

The command reads a JSON file with kind continuity and jets left and right, or kind contact and jets anchor, subject and target. Each jet has rotation and position arrays ordered from pose through order n. Rotation uses XYZW. Higher coefficients are derivatives divided by k!. Each row in limits and optional error_bounds is an angular and linear pair in degrees and model units, divided by seconds to the corresponding power when the order is positive. JSON null means the component is free in limits, or has no certified bound in error_bounds. For example, this pose-only seam has no angular restriction:

```json
{
  "kind": "continuity",
  "left": {"rotation": [[0, 0, 0, 1]], "position": [[0, 0, 0]]},
  "right": {"rotation": [[0, 0, 0, -1]], "position": [[0.04, 0, 0]]},
  "limits": [[null, 0.1]],
  "error_bounds": [[null, 0.01]]
}
```

Run it with `python -I docs/research/motion_continuity.py --contract PATH`. Run synthetic oracle and bounded-observation checks with `--contract-fuzz 10000 --seed 171` or `--seed 983`. These trials verify the contract logic, including permissible high-order jumps and moving contact anchors. They do not measure accuracy on unlabelled clips.

Across the two seeds, all 20,000 generated jet cases matched their known verdicts: 4,000 satisfied, 4,000 violated and 12,000 undetermined. Another 20,000 perturbed observations stayed within their declared error bounds. None produced a definitive verdict opposite the known truth. This includes an explicit rounding check for an interval that straddles a limit even though both endpoints round to the same float for display.

## Validation on compiled clips

The ignored Rust test `export_compiled_motion` uses Magician's existing `.vnmclip_c` decoder, with the matching shipped animation skeleton. Set `MAGICIAN_MOTION_STOCK` to the game VPK, `MAGICIAN_MOTION_PAK` to the VPK under test, `MAGICIAN_MOTION_CLIPS` to comma-separated compiled resource paths, and `MAGICIAN_MOTION_OUT` to a scratch JSON path. Then run `cargo test -p magician-lint --locked --lib export_compiled_motion -- --ignored`. Repeat for the stock VPK and the candidate. No extracted data belongs in Git.

[validate_compiled_motion.py](validate_compiled_motion.py) reads those traces. Pass the stock file with `--stock`, each file to check with `--trace`, the mod's authoring policy with `--author-policy`, and bone names with repeatable `--bone`. The finger probe reads the existing Maid Lash finger limits from its authoring source. It applies the projected local angle check to every decoded frame, including the allowance for the matching stock frame. It requires the same skeleton, frame count and duration and skips additive clips. The rule is specific to this rig and contract.

On build 6897, the 11 common clips in the primary set included all seven visually identified backbend clips from Maid Lash 1.0.2. The authored floor caught all seven in the old PAK. The matching stock and corrected 1.0.3 files produced no violations. A separate 16-clip sample produced no additional hits in any version. Two additive clips per version were outside scope. This tests decoded poses, including the compiled rotation encoding, rather than the final evaluated game pose.

Using the compiled wrist and index-finger tracks, 7,650 joint/cut combinations satisfied an explicit pose-only contract. The harness planted 1,854 angular-velocity jumps at those kinds of cuts. With a declared C1 limit, all were detected. With C0 alone, all were permitted. With a C1 limit and no error bound, all were undetermined. The control tangents use a declared SLERP/linear segment model. This tests splice handling on real animation data with known injected changes. It does not establish that Deadlock's runtime graph uses that interpolator or requires C1 at those frames. For instance, stock reload-slide hand motion reached a 95th-percentile one-sided velocity mismatch of about 697 deg/s under the test interpolator. Treating every such jump as illegal would reject normal motion.

## Live release coverage on 6897

The `audit_release_motion` ignored test takes `MAGICIAN_MOTION_STOCK`, `MAGICIAN_MOTION_PAK` and `MAGICIAN_MOTION_MODEL` for the resolved hero model. It scans every shipped clip and walks the compiled AnimGraph 2 references from the hero and the models and graphs in the PAK. It counts decoded tracks and root transforms and records absent resources, malformed transforms, and layout mismatches. An optional `MAGICIAN_MOTION_FINGER_POLICY` supplies three thumb limits, three finger limits and the slack from a known authoring contract. It verifies the finger contract only on absolute clips with matching stock skeletons and timelines.

The current four downloadable release ZIPs and their component PAKs matched their store manifests. Across their resolved clip sets, the audit decoded 725 clip-and-release combinations, 3,330,880 primary bone samples and 10,692 root-motion transforms. It found no malformed transforms or track-layout mismatches. The three Lash releases share a missing stock reference to `ui_hero_reveal.vnmclip_c`, also present when the release changes only the weapon material. None of the four PAKs emitted an M171 warning under deep lint on 6897.

The authored finger contract passed on all 86 comparable absolute clips in Maid Lash 1.0.3 and all 85 in Sweatpants Lash 1.0.1. Each has seven additive clips whose standalone absolute companions were included in the passing set. The final runtime additive pose remains unjudged. Lööps Viscous has three replacement clips with 170 primary tracks each. All decoded, and no applicable anatomical contract was established. Ghost Gauntlet ships no clip replacements. These checks cover stored animation structure and applicable authored rules. They do not establish constraints for every limb or replay all game-side graph paths, blends, or IK combinations.

## Practical scope

Start with first-order angular and linear motion on a declared join or a contact interval. Compare a hand with its declared target in relative space. Use stock or reviewed clips with the same kind of action as controls. A pose trace can let a later pass test the actual additive, IK and constraint result. Acceleration needs a measured noise floor and a time window appropriate to the action. Keep jerk for analytic curves or traces with verified sampling quality.

Hyper-multidual arithmetic propagates derivatives through a composed chain. It is independent of how sampled derivatives are estimated. For interpolation, the reference below shows why directly applying screw interpolation to arbitrary endpoint jets can produce coefficients that do not agree with the derivatives of the interpolated pose. This prototype compares fitted endpoint jets and does not interpolate between them.

Run from the Magician root with NumPy installed. The default uses synthetic motions only. The optional DMX probe arguments are documented by --help.

    python -I docs/research/motion_continuity.py --seed 171 --cases 5000
    python -I docs/research/motion_continuity.py --seed 983 --cases 5000

[Condurache, Arbitrary-Order Hermite Interpolation of Rigid-Motion Jets via Hyper-Multidual Quaternions](https://arxiv.org/abs/2608.27000)
