// plugins/jigdrum/src/lib.rs
//
// JigDrum: a General MIDI drum kit made of synthesised voices (engine.rs). A note-on picks a
// drum by its note number and starts it; a drum is a one-shot, so its note-off is ignored.
// The closed and pedal hats choke the open hat. The sum goes through a small room and a soft
// saturation, and each group also leaves alone on an output of its own. Every drum has five
// settings on top of its group's, sent by the editor and saved as state. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod engine;
mod params;
#[cfg(test)]
mod tests;

use engine::{drum, Voice, GROUPS, HAT, KITS, OPEN};
use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::{Io, Output, Plugin};
use params::{param, reading};

const V: usize = 16;
/// The room's longest delay, in samples: covers 37 ms up to 192 kHz.
const ROOM: usize = 8192;
const COMBS: usize = 4;
/// Comb lengths in milliseconds, for the two sides.
const COMB_MS: [[f64; COMBS]; 2] = [[23.7, 29.1, 33.9, 37.3], [24.4, 29.9, 34.6, 37.9]];
const ALLPASS: usize = 512;
/// The drums of the map, and the lowest one's note.
const DRUMS: usize = 47;
const FIRST: u8 = 35;
/// A drum's own settings, one signed byte each, all neutral at zero.
const SETTINGS: usize = 5;
const TUNE: usize = 0;
const DECAY: usize = 1;
const TONE: usize = 2;
const LEVEL: usize = 3;
const PAN: usize = 4;
/// Steps in an octave of decay, a semitone of tune and a decibel of level.
const DECAY_STEPS: f64 = 32.0;
const TUNE_STEPS: f64 = 4.0;
const LEVEL_STEPS: f64 = 2.0;
/// The range of each: 12 semitones, a quarter to four times, 100%, -60 to +6 dB, 100%.
const RANGE: [(i8, i8); SETTINGS] = [(-48, 48), (-64, 64), (-100, 100), (-120, 12), (-100, 100)];
const STATE_VERSION: u8 = 1;
const STATE_LENGTH: usize = 1 + DRUMS * SETTINGS;
/// Editor messages: a pad played (note, velocity), a drum chosen (note), one of its settings
/// (note, which, value as a signed byte), and all of them put back (note).
const PLAY: u8 = b'P';
const SELECT: u8 = b'S';
const SET: u8 = b'V';
const RESET: u8 = b'R';
/// The channel pads play on, as General MIDI's drums do.
const PAD_CHANNEL: u8 = 9;

/// The four ports of each group, in the order of the groups in engine.rs: tune, decay, tone, level.
const GROUP_PORTS: [[u32; 4]; GROUPS] = [
    [param::KICK_TUNE, param::KICK_DECAY, param::KICK_TONE, param::KICK_LEVEL],
    [param::SNARE_TUNE, param::SNARE_DECAY, param::SNARE_TONE, param::SNARE_LEVEL],
    [param::HAT_TUNE, param::HAT_DECAY, param::HAT_TONE, param::HAT_LEVEL],
    [param::OPEN_TUNE, param::OPEN_DECAY, param::OPEN_TONE, param::OPEN_LEVEL],
    [param::TOMS_TUNE, param::TOMS_DECAY, param::TOMS_TONE, param::TOMS_LEVEL],
    [param::CYM_TUNE, param::CYM_DECAY, param::CYM_TONE, param::CYM_LEVEL],
    [param::PERC_TUNE, param::PERC_DECAY, param::PERC_TONE, param::PERC_LEVEL],
];

#[derive(Clone, Copy)]
struct Comb {
    line: [f32; ROOM],
    at: usize,
    length: usize,
    low: f64,
}

#[derive(Clone, Copy)]
struct AllPass {
    line: [f32; ALLPASS],
    at: usize,
    length: usize,
}

struct JigDrum {
    rate: f64,
    p: [f32; param::COUNT],
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    comb: [[Comb; COMBS]; 2],
    allpass: [[AllPass; 2]; 2],
    output: Output,
    drum: [[i8; SETTINGS]; DRUMS],
    selected: usize,
}

