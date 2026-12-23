// crates/jig-dsp/src/linear.rs

//! A linear-phase filter from a magnitude response: the response is sampled,
//! made into a symmetric kernel, and convolved.
//!
//! Making a kernel is too much for one block, so it is done a slice at a time,
//! one `begin` or `step` per block, and then crossfaded in. The plugin
//! supplies the response; this owns the kernel, the transforms and the
//! convolvers. K is the
//! kernel length, H is K / 2, and P is K / BLOCK partitions.
//!
//! Zeroed memory is valid once `init` has run. The latency is
//! `LATENCY`: half the kernel, and one block for the convolver.

use crate::convolve::Convolver;
use crate::fft::Fft;
use crate::plugin::BLOCK;

/// Bins of the magnitude worked out per block while rebuilding.
const SLICE: usize = 256;
/// Samples of the kernel windowed per block.
const WINDOW_SLICE: usize = 1024;

#[derive(PartialEq, Clone, Copy)]
#[repr(u8)]
enum Step {
    Idle = 0,
    Magnitude,
    Transform,
    Window,
    Load,
}

pub struct LinearPhase<const K: usize, const H: usize, const P: usize> {
    step: Step,
    channel: usize,
    index: usize,
    wanted: bool,
    re: [f32; K],
    im: [f32; K],
    kernel_fft: Fft<K, H>,
    block_fft: Fft<{ 2 * BLOCK }, BLOCK>,
    convolvers: [Convolver<BLOCK, { 2 * BLOCK }, { BLOCK + 1 }, P>; 2],
}

impl<const K: usize, const H: usize, const P: usize> LinearPhase<K, H, P> {
    /// Frames from input to output.
    pub const LATENCY: u32 = (K / 2 + BLOCK) as u32;
    const BINS: usize = K / 2 + 1;

    pub fn init(&mut self) {
        self.kernel_fft.init();
        self.block_fft.init();
    }

    /// The response has changed: make a new kernel when the last is in.
    pub fn request(&mut self) {
        self.wanted = true;
    }

    /// Nothing wanted and nothing in progress.
    pub fn is_settled(&self) -> bool {
        !self.wanted && self.step == Step::Idle
    }

    /// Forget the signal in the convolvers, not their kernels. For switching
    /// the filter in, so it does not play what it last heard.
    pub fn clear(&mut self) {
        for c in &mut self.convolvers {
            c.clear();
        }
    }

    /// Start a kernel if one is wanted and the last crossfade is over. True
    /// means it started, and the caller must now take a snapshot of the
    /// settings it is made from; the slices that follow, from `step`, ask for
    /// the snapshot's response.
    pub fn begin(&mut self) -> bool {
        if self.step != Step::Idle || !self.wanted || self.convolvers[0].is_busy() {
            return false;
        }
        self.wanted = false;
        self.channel = 0;
        self.index = 0;
        self.step = Step::Magnitude;
        true
    }

    /// One block's share of making the kernel, if one has begun.
    /// `amplitude(channel, w)` is the gain of the snapshot at `w` radians a
    /// sample; it may be negative, which turns that part over. True when the
    /// kernel is made and there is nothing in progress.
    pub fn step(&mut self, amplitude: impl Fn(usize, f64) -> f64) -> bool {
        match self.step {
            Step::Idle => {}
            Step::Magnitude => {
                let end = (self.index + SLICE).min(Self::BINS);
                for k in self.index..end {
                    let w = core::f64::consts::PI * 2.0 * k as f64 / K as f64;
                    // Alternating signs centre the kernel at K / 2.
                    let m = amplitude(self.channel, w) as f32 * if k % 2 == 0 { 1.0 } else { -1.0 };
                    self.re[k] = m;
                    self.re[(K - k) % K] = m;
                }
                self.index = end;
                if end == Self::BINS {
                    self.step = Step::Transform;
                }
            }
            Step::Transform => {
                self.im = [0.0; K];
                self.kernel_fft.inverse(&mut self.re, &mut self.im);
                self.index = 0;
                self.step = Step::Window;
            }
            Step::Window => {
                let end = (self.index + WINDOW_SLICE).min(K);
                for n in self.index..end {
                    // Blackman, so the ends meet zero.
                    let w = 2.0 * core::f32::consts::PI * n as f32 / K as f32;
                    self.re[n] *= 0.42 - 0.5 * libm::cosf(w) + 0.08 * libm::cosf(2.0 * w);
                }
                self.index = end;
                if end == K {
                    self.index = 0;
                    self.step = Step::Load;
                }
            }
            Step::Load => {
                let end = (self.index + 8).min(P);
                for p in self.index..end {
                    self.convolvers[self.channel].load_partition(&self.block_fft, p, &self.re[p * BLOCK..(p + 1) * BLOCK]);
                }
                self.index = end;
                if end == P {
                    self.index = 0;
                    if self.channel == 0 {
                        self.channel = 1;
                        self.step = Step::Magnitude;
                    } else {
                        for c in self.convolvers.iter_mut() {
                            c.swap(P);
                        }
                        self.step = Step::Idle;
                    }
                }
            }
        }
        self.step == Step::Idle
    }

