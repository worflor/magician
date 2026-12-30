# Maker's Mark (`magician sign` / `magician verify`)

Magician embeds an invisible, cryptographically authenticated authorship watermark into a mod's colour textures at source time and verifies it directly inside compiled Source 2 VPKs (`.vtex_c` and `.vmdl_c`).

**Mark v2** (`crates/mark/src/v2/`) is a pure-Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies, `overflow-checks = true` in release) blind watermarking engine used by `magician sign`, `magician verify`, and the `build` and `release` reports alongside the public Mark v1 layer.

## 1. Workflow & CLI

### Signing an addon (`magician sign`)

```bash
# Public mark with Mark v2 layered over it
export MAGICIAN_MARK_SECRET="your-private-author-secret"
magician sign <addon|dir> [--key NAME] [--mod NAME] [--date YYYY-MM-DD] \
                          [--profile stealth|fortress] [--dry-run] [--force]

# Legacy second mark in place of Mark v2
# (with MAGICIAN_MARK_SECRET unset, only the public mark is embedded)
magician sign <addon|dir> --legacy-v1
```

- **Key resolution**: `--key NAME`, else `[mark] key` in `mod.toml`, else `[mod] author`, else the key recorded in an existing `magician.signed` manifest. Magician has no default key.
- **Profiles**:
  - `stealth` (default): lighter embedding strength. On real skin textures, both marks together measure 41 to 45 dB PSNR with a mean $\Delta E_{2000}$ under 0.8.
  - `fortress`: higher embedding strength for heavy recompression, posterization, or aggressive crops.
- **Idempotency**: Re-running `magician sign` without `--force` detects already-signed textures (requiring a matching `mod_id_26` for v2) and skips them without double-embedding.
- **Manifest (`magician.signed`)**: Records the signing engine, key, mod ID, date, per-texture FNV-64 hash, status, `normal_chirality` (when a paired `TextureNormal` is present), and `# mesh` `SE(3)` Plücker binding records for any `.vmdl_c` models found in the addon. The manifest is left untouched when nothing in it would change. Because a mod's addon holds model sources rather than compiled models, `magician release` records model bindings from the pak it built into a `magician.signed` beside the pak, each with the FNV-64 of the compiled model.
- **In a release**: Setting `sign = true` under `[mark]` in `mod.toml` makes `magician release` sign each addon's sources before compiling. It prints each file it writes and refuses before compiling if `MAGICIAN_MARK_SECRET` is unset or if `--no-compile` would package unsigned textures. `sign = "public"` requests the public mark alone. Without `sign` in `mod.toml`, releasing a previously signed mod whose sources have since changed ends by listing the sources that lost their mark.
- **Sources without a mark** are grouped under three headings: `not for the mark` (excluded asset types listed below), `limit of the mark` (valid art with too few opaque, light-enough, edge-clear pixels, or whose pattern does not survive compression; the line prints pixel counts, where the rest went, the post-BC7 score, and the required score), and `file to fix` (sources Magician cannot read).
- **Speed**: Textures are processed across all CPU cores (`MAGICIAN_THREADS=N` to cap concurrency) with deterministic output regardless of thread count. A result where no carrier fits is cached in the manifest and reused while the source, its alpha and normal maps, settings, and Magician's version stay the same. The secret is not stored in the cache: a texture that still verifies under the current secret proves the secret matches; without one, every source is tried again.

### Verifying a compiled VPK (`magician verify`)

```bash
# Fast tier (~65-170 ms per 512^2-1024^2 texture)
magician verify <pak.vpk> [--key NAME] [--prefix P] [--sample N] [--summary] \
                          [--against <unsigned.vpk>] [--mod NAME]... [--json]

# Forensic tier (enables D4, crop, rotation, affine, projective, radial, and elastic recovery)
magician verify <pak.vpk> --forensic [--json]
```

- `verify` checks the public mark with the author's key, and checks Mark v2 when `MAGICIAN_MARK_SECRET` is set. The secret needs high entropy (at least 128 bits); everything else about the algorithm is public.
- `magician build` and `magician release` automatically run fast-tier Mark v2 and v1 verification across every packaged colour texture.
- A model whose mesh binding no longer fits reports `MISMATCH`, and notes whether the compiled bytes still match the recorded model (`same_model` in JSON) to separate a stale record from a modified model. Models with no recorded binding are listed as well.
- **JSON contract (`magician.verify/1`)**: Preserves all v1 fields and adds `engine`, `z_par`, `ln_e_value`, `salt_index`, `carrier_mode`, `mod_id_26`, `v2_pooled`, and `mesh_bindings`.

## Two marks

