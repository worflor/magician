# Maker's Mark (`magician sign` / `magician verify`)

Magician embeds an invisible, cryptographically authenticated authorship watermark into a mod's colour textures at source time and verifies it directly inside compiled Source 2 VPKs (`.vtex_c` and `.vmdl_c`).

**Mark v2** (`crates/mark/src/v2/`) is a pure-Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies, `overflow-checks = true` in release) blind watermarking engine wired end-to-end into `magician sign`, `magician verify`, and the `build`/`release` reports while remaining backward-compatible with Mark v1.

---

## 1. Workflow & CLI

### Signing an addon (`magician sign`)

```bash
# The public mark, with Mark v2 on top of it
export MAGICIAN_MARK_SECRET="your-private-author-secret"
magician sign <addon|dir> [--key NAME] [--mod NAME] [--date YYYY-MM-DD] \
                          [--profile stealth|fortress] [--dry-run] [--force]

# The older second mark in place of Mark v2
# (with MAGICIAN_MARK_SECRET unset, the public mark goes on alone)
magician sign <addon|dir> --legacy-v1
```

- **Key resolution**: `--key NAME`, else `[mark] key` in `mod.toml`, else `[mod] author`, else the key recorded in an existing `magician.signed` manifest. Magician has no default key.
- **Profiles**:
  - `stealth` (default): the lighter of the two. On real skin textures, both marks together measure 41 to 45 dB PSNR, a mean ΔE2000 under 0.8.
  - `fortress`: more strength, for heavy recompression, posterization or aggressive crops.
- **Idempotency**: Re-running `magician sign` without `--force` detects already-signed textures (requiring matching `mod_id_26` for v2) and skips them without double-embedding.
- **Manifest (`magician.signed`)**: Records the signing engine, key, mod ID, date, per-texture FNV-64 hash, status, `normal_chirality` (when a paired `TextureNormal` is present), and `# mesh` `SE(3)` Plücker binding records for any `.vmdl_c` models found in the addon. It is left as it is when nothing in it would change. A mod's addon holds model sources, so `magician release` records its models' bindings from the pak it built, in a `magician.signed` beside the pak, each with the FNV-64 of the compiled model.
- **In a release**: `sign = true` under `[mark]` in `mod.toml` has every `magician release` sign its addons' sources before it compiles them. It names each file it writes, and it is refused before anything is compiled when `MAGICIAN_MARK_SECRET` is not set, or when `--no-compile` would package textures that aren't signed. `sign = "public"` asks for the public mark alone. With no `sign` in the file, a release of a mod that was signed once and has since changed ends by naming the sources that lost their mark.
- **Sources without a mark** are listed under one of three headings. `not for the mark` is what the mark keeps off (below). `limit of the mark` is art with nothing wrong with it: too little of it is opaque, light enough and clear of alpha edges, or the pattern does not survive its compression, and the line gives the numbers (how many pixels can carry it, where the rest went, the score it reads after BC7 and the score needed). `file to fix` is a source Magician can't read.
- **Speed**: textures are worked out on every core (`MAGICIAN_THREADS=N` for fewer), with the same result whatever their number. An answer that no carrier holds is kept in the manifest, and taken again while the source, its alpha and normal maps, the settings and Magician's version are the same. The secret is not part of what is kept: a texture that still reads as signed with it shows it is the same one, and without such a texture everything is tried again.

### Verifying a compiled VPK (`magician verify`)

```bash
# Fast tier (~65–170 ms per 512²–1024² texture)
magician verify <pak.vpk> [--key NAME] [--prefix P] [--sample N] [--summary] \
                          [--against <unsigned.vpk>] [--mod NAME]... [--json]

# Forensic tier (enables D4, crop, rotation, affine, projective, radial, and elastic recovery)
magician verify <pak.vpk> --forensic [--json]
```

- `verify` reads the public mark with the author's key, and Mark v2 as well when `MAGICIAN_MARK_SECRET` is set. The secret must be long and random: everything else about the mark is public.
- `magician build` and `magician release` automatically run fast-tier Mark v2 + v1 verification over every packaged colour texture via `mark_report`.
- A model whose binding no longer fits is a `MISMATCH`, and the line says whether it is the model the binding was recorded from (`same_model` in JSON), so an old record is told from a changed model. A model with no binding on record is named too.
- **JSON contract (`magician.verify/1`)**: All existing v1 fields are preserved; Mark v2 adds additive fields (`engine`, `z_par`, `ln_e_value`, `salt_index`, `carrier_mode`, `mod_id_26`, `v2_pooled`, `mesh_bindings`) so existing consumers (`mcp/server.py`, contract tests) remain unaffected.

