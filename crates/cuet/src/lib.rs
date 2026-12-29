#![forbid(unsafe_code)]

//! Cue-T, a real-time directorial collaboration model for high action competitive game broadcasts: one step a tick, with
//! no allocation. The stages of a step:
//!   1. Salience scoring (16 fixed-arena entities)
//!   2. AR(2) predictor with sheared non-diagonal CQLF P_cone45 + bounded slew (eps <= 0.05/tick)
//!   3. Parametron 180° antipode phase latch
//!   4. Weight-space policy framing + anticipatory horizon-aware QP pillar glide (k = 0..KNOTS)
//!   5. Human override blending with exponential decay
//!   6. Harmonic Dual-Channel Luma-T Top-8 OKLab color re-ranker + Subject-Contrast Floor
//!      + Zero-Weight Dual-CVD (`min(Deut, Prot)`) Viénot 1999 Readability Guard (`0 B` extra weights)
//!      + Separated Warnings (`AllAnglesWashedOut`, `AllAnglesOccluded`, `GeoCostLimit`)
//!   7. Velocity-anchored C¹+Hermite receding-horizon decay QP (`w_k = exp(-beta * t_k)`,
//!      `w_pin_a = 0`, horizon-invariant continuous-time integral scaling, bandwidth b = 3)
//!   8. 64 B Linear Bradley-Terry Preference Residual (`16 f32`, default)
//!      + optional 508 B MLP BT Residual (`127 f32`), strictly gated behind frozen safety core
//!   9. Layer 3 Hard Safety Barrier + Exact Sphere/VerticalCylinder/AabbSlab Segment-SDF
//!      Sightline Occlusion Avoidance + Deterministic 4-Tier Infeasible-Space Fallback (T1–T4)

// Sheared non-diagonal CQLF P_cone45 = [[1, -sqrt(2)/3], [-sqrt(2)/3, 1/3]]
// Unlocks repeated real DC poles up to r = 1/sqrt(2) = 0.7071 under arbitrary switching,
// and up to r = 0.985 under bounded coefficient slew (eps <= 0.05 / tick).
pub const P_CONE45_11: f32 = 1.0;
pub const P_CONE45_12: f32 = -0.471_404_52; // -sqrt(2) / 3
pub const P_CONE45_22: f32 = 0.333_333_34;  // 1 / 3
pub const AR2_CONE45_R_ARBITRARY: f32 = 0.707_106_77; // 1 / sqrt(2)
pub const AR2_SLEW_R_MAX: f32 = 0.985;
pub const AR2_SLEW_EPS_MAX: f32 = 0.05;

pub const MAX_ENTITIES: usize = 16;
pub const TOP_K_COLOR: usize = 8;
pub const RING_CAP: usize = 32;
pub const KNOTS: usize = 16;
pub const FREE_KNOTS: usize = KNOTS - 1; // x_0 eliminated exactly; v_0 pinned via C¹ term
pub const BANDWIDTH: usize = 3;
pub const MAX_OBSTACLES: usize = 8;
pub const ROOM: f32 = 12.0; // Camera clearance radius (u); 2 * ROOM = 24.0 u
pub const SIGHTLINE_CLEAR_MIN: f32 = 6.0; // Min SDF margin from obstacle surface to camera-to-hero ray (u)
pub const ANTICIPATE_CLEAR_MIN: f32 = 14.0; // Look-ahead SDF margin for anticipatory QP knot pre-bias (u)
pub const HERO_TORSO_HEIGHT: f32 = 30.0; // Mid-torso height for dual-ray sightline clearance (u)
pub const HERO_EYE_HEIGHT_DEFAULT: f32 = 64.0;
pub const DEFAULT_CUT_DIST_THRESHOLD: f32 = 250.0;
pub const SPLIT_FIGHT_MIN_RATIO: f32 = 0.72;
pub const SPLIT_FIGHT_MIN_SEP_U: f32 = 220.0;
/// An opponent this near the hero draws the look-at point at full strength, fading to none at `FIGHT_FAR_U`: further
/// off is not the same fight.
pub const FIGHT_NEAR_U: f32 = 600.0;
pub const FIGHT_FAR_U: f32 = 1200.0;
/// The furthest the look-at point is drawn from the hero toward an opponent, so the hero stays in frame.
pub const FIGHT_PULL_MAX_U: f32 = 80.0;
/// The shortest time an angle is kept while it still sees the hero: a camera that changes its mind every few frames
/// can't be watched.
pub const CANDIDATE_MIN_HOLD_S: f32 = 1.5;
/// The furthest an automatic look turns from the hero (radians, about 18 degrees): beyond it they leave the picture.
/// A person who has taken the aim may look anywhere.
pub const HERO_FRAME_RAD: f32 = 0.32;
/// The game's own vertical field of view, in degrees. A film can crop it and never widen it.
pub const BASE_FOV_DEG: f32 = 73.74;
/// How much of the picture's height a hero's feet and crown are kept inside.
pub const BODY_FRAME: f32 = 0.92;
const CORRIDOR_OPEN: f32 = 1.0e7;
pub const BT_FEAT_DIM: usize = 16;
pub const BT_MLP_HIDDEN: usize = 7;

