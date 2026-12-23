// crates/jig-dsp/src/convolve.rs

use crate::fft::Fft;

/// Uniformly partitioned FFT convolution of one channel, with two kernels to
/// crossfade between. B is the block, N = 2B the FFT size, S = B + 1 the bins
/// kept, and P the most partitions, so kernels reach B * P samples. The
/// output lags the input by B samples on top of whatever the kernel does.
///
/// Zeroed memory is a valid, silent convolver once the Fft is initialised.
/// The Fft is passed in so that several convolvers share one table.
pub struct Convolver<const B: usize, const N: usize, const S: usize, const P: usize> {
    // Spectra of the last P input blocks, newest at `head`.
    past_re: [[f32; S]; P],
    past_im: [[f32; S]; P],
    kernel_re: [[[f32; S]; P]; 2],
    kernel_im: [[[f32; S]; P]; 2],
    used: [usize; 2],
    active: usize,
    fading: bool,
    head: usize,
    window: [f32; N],
    out: [f32; B],
    pos: usize,
    re: [f32; N],
    im: [f32; N],
}

impl<const B: usize, const N: usize, const S: usize, const P: usize> Convolver<B, N, S, P> {
    /// Forget the signal, not the kernels.
    pub fn clear(&mut self) {
        self.past_re = [[0.0; S]; P];
        self.past_im = [[0.0; S]; P];
        self.window = [0.0; N];
        self.out = [0.0; B];
    }

    /// Transform one partition (up to B samples) of the kernel that is not
    /// playing. Cheap enough to do a few per block on the audio thread.
    pub fn load_partition(&mut self, fft: &Fft<N, B>, index: usize, samples: &[f32]) {
        self.re = [0.0; N];
        self.im = [0.0; N];
        self.re[..samples.len()].copy_from_slice(samples);
        fft.forward(&mut self.re, &mut self.im);
        let k = 1 - self.active;
        self.kernel_re[k][index].copy_from_slice(&self.re[..S]);
        self.kernel_im[k][index].copy_from_slice(&self.im[..S]);
    }

    /// Crossfade to the loaded kernel over the next block.
    pub fn swap(&mut self, partitions: usize) {
        self.active = 1 - self.active;
        self.used[self.active] = partitions.min(P);
        self.fading = true;
    }

    /// Is a crossfade still to come? A new kernel must wait for it.
    pub fn is_busy(&self) -> bool {
        self.fading
    }

    /// Take a crossfade as done, the new kernel playing.
    pub fn finish(&mut self) {
        self.fading = false;
    }

    /// Silence the kernels.
    pub fn unload(&mut self) {
        self.used = [0; 2];
    }

    #[inline]
    pub fn process(&mut self, fft: &Fft<N, B>, x: f32) -> f32 {
        let y = self.out[self.pos];
        self.window[B + self.pos] = x;
        self.pos += 1;
        if self.pos == B {
            self.pos = 0;
            self.block(fft);
        }
        y
    }

    fn block(&mut self, fft: &Fft<N, B>) {
        self.head = (self.head + P - 1) % P;
        self.re = self.window;
        self.im = [0.0; N];
        fft.forward(&mut self.re, &mut self.im);
        self.past_re[self.head].copy_from_slice(&self.re[..S]);
        self.past_im[self.head].copy_from_slice(&self.im[..S]);
        self.window.copy_within(B.., 0);

        self.render(fft, self.active);
        if self.fading {
            let mut new = [0.0; B];
            new.copy_from_slice(&self.re[B..]);
            self.render(fft, 1 - self.active);
            for i in 0..B {
                let t = (i as f32 + 0.5) / B as f32;
                self.out[i] = self.re[B + i] * (1.0 - t) + new[i] * t;
            }
            self.fading = false;
        } else {
            self.out.copy_from_slice(&self.re[B..]);
        }
    }

    /// Multiply the past by a kernel, leaving the signal in `re`'s upper half.
    fn render(&mut self, fft: &Fft<N, B>, kernel: usize) {
        let mut sum_re = [0.0f32; S];
        let mut sum_im = [0.0f32; S];
        for p in 0..self.used[kernel] {
            let at = (self.head + p) % P;
            let (xr, xi) = (&self.past_re[at], &self.past_im[at]);
            let (hr, hi) = (&self.kernel_re[kernel][p], &self.kernel_im[kernel][p]);
            for k in 0..S {
                sum_re[k] += xr[k] * hr[k] - xi[k] * hi[k];
                sum_im[k] += xr[k] * hi[k] + xi[k] * hr[k];
            }
        }
        self.re[..S].copy_from_slice(&sum_re);
        self.im[..S].copy_from_slice(&sum_im);
        for k in 1..B {
            self.re[N - k] = sum_re[k];
            self.im[N - k] = -sum_im[k];
        }
        fft.inverse(&mut self.re, &mut self.im);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::testing::noise;
    use std::{boxed::Box, vec::Vec};

    #[test]
    fn equals_direct_convolution() {
        type C = Convolver<16, 32, 17, 5>;
        let mut fft: Fft<32, 16> = unsafe { core::mem::zeroed() };
        fft.init();
        let mut c: Box<C> = unsafe { Box::new(core::mem::zeroed()) };
        let kernel: Vec<f32> = (0..70).map(noise(3)).collect();
        for (i, part) in kernel.chunks(16).enumerate() {
            c.load_partition(&fft, i, part);
        }
        c.swap(5);
        let x = noise(4);
        for n in 0..400 {
            let y = c.process(&fft, x(n));
            if n > 16 + 16 {
                let direct: f32 = (0..70).filter(|k| n >= 16 + k).map(|k| kernel[k] * x(n - 16 - k)).sum();
                assert!((y - direct).abs() < 1.0e-4, "{n}: {y} {direct}");
            }
        }
    }
}
