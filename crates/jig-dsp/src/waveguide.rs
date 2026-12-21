// crates/jig-dsp/src/waveguide.rs

//! Pieces of a digital waveguide, for strings and bores: a delay line read with a fractional
//! delay, a one-zero loss filter, and a chain of first-order all-passes for dispersion. Each
//! can say what delay it adds at a given frequency, so a loop can be tuned to a note
//! exactly: `Line::tune` takes the delay the whole loop must have and what the other pieces
//! add. Valid as zeros once `tune` or `set` has been called.

use core::f64::consts::PI;

/// A phase delay is `-arg(H) / w`; this keeps it positive (the arg may wrap).
fn delay_of(arg: f64, w: f64) -> f64 {
    let mut d = -arg / w;
    while d < 0.0 {
        d += 2.0 * PI / w;
    }
    d
}

/// The delay in samples of `c0 + c1 z^-1` at angular frequency `w`.
pub fn fir2_delay(c0: f64, c1: f64, w: f64) -> f64 {
    delay_of(libm::atan2(-c1 * libm::sin(w), c0 + c1 * libm::cos(w)), w)
}

/// The gain of `c0 + c1 z^-1` at `w`.
pub fn fir2_gain(c0: f64, c1: f64, w: f64) -> f64 {
    let (re, im) = (c0 + c1 * libm::cos(w), -c1 * libm::sin(w));
    libm::sqrt(re * re + im * im)
}

/// The delay of the all-pass `(a + z^-1) / (1 + a z^-1)` at `w`.
pub fn allpass_delay(a: f64, w: f64) -> f64 {
    let arg = libm::atan2(-libm::sin(w), a + libm::cos(w)) - libm::atan2(-a * libm::sin(w), 1.0 + a * libm::cos(w));
    delay_of(arg, w)
}

/// A delay line of up to N samples, read between samples by linear interpolation.
#[derive(Clone, Copy)]
pub struct Line<const N: usize> {
    buf: [f32; N],
    at: usize,
    whole: usize,
    frac: f64,
}

impl<const N: usize> Line<N> {
    pub fn clear(&mut self) {
        self.buf = [0.0; N];
    }

    /// The most delay this line can give.
    pub const fn max_delay() -> f64 {
        (N - 2) as f64
    }

    /// A delay of exactly `d` samples at low frequency (at least 1).
    pub fn set(&mut self, d: f64) {
        let d = d.clamp(1.0, Self::max_delay());
        self.whole = d as usize;
        self.frac = d - self.whole as f64;
    }

