// plugins/jigharmony/src/lib.rs
//
// JigHarmony: a pitch detector listens to the mono sum; each voice is a phase
// vocoder (shift.rs) moved by a number of semitones chosen from what was
// heard. Fixed moves by the interval, Diatonic by steps of the key's scale
// (scale.rs), MIDI to the held notes. A voice keeps the singer's own
// deviation from the note, so vibrato and scoops come along. The latency is
// the vocoder's, and the dry voice is delayed to match. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{db_to_gain, scale, CrossfadeDelay, Io, Output, PhaseVocoder, Plugin, Smoother, Yin, SMOOTH_MS};
use params::{param, reading};

type Vocoder = PhaseVocoder<2048, 1024, 1025>;
const LATENCY: usize = Vocoder::LATENCY;
const VOICES: usize = 4;
const SHIFT_MS: f32 = 15.0;
/// The shortest and longest times between humanise drifts, in seconds, are one and two of this.
const DRIFT_SECONDS: f32 = 0.15;
const DRIFT_CENTS: f32 = 25.0;
/// A voice's own offset in time at full humanise.
const SCATTER_MS: f32 = 15.0;
/// A pitch needs this clarity to count.
const CLEAR: f32 = 0.85;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Fixed,
    Diatonic,
    Midi,
}

struct JigHarmony {
    rate: f32,
    mode: Mode,
    key: i32,
    scale: usize,
    formants: bool,
    humanise: f32,
    lifter: usize,
    on: [bool; VOICES],
    interval: [i32; VOICES],
    level_db: [f32; VOICES],
    delay_ms: [f32; VOICES],
    /// Whether the voice has something to sing now (a MIDI voice may not).
    active: [bool; VOICES],
    idle: [bool; VOICES],
    level: [Smoother; VOICES],
    pan: [Smoother; VOICES],
    shift: [Smoother; VOICES],
    drift: [Smoother; VOICES],
    scatter: [f32; VOICES],
    rng: u64,
    drift_left: usize,
    dry_level: Smoother,
    held: [bool; 128],
    pitch: f32,
    detected: f32,
    /// The pitch each voice sings, as a MIDI note with its deviation, or -1 for none.
    sings: [f32; VOICES],
    yin: Yin,
    vocoder: [Vocoder; VOICES],
    voice_delay: [CrossfadeDelay<8192>; VOICES],
    dry: [CrossfadeDelay<4096>; 2],
    output: Output,
}

impl JigHarmony {
    fn random(&mut self) -> f32 {
        // splitmix64: a fixed seed, so a render is the same every time.
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
    }

    /// Choose each voice's shift and level from the mode, the pitch heard and the notes held.
    fn retarget(&mut self) {
        let mut rank = 0;
        let notes: [u8; 128] = {
            let mut list = [0u8; 128];
            let mut n = 0;
            for note in 0..128 {
                if self.held[note] {
                    list[n] = note as u8;
                    n += 1;
                }
            }
            list
        };
        let held = self.held.iter().filter(|h| **h).count();
        for v in 0..VOICES {
            let mut active = self.on[v];
            let mut shift = 0.0f32;
            if self.on[v] {
                match self.mode {
                    Mode::Fixed => shift = self.interval[v] as f32,
                    Mode::Diatonic => {
                        if self.pitch > 0.0 {
                            shift = scale::shift(self.scale, self.key, self.pitch, scale::steps_of(self.interval[v])) as f32;
                        }
                    }
                    Mode::Midi => {
                        if rank < held && self.pitch > 0.0 {
                            shift = notes[rank] as f32 - self.pitch;
                        } else {
                            active = false;
                        }
                        rank += 1;
                    }
                }
            }
            self.active[v] = active;
            self.shift[v].set_target(shift + self.drift[v].target() / 100.0);
            let gain = if active && self.level_db[v] > -59.9 { db_to_gain(self.level_db[v]) } else { 0.0 };
            self.level[v].set_target(gain);
            self.sings[v] = if gain > 0.0 && self.pitch > 0.0 { self.pitch + shift } else { -1.0 };
            let ms = self.delay_ms[v] + self.scatter[v] * self.humanise;
            self.voice_delay[v].set_delay((ms * 0.001 * self.rate) as usize);
        }
    }
}

fn ratio(semitones: f64) -> f64 {
    libm::exp(semitones * core::f64::consts::LN_2 / 12.0)
}

