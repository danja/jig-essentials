// plugins/jigdelay/src/lib.rs
//
// JigDelay: echoes. Each channel has a delay line read at a fractional time
// (cubic interpolation), so a time change glides the read position like tape
// instead of clicking. The feedback path has a low cut, a high cut, optional
// saturation and a ducker; Ping-pong crosses the channels in it; Freeze stops
// new input and closes the loop. Wow and flutter wander the time. Beat time
// comes from the host's tempo. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::plugin::Transport;
use jig_dsp::{db_to_gain, Biquad, FractionalDelay, Io, Mix, Output, Plugin, Smoother, SMOOTH_MS};
use params::{param, reading};

/// 4 s at 48 kHz is 192000, and 2^18 is 262144 (up to 5.4 s, or 2.7 s at 96 kHz).
const LINE: usize = 262144;
/// Delay time in beats (quarter notes), in the order of the Time choices.
const BEATS: [f64; 15] = [0.125, 1.0 / 6.0, 0.25, 0.375, 1.0 / 3.0, 0.5, 0.75, 2.0 / 3.0, 1.0, 1.5, 4.0 / 3.0, 2.0, 3.0, 4.0, 8.0];
/// The most the delay time moves in a sample, so a change bends the pitch by at
/// most a fifth while it glides, as tape would, and never reads backwards.
const SLEW: f32 = 0.5;
/// The most the wander moves the time, in milliseconds, at 100%.
const WOW_MS: f64 = 4.0;
const WOW_HZ: f64 = 0.6;
const FLUTTER_MS: f64 = 0.25;
const FLUTTER_HZ: f64 = 7.3;
const DEFAULT_BEATS_PER_SECOND: f64 = 2.0;

struct JigDelay {
    rate: f32,
    line: [FractionalDelay<LINE>; 2],
    mode: usize,
    sync: bool,
    time_beats: usize,
    time_ms: f32,
    offset: f32,
    beats_per_second: f64,
    // The two channels' delay times in samples: where they are and where they are going.
    time: [f32; 2],
    target: [f32; 2],
    feedback: Smoother,
    freeze: Smoother,
    drive: Smoother,
    wow: Smoother,
    flutter: Smoother,
    duck_db: f32,
    low: [Biquad; 2],
    high: [Biquad; 2],
    low_hz: f32,
    high_hz: f32,
    low_on: bool,
    high_on: bool,
    input_level: f32,
    duck_attack: f32,
    duck_release: f32,
    duck_gain: f32,
    phase: [f64; 2],
    mix: Mix,
    output: Output,
    shown: f32,
}

/// Keeps a loop that is too hot bounded: the identity up to 2, then flattening to 3.
#[inline]
fn safe(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a <= 2.0 { x } else { libm::copysign(2.0 + libm::tanh(a - 2.0), x) }
}

impl JigDelay {
    fn retime(&mut self) {
        let left = if self.sync {
            BEATS[self.time_beats.min(14)] / self.beats_per_second * self.rate as f64
        } else {
            self.time_ms as f64 * 0.001 * self.rate as f64
        };
        let right = left * (1.0 + self.offset as f64 / 100.0);
        let max = FractionalDelay::<LINE>::max_delay() as f64;
        self.target = [left.clamp(2.0, max) as f32, right.clamp(2.0, max) as f32];
    }

    fn cuts(&mut self) {
        let (low_hz, high_hz) = (self.low_hz, self.high_hz);
        self.low_on = low_hz > 20.0;
        self.high_on = high_hz < 20000.0;
        for c in 0..2 {
            self.low[c].set_highpass(self.rate as f64, low_hz as f64, core::f64::consts::FRAC_1_SQRT_2);
            self.high[c].set_lowpass(self.rate as f64, (high_hz as f64).min(0.45 * self.rate as f64), core::f64::consts::FRAC_1_SQRT_2);
        }
    }
}

