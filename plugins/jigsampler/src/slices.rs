// plugins/jigsampler/src/slices.rs
//
// Where a sample is cut for Chop mode: at its transients, found from the loudness of 128-frame
// hops, or on an even grid.

pub const MAX_SLICES: usize = 64;
/// The hop for the loudness picture.
const HOP: usize = 128;
/// Not at fewer than this many hops from the last cut (about 43 ms at 48 kHz).
const SPACING: usize = 16;
/// Quieter than this (dBFS, over a hop) is not an attack.
const FLOOR_DB: f64 = -55.0;
/// A little before the attack, so its first sample is kept, in frames.
const PRE_ROLL: usize = 8;

#[derive(Clone, Copy)]
pub struct Cut {
    at: [usize; MAX_SLICES],
    count: usize,
}

impl Cut {
    pub fn clear(&mut self) {
        self.count = 0;
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn start(&self, k: usize) -> usize {
        self.at[k.min(MAX_SLICES - 1)]
    }

    /// Where slice `k` ends: the start of the next, or `limit`.
    pub fn end(&self, k: usize, limit: usize) -> usize {
        if k + 1 < self.count { self.at[k + 1] } else { limit }
    }

    pub fn grid(&mut self, start: usize, end: usize, n: usize) {
        self.count = n.min(MAX_SLICES);
        for k in 0..self.count {
            self.at[k] = start + (end - start) * k / n;
        }
    }

    /// Cut at the attacks between `start` and `end`. `sample(i)` is the (mono) sample at frame i;
    /// `sensitivity` is 0 to 1.
    pub fn transients(&mut self, start: usize, end: usize, sensitivity: f64, sample: impl Fn(usize) -> f32) {
        self.count = 0;
        if end <= start + HOP {
            return;
        }
        // An attack is a hop that is this many dB louder than the louder of the two before it.
        let threshold = 18.0 - 14.0 * sensitivity;
        let first = start / HOP;
        let last = end / HOP;
        let level = |h: usize| -> f64 {
            let (a, b) = (h * HOP, ((h + 1) * HOP).min(end));
            if b <= a || a < start {
                return -120.0;
            }
            let mut sum = 0.0f64;
            for i in a..b {
                let s = sample(i) as f64;
                sum += s * s;
            }
            10.0 * libm::log10(sum / (b - a) as f64 + 1.0e-12)
        };
        let mut previous = [-120.0f64; 2];
        let mut since = SPACING;
        for h in first..last {
            let here = level(h);
            let before = previous[0].max(previous[1]);
            let attack = here > FLOOR_DB && here - before > threshold;
            since += 1;
            if attack && since >= SPACING && self.count < MAX_SLICES {
                // The attack's first sample: the first in this hop or the one before it that is a fifth as loud as its peak.
                let (a, b) = (h.saturating_sub(1).max(first) * HOP, ((h + 1) * HOP).min(end));
                let peak = (a..b).map(|i| libm::fabsf(sample(i))).fold(0.0f32, f32::max);
                let at = (a..b).find(|&i| libm::fabsf(sample(i)) > 0.2 * peak).unwrap_or(h * HOP);
                self.at[self.count] = at.saturating_sub(PRE_ROLL).max(start);
                self.count += 1;
                since = 0;
            }
            previous = [previous[1], here];
        }
    }
}
