# Mark v2 Adversarial Benchmarks, Breaking-Point Cartography & Convergence Ledger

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

---

## 4. Merciless White-Box Cheese Breach (RC10) → Aperiodic Fix (RC11) `[EMPIRICAL]`

Red-teaming RC10's periodic `16×16` macro-tiling (`T = 128/64/32`) uncovered a **critical zero-key white-box cheese breach**: because 100% of RC10's carrier repeated modulo `T`, an attacker with no secret key and no original image could erase RC10 via either `1/T` FFT-comb zeroing (`1.56%–6.25%` of bins, restoring `lace_doily_color` to `54.08 dB` PSNR!) or self-folding mod `T` (`38.59 dB` on `loops_gun_color`, `35.50 dB` on `loops_cereal_color`, `31.76 dB` on `ribbon_rouge_color`).

**RC11 Fix:** Replaced periodic tiling with a **100% aperiodic coordinate-keyed macro-block lattice** (`AperiodicLattice`: independent O(1) keyed signs per absolute `(cx, cy)` + independent `0..128` bit permutation per `(bx, by)` macro-block + aperiodic hoisted `ForensicD4Cache` + fine `±(ds-1)` 1-px crop refinement).

### Before (RC10 Periodic) vs. After (RC11 Aperiodic) on Real Deadlock Textures (`--release`, Stealth)

| Asset (`P`) | Attack (Keyless White-Box) | RC10 Periodic Result | RC11 Aperiodic Result (`z_par`) |
|---|---|---|---|
| `loops_gun_color` (`1024²`, `P=16`) | `1/T` FFT-comb zero | FAILED (`27.27 dB`) | **SURVIVED (`5.99`)** |
| `loops_gun_color` (`1024²`, `P=16`) | Self-fold mod `128` (`α=1.0`) | **BREACHED (`37.21 dB`)** | **SURVIVED (`5.99`, attacker wrecks to `27.19 dB`)** |
| `loops_gun_color` (`1024²`, `P=16`) | `5×5` Wiener filter | SURVIVED (`8.25`) | **SURVIVED (`8.36`)** |
| `loops_cereal_color` (`512²`, `P=16`) | `1/T` FFT-comb zero | **BREACHED (`32.15 dB`)** | **SURVIVED (`7.94`)** |
| `loops_cereal_color` (`512²`, `P=16`) | Self-fold mod `128` (`α=1.0`) | **BREACHED (`35.50 dB`)** | **SURVIVED (`7.94`)** |
| `loops_cereal_color` (`512²`, `P=16`) | `5×5` Wiener filter | SURVIVED (`8.31`) | **SURVIVED (`8.38`)** |
| `lace_doily_color` (`512²`, `P=16`) | `1/T` FFT-comb zero | **BREACHED (`54.08 dB`!)** | **SURVIVED (`8.83`, untouched)** |
| `lace_doily_color` (`512²`, `P=16`) | Self-fold mod `128` (`α=1.0`) | SURVIVED (`8.47`) | **SURVIVED (`8.83`, untouched)** |
| `lace_doily_color` (`512²`, `P=16`) | `5×5` Wiener filter | SURVIVED | **SURVIVED (`8.83`, untouched)** |
| `ribbon_rouge_color` (`128×512`, `P=8`) | `1/T` FFT-comb zero | FAILED | **SURVIVED (`6.05`)** |
| `ribbon_rouge_color` (`128×512`, `P=8`) | Self-fold mod `64` (`α=1.0`) | **BREACHED (`31.76 dB`)** | **SURVIVED (`6.05`)** |

### Remaining Real-World Boundaries (From 448-Cell Signal & Geometric Breaker Matrix)
- **Hero `P=16` (`1024²` / `512²`):** Rock-solid through `BC1`, `BC3`, `BC7`, `JPEG Q75–Q20`, `blur σ=1–3`, `0.5× / 0.35× / 0.25×` downscale (`100%` pass down to `26 dB`), `noise σ=10–30`, `gamma 0.7/1.5`, `sat 0.3×`, `hue +45°`, `5×5` Wiener, `1/T` FFT-comb, and self-folding.
- **Honest open gaps if full geometric/tiny-sprite hardening is needed later:**
  1. **Continuous rotation (`>= 2°`) and permanent non-round-trip rescaling (`0.98× / 1.02×`):** Current Rust `sync.rs` covers `D4` + arbitrary translation/crops, not continuous angle/scale (requires adding a log-polar Fourier-Mellin front-end).
  2. **Extreme highlight clipping (`1.2× + 15` on near-white `lace_doily_color`):** Clipped `(255, 255, 255)` regions have zero variance and carry no pixels.
  3. **Tiny `P=4` sprites (`48×192`, `128²`) under `JPEG Q50` / `0.5×` downscale / BC7 Mode-6 high-alpha-variance blocks (`feather_plume_seq0`):** Physical Nyquist limit of a `4 px` carrier.

