// plugins/jigutil/src/lib.rs
//
// JigUtil: the utility that goes on every track.
//
// Everything before the DC filter and the delay is linear and memoryless, so
// it collapses into one 2x2 matrix: out = gain * pan * width * swap * polarity
// * in. The four matrix coefficients are smoothed rather than the controls, so
// every control is click-free by the same mechanism, polarity and swap
// included. At default settings the matrix is exactly the identity, the DC
// filter is out of the path and the delay is zero, and the plugin is
// bit-transparent.
//
// Ports come from plugin.js through src/params.rs; export_plugin! makes the
// jig:Abi1 exports.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
use jig_dsp::{db_to_gain, CrossfadeDelay, DcBlocker, Io, Plugin, Smoother, SMOOTH_MS};
use params::{param, PORTS};

const CHANNELS: usize = 2;
// 50 ms at 192 kHz is 9600 samples; the next power of two.
const DELAY_CAPACITY: usize = 16384;
const DELAY_FADE_MS: f32 = 10.0;
const DC_CUTOFF_HZ: f32 = 5.0;

#[derive(Clone, Copy, PartialEq)]
enum PanLaw {
    Balance,
    ConstantPower,
    Linear,
}

struct Controls {
    gain_db: f32,
    pan: f32,
    law: PanLaw,
    width_pc: f32,
    invert_left: bool,
    invert_right: bool,
    swap: bool,
    dc_filter: bool,
    delay_ms: f32,
}

impl Controls {
    /// The 2x2 matrix [ll, lr, rl, rr]: out_l = ll*in_l + lr*in_r, and so on.
    fn matrix(&self) -> [f32; 4] {
        let pl = if self.invert_left { -1.0 } else { 1.0 };
        let pr = if self.invert_right { -1.0 } else { 1.0 };
        // Polarity, then swap: the switches name the input channels.
        let (s_ll, s_lr, s_rl, s_rr) = if self.swap { (0.0, pr, pl, 0.0) } else { (pl, 0.0, 0.0, pr) };

        let w = self.width_pc * 0.01;
        let same = (1.0 + w) * 0.5;
        let cross = (1.0 - w) * 0.5;

        let p = self.pan;
        let (gl, gr) = match self.law {
            PanLaw::Balance => ((1.0 - p).min(1.0), (1.0 + p).min(1.0)),
            PanLaw::ConstantPower => {
                let theta = (p + 1.0) * core::f32::consts::FRAC_PI_4;
                (libm::cosf(theta), libm::sinf(theta))
            }
            PanLaw::Linear => ((1.0 - p) * 0.5, (1.0 + p) * 0.5),
        };

        let g = db_to_gain(self.gain_db);

        // width * (swap * polarity), then the diagonal pan and the scalar gain.
        let ll = same * s_ll + cross * s_rl;
        let lr = same * s_lr + cross * s_rr;
        let rl = cross * s_ll + same * s_rl;
        let rr = cross * s_lr + same * s_rr;
        [g * gl * ll, g * gl * lr, g * gr * rl, g * gr * rr]
    }
}

struct Util {
    rate: f32,
    controls: Controls,
    matrix: [Smoother; 4],
    dc: [DcBlocker; CHANNELS],
    dc_mix: Smoother,
    delay: [CrossfadeDelay<DELAY_CAPACITY>; CHANNELS],
}

impl Util {
    fn delay_samples(&self) -> usize {
        let samples = self.controls.delay_ms * 0.001 * self.rate;
        (samples + 0.5) as usize
    }

    /// Record a port's value in the controls.
    fn control(&mut self, index: u32, value: f32) {
        let c = &mut self.controls;
        match index {
            param::GAIN => c.gain_db = value,
            param::PAN => c.pan = value,
            param::PAN_LAW => {
                c.law = match (value + 0.5) as i32 {
                    1 => PanLaw::ConstantPower,
                    2 => PanLaw::Linear,
                    _ => PanLaw::Balance,
                }
            }
            param::WIDTH => c.width_pc = value,
            param::INVERT_LEFT => c.invert_left = value >= 0.5,
            param::INVERT_RIGHT => c.invert_right = value >= 0.5,
            param::SWAP => c.swap = value >= 0.5,
            param::DC_FILTER => c.dc_filter = value >= 0.5,
            param::DELAY => c.delay_ms = value,
            _ => {}
        }
    }
}

