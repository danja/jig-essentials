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
// The ABI is jig:Abi1 (jigdaw docs/module-abi.md). Parameter indices must
// match profile.json and jigutil-processor.js.

#![cfg_attr(target_arch = "wasm32", no_std)]

use core::cell::UnsafeCell;
use jig_dsp::{db_to_gain, CrossfadeDelay, DcBlocker, Smoother};

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const MAX_FRAMES: usize = 128;
const CHANNELS: usize = 2;
// 50 ms at 192 kHz is 9600 samples; the next power of two.
const DELAY_CAPACITY: usize = 16384;
pub const MAX_DELAY_MS: f32 = 50.0;
const SMOOTH_MS: f32 = 10.0;
const DELAY_FADE_MS: f32 = 10.0;
const DC_CUTOFF_HZ: f32 = 5.0;

pub mod param {
    pub const GAIN: u32 = 0;
    pub const PAN: u32 = 1;
    pub const PAN_LAW: u32 = 2;
    pub const WIDTH: u32 = 3;
    pub const INVERT_LEFT: u32 = 4;
    pub const INVERT_RIGHT: u32 = 5;
    pub const SWAP: u32 = 6;
    pub const DC_FILTER: u32 = 7;
    pub const DELAY: u32 = 8;
    pub const COUNT: usize = 9;
}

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
    const fn new() -> Self {
        Self {
            gain_db: 0.0,
            pan: 0.0,
            law: PanLaw::Balance,
            width_pc: 100.0,
            invert_left: false,
            invert_right: false,
            swap: false,
            dc_filter: false,
            delay_ms: 0.0,
        }
    }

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

struct State {
    sample_rate: f32,
    input: [[f32; MAX_FRAMES]; CHANNELS],
    output: [[f32; MAX_FRAMES]; CHANNELS],
    controls: Controls,
    matrix: [Smoother; 4],
    dc: [DcBlocker; CHANNELS],
    dc_mix: Smoother,
    delay: &'static mut [CrossfadeDelay<DELAY_CAPACITY>; CHANNELS],
}

impl State {
    const fn new(delay: &'static mut [CrossfadeDelay<DELAY_CAPACITY>; CHANNELS]) -> Self {
        Self {
            sample_rate: 48000.0,
            input: [[0.0; MAX_FRAMES]; CHANNELS],
            output: [[0.0; MAX_FRAMES]; CHANNELS],
            controls: Controls::new(),
            matrix: [Smoother::new(1.0), Smoother::new(0.0), Smoother::new(0.0), Smoother::new(1.0)],
            dc: [DcBlocker::new(), DcBlocker::new()],
            dc_mix: Smoother::new(0.0),
            delay,
        }
    }

    fn init(&mut self, sample_rate: f32) {
        self.sample_rate = if sample_rate > 0.0 { sample_rate } else { 48000.0 };
        let target = self.controls.matrix();
        for (s, t) in self.matrix.iter_mut().zip(target) {
            s.set_time(self.sample_rate, SMOOTH_MS);
            s.reset(t);
        }
        self.dc_mix.set_time(self.sample_rate, SMOOTH_MS);
        self.dc_mix.reset(if self.controls.dc_filter { 1.0 } else { 0.0 });
        let fade = (DELAY_FADE_MS * 0.001 * self.sample_rate) as usize;
        let delay = self.delay_samples();
        for c in 0..CHANNELS {
            self.dc[c].set_cutoff(self.sample_rate, DC_CUTOFF_HZ);
            self.dc[c].reset();
            self.delay[c].set_fade(fade);
            self.delay[c].reset(delay);
        }
    }

    fn delay_samples(&self) -> usize {
        let samples = self.controls.delay_ms.clamp(0.0, MAX_DELAY_MS) * 0.001 * self.sample_rate;
        (samples + 0.5) as usize
    }

