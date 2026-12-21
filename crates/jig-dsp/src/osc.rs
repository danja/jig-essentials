// crates/jig-dsp/src/osc.rs

//! Band-limited oscillators for the synthesisers (polyBLEP, after Välimäki and Huovilainen),
//! and a seeded noise source. Both are valid as zeros: an `Osc` starts at phase 0 and a
//! `Noise` seeds itself on first use.

pub const SAW: usize = 0;
pub const SQUARE: usize = 1;
pub const TRIANGLE: usize = 2;
pub const SINE: usize = 3;
pub const PULSE: usize = 4;

/// The correction that rounds the step at phase 0, `t` the phase and `dt` the increment.
#[inline]
fn blep(t: f64, dt: f64) -> f64 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy)]
pub struct Osc {
    phase: f64,
    /// The triangle is the integral of a band-limited square.
    tri: f64,
}

impl Osc {
    pub fn set_phase(&mut self, phase: f64) {
        self.phase = phase - libm::floor(phase);
        self.tri = 1.0 - 4.0 * libm::fabs(self.phase - 0.5);
    }

    pub fn phase(&self) -> f64 {
        self.phase
    }

    /// One sample, -1 to 1. `inc` is the frequency over the sample rate (under 0.5), `width` the
    /// pulse's high fraction (0.05 to 0.95; the square is always 0.5).
    #[inline]
    pub fn next(&mut self, wave: usize, inc: f64, width: f64) -> f64 {
        let inc = inc.clamp(0.0, 0.49);
        let t = self.phase;
        let y = match wave {
            SAW => 2.0 * t - 1.0 - blep(t, inc),
            SINE => libm::sin(2.0 * core::f64::consts::PI * t),
            SQUARE | PULSE | TRIANGLE => {
                let w = if wave == PULSE { width.clamp(0.05, 0.95) } else { 0.5 };
                let mut sq = if t < w { 1.0 } else { -1.0 };
                sq += blep(t, inc);
                let mut u = t - w;
                if u < 0.0 {
                    u += 1.0;
                }
                sq -= blep(u, inc);
                if wave == TRIANGLE {
                    // Leaky, so any drift in the integral drains away.
                    self.tri = self.tri * (1.0 - 0.0005 * inc.max(0.0001) * 20.0) + 4.0 * inc * sq;
                    self.tri
                } else {
                    sq
                }
            }
            _ => 0.0,
        };
        self.phase += inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        y
    }
}

/// White noise from xorshift32. Deterministic from its seed.
#[derive(Clone, Copy)]
pub struct Noise {
    state: u32,
}

impl Noise {
    pub fn seed(&mut self, seed: u32) {
        self.state = if seed == 0 { 0x9e3779b9 } else { seed };
    }

    /// -1 to 1.
    #[inline]
    pub fn next(&mut self) -> f64 {
        if self.state == 0 {
            self.state = 0x9e3779b9;
        }
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x as f64 / 2147483648.0 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(wave: usize, hz: f64, frames: usize) -> std::vec::Vec<f64> {
        let mut o = Osc { phase: 0.0, tri: 0.0 };
        o.set_phase(0.0);
        (0..frames).map(|_| o.next(wave, hz / 48000.0, 0.3)).collect()
    }

    /// The level of the strongest component that is not a multiple of `hz`, against the fundamental.
    fn alias_db(wave: usize, hz: f64) -> f64 {
        let n = 16384;
        let y = render(wave, hz, n + 4096);
        let y = &y[4096..];
        let bin = |k: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in y.iter().enumerate() {
                let w = 2.0 * core::f64::consts::PI * k * i as f64 / n as f64;
                let hann = 0.5 - 0.5 * libm::cos(2.0 * core::f64::consts::PI * i as f64 / n as f64);
                re += v * hann * libm::cos(w);
                im += v * hann * libm::sin(w);
            }
            (re * re + im * im).sqrt()
        };
        // hz is chosen so that it falls on bin k0 of the 16384-point window.
        let k0 = hz * n as f64 / 48000.0;
        let fundamental = bin(k0);
        let mut worst: f64 = 0.0;
        let mut k = 40.0;
        while k < n as f64 / 2.0 {
            let ratio = k / k0;
            if libm::fabs(ratio - libm::round(ratio)) > 0.04 {
                worst = worst.max(bin(k));
            }
            k += 7.0;
        }
        20.0 * libm::log10(worst / fundamental)
    }

