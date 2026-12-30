#![forbid(unsafe_code)]

//! Cue-T, a real-time directorial collaboration model for high action competitive game broadcasts: one step a tick, with
//! no allocation. A step:
//!   1. ranks the others by salience, then by how well they part from the backdrop (OKLab, and for the colour-blind), and
//!      keeps to the one the shot is with until another is plainly more so;
//!   2. finds where the camera stands and what it holds in the picture ([`coverage`]): what is seen from a place is measured
//!      against the caller's world, and the taste learned from broadcasts has a vote among those that see the hero;
//!   3. gives way to a person's hand on the place and on the aim, and takes both back smoothly.

pub mod coverage;
pub mod net_v9;

use coverage::{Coverage, Seen, Told, PLACES};

pub const MAX_ENTITIES: usize = 16;
pub const TOP_K_COLOR: usize = 8;
pub const MAX_OBSTACLES: usize = 8;
pub const ROOM: f32 = 12.0; // Camera clearance radius (u); 2 * ROOM = 24.0 u
pub const HERO_TORSO_HEIGHT: f32 = 30.0; // Mid-torso height for dual-ray sightline clearance (u)
pub const HERO_EYE_HEIGHT_DEFAULT: f32 = 64.0;
pub const DEFAULT_CUT_DIST_THRESHOLD: f32 = 250.0;
pub const SPLIT_FIGHT_MIN_RATIO: f32 = 0.72;
pub const SPLIT_FIGHT_MIN_SEP_U: f32 = 220.0;
/// An opponent this near the hero shares the picture with them, less and less up to `FIGHT_FAR_U`: further off is not the
/// same fight.
pub const FIGHT_NEAR_U: f32 = 600.0;
pub const FIGHT_FAR_U: f32 = 1200.0;
/// Another opponent takes the shot when they count for this much more than the one it is with.
const STAY: f32 = 1.25;
/// How clear a line or a place with nothing near it is.
const OPEN: f32 = 64.0;
/// The game's own vertical field of view, in degrees. A film can crop it and never widen it.
pub const BASE_FOV_DEG: f32 = 73.74;
const CORRIDOR_OPEN: f32 = 1.0e7;
pub const BT_FEAT_DIM: usize = 16;
pub const BT_MLP_HIDDEN: usize = 7;
pub const VIEW_FEAT_V9_DIM: usize = 40;

/// 4-valued Belnap–Dunn truth/knowledge bilattice (`F_4 = {N, T, F, B}`).
/// Keeps unknown (`Neither`) distinct from contradiction (`Both`) so conflicting
/// evidence channels never collapse to an uninformative midpoint.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BelnapF4 {
    #[default]
    Neither = 0b00,
    True = 0b01,
    False = 0b10,
    Both = 0b11,
}

impl BelnapF4 {
    /// Knowledge join (bitwise OR): `True.fuse(False) == Both` (preserves conflict).
    #[inline]
    pub const fn fuse(self, other: Self) -> Self {
        match (self as u8) | (other as u8) {
            0b00 => Self::Neither,
            0b01 => Self::True,
            0b10 => Self::False,
            _ => Self::Both,
        }
    }

    /// Truth meet (`AND`): `False` dominates; `True` requires both `True`.
    #[inline]
    pub const fn truth_meet(self, other: Self) -> Self {
        let a = self as u8;
        let b = other as u8;
        let t = (a & 1) & (b & 1);
        let f = (a & 2) | (b & 2);
        match t | f {
            0b00 => Self::Neither,
            0b01 => Self::True,
            0b10 => Self::False,
            _ => Self::Both,
        }
    }

    /// Coverage-gated verdict: downgrades `True` to `Neither` when `coverage_ratio < 0.5`.
    #[inline]
    pub fn gated(self, coverage_ratio: f32) -> Self {
        if matches!(self, Self::True) && (!coverage_ratio.is_finite() || coverage_ratio < 0.5) {
            Self::Neither
        } else {
            self
        }
    }
}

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
    CueTNetV9 = 5,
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
        Self::collaborative_v8()
    }
}

impl DirectorialModeBank {
    /// Distilled across the 5-game broadcast corpus, 8 procedural 3D archetypes, and real
    /// Deadlock maps (`dl_midtown`, `hero_testing`), with dead `bg_srgb` channels zeroed and
    /// sign-consistent perceptual clarity weights across every mode.
    pub const fn collaborative_v8() -> Self {
        Self {
            w_base: [1.4838, 0.6097, 0.4129, 1.1128, 0.5986, 1.1190, -1.4532, 0.6345, 0.0000, 0.1240, 1.6288, 0.6713, 0.0000, 0.4533, 1.0150, 1.3349],
            w_delta: [
                [0.1040, 0.4276, -0.2133, -0.8650, 0.4783, -0.4715, 0.5173, 0.2633, 0.0000, -0.2161, -0.7381, -0.1884, 0.0000, -0.5204, -0.2431, -0.6092],
                [-1.7118, -0.7349, -0.1622, 0.1639, -0.9547, -0.4150, 0.4856, -0.9376, 0.0000, 0.2999, -0.0090, -0.2486, 0.0000, -0.2648, -0.5205, -0.2484],
                [0.0161, 0.0270, -0.4108, -0.0446, -0.1115, -0.6198, 0.3516, 0.3773, 0.0000, -0.2419, -1.1499, -0.1464, 0.0000, -0.3087, -0.5792, -0.0315],
                [-0.6399, -0.6480, 0.2416, -0.4439, -0.5540, -0.1309, 0.2692, -1.0036, 0.0000, 0.0569, -0.7849, -0.0091, 0.0000, -0.0627, -0.3270, -0.9206],
            ],
        }
    }

    /// Distilled across the 5-game broadcast corpus and real Deadlock map-grounded duels.
    pub const fn collaborative_v7() -> Self {
        Self {
            w_base: [0.7767, 0.1972, 0.4258, 1.4567, 1.2955, 1.2729, -1.3454, 0.7101, 0.1457, 0.8640, 0.3897, 0.8041, 0.7657, 0.7181, -0.0759, 1.0926],
            w_delta: [
                [0.4261, 0.3810, -0.2246, -1.2784, 0.5145, -0.6682, 0.5737, 0.2073, -0.0518, -0.4241, -0.6317, -0.0925, 0.0116, -0.4605, -0.5195, -0.7820],
                [-0.9227, -0.5156, -0.1602, 0.3554, -1.5229, -0.3519, 0.4302, -0.7791, -0.1060, -0.1897, 0.4351, -0.2340, -0.7642, -0.3629, -0.0771, -0.2559],
                [0.1448, -0.0402, -0.5241, -0.3531, -0.6086, -0.5529, 0.1416, 0.2847, 0.4267, -0.5079, -0.3698, -0.1372, 0.0617, -0.7404, -0.4732, 0.2461],
                [-0.8069, -0.2596, 0.2222, -0.3332, -0.9297, -0.1870, 0.2771, -1.2263, -0.8151, -0.1094, -0.3861, -0.0345, -1.0438, 0.1967, 0.3504, -0.4994],
            ],
        }
    }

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

/// 488-byte Hierarchical Autogenic Unity (`AU-Hierarchy`) Directorial Head (`122 f32`).
///
/// Combines two psychologically grounded stages using zero `exp()`/`tanh()` (pure `f32::sqrt`):
/// 1. **Level 1 — One-Sided Perceptual Clarity Gate** over `[opp_clear_vis, bg_clutter, vfx_beam_read, tangent_clean]`:
///    - Obstructed cameras (`v < 0`) receive a smooth one-sided clarity deficit penalty AND their
///      Autogenic Unity algebraic gate `0.5 * (1 + v / sqrt(1 + v^2))` suppresses editorial bonuses.
///    - When competing cameras are both clear (`v > 0`), the clarity deficit vanishes so minor
///      visibility noise never hijacks specialized editorial modes.
/// 2. **Level 2 — Per-Mode Editorial Weights, Unimodal Interior Curves & Semantic Autogenic Unity (`au_g`)
///    Symplectic Attention** (from Luma): radial coherence `j = u*du + w*dw` and trade-off wedge
///    `k = u*dw - w*du` saturated by `y / sqrt(1 + y^2)` across 8 psychologically coupled directorial pairs.
///    Concave quadratic curves `-pitch_k * (pitch - pitch_star)^2 - fill_k * (fill - fill_star)^2`
///    enforce interior elevation and framing-scale preferences without steep floor-stare collapse.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AuHierarchyHead {
    pub vis_w: [f32; 4],
    pub vis_bias: f32,
    pub alpha_vis: f32,
    pub w_mode: [[f32; BT_FEAT_DIM]; 5],
    pub g_au: [f32; BT_FEAT_DIM],
    pub pitch_star: [f32; 5],
    pub pitch_k: [f32; 5],
    pub fill_star: [f32; 5],
    pub fill_k: [f32; 5],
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
        Self::distilled_v8()
    }
}

