// crates/jig-dsp/src/shaper.rs

/// A clipper with first-order antiderivative antialiasing (ADAA).
///
/// Instead of f(x[n]), ADAA outputs the mean of f over the straight line from
/// x[n-1] to x[n], (F(x[n]) - F(x[n-1])) / (x[n] - x[n-1]) with F the
/// antiderivative of f. That is f smoothed by a one-sample box, which lowers
/// the aliases of a sharp corner considerably at the cost of half a sample of
/// delay and a gentle high-frequency roll-off. It combines with oversampling:
/// the corner aliases less at any rate.
#[derive(Clone, Copy)]
pub struct Clipper {
    shape: Shape,
    threshold: f64,
    previous: f64,
    previous_f: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    /// Linear up to half the threshold, then a tanh curve that approaches the
    /// threshold, with no step in slope at the join.
    Soft,
    /// Linear up to the threshold, flat beyond.
    Hard,
}

/// Below this step, the difference quotient loses its precision, and the
/// function at the midpoint is the same value to first order.
const EPSILON: f64 = 1.0e-9;

impl Clipper {
    pub const fn new() -> Self {
        Self { shape: Shape::Hard, threshold: 1.0, previous: 0.0, previous_f: 0.0 }
    }

    pub fn set(&mut self, shape: Shape, threshold: f64) {
        self.shape = shape;
        self.threshold = threshold.max(1.0e-6);
        // Keep F consistent with the new curve, so a change does not click.
        self.previous_f = self.antiderivative(self.previous);
    }

    pub fn reset(&mut self) {
        self.previous = 0.0;
        self.previous_f = 0.0;
    }

    /// The curve itself, without antialiasing.
    pub fn curve(&self, x: f64) -> f64 {
        let t = self.threshold;
        let a = libm::fabs(x);
        let y = match self.shape {
            Shape::Hard => a.min(t),
            Shape::Soft => {
                let w = t / 2.0;
                if a <= w { a } else { w + w * libm::tanh((a - w) / w) }
            }
        };
        libm::copysign(y, x)
    }

    fn antiderivative(&self, x: f64) -> f64 {
        let t = self.threshold;
        let a = libm::fabs(x);
        match self.shape {
            Shape::Hard => {
                if a <= t { a * a / 2.0 } else { t * a - t * t / 2.0 }
            }
            Shape::Soft => {
                let w = t / 2.0;
                if a <= w {
                    a * a / 2.0
                } else {
                    w * w / 2.0 + w * (a - w) + w * w * log_cosh((a - w) / w)
                }
            }
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let fx = self.antiderivative(x);
        let dx = x - self.previous;
        let y = if libm::fabs(dx) < EPSILON {
            self.curve(0.5 * (x + self.previous))
        } else {
            (fx - self.previous_f) / dx
        };
        self.previous = x;
        self.previous_f = fx;
        y
    }
}

impl Default for Clipper {
    fn default() -> Self {
        Self::new()
    }
}

/// tanh with first-order ADAA, for a drive that never quite clips: unity slope at zero, approaching 1.
/// Half a sample of delay, as `Clipper`. Valid as zeros.
#[derive(Clone, Copy, Default)]
pub struct Tanh {
    previous: f64,
    previous_f: f64,
}

/// Wider than `EPSILON`: ln(cosh) is a difference of near equals close to zero, and loses digits sooner.
const TANH_EPSILON: f64 = 1.0e-5;

impl Tanh {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let f = log_cosh(libm::fabs(x));
        let dx = x - self.previous;
        let y = if libm::fabs(dx) < TANH_EPSILON { libm::tanh(0.5 * (x + self.previous)) } else { (f - self.previous_f) / dx };
        self.previous = x;
        self.previous_f = f;
        y
    }
}

/// ln(cosh(z)) for z >= 0 without overflow at large z.
fn log_cosh(z: f64) -> f64 {
    z + libm::log1p(libm::exp(-2.0 * z)) - core::f64::consts::LN_2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn antiderivative_matches_the_curve() {
        for shape in [Shape::Soft, Shape::Hard] {
            let mut c = Clipper::new();
            c.set(shape, 0.5);
            for i in -300..300 {
                let x = i as f64 / 100.0;
                let h = 1.0e-5;
                let numeric = (c.antiderivative(x + h) - c.antiderivative(x - h)) / (2.0 * h);
                // A central difference across the hard corner is out by O(h) there.
                assert!((numeric - c.curve(x)).abs() < 1.0e-5, "{shape:?} at {x}");
            }
        }
    }

    #[test]
    fn never_exceeds_the_threshold() {
        for shape in [Shape::Soft, Shape::Hard] {
            let mut c = Clipper::new();
            c.set(shape, 0.5);
            for n in 0..10000 {
                let x = 4.0 * (n as f64 * 0.37).sin();
                assert!(c.process(x).abs() <= 0.5 + 1.0e-12);
            }
        }
    }

    #[test]
    fn below_the_knee_is_a_half_sample_delay() {
        // ADAA of a linear segment is the mean of two samples.
        let mut c = Clipper::new();
        c.set(Shape::Soft, 1.0);
        let xs = [0.1, 0.2, -0.3, 0.4, 0.0];
        let mut previous = 0.0;
        for x in xs {
            let y = c.process(x);
            assert!((y - 0.5 * (x + previous)).abs() < 1.0e-12, "{x}");
            previous = x;
        }
    }

    #[test]
    fn tanh_is_the_mean_of_the_curve_between_two_samples() {
        let mut t = Tanh::default();
        let mut previous = 0.0;
        for n in 1..4000 {
            let x = 12.0 * (n as f64 * 0.017).sin() * (n as f64 * 0.31).sin();
            let y = t.process(x);
            // Simpson's rule over the line between them, finely.
            let steps = 200;
            let mean = (0..=steps).map(|i| {
                let w = if i == 0 || i == steps { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
                w * (previous + (x - previous) * i as f64 / steps as f64).tanh()
            }).sum::<f64>() / (3.0 * steps as f64);
            assert!((y - mean).abs() < 1.0e-6, "{n}: {y} {mean}");
            previous = x;
        }
        for x in [0.0, 1.0e-9, -1.0e-7, 1.0e6, -1.0e6] {
            assert!(t.process(x).abs() <= 1.0 + 1.0e-9);
        }
        t.process(0.7);
        assert!((t.process(0.7) - 0.7f64.tanh()).abs() < 1.0e-12);
    }

    #[test]
    fn constant_input_reads_the_curve() {
        let mut c = Clipper::new();
        c.set(Shape::Soft, 0.5);
        let mut y = 0.0;
        for _ in 0..4 {
            y = c.process(2.0);
        }
        assert!((y - c.curve(2.0)).abs() < 1.0e-9);
        assert!(y > 0.49 && y < 0.5);
    }
}
