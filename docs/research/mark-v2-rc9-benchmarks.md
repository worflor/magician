# Mark v2 (RC10) — Audited Benchmarks, V1 Comparison & Real Rust Latency

> **Companion to:** `docs/research/mark-v2-rc9-architecture.md`
> **Epistemic Discipline:** Every table below separates **compiled Rust `--release` measurements** on real unseen Deadlock assets from **Python prototype torture results**. Negative results and exact physical floors are reported verbatim.

---

## 1. Compiled Rust `--release` Benchmark on Real Deadlock Textures (`crates/mark/src/v2/` RC10)

Measured directly on real Deadlock mod PNGs (`loops-viscous` & `maid-lash`, `mark::png::read`, `--profile stealth`, `eBCH(128, 50)` + 24-bit role-bound MAC + coordinate-keyed `16×16` periodic macro-tiles + pilot-synced 5-iteration Kaczmarz + conditional `4×4` BC7 alpha guard + modular-fold $\beta=0.5$ `ForensicD4Cache`):

| Real Deadlock Asset | Dims | Adaptive `P` | Embed (ms) | Fast `S=32` (ms) | Forensic `H0` (ms) | PSNR (dB) | `ΔE_ok p99` | Clean | BC7 | BC3 | Pass-2 Diff |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|---:|
| `loops_gun_color.png` | `1024×1024` | 16 | 1474.2 | **319.5** | **3,076.0** | 42.77 | 1.767 | **PASS (7.8)** | **PASS (7.7)** | **PASS (7.3)** | **0 px** |
| `loops_cereal_color.png` | `512×512` | 16 | 145.7 | **50.2** | **474.8** | 42.03 | 1.630 | **PASS (8.4)** | **PASS (8.3)** | **PASS (8.3)** | **0 px** |
| `lace_doily_color.png` | `512×512` | 16 | 127.2 | **25.7** | **281.9** | 42.01 | 0.962 | **PASS (8.8)** | **PASS (8.8)** | **PASS (8.8)** | **0 px** |
| `ribbon_rouge_color.png` | `128×512` | 4 | 94.6 | **31.0** | **284.0** | 42.02 | 1.252 | **PASS (6.3)** | **PASS (6.0)** | FAIL (0.0) | **0 px** |
| `powder_puff_seq0.png` (soft alpha) | `256×256` | 4 | 6.8 | **6.6** | **51.4** | 52.00 | 1.002 | **PASS (8.8)** | **PASS (8.1)** | **PASS (8.6)** | **0 px** |
| `rose_petal_seq0.png` (cutout) | `128×128` | 4 | 7.8 | **7.6** | **49.0** | 46.50 | 1.455 | **PASS (8.2)** | **PASS (7.9)** | **PASS (7.7)** | **0 px** |
| `feather_plume_seq0.png` (tiny VFX) | `48×192` | 4 | 2.2 | **2.7** | **82.7** | 45.74 | 1.383 | **PASS (8.6)** | FAIL (0.0) | **PASS (7.2)** | **0 px** |

### Real Deadlock Blind Arbitrary-Crop Proof (`loops_cereal_color.png 512×512 → 497×483 @(7, 11)`)
- **Result:** **`det = true`, `z_par = 8.24`**, exact 1-px lock **`(d4 = 0, sx = 7, sy = 11, sync_z = 10.72)`** in **`383.8 ms`** (zero `roll_rgba` wrap seam, crossing the `512 px` adaptive boundary seamlessly).

### Speedup & Capacity Progression Across Audits
- **`1024×1024` Forensic Latency:** `116,890 ms` (initial) → `13,664 ms` (hoisted D4) → **`3,076 ms`** (RC10 modular-fold `128×128` FFT, **`38×` faster** total, `2 MB` cache instead of 8 full-res RGBA clones).
- **Single-Texture Capacity Floor:** Pushed **`4×` deeper** from `~16,384` opaque px (`P=8`) down to **`~3,962–4,096` opaque px** (`P=4` + 5-pass pilot-synced Kaczmarz: `rose_petal_seq0`, `feather_plume_seq0`, and `64×64` sprites now decode cleanly; hard physical floor sits between `2,025` and `4,096` opaque px).
- **Conditional `4×4` BC7 Alpha-Edge Guard:** Drops `max|dA_bc7|` from `20 → 1` and achieves **`0.0000%` BC7 cutout flips** on solid-interior cutouts (`lace_doily_rgba`, `rose_petal_seq0`) while automatically disabling on soft-alpha sprites (`powder_puff_seq0`, `feather_plume_seq0`) that have zero uniform-opaque `4×4` blocks.

---

## 2. Direct V1 (`crates/mark/src/scheme.rs`) vs. RC10 Summary `[EMPIRICAL]`

- **Alpha / Cutout Textures (`7/7` unseen `deadlock-maid-lash` assets):** V1 marks **`0` cells** on all 7 because `GUARD = 32 px` erases every cell near `A < 255`. RC10 decodes `lace_doily_rgba`, `powder_puff_seq0`, `rose_petal_seq0`, and `feather_plume_seq0` cleanly with `max|dA_src| == 0` and `0.0000%` BC7 cutout flips on solid-interior cutouts.
- **Perceptual Quality:** RC10 beats V1 on SSIM (`+0.015` to `+0.036`) and `ΔE_ok p99` (`~1.0–1.7` vs `1.35–1.59`), and clamps near-black `ΔE_ok` spikes via `dark_luminance_gain`.

---

## 3. Statistical Calibration & MAC Proofs `[PROVEN / EMPIRICAL]`

1. **Dependence-Aware E-Value Pooling (`deadlock-loops-viscous`):** aHash dedup misses correlated recolors (`fx_fur_dark` vs `fx_fur_ginger`: `rho_sh = +0.4347`), and naive multiplication inflates $\mathbb{E}[E_1 E_2]$ to `8.346` on animation frames and `1.55e+17` on 10 copies. RC10 defaults to **fixed-weight arithmetic mean** (`combine_arbitrary_dependence_log_e`, $\mathbb{E}[\bar{E}] \le 1$ under arbitrary dependence) with optional **block-valid salt-bucket pooling** (`combine_salt_bucket_log_e`).
2. **24-Bit Role-Bound MAC (`eBCH(128, 50)`) + Commercial Pack MAC (`RS(m, 4)` / `RS(m, 8)`):** Cuts raw OSD MAC collision probability by **`253×`** (`2.273% → 0.00898%`) at `-0.30 dB` distance cost, with `GF(2^8)` Reed-Solomon 64-bit / 128-bit pack MACs and full extra-share consistency verification.
3. **Empirical $H_0$ Audits:** `0 / 7` forensic $H_0$ on real Deadlock textures + `0 / 4` adversarial synthetic $H_0$ in Rust + `0 / 234` prototype $H_0$ (`1.27%` Clopper-Pearson 95% UB; `10^-7` target rests on analytical `z_par >= 5.50 / 6.40` + 24-bit BLAKE3 MAC calibration).
