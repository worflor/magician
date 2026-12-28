//! Pure-Rust Radix-2 Cooley-Tukey FFT, Bluestein arbitrary-length FFT, 2D FFT/IFFT
//! (including zero-allocation `fft_2d_inplace` for power-of-two macro-tiles), and
//! 2-step Matrix-Multiply DFT (MM-DFT, Guizar-Sicairos et al. 2008).

use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, Default)]
pub struct C64 {
    pub re: f64,
    pub im: f64,
}

impl C64 {
    #[inline]
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    #[inline]
    pub fn conj(self) -> Self {
        Self { re: self.re, im: -self.im }
    }
    #[inline]
    pub fn norm_sq(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    #[inline]
    pub fn abs(self) -> f64 {
        self.norm_sq().sqrt()
    }
    #[inline]
    pub fn c_add(self, o: Self) -> Self {
        Self { re: self.re + o.re, im: self.im + o.im }
    }
    #[inline]
    pub fn c_sub(self, o: Self) -> Self {
        Self { re: self.re - o.re, im: self.im - o.im }
    }
    #[inline]
    pub fn c_mul(self, o: Self) -> Self {
        Self {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }
    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self { re: self.re * s, im: self.im * s }
    }
}

/// In-place Radix-2 Cooley-Tukey FFT (`buf.len()` must be a power of two).
pub fn fft_radix2_inplace(buf: &mut [C64], inverse: bool) {
    let n = buf.len();
    debug_assert!(n.is_power_of_two());
    if n <= 1 {
        return;
    }
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            buf.swap(i, j);
        }
    }
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut len = 2usize;
    while len <= n {
        let ang = sign * 2.0 * PI / (len as f64);
        let wlen = C64::new(ang.cos(), ang.sin());
        let half = len >> 1;
        let mut i = 0;
        while i < n {
            let mut w = C64::new(1.0, 0.0);
            for k in 0..half {
                let u = buf[i + k];
                let v = buf[i + k + half].c_mul(w);
                buf[i + k] = u.c_add(v);
                buf[i + k + half] = u.c_sub(v);
                w = w.c_mul(wlen);
            }
            i += len;
        }
        len <<= 1;
    }
    if inverse {
        let inv_n = 1.0 / (n as f64);
        for x in buf.iter_mut() {
            *x = x.scale(inv_n);
        }
    }
}

/// Zero-allocation in-place 2D Radix-2 FFT/IFFT for power-of-two `w × h` buffers.
/// `scratch` must have length `>= h`.
pub fn fft_2d_pow2_inplace(buf: &mut [C64], w: usize, h: usize, scratch: &mut [C64], inverse: bool) {
    debug_assert!(w.is_power_of_two() && h.is_power_of_two());
    debug_assert_eq!(buf.len(), w * h);
    debug_assert!(scratch.len() >= h);
    for y in 0..h {
        fft_radix2_inplace(&mut buf[y * w..(y + 1) * w], inverse);
    }
    let col = &mut scratch[..h];
    for x in 0..w {
        for y in 0..h {
            col[y] = buf[y * w + x];
        }
        fft_radix2_inplace(col, inverse);
        for y in 0..h {
            buf[y * w + x] = col[y];
        }
    }
}

/// Arbitrary-length 1D FFT (Radix-2 for powers of two, Bluestein's chirp-Z otherwise).
pub fn fft_1d(input: &[C64], inverse: bool) -> Vec<C64> {
    let n = input.len();
    if n <= 1 {
        return input.to_vec();
    }
    if n.is_power_of_two() {
        let mut out = input.to_vec();
        fft_radix2_inplace(&mut out, inverse);
        return out;
    }
    let m = (2 * n - 1).next_power_of_two();
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut chirp = vec![C64::default(); n];
    for k in 0..n {
        let k2 = ((k as u128 * k as u128) % (2 * n as u128)) as f64;
        let ang = sign * PI * k2 / (n as f64);
        chirp[k] = C64::new(ang.cos(), ang.sin());
    }
    let mut a = vec![C64::default(); m];
    let mut b = vec![C64::default(); m];
    for k in 0..n {
        a[k] = input[k].c_mul(chirp[k]);
        b[k] = chirp[k].conj();
        if k > 0 {
            b[m - k] = b[k];
        }
    }
    fft_radix2_inplace(&mut a, false);
    fft_radix2_inplace(&mut b, false);
    for i in 0..m {
        a[i] = a[i].c_mul(b[i]);
    }
    fft_radix2_inplace(&mut a, true);
    let scale = if inverse { 1.0 / (n as f64) } else { 1.0 };
    let mut out = vec![C64::default(); n];
    for k in 0..n {
        out[k] = a[k].c_mul(chirp[k]).scale(scale);
    }
    out
}

