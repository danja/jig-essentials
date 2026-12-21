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

    /// Delay in use, updated once the new tap has finished fading in.
    pub fn current_delay(&self) -> usize {
        self.current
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

/// A delay line read at a fractional time by cubic Hermite interpolation, for
/// anything whose delay moves: a tape-style echo, a chorus, a pitch shift.
/// `push` writes a sample; `read(d)` gives the sample pushed `d` samples ago,
/// where 0 is the one just pushed, and `d` is at least 1. Zeros at rest, so a static of it is in .bss.
pub struct FractionalDelay<const N: usize> {
    buffer: [f32; N],
    write: usize,
}

impl<const N: usize> FractionalDelay<N> {
    const MASK: usize = N - 1;

    pub const fn new() -> Self {
        assert!(N.is_power_of_two());
        Self { buffer: [0.0; N], write: 0 }
    }

    /// The longest delay `read` gives, in samples.
    pub const fn max_delay() -> f32 {
        (N - 4) as f32
    }

    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
    }

    #[inline]
    pub fn push(&mut self, x: f32) {
        self.write = (self.write + 1) & Self::MASK;
        self.buffer[self.write] = x;
    }

    #[inline]
    pub fn read(&self, delay: f32) -> f32 {
        let delay = delay.clamp(1.0, Self::max_delay());
        let whole = delay as usize;
        let frac = delay - whole as f32;
        // Four taps about the position: one nearer, two on it, one further.
        let at = |k: usize| self.buffer[self.write.wrapping_sub(k) & Self::MASK];
        let (y0, y1, y2, y3) = (at(whole - 1), at(whole), at(whole + 1), at(whole + 2));
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        // y1 is `whole` back and y2 one further, so frac runs the right way.
        ((c3 * frac + c2) * frac + c1) * frac + y1
    }
}

#[cfg(test)]
mod fractional_tests {
    use super::*;

    #[test]
    fn a_whole_delay_is_exact_and_a_half_is_between() {
        let mut d = FractionalDelay::<64>::new();
        for n in 0..40 {
            d.push(n as f32);
        }
        // Pushed 0..39, so the latest is 39.
        assert_eq!(d.read(1.0), 38.0);
        assert_eq!(d.read(5.0), 34.0);
        assert!((d.read(5.5) - 33.5).abs() < 1.0e-4, "{}", d.read(5.5));
    }

    #[test]
    fn a_slow_sine_is_interpolated_to_within_a_thousandth() {
        let mut d = FractionalDelay::<256>::new();
        let w = 2.0 * core::f32::consts::PI * 1000.0 / 48000.0;
        for n in 0..200 {
            d.push(libm::sinf(w * n as f32));
        }
        let want = libm::sinf(w * (199.0 - 20.3));
        assert!((d.read(20.3) - want).abs() < 1.0e-3, "{} {}", d.read(20.3), want);
    }
}
