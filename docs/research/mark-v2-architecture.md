# Mark v2 Architecture & Cryptographic Specification

Mark v2 (`crates/mark/src/v2/`, crate `magician-mark`) is a deterministic, blind, low-visibility authorship watermarking engine for Source 2 colour textures. It compiles in pure safe Rust (`#![forbid(unsafe_code)]`, `overflow-checks = true` in release) with no third-party dependencies beyond `magician-resource`. For CLI usage and Source 2 material safety rules, see [docs/reference/mark.md](../reference/mark.md); for empirical survival and breaking-point measurements, see [mark-v2-benchmarks.md](mark-v2-benchmarks.md).

## 1. Threat Model

Because `worflor/magician` is open source, every algorithm parameter, carrier basis, and parity-check matrix is public. Security rests on `K_author`, derived via BLAKE3 `derive_key` from `MAGICIAN_MARK_SECRET` (which needs at least 128 bits of entropy, not a short passphrase).

| Property | Attacker Capability | Guarantee & Scope |
|---|---|---|
| **(A) Key recovery** | Full source and unlimited signed textures | Infeasible to recover `K_author` under the BLAKE3 PRF assumption when `MAGICIAN_MARK_SECRET` has $\ge 128$ bits of entropy. |
| **(B) Removal resistance** | (1) Single signed copy, no original<br>(2) Multiple signed copies from the same mod<br>(3) Known-original pair `(I_orig, I_signed)` | (1) Survives standard codecs, photometric grading, denoising, and geometric/elastic warps; a full redraw or high-denoise `img2img` replaces the texture itself.<br>(2) The 32-salt palette attenuates blind cross-texture averaging by `-30.1 dB`. Under clustering of `N = 50` textures, `E[max bucket] = 4.63 / 50` (`-10.3 dB` power vs. an unsalted 50-copy average, `+6.7 dB` SNR gain vs. 1 copy).<br>(3) Ship only the signed texture. With both `I_orig` and `I_signed`, `W = I_signed - I_orig` exposes the exact residual and attenuates other textures sharing salt `s`. |
| **(C) Forgery & copy attacks** | (1) Blind forgery (no signed examples)<br>(2) Copy attack (transplanting `W` onto another texture) | (1) Blocked by `K_tex` secrecy, the 24-bit role-bound MAC, and the `z_par` gate (analytical fast-path union bound `1.20e-10` Gaussian / `1.70e-9` Hoeffding).<br>(2) Extracting `W` requires `I_orig`. `payload_mac24` binds to `role`, blocking cross-role transplants; within a role, `K_tex` is independent of image content so the mark survives crops and warps. |
| **(D) Recipient fingerprinting** | Multi-copy collusion | Symmetric-key evidence for the author who holds `K_author`, with e-BH controlling false discovery rate across compared copies. Third-party proof that binds the author as well requires an asymmetric buyer-seller protocol. |

## 2. Module Layout (`crates/mark/src/v2/`)

`crates/mark/src/v2/` contains 11 implementation modules (plus `tests.rs`):

