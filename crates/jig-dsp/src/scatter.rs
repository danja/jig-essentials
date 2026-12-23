// crates/jig-dsp/src/scatter.rs

//! Sample pairs for a goniometer. An editor has readings ten times a second,
//! not audio, so this keeps the last `SCATTER` left and right pairs taken over
//! about that long. The gaps between them are uneven, from a fixed seed: even
//! ones would fall into step with a tone and draw it as a few dots. Valid as
//! zeros once `init` has run.

/// Pairs in a snapshot. bin/stages.js names this many (`dots`).
pub const SCATTER: usize = 64;
/// Seconds the pairs are spread over: the interval between readings.
const SECONDS: f32 = 0.1;

pub struct Scatter {
    pairs: [[f32; 2]; SCATTER],
    at: usize,
    wait: u32,
    /// The gaps are 1 to this many samples.
    longest: u32,
    state: u32,
}

impl Scatter {
    pub fn init(&mut self, rate: f32) {
        self.longest = ((2.0 * SECONDS * rate) as u32 / SCATTER as u32).max(1);
        self.state = 0x9e37_79b9;
        self.wait = 0;
        self.at = 0;
        self.pairs = [[0.0; 2]; SCATTER];
    }

    #[inline]
    pub fn track(&mut self, left: f32, right: f32) {
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        self.wait = self.state % self.longest;
        let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
        self.pairs[self.at] = [clean(left), clean(right)];
        self.at = (self.at + 1) % SCATTER;
    }

    /// Write the pairs as left, right, left, right, in no order that matters.
    pub fn write(&self, out: &mut [f32]) {
        for (slot, pair) in out.chunks_exact_mut(2).zip(&self.pairs) {
            slot.copy_from_slice(pair);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(rate: f32, frames: usize, f: impl Fn(usize) -> (f32, f32)) -> Vec<f32> {
        let mut s: Scatter = unsafe { core::mem::zeroed() };
        s.init(rate);
        for n in 0..frames {
            let (l, r) = f(n);
            s.track(l, r);
        }
        let mut out = vec![9.0; 2 * SCATTER];
        s.write(&mut out);
        out
    }

    #[test]
    fn a_snapshot_is_the_last_tenth_of_a_second_or_so() {
        for rate in [44100.0f32, 48000.0, 96000.0] {
            let frames = rate as usize;
            // Each sample says when it was.
            let out = run(rate, frames, |n| (n as f32, -(n as f32)));
            assert!(out.chunks(2).all(|p| p[0] == -p[1]), "pairs stay together");
            let oldest = out.chunks(2).map(|p| p[0]).fold(f32::MAX, f32::min);
            let span = (frames as f32 - oldest) / rate;
            assert!((0.06..0.15).contains(&span), "{rate}: {span}");
        }
    }

    #[test]
    fn a_tone_in_step_with_the_mean_gap_still_fills_its_shape() {
        // A period of 75 samples, the mean gap at 48 kHz.
        let out = run(48000.0, 48000, |n| ((n as f32 * core::f32::consts::TAU / 75.0).sin(), 0.0));
        let mut values: Vec<i32> = out.chunks(2).map(|p| (p[0] * 10.0).round() as i32).collect();
        values.sort();
        values.dedup();
        assert!(values.len() > 12, "{values:?}");
    }

    #[test]
    fn what_is_not_a_number_is_silence() {
        let out = run(48000.0, 9600, |_| (f32::NAN, f32::INFINITY));
        assert!(out.iter().all(|v| *v == 0.0));
    }
}
