# Mark v2 Benchmarks & Breaking-Point Reference

Companion to [mark-v2-architecture.md](mark-v2-architecture.md). Measurements below were run in compiled Rust (`--release`, `MarkProfile::Stealth` unless noted) on real Deadlock mod textures (`loops-viscous` and `maid-lash`) plus synthetic adversarial controls. Where a table records measurements from an earlier carrier configuration (such as periodic tiling or `P = 16` on `512²` before `select_adaptive` moved `512²` to `P = 8`), the configuration is noted explicitly.

## 1. Perceptual Quality, Latency & Codec Survival on Real Deadlock Assets

Measured on real Deadlock mod PNGs (`mark::png::read`, `--profile stealth`, `eBCH(128, 50)` + 24-bit role-bound MAC; `512²` assets in this baseline table used `P = 16` before `select_adaptive` moved `512²` to `RaisedCosine8`):

| Deadlock Asset | Dims | `P` | Embed (ms) | Fast `S=32` (ms) | Forensic `H_0` (ms) | PSNR (dB) | `ΔE_ok p99` | Clean | BC7 | BC3 | Pass-2 Diff |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|---:|
| `loops_gun_color.png` | `1024×1024` | 16 | 1474.2 | 319.5 | 3,076.0 | 42.77 | 1.767 | PASS (7.8) | PASS (7.7) | PASS (7.3) | 0 px |
| `loops_cereal_color.png` | `512×512` | 16 | 145.7 | 50.2 | 474.8 | 42.03 | 1.630 | PASS (8.4) | PASS (8.3) | PASS (8.3) | 0 px |
| `lace_doily_color.png` | `512×512` | 16 | 127.2 | 25.7 | 281.9 | 42.01 | 0.962 | PASS (8.8) | PASS (8.8) | PASS (8.8) | 0 px |
| `ribbon_rouge_color.png` | `128×512` | 4 | 94.6 | 31.0 | 284.0 | 42.02 | 1.252 | PASS (6.3) | PASS (6.0) | FAIL (0.0) | 0 px |
| `powder_puff_seq0.png` (soft alpha) | `256×256` | 4 | 6.8 | 6.6 | 51.4 | 52.00 | 1.002 | PASS (8.8) | PASS (8.1) | PASS (8.6) | 0 px |
| `rose_petal_seq0.png` (cutout) | `128×128` | 4 | 7.8 | 7.6 | 49.0 | 46.50 | 1.455 | PASS (8.2) | PASS (7.9) | PASS (7.7) | 0 px |
| `feather_plume_seq0.png` (tiny VFX) | `48×192` | 4 | 2.2 | 2.7 | 82.7 | 45.74 | 1.383 | PASS (8.6) | FAIL (0.0) | PASS (7.2) | 0 px |

- **Comparison with Mark v1 (`crates/mark/src/scheme.rs`)**: On 7 alpha/cutout textures from `deadlock-maid-lash`, v1 marks `0` cells because its `32 px` guard erases every cell near `A < 255`. Mark v2 decodes `lace_doily_rgba`, `powder_puff_seq0`, `rose_petal_seq0`, and `feather_plume_seq0` with `max|dA_src| == 0` and `0.0000%` BC7 cutout flips on solid-interior cutouts (via the conditional `4×4` mixed-alpha block guard, which drops `max|dA_bc7|` from `20` to `1`). On opaque textures, v2 improves SSIM by `+0.015` to `+0.036` over v1 and clamps near-black `ΔE_ok` spikes via `dark_luminance_gain`.
- **Single-texture capacity floor**: With `RaisedCosine4` and 7-pass Kaczmarz, single-texture decoding reaches down to `~3,962-4,096` opaque pixels (`rose_petal_seq0`, `feather_plume_seq0`, and `64×64` sprites); the hard physical floor sits between `2,025` and `4,096` opaque pixels.
- **Small-image forensic DoS bounds**: `15×17` finishes in `7.28 ms` and `64×64` finishes in `61.25 ms`.

## 2. White-Box Keyless Attacks & Aperiodic Lattice Defense

Periodic `16×16` macro-tiling (`T = 128/64/32`) fails under keyless white-box attacks: zeroing `1/T` FFT-comb bins (`1.56%-6.25%` of bins) or self-folding mod `T` erases a periodic carrier without the secret key or original image. Replacing periodic tiling with `AperiodicLattice` (independent keyed signs per `(cx, cy)` and independent bit permutations per macro-block) plus `RaisedCosine16Super2` on `>= 1024²` textures closes both attacks and resists keyless Non-Local Means denoising.

### Periodic Tiling vs. Aperiodic Lattice (`--release`, Stealth)