- **`crypto.rs`**: Spec-compliant BLAKE3-256 (`hash`, `keyed_hash`, `derive_key`, XOF), 32-salt key schedule (`derive_texture_key`, `derive_sync_key`, `derive_payload_key`), 24-bit role-bound `payload_mac24`, `pack_mac128`, `KeyedRng`, `mod_id_26` (FNV-1a over lowercased ASCII), and SplitMix64 delta-only `bernoulli_round_u8` (non-cryptographic dither that avoids Bayer periodicity).
- **`oklab.rs`**: Ottosson sRGB ↔ Linear ↔ OkLab transforms, checked 64-bit `validate_dimensions` (capped at 64M pixels), HDR `[0.1%, 99.9%]` `sanitize_hdr_rgb`, NaN-safe `dark_luminance_gain` (linear ramp `0.0` at $L \le 0.04$ to `1.0` at $L \ge 0.16$), and `delta_e_ok_stats` `(mean, p99, max)`.
- **`carrier.rs`**: Aperiodic coordinate-keyed raised-cosine lattice (`AperiodicLattice`), adaptive carrier selection (`select_adaptive`), `Q15` raised-cosine LUTs, 9×9 contrast masking (`CALM_FLOOR = 0.65`, `CALM_FULL = 0.03`), conditional 4×4 BC7 mixed-alpha block guard, informed per-bit Kaczmarz host-interference cancellation, `q25` inverse-variance cell whitening (`PooledCells::weigh`), and bit-exact source alpha preservation (`max|dA_src| == 0`).
- **`ecc.rs`**: Systematic extended binary BCH code `eBCH(128, 50)` ($GF(2^7)$, primitive polynomial $x^7 + x^3 + 1$, $d_{\text{des}} = 28$), Order-3(24) Ordered Statistics Decoding (`3,300` candidates), NaN/Inf/overflow-safe LLR rescaling (`n_valid_llr >= 50` abort floor), one-sided non-MRB `z_par` gates (`Z_PAR_FAST_GATE = 5.50`, `Z_PAR_FORENSIC_GATE = 6.40`), and `GF(2^8)` Reed-Solomon `rs_pack_share` / `rs_pack_reconstruct` for 64-bit (`k = 4`) and 128-bit (`k = 8`) pack MACs.
- **`fft.rs`**: Radix-2 Cooley-Tukey FFT, Bluestein arbitrary-length FFT, 2D FFT/IFFT, and 2-step MM-DFT sub-pixel registration (`kappa` capped to `1..=256`).
- **`sync.rs`**: Sample-split FFT synchronization, `ForensicD4Cache` (hoists all 8 `D4` orientations, OkLab conversion, high-pass filtering, and downsampled `<= 256 px` 2D FFTs once outside the 32-salt loop), `LinearCanvasCache` (zero-padded `512×512` linear-correlation FFT for arbitrary far-origin crops), `17×17` separable `q10` local-variance down-weighting, `apply_d4_rgba`, `roll_rgba`, and `estimate_shift_fft`.
- **`rst.rs`**: Keyed log-polar Fourier-Mellin RST synchronization (`RST_NUM_TONES = 16`, `RST_POWER_FRACTION = 0.13`, `256×256` Hann FFT, `7×7` CFAR log-magnitude whitening, `64×128` direct and $\theta$-mirrored log-polar FFTs), 2D anisotropic scale (`match_aniso_scale`), 4-DOF general affine (`refine_affine_2x2`), 6-DOF quadrant-Jacobian projective homography (`compute_quadrant_spectra`, `refine_projective_6dof`), and radial lens distortion (`refine_radial_k1`), with corresponding bilinear unwarps.
- **`elastic.rs`**: Non-rigid elastic / Liquify flow solver using a `6×6` grid of `64×64` Gaussian-aperture (`sigma = 16.0` ds-px) local FFT cross-correlators, a separable 2D Associative Ornstein-Uhlenbeck Markov-Field smoother (`ou_smooth_2d`, `ell = 1.8`, `prior_p = 0.04`), and a positive-Jacobian monotonicity guard (`unwarp_elastic_bilinear`).
- **`stats.rs`**: Calibrated 6-term Gaussian-mixture `z_to_log_evalue` ($\lambda \in \{1, 2, 3, 4, 6, 8\}$), `combine_arbitrary_dependence_log_e` (arithmetic mean), `combine_salt_bucket_log_e` (within-salt mean, cross-salt product), `e_bh_discoveries`, and diagnostic `ahash64`.
- **`binding.rs`**: Cross-asset bindings (`MarkReport::binding_integrity`): albedo-normal Complex Cross-Power Spectrum Magnitude (`dqft_albedo_normal_signature_encoded`), `SU(2)` plaquette normal holonomy chirality (`normal_holonomy_chirality_encoded`), and `SE(3)` Plücker-line `BCH(127, 50)` mesh binding (`mesh_se3_plucker_bits`, `mesh_binding_hamming_errors`).
- **`mod.rs`**: Top-level `embed` (with 0-pixel Pass-2 idempotency), multi-tier `detect` (Tier-1 fast path, Tier-2 hoisted `D4` and linear-canvas crop search, Tier-3 RST/aniso/affine/projective/radial/elastic forensic pipeline), and mod-level pooling (`pool_mod_arbitrary_dependence`, `pool_mod_salt_buckets`).

## 3. Carrier & Embedding Design

### 3.1 Aperiodic Raised-Cosine Lattice

Embedding operates in OkLab on $C = 0.90 L + 0.05 a + 0.05 b$. Rather than repeating a periodic macro-tile (which is vulnerable to keyless `1/T` FFT-comb zeroing and self-folding), `AperiodicLattice` derives an independent keyed sign for every absolute cell coordinate `(cx, cy)` and an independent `0..128` bit permutation for every `16×16` macro-block `(bx, by)`. Within each `16×16` super-cell block, even-parity cells (`(cx + cy) % 2 == 0`) carry the 128-bit payload and odd-parity cells carry the independent synchronization pilot.

