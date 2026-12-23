// plugins/jigvoc/src/lib.rs
//
// JigVoc: rumble filter, plosive guard, gate, de-esser, leveller, voice EQ,
// saturation, output, in that order. Each stage is skipped, not just set to
// neutral, when it is off, so a strip with everything off is the input bit for
// bit. Detection is linked across the two channels so the image holds.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::eq::{sections, Analogue, Kind, MAX_SECTIONS};
use jig_dsp::{db_to_gain, level_db, Biquad, GainComputer, GainSmoother, GateState, Io, Output, Peak, Plugin, Rms};
use params::{param, reading};

const PLOSIVE_BAND_HZ: f64 = 150.0;
const PLOSIVE_ATTACK_MS: f32 = 2.0;
const PLOSIVE_RELEASE_MS: f32 = 80.0;
const GATE_HYSTERESIS_DB: f32 = 4.0;
const GATE_HOLD_MS: f32 = 50.0;
const GATE_ATTACK_MS: f32 = 2.0;
const GATE_RELEASE_MS: f32 = 120.0;
const ESS_Q: f64 = 1.5;
const ESS_ATTACK_MS: f32 = 0.5;
const ESS_RELEASE_MS: f32 = 30.0;
const LEVEL_ATTACK_MS: f32 = 8.0;
const LEVEL_RELEASE_MS: f32 = 150.0;
const LEVEL_KNEE_DB: f32 = 6.0;
/// Where the four voice EQ bands sit, and how wide.
const MUD: (f64, f64) = (300.0, 1.0);
const WARMTH: (f64, f64) = (200.0, 0.707);
const PRESENCE: (f64, f64) = (3200.0, 1.0);
const AIR: (f64, f64) = (10000.0, 0.707);
const BANDS: [(Kind, (f64, f64)); 4] = [(Kind::Bell, MUD), (Kind::LowShelf, WARMTH), (Kind::Bell, PRESENCE), (Kind::HighShelf, AIR)];

struct JigVoc {
    rate: f32,
    rumble_on: bool,
    plosive_on: bool,
    gate_on: bool,
    ess_on: bool,
    ess_wide: bool,
    ess_listen: bool,
    level_on: bool,
    plosive_threshold: f32,
    gate_threshold: f32,
    gate_range_db: f32,
    ess_threshold: f32,
    ess_range: f32,
    drive: f64,
    eq_gain: [f32; 4],
    rumble: [Biquad; 2],
    plosive_low: [Biquad; 2],
    plosive_high: [Biquad; 2],
    plosive_rms: Rms,
    plosive_amount: f32,
    gate_rms: Rms,
    gate_state: GateState,
    gate_gain: f32,
    ess_band: [Biquad; 2],
    ess_envelope: f32,
    ess_gain: f32,
    computer: GainComputer,
    smoother: GainSmoother,
    eq: [[Biquad; 2]; 4],
    previous: [f64; 2],
    previous_antiderivative: [f64; 2],
    output: Output,
    output_peak: Peak,
    ess_deepest: f32,
    gate_deepest: f32,
    level_deepest: f32,
    plosive_most: f32,
}

/// ln cosh, without overflow.
fn ln_cosh(u: f64) -> f64 {
    let a = u.abs();
    a + libm::log(1.0 + libm::exp(-2.0 * a)) - core::f64::consts::LN_2
}

/// A one-pole step towards `target`.
fn approach(value: f32, target: f32, ms: f32, rate: f32) -> f32 {
    let k = libm::expf(-1.0 / (ms * 0.001 * rate).max(1.0));
    target + (value - target) * k
}

impl JigVoc {
    fn design_eq(&mut self) {
        let mut s = [Analogue { n: [0.0; 3], d: [0.0; 3] }; MAX_SECTIONS];
        for (i, (kind, (hz, q))) in BANDS.iter().enumerate() {
            let used = sections(*kind, self.eq_gain[i] as f64, *q, 2, &mut s);
            if used > 0 && self.eq_gain[i] != 0.0 {
                let design = s[0].digital(self.rate as f64, *hz);
                self.eq[i] = [design, design];
            }
        }
    }

