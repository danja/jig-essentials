// crates/jig-dsp/src/oversample.rs

/// Oversampling by 1, 2, 4 or 8 with linear-phase half-band FIR stages, for
/// running a nonlinearity at a higher rate so the harmonics it makes above the
/// original Nyquist frequency are filtered out instead of folding back.
///
/// A half-band filter has every other tap zero apart from the centre, so each
/// 2x stage costs about half its length in multiplies per output. The first
/// stage is long (63 taps: flat to 0.21 of its rate, about 80 dB down by
/// 0.29); the later stages use short filters
/// (23 taps). Coefficients are designed in `new`, with a Kaiser window.
pub struct Oversampler {
    factor: usize,
    up1: HalfBandUp<E1>,
    down1: HalfBandDown<E1>,
    up2: HalfBandUp<E2>,
    down2: HalfBandDown<E2>,
    up3: HalfBandUp<E2>,
    down3: HalfBandDown<E2>,
}

/// Non-centre taps per stage: a half-band of 4K + 3 taps has 2K + 2.
const E1: usize = 32;
const E2: usize = 12;
const KAISER_BETA: f64 = 8.0;

/// Taps of a half-band filter with `e` non-centre taps, at even offsets from
/// the start; the centre tap is 0.5 and not stored.
fn design<const E: usize>() -> [f64; E] {
    let n = 2 * E - 1; // total taps
    let centre = (n - 1) as f64 / 2.0;
    let pi = core::f64::consts::PI;
    let mut taps = [0.0; E];
    let mut sum = 0.0;
    for (j, tap) in taps.iter_mut().enumerate() {
        let d = 2.0 * j as f64 - centre; // always odd
        let sinc = libm::sin(pi * d / 2.0) / (pi * d);
        let r = d / centre;
        let window = bessel_i0(KAISER_BETA * libm::sqrt((1.0 - r * r).max(0.0))) / bessel_i0(KAISER_BETA);
        *tap = sinc * window;
        sum += *tap;
    }
    // The outer taps and the centre sum to one, so DC passes at unity.
    for tap in taps.iter_mut() {
        *tap *= 0.5 / sum;
    }
    taps
}

/// The zeroth-order modified Bessel function, by its power series.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, q) = (1.0, 1.0, x * x / 4.0);
    let mut k = 1.0;
    while term > 1.0e-12 * sum {
        term *= q / (k * k);
        sum += term;
        k += 1.0;
    }
    sum
}

/// One sample in, two out. The centre path is a pure delay of (E - 2) / 2
/// input samples.
struct HalfBandUp<const E: usize> {
    taps: [f64; E],
    history: [f64; E],
    pos: usize,
}

impl<const E: usize> HalfBandUp<E> {
    fn new() -> Self {
        Self { taps: design::<E>(), history: [0.0; E], pos: 0 }
    }

    fn reset(&mut self) {
        self.history = [0.0; E];
        self.pos = 0;
    }

    #[inline]
    fn process(&mut self, x: f64) -> (f64, f64) {
        self.history[self.pos] = x;
        let mut even = 0.0;
        for j in 0..E {
            even += self.taps[j] * self.history[(self.pos + E - j) % E];
        }
        let odd = self.history[(self.pos + E - (E - 2) / 2) % E];
        self.pos = (self.pos + 1) % E;
        // Zero-stuffing halves the level; the factor of two restores it.
        (2.0 * even, odd)
    }
}

/// Two samples in, one out.
struct HalfBandDown<const E: usize> {
    taps: [f64; E],
    evens: [f64; E],
    odds: [f64; E],
    pos: usize,
}

impl<const E: usize> HalfBandDown<E> {
    fn new() -> Self {
        Self { taps: design::<E>(), evens: [0.0; E], odds: [0.0; E], pos: 0 }
    }

    fn reset(&mut self) {
        self.evens = [0.0; E];
        self.odds = [0.0; E];
        self.pos = 0;
    }

    #[inline]
    fn process(&mut self, even: f64, odd: f64) -> f64 {
        self.evens[self.pos] = even;
        let mut y = 0.0;
        for j in 0..E {
            y += self.taps[j] * self.evens[(self.pos + E - j) % E];
        }
        // The centre tap meets the odd sample (E - 2) / 2 + 1 pairs back: the
        // odd sample of the current pair is the newest, and is stored after.
        y += 0.5 * self.odds[(self.pos + E - (E - 2) / 2) % E];
        self.odds[(self.pos + 1) % E] = odd;
        self.pos = (self.pos + 1) % E;
        y
    }
}

impl Oversampler {
    pub fn new() -> Self {
        Self {
            factor: 1,
            up1: HalfBandUp::new(),
            down1: HalfBandDown::new(),
            up2: HalfBandUp::new(),
            down2: HalfBandDown::new(),
            up3: HalfBandUp::new(),
            down3: HalfBandDown::new(),
        }
    }