impl AuHierarchyHead {
    /// Distilled across the 5-game broadcast corpus, 8 procedural 3D archetypes (disjoint seeds),
    /// and real Deadlock maps (`dl_midtown`, `hero_testing`), with unimodal interior pitch/fill
    /// curves, dead `bg_srgb` channels zeroed, and sign-consistent clarity weights across every mode.
    #[allow(clippy::approx_constant)]
    pub const fn distilled_v8() -> Self {
        Self {
            vis_w: [0.8672, -0.9496, 1.1318, 1.2717],
            vis_bias: -0.2000,
            alpha_vis: 5.0000,
            w_mode: [
                [0.0000, 0.0000, 0.1079, 0.8888, 0.8872, 1.2901, -1.0666, 1.2590, 0.0000, -0.3199, 2.3153, 0.0000, 0.0000, 0.6082, 1.4043, 1.2599],
                [0.0000, 0.0000, 0.0448, 0.3123, 1.2374, 0.4009, -0.6516, 0.7857, 0.0000, -0.4042, 1.2659, 0.0000, 0.0000, -0.3915, 0.8472, 0.5987],
                [0.0000, 0.0000, 0.1445, 1.2746, -0.4735, 0.8568, -0.5673, 0.0885, 0.0000, 0.1593, 1.5115, 0.0920, 0.0000, 0.1269, 0.4531, 0.7150],
                [0.0000, 0.0000, -0.4575, 0.9709, 1.0656, 0.1787, -0.8748, 2.0942, 0.0000, -0.9826, 0.4901, 0.0000, 0.0000, 0.2631, 0.3448, 1.5807],
                [0.0000, 0.0000, 0.4612, 0.3071, 0.0114, 1.0925, -0.7804, -0.1945, 0.0000, 0.0938, 1.1300, 0.3073, 0.0000, 0.2345, 0.8493, 0.0745],
            ],
            g_au: [0.1889, 1.0763, -0.7584, 0.2041, 0.3791, 0.3934, 0.0000, 0.0000, -1.2726, 0.0959, -0.7165, -0.1483, -0.1471, 0.0508, 0.0000, 0.0000],
            pitch_star: [-0.0600, -0.0600, -0.4000, -0.0600, -0.1290],
            pitch_k: [13.2949, 14.6698, 16.2752, 10.3139, 20.8174],
            fill_star: [0.7245, 0.8800, 0.4594, 0.8800, 0.5234],
            fill_k: [8.9980, 3.3089, 7.5770, 4.6614, 9.0499],
        }
    }

    /// Distilled across the 5-game broadcast corpus and real Deadlock map-grounded duels,
    /// with sign-consistent perceptual clarity weights across every mode.
    #[allow(clippy::approx_constant)]
    pub const fn distilled_v7() -> Self {
        Self {
            vis_w: [0.5401, -0.6652, 0.6672, 0.6230],
            vis_bias: -0.4260,
            alpha_vis: 5.0000,
            w_mode: [
                [-0.0500, 0.2193, 0.2115, 0.2346, 0.4500, 0.3878, -0.0230, 0.4174, 0.1873, 0.2005, 0.2126, 0.0461, 0.4337, 0.3306, 0.3458, 0.2347],
                [0.5888, 0.3295, -0.0454, -0.6311, 0.9000, 0.0000, 0.0000, 0.4100, -0.0100, -0.2384, -0.2584, 0.0000, 0.2625, 0.0131, -0.0999, -0.2921],
                [-0.4200, -0.2885, 0.1116, 0.8587, -0.5831, 0.3065, -0.1063, -0.3070, 0.0390, 0.1829, 0.4657, 0.1185, -0.2384, 0.0298, -0.0424, 0.3132],
                [0.5681, 0.1726, -0.2175, 0.0392, 0.1405, 0.0118, -0.1184, 0.6305, 0.3826, -0.3092, -0.1737, 0.0000, 0.3780, -0.2093, -0.2132, 0.4227],
                [-0.2965, -0.0611, 0.3598, 0.3544, -0.0368, 0.4649, -0.1895, -0.4917, -0.3199, 0.2407, -0.0496, 0.2397, -0.3213, 0.4489, 0.3485, 0.1100],
            ],
            g_au: [-0.0091, 0.0356, -0.0693, -0.0583, 0.0101, 0.0287, -0.0112, 0.0375, -0.0664, -0.0396, -0.0815, 0.0769, -0.0604, -0.0343, -0.0019, 0.0098],
            pitch_star: [0.0; 5],
            pitch_k: [0.0; 5],
            fill_star: [0.0; 5],
            fill_k: [0.0; 5],
        }
    }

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
            pitch_star: [0.0; 5],
            pitch_k: [0.0; 5],
            fill_star: [0.0; 5],
            fill_k: [0.0; 5],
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

