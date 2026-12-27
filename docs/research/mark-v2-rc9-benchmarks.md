# Mark v2 (RC9) — Verified Breaking-Point Cartography & Red-Team Audit

> **Companion to:** `docs/research/mark-v2-rc9-architecture.md`
> **Test Assets:** Real Deadlock Source 2 textures (`loops_cat 1024²`, `loops_kit 1024²`, `milk_drop 128²`, 4-Hero PBR sets, 25 unmarked real Deadlock textures) + 9 adversarial synthetic textures + 200 noise OSD trials.
> **Baseline Embed Quality (`--profile stealth`):** `42.1 dB PSNR`, `0.9948 SSIM`, `mean ΔE_ok = 0.42`, `SPAM KL = 0.0862 nats`, `Pass-2..∞ Drift = 0 px`.

---

## 1. Open-Source Kerckhoffs White-Box Boundary Explorer

**Test setup:** `loops_cat 1024²`, overlapping raised-cosine ($P=16$, `90% Oklab L / 10% a,b`, embedded at `42.0 dB PSNR`). Attacker has full read access to `worflor/magician` source code and targets the exact carrier band and cell period without $K_{\text{author}}$.

| White-Box Attack | Visual Damage (PSNR) | Visual Damage (SSIM) | Carrier Survival ($G$) | Pearson $r$ | Verdict |
|---|---|---|---|---|---|
| Surgical Band Notch `[0.015–0.065]` 50% | 20.7 dB | 0.788 | **62.8%** | 0.811 | Survives (texture ruined) |
| Surgical Band Notch `[0.015–0.065]` 80% | 16.5 dB | 0.615 | **42.0%** | 0.628 | Survives (texture destroyed) |
| Surgical Band Notch `[0.015–0.065]` 95% | 14.9 dB | 0.534 | **31.8%** | 0.495 | Detectable (unusable image) |
| Surgical `16×16` Lattice-Harmonic Notch (95% cut) | 31.5 dB | 0.899 | **98.5%** | 0.927 | Immune (no periodic spikes) |
| Notch 50% + NLM ($h=10$) Combined Scrub | 20.5 dB | 0.800 | **54.7%** | 0.675 | Survives (texture ruined) |

---

## 2. Overlapping Raised-Cosine Carrier Survival (GPU & Video Codecs)

**Carrier:** $\beta=1$, $P=16\text{–}24$, 16-entry `Q15` LUT, crest factor `1.44`, `99.8%` energy $\le 0.06\text{ cyc/px}$, embedded at `42.0 dB PSNR`.

| Channel / Codec Stress | `loops_cat` ($G$ / $r$) | `loops_kit` ($G$ / $r$) | Notes |
|---|---|---|---|
| `BC7` (Modes 5/6/7) | **98.6%** ($r=0.936$) | **98.2%** ($r=0.944$) | Near-lossless carrier survival |
| `BC7 → libaom-av1 (CRF=40)` | **76.1%** ($r=0.263$) | **62.0%** ($r=0.263$) | vs `boxcar_8x8` `0.524` |
| `BC7 → libx265 (CRF=32)` | **76.8%** ($r=0.206$) | **63.3%** ($r=0.244$) | `P=24` synthetic: `HEVC-35 = 0.960`, `AV1-45 = 0.869` |
| `BC7 → NLM (h=10, 21×21)` | **79.3%** ($r=0.770$) | **71.7%** ($r=0.743$) | vs `boxcar_8x8` `0.370` |

---

## 3. Breaking-Point Cartography Across 22+ Attack Families

