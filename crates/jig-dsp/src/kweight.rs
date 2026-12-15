// crates/jig-dsp/src/kweight.rs

use crate::biquad::Biquad;

/// The K-weighting of ITU-R BS.1770-4: a high shelf modelling the head, then
/// a high pass (the "RLB" curve).
///
/// The standard gives coefficients at 48 kHz only. These are derived for any
/// rate from the analogue prototype's parameters, as libebur128 does, and at
/// 48 kHz reproduce the standard's own figures (see the tests).
pub struct KWeighting {
    shelf: Biquad,
    high_pass: Biquad,
}

const SHELF_F0: f64 = 1681.974450955533;
const SHELF_GAIN_DB: f64 = 3.999843853973347;
const SHELF_Q: f64 = 0.7071752369554196;
const HP_F0: f64 = 38.13547087602444;
const HP_Q: f64 = 0.5003270373238773;

impl KWeighting {
    pub const fn new() -> Self {
        Self { shelf: Biquad::identity(), high_pass: Biquad::identity() }
    }

    pub fn set_rate(&mut self, sample_rate: f64) {
        let pi = core::f64::consts::PI;

        let k = libm::tan(pi * SHELF_F0 / sample_rate);
        let vh = libm::pow(10.0, SHELF_GAIN_DB / 20.0);
        let vb = libm::pow(vh, 0.4996667741545416);
        let a0 = 1.0 + k / SHELF_Q + k * k;
        self.shelf.set(
            (vh + vb * k / SHELF_Q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / SHELF_Q + k * k) / a0,
            2.0 * (k * k - 1.0) / a0,
            (1.0 - k / SHELF_Q + k * k) / a0,
        );

        let k = libm::tan(pi * HP_F0 / sample_rate);
        let a0 = 1.0 + k / HP_Q + k * k;
        self.high_pass.set(1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / HP_Q + k * k) / a0);

        self.reset();
    }

    pub fn reset(&mut self) {
        self.shelf.reset();
        self.high_pass.reset();
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        self.high_pass.process(self.shelf.process(x))
    }
}

impl Default for KWeighting {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_bs1770_coefficients_at_48k() {
        let mut k = KWeighting::new();
        k.set_rate(48000.0);
        // BS.1770-4 Tables 1 and 2.
        let close = |a: f64, b: f64| (a - b).abs() < 1.0e-8;
        assert!(close(k.shelf.b0, 1.53512485958697));
        assert!(close(k.shelf.b1, -2.69169618940638));
        assert!(close(k.shelf.b2, 1.19839281085285));
        assert!(close(k.shelf.a1, -1.69065929318241));
        assert!(close(k.shelf.a2, 0.73248077421585));
        assert!(close(k.high_pass.a1, -1.99004745483398));
        assert!(close(k.high_pass.a2, 0.99007225036621));
    }
}
