// crates/jig-dsp/src/biquad.rs

/// Second-order section, transposed direct form II, in f64.
///
/// f64 because a meter's filters run at very low frequencies relative to the
/// sample rate (K-weighting's high pass sits at 38 Hz), where f32 coefficients
/// lose enough precision to shift a loudness reading.
#[derive(Clone, Copy)]
pub struct Biquad {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    /// A section that passes its input unchanged.
    pub const fn identity() -> Self {
        Self { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 }
    }

    /// Coefficients normalised so a0 is 1.
    pub fn set(&mut self, b0: f64, b1: f64, b2: f64, a1: f64, a2: f64) {
        self.b0 = b0;
        self.b1 = b1;
        self.b2 = b2;
        self.a1 = a1;
        self.a2 = a2;
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Bilinear-transform designs from the RBJ cookbook. Coefficients change
    /// without resetting the state, so a slow sweep does not click.
    pub fn set_lowpass(&mut self, sample_rate: f64, hz: f64, q: f64) {
        let (cos, alpha) = Self::prewarp(sample_rate, hz, q);
        let a0 = 1.0 + alpha;
        let b = (1.0 - cos) / 2.0 / a0;
        self.set(b, 2.0 * b, b, -2.0 * cos / a0, (1.0 - alpha) / a0);
    }

    pub fn set_highpass(&mut self, sample_rate: f64, hz: f64, q: f64) {
        let (cos, alpha) = Self::prewarp(sample_rate, hz, q);
        let a0 = 1.0 + alpha;
        let b = (1.0 + cos) / 2.0 / a0;
        self.set(b, -2.0 * b, b, -2.0 * cos / a0, (1.0 - alpha) / a0);
    }

    pub fn set_allpass(&mut self, sample_rate: f64, hz: f64, q: f64) {
        let (cos, alpha) = Self::prewarp(sample_rate, hz, q);
        let a0 = 1.0 + alpha;
        let (a1, a2) = (-2.0 * cos / a0, (1.0 - alpha) / a0);
        self.set(a2, a1, 1.0, a1, a2);
    }

    fn prewarp(sample_rate: f64, hz: f64, q: f64) -> (f64, f64) {
        // Kept below Nyquist so a high setting at a low rate stays stable.
        let hz = hz.clamp(1.0, 0.49 * sample_rate);
        let w = 2.0 * core::f64::consts::PI * hz / sample_rate;
        (libm::cos(w), libm::sin(w) / (2.0 * q))
    }

    /// Magnitude response at `hz`, for tests and for drawing curves.
    pub fn magnitude(&self, sample_rate: f64, hz: f64) -> f64 {
        let w = 2.0 * core::f64::consts::PI * hz / sample_rate;
        let (c1, s1, c2, s2) = (libm::cos(w), libm::sin(w), libm::cos(2.0 * w), libm::sin(2.0 * w));
        let (nr, ni) = (self.b0 + self.b1 * c1 + self.b2 * c2, -(self.b1 * s1 + self.b2 * s2));
        let (dr, di) = (1.0 + self.a1 * c1 + self.a2 * c2, -(self.a1 * s1 + self.a2 * s2));
        libm::sqrt((nr * nr + ni * ni) / (dr * dr + di * di))
    }

    /// Squared magnitude, given cos and sin of w and of 2w. For evaluating
    /// many sections at one frequency without repeating the trigonometry.
    #[inline]
    pub fn power(&self, c1: f64, s1: f64, c2: f64, s2: f64) -> f64 {
        let n = (self.b0 + self.b1 * c1 + self.b2 * c2, self.b1 * s1 + self.b2 * s2);
        let d = (1.0 + self.a1 * c1 + self.a2 * c2, self.a1 * s1 + self.a2 * s2);
        (n.0 * n.0 + n.1 * n.1) / (d.0 * d.0 + d.1 * d.1)
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn designs_have_their_textbook_responses() {
        let (rate, f, q) = (48000.0, 1000.0, core::f64::consts::FRAC_1_SQRT_2);
        let mut b = Biquad::identity();
        b.set_lowpass(rate, f, q);
        assert!((b.magnitude(rate, 10.0) - 1.0).abs() < 1.0e-4);
        assert!((b.magnitude(rate, f) - q).abs() < 1.0e-9, "Butterworth is -3 dB at f0");
        b.set_highpass(rate, f, q);
        assert!((b.magnitude(rate, 20000.0) - 1.0).abs() < 1.0e-2);
        assert!((b.magnitude(rate, f) - q).abs() < 1.0e-9);
        b.set_allpass(rate, f, q);
        for hz in [20.0, 1000.0, 15000.0] {
            assert!((b.magnitude(rate, hz) - 1.0).abs() < 1.0e-9);
        }
    }

    #[test]
    fn identity_passes_through() {
        let mut f = Biquad::identity();
        for x in [0.5, -0.25, 1.0] {
            assert_eq!(f.process(x), x);
        }
    }
}