// Safety: numbers, Smoothers and the lines (zeros at rest). The filters are
// rebuilt in init.
unsafe impl Plugin for JigDelay {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.beats_per_second = DEFAULT_BEATS_PER_SECOND;
        self.low = [Biquad::identity(); 2];
        self.high = [Biquad::identity(); 2];
        for s in [&mut self.feedback, &mut self.freeze, &mut self.drive, &mut self.wow, &mut self.flutter] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.duck_attack = libm::expf(-1.0 / (0.010 * rate));
        self.duck_release = libm::expf(-1.0 / (0.250 * rate));
        self.duck_gain = 1.0;
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        self.time = self.target;
        for s in [&mut self.feedback, &mut self.freeze, &mut self.drive, &mut self.wow, &mut self.flutter] {
            s.reset(s.target());
        }
        // The right channel's wobble starts a little way round from the left's.
        self.phase = [0.0, 0.37];
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::MODE => self.mode = libm::roundf(value) as usize,
            param::SYNC => {
                self.sync = value >= 0.5;
                self.retime();
            }
            param::TIME_BEATS => {
                self.time_beats = libm::roundf(value) as usize;
                self.retime();
            }
            param::TIME_MS => {
                self.time_ms = value;
                self.retime();
            }
            param::OFFSET => {
                self.offset = value;
                self.retime();
            }
            param::FEEDBACK => self.feedback.set_target(value / 100.0),
            param::LOW_CUT => {
                self.low_hz = value;
                self.cuts();
            }
            param::HIGH_CUT => {
                self.high_hz = value;
                self.cuts();
            }
            param::DRIVE => self.drive.set_target(value),
            param::WOW => self.wow.set_target(value / 100.0),
            param::FLUTTER => self.flutter.set_target(value / 100.0),
            param::DUCK => self.duck_db = value,
            param::FREEZE => self.freeze.set_target(value),
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        // Beats per second from the host: beats per frame times the rate.
        if transport.beats_per_frame > 0.0 {
            let bps = transport.beats_per_frame * self.rate as f64;
            if libm::fabs(bps - self.beats_per_second) > 1.0e-9 {
                self.beats_per_second = bps;
                self.retime();
            }
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let dt = 1.0 / self.rate as f64;
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] as f64 } else { 0.0 }, if x[1].is_finite() { x[1] as f64 } else { 0.0 }];
            let (fb, freeze, drive) = (self.feedback.next() as f64, self.freeze.next() as f64, self.drive.next() as f64);
            let (wow, flutter) = (self.wow.next() as f64, self.flutter.next() as f64);
            for c in 0..2 {
                self.time[c] += (self.target[c] - self.time[c]).clamp(-SLEW, SLEW);
            }
            let time = self.time;
            self.shown = time[0];

            // The ducker: how loud the input has been lately sets how far the repeats are lowered.
            let loud = libm::fabsf(x[0] as f32).max(libm::fabsf(x[1] as f32));
            let k = if loud > self.input_level { self.duck_attack } else { self.duck_release };
            self.input_level = loud + (self.input_level - loud) * k;
            let duck = if self.duck_db > 0.0 {
                let level_db = 20.0 * libm::log10f(self.input_level.max(1.0e-6));
                let amount = ((level_db + 40.0) / 40.0).clamp(0.0, 1.0);
                if amount > 0.0 { db_to_gain(-self.duck_db * amount) as f64 } else { 1.0 }
            } else {
                1.0
            };

            // What each line returns now.
            let mut echo = [0.0f64; 2];
            for c in 0..2 {
                self.phase[c] = (self.phase[c] + WOW_HZ * dt) % 1.0;
                let wander = wow * WOW_MS * libm::sin(2.0 * core::f64::consts::PI * self.phase[c])
                    + flutter * FLUTTER_MS * libm::sin(2.0 * core::f64::consts::PI * (self.phase[c] * (FLUTTER_HZ / WOW_HZ) + 0.31 * c as f64));
                let samples = time[c] as f64 + wander * 0.001 * self.rate as f64;
                // Read before this sample is pushed, so the newest is one back already.
                echo[c] = self.line[c].read(samples as f32 - 1.0) as f64;
            }

            // The feedback path: filters, saturation, then back in. A frozen loop skips the
            // filters and the saturation, so it holds its tone.
            let mut returned = [0.0f64; 2];
            for c in 0..2 {
                let source = match self.mode {
                    1 => echo[1 - c],
                    _ => echo[c],
                };
                let mut v = source;
                if self.low_on || self.high_on {
                    let mut f = v;
                    if self.low_on {
                        f = self.low[c].process(f);
                    }
                    if self.high_on {
                        f = self.high[c].process(f);
                    }
                    v += (f - v) * (1.0 - freeze);
                }
                if drive > 0.0 {
                    // Normalised so a full-scale repeat stays full scale; quiet ones are
                    // raised, which is what makes the tails dense.
                    let g = db_to_gain(drive as f32) as f64 + 1.0;
                    let amount = (drive / 3.0).min(1.0) * (1.0 - freeze);
                    v += (libm::tanh(g * v) / libm::tanh(g) - v) * amount;
                }
                returned[c] = v * (fb + (1.0 - fb) * freeze);
            }

            let mono = 0.5 * (x[0] + x[1]);
            let input = match self.mode {
                1 => [mono, 0.0],
                2 => [mono, mono],
                _ => x,
            };
            for c in 0..2 {
                let v = safe(input[c] * (1.0 - freeze) + returned[c]);
                self.line[c].push(v as f32);
            }

            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            let wet = match self.mode {
                2 => [0.5 * (echo[0] + echo[1]) * duck; 2],
                _ => [echo[0] * duck, echo[1] * duck],
            };
            for c in 0..2 {
                io.output[c][n] = (Mix::blend(wet[c], x[c], mix) * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::TIME] = self.shown / self.rate * 1000.0;
    }
}

jig_dsp::export_plugin!(JigDelay);
