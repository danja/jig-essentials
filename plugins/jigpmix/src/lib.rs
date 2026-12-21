// plugins/jigpmix/src/lib.rs
//
// JigPMix: a gate that opens or closes at the edges of a unit of the song (a beat, a bar, two, four),
// by a chance that is a function of (seed, reroll, group, unit number). A part of rank r plays when
// that chance is under the probability raised to r, so with matching probabilities and timing every part of lower rank plays
// whenever one of higher rank does. The gain moves linearly over Fade from the frame of the edge.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::random::{chance, hash};
use jig_dsp::{Io, Plugin, Transport};
use params::{param, reading, PORTS};

/// Beats in each Unit, with the bar left for the transport to say.
const UNIT_BARS: [f64; 4] = [0.0, 1.0, 2.0, 4.0];
/// A frame's fraction of rounding in finding the unit a frame is in, so an edge at an exact frame is on it.
const EPS: f64 = 1.0e-3;

struct JigPMix {
    rate: f64,
    p: [f32; param::COUNT],
    transport: Transport,
    rerolls: u32,
    gain: f64,
    /// Whether the last frame was in a playing unit, and the unit it was in.
    open: bool,
    unit: f64,
}

impl JigPMix {
    /// Whether the part plays in unit `unit` (counted from the start of the song).
    fn plays(&self, unit: i64) -> bool {
        let probability = self.p[param::PROBABILITY as usize] as f64 / 100.0;
        if probability >= 1.0 {
            return true;
        }
        let hold = self.p[param::HOLD as usize] as i64;
        let slot = unit.div_euclid(hold.max(1));
        let seed = hash(self.p[param::SEED as usize] as u32, self.rerolls, 0x9a1);
        let group = self.p[param::GROUP as usize] as u32;
        let rank = self.p[param::RANK as usize] as i32;
        chance(seed, group, slot as u32) < libm::pow(probability, rank as f64)
    }
}

// Safety: numbers and a Transport, all valid as zeros once init has run.
unsafe impl Plugin for JigPMix {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.rerolls = 0;
        self.gain = 1.0;
        self.open = true;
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
        self.transport = *t;
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let t = self.transport;
        let unit_choice = (self.p[param::UNIT as usize] as usize).min(3);
        let beats_per_bar = if t.beats_per_bar >= 1.0 { t.beats_per_bar } else { 4.0 };
        let unit_beats = if unit_choice == 0 { 1.0 } else { UNIT_BARS[unit_choice] * beats_per_bar };
        let fade = self.p[param::FADE as usize] as f64 * 0.001 * self.rate;
        let step = if fade >= 1.0 { 1.0 / fade } else { 1.0 };
        let mute_stopped = self.p[param::STOPPED_MUTE as usize] >= 0.5;
        let running = t.playing && t.beats_per_frame > 0.0;
        let mut last_unit = None;
        for n in 0..frames {
            let (open, unit) = if running {
                let u = libm::floor((t.beat + (n as f64 + EPS) * t.beats_per_frame) / unit_beats);
                // Parameters are fixed within this call, so only hash each unit once.
                let open = if last_unit == Some(u) { self.open } else { self.plays(u as i64) };
                last_unit = Some(u);
                (open, u)
            } else {
                (!mute_stopped, self.unit)
            };
            self.open = open;
            self.unit = unit;
            let target = if open { 1.0 } else { 0.0 };
            if self.gain < target {
                self.gain = (self.gain + step).min(target);
            } else if self.gain > target {
                self.gain = (self.gain - step).max(target);
            }
            for c in 0..2 {
                let x = io.input[c][n];
                io.output[c][n] = if self.gain == 1.0 { x } else { (x as f64 * self.gain) as f32 };
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::PLAYING] = self.open as u8 as f32;
        r[reading::UNIT] = self.unit as f32;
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

jig_dsp::export_plugin!(JigPMix);
