// plugins/jigmelgen/src/lib.rs
//
// JigMelGen: a melody made of phrases. A bar's rhythm comes from a motif, which is chosen by a hash of
// the seed and the bar (a phrase's first bar always has the phrase's own motif, and a later bar has it
// again or a fresh one by the Repetition); its pitches walk the scale by steps and leaps from a
// starting note; strong beats are pulled to the chord's tones, and the end of a phrase lands on the
// tonic, third or fifth. A Contour bends the walk to a shape over the phrase, and with Call and
// answer every second phrase is the one before it with an ending that closes. Everything is a pure function of (seed, bar, step), so any block size, a
// loop and an offline render agree. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::chord::Chord;
use jig_dsp::clock::{steps, Driver};
use jig_dsp::random::{below, chance, hash};
use jig_dsp::scale;
use jig_dsp::{Io, Plugin, Transport};
use params::{param, reading, PORTS};

const STEP: f64 = 0.25;
/// The scale each Scale choice is, in jig_dsp::scale's own order.
const SCALE_OF: [usize; 7] = [0, 1, 2, 3, 5, 7, 4];
const PHRASE_BARS: [i64; 4] = [1, 2, 4, 8];
/// The most steps in a bar this plays (a bar of 8 beats).
const MAX_STEPS: usize = 32;
/// How far a Contour reaches from the middle of the range, as a part of the half range; the walk
/// about it is halved, so the shape is what is heard.
const CONTOUR_REACH: f64 = 0.7;
/// Where a phrase may end, in semitones above the tonic: a phrase alone, a call and its answer.
/// Every scale has a fifth, so a call always has somewhere to stay open.
const REST: [i32; 4] = [0, 3, 4, 7];
const OPEN: [i32; 2] = [2, 7];
const CLOSED: [i32; 1] = [0];

/// Where a contour is, from -1 (low) to 1 (high), `x` of the way through the phrase. 0 is Free.
fn contour(shape: u32, x: f64) -> f64 {
    match shape {
        1 => 2.0 * x - 1.0,
        2 => 1.0 - 2.0 * x,
        3 => 1.0 - 2.0 * libm::fabs(2.0 * x - 1.0),
        4 => 2.0 * libm::fabs(2.0 * x - 1.0) - 1.0,
        5 => libm::sin(2.0 * core::f64::consts::PI * x),
        _ => 0.0,
    }
}

/// A motif's most notes in a bar.
const MAX_NOTES: usize = MAX_STEPS;

/// What a bar plays, found from the ports and the bar's number.
#[derive(Clone, Copy)]
struct Bar {
    /// The step each note starts on, and how many.
    at: [u8; MAX_NOTES],
    count: usize,
    motif: u32,
    /// Scale steps added to the contour, for a repeat that is a sequence.
    lift: i32,
}

/// Everything the melody is made of, copied from the ports, so the clock can queue notes while it is read.
#[derive(Clone, Copy)]
struct Tune {
    seed: u32,
    key: i32,
    scale: usize,
    low: i32,
    high: i32,
    density: f64,
    repetition: f64,
    leap: f64,
    phrase: i64,
    per_bar: i64,
    held: u128,
    from_midi: bool,
    contour: u32,
    answer: bool,
}

impl Tune {
    /// Whether a bar is in an answer: the second phrase of each pair.
    fn answers(&self, bar: i64) -> bool {
        self.answer && bar.div_euclid(self.phrase).rem_euclid(2) == 1
    }

    /// The motif a bar has: the phrase's own, again or a new one. An answer has its call's.
    fn motif(&self, bar: i64) -> (u32, i32) {
        let bar = if self.answers(bar) { bar - self.phrase } else { bar };
        let phrase = bar.div_euclid(self.phrase);
        let within = bar.rem_euclid(self.phrase);
        let own = hash(self.seed, phrase as u32, 0x707);
        if within == 0 {
            return (own, 0);
        }
        if chance(self.seed ^ 0x2e9, bar as u32, 1) < self.repetition {
            // The same rhythm and contour, moved by a scale step or two: a sequence.
            let lifts = [0, 0, 1, -1, 2];
            (own, lifts[below(hash(self.seed ^ 0x2ea, bar as u32, 2), lifts.len() as u32) as usize])
        } else {
            (hash(self.seed ^ 0x2eb, bar as u32, 3), 0)
        }
    }

