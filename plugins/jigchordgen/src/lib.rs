// plugins/jigchordgen/src/lib.rs
//
// JigChordGen: chords of a key, voiced and played on the song's grid. In Progression mode the chord
// of each stretch is a pure function of (seed, chord number): a phrase of four starts on the tonic and
// walks a graph of common moves, wandering by Adventure. In Voice mode the chord is the one built on
// the lowest key held. Voicings are the inversions of the chord stacked from the Low note; the one
// that moves the voices least from the chord before is chosen with the chance Voice leading, and
// otherwise root position. With Incoming roots on, a key held as a progression chord begins sets that
// chord instead, voiced from the chord played before it. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
mod voicing;
#[cfg(test)]
mod tests;

use jig_dsp::clock::{steps, Driver};
use jig_dsp::random::{below, chance, hash};
use jig_dsp::scale;
use jig_dsp::{Io, Plugin, Transport};
use params::{param, reading, PORTS};
use voicing::{build, Voicing, MAX_NOTES};

const STEP: f64 = 0.25;
/// The scale each Scale choice is, in jig_dsp::scale's own order.
const SCALE_OF: [usize; 5] = [0, 1, 2, 3, 4];
/// Chords in a phrase: the first is the tonic, and Adventure 0 ends on it again.
const PHRASE: i64 = 4;

/// The usual moves from each degree of a seven-note scale: (next degree, weight).
const GRAPH: [[(u8, u32); 4]; 7] = [
    [(3, 4), (5, 3), (4, 3), (1, 1)],
    [(4, 4), (6, 1), (3, 1), (4, 1)],
    [(5, 3), (3, 2), (5, 1), (3, 1)],
    [(4, 3), (0, 2), (1, 2), (5, 1)],
    [(0, 4), (5, 2), (3, 1), (0, 1)],
    [(3, 3), (1, 3), (4, 2), (3, 1)],
    [(0, 3), (2, 1), (0, 1), (0, 1)],
];

/// What a chord is made from, copied from the ports so the notes can be queued while it is read.
#[derive(Clone, Copy)]
struct Song {
    seed: u32,
    key: i32,
    scale: usize,
    adventure: f64,
    complexity: usize,
    leading: f64,
    spread: usize,
    low: i32,
}

impl Song {
    /// The degree (0 to 6) of chord `n` of the progression.
    fn degree(&self, n: i64) -> i32 {
        let phrase = n.div_euclid(PHRASE) as u32;
        let mut d = 0usize;
        for i in 1..=n.rem_euclid(PHRASE) as u32 {
            let u = chance(self.seed, phrase, 0x10 + i);
            let last = i as i64 == PHRASE - 1;
            d = if last && u >= self.adventure {
                // Not wandering: the phrase comes home.
                0
            } else if chance(self.seed ^ 0xad, phrase, 0x20 + i) < self.adventure {
                // Anywhere but where it is.
                (d + 1 + below(hash(self.seed ^ 0xae, phrase, 0x30 + i), 6) as usize) % 7
            } else {
                let moves = &GRAPH[d];
                let total: u32 = moves.iter().map(|m| m.1).sum();
                let mut pick = below(hash(self.seed ^ 0xaf, phrase, 0x40 + i), total);
                let mut next = moves[0].0;
                for m in moves {
                    if pick < m.1 {
                        next = m.0;
                        break;
                    }
                    pick -= m.1;
                }
                next as usize
            };
        }
        d as i32
    }

    /// The pitch classes of the chord on a degree, root first: triad, seventh or ninth, in the key.
    fn tones(&self, degree: i32, out: &mut [i32; MAX_NOTES]) -> usize {
        let count = 3 + self.complexity.min(2);
        for k in 0..count {
            out[k] = scale::note(self.scale, self.key, degree + 2 * k as i32).rem_euclid(12);
        }
        count
    }

    /// The voicing of the chord on `degree`, after `prev` (None: the first chord of a phrase).
    fn voice(&self, degree: i32, prev: Option<&Voicing>, salt: u32) -> Voicing {
        let mut pcs = [0i32; MAX_NOTES];
        let n = self.tones(degree, &mut pcs);
        let root_position = build(&pcs[..n], 0, self.low, self.spread);
        let Some(prev) = prev else { return root_position };
        if chance(self.seed ^ 0x701, salt, 0) >= self.leading {
            return root_position;
        }
        let mut best = (u32::MAX, root_position);
        for r in 0..n {
            let v = build(&pcs[..n], r, self.low, self.spread);
            let cost = v.movement(prev);
            if cost < best.0 {
                best = (cost, v);
            }
        }
        best.1
    }

    /// The degree of the scale nearest the lowest key in `held`, which is not empty.
    fn rooted(&self, held: u128) -> i32 {
        scale::nearest(self.scale, self.key, held.trailing_zeros() as f32).rem_euclid(7)
    }

