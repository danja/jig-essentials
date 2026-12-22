// crates/jig-dsp/src/lookahead.rs

/// The gain path of a lookahead limiter: from the gain each sample needs to
/// the gain to apply, `len - 1` samples later, so that every sample gets at
/// most the gain it needs and the gain moves smoothly.
///
/// Two stages, both of length `len`: the minimum of the needed gain over the
/// last `len` samples, then the mean of those minima over the last `len`.
/// Every minimum in that mean covers the sample `len - 1` ago, so the mean
/// is never above what that sample needs, and the gain arrives as a smooth
/// ramp one lookahead long. Recovery is then slowed by a one-pole release.
/// The result is clamped to the exact need of its sample, which costs nothing
/// and keeps rounding in the running sum from ever letting a peak past.
///
/// The minimum is a monotonic deque: amortised constant time per sample.
/// Capacity is fixed at `CAP` samples, the longest lookahead allowed.
pub struct LookaheadGain<const CAP: usize> {
    len: usize,
    clock: usize,
    deque_at: [usize; CAP],
    deque_gain: [f32; CAP],
    deque_head: usize,
    deque_count: usize,
    means: [f64; CAP],
    needs: [f32; CAP],
    pos: usize,
    sum: f64,
    release: f32,
    envelope: f32,
    // Auto release slows the recovery while the signal keeps asking for
    // reduction, so a transient lets go quickly and a sustained peak does not pump.
    auto: bool,
    fast: f32,
    slow: f32,
    sustain: f32,
    rise: f32,
    fall: f32,
}

impl<const CAP: usize> LookaheadGain<CAP> {
    /// All zeros, so a plugin's state holding several of these is zero
    /// memory and not a constant image compiled into the module. Call
    /// `set_len` before use: it fills the history with unity gain.
    pub const fn new() -> Self {
        Self {
            len: 1,
            clock: 0,
            deque_at: [0; CAP],
            deque_gain: [0.0; CAP],
            deque_head: 0,
            deque_count: 0,
            means: [0.0; CAP],
            needs: [0.0; CAP],
            pos: 0,
            sum: 0.0,
            release: 0.0,
            envelope: 0.0,
            auto: false,
            fast: 0.0,
            slow: 0.0,
            sustain: 0.0,
            rise: 0.0,
            fall: 0.0,
        }
    }

    /// Lookahead in samples, 1 to CAP. Resets the gain to unity.
    pub fn set_len(&mut self, len: usize) {
        self.len = len.clamp(1, CAP);
        self.reset();
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// The delay to put on the audio so it meets its gain: `len - 1`.
    pub fn delay(&self) -> usize {
        self.len - 1
    }

    pub fn set_release(&mut self, sample_rate: f32, ms: f32) {
        let samples = (ms * 0.001 * sample_rate).max(1.0);
        self.release = libm::expf(-1.0 / samples);
    }

    /// Turn program-dependent release on or off. Fast is 40 ms, slow 800 ms,
    /// and how long a run of peaks lasts moves between them over 500 ms (held
    /// for 1.5 s after it stops), as on a bus compressor's Auto release.
    pub fn set_auto_release(&mut self, sample_rate: f32, on: bool) {
        self.auto = on;
        self.fast = libm::expf(-1.0 / (40.0 * 0.001 * sample_rate).max(1.0));
        self.slow = libm::expf(-1.0 / (800.0 * 0.001 * sample_rate).max(1.0));
        self.rise = 1.0 / (500.0 * 0.001 * sample_rate).max(1.0);
        self.fall = 1.0 / (1500.0 * 0.001 * sample_rate).max(1.0);
        self.sustain = 0.0;
    }

    pub fn reset(&mut self) {
        self.deque_head = 0;
        self.deque_count = 0;
        self.means = [1.0; CAP];
        self.needs = [1.0; CAP];
        self.pos = 0;
        self.sum = self.len as f64;
        self.envelope = 1.0;
        self.sustain = 0.0;
    }

    /// Feed the gain this sample needs (0 to 1); returns the gain for the
    /// sample fed `len - 1` calls ago.
    #[inline]
    pub fn process(&mut self, need: f32) -> f32 {
        let len = self.len;
        let now = self.clock;
        self.clock = self.clock.wrapping_add(1);

        // Sliding minimum: drop larger values from the back, then expired
        // ones from the front.
        while self.deque_count > 0 {
            let back = (self.deque_head + self.deque_count - 1) % CAP;
            if self.deque_gain[back] >= need {
                self.deque_count -= 1;
            } else {
                break;
            }
        }
        let tail = (self.deque_head + self.deque_count) % CAP;
        self.deque_at[tail] = now;
        self.deque_gain[tail] = need;
        self.deque_count += 1;
        while now.wrapping_sub(self.deque_at[self.deque_head]) >= len {
            self.deque_head = (self.deque_head + 1) % CAP;
            self.deque_count -= 1;
        }
        let minimum = self.deque_gain[self.deque_head] as f64;

        // Running mean of the minima over `len`, and the need `len - 1` ago.
        // The value leaving the window is the one `len` back; with len equal
        // to CAP that is this very slot, read before it is overwritten.
        let pos = self.pos;
        self.sum += minimum - self.means[(pos + CAP - len) % CAP];
        self.means[pos] = minimum;
        self.needs[pos] = need;
        let due = self.needs[(pos + CAP - (len - 1)) % CAP];
        self.pos = (pos + 1) % CAP;
        let mean = (self.sum / len as f64) as f32;

        let release = if self.auto {
            if need < 0.999 {
                self.sustain = (self.sustain + self.rise).min(1.0);
            } else {
                self.sustain = (self.sustain - self.fall).max(0.0);
            }
            self.fast + (self.slow - self.fast) * self.sustain
        } else {
            self.release
        };
        self.envelope = if mean < self.envelope {
            mean
        } else {
            mean + (self.envelope - mean) * release
        };
        self.envelope.min(due)
    }
}

impl<const CAP: usize> Default for LookaheadGain<CAP> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(len: usize, needs: &[f32]) -> Vec<f32> {
        let mut g = Box::new(LookaheadGain::<64>::new());
        g.set_len(len);
        g.set_release(48000.0, 1.0);
        needs.iter().map(|&n| g.process(n)).collect()
    }

