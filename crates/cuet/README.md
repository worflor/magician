# Cue-T

Cue-T is a real-time directorial collaboration model built for high action competitive game broadcasts. Each tick it takes where everybody is and gives back a camera: where it stands, where it points, and whether the shot has to cut. It only knows what has already happened, so a recording plays to it just as a match would.

A person stays in charge of it. A producer can say what the coverage is for, lean on the aim or take it outright, and hand it back when they're done.

```
magician camera live all --actor Lash --take match.dem --tick 42000 --dur 8
```

That runs it over a recording, against the real map, and writes the camera out as a scene to film. [The camera](../../docs/reference/camera.md#a-live-camera) has the rest of the command.

## How the camera behaves

- It is told how big its subject is (`StepInput::frame`) and stands back until all of it fits. When a hero who was running
  stops, the camera stops at that distance too.
- `watch_from_deg` is the side it watches from: 180 is behind the hero, 0 in front of them.
- Places stand round the hero across turns and elevations. Each is judged against the map by what it sees now and shortly,
  how much room it has, whether both heroes fit, how far away it is, and by taste. An angle is kept for 1.5 s while it still
  sees them; a wall pulls the camera in ahead of it, thin posts pass by, and a squeeze or a lost hero cuts to a clear place.
- An opponent within 1,200 units shapes the line of action and the aim so both heroes share the picture when they can,
  without ever turning the hero out of it. A person's aim lock goes anywhere.
- The speed cap is on the camera's own movement: it goes with the hero however fast they are.
- No box bounds the camera unless the caller gives one (`Corridor`).

## Working with it

- **What the shot is for** (`DirectorialMode`): `Universal`, `IndividualSkill`, `TacticalMacro`, `CinematicDrama` or `ContinuityClarity`.
- **Who has the aim** (`AimMode`): `Auto`, `SoftBias(t)`, or `HardLock` onto `aim_override`. Letting go eases back over `aim_handback_tau`.
- **What it tells the desk**: `cut_recommended` and `cut_reason` (`Forced`, `Teleport` or `Occlusion`), the second fight worth a picture-in-picture (`secondary_target_idx`, `secondary_score_ratio`, `split_fight_alert`).
- **When the shot jumps**: `reset()` on a map change or a new round, `snap_to_pose(pos, look_at)` on a replay seek or a hard cut.

## What it promises

- A step allocates nothing (`tests/no_alloc.rs` counts 10,000 of them). There are no dependencies and no unsafe code.
- The whole director is 2,496 bytes. Its default taste scorer (`net_v9`, `CueT40_DistillL`) is 28,059 immutable `f32` weights in `.rodata` (zero bytes added to `CueT`), using only `f32::sqrt` (no `exp()`, no `tanh()`) with a semantically monotonic, raytrace-calibrated Belnap–Dunn `F_4` clarity gate (`BelnapF4`) multiplying a strictly positive algebraic softplus style branch. The compact legacy `AuHierarchyHead` (`distilled_v8`, 488 bytes) remains available alongside the 19 place weights (76 bytes).
- An input that isn't a number (`NaN`, infinity) is dropped on the way in and never reaches its state.

## Units

- The world is right-handed and Z-up, in Source 2 units.
- `yaw_deg` runs counter-clockwise from `+X`. `pitch_deg` is positive looking down, held to 89 degrees either way, as `spec_goto x y z pitch yaw` and `crates/sight/src/lens.rs` have it. `roll_deg` is always 0.
- `fov_deg` is the vertical field of view. 73.74 degrees is the game's own.
- By default (`ResidualMode::CueTNetV9`), each candidate angle is scored on 40 scale- and FOV-invariant features (`VIEW_FEAT_V9_NAMES`, `extract_view_features_v9`) against the clarity-pooled scene average: 34 geometric and framing axes plus a 6-ray hero silhouette (`sil_clear`, `sil_top_clear`, `sil_bot_clear`), lower-frustum clearance (`clean_low`), and 2-bit Belnap–Dunn `F_4` evidence state (`ev_support`, `ev_conflict`) separating clear support from contradictory core-vs-silhouette occlusion. Solo shots without an explicit `side` keep `side >= 1.05` so `--from back` stays behind the hero, while combat shots relax it smoothly for two-shot framing. The legacy 16-feature descriptor (`BT_FEATURE_NAMES`, `extract_view_features`) remains for `AuHierarchy408B` and earlier modes.

## From Rust

`sight::live::LiveDirector` steps it against a map:

```rust,ignore
use sight::live::{cuet, LiveDirector};

let mut director = LiveDirector::new();
let mut input = cuet::StepInput::default();
input.hero_pos = cuet::Vec3::new(x, y, z);
input.hero_vel = cuet::Vec3::new(vx, vy, vz);
input.mode = cuet::DirectorialMode::TacticalMacro;

let (camera, out) = director.step(&stage, &input);
// After a teleport or forced cut the camera is already at the new place; use snap_to_pose to open on a chosen pose.
if out.cut_recommended {
    // Signal a camera cut to the broadcast or scene writer.
}
```