    /// Drop a crossfade that no block will come to play. For a filter that is
    /// switched out, which could not begin another kernel until it had.
    pub fn finish(&mut self) {
        for c in &mut self.convolvers {
            c.finish();
        }
    }

    /// Filter one sample of `channel` (0 or 1).
    #[inline]
    pub fn process(&mut self, channel: usize, x: f32) -> f32 {
        self.convolvers[channel].process(&self.block_fft, x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::boxed::Box;
    use std::vec::Vec;

    const K: usize = 1024;
    type Filter = LinearPhase<K, { K / 2 }, { K / BLOCK }>;

    fn zeroed() -> Box<Filter> {
        // Safety: valid as zeros once init has run, as the type promises.
        let mut f: Box<Filter> = unsafe {
            let layout = std::alloc::Layout::new::<Filter>();
            Box::from_raw(std::alloc::alloc_zeroed(layout) as *mut Filter)
        };
        f.init();
        f
    }

    fn settle(f: &mut Filter, amplitude: impl Fn(usize, f64) -> f64 + Copy) {
        f.request();
        while !f.is_settled() {
            // As a plugin does, a block at a time: beginning takes the block.
            if !f.begin() {
                f.step(amplitude);
            }
        }
    }

    #[test]
    fn a_flat_response_is_a_pure_delay_of_the_stated_latency() {
        let mut f = zeroed();
        settle(&mut f, |_, _| 1.0);
        let mut out = Vec::new();
        for n in 0..4000 {
            out.push(f.process(0, if n == 0 { 1.0 } else { 0.0 }));
        }
        let at = Filter::LATENCY as usize;
        let peak = out.iter().cloned().fold(0.0f32, |m, v| m.max(v.abs()));
        // The crossfade into the first kernel is over by then.
        assert!((out[at] - 1.0).abs() < 0.02, "{} at {at}", out[at]);
        assert!(out.iter().enumerate().all(|(n, v)| n == at || v.abs() < 0.02), "peak {peak}");
    }

    #[test]
    fn the_kernel_is_symmetric_so_the_phase_is_linear() {
        let mut f = zeroed();
        // A response that is not flat, so symmetry is not an accident.
        settle(&mut f, |_, w| 1.0 / (1.0 + 4.0 * w * w));
        let mut out = Vec::new();
        for n in 0..4000 {
            out.push(f.process(0, if n == 0 { 1.0 } else { 0.0 }));
        }
        let centre = Filter::LATENCY as usize;
        for d in 1..200 {
            assert!((out[centre + d] - out[centre - d]).abs() < 1.0e-4, "{d}");
        }
    }

    #[test]
    fn snapshot_is_taken_once_per_kernel() {
        let mut f = zeroed();
        f.request();
        let mut taken = 0;
        while !f.is_settled() {
            if f.begin() {
                taken += 1;
            } else {
                f.step(|_, _| 1.0);
            }
        }
        assert_eq!(taken, 1);
        // Nothing wanted: nothing begins.
        assert!(!f.begin());
    }
}