    /// 1, 2, 4 or 8; anything else is taken as the nearest of those. Resets the
    /// filters.
    pub fn set_factor(&mut self, factor: usize) {
        self.factor = match factor {
            0 | 1 => 1,
            2 | 3 => 2,
            4..=5 => 4,
            _ => 8,
        };
        self.reset();
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    pub fn reset(&mut self) {
        self.up1.reset();
        self.down1.reset();
        self.up2.reset();
        self.down2.reset();
        self.up3.reset();
        self.down3.reset();
    }

    /// The delay of the up and down filters together, in samples at the
    /// original rate. 4x and 8x introduce fractional sample delays.
    pub fn latency(&self) -> f64 {
        // A stage's up and down filters each delay by (taps - 1) / 2 at its
        // own rate, and taps = 2E - 1.
        let stage = |e: usize, rate: f64| (2 * e - 2) as f64 / rate;
        match self.factor {
            1 => 0.0,
            2 => stage(E1, 2.0),
            4 => stage(E1, 2.0) + stage(E2, 4.0),
            _ => stage(E1, 2.0) + stage(E2, 4.0) + stage(E2, 8.0),
        }
    }

    /// Run `f` on `x` at the oversampled rate and return the result at the
    /// original rate.
    #[inline]
    pub fn process(&mut self, x: f32, mut f: impl FnMut(f64) -> f64) -> f32 {
        let x = x as f64;
        match self.factor {
            1 => f(x) as f32,
            2 => {
                let (a, b) = self.up1.process(x);
                let (a, b) = (f(a), f(b));
                self.down1.process(a, b) as f32
            }
            _ => {
                let (a, b) = self.up1.process(x);
                let (a0, a1) = self.up2.process(a);
                let (b0, b1) = self.up2.process(b);
                let mut shape = |v| {
                    if self.factor == 4 {
                        return f(v);
                    }
                    let (u, w) = self.up3.process(v);
                    self.down3.process(f(u), f(w))
                };
                let (a0, a1, b0, b1) = (shape(a0), shape(a1), shape(b0), shape(b1));
                let a = self.down2.process(a0, a1);
                let b = self.down2.process(b0, b1);
                self.down1.process(a, b) as f32
            }
        }
    }
}

impl Default for Oversampler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48000.0;

    fn sine(hz: f32, n: usize) -> f32 {
        (2.0 * core::f32::consts::PI * hz * n as f32 / RATE).sin()
    }

    /// Amplitude of `hz` in `y`, by correlation over whole cycles.
    fn amplitude(y: &[f32], hz: f32) -> f32 {
        let (mut s, mut c) = (0.0f64, 0.0f64);
        for (n, &v) in y.iter().enumerate() {
            let w = 2.0 * core::f64::consts::PI * hz as f64 * n as f64 / RATE as f64;
            s += v as f64 * w.sin();
            c += v as f64 * w.cos();
        }
        (2.0 * (s * s + c * c).sqrt() / y.len() as f64) as f32
    }

    #[test]
    fn half_band_taps_sum_with_the_centre_to_one() {
        let taps = design::<E1>();
        assert!((taps.iter().sum::<f64>() - 0.5).abs() < 1.0e-12);
    }

    #[test]
    fn identity_is_a_delay_of_the_reported_latency() {
        for factor in [2, 4, 8] {
            let mut os = Oversampler::new();
            os.set_factor(factor);
            let lat = os.latency();
            let n = 4800;
            let y: Vec<f32> = (0..n).map(|i| os.process(sine(1000.0, i), |v| v)).collect();
            // Compare against the input moved by the latency, past the start-up.
            let mut worst = 0.0f32;
            for i in 200..n {
                let t = i as f32 - lat as f32;
                let expected = (2.0 * core::f32::consts::PI * 1000.0 * t / RATE).sin();
                worst = worst.max((y[i] - expected).abs());
            }
            assert!(worst < 1.0e-3, "{factor}x: {worst}");
        }
    }

    #[test]
    fn passband_is_flat_to_20_khz() {
        for factor in [2, 4, 8] {
            for hz in [100.0, 10000.0, 20000.0] {
                let mut os = Oversampler::new();
                os.set_factor(factor);
                let y: Vec<f32> = (0..9600).map(|i| os.process(sine(hz, i), |v| v)).collect();
                let a = amplitude(&y[480..], hz);
                assert!((20.0 * a.log10()).abs() < 0.1, "{factor}x {hz} Hz: {a}");
            }
        }
    }

    #[test]
    fn harmonics_above_nyquist_do_not_fold_back() {
        // A hard-clipped 7 kHz sine at 48 kHz: its 5th harmonic (35 kHz)
        // aliases to 13 kHz and its 7th (49 kHz) to 1 kHz when clipped at the
        // base rate. Oversampled, those aliases fall by tens of dB.
        let clip = |v: f64| v.clamp(-0.3, 0.3);
        let alias = |factor: usize| {
            let mut os = Oversampler::new();
            os.set_factor(factor);
            let y: Vec<f32> = (0..48000).map(|i| os.process(sine(7000.0, i), clip)).collect();
            amplitude(&y[480..], 1000.0).max(amplitude(&y[480..], 13000.0))
        };
        let (base, twice, four) = (alias(1), alias(2), alias(4));
        assert!(20.0 * (twice / base).log10() < -10.0, "2x {base} -> {twice}");
        assert!(20.0 * (alias(8) / base).log10() < -20.0);
        assert!(20.0 * (four / base).log10() < -20.0, "4x {base} -> {four}");
    }
}
