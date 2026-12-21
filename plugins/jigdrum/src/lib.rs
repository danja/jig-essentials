// plugins/jigdrum/src/lib.rs
//
// JigDrum: a General MIDI drum kit made of synthesised voices (engine.rs). A note-on picks a
// drum by its note number and starts it; a drum is a one-shot, so its note-off is ignored.
// The closed and pedal hats choke the open hat. The sum goes through a small room and a soft
// saturation. design.md is the plan.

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
}

fn db(x: f64) -> f64 {
    libm::pow(10.0, x / 20.0)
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
        if spec.group == HAT {
            // A closed or pedal hat shuts the open one.
            for (j, v) in self.voice.iter_mut().enumerate() {
                if v.active && v.group == OPEN && j != i {
                    v.choke(self.rate);
                }
            }
        }
        self.voice[i].start(self.rate, note, &spec, kit, tune, decay, tone, level * 0.5, velocity as f64 / 127.0);
    }
}

// Safety: numbers, arrays and the engine's voices, all valid as zeros once init has run.
unsafe impl Plugin for JigDrum {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.midi.init();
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
        for n in 0..frames {
            let mut dry = [0.0f64; 2];
            for i in 0..V {
                if !self.voice[i].active {
                    if self.voices.slot[i].state != jig_dsp::voice::FREE {
                        self.voices.free(i);
                    }
                    continue;
                }
                let y = self.voice[i].next(self.rate);
                let angle = (self.voice[i].pan + 1.0) * core::f64::consts::FRAC_PI_4;
                dry[0] += y * libm::cos(angle) * core::f64::consts::SQRT_2;
                dry[1] += y * libm::sin(angle) * core::f64::consts::SQRT_2;
            }
            let send = 0.5 * (dry[0] + dry[1]);
            let level = self.output.next() as f64;
            for s in 0..2 {
                let wet = if room > 0.0 { self.room(s, send) } else { 0.0 };
                let x = dry[s] + room * 0.5 * wet;
                let x = if drive > 1.001 { libm::tanh(drive * x) * makeup } else { x };
                io.output[s][n] = soft_limit(x * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::VOICES] = self.voice.iter().filter(|v| v.active).count() as f32;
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
