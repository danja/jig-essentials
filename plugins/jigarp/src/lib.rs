// plugins/jigarp/src/lib.rs
//
// JigArp: the notes held on MIDI in, played one after another on the song's grid. The note at a step
// is a function of the step's number and the notes held, so every block size, a loop and an offline
// render agree. While the transport is stopped it runs on a clock of its own at the last tempo.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::clock::{steps, Driver};
use jig_dsp::random::{below, hash};
use jig_dsp::{Io, Plugin, Transport};
use params::{param, reading, PORTS};

const HELD: usize = 16;
const OCTAVES: usize = 4;
const SEQUENCE: usize = HELD * OCTAVES;
/// Step lengths in beats for the Rate port.
const RATES: [f64; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];

const DOWN: usize = 1;
const UP_DOWN: usize = 2;
const DOWN_UP: usize = 3;
const PLAYED: usize = 4;
const RANDOM: usize = 5;
const CHORD: usize = 6;
const FIXED_VELOCITY: u8 = 100;
/// The play/rest cycle repeats every 16 steps.
const REST_STEPS: usize = 16;

#[derive(Clone, Copy)]
struct Held {
    note: u8,
    velocity: u8,
    /// The key is down, not only latched.
    down: bool,
}

struct JigArp {
    rate: f64,
    p: [f32; param::COUNT],
    driver: Driver,
    held: [Held; HELD],
    count: usize,
    channel: u8,
    /// Where the clock stands while the transport is stopped, and the last tempo.
    free_beat: f64,
    beats_per_frame: f64,
    step: f32,
}

impl JigArp {
    fn down_count(&self) -> usize {
        self.held[..self.count].iter().filter(|h| h.down).count()
    }

    fn remove(&mut self, i: usize) {
        for k in i..self.count - 1 {
            self.held[k] = self.held[k + 1];
        }
        self.count -= 1;
    }

    fn note_on(&mut self, channel: u8, note: u8, velocity: u8) {
        let latch = self.p[param::LATCH as usize] >= 0.5;
        // A new chord, played over latched keys that are no longer down, replaces them.
        if latch && self.down_count() == 0 {
            self.count = 0;
        }
        self.channel = channel;
        if let Some(h) = self.held[..self.count].iter_mut().find(|h| h.note == note) {
            h.velocity = velocity;
            h.down = true;
        } else if self.count < HELD {
            self.held[self.count] = Held { note, velocity, down: true };
            self.count += 1;
        }
    }

    fn note_off(&mut self, note: u8) {
        let latch = self.p[param::LATCH as usize] >= 0.5;
        if let Some(i) = self.held[..self.count].iter().position(|h| h.note == note) {
            self.held[i].down = false;
            if !latch {
                self.remove(i);
            }
        }
    }

    /// Build the notes of the pattern over the octaves, as (note, velocity), and return how many.
    fn sequence(&self, out: &mut [(u8, u8); SEQUENCE], pattern: usize) -> usize {
        let octaves = self.p[param::OCTAVES as usize] as usize;
        let mut list = self.held;
        let n = self.count;
        if pattern != PLAYED {
            // Ascending, by insertion: there are few.
            for i in 1..n {
                let h = list[i];
                let mut j = i;
                while j > 0 && list[j - 1].note > h.note {
                    list[j] = list[j - 1];
                    j -= 1;
                }
                list[j] = h;
            }
        }
        let mut m = 0;
        for oct in 0..octaves {
            for h in &list[..n] {
                let note = h.note as usize + 12 * oct;
                if note < 128 && m < SEQUENCE {
                    out[m] = (note as u8, h.velocity);
                    m += 1;
                }
            }
        }
        m
    }
}

// Safety: numbers, arrays and the clock types, all valid as zeros once init has run.
unsafe impl Plugin for JigArp {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        // 120 BPM until the host says otherwise.
        self.beats_per_frame = 2.0 / self.rate;
        self.count = 0;
        self.free_beat = 0.0;
        for i in 0..param::COUNT {
            self.p[i] = PORTS[i][0];
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        self.p[i] = value.clamp(PORTS[i][1], PORTS[i][2]);
        // Latch turned off: what is only latched goes.
        if index == param::LATCH && self.p[i] < 0.5 {
            let mut k = 0;
            while k < self.count {
                if self.held[k].down {
                    k += 1;
                } else {
                    self.remove(k);
                }
            }
        }
    }

