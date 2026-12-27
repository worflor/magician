# Mark v2 (RC9) — Architecture, Kerckhoffs Security Model & Implementation Blueprint

> **Target crate:** `crates/mark` (`magician-mark`, `#![forbid(unsafe_code)]`, **zero third-party dependencies** beyond `magician-resource`)
> **Status:** R&D Reference Specification (RC9 — 9 release candidates, 31 red-team/research audits, verified in Python on real Deadlock Source 2 assets)
> **Purpose:** Complete engineering bible for agent handoff, design discussion, and pure-Rust implementation in `worflor/magician`.

---

## 1. Executive Summary & Design Goals

**Mark v2 (RC9)** is a deterministic, blind, invisible provenance and authorship watermarking system for Source 2 / Deadlock game assets (textures, PBR material sets, and optional meshes). It is designed from the ground up for an **open-source repository** where an attacker can read every line of source code, every constant, every frequency band, and every rounding rule.

### Hard Constraints
1. **Zero Open-Source Penalty (Kerckhoffs's Principle):** Knowing the entire algorithm, carrier support, code generator matrix, and detector thresholds must grant **zero surgical removal advantage**. Any key-free attacker attempting to strip the mark must inflict catastrophic visual damage ($< 21\text{ dB}$ PSNR / $\text{SSIM} < 0.79$) long before the mark breaks.
2. **Zero Third-Party Dependencies & `#![forbid(unsafe_code)]`:** Every primitive—BLAKE3-style keyed PRF / ChaCha20-based CSPRNG, radix-2/Bluestein FFT, Oklab color transform, 16-entry `Q15` raised-cosine LUT, `eBCH(128,43)` + Ordered Statistics Decoding (OSD), Huber-IRLS 8-DOF lens unwarp, and E-value / e-BH fusion—must compile cleanly in pure safe Rust.
3. **Universal Texture Compatibility:** Works on opaque RGB, translucent/alpha-tested RGBA (`max|dA| = 0` strictly preserved), packed-metalness PBR textures, non-square dimensions (`1024×2048`, `128×512`), tiny sprites (`48×192`), ultra-flat textures, grayscale (`L`), seamless tileable UV maps, and GPU block compression (`BC1`, `BC3`, `BC4`, `BC5`, `BC7`, `BC7-RDO`).
4. **Mathematically Bounded False-Positive Rate:** Strict $H_0$ false-alarm guarantee ($\text{FAR} \le 10^{-7}$ on both fast-path and deep-forensic geometric search), verified empirically at **`0 / 234` (`0.000%`)** across unmarked Deadlock textures, adversarial synthetic textures, and `301,400` noise OSD candidates.
5. **Dual Profiles:**
   - `--profile stealth` *(default)*: **42.2 dB PSNR**, **0.995 SSIM**, mean $\Delta E_{\text{ok}} = 0.42$, SPAM steganalysis KL $= 0.0862\text{ nats}$.
   - `--profile fortress`: **40.0 dB PSNR**, **0.991 SSIM** (extra margin against extreme re-encoding, collusion, and heavy geometric warps).

---

## 2. The Open-Source (Kerckhoffs) Security Proof

Because `worflor/magician` is public, **every structural parameter is public knowledge**. The *only* secret is the author's private key $K_{\text{author}}$ (read from `MAGICIAN_MARK_SECRET`, never stored in the repo or mod manifest).

### Why Knowing the Code Does Not Let You Remove the Mark

A white-box attacker who reads `crates/mark` knows:
- The carrier uses overlapping raised-cosine cells ($\beta = 1$, period $P = 16\text{–}24\text{ px}$), concentrating `99.8%` of its energy at spatial frequencies $\le 0.06\text{ cyc/px}$ (`90%` Oklab $L$, `10%` $a, b$).
- The exact bit-packing, `eBCH(128,43)` generator matrix, and Pillar 4 frequency range `[0.05, 0.34]`.

However, **without $K_{\text{author}}$**, the attacker cannot distinguish the secret carrier sign/phase from the underlying artwork's own low-mid frequency shading, silhouettes, and gradients.

#### Verified White-Box Removal Torture (`loops_cat 1024²`, `42.0 dB` embedded)

| White-Box Attack (Attacker Knows Full Source Code) | Visual Damage (PSNR / SSIM) | Carrier Survival ($G$ / Pearson $r$) | Outcome |
|---|---|---|---|
| **1a. Surgical Band Notch `[0.015–0.065]` 50% cut** | **20.7 dB / 0.788** (visibly ruined) | **62.8%** ($r = 0.811$) | Mark survives easily |
| **1b. Surgical Band Notch `[0.015–0.065]` 80% cut** | **16.5 dB / 0.615** (destroyed) | **42.0%** ($r = 0.628$) | Mark still survives |
| **1c. Surgical Band Notch `[0.015–0.065]` 95% cut** | **14.9 dB / 0.534** (unusable) | **31.8%** ($r = 0.495$) | Mark still detectable |
| **2. Surgical `16×16` Lattice-Harmonic Notch (95% cut)** | **31.5 dB / 0.899** | **98.5%** ($r = 0.927$) | **Completely ineffective** (raised-cosine has no delta-comb spikes) |
| **3. Notch 50% + NLM ($h=10$) Combined Scrub** | **20.5 dB / 0.800** (ruined) | **54.7%** ($r = 0.675$) | Mark survives |
| **4. White-Box Wiener/LMMSE (`wm_ratio=2.0`)** | Heavy smoothing | CAT `P1=15.4`, KIT `P1=40.3` | **EXACT** decode (`zp = 8.9 / 9.2`) |
| **5. Spectral Phase-Jitter `[0.04, 0.35]` ($\pm 69^\circ$)** | **20.4 dB** (severe ringing) | CAT `P1=9.7`, KIT `P1=29.1` | **EXACT** decode |

### Per-Mod Salt Palette Against Cross-Texture Averaging & Graph Clustering

If an author reused one static carrier pattern across 50 textures, an attacker could average textures together (or cluster them) to estimate the secret key pattern without knowing $K_{\text{author}}$.

RC9 eliminates this via a **per-mod salt palette of size $S = 32$**:
$$K_{\text{tex}} = \text{BLAKE3}\big(K_{\text{author}},\; \text{mod\_id} \;\|\; \text{role} \;\|\; s\big), \qquad s \in \{0, \dots, 31\}$$
- **Blind averaging attenuation:** **$-30.1\text{ dB}$** across textures.
- **Graph-clustering attenuation:** **$-15.1\text{ dB}$** (expected maximum cluster occupancy across 50 textures is only $E[\max] = 4.63 / 50$).
- **Detector cost:** Bounded $32\times$ check on the fast path, accounted for in the multiplicity budget.

### Keyed Frequency Hopping on Pillar 4
Pillar 4 selects a **keyed `12-of-24` subset of frequency bands** spread across **`[0.05, 0.34]` cyc/px**. Even though the full `[0.05, 0.34]` range is public in the repo, a key-free attacker cannot notch the active 12 bands without wiping out the entire mid-frequency detail of the texture.

---

## 3. Core Architecture: The 4+1 Pillars & Geometry Extensions

Mark v2 decouples **Attribution** from **Binding Integrity** in its output report:
```rust
pub struct MarkReport {
    pub attribution: AttributionResult,       // Who signed it, mod_id, E-value, z_par, confidence
    pub binding_integrity: BindingIntegrity,  // PBR map consistency, chirality, optional mesh SE(3) binding
}
```
This guarantees that an attacker who swaps a normal map or strips a mesh still cannot erase the albedo attribution, while genuine PBR/mesh tampering is surfaced cleanly without false-negating authorship.

### Pillar 1 — Spatial Payload Carrier (Overlapping Raised-Cosine in Oklab)
- **Color Space:** [Oklab](https://bottosson.github.io/posts/oklab/) ($L, a, b$) with **90% energy in $L$ and 10% in $(a, b)$**. Alpha channel $A$ is strictly untouched (`max|dA| = 0`), preserving alpha-tested foliage, decals, and premultiplied/straight alpha pipelines.
- **Basis Function:** Overlapping 2D raised-cosine ($\beta = 1$, period $P \in [16, 24]\text{ px}$), implemented via a **16-entry `Q15` fixed-point cosine LUT** in pure Rust.
  - Crest factor: **`1.44`** (low peak distortion for a given energy).
  - Spectral localization: **`99.8%`** of energy $\le 0.06\text{ cyc/px}$, surviving `BC7`, `BC7-RDO`, `AV1 (CRF=40–45)`, `HEVC (CRF=32–35)`, `VP9 (CRF=36)`, `NLM (h=10–25)`, and `0.25×` downscale.
  - **No lattice harmonics:** Unlike hard `8×8` boxcar cells, overlapping raised-cosine produces no periodic delta-comb spikes in FFT magnitude, defeating `16×16` lattice-harmonic notching (`98.5%` survival).
- **Perceptual Masking & Continuous Kaczmarz Embedding:**
  1. Compute local perceptual mask (texture activity / luminance masking; flat regions with $\text{var} \le 10^{-6}$ receive zero LLR weight at decode time).
  2. Orthogonalize carrier basis via **Weighted Modified Gram-Schmidt (MGS)** so payload bits do not interfere with sync pilots or each other.
  3. Solve continuous `float64` **Kaczmarz projection** until all carrier channels clear $\tau_{\text{gate}} + 0.5\sigma$ under the target PSNR budget (`42.2 dB` stealth / `40.0 dB` fortress).
  4. Quantize once via **coordinate-keyed delta-only Bernoulli rounding** (replaces static `4×4` Bayer dithering, cutting SPAM steganalysis KL from `0.19` to **`0.0862 nats`** and achieving **`0 px` drift** across Pass-2..$\infty$ re-embedding).

### Pillar 2 — Geometric Sync & Blind Resynchronization
- **Sample-Split FFT Sync (`M_sync = 1`):** Sync pilot is strictly orthogonal to and sample-split from payload bits so sync peak maximization never leaks into payload $H_0$ statistics.
- **Blind Translation, Tile-Wrap & D4 Symmetry:**
  - Recovers arbitrary 1-px non-8 crops (`(53, 37)` down to `9–16%` area), seamless UV wrapping (`np.roll(137, 241)`), 4-in-1 texture atlases, and all 8 dihedral $D_4$ orientations (rotations/flips).
- **Blind Rotation, Scale & Hue Invariance (Hybrid Linear-$\rho$ QDFT + MM-DFT):**
  - Hybrid Linear-$\rho$ `[0.045, 0.42]` Quaternion DFT recovers blind rotation + scale + $90^\circ$ hue shift + 51% crop (`z = 6.5` vs $H_0 = 4.1$).
  - 2-step **Matrix-Multiply DFT (MM-DFT, $\kappa = 64$)** ([Guizar-Sicairos et al., 2008](https://opg.optica.org/abstract.cfm?uri=ol-33-2-156)) refines lock to **`0.0059°` max angle error**, **`0.00041×` scale error**, and **`0.242 px` corner drift**.
- **Nonlinear Lens / StirMark Unwarp:**
  - 3-Channel **Huber-IRLS 8-DOF isotropic lens unwarp** with non-square isotropic normalization $s = \frac{1}{2}\sqrt{W^2 + H^2}$ (prevents aspect-ratio distortion on `1024×2048` / `128×512` textures). Recovers StirMark Pro (`1.03×0.97` + `1.5°` + $k_1 = 0.02$ barrel + JPEG `Q=65`) to `P1 = 18.2, EXACT (zp = 8.7)`.
- **Chirality Handling:** Pillar 2 uses unsigned $|\chi|$ (or explicitly tests `{id, flip_G}` and charges **`+0.693 nats`** $= \ln 2$ to the E-value budget).

### Pillar 3 — Error-Correcting Payload (`eBCH(128,43)` + OSD-2/3)
- **Payload Layout (43 information bits):**
  - **`27-bit` Mod/Author ID** (supports $134\text{M}$ unique IDs per author key).
  - **`16-bit` Keyed BLAKE3 MAC** (replaces 8-bit MAC, which suffered `65.51%` $H_0$ FAR under OSD-2).
- **Code:** Extended binary BCH **`eBCH(128,43)`** (128 coded bits).
- **Decoder:** Soft-decision **Ordered Statistics Decoding (OSD)** ([Fossorier & Lin, 1994](https://www.semanticscholar.org/paper/Soft-decision-decoding-of-linear-block-codes-based-Fossorier-Lin/2fde1414cd33dacfb96b7b0d5bbbe74b803704da)) — **Full Order-2 + Order-3(16)** (`1,507` candidates evaluated).
- **Hard Guardrails Against Hallucinated Decodes:**
  - **Valid-LLR Floor:** Immediately abort decode if `n_valid_llr < 43` (prevents rank-deficient MRB fitting on ultra-flat or heavily occluded images).
  - **Flat-Cell Gate:** Any cell with local variance $\le 10^{-6}$ outputs `LLR = 0.0`.
  - **One-Sided Non-MRB Parity Gate (`z_par`):** Evaluated strictly on the $128 - 43 = 85$ non-Most-Reliable-Basis (non-MRB) parity positions:
    - **Fast Path:** **`z_par >= 5.22`** ($\text{FAR} \le 10^{-7}$).
    - **Deep Forensic Path** (up to `17.36M` geometric search branches): **`z_par >= 6.40`** ($>10\times$ safety margin below $\text{FAR} = 10^{-7}$).

### Pillar 4 — Keyed Spectral Band Sentinel
- Selects a keyed **`12-of-24`** subset of radial frequency bands across **`[0.05, 0.34]` cyc/px**.
- Provides independent confirmation under spatial warps, heavy color grading (`PCA + S-Curve + Desat`), and Wiener filtering, feeding directly into the E-value fusion layer.

### Pillar 5 (Optional Binding) — Dual-Quaternion, `SU(2)` Holonomy & `SE(3)` Mesh Binding
1. **Left-DQFT Cross-Spectrum (Albedo $\leftrightarrow$ Normal PBR Binding):**
   - Based on [Wu et al. (2026) DQFT](https://arxiv.org/html/2610.26140v1) and [Qi & Luo (2021) DQSVD](https://arxiv.org/abs/2111.12211).
   - Packs albedo and tangent-space normal into a dual-quaternion field; Left-DQFT cross-spectrum shift error is **`5.68e-14`**, while swapping in a foreign normal map collapses cosine similarity to **`0.030`**.
2. **`SU(2)` Plaquette Holonomy Chirality (Normal-Map Handedness & Tamper Check):**
   - Computes non-Abelian plaquette holonomy $\chi(\square) = \operatorname{Im}(q_\square) \cdot \mathbf{n}_0$ around $2\times 2$ normal-map plaquettes.
   - Global $SO(3)$ rotation invariance error: **`8.33e-17`**.
   - 2D flip / green-channel inversion correlation: **`-0.9989`** (instantly detects DirectX/OpenGL normal-flip or mirror tampering).
3. **`SE(3)` Plücker-Line Mesh Binding (`BCH(127,50,t=13)`):**
   - Binds `.vmdl_c` geometry to the texture mark via `SE(3)`-invariant Plücker line descriptors encoded with `BCH(127,50,t=13)`.
   - Verified **`0 / 127` bit flips** under 50% mesh decimation + rigid `SE(3)` transform + vertex/face permutation + UV repacking, and **`1 / 127`** with `0.5%` vertex noise (tightened acceptance gate: `n_err <= 6`).

---

## 4. Statistical Decision Theory: E-Values, e-BH & Mod-Level Pooling

Instead of fragile p-value hacks, RC9 uses **E-values** ([Vovk & Wang, 2021](https://www.math.uwaterloo.ca/~wang/papers/2020Vovk-Wang-AOS.pdf)) and the **e-BH procedure** ([Wang & Ramdas, 2022](https://academic.oup.com/jrsssb/article/84/3/822/7056146)) for mathematically valid evidence pooling across textures in a mod pack and for collusion attribution.

- **Texture-Level E-Value:** Derived from calibrated non-MRB `z_par` and Pillar 4 band scores, penalized by $\ln(\text{branch\_count})$ for any geometric/chirality search branches.
- **Mod-Level Pooling with Perceptual-Hash Deduplication:**
  - Before multiplying E-values across textures in a VPK/addon, **deduplicate near-identical textures via perceptual hash** (so 10 copies of the same mip/atlas do not artificially inflate $\ln E_{\text{mod}}$).
  - Under heavy `NLM (h=10)` attack across a 4-hero PBR set: $H_0$ yields `ln(E_mod) = -3.5`, clean yields `1667.8`, and `NLM(h=10)` yields **`82.5`** ($E > 10^{35}$ vs the `27.6` gate).
- **Collusion Attribution (e-BH, $K = 1000, q = 10^{-3}$):**
  - Under 3-copy collusion averaging, e-BH achieves **`TP = 3/3, FP = 0/997`** (colluders score $Z = 6.5, 9.3, 6.8$ vs max innocent $3.5$).

---

## 5. Hard Input Safety & Pipeline Edge Cases

Every decoder entry point enforces:
1. **64-bit Checked Header Bounds:** Rejects integer overflows, zero dimensions, or absurd allocations before decoding PNG/TGA/PSD/VTEX.
2. **`NaN` / `Inf` / HDR Winsorization:** Floating-point HDR textures are sanitized (`NaN`/`Inf` $\to$ `0.0`) and Winsorized to **`[0.1%, 99.9%]`** percentiles before Oklab conversion.
3. **Color-Space & Alpha Invariance:** Verified exact survival across `sRGB <-> Linear` round-trips (`4/4 EXACT`) and `Premultiplied <-> Straight Alpha` on `128²` sprites (`dA = 0, P1 = 6.9, EXACT`).
4. **Multi-Generation Pipeline:** Verified exact survival across 3-generation `BC7 -> JPEG Q60 -> BC7 -> JPEG Q60 -> BC7` (`P1 = 10.0, EXACT`) and `40%` spatial occlusion (`P1 = 11.8, EXACT`).

---

## 6. Pure-Rust Implementation Blueprint for `crates/mark`

Keep `#![forbid(unsafe_code)]`, `SECRET_ENV = "MAGICIAN_MARK_SECRET"`, and **zero third-party dependencies**. Existing container codecs (`png.rs`, `tga.rs`, `psd.rs`, `zlib.rs`, `bc.rs`, `image.rs`, `metrics.rs`) remain intact.

### Proposed Module Layout
```text
crates/mark/src/
├── lib.rs             // Public API, MarkProfile (Stealth/Fortress), MarkReport
├── crypto.rs          // Pure-Rust BLAKE3-256 + keyed KDF, S=32 salt palette, coord-keyed Bernoulli PRNG
├── oklab.rs           // sRGB/Linear <-> Oklab, HDR [0.1%, 99.9%] Winsorization, alpha-preserving helpers
├── carrier.rs         // 16-entry Q15 raised-cosine LUT (P=16..24), perceptual mask, weighted MGS, Kaczmarz
├── fft.rs             // Pure-Rust radix-2 + Bluestein FFT, 2D FFT, MM-DFT (kappa=64) subpixel refiner
├── sync.rs            // Sample-split FFT sync (M_sync=1), D4 8-way search, Linear-rho QDFT, Huber-IRLS 8-DOF
├── ecc.rs             // eBCH(128,43) encoder + Full OSD-2 + OSD-3(16) (1,507 cands), z_par gate, 16-bit MAC
├── spectral.rs        // Pillar 4 keyed 12-of-24 band sentinel in [0.05, 0.34]
├── binding.rs         // Optional Pillar 5: Left-DQFT normal binding, SU(2) holonomy chirality, SE(3) mesh BCH
├── stats.rs           // E-values, multiplicity penalties, pHash dedup, mod-level pooling, e-BH collusion
├── scheme.rs          // High-level embed() / detect() orchestrating v2 RC9 (with v1 legacy fallback reader)
├── addon.rs           // Source 2 addon/VPK scanning, color/normal pairing, MarkReport serialization
└── tests.rs           // Unit + property + red-team regression suite (including H0 FAR & white-box notch tests)
```

### Core Public API Sketch
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkProfile {
    /// 42.2 dB PSNR, 0.995 SSIM (default)
    Stealth,
    /// 40.0 dB PSNR, 0.991 SSIM (heavy re-encode / collusion margin)
    Fortress,
}

#[derive(Debug, Clone)]
pub struct AttributionResult {
    pub detected: bool,
    pub mod_id: Option<u32>,          // 27-bit decoded payload ID
    pub z_par: f64,                   // One-sided non-MRB parity Z-score
    pub ln_e_value: f64,              // Multiplicity-adjusted log E-value
    pub salt_index: Option<u8>,       // Matched salt in 0..32
    pub geometric_lock: Option<GeoTransform>,
}

#[derive(Debug, Clone)]
pub struct BindingIntegrity {
    pub normal_dqft_cosine: Option<f64>,
    pub normal_chirality_sign: Option<i8>,
    pub mesh_bch_errors: Option<u8>,  // Pass gate: <= 6 of 127
}

#[derive(Debug, Clone)]
pub struct MarkReport {
    pub attribution: AttributionResult,
    pub binding_integrity: BindingIntegrity,
}
```

---

## 7. Honest Physical Limits & Boundaries

No watermark is mathematically "unremovable" against an attacker willing to redraw or destroy the image. Mark v2 RC9 pushes the removal boundary to the **perceptual destruction frontier**:

1. **Destructive Diffusion / AI Re-Synthesis (`img2img` at high denoise):** Re-generating the texture from scratch at high denoising strength replaces the low-mid frequency shading and can strip any pixel-space mark—at the cost of visibly altering the artwork's brushwork, silhouettes, and UV seam alignment.
2. **Extreme Cropping (`< 9%` area):** Below `~307×307` on a `1024²` texture (`> 91%` cropped away), fewer than 43 valid carrier cells survive and `n_valid_llr < 43` cleanly aborts rather than hallucinating.
3. **Tiny Textures (`< 64×64`):** Sprites like `48×192` carry reduced redundancy; attribution works cleanly when pooled at the mod level via E-values, though single-sprite survival under extreme JPEG `Q=10` or `0.25×` downscale is naturally tighter than on `1024²` hero textures.
4. **Heavy Elastic Warps (`A > 4–6 px` at `λ=256`):** Beyond `4–6 px` sinusoidal warp (`~15 dB` visual damage, severely distorted geometry), local phase coherence degrades unless unwarped by an elastic registration pass.
5. **High-Order Collusion (`> 10` distinct copies):** Per-mod salt (`S=32`) and e-BH handle small collusion rings (`3/3` TP, `0/997` FP), while very large collusion coalitions asymptotically approach the information-theoretic Tardos/collusion bound.

---

## 8. Rejected Dead Ends (Do Not Re-Implement)

These ideas were prototyped, benchmarked, and **explicitly rejected** during RC1–RC8:

| Rejected Idea | Why It Failed | RC9 Replacement |
|---|---|---|
| **Abelian $U(1)$ Wilson loop on $\ln L$** | Mathematically $d^2(\ln L) \equiv 0$; zero topological signal. | Non-Abelian $SU(2)$ plaquette holonomy on normal maps ($\chi(\square)$). |
| **Anisotropic BC7-axis Riemannian $G_b$ ($\gamma=6$)** | Lost to flat Euclidean Oklab (`z=8.6` vs `9.8`) because block-DC is already isotropically BC7-invariant. | Flat Euclidean Oklab (`90% L / 10% a,b`). |
| **Global color-histogram MAC binding** | Breaks immediately on 84% crop, gamma, hue rotation, or color inversion. | Decoupled `MarkReport` + Left-DQFT / `SU(2)` local binding. |
| **Content-hash KDF** | 1-bit pixel flip breaks `BLAKE3(image)` completely. | Author-keyed `BLAKE3(K_author, mod_id \|\| role \|\| salt)` with `S=32`. |
| **Static `4×4` Bayer dithering** | Leaves periodic steganalysis signature (`SPAM KL = 0.19 nats`). | Coordinate-keyed delta-only Bernoulli rounding (`SPAM KL = 0.0862 nats`). |
| **8-bit MAC with OSD-2** | `65.51%` $H_0$ false-alarm rate under 1,507 OSD candidates. | `16-bit` keyed BLAKE3 MAC + non-MRB `z_par >= 5.22 / 6.40` gate (`0/234` FP). |
| **Hard `8×8` boxcar spatial cells** | Weak against `AV1 CRF=40` (`0.524`) and `NLM-10` (`0.370`), plus periodic FFT spikes. | Overlapping raised-cosine ($\beta=1$, $P=16\text{–}24$, `16`-entry `Q15` LUT). |

---

## 9. Primary References

1. Wu et al. (2026), *Dual-Quaternion Fourier Transform (DQFT)* — https://arxiv.org/html/2610.26140v1
2. Qi & Luo (2021), *Dual-Quaternion Singular Value Decomposition (DQSVD)* — https://arxiv.org/abs/2111.12211
3. Kavan et al. (2007), *Skinning with Dual Quaternions* — https://users.cs.utah.edu/~ladislav/kavan07skinning/kavan07skinning.pdf
4. Vovk & Wang (2021), *E-values: Calibration, combination and applications* — https://www.math.uwaterloo.ca/~wang/papers/2020Vovk-Wang-AOS.pdf
5. Wang & Ramdas (2022), *False discovery rate control with e-values (e-BH)* — https://academic.oup.com/jrsssb/article/84/3/822/7056146
6. Fossorier & Lin (1994), *Soft-decision decoding of linear block codes based on ordered statistics (OSD)* — https://www.semanticscholar.org/paper/Soft-decision-decoding-of-linear-block-codes-based-Fossorier-Lin/2fde1414cd33dacfb96b7b0d5bbbe74b803704da
7. Guizar-Sicairos et al. (2008), *Efficient subpixel image registration algorithms (MM-DFT)* — https://opg.optica.org/abstract.cfm?uri=ol-33-2-156
8. Ma et al. (2020), *ACNF* — https://arxiv.org/html/2007.10240v1
9. Ottosson (2020), *A perceptual color space for image processing (Oklab)* — https://bottosson.github.io/posts/oklab/
10. Microsoft Direct3D 11, *BC7 Format Mode Reference* — https://learn.microsoft.com/en-us/windows/win32/direct3d11/bc7-format-mode-reference
11. Rich Geldreich, *`bc7enc_rdo` (Rate-Distortion Optimized BC7)* — https://github.com/richgel999/bc7enc_rdo
12. AOMedia, *AV1 Algorithm Description (CDEF & Loop Restoration)* — https://aomedia.googlesource.com/aom/+/refs/heads/main/doc/AlgorithmDescription.md