| | Made from | Who can check it | Survives |
|---|---|---|---|
| Public (v1) | the author's key, usually their name | anyone who knows the name | compression, downscaling to a quarter |
| Keyed (v2) | `MAGICIAN_MARK_SECRET` | only whoever holds the secret | compression, and with `--forensic` crops, rotations, and warps |

A texture that can only hold one of the two still receives that one. Re-signing adds only what is missing.

## 2. Source 2 Material, Texture & VFX Safety

`crates/mark/src/addon.rs` inspects the addon's materials and texture definitions before modifying any pixel:

- **KV1 & KV3 `.vmat` discovery**: Uses `resource::material::from_source` (with a normalized KV1 fallback for partial fragments) and `expected_slot` to respect `F_TRANSLUCENT` and `F_ALPHA_TEST` channel packing.
- **Zero alpha corruption**: Embedding modifies only colour channels in OkLab and leaves every source alpha byte untouched (`0` alpha texels modified). When external `TextureTranslucency` or `TextureMetalness` maps pack into `g_tColor.a`, a 32 px separable-dilated edge guard mask (`EmbedOptions.guard_mask`) zeroes watermark gain around mask edges to prevent BC7 block-endpoint bleed. Inside `carrier.rs`, a separate 4×4 mixed-alpha block guard protects solid-interior cutouts (enabled when at least 4,096 pixels sit in uniform-opaque 4×4 blocks). Evenly translucent glass has no edges and takes the mark normally.
- **Automatic exclusions**:
  - Additive-blend VFX materials (`F_ADDITIVE_BLEND`, `F_ADDITIVE`, or `"additive"` shaders), skipped to avoid dark-lift glow artifacts.
  - VFX colour ramps and LUTs (`ramp`, `_lut`, `/lut`, `gradient`, `color_curve`) across both `.vmat` and `.vtex` inputs.
  - Light cookies / gobos, `.mks` sprite-sheet frames, and compiled `.vtex_c` sprite sheets (`resource::sheet::sheet`).
  - Non-colour compiled formats (`ATI1N`, `ATI2N`, `BC6H`).
- **Container hygiene**:
  - `is_ycocg()` inspects only parsed `RED2`/`REDI` metadata blocks (never raw pixel payloads) to undo Source 2 YCoCg-DXT5 storage on Panorama portraits.
  - `png.rs` drops palette-dependent `bKGD`, `hIST`, `PLTE`, and `tRNS` chunks when writing non-indexed RGB/RGBA PNGs.

## 3. Mathematical Architecture

### 3.1 Perceptual Carrier (`oklab.rs`, `carrier.rs`)

Watermarking operates in **OkLab** on the luminance-dominated projection $C = 0.90 L + 0.05 a + 0.05 b$, using exact-COLA (constant overlap-add) raised-cosine macro-cells on an aperiodic SplitMix64/BLAKE3 coordinate lattice. Payload cells (even parity `cx + cy`) and synchronization pilot cells (odd parity `cx + cy`) are disjoint (sample-split), so synchronization peaks cannot inflate payload Z-scores.

| Mode | Period $P$ | Stride | Super-cell | Selection Rule | Payload Cells / Bit (typical) |
|---|---:|---:|---:|---|---:|
| `RaisedCosine4` | 4 | 2 | 1×1 | $\min(W,H) < 128$ or $< 24{,}576$ opaque px | 8 (at 64²) |
| `RaisedCosine8` | 8 | 4 | 1×1 | Default for $128 \le \min(W,H) < 768$ (incl. `512²`) | **63** (at 512²) |
| `RaisedCosine16` | 16 | 8 | 1×1 | $\min(W,H) \ge 768$ and $\ge 393{,}216$ opaque px | 36 (at 768²) |
| `RaisedCosine16Super2` | 16 | 8 | 2×2 | $\min(W,H) \ge 1024$ and $\ge 524{,}288$ opaque px | 16 (24×24 flat-top plateaus, NLM-resilient) |

- **Contrast masking**: Each pixel takes between 0.65 and 1.0 of the carrier based on lightness spread in its 9×9 neighbourhood, hiding energy in detail and softening it on flat paint. When that leaves a texture below the forensic gate (`z_par = 6.40`), `sign` raises the floor up to full strength until it clears.
- **Dark-luminance clamp**: Gain ramps linearly from `0.0` at $L \le 0.04$ to `1.0` at $L \ge 0.16$ to avoid near-black $\Delta E_{\text{ok}}$ spikes.
- **Quantization**: Unbiased Bernoulli delta-only rounding (`bernoulli_round_u8`) eliminates 8-bit sRGB rounding bias without dithering untouched pixels.
- **Detection whitening**: Residuals are high-pass filtered, Huber-clipped at $2.2\times$ median, weighted by inverse variance $w_i = 1 / (1 + v_i / s)$ anchored at $s = \max(2 \cdot q_{25}(v), 10^{-5})$, and post-clipped at $2.0\times$ median. This damps high-contrast fur and seam outliers without starving moderately textured cells on `512²` assets.