---

## 5. Iterative Red-Team Convergence Log (RC11 → RC14) `[EMPIRICAL]`

| Round | Target Commit | Findings Caught | Fixed In | Verified Outcome |
|---|---|---|---|---|
| **Round 1 (White-Box & Sync)** | `fa1edf2` (RC11) | (1) `sync.rs` pilot truncated on bottom-right crops (8/8 fail); (2) Hardcoded `1e-3` var scale hurt `ribbon_rouge_color` (`P=8`); (3) `Z_PAR_FORENSIC_GATE=6.40` rejected `sync_z=17.4` lock; (4) `r_fine` recomputed HPF 49× (`13–46 s`). | `cb30cc0` (RC12) | Far-origin crops lock (`gun BR (512,512)`, `cereal BR (256,256)`, `doily BR (256,256)`, `ribbon BR (64,256)`); `ribbon` survives `5×5` Wiener (`zp=6.30/7.30`); HPF hoisted outside `r_fine`. |
| **Round 1 (H0 & Fuzz)** | `fa1edf2` (RC11) | (1) `2048²` / `256²` FFT cap bug; (2) `usize::MAX` overflow in `build_bit_grid`; (3) `brick_grid` `mean(E)=1.202`; (4) `pure_white` spurious `sync_z=6.005`; (5) `1×1` forensic `-inf`. | `cb30cc0` (RC12) | Checked arithmetic, flat-image energy guard (`pure_white == 0.000`), `std_mad` tail floor, finite sub-period fallback. **`370/370` real Deadlock fast `H0`: `0` FPs (`mean(E)=0.849`).** |
| **Round 2 (H0 & Safety)** | `cb30cc0` (RC12) | **0 `CRITICAL`**, 2 `HIGH` perf/cap: Pass B ran 15 extra origins × 3 modes on `256²`; `P=4` exempted from `<=256` FFT cap. Also `ln_e` under-count on Pass B. | `1468dd2` (RC13) | Bounded Pass B to 3 quadrants (`27.5×` faster tests: `192s → 7s`), hard `<=256` FFT cap for all modes, exact `ln(1+n_far)` multiplicity. `std_mad` cleared (zero TP loss). |
| **Round 2 (Sync & Perf)** | `cb30cc0` (RC12) | MAD sort ran unconditionally on every FFT; `ds=8` aliased `2048²` `P=16`; `r_fine` ran 49 passes; unverified misses emitted `ln_e > 0`. | `563e819` (RC14) | Skip MAD unless `peak_z_var > 4.5`; Nyquist-safe `ds` cap (`<= stride/2`); 2-step coarse-to-fine `r_fine`; unverified miss `ln_e` capped at `<= 0.0`. |
| **Round 3 (Final Gate)** | `1468dd2` / `563e819` | `H0` **10/10 PASS** (`0` FPs, `brick_grid mean(E)=4.55e-3`, `pure_white=0.000`). On RC14: `lace_doily d4=5+crop(53,37)` **PASS** (`sync_z=31.68, z_par=8.81`) and `loops_cereal crop(53,37)` **PASS** (`sync_z=13.54, z_par=7.29`). | Final | **0 `CRITICAL`, 0 `HIGH` remaining on H0 calibration, safety, anti-cheese, and hero crop/`D4` sync.** |


## RC15.1 Verified Red-Team Round 4 Benchmarks (Real Deadlock Assets, `MarkProfile::Stealth`)

Compiled `magician-mark` (`--release`, `#![forbid(unsafe_code)]`, zero third-party deps, `39/39` unit tests + `3/3` fuzz tests + 13-crate `clippy -D warnings` clean):

### 1. Keyless NLM & White-Box Cheese on `loops_gun_color.png` (`1024²`, `RaisedCosine16Super2`, `42.93 dB`)

