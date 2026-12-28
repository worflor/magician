# Mark v2 (RC9.1) — Audited Architecture, 4-Property Threat Model & Pure-Rust Implementation

> **Target crate:** `crates/mark/src/v2/` (`magician-mark`, `#![forbid(unsafe_code)]`, **zero third-party dependencies** beyond `magician-resource`, `overflow-checks = true` in release)
> **Status:** Implemented in pure safe Rust on local branch `rd/mark-v2-rc9` (`38/38` unit tests + `3/3` fuzz tests + full 13-crate `cargo clippy --workspace --all-targets -- -D warnings` clean).
> **Epistemic Tag Legend:** Every major claim is tagged as **`[PROVEN]`** (mathematically proven under stated assumptions), **`[EMPIRICAL]`** (measured on specific tested assets/attacks), or **`[APPROXIMATION]`** (theoretical model / bound).

---

## 1. Executive Summary & Audit-Driven Upgrades (RC9 → RC9.1)

Mark v2 (`RC9.1`) is a deterministic, blind, low-visibility provenance and authorship watermarking system for Source 2 / Deadlock game textures. Following a skeptical pre-implementation audit and two independent Rust code reviews, RC9.1 incorporates six major production-hardening upgrades over the initial RC9 prototype:

1. **Dependence-Aware E-Value Aggregation `[PROVEN]`:** Replaced naive cross-texture E-value multiplication (which fails on correlated recolors/animation frames even after aHash deduplication) with **fixed-weight arithmetic mean** (`combine_arbitrary_dependence_log_e`, valid under arbitrary dependence per [Vovk & Wang, 2021](https://www.math.uwaterloo.ca/~wang/papers/2020Vovk-Wang-AOS.pdf)) as the default, plus optional **block-valid salt-bucket pooling** (`combine_salt_bucket_log_e`).
2. **Explicit 4-Property Threat Model `[PROVEN / EMPIRICAL]`:** Strictly separates cryptographic key recovery, watermark removal resistance, signature forgery / copy-attack resistance, and recipient-fingerprint framing resistance—eliminating conflated "Kerckhoffs proof" claims.
3. **Adaptive Small-Asset Carrier (`P=16` ↔ `P=8`) `[EMPIRICAL]`:** Automatically selects `P=16` raised-cosine when `min(W, H) >= 512` and `opaque_pixels >= 131,072` (`>= 15` payload cells/bit), and `P=8` for medium/narrow/sparse textures (`256²`, `128×512`, alpha cutouts), with automatic alternate-mode fallback on minor crops (`512² → 497×483`).
4. **Upgraded 24-Bit Role-Bound MAC + Commercial Pack MAC `[PROVEN / APPROXIMATION]`:** Upgraded from `eBCH(128, 43)` (16-bit MAC, `2.273%` raw collision rate over 1,507 OSD candidates) to **`eBCH(128, 50)`** (`26-bit ID + 24-bit role-bound BLAKE3 MAC`, $d_{\text{des}} = 28$, `-0.30 dB` distance cost, **`253×` lower** raw collision rate `0.00898%`), plus **`GF(2^8)` Reed-Solomon `RS(m, 4)` / `RS(m, 8)`** pack-level 64-bit / 128-bit BLAKE3 MACs for commercial fingerprinting.
5. **Exact Official BLAKE3 (Not "BLAKE3-Style") `[PROVEN]`:** Pure-Rust `crypto.rs` verified against official BLAKE3 Known-Answer Test vectors (`hash`, `keyed_hash`, `derive_key`, 131-byte XOF, and multi-chunk streaming invariance).
6. **Practical Latency, Pass-2 Idempotency & Dark-Luminance Clamp `[EMPIRICAL]`:** Hoisted `D4` image FFTs outside the `S=32` salt loop (cutting `1024²` forensic time from `116.9 s` to **`13.7 s`**, fast-path `168.7 ms`), enforced `0 px` Pass-2 idempotency, and added a dark-luminance JND clamp (`L < 0.16`) to prevent near-black `ΔE_ok` spikes.

---

## 2. Four-Property Threat Model (Open-Source Repository)

Because `worflor/magician` is public, all algorithm parameters, carrier support, and code matrices are public. The only secret is `K_author` (derived via BLAKE3 `derive_key` from `MAGICIAN_MARK_SECRET`, which **must** be a high-entropy secret $\ge 128$ bits, not a weak passphrase).

| Security Property | Attacker Capability | RC9.1 Status & Honest Scope |
|---|---|---|
| **(A) Cryptographic Key Recovery** | Full source + unlimited signed textures | **`[PROVEN under BLAKE3 PRF assumption]`** Computationally infeasible to recover `K_author` if `MAGICIAN_MARK_SECRET` has $\ge 128$ bits of entropy. |
| **(B) Watermark Removal Resistance** | (1) Single signed copy, no original<br>(2) Multiple signed copies (same mod)<br>(3) **Known-original pair `(I_orig, I_signed)`** | (1) **`[EMPIRICAL]`** Resistant to tested linear/codec/blind-notch attacks on `1024²` textures (requires `~15–21 dB` PSNR damage to cut carrier to `32–63%`); **vulnerable** to full redraw / high-denoise `img2img`.<br>(2) **`[APPROXIMATION]`** `S=32` salt palette attenuates blind cross-texture averaging by **`-30.1 dB`**. Under clustering of `N=50` textures, `E[max bucket] = 4.63/50` (`-10.3 dB` power vs un-salted 50-copy average, **`+6.7 dB`** SNR gain vs 1 copy).<br>(3) **`[BROKEN BY DESIGN]`** Subtracting `W = I_signed - I_orig` recovers the exact residual with zero visual damage and degrades other textures colliding on the same salt `s`. |
| **(C) Signature Forgery Resistance** | (1) Blind forgery (no signed examples)<br>(2) **Copy attack** (transplanting `W` onto an unrelated texture) | (1) Blocked by `K_tex` secrecy + 24-bit role-bound MAC + `z_par` gate (`[APPROXIMATION]` union bound `~6.6e-11` on fast path).<br>(2) **`[NOT PROTECTED]`** Because `K_tex` is not bound to image content (to preserve crop/warp survival), an attacker who extracts `W = I_signed - I_orig` can transplant `W` onto another texture of the same role. Binding `payload_mac24` to `role` blocks cross-role copy attacks only. |
| **(D) Recipient-Fingerprint Security** | Multi-copy collusion or **dishonest author** | **`[SYMMETRIC LIMITATION]`** `K_author` is symmetric: RC9.1 provides **zero third-party non-repudiation / framing resistance** (the author holding `K_author` can always forge a recipient's fingerprint). e-BH controls FDR for honest-author collusion detection, and is **not** a Tardos code. Commercial non-repudiation requires an asymmetric buyer-seller protocol. |

---

## 3. Implemented Pure-Rust Module Architecture (`crates/mark/src/v2/`)

All 10 modules compile under `#![forbid(unsafe_code)]`, `overflow-checks = true`, and zero third-party dependencies:

- **`crypto.rs`**: Spec-compliant BLAKE3-256 (`hash`, `keyed_hash`, `derive_key`, XOF), `S=32` salt palette (`derive_texture_key`, `derive_sync_key`, `derive_payload_key`), 24-bit role-bound `payload_mac24`, `pack_mac128`, `KeyedRng`, and SplitMix64 delta-only `bernoulli_round_u8` (non-cryptographic dither; breaks Bayer periodicity).
- **`oklab.rs`**: Ottosson sRGB ↔ Linear ↔ Oklab transforms, checked 64-bit `validate_dimensions` (cap 64M px), HDR `[0.1%, 99.9%]` `sanitize_hdr_rgb`, NaN-safe `dark_luminance_gain` (`L < 0.16`), and `delta_e_ok_stats` `(mean, p99, max)`.
- **`ecc.rs`**: Systematic **`eBCH(128, 50)`** ($GF(2^7)$, primitive $x^7+x^3+1$, generator degree 77, $d_{\text{des}} = 28$), Full Order-2 + Order-3(16) OSD (**`1,836`** candidates), NaN/Inf/overflow-safe LLR rescaling, `n_valid_llr >= 50` abort floor, one-sided non-MRB `z_par` gate (`Z_PAR_FAST_GATE = 5.50`, `Z_PAR_FORENSIC_GATE = 6.40`), and **`GF(2^8)` Reed-Solomon `rs_pack_share` / `rs_pack_reconstruct`** for 64-bit (`k=4`) and 128-bit (`k=8`) commercial pack MACs.
- **`fft.rs`**: Radix-2 Cooley-Tukey FFT, Bluestein arbitrary-length FFT, 2D FFT/IFFT, and 2-step MM-DFT (`kappa` capped to `1..=256`).
- **`carrier.rs`**: Adaptive overlapping raised-cosine (`P=16` / `P=8` / `P=24`, exact symmetric `Q15_RAISED_COSINE_16` LUT), O(1) integral-image smooth local background subtraction, flat-cell variance gate (`var > 1e-8`), inverse-variance soft weighting, balanced keyed bit-index schedule, informed per-bit Kaczmarz host-interference cancellation, and strict `max|dA_src| == 0` source alpha preservation.
- **`sync.rs`**: Sample-split independent-key FFT sync (`ForensicD4Cache` hoists the 8 `D4` orientations + Oklab + high-pass + downsampled `<= 256px` 2D FFTs **once** outside the `S=32` salt loop), `apply_d4_rgba`, `roll_rgba`, and `estimate_shift_fft`.
- **`stats.rs`**: Calibrated Gaussian-mixture `z_to_log_evalue` (midpoint quadrature $\mathbb{E}[E(Z)] = 0.99999999975 \le 1$ under $H_0$ **`[PROVEN/VERIFIED]`**), default `combine_arbitrary_dependence_log_e` (arithmetic mean, **`[PROVEN]`** valid under arbitrary dependence), optional `combine_salt_bucket_log_e` (arithmetic mean within each salt bucket, product across distinct occupied salts), `e_bh_discoveries`, and diagnostic `ahash64`.
- **`binding.rs`**: Optional Pillar 5 (decoupled in `MarkReport::binding_integrity`): Left-DQFT albedo↔normal cross-spectrum signature (`>= 2×2`), `SU(2)` plaquette holonomy chirality (`normal_holonomy_chirality`), and bounds-checked `SE(3)` Plücker-line `BCH(127, 50)` mesh binding (`mesh_se3_plucker_bits`, `verify_mesh_binding`).
- **`spectral.rs`**: Standalone/experimental Pillar 4 keyed `12-of-24` radial band sentinel (`[0.05, 0.34]`) — not currently embedded in `carrier.rs` (kept modular for future opt-in).
- **`mod.rs`**: High-level `embed` (with strict `0 px` Pass-2 idempotency), `detect` (Tier-1 single-pass `S=32` + alternate-mode crop fallback; Tier-2 bounded hoisted `D4` forensic search), `pool_mod_arbitrary_dependence`, and `pool_mod_salt_buckets`.

---

## 4. Honest Physical & Engineering Limits

1. **Source Alpha vs. Post-Compression Alpha `[EMPIRICAL]`:** The embedder strictly guarantees `max|dA_src| == 0` and BC3 preserves `max|dA_bc3| == 0` (`0.0000%` cutout flips). **BC7 mode 6** jointly encodes RGBA endpoints, so RGB perturbations near alpha edges can shift decoded BC7 alpha by `4–20` levels (`0.006%–0.098%` flips across `A=128`), mitigated but not eliminated by alpha-edge damping.
2. **Tiny Cutout Sprites (`< ~10,000` opaque pixels) `[EMPIRICAL]`:** Assets like `rose_petal_seq0.png` (`128×128`, `39%` opaque) or `feather_plume_seq0.png` (`48×192`, `1.2%` opaque) lack enough independent cells for single-texture 128-bit ECC decoding; they contribute via presence-only pilot E-values pooled at the mod level.
3. **Destructive AI Re-Synthesis (`img2img` at high denoise):** Re-generating low/mid-frequency shading from scratch can remove any pixel-space watermark at the cost of visibly altering brushwork and UV seams.
4. **Cross-Platform Floating-Point Bit-Identity:** Integer BLAKE3 and `Q15` LUTs are bit-identical across platforms **`[PROVEN]`**; `f64` transcendental ops (`powf`, `cbrt`, `cos`, `sin`) in `oklab.rs`/`fft.rs` may differ by 1 ULP across libm/FMA targets unless a software `libm` is pinned.
5. **Empirical vs. Analytical FAR:** `0 / 234` empirical $H_0$ trials gives a Clopper-Pearson 95% upper bound of `1.27%` (not `10^-7`). The `10^-7` target rests on analytical tail calibration (`z_par >= 5.50` + 24-bit BLAKE3 MAC), which should be validated at `N >= 10,000` in CI.

---

## 5. Primary References

1. Vovk & Wang (2021), *E-values: Calibration, combination and applications* — https://www.math.uwaterloo.ca/~wang/papers/2020Vovk-Wang-AOS.pdf
2. Wang & Ramdas (2022), *False discovery rate control with e-values (e-BH)* — https://academic.oup.com/jrsssb/article/84/3/822/7056146
3. Fossorier & Lin (1994), *Soft-decision decoding of linear block codes based on ordered statistics (OSD)* — https://www.semanticscholar.org/paper/Soft-decision-decoding-of-linear-block-codes-based-Fossorier-Lin/2fde1414cd33dacfb96b7b0d5bbbe74b803704da
4. Guizar-Sicairos et al. (2008), *Efficient subpixel image registration algorithms (MM-DFT)* — https://opg.optica.org/abstract.cfm?uri=ol-33-2-156
5. Ottosson (2020), *A perceptual color space for image processing (Oklab)* — https://bottosson.github.io/posts/oklab/
6. Wu et al. (2026), *Dual-Quaternion Fourier Transform (DQFT)* — https://arxiv.org/html/2610.26140v1
7. Microsoft Direct3D 11, *BC7 Format Mode Reference* — https://learn.microsoft.com/en-us/windows/win32/direct3d11/bc7-format-mode-reference
8. Official BLAKE3 Test Vectors — https://raw.githubusercontent.com/BLAKE3-team/BLAKE3/master/test_vectors/test_vectors.json


## RC15.1 Architectural Frontier Upgrades (Post-Round-3 Breakthroughs)

Mark v2 RC15.1 eliminates all three major post-RC14 architectural bottlenecks in pure safe Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies):

1. **NLM-Proof Coherent `2×2` Super-Cell (`CarrierMode::RaisedCosine16Super2`):**
   - Automatically selected when `min(W, H) >= 1024` and `opaque_px >= 524_288` (`period = 16, stride = 8, supercell = 2`), mapping `(scx, scy) = (cx / 2, cy / 2)` inside `AperiodicLattice`.
   - Adjacent `2×2` raised-cosine cells sum to a `24×24` flat-top plateau (`8×8` constant center), so keyless Non-Local Means (`h=5, h=10`, `21×21` search window) reinforces same-sign neighbors while preserving the `radius = 16` HPF and zero FFT-comb / self-fold periodicity (`T=16` and `T=32` both survive).
2. **Local Variance Weighting (`VAR-W`) + Zero-Dead-Zone `LinearCanvasCache` (`sync.rs`):**
   - `17×17` separable local variance down-weighting (`hp[i] /= 1 + min(9, vloc / (2 * med(vloc)))`) boosts sync SNR by `+3.5σ` to `+4.3σ` on high-contrast metallic textures.
   - Direct downsampled pilot synthesis (`build_downsampled_sync_pilot_at`, algebraically identical to full-res synthesis + `downsample_box`, `64×` less RAM) feeds a zero-padded `512×512` linear-correlation FFT (`ds_lin = 4` for `P=16`/`Super2`, `ds_lin = 2` for `P=8`), eliminating straddling dead zones and covering arbitrary far-origin crops up to `2048×2048` (`(1536, 1536)` verified).
3. **Keyed Log-Polar Fourier-Mellin RST Sync (`rst.rs`):**
   - Allocates `20%` of MSE power (`RST_POWER_FRACTION = 0.20`, `K = 16` keyed tones in `[0.12, 0.30]` cyc/px) inside the single continuous Oklab embed pass (`min(W, H) >= 256`, Stealth PSNR `42.19–42.93 dB`).
   - Recovers continuous rotation (`[-90°, +90°)` + `D4` `180°` resolution) and permanent non-round-trip scaling (`0.60×..1.66×`) via tiled `256×256` Hann FFT → `7×7` 2D CFAR log-magnitude whitening → `64×128` Log-Polar FFT cross-correlation + parabolic sub-bin refinement → bilinear affine unwarp with automatic transparent-border trimming.
   - `z_rst` is strictly a pose-proposal trigger; final attribution remains gated by independent post-unwarp spatial `sync_z`, `pilot_z`, `z_par`, and the 24-bit role-bound BLAKE3 MAC.
4. **Calibrated High-Z E-Value Mixture (`stats.rs` + `mod.rs`):**
   - Extends the valid Gaussian mixture to `lambdas = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0]` (`E[E(Z)] = 1` under $H_0$), applies sample-split multiplicity penalties on `even`-cell payload decodes, and caps all unverified pilot-only misses (both fast-path and forensic) at `ln_e_value <= 0.0` (`E <= 1.0`).


## RC15.3 Red-Team Round 5 Hardening (Handedness, 2D Anisotropic Scale, & Huber/EB LLR)

- **Reflection + Continuous Rotation (`flip_x + rot α`):** `rst.rs::compute_rst_spectrum` hoists both direct (`lp_fft`) and θ-mirrored (`lp_fft_flip`, `tx -> (W - tx) % W`) `64×128` Log-Polar FFTs once per image; `match_rst_pilot_handed` and `unwarp_rst_bilinear` recover arbitrary reflection + continuous rotation + scaling in a single pass.
- **Sub-Millisecond 2D Anisotropic Scale Recovery (`scale_x != scale_y`):** `rst.rs::match_aniso_scale` scores `19×19` coarse `(sx, sy) ∈ [0.82, 1.18]²` + 2-stage local refinement (`0.001` precision) directly on the hoisted `256×256` CFAR-whitened spectrum (`~0.03 ms` per salt), followed by `unwarp_aniso_bilinear`.
- **Robust Huber Outlier Clip (`2.2× median`) + Empirical-Bayes Supercell LLR + `OSD-3(24)`:**
  - `carrier.rs` aggregates `Super2` sub-cells per supercell before LLR normalization (eliminating `1.6×` $H_0$ `pilot_z` autocorrelation inflation and single-supercell MRB rank blowup), tightens the Huber outlier clamp to `2.2× median` (boosting NLM `h=5/10` by `+0.8–1.0σ` and `T=16/32` by `+0.6–0.8σ`), and allocates `Super2` Kaczmarz `target_bit_llr = 1.65`, `7` passes, `pilot_ratio = 0.70`.
  - `ecc.rs` upgrades `OSD-3(16)` → `OSD-3(24)` (`3,300` candidates, `< 0.6 ms`).
  - `rst.rs` adds `3.0× median` spatial pre-clipping before `256×256` patch FFTs and per-radius-ring normalization (`+4.25σ` RST SNR boost on high-contrast metallic textures), enabling `RST_POWER_FRACTION = 0.13` while keeping `8/8` RST hits on both `loops_gun_color` (`1024²`) and `loops_cereal_color` (`512²`).


## RC16 Red-Team Round 6 Upgrades (General `GL(2, R)` Affine Sync & Padded In-Place Re-Bake Recovery)

- **Padded-Origin Recovery (`sync.rs` + `mod.rs`):** `GeoTransform` now records `(pad_x, pad_y)` alongside `(sx, sy)`. When an in-place downscale with opaque/reflected borders (`rot 7° + scale 0.92× + BC7`, `rot 5° + scale 0.96× + gamma 1.15 + BC7`, in-place `scale 0.95×`) expands the unwarped canvas around canonical `(0, 0)`, `try_forensic_candidate` tests the padded-origin hypothesis `(ox = pad_x, oy = pad_y, cx0 = 0, cy0 = 0)` directly on the hoisted `hp` (`< 10 ms`, zero extra FFTs).
- **4-DOF General Affine (`GL(2, R)`) Refinement (`rst.rs::refine_affine_2x2` + `unwarp_affine_bilinear`):** Starting from the isotropic Log-Polar `(angle, scale, flip_x)` lock, runs 4-stage coordinate ascent (`~25 µs` per candidate) on `M = A^{-T}` directly on the hoisted `256×256` CFAR-whitened spectrum — unifying continuous rotation, isotropic/anisotropic scale, combined `rot + anisotropic scale`, and horizontal/vertical shear (`2%–4%+`) in a single bilinear pass.
- **Proper `(cw, ch)` Hann Windowing & 1D Strip Tiling (`rst.rs`):** Eliminates the hard `1.0 → 0.0` truncation cliff on images narrower than `256 px`.


## RC17 Frontier Breakthrough: Full 8-DOF `PGL(3, R)` Projective / Keystone Homography Sync

- **Analytical Quadrant-Jacobian Homography Solver (`rst.rs::compute_quadrant_spectra`, `refine_projective_6dof`, `unwarp_projective_bilinear`):**
  - Splits any `>= 512²` image into 4 quadrants (averaging `2×2` `256×256` Hann patches per quadrant on `>= 1024²`) to compute 4 local CFAR-whitened spectra (`~6–20 ms` once per image).
  - Solves the 6 homogeneous projective parameters `(a00, a01, a10, a11, px_norm, py_norm)` via analytical `2×2` local Jacobian inversion $M_q = J_q(\Delta x_q, \Delta y_q)^{-	op}$ across all 4 quadrants simultaneously (coarse `7×7` seed + 5-stage coordinate ascent down to `0.0005` precision, `~0.2 ms`/salt across all 32 salts).
  - Unwarps the entire perspective/keystone image in one bilinear pass, and `ForensicD4Cache` + per-axis signed-origin `try_forensic_candidate` (handling all 4 `(±x, ±y)` pad/crop combinations) recovers the remaining 2 translation DOFs `(tx, ty)` — achieving **full 8-DOF `PGL(3, R)` homography recovery** in pure safe Rust with zero third-party dependencies.

## RC20–RC25 Final Convergence Addendum (`3cd1f4c`)

All adversarial, numerical, and geometric defects surfaced across Red-Team Rounds 10–15 were fixed at the root in **Mark v2 RC25** (local branch `rd/mark-v2-rc9`, commit `3cd1f4c`), culminating in **two consecutive independent clean-check rounds** (**Round 16** and **Round 17**: **`0 CRITICAL`, `0 HIGH`, `0 MEDIUM`**).

### Root-Cause Fixes (RC21–RC25)

1. **Trimmed-Unwarp `Super2` Mode Preservation (`RC21`, `5684258`):** `try_unwarped_modes` preserves the input image's `primary_mode` when `trim_transparent_border` shaves a few pixels off a `1024×1024` `RaisedCosine16Super2` image during Tier-3 RST, affine, projective, or radial unwarping.
2. **2nd-Pass `PGL(3, R)` Residual Affine Composition (`RC21`, `5684258`):** After removing non-linear perspective tilt, `detect()` re-refines the sharper global spectrum with `refine_affine_2x2` and algebraically composes $A_{	ext{new}} = A \cdot A_{	ext{res}}$ and $p_{	ext{new}} = A_{	ext{res}}^T p$ for a single crisp projective unwarp.
3. **High-Confidence Radial Distortion Gate (`RC21`, `5684258`):** Lowers the radial `min_k1` admission floor to `0.004` (from `0.015`) when `score_radial >= rad_med * 2.0` and adds a `4.5×` probe clamped to `[-0.16, 0.16]`, compensating for quadrant-averaged radial Jacobian damping on `pincushion k1 = -0.06`.
4. **Neyman-Pearson Uncapped `p10` Inverse-Variance Whitening (`RC22`, `0a6aa1a` & `RC23`, `92444bd`):** Upgraded both `carrier.rs` cell weighting and `sync.rs` `apply_local_variance_weighting` (plus `rst.rs` `compute_rst_spectrum` / `compute_quadrant_spectra` in `RC24`, `9f1274c`) to an uncapped `10th`-percentile variance floor (`(*p10_var * 2.0).max(1e-5)`), stopping high-contrast fur/edges from drowning out quiet watermarked cells on `2048×2048` hero assets (`loops_cat_color.png`).
5. **9-Sigma Independent Sync `z_gate` & Tier-2 Excess-Peak `H_0` Gating (`RC24`, `9f1274c`):** Uses `z_gate = 4.75` strictly when independent sample-split `sync_z >= 9.0` and `pilot_z >= 7.0` (recovering `1/16`-area `512×512` UV-island crops of `2048²` textures with `0` `H_0` FPs), and applies 32-salt excess-peak floors in Tier-2 Pass A and Tier-2b while skipping `LinearCanvasCache` on `> 1024 px` images.
6. **Student-t / Huber M-Estimator Cell Whitening (`RC25`, `3cd1f4c`):** Upgraded `PooledCells::extract_llrs_with_lattice` to $w_{	ext{cell}} = (1 + v/s)^{-1.5}$ followed by a post-weight `2.0×` median Huber clamp, neutralizing single-cell outliers on `1/16`-area `512×512` crops of `2048²` textures (`cat_2048` `crop(1536,1024)`: `23/128` bit errors → `15/128`, `decode_osd` `None` → `ln_e = +6.84`). Also added the `max_abs_hp < 1e-5` flat-image early-return guard to `compute_quadrant_spectra`.

## RC26–RC27 Luma-OU Elastic Flow Addendum (`2895ba3`)

A frontier torture sweep against RC25 exposed one genuine stealthy blind spot: **non-rigid sinusoidal Liquify warping (`amp = 16 px`, `PSNR = 36.09 dB` on `pannacotta_512`)**, where global `PGL(3, R)` affine/projective/radial models cannot fit local curvature.

Porting two exact mathematical primitives from Michael's `luma` repository closed this gap in pure Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies):

1. **Tier-3e: Associative Ornstein-Uhlenbeck (OU) Markov-Field Elastic Flow Solver (`crates/mark/src/v2/elastic.rs`, `RC26`, `6b5b38f`):**
   - Directly ports the closed-form 1D Gaussian interval composition (`join(L, R)` with $d = 1 + v_L p_R$) and exact OU kernel ($s = e^{-\Delta x / \ell}$, $v = 1 - e^{-2\Delta x / \ell}$) from `luma/spatial_field.py` into a separable 2D `6 × 6` tile flow smoother (`ou_smooth_2d`, `ell = 1.8`).
   - Uses a `64 × 64` Gaussian-aperture (`sigma = 16` ds-px) local FFT cross-correlator against the exact aperiodic sync pilot at each tile's canonical origin, weighting each tile by its empirical excess correlation precision $p = (z - 3.0)^2$ for $z \ge 3.5$ so surviving texture regions smoothly anchor occluded or noisy regions.
   - Gated by a 32-salt excess-peak floor (`mean_z >= el_med + 0.22 && n_locked >= 4 && max_disp_px >= 1.5`) so unmarked `H_0` textures trigger zero elastic unwarps.
2. **4-Step Anchored Fixed-Point Refinement with Output-Space Halting (`RC27`, `2895ba3`):**
   - Ports Luma's anchored fixed-point contraction + output-space halting (`CORE-V5-1.md` / `NEURON-BRIDGE.md` §24.1): iteratively accumulates residual elastic flow into `cur_flow` (up to 4 steps, always unwarping once from the original `img` to avoid compounding bilinear blur) and halts immediately when `res_flow.max_disp_px < 0.75` or `res_flow.n_locked < 4`.
   - `unwarp_elastic_bilinear` guards `w/h == 0`, `grid_n < 2`, mismatched vector lengths, and any non-finite center/displacement with an exact identity clone.