// Safety: numbers, bools, Smoothers, the detector and shifters (valid as zeros once init has run).
unsafe impl Plugin for JigHarmony {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.mode = Mode::Diatonic;
        self.lifter = ((rate / 1000.0) as usize).clamp(8, 200);
        self.rng = 0x1234_5678_9ABC_DEF0;
        self.yin.init(rate);
        self.dry_level.set_time(rate, SMOOTH_MS);
        for v in 0..VOICES {
            self.level[v].set_time(rate, SMOOTH_MS);
            self.pan[v].set_time(rate, SMOOTH_MS);
            self.shift[v].set_time(rate, SHIFT_MS);
            self.drift[v].set_time(rate, 1000.0 * DRIFT_SECONDS);
            self.vocoder[v].init();
            self.voice_delay[v].set_fade((0.005 * rate) as usize);
            self.idle[v] = true;
            self.scatter[v] = (self.random() * 0.5 + 0.5) * SCATTER_MS;
        }
        for c in 0..2 {
            self.dry[c].set_fade((0.005 * rate) as usize);
            self.dry[c].reset(LATENCY);
        }
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        self.retarget();
        for v in 0..VOICES {
            self.level[v].reset(self.level[v].target());
            self.pan[v].reset(self.pan[v].target());
            self.shift[v].reset(self.shift[v].target());
            self.voice_delay[v].reset((self.delay_ms[v] * 0.001 * rate) as usize);
        }
        self.dry_level.reset(self.dry_level.target());
        self.drift_left = (DRIFT_SECONDS * rate) as usize;
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        let step = libm::roundf(value) as i32;
        match index {
            param::MODE => {
                self.mode = match step {
                    0 => Mode::Fixed,
                    2 => Mode::Midi,
                    _ => Mode::Diatonic,
                }
            }
            param::KEY => self.key = step,
            param::SCALE => self.scale = step as usize,
            param::FORMANTS => self.formants = value >= 0.5,
            param::HUMANISE => self.humanise = value / 100.0,
            param::DRY_LEVEL => self.dry_level.set_target(if value <= -59.9 { 0.0 } else { db_to_gain(value) }),
            param::OUTPUT => self.output.set(value),
            _ => {
                for v in 0..VOICES {
                    if index == param::V1_ON + 5 * v as u32 {
                        self.on[v] = value >= 0.5;
                    } else if index == param::V1_INTERVAL + 5 * v as u32 {
                        self.interval[v] = step;
                    } else if index == param::V1_LEVEL + 5 * v as u32 {
                        self.level_db[v] = value;
                    } else if index == param::V1_PAN + 5 * v as u32 {
                        self.pan[v].set_target(value / 100.0);
                    } else if index == param::V1_DELAY + 5 * v as u32 {
                        self.delay_ms[v] = value;
                    }
                }
            }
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
        LATENCY as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.retarget();
        let formants = self.formants;
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            let mono = 0.5 * (x[0] + x[1]);

            if self.yin.push(mono) {
                if self.yin.hz() > 0.0 && self.yin.clarity() > CLEAR {
                    self.pitch = 69.0 + 12.0 * libm::logf(self.yin.hz() / 440.0) / core::f32::consts::LN_2;
                    self.detected = self.yin.hz();
                    self.retarget();
                }
            }
            if self.drift_left == 0 {
                self.drift_left = (DRIFT_SECONDS * self.rate) as usize;
                for v in 0..VOICES {
                    let cents = self.random() * self.humanise * DRIFT_CENTS;
                    self.drift[v].set_target(cents);
                }
            }
            self.drift_left -= 1;
            for v in 0..VOICES {
                self.drift[v].next();
            }

            let dry = self.dry_level.next();
            let mut out = [self.dry[0].process(x[0]) * dry, self.dry[1].process(x[1]) * dry];
            for v in 0..VOICES {
                let gain = self.level[v].next();
                let st = self.shift[v].next() as f64;
                let pan = self.pan[v].next();
                if !self.active[v] && gain < 1.0e-5 {
                    self.idle[v] = true;
                    continue;
                }
                if self.idle[v] {
                    self.vocoder[v].reset();
                    self.idle[v] = false;
                }
                let y = self.vocoder[v].process(mono, ratio(st), formants, 1.0, self.lifter);
                let y = self.voice_delay[v].process(y) * gain;
                let angle = (pan as f64 + 1.0) * core::f64::consts::FRAC_PI_4;
                out[0] += y * libm::cos(angle) as f32;
                out[1] += y * libm::sin(angle) as f32;
            }
            let level = self.output.next();
            io.output[0][n] = out[0] * level;
            io.output[1][n] = out[1] * level;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::DETECTED] = self.detected;
        r[reading::NOTE_1..reading::NOTE_1 + VOICES].copy_from_slice(&self.sings);
    }
}

jig_dsp::export_plugin!(JigHarmony);
