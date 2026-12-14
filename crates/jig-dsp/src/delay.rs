// crates/jig-dsp/src/delay.rs

/// Integer delay line whose length changes without a click: a change starts a
/// linear crossfade from the old read position to the new one. A change that
/// arrives during a fade waits for it to finish, so at most two taps are ever
/// read.
///
/// `N` is the capacity in samples and must be a power of two. A delay of zero
/// returns the input sample itself, so the line is transparent at rest.
pub struct CrossfadeDelay<const N: usize> {
    buffer: [f32; N],
    write: usize,
    current: usize,
    next: usize,
    pending: usize,
    fade_pos: usize,
    fade_len: usize,
}

impl<const N: usize> CrossfadeDelay<N> {
    const MASK: usize = N - 1;

    /// All zeros, so a static of this type lives in .bss rather than being
    /// written out into the module.
    pub const fn new() -> Self {
        assert!(N.is_power_of_two());
        Self { buffer: [0.0; N], write: 0, current: 0, next: 0, pending: 0, fade_pos: 0, fade_len: 0 }
    }

    pub const fn capacity(&self) -> usize {
        N - 1
    }

    pub fn set_fade(&mut self, samples: usize) {
        self.fade_len = samples.max(1);
    }

    /// Request a delay in samples, clamped to capacity.
    pub fn set_delay(&mut self, samples: usize) {
        self.pending = samples.min(N - 1);
    }

    /// Jump to a delay with no fade, and clear the line.
    pub fn reset(&mut self, samples: usize) {
        self.buffer.fill(0.0);
        let d = samples.min(N - 1);
        self.current = d;
        self.next = d;
        self.pending = d;
        self.fade_pos = 0;
    }

    #[inline]
    pub fn is_idle(&self) -> bool {
        self.current == 0 && self.pending == 0 && self.next == 0
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        self.buffer[self.write] = x;
        if self.current == self.next && self.pending != self.current {
            self.next = self.pending;
            self.fade_pos = 0;
        }
        let a = self.buffer[(self.write.wrapping_sub(self.current)) & Self::MASK];
        let y = if self.current == self.next {
            a
        } else {
            let b = self.buffer[(self.write.wrapping_sub(self.next)) & Self::MASK];
            let t = self.fade_pos as f32 / self.fade_len as f32;
            self.fade_pos += 1;
            if self.fade_pos >= self.fade_len {
                self.current = self.next;
            }
            a + (b - a) * t
        };
        self.write = (self.write + 1) & Self::MASK;
        y
    }
}

impl<const N: usize> Default for CrossfadeDelay<N> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_delay_is_transparent() {
        let mut d = CrossfadeDelay::<64>::new();
        for n in 0..200 {
            let x = (n as f32 * 0.37).sin();
            assert_eq!(d.process(x), x);
        }
    }

    #[test]
    fn delays_an_impulse() {
        let mut d = CrossfadeDelay::<64>::new();
        d.reset(10);
        let out: Vec<f32> = (0..20).map(|n| d.process(if n == 0 { 1.0 } else { 0.0 })).collect();
        assert_eq!(out[10], 1.0);
        assert_eq!(out.iter().filter(|v| **v != 0.0).count(), 1);
    }

    #[test]
    fn change_is_continuous() {
        let mut d = CrossfadeDelay::<1024>::new();
        d.set_fade(256);
        let mut last = 0.0f32;
        for n in 0..4000 {
            if n == 1000 {
                d.set_delay(500);
            }
            // A slow ramp: an abrupt jump in read position would show as a
            // step far larger than the ramp's own slope.
            let y = d.process(n as f32 * 0.001);
            if n > 0 {
                assert!((y - last).abs() < 0.01, "step at {n}: {last} -> {y}");
            }
            last = y;
        }
    }
}
