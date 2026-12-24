// crates/jig-dsp/src/slice.rs

//! Where a recording is cut into at most `N` slices: at its transients, found from the loudness of
//! 2.7 ms hops, on an even grid, or by hand. JigSampler's Chop mode and JigChop cut with it.

/// The hop for the loudness picture, 2.7 ms: a time and not a number of frames, so that a recording
/// is cut in the same places whatever the host's rate.
pub fn hop(rate: f64) -> usize {
    (libm::round(rate * 128.0 / 48000.0) as usize).max(LEAST_HOP)
}
pub const LEAST_HOP: usize = 32;
/// Not at fewer than this many hops from the last cut (about 43 ms at 48 kHz).
const SPACING: usize = 16;
/// Quieter than this (dBFS, over a hop) is not an attack.
const FLOOR_DB: f64 = -55.0;
/// A little before the attack, so its first sample is kept, in frames.
/// What a second attack close behind the first must exceed it by to replace it, and what the first
/// must not itself have risen by, in dB.
const LOUDER_DB: f64 = 10.0;
const STEADY_DB: f64 = 3.0;
const PRE_ROLL: usize = 8;

/// The loudness of a hop, in dB, from the mean of its squares.
pub fn hop_db(mean_square: f64) -> f64 {
    10.0 * libm::log10(mean_square + 1.0e-12)
}

/// Valid as zeros: no slices.
#[derive(Clone, Copy)]
pub struct Cut<const N: usize> {
    at: [usize; N],
    count: usize,
}