        let mi = mode.index().min(4);
        let wm = &self.w_mode[mi];
        let mut e = 0.0_f32;
        for i in 0..BT_FEAT_DIM {
            e += wm[i] * phi[i];
        }
        let dp = phi[0] - self.pitch_star[mi];
        let df = phi[1] - self.fill_star[mi];
        e += -self.pitch_k[mi] * dp * dp - self.fill_k[mi] * df * df;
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

/// Canonical names for the 40-feature scale- and FOV-invariant `v12` compositional descriptor
/// (34 base geometric features + 6-ray hero silhouette + lower frustum + Belnap–Dunn `F_4` state).
pub const VIEW_FEAT_V9_NAMES: [&str; VIEW_FEAT_V9_DIM] = [
    "pitch_norm",
    "pitch_abs",
    "wall_at_cam",
    "room_ratio",
    "ceil_clear",
    "hero_headroom",
    "hero_tall_frac",
    "hero_ang_width",
    "crown_margin",
    "feet_margin",
    "hero_horiz_abs",
    "lead_room",
    "face_vis",
    "sees_ratio",
    "clean_mean",
    "clean_min",
    "center_clean",
    "soon_ratio",
    "team_sight_clear",
    "wall_hug_risk",
    "has_foe_w",
    "foe_seen_f",
    "both_fit",
    "foe_sep_ang",
    "foe_dist_norm",
    "foe_dz_norm",
    "speed_norm",
    "crowd_norm",
    "foe_in_front",
    "foe_horiz_abs",
    "foe_vert_abs",
    "hero_vz_norm",
    "foe_sep_xy",
    "wall_rel_dist",
    "sil_clear",
    "sil_top_clear",
    "sil_bot_clear",
    "clean_low",
    "ev_support",
    "ev_conflict",
];

/// Complete per-candidate geometric & framing inputs for [`extract_view_features_v9`].
#[derive(Clone, Copy, Debug)]
pub struct ViewStateV9 {
    pub cam_pos: Vec3,
    pub look_at: Vec3,
    pub hero_feet: Vec3,
    pub hero_eye: f32,
    pub hero_low: f32,
    pub hero_high: f32,
    pub hero_reach: f32,
    pub hero_fwd: Vec3,
    pub hero_vel: Vec3,
    pub tan_half_h: f32,
    pub aspect: f32,
    pub foe_pos: Option<Vec3>,
    pub foe_w: f32,
    pub foe_seen: bool,
    pub both_fit: f32,
    pub wall_at_cam_u: f32,
    pub room_ratio: f32,
    pub ceil_above_cam_u: f32,
    pub ceil_above_hero_u: f32,
    pub sees_ratio: f32,
    pub soon_ratio: f32,
    pub clean_mean: f32,
    pub clean_min: f32,
    pub center_clean: f32,
    pub team_sight_clear: f32,
    pub sil_clear: f32,
    pub sil_top_clear: f32,
    pub sil_bot_clear: f32,
    pub clean_low: f32,
    pub active_bodies: usize,
}

/// Closest normalized clearance (`0` = blocked on sightline, `1` = `>= 36 u` clear) of any
/// non-subject body cylinder/obstacle along segment `[cam, target]`.
#[inline]
pub fn body_sightline_clearance(cam: Vec3, target: Vec3, bodies: &[Obstacle]) -> f32 {
    if bodies.is_empty() {
        return 1.0;
    }
    let mut best = 36.0f32;
    for b in bodies {
        if !b.active {
            continue;
        }
        // Ignore a body whose volume contains `target` so the target itself doesn't penalise its own sightline.
        if point_sdf(target, b) <= 0.0 {
            continue;
        }
        let d = segment_to_obstacle_sdf(cam, target, b);
        if d.is_finite() && d < best {
            best = d;
        }
    }
    (best / 36.0).clamp(0.0, 1.0)
}

/// Extract the canonical 34-feature scale- and FOV-invariant `v9` compositional vector.
/// Every feature is live at runtime with no constant backdrop colour channels.
#[inline]
pub fn extract_view_features_v9(s: &ViewStateV9) -> [f32; VIEW_FEAT_V9_DIM] {
    let finite = |x: f32, fb: f32| if x.is_finite() { x } else { fb };
    let tall = (s.hero_high - s.hero_low).max(20.0);
    let hero_bot = Vec3::new(s.hero_feet.x, s.hero_feet.y, s.hero_feet.z + s.hero_low);
    let hero_mid = Vec3::new(s.hero_feet.x, s.hero_feet.y, s.hero_feet.z + s.hero_low + 0.55 * tall);
    let hero_top = Vec3::new(s.hero_feet.x, s.hero_feet.y, s.hero_feet.z + s.hero_high);
    let hero_eye = Vec3::new(s.hero_feet.x, s.hero_feet.y, s.hero_feet.z + s.hero_eye);

    let view = s.look_at.sub(s.cam_pos);
    let fwd = view.normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let world_up = if fwd.z.abs() > 0.98 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, 1.0) };
    let right = Vec3::new(
        fwd.y * world_up.z - fwd.z * world_up.y,
        fwd.z * world_up.x - fwd.x * world_up.z,
        fwd.x * world_up.y - fwd.y * world_up.x,
    )
    .normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let up = Vec3::new(
        right.y * fwd.z - right.z * fwd.y,
        right.z * fwd.x - right.x * fwd.z,
        right.x * fwd.y - right.y * fwd.x,
    )
    .normalize_or(Vec3::new(0.0, 0.0, 1.0));

    let horiz = view.x.hypot(view.y).max(1e-4);
    let pitch_norm = (view.z.atan2(horiz) / core::f32::consts::FRAC_PI_2).clamp(-1.0, 1.0);
    let pitch_abs = pitch_norm.abs();

    let tan_h = finite(s.tan_half_h, 0.75).clamp(0.15, 2.0);
    let aspect = finite(s.aspect, 16.0 / 9.0).clamp(0.5, 4.0);
    let tan_w = tan_h * aspect;
    let project = |p: Vec3| -> (f32, f32, f32) {
        let d = p.sub(s.cam_pos);
        let z = d.dot(fwd).max(1.0);
        (d.dot(right) / (z * tan_w), d.dot(up) / (z * tan_h), z)
    };
    let (hx, hy, hz) = project(hero_mid);
    let (_, top_y, _) = project(hero_top);
    let (_, bot_y, _) = project(hero_bot);
    let hero_tall_frac = (0.5 * (top_y - bot_y).abs()).clamp(0.0, 1.5);
    let hero_ang_width = (finite(s.hero_reach, 16.0).max(1.0) / (hz * tan_w)).clamp(0.0, 1.5);
    let crown_margin = (1.0 - top_y).clamp(-1.0, 1.0);
    let feet_margin = (bot_y + 1.0).clamp(-1.0, 1.0);
    let hero_horiz_abs = hx.abs().clamp(0.0, 1.5);

    let h_fwd = s.hero_fwd.normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let speed = s.hero_vel.x.hypot(s.hero_vel.y);
    let motion = if speed > 25.0 { Vec3::new(s.hero_vel.x / speed, s.hero_vel.y / speed, 0.0) } else { h_fwd };
    let lead_dir = motion.dot(right).clamp(-1.0, 1.0);
    let lead_room = (0.5 - 0.5 * hx.clamp(-1.0, 1.0) * lead_dir).clamp(0.0, 1.0);

    let to_cam = s.cam_pos.sub(hero_eye).normalize_or(Vec3::new(-1.0, 0.0, 0.0));
    let face_vis = (0.5 + 0.5 * to_cam.dot(h_fwd)).clamp(0.0, 1.0);

    let wc = finite(s.wall_at_cam_u, 48.0).max(0.0);
    let wall_at_cam = (wc / 48.0).clamp(0.0, 1.0);
    let wall_hug_risk = ((ROOM - wc) / ROOM).clamp(0.0, 1.0);
    let ceil_clear = (finite(s.ceil_above_cam_u, 96.0).max(0.0) / 96.0).clamp(0.0, 1.0);
    let hero_headroom = (finite(s.ceil_above_hero_u, 160.0).max(0.0) / 160.0).clamp(0.0, 1.0);

    let has_foe_w = finite(s.foe_w, 0.0).clamp(0.0, 1.0);
    let d_h = hero_mid.sub(s.cam_pos);
    let (
        foe_seen_f,
        both_fit,
        foe_sep_ang,
        foe_dist_norm,
        foe_dz_norm,
        foe_in_front,
        foe_horiz_abs,
        foe_vert_abs,
        foe_sep_xy,
    ) = if let Some(foe) = s.foe_pos.filter(|_| has_foe_w > 0.01) {
        let d1 = d_h.normalize_or(fwd);
        let d_f = foe.sub(s.cam_pos);
        let d2 = d_f.normalize_or(d1);
        let cos_f = d1.dot(d2).clamp(-1.0, 1.0);
        let sin_ang = (1.0 - cos_f * cos_f).max(0.0).sqrt();
        let f_dist = foe.sub(hero_mid).norm();
        let f_dz = foe.z - hero_mid.z;
        let fz = d_f.dot(fwd);
        let (fha, fva, fsep) = if fz > 1.0 {
            let fx = d_f.dot(right) / (fz * tan_w);
            let fy = d_f.dot(up) / (fz * tan_h);
            let sep = (hx - fx).hypot(hy - fy).clamp(0.0, 2.0) * 0.5;
            (fx.abs().clamp(0.0, 2.0) * 0.5, fy.abs().clamp(0.0, 2.0) * 0.5, sep)
        } else {
            (1.0, 1.0, 1.0)
        };
        (
            f32::from(u8::from(s.foe_seen)),
            finite(s.both_fit, 0.0).clamp(0.0, 1.0),
            sin_ang.clamp(0.0, 1.0),
            (f_dist / 800.0).clamp(0.0, 1.5),
            (f_dz / 240.0).clamp(-1.0, 1.0),
            cos_f,
            fha,
            fva,
            fsep,
        )
    } else {
        (1.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.5)
    };
    let hero_vz_norm = (s.hero_vel.z / 450.0).clamp(-1.0, 1.0);
    let wall_rel_dist = (wc / hz.max(1.0)).clamp(0.0, 1.0);
    let sees_r = finite(s.sees_ratio, 1.0).clamp(0.0, 1.0);
    let c_mean = finite(s.clean_mean, 1.0).clamp(0.0, 1.0);
    let c_min = finite(s.clean_min, 1.0).clamp(0.0, 1.0);
    let c_low = finite(s.clean_low, 1.0).clamp(0.0, 1.0);
    let sil_c = finite(s.sil_clear, 1.0).clamp(0.0, 1.0);
    let sil_top = finite(s.sil_top_clear, 1.0).clamp(0.0, 1.0);
    let sil_bot = finite(s.sil_bot_clear, 1.0).clamp(0.0, 1.0);
    let c_core = if sees_r >= 0.999 { BelnapF4::True } else if sees_r <= 0.001 { BelnapF4::False } else { BelnapF4::Both };
    let c_sil = if sil_c >= 0.83 { BelnapF4::True } else if sil_c <= 0.34 { BelnapF4::False } else { BelnapF4::Both };
    let c_frust = if c_mean >= 0.80 && c_min >= 0.45 && c_low >= 0.45 {
        BelnapF4::True
    } else if c_min < 0.20 || c_low < 0.20 {
        BelnapF4::False
    } else {
        BelnapF4::Both
    };
    let c_wall = if wc >= ROOM { BelnapF4::True } else if wc < 8.5 { BelnapF4::False } else { BelnapF4::Neither };
    let fused = c_core.fuse(c_sil).fuse(c_frust).fuse(c_wall);
    let ev_support = if fused == BelnapF4::True { 1.0 } else { 0.0 };
    let ev_conflict = if fused == BelnapF4::Both { 1.0 } else { 0.0 };

    let raw = [
        pitch_norm,
        pitch_abs,
        wall_at_cam,
        finite(s.room_ratio, 1.0).clamp(0.0, 1.0),
        ceil_clear,
        hero_headroom,
        hero_tall_frac,
        hero_ang_width,
        crown_margin,
        feet_margin,
        hero_horiz_abs,
        lead_room,
        face_vis,
        sees_r,
        c_mean,
        c_min,
        finite(s.center_clean, 1.0).clamp(0.0, 1.0),
        finite(s.soon_ratio, 1.0).clamp(0.0, 1.0),
        finite(s.team_sight_clear, 1.0).clamp(0.0, 1.0),
        wall_hug_risk,
        has_foe_w,
        foe_seen_f,
        both_fit,
        foe_sep_ang,
        foe_dist_norm,
        foe_dz_norm,
        (speed / 450.0).clamp(0.0, 1.5),
        (s.active_bodies as f32 / 6.0).clamp(0.0, 1.0),
        foe_in_front,
        foe_horiz_abs,
        foe_vert_abs,
        hero_vz_norm,
        foe_sep_xy,
        wall_rel_dist,
        sil_c,
        sil_top,
        sil_bot,
        c_low,
        ev_support,
        ev_conflict,
    ];
    raw.map(|x| if x.is_finite() { x } else { 0.0 })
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
    // How a person's push fades
    pub override_decay: f32,
    pub override_max_offset: f32,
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
}

impl Default for CueTWeights {
    fn default() -> Self {
        Self::new()
    }
}

impl CueTWeights {
    pub const fn new() -> Self {
        Self {
            w_threat: 1.6,
            w_prox: 1.2,
            w_vel: 0.45,
            w_vis: 1.0,
            w_priority: 0.85,
            override_decay: 6.0,
            override_max_offset: 90.0,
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
        }
    }
}

