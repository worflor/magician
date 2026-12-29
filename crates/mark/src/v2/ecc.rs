//! Extended binary BCH `eBCH(128, 50)` (`26-bit ID + 24-bit role-bound BLAKE3 MAC`, designed
//! distance `d_des = 28`), cached via `OnceLock`, Full Order-2 + Order-3(24) OSD (`3,300`
//! candidates with fast differential `dot_par`), one-sided non-MRB `z_par` gate, and `GF(2^8)`
//! Reed-Solomon `RS(m, k)` pack-level distributed MAC with full extra-share consistency checking.

use std::sync::OnceLock;

use crate::v2::crypto::{payload_mac24, KEY_LEN, MAX_MOD_ID_26, SALT_PALETTE_SIZE};

pub const CODE_N: usize = 128;
pub const CODE_K: usize = 50;
pub const CODE_PARITY: usize = CODE_N - CODE_K; // 78 non-MRB parity positions
pub const OSD3_WINDOW: usize = 24;

/// Fast-path one-sided non-MRB parity Z-score floor (`P(Z>=5.50) = 1.90e-8`; combined with
/// 24-bit MAC across 32 salts and 3,300 OSD candidates, union bound `~ 6.6e-11 << 1e-7`).
pub const Z_PAR_FAST_GATE: f64 = 5.50;

/// Bounded forensic-path one-sided non-MRB parity Z-score floor.
pub const Z_PAR_FORENSIC_GATE: f64 = 6.40;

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

fn minimal_poly_gf2(gf: &Gf128, exp_i: usize) -> Vec<u8> {
    let mut coset = Vec::new();
    let mut cur = exp_i % 127;
    while !coset.contains(&cur) {
        coset.push(cur);
        cur = (cur * 2) % 127;
    }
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
    poly
}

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

static EBCH_GLOBAL: OnceLock<Ebch128_50> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct Ebch128_50 {
    pub gen_rows: [u128; CODE_K],
}

