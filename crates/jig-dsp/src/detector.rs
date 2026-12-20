// crates/jig-dsp/src/detector.rs

//! Level detectors. Each takes samples and gives a level in dB; what a plugin
//! does with the level (a gain curve, a gate state) is its own.

use crate::dynamics::FLOOR_DB;

/// Running RMS: a one-pole average of the square, in f64 so a long time
/// constant at a high rate does not lose the small terms. Valid as zeros.
#[derive(Clone, Copy)]
pub struct Rms {
    mean: f64,
    coeff: f64,
}

impl Rms {
    /// `ms` is the averaging time constant.
    pub fn set_time(&mut self, rate: f32, ms: f32) {
        self.coeff = libm::exp(-1.0 / (ms as f64 * 0.001 * rate as f64).max(1.0));
    }

    pub fn reset(&mut self) {
        self.mean = 0.0;
    }

    /// Feed a sample's square (so a linked detector can feed the larger
    /// channel's), and get the level in dB of the mean so far.
    #[inline]
    pub fn push_square(&mut self, square: f64) -> f32 {
        self.mean = square + (self.mean - square) * self.coeff;
        // Squares are non-negative, so the mean is, bar a denormal tail.
        if self.mean < 1.0e-30 {
            self.mean = 0.0;
        }
        self.level()
    }

    /// The current level in dB, floored.
    #[inline]
    pub fn level(&self) -> f32 {
        if self.mean <= 0.0 {
            FLOOR_DB
        } else {
            (10.0 * libm::log10(self.mean) as f32).max(FLOOR_DB)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_reads_its_rms() {
        let mut r = Rms::default_for(48000.0, 20.0);
        let mut level = 0.0;
        for n in 0..48000 {
            let x = 0.5 * libm::sin(2.0 * core::f64::consts::PI * 1000.0 * n as f64 / 48000.0);
            level = r.push_square(x * x);
        }
        // 0.5 amplitude is 0.354 RMS: -9.03 dB.
        assert!((level + 9.03).abs() < 0.3, "{level}");
    }

    #[test]
    fn silence_is_the_floor() {
        let mut r = Rms::default_for(48000.0, 10.0);
        assert_eq!(r.push_square(0.0), FLOOR_DB);
        r.push_square(1.0);
        for _ in 0..200000 {
            r.push_square(0.0);
        }
        assert_eq!(r.level(), FLOOR_DB);
    }

    impl Rms {
        fn default_for(rate: f32, ms: f32) -> Self {
            let mut r = Rms { mean: 0.0, coeff: 0.0 };
            r.set_time(rate, ms);
            r
        }
    }
}
