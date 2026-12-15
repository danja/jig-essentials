// crates/jig-dsp/src/truepeak.rs

/// True-peak level to ITU-R BS.1770-4 Annex 2: the signal interpolated 4x and
/// the largest magnitude taken, so a peak between samples is seen.
///
/// The standard's 48-tap filter is an example, not a requirement. This uses a
/// 64-tap Blackman-windowed sinc, centred on a whole tap so that phase 0
/// reproduces the input samples exactly: the true peak can never read lower
/// than the sample peak. Coefficients are computed in `new`, which is the only
/// place a transcendental function is called.
pub struct TruePeak {
    phases: [[f32; TAPS]; PHASES],
    history: [f32; 2 * TAPS],
    pos: usize,
}

const PHASES: usize = 4;
const TAPS: usize = 16;
const LENGTH: usize = PHASES * TAPS;

/// The detector's delay, in samples: its output at sample n covers the
/// waveform from n - LATENCY up to n - LATENCY + 1. Phase 0 is exactly the
/// input sample LATENCY ago.
pub const LATENCY: usize = TAPS / 2;

impl TruePeak {
    pub fn new() -> Self {
        let mut prototype = [0.0f64; LENGTH];
        let centre = (LENGTH / 2) as f64;
        let pi = core::f64::consts::PI;
        for (n, h) in prototype.iter_mut().enumerate() {
            let t = (n as f64 - centre) / PHASES as f64;
            let sinc = if t == 0.0 { 1.0 } else { libm::sin(pi * t) / (pi * t) };
            let x = n as f64 / LENGTH as f64;
            let window = 0.42 - 0.5 * libm::cos(2.0 * pi * x) + 0.08 * libm::cos(4.0 * pi * x);
            *h = sinc * window;
        }
        let mut phases = [[0.0f32; TAPS]; PHASES];
        for (p, phase) in phases.iter_mut().enumerate() {
            // Each phase sums to one, so a constant passes at its own level.
            let sum: f64 = (0..TAPS).map(|k| prototype[p + PHASES * k]).sum();
            for (k, c) in phase.iter_mut().enumerate() {
                *c = (prototype[p + PHASES * k] / sum) as f32;
            }
        }
        Self { phases, history: [0.0; 2 * TAPS], pos: 0 }
    }

    pub fn reset(&mut self) {
        self.history = [0.0; 2 * TAPS];
        self.pos = 0;
    }

    /// Feed one sample; returns the largest magnitude among its four
    /// interpolated values.
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        // Written twice, so the last TAPS samples are always contiguous.
        self.history[self.pos] = x;
        self.history[self.pos + TAPS] = x;
        self.pos = (self.pos + 1) % TAPS;
        let window = &self.history[self.pos..self.pos + TAPS];
        let mut peak = 0.0f32;
        for phase in self.phases.iter() {
            let mut y = 0.0f32;
            // Newest sample last in `window`, so the coefficients run backwards.
            for k in 0..TAPS {
                y += phase[k] * window[TAPS - 1 - k];
            }
            peak = peak.max(libm::fabsf(y));
        }
        peak
    }
}

impl Default for TruePeak {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak_of(signal: impl Iterator<Item = f32>) -> (f32, f32) {
        let mut tp = TruePeak::new();
        let (mut sample, mut truep) = (0.0f32, 0.0f32);
        for x in signal {
            sample = sample.max(x.abs());
            truep = truep.max(tp.process(x));
        }
        (sample, truep)
    }

    fn db(x: f32) -> f32 {
        20.0 * x.log10()
    }

    #[test]
    fn sees_the_peak_between_samples() {
        // A full-scale sine at a quarter of the rate, sampled 45 degrees off
        // its crests: every sample is at -3.01 dB, the waveform reaches 0 dB.
        let s = (0..4800).map(|n| (core::f32::consts::FRAC_PI_2 * n as f32 + core::f32::consts::FRAC_PI_4).sin());
        let (sample, truep) = peak_of(s);
        assert!((db(sample) + 3.01).abs() < 0.01, "sample {}", db(sample));
        // Tech 3341's true-peak tolerance is +0.2 / -0.4 dB.
        assert!(db(truep) > -0.4 && db(truep) < 0.2, "true peak {}", db(truep));
    }

    #[test]
    fn never_below_the_sample_peak() {
        let mut x = 12345u32;
        let noise = (0..20000).map(move |_| {
            x = x.wrapping_mul(1103515245).wrapping_add(12345);
            ((x >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0
        });
        let (sample, truep) = peak_of(noise);
        assert!(truep >= sample, "{truep} < {sample}");
    }

    #[test]
    fn phase_zero_is_the_input_delayed_by_latency() {
        let mut tp = TruePeak::new();
        let mut out = [0.0f32; 32];
        for n in 0..32 {
            out[n] = tp.process(if n == 3 { 0.75 } else { 0.0 });
        }
        // The impulse appears at full height exactly LATENCY samples later.
        assert_eq!(out[3 + LATENCY], 0.75);
        assert!(out[..3 + LATENCY - 1].iter().all(|&y| y < 0.75));
    }

    #[test]
    fn low_frequencies_read_their_own_peak() {
        let s = (0..48000).map(|n| 0.5 * (2.0 * core::f32::consts::PI * 997.0 * n as f32 / 48000.0).sin());
        let (_, truep) = peak_of(s);
        assert!((db(truep) - db(0.5)).abs() < 0.05, "{}", db(truep));
    }
}
