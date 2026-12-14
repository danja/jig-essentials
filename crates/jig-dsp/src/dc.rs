// crates/jig-dsp/src/dc.rs

/// First-order DC blocking high-pass: y[n] = x[n] - x[n-1] + r * y[n-1].
#[derive(Clone, Copy)]
pub struct DcBlocker {
    x1: f32,
    y1: f32,
    r: f32,
}

impl DcBlocker {
    pub const fn new() -> Self {
        Self { x1: 0.0, y1: 0.0, r: 0.999 }
    }

    pub fn set_cutoff(&mut self, sample_rate: f32, hz: f32) {
        self.r = libm::expf(-2.0 * core::f32::consts::PI * hz / sample_rate);
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        // Flush denormals: the tail of a decaying state would otherwise stall
        // the FPU on some targets.
        self.y1 = if libm::fabsf(y) < 1.0e-20 { 0.0 } else { y };
        y
    }
}

impl Default for DcBlocker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_offset() {
        let mut f = DcBlocker::new();
        f.set_cutoff(48000.0, 5.0);
        let mut y = 0.0;
        for _ in 0..48000 {
            y = f.process(0.5);
        }
        assert!(y.abs() < 1.0e-3, "residual {y}");
    }

    #[test]
    fn passes_audio_band() {
        let mut f = DcBlocker::new();
        f.set_cutoff(48000.0, 5.0);
        let w = 2.0 * core::f32::consts::PI * 1000.0 / 48000.0;
        let mut peak = 0.0f32;
        for n in 0..48000 {
            let y = f.process(libm::sinf(w * n as f32));
            if n > 24000 {
                peak = peak.max(y.abs());
            }
        }
        assert!((peak - 1.0).abs() < 0.01, "peak {peak}");
    }
}