### 3.2 Cryptographic Payload & Error Correction (`crypto.rs`, `ecc.rs`)

- **Key schedule**: Pure-Rust BLAKE3 with distinct null-terminated domain prefixes (`tex\0`, `ebch-mac24\0`, `pack-mac128\0`, `sync-pilot-v2\0`, `payload-carrier-v2\0`).
- **Salt palette**: 32 salts (`select_salt` uses `hash[0] % 32`, zero modulo bias), giving cross-texture independence without needing the filename at verification time.
- **Payload (50 bits)**: 26-bit mod identifier (`mod_id_26`, FNV-1a over lowercased ASCII mod name) and a 24-bit keyed role-bound MAC (`payload_mac24(k_author, mod_id_26, role, salt)`).
- **ECC**: Systematic extended binary BCH code **`eBCH(128, 50)`** ($d_{\min} = 28$, hard-decision correction up to $t = 13$ bit errors), decoded with soft-decision **Order-3(24) Ordered Statistics Decoding (OSD)** over $1 + 50 + \binom{50}{2} + \binom{24}{3} = 3{,}300$ candidate codewords.
- **Decision gates**:
  - `Z_PAR_FAST_GATE = 5.50` ($\Phi(-5.50) = 1.90 \times 10^{-8}$; union bound over $3{,}300 \times 32$ candidates with 24-bit MAC is $1.20 \times 10^{-10}$ Gaussian / $1.70 \times 10^{-9}$ Hoeffding).
  - `Z_PAR_FORENSIC_GATE = 6.40` ($\Phi(-6.40) = 7.77 \times 10^{-11}$; union bound $4.89 \times 10^{-13}$ Gaussian / $8.03 \times 10^{-12}$ Hoeffding).
  - On the primary forensic path, when independent sample-split synchronization is strongly locked (`sync_z >= 9.0` and `pilot_z >= 7.0`), `z_gate` relaxes to `4.75` to recover small UV-island crops; when `sync_z >= 8.0` or `pilot_z` exceeds the mode threshold (`6.0` for `Super2`, `7.5` otherwise), `z_gate` is `5.50`.

### 3.3 E-Value Calibration & Pack Pooling (`stats.rs`)

- **Per-texture e-value (`z_to_log_evalue`)**: Uniform mixture over $\lambda \in \{1, 2, 3, 4, 6, 8\}$ of $\exp(\lambda Z - \tfrac{1}{2}\lambda^2 - \text{penalty})$, integrating to $\mathbb{E}_{H_0}[E] = 1.000000$ under $\mathcal{N}(0, 1)$. Penalties reflect the search space: $\ln(32 \cdot 3)$ on Tier-1 fast hits, `penalty_forensic` $= \ln(32 \cdot 8 \cdot |\text{eligible\_modes}| \cdot 4)$ on Tier-2 forensic hits, plus $\ln(2)$ for linear-canvas crop search and $\ln(24)$ for Tier-3 geometric or elastic unwarps. Unverified misses are capped at $\ln E \le 0$.
- **Pack-level pooling**:
  - `combine_salt_bucket_log_e`: Averages e-values within each salt bucket (conservative under within-salt correlation) and multiplies across distinct occupied salt buckets (valid when distinct textures have conditionally independent noise across salts). Only salt-locked detections contribute.
  - `combine_arbitrary_dependence_log_e`: Arithmetic mean of e-values (Vovk-Wang), valid under arbitrary dependence across textures or repeated crops of the same image.
  - `e_bh_discoveries`: Wang-Ramdas (2022) e-BH procedure for pack-wide FDR control.

### 3.4 Multi-Tier Geometric & Elastic Synchronization (`fft.rs`, `sync.rs`, `rst.rs`, `elastic.rs`)