    /// Where the notes of a bar start. A pure function of the motif, so a repeat has the same rhythm.
    fn bar(&self, bar: i64) -> Bar {
        let (motif, lift) = self.motif(bar);
        let mut b = Bar { at: [0; MAX_NOTES], count: 0, motif, lift };
        let steps = (self.per_bar as usize).min(MAX_STEPS);
        for s in 0..steps {
            // The beat is the likeliest place for a note, then the eighth, then the sixteenth.
            let weight = if s == 0 { 1.0 } else if s % 4 == 0 { 0.9 } else if s % 2 == 0 { 0.55 } else { 0.25 };
            if chance(motif, s as u32, 0x4b1) < (weight * 2.0 * self.density).min(1.0) {
                b.at[b.count] = s as u8;
                b.count += 1;
            }
        }
        b
    }

    /// The chord a bar's strong beats are pulled to.
    fn chord(&self, bar: i64) -> Chord {
        match (self.from_midi, Chord::from_held(self.held)) {
            (true, Some(c)) => c,
            _ => Chord::progression(self.scale, self.key, bar),
        }
    }

    /// The lowest and highest unrolled scale indices that are inside Low to High.
    fn limits(&self) -> (i32, i32) {
        let low = scale::nearest(self.scale, self.key, self.low as f32);
        let mut lo = low;
        while scale::note(self.scale, self.key, lo) < self.low {
            lo += 1;
        }
        let mut hi = scale::nearest(self.scale, self.key, self.high as f32);
        while scale::note(self.scale, self.key, hi) > self.high {
            hi -= 1;
        }
        // A range too narrow for a scale note is the nearest note, anyway.
        if hi < lo {
            (low, low)
        } else {
            (lo, hi)
        }
    }

    /// Keep an index inside the range by bouncing off its ends.
    fn fold(&self, mut i: i32, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        for _ in 0..4 {
            if i > hi {
                i = 2 * hi - i;
            } else if i < lo {
                i = 2 * lo - i;
            } else {
                break;
            }
        }
        i.clamp(lo, hi)
    }

    /// The note (as an unrolled scale index) number `n` of a motif walks to.
    fn walk(&self, motif: u32, n: usize, lift: i32, lo: i32, hi: i32) -> i32 {
        let centre = (lo + hi) / 2;
        let mut i = self.fold(centre + below(hash(motif, 0x5a, 0), 7) as i32 - 3 + lift, lo, hi);
        for k in 1..=n {
            let u = chance(motif, k as u32, 0x3d);
            let size = if u < self.leap { 2 + below(hash(motif, k as u32, 0x3e), 3) as i32 } else { below(hash(motif, k as u32, 0x3f), 3) as i32 };
            // A tendency to turn back towards the middle, so the line does not climb away.
            let towards = if i > centre { -1 } else { 1 };
            let up = chance(motif, k as u32, 0x40) < if towards > 0 { 0.6 } else { 0.4 };
            i = self.fold(i + if up { size } else { -size }, lo, hi);
        }
        i
    }

    /// The scale index nearest `i` whose note is a tone of the chord, within the range, or `i` itself.
    fn to_chord(&self, i: i32, chord: &Chord, lo: i32, hi: i32) -> i32 {
        for d in [0, 1, -1, 2, -2] {
            let j = i + d;
            if j >= lo && j <= hi && chord.has(scale::note(self.scale, self.key, j)) {
                return j;
            }
        }
        i
    }

    /// The scale index in the range nearest `i` whose note is one of these intervals above the tonic.
    fn nearest_of(&self, intervals: &[i32], i: i32, lo: i32, hi: i32) -> Option<i32> {
        let mut best = None;
        for j in lo..=hi {
            let interval = (scale::note(self.scale, self.key, j) - self.key).rem_euclid(12);
            if intervals.contains(&interval) && best.map_or(true, |b: i32| (j - i).abs() < (b - i).abs()) {
                best = Some(j);
            }
        }
        best
    }

