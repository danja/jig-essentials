// crates/jig-dsp/src/fft.rs

/// In-place radix-2 complex FFT of N points; H must be N / 2.
pub struct Fft<const N: usize, const H: usize> {
    cos: [f32; H],
    sin: [f32; H],
}

impl<const N: usize, const H: usize> Fft<N, H> {
    /// Fill the twiddle table; call once before use.
    pub fn init(&mut self) {
        assert!(N.is_power_of_two() && H * 2 == N);
        for k in 0..H {
            let w = 2.0 * core::f64::consts::PI * k as f64 / N as f64;
            self.cos[k] = libm::cos(w) as f32;
            self.sin[k] = libm::sin(w) as f32;
        }
    }

    pub fn forward(&self, re: &mut [f32; N], im: &mut [f32; N]) {
        let bits = N.trailing_zeros();
        for i in 0..N {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut half = 1;
        while half < N {
            let stride = H / half;
            let mut start = 0;
            while start < N {
                for k in 0..half {
                    let (c, s) = (self.cos[k * stride], self.sin[k * stride]);
                    let (a, b) = (start + k, start + k + half);
                    let (tr, ti) = (re[b] * c + im[b] * s, im[b] * c - re[b] * s);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
                start += 2 * half;
            }
            half *= 2;
        }
    }

    /// The inverse, scaled by 1 / N, so it undoes `forward`.
    pub fn inverse(&self, re: &mut [f32; N], im: &mut [f32; N]) {
        self.forward(im, re);
        let scale = 1.0 / N as f32;
        for i in 0..N {
            re[i] *= scale;
            im[i] *= scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::testing::noise;

    #[test]
    fn matches_the_definition_and_inverts() {
        let mut f = Fft::<64, 32> { cos: [0.0; 32], sin: [0.0; 32] };
        f.init();
        let x = noise(1);
        let y = noise(2);
        let mut re: [f32; 64] = core::array::from_fn(&x);
        let mut im: [f32; 64] = core::array::from_fn(&y);
        f.forward(&mut re, &mut im);
        for k in 0..64 {
            let (mut r, mut i) = (0.0f64, 0.0f64);
            for n in 0..64 {
                let w = -2.0 * core::f64::consts::PI * (k * n) as f64 / 64.0;
                r += x(n) as f64 * w.cos() - y(n) as f64 * w.sin();
                i += x(n) as f64 * w.sin() + y(n) as f64 * w.cos();
            }
            assert!((re[k] as f64 - r).abs() < 1.0e-4 && (im[k] as f64 - i).abs() < 1.0e-4, "bin {k}");
        }
        f.inverse(&mut re, &mut im);
        for n in 0..64 {
            assert!((re[n] - x(n)).abs() < 1.0e-5 && (im[n] - y(n)).abs() < 1.0e-5);
        }
    }
}