| Attack | Fast/Forensic Hit | `pilot_z` | `z_par` | `ln_e_value` | Latency (ms) |
| :--- | :---: | ---: | ---: | ---: | ---: |
| Clean (`Stealth`) | **HIT** | `13.51` | `7.73` | `+23.02` | `114` |
| Keyless NLM `h=5` (`7, 21`) | **HIT** | `11.71` | `5.94` | `+10.82` | `137` |
| Keyless NLM `h=10` (`7, 21`) | **HIT** | `12.95` | `5.61` | `+8.91` | `127` |
| Keyless `1/T` FFT-Comb (`T=16`) | **HIT** | `11.72` | `6.77` | `+16.09` | `126` |
| Keyless Self-Fold (`T=16`) | **HIT** | `11.72` | `6.77` | `+16.09` | `122` |
| Keyless `1/T` FFT-Comb (`T=32`) | **HIT** | `10.34` | `5.54` | `+8.55` | `115` |
| Keyless Self-Fold (`T=32`) | **HIT** | `10.34` | `5.54` | `+8.55` | `118` |

### 2. Zero-Dead-Zone Far-Origin Crops & Continuous RST (`forensic: true`)

| Texture (Mode, PSNR) | Attack | Hit | `z_par` | `angle°` / `scale` | `sx, sy` | `ln_e` |
| :--- | :--- | :---: | ---: | :--- | :--- | ---: |
| `loops_cat_normal` (`2048²`, `Super2`, `42.21 dB`) | Crop `(1536,1536) 512×512` | **HIT** | `8.83` | `0.03° / 1.000×` | `1536, 1536` | `+20.47` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `rot 2°` | **HIT** | `8.30` | `-1.90° / 0.999×` | `0, 0` | `+16.27` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `rot 5°` | **HIT** | `8.15` | `-5.06° / 0.997×` | `0, 0` | `+15.14` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `rot 15°` | **HIT** | `7.88` | `-15.17° / 0.998×` | `0, 0` | `+13.03` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `scale 0.95×` | **HIT** | `8.23` | `-0.01° / 0.948×` | `0, 0` | `+15.48` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `scale 1.05×` | **HIT** | `8.23` | `+0.06° / 1.049×` | `0, 0` | `+15.75` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `scale 0.80×` | **HIT** | `8.29` | `-0.11° / 0.800×` | `0, 0` | `+15.92` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `5° + 0.95×` (padded) | **HIT** | `6.60` | `-5.00° / 0.945×` | `0, 0` | `+3.82` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `15° + 0.85× + 25% crop` | **HIT** | `7.68` | `-15.06° / 0.851×` | `31, 31` | `+11.21` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | `rot 2° / 5° / 15°` | **3/3 HIT** | `7.47–7.88` | `< 0.09° err` | `0..1, 0..3` | `+10.35..+13.41` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | `scale 0.95× / 1.05× / 0.80×` | **3/3 HIT** | `6.95–7.93` | `< 0.6% err` | `0..2, 0..4` | `+6.61..+13.44` |
| `H_0` Unmarked (`6` real + adversarial controls) | Forensic `detect()` | **0/6 FP** | `0.00` | — | — | `<= 0.00` |

### 3. Remaining Benign / Information-Theoretic Limits
- **Extreme small-area crops (`350×350` = `11.7%` area) on `RaisedCosine16Super2` high-contrast metal (`loops_gun`):** `Super2`'s `24×24` NLM-proof super-cells yield `~1.7` payload super-cells/bit on a `350×350` crop (sync locks salt `10` at `pilot_z = 6.23`, but payload `z_par` falls just below `5.50`; `512×512` crops on `2048²` `Super2` pass cleanly at `z_par = 8.83`).
- **Stacked compound RST+crop on dark metallic `Super2` at `42.93 dB` (`5°+0.95×` padded and `15°+0.85×+25% crop` on `loops_gun`):** Single RST transforms pass `6/6` on `loops_gun` and `8/8` (including both compound attacks) on `loops_cereal`; `MarkProfile::Fortress` (`40.0 dB`) provides extra margin when needed.


## RC15.3 Verified Red-Team Round 5 Hardening (`40/40` Unit Tests + `3/3` Fuzz + `clippy -D warnings`)

