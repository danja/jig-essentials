// plugins/jigdenoise/src/lib.rs
//
// JigDenoise: three STFTs run in step (stft.rs), one on the mono sum, which works
// out a gain for every bin, and one on each channel, which apply it, so one
// curve serves both and the image holds. The noise is either learned (the mean
// power over two seconds, kept as the plugin's state) or tracked by
// minimum statistics. The gain is a Wiener gain on the signal-to-noise ratio
// above Threshold, floored at -Reduction and smoothed over time and frequency.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{Io, Output, Plugin, Stft};
use params::{param, reading};

const N: usize = 2048;
const H: usize = 1024;
const BINS: usize = H + 1;
const HOP: usize = Stft::<N, H>::HOP;
const BANDS: usize = 64;
/// A sine of amplitude A has a power of A squared, in the bin it is in, after this.
const NORM: f32 = 1.0 / (512.0 * 512.0);
/// Seconds spent learning.
const LEARN_SECONDS: f32 = 2.0;
/// The tracker: frames to a sub-window, how many, the periodogram's smoothing, and the
/// bias a minimum of smoothed values needs to be an average.
const SUB_FRAMES: usize = 20;
const SUBS: usize = 8;
const PERIODOGRAM: f32 = 0.8;
const BIAS: f32 = 2.0;
const FLOOR: f32 = 1.0e-14;
const STATE_VERSION: u32 = 1;
const STATE_HEADER: usize = 12;

struct Gains {
    rate: f32,
    adaptive: bool,
    reduction_gain: f32,
    threshold: f32,
    smoothing: f32,
    learn_total: usize,
    learn_left: usize,
    learn_sum: [f32; BINS],
    profile: [f32; BINS],
    have_profile: bool,
    smoothed: [f32; BINS],
    sub_min: [f32; BINS],
    history: [[f32; BINS]; SUBS],
    sub_count: usize,
    stored: usize,
    frames: usize,
    power: [f32; BINS],
    noise: [f32; BINS],
    gain: [f32; BINS],
    raw: [f32; BINS],
}

impl Gains {
    /// A frame of the mono signal: update the noise and make this frame's gain.
    fn analyse(&mut self, re: &[f32; N], im: &[f32; N]) {
        for k in 0..BINS {
            self.power[k] = (re[k] * re[k] + im[k] * im[k]) * NORM;
        }
        if self.learn_left > 0 {
            for k in 0..BINS {
                self.learn_sum[k] += self.power[k];
            }
            self.learn_left -= 1;
            if self.learn_left == 0 {
                let frames = self.learn_total as f32;
                for k in 0..BINS {
                    self.profile[k] = (self.learn_sum[k] / frames).max(FLOOR);
                }
                self.have_profile = true;
            }
        }
        self.track();
        for k in 0..BINS {
            self.noise[k] = if self.adaptive { self.tracked(k) } else if self.have_profile { self.profile[k] } else { 0.0 };
        }
        // The gain before smoothing: a Wiener gain on the excess over the threshold, floored.
        for k in 0..BINS {
            let n = self.noise[k] * self.threshold;
            self.raw[k] = if n <= FLOOR {
                1.0
            } else {
                let xi = (self.power[k] / n - 1.0).max(0.0);
                (xi / (1.0 + xi)).max(self.reduction_gain)
            };
        }
        // Smoothing over frequency, then over time: slowly down, quickly up, so an onset is not dulled.
        let w = 0.33 * self.smoothing;
        let slow = 0.9 * self.smoothing;
        let quick = 0.3 * slow;
        for k in 0..BINS {
            let (below, above) = (self.raw[k.saturating_sub(1)], self.raw[(k + 1).min(BINS - 1)]);
            let target = (1.0 - 2.0 * w) * self.raw[k] + w * (below + above);
            let a = if target > self.gain[k] { quick } else { slow };
            self.gain[k] = a * self.gain[k] + (1.0 - a) * target;
        }
        self.frames += 1;
    }

    /// Minimum statistics: the smallest smoothed power over the last few sub-windows.
    fn track(&mut self) {
        let first = self.frames == 0;
        for k in 0..BINS {
            self.smoothed[k] = if first { self.power[k] } else { PERIODOGRAM * self.smoothed[k] + (1.0 - PERIODOGRAM) * self.power[k] };
            self.sub_min[k] = if self.sub_count == 0 { self.smoothed[k] } else { self.sub_min[k].min(self.smoothed[k]) };
        }
        self.sub_count += 1;
        if self.sub_count >= SUB_FRAMES {
            self.sub_count = 0;
            let at = self.stored % SUBS;
            self.history[at] = self.sub_min;
            self.stored += 1;
        }
    }

    fn tracked(&self, k: usize) -> f32 {
        let mut least = self.sub_min[k];
        for u in 0..self.stored.min(SUBS) {
            least = least.min(self.history[u][k]);
        }
        (least * BIAS).max(FLOOR)
    }
}

