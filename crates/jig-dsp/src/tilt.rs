// crates/jig-dsp/src/tilt.rs

//! A straight line of gain in dB against log frequency, about a pivot.
//!
//! The line is a ladder of matched first-order shelves, one every third of an
//! octave, each lifting or cutting by `slope / 3` dB, so their sum is the line to
//! within a fraction of a dB. The ladder stops where the line reaches
//! `CLAMP_DB`, so a steep tilt about an extreme pivot cannot run away, and it
//! is normalised so the pivot itself is at exactly 0 dB.

use crate::biquad::Biquad;
use crate::eq::Analogue;

/// Where the line stops climbing, either way.
pub const CLAMP_DB: f64 = 18.0;
/// Octaves between one shelf and the next.
const SPACING: f64 = 1.0 / 3.0;
/// Shelves are placed within this range, so the line holds to 20 kHz.
const LOWEST_HZ: f64 = 8.0;
const HIGHEST_HZ: f64 = 50000.0;
pub const MAX_STAGES: usize = 40;

/// Valid as zeros only after `design`: a zeroed biquad outputs silence.
#[derive(Clone, Copy)]
pub struct Tilt {
    stages: [Biquad; MAX_STAGES],
    count: usize,
    gain: f64,
}

impl Tilt {
    /// Flat.
    pub const fn new() -> Self {
        Self { stages: [Biquad::identity(); MAX_STAGES], count: 0, gain: 1.0 }
    }

    /// Set the line: `slope` dB per octave (positive brightens), about `pivot`
    /// Hz. Filter state is kept, so a slow sweep does not click.
    pub fn design(&mut self, rate: f64, pivot: f64, slope: f64) {
        let pivot = pivot.clamp(10.0, 0.49 * rate);
        // The octaves each side of the pivot the line may span: where it
        // reaches the clamp, or the edge of the audible range, whichever is
        // first.
        let reach = if slope == 0.0 { 0.0 } else { (CLAMP_DB / libm::fabs(slope)).min(14.0) };
        let low = (-reach).max(libm::log(LOWEST_HZ / pivot) * core::f64::consts::LOG2_E);
        let high = reach.min(libm::log(HIGHEST_HZ / pivot) * core::f64::consts::LOG2_E);
        let count = if slope == 0.0 || high <= low { 0 } else { (((high - low) / SPACING + 0.5) as usize).clamp(1, MAX_STAGES) };
        let width = if count == 0 { 0.0 } else { (high - low) / count as f64 };

        // Each shelf lifts by the line's rise over its own width.
        let step_db = slope * width;
        let root = libm::pow(10.0, libm::fabs(step_db) / 40.0);
        // A rising shelf has its zero below its pole; a falling one the reverse.
        let (zero, pole) = if step_db >= 0.0 { (1.0 / root, root) } else { (root, 1.0 / root) };
        let shelf = Analogue { n: [1.0, 1.0 / zero, 0.0], d: [1.0, 1.0 / pole, 0.0] };

        for k in 0..MAX_STAGES {
            if k < count {
                let centre = pivot * libm::exp((low + width * (k as f64 + 0.5)) * core::f64::consts::LN_2);
                let b = shelf.digital(rate, centre);
                self.stages[k].set(b.b0, b.b1, b.b2, b.a1, b.a2);
            } else {
                self.stages[k].set(1.0, 0.0, 0.0, 0.0, 0.0);
            }
        }
        self.count = count;
        // Nothing but the pivot's own level is left to normalise.
        let mut at_pivot = 1.0;
        for s in &self.stages[..count] {
            at_pivot *= s.magnitude(rate, pivot);
        }
        self.gain = 1.0 / at_pivot;
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let mut y = x;
        for s in &mut self.stages[..self.count] {
            y = s.process(y);
        }
        y * self.gain
    }

    pub fn reset(&mut self) {
        for s in &mut self.stages {
            s.reset();
        }
    }

    /// Squared magnitude, given cos and sin of w and of 2w (see `Biquad::power`).
    pub fn power(&self, c1: f64, s1: f64, c2: f64, s2: f64) -> f64 {
        let mut p = self.gain * self.gain;
        for s in &self.stages[..self.count] {
            p *= s.power(c1, s1, c2, s2);
        }
        p
    }

    /// The magnitude response at `hz`, in dB, for tests and for drawing.
    pub fn response_db(&self, rate: f64, hz: f64) -> f64 {
        let mut m = self.gain;
        for s in &self.stages[..self.count] {
            m *= s.magnitude(rate, hz);
        }
        20.0 * libm::log10(m.max(1.0e-12))
    }
}

impl Default for Tilt {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48000.0;

    fn target(pivot: f64, slope: f64, hz: f64) -> f64 {
        (slope * libm::log2(hz / pivot)).clamp(-CLAMP_DB, CLAMP_DB)
    }

    #[test]
    fn follows_the_line_across_the_audio_band() {
        // A sixth-octave sweep: a sparse grid once hid large filter errors.
        for pivot in [100.0, 1000.0, 10000.0] {
            for slope in [-6.0, -3.0, -1.0, -0.25, 0.25, 1.0, 3.0, 6.0] {
                let mut t = Tilt::new();
                t.design(RATE, pivot, slope);
                let mut f = 20.0;
                while f <= 20000.0 {
                    let want = target(pivot, slope, f);
                    let got = t.response_db(RATE, f);
                    // Within about an octave and a half of a clamp the line turns a corner no shelf can follow.
                    let near_clamp = (want.abs() - CLAMP_DB).abs() < 1.5 * slope.abs();
                    let tolerance = if near_clamp { 3.0 } else { 0.5 };
                    assert!((got - want).abs() < tolerance, "pivot {pivot} slope {slope} at {f}: {got} for {want}");
                    f *= 1.122_462;
                }
            }
        }
    }

    #[test]
    fn the_pivot_does_not_move() {
        for pivot in [30.0, 500.0, 1000.0, 8000.0, 18000.0] {
            for slope in [-6.0, -2.0, 0.5, 6.0] {
                let mut t = Tilt::new();
                t.design(RATE, pivot, slope);
                assert!(t.response_db(RATE, pivot).abs() < 1.0e-6, "{pivot} {slope}");
            }
        }
    }

    #[test]
    fn the_ends_are_held_within_the_clamp() {
        let mut t = Tilt::new();
        t.design(RATE, 1000.0, 6.0);
        for hz in [10.0, 20.0, 20000.0, 22000.0] {
            assert!(t.response_db(RATE, hz).abs() < CLAMP_DB + 1.5, "{hz}");
        }
    }

    #[test]
    fn zero_slope_is_exactly_flat() {
        let mut t = Tilt::new();
        t.design(RATE, 1000.0, 0.0);
        let mut x = 0.3;
        for _ in 0..100 {
            assert_eq!(t.process(x), x);
            x = -x * 0.9;
        }
    }

    #[test]
    fn is_stable_at_every_extreme() {
        for rate in [22050.0, 44100.0, 96000.0] {
            for pivot in [1.0, 20.0, 20000.0, 90000.0] {
                for slope in [-6.0, 6.0] {
                    let mut t = Tilt::new();
                    t.design(rate, pivot, slope);
                    let mut peak: f64 = 0.0;
                    for n in 0..20000 {
                        let y = t.process(if n % 50 == 0 { 1.0 } else { 0.0 });
                        assert!(y.is_finite());
                        peak = peak.max(y.abs());
                    }
                    assert!(peak < 100.0, "{rate} {pivot} {slope}: {peak}");
                }
            }
        }
    }
}
