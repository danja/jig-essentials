// plugins/jigverb/src/lib.rs
//
// JigVerb: an algorithmic reverb after Geraint Luff's "Let's write a reverb"
// (Signalsmith Audio, 2021). The input goes through a pre-delay and a
// four-step diffuser of eight delay lines with a Hadamard mix and polarity
// flips each, then into a feedback delay network of eight modulated lines
// mixed by a Householder matrix, with a gain per line that sets the decay
// time and a one-pole low-pass per line that makes the highs die faster. Early
// reflections are taps of the diffused-free input. Shimmer feeds the tail, an
// octave up, back into the diffuser. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{Biquad, FractionalDelay, Io, LiveShifter, Mix, Output, Peak, Plugin, Smoother, SMOOTH_MS};
use params::{param, reading};

const N: usize = 8;
const STEPS: usize = 4;
/// Longest pre-delay at 96 kHz would be 24000: the line holds 2^15 samples.
const PRE: usize = 32768;
const EARLY: usize = 16384;
const DIFFUSER: usize = 8192;
const LINE: usize = 32768;
/// FDN delay of each line relative to the character's base.
pub const RATIOS: [f64; N] = [1.0, 1.17, 1.31, 1.47, 1.63, 1.79, 1.93, 2.11];
/// Base FDN delay in ms per character: Room, Hall, Plate.
pub const BASE_MS: [f64; 3] = [12.0, 38.0, 20.0];
/// Diffuser range in ms of the first step (each next is twice as long).
const DIFFUSION_MS: [f64; 3] = [2.0, 5.0, 3.0];
/// Early reflection tap times in ms, for the left and the right, and how much of them each
/// character has.
const EARLY_L_MS: [f64; N] = [3.0, 7.0, 11.0, 17.0, 23.0, 31.0, 41.0, 53.0];
const EARLY_R_MS: [f64; N] = [5.0, 9.0, 14.0, 19.0, 27.0, 37.0, 47.0, 59.0];
const EARLY_AMOUNT: [f64; 3] = [1.0, 1.0, 0.25];
/// Modulation: the most a line's delay moves, in ms, and each line's rate in Hz.
const MOD_MS: f64 = 1.2;
const MOD_HZ: [f64; N] = [0.31, 0.43, 0.53, 0.67, 0.79, 0.89, 1.03, 1.13];
/// Damping at 100% is this much of the last sample in each line's one-pole low-pass.
pub const DAMP_MAX: f64 = 0.8;
/// Shimmer: how much of the tail goes round again at 100%. The network passes steady sound at
/// about its own level, so below 1 the round trip loses level as well as climbing an octave.
const SHIMMER_MAX: f64 = 0.6;
/// The shifter's window: long, since the diffuser hides its delay but not fast splices.
const SHIMMER_WINDOW_MS: f32 = 60.0;
/// Cut above this, steeply, before the shift. Reading at double speed folds what is above a
/// quarter of the sample rate back down, and a third of the rate (16 kHz at 48) folds onto
/// itself: left in, a long decay ran away there. It also takes the fizz off the octaves.
const SHIMMER_TOP_HZ: f64 = 6000.0;
/// The Qs of a fourth-order Butterworth.
const SHIMMER_TOP_Q: [f64; 2] = [0.5411961, 1.3065630];
/// An octave above 0 Hz is 0 Hz: the lows would go round without ever climbing out, so they are cut.
const SHIMMER_BOTTOM_HZ: f64 = 150.0;
const ENERGY: f64 = 0.35355339059327373; // 1 / sqrt(8)

fn hadamard(v: &mut [f64; N]) {
    let mut h = 1;
    while h < N {
        for i in (0..N).step_by(h * 2) {
            for j in i..i + h {
                let (a, b) = (v[j], v[j + h]);
                v[j] = a + b;
                v[j + h] = a - b;
            }
        }
        h *= 2;
    }
    for x in v.iter_mut() {
        *x *= ENERGY;
    }
}