    /// Make the line's own delay at `w` equal `d`, accounting for the interpolator's phase.
    pub fn tune(&mut self, d: f64, w: f64) {
        let d = d.clamp(1.0, Self::max_delay());
        let whole = libm::floor(d);
        let want = d - whole;
        // The interpolator (1 - f) + f z^-1 has a delay that rises from 0 to 1 with f.
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..24 {
            let mid = 0.5 * (lo + hi);
            if fir2_delay(1.0 - mid, mid, w) < want {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        self.whole = whole as usize;
        self.frac = 0.5 * (lo + hi);
    }

    /// The sample written `delay` ago (whole + fractional), without writing.
    #[inline]
    pub fn read(&self) -> f64 {
        let a = self.buf[(self.at + N - self.whole) % N] as f64;
        let b = self.buf[(self.at + N - self.whole - 1) % N] as f64;
        a * (1.0 - self.frac) + b * self.frac
    }

    #[inline]
    pub fn write(&mut self, x: f64) {
        self.buf[self.at] = x as f32;
        self.at += 1;
        if self.at >= N {
            self.at = 0;
        }
    }

    /// Write `x` and return the sample `delay` before it (so a delay of 1 returns the previous input).
    #[inline]
    pub fn tick(&mut self, x: f64) -> f64 {
        self.write(x);
        // `at` has moved on: the newest sample, this input, is one behind it.
        let a = self.buf[(self.at + N - 1 - self.whole) % N] as f64;
        let b = self.buf[(self.at + N - 2 - self.whole) % N] as f64;
        a * (1.0 - self.frac) + b * self.frac
    }
}

/// `g (c0 x + c1 x1)`: a loss that is a little low-pass.
#[derive(Clone, Copy)]
pub struct Loss {
    c0: f64,
    c1: f64,
    x1: f64,
}

impl Loss {
    /// `bright` from 0 (the strongest low-pass, an average of two samples) to 1 (none); `g` the
    /// gain at DC.
    pub fn set(&mut self, bright: f64, g: f64) {
        let b = bright.clamp(0.0, 1.0);
        self.c0 = g * 0.5 * (1.0 + b);
        self.c1 = g * 0.5 * (1.0 - b);
    }

    pub fn delay_at(&self, w: f64) -> f64 {
        fir2_delay(self.c0, self.c1, w)
    }

    pub fn gain_at(&self, w: f64) -> f64 {
        fir2_gain(self.c0, self.c1, w)
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.c0 * x + self.c1 * self.x1;
        self.x1 = x;
        y
    }
}

/// K first-order all-passes of one coefficient: the delay falls with frequency when `a` is
/// negative, which is what stiffness does to a string's upper partials.
#[derive(Clone, Copy)]
pub struct Dispersion<const K: usize> {
    a: f64,
    x1: [f64; K],
    y1: [f64; K],
}

impl<const K: usize> Dispersion<K> {
    pub fn set(&mut self, a: f64) {
        self.a = a.clamp(-0.95, 0.95);
    }

    pub fn delay_at(&self, w: f64) -> f64 {
        if self.a == 0.0 {
            return 0.0;
        }
        K as f64 * allpass_delay(self.a, w)
    }

    pub fn reset(&mut self) {
        self.x1 = [0.0; K];
        self.y1 = [0.0; K];
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if self.a == 0.0 {
            return x;
        }
        let mut v = x;
        for k in 0..K {
            let y = self.a * v + self.x1[k] - self.a * self.y1[k];
            self.x1[k] = v;
            self.y1[k] = y;
            v = y;
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phase_delays_match_the_filters() {
        // Measure by running a sine through and comparing the zero crossing.
        let w = 2.0 * PI * 1000.0 / 48000.0;
        let delay_of_run = |f: &mut dyn FnMut(f64) -> f64| {
            let n = 4000; // 1920 samples from 2016 are 40 whole cycles of 1 kHz
            let y: std::vec::Vec<f64> = (0..n).map(|i| f(libm::sin(w * i as f64))).collect();
            // Phase from a quadrature fit over the last whole cycles.
            let (mut s, mut c) = (0.0, 0.0);
            for i in 2016..3936 {
                s += y[i] * libm::sin(w * i as f64);
                c += y[i] * libm::cos(w * i as f64);
            }
            -libm::atan2(c, s) / w
        };
        let mut loss = Loss { c0: 0.0, c1: 0.0, x1: 0.0 };
        loss.set(0.3, 0.97);
        let measured = delay_of_run(&mut |x| loss.process(x));
        assert!((measured - loss.delay_at(w)).abs() < 1e-3, "{measured} {}", loss.delay_at(w));
        let mut d = Dispersion::<3> { a: 0.0, x1: [0.0; 3], y1: [0.0; 3] };
        d.set(-0.4);
        let measured = delay_of_run(&mut |x| d.process(x));
        assert!((measured - d.delay_at(w)).abs() < 1e-3, "{measured} {}", d.delay_at(w));
        let mut line = Line::<256> { buf: [0.0; 256], at: 0, whole: 0, frac: 0.0 };
        line.tune(20.37, w);
        let measured = delay_of_run(&mut |x| line.tick(x));
        assert!((measured - 20.37).abs() < 1e-3, "{measured}");
    }

    #[test]
    fn dispersion_lowers_the_delay_of_the_highs_when_negative() {
        let d = Dispersion::<4> { a: -0.3, x1: [0.0; 4], y1: [0.0; 4] };
        let low = d.delay_at(2.0 * PI * 100.0 / 48000.0);
        let high = d.delay_at(2.0 * PI * 5000.0 / 48000.0);
        assert!(high < low, "{low} {high}");
    }

    #[test]
    fn a_whole_delay_is_exact() {
        let mut line = Line::<64> { buf: [0.0; 64], at: 0, whole: 0, frac: 0.0 };
        line.set(5.0);
        let y: std::vec::Vec<f64> = (0..10).map(|n| line.tick(if n == 0 { 1.0 } else { 0.0 })).collect();
        assert_eq!(y[5], 1.0);
        assert!(y.iter().enumerate().all(|(n, v)| n == 5 || *v == 0.0));
    }
}
