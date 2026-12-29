//! Sight: what a camera in the game will see, worked out before anything is filmed, and what a film shows, measured
//! after.
//!
//! | Module | What |
//! |---|---|
//! | `lens` | the spectator's camera: world to screen and back |
//! | `stage` | the map's own files as triangles: what is drawn, and what stops a camera |
//! | `body` | a hero's compiled model in a pose of one of its clips |
//! | `change` | what of a hero a mod drew otherwise |
//! | `player` | the camera a player looks through, from the points on their hero's model |
//! | `see` | how much of a target shows, who hides it, what looms in front |
//! | `taste` | whether it is a good picture, by what people chose in a study and the common rules |
//! | `plan` | a whole shot looked at, and the places or the move that would do better |
//! | `home` | where on a map a hero should stand, so that there are places to film them from |
//! | `live` | causal live camera director backed by `cuet` and real `Stage` geometry |
//! | `film` | what a film shows, measured on its frames and held against the forecast |
//!
//! Two questions are kept apart all the way through: can you see it, and is it a good picture. Neither score is ever
//! folded into the other. docs/reference/camera.md says where each number comes from.

#![forbid(unsafe_code)]

pub mod body;
pub mod change;
pub mod film;
pub mod home;
pub mod lens;
pub mod live;
pub mod plan;
pub mod player;
pub mod see;
pub mod stage;
pub mod taste;