| Asset (`P`) | Keyless White-Box Attack | Periodic Tiling | Aperiodic Lattice (`z_par`) |
|---|---|---|---|
| `loops_gun_color` (`1024²`, `P=16`) | `1/T` FFT-comb zero | FAIL (`27.27 dB`) | SURVIVED (`5.99`) |
| `loops_gun_color` (`1024²`, `P=16`) | Self-fold mod `128` (`α=1.0`) | BREACHED (`37.21 dB`) | SURVIVED (`5.99`, image degraded to `27.19 dB`) |
| `loops_gun_color` (`1024²`, `P=16`) | `5×5` Wiener filter | SURVIVED (`8.25`) | SURVIVED (`8.36`) |
| `loops_cereal_color` (`512²`, `P=16`) | `1/T` FFT-comb zero | BREACHED (`32.15 dB`) | SURVIVED (`7.94`) |
| `loops_cereal_color` (`512²`, `P=16`) | Self-fold mod `128` (`α=1.0`) | BREACHED (`35.50 dB`) | SURVIVED (`7.94`) |
| `loops_cereal_color` (`512²`, `P=16`) | `5×5` Wiener filter | SURVIVED (`8.31`) | SURVIVED (`8.38`) |
| `lace_doily_color` (`512²`, `P=16`) | `1/T` FFT-comb zero | BREACHED (`54.08 dB`) | SURVIVED (`8.83`) |
| `lace_doily_color` (`512²`, `P=16`) | Self-fold mod `128` (`α=1.0`) | SURVIVED (`8.47`) | SURVIVED (`8.83`) |
| `ribbon_rouge_color` (`128×512`, `P=8`) | `1/T` FFT-comb zero | FAIL | SURVIVED (`6.05`) |
| `ribbon_rouge_color` (`128×512`, `P=8`) | Self-fold mod `64` (`α=1.0`) | BREACHED (`31.76 dB`) | SURVIVED (`6.05`) |

### `RaisedCosine16Super2` vs. NLM & White-Box Filters (`loops_gun_color`, `1024²`, `42.93 dB` Stealth)

| Attack | Result | `z_par` | `ln_e` |
|---|---|---:|---:|
| Clean (`Stealth`) | HIT | `7.73` | `+23.02` |
| Keyless NLM `h = 5` (`7, 21`) | HIT | `6.73` | `+15.84` |
| Keyless NLM `h = 10` (`7, 21`) | HIT | `6.94` | `+17.26` |
| Keyless `1/T` FFT-comb & self-fold (`T = 16`, `T = 32`) | 4/4 HIT | `6.77-7.85` | `+16.09..+23.88` |
| Keyless `3×3` & `5×5` local-variance Wiener (down to `31.81 dB`) | 100% HIT | `8.30-8.32` | `+27.39..+27.61` |

## 3. Geometric, Projective, Radial & Elastic Recovery (`--forensic`)

Measured in `MarkProfile::Stealth` (`PSNR = 42.18-44.16 dB`) on real Deadlock textures:

| Category | Tested Attacks | Result | `z_par` | `ln_e` |
|---|---|---|---:|---:|
| **Far-origin crops** | `loops_cat_normal` (`2048²`, `Super2`) `512×512` at `(1536, 1536)`; `loops_cat_color` (`2048²`) `1/16`-area `512²` UV-island crops; `loops_cereal` `512² -> 497×483 @(7, 11)` | HIT | `8.24-8.83` | `+6.84..+20.47` |
| **Continuous rotation & scale (RST)** | `2°..15°`, large angles (`11°, 37°, 63°, 97°, 127°, 185°`), scale `0.80×..1.05×`, compound `5° + 0.95×` and `15° + 0.85× + 25% crop` on `loops_gun` (`1024²`) and `loops_cereal` (`512²`) | 14/14 HIT | `6.13-8.30` (`< 0.09°` err) | `+7.85..+22.42` |
| **Handedness & anisotropic scale** | `flip_x + rot 11°`, `scale_x = 1.0, scale_y = 0.96`, `rot 5° + aniso scale_y = 0.96` on `gun` and `cereal` | 6/6 HIT | `7.69-8.60` | `+17.85..+24.91` |
| **In-place re-bake & theft pipeline** | `rot 7° + scale 0.92× + BC7`, `rot 5° + scale 0.96× + gamma 1.15 + BC7`, `rot 5° + JPEG Q50/Q60/Q75`, in-place `0.95×` on `sash_bow` (`1024×2048`), `lace_doily`, `enamel_fx` (`256²`) | ALL HIT | `7.19-8.82` | `+14.57..+26.72` |
| **Shear** | `2%` and `4%` horizontal shear (`gun` / `cereal`); `12%` shear + BC7 (`cereal_1024`) | ALL HIT | `5.85-8.12` | `+9.02..+23.76` |
| **8-DOF projective keystone** | `2%` and `4%` perspective keystone (`gun` `1024²`, `cereal` `512²`); `8%-12%` keystone (`cereal_1024`) | ALL HIT | `6.74-8.11` | `+11.40..+21.07` |
| **Radial lens distortion** | Barrel and pincushion `k1 = ±0.12` (`cereal_1024`), pincushion `k1 = -0.06` (`gun_1024`) | HIT | | |
| **Non-rigid elastic / Liquify (Tier-3e)** | Sinusoidal Liquify up to `20 px` (`gun_1024`, `cereal_1024`) and `24 px` (`pannacotta_512`), `16 px` (`cereal_512`) | HIT | | |
| **Compound & extreme signal** | Dual UV-repack (halves independently shifted and rotated `+8°/-12°`, `PSNR = 9.1 dB`), `scale 0.65× + rot 27° + BC7`, `scale 1.45× + rot 37° + BC7`, `rot 23° + 60% center crop + BC7`, `0.25× -> 4×` (2 mip drops) + BC7, `BC1`, `Gauss σ = 1.0-3.5`, `Median 3×3`, `Bilateral`, `Unsharp 1.5`, `JPEG Q30`, `4-bit` posterization, `NLM h = 25 + BC7`, mid-band FFT notch `[0.06..0.25]` (`90%` attenuation), `gamma 0.45 / 2.20`, grayscale, `R↔B` swap, `25%` occlusion, `2-copy` collusion | ALL HIT | `6.57-8.83` | `+12.5..+29.53` |

