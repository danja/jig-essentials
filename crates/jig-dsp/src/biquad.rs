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
    fn identity_passes_through() {
        let mut f = Biquad::identity();
        for x in [0.5, -0.25, 1.0] {
            assert_eq!(f.process(x), x);
        }
    }
}
