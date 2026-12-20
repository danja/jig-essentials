// crates/jig-dsp/src/eq.rs

use crate::biquad::Biquad;
use core::f64::consts::PI;

/// Equaliser bands whose response follows the analogue prototype up to
/// Nyquist, where a bilinear design is squeezed ("cramped").
///
/// After M. Vicanek, "Matched Second Order Digital Filters" (2016): the poles
/// are the analogue poles mapped by z = exp(sT), and the numerator is the one
/// whose squared magnitude equals the analogue filter's at DC, at the centre
/// frequency and at Nyquist.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    Bell = 0,
    LowShelf,
    HighShelf,
    LowCut,
    HighCut,
    Notch,
    BandPass,
}

impl Kind {
    pub fn from_index(i: i32) -> Self {
        match i {
            1 => Kind::LowShelf,
            2 => Kind::HighShelf,
            3 => Kind::LowCut,
            4 => Kind::HighCut,
            5 => Kind::Notch,
            6 => Kind::BandPass,
            _ => Kind::Bell,
        }
    }
}

/// An analogue second-order section at 1 rad/s: (n2 s² + n1 s + n0) over
/// (d2 s² + d1 s + d0).
#[derive(Clone, Copy)]
pub struct Analogue {
    pub n: [f64; 3],
    pub d: [f64; 3],
}

impl Analogue {
    pub const UNITY: Self = Self { n: [1.0, 0.0, 0.0], d: [1.0, 0.0, 0.0] };

    /// Squared magnitude at `w` times the centre frequency.
    pub fn power(&self, w: f64) -> f64 {
        let at = |c: &[f64; 3]| {
            let (re, im) = (c[0] - c[2] * w * w, c[1] * w);
            re * re + im * im
        };
        at(&self.n) / at(&self.d)
    }

    /// The matched digital section at `hz`.
    pub fn digital(&self, rate: f64, hz: f64) -> Biquad {
        // Matching maps the poles exactly but fits the zeros only at three
        // frequencies, so a section whose zeros are nearer the jw axis than
        // its poles (a cut bell, a low shelf cut, a high shelf boost) is
        // designed as its reciprocal and inverted. The fitted numerator is
        // minimum phase, so the inverse is stable.
        let full = self.n.iter().chain(self.d.iter()).all(|&c| c != 0.0);
        if full && self.n[1] / self.n[2] < self.d[1] / self.d[2] {
            let r = Analogue { n: self.d, d: self.n }.matched(rate, hz);
            let mut out = Biquad::identity();
            out.set(1.0 / r.b0, r.a1 / r.b0, r.a2 / r.b0, r.b1 / r.b0, r.b2 / r.b0);
            return out;
        }
        self.matched(rate, hz)
    }

    fn matched(&self, rate: f64, hz: f64) -> Biquad {
        let w0 = 2.0 * PI * hz / rate;
        let mut out = Biquad::identity();
        let (a1, a2) = if self.d[2] == 0.0 {
            if self.d[1] == 0.0 {
                return out;
            }
            (-libm::exp(-w0 * self.d[0] / self.d[1]), 0.0)
        } else {
            // s² + 2 zeta wn s + wn²
            let wn = libm::sqrt(self.d[0] / self.d[2]);
            let zeta = self.d[1] / self.d[2] / (2.0 * wn);
            let w = wn * w0;
            let decay = libm::exp(-zeta * w);
            let a1 = if zeta <= 1.0 {
                -2.0 * decay * libm::cos(w * libm::sqrt(1.0 - zeta * zeta))
            } else {
                let r = w * libm::sqrt(zeta * zeta - 1.0);
                -(libm::exp(r - zeta * w) + libm::exp(-r - zeta * w))
            };
            (a1, decay * decay)
        };
        // |A|² and |B|² as c0 cos²(w/2) + c1 sin²(w/2) + c2 sin²(w).
        let square = |x: f64| x * x;
        let a = [square(1.0 + a1 + a2), square(1.0 - a1 + a2), -4.0 * a2];
        let phi1 = square(libm::sin(w0 / 2.0));
        let phi = [1.0 - phi1, phi1, 4.0 * phi1 * (1.0 - phi1)];
        let b0 = a[0] * self.power(0.0);
        let b1 = a[1] * self.power(PI / w0);
        if self.n[1] == 0.0 && self.n[2] != 0.0 && self.n[0] != 0.0 {
            // A notch: zeros on the circle at w0, level set at DC.
            let c = -2.0 * libm::cos(w0);
            let g = libm::sqrt(b0) / (2.0 + c);
            out.set(g, g * c, g, a1, a2);
            return out;
        }
        let here = (a[0] * phi[0] + a[1] * phi[1] + a[2] * phi[2]) * self.power(1.0);
        if self.n[0] == 0.0 && self.n[1] == 0.0 {
            // A high pass: both zeros at DC, level set at the centre. The
            // general fit would put only one there and flatten the stopband.
            let g = libm::sqrt(here) / (4.0 * phi1);
            out.set(g, -2.0 * g, g, a1, a2);
            return out;
        }
        let b2 = if self.d[2] == 0.0 { 0.0 } else { (here - b0 * phi[0] - b1 * phi[1]) / phi[2] };
        let (r0, r1) = (libm::sqrt(b0), libm::sqrt(b1));
        let w = 0.5 * (r0 + r1);
        let n0 = 0.5 * (w + libm::sqrt((w * w + b2).max(0.0)));
        let n2 = if n0 > 0.0 { -b2 / (4.0 * n0) } else { 0.0 };
        out.set(n0, 0.5 * (r0 - r1), n2, a1, a2);
        out
    }
}

