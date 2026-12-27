//! Extended binary BCH `eBCH(128, 50)` (`26-bit ID + 24-bit role-bound BLAKE3 MAC`, designed
//! distance `d_des = 28`), Full Order-2 + Order-3(16) Ordered Statistics Decoding (OSD),
//! one-sided non-MRB parity Z-score gate (`z_par`), and `GF(2^8)` Reed-Solomon `RS(m, k)`
//! pack-level distributed MAC for commercial recipient fingerprinting.

use crate::v2::crypto::{payload_mac24, KEY_LEN, MAX_MOD_ID_26};

pub const CODE_N: usize = 128;
pub const CODE_K: usize = 50;
pub const CODE_PARITY: usize = CODE_N - CODE_K; // 78 non-MRB parity positions

/// Fast-path one-sided non-MRB parity Z-score floor (`P(Z>=5.50) = 1.90e-8`; combined with
/// 24-bit MAC across 32 salts and 1,836 OSD candidates, union bound `~ 6.6e-11 << 1e-7`).
pub const Z_PAR_FAST_GATE: f64 = 5.50;

/// Bounded forensic-path one-sided non-MRB parity Z-score floor.
pub const Z_PAR_FORENSIC_GATE: f64 = 6.40;

// ---------------------------------------------------------------------------
// GF(2^7) arithmetic for BCH(127, 50, t = 13) -> extended eBCH(128, 50, d >= 28)
// Primitive polynomial: x^7 + x^3 + 1 (0x89)
// ---------------------------------------------------------------------------

const GF128_POLY: u16 = 0x89;

struct Gf128 {
    exp: [u8; 255],
    log: [u8; 128],
}

impl Gf128 {
    fn new() -> Self {
        let mut exp = [0u8; 255];
        let mut log = [0u8; 128];
        let mut x: u16 = 1;
        for i in 0..127 {
            exp[i] = x as u8;
            exp[i + 127] = x as u8;
            log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x80 != 0 {
                x ^= GF128_POLY;
            }
        }
        exp[254] = exp[0];
        Self { exp, log }
    }

    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }

    fn pow(&self, a: u8, p: usize) -> u8 {
        if p == 0 {
            return 1;
        }
        if a == 0 {
            return 0;
        }
        self.exp[(self.log[a as usize] as usize * p) % 127]
    }
}

/// Multiply two binary polynomials represented as LSB-first `Vec<u8>` (0/1 coefficients).
fn poly_mul_gf2(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; a.len() + b.len() - 1];
    for (i, &ca) in a.iter().enumerate() {
        if ca == 0 {
            continue;
        }
        for (j, &cb) in b.iter().enumerate() {
            out[i + j] ^= cb;
        }
    }
    out
}

/// Compute minimal polynomial over GF(2) of `alpha^i` in GF(2^7).
fn minimal_poly_gf2(gf: &Gf128, exp_i: usize) -> Vec<u8> {
    // Cyclotomic coset of exp_i mod 127
    let mut coset = Vec::new();
    let mut cur = exp_i % 127;
    while !coset.contains(&cur) {
        coset.push(cur);
        cur = (cur * 2) % 127;
    }
    // Multiply (x + alpha^c) in GF(2^7)[x]
    let mut poly = vec![1u8];
    for &c in &coset {
        let root = gf.pow(2, c);
        let mut next = vec![0u8; poly.len() + 1];
        for (k, &coef) in poly.iter().enumerate() {
            next[k + 1] ^= coef;
            next[k] ^= gf.mul(coef, root);
        }
        poly = next;
    }
    // All coefficients are in GF(2) ({0, 1})
    for c in &poly {
        debug_assert!(*c <= 1);
    }
    poly
}

/// Compute BCH(127, 50, t=13) generator polynomial of degree `127 - 50 = 77`
/// (product of distinct minimal polynomials of `alpha^1 .. alpha^26`).
fn bch127_50_generator() -> Vec<u8> {
    let gf = Gf128::new();
    let mut seen = [false; 127];
    let mut g = vec![1u8];
    for i in 1..=26 {
        let mut c = i % 127;
        if seen[c] {
            continue;
        }
        while !seen[c] {
            seen[c] = true;
            c = (c * 2) % 127;
        }
        let mp = minimal_poly_gf2(&gf, i);
        g = poly_mul_gf2(&g, &mp);
    }
    assert_eq!(g.len(), 78, "BCH(127, 50) generator must have degree 77");
    g
}

/// Systematic generator matrix for `eBCH(128, 50)`: `rows[i]` is a 128-bit codeword (as `u128`)
/// with systematic bit `i` set at bit position `i` (`0..50`), parity bits at `50..127`,
/// and overall even-parity bit at position `127`.
#[derive(Debug, Clone)]
pub struct Ebch128_50 {
    pub gen_rows: [u128; CODE_K],
}

