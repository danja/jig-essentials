// crates/jig-dsp/src/stft.rs

//! A short-time Fourier transform with overlap-add, one sample in and one
//! sample out. Hann windows on the way in and out and a hop of a quarter of
//! the frame, so an untouched spectrum comes back as the input delayed by
//! `N - 1` samples. A closure sees each frame's spectrum (bins 0 to N/2 are
//! its to change; the rest is rebuilt from them). Valid as zeros once `init`
//! has run.

use crate::fft::Fft;

pub struct Stft<const N: usize, const H: usize> {
    fft: Fft<N, H>,
    window: [f32; N],
    input: [f32; N],
    acc: [f32; N],
    re: [f32; N],
    im: [f32; N],
    pos: usize,
    count: usize,
}

impl<const N: usize, const H: usize> Stft<N, H> {
    /// Frames start this many samples apart.
    pub const HOP: usize = N / 4;
    /// Samples from input to output.
    pub const LATENCY: usize = N - 1;

    pub fn init(&mut self) {
        self.fft.init();
        for i in 0..N {
            self.window[i] = (0.5 - 0.5 * libm::cos(2.0 * core::f64::consts::PI * i as f64 / N as f64)) as f32;
        }
        self.reset();
    }

    pub fn reset(&mut self) {
        self.input.fill(0.0);
        self.acc.fill(0.0);
        self.pos = 0;
        self.count = 0;
    }

    /// Push one sample; get one back. `frame` runs once every `HOP` samples.
    #[inline]
    pub fn process(&mut self, x: f32, mut frame: impl FnMut(&mut [f32; N], &mut [f32; N])) -> f32 {
        self.input[self.pos] = x;
        self.pos = (self.pos + 1) % N;
        self.count += 1;
        if self.count == Self::HOP {
            self.count = 0;
            for i in 0..N {
                self.re[i] = self.input[(self.pos + i) % N] * self.window[i];
                self.im[i] = 0.0;
            }
            self.fft.forward(&mut self.re, &mut self.im);
            frame(&mut self.re, &mut self.im);
            self.re[0] = self.re[0];
            self.im[0] = 0.0;
            self.im[H] = 0.0;
            for k in 1..H {
                self.re[N - k] = self.re[k];
                self.im[N - k] = -self.im[k];
            }
            self.fft.inverse(&mut self.re, &mut self.im);
            // Hann squared, four overlaps: the windows sum to 1.5.
            let scale = 1.0 / 1.5;
            for i in 0..N {
                self.acc[(self.pos + i) % N] += self.re[i] * self.window[i] * scale;
            }
        }
        let out = self.acc[self.pos];
        self.acc[self.pos] = 0.0;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::testing::noise;

    fn make<const N: usize, const H: usize>() -> Box<Stft<N, H>> {
        // SAFETY: zeroed is valid (documented above).
        let mut s: Box<Stft<N, H>> = unsafe { Box::new(core::mem::zeroed()) };
        s.init();
        s
    }

    #[test]
    fn an_untouched_spectrum_is_the_input_delayed() {
        let mut s = make::<256, 128>();
        let x = noise(1);
        let y: Vec<f32> = (0..4000).map(|n| s.process(x(n), |_, _| {})).collect();
        let latency = Stft::<256, 128>::LATENCY;
        let worst = (latency + 300..4000).map(|n| (y[n] - x(n - latency)).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1.0e-5, "{worst}");
    }

    #[test]
    fn it_can_zero_a_bin_range() {
        // Removing everything above bin 16 of 256 leaves only a low sine.
        let mut s = make::<256, 128>();
        let w = 2.0 * core::f32::consts::PI * 8.0 / 256.0; // bin 8 of the frame
        let hi = 2.0 * core::f32::consts::PI * 64.0 / 256.0;
        let y: Vec<f32> = (0..4000)
            .map(|n| {
                s.process(libm::sinf(w * n as f32) + libm::sinf(hi * n as f32), |re, im| {
                    for k in 17..=128 {
                        re[k] = 0.0;
                        im[k] = 0.0;
                    }
                })
            })
            .collect();
        let tail = &y[2000..];
        let low: f32 = (0..tail.len()).map(|n| (tail[n] * libm::sinf(w * (n + 2000 - 255) as f32)).abs()).sum::<f32>() / tail.len() as f32;
        let energy = tail.iter().map(|v| v * v).sum::<f32>() / tail.len() as f32;
        assert!((energy - 0.5).abs() < 0.05, "{energy} {low}");
    }
}