    /// A band-pass with no phase shift at its centre, so the split-band subtraction in
    /// the de-esser is exactly Range deep there. (The matched sections of eq.rs fit the
    /// level at the centre but not its phase.)
    fn design_ess(&mut self, hz: f64) {
        let w0 = 2.0 * core::f64::consts::PI * hz / self.rate as f64;
        let alpha = libm::sin(w0) / (2.0 * ESS_Q);
        let a0 = 1.0 + alpha;
        let mut design = Biquad::identity();
        design.set(alpha / a0, 0.0, -alpha / a0, -2.0 * libm::cos(w0) / a0, (1.0 - alpha) / a0);
        self.ess_band = [design, design];
    }
}

// Safety: numbers, bools and filters that are valid as zeros are set in init; Biquad::identity
// is not zeros, GainComputer is not unity.
unsafe impl Plugin for JigVoc {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.computer = GainComputer { knee: LEVEL_KNEE_DB, ..GainComputer::unity() };
        self.smoother.set_times(rate, LEVEL_ATTACK_MS, LEVEL_RELEASE_MS);
        self.plosive_rms.set_time(rate, 5.0);
        self.gate_rms.set_time(rate, 3.0);
        for c in 0..2 {
            self.rumble[c] = Biquad::identity();
            self.plosive_low[c] = Biquad::identity();
            self.plosive_high[c] = Biquad::identity();
            self.ess_band[c] = Biquad::identity();
            self.plosive_low[c].set_lowpass(rate as f64, PLOSIVE_BAND_HZ, 0.7071);
            self.plosive_high[c].set_highpass(rate as f64, PLOSIVE_BAND_HZ, 0.7071);
            for b in 0..4 {
                self.eq[b][c] = Biquad::identity();
            }
        }
        self.gate_gain = 1.0;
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
        let rate = self.rate as f64;
        match index {
            param::RUMBLE_ON => self.rumble_on = value >= 0.5,
            param::RUMBLE_FREQ => {
                for c in 0..2 {
                    self.rumble[c].set_highpass(rate, value as f64, 0.7071);
                }
            }
            param::PLOSIVE_ON => self.plosive_on = value >= 0.5,
            param::PLOSIVE_THRESHOLD => self.plosive_threshold = value,
            param::GATE_ON => self.gate_on = value >= 0.5,
            param::GATE_THRESHOLD => self.gate_threshold = value,
            param::GATE_RANGE => self.gate_range_db = value,
            param::ESS_ON => self.ess_on = value >= 0.5,
            param::ESS_FREQ => self.design_ess(value as f64),
            param::ESS_THRESHOLD => self.ess_threshold = value,
            param::ESS_RANGE => self.ess_range = value,
            param::ESS_MODE => self.ess_wide = value >= 0.5,
            param::ESS_LISTEN => self.ess_listen = value >= 0.5,
            param::LEVEL_ON => self.level_on = value >= 0.5,
            param::LEVEL_THRESHOLD => self.computer.threshold = value,
            param::LEVEL_RATIO => self.computer.ratio = value,
            param::MUD | param::WARMTH | param::PRESENCE | param::AIR => {
                let band = match index {
                    param::MUD => 0,
                    param::WARMTH => 1,
                    param::PRESENCE => 2,
                    _ => 3,
                };
                self.eq_gain[band] = value;
                self.design_eq();
            }
            param::DRIVE => self.drive = if value <= 0.0 { 0.0 } else { 1.0 + 7.0 * value as f64 / 100.0 },
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let rate = self.rate;
        for n in 0..frames {
            let mut x = [io.input[0][n] as f64, io.input[1][n] as f64];
            for v in &mut x {
                if !v.is_finite() {
                    *v = 0.0;
                }
            }
            if self.rumble_on {
                for c in 0..2 {
                    x[c] = self.rumble[c].process(x[c]);
                }
            }
            if self.plosive_on {
                let low = [self.plosive_low[0].process(x[0]), self.plosive_low[1].process(x[1])];
                let level = self.plosive_rms.push_square(0.5 * (low[0] * low[0] + low[1] * low[1]));
                let target = if level > self.plosive_threshold { 1.0 } else { 0.0 };
                let ms = if target > self.plosive_amount { PLOSIVE_ATTACK_MS } else { PLOSIVE_RELEASE_MS };
                self.plosive_amount = approach(self.plosive_amount, target, ms, rate);
                self.plosive_most = self.plosive_most.max(self.plosive_amount);
                let a = self.plosive_amount as f64;
                for c in 0..2 {
                    let high = self.plosive_high[c].process(x[c]);
                    x[c] = (1.0 - a) * x[c] + a * high;
                }
            }
            if self.gate_on {
                let level = self.gate_rms.push_square(0.5 * (x[0] * x[0] + x[1] * x[1]));
                let open = self.gate_state.update(level, self.gate_threshold, GATE_HYSTERESIS_DB, (GATE_HOLD_MS * 0.001 * rate) as usize);
                let target = if open { 1.0 } else { db_to_gain(-self.gate_range_db) };
                let ms = if target > self.gate_gain { GATE_ATTACK_MS } else { GATE_RELEASE_MS };
                self.gate_gain = approach(self.gate_gain, target, ms, rate);
                x = [x[0] * self.gate_gain as f64, x[1] * self.gate_gain as f64];
                self.gate_deepest = self.gate_deepest.min(20.0 * libm::log10f(self.gate_gain.max(1.0e-6)));
            }
            if self.ess_on {
                let band = [self.ess_band[0].process(x[0]), self.ess_band[1].process(x[1])];
                let loud = libm::fabs(band[0]).max(libm::fabs(band[1])) as f32;
                let ms = if loud > self.ess_envelope { ESS_ATTACK_MS } else { ESS_RELEASE_MS };
                self.ess_envelope = approach(self.ess_envelope, loud, ms, rate);
                let over = (level_db(self.ess_envelope) - self.ess_threshold).clamp(0.0, self.ess_range);
                self.ess_gain = db_to_gain(-over);
                self.ess_deepest = self.ess_deepest.min(-over);
                if self.ess_listen {
                    x = band;
                } else {
                    let g = self.ess_gain as f64;
                    for c in 0..2 {
                        x[c] = if self.ess_wide { x[c] * g } else { x[c] - (1.0 - g) * band[c] };
                    }
                }
            }
            if self.level_on {
                let level = level_db(libm::fabs(x[0]).max(libm::fabs(x[1])) as f32);
                let gain_db = self.smoother.process(self.computer.gain_parts(level));
                let gain = db_to_gain(gain_db) as f64;
                x = [x[0] * gain, x[1] * gain];
                self.level_deepest = self.level_deepest.min(gain_db);
            }
            for b in 0..4 {
                if self.eq_gain[b] != 0.0 {
                    for c in 0..2 {
                        x[c] = self.eq[b][c].process(x[c]);
                    }
                }
            }
            if self.drive > 0.0 {
                // First-order antiderivative antialiasing of tanh(g x) / g, which is unity gain
                // for small signals and rounds off the peaks.
                let g = self.drive;
                for c in 0..2 {
                    let dx = x[c] - self.previous[c];
                    let f = ln_cosh(g * x[c]) / (g * g);
                    let y = if dx.abs() < 1.0e-7 { libm::tanh(g * 0.5 * (x[c] + self.previous[c])) / g } else { (f - self.previous_antiderivative[c]) / dx };
                    self.previous[c] = x[c];
                    self.previous_antiderivative[c] = f;
                    x[c] = y;
                }
            } else {
                self.previous = [0.0; 2];
                self.previous_antiderivative = [0.0; 2];
            }
            let level = self.output.next() as f64;
            for c in 0..2 {
                let y = (x[c] * level) as f32;
                io.output[c][n] = y;
                self.output_peak.track(y);
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::ESS_REDUCTION] = core::mem::replace(&mut self.ess_deepest, 0.0);
        r[reading::GATE_GAIN] = core::mem::replace(&mut self.gate_deepest, 0.0);
        r[reading::LEVEL_GAIN] = core::mem::replace(&mut self.level_deepest, 0.0);
        r[reading::OUTPUT_PEAK] = self.output_peak.take();
        r[reading::PLOSIVE_AMOUNT] = core::mem::replace(&mut self.plosive_most, 0.0);
    }
}

jig_dsp::export_plugin!(JigVoc);