impl Ebch128_50 {
    pub fn new() -> Self {
        let g = bch127_50_generator();
        let deg = g.len() - 1; // 77
        let mut gen_rows = [0u128; CODE_K];
        for i in 0..CODE_K {
            // Systematic encoding of unit message x^(deg + i): divide x^(deg + i) by g(x)
            let mut rem = vec![0u8; deg + i + 1];
            rem[deg + i] = 1;
            for pos in (deg..rem.len()).rev() {
                if rem[pos] == 1 {
                    for j in 0..=deg {
                        rem[pos - deg + j] ^= g[j];
                    }
                }
            }
            // Bit layout: [0..50] = message bits, [50..127] = parity bits, [127] = overall parity
            let mut row: u128 = 1u128 << i;
            for j in 0..deg {
                if rem[j] == 1 {
                    row |= 1u128 << (CODE_K + j);
                }
            }
            if row.count_ones() % 2 == 1 {
                row |= 1u128 << 127;
            }
            gen_rows[i] = row;
        }
        Self { gen_rows }
    }

    /// Encode a 50-bit message (`u64`, low 50 bits used) into a 128-bit codeword (`u128`).
    pub fn encode_bits(&self, msg50: u64) -> u128 {
        let mut cw = 0u128;
        for i in 0..CODE_K {
            if (msg50 >> i) & 1 == 1 {
                cw ^= self.gen_rows[i];
            }
        }
        cw
    }

    /// Pack `(mod_id_26, mac_24)` into a 50-bit message and encode to 128 bits.
    pub fn encode_payload(
        &self,
        k_author: &[u8; KEY_LEN],
        mod_id_26: u32,
        role: &str,
        salt: u8,
    ) -> Result<u128, String> {
        let mac = payload_mac24(k_author, mod_id_26, role, salt)?;
        let msg50 = (mod_id_26 as u64) | ((mac as u64) << 26);
        Ok(self.encode_bits(msg50))
    }

    /// Unpack a 50-bit message into `(mod_id_26, mac_24)`.
    #[inline]
    pub fn unpack_msg50(msg50: u64) -> (u32, u32) {
        let mod_id = (msg50 as u32) & MAX_MOD_ID_26;
        let mac = ((msg50 >> 26) as u32) & 0x00FF_FFFF;
        (mod_id, mac)
    }

