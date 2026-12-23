// plugins/jigtune/src/lib.rs
//
// JigTune: a pitch detector (pitch.rs) hears the mono sum; the nearest target
// note, from a scale or from the held MIDI notes, sets how far the sound must
// move; that offset glides at Speed and drives a LiveShifter (shift.rs) whose
// window is kept at twice a whole number of the voice's periods, so its two
// taps stay in step and the shift does not comb. Sound with no clear pitch
// passes through unshifted. Preserve uses a phase vocoder instead of the taps.
// The note heard is sent out as MIDI.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{scale, PhaseVocoder, CrossfadeDelay, Io, LiveShifter, Mix, Output, Plugin, Yin, LIVE_WINDOW_MS};
use params::{param, reading};

/// The port's scale order to scale.rs's.
const SCALE_OF: [usize; 8] = [6, 0, 1, 2, 3, 4, 5, 7];
/// Hz ranges for Low voice, High voice and Instrument.
const RANGES: [(f32, f32); 3] = [(60.0, 350.0), (100.0, 1100.0), (47.0, 2000.0)];
const CLEAR: f32 = 0.85;
/// The centre of a held note is the average over about this long, in estimates (5 ms each).
const AVERAGE_RATE: f32 = 0.033;
/// Smoothing on top of Speed, so a step between estimates is not heard as a click.
const SETTLE_MS: f32 = 1.5;
/// The glide when the sound has no pitch, back to no shift.
const RELEASE_MS: f32 = 20.0;
/// Estimates of silence (5 ms each) before a MIDI note ends.
const NOTE_OFF_AFTER: usize = 10;
/// A new MIDI note starts when the pitch is this far (semitones) from the sounding one.
const NOTE_CHANGE: f32 = 0.65;

type Vocoder = PhaseVocoder<2048, 1024, 1025>;

struct JigTune {
    rate: f32,
    midi_target: bool,
    key: i32,
    scale: usize,
    speed_ms: f32,
    humanise: f32,
    amount: f32,
    tracking: usize,
    held: [bool; 128],
    yin: Yin,
    pitch: f32,
    average: f32,
    voiced: bool,
    want: f32,
    glide: f32,
    settled: f32,
    quiet_hops: usize,
    sounding: i32,
    detected: f32,
    /// The note it is pulling to, or -1.
    aim: f32,
    shifter: [LiveShifter<8192>; 2],
    preserve: bool,
    started: bool,
    vocoder: [Vocoder; 2],
    lifter: usize,
    blend: f64,
    warmup: usize,
    dry: [CrossfadeDelay<4096>; 2],
    spectral_dry: [CrossfadeDelay<4096>; 2],
    mix: Mix,
    output: Output,
}

impl JigTune {
    fn latency_frames(&self) -> usize {
        if self.preserve && self.blend > 0.0 { Vocoder::LATENCY } else { (0.5 * LIVE_WINDOW_MS * 0.001 * self.rate) as usize }
    }