Cells left blank above denote pass/fail runs whose per-attack `z_par` / `ln_e` scalars were not logged individually in the sweep summary.

## 4. Statistical Calibration, Bindings & $H_0$ False-Positive Audits

- **Dependence-aware pooling**: On `deadlock-loops-viscous`, aHash deduplication misses correlated recolors (`fx_fur_dark` vs. `fx_fur_ginger`: `rho_sh = +0.4347`). Naive e-value multiplication inflates $\mathbb{E}[E_1 E_2]$ to `8.346` on animation frames and `1.55e+17` across 10 copies. Fixed-weight arithmetic mean (`combine_arbitrary_dependence_log_e`) keeps $\mathbb{E}[\bar{E}] \le 1$ under arbitrary dependence; `combine_salt_bucket_log_e` averages within each salt bucket before multiplying across distinct occupied salts.
- **24-bit MAC & Reed-Solomon pack MACs**: `eBCH(128, 50)` cuts raw OSD MAC collision probability by `253×` compared to a 16-bit MAC (`2.273%` to `0.00898%`) at `-0.30 dB` distance cost. Wrong-key and cross-role (6 roles) inputs yield `ln_e = 0.000` in forensic mode. `RS(8, 4)` (`70/70` 4-share subsets) and `RS(12, 8)` (4 erasures) recover exact pack MACs while rejecting tampered, duplicate, or `slot_idx == 0` shares.
- **$H_0$ false-positive audits**:
  - `370 / 370` real Deadlock unmarked textures in fast mode: `0` false positives (`mean(E) = 0.849`).
  - `23 / 23` real and synthetic controls in forensic mode, plus `30 / 30` adversarial synthetic $H_0$ textures (checkerboards, stripes, rings, zone plates, Voronoi, fBm, gradients, flat solids, halftones, 80%-transparent cutouts, wrong-key marks): `0` false positives (`z_par = 0.00`, `ln_e <= 0.00`).
  - `0 / 234` unmarked trials in prototype sweeps (`1.27%` Clopper-Pearson 95% upper bound; the `< 10^{-7}` FAR target rests on analytical `z_par >= 5.50 / 6.40` and 24-bit MAC calibration).
- **Cross-asset bindings**: Albedo-normal DQFT cosine drops from `0.90021` on an authentic pair to `0.78127` on a swapped normal map. `SE(3)` Plücker mesh binding produces `0` Hamming errors under rigid 3D rotation and translation vs. `29` errors on a tampered mesh.
- **Numerical safety**: `stats.rs` and `unwarp_*` functions handle empty, `NaN`, `±Inf`, zero-dimension, and extreme-coordinate inputs with zero panics and zero `NaN` outputs.

## 5. Breaking Thresholds & Physical Limits

- **Tiny `RaisedCosine4` sprites (`48×192`, `128²`)**: Break under `JPEG Q50`, `0.5×` downscaling, or BC7 mode 6 high-alpha-variance blocks (`feather_plume_seq0`) due to the Nyquist limit of a `4 px` carrier.
- **Extreme small-area crops on `Super2`**: A `350×350` (`11.7%` area) crop of high-contrast metallic `1024²` (`loops_gun`) leaves `~1.7` payload super-cells per bit; sync locks (`pilot_z = 6.23`), but payload `z_par` falls just below `5.50`. (`512×512` crops of `2048²` `Super2` textures pass at `z_par = 8.83`.)
- **Extreme highlight clipping**: Blowing out near-white textures (`1.2× + 15` on `lace_doily_color`) saturates pixels to `(255, 255, 255)`, leaving zero variance to carry signal.
- **Severe non-rigid warps & wideband erasure**: `Liquify 16-20 px` on sparse/low-texture `512²` (`milk_spill_512`), `Liquify >= 24 px` on `1024²`, wideband FFT notch `[0.025..0.25]` (`PSNR = 20.0 dB`), and `>= 50%` solid or noise repainting on `Super2` textures sit at or past the physical floor of `PSNR >= 42 dB` invisible watermarking.
