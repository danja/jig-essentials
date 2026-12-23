// crates/jig-dsp/src/smooth.rs
use core::sync::atomic::{AtomicBool, Ordering};

/// The one smoothing time for gain-like ports across the collection, in ms:
/// output, mix, drive, makeup, width, and the crossfade of a discrete change.
pub const SMOOTH_MS: f32 = 20.0;

/// Samples between coefficient redesigns while a filter setting glides.
pub const CHUNK: usize = 32;

/// Whether the module has been made and has not yet processed anything. Settings that arrive then are where it starts, and there is no sound for
/// a jump to click in, so a smoother takes them at once. Without this a rendered session glides from the defaults through its first note.
/// Only the module's exports set it (`export_plugin!`): a plugin driven directly, as the Rust tests do, always glides.
static STARTING: AtomicBool = AtomicBool::new(false);

pub fn set_starting(starting: bool) {
    STARTING.store(starting, Ordering::Relaxed);
}

/// One-pole parameter smoother.
///
/// Snaps to the target once within `EPSILON`, so a settled smoother holds the
/// target exactly. That is what lets a plugin be bit-transparent at rest and
/// lets callers skip work with `is_settled`.
#[derive(Clone, Copy)]
pub struct Smoother {
    current: f32,
    target: f32,
    coeff: f32,
}

const EPSILON: f32 = 1.0e-6;

impl Smoother {
    pub const fn new(value: f32) -> Self {
        Self { current: value, target: value, coeff: 0.0 }
    }

    /// Time to cover about 63% of a step, in milliseconds.
    pub fn set_time(&mut self, sample_rate: f32, ms: f32) {
        let samples = (ms * 0.001 * sample_rate).max(1.0);
        self.coeff = libm::expf(-1.0 / samples);
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
        if STARTING.load(Ordering::Relaxed) {
            self.current = target;
        }
    }

    /// Jump straight to a value, with no ramp.
    pub fn reset(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        self.current == self.target
    }

    #[inline]
    pub fn value(&self) -> f32 {
        self.current
    }

    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.current != self.target {
            let next = self.current + (self.target - self.current) * (1.0 - self.coeff);
            // In f32 a slow ramp stalls short of its target once each step
            // rounds to nothing (about 1e-5 away for a 10 ms ramp near 1.0), so
            // a step that makes no progress also snaps.
            self.current = if next == self.current || libm::fabsf(self.target - next) < EPSILON {
                self.target
            } else {
                next
            };
        }
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settles_exactly() {
        let mut s = Smoother::new(0.0);
        s.set_time(48000.0, 10.0);
        s.set_target(1.0);
        let first = s.next();
        assert!(first > 0.0 && first < 0.01, "ramps rather than jumps");
        for _ in 0..48000 {
            s.next();
        }
        assert!(s.is_settled());
        assert_eq!(s.value(), 1.0);
    }

    #[test]
    fn monotonic_toward_target() {
        let mut s = Smoother::new(1.0);
        s.set_time(44100.0, 5.0);
        s.set_target(-1.0);
        let mut last = 1.0;
        for _ in 0..4410 {
            let v = s.next();
            assert!(v <= last);
            last = v;
        }
    }
}