fn db(x: f64) -> f64 {
    libm::pow(10.0, x / 20.0)
}

/// A note's place among the drums.
fn index(note: u8) -> Option<usize> {
    let i = note.wrapping_sub(FIRST) as usize;
    if note >= FIRST && i < DRUMS { Some(i) } else { None }
}

fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 {
        x
    } else {
        libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x)
    }
}

impl JigDrum {
    fn hit(&mut self, channel: u8, note: u8, velocity: u8) {
        let Some(spec) = drum(note) else { return };
        let (i, _) = self.voices.note_on(channel, note, velocity, V);
        let kit = &KITS[(self.p[param::KIT as usize] as usize).min(KITS.len() - 1)];
        let port = GROUP_PORTS[spec.group];
        let get = |k: usize| self.p[port[k] as usize] as f64;
        let (tune, decay, tone, level) = (get(0), get(1) / 100.0, get(2) / 100.0, db(get(3)));
        let own = self.drum[index(note).unwrap_or(0)].map(|x| x as f64);
        let tune = tune + own[TUNE] / TUNE_STEPS;
        // No longer than the group's own port allows, which is what the tail is declared for.
        let decay = (decay * libm::exp(own[DECAY] / DECAY_STEPS * core::f64::consts::LN_2)).clamp(0.1, 4.0);
        let tone = (tone + own[TONE] / 100.0).clamp(-1.0, 1.0);
        let level = level * db(own[LEVEL] / LEVEL_STEPS);
        if spec.group == HAT {
            // A closed or pedal hat shuts the open one.
            for (j, v) in self.voice.iter_mut().enumerate() {
                if v.active && v.group == OPEN && j != i {
                    v.choke(self.rate);
                }
            }
        }
        self.voice[i].start(self.rate, note, &spec, kit, tune, decay, tone, level * 0.5, velocity as f64 / 127.0);
        self.voice[i].pan = (spec.pan + own[PAN] / 100.0).clamp(-1.0, 1.0);
    }
}

