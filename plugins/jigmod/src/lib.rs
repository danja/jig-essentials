// plugins/jigmod/src/lib.rs
//
// JigMod: five effects from one LFO. The LFO is a function of position in
// cycles, taken from the transport's beat (Sync on Beat) or accumulated (Free),
// so a synced one repeats identically on every pass. Chorus and flanger read
// modulated taps of a delay line; the phaser is a cascade of first-order
// allpasses with a swept corner; tremolo and auto-pan are gains.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::plugin::Transport;
use jig_dsp::{lfo, FractionalDelay, Io, Mix, Output, Plugin, Smoother, SMOOTH_MS};
use params::{param, reading};

/// 8192 samples: 85 ms at 96 kHz, enough for 30 ms of centre delay and its sweep at 48 kHz.
const LINE: usize = 16384;
const LFO_BEATS: [f64; 9] = [32.0, 16.0, 8.0, 4.0, 2.0, 1.0, 0.5, 0.25, 0.125];
const DEFAULT_BEATS_PER_SECOND: f64 = 2.0;
const STAGES: [usize; 5] = [2, 4, 6, 8, 12];
const MAX_STAGES: usize = 12;
/// A chorus or flanger delay moves by up to this fraction of its centre at full depth.
const SWEEP: f64 = 0.8;
/// The phaser's corner sweeps three octaves each way about this at full depth.
const PHASER_CENTRE_HZ: f64 = 600.0;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Chorus,
    Flanger,
    Phaser,
    Tremolo,
    AutoPan,
}

struct JigMod {
    rate: f32,
    mode: Mode,
    synced: bool,
    rate_hz: f64,
    length: usize,
    shape: usize,
    spread: f64,
    voices: usize,
    stages: usize,
    depth: Smoother,
    delay_ms: Smoother,
    feedback: Smoother,
    transport: Transport,
    free_cycles: f64,
    beat: f64,
    line: [FractionalDelay<LINE>; 2],
    previous: [f64; 2],
    allpass: [[f64; MAX_STAGES]; 2],
    mix: Mix,
    output: Output,
    shown: f32,
    // Where in the cycle `shown` was taken, 0 to 1, for the editor's playhead.
    shown_phase: f32,
}

impl JigMod {
    fn beats_per_second(&self) -> f64 {
        if self.transport.beats_per_frame > 0.0 { self.transport.beats_per_frame * self.rate as f64 } else { DEFAULT_BEATS_PER_SECOND }
    }

    /// The LFO position in cycles for the sample `n` frames into the block.
    fn position(&mut self, n: usize) -> f64 {
        if self.synced {
            let beat = if self.transport.playing {
                self.transport.beat + n as f64 * self.transport.beats_per_frame
            } else {
                self.beat += self.beats_per_second() / self.rate as f64;
                self.beat
            };
            beat / LFO_BEATS[self.length.min(8)]
        } else {
            self.free_cycles += self.rate_hz / self.rate as f64;
            self.free_cycles
        }
    }

    fn lfo(&self, position: f64, offset: f64) -> f64 {
        let (phase, cycle) = lfo::at(position + offset);
        lfo::value(self.shape, phase, cycle)
    }
}

// Safety: numbers, Smoothers, lines, Mode (first variant zero).
unsafe impl Plugin for JigMod {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.mode = Mode::Chorus;
        self.voices = 2;
        self.stages = 4;
        for s in [&mut self.depth, &mut self.delay_ms, &mut self.feedback] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        for s in [&mut self.depth, &mut self.delay_ms, &mut self.feedback] {
            s.reset(s.target());
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        let step = libm::roundf(value) as usize;
        match index {
            param::MODE => {
                self.mode = match step {
                    1 => Mode::Flanger,
                    2 => Mode::Phaser,
                    3 => Mode::Tremolo,
                    4 => Mode::AutoPan,
                    _ => Mode::Chorus,
                };
                // A different effect starts clean, not on another's feedback.
                self.previous = [0.0; 2];
                self.allpass = [[0.0; MAX_STAGES]; 2];
            }
            param::SYNC => self.synced = value >= 0.5,
            param::RATE_HZ => self.rate_hz = value as f64,
            param::RATE_BEATS => self.length = step,
            param::DEPTH => self.depth.set_target(value / 100.0),
            param::SHAPE => self.shape = step,
            param::SPREAD => self.spread = value as f64 / 360.0,
            param::DELAY => self.delay_ms.set_target(value),
            param::VOICES => self.voices = step.clamp(1, 4),
            param::FEEDBACK => self.feedback.set_target(value / 100.0),
            param::STAGES => self.stages = STAGES[step.min(4)],
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        self.transport = *transport;
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let fs = self.rate as f64;
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] as f64 } else { 0.0 }, if x[1].is_finite() { x[1] as f64 } else { 0.0 }];
            let (depth, centre_ms, feedback) = (self.depth.next() as f64, self.delay_ms.next() as f64, self.feedback.next() as f64);
            let position = self.position(n);
            self.shown = self.lfo(position, 0.0) as f32;
            self.shown_phase = lfo::at(position).0 as f32;
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            let mut y = [0.0f64; 2];
            match self.mode {
                Mode::Chorus | Mode::Flanger => {
                    let voices = if self.mode == Mode::Chorus { self.voices } else { 1 };
                    for c in 0..2 {
                        let side = c as f64 * self.spread;
                        let centre = centre_ms * 0.001 * fs;
                        let mut wet = 0.0;
                        for v in 0..voices {
                            let wander = self.lfo(position, side + v as f64 / voices as f64);
                            let samples = (centre * (1.0 + SWEEP * depth * wander)).max(2.0);
                            wet += self.line[c].read(samples as f32 - 1.0) as f64;
                        }
                        wet /= voices as f64;
                        let fed = if self.mode == Mode::Flanger { x[c] + feedback * wet } else { x[c] };
                        self.line[c].push(fed as f32);
                        y[c] = Mix::blend(wet, x[c], mix);
                    }
                }
                Mode::Phaser => {
                    for c in 0..2 {
                        let side = c as f64 * self.spread;
                        let corner = PHASER_CENTRE_HZ * libm::exp(3.0 * depth * self.lfo(position, side) * core::f64::consts::LN_2);
                        let t = libm::tan(core::f64::consts::PI * corner.min(0.45 * fs) / fs);
                        let a = (t - 1.0) / (t + 1.0);
                        let mut v = x[c] + feedback * self.previous[c];
                        for z in self.allpass[c].iter_mut().take(self.stages) {
                            let out = a * v + *z;
                            *z = v - a * out;
                            v = out;
                        }
                        self.previous[c] = v;
                        y[c] = Mix::blend(v, x[c], mix);
                    }
                }
                Mode::Tremolo => {
                    for c in 0..2 {
                        let u = 0.5 + 0.5 * self.lfo(position, c as f64 * self.spread);
                        let gain = 1.0 - depth * (1.0 - u);
                        y[c] = x[c] * gain;
                    }
                }
                Mode::AutoPan => {
                    let pan = depth * self.lfo(position, 0.0);
                    y = [x[0] * (1.0 - pan.max(0.0)), x[1] * (1.0 + pan.min(0.0))];
                }
            }
            for c in 0..2 {
                io.output[c][n] = (y[c] * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::POSITION] = self.shown;
        r[reading::PHASE] = self.shown_phase;
    }
}

jig_dsp::export_plugin!(JigMod);