/// Exact sRGB -> Linear -> OKLab using Luma's LMS and LAB matrices.
#[inline]
pub fn srgb_to_linear_channel(c: f32) -> f32 {
    if !c.is_finite() {
        return 0.0;
    }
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
                ResidualMode::Linear64B | ResidualMode::ModeBank320B | ResidualMode::AuHierarchy408B | ResidualMode::CueTNetV9 => w.residual_gain * linear_bt.score(&c.features),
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
        if !s.is_finite() {
            continue;
        }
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

impl Corridor {
    /// How clear it leaves a point or a line, as [`CueT::step_with_clearance`] has it.
    fn clearance(&self, a: Vec3, b: Vec3) -> f32 {
        let inside = |p: Vec3| (0..3).map(|k| (p.axis(k) - self.min.axis(k)).min(self.max.axis(k) - p.axis(k))).fold(f32::INFINITY, f32::min);
        let line = b.sub(a);
        let len = line.norm();
        if len <= 1e-4 {
            return inside(a);
        }
        if inside(a) < 0.0 {
            return -len;
        }
        // where the line leaves it
        let out = (0..3).fold(1.0f32, |t, k| {
            let (d, from) = (line.axis(k), a.axis(k));
            let wall = if d > 0.0 { self.max.axis(k) } else { self.min.axis(k) };
            if d.abs() < 1e-6 { t } else { t.min((wall - from) / d) }
        });
        if out < 1.0 {
            -(len * (1.0 - out)).max(1e-3)
        } else {
            f32::INFINITY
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

/// Collaborative aim-control mode for human observer / upstream producer takeover.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AimMode {
    /// The hero, and in a fight who they are up against.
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
    /// The hero was hidden, or the camera squeezed against them, and it has gone where they are seen.
    Occlusion = 3,
}

/// What of a hero is to be in the picture: from `low` to `high` above their feet, and `reach` out from the middle of them
/// to any side, in units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Frame {
    pub low: f32,
    pub high: f32,
    pub reach: f32,
    /// The camera stands far enough off for all of it. Without, it stands as near as the shot likes.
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
    /// How far off the camera stands, in units, when somebody has said how large they want them.
    pub stand_off: Option<f32>,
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
            stand_off: None,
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

/// How clear an obstacle leaves a point or a line, as [`CueT::step_with_clearance`] has it. A line that ends inside of one
/// isn't hidden by it: it goes to whoever that is.
pub fn obstacle_clearance(a: Vec3, b: Vec3, ob: &Obstacle) -> f32 {
    let line = b.sub(a);
    let len = line.norm();
    if len <= 1e-4 {
        let d = point_sdf(a, ob);
        return if d.is_nan() { f32::NEG_INFINITY } else { d };
    }
    if !(ob.radius.is_finite() && ob.min.is_finite() && ob.max.is_finite()) {
        return -len;
    }
    if point_sdf(b, ob) <= 0.0 {
        return OPEN;
    }
    // the stretch of the line inside of it, as shares of its length
    let round = |d2: f32, md: f32, m2: f32| {
        let disc = md * md - d2 * (m2 - ob.radius * ob.radius);
        if d2 <= 1e-9 {
            if m2 <= ob.radius * ob.radius { Some((f32::NEG_INFINITY, f32::INFINITY)) } else { None }
        } else if disc <= 0.0 {
            None
        } else {
            Some(((-md - disc.sqrt()) / d2, (-md + disc.sqrt()) / d2))
        }
    };
    let slab = |k: usize| {
        let (from, d) = (a.axis(k), line.axis(k));
        let (lo, hi) = (ob.min.axis(k) - from, ob.max.axis(k) - from);
        if d.abs() < 1e-6 {
            if lo <= 0.0 && hi >= 0.0 { Some((f32::NEG_INFINITY, f32::INFINITY)) } else { None }
        } else {
            Some(((lo / d).min(hi / d), (lo / d).max(hi / d)))
        }
    };
    let both = |x: Option<(f32, f32)>, y: Option<(f32, f32)>| x.zip(y).map(|(x, y)| (x.0.max(y.0), x.1.min(y.1)));
    let inside = match ob.kind {
        ObstacleKind::Sphere => {
            let m = a.sub(ob.center);
            round(line.norm_sq(), m.dot(line), m.norm_sq())
        }
        ObstacleKind::VerticalCylinder => {
            let (mx, my) = (a.x - ob.min.x, a.y - ob.min.y);
            both(round(line.x * line.x + line.y * line.y, mx * line.x + my * line.y, mx * mx + my * my), slab(2))
        }
        ObstacleKind::AabbSlab => both(both(slab(0), slab(1)), slab(2)),
    };
    match inside {
        Some((from, to)) if from < to && to > 0.0 && from < 1.0 => -(len * (1.0 - from.max(0.0))).max(1e-3),
        _ => OPEN,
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
    /// Something is behind the camera, or between it and where it would stand, and it is nearer the hero than it likes.
    pub pulled_in: bool,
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
    pub coverage: Coverage,
    pub cam_pos: Vec3,
    pub cam_vel: Vec3,
    pub cam_acc: Vec3,
    pub look_at: Vec3,
    pub last_aim_override: Vec3,
    pub aim_blend: f32,
    pub active_fov_deg: f32,
    pub last_candidate_idx: usize,
    pub prev_hero_pos: Vec3,
    pub prev_hero_vel: Vec3,
    pub override_offset: Vec3,
    /// The opponent the shot is with.
    pub with: Option<usize>,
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
            weights: CueTWeights::new(),
            linear_bt: LinearBtResidual::broadcast_distilled_v10(),
            mode_bank: DirectorialModeBank::collaborative_v8(),
            au_head: AuHierarchyHead::distilled_v8(),
            residual_mode: ResidualMode::CueTNetV9,
            arena: EntityArena::new(),
            coverage: Coverage::new(),
            cam_pos: Vec3::new(-110.0, 0.0, 100.0),
            cam_vel: Vec3::zero(),
            cam_acc: Vec3::zero(),
            look_at: Vec3::new(0.0, 0.0, 64.0),
            last_aim_override: Vec3::new(0.0, 0.0, 64.0),
            aim_blend: 0.0,
            active_fov_deg: BASE_FOV_DEG,
            last_candidate_idx: 0,
            prev_hero_pos: Vec3::zero(),
            prev_hero_vel: Vec3::zero(),
            override_offset: Vec3::zero(),
            with: None,
            tick: 0,
        }
    }

    /// Forget everything but the weights: for another map, another round or a jump in a replay. The next step opens a shot
    /// from the best place there is.
    pub fn reset(&mut self) {
        let fresh = Self::new();
        *self = Self {
            weights: self.weights,
            linear_bt: self.linear_bt,
            mode_bank: self.mode_bank,
            au_head: self.au_head,
            residual_mode: self.residual_mode,
            coverage: self.coverage.afresh(),
            ..fresh
        };
    }

    /// Cut to a place somebody chose. The next step goes on from there.
    pub fn snap_to_pose(&mut self, pos: Vec3, look_at: Vec3) {
        self.reset();
        if pos.is_finite() {
            self.cam_pos = pos;
            self.coverage.begin(pos);
        }
        if look_at.is_finite() {
            self.look_at = look_at;
            self.last_aim_override = look_at;
        }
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

    /// One step, with the obstacles of the input in the way.
    pub fn step(&mut self, input: &StepInput) -> StepOutput {
        self.step_with_clearance(input, |_, _| OPEN)
    }

    /// One step, with the caller's own world in the way (a map's triangles, in `crates/sight`) as well as the obstacles of
    /// the input.
    ///
    /// **`clearance(a, b)`** is
    /// - where `a == b`: how far the nearest surface is from that point, and below 0 inside of something;
    /// - otherwise: 0 or more when nothing stands between the two, and when something does, minus how much of the line lies
    ///   beyond the first thing met going from `a`.
    pub fn step_with_clearance<F: FnMut(Vec3, Vec3) -> f32>(&mut self, input: &StepInput, clearance: F) -> StepOutput {
        self.step_with_clearance_and_bodies(input, &[], clearance)
    }

    /// [`step_with_clearance`](Self::step_with_clearance), also passing non-subject bodies so the
    /// `v9` taste network sees exact teammate sightline clearance without allocating or growing `CueT`.
    pub fn step_with_clearance_and_bodies<F: FnMut(Vec3, Vec3) -> f32>(&mut self, input: &StepInput, bodies: &[Obstacle], mut clearance: F) -> StepOutput {
        // 0. a number that is none never gets in: the last good one stands
        let dt = if input.dt.is_finite() { input.dt.clamp(1e-4, 0.1) } else { 1.0 / 64.0 };
        let hero_pos = if input.hero_pos.is_finite() { input.hero_pos } else { self.prev_hero_pos };
        let eye = if input.hero_eye_height.is_finite() { input.hero_eye_height.clamp(0.0, 200.0) } else { HERO_EYE_HEIGHT_DEFAULT };
        let hero_vel = if input.hero_vel.is_finite() { input.hero_vel } else { self.prev_hero_vel };
        let fwd = if input.hero_forward.is_finite() { input.hero_forward.normalize_or(Vec3::new(1.0, 0.0, 0.0)) } else { Vec3::new(1.0, 0.0, 0.0) };
        let frame = input.frame.sane();
        let shown = if frame.high > frame.low { frame } else { Frame { low: 0.0, high: eye + 14.0, reach: 16.0, whole: true } };
        let bg_srgb = input.bg_srgb.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.35 });

        // a jump of the hero is a cut, and so is one asked for
        let most = if input.cut_dist_threshold.is_finite() && input.cut_dist_threshold > 1.0 { input.cut_dist_threshold } else { DEFAULT_CUT_DIST_THRESHOLD };
        let mut cut_reason = if input.force_cut {
            CutReason::Forced
        } else if self.tick > 0 && hero_pos.sub(self.prev_hero_pos).norm() > most {
            CutReason::Teleport
        } else {
            CutReason::None
        };
        self.prev_hero_pos = hero_pos;
        self.prev_hero_vel = hero_vel;

        // everything in the way: the caller's world, the obstacles of the input, and the walls of its box
        let (obstacles, count, corridor) = (&input.obstacles, input.obstacle_count.min(MAX_OBSTACLES), input.corridor);
        let mut clear = |a: Vec3, b: Vec3| {
            let mut c = clearance(a, b).min(corridor.clearance(a, b));
            for ob in obstacles[..count].iter().filter(|o| o.active) {
                c = c.min(obstacle_clearance(a, b, ob));
            }
            if c.is_nan() {
                f32::NEG_INFINITY
            } else {
                c
            }
        };

        // 1. who the shot is with: the most salient, until another is plainly more so
        let n = self.arena.count.min(MAX_ENTITIES);
        let mut active = 0usize;
        for e in &mut self.arena.entities[..n] {
            e.salience = 0.0;
            if !e.active || !e.pos.is_finite() {
                continue;
            }
            active += 1;
            let rel = e.pos.sub(hero_pos);
            let dist = rel.norm().max(1.0);
            let vel = if e.vel.is_finite() { e.vel } else { Vec3::zero() };
            let approach = (-rel.dot(vel) / dist).max(0.0) * 0.01;
            let vis = if e.visibility.is_finite() { e.visibility.clamp(0.0, 1.0) } else { 0.0 };
            let w = &self.weights;
            let s = (w.w_threat * e.threat + w.w_prox * 100.0 / (dist + 25.0) + w.w_vel * approach + w.w_priority * e.priority) * (w.w_vis * vis);
            e.salience = if s.is_finite() { s } else { 0.0 };
        }
        let mut primary = luma_t_rerank_top8(&mut self.arena, bg_srgb, &self.weights);
        let ranked = self.arena.top_count > 0;
        let score = |i: usize| self.arena.entities[i].color_score;
        if let Some(was) = self.with.filter(|w| ranked && self.arena.top_indices[..self.arena.top_count].contains(w)) {
            if score(primary) < STAY * score(was) {
                primary = was;
            }
        }
        self.with = ranked.then_some(primary);
        let runner_up = self.arena.top_indices[..self.arena.top_count].iter().copied().find(|i| *i != primary);
        let foe = if ranked { Some(self.arena.entities[primary].pos) } else { None };
        let secondary_score_ratio = runner_up.map_or(0.0, |i| (self.arena.entities[i].salience.max(0.0) / self.arena.entities[primary].salience.max(1e-4)).clamp(0.0, 1.0));
        let split_fight_alert = secondary_score_ratio >= SPLIT_FIGHT_MIN_RATIO
            && runner_up.zip(foe).is_some_and(|(i, f)| self.arena.entities[i].pos.sub(f).norm() >= SPLIT_FIGHT_MIN_SEP_U);

        // the lens eases from one mode's to another's
        let fov = match input.fov_override_deg {
            Some(f) if f.is_finite() => f.clamp(35.0, 120.0),
            _ => input.mode.default_fov_deg(),
        };
        if self.tick == 0 || !self.active_fov_deg.is_finite() || cut_reason != CutReason::None {
            self.active_fov_deg = fov;
        } else {
            self.active_fov_deg += (fov - self.active_fov_deg) * (1.0 - (-6.0 * dt).exp());
        }

        // 2. where the camera stands and what it holds in the picture
        let told = Told {
            dt,
            feet: hero_pos,
            vel: hero_vel,
            facing: fwd.y.atan2(fwd.x),
            low: shown.low,
            high: shown.high,
            reach: shown.reach,
            eye,
            foe: foe.map(|f| Vec3::new(f.x, f.y, f.z + 45.0)),
            with: foe.map_or(0.0, |f| ((FIGHT_FAR_U - f.sub(hero_pos).norm()) / (FIGHT_FAR_U - FIGHT_NEAR_U)).clamp(0.0, 1.0)),
            side: (input.watch_from_deg.is_finite() && input.watch_from_deg != 180.0).then(|| input.watch_from_deg.to_radians()),
            far: input.stand_off.filter(|f| f.is_finite()).map(|f| f.clamp(20.0, 4000.0)),
            whole: shown.whole,
            half: (0.5 * self.active_fov_deg.min(BASE_FOV_DEG).to_radians()).tan(),
            mode: input.mode,
            cut: cut_reason != CutReason::None,
        };
        let (linear, bank, au, residual, mode) = (&self.linear_bt, &self.mode_bank, &self.au_head, self.residual_mode, input.mode);
        let heroes = ((1 + active) as f32 / 6.0).clamp(0.2, 1.0);
        let motion = if hero_vel.norm_sq() > 25.0 { hero_vel.normalize_or(fwd) } else { fwd };
        let shot = self.coverage.step(&told, &mut clear, &mut |places: &mut [Seen; PLACES]| {
            if matches!(residual, ResidualMode::Disabled) {
                return;
            }
            if matches!(residual, ResidualMode::CueTNetV9) {
                let active_bodies = active.max(bodies.len());
                let phi28: [[f32; VIEW_FEAT_V9_DIM]; PLACES] = core::array::from_fn(|i| {
                    let s = &places[i];
                    let aim = s.aim.add(motion.scale(24.0 * (1.0 - told.with)));
                    let team_clear = body_sightline_clearance(s.at, told.feet.add(Vec3::new(0.0, 0.0, shown.low + 0.55 * (shown.high - shown.low).max(20.0))), bodies);
                    extract_view_features_v9(&ViewStateV9 {
                        cam_pos: s.at,
                        look_at: aim,
                        hero_feet: hero_pos,
                        hero_eye: eye,
                        hero_low: shown.low,
                        hero_high: shown.high,
                        hero_reach: shown.reach,
                        hero_fwd: fwd,
                        hero_vel,
                        tan_half_h: told.half,
                        aspect: 16.0 / 9.0,
                        foe_pos: told.foe.filter(|_| told.with > 0.0),
                        foe_w: told.with,
                        foe_seen: s.foe,
                        both_fit: s.both,
                        wall_at_cam_u: s.wall_at_cam,
                        room_ratio: s.room,
                        ceil_above_cam_u: s.ceil_cam,
                        ceil_above_hero_u: s.ceil_hero,
                        sees_ratio: s.sees,
                        soon_ratio: s.soon,
                        clean_mean: s.clean,
                        clean_min: s.clean_min,
                        center_clean: s.center_clean,
                        team_sight_clear: team_clear,
                        sil_clear: s.sil_clear,
                        sil_top_clear: s.sil_top_clear,
                        sil_bot_clear: s.sil_bot_clear,
                        clean_low: s.clean_low,
                        active_bodies,
                    })
                });
                let mut around28 = [0.0f32; VIEW_FEAT_V9_DIM];
                let mut sum_seen = 0.0f32;
                for (p, s) in phi28.iter().zip(places.iter()) {
                    if s.sees >= 0.999 {
                        sum_seen += 1.0;
                        for (a, x) in around28.iter_mut().zip(p) {
                            *a += *x;
                        }
                    }
                }
                if sum_seen < 0.5 {
                    for p in &phi28 {
                        sum_seen += 1.0;
                        for (a, x) in around28.iter_mut().zip(p) {
                            *a += *x;
                        }
                    }
                }
                if sum_seen > 1e-6 {
                    around28 = around28.map(|a| a / sum_seen);
                }
                for (s, p) in places.iter_mut().zip(&phi28) {
                    s.taste = net_v9::score(p, &around28, mode);
                }
                return;
            }
            // what each would be, as the legacy taste heads were taught to see it
            let phi: [[f32; BT_FEAT_DIM]; PLACES] = core::array::from_fn(|i| {
                let s = &places[i];
                let in_frame = if told.with > 0.05 {
                    (0.35 + 0.65 * s.both * f32::from(u8::from(s.foe))).min(1.0) * (0.5 + 0.5 * heroes)
                } else {
                    (heroes * 0.6 + 0.4 * (s.far / 240.0).clamp(0.0, 1.0)).clamp(0.2, 1.0)
                };
                let aim = s.aim.add(motion.scale(24.0 * (1.0 - told.with)));
                let wall = 48.0 * s.room.min(s.clean);
                let sight = if s.sees >= 1.0 { 40.0 * s.clean } else { -10.0 };
                let opp = if s.foe { 40.0 } else { -10.0 };
                extract_view_features(s.at, aim, hero_pos, eye, fwd, hero_vel, told.foe.filter(|_| told.with > 0.0), wall, sight, opp, bg_srgb, in_frame)
            });
            let mut around = [0.0f32; BT_FEAT_DIM];
            let mut sum = 0.0f32;
            for (p, _) in phi.iter().zip(places.iter()).filter(|(_, s)| s.sees >= 1.0) {
                let g = au.clarity_gate(p).max(1e-3);
                sum += g;
                for (a, x) in around.iter_mut().zip(p) {
                    *a += g * x;
                }
            }
            if sum > 1e-6 {
                around = around.map(|a| a / sum);
            }
            for (s, p) in places.iter_mut().zip(&phi) {
                s.taste = match residual {
                    ResidualMode::Disabled | ResidualMode::CueTNetV9 => 0.0,
                    ResidualMode::Linear64B => linear.score(p),
                    ResidualMode::Mlp508B => MlpBtResidual::broadcast_distilled_v10().score(p),
                    ResidualMode::ModeBank320B => bank.score(p, mode),
                    ResidualMode::AuHierarchy408B => au.score(p, &around, mode),
                };
            }
        });
        if shot.cut && cut_reason == CutReason::None {
            cut_reason = CutReason::Occlusion;
        }

        // 3. a person's hand on it: pushed off its place while they push, and back when they let go
        if input.override_active && input.human_override.is_finite() {
            self.override_offset = self.override_offset.add(input.human_override.scale(dt)).clamp_mag(self.weights.override_max_offset.max(1.0));
        } else {
            self.override_offset = self.override_offset.scale((-self.weights.override_decay * dt).exp());
        }
        let mut cam_pos = shot.pos;
        let far = self.override_offset.norm();
        if far > 0.01 {
            let free = (coverage::free(&mut clear, cam_pos, cam_pos.add(self.override_offset)) - 0.5 * ROOM).max(0.0);
            cam_pos = cam_pos.add(self.override_offset.scale((free / far).min(1.0)));
        }

        // and on its aim
        let aim = match (input.aim_mode, input.aim_override) {
            (AimMode::HardLock, Some(at)) if at.is_finite() => Some((at, 1.0)),
            (AimMode::SoftBias(b), Some(at)) if at.is_finite() => Some((at, if b.is_finite() { b.clamp(0.0, 1.0) } else { 0.0 })),
            _ => None,
        };
        let tau = if input.aim_handback_tau.is_finite() && input.aim_handback_tau > 1e-3 { input.aim_handback_tau } else { 0.30 };
        if let Some((at, _)) = aim {
            self.last_aim_override = at;
        }
        let wanted = aim.map_or(0.0, |a| a.1);
        // taken at once, handed back slowly
        let ease = if wanted > self.aim_blend { 1.0 - (-dt / (tau * 0.25).max(0.02)).exp() } else { 1.0 - (-dt / tau).exp() };
        self.aim_blend = (self.aim_blend + (wanted - self.aim_blend) * ease).clamp(0.0, 1.0);
        let look_at = shot.look.lerp(self.last_aim_override, self.aim_blend);

        let last = (self.cam_pos, self.cam_vel);
        let still = self.tick == 0 || cut_reason != CutReason::None;
        self.cam_pos = cam_pos;
        self.cam_vel = if still { Vec3::zero() } else { cam_pos.sub(last.0).scale(1.0 / dt) };
        self.cam_acc = if still { Vec3::zero() } else { self.cam_vel.sub(last.1).scale(1.0 / dt) };
        self.look_at = look_at;
        self.last_candidate_idx = shot.place;
        self.tick = self.tick.wrapping_add(1);

        let head = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + eye);
        let torso = Vec3::new(hero_pos.x, hero_pos.y, hero_pos.z + HERO_TORSO_HEIGHT);
        let sightline_clear_u = clear(cam_pos, head).min(clear(cam_pos, torso));
        let (cam_forward, pitch_deg, yaw_deg, roll_deg) = pose_angles_source2(cam_pos, look_at);
        StepOutput {
            cam_pos,
            cam_vel: self.cam_vel,
            cam_acc: self.cam_acc,
            look_at,
            cam_forward,
            pitch_deg,
            yaw_deg,
            roll_deg,
            fov_deg: self.active_fov_deg,
            aim_blend: self.aim_blend,
            active_mode: input.mode,
            chosen_candidate_idx: shot.place,
            chosen_taste_score: shot.taste,
            primary_target_idx: primary,
            secondary_target_idx: runner_up,
            secondary_score_ratio,
            split_fight_alert,
            cut_recommended: cut_reason != CutReason::None,
            cut_reason,
            pulled_in: shot.pulled,
            sightline_clear_u,
            sightline_occluded: sightline_clear_u < 0.0,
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
        assert_eq!(core::mem::size_of::<AuHierarchyHead>(), 488);
        assert_eq!(core::mem::size_of::<CueT>(), 2496);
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
        assert!(last.cam_pos.sub(good.hero_pos).norm() > 60.0, "the camera stayed stuck on the hero: {:?}", last.cam_pos);
    }

    #[test]
    fn a_thick_pillar_is_passed_without_a_jump_or_a_squeeze() {
        let mut cuet = CueT::new();
        let mut obs = [Obstacle::default(); MAX_OBSTACLES];
        // a pillar 80 wide, 20 off the line of a hero who runs past at 300
        obs[0] = Obstacle::vertical_cylinder((260.0, 60.0), 0.0, 260.0, 40.0);

        let mut inp = StepInput::default();
        inp.hero_vel = Vec3::new(300.0, 0.0, 0.0);
        inp.hero_forward = Vec3::new(1.0, 0.0, 0.0);
        inp.obstacles = obs;
        inp.obstacle_count = 1;
        inp.dt = 1.0 / 64.0;

        let mut prev_pos = cuet.cam_pos;
        let mut max_jump = 0.0f32;
        let mut nearest = f32::INFINITY;
        for t in 0..160 {
            inp.hero_pos = Vec3::new((t as f32) * (300.0 / 64.0), 0.0, 0.0);
            let out = cuet.step(&inp);
            if t > 5 {
                let jump = out.cam_pos.sub(prev_pos).norm();
                if jump > max_jump {
                    max_jump = jump;
                }
                nearest = nearest.min(out.cam_pos.sub(inp.hero_pos).norm());
            }
            prev_pos = out.cam_pos;
        }
        assert!(nearest > 60.0, "the pillar squeezed the camera to {nearest:.0} from the hero");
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
        for au in [AuHierarchyHead::distilled_v6(), AuHierarchyHead::distilled_v7(), AuHierarchyHead::distilled_v8()] {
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

        // v7 and v8 keep perceptual-clarity weights sign-consistent across every editorial mode
        for au in [AuHierarchyHead::distilled_v7(), AuHierarchyHead::distilled_v8()] {
            for (m, w) in au.w_mode.iter().enumerate() {
                assert!(w[5] >= 0.0, "mode {m} opp_clear_vis weight must be non-negative: {}", w[5]);
                assert!(w[6] <= 0.0, "mode {m} bg_clutter weight must be non-positive: {}", w[6]);
                assert!(w[11] >= 0.0, "mode {m} tangent_clean weight must be non-negative: {}", w[11]);
            }
        }
    }

    #[test]
    fn distilled_v8_unimodal_curves_and_bg_invariance() {
        let v8 = AuHierarchyHead::distilled_v8();
        for m in 0..5 {
            assert!(v8.pitch_k[m] > 0.0 && v8.fill_k[m] > 0.0, "mode {m} must have concave interior curves");
            assert_eq!(v8.w_mode[m][8], 0.0, "mode {m} dead warmth_contrast weight must be zero");
            assert_eq!(v8.w_mode[m][12], 0.0, "mode {m} dead rim_light_score weight must be zero");
        }
        let clean = [-0.16, 0.66, 1.00, 0.85, 0.55, 0.95, 0.05, 0.35, 0.97, 0.92, 0.80, 0.95, 0.65, 0.85, 0.85, 0.80];
        let steep = [-0.60, 0.66, 0.92, 0.85, 0.55, 0.95, 0.05, 0.05, 0.97, 0.92, 0.80, 0.95, 0.65, 0.85, 0.85, 0.80];
        let worm  = [0.35, 0.66, 1.00, 0.85, 0.55, 0.95, 0.05, 0.58, 0.97, 0.92, 0.70, 0.95, 0.65, 0.85, 0.85, 0.75];
        let blob  = [-0.16, 1.00, 1.00, 0.85, 0.55, 0.95, 0.05, 0.35, 0.97, 0.92, 0.80, 0.95, 0.65, 0.85, 0.85, 0.80];
        let tiny  = [-0.16, 0.22, 1.00, 0.85, 0.55, 0.95, 0.05, 0.35, 0.97, 0.92, 0.80, 0.95, 0.65, 0.85, 0.85, 0.80];
        let mid = |a: &[f32; BT_FEAT_DIM], b: &[f32; BT_FEAT_DIM]| core::array::from_fn(|i| 0.5 * (a[i] + b[i]));
        for mode in [DirectorialMode::Universal, DirectorialMode::IndividualSkill, DirectorialMode::CinematicDrama, DirectorialMode::ContinuityClarity] {
            let c = mid(&clean, &steep);
            assert!(v8.score(&clean, &c, mode) > v8.score(&steep, &c, mode), "{mode:?}: steep -54° beat clean -14°");
        }
        for mode in [DirectorialMode::Universal, DirectorialMode::TacticalMacro, DirectorialMode::ContinuityClarity] {
            let c = mid(&clean, &worm);
            assert!(v8.score(&clean, &c, mode) > v8.score(&worm, &c, mode), "{mode:?}: worm +32° beat clean -14°");
        }
        for mode in [DirectorialMode::Universal, DirectorialMode::ContinuityClarity] {
            let cb = mid(&clean, &blob);
            let ct = mid(&clean, &tiny);
            assert!(v8.score(&clean, &cb, mode) > v8.score(&blob, &cb, mode), "{mode:?}: 1.00 blob beat 0.66");
            assert!(v8.score(&clean, &ct, mode) > v8.score(&tiny, &ct, mode), "{mode:?}: 0.22 speck beat 0.66");
        }
        let tact = [-0.33, 0.47, 1.00, 0.90, 0.40, 0.95, 0.05, 0.14, 0.97, 0.92, 0.88, 0.95, 0.65, 0.85, 0.80, 0.88];
        let t_top = [-0.75, 0.47, 0.68, 0.90, 0.40, 0.95, 0.05, 0.00, 0.97, 0.92, 0.88, 0.95, 0.65, 0.85, 0.80, 0.88];
        let t_flt = [-0.02, 0.47, 1.00, 0.90, 0.40, 0.95, 0.05, 0.34, 0.97, 0.92, 0.88, 0.95, 0.65, 0.85, 0.80, 0.88];
        assert!(v8.score(&tact, &mid(&tact, &t_top), DirectorialMode::TacticalMacro) > v8.score(&t_top, &mid(&tact, &t_top), DirectorialMode::TacticalMacro));
        assert!(v8.score(&tact, &mid(&tact, &t_flt), DirectorialMode::TacticalMacro) > v8.score(&t_flt, &mid(&tact, &t_flt), DirectorialMode::TacticalMacro));

        let mut alt = clean;
        alt[8] = 0.15;
        alt[12] = 0.10;
        assert_eq!(v8.score(&clean, &clean, DirectorialMode::Universal), v8.score(&alt, &alt, DirectorialMode::Universal));
    }

    #[test]
    fn predictive_soon_lookahead_uses_camera_distance_not_step_length() {
        // Hero walks slowly (+X, 70 u/s) toward an overhead/rear slab placed 60 u behind their future
        // position so `free / step` would saturate to 1.0 while `free / far` correctly sees blockage.
        let mut cuet = CueT::new();
        let mut inp = StepInput {
            hero_vel: Vec3::new(70.0, 0.0, 0.0),
            obstacle_count: 1,
            ..Default::default()
        };
        inp.obstacles[0] = Obstacle::aabb_slab(Vec3::new(-40.0, -45.0, 0.0), Vec3::new(-10.0, 45.0, 300.0));
        let mut out = cuet.step(&inp);
        for t in 1..64 {
            inp.hero_pos = Vec3::new(t as f32 * 70.0 / 64.0, 0.0, 0.0);
            out = cuet.step(&inp);
            assert!(!out.sightline_occluded, "tick {t}: slow run clipped wall from {:?}", out.cam_pos);
        }
        assert!(out.cam_pos.y.abs() > 20.0 || out.cam_pos.x > -10.0, "camera stayed directly behind wall: {:?}", out.cam_pos);
    }

    #[test]
    fn pen_test_hostile_inputs_degenerate_boxes_and_mode_churn() {
        assert_eq!(srgb_to_linear_channel(f32::NAN), 0.0);
        assert_eq!(srgb_to_linear_channel(f32::INFINITY), 0.0);
        assert_eq!(srgb_to_linear_channel(f32::NEG_INFINITY), 0.0);

        let mut arena = EntityArena::new();
        arena.count = 3;
        arena.entities[0] = Entity { active: true, salience: f32::NAN, srgb: [f32::NAN, 0.5, 0.5], ..Default::default() };
        arena.entities[1] = Entity { active: true, salience: 1.0, srgb: [f32::INFINITY, -2.0, f32::NAN], ..Default::default() };
        arena.entities[2] = Entity { active: true, salience: f32::INFINITY, srgb: [0.2, 0.9, 0.4], ..Default::default() };
        let best = luma_t_rerank_top8(&mut arena, [f32::NAN, f32::INFINITY, -1.0], &CueTWeights::new());
        assert_eq!(best, 1);
        assert!(arena.entities[1].color_score.is_finite());

        let bad_cands = [AngleCandidate {
            bg_srgb: [f32::NAN, 0.2, f32::INFINITY],
            wall_clear_u: f32::NAN,
            sightline_clear_u: f32::NAN,
            visibility: f32::NAN,
            geo_cost: f32::NAN,
            features: [f32::NAN; BT_FEAT_DIM],
        }];
        let cr = select_best_angle_luma_t(&bad_cands, 0, [f32::NAN; 3], [f32::INFINITY; 3], &CueTWeights::new(), &LinearBtResidual::broadcast_distilled_v10(), None, ResidualMode::Linear64B, true, true, true);
        assert_eq!(cr.selected_idx, 0);

        let mut cuet = CueT::new();
        cuet.tick = u64::MAX - 2;
        let modes = [
            DirectorialMode::Universal,
            DirectorialMode::IndividualSkill,
            DirectorialMode::TacticalMacro,
            DirectorialMode::CinematicDrama,
            DirectorialMode::ContinuityClarity,
        ];
        for t in 0..160u32 {
            cuet.arena.count = if t.is_multiple_of(3) { 0 } else { MAX_ENTITIES };
            for i in 0..MAX_ENTITIES {
                cuet.arena.entities[i] = Entity {
                    active: (t + i as u32).is_multiple_of(2),
                    pos: if i == 0 { Vec3::new(f32::NAN, 0.0, 0.0) } else { Vec3::new((i as f32 - 8.0) * 90.0, (t as f32).sin() * 200.0, 0.0) },
                    vel: if i == 1 { Vec3::new(1e20, -1e20, f32::INFINITY) } else { Vec3::zero() },
                    threat: if i == 2 { f32::NAN } else { 0.8 },
                    priority: if i == 3 { f32::INFINITY } else { 0.5 },
                    visibility: if i == 4 { -5.0 } else { 1.0 },
                    srgb: [f32::NAN, 0.3, 0.7],
                    ..Default::default()
                };
            }
            let mut inp = StepInput {
                dt: match t % 5 { 0 => 0.0, 1 => -2.0, 2 => f32::NAN, 3 => f32::INFINITY, _ => 100.0 },
                hero_pos: match t % 4 { 0 => Vec3::new(1e20, -1e20, 0.0), 1 => Vec3::new(f32::NAN, 0.0, 0.0), 2 => Vec3::new(t as f32 * 5.0, 0.0, 0.0), _ => Vec3::zero() },
                hero_vel: Vec3::new(if t.is_multiple_of(2) { f32::NAN } else { 1e12 }, 0.0, 0.0),
                hero_forward: Vec3::zero(),
                hero_eye_height: if t.is_multiple_of(2) { f32::NAN } else { -10.0 },
                frame: Frame { low: 50.0, high: 10.0, reach: f32::NAN, whole: true },
                stand_off: Some(f32::MAX),
                mode: modes[t as usize % 5],
                aim_mode: if t.is_multiple_of(2) { AimMode::SoftBias(f32::NAN) } else { AimMode::HardLock },
                aim_override: Some(Vec3::new(f32::NAN, f32::NEG_INFINITY, 0.0)),
                corridor: match t % 3 {
                    0 => Corridor { min: Vec3::new(10.0, 10.0, 10.0), max: Vec3::new(-10.0, -10.0, -10.0) },
                    1 => Corridor { min: Vec3::new(-12.0, -12.0, 0.0), max: Vec3::new(12.0, 12.0, 24.0) },
                    _ => Corridor { min: Vec3::zero(), max: Vec3::zero() },
                },
                obstacle_count: 2,
                ..Default::default()
            };
            inp.obstacles[0] = Obstacle { active: true, radius: f32::NAN, ..Default::default() };
            inp.obstacles[1] = Obstacle::aabb_slab(Vec3::zero(), Vec3::zero());
            let out = cuet.step(&inp);
            assert!(out.cam_pos.is_finite() && out.look_at.is_finite() && out.cam_forward.is_finite(), "tick {t}: non-finite pose");
            assert!(out.pitch_deg.is_finite() && out.yaw_deg.is_finite() && out.fov_deg.is_finite(), "tick {t}: non-finite angles");
        }
    }

    #[test]
    fn au_clarity_gated_context_resists_obstructed_decoy_and_exposes_source2_pose() {
        for au in [AuHierarchyHead::distilled_v6(), AuHierarchyHead::distilled_v7(), AuHierarchyHead::distilled_v8()] {
            let a = [-0.45, 0.45, 0.95, 0.95, 0.35, 0.92, 0.14, 0.22, 0.72, 0.92, 0.90, 0.92, 0.55, 0.80, 0.78, 0.90];
            let b = [-0.02, 0.84, 0.92, 0.30, 0.88, 0.90, 0.16, 0.55, 0.74, 0.86, 0.55, 0.90, 0.74, 0.80, 0.88, 0.65];
            let junk = [0.0, 0.95, 0.40, 0.50, 0.10, 0.05, 0.92, 0.10, 0.20, 0.10, 0.20, 0.05, 0.20, 0.50, 0.20, 0.20];
            let ga = au.clarity_gate(&a);
            let gb = au.clarity_gate(&b);
            let gj = au.clarity_gate(&junk);
            assert!(ga > 0.75 && gb > 0.75 && gj < 0.25, "junk decoy gate must be strongly suppressed: ga={ga}, gb={gb}, gj={gj}");
        }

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
    fn the_camera_goes_where_the_hero_can_be_seen() {
        // walls behind and to the left of them, whatever the shot is for
        for mode in [DirectorialMode::Universal, DirectorialMode::CinematicDrama, DirectorialMode::TacticalMacro] {
            let mut cuet = CueT::new();
            let mut inp = StepInput { mode, obstacle_count: 2, ..Default::default() };
            inp.obstacles[0] = Obstacle::aabb_slab(Vec3::new(-60.0, -300.0, 0.0), Vec3::new(-40.0, 300.0, 400.0));
            inp.obstacles[1] = Obstacle::aabb_slab(Vec3::new(-60.0, 40.0, 0.0), Vec3::new(300.0, 60.0, 400.0));
            let mut out = cuet.step(&inp);
            for _ in 0..64 {
                out = cuet.step(&inp);
            }
            assert!(!out.sightline_occluded && out.cam_pos.sub(inp.hero_pos).norm() > 90.0, "{mode:?}: {:?}", out.cam_pos);
            assert!(out.cam_pos.x > -40.0 && out.cam_pos.y < 40.0, "{mode:?}: through a wall, at {:?}", out.cam_pos);
        }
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
    fn an_opponent_across_the_map_is_another_fight() {
        let shot = |opp: Option<Vec3>| {
            let mut cuet = CueT::new();
            if let Some(pos) = opp {
                cuet.arena.count = 1;
                cuet.arena.entities[0] = Entity { active: true, pos, threat: 0.5, priority: 0.5, visibility: 1.0, ..Default::default() };
            }
            (0..192).map(|_| cuet.step(&StepInput::default())).last().map(|o| (o.cam_pos, o.look_at)).unwrap()
        };
        let alone = shot(None);
        let far = shot(Some(Vec3::new(0.0, 3000.0, 0.0)));
        assert!(far.0.sub(alone.0).norm() < 1.0 && far.1.sub(alone.1).norm() < 1.0, "{far:?} against {alone:?}");
        let left_opp = shot(Some(Vec3::new(0.0, 400.0, 0.0)));
        let right_opp = shot(Some(Vec3::new(0.0, -400.0, 0.0)));
        assert!(left_opp.0.sub(right_opp.0).norm() > 40.0, "left={left_opp:?} right={right_opp:?}");
        assert!(left_opp.0.sub(alone.0).norm().max(right_opp.0.sub(alone.0).norm()) > 40.0);
    }

    #[test]
    fn belnap_f4_preserves_conflict_and_gates_low_coverage() {
        assert_eq!(BelnapF4::True.fuse(BelnapF4::False), BelnapF4::Both);
        assert_eq!(BelnapF4::Neither.fuse(BelnapF4::True), BelnapF4::True);
        assert_eq!(BelnapF4::True.truth_meet(BelnapF4::Both), BelnapF4::Both);
        assert_eq!(BelnapF4::False.truth_meet(BelnapF4::Both), BelnapF4::False);
        assert_eq!(BelnapF4::True.gated(0.49), BelnapF4::Neither);
        assert_eq!(BelnapF4::True.gated(f32::NAN), BelnapF4::Neither);
        assert_eq!(BelnapF4::True.gated(0.50), BelnapF4::True);
        assert_eq!(BelnapF4::Both.gated(0.10), BelnapF4::Both);
        assert_eq!(BelnapF4::False.gated(0.10), BelnapF4::False);
    }

    #[test]
    fn an_opponent_behind_a_wall_never_hides_the_hero() {
        let mut cuet = CueT::new();
        cuet.arena.count = 1;
        cuet.arena.entities[0] = Entity { active: true, pos: Vec3::new(300.0, 0.0, 0.0), threat: 0.5, priority: 0.5, visibility: 1.0, ..Default::default() };
        let mut inp = StepInput { obstacle_count: 1, ..Default::default() };
        inp.obstacles[0] = Obstacle::aabb_slab(Vec3::new(100.0, -400.0, 0.0), Vec3::new(130.0, 400.0, 400.0));
        for t in 0..128 {
            let out = cuet.step(&inp);
            assert!(!out.sightline_occluded, "tick {t}: the hero is hidden from {:?}", out.cam_pos);
        }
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
            assert!(turned <= 0.55, "the hero is {turned} rad off the middle of the picture");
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
    fn a_pose_somebody_chose_is_where_it_goes_on_from() {
        let mut cuet = CueT::new();
        let mut inp = StepInput { hero_vel: Vec3::new(350.0, -180.0, 20.0), ..Default::default() };
        for t in 0..12 {
            inp.hero_pos = Vec3::new((t as f32) * 5.0, -(t as f32) * 2.5, 0.0);
            let _ = cuet.step(&inp);
        }
        let chosen = Vec3::new(500.0, 500.0, 140.0);
        cuet.snap_to_pose(chosen, Vec3::new(600.0, 500.0, 64.0));
        assert_eq!((cuet.tick, cuet.cam_vel, cuet.with), (0, Vec3::zero(), None));
        assert_eq!(cuet.cam_pos, chosen);
        let out = cuet.step(&StepInput { hero_pos: Vec3::new(600.0, 500.0, 0.0), ..Default::default() });
        assert!(out.cam_pos.sub(chosen).norm() < 8.0, "it left {chosen:?} for {:?}", out.cam_pos);
    }

    /// A line is as clear as what lies beyond the first thing on it is long, whatever that thing is.
    #[test]
    fn an_obstacle_cuts_off_what_is_behind_it() {
        let (a, b) = (Vec3::new(-100.0, 0.0, 50.0), Vec3::new(100.0, 0.0, 50.0));
        for ob in [Obstacle::sphere(Vec3::new(0.0, 0.0, 50.0), 20.0), Obstacle::vertical_cylinder((0.0, 0.0), 0.0, 100.0, 20.0), Obstacle::aabb_slab(Vec3::new(-20.0, -9.0, 0.0), Vec3::new(20.0, 9.0, 90.0))] {
            assert!((obstacle_clearance(a, b, &ob) + 120.0).abs() < 0.1, "{:?}", ob.kind);
            assert!((obstacle_clearance(b, a, &ob) + 120.0).abs() < 0.1, "{:?} from the other side", ob.kind);
            let up = Vec3::new(0.0, 0.0, 80.0);
            assert!(obstacle_clearance(a.add(up), b.add(up), &ob) > 0.0, "{:?} from above", ob.kind);
            assert!(obstacle_clearance(a, Vec3::new(0.0, 0.0, 50.0), &ob) > 0.0, "{:?}: a line to it isn't hidden by it", ob.kind);
        }
        let room = Corridor { min: Vec3::new(-50.0, -50.0, 0.0), max: Vec3::new(50.0, 50.0, 100.0) };
        assert!((room.clearance(Vec3::new(0.0, 0.0, 50.0), b) + 50.0).abs() < 0.1);
        assert!(room.clearance(a, b) < 0.0 && room.clearance(a, a) < 0.0);
    }

    /// Two who fight share the picture, wherever the other one is.
    #[test]
    fn a_fight_has_both_of_them_in_the_picture() {
        for at in [Vec3::new(300.0, 0.0, 0.0), Vec3::new(-250.0, 90.0, 0.0), Vec3::new(20.0, 400.0, 60.0)] {
            let mut cuet = CueT::new();
            cuet.arena.count = 1;
            cuet.arena.entities[0] = Entity { active: true, pos: at, threat: 0.5, priority: 0.5, visibility: 1.0, ..Default::default() };
            let mut out = cuet.step(&StepInput::default());
            for _ in 0..192 {
                out = cuet.step(&StepInput::default());
            }
            for who in [Vec3::new(0.0, 0.0, 45.0), at.add(Vec3::new(0.0, 0.0, 45.0))] {
                let turned = out.cam_forward.dot(who.sub(out.cam_pos).normalize_or(Vec3::zero())).clamp(-1.0, 1.0).acos();
                assert!(turned < 0.8, "opponent at {at:?}: {who:?} is {turned:.2} rad off the middle");
            }
        }
    }

    /// A hero who runs carries the camera along, and a strafe to and fro doesn't swing it.
    #[test]
    fn a_run_is_followed_and_a_strafe_is_not() {
        let mut cuet = CueT::new();
        let mut inp = StepInput::default();
        let mut far = Vec::new();
        for t in 0..256 {
            inp.hero_vel = Vec3::new(600.0, 0.0, 0.0);
            inp.hero_pos = Vec3::new(t as f32 * 600.0 / 64.0, 0.0, 0.0);
            far.push(cuet.step(&inp).cam_pos.sub(inp.hero_pos).norm());
        }
        let last = far[255];
        assert!((last - far[0]).abs() < 25.0, "it stood {} off and trails {last} behind a run", far[0]);
        let mut cuet = CueT::new();
        let (mut most, mut before): (f32, Option<f32>) = (0.0, None);
        inp = StepInput::default();
        for t in 0..256 {
            let way = if (t / 16) % 2 == 0 { 1.0 } else { -1.0 };
            inp.hero_vel = Vec3::new(0.0, way * 300.0, 0.0);
            inp.hero_pos = inp.hero_pos.add(inp.hero_vel.scale(1.0 / 64.0));
            let out = cuet.step(&inp);
            if let Some(b) = before {
                most = most.max((out.yaw_deg - b).abs() * 64.0);
            }
            before = Some(out.yaw_deg);
        }
        assert!(most < 90.0, "a strafe turned the camera at {most:.0} degrees a second");
    }

}