impl<const N: usize> Cut<N> {
    pub fn clear(&mut self) {
        self.count = 0;
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn start(&self, k: usize) -> usize {
        self.at[k.min(N - 1)]
    }

    /// Where slice `k` ends: the start of the next, or `limit`.
    pub fn end(&self, k: usize, limit: usize) -> usize {
        if k + 1 < self.count { self.at[k + 1] } else { limit }
    }

    /// Take slice `k` out, so the one before it runs on over its place.
    pub fn remove(&mut self, k: usize) {
        if k < self.count {
            self.at.copy_within(k + 1..self.count, k);
            self.count -= 1;
        }
    }

    /// Cut at `at` as well, and say which slice begins there. None where there is a cut or no room.
    pub fn insert(&mut self, at: usize) -> Option<usize> {
        let k = self.at[..self.count].iter().position(|&a| a >= at).unwrap_or(self.count);
        if self.count == N || (k < self.count && self.at[k] == at) {
            return None;
        }
        self.at.copy_within(k..self.count, k + 1);
        self.at[k] = at;
        self.count += 1;
        Some(k)
    }

    /// Move where slice `k` begins, staying `apart` or more frames from its neighbours and `limit`.
    pub fn move_start(&mut self, k: usize, to: usize, apart: usize, limit: usize) {
        if k < self.count {
            let low = if k > 0 { self.at[k - 1] + apart } else { 0 };
            let high = self.end(k, limit).saturating_sub(apart);
            if low <= high {
                self.at[k] = to.clamp(low, high);
            }
        }
    }

    pub fn grid(&mut self, start: usize, end: usize, n: usize) {
        self.count = n.min(N);
        for k in 0..self.count {
            self.at[k] = start + (end - start) * k / n;
        }
    }

    /// Cut at the attacks between `start` and `end`. `sample(i)` is the (mono) sample at frame i;
    /// `sensitivity` is 0 to 1.
    pub fn transients(&mut self, start: usize, end: usize, sensitivity: f64, hop: usize, sample: impl Fn(usize) -> f32) {
        let level = |h: usize| -> f64 {
            let (a, b) = (h * hop, ((h + 1) * hop).min(end));
            if b <= a || a < start {
                return -120.0;
            }
            let mut sum = 0.0f64;
            for i in a..b {
                let s = sample(i) as f64;
                sum += s * s;
            }
            hop_db(sum / (b - a) as f64)
        };
        self.transients_from(start, end, sensitivity, hop, level, &sample);
    }

    /// As `transients`, with the loudness of each hop (`hop_db`) from the caller, which can keep
    /// it: a long recording is then not read through again for each change of `sensitivity`.
    pub fn transients_from(&mut self, start: usize, end: usize, sensitivity: f64, hop: usize, level: impl Fn(usize) -> f64, sample: impl Fn(usize) -> f32) {
        self.count = 0;
        if end <= start + hop {
            return;
        }
        // An attack is a hop that is this many dB louder than the louder of the two before it.
        let threshold = 18.0 - 14.0 * sensitivity;
        let first = start / hop;
        let last = end / hop;
        let mut previous = [-120.0f64; 2];
        let mut since = SPACING;
        // How loud the last cut's own attack was.
        let mut strength = 0.0f64;
        for h in first..last {
            let here = level(h);
            let before = previous[0].max(previous[1]);
            let attack = here > FLOOR_DB && here - before > threshold;
            since += 1;
            // A rustle just before a hit must not stand in for it: a far louder attack too soon after
            // the last takes its place, unless that one is still rising into it.
            if attack && since < SPACING && self.count > 0 && here > strength + LOUDER_DB && before < strength + STEADY_DB {
                self.count -= 1;
                since = SPACING;
            }
            if attack && since >= SPACING && self.count < N {
                // The attack's first sample: the first in this hop or the one before it that is a fifth as loud as its peak.
                let (a, b) = (h.saturating_sub(1).max(first) * hop, ((h + 1) * hop).min(end));
                let peak = (a..b).map(|i| libm::fabsf(sample(i))).fold(0.0f32, f32::max);
                let at = (a..b).find(|&i| libm::fabsf(sample(i)) > 0.2 * peak).unwrap_or(h * hop);
                self.at[self.count] = at.saturating_sub(PRE_ROLL).max(start);
                self.count += 1;
                since = 0;
                strength = here;
            }
            previous = [previous[1], here];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(at: &[usize]) -> Cut<4> {
        let mut c = Cut { at: [0; 4], count: 0 };
        for &a in at {
            c.insert(a);
        }
        c
    }

    fn starts(c: &Cut<4>) -> std::vec::Vec<usize> {
        (0..c.count()).map(|k| c.start(k)).collect()
    }

    #[test]
    fn slices_are_added_removed_and_moved_in_order() {
        let mut c = cut(&[500, 100, 300]);
        assert_eq!(starts(&c), [100, 300, 500]);
        assert_eq!(c.insert(300), None, "there is a cut already");
        assert_eq!(c.insert(200), Some(1));
        assert_eq!(c.insert(250), None, "it is full");
        c.remove(0);
        assert_eq!(starts(&c), [200, 300, 500]);
        c.move_start(1, 0, 10, 1000);
        assert_eq!(c.start(1), 210);
        c.move_start(2, 5000, 10, 1000);
        assert_eq!(c.start(2), 990);
        c.move_start(1, 400, 10, 1000);
        assert_eq!((c.start(1), c.end(1, 1000), c.end(2, 1000)), (400, 990, 1000));
        c.remove(9);
        assert_eq!(c.count(), 3);
    }

    #[test]
    fn a_rustle_does_not_stand_in_for_the_hit_after_it() {
        // Quiet for 40 ms, a faint click, and the hit 27 ms after that; then a hit that swells in over 13 ms.
        let level = |i: usize| match i {
            0..=1919 => 0.001,
            1920..=3199 => 0.012,
            3200..=9599 => 0.5,
            9600..=19199 => 0.001,
            19200..=19839 => 0.02 * libm::powf(25.0, (i - 19200) as f32 / 640.0),
            _ => 0.5,
        };
        let mut c = cut(&[]);
        c.transients(0, 30000, 0.65, 128, |i| if i % 2 == 0 { level(i) } else { -level(i) });
        let s = starts(&c);
        assert_eq!(s.len(), 2, "{s:?}");
        assert!(s[0].abs_diff(3200) <= 16 && s[1].abs_diff(19200) <= 128, "{s:?}");
    }

    #[test]
    fn attacks_are_found_the_same_from_kept_loudness() {
        let sample = |i: usize| if i % 9000 < 3000 { (1.0 - (i % 9000) as f32 / 3000.0) * if i % 2 == 0 { 0.5 } else { -0.5 } } else { 0.0 };
        let mut a = cut(&[]);
        a.transients(0, 30000, 0.5, 128, sample);
        assert_eq!(starts(&a), [0, 8992, 17992, 26992]);
        let level = |h: usize| hop_db((h * 128..(h + 1) * 128).map(|i| (sample(i) as f64).powi(2)).sum::<f64>() / 128.0);
        let mut b = cut(&[]);
        b.transients_from(0, 30000, 0.5, 128, level, sample);
        assert_eq!(starts(&a), starts(&b));
    }
}