    /// Soft-decision Ordered Statistics Decoding: Full Order-2 + Order-3(top 16)
    /// (`1 + 50 + C(50,2) + C(16,3) = 1 + 50 + 1225 + 560 = 1,836` candidates).
    ///
    /// Enforces:
    /// 1. `n_valid_llr >= 50` (aborts immediately on rank-deficient/flat/tiny textures).
    /// 2. Keyed 24-bit BLAKE3 MAC check bound to `(mod_id_26, role, salt)`.
    /// 3. One-sided non-MRB parity Z-score gate (`z_par >= z_gate`).
    pub fn decode_osd(
        &self,
        llrs: &[f64; CODE_N],
        k_author: &[u8; KEY_LEN],
        role: &str,
        salt: u8,
        z_gate: f64,
    ) -> Option<OsdDecodeResult> {
        // 1. Reject non-finite LLRs immediately (prevents NaN/Inf gate bypass) and enforce valid-LLR floor
        if llrs.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let n_valid = llrs.iter().filter(|&&v| v.abs() > 1e-12).count();
        if n_valid < CODE_K {
            return None;
        }

        // 2. Sort bit positions by descending |LLR|
        let mut order: [usize; CODE_N] = [0; CODE_N];
        for i in 0..CODE_N {
            order[i] = i;
        }
        order.sort_by(|&a, &b| llrs[b].abs().total_cmp(&llrs[a].abs()));

        // 3. Permute generator matrix columns into `order` and row-reduce to find MRB (50 pivots)
        let mut mat = [0u128; CODE_K];
        for r in 0..CODE_K {
            let mut permuted = 0u128;
            for (new_col, &old_col) in order.iter().enumerate() {
                if (self.gen_rows[r] >> old_col) & 1 == 1 {
                    permuted |= 1u128 << new_col;
                }
            }
            mat[r] = permuted;
        }

        let mut col_perm = order;
        let mut pivot_row = 0usize;
        for col in 0..CODE_N {
            if pivot_row == CODE_K {
                break;
            }
            // Find row >= pivot_row with bit `col` set
            if let Some(found) = (pivot_row..CODE_K).find(|&r| (mat[r] >> col) & 1 == 1) {
                mat.swap(pivot_row, found);
                // Swap column `col` with column `pivot_row` if needed so MRB is in 0..CODE_K
                if col != pivot_row {
                    col_perm.swap(pivot_row, col);
                    for row in mat.iter_mut() {
                        let b1 = (*row >> pivot_row) & 1;
                        let b2 = (*row >> col) & 1;
                        if b1 != b2 {
                            *row ^= (1u128 << pivot_row) | (1u128 << col);
                        }
                    }
                }
                // Eliminate all other rows in column `pivot_row`
                let piv_val = mat[pivot_row];
                for r in 0..CODE_K {
                    if r != pivot_row && ((mat[r] >> pivot_row) & 1 == 1) {
                        mat[r] ^= piv_val;
                    }
                }
                pivot_row += 1;
            }
        }
        if pivot_row < CODE_K {
            return None;
        }

        // Permuted LLRs and hard decisions in MRB order
        let mut p_llr = [0.0f64; CODE_N];
        for i in 0..CODE_N {
            p_llr[i] = llrs[col_perm[i]];
        }
        let mut hard_mrb = 0u64;
        for i in 0..CODE_K {
            if p_llr[i] < 0.0 {
                // Convention: bit 0 -> +1.0, bit 1 -> -1.0
                hard_mrb |= 1u64 << i;
            }
        }

        // Base codeword for order-0 (MRB hard decision)
        let mut base_cw = 0u128;
        for i in 0..CODE_K {
            if (hard_mrb >> i) & 1 == 1 {
                base_cw ^= mat[i];
            }
        }

        // Scale LLRs by global max_abs so huge finite LLRs (>1e154) cannot overflow to Inf
        let max_abs = p_llr.iter().map(|v| v.abs()).fold(0.0f64, f64::max);
        if max_abs <= 1e-18 || !max_abs.is_finite() {
            return None;
        }
        let mut s_llr = [0.0f64; CODE_N];
        for i in 0..CODE_N {
            s_llr[i] = p_llr[i] / max_abs;
        }

        // Precompute non-MRB LLR normalization denominator for exact one-sided z_par
        let mut non_mrb_sq = 0.0f64;
        for j in CODE_K..CODE_N {
            non_mrb_sq += s_llr[j] * s_llr[j];
        }
        if !non_mrb_sq.is_finite() || non_mrb_sq <= 1e-18 {
            return None;
        }
        let non_mrb_norm = non_mrb_sq.sqrt();

        let mut best: Option<OsdDecodeResult> = None;

        // Helper to evaluate a permuted codeword candidate
        let mut eval_candidate = |perm_cw: u128| {
            // Compute non-MRB parity correlation z_par first (fast NaN-safe filter)
            let mut dot_par = 0.0f64;
            for j in CODE_K..CODE_N {
                let sign = if (perm_cw >> j) & 1 == 0 { 1.0 } else { -1.0 };
                dot_par += sign * s_llr[j];
            }
            let z_par = dot_par / non_mrb_norm;
            if !z_par.is_finite() || z_par < z_gate {
                return;
            }
            // Full soft correlation for ranking among passing candidates
            let mut full_score = dot_par;
            for j in 0..CODE_K {
                let sign = if (perm_cw >> j) & 1 == 0 { 1.0 } else { -1.0 };
                full_score += sign * s_llr[j];
            }
            if !full_score.is_finite() {
                return;
            }
            // Unpermute to original bit order to read systematic message bits 0..50
            let mut orig_msg50 = 0u64;
            for (new_col, &old_col) in col_perm.iter().enumerate() {
                if old_col < CODE_K && ((perm_cw >> new_col) & 1 == 1) {
                    orig_msg50 |= 1u64 << old_col;
                }
            }
            let (mod_id, mac) = Self::unpack_msg50(orig_msg50);
            if let Ok(expected_mac) = payload_mac24(k_author, mod_id, role, salt) {
                if mac == expected_mac {
                    let take = match &best {
                        None => true,
                        Some(prev) => full_score > prev.soft_score,
                    };
                    if take {
                        best = Some(OsdDecodeResult {
                            mod_id,
                            z_par,
                            soft_score: full_score,
                            n_valid_llr: n_valid,
                        });
                    }
                }
            }
        };

        // Order-0 (1 candidate)
        eval_candidate(base_cw);

        // Order-1 (50 candidates)
        for i in 0..CODE_K {
            eval_candidate(base_cw ^ mat[i]);
        }

        // Order-2 (1,225 candidates)
        for i in 0..CODE_K {
            let cw_i = base_cw ^ mat[i];
            for j in (i + 1)..CODE_K {
                eval_candidate(cw_i ^ mat[j]);
            }
        }

        // Order-3 on the 16 least-reliable MRB positions (`CODE_K - 16 .. CODE_K`, 560 candidates)
        let o3_start = CODE_K - 16;
        for i in o3_start..CODE_K {
            let cw_i = base_cw ^ mat[i];
            for j in (i + 1)..CODE_K {
                let cw_ij = cw_i ^ mat[j];
                for k in (j + 1)..CODE_K {
                    eval_candidate(cw_ij ^ mat[k]);
                }
            }
        }

        best
    }
}

