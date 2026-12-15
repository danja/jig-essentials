// crates/jig-dsp/src/crossover.rs

use crate::biquad::Biquad;

const BUTTERWORTH_Q: f64 = core::f64::consts::FRAC_1_SQRT_2;

/// One Linkwitz-Riley 4th-order split: a low and a high band whose sum has a
/// flat magnitude. Each side is two Butterworth sections in series.
#[derive(Clone, Copy)]
struct Split {
    low: [Biquad; 2],
    high: [Biquad; 2],
}

impl Split {
    const fn new() -> Self {
        Self { low: [Biquad::identity(); 2], high: [Biquad::identity(); 2] }
    }

    fn set(&mut self, rate: f64, hz: f64) {
        for b in self.low.iter_mut() {
            b.set_lowpass(rate, hz, BUTTERWORTH_Q);
        }
        for b in self.high.iter_mut() {
            b.set_highpass(rate, hz, BUTTERWORTH_Q);
        }
    }

    fn reset(&mut self) {
        for b in self.low.iter_mut().chain(self.high.iter_mut()) {
            b.reset();
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> (f64, f64) {
        let low = self.low[0].process(x);
        let low = self.low[1].process(low);
        let high = self.high[0].process(x);
        let high = self.high[1].process(high);
        (low, high)
    }
}

/// Splits one channel into 1 to 4 bands that sum to an allpass: flat in
/// magnitude whatever the band count.
///
/// The split is a tree, lowest crossover first. A band that leaves the tree
/// early has not been through the later splits, and an LR4 split's two halves
/// sum to a 2nd-order Butterworth allpass at its frequency, so the early
/// band goes through that allpass for each later split. Then every band has
/// the same phase, and the sum is the cascade of allpasses.
pub struct Crossover {
    bands: usize,
    splits: [Split; 3],
    // compensation[i][j]: band i's allpass for split j (j > i).
    compensation: [[Biquad; 3]; 2],
}

impl Crossover {
    pub const fn new() -> Self {
        Self { bands: 1, splits: [Split::new(); 3], compensation: [[Biquad::identity(); 3]; 2] }
    }

    /// 1 to 4 bands; the frequencies of the 3 crossovers, ascending, of which
    /// the first `bands - 1` are used. Keeps filter state, so a moving
    /// frequency glides; a change of band count resets it.
    pub fn set(&mut self, rate: f64, bands: usize, hz: [f64; 3]) {
        let bands = bands.clamp(1, 4);
        if bands != self.bands {
            self.bands = bands;
            self.reset();
        }
        for j in 0..3 {
            self.splits[j].set(rate, hz[j]);
            for i in 0..2 {
                self.compensation[i][j].set_allpass(rate, hz[j], BUTTERWORTH_Q);
            }
        }
    }

    pub fn bands(&self) -> usize {
        self.bands
    }

    pub fn reset(&mut self) {
        for s in self.splits.iter_mut() {
            s.reset();
        }
        for row in self.compensation.iter_mut() {
            for b in row.iter_mut() {
                b.reset();
            }
        }
    }

    /// Split `x`; bands above the band count are zero.
    #[inline]
    pub fn process(&mut self, x: f64) -> [f64; 4] {
        let mut out = [0.0; 4];
        let last = self.bands - 1;
        let mut rest = x;
        for j in 0..last {
            let (low, high) = self.splits[j].process(rest);
            let mut band = low;
            // Later splits this band skipped: j + 1 up to the last used.
            for k in (j + 1)..last {
                band = self.compensation[j][k].process(band);
            }
            out[j] = band;
            rest = high;
        }
        out[last] = rest;
        out
    }
}

impl Default for Crossover {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48000.0;

    /// Steady-state amplitude of the band sum for a sine at `hz`, by
    /// correlation over the second half second: a whole number of cycles for
    /// every frequency tested. A sample peak would miss the crest.
    fn sum_amplitude(x: &mut Crossover, hz: f64) -> f64 {
        let n = RATE as usize;
        let (mut s, mut c) = (0.0, 0.0);
        for i in 0..n {
            let w = 2.0 * core::f64::consts::PI * hz * i as f64 / RATE;
            let y: f64 = x.process(libm::sin(w)).iter().sum();
            if i >= n / 2 {
                s += y * libm::sin(w);
                c += y * libm::cos(w);
            }
        }
        2.0 * libm::sqrt(s * s + c * c) / (n / 2) as f64
    }

    #[test]
    fn bands_sum_flat_at_every_count() {
        for bands in 1..=4 {
            for hz in [30.0, 150.0, 200.0, 700.0, 1000.0, 3000.0, 5000.0, 12000.0] {
                let mut x = Box::new(Crossover::new());
                x.set(RATE, bands, [200.0, 1000.0, 5000.0]);
                let a = sum_amplitude(&mut x, hz);
                assert!((20.0 * a.log10()).abs() < 0.01, "{bands} bands at {hz} Hz: {a}");
            }
        }
    }

    #[test]
    fn each_band_holds_its_own_range() {
        let mut x = Box::new(Crossover::new());
        x.set(RATE, 4, [200.0, 1000.0, 5000.0]);
        // A 2.2 kHz tone is mostly band 3 of 4.
        let n = 24000;
        let mut energy = [0.0f64; 4];
        for i in 0..n {
            let s = libm::sin(2.0 * core::f64::consts::PI * 2200.0 * i as f64 / RATE);
            let b = x.process(s);
            if i > n / 2 {
                for k in 0..4 {
                    energy[k] += b[k] * b[k];
                }
            }
        }
        let total: f64 = energy.iter().sum();
        assert!(energy[2] / total > 0.8, "{energy:?}");
    }

    #[test]
    fn one_band_is_the_input() {
        let mut x = Box::new(Crossover::new());
        x.set(RATE, 1, [200.0, 1000.0, 5000.0]);
        for v in [0.3, -0.7, 0.01] {
            assert_eq!(x.process(v), [v, 0.0, 0.0, 0.0]);
        }
    }
}
