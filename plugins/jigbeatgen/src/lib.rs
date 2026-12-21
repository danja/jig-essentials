// plugins/jigbeatgen/src/lib.rs
//
// JigBeatGen: a drum pattern from a style, written as MIDI on the sixteenth-note grid of the song.
// Every choice is a pure function of (seed, bar, step), so a loop, a jump and an offline render all
// play the same notes. design.md is the plan.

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

struct JigBeatGen {
    p: [f32; param::COUNT],
    driver: Driver,
    rerolls: u32,
    bar: f32,
    step: f32,
}

impl JigBeatGen {
    fn seed(&self) -> u32 {
        hash(self.p[param::SEED as usize] as u32, self.rerolls, 0x5eed)
    }
}

// Safety: numbers and the clock types, all valid as zeros.
unsafe impl Plugin for JigBeatGen {
    fn init(&mut self, _rate: f32) {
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
            let per_bar = (self.driver.beats_per_bar() / STEP + 0.5) as i64;
            let style = self.p[param::STYLE as usize] as usize;
            let density = self.p[param::DENSITY as usize] as f64 / 100.0;
            let variation = self.p[param::VARIATION as usize] as f64 / 100.0;
            let humanise = self.p[param::HUMANISE as usize] as f64 / 100.0;
            let fill = FILL_BARS[(self.p[param::FILL as usize] as usize).min(3)];
            let swing = self.p[param::SWING as usize] as f64 / 100.0;
            let channel = self.p[param::CHANNEL as usize] as u8 - 1;
            let seed = self.seed();
            let notes = &mut self.driver.notes;
            let (mut bar_now, mut step_now) = (self.bar, self.step);
            steps(t.beat, t.beats_per_frame, frames, STEP, swing * 0.5 * STEP, |k, frame| {
                let bar = k.div_euclid(per_bar);
                let step = k.rem_euclid(per_bar);
                bar_now = bar as f32;
                step_now = step as f32;
                if density <= 0.0 {
                    return;
                }
                let on = |notes: &mut jig_dsp::clock::Notes, note: u8, velocity: f64, length: f64, tag: u32| {
                    let jitter = (chance(seed, bar as u32, 0x100 + tag) - 0.5) * 2.0 * humanise * 24.0;
                    let v = (velocity + jitter).clamp(1.0, 127.0) as u8;
                    notes.on(frame, channel, note, v, t.beat + (frame as f64) * t.beats_per_frame + length);
                };
                let in_fill = fill > 0 && (bar + 1) % fill == 0 && step >= per_bar - 4;
                if fill > 0 && bar > 0 && bar % fill == 0 && step == 0 {
                    on(notes, CRASH, 108.0, LONG * 2.0, 0xc0);
                }
                for lane in 0..LANES {
                    let note = STYLES[style].notes[lane];
                    if in_fill {
                        // Hats stop; the snare and the toms roll.
                        if lane == 1 {
                            let u = chance(seed ^ 0xf111, bar as u32, step as u32);
                            if u < 0.55 + 0.4 * density {
                                let pick = below(hash(seed ^ 0xf112, bar as u32, step as u32), FILL_NOTES.len() as u32) as usize;
                                let ramp = (step - (per_bar - 4)) as f64 / 3.0;
                                on(notes, FILL_NOTES[pick], 74.0 + 38.0 * ramp, SHORT, step as u32);
                            }
                        } else if lane == 0 && step == per_bar - 4 {
                            on(notes, note, VELOCITY[0] as f64, SHORT, 0xb0);
                        }
                        continue;
                    }
                    let w = weight(style, lane, step as usize % STEPS);
                    if w <= 0.0 {
                        continue;
                    }
                    // A hit plays if its chance is under what the density allows: the core always at half and up.
                    let allow = (w * 2.0 * density).min(1.0);
                    let fixed = chance(seed, lane as u32, (step as usize % STEPS) as u32);
                    let changing = chance(seed ^ 0xbeef, bar as u32, lane as u32 * 64 + (step as u32 % 64));
                    let use_bar = chance(seed ^ 0xcafe, bar as u32, lane as u32 * 64 + (step as u32 % 64)) < variation;
                    let u = if use_bar { changing } else { fixed };
                    if u < allow {
                        let velocity = VELOCITY[lane] as f64 * if w >= 1.0 { 1.0 } else { 0.78 };
                        let length = if lane == 3 || lane == 6 { LONG } else { SHORT };
                        on(notes, note, velocity, length, lane as u32 * 64 + step as u32);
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

jig_dsp::export_plugin!(JigBeatGen);