pub const MAX_SECTIONS: usize = 4;

/// The analogue sections of a band; returns how many are used. `order` (1 to
/// 8, in steps of 6 dB per octave) applies to the cuts, and there `q` scales
/// the Butterworth resonance, 0.707 leaving it flat.
pub fn sections(kind: Kind, gain_db: f64, q: f64, order: usize, out: &mut [Analogue; MAX_SECTIONS]) -> usize {
    let a = libm::pow(10.0, gain_db / 40.0);
    let root = libm::sqrt(a);
    out[0] = match kind {
        Kind::Bell => Analogue { n: [1.0, a / q, 1.0], d: [1.0, 1.0 / (a * q), 1.0] },
        Kind::LowShelf => Analogue { n: [a * a, a * root / q, a], d: [1.0, root / q, a] },
        Kind::HighShelf => Analogue { n: [a, a * root / q, a * a], d: [a, root / q, 1.0] },
        Kind::Notch => Analogue { n: [1.0, 0.0, 1.0], d: [1.0, 1.0 / q, 1.0] },
        Kind::BandPass => Analogue { n: [0.0, 1.0 / q, 0.0], d: [1.0, 1.0 / q, 1.0] },
        Kind::LowCut | Kind::HighCut => {
            let order = order.clamp(1, 2 * MAX_SECTIONS);
            let pairs = order / 2;
            let low_cut = kind == Kind::LowCut;
            for k in 0..pairs {
                // Butterworth pole pairs, least damped last.
                let angle = PI * (2 * k + 1) as f64 / (2 * order) as f64;
                let mut damping = 2.0 * libm::sin(angle);
                if k == 0 {
                    damping *= core::f64::consts::FRAC_1_SQRT_2 / q;
                }
                out[k] = Analogue {
                    n: if low_cut { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] },
                    d: [1.0, damping, 1.0],
                };
            }
            if order % 2 == 1 {
                out[pairs] = Analogue { n: if low_cut { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }, d: [1.0, 1.0, 0.0] };
            }
            return order.div_ceil(2);
        }
    };
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48000.0;

    /// `tolerance` dB, plus `per_db` for every dB the analogue response is down.
    fn compare(kind: Kind, hz: f64, gain: f64, q: f64, order: usize, tolerance: f64, per_db: f64) {
        let mut s = [Analogue::UNITY; MAX_SECTIONS];
        let n = sections(kind, gain, q, order, &mut s);
        // A sixth-octave sweep: a sparse grid once hid a 6.6 dB error between
        // its points.
        let mut f = 20.0;
        while f <= 20000.0 {
            let (mut digital, mut analogue) = (0.0, 0.0);
            for x in &s[..n] {
                digital += 20.0 * x.digital(RATE, hz).magnitude(RATE, f).max(1.0e-9).log10();
                analogue += 10.0 * x.power(f / hz).max(1.0e-18).log10();
            }
            if analogue > -50.0 {
                assert!((digital - analogue).abs() < tolerance - per_db * analogue.min(0.0), "{kind:?} {hz} Hz {gain} dB q{q} o{order} at {f}: {digital} for {analogue}");
            }
            f *= 1.122_462;
        }
    }

    #[test]
    fn responses_follow_the_analogue_ones_to_20_khz() {
        for hz in [30.0, 300.0, 3000.0, 10000.0] {
            for gain in [-18.0, -3.0, 6.0, 18.0] {
                // Matching at three frequencies leaves up to 0.9 dB near
                // Nyquist for a wide 18 dB band at 10 kHz.
                for q in [0.5, 1.0, 6.0] {
                    compare(Kind::Bell, hz, gain, q, 2, 1.0, 0.0);
                }
                compare(Kind::LowShelf, hz, gain, 0.707, 2, 1.0, 0.0);
                compare(Kind::HighShelf, hz, gain, 0.707, 2, 1.0, 0.0);
            }
            for order in 1..=8 {
                compare(Kind::LowCut, hz, 0.0, 0.707, order, 0.5, 0.0);
                // Each section near Nyquist reads a little deeper than its
                // analogue, and a steep cut stacks four of them.
                compare(Kind::HighCut, hz, 0.0, 0.707, order, 1.0, 0.08);
            }
            // Its skirts, 35 dB down near Nyquist, are within 1.5 dB.
            compare(Kind::BandPass, hz, 0.0, 1.0, 2, 1.5, 0.0);
        }
    }

    #[test]
    fn flat_bands_are_flat_and_everything_is_stable() {
        let mut s = [Analogue::UNITY; MAX_SECTIONS];
        sections(Kind::Bell, 0.0, 1.0, 2, &mut s);
        let b = s[0].digital(RATE, 1000.0);
        for f in [20.0, 1000.0, 20000.0] {
            assert!((b.magnitude(RATE, f) - 1.0).abs() < 1.0e-9);
        }
        for i in 0..7 {
            for hz in [10.0, 500.0, 20000.0, 23000.0] {
                for q in [0.1, 1.0, 30.0] {
                    let n = sections(Kind::from_index(i), 24.0, q, 8, &mut s);
                    for x in &s[..n] {
                        let b = x.digital(RATE, hz);
                        assert!(b.a2.abs() < 1.0 && b.a1.abs() < 1.0 + b.a2 && b.b0.is_finite(), "{i} {hz} {q}");
                    }
                }
            }
        }
    }
}


