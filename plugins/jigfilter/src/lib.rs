// plugins/jigfilter/src/lib.rs
//
// JigFilter: a ladder or a state variable filter whose cutoff is moved, every
// sample, by an envelope follower on the input and an LFO that is either free
// or locked to the transport's beat. The filter runs oversampled; the
// coefficients are made once per base-rate sample from the cutoff then. Every
// path is delayed to the same latency, so Mix stays aligned and changing
// Oversampling moves nothing. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::plugin::Transport;
use jig_dsp::{db_to_gain, lfo, CrossfadeDelay, Io, Ladder, Mix, Oversampler, Output, Plugin, Smoother, Svf, SMOOTH_MS};
use params::{param, reading};

/// The oversampler's delay at 8x, in samples; shorter settings are padded to it.
const WORST: usize = 39;
const PAD: usize = 64;
/// One LFO cycle in beats (quarter notes), in the order of the Length choices.
const LFO_BEATS: [f64; 9] = [32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.25, 0.125];
const DEFAULT_BEATS_PER_SECOND: f64 = 2.0;
// Named so ui/curves.js, which draws the response, can be checked against them.
/// The ladder's feedback at 100%: past the 4 at which it rings by itself.
pub const LADDER_K_MAX: f64 = 4.4;
/// The SVF's Q at 0% Resonance, a Butterworth section.
pub const SVF_Q_MIN: f64 = 0.70710678;
/// The SVF's Q rises by this factor from 0% to 100% Resonance, exponentially.
pub const SVF_Q_SPAN: f64 = 40.0;

struct JigFilter {
    rate: f32,
    ladder: bool,
    kind: usize,
    two_sections: bool,
    cutoff: Smoother,
    resonance: f64,
    drive: f64,
    env_amount: f32,
    env_attack: f32,
    env_release: f32,
    env_attack_coeff: f32,
    env_release_coeff: f32,
    env: f32,
    lfo_depth: f32,
    synced: bool,
    rate_hz: f64,
    length: usize,
    shape: usize,
    transport: Transport,
    free_cycles: f64,
    beat: f64,
    factor: usize,
    oversampler: [Oversampler; 2],
    ladders: [Ladder; 2],
    svf: [[Svf; 2]; 2],
    pad: [CrossfadeDelay<PAD>; 2],
    dry: [CrossfadeDelay<PAD>; 2],
    mix: Mix,
    output: Output,
    shown: f32,
}

impl JigFilter {
    fn pad(&mut self) {
        let latency = libm::round(self.oversampler[0].latency()) as usize;
        for p in &mut self.pad {
            p.set_delay(WORST - latency.min(WORST));
        }
    }

    fn retime_envelope(&mut self) {
        self.env_attack_coeff = libm::exp(-1.0 / (self.env_attack as f64 * 0.001 * self.rate as f64)) as f32;
        self.env_release_coeff = libm::exp(-1.0 / (self.env_release as f64 * 0.001 * self.rate as f64)) as f32;
    }

    /// The LFO's value for the sample `n` frames into the block.
    fn lfo_value(&mut self, n: usize) -> f64 {
        if self.synced {
            let bps = self.beats_per_second();
            let position = if self.transport.playing {
                self.transport.beat + n as f64 * self.transport.beats_per_frame
            } else {
                self.beat += bps / self.rate as f64;
                self.beat
            };
            let (phase, cycle) = lfo::at(position / LFO_BEATS[self.length.min(8)]);
            lfo::value(self.shape, phase, cycle)
        } else {
            self.free_cycles += self.rate_hz / self.rate as f64;
            let (phase, cycle) = lfo::at(self.free_cycles);
            lfo::value(self.shape, phase, cycle)
        }
    }

    fn beats_per_second(&self) -> f64 {
        if self.transport.beats_per_frame > 0.0 { self.transport.beats_per_frame * self.rate as f64 } else { DEFAULT_BEATS_PER_SECOND }
    }
}

