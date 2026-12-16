// crates/jig-dsp/src/spectrum.rs

use crate::fft::Fft;

/// A spectrum for display: a Hann-windowed FFT of the latest N samples,
/// gathered into bands evenly spaced in pitch from 20 Hz to 20 kHz. Each band
/// reads the level, in dB, of its strongest bin, so that a sine of peak
/// amplitude one reads 0 dB whichever band it falls in.
///
/// Zeroed memory is valid once `init` has run.
pub struct Spectrum<const N: usize, const H: usize> {
    fft: Fft<N, H>,
    ring: [f32; N],
    pos: usize,
    re: [f32; N],
    im: [f32; N],
    rate: f32,
}

pub const LOW_HZ: f32 = 20.0;
pub const HIGH_HZ: f32 = 20000.0;
pub const FLOOR_DB: f32 = -120.0;

impl<const N: usize, const H: usize> Spectrum<N, H> {
    pub fn init(&mut self, rate: f32) {
        self.fft.init();
        self.rate = rate;
        self.ring = [0.0; N];
        self.pos = 0;
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.ring[self.pos] = x;
        self.pos = (self.pos + 1) % N;
    }

    /// Measure `size` latest samples (a power of two up to N; shorter is
    /// quicker and coarser) into `bands`.
    pub fn read(&mut self, size: usize, bands: &mut [f32]) {
        let size = size.min(N);
        self.re = [0.0; N];
        self.im = [0.0; N];
        for i in 0..size {
            let w = 0.5 - 0.5 * libm::cosf(2.0 * core::f32::consts::PI * i as f32 / size as f32);
            self.re[i] = self.ring[(self.pos + N - size + i) % N] * w;
        }
        self.fft.forward(&mut self.re, &mut self.im);
        let count = bands.len();
        let edge = |i: usize| LOW_HZ * libm::powf(HIGH_HZ / LOW_HZ, i as f32 / count as f32) * N as f32 / self.rate;
        for (i, band) in bands.iter_mut().enumerate() {
            let first = (libm::roundf(edge(i)) as usize).min(H - 1);
            let last = (libm::roundf(edge(i + 1)) as usize).clamp(first + 1, H);
            let mut most = 0.0f32;
            for k in first..last {
                most = most.max(self.re[k] * self.re[k] + self.im[k] * self.im[k]);
            }
            // A Hann window passes a sine at a quarter of the transform size.
            let amplitude = libm::sqrtf(most) * 4.0 / size as f32;
            *band = if amplitude > 1.0e-6 { 20.0 * libm::log10f(amplitude) } else { FLOOR_DB };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::testing::sine;
    use std::boxed::Box;

    #[test]
    fn a_sine_reads_its_level_in_its_band() {
        for size in [1024, 4096] {
            for hz in [100.0, 1000.0, 9000.0] {
                let mut s: Box<Spectrum<4096, 2048>> = unsafe { Box::new(core::mem::zeroed()) };
                s.init(48000.0);
                let x = sine(0.5, hz);
                for n in 0..8192 {
                    s.push(x(n));
                }
                let mut bands = [0.0; 60];
                s.read(size, &mut bands);
                let best = (0..60).max_by(|&a, &b| bands[a].total_cmp(&bands[b])).unwrap();
                let expected = 60.0 * (hz / 20.0f32).log10() / 3.0;
                assert!((best as f32 + 0.5 - expected).abs() <= 1.6, "{hz}: band {best}, expected {expected}");
                assert!((bands[best] + 6.02).abs() < 1.5, "{hz} at {size}: {}", bands[best]);
            }
        }
    }
}
