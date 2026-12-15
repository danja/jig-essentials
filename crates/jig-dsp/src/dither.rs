// crates/jig-dsp/src/dither.rs

/// Quantisation to a delivery word length with TPDF dither, and optional
/// first-order noise shaping.
///
/// TPDF dither (the sum of two uniform values, two LSB peak to peak) makes the
/// quantisation error independent of the signal: noise, not distortion. Noise
/// shaping feeds the previous error back, which moves that noise towards high
/// frequencies where hearing is less sensitive, at the cost of more noise in
/// total.
pub struct Dither {
    lsb: f64,
    shaping: bool,
    error: f64,
    seed: u32,
}

impl Dither {
    pub const fn new() -> Self {
        Self { lsb: 0.0, shaping: false, error: 0.0, seed: 0x2545_f491 }
    }

    /// `bits` of 0 turns dither off, so `process` passes samples unchanged.
    pub fn set(&mut self, bits: u32, shaping: bool) {
        self.lsb = if bits == 0 { 0.0 } else { libm::ldexp(1.0, 1 - bits as i32) };
        self.shaping = shaping;
        self.error = 0.0;
    }

    #[inline]
    fn uniform(&mut self) -> f64 {
        // xorshift32: fast, allocation-free, and plenty for dither.
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        x as f64 / 4294967296.0
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.lsb == 0.0 {
            return x;
        }
        let lsb = self.lsb;
        let target = if self.shaping { x as f64 - self.error } else { x as f64 };
        let noise = (self.uniform() + self.uniform() - 1.0) * lsb;
        let q = libm::round((target + noise) / lsb) * lsb;
        self.error = q - target;
        q as f32
    }
}

impl Default for Dither {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_is_transparent() {
        let mut d = Dither::new();
        d.set(0, false);
        for x in [0.123456789f32, -0.5, 1.0e-9] {
            assert_eq!(d.process(x), x);
        }
    }

    #[test]
    fn output_is_on_the_grid() {
        let mut d = Dither::new();
        d.set(16, true);
        for n in 0..1000 {
            let y = d.process((n as f32 * 0.01).sin() * 0.5) as f64 * 32768.0;
            assert_eq!(y, y.round());
        }
    }

    #[test]
    fn a_tone_below_one_lsb_survives_as_its_mean() {
        // Undithered, a constant of a third of an LSB rounds to zero every
        // time. Dithered, it averages to a third of an LSB.
        let mut d = Dither::new();
        d.set(16, false);
        let lsb = 1.0 / 32768.0;
        let n = 200000;
        let mean: f64 = (0..n).map(|_| d.process((lsb / 3.0) as f32) as f64).sum::<f64>() / n as f64;
        assert!((mean / lsb - 1.0 / 3.0).abs() < 0.01, "{}", mean / lsb);
    }

    #[test]
    fn shaping_moves_noise_up() {
        // Error of the shaped quantiser, differenced against the input, has
        // more energy between neighbours that alternate: compare the
        // lag-one autocorrelation of the added noise.
        let lag_one = |shaping: bool| {
            let mut d = Dither::new();
            d.set(16, shaping);
            let e: Vec<f64> = (0..50000)
                .map(|n| {
                    let x = 0.3 * (n as f32 * 0.001).sin();
                    d.process(x) as f64 - x as f64
                })
                .collect();
            let r0: f64 = e.iter().map(|v| v * v).sum();
            let r1: f64 = e.windows(2).map(|w| w[0] * w[1]).sum();
            r1 / r0
        };
        assert!(lag_one(false).abs() < 0.05);
        assert!(lag_one(true) < -0.3, "{}", lag_one(true));
    }
}