---

## Two marks

| | Made from | Who can check it | Survives |
|---|---|---|---|
| Public (v1) | the author's key, usually their name | anyone who knows the name | compression, shrinking to a quarter |
| Keyed (v2) | `MAGICIAN_MARK_SECRET` | only whoever holds the secret | compression, and with `--forensic` crops, turns and warps |

A texture that can't carry one still gets the other. Signing again adds only what is missing.

---

## 2. Source 2 Material, Texture & VFX Safety

`crates/mark/src/addon.rs` inspects the addon's materials and texture definitions before touching a single pixel:

- **KV1 & KV3 `.vmat` discovery**: Uses `resource::material::from_source` (with a normalized KV1 fallback for partial fragments) and `expected_slot` to respect `F_TRANSLUCENT` and `F_ALPHA_TEST` channel packing.
- **Zero alpha corruption**: Embedding modifies only colour channels in OkLab and preserves every alpha byte bit-for-bit (`0` alpha texels modified). When external `TextureTranslucency` or `TextureMetalness` maps pack into `g_tColor.a`, a 32 px separable-dilated edge guard mask (`EmbedOptions.guard_mask`) zeroes watermark gain around mask edges to prevent BC7 block-endpoint bleed. Glass that is evenly see-through has no edges, so it takes the mark.
- **Automatic exclusions**:
  - Additive-blend VFX materials (`F_ADDITIVE_BLEND`, `F_ADDITIVE`, or `"additive"` shaders) — skipped to prevent dark-lift glow artifacts.
  - VFX colour ramps and LUTs (`ramp`, `_lut`, `/lut`, `gradient`, `color_curve`) across both `.vmat` and `.vtex` inputs.
  - Light cookies / gobos, `.mks` sprite-sheet frames, and compiled `.vtex_c` sprite sheets (`resource::sheet::sheet`).
  - Non-colour compiled formats (`ATI1N`, `ATI2N`, `BC6H`).
- **Container hygiene**:
  - `is_ycocg()` inspects only parsed `RED2`/`REDI` metadata blocks (never raw pixel payloads) to undo Source 2 YCoCg-DXT5 storage on Panorama portraits.
  - `png.rs` drops palette-dependent `bKGD`/`hIST`/`PLTE`/`tRNS` chunks when converting indexed PNGs to non-indexed RGB/RGBA.

---

## 3. Mathematical Architecture

### 3.1 Perceptual Carrier (`oklab.rs`, `carrier.rs`)

Watermarking operates in **OkLab** on the luminance-dominated projection $C = 0.90 L + 0.05 a + 0.05 b$, using exact-COLA (constant overlap-add) raised-cosine macro-cells on an aperiodic SplitMix64/BLAKE3 coordinate lattice. Payload cells (even parity `cx + cy`) and synchronization pilot cells (odd parity `cx + cy`) are strictly disjoint (sample-split), preventing synchronization peaks from inflating payload Z-scores.

| Mode | Period $P$ | Stride | Super-cell | Selection Rule | Payload Cells / Bit (typical) |
|---|---:|---:|---:|---|---:|
| `RaisedCosine4` | 4 | 2 | 1×1 | $\min(W,H) < 128$ or $< 24{,}576$ opaque px | 8 (at 64²) |
| `RaisedCosine8` | 8 | 4 | 1×1 | Default for $128 \le \min(W,H) < 768$ (incl. `512²`) | **63** (at 512²) |
| `RaisedCosine16` | 16 | 8 | 1×1 | $\min(W,H) \ge 768$ and $\ge 393{,}216$ opaque px | 36 (at 768²) |
| `RaisedCosine16Super2` | 16 | 8 | 2×2 | $\min(W,H) \ge 1024$ and $\ge 524{,}288$ opaque px | 16 (24×24 flat-top plateaus, NLM-resilient) |

- **Contrast masking**: a pixel takes 0.65 to all of the carrier by the spread of lightness in the 9×9 around it, because a pattern shows on flat paint and hides in detail. Where that leaves a texture under the forensic gate (`z_par` 6.40), `sign` raises the floor until it clears it, up to full strength.
- **Quantization**: Unbiased Bernoulli delta-only rounding (`bernoulli_round_u8`) eliminates 8-bit sRGB rounding bias without dithering untouched pixels.
- **Detection whitening**: Residuals are high-pass filtered, Huber-clipped at $2.2\times$ median, weighted by Neyman-Pearson inverse-variance $w_i = 1 / (1 + v_i / s)$ anchored at $s = \max(2 \cdot q_{25}(v), 10^{-5})$, and post-clipped at $2.0\times$ median. This suppresses high-contrast fur/seam outliers without starving moderately textured cells on `512²` organic or masonry assets.

