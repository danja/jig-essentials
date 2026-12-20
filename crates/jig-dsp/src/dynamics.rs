// crates/jig-dsp/src/dynamics.rs

/// Static curve of a compressor with a lower stage, in decibels: from the
/// level of the detector to the gain to apply.
///
/// Above `threshold` the level is reduced by `ratio`, with a soft knee of
/// `knee` dB centred on the threshold (Giannoulis, Massberg and Reiss,
/// "Digital Dynamic Range Compressor Design", JAES 2012). Below
/// `lower_threshold` the lower stage either expands (quiet gets quieter) or
/// compresses upwards (quiet gets louder), by `lower_ratio`. Upward gain is
/// capped at `MAX_BOOST_DB` and expansion at `MAX_CUT_DB`, so silence is
/// neither raised to the noise floor's limit nor sent to minus infinity.
#[derive(Clone, Copy, Debug)]
pub struct GainComputer {
    pub threshold: f32,
    pub ratio: f32,
    pub knee: f32,
    pub lower_threshold: f32,
    pub lower_ratio: f32,
    pub lower: Lower,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lower {
    Off,
    Expand,
    Upward,
}

pub const MAX_BOOST_DB: f32 = 24.0;
pub const MAX_CUT_DB: f32 = -80.0;
/// Detector levels are floored here, so silence is a number.
pub const FLOOR_DB: f32 = -120.0;

/// A detector level in dB: the magnitude of `x`, floored at FLOOR_DB.
#[inline]
pub fn level_db(x: f32) -> f32 {
    20.0 * libm::log10f(libm::fabsf(x).max(1.0e-6))
}

impl GainComputer {
    pub const fn unity() -> Self {
        Self { threshold: 0.0, ratio: 1.0, knee: 0.0, lower_threshold: FLOOR_DB, lower_ratio: 1.0, lower: Lower::Off }
    }

    /// Gain in dB for a detector level in dB.
    #[inline]
    pub fn gain(&self, level: f32) -> f32 {
        let (falling, rising) = self.gain_parts(level);
        falling + rising
    }

    /// The gain in two parts, by which way each moves as the level rises:
    /// compression and upward compression give less gain to a louder level,
    /// expansion gives more. A smoother has to hold each the other way
    /// (GainSmoother), so they are kept apart until then.
    #[inline]
    pub fn gain_parts(&self, level: f32) -> (f32, f32) {
        let x = level.max(FLOOR_DB);
        let slope = 1.0 / self.ratio.max(1.0) - 1.0; // 0 at 1:1, towards -1 at limiting
        let over = x - self.threshold;
        let half = self.knee * 0.5;
        let mut falling = if self.knee > 0.0 && over > -half && over < half {
            let into = over + half;
            slope * into * into / (2.0 * self.knee)
        } else if over >= half {
            slope * over
        } else {
            0.0
        };
        let mut rising = 0.0;

        let under = self.lower_threshold - x;
        if under > 0.0 {
            let r = self.lower_ratio.max(1.0);
            match self.lower {
                Lower::Off => {}
                Lower::Expand => rising = (-under * (r - 1.0)).max(MAX_CUT_DB),
                Lower::Upward => falling += (under * (1.0 - 1.0 / r)).min(MAX_BOOST_DB),
            }
        }
        (falling, rising)
    }
}

/// Smooths a gain in dB, with the "smooth decoupled" detector of the same
/// paper: first a hold that takes a deeper gain change at once and lets it go
/// at the release rate, then a one-pole at the attack rate. Smoothing the
/// gain, not the level, keeps attack and release independent of the ratio;
/// the hold rides over the troughs of a waveform, where a level read sample
/// by sample falls to nothing twice a cycle, so low notes do not ripple.
///
/// The hold must face the way the gain moves on a loud level. Compression
/// and upward compression lower the gain as the level rises, so their hold
/// keeps the lowest gain; expansion raises it, so its hold keeps the highest.
/// One hold for both would shut an expander at every zero crossing.
#[derive(Clone, Copy)]
pub struct GainSmoother {
    attack: f32,
    release: f32,
    held_falling: f32,
    held_rising: f32,
    value: f32,
}

impl GainSmoother {
    pub const fn new() -> Self {
        Self { attack: 0.0, release: 0.0, held_falling: 0.0, held_rising: 0.0, value: 0.0 }
    }

    pub fn set_times(&mut self, sample_rate: f32, attack_ms: f32, release_ms: f32) {
        let coeff = |ms: f32| libm::expf(-1.0 / (ms * 0.001 * sample_rate).max(1.0));
        self.attack = coeff(attack_ms);
        self.release = coeff(release_ms);
    }

    pub fn reset(&mut self) {
        self.held_falling = 0.0;
        self.held_rising = 0.0;
        self.value = 0.0;
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    /// Feed GainComputer::gain_parts for this sample; returns the gain in dB.
    #[inline]
    pub fn process(&mut self, (falling, rising): (f32, f32)) -> f32 {
        self.held_falling = approach(self.held_falling, falling, self.release).min(falling);
        self.held_rising = approach(self.held_rising, rising, self.release).max(rising);
        self.value = approach(self.value, self.held_falling + self.held_rising, self.attack);
        self.value
    }
}

/// One step of a one-pole from `from` towards `to`. A settled value is
/// exactly its target, so unity stays bit-exact and a tail does not crawl
/// through denormals; in f32 a slow approach stalls once each step rounds to
/// nothing, so a step that makes no progress also snaps (as Smoother does).
#[inline]
fn approach(from: f32, to: f32, coeff: f32) -> f32 {
    let next = to + (from - to) * coeff;
    if next == from || (next - to).abs() < 1.0e-6 { to } else { next }
}

impl Default for GainSmoother {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn computer(threshold: f32, ratio: f32, knee: f32) -> GainComputer {
        GainComputer { threshold, ratio, knee, ..GainComputer::unity() }
    }