impl Ebch128_50 {
    /// Return a globally cached `&'static Ebch128_50` instance (zero per-call reconstruction cost).
    pub fn global() -> &'static Self {
        EBCH_GLOBAL.get_or_init(Self::new)
    }

    pub fn new() -> Self {
        let g = bch127_50_generator();
        let deg = g.len() - 1;
        let mut gen_rows = [0u128; CODE_K];
        for i in 0..CODE_K {
            let mut rem = vec![0u8; deg + i + 1];
            rem[deg + i] = 1;
            for pos in (deg..rem.len()).rev() {
                if rem[pos] == 1 {
                    for j in 0..=deg {
                        rem[pos - deg + j] ^= g[j];
                    }
                }
            }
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

    pub fn encode_bits(&self, msg50: u64) -> u128 {
        let mut cw = 0u128;
        for i in 0..CODE_K {
            if (msg50 >> i) & 1 == 1 {
                cw ^= self.gen_rows[i];
            }
        }
        cw
    }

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

    #[inline]
    pub fn unpack_msg50(msg50: u64) -> (u32, u32) {
        let mod_id = (msg50 as u32) & MAX_MOD_ID_26;
        let mac = ((msg50 >> 26) as u32) & 0x00FF_FFFF;
        (mod_id, mac)
    }

    /// The code with its most reliable positions first, reduced so those carry the message: the rows, and which position
    /// each column was.
    fn most_reliable(&self, llrs: &[f64; CODE_N]) -> Option<([u128; CODE_K], [usize; CODE_N])> {
        let mut order: [usize; CODE_N] = [0; CODE_N];
        for i in 0..CODE_N {
            order[i] = i;
        }
        order.sort_by(|&a, &b| llrs[b].abs().total_cmp(&llrs[a].abs()));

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
            if let Some(found) = (pivot_row..CODE_K).find(|&r| (mat[r] >> col) & 1 == 1) {
                mat.swap(pivot_row, found);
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
        Some((mat, col_perm))
    }

    /// How strongly a reading holds a codeword that is already known: the score `decode_osd` gives it, on the positions
    /// that do not carry the message, whether or not enough of them are right to decode. 0 where nothing can be read.
    pub fn parity_z(&self, llrs: &[f64; CODE_N], codeword: u128) -> f64 {
        if llrs.iter().any(|v| !v.is_finite()) {
            return 0.0;
        }
        let Some((_, col_perm)) = self.most_reliable(llrs) else { return 0.0 };
        let (mut dot, mut sq) = (0.0f64, 0.0f64);
        for &j in &col_perm[CODE_K..] {
            dot += if (codeword >> j) & 1 == 0 { llrs[j] } else { -llrs[j] };
            sq += llrs[j] * llrs[j];
        }
        if sq > 0.0 { dot / sq.sqrt() } else { 0.0 }
    }

    /// Soft-decision Ordered Statistics Decoding: Full Order-2 + Order-3(24) (`3,300` candidates).
    ///
    /// Uses differential non-MRB parity correlation (iterating only over set bits of the parity
    /// mask difference via `trailing_zeros`) and rejects non-finite LLRs / invalid salts up front.
    pub fn decode_osd(
        &self,
        llrs: &[f64; CODE_N],
        k_author: &[u8; KEY_LEN],
        role: &str,
        salt: u8,
        z_gate: f64,
    ) -> Option<OsdDecodeResult> {
        if salt >= SALT_PALETTE_SIZE || !z_gate.is_finite() {
            return None;
        }
        if llrs.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let n_valid = llrs.iter().filter(|&&v| v.abs() > 1e-12).count();
        if n_valid < CODE_K {
            return None;
        }

        let (mat, col_perm) = self.most_reliable(llrs)?;

        let mut p_llr = [0.0f64; CODE_N];
        for i in 0..CODE_N {
            p_llr[i] = llrs[col_perm[i]];
        }
        let max_abs = p_llr.iter().map(|v| v.abs()).fold(0.0f64, f64::max);
        if !max_abs.is_finite() || max_abs <= 1e-18 {
            return None;
        }
        let mut s_llr = [0.0f64; CODE_N];
        for i in 0..CODE_N {
            s_llr[i] = p_llr[i] / max_abs;
        }

        let mut hard_mrb = 0u64;
        for i in 0..CODE_K {
            if s_llr[i] < 0.0 {
                hard_mrb |= 1u64 << i;
            }
        }

        let mut base_cw = 0u128;
        for i in 0..CODE_K {
            if (hard_mrb >> i) & 1 == 1 {
                base_cw ^= mat[i];
            }
        }

        let mut non_mrb_sq = 0.0f64;
        let mut base_dot_par = 0.0f64;
        let mut base_signed_par = [0.0f64; CODE_PARITY];
        for k in 0..CODE_PARITY {
            let j = CODE_K + k;
            non_mrb_sq += s_llr[j] * s_llr[j];
            let signed = if (base_cw >> j) & 1 == 0 {
                s_llr[j]
            } else {
                -s_llr[j]
            };
            base_signed_par[k] = signed;
            base_dot_par += signed;
        }
        if !non_mrb_sq.is_finite() || non_mrb_sq <= 1e-18 {
            return None;
        }
        let non_mrb_norm = non_mrb_sq.sqrt();
        let dot_par_gate = z_gate * non_mrb_norm;

        let mut best: Option<OsdDecodeResult> = None;

        // Fast differential candidate evaluator: flips only set bits of `(perm_cw ^ base_cw) >> CODE_K`
        let mut eval_candidate = |perm_cw: u128| {
            let mut diff_par = (perm_cw ^ base_cw) >> CODE_K;
            let mut dot_par = base_dot_par;
            while diff_par != 0 {
                let tz = diff_par.trailing_zeros() as usize;
                dot_par -= 2.0 * base_signed_par[tz];
                diff_par &= diff_par - 1;
            }
            if !dot_par.is_finite() || dot_par < dot_par_gate {
                return;
            }
            let z_par = dot_par / non_mrb_norm;
            if !z_par.is_finite() || z_par < z_gate {
                return;
            }
            let mut full_score = dot_par;
            for j in 0..CODE_K {
                let sign = if (perm_cw >> j) & 1 == 0 { 1.0 } else { -1.0 };
                full_score += sign * s_llr[j];
            }
            if !full_score.is_finite() {
                return;
            }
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

        // Order-0 (1)
        eval_candidate(base_cw);
        // Order-1 (50)
        for i in 0..CODE_K {
            eval_candidate(base_cw ^ mat[i]);
        }
        // Order-2 (1,225)
        for i in 0..CODE_K {
            let cw_i = base_cw ^ mat[i];
            for j in (i + 1)..CODE_K {
                eval_candidate(cw_i ^ mat[j]);
            }
        }
        // Order-3 on 24 least-reliable MRB positions (2,024)
        let o3_start = CODE_K - OSD3_WINDOW;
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
// GF(2^8) Reed-Solomon RS(m, k) Pack-Level Distributed MAC (cached via OnceLock)
// ---------------------------------------------------------------------------

const GF256_POLY: u16 = 0x11D;
static GF256_GLOBAL: OnceLock<Gf256> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct Gf256 {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Gf256 {
    pub fn global() -> &'static Self {
        GF256_GLOBAL.get_or_init(Self::new)
    }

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

pub fn rs_pack_share(mac_bytes: &[u8], slot_idx: u8) -> Result<[u8; 2], String> {
    if slot_idx == 0 {
        return Err("RS evaluation slot_idx must be in 1..=255".into());
    }
    if mac_bytes.len() != 8 && mac_bytes.len() != 16 {
        return Err("pack MAC must be 8 bytes (64-bit) or 16 bytes (128-bit)".into());
    }
    let gf = Gf256::global();
    let k = mac_bytes.len() / 2;
    let mut out = [0u8; 2];
    for lane in 0..2 {
        let mut acc = 0u8;
        for j in (0..k).rev() {
            acc = gf.mul(acc, slot_idx) ^ mac_bytes[j * 2 + lane];
        }
        out[lane] = acc;
    }
    Ok(out)
}

/// Reconstruct a 64-bit (`k=4`) or 128-bit (`k=8`) pack MAC from `>= k` distinct shares.
/// Validates **all** provided shares (rejecting `slot_idx == 0`, duplicates, or inconsistent extra shares).
pub fn rs_pack_reconstruct(shares: &[(u8, [u8; 2])], k: usize) -> Result<Vec<u8>, String> {
    if k != 4 && k != 8 {
        return Err("k must be 4 (64-bit) or 8 (128-bit)".into());
    }
    if shares.len() < k {
        return Err(format!("need at least {k} shares, got {}", shares.len()));
    }
    // Validate ALL shares for slot_idx != 0 and uniqueness
    let mut seen = [false; 256];
    for &(slot, _) in shares {
        if slot == 0 {
            return Err("invalid slot_idx 0".into());
        }
        if seen[slot as usize] {
            return Err(format!("duplicate slot_idx {slot} in shares"));
        }
        seen[slot as usize] = true;
    }

    let pts = &shares[..k];
    let gf = Gf256::global();
    let mut mac = vec![0u8; k * 2];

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

    // Verify any extra shares `shares[k..]` match the reconstructed polynomial
    for &(slot, expected) in &shares[k..] {
        let check = rs_pack_share(&mac, slot)?;
        if check != expected {
            return Err(format!("inconsistent extra share at slot_idx {slot}"));
        }
    }

    Ok(mac)
}