struct JigVerb {
    rate: f32,
    character: usize,
    size: f64,
    decay: f64,
    damping: f64,
    early_late: f64,
    modulation: Smoother,
    width: Smoother,
    freeze: Smoother,
    low_hz: f32,
    high_hz: f32,
    low: [Biquad; 2],
    high: [Biquad; 2],
    low_on: bool,
    high_on: bool,
    pre: [FractionalDelay<PRE>; 2],
    pre_samples: Smoother,
    early: [FractionalDelay<EARLY>; 2],
    diffuser: [[FractionalDelay<DIFFUSER>; N]; STEPS],
    diffuser_delay: [[f32; N]; STEPS],
    lines: [FractionalDelay<LINE>; N],
    line_delay: [f32; N],
    gain: [f64; N],
    damp_state: [f64; N],
    damp_coeff: f64,
    input_scale: f64,
    shimmer: Smoother,
    shimmer_scale: f64,
    shimmer_on: bool,
    shifter: [LiveShifter<8192>; 2],
    shimmer_top: [[Biquad; 2]; 2],
    shimmer_bottom: [Biquad; 2],
    /// The tail of the sample before, for Shimmer.
    tail: [f64; 2],
    phase: [f64; N],
    mix: Mix,
    output: Output,
    level: Peak,
}

impl JigVerb {
    /// The delays and gains that depend on the space, set when it changes.
    fn shape(&mut self) {
        let fs = self.rate as f64;
        let size = 0.5 + self.size / 100.0;
        for i in 0..N {
            let samples = BASE_MS[self.character] * 0.001 * fs * size * RATIOS[i];
            // Whole samples, so a still tail is read without interpolation and loses nothing.
            self.line_delay[i] = libm::floor(samples.min(LINE as f64 - 64.0 - MOD_MS * 0.001 * fs)) as f32;
            // 60 dB of decay in `decay` seconds: per pass this much, through this line.
            self.gain[i] = libm::pow(10.0, -3.0 * self.line_delay[i] as f64 / (self.decay * fs));
        }
        for s in 0..STEPS {
            let range = DIFFUSION_MS[self.character] * 0.001 * fs * size * (1u32 << s) as f64;
            for i in 0..N {
                let fraction = (((i * 3 + s * 5) % N) as f64 + 0.5) / N as f64;
                self.diffuser_delay[s][i] = libm::floor(range * fraction).clamp(1.0, DIFFUSER as f64 - 8.0) as f32;
            }
        }
        // The network piles up what goes in, by 1 / (1 - g^2) of its energy for a steady
        // input, so the input is scaled to keep a long decay from being much louder than
        // a short one.
        let mean = self.gain.iter().sum::<f64>() / N as f64;
        let lost = 1.0 - mean * mean;
        self.input_scale = libm::sqrt(lost.max(0.01));
        // Where that floor holds, the network does pass steady sound louder than it went in:
        // Shimmer's return is turned down by as much, or its loop would run away.
        self.shimmer_scale = SHIMMER_MAX * libm::sqrt(lost.max(1.0e-9)) / self.input_scale;
        // Damping as a one-pole low-pass in every line.
        self.damp_coeff = DAMP_MAX * self.damping / 100.0;
    }

    fn cuts(&mut self) {
        self.low_on = self.low_hz > 20.0;
        self.high_on = self.high_hz < 20000.0;
        for c in 0..2 {
            self.low[c].set_highpass(self.rate as f64, self.low_hz as f64, core::f64::consts::FRAC_1_SQRT_2);
            self.high[c].set_lowpass(self.rate as f64, (self.high_hz as f64).min(0.45 * self.rate as f64), core::f64::consts::FRAC_1_SQRT_2);
        }
    }
}

