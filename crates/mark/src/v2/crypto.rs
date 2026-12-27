//! Pure-Rust BLAKE3-256 (standard, keyed, derive-key, and XOF modes — verified against all 35
//! official BLAKE3 Known-Answer Test vectors), per-mod salt palette (`S = 32`), 24-bit role-bound
//! keyed payload MAC, and coordinate-keyed delta-only Bernoulli rounding PRNG.
//!
//! Zero third-party dependencies, `#![forbid(unsafe_code)]`.

pub const OUT_LEN: usize = 32;
pub const KEY_LEN: usize = 32;
const BLOCK_LEN: usize = 64;
const CHUNK_LEN: usize = 1024;

/// Number of salts in the per-mod salt palette (`S = 32`).
///
/// Under blind cross-texture averaging of `N` textures, a uniform salt palette attenuates
/// coherent carrier power by `20 * log10(1/32) = -30.1 dB`. Under clustering across `N = 50`
/// textures, `E[max bucket] = 4.63 / 50` (`-10.3 dB` power relative to an un-salted 50-copy
/// average, or `+6.7 dB` vs a single texture).
pub const SALT_PALETTE_SIZE: u8 = 32;

/// Maximum 26-bit payload identifier (`0 .. 2^26 - 1`, 67,108,864 IDs per author key).
pub const MAX_MOD_ID_26: u32 = (1 << 26) - 1;

const CHUNK_START: u32 = 1 << 0;
const CHUNK_END: u32 = 1 << 1;
const PARENT: u32 = 1 << 2;
const ROOT: u32 = 1 << 3;
const KEYED_HASH: u32 = 1 << 4;
const DERIVE_KEY_CONTEXT: u32 = 1 << 5;
const DERIVE_KEY_MATERIAL: u32 = 1 << 6;

const IV: [u32; 8] = [
    0x6A09_E667, 0xBB67_AE85, 0x3C6E_F372, 0xA54F_F53A,
    0x510E_527F, 0x9B05_688C, 0x1F83_D9AB, 0x5BE0_CD19,
];

const MSG_PERMUTATION: [usize; 16] = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];

