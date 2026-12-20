// plugins/jiggate/src/lib.rs
//
// JigGate: a gate and expander. The key (the sidechain when connected, else
// the main input) goes through the key filter and an RMS detector; one level
// serves both channels. A gate opens above the threshold and closes after the
// hold, below threshold minus hysteresis (GateState); an expander gives a
// gain from the lower stage of the static curve. Either way the gain is
// smoothed (GainSmoother) and applied to the input delayed by the lookahead.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{db_to_gain, CrossfadeDelay, GainComputer, GainSmoother, GateState, Io, Key, KeyFilter, Lower, Output, Plugin, Rms, Smoother, StereoFrame, SMOOTH_MS};
use params::{param, reading, PORTS};

/// Room for 10 ms at 192 kHz.
const DELAY: usize = 2048;
/// The detector's averaging time: fast enough to open on a transient.
const DETECTOR_MS: f32 = 3.0;
const RATIOS: [f32; 2] = [2.0, 4.0];

struct JigGate {
    rate: f32,
    mode: usize,
    threshold: f32,
    hysteresis: f32,
    range: f32,
    attack: f32,
    release: f32,
    hold: usize,
    lookahead: usize,
    computer: GainComputer,
    state: GateState,
    smoother: GainSmoother,
    detector: Rms,
    key: Key,
    frame: StereoFrame,
    filter: KeyFilter,
    high_hz: f64,
    low_hz: f64,
    listen: Smoother,
    delay: [CrossfadeDelay<DELAY>; 2],
    output: Output,
    key_peak: f32,
    deepest: f32,
}

impl JigGate {
    fn refilter(&mut self) {
        self.filter.set(self.rate as f64, if self.high_hz > 20.0 { self.high_hz } else { 0.0 }, self.low_hz, 20000.0);
    }

    fn expander(&mut self) {
        self.computer = GainComputer {
            lower_threshold: self.threshold,
            lower_ratio: RATIOS[self.mode.saturating_sub(1).min(1)],
            lower: Lower::Expand,
            ..GainComputer::unity()
        };
    }
}

// Safety: numbers, bools and structures valid as zeros, with the exceptions
// init rebuilds: GainComputer (zero is not unity) and KeyFilter.
unsafe impl Plugin for JigGate {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.computer = GainComputer::unity();
        self.filter.init();
        self.detector.set_time(rate, DETECTOR_MS);
        self.listen.set_time(rate, SMOOTH_MS);
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        for d in &mut self.delay {
            d.set_fade((0.005 * rate) as usize);
            d.reset(0);
        }
        self.deepest = 0.0;
        self.attack = PORTS[param::ATTACK as usize][0];
        self.release = PORTS[param::RELEASE as usize][0];
        self.high_hz = 20.0;
        self.low_hz = 20000.0;
        for i in 0..param::COUNT {
            self.set_param(i as u32, PORTS[i][0]);
        }
        self.listen.reset(self.listen.target());
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        match index {
            param::MODE => {
                self.mode = libm::roundf(value) as usize;
                self.expander();
            }
            param::THRESHOLD => {
                self.threshold = value;
                self.expander();
            }
            param::HYSTERESIS => self.hysteresis = value,
            param::RANGE => self.range = value,
            param::ATTACK => {
                self.attack = value;
                self.smoother.set_times(self.rate, self.attack, self.release);
            }
            param::RELEASE => {
                self.release = value;
                self.smoother.set_times(self.rate, self.attack, self.release);
            }
            param::HOLD => self.hold = (value * 0.001 * self.rate) as usize,
            param::LOOKAHEAD => {
                self.lookahead = (value * 0.001 * self.rate) as usize;
                for d in &mut self.delay {
                    d.set_delay(self.lookahead);
                }
            }
            param::KEY_HPF => {
                self.high_hz = value as f64;
                self.refilter();
            }
            param::KEY_LPF => {
                self.low_hz = value as f64;
                self.refilter();
            }
            param::KEY_LISTEN => self.listen.set_target(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_key_connected(&mut self, active: bool) {
        if self.key.set_connected(active) {
            self.filter.reset();
            self.detector.reset();
        }
    }

    fn latency(&self) -> u32 {
        self.lookahead.min(DELAY - 1) as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            let main = [x[0] as f64, x[1] as f64];
            let key = self.key.select(io, n, &self.frame, main);
            let key = self.filter.process(key);
            let square = (key[0] * key[0]).max(key[1] * key[1]);
            let level = self.detector.push_square(square);
            self.key_peak = self.key_peak.max(libm::fabs(key[0]).max(libm::fabs(key[1])) as f32);

            let target = if self.mode == 0 {
                if self.state.update(level, self.threshold, self.hysteresis, self.hold) { 0.0 } else { -self.range }
            } else {
                self.computer.gain_parts(level).1.max(-self.range)
            };
            // The gate's gain is the "rising" part: the smoother opens at once
            // (then at the attack rate) and lets go at the release rate.
            let gain_db = self.smoother.process((0.0, target));
            self.deepest = self.deepest.min(gain_db);
            let gain = if gain_db == 0.0 { 1.0 } else { db_to_gain(gain_db) as f64 };

            let (listen, level) = (self.listen.next(), self.output.next() as f64);
            for c in 0..2 {
                let heard = self.delay[c].process(x[c]) as f64 * gain;
                let y = if listen > 0.0 { heard + (key[c] - heard) * listen as f64 } else { heard };
                io.output[c][n] = (y * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::KEY_LEVEL] = self.key_peak;
        r[reading::REDUCTION] = self.deepest;
        self.key_peak = 0.0;
        self.deepest = self.smoother.value().min(0.0);
    }
}

jig_dsp::export_plugin!(JigGate);