`CarrierMode::select_adaptive(w, h, rgba)` picks the carrier period from image dimensions and opaque pixel count (`alpha >= 16`):

| Mode | Period $P$ | Stride | Super-cell | Selection Condition |
|---|---:|---:|---:|---|
| `RaisedCosine4` | 4 | 2 | 1×1 | $\min(W, H) < 128$ or `opaque_px < 24_576` |
| `RaisedCosine16Super2` | 16 | 8 | 2×2 | $\min(W, H) \ge 1024$ and `opaque_px >= 524_288` |
| `RaisedCosine16` | 16 | 8 | 1×1 | $\min(W, H) \ge 768$ and `opaque_px >= 393_216` |
| `RaisedCosine8` | 8 | 4 | 1×1 | All other sizes (including `512²`) |

`RaisedCosine24` (`P = 24`, `stride = 12`) also exists in the enum but is not chosen automatically. On `1024²` and larger textures, `RaisedCosine16Super2` groups `2×2` adjacent raised-cosine cells into a `24×24` flat-top plateau (`8×8` constant center), so keyless Non-Local Means denoising (`21×21` search window) reinforces same-sign neighbors while preserving the `radius = 16` high-pass filter and aperiodic spectrum.

### 3.2 Informed Embedding, Masking & Alpha Safety

- **Profiles**: `MarkProfile::Stealth` targets RMS `1.98` (8-bit scale); `MarkProfile::Fortress` targets RMS `2.55`.
- **Kaczmarz host-interference cancellation**: Runs 7 iterations for `RaisedCosine4` and `RaisedCosine16Super2` (5 for other modes), targeting per-bit LLR `1.65` (`Super2`), `1.45` (`RC4`), or `1.25` (others), with `pilot_ratio = 0.70` (`Super2`) or `0.85` (others) and an RMS cap of `0.98 * target_rms`.
- **Contrast masking & dark clamp**: A 9×9 local lightness-spread mask scales gain between `0.65` and `1.0` (`CALM_FLOOR` to `CALM_FULL = 0.03`). Near-black pixels are attenuated by `dark_luminance_gain` (`L < 0.16`).
- **Alpha protection**: Source alpha bytes are never altered (`max|dA_src| == 0`). Inside `carrier.rs`, `build_pixel_gain_mask` zeroes gain on mixed-alpha `4×4` blocks (`min_a != max_a`) whenever the image has at least `4,096` uniform-opaque pixels (`min_a == max_a && min_a >= 16`), preventing BC7 mode 6 RGB/A endpoint bleed on solid-interior cutouts while allowing soft-alpha sprites to embed. Separately, `addon.rs` builds a 32 px dilated edge guard mask for external `TextureTranslucency` and packed `TextureMetalness` maps.
- **RST pilot allocation**: On images with $\min(W, H) \ge 256$, `13%` of MSE power (`RST_POWER_FRACTION = 0.13`) is allocated to `16` keyed tones in `[0.12, 0.30]` cyc/px during the same continuous OkLab pass.
- **Detection cell whitening (`PooledCells::weigh`)**: For `Super2`, sub-cells are summed per super-cell before normalization to avoid autocorrelation inflation. Cell residuals are pre-clipped at `2.2×` median, weighted by $w_{\text{cell}} = 1 / (1 + v / s)$ where $s = \max(2 \cdot q_{25}(v), 10^{-5})$, post-clipped at `2.0×` median, and regularized with Empirical-Bayes variance `1.0 * mean_cell_sq`.

## 4. Cryptography, ECC & Statistical Calibration

- **Key hierarchy**: `K_author` is derived from `MAGICIAN_MARK_SECRET` with context `"magician mark v2 rc10 author key"`. Each texture selects one of `32` salts (`hash[0] % 32`) and derives separate subkeys for texture (`tex\0`), sync pilot (`sync-pilot-v2\0`), and payload (`payload-carrier-v2\0`).
- **Payload & MAC**: `eBCH(128, 50)` encodes 50 message bits: 26-bit `mod_id_26` and 24-bit role-bound `payload_mac24` (`ebch-mac24\0`). Soft-decision `OSD-3(24)` evaluates `3,300` candidate codewords (`1 + 50 + 1,225 + 2,024`).
- **Pack MACs**: `rs_pack_share` and `rs_pack_reconstruct` over `GF(2^8)` support 64-bit (`k = 4`) and 128-bit (`k = 8`) BLAKE3 pack MACs (`pack-mac128\0`), rejecting `slot_idx == 0`, duplicate slots, and inconsistent extra shares.
- **Decision gates**:
  - Fast path: `Z_PAR_FAST_GATE = 5.50`.
  - Forensic path: `Z_PAR_FORENSIC_GATE = 6.40` by default; `5.50` when `sync_z >= 8.0` or `pilot_z` clears the mode threshold (`6.0` for `Super2`, `7.5` otherwise); `4.75` on the primary forensic path when independent sample-split `sync_z >= 9.0` and `pilot_z >= 7.0` (recovering `1/16`-area `512²` crops of `2048²` textures).