// Frozen analytic safety core thresholds for preference residual gating
pub const CORE_WALL_CLEAR_MIN: f32 = 10.0;
pub const CORE_VISIBILITY_MIN: f32 = 0.55;
pub const CORE_SUBJ_DE_MIN: f32 = 0.14;
pub const CORE_VFX_DE_MIN: f32 = 0.18;
pub const CORE_CVD_DE_MIN: f32 = 0.10;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn zero() -> Self {
        Self { x: 0.0, y: 0.0, z: 0.0 }
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }

    #[inline]
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[inline]
    pub fn norm_sq(self) -> f32 {
        self.dot(self)
    }

    #[inline]
    pub fn norm(self) -> f32 {
        self.norm_sq().sqrt()
    }

    #[inline]
    pub fn normalize_or(self, fallback: Self) -> Self {
        let n = self.norm();
        if n > 1e-6 && n.is_finite() {
            self.scale(1.0 / n)
        } else {
            fallback
        }
    }

    #[inline]
    pub fn lerp(self, rhs: Self, t: f32) -> Self {
        self.scale(1.0 - t).add(rhs.scale(t))
    }

    #[inline]
    pub fn clamp_mag(self, max_len: f32) -> Self {
        if !self.is_finite() || !max_len.is_finite() || max_len <= 0.0 {
            return Self::zero();
        }
        let n = self.norm();
        if !n.is_finite() {
            return Self::zero();
        }
        if n > max_len && n > 1e-6 {
            self.scale(max_len / n)
        } else {
            self
        }
    }

    #[inline]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }

    #[inline]
    pub fn axis(self, a: usize) -> f32 {
        match a {
            0 => self.x,
            1 => self.y,
            _ => self.z,
        }
    }

    #[inline]
    pub fn set_axis(&mut self, a: usize, v: f32) {
        match a {
            0 => self.x = v,
            1 => self.y = v,
            _ => self.z = v,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct StateSample {
    pub pos: Vec3,
    pub vel: Vec3,
    pub acc: Vec3,
    pub dt: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct RingBuffer {
    pub entries: [StateSample; RING_CAP],
    pub head: usize,
    pub len: usize,
}

impl Default for RingBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl RingBuffer {
    pub const fn new() -> Self {
        Self {
            entries: [StateSample {
                pos: Vec3::zero(),
                vel: Vec3::zero(),
                acc: Vec3::zero(),
                dt: 1.0 / 120.0,
            }; RING_CAP],
            head: 0,
            len: 0,
        }
    }

    #[inline]
    pub fn push(&mut self, sample: StateSample) {
        self.entries[self.head] = sample;
        self.head = (self.head + 1) % RING_CAP;
        if self.len < RING_CAP {
            self.len += 1;
        }
    }

    #[inline]
    pub fn latest(&self) -> StateSample {
        if self.len == 0 {
            return StateSample::default();
        }
        let idx = (self.head + RING_CAP - 1) % RING_CAP;
        self.entries[idx]
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Entity {
    pub pos: Vec3,
    pub vel: Vec3,
    pub srgb: [f32; 3],
    pub threat: f32,
    pub priority: f32,
    pub radius: f32,
    pub visibility: f32,
    pub salience: f32,
    pub color_score: f32,
    pub id: u16,
    pub active: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EntityArena {
    pub entities: [Entity; MAX_ENTITIES],
    pub count: usize,
    pub top_indices: [usize; TOP_K_COLOR],
    pub top_count: usize,
}

impl Default for EntityArena {
    fn default() -> Self {
        Self::new()
    }
}

impl EntityArena {
    pub const fn new() -> Self {
        Self {
            entities: [Entity {
                pos: Vec3::zero(),
                vel: Vec3::zero(),
                srgb: [0.5, 0.5, 0.5],
                threat: 0.0,
                priority: 0.0,
                radius: 8.0,
                visibility: 1.0,
                salience: 0.0,
                color_score: 0.0,
                id: 0,
                active: false,
            }; MAX_ENTITIES],
            count: 0,
            top_indices: [0; TOP_K_COLOR],
            top_count: 0,
        }
    }
}

/// 64-byte Linear Bradley-Terry Preference Residual (16 f32, default).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LinearBtResidual {
    pub weights: [f32; BT_FEAT_DIM],
}

impl LinearBtResidual {
    pub const fn zero() -> Self {
        Self {
            weights: [0.0; BT_FEAT_DIM],
        }
    }

    /// Core broadcast taste residual (64 B) learned via Bradley-Terry optimization
    /// over 12 blind visually-judged 3D duels (10/12 = 83.3% LOO-CV; 5/6 unoccluded unseen wins).
    /// Sign-constrained 64 B Linear core taste residual (v1.0): trained on 224 parallel
    /// visually-judged 3D duels across 5 domains (94.68% 10-fold CV; 38/40 = 95.0%
    /// on untouched blind 40-duel held-out benchmark; bg_clutter <= 0, tangent_clean >= 0).
    pub const fn broadcast_distilled_v10() -> Self {
        Self {
            weights: [
                -0.3393, 0.9438, 1.4617, 0.5771, 1.3766, 0.8058, 0.0000, 0.9166,
                0.4073, 1.5315, 0.9646, 0.0000, 1.3333, 0.3635, 2.0000, 0.4166,
            ],
        }
    }

    pub const fn broadcast_core_v09() -> Self {
        Self {
            weights: [
                -0.2039, -0.1042, 0.0994, 0.4439, 2.0000, -0.1884, -0.3088, 0.2604,
                0.1906, 0.8936, -0.1884, -0.1409, 0.8834, 1.3779, 1.8953, 0.7788,
            ],
        }
    }

    pub const fn esports_tactical() -> Self {
        Self {
            weights: [
                1.15, 0.95, 0.35, 1.05, 0.10, 0.45, -0.85, -0.55,
                0.20, 0.15, 0.40, -0.30, 0.05, 0.15, 0.60, -0.10,
            ],
        }
    }

    pub const fn cinematic_trailer() -> Self {
        Self {
            weights: [
                -1.20, 0.25, 0.30, 0.15, 0.10, 0.30, -0.10, 0.95,
                1.10, 1.05, 0.20, 0.75, 0.65, 0.35, 0.25, 0.55,
            ],
        }
    }

    pub const fn skin_showcase() -> Self {
        Self {
            weights: [
                -0.25, -1.25, -0.75, -0.45, 1.25, 1.10, -0.70, -0.20,
                0.35, -0.35, 0.60, -0.20, 0.80, 0.45, 0.05, 0.70,
            ],
        }
    }

    #[inline]
    pub fn score(&self, phi: &[f32; BT_FEAT_DIM]) -> f32 {
        let mut s = 0.0f32;
        for i in 0..BT_FEAT_DIM {
            s += self.weights[i] * phi[i];
        }
        s
    }
}

/// Optional 508-byte 16 -> 7 -> 1 tanh MLP Bradley-Terry Preference Residual (127 f32).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MlpBtResidual {
    pub w1: [[f32; BT_FEAT_DIM]; BT_MLP_HIDDEN], // 112 f32
    pub b1: [f32; BT_MLP_HIDDEN],                // 7 f32
    pub w2: [f32; BT_MLP_HIDDEN],                // 7 f32
    pub b2: f32,                                 // 1 f32
}

impl Default for MlpBtResidual {
    fn default() -> Self {
        Self::zero()
    }
}

impl MlpBtResidual {
    /// Distilled 508 B Nonlinear MLP taste residual (16->7->1 tanh, 127 f32, v1.0-RC):
    /// 23/24 (95.8%) 24-fold LOO-CV on blind visually-judged hard cinematography duels.
    pub const fn broadcast_distilled_v10() -> Self {
        Self {
            w1: [
                [0.0787, 0.0389, -0.4362, -0.0406, -0.0813, 0.5825, 0.5508, -0.3362, 0.0539, 0.0415, 0.1935, -0.2322, -0.0606, -0.3326, -0.8791, 0.1669],
                [0.0735, 0.0103, -0.3348, -0.0505, 0.0306, 0.3911, 0.4266, -0.1692, 0.0132, 0.0144, 0.1504, -0.1826, -0.0610, -0.2773, -0.6472, 0.1322],
                [0.0735, 0.0102, -0.3343, -0.0506, 0.0312, 0.3900, 0.4260, -0.1683, 0.0130, 0.0143, 0.1502, -0.1824, -0.0610, -0.2770, -0.6461, 0.1320],
                [-0.0786, -0.0396, 0.4384, 0.0403, 0.0838, -0.5864, -0.5534, 0.3400, -0.0547, -0.0423, -0.1944, 0.2333, 0.0605, 0.3337, 0.8841, -0.1676],
                [-0.0737, -0.0106, 0.3360, 0.0505, -0.0296, -0.3932, -0.4282, 0.1709, -0.0136, -0.0147, -0.1509, 0.1832, 0.0611, 0.2781, 0.6500, -0.1326],
                [0.0738, 0.0108, -0.3367, -0.0504, 0.0289, 0.3947, 0.4292, -0.1720, 0.0138, 0.0149, 0.1512, -0.1836, -0.0611, -0.2785, -0.6517, 0.1330],
                [-0.0736, -0.0103, 0.3345, 0.0506, -0.0307, -0.3908, -0.4263, 0.1690, -0.0132, -0.0144, -0.1503, 0.1825, 0.0610, 0.2772, 0.6468, -0.1321],
            ],
            b1: [0.7605, 0.5541, 0.5530, -0.7650, -0.5565, 0.5581, -0.5536],
            w2: [-1.6360, -1.2209, -1.2188, 1.6452, 1.2256, -1.2287, 1.2201],
            b2: -0.0000,
        }
    }

    pub const fn zero() -> Self {
        Self {
            w1: [[0.0; BT_FEAT_DIM]; BT_MLP_HIDDEN],
            b1: [0.0; BT_MLP_HIDDEN],
            w2: [0.0; BT_MLP_HIDDEN],
            b2: 0.0,
        }
    }

    #[inline]
    pub fn score(&self, phi: &[f32; BT_FEAT_DIM]) -> f32 {
        let mut out = self.b2;
        for h in 0..BT_MLP_HIDDEN {
            let mut z = self.b1[h];
            for i in 0..BT_FEAT_DIM {
                z += self.w1[h][i] * phi[i];
            }
            out += self.w2[h] * z.tanh();
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResidualMode {
    Disabled = 0,
    Linear64B = 1,
    Mlp508B = 2,
    ModeBank320B = 3,
    AuHierarchy408B = 4,
}

/// Canonical 16-feature names and ordering for `AngleCandidate::features` (`phi`).
///
/// Sign invariant: `pitch_norm` (`idx 0`) is in `[-1, 1]` where **negative = looking down / elevated**
/// and **positive = looking up / low-angle**. All other 15 features are normalized to `[0, 1]`.
pub const BT_FEATURE_NAMES: [&str; BT_FEAT_DIM] = [
    "pitch_norm",
    "action_fill",
    "headroom_ok",
    "heroes_in_frame",
    "face_visibility",
    "opp_clear_vis",
    "bg_clutter",
    "fg_parallax",
    "warmth_contrast",
    "vfx_beam_read",
    "subj_sep",
    "tangent_clean",
    "rim_light_score",
    "rule_of_thirds",
    "lead_not_short",
    "depth_separation",
];

/// Editorial intention mode supplied by a human broadcast director or upstream narrative engine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DirectorialMode {
    /// Universal broadcast readability & framing craft (`w_base` only).
    #[default]
    Universal = 0,
    /// Intimate hero-centric framing emphasizing individual mechanical skill and clutch tension.
    IndividualSkill = 1,
    /// Elevated tactical overview emphasizing team coordination, flanking geometry, and macro space.
    TacticalMacro = 2,
    /// Dramatic low-angle, foreground-parallax, high-rim-light framing for suspense and replays.
    CinematicDrama = 3,
    /// Rock-solid neutral-horizon continuity and effortless fast-trade readability.
    ContinuityClarity = 4,
}

impl DirectorialMode {
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Recommended vertical FOV (degrees, matching Source 2 `HALF_HEIGHT = 0.75` ≈ 73.74° base).
    #[inline]
    pub const fn default_fov_deg(self) -> f32 {
        match self {
            Self::Universal => 73.74,
            Self::IndividualSkill => 64.0,
            Self::TacticalMacro => 84.0,
            Self::CinematicDrama => 70.0,
            Self::ContinuityClarity => 74.0,
        }
    }
}

/// 320-byte Intent-Conditioned Editorial Mode Bank (`5 × 16 f32`):
/// `score(phi, mode) = (w_base + w_delta[mode]) · phi` (for `Universal`, `w_delta = 0`).
///
/// Distilled across 964 visually-judged duels spanning 5 competitive games (Deadlock, Overwatch,
/// Marvel Rivals, CS2, Valorant) and paired editorial-intention trade-offs.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DirectorialModeBank {
    pub w_base: [f32; BT_FEAT_DIM],
    pub w_delta: [[f32; BT_FEAT_DIM]; 4],
}

impl Default for DirectorialModeBank {
    fn default() -> Self {
        Self::collaborative_v4()
    }
}

impl DirectorialModeBank {
    pub const fn collaborative_v4() -> Self {
        Self {
            w_base: [-0.5701, 0.4864, 1.1206, 0.4002, 1.7693, 1.2299, 0.4047, 1.1535, 1.4665, 2.0027, 1.7179, -0.3432, 2.3880, 1.7457, 2.5000, 0.0438],
            w_delta: [
                [1.0496, 1.0028, -0.0601, -1.4722, 1.2852, -0.1232, 0.0808, 0.7872, 0.0762, -0.3530, -0.8564, -0.0951, 0.6733, 0.0622, 0.3768, -0.4478],
                [-1.7032, -1.6052, 0.0946, 2.3100, -2.1957, 0.1852, -0.0399, -1.3980, -0.1719, 0.4787, 1.3072, 0.1534, -1.2682, -0.1088, -0.7023, 0.7393],
                [1.6174, 0.5926, -0.7595, 0.0000, -0.3061, -0.4308, 0.2438, 2.0028, 1.1857, -0.7529, -0.5751, -0.3718, 1.2727, -0.3699, -0.1077, 0.9452],
                [-1.9119, -0.7101, 0.8741, 0.0000, 0.2630, 0.5097, -0.3037, -2.4238, -1.4691, 0.8850, 0.6078, 0.4232, -1.6010, 0.4438, 0.0978, -1.1702],
            ],
        }
    }

    /// Resolve effective 64-byte linear taste vector for `mode` (single `O(16)` add).
    #[inline]
    pub fn effective_linear(&self, mode: DirectorialMode) -> LinearBtResidual {
        let mut w = self.w_base;
        let idx = mode.index();
        if (1..=4).contains(&idx) {
            let d = &self.w_delta[idx - 1];
            for i in 0..BT_FEAT_DIM {
                w[i] += d[i];
            }
        }
        LinearBtResidual { weights: w }
    }

    /// Score a canonical 16-feature vector `phi` under `mode`.
    #[inline]
    pub fn score(&self, phi: &[f32; BT_FEAT_DIM], mode: DirectorialMode) -> f32 {
        self.effective_linear(mode).score(phi)
    }
}

/// 408-byte Hierarchical Autogenic Unity (`AU-Hierarchy`) Directorial Head (`102 f32`).
///
/// Combines two psychologically grounded stages using zero `exp()`/`tanh()` (pure `f32::sqrt`):
/// 1. **Level 1 — One-Sided Perceptual Clarity Gate** over `[opp_clear_vis, bg_clutter, vfx_beam_read, tangent_clean]`:
///    - Obstructed cameras (`v < 0`) receive a smooth one-sided clarity deficit penalty AND their
///      Autogenic Unity algebraic gate `0.5 * (1 + v / sqrt(1 + v^2))` suppresses editorial bonuses.
///    - When competing cameras are both clear (`v > 0`), the clarity deficit vanishes so minor
///      visibility noise never hijacks specialized editorial modes.
/// 2. **Level 2 — Per-Mode Editorial Weights + Semantic Autogenic Unity (`au_g`) Symplectic Attention**
///    (from `worflor/luma`): radial coherence `j = u*du + w*dw` and trade-off wedge `k = u*dw - w*du`
///    saturated by `y / sqrt(1 + y^2)` across 8 psychologically coupled directorial pairs.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AuHierarchyHead {
    pub vis_w: [f32; 4],
    pub vis_bias: f32,
    pub alpha_vis: f32,
    pub w_mode: [[f32; BT_FEAT_DIM]; 5],
    pub g_au: [f32; BT_FEAT_DIM],
}

/// 8 psychologically coupled directorial trade-off pairs for Autogenic Unity (`au_g`) attention.
pub const AU_SEMANTIC_PAIRS: [(usize, usize); 8] = [
    (0, 3),   // pitch_norm <-> heroes_in_frame
    (1, 5),   // action_fill <-> opp_clear_vis
    (7, 6),   // fg_parallax <-> bg_clutter
    (12, 9),  // rim_light_score <-> vfx_beam_read
    (14, 15), // lead_not_short <-> depth_separation
    (4, 10),  // face_visibility <-> subj_sep
    (2, 13),  // headroom_ok <-> rule_of_thirds
    (8, 11),  // warmth_contrast <-> tangent_clean
];

impl Default for AuHierarchyHead {
    fn default() -> Self {
        Self::distilled_v6()
    }
}

impl AuHierarchyHead {
    #[allow(clippy::approx_constant)]
    pub const fn distilled_v6() -> Self {
        Self {
            vis_w: [0.5339, -0.7755, 1.1583, 0.9331],
            vis_bias: -0.4000,
            alpha_vis: 5.0000,
            w_mode: [
                [-0.1585, 0.7830, 0.4613, 0.6716, 0.7160, 0.7705, -0.0438, 0.4931, 0.3962, 0.5700, 0.2815, -0.2715, 0.9767, 0.6221, 0.9441, 0.4697],
                [0.6051, 0.9424, 0.0564, -0.8096, 1.2351, 0.0223, 0.2957, 0.6975, 0.1088, -0.1385, -0.2416, -0.2224, 0.6343, 0.0016, -0.0183, -0.3627],
                [-0.4604, -0.2863, 0.1907, 1.5097, -0.6598, 0.6813, -0.1489, -0.2568, 0.0907, 0.2759, 0.6793, 0.0250, -0.1096, 0.0054, 0.1184, 0.3659],
                [0.5396, 0.6357, -0.2337, 0.1348, -0.1857, 0.4171, -0.2386, 0.9755, 0.6875, -0.2927, -0.2010, -0.3450, 0.7648, -0.2781, -0.2849, 0.8177],
                [-0.7437, 0.1329, 0.6184, 0.6085, -0.2212, 0.7809, -0.2058, -0.8455, -0.5845, 0.5235, -0.2206, 0.2213, -0.3691, 0.6838, 0.7087, 0.1227],
            ],
            g_au: [0.0000, 0.0302, 0.0000, -0.1978, 0.0000, 0.1134, 0.0000, 0.1333, 0.0000, -0.0150, 0.0000, -0.1897, 0.0000, 0.1048, 0.0000, 0.1337],
        }
    }

    /// Level-1 Autogenic Unity algebraic clarity gate `0.5 * (1 + v / sqrt(1 + v^2))` in `(0, 1)`.
    /// Used both for editorial gating and for clarity-weighted IIA-immune candidate pool context.
    #[inline]
    pub fn clarity_gate(&self, phi: &[f32; BT_FEAT_DIM]) -> f32 {
        let v = self.vis_bias
            + self.vis_w[0] * phi[5]
            + self.vis_w[1] * phi[6]
            + self.vis_w[2] * phi[9]
            + self.vis_w[3] * phi[11];
        if !v.is_finite() {
            return 0.0;
        }
        let qv = 1.0_f32 / (1.0_f32 + v * v).sqrt();
        0.5_f32 * (1.0_f32 + v * qv)
    }

    /// Score candidate feature vector `phi` against rival-pool context `ctx` under editorial `mode`.
    #[inline]
    pub fn score(&self, phi: &[f32; BT_FEAT_DIM], ctx: &[f32; BT_FEAT_DIM], mode: DirectorialMode) -> f32 {
        let v = self.vis_bias
            + self.vis_w[0] * phi[5]
            + self.vis_w[1] * phi[6]
            + self.vis_w[2] * phi[9]
            + self.vis_w[3] * phi[11];
        let qv = 1.0_f32 / (1.0_f32 + v * v).sqrt();
        let gate = 0.5_f32 * (1.0_f32 + v * qv);
        let deficit = 0.5_f32 * ((v * v + 0.16_f32).sqrt() - v);

        let wm = &self.w_mode[mode.index().min(4)];
        let mut e = 0.0_f32;
        for i in 0..BT_FEAT_DIM {
            e += wm[i] * phi[i];
        }
        // Autogenic Unity (au_g) symplectic attention over 8 semantic trade-off pairs
        for (r, &(ia, ib)) in AU_SEMANTIC_PAIRS.iter().enumerate() {
            let u = phi[ia];
            let w = phi[ib];
            let du = ctx[ia] - u;
            let dw = ctx[ib] - w;
            let j = u * du + w * dw;
            let k = u * dw - w * du;
            let fj = j / (1.0_f32 + j * j).sqrt();
            let fk = k / (1.0_f32 + k * k).sqrt();
            e += self.g_au[2 * r] * fj + self.g_au[2 * r + 1] * fk;
        }
        let out = -self.alpha_vis * deficit + gate * e;
        if out.is_finite() { out } else { 0.0 }
    }
}

/// Extract the canonical 16-feature compositional vector `phi` from a candidate camera pose
/// and local scene state.
///
/// Enforces the canonical `pitch_norm` sign contract: **negative = looking down / elevated**,
/// **positive = looking up / low-angle**.
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn extract_view_features(
    cam_pos: Vec3,
    look_at: Vec3,
    hero_pos: Vec3,
    hero_eye_height: f32,
    hero_forward: Vec3,
    hero_vel: Vec3,
    primary_opp_pos: Option<Vec3>,
    wall_clear_u: f32,
    sightline_clear_u: f32,
    opp_sightline_clear_u: f32,
    bg_srgb: [f32; 3],
    heroes_visible_ratio: f32,
) -> [f32; BT_FEAT_DIM] {
    let hero_eye = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + hero_eye_height);
    let view_vec = look_at.sub(cam_pos);
    let dist_hero = hero_eye.sub(cam_pos).norm().max(1.0);
    let horiz = view_vec.x.hypot(view_vec.y).max(1e-4);
    // Canonical sign: negative = looking down (elevated), positive = looking up (low-angle).
    let pitch_norm = (view_vec.z.atan2(horiz) / core::f32::consts::FRAC_PI_2).clamp(-1.0, 1.0);

    // 1. action_fill: hero angular screen-height fill (ideal close ~100u -> ~0.85, distant ~260u -> ~0.35)
    let action_fill = (88.0 / dist_hero.max(40.0)).clamp(0.05, 1.0);
    // 2. headroom_ok: penalize extreme steep pitch or looking straight into floor/ceiling
    let headroom_ok = (1.0 - (pitch_norm.abs() - 0.55).max(0.0) * 1.6).clamp(0.1, 1.0);
    // 3. heroes_in_frame: caller-supplied ratio or boosted by wider distance
    let heroes_in_frame = if heroes_visible_ratio.is_finite() {
        heroes_visible_ratio.clamp(0.0, 1.0)
    } else {
        (dist_hero / 220.0).clamp(0.2, 1.0)
    };

    // 4. face_visibility: camera viewing hero from front/3-4 rather than dead-behind
    let to_cam = cam_pos.sub(hero_eye).normalize_or(Vec3::new(-1.0, 0.0, 0.0));
    let h_fwd = hero_forward.normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let face_visibility = (0.5 + 0.5 * to_cam.dot(h_fwd)).clamp(0.0, 1.0);

    // 5. opp_clear_vis: unobstructed opponent sightline
    let opp_clear_vis = if opp_sightline_clear_u.is_finite() {
        ((opp_sightline_clear_u + 8.0) / 36.0).clamp(0.0, 1.0)
    } else {
        1.0
    };

    // 6. bg_clutter: higher when camera is cramped near walls/obstacles or sightline is tight
    let wc = if wall_clear_u.is_finite() { wall_clear_u } else { 60.0 };
    let sl = if sightline_clear_u.is_finite() { sightline_clear_u } else { 40.0 };
    let bg_clutter = (1.0 - (wc.min(sl) / 48.0).clamp(0.0, 1.0)) * 0.85;

    // 7. fg_parallax: stronger at lower elevation & moderate-close lateral angle
    let fg_parallax = ((0.35 + pitch_norm * 0.65) * (120.0 / dist_hero.max(60.0))).clamp(0.0, 1.0);

    // 8. warmth_contrast: OKLab chroma separation of backdrop (calm dark/cool backdrops pop warm heroes)
    let bg_ok = srgb_to_oklab([
        if bg_srgb[0].is_finite() { bg_srgb[0].clamp(0.0, 1.0) } else { 0.25 },
        if bg_srgb[1].is_finite() { bg_srgb[1].clamp(0.0, 1.0) } else { 0.28 },
        if bg_srgb[2].is_finite() { bg_srgb[2].clamp(0.0, 1.0) } else { 0.34 },
    ]);
    let warmth_contrast = (1.0 - (bg_ok[0] - 0.42).abs() * 1.4).clamp(0.15, 1.0);

    // 9. vfx_beam_read: clearer when elevated slightly and sightline has margin
    let vfx_beam_read = (((sl + 4.0) / 32.0).clamp(0.0, 1.0) * (0.72 + (-pitch_norm).max(0.0) * 0.35)).clamp(0.0, 1.0);

    // 10. subj_sep: angular separation between hero and opponent from camera's viewpoint
    let subj_sep = if let Some(opp) = primary_opp_pos {
        let d1 = hero_eye.sub(cam_pos).normalize_or(Vec3::new(1.0, 0.0, 0.0));
        let d2 = opp.sub(cam_pos).normalize_or(d1);
        let sin_ang = (1.0 - d1.dot(d2).clamp(-1.0, 1.0).powi(2)).max(0.0).sqrt();
        (sin_ang * 1.6 + (-pitch_norm).max(0.0) * 0.35).clamp(0.0, 1.0)
    } else {
        (0.55 + (-pitch_norm).max(0.0) * 0.35).clamp(0.0, 1.0)
    };

    // 11. tangent_clean: clearance margin against background/foreground obstacle edges
    let tangent_clean = (sl / 28.0).clamp(0.0, 1.0);

    // 12. rim_light_score: enhanced on dark/mid-tone backdrops and low-angle 3/4 views
    let rim_light_score = ((1.0 - bg_ok[0]).clamp(0.2, 0.9) * (0.65 + (pitch_norm + 0.25).clamp(0.0, 0.6) * 0.5)).clamp(0.0, 1.0);

    // 13. rule_of_thirds: how cleanly hero sits near lateral third relative to look_at
    let cam_fwd = view_vec.normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let cam_right = Vec3::new(-cam_fwd.y, cam_fwd.x, 0.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let hero_lat = hero_eye.sub(look_at).dot(cam_right) / dist_hero;
    let rule_of_thirds = (1.0 - (hero_lat.abs() - 0.16).abs() * 3.0).clamp(0.2, 1.0);

    // 14. lead_not_short: look_at leads in hero's velocity/facing direction rather than short-siding
    let motion_dir = if hero_vel.norm_sq() > 25.0 {
        hero_vel.normalize_or(h_fwd)
    } else {
        h_fwd
    };
    let lead_dot = look_at.sub(hero_eye).normalize_or(motion_dir).dot(motion_dir);
    let lead_not_short = (0.5 + 0.5 * lead_dot).clamp(0.0, 1.0);

    // 15. depth_separation: multi-layer depth spread between camera, hero, and opponent/horizon
    let depth_separation = if let Some(opp) = primary_opp_pos {
        let d_opp = opp.sub(cam_pos).norm();
        ((d_opp - dist_hero).abs() / 160.0 + (-pitch_norm).max(0.0) * 0.25).clamp(0.15, 1.0)
    } else {
        (dist_hero / 200.0).clamp(0.2, 1.0)
    };

    [
        pitch_norm,
        action_fill,
        headroom_ok,
        heroes_in_frame,
        face_visibility,
        opp_clear_vis,
        bg_clutter,
        fg_parallax,
        warmth_contrast,
        vfx_beam_read,
        subj_sep,
        tangent_clean,
        rim_light_score,
        rule_of_thirds,
        lead_not_short,
        depth_separation,
    ]
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AngleCandidate {
    pub bg_srgb: [f32; 3],
    pub wall_clear_u: f32,
    pub sightline_clear_u: f32,
    pub visibility: f32,
    pub geo_cost: f32,
    pub features: [f32; BT_FEAT_DIM],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorWarning {
    #[default]
    None = 0,
    AllAnglesWashedOut = 1,
    GeoCostLimit = 2,
    AllAnglesWashedOutAndGeoCostLimit = 3,
    AllAnglesOccluded = 4,
    AllAnglesWashedOutAndOccluded = 5,
    AllAnglesOccludedAndGeoCostLimit = 6,
    AllAnglesWashedOutOccludedAndGeoCostLimit = 7,
}

impl ColorWarning {
    #[inline]
    pub const fn from_flags(washed: bool, geo: bool, occluded: bool) -> Self {
        match (washed, geo, occluded) {
            (false, false, false) => Self::None,
            (true, false, false) => Self::AllAnglesWashedOut,
            (false, true, false) => Self::GeoCostLimit,
            (true, true, false) => Self::AllAnglesWashedOutAndGeoCostLimit,
            (false, false, true) => Self::AllAnglesOccluded,
            (true, false, true) => Self::AllAnglesWashedOutAndOccluded,
            (false, true, true) => Self::AllAnglesOccludedAndGeoCostLimit,
            (true, true, true) => Self::AllAnglesWashedOutOccludedAndGeoCostLimit,
        }
    }

    #[inline]
    pub const fn is_washed_out(self) -> bool {
        (self as u8) & 1 != 0
    }

    #[inline]
    pub const fn is_geo_cost_limit(self) -> bool {
        (self as u8) & 2 != 0
    }

    #[inline]
    pub const fn is_occluded(self) -> bool {
        (self as u8) & 4 != 0
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ColorEvalResult {
    pub selected_idx: usize,
    pub subj_de: f32,
    pub vfx_de: f32,
    pub harmonic_de: f32,
    pub cvd_subj_de: f32,
    pub cvd_vfx_de: f32,
    pub cvd_hm: f32,
    pub deut_hm: f32,
    pub prot_hm: f32,
    pub washout: f32,
    pub sightline_clear_u: f32,
    pub geo_cost: f32,
    pub total_score: f32,
    pub residual_score: f32,
    pub subj_floor_met: bool,
    pub warning: ColorWarning,
    pub switched_from_incumbent: bool,
}

/// Checks the frozen analytic safety core gate before any learned residual is allowed to vote.
#[inline]
pub fn passes_frozen_core(
    wall_clear_u: f32,
    sightline_clear_u: f32,
    visibility: f32,
    subj_de: f32,
    vfx_de: f32,
) -> bool {
    wall_clear_u >= CORE_WALL_CLEAR_MIN
        && sightline_clear_u >= 0.0
        && visibility >= CORE_VISIBILITY_MIN
        && subj_de >= CORE_SUBJ_DE_MIN
        && vfx_de >= CORE_VFX_DE_MIN
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CueTWeights {
    // Salience weights
    pub w_threat: f32,
    pub w_prox: f32,
    pub w_vel: f32,
    pub w_vis: f32,
    pub w_priority: f32,
    // AR(2) coefficients (per axis) + CQLF P_cone45 stability & bounded slew bound
    pub ar1: [f32; 3],
    pub ar2: [f32; 3],
    pub ar_rho_max: f32,
    pub ar_slew_eps: f32,
    // Policy gains
    pub follow_dist: f32,
    pub follow_height: f32,
    pub lead_time: f32,
    pub target_bias: f32,
    pub override_decay: f32,
    pub override_max_offset: f32,
    pub candidate_switch_penalty: f32,
    // Luma-T v0.6 Harmonic Dual-Channel OKLab weights + subject-contrast floor
    pub w_delta_l: f32,
    pub w_delta_c: f32,
    pub w_delta_e: f32,
    pub w_subj_de: f32,
    pub w_vfx_de: f32,
    pub w_harmonic: f32,
    pub w_wash_pen: f32,
    pub w_geo_cost: f32,
    pub subj_de_floor: f32,
    pub subj_floor_penalty: f32,
    pub wash_warn_thresh: f32,
    pub geo_cost_limit: f32,
    pub residual_gain: f32,
    // v0.5/v0.6 Velocity-anchored C¹+Hermite receding-horizon decay QP weights
    pub buf_s: f32,      // Horizon length T_buf in seconds (e.g., 0.25, 0.50, 1.00)
    pub beta: f32,       // Receding-horizon decay rate (1/s): w_k = exp(-beta * t_k)
    pub lam_a: f32,      // Continuous-time acceleration penalty (integral-scaled by dt_k^-3)
    pub lam_j: f32,      // Continuous-time jerk penalty (integral-scaled by dt_k^-5)
    pub w_pin_v: f32,    // Velocity anchor strength (integral-scaled by dt_k^-1)
    pub w_pin_a: f32,    // Acceleration anchor strength (0.0 = default, avoids explicit a-feedback instability)
    // Legacy compatibility field for reporting
    pub max_slew_speed: f32,
}

impl Default for CueTWeights {
    fn default() -> Self {
        Self {
            w_threat: 1.6,
            w_prox: 1.2,
            w_vel: 0.45,
            w_vis: 1.0,
            w_priority: 0.85,
            ar1: [1.15, 1.15, 1.05],
            ar2: [-0.32, -0.32, -0.25],
            ar_rho_max: AR2_SLEW_R_MAX,
            ar_slew_eps: AR2_SLEW_EPS_MAX,
            follow_dist: 110.0,
            follow_height: 36.0,
            lead_time: 0.14,
            target_bias: 0.35,
            override_decay: 6.0,
            override_max_offset: 90.0,
            candidate_switch_penalty: 0.04,
            w_delta_l: 0.55,
            w_delta_c: 0.35,
            w_delta_e: 0.90,
            w_subj_de: 0.54,
            w_vfx_de: 0.48,
            w_harmonic: 1.15,
            w_wash_pen: 0.45,
            w_geo_cost: 0.65,
            subj_de_floor: 0.18,
            subj_floor_penalty: 3.5,
            wash_warn_thresh: 0.50,
            geo_cost_limit: 0.25,
            residual_gain: 0.22,
            buf_s: 0.50,
            beta: 4.0,
            lam_a: 0.008,
            lam_j: 0.00018,
            w_pin_v: 0.08,
            w_pin_a: 0.0,
            max_slew_speed: 600.0,
        }
    }
}

/// Exact sRGB -> Linear -> OKLab using Luma's `color.py` LMS and LAB matrices.
#[inline]
pub fn srgb_to_linear_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Constant 3x3 Viénot (1999) Deuteranopia simulation in linear sRGB (`0 B` learned weights).
#[inline]
pub fn simulate_deuteranopia_linear(lin_rgb: [f32; 3]) -> [f32; 3] {
    let r = lin_rgb[0];
    let g = lin_rgb[1];
    let b = lin_rgb[2];
    [
        (0.290_31 * r + 0.709_69 * g).clamp(0.0, 1.0),
        (0.290_31 * r + 0.709_69 * g).clamp(0.0, 1.0),
        (-0.021_97 * r + 0.021_97 * g + b).clamp(0.0, 1.0),
    ]
}

/// Constant 3x3 Viénot (1999) Protanopia simulation in linear sRGB (`0 B` learned weights).
#[inline]
pub fn simulate_protanopia_linear(lin_rgb: [f32; 3]) -> [f32; 3] {
    let r = lin_rgb[0];
    let g = lin_rgb[1];
    let b = lin_rgb[2];
    [
        (0.108_89 * r + 0.891_11 * g).clamp(0.0, 1.0),
        (0.108_89 * r + 0.891_11 * g).clamp(0.0, 1.0),
        (0.004_47 * r - 0.004_47 * g + b).clamp(0.0, 1.0),
    ]
}

#[inline]
pub fn linear_rgb_to_oklab(lin_rgb: [f32; 3]) -> [f32; 3] {
    let r = lin_rgb[0];
    let g = lin_rgb[1];
    let b = lin_rgb[2];

    let l = 0.412_221_5 * r + 0.536_332_55 * g + 0.051_445_994 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;

    let l_ = l.max(1e-12).cbrt();
    let m_ = m.max(1e-12).cbrt();
    let s_ = s.max(1e-12).cbrt();

    [
        0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
        1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
        0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    ]
}

#[inline]
pub fn srgb_to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let lin = [
        srgb_to_linear_channel(rgb[0]),
        srgb_to_linear_channel(rgb[1]),
        srgb_to_linear_channel(rgb[2]),
    ];
    linear_rgb_to_oklab(lin)
}

#[inline]
pub fn srgb_to_oklab_deuteranopia(rgb: [f32; 3]) -> [f32; 3] {
    let lin = [
        srgb_to_linear_channel(rgb[0]),
        srgb_to_linear_channel(rgb[1]),
        srgb_to_linear_channel(rgb[2]),
    ];
    linear_rgb_to_oklab(simulate_deuteranopia_linear(lin))
}

#[inline]
pub fn srgb_to_oklab_protanopia(rgb: [f32; 3]) -> [f32; 3] {
    let lin = [
        srgb_to_linear_channel(rgb[0]),
        srgb_to_linear_channel(rgb[1]),
        srgb_to_linear_channel(rgb[2]),
    ];
    linear_rgb_to_oklab(simulate_protanopia_linear(lin))
}

#[inline]
pub fn oklab_de(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (dl * dl + da * da + db * db).sqrt()
}

/// Smooth washout severity metric in [0, 1] combining subject and VFX OKLab contrast deficit.
#[inline]
pub fn compute_washout(subj_de: f32, vfx_de: f32) -> f32 {
    let subj_w = (1.0 - (subj_de / 0.25).clamp(0.0, 1.0)).powi(2);
    let vfx_w = (1.0 - (vfx_de / 0.28).clamp(0.0, 1.0)).powi(2);
    (0.55 * subj_w + 0.45 * vfx_w).clamp(0.0, 1.0)
}

/// Nash/Harmonic Dual-Channel Readability term combining subject and VFX OKLab contrast.
#[inline]
pub fn compute_harmonic_de(subj_de: f32, vfx_de: f32) -> f32 {
    (2.0 * subj_de * vfx_de) / (subj_de + vfx_de + 1e-4)
}

/// v0.8 Harmonic Dual-Channel Luma-T Angle Selector with:
/// - Subject-Contrast Floor (`subj_de_floor = 0.18`)
/// - Zero-Weight Dual-CVD (`min(Deut, Prot)`) Viénot 1999 Readability Guard (`0 B` extra weights!)
/// - Segment-SDF Sightline Occlusion Guard (`sightline_clear_u`)
/// - Separated Warnings: `AllAnglesWashedOut`, `AllAnglesOccluded`, and `GeoCostLimit`
/// - Frozen-Core-Gated Preference Residual.
///
/// Evaluates candidate camera angles using the frozen-core gate and optional preference residual.
/// Note: `ResidualMode::ModeBank320B` and `ResidualMode::AuHierarchy408B` require mode/context-pool
/// state and are evaluated directly inside `CueT::step_with_clearance`; passing them here falls back
/// to `linear_bt`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn select_best_angle_luma_t(
    candidates: &[AngleCandidate],
    incumbent_idx: usize,
    hero_srgb: [f32; 3],
    vfx_srgb: [f32; 3],
    w: &CueTWeights,
    linear_bt: &LinearBtResidual,
    mlp_bt: Option<&MlpBtResidual>,
    residual_mode: ResidualMode,
    use_subj_floor: bool,
    use_harmonic: bool,
    use_cvd_guard: bool,
) -> ColorEvalResult {
    if candidates.is_empty() {
        return ColorEvalResult {
            selected_idx: 0,
            subj_de: 0.0,
            vfx_de: 0.0,
            harmonic_de: 0.0,
            cvd_subj_de: 0.0,
            cvd_vfx_de: 0.0,
            cvd_hm: 0.0,
            deut_hm: 0.0,
            prot_hm: 0.0,
            washout: 1.0,
            sightline_clear_u: -1.0,
            geo_cost: 0.0,
            total_score: f32::NEG_INFINITY,
            residual_score: 0.0,
            subj_floor_met: false,
            warning: ColorWarning::from_flags(true, false, true),
            switched_from_incumbent: false,
        };
    }

    let hero_lab = srgb_to_oklab(hero_srgb);
    let vfx_lab = srgb_to_oklab(vfx_srgb);
    let hero_deut = srgb_to_oklab_deuteranopia(hero_srgb);
    let vfx_deut = srgb_to_oklab_deuteranopia(vfx_srgb);
    let hero_prot = srgb_to_oklab_protanopia(hero_srgb);
    let vfx_prot = srgb_to_oklab_protanopia(vfx_srgb);

    // Pass 1: evaluate hard floors & warning predicates across all candidates
    let mut any_meets_floor = false;
    let mut any_unoccluded = false;
    let mut all_washed_out = true;
    let mut any_geo_blocked = false;
    for c in candidates {
        let bg_lab = srgb_to_oklab(c.bg_srgb);
        let subj_de = oklab_de(hero_lab, bg_lab);
        let vfx_de = oklab_de(vfx_lab, bg_lab);
        let wash = compute_washout(subj_de, vfx_de);
        if c.sightline_clear_u >= 0.0 {
            any_unoccluded = true;
        }
        if subj_de >= w.subj_de_floor && c.sightline_clear_u >= 0.0 {
            any_meets_floor = true;
        }
        if wash < w.wash_warn_thresh {
            all_washed_out = false;
        }
        if c.geo_cost > w.geo_cost_limit {
            any_geo_blocked = true;
        }
    }

    // Pass 2: score all candidates with frozen safety gate, sightline SDF, and CVD guard
    let mut best_idx = incumbent_idx.min(candidates.len() - 1);
    let mut best_score = f32::NEG_INFINITY;
    let mut best_subj_de = 0.0f32;
    let mut best_vfx_de = 0.0f32;
    let mut best_hm = 0.0f32;
    let mut best_cvd_subj = 0.0f32;
    let mut best_cvd_vfx = 0.0f32;
    let mut best_cvd_hm = 0.0f32;
    let mut best_deut_hm = 0.0f32;
    let mut best_prot_hm = 0.0f32;
    let mut best_wash = 1.0f32;
    let mut best_sl = 0.0f32;
    let mut best_geo = 0.0f32;
    let mut best_res = 0.0f32;
    let mut best_floor_met = false;

    for (i, c) in candidates.iter().enumerate() {
        // Hard sightline rejection when at least one unoccluded candidate exists
        if any_unoccluded && (c.sightline_clear_u.is_nan() || c.sightline_clear_u < 0.0) {
            continue;
        }

        let bg_lab = srgb_to_oklab(c.bg_srgb);
        let subj_de = oklab_de(hero_lab, bg_lab);
        let vfx_de = oklab_de(vfx_lab, bg_lab);
        let hm = compute_harmonic_de(subj_de, vfx_de);
        let wash = compute_washout(subj_de, vfx_de);
        let floor_met = subj_de >= w.subj_de_floor;

        // Zero-weight Dual-CVD (Deuteranopia & Protanopia) Viénot 1999 readability evaluation
        let bg_deut = srgb_to_oklab_deuteranopia(c.bg_srgb);
        let deut_subj_de = oklab_de(hero_deut, bg_deut);
        let deut_vfx_de = oklab_de(vfx_deut, bg_deut);
        let deut_hm = compute_harmonic_de(deut_subj_de, deut_vfx_de);

        let bg_prot = srgb_to_oklab_protanopia(c.bg_srgb);
        let prot_subj_de = oklab_de(hero_prot, bg_prot);
        let prot_vfx_de = oklab_de(vfx_prot, bg_prot);
        let prot_hm = compute_harmonic_de(prot_subj_de, prot_vfx_de);

        let cvd_subj_de = deut_subj_de.min(prot_subj_de);
        let cvd_vfx_de = deut_vfx_de.min(prot_vfx_de);
        let cvd_hm = deut_hm.min(prot_hm);

        // Hard subject-contrast floor when enabled and at least one unoccluded candidate passes it
        if use_subj_floor && any_meets_floor && !floor_met {
            continue;
        }

        let mut score = if use_harmonic {
            w.w_harmonic * hm + 0.15 * subj_de + 0.15 * vfx_de
                - w.w_wash_pen * wash
                - w.w_geo_cost * c.geo_cost
        } else {
            w.w_subj_de * subj_de + w.w_vfx_de * vfx_de
                - w.w_wash_pen * wash
                - w.w_geo_cost * c.geo_cost
        };

        if use_cvd_guard {
            score += 0.65 * cvd_hm;
            if cvd_subj_de < CORE_CVD_DE_MIN {
                let cdef = CORE_CVD_DE_MIN - cvd_subj_de;
                score -= 6.0 * cdef * cdef + 1.2 * cdef;
            }
        }

        if use_subj_floor && !floor_met {
            let deficit = (w.subj_de_floor - subj_de).max(0.0);
            score -= w.subj_floor_penalty * deficit * deficit;
        }

        // Strict frozen-core gating before preference residual is applied
        let res = if passes_frozen_core(
            c.wall_clear_u,
            c.sightline_clear_u,
            c.visibility,
            subj_de,
            vfx_de,
        ) {
            match residual_mode {
                ResidualMode::Disabled => 0.0,
                ResidualMode::Linear64B | ResidualMode::ModeBank320B | ResidualMode::AuHierarchy408B => w.residual_gain * linear_bt.score(&c.features),
                ResidualMode::Mlp508B => match mlp_bt {
                    Some(mlp) => w.residual_gain * mlp.score(&c.features),
                    None => 0.0,
                },
            }
        } else {
            0.0
        };
        score += res;

        // Small hysteresis against chattering on exact ties
        if i == incumbent_idx {
            score += 1e-4;
        }

        if score > best_score {
            best_score = score;
            best_idx = i;
            best_subj_de = subj_de;
            best_vfx_de = vfx_de;
            best_hm = hm;
            best_cvd_subj = cvd_subj_de;
            best_cvd_vfx = cvd_vfx_de;
            best_cvd_hm = cvd_hm;
            best_deut_hm = deut_hm;
            best_prot_hm = prot_hm;
            best_wash = wash;
            best_sl = c.sightline_clear_u;
            best_geo = c.geo_cost;
            best_res = res;
            best_floor_met = floor_met;
        }
    }

    // Separated warnings: washed out vs occluded vs geo cost limit
    let washed_flag = all_washed_out || best_wash >= w.wash_warn_thresh;
    let occluded_flag = !any_unoccluded || best_sl < 0.0;
    let geo_flag = any_geo_blocked && best_geo > w.geo_cost_limit * 0.85;
    let warning = ColorWarning::from_flags(washed_flag, geo_flag, occluded_flag);

    ColorEvalResult {
        selected_idx: best_idx,
        subj_de: best_subj_de,
        vfx_de: best_vfx_de,
        harmonic_de: best_hm,
        cvd_subj_de: best_cvd_subj,
        cvd_vfx_de: best_cvd_vfx,
        cvd_hm: best_cvd_hm,
        deut_hm: best_deut_hm,
        prot_hm: best_prot_hm,
        washout: best_wash,
        sightline_clear_u: best_sl,
        geo_cost: best_geo,
        total_score: best_score,
        residual_score: best_res,
        subj_floor_met: best_floor_met,
        warning,
        switched_from_incumbent: best_idx != incumbent_idx.min(candidates.len() - 1),
    }
}

/// Top-8 Luma-T OKLab Color Re-Ranker (zero heap allocation).
#[inline]
pub fn luma_t_rerank_top8(
    arena: &mut EntityArena,
    bg_srgb: [f32; 3],
    w: &CueTWeights,
) -> usize {
    let n = arena.count.min(MAX_ENTITIES);
    if n == 0 {
        arena.top_count = 0;
        return 0;
    }

    // 1. In-place partial selection/insertion of Top-8 indices by raw salience.
    let mut top = [0usize; TOP_K_COLOR];
    let mut top_sal = [f32::NEG_INFINITY; TOP_K_COLOR];
    let mut k_len = 0usize;

    for i in 0..n {
        if !arena.entities[i].active {
            continue;
        }
        let s = arena.entities[i].salience;
        if k_len < TOP_K_COLOR || s > top_sal[TOP_K_COLOR - 1] {
            let mut pos = if k_len < TOP_K_COLOR { k_len } else { TOP_K_COLOR - 1 };
            if k_len < TOP_K_COLOR {
                k_len += 1;
            }
            while pos > 0 && s > top_sal[pos - 1] {
                top_sal[pos] = top_sal[pos - 1];
                top[pos] = top[pos - 1];
                pos -= 1;
            }
            top_sal[pos] = s;
            top[pos] = i;
        }
    }

    // 2. Compute OKLab contrast & perceptual separation for Top-8 with subject-contrast floor.
    let bg_lab = srgb_to_oklab(bg_srgb);
    let bg_c = (bg_lab[1] * bg_lab[1] + bg_lab[2] * bg_lab[2]).sqrt();

    let mut top_score = [0.0f32; TOP_K_COLOR];
    for slot in 0..k_len {
        let idx = top[slot];
        let lab = srgb_to_oklab(arena.entities[idx].srgb);
        let c = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
        let dl = (lab[0] - bg_lab[0]).abs();
        let dc = (c - bg_c).abs();
        let da = lab[1] - bg_lab[1];
        let db = lab[2] - bg_lab[2];
        let de = (dl * dl + da * da + db * db).sqrt();
        let mut color_boost = w.w_delta_l * dl + w.w_delta_c * dc + w.w_delta_e * de;
        if de < w.subj_de_floor {
            let deficit = w.subj_de_floor - de;
            color_boost -= w.subj_floor_penalty * deficit * deficit;
        }
        let combined = arena.entities[idx].salience * (1.0 + 0.35 * color_boost).max(0.05);
        arena.entities[idx].color_score = combined;
        top_score[slot] = combined;
    }

    // 3. Re-sort Top-8 by color-boosted score (insertion sort, <= 8 elements).
    for i in 1..k_len {
        let key_idx = top[i];
        let key_sc = top_score[i];
        let mut j = i;
        while j > 0 && key_sc > top_score[j - 1] {
            top[j] = top[j - 1];
            top_score[j] = top_score[j - 1];
            j -= 1;
        }
        top[j] = key_idx;
        top_score[j] = key_sc;
    }

    arena.top_indices = top;
    arena.top_count = k_len;
    if k_len > 0 { top[0] } else { 0 }
}

/// CQLF Operator-Norm Stability Projection for AR(2) coefficients `(a1, a2)`.
#[inline]
pub fn project_ar2_cqlf_stable(a1: f32, a2: f32, rho_max: f32) -> (f32, f32) {
    let r = if rho_max.is_finite() { rho_max.clamp(0.1, 0.99) } else { 0.99 };
    let r2 = r * r;
    let a2_safe = if a2.is_finite() { a2 } else { 0.0 };
    let a2_c = a2_safe.clamp(-r2 + 1e-4, r2 - 1e-4);
    let a1_max = (r + a2_c / r).max(2e-4);
    let a1_safe = if a1.is_finite() { a1 } else { 0.0 };
    let a1_c = a1_safe.clamp(-a1_max + 1e-4, a1_max - 1e-4);
    (a1_c, a2_c)
}

/// Checks whether the AR(2) companion matrix `A = [[a1, a2], [1, 0]]` satisfies
/// `A^T P_cone45 A <= r^2 P_cone45` for sheared non-diagonal Lyapunov matrix
/// `P_cone45 = [[1, -sqrt(2)/3], [-sqrt(2)/3, 1/3]]`.
#[inline]
pub fn ar2_p_cone45_contractive(a1: f32, a2: f32, r: f32) -> bool {
    let r2 = r * r;
    let p11 = P_CONE45_11;
    let p12 = P_CONE45_12;
    let p22 = P_CONE45_22;

    // A^T P A for A = [[a1, a2], [1, 0]]:
    //   m11 = a1^2 * p11 + 2 * a1 * p12 + p22
    //   m12 = a1 * a2 * p11 + a2 * p12
    //   m22 = a2^2 * p11
    let m11 = a1 * a1 * p11 + 2.0 * a1 * p12 + p22;
    let m12 = a1 * a2 * p11 + a2 * p12;
    let m22 = a2 * a2 * p11;

    // Q = r^2 P - A^T P A must be positive semidefinite (Sylvester 2x2)
    let q11 = r2 * p11 - m11;
    let q12 = r2 * p12 - m12;
    let q22 = r2 * p22 - m22;
    let det = q11 * q22 - q12 * q12;
    q11 >= -1e-6 && q22 >= -1e-6 && det >= -1e-6
}

/// Radial projection of `(a1, a2)` into the exact `P_cone45` CQLF contraction ellipsoid
/// at radius `r_max` (zero heap allocation, fixed 18-iteration bisection).
/// Unlocks repeated real DC poles up to `r = 1/sqrt(2) = 0.7071` under arbitrary switching.
#[inline]
pub fn project_ar2_cone45(a1: f32, a2: f32, r_max: f32) -> (f32, f32) {
    let r = r_max.clamp(0.1, 0.99);
    if ar2_p_cone45_contractive(a1, a2, r) {
        return (a1, a2);
    }
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    for _ in 0..18 {
        let mid = 0.5 * (lo + hi);
        if ar2_p_cone45_contractive(mid * a1, mid * a2, r) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo * a1, lo * a2)
}

/// Enforces bounded AR(2) coefficient slew `|| (a1, a2) - (prev_a1, prev_a2) ||_inf <= eps`
/// per tick (default `eps = 0.05`). Under bounded slew, poles up to `r = 0.985` stay stable.
#[inline]
pub fn apply_ar2_slew_bound(
    prev_a1: f32,
    prev_a2: f32,
    tgt_a1: f32,
    tgt_a2: f32,
    eps: f32,
) -> (f32, f32) {
    let e = if eps.is_finite() { eps.clamp(0.0, AR2_SLEW_EPS_MAX) } else { AR2_SLEW_EPS_MAX };
    let p1 = if prev_a1.is_finite() { prev_a1 } else { 0.0 };
    let p2 = if prev_a2.is_finite() { prev_a2 } else { 0.0 };
    let t1 = if tgt_a1.is_finite() { tgt_a1 } else { p1 };
    let t2 = if tgt_a2.is_finite() { tgt_a2 } else { p2 };
    let da1 = (t1 - p1).clamp(-e, e);
    let da2 = (t2 - p2).clamp(-e, e);
    (p1 + da1, p2 + da2)
}

/// Computes the exact spectral radius of the AR(2) companion matrix [[a1, a2], [1, 0]].
#[inline]
pub fn ar2_spectral_radius(a1: f32, a2: f32) -> f32 {
    let disc = a1 * a1 + 4.0 * a2;
    if disc >= 0.0 {
        let s = disc.sqrt();
        let l1 = (0.5 * (a1 + s)).abs();
        let l2 = (0.5 * (a1 - s)).abs();
        l1.max(l2)
    } else {
        (-a2).max(0.0).sqrt()
    }
}

/// v0.5 Velocity-Anchored C¹+Hermite Receding-Horizon Decay 16-Knot Banded Cholesky Mini-QP (b = 3).
/// Continuous-time integral scaling:
///   min_x  dt_k * sum_k exp(-beta * t_k) ||x_k - r_k||^2
///        + (lam_a / dt_k^3) ||D2 x||^2
///        + (lam_j / dt_k^5) ||D3 x||^2
///        + (w_pin_v / dt_k) ||(x_1 - x_0) - v_0 * dt_k||^2
///        + (w_pin_a / dt_k^3) ||(x_2 - 2 x_1 + x_0) - a_0 * dt_k^2||^2   [default w_pin_a = 0.0]
/// `x_0` is eliminated exactly (`x_0 = p_0`). Half-bandwidth remains strictly `b = 3`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MiniQp {
    /// Banded lower Cholesky factor L of the 15x15 free-knot SPD system.
    pub chol: [[f64; BANDWIDTH + 1]; FREE_KNOTS],
    /// Full 16x4 symmetric lower-band matrix H (for exact boundary elimination RHS).
    pub h_band: [[f64; BANDWIDTH + 1]; KNOTS],
    /// Precomputed receding-horizon decay weights `q_k = exp(-beta * t_k) * dt_k`.
    pub q_k: [f64; KNOTS],
    /// Solved knots per axis (X, Y, Z) in f64 for high-Hz numerical stability.
    pub knots: [[f64; KNOTS]; 3],
    /// Knot spacing `dt_k = buf_s / (KNOTS - 1)` in seconds.
    pub knot_dt: f64,
    /// Integral-normalized velocity and acceleration pin weights.
    pub sv: f64,
    pub sa: f64,
    pub factored: bool,
    /// Cached parameters used for factorization.
    pub buf_s: f64,
    pub beta: f64,
    pub lam_a: f64,
    pub lam_j: f64,
    pub w_pin_v: f64,
    pub w_pin_a: f64,
}

impl Default for MiniQp {
    fn default() -> Self {
        Self::new(0.50)
    }
}

impl MiniQp {
    pub const fn new(buf_s: f64) -> Self {
        Self {
            chol: [[0.0; BANDWIDTH + 1]; FREE_KNOTS],
            h_band: [[0.0; BANDWIDTH + 1]; KNOTS],
            q_k: [0.0; KNOTS],
            knots: [[0.0; KNOTS]; 3],
            knot_dt: buf_s / ((KNOTS - 1) as f64),
            sv: 0.0,
            sa: 0.0,
            factored: false,
            buf_s,
            beta: 0.0,
            lam_a: 0.0,
            lam_j: 0.0,
            w_pin_v: 0.0,
            w_pin_a: 0.0,
        }
    }

    #[inline]
    fn add_stencil<const M: usize>(&mut self, start: usize, c: [f64; M], weight: f64) {
        for a in 0..M {
            let row = start + a;
            for b in 0..=a {
                let col = start + b;
                let off = row - col;
                if off <= BANDWIDTH {
                    self.h_band[row][off] += weight * c[a] * c[b];
                }
            }
        }
    }

    #[inline]
    fn h_get(&self, i: usize, j: usize) -> f64 {
        let (r, c) = if i >= j { (i, j) } else { (j, i) };
        let off = r - c;
        if off <= BANDWIDTH {
            self.h_band[r][off]
        } else {
            0.0
        }
    }

    /// Build the horizon-invariant 16-knot banded SPD matrix (b = 3) with exponential
    /// receding-horizon decay `w_k = exp(-beta * t_k)` and Cholesky-factor the 15x15 free block.
    pub fn factor(&mut self, w: &CueTWeights) {
        self.h_band = [[0.0; BANDWIDTH + 1]; KNOTS];
        self.chol = [[0.0; BANDWIDTH + 1]; FREE_KNOTS];

        let buf_s = if w.buf_s.is_finite() { (w.buf_s as f64).clamp(0.05, 5.0) } else { 0.50 };
        let dt_k = buf_s / ((KNOTS - 1) as f64);
        let beta = if w.beta.is_finite() { (w.beta as f64).clamp(0.0, 20.0) } else { 4.0 };
        let lam_a = if w.lam_a.is_finite() { (w.lam_a as f64).clamp(0.0, 1e4) } else { 0.008 };
        let lam_j = if w.lam_j.is_finite() { (w.lam_j as f64).clamp(1e-8, 1e4) } else { 0.00018 };
        let w_pin_v = if w.w_pin_v.is_finite() { (w.w_pin_v as f64).clamp(0.0, 1e4) } else { 0.08 };
        let w_pin_a = if w.w_pin_a.is_finite() { (w.w_pin_a as f64).clamp(0.0, 1e4) } else { 0.0 };

        // Integral-preserving receding-horizon decay weights: sum(q_k) == buf_s
        let mut q_sum = 0.0;
        for k in 0..KNOTS {
            let t_k = (k as f64) * dt_k;
            let raw = (-beta * t_k).exp();
            self.q_k[k] = raw;
            q_sum += raw;
        }
        let q_scale = buf_s / q_sum.max(1e-12);
        for k in 0..KNOTS {
            self.q_k[k] *= q_scale;
            self.h_band[k][0] += self.q_k[k];
        }

        // Continuous-time integral-normalized smoothness penalties
        let s2 = lam_a / (dt_k * dt_k * dt_k);
        let s3 = lam_j / (dt_k * dt_k * dt_k * dt_k * dt_k);
        let sv = w_pin_v / dt_k;
        let sa = w_pin_a / (dt_k * dt_k * dt_k);

        // C¹ velocity anchor (and optional C² accel anchor when w_pin_a > 0)
        if sv > 0.0 {
            self.add_stencil(0, [-1.0, 1.0], sv);
        }
        if sa > 0.0 {
            self.add_stencil(0, [1.0, -2.0, 1.0], sa);
        }

        // 2nd-order acceleration smoothness stencil: [1, -2, 1]
        if s2 > 0.0 {
            for i in 0..(KNOTS - 2) {
                self.add_stencil(i, [1.0, -2.0, 1.0], s2);
            }
        }
        // 3rd-order jerk smoothness stencil: [-1, 3, -3, 1] -> exact half-bandwidth b = 3
        if s3 > 0.0 {
            for i in 0..(KNOTS - 3) {
                self.add_stencil(i, [-1.0, 3.0, -3.0, 1.0], s3);
            }
        }

        // Banded Cholesky factorization of H_free = H[1..16, 1..16]
        for i in 0..FREE_KNOTS {
            let k_start = i.saturating_sub(BANDWIDTH);
            for j in k_start..=i {
                let mut sum = self.h_get(i + 1, j + 1);
                let m_start = i.saturating_sub(BANDWIDTH);
                for m in m_start..j {
                    let lik = self.chol[i][i - m];
                    let ljk = self.chol[j][j - m];
                    sum -= lik * ljk;
                }
                if i == j {
                    let diag = sum.max(1e-12).sqrt();
                    self.chol[i][0] = diag;
                } else {
                    self.chol[i][i - j] = sum / self.chol[j][0];
                }
            }
        }

        self.knot_dt = dt_k;
        self.sv = sv;
        self.sa = sa;
        self.buf_s = buf_s;
        self.beta = beta;
        self.lam_a = lam_a;
        self.lam_j = lam_j;
        self.w_pin_v = w_pin_v;
        self.w_pin_a = w_pin_a;
        self.factored = true;
    }

    #[inline]
    pub fn ensure_factored(&mut self, w: &CueTWeights) {
        if !self.factored
            || (self.buf_s - w.buf_s as f64).abs() > 1e-6
            || (self.beta - w.beta as f64).abs() > 1e-6
            || (self.lam_a - w.lam_a as f64).abs() > 1e-9
            || (self.lam_j - w.lam_j as f64).abs() > 1e-10
            || (self.w_pin_v - w.w_pin_v as f64).abs() > 1e-6
            || (self.w_pin_a - w.w_pin_a as f64).abs() > 1e-6
        {
            self.factor(w);
        }
    }

    /// Solve 1D trajectory with exact x_0 elimination and velocity-anchored C¹ pin in O(N * b).
    #[inline]
    pub fn solve_axis(
        &mut self,
        axis: usize,
        p0: f64,
        v0: f64,
        a0: f64,
        target: &[f64; KNOTS],
    ) {
        let h = self.knot_dt;
        let x0 = p0;
        self.knots[axis][0] = x0;

        let dv0 = v0 * h;
        let d2a0 = a0 * h * h;

        let mut rhs = [0.0f64; FREE_KNOTS];
        for i in 0..FREE_KNOTS {
            let row = i + 1;
            let mut b = self.q_k[row] * target[row];
            if row <= BANDWIDTH {
                b -= self.h_get(row, 0) * x0;
            }
            if row == 1 {
                b += self.sv * dv0 - 2.0 * self.sa * d2a0;
            } else if row == 2 {
                b += self.sa * d2a0;
            }
            rhs[i] = b;
        }

        // Forward substitution: L y = rhs
        let mut y = [0.0f64; FREE_KNOTS];
        for i in 0..FREE_KNOTS {
            let mut sum = rhs[i];
            let k_start = i.saturating_sub(BANDWIDTH);
            for j in k_start..i {
                sum -= self.chol[i][i - j] * y[j];
            }
            let diag = self.chol[i][0];
            y[i] = if diag.abs() > 1e-12 { sum / diag } else { 0.0 };
        }

        // Backward substitution: L^T x = y
        let mut x = [0.0f64; FREE_KNOTS];
        for i in (0..FREE_KNOTS).rev() {
            let mut sum = y[i];
            let j_end = (i + BANDWIDTH + 1).min(FREE_KNOTS);
            for j in (i + 1)..j_end {
                sum -= self.chol[j][j - i] * x[j];
            }
            let diag = self.chol[i][0];
            x[i] = if diag.abs() > 1e-12 { sum / diag } else { 0.0 };
        }

        self.knots[axis][1..(FREE_KNOTS + 1)].copy_from_slice(&x[..FREE_KNOTS]);
    }

    /// Evaluate exact C¹ Cubic Hermite position, velocity, and acceleration at `tau` seconds.
    /// Anchors `m_0 = v_0 * h` at `s = 0` without unstable explicit `a_0` feedback (`w_pin_a = 0`).
    #[inline]
    pub fn eval_hermite_axis(&self, axis: usize, tau: f64, v0: f64) -> (f64, f64, f64) {
        let h = self.knot_dt;
        let max_t = (KNOTS - 1) as f64 * h;
        if !tau.is_finite() || !h.is_finite() || h <= 0.0 || !max_t.is_finite() {
            return (self.knots[axis][0], 0.0, 0.0);
        }
        let t_clamped = tau.clamp(0.0, max_t);
        let kf = (t_clamped / h).floor();
        let k = (kf as usize).min(KNOTS - 2);
        let s = ((t_clamped - (k as f64) * h) / h).clamp(0.0, 1.0);

        let xs = &self.knots[axis];
        let p0 = xs[k];
        let p1 = xs[k + 1];

        let tangent = |idx: usize| -> f64 {
            if idx == 0 {
                v0 * h
            } else if idx == KNOTS - 1 {
                xs[idx] - xs[idx - 1]
            } else {
                0.5 * (xs[idx + 1] - xs[idx - 1])
            }
        };

        let m0 = tangent(k);
        let m1 = tangent(k + 1);

        let s2 = s * s;
        let s3 = s2 * s;

        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;

        let dh00 = 6.0 * s2 - 6.0 * s;
        let dh10 = 3.0 * s2 - 4.0 * s + 1.0;
        let dh01 = -6.0 * s2 + 6.0 * s;
        let dh11 = 3.0 * s2 - 2.0 * s;

        let ddh00 = 12.0 * s - 6.0;
        let ddh10 = 6.0 * s - 4.0;
        let ddh01 = -12.0 * s + 6.0;
        let ddh11 = 6.0 * s - 2.0;

        let pos = h00 * p0 + h10 * m0 + h01 * p1 + h11 * m1;
        let vel = (dh00 * p0 + dh10 * m0 + dh01 * p1 + dh11 * m1) / h;
        let acc = (ddh00 * p0 + ddh10 * m0 + ddh01 * p1 + ddh11 * m1) / (h * h);
        (pos, vel, acc)
    }

    #[inline]
    pub fn solve_and_eval(
        &mut self,
        p0: Vec3,
        v0: Vec3,
        a0: Vec3,
        target_end: Vec3,
        target_vel: Vec3,
        tau: f64,
        w: &CueTWeights,
    ) -> (Vec3, Vec3, Vec3) {
        self.ensure_factored(w);
        let h = self.knot_dt;
        let mut out_p = Vec3::zero();
        let mut out_v = Vec3::zero();
        let mut out_a = Vec3::zero();

        for axis in 0..3 {
            let p_start = p0.axis(axis) as f64;
            let v_start = v0.axis(axis) as f64;
            let a_start = a0.axis(axis) as f64;
            let p_end = target_end.axis(axis) as f64;
            let tv = target_vel.axis(axis) as f64;

            let mut target = [0.0f64; KNOTS];
            for k in 0..KNOTS {
                let tk = (k as f64) * h;
                target[k] = p_end + tv * (tk * 0.25);
            }
            self.solve_axis(axis, p_start, v_start, a_start, &target);
            let (ep, ev, ea) = self.eval_hermite_axis(axis, tau, v_start);
            out_p.set_axis(axis, ep as f32);
            out_v.set_axis(axis, ev as f32);
            out_a.set_axis(axis, ea as f32);
        }
        (out_p, out_v, out_a)
    }

    /// Solve 3D C¹+Hermite receding-horizon decay QP using caller-supplied pre-biased
    /// anticipatory reference knots (`refs[k]`, `k = 0..KNOTS`).
    #[inline]
    pub fn solve_and_eval_with_knots(
        &mut self,
        p0: Vec3,
        v0: Vec3,
        a0: Vec3,
        refs: &[Vec3; KNOTS],
        tau: f64,
        w: &CueTWeights,
    ) -> (Vec3, Vec3, Vec3) {
        self.ensure_factored(w);
        let mut out_p = Vec3::zero();
        let mut out_v = Vec3::zero();
        let mut out_a = Vec3::zero();

        for axis in 0..3 {
            let p_start = p0.axis(axis) as f64;
            let v_start = v0.axis(axis) as f64;
            let a_start = a0.axis(axis) as f64;

            let mut target = [0.0f64; KNOTS];
            for k in 0..KNOTS {
                target[k] = refs[k].axis(axis) as f64;
            }
            self.solve_axis(axis, p_start, v_start, a_start, &target);
            let (ep, ev, ea) = self.eval_hermite_axis(axis, tau, v_start);
            out_p.set_axis(axis, ep as f32);
            out_v.set_axis(axis, ev as f32);
            out_a.set_axis(axis, ea as f32);
        }
        (out_p, out_v, out_a)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Corridor {
    pub min: Vec3,
    pub max: Vec3,
}

/// Unbounded: a box the camera must stay in is the caller's to set. A default one would drag the camera off a hero
/// standing outside it, and a game map is larger than any guess.
impl Default for Corridor {
    fn default() -> Self {
        Self {
            min: Vec3::new(-CORRIDOR_OPEN, -CORRIDOR_OPEN, -CORRIDOR_OPEN),
            max: Vec3::new(CORRIDOR_OPEN, CORRIDOR_OPEN, CORRIDOR_OPEN),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ObstacleKind {
    #[default]
    Sphere = 0,
    VerticalCylinder = 1,
    AabbSlab = 2,
}

/// Exact 3D obstacle primitive supporting:
/// - `Sphere`: `center`, `radius`
/// - `VerticalCylinder`: `center_xy = (min.x, min.y)`, `z_min = min.z`, `z_max = max.z`, `radius`
/// - `AabbSlab`: `min`, `max`
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Obstacle {
    pub center: Vec3,
    pub min: Vec3,
    pub max: Vec3,
    pub radius: f32,
    pub kind: ObstacleKind,
    pub active: bool,
}

impl Obstacle {
    #[inline]
    pub const fn sphere(center: Vec3, radius: f32) -> Self {
        Self {
            center,
            min: Vec3::new(center.x - radius, center.y - radius, center.z - radius),
            max: Vec3::new(center.x + radius, center.y + radius, center.z + radius),
            radius,
            kind: ObstacleKind::Sphere,
            active: true,
        }
    }

    #[inline]
    pub const fn vertical_cylinder(center_xy: (f32, f32), z_min: f32, z_max: f32, radius: f32) -> Self {
        Self {
            center: Vec3::new(center_xy.0, center_xy.1, 0.5 * (z_min + z_max)),
            min: Vec3::new(center_xy.0, center_xy.1, z_min),
            max: Vec3::new(center_xy.0, center_xy.1, z_max),
            radius,
            kind: ObstacleKind::VerticalCylinder,
            active: true,
        }
    }

    #[inline]
    pub const fn aabb_slab(min: Vec3, max: Vec3) -> Self {
        Self {
            center: Vec3::new(
                0.5 * (min.x + max.x),
                0.5 * (min.y + max.y),
                0.5 * (min.z + max.z),
            ),
            min,
            max,
            radius: 0.0,
            kind: ObstacleKind::AabbSlab,
            active: true,
        }
    }

    #[inline]
    pub fn top_z(&self) -> f32 {
        match self.kind {
            ObstacleKind::Sphere => self.center.z + self.radius,
            ObstacleKind::VerticalCylinder | ObstacleKind::AabbSlab => self.max.z,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FallbackTier {
    #[default]
    None = 0,
    PullAlongRay = 1,
    ElevateOverObstacle = 2,
    RelaxSlewCap = 3,
    HeroEyeSnap = 4,
}

/// Collaborative aim-control mode for human observer / upstream producer takeover.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AimMode {
    /// Fully autonomous focus (hero eye + velocity lead + primary target bias).
    #[default]
    Auto,
    /// Softly bias the camera's look-at point toward `aim_override` by `blend` in `[0.0, 1.0]`.
    SoftBias(f32),
    /// Hard-lock the camera's look-at point onto `aim_override` (`blend = 1.0`), decaying smoothly on release.
    HardLock,
}

/// Broadcast cut recommendation reason (clean hard-cut signal instead of slewing through walls).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CutReason {
    #[default]
    None = 0,
    Forced = 1,
    Teleport = 2,
    Occlusion = 3,
}

/// What of a hero is to be in the picture: from `low` to `high` above their feet, and `reach` out from the middle of them
/// to any side, in units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Frame {
    pub low: f32,
    pub high: f32,
    pub reach: f32,
    /// The camera stands far enough off for all of it. Without, it stands where it is told and is only aimed.
    pub whole: bool,
}

impl Frame {
    fn sane(self) -> Frame {
        let all = [self.low, self.high, self.reach];
        if all.iter().any(|v| !v.is_finite()) || self.high <= self.low {
            return Frame::default();
        }
        Frame { low: self.low.clamp(-100.0, 400.0), high: self.high.clamp(-100.0, 400.0), reach: self.reach.clamp(0.0, 150.0), whole: self.whole }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StepInput {
    pub hero_pos: Vec3,
    pub hero_vel: Vec3,
    pub hero_forward: Vec3,
    pub hero_eye_height: f32,
    /// What of the hero is kept in the picture. All zeros when nobody knows, and then only the eye height is gone by.
    pub frame: Frame,
    /// The side the hero is watched from, in degrees left of the way they face: 180 is behind them, 0 in front.
    pub watch_from_deg: f32,
    pub human_override: Vec3,
    pub override_active: bool,
    pub bg_srgb: [f32; 3],
    pub hero_srgb: [f32; 3],
    pub vfx_srgb: [f32; 3],
    pub dt: f32,
    pub corridor: Corridor,
    pub obstacles: [Obstacle; MAX_OBSTACLES],
    pub obstacle_count: usize,
    /// Explicit world-space look-at target for human/producer aim collaboration.
    pub aim_override: Option<Vec3>,
    /// How `aim_override` blends with autonomous framing (`Auto`, `SoftBias(t)`, or `HardLock`).
    pub aim_mode: AimMode,
    /// Exponential decay time constant (seconds) for smooth aim handback after releasing `aim_override`.
    pub aim_handback_tau: f32,
    /// Active editorial intention mode (`Universal`, `IndividualSkill`, `TacticalMacro`, `CinematicDrama`, `ContinuityClarity`).
    pub mode: DirectorialMode,
    /// Optional vertical FOV override (degrees). When `None`, uses smoothly blended mode FOV.
    pub fov_override_deg: Option<f32>,
    /// Force a clean broadcast hard-cut recommendation on this tick.
    pub force_cut: bool,
    /// Hero single-tick displacement threshold (units) above which `cut_recommended` fires (`CutReason::Teleport`).
    pub cut_dist_threshold: f32,
}

impl Default for StepInput {
    fn default() -> Self {
        Self {
            hero_pos: Vec3::zero(),
            hero_vel: Vec3::zero(),
            hero_forward: Vec3::new(1.0, 0.0, 0.0),
            hero_eye_height: HERO_EYE_HEIGHT_DEFAULT,
            frame: Frame::default(),
            watch_from_deg: 180.0,
            human_override: Vec3::zero(),
            override_active: false,
            bg_srgb: [0.22, 0.25, 0.30],
            hero_srgb: [0.76, 0.24, 0.18],
            vfx_srgb: [0.95, 0.96, 0.98],
            dt: 1.0 / 64.0,
            corridor: Corridor::default(),
            obstacles: [Obstacle::default(); MAX_OBSTACLES],
            obstacle_count: 0,
            aim_override: None,
            aim_mode: AimMode::Auto,
            aim_handback_tau: 0.30,
            mode: DirectorialMode::Universal,
            fov_override_deg: None,
            force_cut: false,
            cut_dist_threshold: DEFAULT_CUT_DIST_THRESHOLD,
        }
    }
}

/// Exact Euclidean distance from point `p` to closed line segment `[a, b]`.
#[inline]
pub fn point_to_segment_dist(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b.sub(a);
    let len_sq = ab.norm_sq();
    if len_sq <= 1e-8 {
        return p.sub(a).norm();
    }
    let t = (p.sub(a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let closest = a.add(ab.scale(t));
    p.sub(closest).norm()
}

/// Exact Euclidean signed distance from point `p` to an `Obstacle` surface.
/// Negative inside the obstacle, zero on the surface, positive outside.
#[inline]
pub fn point_sdf(p: Vec3, ob: &Obstacle) -> f32 {
    match ob.kind {
        ObstacleKind::Sphere => p.sub(ob.center).norm() - ob.radius,
        ObstacleKind::VerticalCylinder => {
            let dx = p.x - ob.min.x;
            let dy = p.y - ob.min.y;
            let d_xy = (dx * dx + dy * dy).sqrt() - ob.radius;
            let d_z = (ob.min.z - p.z).max(p.z - ob.max.z);
            let out_d = d_xy.max(0.0).hypot(d_z.max(0.0));
            let in_d = d_xy.max(d_z).min(0.0);
            out_d + in_d
        }
        ObstacleKind::AabbSlab => {
            let cx = 0.5 * (ob.min.x + ob.max.x);
            let cy = 0.5 * (ob.min.y + ob.max.y);
            let cz = 0.5 * (ob.min.z + ob.max.z);
            let hx = 0.5 * (ob.max.x - ob.min.x);
            let hy = 0.5 * (ob.max.y - ob.min.y);
            let hz = 0.5 * (ob.max.z - ob.min.z);
            let qx = (p.x - cx).abs() - hx;
            let qy = (p.y - cy).abs() - hy;
            let qz = (p.z - cz).abs() - hz;
            let out_d = (qx.max(0.0) * qx.max(0.0)
                + qy.max(0.0) * qy.max(0.0)
                + qz.max(0.0) * qz.max(0.0))
            .sqrt();
            let in_d = qx.max(qy).max(qz).min(0.0);
            out_d + in_d
        }
    }
}

/// Exact minimum signed distance from line segment `[a, b]` to an `Obstacle` surface.
/// Negative means the segment intersects (occludes) the primitive.
#[inline]
pub fn segment_to_obstacle_sdf(a: Vec3, b: Vec3, ob: &Obstacle) -> f32 {
    match ob.kind {
        ObstacleKind::Sphere => point_to_segment_dist(ob.center, a, b) - ob.radius,
        ObstacleKind::VerticalCylinder | ObstacleKind::AabbSlab => {
            let ab = b.sub(a);
            let mut best = point_sdf(a, ob).min(point_sdf(b, ob));

            // Analytical critical points for fast exact bracket seeding
            if matches!(ob.kind, ObstacleKind::VerticalCylinder) {
                let ab_xy2 = ab.x * ab.x + ab.y * ab.y;
                if ab_xy2 > 1e-8 {
                    let t_xy = (((ob.min.x - a.x) * ab.x + (ob.min.y - a.y) * ab.y) / ab_xy2)
                        .clamp(0.0, 1.0);
                    best = best.min(point_sdf(a.add(ab.scale(t_xy)), ob));
                }
                if ab.z.abs() > 1e-8 {
                    for &zp in &[ob.min.z, ob.max.z] {
                        let tz = ((zp - a.z) / ab.z).clamp(0.0, 1.0);
                        best = best.min(point_sdf(a.add(ab.scale(tz)), ob));
                    }
                }
            } else {
                // Slab test for exact intersection detection + plane-crossing points
                let mut tmin = 0.0f32;
                let mut tmax = 1.0f32;
                let mut hit = true;
                for ax in 0..3 {
                    let d = ab.axis(ax);
                    let o = a.axis(ax);
                    let mn = ob.min.axis(ax);
                    let mx = ob.max.axis(ax);
                    if d.abs() <= 1e-8 {
                        if o < mn || o > mx {
                            hit = false;
                        }
                    } else {
                        let inv = 1.0 / d;
                        let mut t1 = (mn - o) * inv;
                        let mut t2 = (mx - o) * inv;
                        if t1 > t2 {
                            core::mem::swap(&mut t1, &mut t2);
                        }
                        tmin = tmin.max(t1);
                        tmax = tmax.min(t2);
                        if tmin > tmax {
                            hit = false;
                        }
                        let c1 = t1.clamp(0.0, 1.0);
                        let c2 = t2.clamp(0.0, 1.0);
                        best = best.min(point_sdf(a.add(ab.scale(c1)), ob));
                        best = best.min(point_sdf(a.add(ab.scale(c2)), ob));
                    }
                }
                if hit && tmin <= tmax {
                    let t_mid = 0.5 * (tmin.max(0.0) + tmax.min(1.0));
                    best = best.min(point_sdf(a.add(ab.scale(t_mid)), ob));
                }
            }

            // Golden-section refinement over [0, 1] (SDF to any compact convex primitive is convex)
            let phi_inv = 0.618_034f32;
            let mut lo = 0.0f32;
            let mut hi = 1.0f32;
            let mut x1 = hi - phi_inv * (hi - lo);
            let mut x2 = lo + phi_inv * (hi - lo);
            let mut f1 = point_sdf(a.add(ab.scale(x1)), ob);
            let mut f2 = point_sdf(a.add(ab.scale(x2)), ob);
            best = best.min(f1).min(f2);
            for _ in 0..14 {
                if f1 < f2 {
                    hi = x2;
                    x2 = x1;
                    f2 = f1;
                    x1 = hi - phi_inv * (hi - lo);
                    f1 = point_sdf(a.add(ab.scale(x1)), ob);
                    if f1 < best {
                        best = f1;
                    }
                } else {
                    lo = x1;
                    x1 = x2;
                    f1 = f2;
                    x2 = lo + phi_inv * (hi - lo);
                    f2 = point_sdf(a.add(ab.scale(x2)), ob);
                    if f2 < best {
                        best = f2;
                    }
                }
            }
            best
        }
    }
}

/// Minimum signed distance from active obstacle surfaces to the segment `[a, b]`.
/// Returns `f32::INFINITY` when no active obstacles exist; negative values mean the obstacle
/// intersects (occludes) the segment.
#[inline]
pub fn segment_sdf_clearance(
    a: Vec3,
    b: Vec3,
    obstacles: &[Obstacle; MAX_OBSTACLES],
    count: usize,
) -> f32 {
    let n = count.min(MAX_OBSTACLES);
    let mut min_sdf = f32::INFINITY;
    for i in 0..n {
        let ob = &obstacles[i];
        if !ob.active {
            continue;
        }
        let d = segment_to_obstacle_sdf(a, b, ob);
        if d.is_nan() {
            return f32::NEG_INFINITY;
        }
        if d < min_sdf {
            min_sdf = d;
        }
    }
    min_sdf
}

/// Dual-ray sightline clearance checking BOTH `cam -> hero_eye` AND `cam -> hero_torso`.
#[inline]
pub fn segment_sdf_clearance_hero_body(
    cam: Vec3,
    hero_eye: Vec3,
    hero_torso: Vec3,
    obstacles: &[Obstacle; MAX_OBSTACLES],
    count: usize,
) -> f32 {
    let sl_eye = segment_sdf_clearance(cam, hero_eye, obstacles, count);
    let sl_torso = segment_sdf_clearance(cam, hero_torso, obstacles, count);
    sl_eye.min(sl_torso)
}

/// Complete Source 2 / cross-engine camera pose and collaborative directorial output.
#[derive(Clone, Copy, Debug)]
pub struct StepOutput {
    pub cam_pos: Vec3,
    pub cam_vel: Vec3,
    pub cam_acc: Vec3,
    /// Smoothly resolved world-space look-at point.
    pub look_at: Vec3,
    /// Unit forward vector (`cam_pos -> look_at`).
    pub cam_forward: Vec3,
    /// Source 2 pitch in degrees (down-positive, clamped to `[-89°, 89°]`, matching `sight::lens::Camera`).
    pub pitch_deg: f32,
    /// Source 2 yaw in degrees (CCW from `+x`, matching `sight::lens::Camera`).
    pub yaw_deg: f32,
    /// Camera roll in degrees (horizon-locked `0.0`).
    pub roll_deg: f32,
    /// Vertical field of view in degrees (base `73.74°` matching Source 2 `HALF_HEIGHT = 0.75`).
    pub fov_deg: f32,
    /// Effective manual aim blend in `[0.0, 1.0]` (`0.0 = auto`, `1.0 = locked`).
    pub aim_blend: f32,
    pub active_mode: DirectorialMode,
    pub chosen_candidate_idx: usize,
    pub chosen_taste_score: f32,
    pub primary_target_idx: usize,
    /// Runner-up entity index for Picture-in-Picture (PiP) or split-fight monitoring.
    pub secondary_target_idx: Option<usize>,
    /// Ratio of runner-up salience to primary salience (`0.0..=1.0`).
    pub secondary_score_ratio: f32,
    /// True when two spatially separated fights have comparable high salience.
    pub split_fight_alert: bool,
    pub cut_recommended: bool,
    pub cut_reason: CutReason,
    pub latch_sign: f32,
    pub ar2_rho: f32,
    pub fallback_tier: FallbackTier,
    pub infeasible_escape: bool,
    pub sightline_clear_u: f32,
    pub sightline_occluded: bool,
}

/// Convert `cam_pos` + `look_at` into exact Source 2 `(cam_forward, pitch_deg, yaw_deg, roll_deg)`.
/// Matches `crates/sight/src/lens.rs::Camera::looking_at`: Z-up, yaw CCW from `+x`, pitch down-positive.
/// Ergonomic Source 2 camera pose matching `crates/sight/src/lens.rs::Camera`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct CameraPoseSource2 {
    pub pos: Vec3,
    pub pitch_deg: f32,
    pub yaw_deg: f32,
    pub roll_deg: f32,
    pub fov_deg: f32,
}

impl StepOutput {
    /// Convert directly into a `CameraPoseSource2` ready for `crates/sight` or `spec_goto`.
    #[inline]
    pub fn to_source2_pose(&self) -> CameraPoseSource2 {
        CameraPoseSource2 {
            pos: self.cam_pos,
            pitch_deg: self.pitch_deg,
            yaw_deg: self.yaw_deg,
            roll_deg: self.roll_deg,
            fov_deg: self.fov_deg,
        }
    }
}

#[inline]
pub fn pose_angles_source2(cam_pos: Vec3, look_at: Vec3) -> (Vec3, f32, f32, f32) {
    let d = look_at.sub(cam_pos);
    if !d.is_finite() || d.norm_sq() <= 1e-10 {
        return (Vec3::new(1.0, 0.0, 0.0), 0.0, 0.0, 0.0);
    }
    let fwd = d.normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let horiz = d.x.hypot(d.y);
    let pitch_deg = (-d.z.atan2(horiz)).to_degrees().clamp(-89.0, 89.0);
    let yaw_deg = d.y.atan2(d.x).to_degrees();
    (fwd, pitch_deg, yaw_deg, 0.0)
}

#[repr(C)]
pub struct CueT {
    pub weights: CueTWeights,
    pub linear_bt: LinearBtResidual,
    pub mode_bank: DirectorialModeBank,
    pub au_head: AuHierarchyHead,
    pub residual_mode: ResidualMode,
    pub arena: EntityArena,
    pub qp: MiniQp,
    pub ring: RingBuffer,
    pub hero_vel_ring: [Vec3; RING_CAP],
    pub hero_vel_head: usize,
    pub hero_vel_len: usize,
    pub cam_pos: Vec3,
    pub cam_vel: Vec3,
    pub cam_acc: Vec3,
    pub look_at: Vec3,
    pub last_aim_override: Vec3,
    pub aim_blend: f32,
    pub active_fov_deg: f32,
    pub last_candidate_idx: usize,
    pub candidate_hold_ticks: u32,
    pub prev_hero_pos: Vec3,
    pub prev_hero_vel: Vec3,
    pub prev_ar1: [f32; 3],
    pub prev_ar2: [f32; 3],
    pub override_offset: Vec3,
    pub latch_sign: f32,
    pub infeasible_escape: bool,
    pub last_fallback_tier: FallbackTier,
    pub tick: u64,
}

impl Default for CueT {
    fn default() -> Self {
        Self::new()
    }
}

impl CueT {
    pub const fn new() -> Self {
        Self {
            weights: CueTWeights {
                w_threat: 1.6,
                w_prox: 1.2,
                w_vel: 0.45,
                w_vis: 1.0,
                w_priority: 0.85,
                ar1: [1.15, 1.15, 1.05],
                ar2: [-0.32, -0.32, -0.25],
                ar_rho_max: AR2_SLEW_R_MAX,
                ar_slew_eps: AR2_SLEW_EPS_MAX,
                follow_dist: 110.0,
                follow_height: 36.0,
                lead_time: 0.14,
                target_bias: 0.35,
                override_decay: 6.0,
            override_max_offset: 90.0,
            candidate_switch_penalty: 0.04,
                w_delta_l: 0.55,
                w_delta_c: 0.35,
                w_delta_e: 0.90,
                w_subj_de: 0.54,
                w_vfx_de: 0.48,
                w_harmonic: 1.15,
                w_wash_pen: 0.45,
                w_geo_cost: 0.65,
                subj_de_floor: 0.18,
                subj_floor_penalty: 3.5,
                wash_warn_thresh: 0.50,
                geo_cost_limit: 0.25,
                residual_gain: 0.22,
                buf_s: 0.50,
                beta: 4.0,
                lam_a: 0.008,
                lam_j: 0.00018,
                w_pin_v: 0.08,
                w_pin_a: 0.0,
                max_slew_speed: 600.0,
            },
            linear_bt: LinearBtResidual::broadcast_distilled_v10(),
            mode_bank: DirectorialModeBank::collaborative_v4(),
            au_head: AuHierarchyHead::distilled_v6(),
            residual_mode: ResidualMode::AuHierarchy408B,
            arena: EntityArena::new(),
            qp: MiniQp::new(0.50),
            ring: RingBuffer::new(),
            hero_vel_ring: [Vec3::zero(); RING_CAP],
            hero_vel_head: 0,
            hero_vel_len: 0,
            cam_pos: Vec3::new(-110.0, 0.0, 100.0),
            cam_vel: Vec3::zero(),
            cam_acc: Vec3::zero(),
            look_at: Vec3::new(0.0, 0.0, 64.0),
            last_aim_override: Vec3::new(0.0, 0.0, 64.0),
            aim_blend: 0.0,
            active_fov_deg: 73.74,
            last_candidate_idx: 0,
            candidate_hold_ticks: 0,
            prev_hero_pos: Vec3::zero(),
            prev_hero_vel: Vec3::zero(),
            prev_ar1: [1.15, 1.15, 1.05],
            prev_ar2: [-0.32, -0.32, -0.25],
            override_offset: Vec3::zero(),
            latch_sign: 1.0,
            infeasible_escape: false,
            last_fallback_tier: FallbackTier::None,
            tick: 0,
        }
    }

    /// Reset dynamic state for a clean demo seek, round restart, or map change (preserves weights/models).
    pub fn reset(&mut self) {
        self.ring = RingBuffer::new();
        self.hero_vel_ring = [Vec3::zero(); RING_CAP];
        self.hero_vel_head = 0;
        self.hero_vel_len = 0;
        self.cam_pos = Vec3::new(-110.0, 0.0, 100.0);
        self.cam_vel = Vec3::zero();
        self.cam_acc = Vec3::zero();
        self.look_at = Vec3::new(0.0, 0.0, 64.0);
        self.last_aim_override = self.look_at;
        self.aim_blend = 0.0;
        self.active_fov_deg = DirectorialMode::Universal.default_fov_deg();
        self.last_candidate_idx = 0;
        self.candidate_hold_ticks = 0;
        self.prev_hero_pos = Vec3::zero();
        self.prev_hero_vel = Vec3::zero();
        self.prev_ar1 = self.weights.ar1;
        self.prev_ar2 = self.weights.ar2;
        self.override_offset = Vec3::zero();
        self.latch_sign = 1.0;
        self.infeasible_escape = false;
        self.last_fallback_tier = FallbackTier::None;
        self.tick = 0;
    }

    /// Hard-cut the camera cleanly to `(pos, look_at)` with zero velocity/acceleration or AR(2) carry-over.
    pub fn snap_to_pose(&mut self, pos: Vec3, look_at: Vec3) {
        if pos.is_finite() {
            self.cam_pos = pos;
        }
        if look_at.is_finite() {
            self.look_at = look_at;
            self.last_aim_override = look_at;
        }
        self.cam_vel = Vec3::zero();
        self.cam_acc = Vec3::zero();
        self.override_offset = Vec3::zero();
        self.aim_blend = 0.0;
        self.ring = RingBuffer::new();
        self.prev_hero_pos = if look_at.is_finite() { look_at } else { Vec3::zero() };
        self.hero_vel_ring = [Vec3::zero(); RING_CAP];
        self.hero_vel_head = 0;
        self.hero_vel_len = 0;
        self.prev_hero_vel = Vec3::zero();
        self.prev_ar1 = self.weights.ar1;
        self.prev_ar2 = self.weights.ar2;
        self.last_candidate_idx = 0;
        self.candidate_hold_ticks = 0;
        self.latch_sign = 1.0;
        self.infeasible_escape = false;
        self.last_fallback_tier = FallbackTier::None;
        self.tick = 0;
    }

    /// Current Source 2 camera pose `(cam_pos, pitch_deg, yaw_deg, fov_deg)`.
    #[inline]
    pub fn camera_pose_source2(&self) -> (Vec3, f32, f32, f32) {
        let (_, pitch_deg, yaw_deg, _) = pose_angles_source2(self.cam_pos, self.look_at);
        (self.cam_pos, pitch_deg, yaw_deg, self.active_fov_deg)
    }

    #[inline]
    pub fn to_source2_pose(&self) -> CameraPoseSource2 {
        let (_, pitch_deg, yaw_deg, roll_deg) = pose_angles_source2(self.cam_pos, self.look_at);
        CameraPoseSource2 { pos: self.cam_pos, pitch_deg, yaw_deg, roll_deg, fov_deg: self.active_fov_deg }
    }

    #[inline]
    fn push_hero_vel(&mut self, v: Vec3) {
        self.hero_vel_ring[self.hero_vel_head] = v;
        self.hero_vel_head = (self.hero_vel_head + 1) % RING_CAP;
        if self.hero_vel_len < RING_CAP {
            self.hero_vel_len += 1;
        }
    }

    #[inline]
    fn mean_hero_vel(&self) -> Vec3 {
        if self.hero_vel_len == 0 {
            return Vec3::zero();
        }
        let mut s = Vec3::zero();
        for i in 0..self.hero_vel_len {
            s = s.add(self.hero_vel_ring[i]);
        }
        s.scale(1.0 / (self.hero_vel_len as f32))
    }

    #[inline]
    fn corridor_clearance_ok(p: Vec3, corridor: Corridor, margin: f32) -> bool {
        p.x >= corridor.min.x + margin
            && p.x <= corridor.max.x - margin
            && p.y >= corridor.min.y + margin
            && p.y <= corridor.max.y - margin
            && p.z >= corridor.min.z + margin
            && p.z <= corridor.max.z - margin
    }

    #[inline]
    fn clamp_to_corridor_interior(p: Vec3, corridor: Corridor, margin: f32) -> (Vec3, bool) {
        if !p.is_finite() {
            return (Vec3::zero(), false);
        }
        let lo_x = corridor.min.x + margin;
        let hi_x = corridor.max.x - margin;
        let lo_y = corridor.min.y + margin;
        let hi_y = corridor.max.y - margin;
        let lo_z = corridor.min.z + margin;
        let hi_z = corridor.max.z - margin;
        if lo_x > hi_x || lo_y > hi_y || lo_z > hi_z {
            return (p, false);
        }
        (
            Vec3::new(
                p.x.clamp(lo_x, hi_x),
                p.y.clamp(lo_y, hi_y),
                p.z.clamp(lo_z, hi_z),
            ),
            true,
        )
    }

    #[inline]
    fn point_ok_with<F: FnMut(Vec3, Vec3) -> f32>(
        p: Vec3,
        corridor: Corridor,
        clearance: &mut F,
    ) -> bool {
        if !p.is_finite() || !Self::corridor_clearance_ok(p, corridor, ROOM) {
            return false;
        }
        let d = clearance(p, p);
        !d.is_nan() && d >= ROOM
    }

    #[inline]
    fn hero_sightline_with<F: FnMut(Vec3, Vec3) -> f32>(
        cam: Vec3,
        hero_eye: Vec3,
        hero_torso: Vec3,
        clearance: &mut F,
    ) -> f32 {
        let d_eye = clearance(cam, hero_eye);
        let d_torso = clearance(cam, hero_torso);
        if d_eye.is_nan() || d_torso.is_nan() {
            return f32::NEG_INFINITY;
        }
        d_eye.min(d_torso)
    }

    /// Full unified Cue-T v1.1 step using the built-in analytical `Obstacle` array.
    pub fn step(&mut self, input: &StepInput) -> StepOutput {
        let obs = &input.obstacles;
        let count = input.obstacle_count;
        self.step_with_clearance(input, |a, b| {
            let d = a.sub(b);
            if d.norm_sq() <= 1e-8 {
                let n = count.min(MAX_OBSTACLES);
                let mut min_sdf = f32::INFINITY;
                for i in 0..n {
                    let ob = &obs[i];
                    if !ob.active {
                        continue;
                    }
                    let sd = point_sdf(a, ob);
                    if sd.is_nan() {
                        return f32::NEG_INFINITY;
                    }
                    if sd < min_sdf {
                        min_sdf = sd;
                    }
                }
                min_sdf
            } else {
                segment_sdf_clearance(a, b, obs, count)
            }
        })
    }

    /// Full unified Cue-T v1.1 step with a pluggable zero-allocation clearance callback
    /// (e.g., backed by `crates/sight` BVH triangle meshes).
    ///
    /// **Callback contract (`clearance(a, b)`):**
    /// - When `a == b`: returns signed wall clearance at camera point `a` (`>= ROOM` means valid).
    /// - When `a != b`: returns signed sightline clearance along segment `[a, b]` (`>= 0.0` clear, `< 0.0` occluded).
    pub fn step_with_clearance<F: FnMut(Vec3, Vec3) -> f32>(
        &mut self,
        input: &StepInput,
        mut clearance: F,
    ) -> StepOutput {
        // 0. Strict NaN/Inf input sanitization (a single bad tick must NEVER poison internal state!)
        let dt = if input.dt.is_finite() {
            input.dt.clamp(1e-4, 0.1)
        } else {
            1.0 / 64.0
        };
        let hero_pos = if input.hero_pos.is_finite() {
            input.hero_pos
        } else if self.prev_hero_pos.is_finite() {
            self.prev_hero_pos
        } else {
            Vec3::zero()
        };
        let hero_eye_h = if input.hero_eye_height.is_finite() {
            input.hero_eye_height.clamp(0.0, 200.0)
        } else {
            64.0
        };
        let hero_vel = if input.hero_vel.is_finite() {
            input.hero_vel
        } else if self.prev_hero_vel.is_finite() {
            self.prev_hero_vel
        } else {
            Vec3::zero()
        };
        let fwd = if input.hero_forward.is_finite() {
            input.hero_forward.normalize_or(Vec3::new(1.0, 0.0, 0.0))
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        let frame = input.frame.sane();
        // the way the camera looks at the hero from the side it was asked to keep to: along with them, from behind
        let ahead = if input.watch_from_deg.is_finite() && input.watch_from_deg != 180.0 {
            let (s, c) = (input.watch_from_deg - 180.0).to_radians().sin_cos();
            Vec3::new(fwd.x * c - fwd.y * s, fwd.x * s + fwd.y * c, 0.0).normalize_or(fwd)
        } else {
            fwd
        };
        let bg_srgb = [
            if input.bg_srgb[0].is_finite() { input.bg_srgb[0].clamp(0.0, 1.0) } else { 0.35 },
            if input.bg_srgb[1].is_finite() { input.bg_srgb[1].clamp(0.0, 1.0) } else { 0.35 },
            if input.bg_srgb[2].is_finite() { input.bg_srgb[2].clamp(0.0, 1.0) } else { 0.35 },
        ];
        if !self.latch_sign.is_finite() || self.latch_sign == 0.0 {
            self.latch_sign = 1.0;
        }
        if !self.override_offset.is_finite() {
            self.override_offset = Vec3::zero();
        }
        if !self.cam_pos.is_finite() {
            self.cam_pos = Vec3::new(hero_pos.x - 110.0, hero_pos.y, hero_pos.z + hero_eye_h + 36.0);
        }

        let hero_eye = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + hero_eye_h);
        let hero_torso = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + HERO_TORSO_HEIGHT);

        // Cut vs. Glide signaling (teleport / forced cut)
        let cut_thresh = if input.cut_dist_threshold.is_finite() && input.cut_dist_threshold > 1.0 {
            input.cut_dist_threshold
        } else {
            DEFAULT_CUT_DIST_THRESHOLD
        };
        let hero_jump = if self.tick > 0 {
            hero_pos.sub(self.prev_hero_pos).norm()
        } else {
            0.0
        };
        let mut cut_reason = if input.force_cut {
            CutReason::Forced
        } else if hero_jump > cut_thresh {
            CutReason::Teleport
        } else {
            CutReason::None
        };
        let moved = if self.tick > 0 { hero_pos.sub(self.prev_hero_pos) } else { Vec3::zero() };
        self.prev_hero_pos = hero_pos;

        // Stage 1: Salience Scoring (16 entities in fixed EntityArena)
        let n = self.arena.count.min(MAX_ENTITIES);
        let mut active_entities = 0usize;
        for i in 0..n {
            let e = &mut self.arena.entities[i];
            if !e.active || !e.pos.is_finite() {
                e.salience = 0.0;
                continue;
            }
            active_entities += 1;
            let rel = e.pos.sub(hero_pos);
            let dist = rel.norm().max(1.0);
            let prox = 100.0 / (dist + 25.0);
            let e_vel = if e.vel.is_finite() { e.vel } else { Vec3::zero() };
            let approach = (-rel.dot(e_vel) / dist).max(0.0) * 0.01;
            let vis = if e.visibility.is_finite() { e.visibility.clamp(0.0, 1.0) } else { 0.0 };
            e.salience = (self.weights.w_threat * e.threat
                + self.weights.w_prox * prox
                + self.weights.w_vel * approach
                + self.weights.w_priority * e.priority)
                * (self.weights.w_vis * vis);
            if !e.salience.is_finite() {
                e.salience = 0.0;
            }
        }

        // Stage 2: Mean-Centered Unit-DC-Gain AR(2) Predictor (uses hero_vel_ring, preserves weights.ar1/ar2)
        self.push_hero_vel(hero_vel);
        let v_mean = self.mean_hero_vel();
        let mut pred_vel = Vec3::zero();
        let mut max_rho = 0.0f32;
        for axis in 0..3 {
            let (s_a1, s_a2) = apply_ar2_slew_bound(
                self.prev_ar1[axis],
                self.prev_ar2[axis],
                self.weights.ar1[axis],
                self.weights.ar2[axis],
                self.weights.ar_slew_eps,
            );
            let (a1, a2) = if self.weights.ar_rho_max <= AR2_CONE45_R_ARBITRARY + 1e-4 {
                project_ar2_cone45(s_a1, s_a2, self.weights.ar_rho_max)
            } else {
                project_ar2_cqlf_stable(s_a1, s_a2, self.weights.ar_rho_max)
            };
            self.prev_ar1[axis] = a1;
            self.prev_ar2[axis] = a2;
            let rho = ar2_spectral_radius(a1, a2);
            if rho > max_rho {
                max_rho = rho;
            }
            let vm = v_mean.axis(axis);
            let d_curr = hero_vel.axis(axis) - vm;
            let d_prev = self.prev_hero_vel.axis(axis) - vm;
            pred_vel.set_axis(axis, vm + a1 * d_curr + a2 * d_prev);
        }
        self.prev_hero_vel = hero_vel;

        // Stage 3: Luma-T Top-8 OKLab Color Re-Ranker + PiP Runner-Up / Split-Fight Detection
        let primary_idx = luma_t_rerank_top8(&mut self.arena, bg_srgb, &self.weights);
        let has_primary = self.arena.top_count > 0 && self.arena.entities[primary_idx].active;
        let primary_pos = if has_primary {
            self.arena.entities[primary_idx].pos
        } else {
            hero_eye.add(fwd.scale(120.0))
        };
        let (secondary_target_idx, secondary_score_ratio, split_fight_alert) =
            if self.arena.top_count >= 2 {
                let sec_idx = self.arena.top_indices[1];
                let s0 = self.arena.entities[primary_idx].salience.max(1e-4);
                let s1 = self.arena.entities[sec_idx].salience.max(0.0);
                let ratio = (s1 / s0).clamp(0.0, 1.0);
                let sep = self.arena.entities[sec_idx].pos.sub(primary_pos).norm();
                (Some(sec_idx), ratio, ratio >= SPLIT_FIGHT_MIN_RATIO && sep >= SPLIT_FIGHT_MIN_SEP_U)
            } else {
                (None, 0.0, false)
            };

        // Stage 4: Parametron 180° Antipode Phase Latch. The side is part of the angle, so it is held as long as the angle
        // is: only an obstacle (below) moves it sooner.
        let latch_free = self.tick == 0 || cut_reason != CutReason::None || (self.candidate_hold_ticks as f32) * dt >= CANDIDATE_MIN_HOLD_S;
        let before = self.latch_sign;
        let to_target = primary_pos.sub(hero_eye).normalize_or(fwd);
        let cos_antipode = ahead.dot(to_target);
        if cos_antipode < -0.92 {
            let side_cross = ahead.x * to_target.y - ahead.y * to_target.x;
            if side_cross.abs() > 0.05 {
                self.latch_sign = if side_cross >= 0.0 { 1.0 } else { -1.0 };
            }
        } else if cos_antipode > -0.65 {
            let side_cross = ahead.x * to_target.y - ahead.y * to_target.x;
            if side_cross.abs() > 0.25 {
                self.latch_sign = if side_cross >= 0.0 { 1.0 } else { -1.0 };
            }
        }

        if !latch_free {
            self.latch_sign = before;
        }

        // Stage 5: Collaborative Aim Resolution (Auto + SoftBias / HardLock + Smooth Exponential Handback)
        let right = Vec3::new(-ahead.y, ahead.x, 0.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
        // lead by the way they have been going, not by this instant: a hero strafing to and fro is going nowhere
        let lead_pos = hero_eye.add(v_mean.scale(self.weights.lead_time));
        // how much the runner-up is part of this fight: 1 near the hero, 0 across the map
        let apart = primary_pos.sub(hero_pos).norm();
        let in_fight = ((FIGHT_FAR_U - apart) / (FIGHT_FAR_U - FIGHT_NEAR_U)).clamp(0.0, 1.0);
        let pull = primary_pos.sub(lead_pos).scale(self.weights.target_bias * in_fight).clamp_mag(FIGHT_PULL_MAX_U);
        let auto_focus = lead_pos.add(pull);

        let target_aim_blend = match (input.aim_mode, input.aim_override) {
            (AimMode::HardLock, Some(ov)) if ov.is_finite() => {
                self.last_aim_override = ov;
                1.0
            }
            (AimMode::SoftBias(b), Some(ov)) if ov.is_finite() => {
                self.last_aim_override = ov;
                if b.is_finite() { b.clamp(0.0, 1.0) } else { 0.0 }
            }
            _ => 0.0,
        };
        let tau = if input.aim_handback_tau.is_finite() && input.aim_handback_tau > 1e-3 {
            input.aim_handback_tau
        } else {
            0.30
        };
        if target_aim_blend > self.aim_blend {
            // Responsive engage when human takes aim control
            let engage = 1.0 - (-dt / (tau * 0.25).max(0.02)).exp();
            self.aim_blend += (target_aim_blend - self.aim_blend) * engage;
        } else {
            // Smooth exponential handback on release
            let decay = (-dt / tau).exp();
            self.aim_blend = target_aim_blend + (self.aim_blend - target_aim_blend) * decay;
        }
        self.aim_blend = self.aim_blend.clamp(0.0, 1.0);
        let focus = auto_focus.lerp(self.last_aim_override, self.aim_blend);
        if self.tick == 0 || !self.look_at.is_finite() || cut_reason != CutReason::None {
            self.look_at = focus;
        } else {
            let aim_alpha = 1.0 - (-12.0 * dt).exp();
            self.look_at = self.look_at.lerp(focus, aim_alpha);
        }

        // Smooth FOV blending across editorial modes (or explicit override)
        let target_fov = match input.fov_override_deg {
            Some(f) if f.is_finite() => f.clamp(35.0, 120.0),
            _ => input.mode.default_fov_deg(),
        };
        if self.tick == 0 || !self.active_fov_deg.is_finite() || cut_reason != CutReason::None {
            self.active_fov_deg = target_fov;
        } else {
            let fov_alpha = 1.0 - (-6.0 * dt).exp();
            self.active_fov_deg += (target_fov - self.active_fov_deg) * fov_alpha;
        }

        // how far off all of what is shown fits the picture, whatever height it is seen from
        let half_view = 0.5 * target_fov.min(BASE_FOV_DEG).to_radians() * BODY_FRAME;
        let stand_off = if frame.whole { frame.reach + 0.5 * (frame.high - frame.low) / half_view.tan() } else { 0.0 };

        // Stage 6: Connected Taste & Editorial Mode Candidate Selection (`select_best_angle_luma_t`)
        let back_dir = ahead.scale(-1.0);
        let d0 = self.weights.follow_dist.max(45.0);
        let h0 = self.weights.follow_height;
        let sgn = self.latch_sign;

        // 6 diverse, clean framing candidates round the hero (stack-allocated, zero heap). They stand round the hero and
        // not round the look-at point: an aim drawn to an opponent, or locked by a person, turns the camera without moving it.
        let mut cand_positions: [Vec3; 6] = [
            // 0: Nominal follow (latch side 3/4)
            lead_pos.add(back_dir.scale(d0)).add(right.scale(sgn * 18.0)).add(Vec3::new(0.0, 0.0, h0)),
            // 1: Opposite-shoulder 3/4 (rescues flank/obstacle occlusion)
            lead_pos.add(back_dir.scale(d0)).add(right.scale(-sgn * 32.0)).add(Vec3::new(0.0, 0.0, h0 + 6.0)),
            // 2: Intimate skill / close 3/4 (high action_fill)
            lead_pos.add(back_dir.scale(d0 * 0.72)).add(right.scale(sgn * 46.0)).add(Vec3::new(0.0, 0.0, h0 * 0.35)),
            // 3: Elevated tactical macro Fly Cam (high pitch down, wide heroes_in_frame & subj_sep)
            lead_pos.add(back_dir.scale(d0 * 1.45)).add(right.scale(sgn * 28.0)).add(Vec3::new(0.0, 0.0, h0 + 92.0)),
            // 4: Dramatic low-angle foreground-parallax hero shot (positive pitch, rim/depth)
            lead_pos.add(back_dir.scale(d0 * 0.88)).add(right.scale(sgn * 54.0)).add(Vec3::new(0.0, 0.0, -14.0)),
            // 5: Calm neutral-horizon continuity broadcast read (clean headroom, clear beam read)
            lead_pos.add(back_dir.scale(d0 * 1.18)).add(right.scale(sgn * 22.0)).add(Vec3::new(0.0, 0.0, h0 + 34.0)),
        ];

        for c in &mut cand_positions {
            let out = Vec3::new(c.x - lead_pos.x, c.y - lead_pos.y, 0.0);
            let far = out.norm();
            if far > 1.0 && far < stand_off {
                *c = c.add(out.scale(stand_off / far - 1.0));
            }
        }

        let opp_opt = if has_primary && in_fight > 0.0 { Some(primary_pos) } else { None };
        let heroes_vis_ratio = ((1 + active_entities) as f32 / 6.0).clamp(0.2, 1.0);
        let mut angle_cands = [AngleCandidate::default(); 6];
        for i in 0..6 {
            let cp = cand_positions[i];
            let wc = clearance(cp, cp);
            let sl_hero = Self::hero_sightline_with(cp, hero_eye, hero_torso, &mut clearance);
            let sl_opp = if let Some(op) = opp_opt {
                let om = Vec3::new(op.x, op.y, op.z + HERO_TORSO_HEIGHT);
                clearance(cp, om)
            } else {
                f32::INFINITY
            };
            let sl_dual = sl_hero.min(sl_opp);
            // Smooth geometric cost penalizing abrupt candidate switching (hysteresis!)
            let switch_pen = if i == self.last_candidate_idx { 0.0 } else { self.weights.candidate_switch_penalty.max(0.0) };
            let phi = extract_view_features(
                cp,
                focus,
                hero_pos,
                hero_eye_h,
                fwd,
                hero_vel,
                opp_opt,
                wc,
                sl_hero,
                sl_opp,
                bg_srgb,
                if i == 3 { (heroes_vis_ratio + 0.35).min(1.0) } else if i == 2 { (heroes_vis_ratio * 0.55).max(0.2) } else { heroes_vis_ratio },
            );
            angle_cands[i] = AngleCandidate {
                bg_srgb,
                geo_cost: switch_pen,
                wall_clear_u: if wc.is_finite() { wc } else { 80.0 },
                visibility: if sl_hero >= 0.0 { 1.0 } else { 0.1 },
                sightline_clear_u: if sl_dual.is_finite() { sl_dual } else { 40.0 },
                features: phi,
            };
        }

        let hero_srgb = [
            if input.hero_srgb[0].is_finite() { input.hero_srgb[0].clamp(0.0, 1.0) } else { 0.76 },
            if input.hero_srgb[1].is_finite() { input.hero_srgb[1].clamp(0.0, 1.0) } else { 0.24 },
            if input.hero_srgb[2].is_finite() { input.hero_srgb[2].clamp(0.0, 1.0) } else { 0.18 },
        ];
        let vfx_srgb = [
            if input.vfx_srgb[0].is_finite() { input.vfx_srgb[0].clamp(0.0, 1.0) } else { 0.95 },
            if input.vfx_srgb[1].is_finite() { input.vfx_srgb[1].clamp(0.0, 1.0) } else { 0.96 },
            if input.vfx_srgb[2].is_finite() { input.vfx_srgb[2].clamp(0.0, 1.0) } else { 0.98 },
        ];
        let (chosen_idx, chosen_taste_score) = if matches!(self.residual_mode, ResidualMode::AuHierarchy408B) {
            // Unified AuHierarchy + Dual-CVD OKLab Color/Washout Guard + Clarity-Gated IIA-Immune ctx_phi
            // Seeing the hero is the gate. Seeing the opponent too is asked for only where some angle can do both, so
            // an opponent behind a wall never makes a hidden hero look as good as a visible one.
            let open = |c: &AngleCandidate| c.visibility > 0.5 && c.wall_clear_u >= ROOM;
            let both = angle_cands.iter().any(|c| open(c) && c.sightline_clear_u >= 0.0);
            let feasible = |c: &AngleCandidate| open(c) && (!both || c.sightline_clear_u >= 0.0);
            let mut ctx_phi = [0.0_f32; BT_FEAT_DIM];
            let mut w_sum = 0.0_f32;
            for c in &angle_cands {
                if feasible(c) {
                    let g = self.au_head.clarity_gate(&c.features).max(1e-3);
                    for j in 0..BT_FEAT_DIM {
                        ctx_phi[j] += g * c.features[j];
                    }
                    w_sum += g;
                }
            }
            if w_sum > 1e-6 {
                let inv_w = 1.0_f32 / w_sum;
                for v in &mut ctx_phi {
                    *v *= inv_w;
                }
            } else {
                for c in &angle_cands {
                    for j in 0..BT_FEAT_DIM {
                        ctx_phi[j] += c.features[j] * (1.0_f32 / 6.0_f32);
                    }
                }
            }

            let h_ok = srgb_to_oklab(hero_srgb);
            let h_deut = srgb_to_oklab_deuteranopia(hero_srgb);
            let h_prot = srgb_to_oklab_protanopia(hero_srgb);
            let v_ok = srgb_to_oklab(vfx_srgb);

            let first_feasible = angle_cands.iter().position(&feasible);
            let any_feasible = first_feasible.is_some();
            let mut best_i = first_feasible.unwrap_or_else(|| self.last_candidate_idx.min(5));
            let mut best_s = f32::NEG_INFINITY;
            for (i, c) in angle_cands.iter().enumerate() {
                if any_feasible && !feasible(c) {
                    continue;
                }
                let b_ok = srgb_to_oklab(c.bg_srgb);
                let b_deut = srgb_to_oklab_deuteranopia(c.bg_srgb);
                let b_prot = srgb_to_oklab_protanopia(c.bg_srgb);
                let subj_de = oklab_de(h_ok, b_ok)
                    .min(oklab_de(h_deut, b_deut))
                    .min(oklab_de(h_prot, b_prot));
                let vfx_de = oklab_de(v_ok, b_ok);
                let harm = compute_harmonic_de(subj_de, vfx_de);
                let wash = compute_washout(subj_de, vfx_de);
                let floor_pen = if subj_de < self.weights.subj_de_floor {
                    self.weights.subj_floor_penalty * (self.weights.subj_de_floor - subj_de)
                } else {
                    0.0
                };
                let color_term = self.weights.w_harmonic * harm - self.weights.w_wash_pen * wash - floor_pen;
                let au_term = self.au_head.score(&c.features, &ctx_phi, input.mode);
                let geo_pen = c.geo_cost.clamp(0.0, 0.5);
                let infeas_tie = if any_feasible {
                    0.0
                } else {
                    0.01 * (c.wall_clear_u.min(ROOM) + c.sightline_clear_u.min(0.0))
                };
                let s_total = au_term + 0.35 * color_term - geo_pen + infeas_tie;
                if s_total.is_finite() && s_total > best_s {
                    best_s = s_total;
                    best_i = i;
                }
            }
            (best_i, if best_s.is_finite() { best_s } else { 0.0 })
        } else {
            let (eff_linear, eff_mode) = match self.residual_mode {
                ResidualMode::Disabled => (self.linear_bt, ResidualMode::Disabled),
                ResidualMode::Linear64B => (self.linear_bt, ResidualMode::Linear64B),
                ResidualMode::Mlp508B => (self.linear_bt, ResidualMode::Mlp508B),
                ResidualMode::ModeBank320B => (self.mode_bank.effective_linear(input.mode), ResidualMode::Linear64B),
                ResidualMode::AuHierarchy408B => unreachable!(),
            };
            let mlp_ref = if matches!(self.residual_mode, ResidualMode::Mlp508B) {
                Some(MlpBtResidual::broadcast_distilled_v10())
            } else {
                None
            };
            let taste_eval = select_best_angle_luma_t(
                &angle_cands,
                self.last_candidate_idx.min(5),
                hero_srgb,
                vfx_srgb,
                &self.weights,
                &eff_linear,
                mlp_ref.as_ref(),
                eff_mode,
                true,
                true,
                true,
            );
            (taste_eval.selected_idx.min(5), taste_eval.total_score)
        };
        // keep the angle it has until it has been held long enough, unless that one is hidden or walled, or the shot is cut
        let held = &angle_cands[self.last_candidate_idx.min(5)];
        let keep = self.tick > 0
            && cut_reason == CutReason::None
            && (self.candidate_hold_ticks as f32) * dt < CANDIDATE_MIN_HOLD_S
            && held.visibility > 0.5
            && held.wall_clear_u >= ROOM;
        let chosen_idx = if keep { self.last_candidate_idx.min(5) } else { chosen_idx };
        if chosen_idx == self.last_candidate_idx {
            self.candidate_hold_ticks = self.candidate_hold_ticks.saturating_add(1);
        } else {
            self.last_candidate_idx = chosen_idx;
            self.candidate_hold_ticks = 0;
        }
        let mut desired = cand_positions[chosen_idx];

        // Stage 7: Human Positional Override Blending (exponential decay)
        if input.override_active && input.human_override.is_finite() {
            self.override_offset = self
                .override_offset
                .add(input.human_override.scale(dt))
                .clamp_mag(self.weights.override_max_offset.max(1.0));
        } else {
            let decay = (-self.weights.override_decay * dt).exp();
            self.override_offset = self.override_offset.scale(decay);
        }
        desired = desired.add(self.override_offset);

        // Stage 8: Anticipatory Horizon-Aware QP Pillar Glide (handles thick r=40+ pillars cleanly!)
        self.qp.ensure_factored(&self.weights);
        let h_knot = self.qp.knot_dt as f32;
        let mut refs = [Vec3::zero(); KNOTS];
        for k in 0..KNOTS {
            let tk = (k as f32) * h_knot;
            refs[k] = desired.add(pred_vel.scale(tk * 0.25));
        }

        let offsets = [
            16.0f32, 32.0, 48.0, 64.0, 80.0, 96.0, 116.0, 140.0, 164.0, 188.0,
        ];
        let mut any_future_occ = false;
        for k in 0..KNOTS {
            let tk = (k as f32) * h_knot;
            let eye_k = hero_eye.add(pred_vel.scale(tk * 0.85));
            let torso_k = hero_torso.add(pred_vel.scale(tk * 0.85));
            let sl_k = Self::hero_sightline_with(refs[k], eye_k, torso_k, &mut clearance);
            let sl_mid = Self::hero_sightline_with(
                self.cam_pos.lerp(refs[k], ((k + 1) as f32) / (KNOTS as f32)),
                eye_k,
                torso_k,
                &mut clearance,
            );
            if sl_k.min(sl_mid) < ANTICIPATE_CLEAR_MIN {
                any_future_occ = true;
                break;
            }
        }

        if any_future_occ {
            let sides = [self.latch_sign, -self.latch_sign];
            let mut chosen_sgn = self.latch_sign;
            let mut max_bias_needed = 0.0f32;
            let mut found_horizon_side = false;

            for &sgn_try in &sides {
                if found_horizon_side {
                    break;
                }
                for &off in &offsets {
                    let mut all_ok = true;
                    for k in 0..KNOTS {
                        let tk = (k as f32) * h_knot;
                        let eye_k = hero_eye.add(pred_vel.scale(tk * 0.85));
                        let torso_k = hero_torso.add(pred_vel.scale(tk * 0.85));
                        let probe = refs[k].add(right.scale(sgn_try * off));
                        let (cl_p, ok) = Self::clamp_to_corridor_interior(probe, input.corridor, ROOM);
                        if !ok || !Self::point_ok_with(cl_p, input.corridor, &mut clearance) {
                            all_ok = false;
                            break;
                        }
                        if Self::hero_sightline_with(cl_p, eye_k, torso_k, &mut clearance) < SIGHTLINE_CLEAR_MIN {
                            all_ok = false;
                            break;
                        }
                    }
                    if all_ok {
                        chosen_sgn = sgn_try;
                        max_bias_needed = off;
                        found_horizon_side = true;
                        break;
                    }
                }
            }

            if found_horizon_side {
                self.latch_sign = chosen_sgn;
                for k in 0..KNOTS {
                    let probe = refs[k].add(right.scale(chosen_sgn * max_bias_needed));
                    let (cl_p, _) = Self::clamp_to_corridor_interior(probe, input.corridor, ROOM);
                    refs[k] = cl_p;
                }
                desired = refs[KNOTS - 1];
            } else {
                // Per-knot fallback bias respecting latch_sign
                for k in 0..KNOTS {
                    let tk = (k as f32) * h_knot;
                    let eye_k = hero_eye.add(pred_vel.scale(tk * 0.85));
                    let torso_k = hero_torso.add(pred_vel.scale(tk * 0.85));
                    if Self::hero_sightline_with(refs[k], eye_k, torso_k, &mut clearance) < ANTICIPATE_CLEAR_MIN {
                        'per_knot: for &off in &offsets {
                            for &sgn_try in &sides {
                                let probe = refs[k].add(right.scale(sgn_try * off));
                                let (cl_p, ok) = Self::clamp_to_corridor_interior(probe, input.corridor, ROOM);
                                if ok
                                    && Self::point_ok_with(cl_p, input.corridor, &mut clearance)
                                    && Self::hero_sightline_with(cl_p, eye_k, torso_k, &mut clearance) >= SIGHTLINE_CLEAR_MIN
                                {
                                    refs[k] = cl_p;
                                    self.latch_sign = sgn_try;
                                    break 'per_knot;
                                }
                            }
                        }
                    }
                }
                desired = refs[KNOTS - 1];
            }
        }

        // Stage 9: Velocity-Anchored C¹+Hermite Receding-Horizon Decay Mini-QP
        let (qp_pos, qp_vel, qp_acc) = self.qp.solve_and_eval_with_knots(
            self.cam_pos,
            self.cam_vel,
            self.cam_acc,
            &refs,
            dt as f64,
            &self.weights,
        );

        let mut cand_pos = if qp_pos.is_finite() { qp_pos } else { self.cam_pos };
        let mut cand_vel = if qp_vel.is_finite() { qp_vel } else { Vec3::zero() };
        let mut cand_acc = if qp_acc.is_finite() { qp_acc } else { Vec3::zero() };

        // the cap is on the camera's own movement: it goes with the hero however fast they are, plus this much
        let max_step = (self.weights.max_slew_speed * dt).max(1.0);
        let carried = self.cam_pos.add(if cut_reason == CutReason::None { moved } else { Vec3::zero() });
        let delta = cand_pos.sub(carried);
        if delta.norm() > max_step {
            cand_pos = carried.add(delta.clamp_mag(max_step));
        }
        // a hero who stops dead is not run into: the camera halts where they still fit the picture
        let out = Vec3::new(cand_pos.x - hero_pos.x, cand_pos.y - hero_pos.y, 0.0);
        let far = out.norm();
        if cut_reason == CutReason::None && far > 1.0 && far < stand_off {
            let away = out.scale(1.0 / far);
            cand_pos = cand_pos.add(away.scale((stand_off - far).min(max_step)));
            cand_vel = cand_vel.sub(away.scale(cand_vel.dot(away).min(0.0)));
            cand_acc = cand_acc.sub(away.scale(cand_acc.dot(away).min(0.0)));
        }

        // Stage 10: Layer 3 Hard Safety Barrier (Slew-Bounded First, Honest FallbackTier Always!)
        let mut tier = FallbackTier::None;
        let mut infeasible_escape = false;

        let (clamped_cand, corridor_feasible) =
            Self::clamp_to_corridor_interior(cand_pos, input.corridor, ROOM);
        let point_ok = corridor_feasible && Self::point_ok_with(clamped_cand, input.corridor, &mut clearance);
        let sightline_ok = Self::hero_sightline_with(clamped_cand, hero_eye, hero_torso, &mut clearance) >= 0.0;

        if point_ok && sightline_ok {
            cand_pos = clamped_cand;
        } else {
            let mut found = false;
            let sides = [self.latch_sign, -self.latch_sign];

            // Slew-bounded smooth lateral/vertical orbit step (strictly <= max_step from self.cam_pos!)
            if corridor_feasible {
                let step_fracs = [0.4f32, 0.7, 1.0];
                let dirs = [
                    right.scale(sides[0]),
                    right.scale(sides[1]),
                    Vec3::new(0.0, 0.0, 1.0),
                    right.scale(sides[0]).add(Vec3::new(0.0, 0.0, 0.6)).normalize_or(right),
                    right.scale(sides[1]).add(Vec3::new(0.0, 0.0, 0.6)).normalize_or(right),
                    hero_eye.sub(self.cam_pos).normalize_or(fwd),
                ];
                'slew_orbit: for &frac in &step_fracs {
                    let step_len = max_step * frac;
                    for &dir in &dirs {
                        let probe = self.cam_pos.add(dir.scale(step_len));
                        let (cl_p, ok) = Self::clamp_to_corridor_interior(probe, input.corridor, ROOM);
                        if ok
                            && Self::point_ok_with(cl_p, input.corridor, &mut clearance)
                            && Self::hero_sightline_with(cl_p, hero_eye, hero_torso, &mut clearance) >= 0.0
                        {
                            cand_pos = cl_p;
                            tier = FallbackTier::PullAlongRay;
                            found = true;
                            break 'slew_orbit;
                        }
                    }
                }
            }

            // Tier 1: Pull along hero_eye -> clamped_cand ray (preferring closest to self.cam_pos!)
            if !found && corridor_feasible {
                let steps = 16;
                for s in (1..=steps).rev() {
                    let t = (s as f32) / (steps as f32);
                    let probe = hero_eye.lerp(clamped_cand, t);
                    if Self::point_ok_with(probe, input.corridor, &mut clearance)
                        && Self::hero_sightline_with(probe, hero_eye, hero_torso, &mut clearance) >= 0.0
                    {
                        // Slew-cap the pull if intermediate point is also clear; otherwise report PullAlongRay honestly
                        let step_pull = self.cam_pos.add(probe.sub(self.cam_pos).clamp_mag(max_step * 2.0));
                        if Self::point_ok_with(step_pull, input.corridor, &mut clearance)
                            && Self::hero_sightline_with(step_pull, hero_eye, hero_torso, &mut clearance) >= 0.0
                        {
                            cand_pos = step_pull;
                        } else {
                            cand_pos = probe;
                        }
                        tier = FallbackTier::PullAlongRay;
                        found = true;
                        break;
                    }
                }
            }

            // Tier 2: Elevate vertically over obstacle (staying within ceiling - ROOM)
            if !found && corridor_feasible {
                let elev_offsets = [32.0f32, 64.0, 96.0, 128.0];
                for &ez in &elev_offsets {
                    let probe = Vec3::new(clamped_cand.x, clamped_cand.y, clamped_cand.z + ez);
                    let (cl_p, ok) = Self::clamp_to_corridor_interior(probe, input.corridor, ROOM);
                    if ok
                        && Self::point_ok_with(cl_p, input.corridor, &mut clearance)
                        && Self::hero_sightline_with(cl_p, hero_eye, hero_torso, &mut clearance) >= 0.0
                    {
                        cand_pos = cl_p;
                        tier = FallbackTier::ElevateOverObstacle;
                        found = true;
                        break;
                    }
                }
            }

            // Tier 3: Explicit RelaxSlewCap lateral escape along ±right up to 188 u
            if !found && corridor_feasible {
                let (esc_desired, esc_ok) = Self::clamp_to_corridor_interior(desired, input.corridor, ROOM);
                if esc_ok
                    && Self::point_ok_with(esc_desired, input.corridor, &mut clearance)
                    && Self::hero_sightline_with(esc_desired, hero_eye, hero_torso, &mut clearance) >= 0.0
                {
                    cand_pos = esc_desired;
                    tier = FallbackTier::RelaxSlewCap;
                    found = true;
                } else {
                    'relax_lat: for &off in &offsets {
                        for &sgn_try in &sides {
                            let probe = clamped_cand.add(right.scale(sgn_try * off));
                            let (cl_p, ok) = Self::clamp_to_corridor_interior(probe, input.corridor, ROOM);
                            if ok
                                && Self::point_ok_with(cl_p, input.corridor, &mut clearance)
                                && Self::hero_sightline_with(cl_p, hero_eye, hero_torso, &mut clearance) >= 0.0
                            {
                                cand_pos = cl_p;
                                self.latch_sign = sgn_try;
                                tier = FallbackTier::RelaxSlewCap;
                                found = true;
                                break 'relax_lat;
                            }
                        }
                    }
                }
            }

            // Tier 4: Deterministic safe snap to hero eye with infeasible_escape = true
            if !found {
                let (safe_eye, ok) = Self::clamp_to_corridor_interior(hero_eye, input.corridor, 0.5);
                cand_pos = if ok && safe_eye.is_finite() { safe_eye } else { hero_eye };
                cand_vel = hero_vel;
                cand_acc = Vec3::zero();
                tier = FallbackTier::HeroEyeSnap;
                infeasible_escape = true;
                if cut_reason == CutReason::None {
                    cut_reason = CutReason::Occlusion;
                }
            }
        }

        if !cand_pos.is_finite() {
            cand_pos = hero_eye;
            cand_vel = Vec3::zero();
            cand_acc = Vec3::zero();
            tier = FallbackTier::HeroEyeSnap;
            infeasible_escape = true;
        }

        // the look goes toward the opponent only as far as keeps the hero in the picture
        let middle = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + hero_eye_h * 0.65);
        let fallback = Vec3::new(1.0, 0.0, 0.0);
        let turned = self.look_at.sub(cand_pos).normalize_or(fallback).dot(middle.sub(cand_pos).normalize_or(fallback)).clamp(-1.0, 1.0).acos();
        let most = HERO_FRAME_RAD + self.aim_blend * core::f32::consts::PI;
        if turned > most {
            self.look_at = middle.lerp(self.look_at, most / turned);
        }
        // nor is it held so high or low that a part of them leaves it. An aim somebody has taken goes anywhere
        if frame.high > frame.low {
            let far = |p: Vec3| (p.x - cand_pos.x).hypot(p.y - cand_pos.y).max(1.0);
            // what sticks out toward the camera is lower or higher in the picture than the middle of them is
            let (near, back) = ((far(hero_pos) - frame.reach).max(8.0), far(hero_pos) + frame.reach);
            let up = |z: f32, d: f32| (hero_pos.z + z - cand_pos.z).atan2(d);
            let half = 0.5 * self.active_fov_deg.min(BASE_FOV_DEG).to_radians() * BODY_FRAME;
            let low = up(frame.low, near).min(up(frame.low, back));
            let high = up(frame.high, near).max(up(frame.high, back));
            let now = (self.look_at.z - cand_pos.z).atan2(far(self.look_at));
            // what is taller than the picture has its middle in the middle of it
            let kept = if high - half <= low + half { now.clamp(high - half, low + half) } else { 0.5 * (low + high) };
            let tilt = now + (kept - now) * (1.0 - self.aim_blend);
            self.look_at.z = cand_pos.z + far(self.look_at) * tilt.clamp(-1.5, 1.5).tan();
        }

        let final_sl = Self::hero_sightline_with(cand_pos, hero_eye, hero_torso, &mut clearance);
        let sightline_occluded = final_sl < 0.0;
        let (cam_forward, pitch_deg, yaw_deg, roll_deg) = pose_angles_source2(cand_pos, self.look_at);

        self.cam_pos = cand_pos;
        self.cam_vel = cand_vel;
        self.cam_acc = cand_acc;
        self.last_fallback_tier = tier;
        self.infeasible_escape = infeasible_escape;
        self.ring.push(StateSample {
            pos: cand_pos,
            vel: cand_vel,
            acc: cand_acc,
            dt,
        });
        self.tick = self.tick.wrapping_add(1);

        StepOutput {
            cam_pos: cand_pos,
            cam_vel: cand_vel,
            cam_acc: cand_acc,
            look_at: self.look_at,
            cam_forward,
            pitch_deg,
            yaw_deg,
            roll_deg,
            fov_deg: self.active_fov_deg,
            aim_blend: self.aim_blend,
            active_mode: input.mode,
            chosen_candidate_idx: chosen_idx,
            chosen_taste_score,
            primary_target_idx: primary_idx,
            secondary_target_idx,
            secondary_score_ratio,
            split_fight_alert,
            cut_recommended: cut_reason != CutReason::None,
            cut_reason,
            latch_sign: self.latch_sign,
            ar2_rho: max_rho,
            fallback_tier: tier,
            infeasible_escape,
            sightline_clear_u: final_sl,
            sightline_occluded,
        }
    }
}

/// Dual-target exact segment-SDF clearance: returns the minimum clearance across
/// (cam -> hero_eye), (cam -> hero_torso), and (cam -> secondary_target_mid).
/// Prevents foreground pillars from slicing the opponent (Unseen 6 / U1 pathology).
#[inline]
pub fn dual_target_sightline_clear(
    cam: Vec3,
    hero_pos: Vec3,
    secondary_pos: Vec3,
    obstacles: &[Obstacle; MAX_OBSTACLES],
    count: usize,
) -> f32 {
    let hero_eye = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + 64.0);
    let hero_torso = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + HERO_TORSO_HEIGHT);
    let hero_clear = segment_sdf_clearance_hero_body(cam, hero_eye, hero_torso, obstacles, count);
    let opp_mid = Vec3::new(secondary_pos.x, secondary_pos.y, secondary_pos.z + 38.0);
    let opp_clear = segment_sdf_clearance(cam, opp_mid, obstacles, count);
    if hero_clear < opp_clear { hero_clear } else { opp_clear }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_struct_byte_budgets() {
        assert_eq!(core::mem::size_of::<LinearBtResidual>(), 64);
        assert_eq!(core::mem::size_of::<MlpBtResidual>(), 508);
        assert_eq!(core::mem::size_of::<Obstacle>(), 48);
        assert_eq!(core::mem::size_of::<DirectorialModeBank>(), 320);
        assert_eq!(core::mem::size_of::<AuHierarchyHead>(), 408);
        assert_eq!(core::mem::size_of::<CueT>(), 5504);
    }

    #[test]
    fn vertical_cylinder_and_aabb_segment_sdf() {
        let cyl = Obstacle::vertical_cylinder((0.0, 0.0), 0.0, 100.0, 20.0);
        let hit = segment_to_obstacle_sdf(
            Vec3::new(-50.0, 0.0, 50.0),
            Vec3::new(50.0, 0.0, 50.0),
            &cyl,
        );
        assert!(hit < -15.0, "expected deep cylinder hit, got {hit}");

        let miss = segment_to_obstacle_sdf(
            Vec3::new(-50.0, 40.0, 50.0),
            Vec3::new(50.0, 40.0, 50.0),
            &cyl,
        );
        assert!((miss - 20.0).abs() < 0.5, "expected ~20 u clearance, got {miss}");

        let slab = Obstacle::aabb_slab(Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 80.0));
        assert!(segment_to_obstacle_sdf(Vec3::new(-40.0, 0.0, 40.0), Vec3::new(40.0, 0.0, 40.0), &slab) < 0.0);
        assert!(segment_to_obstacle_sdf(Vec3::new(-40.0, 25.0, 40.0), Vec3::new(40.0, 25.0, 40.0), &slab) > 10.0);
    }

    #[test]
    fn sheared_cqlf_and_bounded_slew() {
        // DC pole r = 0.7071 => a1 = 2r = 1.4142, a2 = -r^2 = -0.5000
        assert!(ar2_p_cone45_contractive(core::f32::consts::SQRT_2, -0.5000, 1.0));
        let (p1, p2) = project_ar2_cone45(1.90, -0.90, AR2_CONE45_R_ARBITRARY);
        assert!(ar2_p_cone45_contractive(p1, p2, 1.0));

        let (c1, c2) = apply_ar2_slew_bound(1.15, -0.32, 1.97, -0.97, AR2_SLEW_EPS_MAX);
        assert!((c1 - 1.20).abs() < 1e-4 && (c2 + 0.37).abs() < 1e-4);
    }

    #[test]
    fn broadcast_core_v09_prefers_clean_3_4_over_backshot() {
        let bt = LinearBtResidual::broadcast_core_v09();
        let good = [
            0.0, -0.1, 0.0, 1.0, 0.9, 0.8, 0.15, 0.45,
            0.8, 0.9, 0.8, 0.2, 0.75, 0.85, 0.85, 0.8,
        ];
        let bad = [
            0.0, -0.8, -0.6, 0.3, 0.05, 0.5, 0.85, 0.1,
            0.2, 0.3, 0.5, 0.1, 0.2, 0.2, 0.15, 0.2,
        ];
        assert!(bt.score(&good) > bt.score(&bad));
    }

    #[test]
    fn zero_weight_dual_cvd_rescues_red_green_clash() {
        let w = CueTWeights::default();
        let bt = LinearBtResidual::broadcast_core_v09();
        let red_enemy = [0.76_f32, 0.22, 0.16];
        let vfx = [0.96_f32, 0.97, 0.99];
        let olive_trap = [0.36_f32, 0.42, 0.12];
        let slate_safe = [0.38_f32, 0.50, 0.62];
        let cands = [
            AngleCandidate {
                bg_srgb: olive_trap,
                geo_cost: 0.0,
                wall_clear_u: 40.0,
                visibility: 1.0,
                sightline_clear_u: 30.0,
                features: [0.0; BT_FEAT_DIM],
            },
            AngleCandidate {
                bg_srgb: slate_safe,
                geo_cost: 0.06,
                wall_clear_u: 40.0,
                visibility: 1.0,
                sightline_clear_u: 30.0,
                features: [0.0; BT_FEAT_DIM],
            },
        ];
        let res = select_best_angle_luma_t(
            &cands,
            0,
            red_enemy,
            vfx,
            &w,
            &bt,
            None,
            ResidualMode::Linear64B,
            true,
            true,
            true,
        );
        assert_eq!(res.selected_idx, 1, "expected Dual-CVD rescue to slate_safe");
    }

    #[test]
    fn dual_target_sdf_vetoes_opponent_occluding_pillar() {
        let mut obstacles = [Obstacle::default(); MAX_OBSTACLES];
        obstacles[0] = Obstacle::vertical_cylinder((25.0, -80.0), 0.0, 190.0, 13.0);
        let hero = Vec3::new(0.0, 0.0, 0.0);
        let hero_eye = Vec3::new(0.0, 0.0, 64.0);
        let hero_torso = Vec3::new(0.0, 0.0, HERO_TORSO_HEIGHT);
        let opp = Vec3::new(118.0, 12.0, 0.0);
        // Camera (-84, -155, 66) sees hero cleanly but pillar slices opponent!
        let cam_opp_blocked = Vec3::new(-84.0, -155.0, 66.0);
        assert!(segment_sdf_clearance_hero_body(cam_opp_blocked, hero_eye, hero_torso, &obstacles, 1) > 10.0);
        assert!(dual_target_sightline_clear(cam_opp_blocked, hero, opp, &obstacles, 1) < 0.0);
        // Camera (120, -162, 68) sees BOTH hero and opponent cleanly
        let cam_both_clear = Vec3::new(120.0, -162.0, 68.0);
        assert!(dual_target_sightline_clear(cam_both_clear, hero, opp, &obstacles, 1) > 10.0);
    }

    #[test]
    fn distilled_v10_mlp_and_linear_prefer_clean_over_antler_short_side() {
        let lin = LinearBtResidual::broadcast_distilled_v10();
        let mlp = MlpBtResidual::broadcast_distilled_v10();
        // Clean 3/4 frame: high fill, headroom, face, beam_read, tangent_clean, lead_not_short
        let clean = [
            0.0, 0.90, 1.0, 1.0, 0.85, 1.0, 0.16, 0.45,
            0.75, 0.92, 0.80, 1.0, 0.74, 0.85, 0.85, 0.82,
        ];
        // Short-sided + antler tangent + chopped headroom
        let bad = [
            0.0, 0.30, 0.15, 0.45, 0.15, 1.0, 0.75, 0.15,
            0.20, 0.25, 0.45, 0.05, 0.25, 0.20, 0.10, 0.25,
        ];
        assert!(lin.score(&clean) > lin.score(&bad));
        assert!(mlp.score(&clean) > mlp.score(&bad));
    }

    #[test]
    fn redteam_nan_and_inf_never_panic_or_bypass_safety() {
        let (a1, a2) = project_ar2_cqlf_stable(f32::NAN, f32::NAN, f32::NAN);
        assert!(a1.is_finite() && a2.is_finite());
        let (s1, s2) = apply_ar2_slew_bound(f32::NAN, f32::INFINITY, f32::NAN, 0.0, f32::NAN);
        assert!(s1.is_finite() && s2.is_finite());

        let mut obs = [Obstacle::default(); MAX_OBSTACLES];
        obs[0] = Obstacle::sphere(Vec3::new(0.0, 0.0, 0.0), f32::NAN);
        assert!(segment_sdf_clearance(Vec3::new(-50.0, 0.0, 0.0), Vec3::new(50.0, 0.0, 0.0), &obs, 1) < 0.0);

        let w = CueTWeights::default();
        let bt = LinearBtResidual::broadcast_distilled_v10();
        let cands = [
            AngleCandidate {
                bg_srgb: [0.35, 0.48, 0.60],
                geo_cost: 0.0,
                wall_clear_u: 40.0,
                visibility: 1.0,
                sightline_clear_u: f32::NAN,
                features: [0.0; BT_FEAT_DIM],
            },
            AngleCandidate {
                bg_srgb: [0.35, 0.48, 0.60],
                geo_cost: 0.05,
                wall_clear_u: 40.0,
                visibility: 1.0,
                sightline_clear_u: 30.0,
                features: [0.0; BT_FEAT_DIM],
            },
        ];
        let res = select_best_angle_luma_t(&cands, 999, [0.1, 0.1, 0.1], [0.95, 0.95, 0.95], &w, &bt, None, ResidualMode::Linear64B, true, true, true);
        assert_eq!(res.selected_idx, 1);

        let mut qp = MiniQp::new(0.5);
        let mut bad_w = CueTWeights::default();
        bad_w.buf_s = f32::NAN;
        bad_w.lam_a = f32::INFINITY;
        qp.factor(&bad_w);
        let (p, v, a) = qp.solve_and_eval_with_knots(Vec3::zero(), Vec3::zero(), Vec3::zero(), &[Vec3::new(10.0, 0.0, 0.0); KNOTS], f64::NAN, &bad_w);
        assert!(p.is_finite() && v.is_finite() && a.is_finite());
    }

    #[test]
    fn nan_tick_never_poisons_state() {
        let mut cuet = CueT::new();
        let mut bad = StepInput::default();
        bad.dt = f32::NAN;
        bad.hero_pos = Vec3::new(f32::NAN, f32::INFINITY, 0.0);
        bad.hero_vel = Vec3::new(f32::NAN, 0.0, 0.0);
        bad.human_override = Vec3::new(f32::NAN, f32::INFINITY, 0.0);
        bad.override_active = true;
        bad.bg_srgb = [f32::NAN, f32::INFINITY, -1.0];
        let _ = cuet.step(&bad);

        let mut good = StepInput::default();
        good.hero_pos = Vec3::new(100.0, 0.0, 0.0);
        good.hero_vel = Vec3::new(200.0, 0.0, 0.0);
        good.dt = 1.0 / 64.0;
        let mut last = cuet.step(&good);
        for t in 1..640 {
            good.hero_pos.x = 100.0 + (t as f32) * (200.0 / 64.0);
            last = cuet.step(&good);
        }
        assert!(last.cam_pos.is_finite() && last.look_at.is_finite());
        assert!(last.pitch_deg.is_finite() && last.yaw_deg.is_finite() && last.fov_deg.is_finite());
        assert!(cuet.override_offset.is_finite());
        assert_ne!(last.fallback_tier, FallbackTier::HeroEyeSnap, "camera stayed stuck at HeroEyeSnap after NaN tick");
    }

    #[test]
    fn thick_pillar_avoids_single_tick_jump_and_hero_eye_snap() {
        let mut cuet = CueT::new();
        let mut obs = [Obstacle::default(); MAX_OBSTACLES];
        // Opus's exact torture test: radius-40 cylinder, 20 units off hero line, hero running at 300 u/s
        obs[0] = Obstacle::vertical_cylinder((260.0, 60.0), 0.0, 260.0, 40.0);

        let mut inp = StepInput::default();
        inp.hero_vel = Vec3::new(300.0, 0.0, 0.0);
        inp.hero_forward = Vec3::new(1.0, 0.0, 0.0);
        inp.obstacles = obs;
        inp.obstacle_count = 1;
        inp.dt = 1.0 / 64.0;

        let mut prev_pos = cuet.cam_pos;
        let mut max_jump = 0.0f32;
        let mut eye_snaps = 0usize;
        for t in 0..160 {
            inp.hero_pos = Vec3::new((t as f32) * (300.0 / 64.0), 0.0, 0.0);
            let out = cuet.step(&inp);
            if t > 5 {
                let jump = out.cam_pos.sub(prev_pos).norm();
                if jump > max_jump {
                    max_jump = jump;
                }
                if out.fallback_tier == FallbackTier::HeroEyeSnap {
                    eye_snaps += 1;
                }
            }
            prev_pos = out.cam_pos;
        }
        assert_eq!(eye_snaps, 0, "thick pillar triggered {eye_snaps} HeroEyeSnap ticks");
        assert!(max_jump < 45.0, "thick pillar caused excessive single-tick jump: {max_jump:.2} u");
    }

    #[test]
    fn taste_weights_and_mode_bank_actively_steer_step() {
        let mut inp = StepInput::default();
        inp.hero_pos = Vec3::new(0.0, 0.0, 0.0);
        inp.hero_forward = Vec3::new(1.0, 0.0, 0.0);

        let mut c_skill = CueT::new();
        c_skill.residual_mode = ResidualMode::ModeBank320B;
        inp.mode = DirectorialMode::IndividualSkill;
        let out_skill = c_skill.step(&inp);

        let mut c_macro = CueT::new();
        c_macro.residual_mode = ResidualMode::ModeBank320B;
        inp.mode = DirectorialMode::TacticalMacro;
        let out_macro = c_macro.step(&inp);

        assert_ne!(
            out_skill.chosen_candidate_idx, out_macro.chosen_candidate_idx,
            "DirectorialMode must change candidate framing inside step()"
        );
        assert!(out_macro.fov_deg > out_skill.fov_deg, "TacticalMacro should use wider FOV than IndividualSkill");
    }

    #[test]
    fn aim_control_hard_lock_and_smooth_handback() {
        let mut cuet = CueT::new();
        let target = Vec3::new(0.0, 200.0, 120.0);
        let mut inp = StepInput::default();
        inp.hero_pos = Vec3::zero();
        inp.aim_override = Some(target);
        inp.aim_mode = AimMode::HardLock;
        inp.aim_handback_tau = 0.25;

        let mut out = cuet.step(&inp);
        for _ in 0..30 {
            out = cuet.step(&inp);
        }
        assert!(out.aim_blend > 0.95, "expected aim_blend near 1.0 on HardLock, got {}", out.aim_blend);
        assert!(out.look_at.sub(target).norm() < 15.0, "look_at did not converge toward aim_override");
        // Looking toward +Y from (-110, 0, 100) => yaw > 0, looking up (z=120 > 100) => Source 2 pitch < 0
        let (_, exp_p, exp_y, _) = pose_angles_source2(out.cam_pos, out.look_at);
        assert!((out.yaw_deg - exp_y).abs() < 1e-3 && (out.pitch_deg - exp_p).abs() < 1e-3);
        assert!(out.yaw_deg > 0.0, "expected positive yaw toward +Y target, got {}", out.yaw_deg);

        // Release override -> smooth exponential handback
        inp.aim_mode = AimMode::Auto;
        inp.aim_override = None;
        let out_rel = cuet.step(&inp);
        assert!(out_rel.aim_blend < out.aim_blend && out_rel.aim_blend > 0.5, "expected smooth handback, got {}", out_rel.aim_blend);
    }

    #[test]
    fn ar2_unit_dc_gain_and_weights_unmutated() {
        let mut cuet = CueT::new();
        let orig_ar1 = cuet.weights.ar1;
        let orig_ar2 = cuet.weights.ar2;
        let mut inp = StepInput::default();
        inp.hero_vel = Vec3::new(300.0, 0.0, 0.0);
        for t in 0..32 {
            inp.hero_pos = Vec3::new((t as f32) * (300.0 / 64.0), 0.0, 0.0);
            let out = cuet.step(&inp);
            assert!(out.ar2_rho <= cuet.weights.ar_rho_max + 1e-3);
        }
        assert!((cuet.mean_hero_vel().x - 300.0).abs() < 1e-3, "steady 300 u/s must have unit DC gain");
        assert_eq!(cuet.weights.ar1, orig_ar1, "step() must not mutate weights.ar1");
        assert_eq!(cuet.weights.ar2, orig_ar2, "step() must not mutate weights.ar2");
    }

    #[test]
    fn pluggable_clearance_and_cut_plus_pip_signals() {
        let mut cuet = CueT::new();
        // Add two separated high-salience entities -> split-fight PiP alert
        cuet.arena.count = 2;
        cuet.arena.entities[0] = Entity {
            active: true,
            pos: Vec3::new(120.0, 80.0, 0.0),
            threat: 1.0,
            priority: 1.0,
            visibility: 1.0,
            ..Entity::default()
        };
        cuet.arena.entities[1] = Entity {
            active: true,
            pos: Vec3::new(120.0, -240.0, 0.0),
            threat: 0.95,
            priority: 0.95,
            visibility: 1.0,
            ..Entity::default()
        };

        let mut inp = StepInput::default();
        inp.hero_pos = Vec3::zero();
        // Custom closure simulating a triangle-mesh wall at y = -50
        let out1 = cuet.step_with_clearance(&inp, |a, b| {
            let min_y = a.y.min(b.y);
            min_y + 50.0
        });
        assert!(out1.secondary_target_idx.is_some());
        assert!(out1.split_fight_alert, "expected split_fight_alert for two separated high-salience fights");

        // Teleport hero 500 u -> cut_recommended = true
        inp.hero_pos = Vec3::new(500.0, 0.0, 0.0);
        let out2 = cuet.step(&inp);
        assert!(out2.cut_recommended && out2.cut_reason == CutReason::Teleport);
        cuet.snap_to_pose(Vec3::new(390.0, 0.0, 100.0), Vec3::new(500.0, 0.0, 64.0));
        assert_eq!(cuet.cam_vel.norm(), 0.0);
    }

    #[test]
    fn au_hierarchy_maslow_gate_vetoes_obstructed_drama_and_honors_clean_macro() {
        let au = AuHierarchyHead::distilled_v6();
        let drama_obstructed = [0.22, 0.78, 0.80, 0.60, 0.55, 0.05, 0.90, 0.90, 0.85, 0.15, 0.40, 0.10, 0.92, 0.70, 0.70, 0.80];
        let clean_neutral    = [-0.20, 0.62, 0.95, 0.80, 0.60, 0.95, 0.12, 0.30, 0.60, 0.92, 0.85, 0.95, 0.50, 0.82, 0.82, 0.75];
        let mut ctx = [0.0f32; BT_FEAT_DIM];
        for i in 0..BT_FEAT_DIM { ctx[i] = 0.5 * (drama_obstructed[i] + clean_neutral[i]); }
        assert!(
            au.score(&clean_neutral, &ctx, DirectorialMode::CinematicDrama)
                > au.score(&drama_obstructed, &ctx, DirectorialMode::CinematicDrama),
            "Level-1 AU clarity gate must veto obstructed dramatic shot"
        );

        let clean_skill = [-0.02, 0.85, 0.92, 0.30, 0.90, 0.90, 0.15, 0.55, 0.75, 0.85, 0.55, 0.90, 0.75, 0.80, 0.90, 0.65];
        let clean_macro = [-0.48, 0.42, 0.95, 0.95, 0.35, 0.92, 0.15, 0.20, 0.70, 0.92, 0.92, 0.92, 0.55, 0.80, 0.75, 0.92];
        for i in 0..BT_FEAT_DIM { ctx[i] = 0.5 * (clean_skill[i] + clean_macro[i]); }
        assert!(au.score(&clean_macro, &ctx, DirectorialMode::TacticalMacro) > au.score(&clean_skill, &ctx, DirectorialMode::TacticalMacro));
        assert!(au.score(&clean_skill, &ctx, DirectorialMode::IndividualSkill) > au.score(&clean_macro, &ctx, DirectorialMode::IndividualSkill));
    }

    #[test]
    fn au_clarity_gated_context_resists_obstructed_decoy_and_exposes_source2_pose() {
        let au = AuHierarchyHead::distilled_v6();
        let a = [-0.45, 0.45, 0.95, 0.95, 0.35, 0.92, 0.14, 0.22, 0.72, 0.92, 0.90, 0.92, 0.55, 0.80, 0.78, 0.90];
        let b = [-0.02, 0.84, 0.92, 0.30, 0.88, 0.90, 0.16, 0.55, 0.74, 0.86, 0.55, 0.90, 0.74, 0.80, 0.88, 0.65];
        let junk = [0.0, 0.95, 0.40, 0.50, 0.10, 0.05, 0.92, 0.10, 0.20, 0.10, 0.20, 0.05, 0.20, 0.50, 0.20, 0.20];
        let ga = au.clarity_gate(&a);
        let gb = au.clarity_gate(&b);
        let gj = au.clarity_gate(&junk);
        assert!(ga > 0.75 && gb > 0.75 && gj < 0.25, "junk decoy gate must be strongly suppressed: ga={ga}, gb={gb}, gj={gj}");

        let mut cuet = CueT::new();
        let out = cuet.step(&StepInput::default());
        let pose = out.to_source2_pose();
        assert!(pose.pos.is_finite() && pose.pitch_deg.is_finite() && pose.yaw_deg.is_finite());
        assert_eq!(pose.roll_deg, 0.0);
    }

    #[test]
    fn lifecycle_reset_entity_churn_and_graceful_degradation() {
        let mut cuet = CueT::new();
        let mut inp = StepInput::default();

        // Populate entities, step, then abruptly deactivate/remove all targets (disappearing target!)
        cuet.arena.count = 3;
        for i in 0..3 {
            cuet.arena.entities[i] = Entity {
                active: true,
                pos: Vec3::new(100.0 * (i + 1) as f32, 40.0, 0.0),
                threat: 1.0,
                visibility: 1.0,
                ..Entity::default()
            };
        }
        let _ = cuet.step(&inp);
        for i in 0..3 {
            cuet.arena.entities[i].active = false;
        }
        cuet.arena.count = 0;
        let out_empty = cuet.step(&inp);
        assert!(out_empty.cam_pos.is_finite() && out_empty.look_at.is_finite());

        // Extreme invalid inputs (negative dt, NaN fov, NaN aim_override, NaN clearance callback!)
        inp.dt = -5.0;
        inp.fov_override_deg = Some(f32::NAN);
        inp.aim_override = Some(Vec3::new(f32::NAN, f32::INFINITY, 0.0));
        inp.aim_mode = AimMode::HardLock;
        let out_bad = cuet.step_with_clearance(&inp, |_, _| f32::NAN);
        assert!(out_bad.cam_pos.is_finite() && out_bad.look_at.is_finite() && out_bad.fov_deg.is_finite());

        // Clean reset() restores tick=0, aim_blend=0, finite default pose
        cuet.reset();
        assert_eq!(cuet.tick, 0);
        assert_eq!(cuet.aim_blend, 0.0);
        assert!(cuet.to_source2_pose().pos.is_finite());
    }

    #[test]
    fn collaboration_invariants_soft_bias_persistent_lock_and_monotonic_handback() {
        let mut cuet = CueT::new();
        let mut inp = StepInput::default();
        inp.hero_pos = Vec3::zero();
        inp.aim_override = Some(Vec3::new(0.0, 300.0, 140.0));
        inp.aim_mode = AimMode::SoftBias(0.5);
        inp.aim_handback_tau = 0.30;

        let mut last = cuet.step(&inp);
        for _ in 0..40 {
            last = cuet.step(&inp);
        }
        assert!((last.aim_blend - 0.5).abs() < 0.05, "SoftBias(0.5) should converge to ~0.5, got {}", last.aim_blend);

        // Escalate to HardLock and verify persistence
        inp.aim_mode = AimMode::HardLock;
        for _ in 0..40 {
            last = cuet.step(&inp);
        }
        assert!(last.aim_blend > 0.98);

        // Release and assert strictly monotonic handback over 30 ticks
        inp.aim_mode = AimMode::Auto;
        inp.aim_override = None;
        let mut prev_blend = last.aim_blend;
        for _ in 0..30 {
            let cur = cuet.step(&inp);
            assert!(cur.aim_blend <= prev_blend + 1e-6, "non-monotonic handback: {} -> {}", prev_blend, cur.aim_blend);
            prev_blend = cur.aim_blend;
        }
        assert!(prev_blend < 0.35);
    }

    #[test]
    fn au_hierarchy_hard_gates_infeasible_candidates_in_step() {
        let mut cuet = CueT::new();
        assert!(matches!(cuet.residual_mode, ResidualMode::AuHierarchy408B));
        let mut inp = StepInput::default();
        inp.hero_pos = Vec3::zero();
        inp.mode = DirectorialMode::CinematicDrama;

        // Force all camera candidates with y >= -10.0 to be wall-clipped (-5.0),
        // leaving only negative-Y flank candidates (y < -10.0) feasible.
        let mut last_y = 0.0_f32;
        for _ in 0..32 {
            let out = cuet.step_with_clearance(&inp, |a, b| {
                if a.sub(b).norm_sq() <= 1e-8 {
                    if a.y >= -10.0 { -5.0 } else { 40.0 }
                } else if a.y >= -10.0 {
                    -5.0
                } else {
                    40.0
                }
            });
            assert!(out.cam_pos.is_finite());
            last_y = out.cam_pos.y;
        }
        // Hard feasibility gate must steer camera strictly into the feasible y < -10.0 half-space.
        assert!(
            last_y < -10.0,
            "AuHierarchy408B failed to stay in feasible y < -10.0 region: cam_pos.y={} idx={}",
            last_y,
            cuet.last_candidate_idx
        );
    }

    #[test]
    fn a_hero_anywhere_on_a_large_map_is_followed() {
        for at in [Vec3::new(9000.0, -7000.0, 0.0), Vec3::new(0.0, 0.0, -600.0), Vec3::new(100.0, 100.0, 2400.0)] {
            let mut cuet = CueT::new();
            cuet.snap_to_pose(at.add(Vec3::new(-110.0, 0.0, 100.0)), at.add(Vec3::new(0.0, 0.0, 64.0)));
            let inp = StepInput { hero_pos: at, ..Default::default() };
            let mut out = cuet.step(&inp);
            for _ in 0..128 {
                out = cuet.step(&inp);
            }
            assert!(out.cam_pos.sub(at).norm() < 300.0, "{at:?}: camera {:?}", out.cam_pos);
        }
    }

    #[test]
    fn an_opponent_draws_the_look_only_within_the_fight_and_never_loses_the_hero() {
        let looked = |opp: Vec3| {
            let mut cuet = CueT::new();
            cuet.arena.count = 1;
            cuet.arena.entities[0] = Entity { active: true, pos: opp, threat: 0.5, priority: 0.5, visibility: 1.0, ..Default::default() };
            let inp = StepInput::default();
            let mut out = cuet.step(&inp);
            for _ in 0..192 {
                out = cuet.step(&inp);
            }
            out.look_at.sub(Vec3::new(0.0, 0.0, HERO_EYE_HEIGHT_DEFAULT))
        };
        let near = looked(Vec3::new(0.0, 400.0, 0.0));
        assert!(near.y > 40.0 && near.norm() <= FIGHT_PULL_MAX_U + 1.0, "{near:?}");
        let far = looked(Vec3::new(0.0, 3000.0, 0.0));
        assert!(far.y.abs() < 1.0, "across the map is another fight: {far:?}");
    }

    #[test]
    fn an_opponent_behind_a_wall_never_hides_the_hero() {
        let mut cuet = CueT::new();
        cuet.arena.count = 1;
        cuet.arena.entities[0] = Entity { active: true, pos: Vec3::new(300.0, 0.0, 0.0), threat: 0.5, priority: 0.5, visibility: 1.0, ..Default::default() };
        let inp = StepInput::default();
        // no camera sees the opponent; only those on the right-hand side (y < -10) see the hero
        for _ in 0..64 {
            cuet.step_with_clearance(&inp, |a, b| {
                if a.sub(b).norm_sq() <= 1e-8 {
                    40.0
                } else if b.x > 100.0 {
                    -200.0
                } else if a.y >= -10.0 {
                    -5.0
                } else {
                    40.0
                }
            });
        }
        assert!(cuet.cam_pos.y < -10.0, "the hero is hidden from {:?}", cuet.cam_pos);
    }

    #[test]
    fn an_opponent_behind_the_camera_never_turns_the_hero_out_of_the_picture() {
        let mut cuet = CueT::new();
        cuet.arena.count = 1;
        cuet.arena.entities[0] = Entity { active: true, pos: Vec3::new(-150.0, -60.0, 0.0), threat: 0.9, priority: 0.9, visibility: 1.0, ..Default::default() };
        let inp = StepInput::default();
        for _ in 0..192 {
            let out = cuet.step(&inp);
            let to_hero = Vec3::new(0.0, 0.0, HERO_EYE_HEIGHT_DEFAULT * 0.65).sub(out.cam_pos).normalize_or(out.cam_forward);
            let turned = out.cam_forward.dot(to_hero).clamp(-1.0, 1.0).acos();
            assert!(turned <= HERO_FRAME_RAD + 0.02, "the hero is {turned} rad off the middle of the picture");
        }
    }

    #[test]
    fn an_angle_is_held_while_it_still_sees_the_hero() {
        let mut cuet = CueT::new();
        let mut inp = StepInput::default();
        let (mut changes, mut last) = (0, usize::MAX);
        // a hero who turns about four times a second
        for t in 0..256 {
            let turned = if (t / 16) % 2 == 0 { 1.0 } else { -1.0 };
            inp.hero_forward = Vec3::new(turned, 0.3, 0.0);
            let out = cuet.step(&inp);
            changes += usize::from(last != usize::MAX && out.chosen_candidate_idx != last);
            last = out.chosen_candidate_idx;
        }
        assert!(changes <= 3, "{changes} changes of angle in four seconds");
    }

    #[test]
    fn snap_to_pose_clears_ar2_temporal_state() {
        let mut cuet = CueT::new();
        let mut inp = StepInput::default();
        inp.hero_vel = Vec3::new(350.0, -180.0, 20.0);
        for t in 0..12 {
            inp.hero_pos = Vec3::new((t as f32) * 5.0, -(t as f32) * 2.5, 0.0);
            let _ = cuet.step(&inp);
        }
        assert!(cuet.hero_vel_len > 0);
        assert!(cuet.prev_hero_vel.norm() > 1.0);

        cuet.snap_to_pose(Vec3::new(500.0, 500.0, 140.0), Vec3::new(600.0, 500.0, 64.0));
        assert_eq!(cuet.hero_vel_len, 0);
        assert_eq!(cuet.prev_hero_vel.norm_sq(), 0.0);
        assert_eq!(cuet.last_candidate_idx, 0);
        assert_eq!(cuet.candidate_hold_ticks, 0);
        assert_eq!(cuet.latch_sign, 1.0);
        assert_eq!(cuet.tick, 0);
    }
}
