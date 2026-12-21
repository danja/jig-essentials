// plugins/jigcomp/src/lib.rs
//
// JigComp: a compressor of one to four bands, with a lower stage per band
// that expands or compresses upwards.
//
// Per sample: Mid/Side encoding if asked; the main input and the key (the
// sidechain when one is connected, otherwise the main input) are each split
// by an allpass-compensated LR4 crossover (jig-dsp Crossover), so the bands
// sum to an allpass. Each band's key is read as a level in dB, linked across
// the two channels by the link amount, turned into a gain by the band's
// static curve (GainComputer) and smoothed (GainSmoother). The dry signal for
// Mix is the same bands summed without gain, so a parallel blend is in phase
// with the compressed one. Lookahead delays the main signal before splitting it.
// The key filter runs on undelayed input, before the detector crossover.
//
// Ports and readings come from plugin.js through src/params.rs;
// export_plugin! makes the jig:Abi1 exports.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;

use jig_dsp::{
    db_to_gain, level_db, CrossfadeDelay, Crossover, GainComputer, GainSmoother, Io, Key,
    KeyFilter, Link, Lower, Mix, Output, Peak, Plugin, Smoother, StereoFrame, BLOCK, SMOOTH_MS,
};
use params::{param, reading, PORTS};

const BANDS: usize = 4;
const DELAY: usize = 4096; // 10 ms through 384 kHz.
const KEY_HPF: [f64; 5] = [0.0, 60.0, 120.0, 240.0, 480.0];
const KEY_LPF: [f64; 5] = [20000.0, 8000.0, 4000.0, 2000.0, 1000.0];
/// Crossover frequencies glide over about this long, a block at a time.
const CROSSOVER_GLIDE_MS: f32 = 30.0;
/// Each crossover is kept at least this factor above the one below.
const CROSSOVER_GAP: f32 = 1.25;

/// Offsets within a band's run of ports, from plugin.js's BAND order.
mod band {
    use super::param;
    pub const STRIDE: u32 = param::B2_THRESHOLD - param::B1_THRESHOLD;
    pub const THRESHOLD: u32 = 0;
    pub const RATIO: u32 = param::B1_RATIO - param::B1_THRESHOLD;
    pub const KNEE: u32 = param::B1_KNEE - param::B1_THRESHOLD;
    pub const ATTACK: u32 = param::B1_ATTACK - param::B1_THRESHOLD;
    pub const RELEASE: u32 = param::B1_RELEASE - param::B1_THRESHOLD;
    pub const MAKEUP: u32 = param::B1_MAKEUP - param::B1_THRESHOLD;
    pub const LOWER_MODE: u32 = param::B1_LOWER_MODE - param::B1_THRESHOLD;
    pub const LOWER_THRESHOLD: u32 = param::B1_LOWER_THRESHOLD - param::B1_THRESHOLD;
    pub const LOWER_RATIO: u32 = param::B1_LOWER_RATIO - param::B1_THRESHOLD;
}

/// Offsets within a band's run of readings: band k's start at
/// B1_LEAST_GAIN + k * PER_BAND.
mod slot {
    use super::reading;
    pub const PER_BAND: usize = reading::B2_LEAST_GAIN - reading::B1_LEAST_GAIN;
    pub const LEAST_GAIN: usize = 0;
    pub const MOST_GAIN: usize = reading::B1_MOST_GAIN - reading::B1_LEAST_GAIN;
    pub const LEVEL: usize = reading::B1_LEVEL - reading::B1_LEAST_GAIN;
}

struct Comp {
    rate: f32,
    values: [f32; param::COUNT],
    bands: usize,
    crossover_target: [f32; 3],
    crossover_now: [f32; 3],
    crossover_glide: f32,
    crossovers_dirty: bool,
    // 0 and 1: main; 2 and 3: key.
    split: [Crossover; 4],
    computer: [GainComputer; BANDS],
    smoother: [[GainSmoother; 2]; BANDS],
    makeup: [Smoother; BANDS],
    mix: Mix,
    output: Output,
    link: Link,
    frame: StereoFrame,
    key: Key,
    key_filter: KeyFilter,
    delay: [CrossfadeDelay<DELAY>; 2],
    started: bool,
    least_gain: [f32; BANDS],
    most_gain: [f32; BANDS],
    level: [f32; BANDS],
    input_peak: Peak,
    output_peak: Peak,
}


impl Comp {
    fn value(&self, index: u32) -> f32 {
        self.values[index as usize]
    }