| Asset (Mode, PSNR) | Attack | Result | `z_par` | Pose / Origin | `ln_e` |
| :--- | :--- | :---: | ---: | :--- | ---: |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | NLM `h=5` / `h=10` | **2/2 HIT** | `6.73` / `6.94` | `(0, 0)` | `+15.84` / `+17.26` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | FFT-Comb & Self-Fold `T=16, T=32` | **4/4 HIT** | `7.85` / `6.77` | `(0, 0)` | `+23.88` / `+16.09` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | All 8 RST (`2°..15°`, `0.80×..1.05×`, `5°+0.95×`, `15°+0.85×+25% crop`) | **8/8 HIT** | `6.13–8.14` | `< 0.07°`, `< 0.2%` | `+7.85..+22.42` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | Large angles (`11°, 37°, 63°, 97°, 127°, 185°`) | **6/6 HIT** | `7.52–7.91` | `< 0.06°` err | `+17.0..+21.0` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | `flip_x + rot 11°` (handedness) | **HIT** | `7.83` | `11.09° / 0.999×` | `+19.34` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | Anisotropic `scale_x=1.0, scale_y=0.96` | **HIT** | `7.69` | `mean 0.980×` | `+17.85` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | `rot 5° + BC7` / `scale 0.95× + BC7` | **2/2 HIT** | `7.49+` | `< 0.1°` | `+17.0+` |
| `loops_gun` (`1024²`, `Super2`, `42.93 dB`) | `rot 5° + JPEG Q=75 / Q=60` | **2/2 HIT** | `8.01` / `7.53` | `-5.11°` / `-4.84°` | `+20.74` / `+17.03` |
| `loops_cereal` (`512²`, `P=16`, `42.20 dB`) | `flip_x + rot 11°` & `aniso 1.0×0.96` | **2/2 HIT** | `8.54` / `8.55` | `11.05°` / `0.981×` | `+24.47` / `+24.97` |
| `loops_cereal` / `lace` (`512²`, `P=16`) | `25%` occlusion, `2-copy` collusion (A & B), `rot5 + Q=50/60/75`, `15/15` color grading | **ALL HIT** | `6.57–8.83` | — | `+12.5..+27.5` |
| `H_0` Unmarked (`23` real + synthetic controls) | Forensic `detect()` | **0/23 FP** | `0.00` | — | `<= 0.00` |


## RC16 Verified Red-Team Round 6 Benchmarks (`41/41` Unit Tests + `3/3` Fuzz + `clippy -D warnings`)

| Category | Attack (`MarkProfile::Stealth`, Real Deadlock Assets) | Result | `z_par` | `ln_e` |
| :--- | :--- | :---: | ---: | ---: |
| **In-Place Re-Bake** | `rot 7° + scale 0.92× + BC7` (`loops_gun 1024²` / `loops_cereal 512²`) | **2/2 HIT** | `7.19` / `8.53` | `+14.57` / `+24.38` |
| **Full Theft Pipeline** | `rot 5° + scale 0.96× + gamma 1.15 + BC7` (`gun` / `cereal`) | **2/2 HIT** | `7.99` / `8.56` | `+20.59` / `+24.60` |
| **Combined `GL(2, R)`** | `rot 5° + aniso scale_y = 0.96` (`gun` / `cereal`) | **2/2 HIT** | `7.93` / `8.60` | `+20.11` / `+24.91` |
| **Horizontal Shear** | `2%` & `4%` shear (`gun 1024²` / `cereal 512²`) | **4/4 HIT** | `5.85–8.12` | `+9.02..+23.76` |
| **In-Place `0.95×`** | `sash_bow` (`1024×2048`), `lace_doily` (`512²`), `enamel_fx` (`256²`) | **3/3 HIT** | `8.06–8.82` | `+21.08..+26.72` |
| **Heavy Filters** | `Gauss σ=1.0/1.5`, `Median 3×3`, `Bilateral`, `Unsharp 1.5`, `JPEG Q=30`, `6-bit quant` | **14/14 HIT** | `7.68–8.62` | `+22.59..+29.53` |
| **White-Box Wiener** | Keyless `3×3` & `5×5` local-variance Wiener down to `31.81 dB` (`gun Super2`) | **100% HIT** | `8.30–8.32` | `+27.39..+27.61` |
| **Alpha & Non-Square** | `8/8` real assets under `rot90`, `flip_x`, `1 px` alpha erosion, premultiply round-trip | **ALL HIT** | `7.50–8.83` | `+21.30..+31.20` |
| **Crypto / DoS / RS** | Role confusion (6 roles), cross-author, `RS(12,4)` boundary, `NaN/Inf/0/1e9` unwarp fuzzing, 1-in-1000 dilution (`ln_e=+18.09`) | **ALL PASS** | — | — |