    #[test]
    fn every_wave_stays_in_range_and_has_the_right_pitch() {
        for wave in 0..5 {
            let y = render(wave, 440.0, 48000);
            let peak = y.iter().fold(0.0f64, |a, v| a.max(v.abs()));
            assert!(peak > 0.7 && peak < 1.3, "wave {wave}: {peak}");
            let crossings = y.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((crossings as i32 - 440).abs() <= 1, "wave {wave}: {crossings} cycles");
            let mean = y.iter().sum::<f64>() / y.len() as f64;
            if wave != PULSE {
                assert!(mean.abs() < 0.02, "wave {wave}: mean {mean}");
            }
        }
    }

    /// As `alias_db`, for any signal.
    fn alias_of(y: &[f64], k0: f64) -> f64 {
        let n = 16384;
        let bin = |k: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, v) in y.iter().enumerate() {
                let w = 2.0 * core::f64::consts::PI * k * i as f64 / n as f64;
                let hann = 0.5 - 0.5 * libm::cos(2.0 * core::f64::consts::PI * i as f64 / n as f64);
                re += v * hann * libm::cos(w);
                im += v * hann * libm::sin(w);
            }
            (re * re + im * im).sqrt()
        };
        let mut worst: f64 = 0.0;
        let mut k = 40.0;
        while k < n as f64 / 2.0 {
            if libm::fabs(k / k0 - libm::round(k / k0)) > 0.04 {
                worst = worst.max(bin(k));
            }
            k += 7.0;
        }
        20.0 * libm::log10(worst / bin(k0))
    }

    #[test]
    fn the_band_limited_waves_alias_far_less_than_a_naive_one() {
        // Frequencies that fall on a bin of the 16384-point window, so aliases are not on harmonics.
        for (k0, saw_limit, square_limit, tri_limit) in [(341.0, -34.0, -34.0, -58.0), (1365.0, -43.0, -100.0, -100.0)] {
            let hz = 48000.0 * k0 / 16384.0;
            let naive: std::vec::Vec<f64> = (0..16384).map(|i| 2.0 * (((i + 4096) as f64 * hz / 48000.0) % 1.0) - 1.0).collect();
            let naive_db = alias_of(&naive, k0);
            let saw = alias_db(SAW, hz);
            assert!(saw < saw_limit && saw < naive_db - 8.0, "saw {saw} dB against a naive {naive_db}");
            assert!(alias_db(SQUARE, hz) < square_limit, "square {}", alias_db(SQUARE, hz));
            assert!(alias_db(TRIANGLE, hz) < tri_limit, "triangle {}", alias_db(TRIANGLE, hz));
        }
    }

    #[test]
    fn noise_is_repeatable_and_flat() {
        let mut a = Noise { state: 0 };
        let mut b = Noise { state: 0 };
        a.seed(7);
        b.seed(7);
        let x: std::vec::Vec<f64> = (0..20000).map(|_| a.next()).collect();
        assert!(x.iter().zip((0..20000).map(|_| b.next())).all(|(p, q)| *p == q));
        let mean = x.iter().sum::<f64>() / 20000.0;
        let power = x.iter().map(|v| v * v).sum::<f64>() / 20000.0;
        assert!(mean.abs() < 0.02 && (power - 1.0 / 3.0).abs() < 0.02, "{mean} {power}");
    }
}