### 3.2 Cryptographic Payload & Error Correction (`crypto.rs`, `ecc.rs`)

- **Key schedule**: Pure-Rust BLAKE3 with distinct null-terminated domain prefixes (`tex\0`, `salt-select\0`, `ebch-mac24\0`, `pack-mac128\0`, `sync-pilot-v2\0`, `payload-carrier-v2\0`, `bernoulli-round-seed\0`).
- **Salt palette**: 32 salts (`select_salt` uses `hash[0] % 32`, zero modulo bias), giving cross-texture independence without requiring the filename at verification time.
- **Payload (50 bits)**: `mod_id_26` (26 bits, derived from the mod name via `mod_id_26`) concatenated with a 24-bit keyed role-bound MAC (`payload_mac24(k_author, mod_id_26, role, salt)`).
- **ECC**: Systematic extended binary BCH code **`eBCH(128, 50)`** ($d_{\min} = 28$, guaranteed hard-decision correction up to $t = 13$ bit errors), decoded via soft-decision **Order-3(24) Ordered Statistics Decoding (OSD)** evaluating $1 + 50 + \binom{50}{2} + \binom{24}{3} = 3{,}300$ candidate codewords.
- **Decision gates**:
  - `Z_PAR_FAST_GATE = 5.50` ($\Phi(-5.50) = 1.90 \times 10^{-8}$; union bound over $3{,}300 \times 32$ candidates with 24-bit MAC is $1.20 \times 10^{-10}$ Gaussian / $1.70 \times 10^{-9}$ Hoeffding).
  - `Z_PAR_FORENSIC_GATE = 6.40` ($\Phi(-6.40) = 7.77 \times 10^{-11}$; union bound $4.89 \times 10^{-13}$ Gaussian / $8.03 \times 10^{-12}$ Hoeffding).

### 3.3 E-Value Calibration & Pack Pooling (`stats.rs`)

- **Per-texture e-value (`z_to_log_evalue`)**: Uniform mixture over $\lambda \in \{1, 2, 3, 4, 6, 8\}$ of $\exp(\lambda Z - \tfrac{1}{2}\lambda^2 - \text{penalty})$, which integrates to $\mathbb{E}_{H_0}[E] = 1.000000$ under exact $\mathcal{N}(0, 1)$, penalized by $\ln(32 \cdot 3) + \text{tier\_penalty}$ (`50.0.ln()` for Tier-3 forensic unwarps).
- **Pack-level pooling**:
  - `combine_salt_bucket_log_e`: Averages e-values within each salt bucket (conservative under within-salt correlation) and multiplies across distinct occupied salt buckets (valid when distinct host textures have conditionally independent noise across salts). Only salt-locked detections contribute to buckets.
  - `combine_arbitrary_dependence_log_e`: Arithmetic mean of e-values (Vovk–Wang), valid under **arbitrary** dependence across textures or repeated crops of the same image.
  - `e_bh_discoveries`: Wang–Ramdas (2022) e-BH procedure for pack-wide FDR control.

### 3.4 Multi-Tier Geometric & Elastic Synchronization (`fft.rs`, `sync.rs`, `rst.rs`, `elastic.rs`)

1. **Tier-1 / Tier-2 (Fast, default)**: Direct grid extraction + local sub-pixel offset scan; Radix-2 / Bluestein 2D FFT and symmetric MM-DFT sub-pixel phase correlation (`half = (win - 1) / 2`) for arbitrary translation and toroidal UV-wrap recovery.
2. **Tier-3 (Forensic, `--forensic`)**:
   - **Tier-3a**: `D4` dihedral group (90°/180°/270° rotations & flips) + arbitrary crops via `ForensicD4Cache` & `LinearCanvasCache`.
   - **Tier-3b**: Log-polar Fourier–Mellin RST sync (arbitrary rotation + isotropic scale + handedness flip) with local-variance weighting.
   - **Tier-3c**: Anisotropic scale (`match_aniso_scale`), 6-DoF general affine (`refine_affine_2x2`), and 8-DoF projective keystone homography (`PGL(3, R)` with 2nd-pass residual affine composition).
   - **Tier-3d**: Radial barrel/pincushion lens distortion (`refine_radial_k1`).
   - **Tier-3e**: Non-rigid elastic / Liquify flow solver (`elastic.rs`) using a separable 2D Associative Ornstein-Uhlenbeck Markov-Field smoother (`ou_smooth_1d` / `ou_smooth_2d`), 4-step anchored fixed-point refinement with output-space halting, and a positive-Jacobian monotonicity guard preventing coordinate folding on small textures.