- **E-value calibration & pooling**: `z_to_log_evalue` uses the uniform 6-point Gaussian mixture $\lambda \in \{1, 2, 3, 4, 6, 8\}$, which satisfies $\mathbb{E}_{H_0}[E(Z)] = 1.000000$ under $\mathcal{N}(0, 1)$ (verified by midpoint quadrature to `0.99999999975`). Multiplicity penalties are:
  - Tier-1 fast hit: $\ln(32) + \ln(3)$ (plus any fallback-mode penalty).
  - Tier-2 Pass A forensic hit: `penalty_forensic` $= \ln(32 \cdot 8 \cdot |\text{eligible\_modes}| \cdot 4)$.
  - Tier-2 Pass B linear-canvas crop hit: `penalty_forensic` $+ \ln(2)$.
  - Tier-3 geometric or elastic unwarp hit: `penalty_forensic` $+ \ln(24)$.
  - Unverified misses (fast or forensic): capped at $\ln E \le 0$.
  - Mod-level pooling defaults to `combine_arbitrary_dependence_log_e` (fixed-weight arithmetic mean, valid under arbitrary cross-texture dependence per Vovk & Wang 2021), with `combine_salt_bucket_log_e` available when distinct salt buckets can be treated as independent and `e_bh_discoveries` for pack-wide FDR control.

## 5. Multi-Tier Forensic Synchronization

1. **Tier-1 (Fast)**: Single-pass check across all 32 salts at canonical origin, with alternate-mode fallback when crops cross a size threshold.
2. **Tier-2 (Hoisted `D4` & Arbitrary Crops)**:
   - `ForensicD4Cache` computes all 8 `D4` orientations, OkLab projections, high-pass residuals, `17×17` separable `q10` local-variance down-weighting, and `<= 256 px` FFTs once outside the salt loop, followed by coarse-to-fine 1 px refinement.
   - `LinearCanvasCache` synthesizes downsampled sync pilots directly into a zero-padded `512×512` linear-correlation FFT (skipped on images `> 1024 px`), covering far-origin crops without straddling dead zones.
   - `GeoTransform` tracks `(pad_x, pad_y)` alongside `(sx, sy)` so padded in-place downscales test the padded-origin hypothesis directly on the hoisted residual without extra FFTs.
3. **Tier-3b (Log-Polar Fourier-Mellin RST & Handedness)**: Tiled `256×256` Hann FFT (with 1D strip tiling for narrow images `< 256 px`), `3.0×` median spatial pre-clipping, `7×7` 2D CFAR log-magnitude whitening, per-radius-ring normalization, and hoisted direct plus $\theta$-mirrored `64×128` log-polar FFTs recover arbitrary reflection, continuous rotation, and isotropic scale (`0.60×` to `1.66×`). `z_rst` only proposes a pose; attribution still requires post-unwarp spatial `sync_z`, `pilot_z`, `z_par`, and the 24-bit MAC.
4. **Tier-3c (Anisotropic Scale, General Affine & 8-DOF Projective)**:
   - `match_aniso_scale` searches `19×19` coarse `(sx, sy)` in `[0.82, 1.18]^2` with 2-stage refinement down to `0.001` directly on the hoisted CFAR spectrum.
   - `refine_affine_2x2` runs 4-stage coordinate ascent on $M = A^{-\top}$ from the isotropic RST lock, covering rotation, anisotropic scale, and shear in one bilinear unwarp.
   - `compute_quadrant_spectra` and `refine_projective_6dof` split `>= 512²` images into 4 quadrants and solve `(a00, a01, a10, a11, px_norm, py_norm)` via analytical `2×2` local Jacobian inversion $M_q = J_q(\Delta x_q, \Delta y_q)^{-\top}$ (coarse `7×7` seed plus 5-stage coordinate ascent down to `0.0005`). A second-pass residual affine refinement composes $A_{\text{new}} = A \cdot A_{\text{res}}$ and $p_{\text{new}} = A_{\text{res}}^{\top} p$ for a single projective unwarp, while `ForensicD4Cache` recovers the remaining 2 translation DOFs `(tx, ty)`.
