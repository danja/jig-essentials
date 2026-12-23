// plugins/jigbeatgen/src/lib.rs
//
// JigBeatGen: a drum pattern from a style, written as MIDI on the sixteenth-note grid of the song.
// Every choice is a pure function of (seed, bar, step) and the cells the editor locked or forbade,
// so a loop, a jump and an offline render all play the same notes. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
mod styles;
#[cfg(test)]
mod tests;

use jig_dsp::clock::{steps, Driver};
use jig_dsp::random::{below, chance, hash};
use jig_dsp::{Io, Plugin, Transport};
use params::{param, reading, PORTS};
use styles::{weight, LANES, STEPS, STYLES, VELOCITY};

/// A sixteenth, in beats.
const STEP: f64 = 0.25;
const FILL_BARS: [i64; 4] = [0, 4, 8, 16];
const CRASH: u8 = 49;
/// A fill: the snare, then three toms.
const FILL_NOTES: [u8; 4] = [38, 50, 47, 45];
/// Hits last this long, in beats, and an open hat or cymbal longer.
const SHORT: f64 = 0.12;
const LONG: f64 = 0.45;
/// A cell of the grid: left to the pattern, always played, or never played.
pub const AUTO: u8 = 0;
pub const LOCK: u8 = 1;
pub const FORBID: u8 = 2;
const CELLS: usize = LANES * STEPS;
/// Marks the cells in saved state, after the four bytes of the reroll count.
const CELLS_TAG: u8 = b'L';
/// Editor messages: set one cell (tag, lane, step, value), or clear them all (tag).
const SET_CELL: u8 = b'C';
const CLEAR: u8 = b'X';

/// What a hit is chosen from, copied from the ports and the cells, so it can be asked while the
/// notes are queued and again for the readings.
#[derive(Clone, Copy)]
struct Pattern {
    style: usize,
    density: f64,
    variation: f64,
    fill: i64,
    seed: u32,
    per_bar: i64,
    cells: [u8; CELLS],
}

/// One hit: the note, its velocity before humanising, its length in beats, and a tag that
/// seeds its humanising.
type Hit = (u8, f64, f64, u32);

impl Pattern {
    /// Whether the last beat of `bar` is a fill.
    fn in_fill(&self, bar: i64, step: i64) -> bool {
        self.fill > 0 && (bar + 1) % self.fill == 0 && step >= self.per_bar - 4
    }

    /// The hit on `lane` at `step` of `bar`, if there is one.
    fn hit(&self, bar: i64, step: i64, lane: usize) -> Option<Hit> {
        if self.density <= 0.0 {
            return None;
        }
        let (seed, per_bar) = (self.seed, self.per_bar);
        let note = STYLES[self.style].notes[lane];
        if self.in_fill(bar, step) {
            // Hats stop; the snare and the toms roll. The fill is not changed by the cells.
            if lane == 1 {
                let u = chance(seed ^ 0xf111, bar as u32, step as u32);
                if u < 0.55 + 0.4 * self.density {
                    let pick = below(hash(seed ^ 0xf112, bar as u32, step as u32), FILL_NOTES.len() as u32) as usize;
                    let ramp = (step - (per_bar - 4)) as f64 / 3.0;
                    return Some((FILL_NOTES[pick], 74.0 + 38.0 * ramp, SHORT, step as u32));
                }
            } else if lane == 0 && step == per_bar - 4 {
                return Some((note, VELOCITY[0] as f64, SHORT, 0xb0));
            }
            return None;
        }
        let at = step as usize % STEPS;
        let length = if lane == 3 || lane == 6 { LONG } else { SHORT };
        let tag = lane as u32 * 64 + step as u32;
        match self.cells[lane * STEPS + at] {
            FORBID => return None,
            LOCK => return Some((note, VELOCITY[lane] as f64, length, tag)),
            _ => {}
        }
        let w = weight(self.style, lane, at);
        if w <= 0.0 {
            return None;
        }
        // A hit plays if its chance is under what the density allows: the core always at half and up.
        let allow = (w * 2.0 * self.density).min(1.0);
        let fixed = chance(seed, lane as u32, at as u32);
        let changing = chance(seed ^ 0xbeef, bar as u32, lane as u32 * 64 + (step as u32 % 64));
        let use_bar = chance(seed ^ 0xcafe, bar as u32, lane as u32 * 64 + (step as u32 % 64)) < self.variation;
        let u = if use_bar { changing } else { fixed };
        if u >= allow {
            return None;
        }
        Some((note, VELOCITY[lane] as f64 * if w >= 1.0 { 1.0 } else { 0.78 }, length, tag))
    }
}

struct JigBeatGen {
    p: [f32; param::COUNT],
    driver: Driver,
    rerolls: u32,
    cells: [u8; CELLS],
    bar: f32,
    step: f32,
    per_bar: i64,
}

impl JigBeatGen {
    fn seed(&self) -> u32 {
        hash(self.p[param::SEED as usize] as u32, self.rerolls, 0x5eed)
    }

    fn pattern(&self, per_bar: i64) -> Pattern {
        Pattern {
            style: (self.p[param::STYLE as usize] as usize).min(STYLES.len() - 1),
            density: self.p[param::DENSITY as usize] as f64 / 100.0,
            variation: self.p[param::VARIATION as usize] as f64 / 100.0,
            fill: FILL_BARS[(self.p[param::FILL as usize] as usize).min(3)],
            seed: self.seed(),
            per_bar,
            cells: self.cells,
        }
    }
}