    fn nearest_held(&self, midi: f32) -> Option<f32> {
        let mut best: Option<(f32, f32)> = None;
        for note in 0..128 {
            if self.held[note] {
                let d = (note as f32 - midi).abs();
                if best.map_or(true, |b| d < b.0) {
                    best = Some((d, note as f32));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// One new estimate from the detector: decide the target and the window.
    fn hear(&mut self, io: &mut Io, n: usize) {
        let (low, high) = RANGES[self.tracking.min(2)];
        let hz = self.yin.hz();
        let voiced = hz >= low && hz <= high && self.yin.clarity() > CLEAR;
        if voiced {
            self.detected = hz;
            let pitch = 69.0 + 12.0 * libm::logf(hz / 440.0) / core::f32::consts::LN_2;
            if !self.voiced {
                self.average = pitch;
            } else {
                self.average += (pitch - self.average) * AVERAGE_RATE;
            }
            self.pitch = pitch;
            let centre = (1.0 - self.humanise) * pitch + self.humanise * self.average;
            let target = if self.midi_target {
                self.nearest_held(centre)
            } else {
                let k = scale::nearest(self.scale, self.key, centre);
                Some(scale::note(self.scale, self.key, k) as f32)
            };
            self.aim = target.unwrap_or(-1.0);
            self.want = target.map_or(0.0, |t| (t - centre) * self.amount);
            self.quiet_hops = 0;

            // Twice a whole number of periods, near the nominal window.
            let period = self.rate as f64 / hz as f64;
            let nominal = LIVE_WINDOW_MS as f64 * 0.001 * self.rate as f64;
            let k = libm::round(0.5 * nominal / period).max(1.0);
            // With no correction asked for, the window stays put and the delay is the reported one.
            let window = if self.amount > 0.0 { 2.0 * k * period } else { nominal };
            for s in &mut self.shifter {
                s.set_window(window);
            }

            let note = libm::roundf(pitch) as i32;
            if self.sounding < 0 {
                io.midi.send(n, 0x90, note as u8, 100);
                self.sounding = note;
            } else if (pitch - self.sounding as f32).abs() > NOTE_CHANGE {
                io.midi.send(n, 0x80, self.sounding as u8, 0);
                io.midi.send(n, 0x90, note as u8, 100);
                self.sounding = note;
            }
        } else {
            self.want = 0.0;
            self.quiet_hops += 1;
            if self.quiet_hops >= NOTE_OFF_AFTER && self.sounding >= 0 {
                io.midi.send(n, 0x80, self.sounding as u8, 0);
                self.sounding = -1;
            }
            if self.quiet_hops >= NOTE_OFF_AFTER {
                self.detected = 0.0;
                self.aim = -1.0;
            }
        }
        self.voiced = voiced;
    }
}

fn pole(ms: f32, rate: f32) -> f32 {
    if ms <= 0.0 { 1.0 } else { 1.0 - libm::expf(-1.0 / (ms * 0.001 * rate)) }
}

// Safety: numbers, bools and detectors and lines valid as zeros once init has run.
unsafe impl Plugin for JigTune {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.yin.init(rate);
        self.lifter = ((rate / 1000.0) as usize).clamp(8, 200);
        self.sounding = -1;
        self.aim = -1.0;
        self.scale = 1;
        self.tracking = 1;
        for c in 0..2 {
            self.shifter[c].init(rate);
            self.vocoder[c].init();
            self.spectral_dry[c].reset(Vocoder::LATENCY);
        }
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        let latency = self.latency_frames();
        for c in 0..2 {
            self.dry[c].reset(latency);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        let step = libm::roundf(value) as i32;
        match index {
            param::TARGET => self.midi_target = value >= 0.5,
            param::KEY => self.key = step,
            param::SCALE => self.scale = SCALE_OF[step as usize % 8],
            param::SPEED => self.speed_ms = value,
            param::HUMANISE => self.humanise = value / 100.0,
            param::AMOUNT => self.amount = value / 100.0,
            param::TRACKING => self.tracking = step as usize,
            param::FORMANTS => {
                let preserve = value >= 0.5;
                if !self.started {
                    self.blend = if preserve { 1.0 } else { 0.0 };
                } else if preserve && !self.preserve && self.blend == 0.0 {
                    for v in &mut self.vocoder {
                        v.reset();
                    }
                    self.warmup = Vocoder::LATENCY;
                }
                self.preserve = preserve;
            }
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn midi(&mut self, status: u8, data1: u8, data2: u8) {
        let note = (data1 & 0x7f) as usize;
        match status & 0xf0 {
            0x90 if data2 > 0 => self.held[note] = true,
            0x90 | 0x80 => self.held[note] = false,
            0xb0 if data1 == 123 || data1 == 120 => self.held = [false; 128],
            _ => {}
        }
    }

    fn latency(&self) -> u32 {
        self.latency_frames() as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.started |= frames > 0;
        let to_glide = pole(self.speed_ms, self.rate);
        let to_unvoiced = pole(RELEASE_MS, self.rate);
        let settle = pole(SETTLE_MS, self.rate);
        let step = 1.0 / (0.005 * self.rate as f64);
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            if self.yin.push(0.5 * (x[0] + x[1])) {
                self.hear(io, n);
            }
            let k = if self.voiced { to_glide } else { to_unvoiced };
            self.glide += (self.want - self.glide) * k;
            self.settled += (self.glide - self.settled) * settle;
            if self.want == 0.0 && libm::fabsf(self.settled) < 1.0e-4 {
                self.glide = 0.0;
                self.settled = 0.0;
            }
            let ratio = libm::exp(self.settled as f64 * core::f64::consts::LN_2 / 12.0);
            let mix = self.mix.next();
            let level = self.output.next() as f64;
            // Keep each engine paired with its own dry delay through the
            // transition. The live path covers the vocoder's first window.
            if !self.preserve {
                self.blend = (self.blend - step).max(0.0);
            } else if self.warmup > 0 {
                self.warmup -= 1;
            } else {
                if self.blend == 0.0 {
                    io.latency_offset = n as u32;
                }
                self.blend = (self.blend + step).min(1.0);
            }
            for c in 0..2 {
                let wet = self.shifter[c].process(x[c], ratio);
                let dry = self.dry[c].process(x[c]);
                let live = Mix::blend(wet as f64, dry as f64, mix);
                let mut y = live;
                if self.preserve || self.blend > 0.0 {
                    let shifted = self.vocoder[c].process(x[c], ratio, true, 1.0, self.lifter);
                    let aligned = self.spectral_dry[c].process(x[c]);
                    let spectral = Mix::blend(shifted as f64, aligned as f64, mix);
                    y = if self.blend == 1.0 { spectral } else { live + (spectral - live) * self.blend };
                }
                io.output[c][n] = (y * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::DETECTED] = self.detected;
        r[reading::CORRECTION] = self.settled * 100.0;
        r[reading::TARGET] = self.aim;
    }
}

jig_dsp::export_plugin!(JigTune);
