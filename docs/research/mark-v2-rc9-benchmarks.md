# Mark v2 (RC9.1) — Audited Benchmarks, V1 Comparison & Real Rust Latency

> **Companion to:** `docs/research/mark-v2-rc9-architecture.md`
> **Epistemic Discipline:** Every table below separates **compiled Rust `--release` measurements** on real unseen Deadlock assets from **Python prototype torture results**. Negative results and regressions are reported verbatim without holdout tuning.

---

## 1. Compiled Rust `--release` Benchmark on Real Deadlock Textures (`crates/mark/src/v2/`)

Measured directly on real Deadlock mod PNGs (`loops-viscous` & `maid-lash`, `mark::png::read`, `--profile stealth`, `eBCH(128, 50)` + 24-bit role-bound MAC + hoisted `ForensicD4Cache`):

| Real Deadlock Asset | Dims | Adaptive `P` | Embed (ms) | Fast Detect `S=32` (ms) | Forensic Detect (ms) | PSNR (dB) | `ΔE_ok p99` | `max\|dA_src\|` | Clean Decode | `z_par` | Pass-2 Diff | Forensic `H0` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|---|
| `loops_gun_color.png` | `1024×1024` | 16 | 554.2 | **168.7** | **13,664.0** | 42.77 | 1.345 | 0 | **PASS** | 8.53 | **0 px** | clean |
| `loops_cereal_color.png` | `512×512` | 16 | 144.5 | **37.8** | **4,294.3** | 42.03 | 1.247 | 0 | **PASS** | 8.55 | **0 px** | clean |
| `lace_doily_color.png` | `512×512` | 16 | 149.0 | **40.7** | **2,097.2** | 42.00 | 0.962 | 0 | **PASS** | 8.83 | **0 px** | clean |
| `ribbon_rouge_color.png` | `128×512` | 8 | 35.9 | **14.9** | **464.2** | 42.02 | 1.050 | 0 | **PASS** | 6.98 | **0 px** | clean |
| `powder_puff_seq0.png` (alpha) | `256×256` | 8 | 22.9 | **13.2** | **1,565.5** | 51.99 | 1.101 | 0 | **PASS** | 6.01 | **0 px** | clean |
| `rose_petal_seq0.png` (tiny cutout) | `128×128` | 8 | 7.0 | **9.3** | **396.5** | 45.77 | 1.325 | 0 | **FAIL** *(limit)* | 0.00 | 6,597 px | clean |

- **Hoisted forensic speedup:** Hoisting `D4` + Oklab + high-pass + downsampled `<= 256px` 2D FFTs outside the `S=32` salt loop cut `1024²` forensic latency from `116,890 ms` to **`13,664 ms`** (`8.6×` faster) and `128×512` from `3,922 ms` to **`464 ms`** (`8.4×` faster).
- **Honest limit (`rose_petal_seq0.png`):** `128×128` at `39.1%` opaque coverage (`~6,400` opaque px) does not have enough cells for a single-texture 128-bit ECC decode; it contributes presence-only pilot E-values at the mod level.

---

## 2. Direct V1 (`crates/mark/src/scheme.rs`) vs. RC9 Holdout Comparison (`~42 dB` PSNR) `[EMPIRICAL]`

Measured on 17 unseen holdout textures (`deadlock-maid-lash` + synthetic edge cases, matched `~42.0 dB` PSNR, same `bc.rs` BC3/BC7 encoders):

- **Where V1 fails completely (0 cells marked):** All **7 / 7** translucent/alpha-cutout textures (`lace_doily_rgba`, `rose_petal_seq0`, `rose_steam_curl`, `powder_puff_seq0`, `feather_fluff_seq0`, `feather_plume_seq0`, `synth_sparse_alpha_256`) because V1's `GUARD = 32 px` wipes out every cell near `A < 255`.
- **Where fixed `P=16`/`P=24` regresses vs. V1:** On narrow decals (`ribbon_rouge_color 128×512`, `synth_narrow_64x512`), `P=16` and `P=24` fail `0/5` attacks while **V1 passes `5/5` and adaptive RC9.1 `P=8` passes `5/5`**. On `256²` (`cloche_silver_color`), `P=24` fails JPEG Q50 while `P=8` and `P=16` pass. This directly drove RC9.1's `min(W, H) >= 512 && opaque_px >= 131,072` adaptive threshold.
- **Source alpha vs. post-BC7 alpha:** Across all 7 alpha textures, RC9 preserves `max|dA_src| == 0` and **`max|dA_bc3| == 0` (`0.0000%` flips)**, while **BC7 mode 6** (joint RGBA endpoints) shifts decoded alpha by `1–20` levels (`0.000%–0.098%` cutout flips across `A=128`).
- **Perceptual quality:** On mid-tone/bright textures, RC9 beats V1 on SSIM (`+0.015` to `+0.036`) and `ΔE_ok p99` (`~1.0–1.2` vs `1.35–1.59`). On near-black textures (`nuit_rouge_sky_color`, `porcelain_crack_scroll`), raw Oklab produced `ΔE_ok p99 = 3.3–12.2`, which RC9.1's `dark_luminance_gain` (`L < 0.16`) now clamps.