    /// The note for step `step` of bar `bar`, if one starts there, and its length in steps.
    fn note(&self, bar: i64, step: usize) -> Option<(u8, usize)> {
        let b = self.bar(bar);
        let n = (0..b.count).find(|&n| b.at[n] as usize == step)?;
        let (lo, hi) = self.limits();
        let last_bar_of_phrase = bar.rem_euclid(self.phrase) == self.phrase - 1;
        let last_note = n + 1 == b.count;
        let mut i = self.walk(b.motif, n, b.lift, lo, hi);
        if self.contour > 0 {
            let through = (bar.rem_euclid(self.phrase) * self.per_bar + step as i64) as f64 / (self.phrase * self.per_bar) as f64;
            let (centre, reach) = ((lo + hi) / 2, CONTOUR_REACH * 0.5 * (hi - lo) as f64);
            i = self.fold(centre + libm::round(reach * contour(self.contour, through)) as i32 + (i - centre) / 2, lo, hi);
        }
        if step % 4 == 0 {
            i = self.to_chord(i, &self.chord(bar), lo, hi);
        }
        if last_bar_of_phrase && last_note {
            // The cadence: the tonic, the third (minor or major, whichever the scale has) or the fifth of
            // the key, nearest where the line is. A call stays open and its answer closes; where
            // the range has no such note, they end as any phrase does.
            let ends: &[i32] = if !self.answer { &REST } else if self.answers(bar) { &CLOSED } else { &OPEN };
            i = self.nearest_of(ends, i, lo, hi).or_else(|| self.nearest_of(&REST, i, lo, hi)).unwrap_or(i);
        }
        let end = if n + 1 < b.count { b.at[n + 1] as usize } else { self.per_bar as usize };
        Some((scale::note(self.scale, self.key, i).clamp(0, 127) as u8, (end - step).max(1)))
    }
}

struct JigMelGen {
    p: [f32; param::COUNT],
    driver: Driver,
    held: u128,
    rerolls: u32,
    bar: f32,
    phrase: f32,
}

impl JigMelGen {
    fn tune(&self, per_bar: i64) -> Tune {
        let (a, b) = (self.p[param::LOW as usize] as i32, self.p[param::HIGH as usize] as i32);
        Tune {
            seed: hash(self.p[param::SEED as usize] as u32, self.rerolls, 0x3e1),
            key: self.p[param::KEY as usize] as i32,
            scale: SCALE_OF[(self.p[param::SCALE as usize] as usize).min(6)],
            low: a.min(b),
            high: a.max(b),
            density: self.p[param::DENSITY as usize] as f64 / 100.0,
            repetition: self.p[param::REPETITION as usize] as f64 / 100.0,
            leap: self.p[param::LEAP as usize] as f64 / 100.0,
            phrase: PHRASE_BARS[(self.p[param::PHRASE as usize] as usize).min(3)],
            per_bar,
            held: self.held,
            from_midi: self.p[param::HARMONY as usize] >= 0.5,
            contour: self.p[param::CONTOUR as usize] as u32,
            answer: self.p[param::ANSWER as usize] >= 0.5,
        }
    }
}

// Safety: numbers, and the clock types, all valid as zeros.
unsafe impl Plugin for JigMelGen {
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
            let per_bar = ((self.driver.beats_per_bar() / STEP + 0.5) as i64).clamp(1, MAX_STEPS as i64);
            let tune = self.tune(per_bar);
            let channel = self.p[param::CHANNEL as usize] as u8 - 1;
            let (mut bar_now, mut phrase_now) = (self.bar, self.phrase);
            let notes = &mut self.driver.notes;
            if tune.density > 0.0 {
                steps(t.beat, t.beats_per_frame, frames, STEP, 0.0, |k, frame| {
                    let bar = k.div_euclid(per_bar);
                    let step = k.rem_euclid(per_bar) as usize;
                    bar_now = bar as f32;
                    phrase_now = bar.div_euclid(tune.phrase) as f32;
                    if let Some((note, length)) = tune.note(bar, step) {
                        let accent = step % 4 == 0;
                        let velocity = 80 + if accent { 14 } else { 0 } + below(hash(tune.seed, bar as u32, step as u32 + 900), 10) as u8;
                        let off = t.beat + frame as f64 * t.beats_per_frame + length as f64 * STEP * 0.92;
                        notes.on(frame, channel, note, velocity, off);
                    }
                });
            }
            self.bar = bar_now;
            self.phrase = phrase_now;
        }
        self.driver.finish(frames, &mut io.midi);
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::PHRASE] = self.phrase;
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

jig_dsp::export_plugin!(JigMelGen);
