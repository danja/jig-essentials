// crates/jig-dsp/src/modal.rs

//! A bank of N two-pole resonators driven by one input: modal synthesis, for struck bars, plates,
//! membranes, bells and the tines and bodies of other instruments. Each mode has a frequency, a
//! time to fall 60 dB and a gain; the gain is the mode's peak amplitude for a unit-area pulse.
//! Valid as zeros (every mode silent).

#[derive(Clone, Copy)]
struct Mode {
    a1: f64,
    a2: f64,
    g: f64,
    y1: f64,
    y2: f64,
    /// ln of the pole radius per sample, kept so damping can be changed cheaply.
    ln_r: f64,
    w: f64,
}

#[derive(Clone, Copy)]
pub struct Modal<const N: usize> {
    mode: [Mode; N],
    count: usize,
}

impl<const N: usize> Modal<N> {
    /// Forget everything and use `count` modes (not more than N), each silent until set.
    pub fn clear(&mut self, count: usize) {
        *self = Modal { mode: [Mode { a1: 0.0, a2: 0.0, g: 0.0, y1: 0.0, y2: 0.0, ln_r: 0.0, w: 0.0 }; N], count: count.min(N) };
    }

    /// Set mode `i`. A frequency at or above Nyquist makes it silent.
    pub fn set(&mut self, i: usize, rate: f64, hz: f64, t60: f64, gain: f64) {
        if i >= self.count {
            return;
        }
        let m = &mut self.mode[i];
        if hz <= 0.0 || hz >= rate * 0.49 || gain == 0.0 {
            m.g = 0.0;
            m.a1 = 0.0;
            m.a2 = 0.0;
            return;
        }
        let w = core::f64::consts::TAU * hz / rate;
        let ln_r = -6.907755 / (t60.max(0.001) * rate);
        m.w = w;
        m.ln_r = ln_r;
        m.g = gain * libm::sin(w);
        self.coefficients(i, 1.0);
    }

    /// Damp every mode more: `factor` 1 leaves them, 4 makes each fall four times as fast.
    pub fn damp(&mut self, factor: f64) {
        for i in 0..self.count {
            self.coefficients(i, factor);
        }
    }

    fn coefficients(&mut self, i: usize, factor: f64) {
        let m = &mut self.mode[i];
        let r = libm::exp(m.ln_r * factor);
        m.a1 = 2.0 * r * libm::cos(m.w);
        m.a2 = -r * r;
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let mut sum = 0.0;
        for m in &mut self.mode[..self.count] {
            let y = m.g * x + m.a1 * m.y1 + m.a2 * m.y2;
            m.y2 = m.y1;
            m.y1 = y;
            sum += y;
        }
        // Denormals: the state is f64 and decays to zero in the end, but a flush keeps it fast.
        if libm::fabs(sum) < 1.0e-30 {
            for m in &mut self.mode[..self.count] {
                if libm::fabs(m.y1) < 1.0e-30 {
                    m.y1 = 0.0;
                    m.y2 = 0.0;
                }
            }
        }
        sum
    }

    pub fn is_silent(&self) -> bool {
        self.mode[..self.count].iter().all(|m| libm::fabs(m.y1) + libm::fabs(m.y2) < 1.0e-9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank(modes: &[(f64, f64, f64)]) -> Modal<8> {
        let mut m = Modal::<8> { mode: [Mode { a1: 0.0, a2: 0.0, g: 0.0, y1: 0.0, y2: 0.0, ln_r: 0.0, w: 0.0 }; 8], count: 0 };
        m.clear(modes.len());
        for (i, (hz, t60, gain)) in modes.iter().enumerate() {
            m.set(i, 48000.0, *hz, *t60, *gain);
        }
        m
    }

    #[test]
    fn a_mode_rings_at_its_frequency_with_its_gain_and_decay() {
        let mut m = bank(&[(440.0, 1.0, 0.5)]);
        let y: std::vec::Vec<f64> = (0..48000).map(|n| m.process(if n == 0 { 1.0 } else { 0.0 })).collect();
        let peak = y[..2000].iter().fold(0.0f64, |a, v| a.max(v.abs()));
        assert!((peak - 0.5).abs() < 0.02, "{peak}");
        let ups = (1..y.len()).filter(|&n| y[n - 1] < 0.0 && y[n] >= 0.0).count();
        assert!((ups as i32 - 440).abs() <= 1, "{ups}");
        // 60 dB down in a second: the last 2000 samples are at about a thousandth.
        let late = y[46000..].iter().fold(0.0f64, |a, v| a.max(v.abs()));
        assert!((late / peak - 0.001 * libm::exp(6.907755 * 2000.0 / 48000.0)).abs() < 0.0005, "{late}");
    }

    #[test]
    fn damping_shortens_and_a_mode_above_nyquist_is_silent() {
        let ring = |factor: f64| {
            let mut m = bank(&[(300.0, 2.0, 1.0), (30000.0, 2.0, 1.0)]);
            m.damp(factor);
            (0..24000).map(|n| m.process(if n == 0 { 1.0 } else { 0.0 }).abs()).fold(0.0f64, f64::max);
            let tail: f64 = (0..4800).map(|_| m.process(0.0).abs()).sum();
            tail
        };
        assert!(ring(4.0) < 0.2 * ring(1.0));
        let mut m = bank(&[(30000.0, 2.0, 1.0)]);
        assert_eq!((0..100).map(|n| m.process(if n == 0 { 1.0 } else { 0.0 }).abs()).sum::<f64>(), 0.0);
    }

    #[test]
    fn it_goes_silent_without_a_stall() {
        let mut m = bank(&[(220.0, 0.2, 1.0), (1000.0, 0.1, 1.0)]);
        for n in 0..96000 {
            m.process(if n == 0 { 1.0 } else { 0.0 });
        }
        assert!(m.is_silent());
    }
}
