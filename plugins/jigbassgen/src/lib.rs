// plugins/jigbassgen/src/lib.rs
//
// JigBassGen: a bassline on the sixteenth grid that follows the chord. The chord is the one held on
// MIDI in, or a progression of the key. Each style says, step by step, how likely a note is and
// what it is (the root, the octave, a chord tone, a scale step); everything else is a pure function
// of (seed, bar, step), so any block size, a loop and an offline render agree. Walking's approach
// note looks ahead to the next bar's chord, so it leads into the root that is about to play.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
mod styles;
#[cfg(test)]
mod tests;

use jig_dsp::chord::Chord;
use jig_dsp::clock::{steps, Driver, Notes};
use jig_dsp::random::{below, chance, hash};
use jig_dsp::scale;
use jig_dsp::{Io, Plugin, Transport};
use params::{param, reading, PORTS};
use styles::{Role, STYLES};

const STEP: f64 = 0.25;
/// The scale each Scale choice is, in jig_dsp::scale's own order.
const SCALE_OF: [usize; 6] = [0, 1, 2, 3, 5, 7];

/// What a note is chosen from: the held chord or the key, and where the roots sit. A copy of the ports
/// it needs, so the generator's notes can be queued while it is read.
#[derive(Clone, Copy)]
struct Harmony {
    held: u128,
    from_key: bool,
    key: i32,
    scale: usize,
    octave: i32,
}

struct JigBassGen {
    p: [f32; param::COUNT],
    driver: Driver,
    /// The notes held on MIDI in, one bit each.
    held: u128,
    rerolls: u32,
    root: f32,
    bar: f32,
}

impl JigBassGen {
    fn seed(&self) -> u32 {
        hash(self.p[param::SEED as usize] as u32, self.rerolls, 0xba55)
    }

    fn harmony(&self) -> Harmony {
        Harmony {
            held: self.held,
            from_key: self.p[param::HARMONY as usize] >= 0.5,
            key: self.p[param::KEY as usize] as i32,
            scale: SCALE_OF[(self.p[param::SCALE as usize] as usize).min(5)],
            octave: self.p[param::OCTAVE as usize] as i32,
        }
    }
}

impl Harmony {
    /// The chord of a bar: the held one, or the key's progression.
    fn chord(&self, bar: i64) -> Chord {
        match (self.from_key, Chord::from_held(self.held)) {
            (false, Some(c)) => c,
            _ => Chord::progression(self.scale, self.key, bar),
        }
    }

    /// Where a chord's root sits: in the octave the Octave port chooses.
    fn root_of(&self, chord: &Chord) -> i32 {
        let base = 12 * (self.octave + 1);
        base + (chord.root - base).rem_euclid(12)
    }

    /// The note for a role over a chord, as a MIDI number. `next` is the next bar's chord.
    fn pitch(&self, role: Role, chord: &Chord, next: &Chord, pick: u32) -> i32 {
        let root = self.root_of(chord);
        let tone = |k: usize| root + chord.tones[k % chord.count] + if k >= chord.count { 12 } else { 0 };
        let (scale, key) = (self.scale, self.key);
        match role {
            Role::Root => root,
            Role::Octave => root + 12,
            Role::Third => tone(1),
            Role::Fifth => tone(2.min(chord.count - 1).max(1)),
            Role::Chord => tone(below(pick, chord.count as u32) as usize),
            Role::Up(n) => root + scale::shift(scale, key, root as f32, n as i32),
            Role::Down(n) => root + scale::shift(scale, key, root as f32, -(n as i32)),
            // A scale step below the root the next bar starts on, which leads into it. With the
            // chord from MIDI in the next is not known yet, so it is this one.
            Role::Approach => {
                let target = self.root_of(next);
                target + scale::shift(scale, key, target as f32, -1)
            }
            Role::Any => {
                let steps = [0, 0, 1, 2, 4, 7, -2];
                root + scale::shift(scale, key, root as f32, steps[below(pick, steps.len() as u32) as usize])
            }
        }
    }
}

// Safety: numbers, and the clock types, all valid as zeros.
unsafe impl Plugin for JigBassGen {
    fn init(&mut self, _rate: f32) {
        self.held = 0;
        self.rerolls = 0;
        for i in 0..param::COUNT {
            self.p[i] = PORTS[i][0];
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        if index == param::REROLL && value >= 0.5 && self.p[i] < 0.5 {
            self.rerolls = self.rerolls.wrapping_add(1);
        }
        self.p[i] = value;
    }

    fn set_transport(&mut self, t: &Transport) {
        self.driver.set_transport(t);
    }

    fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        let bit = 1u128 << (d1 & 127);
        match status & 0xf0 {
            0x90 if d2 > 0 => self.held |= bit,
            0x90 | 0x80 => self.held &= !bit,
            0xb0 if d1 == 123 || d1 == 120 => self.held = 0,
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.driver.begin();
        if self.driver.running() {
            let t = self.driver.transport;
            let per_bar = (self.driver.beats_per_bar() / STEP + 0.5) as i64;
            let style = &STYLES[(self.p[param::STYLE as usize] as usize).min(STYLES.len() - 1)];
            let density = self.p[param::DENSITY as usize] as f64 / 100.0;
            let gate = self.p[param::GATE as usize] as f64 / 100.0;
            let swing = self.p[param::SWING as usize] as f64 / 100.0;
            let channel = self.p[param::CHANNEL as usize] as u8 - 1;
            let seed = self.seed();
            let (mut root_now, mut bar_now) = (self.root, self.bar);
            let me = self.harmony();
            let notes: &mut Notes = &mut self.driver.notes;
            if density > 0.0 {
                steps(t.beat, t.beats_per_frame, frames, STEP, swing * 0.5 * STEP, |k, frame| {
                    let bar = k.div_euclid(per_bar);
                    let step = k.rem_euclid(per_bar) as usize;
                    bar_now = bar as f32;
                    let chord = me.chord(bar);
                    root_now = chord.root as f32;
                    let slot = &style.steps[step % 16];
                    if slot.weight <= 0.0 {
                        return;
                    }
                    let allow = (slot.weight * 2.0 * density).min(1.0);
                    if chance(seed, bar as u32, step as u32) >= allow {
                        return;
                    }
                    let pick = hash(seed ^ 0x91c4, bar as u32, step as u32);
                    let role = (style.role)(slot, step, pick);
                    let next = if role == Role::Approach { me.chord(bar + 1) } else { chord };
                    let note = me.pitch(role, &chord, &next, hash(pick, 7, 7)).clamp(0, 127) as u8;
                    let velocity = if slot.accent { 108 } else if slot.weight < 0.5 { 78 } else { 94 };
                    // A slide: the note is held into the next, which the next note-on then ends.
                    let length = if style.slides && chance(seed ^ 0x51de, bar as u32, step as u32) < 0.3 { 1.1 } else { gate };
                    let off = t.beat + frame as f64 * t.beats_per_frame + STEP * length;
                    notes.on(frame, channel, note, velocity, off);
                });
            }
            self.root = root_now;
            self.bar = bar_now;
        }
        self.driver.finish(frames, &mut io.midi);
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::ROOT] = self.root;
        r[reading::BAR] = self.bar;
    }

    fn save_state(&mut self, out: &mut [u8]) -> usize {
        out[..4].copy_from_slice(&self.rerolls.to_le_bytes());
        4
    }

    fn load_state(&mut self, bytes: &[u8]) -> bool {
        match bytes.get(..4) {
            Some(b) => {
                self.rerolls = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                true
            }
            None => false,
        }
    }
}

jig_dsp::export_plugin!(JigBassGen);