impl Default for Ebch128_50 {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OsdDecodeResult {
    pub mod_id: u32,
    pub z_par: f64,
    pub soft_score: f64,
    pub n_valid_llr: usize,
}

// ---------------------------------------------------------------------------
// GF(2^8) Reed-Solomon RS(m, k) Pack-Level Distributed MAC (Commercial Mode)
// Primitive polynomial: x^8 + x^4 + x^3 + x^2 + 1 (0x11D)
// ---------------------------------------------------------------------------

const GF256_POLY: u16 = 0x11D;

#[derive(Debug, Clone)]
pub struct Gf256 {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Gf256 {
    pub fn new() -> Self {
        let mut exp = [0u8; 512];
        let mut log = [0u8; 256];
        let mut x: u16 = 1;
        for i in 0..255 {
            exp[i] = x as u8;
            exp[i + 255] = x as u8;
            log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= GF256_POLY;
            }
        }
        exp[510] = exp[0];
        exp[511] = exp[1];
        Self { exp, log }
    }

    #[inline]
    pub fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }

    #[inline]
    pub fn inv(&self, a: u8) -> u8 {
        assert_ne!(a, 0);
        self.exp[255 - self.log[a as usize] as usize]
    }
}

impl Default for Gf256 {
    fn default() -> Self {
        Self::new()
    }
}

/// Evaluate a 16-bit share (2 bytes) of a 64-bit (`k=4`) or 128-bit (`k=8`) pack MAC
/// at deterministic evaluation point `slot_idx` (`1..=255`).
pub fn rs_pack_share(mac_bytes: &[u8], slot_idx: u8) -> Result<[u8; 2], String> {
    if slot_idx == 0 {
        return Err("RS evaluation slot_idx must be in 1..=255".into());
    }
    if mac_bytes.len() != 8 && mac_bytes.len() != 16 {
        return Err("pack MAC must be 8 bytes (64-bit) or 16 bytes (128-bit)".into());
    }
    let gf = Gf256::new();
    let k = mac_bytes.len() / 2; // 4 or 8
    let mut out = [0u8; 2];
    for lane in 0..2 {
        // Horner evaluation of polynomial sum_{j=0..k-1} c_j * x^j
        let mut acc = 0u8;
        for j in (0..k).rev() {
            acc = gf.mul(acc, slot_idx) ^ mac_bytes[j * 2 + lane];
        }
        out[lane] = acc;
    }
    Ok(out)
}

/// Reconstruct a 64-bit (`k=4`) or 128-bit (`k=8`) pack MAC from any `k` distinct
/// `(slot_idx, [u8; 2])` shares via exact Lagrange interpolation over `GF(2^8)`.
pub fn rs_pack_reconstruct(shares: &[(u8, [u8; 2])], k: usize) -> Result<Vec<u8>, String> {
    if k != 4 && k != 8 {
        return Err("k must be 4 (64-bit) or 8 (128-bit)".into());
    }
    if shares.len() < k {
        return Err(format!("need at least {k} shares, got {}", shares.len()));
    }
    let pts = &shares[..k];
    for i in 0..k {
        if pts[i].0 == 0 {
            return Err("invalid slot_idx 0".into());
        }
        for j in (i + 1)..k {
            if pts[i].0 == pts[j].0 {
                return Err("duplicate slot_idx in shares".into());
            }
        }
    }
    let gf = Gf256::new();
    let mut mac = vec![0u8; k * 2];

    // Solve k×k Vandermonde system via Gaussian elimination over GF(2^8)
    for lane in 0..2 {
        let mut aug = vec![vec![0u8; k + 1]; k];
        for r in 0..k {
            let x = pts[r].0;
            let mut p = 1u8;
            for c in 0..k {
                aug[r][c] = p;
                p = gf.mul(p, x);
            }
            aug[r][k] = pts[r].1[lane];
        }
        for col in 0..k {
            let piv = (col..k)
                .find(|&r| aug[r][col] != 0)
                .ok_or_else(|| "singular Vandermonde system".to_string())?;
            aug.swap(col, piv);
            let inv_p = gf.inv(aug[col][col]);
            for c in col..=k {
                aug[col][c] = gf.mul(aug[col][c], inv_p);
            }
            for r in 0..k {
                if r != col && aug[r][col] != 0 {
                    let f = aug[r][col];
                    for c in col..=k {
                        let sub = gf.mul(f, aug[col][c]);
                        aug[r][c] ^= sub;
                    }
                }
            }
        }
        for j in 0..k {
            mac[j * 2 + lane] = aug[j][k];
        }
    }
    Ok(mac)
}
