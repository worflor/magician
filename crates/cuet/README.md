# `magician-cuet` (`Cue-T`)

**Cue-T** is a zero-allocation, zero-dependency Rust **real-time directorial collaboration model for competitive game broadcasts and replay analysis**.

## Contract & Guarantees
- **No heap allocation** in a step (`tests/no_alloc.rs` counts 10,000 of them).
- **Zero external dependencies** and `#![forbid(unsafe_code)]`.
- **Compact fixed footprint**: `AuHierarchyHead` = `408 B` struct (`94` active `f32` / `376 B` active wedge-`k` weights; pure `f32::sqrt`, no `exp()`/`tanh()`), `DirectorialModeBank` = `320 B`, full `CueT` runtime state = `5,504 B` (`5.38 KiB`).
- **Graceful degradation**: Non-finite (`NaN`/`Inf`) inputs (`dt`, `hero_pos`, `hero_vel`, `human_override`, `aim_override`, `bg_srgb`, `fov_override_deg`) are sanitized at entry and never poison internal state.

## Camera behaviour
- Candidate angles stand round the hero. An angle is kept for 1.5 s while it still sees them, with its shoulder side.
- An aim drawn to an opponent turns the camera, not its place, and never so far that the hero leaves the picture. Only an
  opponent within 1,200 units counts. A person's aim lock goes anywhere.
- The speed cap is on the camera's own movement: it goes with the hero however fast they are.
- No box bounds the camera unless the caller gives one (`Corridor`).

## Coordinate System & Units
- **World axes**: Right-handed **Z-up** (Source 2 convention; units match host world units, e.g., Hammer units).
- **Camera output (`CameraPoseSource2` / `StepOutput`)**:
  - `yaw_deg`: counter-clockwise from `+X` (degrees).
  - `pitch_deg`: **down-positive**, clamped to `[-89°, 89°]` (matches `crates/sight/src/lens.rs::Camera` and `spec_goto x y z pitch yaw`).
  - `roll_deg`: horizon-locked `0.0`.
  - `fov_deg`: vertical field of view in degrees (`73.74°` base matching Source 2 `HALF_HEIGHT = 0.75`).
- **Canonical 16-feature vector (`BT_FEATURE_NAMES`, `extract_view_features`)**:
  - Index `0` (`pitch_norm`) is in `[-1, 1]` with **negative = looking down / elevated** and **positive = looking up / low-angle**.
  - Indices `1..=15` (`action_fill`, `headroom_ok`, `heroes_in_frame`, `face_visibility`, `opp_clear_vis`, `bg_clutter`, `fg_parallax`, `warmth_contrast`, `vfx_beam_read`, `subj_sep`, `tangent_clean`, `rim_light_score`, `rule_of_thirds`, `lead_not_short`, `depth_separation`) are normalized to `[0, 1]`.

## Collaborative Controls
- **Editorial intention (`DirectorialMode`)**: `Universal`, `IndividualSkill`, `TacticalMacro`, `CinematicDrama`, `ContinuityClarity`.
- **Human aim authority (`AimMode`)**: `Auto`, `SoftBias(t)`, or `HardLock` onto `aim_override: Option<Vec3>`, with smooth monotonic exponential handback (`aim_handback_tau`).
- **Production signals**: `cut_recommended` / `cut_reason` (`None | Forced | Teleport | Occlusion`), `secondary_target_idx`, `secondary_score_ratio`, and `split_fight_alert` for Picture-in-Picture (PiP) workflows.
- **Lifecycle**: Call `reset()` on map change / round restart and `snap_to_pose(pos, look_at)` on replay seek / hard cuts.

## Integration Example (`crates/sight::live::LiveDirector`)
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