---

## 3. Statistical Calibration Audit (`deadlock-loops-viscous` & `maid-lash`) `[EMPIRICAL]`

1. **Why naive E-value multiplication is invalid under shared keys:**
   - aHash dedup (`Hamming <= 6`) reduced 31 textures to 26 yet missed correlated recolor `fx_fur_dark` vs `fx_fur_ginger` (`aHash_d = 32`, `rho_sh = +0.4347`).
   - Under shared keys, `E[E1 * E2]` inflated to **`2.139`** on recolors, **`8.346`** on animation frames (`rose_petal_seq0/1`, `rho_sh = +0.6898`), and **`1.55e+17`** on 10 identical copies.
   - Under **fixed-weight arithmetic mean** (RC9.1 default), `E[E_mod] <= 1.0` strictly (`0.484` on 10 identical copies; `0.520` on 31 real textures). Under **independent keys per salt**, `rho_ind = +0.0054` on identical animation frames.
2. **Sample-split conditional validity (`300` matched-filter + `50` OSD-3 $H_0$ trials on real textures):**
   - Negative control (no key split): `mean = +1.8482, p99 = +3.606` (severe bias).
   - Independent sync/payload keys: `mean = -0.0889, p99 = +1.958` (eliminates shift bias).
   - OSD-3 `max(z_par)` showed a small `+0.078` mean / `+0.154` p99 tail shift at `argmax` sync (`1/50 = 2.0%` crossed `z_par >= 4.0`, `0/50` crossed `5.22`), validating RC9.1's hard `z_par >= 5.50 / 6.40` gates.
3. **MAC Collision Probabilities (`1,507` OSD candidates, pre-parity-gate) `[PROVEN]`:**
   - 16-bit MAC: `2.273%` (1 tex), `52.09%` (`×32` salts).
   - **24-bit MAC (RC9.1 `eBCH(128, 50)`):** **`0.00898%`** (1 tex), `0.287%` (`×32` salts) — `253×` reduction at `-0.30 dB` distance cost.
   - **64-bit / 128-bit Pack MAC (`RS(m, 4)` / `RS(m, 8)`):** `8.17e-17` / `4.43e-36`.

---

## 4. Python Prototype White-Box & Torture Reference (`loops_cat` / `loops_kit 1024²`) `[EMPIRICAL]`

*(Measured on the two `1024²` reference textures in Python prior to Rust port; not universal theorems across all game textures.)*

- **White-box surgical band notch (`[0.015–0.065]` on `loops_cat 1024²`, `42.0 dB`):** 50% cut → `20.7 dB / 0.788 SSIM`, `62.8%` survival ($r=0.811$); 80% cut → `16.5 dB / 0.615 SSIM`, `42.0%` survival; 95% cut → `14.9 dB / 0.534 SSIM`, `31.8%` survival. `16×16` lattice-harmonic notch (95% cut) → `98.5%` survival ($r=0.927$).
- **Codec & torture limits (`loops_cat` / `loops_kit`):** `BC7` `98.2–98.6%`, `AV1 CRF=40` `62–76%`, `HEVC CRF=32` `63–77%`, `VP9 CRF=36` exact, `BC7-RDO` (`63–72%` replaced) exact, `JPEG Q=20/10`, `Blur σ=4.0`, `Noise σ=40`, `0.25×` downscale, `NLM h=10–25`, blind crop down to `9–16%` area, `3-copy collusion + e-BH` `TP=3/3, FP=0/997`.
- **Empirical $H_0$ trials:** `0 / 234` (`0.000%`, Clopper-Pearson 95% upper bound `1.27%`) in prototype + `0 / 6` forensic `H0` + `0 / 4` adversarial synthetic `H0` in Rust unit/benchmark runs.