### 3.5 Cross-Asset Bindings (`binding.rs`)

- **Albedo–Normal binding**: Supports both `NormalEncoding::TangentRgb` (authoring PNG/TGA) and `NormalEncoding::HemiOctahedralRg` (compiled Source 2 `g_tNormalRoughness`, decoding oct-encoded RG while ignoring roughness in B). Computes a resolution-agnostic, box-averaged Complex Cross-Power Spectrum Magnitude between albedo luminance and tangent-plane normals `(nx, ny)`, plus normal holonomy chirality (`normal_holonomy_chirality_encoded`).
- **`SE(3)` Mesh binding**: Extracts LOD-0 geometry from `.vmdl_c` via `mesh::parse()?.surfaces(0)`, computes an area-weighted centroid (invariant to local tessellation density), deduplicates undirected edges, projects edge Plücker moment distances into a 127-bin linear soft-binned histogram, and XORs against the `BCH(127, 50)` codeword of `(mod_id_26 || mac24)` to emit a 128-bit helper mask (`# mesh` in `magician.signed`). Verification passes at `<= 6 / 127` Hamming errors.

---

## 4. Empirical Stress-Test Summary & Known Limits

Measured in `--release` on realistic organic PBR and masonry PBR textures, plus 30 adversarial unmarked/wrong-key $H_0$ textures:

No alpha byte is changed, and a fast-tier check takes 65 to 170 ms for a 512² or 1024² texture.

The figures below are for Mark v2 alone at full strength on flat paint (`flat_share` 1.0).

### Robustness & Breaking Thresholds

- **Codecs & Quantization**: Survives **BC1**, **BC7**, **JPEG DCT down to Q40** (`z_par = 7.69–8.61`), and **posterization down to 32 levels** (Stealth) / **16 levels** (Fortress). Breaks at 8-level posterization (PSNR 28 dB).
- **Photometric & Filtering**: Survives **gamma `0.6`–`1.6`**, **contrast `±35%`**, **brightness `±25`**, **hue `±30°`**, **full grayscale**, **Gaussian blur up to $\sigma = 1.6$**, **unsharp mask**, and **Gaussian noise up to $\sigma = 20$**.
- **Geometric & Elastic (`--forensic`)**: Recovers **arbitrary rotations** (`17°`, `43°`, lock error `~0.1°`, `z_par = 6.77–7.54`), **50% crops** (Fortress `z_par = 7.08`), **projective keystone**, **general affine**, and **non-rigid elastic warps** (`amp = 4 px` hits on Fast path at `z_par = 6.36`; breaks on Stealth by `amp = 8 px`).
- **512² Organic & Masonry Textures**: Switching `512²` from `RaisedCosine16` (15.5 cells/bit) to `RaisedCosine8` (63 cells/bit) with `q25` Neyman-Pearson $1/(1+v/s)$ weighting eliminated the `512²` clean-embed under-sampling cliff — both Stealth and Fortress pass clean and BC7 round-trips.
- **False Positives ($H_0$)**: **0 / 30 false positives** in both Fast and Forensic modes across checkerboards (4/8/16 px), diagonal stripes, concentric rings, zone plates, Voronoi, fBm, gradients, flat solids, halftone grids, 80%-transparent cutouts, and wrong-key marked textures (max $H_0$ `z_par = 0.00`, `ln_e = 0.00`).
- **Known Operational Limits**:
  - **Tiny textures (`64×64`, `96×96`) & extreme sparse alpha cutouts (`80%` transparent under BC7)**: Insufficient opaque cells for standalone single-texture authentication; rely on VPK-level pooling across the mod's texture set.
  - **Forensic miss latency**: Confirmed hits return in ~1–4 s, whereas worst-case forensic *misses* on non-flat `1024²` textures take ~10–30 s on 2 CPU cores (flat/cutout textures short-circuit in ~0.3 s). Use fast mode for routine `build`/`release` checks and reserve `--forensic` for disputed or suspected tampered assets.
