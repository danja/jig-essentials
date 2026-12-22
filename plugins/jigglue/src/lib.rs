// plugins/jigglue/src/lib.rs
//
// JigGlue: a stereo-linked bus compressor. The key (the sidechain when one is
// connected, else the main input) goes through an optional high-pass, then the
// louder channel's level sets one gain for both channels. The gain comes from
// a fixed soft-knee curve, and is smoothed at a stepped attack and either a
// stepped release or AutoRelease. design.md is the plan.
//
// Ports come from plugin.js through src/params.rs; export_plugin! makes the
// jig:Abi1 exports.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{db_to_gain, level_db, AutoRelease, GainComputer, GainSmoother, Io, Key, KeyHighPass, Mix, Output, Peak, Plugin, Smoother, StereoFrame, SMOOTH_MS};
use params::{param, reading, PORTS};

const RATIOS: [f32; 3] = [2.0, 4.0, 10.0];
const ATTACKS_MS: [f32; 6] = [0.1, 0.3, 1.0, 3.0, 10.0, 30.0];
const RELEASES_MS: [f32; 5] = [100.0, 300.0, 600.0, 1200.0, 0.0];
const KEY_HIGH_PASS_HZ: [f64; 5] = [0.0, 60.0, 90.0, 120.0, 150.0];
/// The last release step.
const AUTO: usize = 4;
const KNEE_DB: f32 = 6.0;
/// Snapshots of gain reduction kept for the editor, oldest first.
const HISTORY: usize = 24;

struct JigGlue {
    rate: f32,
    computer: GainComputer,
    attack: usize,
    release: usize,
    fixed: GainSmoother,
    auto: AutoRelease,
    // 0 for the stepped release, 1 for Auto, so changing it glides.
    use_auto: Smoother,
    makeup: Smoother,
    key: Key,
    frame: StereoFrame,
    key_filter: KeyHighPass,
    mix: Mix,
    output: Output,
    deepest: f32,
    history: [f32; HISTORY],
    input_peak: Peak,
    output_peak: Peak,
}

impl JigGlue {
    fn retime(&mut self) {
        let attack = ATTACKS_MS[self.attack];
        self.fixed.set_times(self.rate, attack, RELEASES_MS[self.release.min(AUTO - 1)]);
        self.auto.set_times(self.rate, attack);
        self.use_auto.set_target(if self.release == AUTO { 1.0 } else { 0.0 });
    }
}

// Safety: numbers, Smoothers and smoothers that are valid as zeros; a zero
// GainComputer is not unity, so init sets it, and KeyHighPass needs its init.
unsafe impl Plugin for JigGlue {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.computer = GainComputer { knee: KNEE_DB, ratio: RATIOS[0], threshold: PORTS[param::THRESHOLD as usize][0], ..GainComputer::unity() };
        self.key_filter.init();
        self.deepest = 0.0;
        self.attack = PORTS[param::ATTACK as usize][0] as usize;
        self.release = PORTS[param::RELEASE as usize][0] as usize;
        for s in [&mut self.use_auto, &mut self.makeup] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.mix.init(rate, PORTS[param::MIX as usize][0]);
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, PORTS[i][0]);
        }
        self.use_auto.reset(self.use_auto.target());
        self.makeup.reset(self.makeup.target());
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        // Choices are read by truncation everywhere, so a value a hair under a
        // step must not fall to the one below.
        let step = libm::roundf(value) as usize;
        match index {
            param::THRESHOLD => self.computer.threshold = value,
            param::RATIO => self.computer.ratio = RATIOS[step.min(2)],
            param::ATTACK => {
                self.attack = step.min(5);
                self.retime();
            }
            param::RELEASE => {
                self.release = step.min(AUTO);
                self.retime();
            }
            param::KEY_HPF => self.key_filter.set(self.rate as f64, KEY_HIGH_PASS_HZ[step.min(4)]),
            param::MAKEUP => self.makeup.set_target(value),
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_key_connected(&mut self, active: bool) {
        if self.key.set_connected(active) {
            self.key_filter.reset();
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            self.input_peak.track(x[0]);
            self.input_peak.track(x[1]);

            let main = [x[0] as f64, x[1] as f64];
            let key = self.key.select(io, n, &self.frame, main);
            let key = self.key_filter.process(key);
            // One level for both channels: the louder sets the gain.
            let level = level_db(libm::fabs(key[0]).max(libm::fabs(key[1])) as f32);
            let parts = self.computer.gain_parts(level);

            let (fixed, auto) = (self.fixed.process(parts), self.auto.process(parts));
            let w = self.use_auto.next();
            let reduction = fixed + (auto - fixed) * w;
            self.deepest = self.deepest.min(reduction);
            let gain = db_to_gain(reduction + self.makeup.next()) as f64;

            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                let y = Mix::blend(main[c] * gain, main[c], mix) * level;
                self.output_peak.track(y as f32);
                io.output[c][n] = y as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::REDUCTION] = self.deepest;
        // The next interval starts from where the gain is now.
        let now = self.fixed.value() + (self.auto.value() - self.fixed.value()) * self.use_auto.value();
        self.deepest = now.min(0.0);
        r[reading::INPUT_PEAK] = self.input_peak.take();
        r[reading::OUTPUT_PEAK] = self.output_peak.take();
        for i in 1..HISTORY {
            self.history[i - 1] = self.history[i];
        }
        self.history[HISTORY - 1] = r[reading::REDUCTION];
        let start = reading::OUTPUT_PEAK + 1;
        if r.len() >= start + HISTORY {
            r[start..start + HISTORY].copy_from_slice(&self.history);
        }
    }
}

jig_dsp::export_plugin!(JigGlue);