/// 2D FFT/IFFT over a row-major `h × w` complex grid.
pub fn fft_2d(data: &[C64], w: usize, h: usize, inverse: bool) -> Vec<C64> {
    let expected = w.checked_mul(h).expect("fft_2d dimensions overflow");
    assert_eq!(data.len(), expected);
    if expected == 0 {
        return Vec::new();
    }
    if w.is_power_of_two() && h.is_power_of_two() {
        let mut out = data.to_vec();
        let mut scratch = vec![C64::default(); h];
        fft_2d_pow2_inplace(&mut out, w, h, &mut scratch, inverse);
        return out;
    }
    let mut tmp = vec![C64::default(); expected];
    for y in 0..h {
        let row = fft_1d(&data[y * w..(y + 1) * w], inverse);
        tmp[y * w..(y + 1) * w].copy_from_slice(&row);
    }
    let mut col_in = vec![C64::default(); h];
    let mut out = vec![C64::default(); expected];
    for x in 0..w {
        for y in 0..h {
            col_in[y] = tmp[y * w + x];
        }
        let col_out = fft_1d(&col_in, inverse);
        for y in 0..h {
            out[y * w + x] = col_out[y];
        }
    }
    out
}

/// Cross-correlation shift estimation with 2-step Matrix-Multiply DFT (`kappa` capped to `1..=64`)
/// subpixel refinement (Guizar-Sicairos et al., 2008). Uses two-pass variance for numerical stability.
pub fn register_subpixel_mmdft(
    ref_img: &[f64],
    target: &[f64],
    w: usize,
    h: usize,
    kappa: usize,
) -> (f64, f64, f64) {
    let expected = w
        .checked_mul(h)
        .expect("register_subpixel_mmdft dimensions overflow");
    assert_eq!(ref_img.len(), expected);
    assert_eq!(target.len(), expected);
    if w == 0 || h == 0 {
        return (0.0, 0.0, 0.0);
    }
    let kappa = kappa.clamp(1, 64);
    let f1 = fft_2d(
        &ref_img.iter().map(|&v| C64::new(v, 0.0)).collect::<Vec<_>>(),
        w,
        h,
        false,
    );
    let f2 = fft_2d(
        &target.iter().map(|&v| C64::new(v, 0.0)).collect::<Vec<_>>(),
        w,
        h,
        false,
    );

    // Unnormalized cross-correlation spectrum
    let mut cps = vec![C64::default(); expected];
    for i in 0..expected {
        cps[i] = f2[i].c_mul(f1[i].conj());
    }
    let cc = fft_2d(&cps, w, h, true);

    let mut best_idx = 0usize;
    let mut best_val = f64::NEG_INFINITY;
    let mut sum = 0.0;
    for (i, c) in cc.iter().enumerate() {
        let v = c.re;
        sum += v;
        if v > best_val {
            best_val = v;
            best_idx = i;
        }
    }
    let n = expected as f64;
    let mean = sum / n;
    let var = cc
        .iter()
        .map(|c| {
            let d = c.re - mean;
            d * d
        })
        .sum::<f64>()
        / n;
    let std = var.max(1e-18).sqrt();
    let peak_z = (best_val - mean) / std;

    let mut dy = (best_idx / w) as f64;
    let mut dx = (best_idx % w) as f64;
    if dy > (h as f64) / 2.0 {
        dy -= h as f64;
    }
    if dx > (w as f64) / 2.0 {
        dx -= w as f64;
    }

    if kappa <= 1 {
        return (dx, dy, peak_z);
    }

    let win = ((kappa as f64 * 1.5).ceil() as usize).max(3);
    let half = ((win - 1) as f64) * 0.5;
    let rf_off = dy * (kappa as f64) - half;
    let cf_off = dx * (kappa as f64) - half;

    let mut ky = vec![C64::default(); win * h];
    for r in 0..win {
        let shift_r = (rf_off + r as f64) / (kappa as f64);
        for v in 0..h {
            let fv = if v <= h / 2 { v as f64 } else { (v as f64) - (h as f64) };
            let ang = 2.0 * PI * fv * shift_r / (h as f64);
            ky[r * h + v] = C64::new(ang.cos(), ang.sin());
        }
    }
    let mut kx = vec![C64::default(); w * win];
    for u in 0..w {
        let fu = if u <= w / 2 { u as f64 } else { (u as f64) - (w as f64) };
        for c in 0..win {
            let shift_c = (cf_off + c as f64) / (kappa as f64);
            let ang = 2.0 * PI * fu * shift_c / (w as f64);
            kx[u * win + c] = C64::new(ang.cos(), ang.sin());
        }
    }

    let mut tmp = vec![C64::default(); win * w];
    for r in 0..win {
        for v in 0..h {
            let kval = ky[r * h + v];
            let row_off = v * w;
            let tmp_off = r * w;
            for u in 0..w {
                tmp[tmp_off + u] = tmp[tmp_off + u].c_add(kval.c_mul(cps[row_off + u]));
            }
        }
    }

    let mut best_r = 0usize;
    let mut best_c = 0usize;
    let mut best_sub = f64::NEG_INFINITY;
    for r in 0..win {
        for c in 0..win {
            let mut acc = C64::default();
            for u in 0..w {
                acc = acc.c_add(tmp[r * w + u].c_mul(kx[u * win + c]));
            }
            if acc.re > best_sub {
                best_sub = acc.re;
                best_r = r;
                best_c = c;
            }
        }
    }

    let refined_dy = (rf_off + best_r as f64) / (kappa as f64);
    let refined_dx = (cf_off + best_c as f64) / (kappa as f64);
    (refined_dx, refined_dy, peak_z)
}