// Safety: numbers and structures valid as zeros; Mode-like fields are bools and
// indices. The oversamplers and delays are rebuilt in init.
unsafe impl Plugin for JigFilter {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.oversampler = [Oversampler::new(), Oversampler::new()];
        self.cutoff.set_time(rate, SMOOTH_MS);
        for c in 0..2 {
            self.pad[c].set_fade((0.005 * rate) as usize);
            self.dry[c].set_fade((0.005 * rate) as usize);
            self.dry[c].reset(WORST);
            self.pad[c].reset(WORST);
        }
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        self.factor = 0;
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        self.cutoff.reset(self.cutoff.target());
        let latency = libm::round(self.oversampler[0].latency()) as usize;
        for p in &mut self.pad {
            p.reset(WORST - latency.min(WORST));
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::MODEL => self.ladder = value < 0.5,
            param::TYPE => self.kind = libm::roundf(value) as usize,
            param::SLOPE => self.two_sections = value >= 0.5,
            param::CUTOFF => self.cutoff.set_target(value),
            param::RESONANCE => self.resonance = value as f64 / 100.0,
            // Drive 0 dB leaves the input alone; the saturation grows with it.
            param::DRIVE => self.drive = if value <= 0.0 { 0.0 } else { db_to_gain(value) as f64 - 1.0 },
            param::ENV_AMOUNT => self.env_amount = value,
            param::ENV_ATTACK => {
                self.env_attack = value;
                self.retime_envelope();
            }
            param::ENV_RELEASE => {
                self.env_release = value;
                self.retime_envelope();
            }
            param::LFO_DEPTH => self.lfo_depth = value,
            param::SYNC => self.synced = value >= 0.5,
            param::RATE_HZ => self.rate_hz = value as f64,
            param::RATE_BEATS => self.length = libm::roundf(value) as usize,
            param::LFO_SHAPE => self.shape = libm::roundf(value) as usize,
            param::OVERSAMPLING => {
                let factor = [1, 2, 4, 8][libm::roundf(value) as usize];
                if factor != self.factor {
                    self.factor = factor;
                    for c in 0..2 {
                        self.oversampler[c].set_factor(factor);
                        self.ladders[c].reset();
                        for s in 0..2 {
                            self.svf[c][s].reset();
                        }
                    }
                    self.pad();
                }
            }
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        self.transport = *transport;
    }

    fn latency(&self) -> u32 {
        WORST as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let nyquist_cap = 0.45 * self.rate as f64;
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];

            // The envelope of the input, 0 at -40 dBFS and 1 at 0 dBFS.
            let loud = libm::fabsf(x[0]).max(libm::fabsf(x[1]));
            let k = if loud > self.env { self.env_attack_coeff } else { self.env_release_coeff };
            self.env = loud + (self.env - loud) * k;
            let level = ((20.0 * libm::log10(self.env.max(1.0e-6) as f64) as f32 + 40.0) / 40.0).clamp(0.0, 1.0);
            let octaves = self.env_amount as f64 * level as f64 + self.lfo_depth as f64 * self.lfo_value(n);
            let cutoff = (self.cutoff.next() as f64 * libm::exp(octaves * core::f64::consts::LN_2)).clamp(20.0, 20000.0).min(nyquist_cap);
            self.shown = cutoff as f32;

            let fs = self.rate as f64 * self.factor as f64;
            let g = libm::tan(core::f64::consts::PI * cutoff / fs);
            let drive = self.drive;
            let ladder = self.ladder;
            let (kind, sections) = (self.kind, if self.two_sections { 2 } else { 1 });
            let q = SVF_Q_MIN * libm::pow(SVF_Q_SPAN, self.resonance);
            let k_ladder = LADDER_K_MAX * self.resonance;
            for c in 0..2 {
                if ladder {
                    self.ladders[c].set(g, k_ladder);
                } else {
                    // The second section, in a 24 dB/oct slope, is a plain Butterworth.
                    self.svf[c][0].set(g, 0.5 / q);
                    self.svf[c][1].set(g, core::f64::consts::FRAC_1_SQRT_2);
                }
            }
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                let padded = self.pad[c].process(x[c]);
                let ladders = &mut self.ladders[c];
                let svf = &mut self.svf[c];
                let wet = self.oversampler[c].process(padded, |s| {
                    if ladder {
                        ladders.process(s, drive)
                    } else {
                        let s = if drive < 1.0e-3 { s } else { libm::tanh(drive * s) / drive };
                        let mut v = s;
                        for (i, stage) in svf.iter_mut().take(sections).enumerate() {
                            let o = stage.process(v);
                            v = match kind {
                                1 => o.high,
                                // Each section's raw band peaks at its own Q: bring it to unity.
                                2 => o.band / if i == 0 { q } else { core::f64::consts::FRAC_1_SQRT_2 },
                                3 => o.high + o.low,
                                _ => o.low,
                            };
                        }
                        v
                    }
                });
                let dry = self.dry[c].process(x[c]);
                io.output[c][n] = (Mix::blend(wet as f64, dry as f64, mix) * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::CUTOFF] = self.shown;
    }
}

jig_dsp::export_plugin!(JigFilter);