    fn set_param(&mut self, index: u32, value: f32) {
        if !value.is_finite() {
            return;
        }
        let c = &mut self.controls;
        match index {
            param::GAIN => c.gain_db = value.clamp(-48.0, 24.0),
            param::PAN => c.pan = value.clamp(-1.0, 1.0),
            param::PAN_LAW => {
                c.law = match (value + 0.5) as i32 {
                    1 => PanLaw::ConstantPower,
                    2 => PanLaw::Linear,
                    _ => PanLaw::Balance,
                }
            }
            param::WIDTH => c.width_pc = value.clamp(0.0, 200.0),
            param::INVERT_LEFT => c.invert_left = value >= 0.5,
            param::INVERT_RIGHT => c.invert_right = value >= 0.5,
            param::SWAP => c.swap = value >= 0.5,
            param::DC_FILTER => {
                c.dc_filter = value >= 0.5;
                self.dc_mix.set_target(if c.dc_filter { 1.0 } else { 0.0 });
                return;
            }
            param::DELAY => {
                c.delay_ms = value.clamp(0.0, MAX_DELAY_MS);
                let d = self.delay_samples();
                for line in self.delay.iter_mut() {
                    line.set_delay(d);
                }
                return;
            }
            _ => return,
        }
        let target = self.controls.matrix();
        for (s, t) in self.matrix.iter_mut().zip(target) {
            s.set_target(t);
        }
    }

    fn process(&mut self, frames: usize) {
        let frames = frames.min(MAX_FRAMES);
        let dc_active = !(self.dc_mix.is_settled() && self.dc_mix.value() == 0.0);
        let delay_active = !(self.delay[0].is_idle() && self.delay[1].is_idle());
        for n in 0..frames {
            let l = self.input[0][n];
            let r = self.input[1][n];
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
            self.output[0][n] = out[0];
            self.output[1][n] = out[1];
        }
        // A zero-delay line is skipped above, and so holds stale samples. Keep
        // it fed so that switching a delay on reads the recent past, not
        // whatever was there when it was last idle.
        if !delay_active {
            for c in 0..CHANNELS {
                for n in 0..frames {
                    self.delay[c].process(self.output[c][n]);
                }
            }
        }
    }
}

// The delay lines are 128 KB of zeros and live in a static of their own, so
// they stay in .bss. Inside State, whose other fields are not zero, they would
// be written out into the module's data section byte by byte.
struct Lines(UnsafeCell<[CrossfadeDelay<DELAY_CAPACITY>; CHANNELS]>);
struct Shared(UnsafeCell<Option<State>>);
// The module is single-threaded: the worklet calls in from one thread only.
unsafe impl Sync for Lines {}
unsafe impl Sync for Shared {}
static LINES: Lines = Lines(UnsafeCell::new([CrossfadeDelay::new(), CrossfadeDelay::new()]));
static STATE: Shared = Shared(UnsafeCell::new(None));

#[allow(clippy::mut_from_ref)]
fn state() -> &'static mut State {
    // Built on first use, which is jig_init, before the processor reports
    // ready; nothing on the audio path takes this branch.
    unsafe { (*STATE.0.get()).get_or_insert_with(|| State::new(&mut *LINES.0.get())) }
}

#[no_mangle]
pub extern "C" fn jig_init(sample_rate: f32) {
    state().init(sample_rate);
}

#[no_mangle]
pub extern "C" fn jig_max_frames() -> u32 {
    MAX_FRAMES as u32
}