    /// The voicing of chord `n` of the progression, from the start of its phrase.
    fn progression(&self, n: i64) -> (i32, Voicing) {
        let first = n - n.rem_euclid(PHRASE);
        let mut prev: Option<Voicing> = None;
        let mut out = (0, self.voice(0, None, 0));
        for c in first..=n {
            let d = self.degree(c);
            let v = self.voice(d, prev.as_ref(), c as u32);
            prev = Some(v);
            out = (d, v);
        }
        out
    }
}

struct JigChordGen {
    p: [f32; param::COUNT],
    driver: Driver,
    held: u128,
    rerolls: u32,
    /// The last chord played in Voice mode or with Incoming roots, for the voice leading.
    last: Option<Voicing>,
    /// With Incoming roots: the chord number decided, its degree and voicing, so every hit of
    /// a chord plays what its first hit chose.
    chosen: Option<(i64, i32, Voicing)>,
    degree: f32,
    chord: f32,
}

impl JigChordGen {
    fn song(&self) -> Song {
        Song {
            seed: hash(self.p[param::SEED as usize] as u32, self.rerolls, 0xc40),
            key: self.p[param::KEY as usize] as i32,
            scale: SCALE_OF[(self.p[param::SCALE as usize] as usize).min(4)],
            adventure: self.p[param::ADVENTURE as usize] as f64 / 100.0,
            complexity: self.p[param::COMPLEXITY as usize] as usize,
            leading: self.p[param::VOICE_LEADING as usize] as f64 / 100.0,
            spread: self.p[param::SPREAD as usize] as usize,
            low: self.p[param::LOW as usize] as i32,
        }
    }
}

// Safety: numbers, arrays and the clock types, all valid as zeros.
unsafe impl Plugin for JigChordGen {
    fn init(&mut self, _rate: f32) {
        self.held = 0;
        self.rerolls = 0;
        self.last = None;
        self.chosen = None;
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
            let per_bar = ((self.driver.beats_per_bar() / STEP + 0.5) as i64).max(1);
            let song = self.song();
            let voice_mode = self.p[param::MODE as usize] >= 0.5;
            let roots = self.p[param::ROOTS as usize] >= 0.5;
            let chord_steps = match self.p[param::LENGTH as usize] as usize {
                0 => (per_bar / 2).max(1),
                2 => per_bar * 2,
                _ => per_bar,
            };
            let rhythm = self.p[param::RHYTHM as usize] as usize;
            let channel = self.p[param::CHANNEL as usize] as u8 - 1;
            let held = self.held;
            let mut last = self.last;
            let mut chosen = self.chosen;
            let (mut degree_now, mut chord_now) = (self.degree, self.chord);
            let notes = &mut self.driver.notes;
            steps(t.beat, t.beats_per_frame, frames, STEP, 0.0, |k, frame| {
                let n = k.div_euclid(chord_steps);
                let pos = k.rem_euclid(chord_steps);
                // The notes of this chord start and last as the rhythm says.
                let (hit, length) = match rhythm {
                    0 => (pos == 0, (chord_steps - pos) as f64 * 0.98),
                    1 => (pos % 4 == 0, 3.6),
                    2 => (pos % 2 == 0, 1.8),
                    _ => (matches!(pos % 16, 0 | 3 | 6 | 10), 2.4),
                };
                if !hit {
                    return;
                }
                chord_now = n as f32;
                let voicing = if voice_mode {
                    if held == 0 {
                        return;
                    }
                    let degree = song.rooted(held);
                    let v = song.voice(degree, last.as_ref(), n as u32);
                    last = Some(v);
                    degree_now = degree as f32;
                    v
                } else if roots {
                    // Decided once per chord, at its first hit: the key held then, or the progression.
                    let (degree, v) = match chosen {
                        Some((m, d, v)) if m == n => (d, v),
                        _ => {
                            let (d, v) = if held != 0 {
                                let d = song.rooted(held);
                                // A phrase still starts in root position.
                                let prev = if n.rem_euclid(PHRASE) == 0 { None } else { last.as_ref() };
                                (d, song.voice(d, prev, n as u32))
                            } else {
                                song.progression(n)
                            };
                            chosen = Some((n, d, v));
                            (d, v)
                        }
                    };
                    last = Some(v);
                    degree_now = degree as f32;
                    v
                } else {
                    let (degree, v) = song.progression(n);
                    degree_now = degree as f32;
                    v
                };
                let off = t.beat + frame as f64 * t.beats_per_frame + length * STEP;
                for (i, &note) in voicing.notes[..voicing.count].iter().enumerate() {
                    let velocity = 78 + below(hash(song.seed, k as u32, 0x500 + i as u32), 12) as u8 + if pos % 4 == 0 { 8 } else { 0 };
                    notes.on(frame, channel, note.clamp(0, 127) as u8, velocity, off);
                }
            });
            self.last = last;
            self.chosen = chosen;
            self.degree = degree_now;
            self.chord = chord_now;
        }
        self.driver.finish(frames, &mut io.midi);
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::DEGREE] = self.degree;
        r[reading::CHORD] = self.chord;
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

jig_dsp::export_plugin!(JigChordGen);
