// crates/jig-dsp/src/pitch.rs

//! A monophonic pitch detector: YIN (de Cheveigné and Kawahara, 2002) on a
//! signal reduced to about 12 kHz, with parabolic interpolation. It looks at
//! 64 ms in all, so it finds down to about 47 Hz, and it makes a new estimate
//! every 5 ms. Valid as zeros once `init` has run.

const WINDOW: usize = 512;
const MAX_TAU: usize = 256;
const RING: usize = 1024;
/// The decimated rate it works at, at most; the factor is a whole number.
const TARGET_RATE: f32 = 12000.0;
const HOP: usize = 64;
/// A dip in the normalised difference below this is a pitch.
const THRESHOLD: f32 = 0.15;

pub struct Yin {
    ring: [f32; RING],
    diff: [f32; MAX_TAU],
    pos: usize,
    accumulated: f32,
    taken: usize,
    factor: usize,
    since: usize,
    decimated_rate: f32,
    hz: f32,
    clarity: f32,
}

impl Yin {
    pub fn init(&mut self, rate: f32) {
        // Rounded up, so the decimated rate never exceeds the target and 256 lags always reach 47 Hz.
        self.factor = libm::ceilf(rate / TARGET_RATE).max(1.0) as usize;
        self.decimated_rate = rate / self.factor as f32;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.accumulated = 0.0;
        self.taken = 0;
        self.since = 0;
        self.hz = 0.0;
        self.clarity = 0.0;
    }

    /// Frequency of the latest estimate in Hz, or 0 if the sound has no clear pitch.
    pub fn hz(&self) -> f32 {
        self.hz
    }

    /// 0 to 1: how periodic the sound is. Over about 0.85 is a clear pitch.
    pub fn clarity(&self) -> f32 {
        self.clarity
    }

    /// Feed one sample at the full rate. Returns true when a new estimate was made.
    #[inline]
    pub fn push(&mut self, x: f32) -> bool {
        self.accumulated += x;
        self.taken += 1;
        if self.taken < self.factor {
            return false;
        }
        self.ring[self.pos] = self.accumulated / self.factor as f32;
        self.pos = (self.pos + 1) % RING;
        self.accumulated = 0.0;
        self.taken = 0;
        self.since += 1;
        if self.since < HOP {
            return false;
        }
        self.since = 0;
        self.estimate();
        true
    }

    fn at(&self, i: usize) -> f32 {
        // i counts from the oldest of the WINDOW + MAX_TAU samples in use.
        self.ring[(self.pos + RING - (WINDOW + MAX_TAU) + i) % RING]
    }

    fn estimate(&mut self) {
        let mut energy = 0.0;
        for j in 0..WINDOW {
            energy += self.at(MAX_TAU + j) * self.at(MAX_TAU + j);
        }
        if energy < 1.0e-9 {
            self.hz = 0.0;
            self.clarity = 0.0;
            return;
        }
        // The difference function, then its cumulative mean normalisation.
        let mut running = 0.0;
        self.diff[0] = 1.0;
        for tau in 1..MAX_TAU {
            let mut d = 0.0;
            for j in 0..WINDOW {
                let e = self.at(MAX_TAU + j) - self.at(MAX_TAU + j - tau);
                d += e * e;
            }
            running += d;
            self.diff[tau] = if running > 0.0 { d * tau as f32 / running } else { 1.0 };
        }
        // The first dip under the threshold, followed down to its bottom.
        let mut found = 0;
        let mut tau = 2;
        while tau < MAX_TAU - 1 {
            if self.diff[tau] < THRESHOLD {
                while tau + 1 < MAX_TAU - 1 && self.diff[tau + 1] < self.diff[tau] {
                    tau += 1;
                }
                found = tau;
                break;
            }
            tau += 1;
        }
        if found == 0 {
            self.hz = 0.0;
            self.clarity = 0.0;
            return;
        }
        let (a, b, c) = (self.diff[found - 1], self.diff[found], self.diff[found + 1]);
        let denominator = a - 2.0 * b + c;
        let shift = if denominator.abs() > 1.0e-12 { 0.5 * (a - c) / denominator } else { 0.0 };
        let period = found as f32 + shift.clamp(-1.0, 1.0);
        self.hz = self.decimated_rate / period;
        self.clarity = (1.0 - b).clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::testing::{noise, sine};

    fn make(rate: f32) -> Box<Yin> {
        // SAFETY: zeroed is valid (documented above).
        let mut y: Box<Yin> = unsafe { Box::new(core::mem::zeroed()) };
        y.init(rate);
        y
    }

    #[test]
    fn it_finds_pitches_across_the_range_to_a_few_cents() {
        for rate in [48000.0f32, 44100.0, 96000.0] {
            for hz in [55.0f32, 110.0, 196.0, 440.0, 880.0, 1500.0] {
                // A period is only 8 samples of the 12 kHz signal at 1.5 kHz: coarser there.
                let allowed = if hz > 1000.0 { 15.0 } else { 5.0 };
                let mut y = make(rate);
                let x = |n: usize| (0.5 * (2.0 * core::f64::consts::PI * hz as f64 * n as f64 / rate as f64).sin()) as f32;
                for n in 0..20000 {
                    y.push(x(n));
                }
                let cents = 1200.0 * (y.hz() / hz).log2();
                assert!(cents.abs() < allowed && y.clarity() > 0.9, "{rate} {hz}: {} Hz, {cents} cents, clarity {}", y.hz(), y.clarity());
            }
        }
    }

    #[test]
    fn a_harmonic_tone_reads_as_its_fundamental() {
        let mut y = make(48000.0);
        let x = |n: usize| (1..=6).map(|h| (1.0 / h as f64) * (2.0 * core::f64::consts::PI * 147.0 * h as f64 * n as f64 / 48000.0).sin()).sum::<f64>() as f32 * 0.3;
        for n in 0..20000 {
            y.push(x(n));
        }
        assert!((1200.0 * (y.hz() / 147.0).log2()).abs() < 5.0, "{}", y.hz());
    }

    #[test]
    fn noise_and_silence_have_no_pitch() {
        let mut y = make(48000.0);
        let x = noise(3);
        for n in 0..20000 {
            y.push(x(n));
        }
        assert!(y.hz() == 0.0 || y.clarity() < 0.85, "{} {}", y.hz(), y.clarity());
        let mut y = make(48000.0);
        for _ in 0..20000 {
            y.push(0.0);
        }
        assert_eq!(y.hz(), 0.0);
        let _ = sine(1.0, 1.0);
    }
}
