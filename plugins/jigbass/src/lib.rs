// plugins/jigbass/src/lib.rs
//
// JigBass: the signal is split at Frequency (LR4). The low band's mono sum is
// driven through a 4x oversampled tanh, whose odd harmonics, and the even
// ones of its rectified copy, are picked out with a steep band-pass above the
// fundamental. A flip-flop on the same sum makes a sub-octave. The original
// low and high bands, delayed to match the oversampler, are the unchanged
// part; the harmonics and sub are added to it. Mono below turns the side
// signal's low end down with a sixth-order high-pass. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{db_to_gain, Biquad, Crossover, CrossfadeDelay, DcBlocker, Io, Mix, Oversampler, Output, Plugin};
use params::param;

/// The 4x oversampler's delay, rounded: the original is delayed by this to line up.
const LATENCY: usize = 37;
/// Harmonics start at this multiple of the Frequency, which keeps the fundamental out.
const HARMONICS_FROM: f64 = 1.7;
const HARMONICS_TO: f64 = 10.0;
/// Q of each section of an eighth, a sixth and a fourth order Butterworth filter.
const Q8: [f64; 4] = [0.5098, 0.6013, 0.9000, 2.5629];
const Q6: [f64; 3] = [0.5176, 0.7071, 1.9319];
const Q4: [f64; 2] = [0.5412, 1.3066];
/// The sub's level follows the low band with these times.
const ENV_ATTACK_MS: f32 = 1.0;
const ENV_RELEASE_MS: f32 = 50.0;

struct JigBass {
    rate: f32,
    frequency: f64,
    harmonics: f32,
    odd: f32,
    even: f32,
    drive: f64,
    sub: f32,
    mono_below: f64,
    split: [Crossover; 2],
    oversampler: Oversampler,
    band_high: [Biquad; 4],
    band_low: [Biquad; 2],
    dc: DcBlocker,
    flip: f64,
    armed: bool,
    envelope: f32,
    sub_low: [Biquad; 2],
    side: [Biquad; 3],
    linear: [CrossfadeDelay<64>; 2],
    sub_delay: CrossfadeDelay<64>,
    dry: [CrossfadeDelay<64>; 2],
    mix: Mix,
    output: Output,
}

fn follow(value: f32, target: f32, attack: f32, release: f32, rate: f32) -> f32 {
    let ms = if target > value { attack } else { release };
    let k = libm::expf(-1.0 / (ms * 0.001 * rate).max(1.0));
    target + (value - target) * k
}

impl JigBass {
    fn design(&mut self) {
        let rate = self.rate as f64;
        let top = (HARMONICS_TO * self.frequency).min(0.45 * rate);
        for c in 0..2 {
            self.split[c].set(rate, 2, [self.frequency, 0.0, 0.0]);
        }
        for (b, q) in self.band_high.iter_mut().zip(Q8) {
            b.set_highpass(rate, HARMONICS_FROM * self.frequency, q);
        }
        for (b, q) in self.band_low.iter_mut().zip(Q4) {
            b.set_lowpass(rate, top, q);
        }
        for (b, q) in self.sub_low.iter_mut().zip(Q4) {
            b.set_lowpass(rate, self.frequency, q);
        }
    }

    fn design_side(&mut self) {
        for (b, q) in self.side.iter_mut().zip(Q6) {
            b.set_highpass(self.rate as f64, self.mono_below.max(20.0), q);
        }
    }
}

// Safety: numbers and filters, which init sets; Crossover and Biquad are not zeros.
unsafe impl Plugin for JigBass {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.frequency = 100.0;
        self.split = [Crossover::new(), Crossover::new()];
        self.oversampler = Oversampler::new();
        self.oversampler.set_factor(4);
        self.dc.set_cutoff(rate, 10.0);
        for b in self.band_high.iter_mut().chain(&mut self.band_low).chain(&mut self.sub_low).chain(&mut self.side) {
            *b = Biquad::identity();
        }
        for c in 0..2 {
            self.linear[c].reset(LATENCY);
            self.dry[c].reset(LATENCY);
        }
        self.sub_delay.reset(LATENCY);
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::FREQUENCY => {
                self.frequency = value as f64;
                self.design();
            }
            param::HARMONICS => self.harmonics = value / 100.0,
            param::CHARACTER => {
                self.even = 0.5 + value / 200.0;
                self.odd = 1.0 - self.even;
            }
            param::DRIVE => self.drive = db_to_gain(value) as f64,
            param::SUB => self.sub = value / 100.0,
            param::MONO_BELOW => {
                self.mono_below = if value <= 20.0 { 0.0 } else { value as f64 };
                self.design_side();
            }
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn latency(&self) -> u32 {
        LATENCY as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let (drive, odd, even) = (self.drive, self.odd as f64, self.even as f64);
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] as f64 } else { 0.0 }, if x[1].is_finite() { x[1] as f64 } else { 0.0 }];
            let mut low = [0.0; 2];
            let mut high = [0.0; 2];
            for c in 0..2 {
                let bands = self.split[c].process(x[c]);
                low[c] = bands[0];
                high[c] = bands[1];
            }
            let mono = 0.5 * (low[0] + low[1]);

            // The harmonics: an oversampled shaper, then a band above the fundamental.
            let shaped = if self.harmonics > 0.0 {
                self.oversampler.process(mono as f32, |s| {
                    let u = libm::tanh(drive * s);
                    odd * u + even * libm::fabs(u)
                }) as f64
            } else {
                // Keep the filters and oversampler running on silence, so enabling is smooth.
                self.oversampler.process(0.0, |s| s) as f64
            };
            let mut h = self.dc.process(shaped as f32) as f64;
            for b in &mut self.band_high {
                h = b.process(h);
            }
            for b in &mut self.band_low {
                h = b.process(h);
            }
            let harmonics = h * self.harmonics as f64;

            // The sub: a flip-flop at each upward crossing of the low band, filtered to a sine.
            self.envelope = follow(self.envelope, libm::fabsf(mono as f32), ENV_ATTACK_MS, ENV_RELEASE_MS, self.rate);
            let threshold = 0.25 * self.envelope as f64;
            if mono < -threshold {
                self.armed = true;
            } else if mono > threshold && self.armed && threshold > 1.0e-5 {
                self.armed = false;
                self.flip = if self.flip > 0.0 { -1.0 } else { 1.0 };
            }
            let mut s = self.flip;
            for b in &mut self.sub_low {
                s = b.process(s);
            }
            let sub = self.sub_delay.process((s * self.envelope as f64 * self.sub as f64) as f32) as f64;

            let mut wet = [0.0; 2];
            for c in 0..2 {
                let kept = self.linear[c].process((low[c] + high[c]) as f32) as f64;
                wet[c] = kept + harmonics + sub;
            }
            if self.mono_below > 0.0 {
                let mid = 0.5 * (wet[0] + wet[1]);
                let mut side = 0.5 * (wet[0] - wet[1]);
                for b in &mut self.side {
                    side = b.process(side);
                }
                wet = [mid + side, mid - side];
            }
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                let dry = self.dry[c].process(x[c] as f32) as f64;
                io.output[c][n] = (Mix::blend(wet[c], dry, mix) * level) as f32;
            }
        }
    }
}

jig_dsp::export_plugin!(JigBass);