    #[test]
    fn hard_knee_ratio() {
        let c = computer(-20.0, 4.0, 0.0);
        assert_eq!(c.gain(-30.0), 0.0);
        assert_eq!(c.gain(-20.0), 0.0);
        // 12 dB over at 4:1 comes out 3 dB over: 9 dB of reduction.
        assert!((c.gain(-8.0) + 9.0).abs() < 1.0e-5);
    }

    #[test]
    fn soft_knee_is_continuous_and_meets_the_hard_curve() {
        let soft = computer(-20.0, 4.0, 10.0);
        let hard = computer(-20.0, 4.0, 0.0);
        assert_eq!(soft.gain(-25.0), 0.0);
        assert!((soft.gain(-15.0) - hard.gain(-15.0)).abs() < 1.0e-5);
        let mut previous = soft.gain(-40.0);
        for i in 0..400 {
            let g = soft.gain(-40.0 + i as f32 * 0.1);
            assert!(g <= previous + 1.0e-6 && previous - g < 0.1, "smooth and falling at {i}");
            previous = g;
        }
        // At the threshold, inside the knee, there is already some reduction,
        // but less than the hard curve gives half a knee above.
        assert!(soft.gain(-20.0) < 0.0 && soft.gain(-20.0) > hard.gain(-15.0));
    }

    #[test]
    fn unity_is_exactly_zero() {
        let c = GainComputer::unity();
        for level in [-200.0, -60.0, 0.0, 12.0] {
            assert_eq!(c.gain(level), 0.0);
        }
    }

    #[test]
    fn lower_stage_expands_or_lifts_and_is_capped() {
        let mut c = GainComputer { lower_threshold: -50.0, lower_ratio: 2.0, lower: Lower::Expand, ..GainComputer::unity() };
        assert!((c.gain(-60.0) + 10.0).abs() < 1.0e-5);
        // Silence is floored at -120 dB: 70 under at 2:1 is -70, inside the cap.
        assert_eq!(c.gain(-200.0), -70.0);
        c.lower = Lower::Upward;
        assert!((c.gain(-60.0) - 5.0).abs() < 1.0e-5);
        c.lower_ratio = 4.0;
        assert_eq!(c.gain(-200.0), MAX_BOOST_DB);
        c.lower = Lower::Expand;
        assert_eq!(c.gain(-200.0), MAX_CUT_DB);
        assert_eq!(c.gain(-40.0), 0.0);
    }

    #[test]
    fn a_low_note_does_not_make_the_gain_ripple() {
        // A 40 Hz sine read sample by sample through 4:1 at -20 dB: the level
        // falls to nothing twice a cycle, and a plain one-pole on the gain
        // climbs back in each trough. The hold rides over them.
        let c = computer(-20.0, 4.0, 0.0);
        let mut s = GainSmoother::new();
        s.set_times(48000.0, 5.0, 100.0);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for n in 0..48000 {
            let x = libm::sinf(2.0 * core::f32::consts::PI * 40.0 * n as f32 / 48000.0);
            let level = level_db(x);
            let g = s.process(c.gain_parts(level));
            if n > 24000 {
                low = low.min(g);
                high = high.max(g);
            }
        }
        assert!((low + 15.0).abs() < 0.2, "{low}");
        assert!(high - low < 1.5, "ripple {} dB", high - low);
    }

    #[test]
    fn an_expander_stays_open_through_zero_crossings() {
        // A -40 dB sine, 20 under a -20 dB lower threshold at 2:1: steady at
        // -20 dB of gain. Held the compressor's way, every zero crossing
        // would read as silence and the expander would shut to its floor.
        let c = GainComputer { lower_threshold: -20.0, lower_ratio: 2.0, lower: Lower::Expand, ..GainComputer::unity() };
        let mut s = GainSmoother::new();
        s.set_times(48000.0, 5.0, 100.0);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for n in 0..48000 {
            let x = 0.01 * libm::sinf(2.0 * core::f32::consts::PI * 100.0 * n as f32 / 48000.0);
            let level = level_db(x);
            let g = s.process(c.gain_parts(level));
            if n > 24000 {
                low = low.min(g);
                high = high.max(g);
            }
        }
        assert!((high + 20.0).abs() < 0.2, "{high}");
        assert!(high - low < 1.5, "ripple {} dB", high - low);
    }

    #[test]
    fn smoother_attacks_and_releases_at_their_own_rates() {
        let mut s = GainSmoother::new();
        s.set_times(48000.0, 1.0, 100.0);
        for _ in 0..48 {
            s.process((-10.0, 0.0));
        }
        // One attack time constant: 63% of the way.
        assert!((s.value() + 6.32).abs() < 0.1, "{}", s.value());
        for _ in 0..2000 {
            s.process((-10.0, 0.0));
        }
        assert_eq!(s.value(), -10.0);
        for _ in 0..4800 {
            s.process((0.0, 0.0));
        }
        assert!((s.value() + 3.68).abs() < 0.1, "{}", s.value());
    }
}