struct JigDenoise {
    rate: f32,
    residual: bool,
    last_learn: f32,
    gains: Gains,
    mono: Stft<N, H>,
    side: [Stft<N, H>; 2],
    output: Output,
}

fn apply(re: &mut [f32; N], im: &mut [f32; N], gain: &[f32; BINS], residual: bool) {
    for k in 0..BINS {
        let g = if residual { 1.0 - gain[k] } else { gain[k] };
        re[k] *= g;
        im[k] *= g;
    }
}

// Safety: numbers, arrays and STFTs valid as zeros once init has run.
unsafe impl Plugin for JigDenoise {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.gains.rate = rate;
        self.last_learn = f32::NAN;
        self.mono.init();
        for s in &mut self.side {
            s.init();
        }
        self.gains.learn_total = (LEARN_SECONDS * rate / HOP as f32) as usize;
        self.gains.gain = [1.0; BINS];
        self.gains.raw = [1.0; BINS];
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
            param::LEARN => {
                // A trigger: a rise is a press, and the first value is the default.
                if !self.last_learn.is_nan() && value >= 0.5 && self.last_learn < 0.5 {
                    self.gains.learn_left = self.gains.learn_total;
                    self.gains.learn_sum = [0.0; BINS];
                }
                self.last_learn = value;
            }
            param::PROFILE => self.gains.adaptive = value >= 0.5,
            param::REDUCTION => self.gains.reduction_gain = libm::powf(10.0, -value / 20.0),
            param::THRESHOLD => self.gains.threshold = libm::powf(10.0, value / 10.0),
            param::SMOOTHING => self.gains.smoothing = value / 100.0,
            param::RESIDUAL => self.residual = value >= 0.5,
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn latency(&self) -> u32 {
        Stft::<N, H>::LATENCY as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            let (gains, residual) = (&mut self.gains, self.residual);
            // The mono one first: its frame, at the same sample as the others', makes the gain.
            self.mono.process(0.5 * (x[0] + x[1]), |re, im| gains.analyse(re, im));
            let level = self.output.next();
            for c in 0..2 {
                let gain = &self.gains.gain;
                let y = self.side[c].process(x[c], |re, im| apply(re, im, gain, residual));
                io.output[c][n] = y * level;
            }
        }
    }

    fn save_state(&mut self, out: &mut [u8]) -> usize {
        let g = &self.gains;
        out[0..4].copy_from_slice(&STATE_VERSION.to_le_bytes());
        out[4..8].copy_from_slice(&(self.rate as u32).to_le_bytes());
        out[8..12].copy_from_slice(&(g.have_profile as u32).to_le_bytes());
        for k in 0..BINS {
            out[STATE_HEADER + 4 * k..STATE_HEADER + 4 * k + 4].copy_from_slice(&g.profile[k].to_le_bytes());
        }
        STATE_HEADER + 4 * BINS
    }

    fn load_state(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() < STATE_HEADER {
            return false;
        }
        let word = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        // Only version 1 exists. A profile measured at another rate has its bins at other
        // frequencies, so it is not used.
        if word(0) != STATE_VERSION || word(4) != self.rate as u32 || bytes.len() != STATE_HEADER + 4 * BINS {
            return false;
        }
        for k in 0..BINS {
            let v = f32::from_le_bytes([bytes[STATE_HEADER + 4 * k], bytes[STATE_HEADER + 4 * k + 1], bytes[STATE_HEADER + 4 * k + 2], bytes[STATE_HEADER + 4 * k + 3]]);
            if !v.is_finite() || v < 0.0 {
                return false;
            }
            self.gains.profile[k] = v;
        }
        self.gains.have_profile = word(8) != 0;
        true
    }

    fn read(&mut self, r: &mut [f32]) {
        let g = &self.gains;
        let edge = |i: usize| libm::roundf(20.0 * libm::powf(1000.0, i as f32 / BANDS as f32) * N as f32 / self.rate) as usize;
        let db = |p: f32| if p > 1.0e-12 { 10.0 * libm::log10f(p) } else { -120.0 };
        for b in 0..BANDS {
            let first = edge(b).min(BINS - 1);
            let last = edge(b + 1).clamp(first + 1, BINS);
            let (mut most, mut noise, mut gain) = (0.0f32, 0.0f32, 0.0f32);
            for k in first..last {
                most = most.max(g.power[k]);
                noise += g.noise[k];
                gain += g.gain[k];
            }
            let count = (last - first) as f32;
            r[reading::IN0 + b] = db(most);
            r[reading::NOISE0 + b] = db(noise / count);
            r[reading::GAIN0 + b] = 20.0 * libm::log10f((gain / count).max(1.0e-6));
        }
        r[reading::LEARNING] = if g.learn_left > 0 { 1.0 - g.learn_left as f32 / g.learn_total.max(1) as f32 } else { 0.0 };
    }
}

jig_dsp::export_plugin!(JigDenoise);