5. **Tier-3d (Radial Distortion)**: `refine_radial_k1` searches barrel/pincushion `k1` over `[-0.14, 0.14]` with 3-stage refinement; when `score_radial >= rad_med * 2.0`, `min_k1` lowers to `0.004` with `[1×, 2×, 3.5×, 4.5×]` probes clamped to `[-0.16, 0.16]`.
6. **Tier-3e (Non-Rigid Elastic Flow)**: Active on `256 px <= W, H <= 1024 px`. Computes a `6×6` grid of `64×64` Gaussian-aperture (`sigma = 16.0` ds-px) local FFT correlations against the aperiodic sync pilot, weights locked tiles (`z >= 3.5`) by precision $p = (z - 3.0)^2$, and smooths via separable 2D Associative Ornstein-Uhlenbeck composition (`ou_smooth_2d`, `ell = 1.8`, `prior_p = 0.04`). Triggered only when a top-2 salt passes the excess-peak gate (`mean_z >= el_med + 0.22`, `n_locked >= 4`, `max_disp_px >= 1.5`). Iterates up to 4 anchored fixed-point refinement steps (always unwarping from the original image to avoid compounding blur), halting early when `res_flow.max_disp_px < 0.75` or `res_flow.n_locked < 4`. `unwarp_elastic_bilinear` enforces 3 passes of positive-Jacobian monotonicity (`lim = 0.70 * step`, displacement clamped to `[-48, 48] px`) and returns an identity clone on degenerate or non-finite inputs.

## 6. Operating Range & Known Constraints

- **Source alpha vs. BC7 alpha**: Embedding changes `0` source alpha bytes, and BC3 preserves `max|dA_bc3| == 0`. BC7 mode 6 jointly encodes RGBA endpoints, so colour changes near alpha edges can shift decoded BC7 alpha by `4-20` levels (`0.006%-0.098%` flips across `A = 128`) when the `4×4` mixed-alpha guard is inactive on soft-alpha sprites.
- **Tiny cutout sprites**: Assets with fewer than `~4,000` opaque pixels lack enough independent cells for single-texture 128-bit ECC decoding and contribute only through mod-level pooling.
- **Generative re-synthesis (`img2img` at high denoise)**: Regenerating shading and brushwork from scratch creates a new texture; no pixel-space watermark survives full re-synthesis.
- **Cross-platform bit-identity**: Integer BLAKE3 and `Q15` LUTs are bit-identical across architectures. `f64` transcendentals (`powf`, `cbrt`, `cos`, `sin`) in `oklab.rs` and `fft.rs` may differ by 1 ULP across `libm`/FMA targets.
- **Analytical vs. empirical FAR**: Small empirical $H_0$ suites bound the false-positive rate only at the `~1%` Clopper-Pearson level; the `< 10^{-7}` FAR target rests on analytical tail calibration (`z_par >= 5.50` / `6.40` plus the 24-bit BLAKE3 MAC).

## 7. References

1. Vovk & Wang (2021), *E-values: Calibration, combination and applications*: https://www.math.uwaterloo.ca/~wang/papers/2020Vovk-Wang-AOS.pdf
2. Wang & Ramdas (2022), *False discovery rate control with e-values (e-BH)*: https://academic.oup.com/jrsssb/article/84/3/822/7056146
3. Fossorier & Lin (1994), *Soft-decision decoding of linear block codes based on ordered statistics (OSD)*: https://www.semanticscholar.org/paper/Soft-decision-decoding-of-linear-block-codes-based-Fossorier-Lin/2fde1414cd33dacfb96b7b0d5bbbe74b803704da
4. Guizar-Sicairos et al. (2008), *Efficient subpixel image registration algorithms (MM-DFT)*: https://opg.optica.org/abstract.cfm?uri=ol-33-2-156
5. Ottosson (2020), *A perceptual color space for image processing (Oklab)*: https://bottosson.github.io/posts/oklab/
6. Wu et al. (2026), *Dual-Quaternion Fourier Transform (DQFT)*: https://arxiv.org/html/2610.26140v1
7. Microsoft Direct3D 11, *BC7 Format Mode Reference*: https://learn.microsoft.com/en-us/windows/win32/direct3d11/bc7-format-mode-reference
8. Official BLAKE3 Test Vectors: https://raw.githubusercontent.com/BLAKE3-team/BLAKE3/master/test_vectors/test_vectors.json
