// crates/jig-dsp/src/filter.rs

//! Filters whose cutoff can move every sample: a state variable filter and a
//! four-pole ladder, both zero-delay-feedback (topology-preserving transform,
//! after Vadim Zavalishin's "The Art of VA Filter Design"). Valid as zeros.

/// State variable filter. `set(g, damping)` takes `g = tan(pi fc / fs)` and the
/// damping `r = 1 / (2 Q)`.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    g: f64,
    r: f64,
    s1: f64,
    s2: f64,
}

/// What `Svf::process` gives.
#[derive(Clone, Copy, Debug)]
pub struct SvfOut {
    pub low: f64,
    pub band: f64,
    pub high: f64,
}

impl Svf {
    pub fn set(&mut self, g: f64, damping: f64) {
        self.g = g;
        self.r = damping;
    }

    pub fn reset(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    /// Round what is left of an old sound to zero, for a filter in a loop or after silence: denormals are slow.
    pub fn flush(&mut self) {
        for s in [&mut self.s1, &mut self.s2] {
            if libm::fabs(*s) < 1.0e-15 {
                *s = 0.0;
            }
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> SvfOut {
        let (g, r) = (self.g, self.r);
        let high = (x - (2.0 * r + g) * self.s1 - self.s2) / (1.0 + 2.0 * r * g + g * g);
        let band = g * high + self.s1;
        let low = g * band + self.s2;
        self.s1 = g * high + band;
        self.s2 = g * band + low;
        SvfOut { low, band, high }
    }
}

/// Four one-pole low-pass sections with feedback `k` around them (about 4 is
/// self-oscillation), the input and the feedback soft-clipped by `tanh`.
#[derive(Clone, Copy)]
pub struct Ladder {
    g: f64,
    k: f64,
    s: [f64; 4],
}

impl Ladder {
    /// `g = tan(pi fc / fs)`, and the feedback `k` (0 to about 4.4).
    pub fn set(&mut self, g: f64, k: f64) {
        self.g = g;
        self.k = k;
    }

    pub fn reset(&mut self) {
        self.s = [0.0; 4];
    }

    /// `drive` is how hard the input is saturated: 0 leaves it alone, and the larger it is the
    /// earlier it bends.
    #[inline]
    pub fn process(&mut self, x: f64, drive: f64) -> f64 {
        let big_g = self.g / (1.0 + self.g);
        let one_minus = 1.0 - big_g;
        let g2 = big_g * big_g;
        let [s1, s2, s3, s4] = self.s;
        // y4 = G^4 u + s_part: each section is y = G x + (1 - G) s.
        let s_part = one_minus * (g2 * big_g * s1 + g2 * s2 + big_g * s3 + s4);
        // Small signals pass untouched at no drive; more drive saturates harder. The loop
        // is always bounded, which is what keeps self-oscillation finite.
        let input = if drive < 1.0e-3 { x } else { libm::tanh(drive * x) / drive };
        let u = (input - self.k * s_part) / (1.0 + self.k * g2 * g2);
        let a = drive.max(0.25);
        let u = libm::tanh(a * u) / a;
        let mut v = u;
        let mut y = 0.0;
        for i in 0..4 {
            let vi = big_g * (v - self.s[i]);
            y = vi + self.s[i];
            self.s[i] = y + vi;
            v = y;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tan_g(rate: f64, hz: f64) -> f64 {
        libm::tan(core::f64::consts::PI * hz / rate)
    }

    /// Steady-state gain in dB of a sine at `hz` through `f`.
    fn gain_db(rate: f64, hz: f64, mut f: impl FnMut(f64) -> f64) -> f64 {
        let n = (rate * 0.5) as usize;
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..n * 2 {
            let w = 2.0 * core::f64::consts::PI * hz * i as f64 / rate;
            let y = f(0.1 * libm::sin(w));
            if i >= n {
                re += y * libm::sin(w);
                im += y * libm::cos(w);
            }
        }
        20.0 * libm::log10(2.0 * libm::sqrt(re * re + im * im) / n as f64 / 0.1)
    }

    #[test]
    fn the_svf_follows_its_analogue_prototype() {
        let rate = 96000.0;
        for (hz, q) in [(1000.0, 0.707), (4000.0, 2.0), (500.0, 8.0)] {
            for test in [500.0, 1000.0, 2000.0, 4000.0, 8000.0] {
                let mut f = Svf { g: 0.0, r: 0.0, s1: 0.0, s2: 0.0 };
                f.set(tan_g(rate, hz), 1.0 / (2.0 * q));
                let got = gain_db(rate, test, |x| f.process(x).low);
                let w = test / hz;
                let want = -10.0 * libm::log10((1.0 - w * w) * (1.0 - w * w) + (w / q) * (w / q));
                // Bilinear warping bends the stop band towards Nyquist, so the figure is held to a twelfth of the rate.
                assert!((got - want).abs() < 0.5, "{hz} Hz Q {q} at {test}: {got} against {want}");
            }
        }
    }

    #[test]
    fn the_ladder_is_12_db_down_at_the_cutoff_with_no_resonance() {
        let rate = 96000.0;
        let mut f = Ladder { g: 0.0, k: 0.0, s: [0.0; 4] };
        f.set(tan_g(rate, 1000.0), 0.0);
        let got = gain_db(rate, 1000.0, |x| f.process(x, 1.0));
        // tanh(0.1 sin) is nearly linear: the overall gain is 1.
        assert!((got + 12.04).abs() < 1.0, "{got}");
    }

    #[test]
    fn the_ladder_rings_at_the_cutoff_when_the_feedback_is_up() {
        let rate = 96000.0;
        let mut f = Ladder { g: 0.0, k: 0.0, s: [0.0; 4] };
        f.set(tan_g(rate, 1500.0), 4.3);
        let mut y = vec![0.0; 96000];
        for (n, v) in y.iter_mut().enumerate() {
            *v = f.process(if n < 20 { 0.5 } else { 0.0 }, 1.0);
        }
        let tail = &y[48000..];
        assert!(tail.iter().map(|v| v.abs()).fold(0.0, f64::max) > 0.05, "it did not ring");
        assert!(tail.iter().all(|v| v.abs() < 2.0));
        let crossings = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let hz = crossings as f64 / (tail.len() as f64 / rate);
        assert!((hz / 1500.0 - 1.0).abs() < 0.03, "{hz}");
    }

    #[test]
    fn extremes_stay_finite() {
        let mut f = Ladder { g: 0.0, k: 0.0, s: [0.0; 4] };
        let mut s = Svf { g: 0.0, r: 0.0, s1: 0.0, s2: 0.0 };
        for (hz, k) in [(20.0f64, 4.4), (20000.0, 4.4), (1.0e-3, 0.0)] {
            f.set(tan_g(96000.0, hz.max(1.0e-3)), k);
            s.set(tan_g(96000.0, hz.max(1.0e-3)), 0.01);
            for n in 0..20000 {
                let x = if n % 100 < 50 { 1.0 } else { -1.0 };
                assert!(f.process(x, 4.0).is_finite() && s.process(x).low.is_finite());
            }
        }
    }
}