1. **Tier-1 / Tier-2 (Fast, default)**: Direct grid extraction and local sub-pixel offset scan; Radix-2 and Bluestein 2D FFT plus symmetric MM-DFT sub-pixel phase correlation (`half = (win - 1) / 2`) for arbitrary translation and toroidal UV-wrap recovery.
2. **Tier-3 (Forensic, `--forensic`)**:
   - **Tier-3a**: `D4` dihedral group (90°/180°/270° rotations and flips) and arbitrary crops via `ForensicD4Cache` and `LinearCanvasCache`.
   - **Tier-3b**: Log-polar Fourier-Mellin RST sync (arbitrary rotation, isotropic scale, and handedness flip) with local-variance weighting.
   - **Tier-3c**: Anisotropic scale (`match_aniso_scale`), 6-DoF general affine (`refine_affine_2x2`), and 8-DoF projective keystone homography (`PGL(3, R)` with 2nd-pass residual affine composition).
   - **Tier-3d**: Radial barrel and pincushion lens distortion (`refine_radial_k1`).
   - **Tier-3e**: Non-rigid elastic / Liquify flow solver (`elastic.rs`, active on images from `256²` up to `1024 px` per side) using a separable 2D Associative Ornstein-Uhlenbeck Markov-Field smoother (`ou_smooth_1d` / `ou_smooth_2d`, `ell = 1.8`, `prior_p = 0.04`), gated by a 32-salt excess-peak floor, with up to 4 anchored fixed-point refinement steps and a positive-Jacobian monotonicity guard.

### 3.5 Cross-Asset Bindings (`binding.rs`)

- **Albedo-Normal binding**: Supports `NormalEncoding::TangentRgb` (authoring PNG/TGA) and `NormalEncoding::HemiOctahedralRg` (compiled Source 2 `g_tNormalRoughness`, decoding oct-encoded RG while ignoring roughness in B). Computes a resolution-agnostic, box-averaged Complex Cross-Power Spectrum Magnitude between albedo luminance and tangent-plane normals `(nx, ny)`, plus normal holonomy chirality (`normal_holonomy_chirality_encoded`).
- **`SE(3)` Mesh binding**: Extracts LOD-0 geometry from `.vmdl_c` via `mesh::parse()?.surfaces(0)`, computes an area-weighted centroid (invariant to local tessellation density), deduplicates undirected edges, projects edge Plücker moment distances into a 127-bin linear soft-binned histogram, and XORs against the `BCH(127, 50)` codeword of `(mod_id_26 << 24) | mac24` to emit a 128-bit helper mask (`# mesh` in `magician.signed`). Verification passes at `<= 6 / 127` Hamming errors.

## 4. Empirical Stress-Test Summary & Known Limits

Measured in `--release` on realistic organic PBR and masonry PBR textures, plus 30 adversarial unmarked/wrong-key $H_0$ textures. The figures below are for Mark v2 alone at full strength on flat paint (`flat_share = 1.0`).

### Robustness & Breaking Thresholds

- **Codecs & Quantization**: Survives **BC1**, **BC7**, **JPEG DCT down to Q40** (`z_par = 7.69-8.61`), and **posterization down to 32 levels** (Stealth) or **16 levels** (Fortress). Breaks at 8-level posterization (PSNR 28 dB).
- **Photometric & Filtering**: Survives **gamma `0.6`-`1.6`**, **contrast `±35%`**, **brightness `±25`**, **hue `±30°`**, **full grayscale**, **Gaussian blur up to $\sigma = 1.6$**, **unsharp mask**, and **Gaussian noise up to $\sigma = 20$**.
- **Geometric & Elastic (`--forensic`)**: Recovers **arbitrary rotations** (`17°`, `43°`, lock error `~0.1°`, `z_par = 6.77-7.54`), **50% crops** (Fortress `z_par = 7.08`), **projective keystone**, **general affine**, and **non-rigid elastic warps** (`amp = 4 px` hits on Fast path at `z_par = 6.36`; Stealth breaks by `amp = 8 px` on flat-paint synthetic tests, and reaches `20-24 px` on textured Deadlock assets via Tier-3e).
- **512² Organic & Masonry Textures**: At `512²`, `RaisedCosine8` (63 cells/bit) paired with `q25` inverse-variance $1/(1+v/s)$ weighting clears both clean and BC7 round-trips on Stealth and Fortress.
- **False Positives ($H_0$)**: **0 / 30 false positives** in both Fast and Forensic modes across checkerboards (4/8/16 px), diagonal stripes, concentric rings, zone plates, Voronoi, fBm, gradients, flat solids, halftone grids, 80%-transparent cutouts, and wrong-key marked textures (max $H_0$ `z_par = 0.00`, `ln_e = 0.00`).
- **Known Operational Limits**:
  - **Tiny textures (`64×64`, `96×96`) & extreme sparse alpha cutouts (`80%` transparent under BC7)**: Too few opaque cells for standalone single-texture authentication; rely on VPK-level pooling across the mod's texture set.
  - **Forensic miss latency**: Confirmed hits return in ~1-4 s, while worst-case forensic *misses* on non-flat `1024²` textures take ~10-30 s on 2 CPU cores (flat and cutout textures short-circuit in ~0.3 s). Fast mode is the default for routine `build` and `release` checks; reserve `--forensic` for disputed or suspected tampered assets.