| Attack Family | `loops_cat` Limit & Result | `loops_kit` Limit & Result | Visual Damage at Limit |
|---|---|---|---|
| **JPEG 4:2:0** | Survives to **`Q=20`** (`EXACT`, `zp=6.4`) | Unbroken to **`Q=10`** (`EXACT`, `zp=7.3`) | `25.4–26.6 dB` |
| **Gaussian Blur** | Unbroken to **`σ=4.0`** (`EXACT`, `zp=7.3`) | Unbroken to **`σ=4.0`** (`EXACT`, `zp=9.0`) | `18.6–20.8 dB` |
| **Additive White Noise** | Unbroken to **`σ=40 LSB`** (`EXACT`, `zp=5.7`) | Unbroken to **`σ=40 LSB`** (`EXACT`, `zp=8.3`) | `17.2–17.4 dB` |
| **Downscale → Upscale** | Unbroken to **`0.25×`** (`EXACT`, `zp=8.9`) | Unbroken to **`0.25×`** (`EXACT`, `zp=9.2`) | `22.0–24.1 dB` (93.75% px lost) |
| **Elastic Sinusoidal Warp ($\lambda=256$)** | Survives to **`A=4.0 px`** (`EXACT`, `zp=7.0`) | Survives to **`A=6.0 px`** (`EXACT`, `zp=7.8`) | `15.0–15.3 dB` |
| **100% Blind 1-px Non-8 Crop `(53,37)`** | Exact lock + `EXACT` to **`16%` area (`410²`)**; locks `(53,37)` at `9%` | Exact lock + `EXACT` (`zp=8.6`) down to **`9%` area (`307²`)** | 84–91% image removed |
| **Chambolle TV-ROF + BayesShrink** | `P1=11.3`, **`EXACT`** (`zp=8.6`) | `P1=34.7`, **`EXACT`** (`zp=9.1`) | Heavy denoising |
| **Spectral Phase-Jitter `[0.04, 0.35]`** | Unbroken to **`δ=1.20 rad` (`±69°`)**, `P1=9.7`, `P4=7.9`, **`EXACT`** | Unbroken to **`δ=1.20 rad`**, `P1=29.1`, `P4=15.4`, **`EXACT`** | `20.4 dB` |
| **White-Box Wiener/LMMSE (`wm_ratio=2.0`)** | `P1=15.4`, `P4=6.7`, **`EXACT`** (`zp=8.9`) | `P1=40.3`, `P4=12.3`, **`EXACT`** (`zp=9.2`) | Heavy LMMSE blur |
| **Color PCA + S-Curve LUT + Desat** | `P1=19.1`, `P4=11.4`, **`EXACT`** | `P1=42.5`, `P4=18.5`, **`EXACT`** | Severe grading |
| **StirMark Pro** (`1.03×0.97` + `1.5°` + `k1=0.02` + `Q=65`) | — | After 3-Ch Huber-IRLS 8-DOF unwarp: **`P1=18.2, EXACT (zp=8.7)`** | Combined geometric + lens + JPEG |
| **BC7-RDO (`mse<25`, 63–72% blocks replaced)** | `P1=10.3`, **`EXACT`** (`zp=5.4`) | `P1=22.1`, **`EXACT`** (`zp=8.7`) | `mse<60` (78% replaced): `KIT P1=15.9, EXACT` |
| **`libvpx-vp9` (`CRF=36`)** | `P1=10.3`, **`EXACT`** (`zp=6.1`) | `P1=31.6`, **`EXACT`** (`zp=9.0`) | Heavy video re-encode |
| **NLM Solo / Mod-Level (4 Hero PBR Sets)** | Mod-level: `H0 = -3.5`, `Clean = 1667.8`, **`NLM(h=10) = 82.5`** ($E > 10^{35}$ vs `27.6` gate) | Solo survives **`NLM h=25`** (`EXACT`, `zp=4.9`) | Extreme NLM smoothing |
| **3-Copy Collusion + e-BH ($K=1000, q=10^{-3}$)** | **`TP = 3/3, FP = 0/997`** (`Z = 6.5, 9.3, 6.8` vs max innocent `3.5`) | — | Full colluder recovery |
| **Blind `23° + 0.781× + 90° Hue + 51% Crop`** | Hybrid Linear-$\rho$ QDFT **`z = 6.5`** ($H_0=4.1$), lock `(156.9°, 0.774×)`; MM-DFT ($\kappa=64$) err: **`0.0059°`**, **`0.00041×`**, **`0.242 px`** corner drift | — | Full blind geometric lock |

---

## 4. Source 2 / Game Pipeline Edge-Case Matrix

| Pipeline Scenario | Result | Key Metrics |
|---|---|---|
| **Seamless UV Wrap** (`np.roll(137, 241)`) | **EXACT** | Blind shift est = `(137, 241)`, `P1 = 45.7` |
| **4-in-1 Texture Atlas** | **4/4 EXACT** | All 4 quadrants independently decoded |
| **`sRGB ↔ Linear` Round-Trip** | **4/4 EXACT** | Zero payload degradation |
| **`Premultiplied ↔ Straight Alpha`** (`milk_drop 128²`) | **EXACT** | `max|dA| = 0`, `P1 = 6.9` |
| **3-Gen Pipeline** (`BC7→J60→BC7→J60→BC7`) | **EXACT** | `P1 = 10.0` |
| **40% Spatial Occlusion** | **EXACT** | `P1 = 11.8` |
| **Blind 8-Way $D_4$ + Crop + JPEG `Q=50`** | **EXACT** | Recovered `rot=3, flp=1, sh=(54,37)`, `P1 = 8.2` |
| **Dual-Quaternion Left-DQFT (PBR Normal Binding)** | **PASS** | Shift error `5.68e-14`; foreign normal-swap cosine **`0.030`** |
| **`SU(2)` Plaquette Holonomy Chirality** | **PASS** | Global $SO(3)$ err **`8.33e-17`**; 2D flip corr **`-0.9989`** |
| **`SE(3)` Plücker-Line Mesh Binding (`BCH(127,50,t=13)`)** | **PASS** | **`0/127`** flips under 50% decimation + `SE(3)` + V/F perm + UV repack; **`1/127`** w/ `0.5%` noise (gate `n_err <= 6`) |

---

## 5. Empirical $H_0$ False-Positive Audit

Total false positives across all $H_0$ trials: **`0 / 234` (`0.000%`)**.

- **200 Independent Noise OSD Runs** (`301,400` total OSD-2/3 candidates evaluated): **`0 / 200`** false positives.
- **25 Real Unmarked Deadlock Textures:** **`0 / 25`** false positives (max `P1 z = 2.06`, far below the `z_par >= 5.22` fast-path gate and `6.40` deep-forensic gate).
- **9 Adversarial Synthetic Textures** (`8×8` checkerboard, `24×24` checkerboard, horizontal/vertical scanlines, flat normal map, smooth luminance ramp, `8×8` QR-style blocks, white noise, high-contrast grid): **`0 / 9`** false positives.