// Safety: numbers, arrays and the clock types, all valid as zeros (a zero cell is AUTO).
unsafe impl Plugin for JigBeatGen {
    fn init(&mut self, _rate: f32) {
        self.rerolls = 0;
        self.cells = [AUTO; CELLS];
        self.per_bar = STEPS as i64;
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
        // A press of Reroll is the edge up.
        if index == param::REROLL && value >= 0.5 && self.p[i] < 0.5 {
            self.rerolls = self.rerolls.wrapping_add(1);
        }
        self.p[i] = value;
    }

    fn set_transport(&mut self, t: &Transport) {
        self.driver.set_transport(t);
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.driver.begin();
        if self.driver.running() {
            let t = self.driver.transport;
            let per_bar = ((self.driver.beats_per_bar() / STEP + 0.5) as i64).max(1);
            self.per_bar = per_bar;
            let pattern = self.pattern(per_bar);
            let humanise = self.p[param::HUMANISE as usize] as f64 / 100.0;
            let swing = self.p[param::SWING as usize] as f64 / 100.0;
            let channel = self.p[param::CHANNEL as usize] as u8 - 1;
            let seed = pattern.seed;
            let notes = &mut self.driver.notes;
            let (mut bar_now, mut step_now) = (self.bar, self.step);
            steps(t.beat, t.beats_per_frame, frames, STEP, swing * 0.5 * STEP, |k, frame| {
                let bar = k.div_euclid(per_bar);
                let step = k.rem_euclid(per_bar);
                bar_now = bar as f32;
                step_now = step as f32;
                if pattern.density <= 0.0 {
                    return;
                }
                let mut on = |note: u8, velocity: f64, length: f64, tag: u32| {
                    let jitter = (chance(seed, bar as u32, 0x100 + tag) - 0.5) * 2.0 * humanise * 24.0;
                    let v = (velocity + jitter).clamp(1.0, 127.0) as u8;
                    notes.on(frame, channel, note, v, t.beat + (frame as f64) * t.beats_per_frame + length);
                };
                if pattern.fill > 0 && bar > 0 && bar % pattern.fill == 0 && step == 0 {
                    on(CRASH, 108.0, LONG * 2.0, 0xc0);
                }
                for lane in 0..LANES {
                    if let Some((note, velocity, length, tag)) = pattern.hit(bar, step, lane) {
                        on(note, velocity, length, tag);
                    }
                }
            });
            self.bar = bar_now;
            self.step = step_now;
        }
        self.driver.finish(frames, &mut io.midi);
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::BAR] = self.bar;
        r[reading::STEP] = self.step;
        // The current bar as the module will play it, and the cells, as one 16-bit mask a lane.
        let pattern = self.pattern(self.per_bar.max(1));
        let bar = self.bar as i64;
        for lane in 0..LANES {
            let (mut hits, mut locks, mut forbids) = (0u32, 0u32, 0u32);
            for step in 0..STEPS {
                if (step as i64) < pattern.per_bar && pattern.hit(bar, step as i64, lane).is_some() {
                    hits |= 1 << step;
                }
                match self.cells[lane * STEPS + step] {
                    LOCK => locks |= 1 << step,
                    FORBID => forbids |= 1 << step,
                    _ => {}
                }
            }
            r[reading::HITS_1 + lane] = hits as f32;
            r[reading::LOCKS_1 + lane] = locks as f32;
            r[reading::FORBIDS_1 + lane] = forbids as f32;
            r[reading::NOTE_1 + lane] = STYLES[pattern.style].notes[lane] as f32;
        }
    }

    fn save_state(&mut self, out: &mut [u8]) -> usize {
        out[..4].copy_from_slice(&self.rerolls.to_le_bytes());
        // The host's buffer is STATE_BYTES; a smaller one keeps the reroll count only.
        if out.len() < 5 + CELLS {
            return 4;
        }
        out[4] = CELLS_TAG;
        out[5..5 + CELLS].copy_from_slice(&self.cells);
        5 + CELLS
    }

    /// Four bytes of reroll count (all a project saved before 2026-12-22 has), then optionally
    /// the tag and one byte a cell. Cells that do not parse leave every cell to the pattern.
    fn load_state(&mut self, bytes: &[u8]) -> bool {
        let Some(b) = bytes.get(..4) else { return false };
        self.rerolls = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        self.cells = [AUTO; CELLS];
        if let Some(cells) = bytes.get(5..5 + CELLS) {
            if bytes[4] == CELLS_TAG && cells.iter().all(|&c| c <= FORBID) {
                self.cells.copy_from_slice(cells);
            }
        }
        true
    }

    fn message(&mut self, bytes: &[u8]) {
        match *bytes {
            [SET_CELL, lane, step, value] if (lane as usize) < LANES && (step as usize) < STEPS && value <= FORBID => {
                self.cells[lane as usize * STEPS + step as usize] = value;
            }
            [CLEAR] => self.cells = [AUTO; CELLS],
            _ => {}
        }
    }
}

jig_dsp::export_plugin!(JigBeatGen);