    fn apply(&mut self, index: u32, value: f32) {
        match index {
            param::BANDS => {
                self.bands = (libm::roundf(value) as usize).clamp(1, BANDS);
                self.crossovers_dirty = true;
            }
            param::CROSSOVER_LOW | param::CROSSOVER_MID | param::CROSSOVER_HIGH => {
                // Each above the one below, so the tree stays in order.
                let low = self.value(param::CROSSOVER_LOW).clamp(20.0, 2000.0);
                let mid = self.value(param::CROSSOVER_MID).clamp(200.0, 8000.0).max(low * CROSSOVER_GAP);
                let high = self.value(param::CROSSOVER_HIGH).clamp(1000.0, 18000.0).max(mid * CROSSOVER_GAP);
                self.crossover_target = [low, mid, high];
                self.crossovers_dirty = true;
            }
            param::LINK => self.link.set(value),
            param::STEREO_MODE => {
                if self.frame.set(value) {
                    for s in self.split.iter_mut() {
                        s.reset();
                    }
                    self.key_filter.reset();
                }
            }
            param::LOOKAHEAD => {
                let frames = libm::roundf(value * 0.001 * self.rate) as usize;
                for delay in &mut self.delay {
                    if self.started {
                        delay.set_delay(frames);
                    } else if delay.current_delay() != frames.min(delay.capacity()) {
                        delay.reset(frames);
                    }
                }
            }
            param::KEY_HPF | param::KEY_LPF => {
                let high = KEY_HPF[libm::roundf(self.value(param::KEY_HPF)) as usize];
                let low = KEY_LPF[libm::roundf(self.value(param::KEY_LPF)) as usize];
                self.key_filter.set(self.rate as f64, high, low, KEY_LPF[0]);
            }
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ if index >= param::B1_THRESHOLD && index < param::B1_THRESHOLD + band::STRIDE * BANDS as u32 => {
                let k = ((index - param::B1_THRESHOLD) / band::STRIDE) as usize;
                self.apply_band(k);
            }
            _ => {}
        }
    }

    fn apply_band(&mut self, k: usize) {
        let base = param::B1_THRESHOLD + band::STRIDE * k as u32;
        let v = |offset: u32| self.values[(base + offset) as usize];
        self.computer[k] = GainComputer {
            threshold: v(band::THRESHOLD).clamp(-60.0, 0.0),
            ratio: v(band::RATIO).clamp(1.0, 20.0),
            knee: v(band::KNEE).clamp(0.0, 24.0),
            lower_threshold: v(band::LOWER_THRESHOLD).clamp(-80.0, 0.0),
            lower_ratio: v(band::LOWER_RATIO).clamp(1.0, 8.0),
            lower: match libm::roundf(v(band::LOWER_MODE)) as i32 {
                1 => Lower::Expand,
                2 => Lower::Upward,
                _ => Lower::Off,
            },
        };
        let (attack, release) = (v(band::ATTACK).clamp(0.1, 200.0), v(band::RELEASE).clamp(5.0, 2000.0));
        for s in self.smoother[k].iter_mut() {
            s.set_times(self.rate, attack, release);
        }
        self.makeup[k].set_target(v(band::MAKEUP).clamp(-12.0, 24.0));
    }

    /// Move the crossover frequencies a block's worth towards their targets,
    /// in log frequency, and redesign the filters when they move.
    fn update_crossovers(&mut self) {
        if !self.crossovers_dirty {
            return;
        }
        let mut settled = true;
        for j in 0..3 {
            let (now, target) = (self.crossover_now[j], self.crossover_target[j]);
            let next = now * libm::powf(target / now, self.crossover_glide);
            self.crossover_now[j] = if libm::fabsf(next / target - 1.0) < 1.0e-4 { target } else { next };
            settled &= self.crossover_now[j] == target;
        }
        let hz = [self.crossover_now[0] as f64, self.crossover_now[1] as f64, self.crossover_now[2] as f64];
        for s in self.split.iter_mut() {
            s.set(self.rate as f64, self.bands, hz);
        }
        self.crossovers_dirty = !settled;
    }

}