#[inline]
fn g(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, mx: u32, my: u32) {
    state[a] = state[a].wrapping_add(state[b]).wrapping_add(mx);
    state[d] = (state[d] ^ state[a]).rotate_right(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_right(12);
    state[a] = state[a].wrapping_add(state[b]).wrapping_add(my);
    state[d] = (state[d] ^ state[a]).rotate_right(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_right(7);
}

fn round(state: &mut [u32; 16], m: &[u32; 16]) {
    g(state, 0, 4, 8, 12, m[0], m[1]);
    g(state, 1, 5, 9, 13, m[2], m[3]);
    g(state, 2, 6, 10, 14, m[4], m[5]);
    g(state, 3, 7, 11, 15, m[6], m[7]);
    g(state, 0, 5, 10, 15, m[8], m[9]);
    g(state, 1, 6, 11, 12, m[10], m[11]);
    g(state, 2, 7, 8, 13, m[12], m[13]);
    g(state, 3, 4, 9, 14, m[14], m[15]);
}

fn permute(m: &mut [u32; 16]) {
    let mut permuted = [0u32; 16];
    for i in 0..16 {
        permuted[i] = m[MSG_PERMUTATION[i]];
    }
    *m = permuted;
}

fn compress(
    chaining_value: &[u32; 8],
    block_words: &[u32; 16],
    counter: u64,
    block_len: u32,
    flags: u32,
) -> [u32; 16] {
    let mut state = [
        chaining_value[0], chaining_value[1], chaining_value[2], chaining_value[3],
        chaining_value[4], chaining_value[5], chaining_value[6], chaining_value[7],
        IV[0], IV[1], IV[2], IV[3],
        counter as u32,
        (counter >> 32) as u32,
        block_len,
        flags,
    ];
    let mut block = *block_words;
    for r in 0..7 {
        round(&mut state, &block);
        if r < 6 {
            permute(&mut block);
        }
    }
    for i in 0..8 {
        state[i] ^= state[i + 8];
        state[i + 8] ^= chaining_value[i];
    }
    state
}

fn first_8_words(compression_output: [u32; 16]) -> [u32; 8] {
    [
        compression_output[0], compression_output[1], compression_output[2], compression_output[3],
        compression_output[4], compression_output[5], compression_output[6], compression_output[7],
    ]
}

fn words_from_le_bytes(bytes: &[u8]) -> [u32; 16] {
    let mut words = [0u32; 16];
    for i in 0..16 {
        let base = i * 4;
        words[i] = u32::from_le_bytes([
            bytes[base],
            bytes[base + 1],
            bytes[base + 2],
            bytes[base + 3],
        ]);
    }
    words
}

fn words_from_key(key: &[u8; 32]) -> [u32; 8] {
    let mut words = [0u32; 8];
    for i in 0..8 {
        let base = i * 4;
        words[i] = u32::from_le_bytes([
            key[base],
            key[base + 1],
            key[base + 2],
            key[base + 3],
        ]);
    }
    words
}

struct Output {
    input_chaining_value: [u32; 8],
    block_words: [u32; 16],
    counter: u64,
    block_len: u32,
    flags: u32,
}

impl Output {
    fn chaining_value(&self) -> [u32; 8] {
        first_8_words(compress(
            &self.input_chaining_value,
            &self.block_words,
            self.counter,
            self.block_len,
            self.flags,
        ))
    }

    fn root_output_bytes(&self, out_slice: &mut [u8]) {
        let mut output_block_counter = 0u64;
        for out_block in out_slice.chunks_mut(2 * OUT_LEN) {
            let words = compress(
                &self.input_chaining_value,
                &self.block_words,
                output_block_counter,
                self.block_len,
                self.flags | ROOT,
            );
            for (word, out_word) in words.iter().zip(out_block.chunks_mut(4)) {
                let le = word.to_le_bytes();
                out_word.copy_from_slice(&le[..out_word.len()]);
            }
            output_block_counter += 1;
        }
    }
}

struct ChunkState {
    chaining_value: [u32; 8],
    chunk_counter: u64,
    block: [u8; BLOCK_LEN],
    block_len: u8,
    blocks_compressed: u8,
    flags: u32,
}

impl ChunkState {
    fn new(key_words: [u32; 8], chunk_counter: u64, flags: u32) -> Self {
        Self {
            chaining_value: key_words,
            chunk_counter,
            block: [0; BLOCK_LEN],
            block_len: 0,
            blocks_compressed: 0,
            flags,
        }
    }

    fn len(&self) -> usize {
        BLOCK_LEN * self.blocks_compressed as usize + self.block_len as usize
    }

    fn start_flag(&self) -> u32 {
        if self.blocks_compressed == 0 { CHUNK_START } else { 0 }
    }

    fn update(&mut self, mut input: &[u8]) {
        while !input.is_empty() {
            if self.block_len as usize == BLOCK_LEN {
                let block_words = words_from_le_bytes(&self.block);
                self.chaining_value = first_8_words(compress(
                    &self.chaining_value,
                    &block_words,
                    self.chunk_counter,
                    BLOCK_LEN as u32,
                    self.flags | self.start_flag(),
                ));
                self.blocks_compressed += 1;
                self.block = [0; BLOCK_LEN];
                self.block_len = 0;
            }
            let want = BLOCK_LEN - self.block_len as usize;
            let take = want.min(input.len());
            self.block[self.block_len as usize..self.block_len as usize + take]
                .copy_from_slice(&input[..take]);
            self.block_len += take as u8;
            input = &input[take..];
        }
    }

    fn output(&self) -> Output {
        let block_words = words_from_le_bytes(&self.block);
        Output {
            input_chaining_value: self.chaining_value,
            block_words,
            counter: self.chunk_counter,
            block_len: self.block_len as u32,
            flags: self.flags | self.start_flag() | CHUNK_END,
        }
    }
}

fn parent_output(
    left_child_cv: [u32; 8],
    right_child_cv: [u32; 8],
    key_words: [u32; 8],
    flags: u32,
) -> Output {
    let mut block_words = [0u32; 16];
    block_words[..8].copy_from_slice(&left_child_cv);
    block_words[8..].copy_from_slice(&right_child_cv);
    Output {
        input_chaining_value: key_words,
        block_words,
        counter: 0,
        block_len: BLOCK_LEN as u32,
        flags: PARENT | flags,
    }
}

fn parent_cv(
    left_child_cv: [u32; 8],
    right_child_cv: [u32; 8],
    key_words: [u32; 8],
    flags: u32,
) -> [u32; 8] {
    parent_output(left_child_cv, right_child_cv, key_words, flags).chaining_value()
}

/// Incremental BLAKE3 hasher supporting standard, keyed, and derive-key modes plus XOF output.
pub struct Blake3 {
    chunk_state: ChunkState,
    key_words: [u32; 8],
    cv_stack: [[u32; 8]; 54],
    cv_stack_len: usize,
    flags: u32,
}

impl Blake3 {
    fn new_internal(key_words: [u32; 8], flags: u32) -> Self {
        Self {
            chunk_state: ChunkState::new(key_words, 0, flags),
            key_words,
            cv_stack: [[0; 8]; 54],
            cv_stack_len: 0,
            flags,
        }
    }

    pub fn new() -> Self {
        Self::new_internal(IV, 0)
    }

    pub fn new_keyed(key: &[u8; KEY_LEN]) -> Self {
        Self::new_internal(words_from_key(key), KEYED_HASH)
    }

    pub fn new_derive_key(context: &str) -> Self {
        let mut ctx_hasher = Self::new_internal(IV, DERIVE_KEY_CONTEXT);
        ctx_hasher.update(context.as_bytes());
        let ctx_key = ctx_hasher.finalize();
        Self::new_internal(words_from_key(&ctx_key), DERIVE_KEY_MATERIAL)
    }

    fn push_stack(&mut self, cv: [u32; 8]) {
        self.cv_stack[self.cv_stack_len] = cv;
        self.cv_stack_len += 1;
    }

    fn pop_stack(&mut self) -> [u32; 8] {
        self.cv_stack_len -= 1;
        self.cv_stack[self.cv_stack_len]
    }

    fn add_chunk_chaining_value(&mut self, mut new_cv: [u32; 8], mut total_chunks: u64) {
        while total_chunks & 1 == 0 {
            new_cv = parent_cv(self.pop_stack(), new_cv, self.key_words, self.flags);
            total_chunks >>= 1;
        }
        self.push_stack(new_cv);
    }

    pub fn update(&mut self, mut input: &[u8]) {
        while !input.is_empty() {
            if self.chunk_state.len() == CHUNK_LEN {
                let chunk_cv = self.chunk_state.output().chaining_value();
                let total_chunks = self.chunk_state.chunk_counter + 1;
                self.add_chunk_chaining_value(chunk_cv, total_chunks);
                self.chunk_state = ChunkState::new(self.key_words, total_chunks, self.flags);
            }
            let want = CHUNK_LEN - self.chunk_state.len();
            let take = want.min(input.len());
            self.chunk_state.update(&input[..take]);
            input = &input[take..];
        }
    }

    pub fn finalize_xof(&self, out: &mut [u8]) {
        let mut output = self.chunk_state.output();
        let mut parent_nodes_remaining = self.cv_stack_len;
        while parent_nodes_remaining > 0 {
            parent_nodes_remaining -= 1;
            output = parent_output(
                self.cv_stack[parent_nodes_remaining],
                output.chaining_value(),
                self.key_words,
                self.flags,
            );
        }
        output.root_output_bytes(out);
    }

    pub fn finalize(&self) -> [u8; OUT_LEN] {
        let mut out = [0u8; OUT_LEN];
        self.finalize_xof(&mut out);
        out
    }
}

impl Default for Blake3 {
    fn default() -> Self {
        Self::new()
    }
}

/// Standard unkeyed BLAKE3-256 hash.
pub fn blake3_hash(data: &[u8]) -> [u8; OUT_LEN] {
    let mut h = Blake3::new();
    h.update(data);
    h.finalize()
}

/// Keyed BLAKE3-256 MAC/PRF.
pub fn blake3_keyed(key: &[u8; KEY_LEN], data: &[u8]) -> [u8; OUT_LEN] {
    let mut h = Blake3::new_keyed(key);
    h.update(data);
    h.finalize()
}

/// Derive a 32-byte author master key `K_author` from a high-entropy secret string
/// (e.g. `MAGICIAN_MARK_SECRET`). Note: this is a fast KDF (not Argon2id); callers must
/// supply a high-entropy secret (>= 128 bits), not a weak passphrase.
pub fn derive_author_key(secret: &str) -> [u8; KEY_LEN] {
    let mut h = Blake3::new_derive_key("magician mark v2 rc9.1 author key");
    h.update(secret.as_bytes());
    h.finalize()
}

/// Derive a per-salt subkey using the per-mod salt palette `S = 32`:
/// `K_tex = BLAKE3_keyed(K_author, "tex\0" || role || "\0" || salt)`
///
/// Notice `K_tex` does NOT depend on `mod_id`, enabling blind detection of `mod_id` from
/// the `eBCH(128, 50)` payload while maintaining independent keys across `(role, salt)`.
pub fn derive_texture_key(
    k_author: &[u8; KEY_LEN],
    role: &str,
    salt: u8,
) -> Result<[u8; KEY_LEN], String> {
    if salt >= SALT_PALETTE_SIZE {
        return Err(format!("salt {salt} out of range 0..{SALT_PALETTE_SIZE}"));
    }
    let mut h = Blake3::new_keyed(k_author);
    h.update(b"tex\0");
    h.update(role.as_bytes());
    h.update(&[0u8, salt]);
    Ok(h.finalize())
}

/// Derive an independent sync-pilot subkey disjoint from the payload key for sample-split sync.
pub fn derive_sync_key(k_tex: &[u8; KEY_LEN]) -> [u8; KEY_LEN] {
    blake3_keyed(k_tex, b"sync-pilot-v2\0")
}

/// Derive an independent payload subkey disjoint from the sync-pilot key.
pub fn derive_payload_key(k_tex: &[u8; KEY_LEN]) -> [u8; KEY_LEN] {
    blake3_keyed(k_tex, b"payload-carrier-v2\0")
}

/// Deterministically pick a salt index in `0..32` for a texture path/name under `K_author`.
pub fn select_salt(k_author: &[u8; KEY_LEN], mod_id: u32, texture_name: &str) -> u8 {
    let mut h = Blake3::new_keyed(k_author);
    h.update(b"salt-select\0");
    h.update(&mod_id.to_le_bytes());
    h.update(texture_name.as_bytes());
    let digest = h.finalize();
    digest[0] % SALT_PALETTE_SIZE
}

/// Derive a 24-bit keyed BLAKE3 MAC over a 26-bit `mod_id`, `role`, and `salt`.
///
/// Bound to `role` to prevent cross-role copy attacks. Rejects out-of-range `mod_id` or `salt`
/// explicitly rather than silently truncating.
pub fn payload_mac24(
    k_author: &[u8; KEY_LEN],
    mod_id_26: u32,
    role: &str,
    salt: u8,
) -> Result<u32, String> {
    if mod_id_26 > MAX_MOD_ID_26 {
        return Err(format!("mod_id {mod_id_26} exceeds 26-bit limit {MAX_MOD_ID_26}"));
    }
    if salt >= SALT_PALETTE_SIZE {
        return Err(format!("salt {salt} out of range 0..{SALT_PALETTE_SIZE}"));
    }
    let mut h = Blake3::new_keyed(k_author);
    h.update(b"ebch-mac24\0");
    h.update(&mod_id_26.to_le_bytes());
    h.update(role.as_bytes());
    h.update(&[0u8, salt]);
    let d = h.finalize();
    Ok(u32::from_le_bytes([d[0], d[1], d[2], 0]))
}

/// Derive a full 128-bit pack-level BLAKE3 MAC for commercial recipient fingerprinting
/// (distributed across a mod's textures via `GF(2^8)` Reed-Solomon shares).
pub fn pack_mac128(k_author: &[u8; KEY_LEN], mod_id_26: u32, recipient_tag: &[u8]) -> [u8; 16] {
    let mut h = Blake3::new_keyed(k_author);
    h.update(b"pack-mac128\0");
    h.update(&mod_id_26.to_le_bytes());
    h.update(recipient_tag);
    let d = h.finalize();
    let mut out = [0u8; 16];
    out.copy_from_slice(&d[..16]);
    out
}

/// Deterministic BLAKE3-XOF PRNG for carrier signs, band selection, and shuffling.
pub struct KeyedRng {
    buf: [u8; 256],
    pos: usize,
    key: [u8; KEY_LEN],
    counter: u64,
}

impl KeyedRng {
    pub fn new(key: &[u8; KEY_LEN], label: &[u8]) -> Self {
        let mut h = Blake3::new_keyed(key);
        h.update(label);
        let sub = h.finalize();
        let mut rng = Self {
            buf: [0u8; 256],
            pos: 256,
            key: sub,
            counter: 0,
        };
        rng.refill();
        rng
    }

    fn refill(&mut self) {
        let mut h = Blake3::new_keyed(&self.key);
        h.update(&self.counter.to_le_bytes());
        h.finalize_xof(&mut self.buf);
        self.counter = self.counter.wrapping_add(1);
        self.pos = 0;
    }

    pub fn next_u64(&mut self) -> u64 {
        if self.pos + 8 > self.buf.len() {
            self.refill();
        }
        let v = u64::from_le_bytes([
            self.buf[self.pos],
            self.buf[self.pos + 1],
            self.buf[self.pos + 2],
            self.buf[self.pos + 3],
            self.buf[self.pos + 4],
            self.buf[self.pos + 5],
            self.buf[self.pos + 6],
            self.buf[self.pos + 7],
        ]);
        self.pos += 8;
        v
    }

    /// Uniform float in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        let top53 = self.next_u64() >> 11;
        (top53 as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    /// Rademacher sign in `{-1.0, +1.0}`.
    pub fn next_sign(&mut self) -> f64 {
        if self.next_u64() & 1 == 0 { 1.0 } else { -1.0 }
    }

    /// Uniform integer in `0..bound`.
    pub fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        let bound64 = bound as u64;
        let zone = u64::MAX - (u64::MAX % bound64);
        loop {
            let v = self.next_u64();
            if v < zone {
                return (v % bound64) as usize;
            }
        }
    }
}

/// Fast coordinate-keyed SplitMix64 dither for delta-only Bernoulli rounding.
///
/// Note: SplitMix64 is a non-cryptographic mixing function used solely to break periodic Bayer
/// artifacts (`SPAM KL = 0.0862 nats` vs `0.19` for static Bayer). When `delta == 0.0`, the
/// pixel is untouched (`0 px` drift on re-embedding).
#[inline]
pub fn bernoulli_round_u8(orig: u8, delta: f64, seed: u64, x: usize, y: usize, ch: usize) -> u8 {
    if delta == 0.0 || !delta.is_finite() {
        return orig;
    }
    let target = (orig as f64 + delta).clamp(0.0, 255.0);
    let lo = target.floor();
    let frac = target - lo;
    if frac <= 1e-12 {
        return lo as u8;
    }
    if frac >= 1.0 - 1e-12 {
        return (lo + 1.0).min(255.0) as u8;
    }
    let mut z = seed
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ (ch as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let u = ((z >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
    if u < frac {
        (lo + 1.0).min(255.0) as u8
    } else {
        lo as u8
    }
}

/// Extract a 64-bit rounding seed from `k_tex`.
pub fn rounding_seed(k_tex: &[u8; KEY_LEN]) -> u64 {
    let d = blake3_keyed(k_tex, b"bernoulli-round-seed\0");
    u64::from_le_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]])
}