// Safety: numbers, Smoothers, delay lines and Peak are valid as zeros; the
// biquads are rebuilt in init.
unsafe impl Plugin for JigVerb {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.low = [Biquad::identity(); 2];
        self.high = [Biquad::identity(); 2];
        self.decay = 2.0;
        for c in 0..2 {
            self.shifter[c].init_window(rate, SHIMMER_WINDOW_MS);
            self.shimmer_bottom[c] = Biquad::identity();
            self.shimmer_bottom[c].set_highpass(rate as f64, SHIMMER_BOTTOM_HZ, core::f64::consts::FRAC_1_SQRT_2);
            for (filter, q) in self.shimmer_top[c].iter_mut().zip(SHIMMER_TOP_Q) {
                *filter = Biquad::identity();
                filter.set_lowpass(rate as f64, SHIMMER_TOP_HZ.min(0.125 * rate as f64), q);
            }
        }
        for s in [&mut self.modulation, &mut self.width, &mut self.freeze, &mut self.pre_samples, &mut self.shimmer] {
            s.set_time(rate, SMOOTH_MS);
        }
        for (i, p) in self.phase.iter_mut().enumerate() {
            *p = i as f64 / N as f64;
        }
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        for s in [&mut self.modulation, &mut self.width, &mut self.freeze, &mut self.pre_samples, &mut self.shimmer] {
            s.reset(s.target());
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::CHARACTER => {
                self.character = libm::roundf(value) as usize;
                self.shape();
            }
            param::SIZE => {
                self.size = value as f64;
                self.shape();
            }
            param::DECAY => {
                self.decay = value as f64;
                self.shape();
            }
            param::DAMPING => {
                self.damping = value as f64;
                self.shape();
            }
            param::PREDELAY => self.pre_samples.set_target((value as f64 * 0.001 * self.rate as f64).min(PRE as f64 - 8.0) as f32),
            param::EARLY_LATE => self.early_late = value as f64 / 100.0,
            param::MODULATION => self.modulation.set_target(value / 100.0),
            param::WIDTH => self.width.set_target(value / 100.0),
            param::LOW_CUT => {
                self.low_hz = value;
                self.cuts();
            }
            param::HIGH_CUT => {
                self.high_hz = value;
                self.cuts();
            }
            param::FREEZE => self.freeze.set_target(value),
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            param::SHIMMER => self.shimmer.set_target(value / 100.0),
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let dt = 1.0 / self.rate as f64;
        let size = 0.5 + self.size / 100.0;
        let er_gain = (2.0 * (1.0 - self.early_late)).min(1.0);
        let late_gain = (2.0 * self.early_late).min(1.0);
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] as f64 } else { 0.0 }, if x[1].is_finite() { x[1] as f64 } else { 0.0 }];
            let (modulation, width, freeze) = (self.modulation.next() as f64, self.width.next() as f64, self.freeze.next() as f64);
            let pre = self.pre_samples.next();

            // Pre-delay.
            let mut heard = [0.0f64; 2];
            for c in 0..2 {
                self.pre[c].push(x[c] as f32);
                heard[c] = self.pre[c].read(pre) as f64 * (1.0 - freeze);
            }

            // Early reflections: taps of the pre-delayed input.
            let mut early = [0.0f64; 2];
            for c in 0..2 {
                self.early[c].push(heard[c] as f32);
                let times = if c == 0 { &EARLY_L_MS } else { &EARLY_R_MS };
                let mut amplitude = 0.7;
                for (k, &ms) in times.iter().enumerate() {
                    let d = (ms * 0.001 * self.rate as f64 * size).min(EARLY as f64 - 8.0) as f32;
                    let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                    early[c] += sign * amplitude * self.early[c].read(d) as f64;
                    amplitude *= 0.8;
                }
                early[c] *= EARLY_AMOUNT[self.character];
            }

            // The diffuser: the stereo input spread over eight channels.
            let mut v = [0.0f64; N];
            for (i, slot) in v.iter_mut().enumerate() {
                *slot = heard[i % 2];
            }
            // Shimmer: the tail, an octave up, goes round again. A frozen tail takes nothing in.
            let shimmer = self.shimmer.next() as f64;
            if shimmer > 0.0 {
                self.shimmer_on = true;
                for c in 0..2 {
                    let mut from = self.shimmer_bottom[c].process(self.tail[c]);
                    for filter in &mut self.shimmer_top[c] {
                        from = filter.process(from);
                    }
                    // Bounded, whatever the settings: a stable network fed a bounded signal is bounded.
                    let up = self.shifter[c].process(libm::tanh(from) as f32, 2.0) as f64 * self.shimmer_scale * shimmer * (1.0 - freeze);
                    for slot in v.iter_mut().skip(c).step_by(2) {
                        *slot += up;
                    }
                }
            } else if self.shimmer_on {
                // Turned off: forget the tail it held, so it does not sound when turned on again.
                self.shimmer_on = false;
                for c in 0..2 {
                    self.shifter[c].reset();
                    for filter in &mut self.shimmer_top[c] {
                        filter.reset();
                    }
                    self.shimmer_bottom[c].reset();
                }
            }
            for s in 0..STEPS {
                for i in 0..N {
                    self.diffuser[s][i].push(v[i] as f32);
                    v[i] = self.diffuser[s][i].read(self.diffuser_delay[s][i]) as f64;
                }
                hadamard(&mut v);
                for (i, slot) in v.iter_mut().enumerate() {
                    if (i * 5 + s * 3) % 3 == 0 {
                        *slot = -*slot;
                    }
                }
            }

            // The network: read each line, damp and scale it, mix, feed back.
            let mut out = [0.0f64; N];
            for i in 0..N {
                self.phase[i] = (self.phase[i] + MOD_HZ[i] * dt) % 1.0;
                let wobble = modulation * MOD_MS * 0.001 * self.rate as f64 * libm::sin(2.0 * core::f64::consts::PI * self.phase[i]);
                let sample = self.lines[i].read((self.line_delay[i] as f64 + wobble) as f32 - 1.0) as f64;
                // A frozen tail neither loses level nor darkens.
                let a = self.damp_coeff * (1.0 - freeze);
                self.damp_state[i] = sample + (self.damp_state[i] - sample) * a;
                let g = self.gain[i] + (1.0 - self.gain[i]) * freeze;
                out[i] = self.damp_state[i] * g;
            }
            let sum: f64 = out.iter().sum::<f64>() * (2.0 / N as f64);
            for i in 0..N {
                let fed = out[i] - sum + v[i] * self.input_scale;
                self.lines[i].push(fed as f32);
            }

            // Left from the even lines, right from the odd ones, so the two decorrelate.
            let (mut left, mut right) = (0.0, 0.0);
            for i in 0..N {
                if i % 2 == 0 { left += out[i] } else { right += out[i] }
            }
            self.tail = [left * 0.5, right * 0.5];
            let (left, right) = (left * 0.5 * late_gain + early[0] * 0.5 * er_gain, right * 0.5 * late_gain + early[1] * 0.5 * er_gain);

            // Width, then the cuts, on the reverb alone.
            let (m, s) = (0.5 * (left + right), 0.5 * (left - right) * width);
            let mut wet = [m + s, m - s];
            for c in 0..2 {
                if self.low_on {
                    wet[c] = self.low[c].process(wet[c]);
                }
                if self.high_on {
                    wet[c] = self.high[c].process(wet[c]);
                }
            }
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                let y = (Mix::blend(wet[c], x[c], mix) * level) as f32;
                io.output[c][n] = y;
                self.level.track(wet[c] as f32);
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::LEVEL] = self.level.take();
        r[reading::SAMPLE_RATE] = self.rate;
    }
}

jig_dsp::export_plugin!(JigVerb);