    #[test]
    fn every_sample_gets_no_more_than_it_needs() {
        let mut x = 99u32;
        let needs: Vec<f32> = (0..5000)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                if x >> 28 == 0 { (x >> 8) as f32 / (1u32 << 24) as f32 } else { 1.0 }
            })
            .collect();
        for len in [1, 2, 7, 48, 64] {
            let out = run(len, &needs);
            for n in (len - 1)..needs.len() {
                assert!(out[n] <= needs[n - (len - 1)], "len {len} at {n}");
            }
        }
    }

    #[test]
    fn a_single_peak_gets_a_ramp_one_lookahead_long() {
        let len = 16;
        let mut needs = vec![1.0f32; 100];
        needs[50] = 0.5;
        let out = run(len, &needs);
        // The peak's own sample comes out at 50 + len - 1, at exactly its need.
        assert_eq!(out[50 + len - 1], 0.5);
        // Before it the gain falls in equal steps, starting len samples early.
        assert_eq!(out[50 - 1], 1.0);
        for n in 50..(50 + len - 1) {
            assert!(out[n] < out[n - 1] || n == 50, "monotone fall at {n}");
            assert!(out[n] > 0.5);
        }
        // After it, release: rising, never above one.
        assert!(out[50 + len] > 0.5 && out[60 + len] > out[50 + len]);
        assert!(out.iter().all(|&g| g <= 1.0));
    }

    #[test]
    fn the_smooth_path_alone_keeps_the_bound() {
        // The final clamp to the exact need must be a safety net, not the
        // mechanism: if it does the work, the gain jumps per sample and makes
        // peaks between samples. So the envelope before it must already hold.
        let mut x = 7u32;
        let needs: Vec<f32> = (0..20000)
            .map(|_| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                0.2 + 0.8 * ((x >> 8) as f32 / (1u32 << 24) as f32)
            })
            .collect();
        for len in [1, 2, 5, 48, 64] {
            let mut g = Box::new(LookaheadGain::<64>::new());
            g.set_len(len);
            g.set_release(48000.0, 1.0);
            for (n, &need) in needs.iter().enumerate() {
                g.process(need);
                if n >= len - 1 {
                    assert!(g.envelope <= needs[n + 1 - len] * (1.0 + 1.0e-6), "len {len} at {n}");
                }
            }
        }
    }

    #[test]
    fn the_mean_is_the_mean_of_the_window() {
        let len = 5;
        let mut g = Box::new(LookaheadGain::<8>::new());
        g.set_len(len);
        // A step down then up: after the minima settle, the mean of five
        // values of 0.5 is 0.5, and the sum returns to exactly len after.
        for _ in 0..20 {
            g.process(0.5);
        }
        assert!((g.sum / len as f64 - 0.5).abs() < 1.0e-12, "{}", g.sum);
        for _ in 0..40 {
            g.process(1.0);
        }
        assert!((g.sum - len as f64).abs() < 1.0e-12, "{}", g.sum);
    }

    #[test]
    fn unity_in_is_unity_out() {
        let out = run(32, &[1.0; 500]);
        assert!(out.iter().all(|&g| g == 1.0));
    }

    #[test]
    fn auto_release_lets_a_transient_go_faster_than_a_sustained_peak() {
        let len = 16;
        let recovery = |hold: usize| -> usize {
            let mut g = Box::new(LookaheadGain::<64>::new());
            g.set_len(len);
            g.set_auto_release(48000.0, true);
            for _ in 0..1000 {
                assert_eq!(g.process(1.0), 1.0);
            }
            for _ in 0..hold {
                assert!(g.process(0.5) <= 1.0);
            }
            // The first frame of release; count until the gain is back near unity.
            let mut at = 0;
            loop {
                let gain = g.process(1.0);
                assert!(gain <= 1.0);
                if gain > 0.95 {
                    return at;
                }
                at += 1;
                assert!(at < 200000, "did not recover");
            }
        };
        let fast = recovery(480);   // 10 ms burst
        let slow = recovery(48000); // 1 s sustained
        assert!(slow > fast * 2, "transient {fast}, sustained {slow}");
        assert!(fast < 8000, "a transient took {fast} samples");
    }
}