## RC17 Verified 8-DOF `PGL(3, R)` Projective / Keystone Benchmarks (`42/42` Unit Tests + `3/3` Fuzz + `clippy -D warnings`)

| Asset (Mode, `MarkProfile::Stealth`) | Projective Attack | Result | `pilot_z` | `z_par` | `ln_e` |
| :--- | :--- | :---: | ---: | ---: | ---: |
| `loops_gun_color` (`1024²`, `Super2`, `42.93 dB`) | `2%` perspective keystone | **HIT** | `8.58` | `8.01` | `+20.72` |
| `loops_gun_color` (`1024²`, `Super2`, `42.93 dB`) | `4%` perspective keystone | **HIT** | `7.02` | `6.74` | `+11.40` |
| `loops_cereal_color` (`512²`, `P=16`, `42.20 dB`) | `2%` perspective keystone | **HIT** | `12.20` | `8.11` | `+21.07` |
| `loops_cereal_color` (`512²`, `P=16`, `42.20 dB`) | `4%` perspective keystone | **HIT** | `12.31` | `8.06` | `+20.68` |

## RC20–RC25 Red-Team Convergence Ledger (`3cd1f4c`)

### Convergence Gate (2 Consecutive Clean Rounds)

| Round | Target | Severity Counts | Attacks | `H_0` FPs | Idempotency | Fuzz / Safety |
| --- | --- | --- | --- | --- | --- | --- |
| RT10 | RC20 (`76d93bb`) | `0C / 2H / 0M / 1L` | `28/30` (`gun_1024` pincushion & 4% keystone failed) | `0/8` | `3/3` (`0 px`) | `138/138`, `0` panics |
| RT11 | RC21 (`5684258`) | `0C / 0H / 0M / 3L` | `30/30` (`gun_1024`, `cereal_512`, `cereal_1024`) | `0/8` | `3/3` (`0 px`) | `90/90`, `0` panics |
| RT12 | RC21 (`5684258`) | `0C / 1H / 0M / 2L` | `20/24` (`loops_cat_color` `2048²` high-contrast failed) | — | `3/4` | `15/15`, `0` panics |
| RT13 | RC22 (`0a6aa1a`) | `0C / 0H / 1M / 2L` | `34/35` (`cat_2048` `512²` UV-island crops failed) | `0/8` | `4/4` (`0 px`) | `96/96`, `0` panics |
| RT14 | RC23 (`92444bd`) | `0C / 1H / 1M / 1L` | `33/36` (`cat_2048` flip+rot & 2 crops failed) | `0/8` | `4/4` (`0 px`) | `165/165`, `0` panics |
| RT15 | RC24 (`9f1274c`) | `0C / 0H / 1M / 3L` | `35/36` (`cat_2048` `crop(1536,1024)` missed OSD) | `0/8` | `4/4` (`0 px`) | `150/150`, `0` panics |
| **RT16 (Clean #1)** | **RC25 (`3cd1f4c`)** | **`0C / 0H / 0M / 2L`** | **`36/36` PASS** (`gun_1024`, `cereal_512`, `cereal_1024`, `cat_2048` + both `512²` crops) | **`0/8`** | **`4/4` (`0 px`)** | **`96/96`, `0` panics** |
| **RT17 (Clean #2)** | **RC25 (`3cd1f4c`)** | **`0C / 0H / 0M / 0L`** | **`27/27` PASS** (`pannacotta`, `milk_spill`, `enamel_fx`, `loops_kit_color`) | — | **`4/4` (`0 px`)** | **`13/13`, `0` panics** |

### Final RC25 Verified Subsystems (Rounds 16 & 17)
- **Unit & fuzz tests:** `43/43` unit tests + `3/3` fuzz tests (`8,000` cases) + full 13-crate `cargo clippy --workspace --all-targets -- -D warnings` PASS.
- **Safety & constraints:** `#![forbid(unsafe_code)]` active in `crates/mark/src/lib.rs:18`, zero third-party dependencies in `crates/mark/Cargo.toml`, `overflow-checks = true` in workspace `[profile.release]`.
- **Cryptographic isolation & pack MAC:** Wrong-key (`ln_e = 0.000`) and role-confusion (`ln_e = 0.000`) cleanly rejected in forensic mode; `RS(8, 4)` (`70/70` 4-share subsets) and `RS(12, 8)` (exact recovery with 4 erasures) pass all tamper/duplicate/slot-0/mismatch rejections.
- **Binding & stats:** `DQFT` cosine drops from `0.90021` (authentic pair) to `0.78127` (swapped normal); `SE(3)` Plücker mesh binding gives `0` bit error under rigid 3D rotation + translation vs `29` on tampered mesh; `stats.rs` yields `0` panics and `0` `NaN`s on empty, `NaN`, `+inf`, `-inf`, mixed `+inf`/`-inf`, and negative penalties.
- **DoS forensic latency:** `15×17` = `7.28 ms`, `64×64` = `61.25 ms` (well below `500 ms`).

## RC26–RC27 Frontier Torture & Final Convergence Ledger (`2895ba3`)

| Round | Target | Severity Counts | Attacks | `H_0` FPs | Idempotency | Fuzz / Safety |
| --- | --- | --- | --- | --- | --- | --- |
| Torture | RC25 (`3cd1f4c`) | Frontier break map | `29/36` (`gun_1024`), `35/36` (`pannacotta_512`) — exposed `Liquify 16px` (`36.09 dB`) | — | — | — |
| RT18 | RC26 (`6b5b38f`) | `0C / 0H / 1M / 6L` | `26/27` (`gun` `16/20px` & `pannacotta` `16/20/24px` PASS; `cereal_512` `16px` missed after 1 step) | `0/8` | `4/4` (`0 px`) | `156/156`, `0` panics |
| **RT19 (Clean #1)** | **RC27 (`2895ba3`)** | **`0C / 0H / 0M / 5L`** | **`27/27` PASS** (`gun` `16/20px`, `pannacotta` `16/20/24px`, `cereal_512` `16px`, `cat_2048` `6/6` + crops) | **`0/8`** | **`4/4` (`0 px`)** | **`234/234`, `0` panics** |
| **RT20 (Clean #2)** | **RC27 (`2895ba3`)** | **`0C / 0H / 0M / 2L`** | **`25/27` PASS** (`cereal_1024` `16/20px` + `2-mip` + `BC1` + `12% shear` + `±0.12 radial` + `Dual UV-repack`; `milk_spill` `8/10`; `enamel` `3/3`; `kit_2048` `4/4`) | — | **`4/4` (`0 px`)** | **`13/13`, `0` panics** |

### Final RC27 Workspace & Subsystem Verification (`2895ba3`)
- **Tests & lints:** `44/44` unit tests (including `rc26_luma_ou_elastic_liquify_and_safety`) + `3/3` fuzz tests (`8,000` cases) + full 13-crate `cargo clippy --workspace --all-targets -- -D warnings` PASS.
- **Unkillable Frontier Verified (`MarkProfile::Stealth`, `PSNR = 42.18–44.16 dB`):**
  - Non-rigid Liquify / elastic bending up to **`20 px` (`1024²`)** and **`24 px` (`512²`)** via Tier-3e Luma-OU flow.
  - Compound geometric warps: `Dual UV-repack` (both halves independently shifted + rotated `+8°/-12°`, `PSNR = 9.1 dB`), `12% shear + BC7`, `8%–12% keystone`, `barrel/pincushion k1 = ±0.12`, `scale 0.65× + rot 27° + BC7`, `scale 1.45× + rot 37° + BC7`, `rot 23° + 60% center crop + BC7`, `1/16`-area `512×512` UV-island crops of `2048×2048` `loops_cat_color.png`.
  - Extreme signal / codec attacks: `0.25× → 4×` (2 full mip drops) + BC7, `BC1 (DXT1 4bpp)`, `Gaussian σ = 3.0–3.5`, `4-bit posterization (& 0xF0)`, `NLM h = 25 + BC7`, white-box FFT mid-band notch `[0.06..0.25]` (90% attenuation), `gamma = 0.45 / 2.20`, `grayscale`, `R↔B channel swap`.
- **Honest Physical Limits:** Extreme `Liquify 16–20 px` on sparse/low-texture `512²` (`milk_spill_512`), `Liquify >= 24 px` on `1024²`, white-box wideband FFT notch `[0.025..0.25]` (`PSNR = 20.0 dB`, destroys image detail), and `>= 50%` solid/noise repainting on `Super2` textures remain near the information-theoretic floor of `PSNR >= 42 dB` invisible watermarking.