// Safety: numbers, bools, Smoothers, GainSmoothers, and Lower (first variant
// Off). A zero Crossover's compensation filters are not identity and a zero
// GainComputer is not unity, so init rebuilds both before anything runs.
unsafe impl Plugin for Comp {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.key_filter.init();
        for delay in &mut self.delay {
            delay.set_fade((0.005 * rate) as usize);
        }
        self.split = [Crossover::new(), Crossover::new(), Crossover::new(), Crossover::new()];
        self.computer = [GainComputer::unity(); BANDS];
        self.level = [-120.0; BANDS];
        for s in self.makeup.iter_mut() {
            s.set_time(rate, SMOOTH_MS);
        }
        self.crossover_glide = 1.0 - libm::expf(-(BLOCK as f32) / (CROSSOVER_GLIDE_MS * 0.001 * rate));
        for i in 0..param::COUNT {
            self.values[i] = PORTS[i][0];
        }
        for i in 0..param::COUNT {
            self.apply(i as u32, PORTS[i][0]);
        }
        // Start at the defaults rather than gliding to them.
        for s in self.makeup.iter_mut() {
            s.reset(s.target());
        }
        self.mix.init(rate, PORTS[param::MIX as usize][0]);
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        self.crossover_now = self.crossover_target;
        self.crossovers_dirty = true;
        self.update_crossovers();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i < param::COUNT {
            let value = value.clamp(PORTS[i][1], PORTS[i][2]);
            self.values[i] = value;
            self.apply(index, value);
        }
    }

    /// A key connected to the sidechain input drives the gain; otherwise the
    /// main input does.
    fn set_key_connected(&mut self, active: bool) {
        if self.key.set_connected(active) {
            self.key_filter.reset();
            self.split[2].reset();
            self.split[3].reset();
        }
    }

    fn latency(&self) -> u32 {
        self.delay[0].current_delay() as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.update_crossovers();
        let bands = self.bands;
        self.started |= frames > 0;
        let mut latency = self.latency();
        for n in 0..frames {
            let input = [io.input[0][n], io.input[1][n]].map(|x| if x.is_finite() { x } else { 0.0 });
            self.input_peak.track(input[0]);
            self.input_peak.track(input[1]);
            let main = self.frame.encode(input.map(f64::from));
            let key = self.key.select(io, n, &self.frame, main);
            let key = self.key_filter.process(key.map(|x| if x.is_finite() { x } else { 0.0 }));
            let band_key = [self.split[2].process(key[0]), self.split[3].process(key[1])];

            let delayed = self.frame.encode([
                self.delay[0].process(input[0]) as f64,
                self.delay[1].process(input[1]) as f64,
            ]);
            if self.latency() != latency {
                latency = self.latency();
                io.latency_offset = (n + 1) as u32;
            }
            let band_main = [self.split[0].process(delayed[0]), self.split[1].process(delayed[1])];

            let mix = self.mix.next();
            let mut wet = [0.0f64; 2];
            let mut dry = [0.0f64; 2];
            for k in 0..bands {
                let levels = [level_db(band_key[0][k] as f32), level_db(band_key[1][k] as f32)];
                let linked = levels[0].max(levels[1]);
                self.level[k] = self.level[k].max(linked);
                let makeup = self.makeup[k].next();
                for c in 0..2 {
                    let detected = self.link.apply(levels[c], linked);
                    let gain_db = self.smoother[k][c].process(self.computer[k].gain_parts(detected)) + makeup;
                    self.least_gain[k] = self.least_gain[k].min(gain_db);
                    self.most_gain[k] = self.most_gain[k].max(gain_db);
                    let x = band_main[c][k];
                    wet[c] += x * db_to_gain(gain_db) as f64;
                    dry[c] += x;
                }
            }

            let gain = self.output.next() as f64;
            let y = self.frame.decode([Mix::blend(wet[0], dry[0], mix) * gain, Mix::blend(wet[1], dry[1], mix) * gain]);
            for c in 0..2 {
                let v = y[c] as f32;
                self.output_peak.track(v);
                io.output[c][n] = v;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        for k in 0..BANDS {
            let at = reading::B1_LEAST_GAIN + k * slot::PER_BAND;
            r[at + slot::LEAST_GAIN] = self.least_gain[k];
            r[at + slot::MOST_GAIN] = self.most_gain[k];
            r[at + slot::LEVEL] = self.level[k];
            // Start the next interval from where the gain is now.
            let now = 0.5 * (self.smoother[k][0].value() + self.smoother[k][1].value()) + self.makeup[k].value();
            self.least_gain[k] = now;
            self.most_gain[k] = now;
            self.level[k] = -120.0;
        }
        r[reading::INPUT_PEAK] = self.input_peak.take();
        r[reading::OUTPUT_PEAK] = self.output_peak.take();
        r[reading::SIDECHAIN] = if self.key.is_connected() { 1.0 } else { 0.0 };
    }
}

jig_dsp::export_plugin!(Comp);

#[cfg(test)]
mod tests;