// Safety: numbers, bools, PanLaw (first variant 0), and the delay lines and
// filters, which are arrays of numbers.
unsafe impl Plugin for Util {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        for i in 0..param::COUNT {
            self.control(i as u32, PORTS[i][0]);
        }
        let target = self.controls.matrix();
        for (s, t) in self.matrix.iter_mut().zip(target) {
            s.set_time(rate, SMOOTH_MS);
            s.reset(t);
        }
        self.dc_mix.set_time(rate, SMOOTH_MS);
        self.dc_mix.reset(if self.controls.dc_filter { 1.0 } else { 0.0 });
        let fade = (DELAY_FADE_MS * 0.001 * rate) as usize;
        let delay = self.delay_samples();
        for c in 0..CHANNELS {
            self.dc[c].set_cutoff(rate, DC_CUTOFF_HZ);
            self.dc[c].reset();
            self.delay[c].set_fade(fade);
            self.delay[c].reset(delay);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        self.control(index, value.clamp(PORTS[i][1], PORTS[i][2]));
        match index {
            param::DC_FILTER => self.dc_mix.set_target(if self.controls.dc_filter { 1.0 } else { 0.0 }),
            param::DELAY => {
                let d = self.delay_samples();
                for line in self.delay.iter_mut() {
                    line.set_delay(d);
                }
            }
            _ => {
                let target = self.controls.matrix();
                for (s, t) in self.matrix.iter_mut().zip(target) {
                    s.set_target(t);
                }
            }
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let dc_active = !(self.dc_mix.is_settled() && self.dc_mix.value() == 0.0);
        let delay_active = !(self.delay[0].is_idle() && self.delay[1].is_idle());
        for n in 0..frames {
            let l = io.input[0][n];
            let r = io.input[1][n];
            let ll = self.matrix[0].next();
            let lr = self.matrix[1].next();
            let rl = self.matrix[2].next();
            let rr = self.matrix[3].next();
            let mut out = [ll * l + lr * r, rl * l + rr * r];

            // The filters always run once the switch has been used, so turning it
            // on finds them already settled rather than starting a transient.
            if dc_active {
                let mix = self.dc_mix.next();
                for c in 0..CHANNELS {
                    let filtered = self.dc[c].process(out[c]);
                    out[c] += (filtered - out[c]) * mix;
                }
            }
            if delay_active {
                for c in 0..CHANNELS {
                    out[c] = self.delay[c].process(out[c]);
                }
            }
            io.output[0][n] = out[0];
            io.output[1][n] = out[1];
        }
        // A zero-delay line is skipped above, and so holds stale samples. Keep
        // it fed so that switching a delay on reads the recent past, not
        // whatever was there when it was last idle.
        if !delay_active {
            for c in 0..CHANNELS {
                for n in 0..frames {
                    self.delay[c].process(io.output[c][n]);
                }
            }
        }
    }
}

jig_dsp::export_plugin!(Util);

#[cfg(test)]
mod tests {
    use super::*;
    use jig_dsp::plugin::testing::*;

    /// The last output frame of `blocks` blocks of a constant input.
    fn steady(i: &mut jig_dsp::plugin::Instance<Util>, l: f32, r: f32) -> (f32, f32) {
        let y = i.run(48000, |_| [l, r, 0.0, 0.0]);
        (y[0][47999], y[1][47999])
    }

    #[test]
    fn default_is_bit_transparent() {
        let mut i = instance::<Util>();
        let (x, z) = (noise(1), noise(2));
        let y = i.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
        assert!((0..4096).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
    }

    #[test]
    fn gain_and_polarity() {
        let mut i = instance::<Util>();
        i.set(param::GAIN, -6.0206);
        i.set(param::INVERT_RIGHT, 1.0);
        let (l, r) = steady(&mut i, 1.0, 1.0);
        assert!((l - 0.5).abs() < 1e-4);
        assert!((r + 0.5).abs() < 1e-4);
    }

    #[test]
    fn swap_and_mono() {
        let mut i = instance::<Util>();
        i.set(param::SWAP, 1.0);
        assert_eq!(steady(&mut i, 1.0, 0.0), (0.0, 1.0));

        let mut i = instance::<Util>();
        i.set(param::WIDTH, 0.0);
        assert_eq!(steady(&mut i, 1.0, 0.0), (0.5, 0.5));
    }

    #[test]
    fn pan_laws_at_centre_and_hard_left() {
        for (law, centre) in [(0.0, 1.0), (1.0, core::f32::consts::FRAC_1_SQRT_2), (2.0, 0.5)] {
            let mut i = instance::<Util>();
            i.set(param::PAN_LAW, law);
            let (l, _) = steady(&mut i, 1.0, 1.0);
            assert!((l - centre).abs() < 1e-4, "law {law}: {l}");
            i.set(param::PAN, -1.0);
            let (l, r) = steady(&mut i, 1.0, 1.0);
            assert!(r.abs() < 1e-4, "law {law}: right {r}");
            assert!(l > 0.99, "law {law}: left {l}");
        }
    }

    #[test]
    fn polarity_flip_has_no_step() {
        let mut i = instance::<Util>();
        i.run(1280, |_| [1.0, 0.0, 0.0, 0.0]);
        i.set(param::INVERT_LEFT, 1.0);
        let y = i.run(48000, |_| [1.0, 0.0, 0.0, 0.0]);
        let mut last = 1.0f32;
        for &v in &y[0] {
            assert!((v - last).abs() < 0.01, "step {last} -> {v}");
            last = v;
        }
        assert_eq!(last, -1.0);
    }

    #[test]
    fn dc_filter_removes_offset() {
        let mut i = instance::<Util>();
        i.set(param::DC_FILTER, 1.0);
        let y = i.run(96000, |_| [0.25, 0.25, 0.0, 0.0]);
        assert!(y[0][95999].abs() < 1e-3, "residual {}", y[0][95999]);
    }

    #[test]
    fn delay_is_sample_accurate() {
        let mut i = instance::<Util>();
        i.set(param::DELAY, 10.0);
        // Let the 10 ms crossfade to the new delay finish on silence.
        i.run(4800, |_| [0.0; 4]);
        let y = i.run(1024, |n| [if n == 0 { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0]);
        assert_eq!(y[0][480], 1.0);
        assert_eq!(y[0].iter().filter(|v| **v != 0.0).count(), 1);
        assert!(y[1].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn extreme_settings_stay_bounded() {
        let mut i = instance::<Util>();
        for (p, v) in [(param::GAIN, 24.0), (param::WIDTH, 200.0), (param::PAN, 1.0), (param::DC_FILTER, 1.0), (param::DELAY, 50.0)] {
            i.set(p, v);
        }
        let (x, z) = (noise(3), noise(4));
        let y = i.run(48000, |n| [x(n), z(n), 0.0, 0.0]);
        for v in y[0].iter().chain(y[1].iter()) {
            assert!(v.is_finite() && v.abs() < 64.0);
        }
    }
}