// Safety: numbers, arrays and the engine's voices, all valid as zeros once init has run.
unsafe impl Plugin for JigDrum {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.midi.init();
        // The snare: the drum most often shaped.
        self.selected = 38 - FIRST as usize;
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for s in 0..2 {
            for c in 0..COMBS {
                self.comb[s][c].length = ((COMB_MS[s][c] * 0.001 * self.rate) as usize).clamp(8, ROOM - 1);
            }
            for (a, ms) in [5.0, 1.7].iter().enumerate() {
                self.allpass[s][a].length = ((ms * 0.001 * self.rate) as usize).clamp(4, ALLPASS - 1);
            }
        }
        for i in 0..param::COUNT {
            self.p[i] = params::PORTS[i][0];
        }
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = if value.is_finite() { value.clamp(params::PORTS[i][1], params::PORTS[i][2]) } else { params::PORTS[i][0] };
        self.p[i] = value;
        if index == param::OUTPUT {
            self.output.set(value);
        }
    }

    fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        match self.midi.handle(status, d1, d2) {
            Event::NoteOn { channel, note, velocity } => self.hit(channel, note, velocity),
            Event::NoteOff { channel, note } => {
                // A drum plays out. The allocator learns the key is up and frees the voice when it ends.
                self.voices.note_off(channel, note, |_| {});
            }
            Event::AllNotesOff => {
                for v in &mut self.voice {
                    v.choke(self.rate);
                }
            }
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let room = self.p[param::ROOM as usize] as f64 / 100.0;
        let drive = db(self.p[param::DRIVE as usize] as f64);
        let makeup = 1.0 / libm::sqrt(drive);
        let main = if self.p[param::MAIN_MIX as usize] >= 0.5 { 0.0 } else { 1.0 };
        for n in 0..frames {
            let mut dry = [0.0f64; 2];
            let mut alone = [[0.0f64; 2]; GROUPS];
            for i in 0..V {
                if !self.voice[i].active {
                    if self.voices.slot[i].state != jig_dsp::voice::FREE {
                        self.voices.free(i);
                    }
                    continue;
                }
                let y = self.voice[i].next(self.rate);
                let angle = (self.voice[i].pan + 1.0) * core::f64::consts::FRAC_PI_4;
                let sides = [y * libm::cos(angle) * core::f64::consts::SQRT_2, y * libm::sin(angle) * core::f64::consts::SQRT_2];
                let group = self.voice[i].group.min(GROUPS - 1);
                for s in 0..2 {
                    dry[s] += sides[s];
                    alone[group][s] += sides[s];
                }
            }
            let send = 0.5 * (dry[0] + dry[1]);
            let level = self.output.next() as f64;
            for s in 0..2 {
                let wet = if room > 0.0 { self.room(s, send) } else { 0.0 };
                let x = main * dry[s] + room * 0.5 * wet;
                let x = if drive > 1.001 { libm::tanh(drive * x) * makeup } else { x };
                io.output[s][n] = soft_limit(x * level) as f32;
                for g in 0..GROUPS {
                    io.aux[g * 2 + s][n] = soft_limit(alone[g][s] * level) as f32;
                }
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::VOICES] = self.voice.iter().filter(|v| v.active).count() as f32;
        r[reading::SELECTED] = (FIRST as usize + self.selected) as f32;
        for (k, value) in self.drum[self.selected].iter().enumerate() {
            r[reading::DRUM_TUNE + k] = *value as f32;
        }
        for (i, own) in self.drum.iter().enumerate() {
            r[reading::PAD35 + i] = if own.iter().any(|x| *x != 0) { 2.0 } else { 0.0 };
        }
        for v in &self.voice {
            if let (true, Some(i)) = (v.active, index(v.note)) {
                r[reading::PAD35 + i] += v.loudness();
            }
        }
    }

    fn save_state(&mut self, out: &mut [u8]) -> usize {
        let Some(out) = out.get_mut(..STATE_LENGTH) else { return 0 };
        out[0] = STATE_VERSION;
        for (o, x) in out[1..].iter_mut().zip(self.drum.iter().flatten()) {
            *o = *x as u8;
        }
        STATE_LENGTH
    }

    fn load_state(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() != STATE_LENGTH || bytes[0] != STATE_VERSION {
            return false;
        }
        for (i, b) in bytes[1..].iter().enumerate() {
            let (low, high) = RANGE[i % SETTINGS];
            self.drum[i / SETTINGS][i % SETTINGS] = (*b as i8).clamp(low, high);
        }
        true
    }

    fn message(&mut self, bytes: &[u8]) {
        match *bytes {
            [PLAY, note, velocity @ 1..=127] if index(note).is_some() => {
                self.hit(PAD_CHANNEL, note, velocity);
                // A pad has no key to let go of, and a drum plays out anyway.
                self.voices.note_off(PAD_CHANNEL, note, |_| {});
            }
            [SELECT, note] => self.selected = index(note).unwrap_or(self.selected),
            [SET, note, which, value] => {
                if let (Some(i), Some((low, high))) = (index(note), RANGE.get(which as usize)) {
                    self.drum[i][which as usize] = (value as i8).clamp(*low, *high);
                }
            }
            [RESET, note] => {
                if let Some(i) = index(note) {
                    self.drum[i] = [0; SETTINGS];
                }
            }
            _ => {}
        }
    }
}

impl JigDrum {
    /// One side of the room: four damped combs in parallel, then two all-passes.
    fn room(&mut self, side: usize, x: f64) -> f64 {
        let mut sum = 0.0;
        for c in &mut self.comb[side] {
            let out = c.line[c.at] as f64;
            c.low += 0.65 * (out - c.low);
            c.line[c.at] = (x + 0.8 * c.low) as f32;
            c.at += 1;
            if c.at >= c.length {
                c.at = 0;
            }
            sum += out;
        }
        let mut y = sum * 0.25;
        for a in &mut self.allpass[side] {
            let delayed = a.line[a.at] as f64;
            let v = y + 0.5 * delayed;
            a.line[a.at] = v as f32;
            y = delayed - 0.5 * v;
            a.at += 1;
            if a.at >= a.length {
                a.at = 0;
            }
        }
        y
    }
}

jig_dsp::export_plugin!(JigDrum);
