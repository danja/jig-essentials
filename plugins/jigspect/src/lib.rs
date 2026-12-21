// plugins/jigspect/src/lib.rs
//
// JigSpect: the sound is copied through untouched, and a window of it is
// measured into 128 log-spaced bands when the host asks for readings, once for
// the main input and once for the sidechain if one is connected. Slope and
// averaging are applied to those readings; peak hold is drawn by the editor.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::spectrum::{Spectrum, FLOOR_DB, HIGH_HZ, LOW_HZ};
use jig_dsp::{Io, Plugin};
use params::{param, reading};

const N: usize = 16384;
const H: usize = 8192;
const BANDS: usize = 128;
const SIZES: [usize; 4] = [2048, 4096, 8192, 16384];
/// The tilt is about this frequency.
const PIVOT_HZ: f32 = 1000.0;
/// At 100% averaging each reading keeps this share of the last.
const MAX_MEMORY: f32 = 0.92;

struct JigSpect {
    rate: f32,
    size: usize,
    averaging: f32,
    slope: f32,
    channel: usize,
    key_connected: bool,
    fresh: [bool; 2],
    main: Spectrum<N, H>,
    key: Spectrum<N, H>,
    shown: [[f32; BANDS]; 2],
}

fn pick(channel: usize, left: f32, right: f32) -> f32 {
    match channel {
        1 => left,
        2 => right,
        3 => 0.5 * (left + right),
        4 => 0.5 * (left - right),
        _ => 0.5 * (left + right),
    }
}

/// The centre of band `i`, in Hz.
fn centre(i: usize) -> f32 {
    LOW_HZ * libm::powf(HIGH_HZ / LOW_HZ, (i as f32 + 0.5) / BANDS as f32)
}

impl JigSpect {
    fn measure(&mut self, which: usize, out: &mut [f32]) {
        let mut bands = [0.0f32; BANDS];
        if which == 0 {
            self.main.read(self.size, &mut bands);
        } else {
            self.key.read(self.size, &mut bands);
        }
        let keep = self.averaging / 100.0 * MAX_MEMORY;
        for i in 0..BANDS {
            let tilt = self.slope * libm::log2f(centre(i) / PIVOT_HZ);
            let level = if bands[i] <= FLOOR_DB { FLOOR_DB } else { bands[i] + tilt };
            let shown = if self.fresh[which] { level } else { keep * self.shown[which][i] + (1.0 - keep) * level };
            self.shown[which][i] = shown;
            out[i] = shown;
        }
        self.fresh[which] = false;
    }
}

// Safety: numbers, bools and spectra, which are valid as zeros once init has run.
unsafe impl Plugin for JigSpect {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.main.init(rate);
        self.key.init(rate);
        self.fresh = [true; 2];
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::RESOLUTION => self.size = SIZES[libm::roundf(value) as usize % 4],
            param::AVERAGING => self.averaging = value,
            param::SLOPE => self.slope = value,
            param::CHANNEL => self.channel = libm::roundf(value) as usize,
            _ => {}
        }
    }

    fn set_key_connected(&mut self, connected: bool) {
        if connected && !self.key_connected {
            self.fresh[1] = true;
        }
        self.key_connected = connected;
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let (l, r) = (io.input[0][n], io.input[1][n]);
            io.output[0][n] = l;
            io.output[1][n] = r;
            let (l, r) = (if l.is_finite() { l } else { 0.0 }, if r.is_finite() { r } else { 0.0 });
            self.main.push(pick(self.channel, l, r));
            if self.key_connected {
                let (kl, kr) = (io.input[2][n], io.input[3][n]);
                let (kl, kr) = (if kl.is_finite() { kl } else { 0.0 }, if kr.is_finite() { kr } else { 0.0 });
                self.key.push(pick(self.channel, kl, kr));
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        let (main, key) = r.split_at_mut(reading::KEY0);
        self.measure(0, &mut main[reading::MAIN0..reading::MAIN0 + BANDS]);
        if self.key_connected {
            self.measure(1, &mut key[..BANDS]);
        } else {
            key[..BANDS].fill(FLOOR_DB);
        }
    }
}

jig_dsp::export_plugin!(JigSpect);