#[no_mangle]
pub extern "C" fn jig_input_ptr(channel: u32) -> *mut f32 {
    state().input[(channel as usize).min(CHANNELS - 1)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_output_ptr(channel: u32) -> *mut f32 {
    state().output[(channel as usize).min(CHANNELS - 1)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_set_param(index: u32, value: f32) {
    state().set_param(index, value);
}

#[no_mangle]
pub extern "C" fn jig_process(frames: u32) {
    state().process(frames as usize);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut State, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut out = (Vec::new(), Vec::new());
        for (cl, cr) in l.chunks(MAX_FRAMES).zip(r.chunks(MAX_FRAMES)) {
            s.input[0][..cl.len()].copy_from_slice(cl);
            s.input[1][..cr.len()].copy_from_slice(cr);
            s.process(cl.len());
            out.0.extend_from_slice(&s.output[0][..cl.len()]);
            out.1.extend_from_slice(&s.output[1][..cr.len()]);
        }
        out
    }

    fn noise(len: usize, seed: u32) -> Vec<f32> {
        let mut x = seed;
        (0..len)
            .map(|_| {
                x = x.wrapping_mul(1103515245).wrapping_add(12345) & 0x7fff_ffff;
                x as f32 / 0x3fff_ffff as f32 - 1.0
            })
            .collect()
    }

    fn fresh() -> Box<State> {
        let lines = Box::leak(Box::new([CrossfadeDelay::new(), CrossfadeDelay::new()]));
        let mut s = Box::new(State::new(lines));
        s.init(48000.0);
        s
    }

    fn settle(s: &mut State) {
        let z = vec![0.0; 48000];
        run(s, &z, &z);
    }

    #[test]
    fn default_is_bit_transparent() {
        let mut s = fresh();
        let (l, r) = (noise(4096, 1), noise(4096, 2));
        let (ol, or) = run(&mut s, &l, &r);
        assert_eq!(ol, l);
        assert_eq!(or, r);
    }

    #[test]
    fn gain_and_polarity() {
        let mut s = fresh();
        s.set_param(param::GAIN, -6.0206);
        s.set_param(param::INVERT_RIGHT, 1.0);
        settle(&mut s);
        let (ol, or) = run(&mut s, &[1.0; 128], &[1.0; 128]);
        assert!((ol[127] - 0.5).abs() < 1e-4);
        assert!((or[127] + 0.5).abs() < 1e-4);
    }

    #[test]
    fn swap_and_mono() {
        let mut s = fresh();
        s.set_param(param::SWAP, 1.0);
        settle(&mut s);
        let (ol, or) = run(&mut s, &[1.0; 128], &[0.0; 128]);
        assert_eq!((ol[127], or[127]), (0.0, 1.0));

        let mut s = fresh();
        s.set_param(param::WIDTH, 0.0);
        settle(&mut s);
        let (ol, or) = run(&mut s, &[1.0; 128], &[0.0; 128]);
        assert_eq!((ol[127], or[127]), (0.5, 0.5));
    }

    #[test]
    fn pan_laws_at_centre_and_hard_left() {
        for (law, centre) in [(0.0, 1.0), (1.0, core::f32::consts::FRAC_1_SQRT_2), (2.0, 0.5)] {
            let mut s = fresh();
            s.set_param(param::PAN_LAW, law);
            settle(&mut s);
            let (ol, _) = run(&mut s, &[1.0; 128], &[1.0; 128]);
            assert!((ol[127] - centre).abs() < 1e-4, "law {law}: {}", ol[127]);
            s.set_param(param::PAN, -1.0);
            settle(&mut s);
            let (ol, or) = run(&mut s, &[1.0; 128], &[1.0; 128]);
            assert!(or[127].abs() < 1e-4, "law {law}: right {}", or[127]);
            assert!(ol[127] > 0.99, "law {law}: left {}", ol[127]);
        }
    }

    #[test]
    fn polarity_flip_has_no_step() {
        let mut s = fresh();
        let mut last = 1.0f32;
        for block in 0..400 {
            if block == 10 {
                s.set_param(param::INVERT_LEFT, 1.0);
            }
            let (ol, _) = run(&mut s, &[1.0; 128], &[0.0; 128]);
            for v in ol {
                assert!((v - last).abs() < 0.01, "step {last} -> {v}");
                last = v;
            }
        }
        assert_eq!(last, -1.0);
    }

    #[test]
    fn dc_filter_removes_offset() {
        let mut s = fresh();
        s.set_param(param::DC_FILTER, 1.0);
        let dc = vec![0.25; 96000];
        let (ol, _) = run(&mut s, &dc, &dc);
        assert!(ol[95999].abs() < 1e-3, "residual {}", ol[95999]);
    }

    #[test]
    fn delay_is_sample_accurate() {
        let mut s = fresh();
        s.set_param(param::DELAY, 10.0);
        s.init(48000.0);
        let mut l = vec![0.0; 1024];
        l[0] = 1.0;
        let (ol, or) = run(&mut s, &l, &vec![0.0; 1024]);
        assert_eq!(ol[480], 1.0);
        assert_eq!(ol.iter().filter(|v| **v != 0.0).count(), 1);
        assert!(or.iter().all(|v| *v == 0.0));
    }

    #[test]
    fn extreme_settings_stay_bounded() {
        let mut s = fresh();
        for (i, v) in [(param::GAIN, 24.0), (param::WIDTH, 200.0), (param::PAN, 1.0), (param::DC_FILTER, 1.0), (param::DELAY, 50.0)] {
            s.set_param(i, v);
        }
        s.set_param(param::GAIN, f32::NAN);
        let (ol, or) = run(&mut s, &noise(48000, 3), &noise(48000, 4));
        for v in ol.iter().chain(or.iter()) {
            assert!(v.is_finite() && v.abs() < 64.0);
        }
    }
}
