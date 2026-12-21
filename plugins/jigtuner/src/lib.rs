// plugins/jigtuner/src/lib.rs
//
// JigTuner: two YIN detectors (pitch.rs) hear the mono sum, one that reaches
// down to the lowest notes and one that is reliable for the rest; the one in
// charge gives a coarse pitch which a refiner at the full sample rate turns
// into one good to a fraction of a cent. The sound is passed through untouched
// unless Mute is on. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::pitch::{Refiner, Yin};
use jig_dsp::{Io, Plugin, Smoother, SMOOTH_MS};
use params::{param, reading};

/// The decimated rates of the two detectors, and of the low one in Low range.
const MAIN_RATE: f32 = 12000.0;
const LOW_RATE: f32 = 8000.0;
const BASS_RATE: f32 = 6000.0;
/// A pitch below this is the low detector's to give; above, the main one's.
const LOW_BELOW_HZ: f32 = 60.0;
const CLEAR: f32 = 0.85;
/// A note stays on the display this long (in 5 ms estimates) after the sound stops.
const HOLD_ESTIMATES: usize = 60;
/// The refiner runs every this many estimates: it is the dear part.
const REFINE_EVERY: usize = 3;

struct JigTuner {
    rate: f32,
    reference: f32,
    bass: bool,
    low: Yin,
    main: Yin,
    refiner: Refiner,
    estimates: usize,
    quiet: usize,
    hz: f32,
    confidence: f32,
    gain: Smoother,
}

impl JigTuner {
    fn hear(&mut self) {
        self.estimates += 1;
        let (low_hz, main_hz) = (self.low.hz(), self.main.hz());
        let (hz, clarity, reach) = if low_hz > 0.0 && low_hz < LOW_BELOW_HZ && self.low.clarity() > CLEAR {
            (low_hz, self.low.clarity(), (self.rate / if self.bass { BASS_RATE } else { LOW_RATE }) as usize + 4)
        } else if main_hz > 0.0 && self.main.clarity() > CLEAR {
            (main_hz, self.main.clarity(), (self.rate / MAIN_RATE) as usize + 4)
        } else {
            self.quiet += 1;
            if self.quiet > HOLD_ESTIMATES {
                self.hz = 0.0;
                self.confidence = 0.0;
            }
            return;
        };
        self.quiet = 0;
        self.confidence = clarity;
        if self.hz == 0.0 || self.estimates % REFINE_EVERY == 0 {
            self.hz = self.refiner.refine(self.rate, hz, reach);
        }
    }
}

// Safety: numbers and detectors, valid as zeros once init has run.
unsafe impl Plugin for JigTuner {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.reference = 440.0;
        self.main.init_for(rate, MAIN_RATE);
        self.low.init_for(rate, LOW_RATE);
        self.refiner.reset();
        self.gain.set_time(rate, SMOOTH_MS);
        self.gain.reset(1.0);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        self.gain.reset(self.gain.target());
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::REFERENCE => self.reference = value,
            param::MUTE => self.gain.set_target(if value >= 0.5 { 0.0 } else { 1.0 }),
            param::RANGE => {
                let bass = value < 0.5;
                if bass != self.bass || self.low.hz() == 0.0 {
                    self.bass = bass;
                    self.low.init_for(self.rate, if bass { BASS_RATE } else { LOW_RATE });
                }
            }
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let (l, r) = (io.input[0][n], io.input[1][n]);
            let gain = self.gain.next();
            io.output[0][n] = l * gain;
            io.output[1][n] = r * gain;
            let mono = 0.5 * (if l.is_finite() { l } else { 0.0 } + if r.is_finite() { r } else { 0.0 });
            self.refiner.push(mono);
            self.low.push(mono);
            if self.main.push(mono) {
                self.hear();
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        if self.hz > 0.0 {
            // log, not log2: libm's log2 links a table the data guard counts.
            let midi = 69.0 + 12.0 * libm::log(self.hz as f64 / self.reference as f64) / core::f64::consts::LN_2;
            let nearest = libm::round(midi);
            r[reading::NOTE] = nearest as f32;
            r[reading::CENTS] = ((midi - nearest) * 100.0) as f32;
        } else {
            r[reading::NOTE] = -1.0;
            r[reading::CENTS] = 0.0;
        }
        r[reading::HZ] = self.hz;
        r[reading::CONFIDENCE] = self.confidence;
    }
}

jig_dsp::export_plugin!(JigTuner);
