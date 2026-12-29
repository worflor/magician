# Cue-T

Cue-T is a real-time directorial collaboration model built for high-action competitive game broadcasts. Each tick it takes where everybody is and gives back a camera: where it stands, where it points, and whether the shot has to cut. It only knows what has already happened, so a recording plays to it just as a match would.

A person stays in charge of it. A producer can say what the coverage is for, lean on the aim or take it outright, and hand it back when they're done.

```
magician camera live all --actor Lash --take match.dem --tick 42000 --dur 8
```

That runs it over a recording, against the real map, and writes the camera out as a scene to film. [The camera](../../docs/reference/camera.md#a-live-camera) has the rest of the command.

## How the camera behaves

- It is told how big its subject is (`StepInput::frame`) and stands back until all of it fits. When a hero who was running
  stops, the camera stops at that distance too.
- `watch_from_deg` is the side it watches from: 180 is behind the hero, 0 in front of them.
- Candidate angles stand round the hero. An angle is kept for 1.5 s while it still sees them, with its shoulder side.
- An aim drawn to an opponent turns the camera, not its place, and never so far that the hero leaves the picture. Only an opponent within 1,200 units counts. A person's aim lock goes anywhere.
- The speed cap is on the camera's own movement: it goes with the hero however fast they are.
- No box bounds the camera unless the caller gives one (`Corridor`).

## Working with it

- **What the shot is for** (`DirectorialMode`): `Universal`, `IndividualSkill`, `TacticalMacro`, `CinematicDrama` or `ContinuityClarity`.
- **Who has the aim** (`AimMode`): `Auto`, `SoftBias(t)`, or `HardLock` onto `aim_override`. Letting go eases back over `aim_handback_tau`.
- **What it tells the desk**: `cut_recommended` and `cut_reason` (`Forced`, `Teleport` or `Occlusion`), the second fight worth a picture-in-picture (`secondary_target_idx`, `secondary_score_ratio`, `split_fight_alert`).
- **When the shot jumps**: `reset()` on a map change or a new round, `snap_to_pose(pos, look_at)` on a replay seek or a hard cut.

## What it promises

- A step allocates nothing (`tests/no_alloc.rs` counts 10,000 of them). There are no dependencies and no unsafe code.
- The whole director is 5,504 bytes. Its judgement of an angle is 94 numbers, 376 bytes of that.
- An input that isn't a number (`NaN`, infinity) is dropped on the way in and never reaches its state.

## Units

- The world is right-handed and Z-up, in Source 2 units.
- `yaw_deg` runs counter-clockwise from `+X`. `pitch_deg` is positive looking down, held to 89 degrees either way, as `spec_goto x y z pitch yaw` and `crates/sight/src/lens.rs` have it. `roll_deg` is always 0.
- `fov_deg` is the vertical field of view. 73.74 degrees is the game's own.
- An angle is scored on 16 features (`BT_FEATURE_NAMES`, `extract_view_features`). `pitch_norm` runs from -1 to 1 and is negative looking down, the other way round from `pitch_deg`. The other fifteen run from 0 to 1.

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
if out.cut_recommended {
    // On replay seek or teleport, snap before the next tick to zero carry-over velocity:
    director.snap_to_pose([x as f64 - 110.0, y as f64, z as f64 + 100.0], [x as f64, y as f64, z as f64 + 64.0]);
}
```