    fn set_transport(&mut self, t: &Transport) {
        if t.playing && t.beats_per_frame > 0.0 {
            self.beats_per_frame = t.beats_per_frame;
            self.driver.set_transport(t);
        } else {
            // Stopped: run on, from where the clock was, at the last tempo.
            let per_bar = if t.beats_per_bar >= 1.0 { t.beats_per_bar } else { 4.0 };
            self.driver.set_transport(&Transport { playing: true, beat: self.free_beat, beats_per_frame: self.beats_per_frame, beats_per_bar: per_bar });
        }
    }

    fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        let channel = status & 15;
        match status & 0xf0 {
            0x90 if d2 > 0 => self.note_on(channel, d1, d2),
            0x90 | 0x80 => self.note_off(d1),
            // Everything else (the pedal, bend, controllers) goes on to the instrument as it came.
            0xb0 | 0xe0 | 0xd0 => self.driver.notes.message(0, status, d1, d2),
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.driver.begin();
        let t = self.driver.transport;
        let len = RATES[(self.p[param::RATE as usize] as usize).min(5)];
        let swing = self.p[param::SWING as usize] as f64 / 100.0;
        let pattern = self.p[param::PATTERN as usize] as usize;
        let octaves = (self.p[param::OCTAVES as usize] as usize).max(1);
        let gate = self.p[param::GATE as usize] as f64 / 100.0;
        let fixed = self.p[param::VELOCITY as usize] >= 0.5;
        let seed = self.p[param::SEED as usize] as u32;
        let channel = self.channel;
        let mut seq = [(0u8, 0u8); SEQUENCE];
        let m = if self.count > 0 { self.sequence(&mut seq, pattern) } else { 0 };
        let mut step_now = self.step;
        if m > 0 {
            let rests = &self.p[param::REST_1 as usize..param::REST_1 as usize + REST_STEPS];
            let notes = &mut self.driver.notes;
            steps(t.beat, t.beats_per_frame, frames, len, swing * 0.5 * len, |k, frame| {
                step_now = k as f32;
                if rests[k.rem_euclid(REST_STEPS as i64) as usize] >= 0.5 {
                    return;
                }
                let off = t.beat + frame as f64 * t.beats_per_frame + len * gate;
                let vel = |v: u8| if fixed { FIXED_VELOCITY } else { v };
                let j = k.rem_euclid(m as i64) as usize;
                let play = |notes: &mut jig_dsp::clock::Notes, (note, v): (u8, u8)| notes.on(frame, channel, note, vel(v), off);
                match pattern {
                    CHORD => {
                        let lift = 12 * k.rem_euclid(octaves as i64) as usize;
                        // The chord is the first octave's notes, moved up the octave the step is in.
                        let per_octave = m / octaves;
                        for &(note, v) in &seq[..per_octave.max(1).min(m)] {
                            if note as usize + lift < 128 {
                                play(notes, (note + lift as u8, v));
                            }
                        }
                    }
                    DOWN => play(notes, seq[m - 1 - j]),
                    UP_DOWN | DOWN_UP => {
                        let cycle = (2 * m as i64 - 2).max(1);
                        let c = k.rem_euclid(cycle) as usize;
                        let idx = if c < m { c } else { cycle as usize - c };
                        play(notes, seq[if pattern == UP_DOWN { idx } else { m - 1 - idx }]);
                    }
                    RANDOM => play(notes, seq[below(hash(seed, k as u32, 0xa59), m as u32) as usize]),
                    _ => play(notes, seq[j]),
                }
            });
        }
        self.step = step_now;
        self.driver.finish(frames, &mut io.midi);
        // The stopped clock runs on by what was played.
        self.free_beat = t.beat + frames as f64 * t.beats_per_frame;
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::HELD] = self.count as f32;
        r[reading::STEP] = self.step;
    }
}

jig_dsp::export_plugin!(JigArp);
