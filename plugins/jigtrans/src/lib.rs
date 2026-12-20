// plugins/jigtrans/src/lib.rs
//
// JigTrans: a level-independent transient shaper. A mono sum (high-passed for
// detection only) feeds a fast and a slow RMS reading. Their difference in dB
// is positive while a note is starting and negative while it decays, and does
// not change when the input is scaled. Sensitivity sets the difference at
// which the full Attack or Sustain gain is reached. An optional 4x clipper
// follows; the dry path for Mix is delayed to match it. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{db_to_gain, Clipper, CrossfadeDelay, Io, KeyHighPass, Mix, Oversampler, Output, Plugin, Rms, Shape, Smoother};
use jig_dsp::dynamics::FLOOR_DB;
use params::{param, reading, PORTS};

const FAST_MS: f32 = 3.0;
const SLOW_MS: f32 = 30.0;
/// The gain follows the detector over about this long, which keeps a ripple in
/// the readings of a low note out of the audio.
const GAIN_MS: f32 = 2.0;
/// The difference at 0% and at 100% sensitivity, in dB.
const WIDEST_DB: f32 = 12.0;
const NARROWEST_DB: f32 = 1.5;
/// Room for the clipper's delay at 192 kHz.
const ALIGN: usize = 64;

struct JigTrans {
    rate: f32,
    attack_gain: f32,
    sustain_gain: f32,
    reference: f32,
    fast: Rms,
    slow: Rms,
    detect: KeyHighPass,
    gain: Smoother,
    shape: Option<Shape>,
    oversampler: [Oversampler; 2],
    clipper: [Clipper; 2],
    align: [CrossfadeDelay<ALIGN>; 2],
    mix: Mix,
    output: Output,
    last_gain: f32,
}

impl JigTrans {
    fn clip_latency(&self) -> usize {
        if self.shape.is_none() {
            return 0;
        }
        let os = &self.oversampler[0];
        libm::round(os.latency() + 0.5 / os.factor() as f64) as usize
    }
}

// Safety: numbers and Smoothers are valid as zeros; Oversampler, Clipper and
// KeyHighPass are not, and init rebuilds them.
unsafe impl Plugin for JigTrans {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.fast.set_time(rate, FAST_MS);
        self.slow.set_time(rate, SLOW_MS);
        self.detect.init();
        self.gain.set_time(rate, GAIN_MS);
        self.oversampler = [Oversampler::new(), Oversampler::new()];
        self.clipper = [Clipper::new(), Clipper::new()];
        for c in 0..2 {
            self.oversampler[c].set_factor(4);
            self.align[c].set_fade((0.005 * rate) as usize);
            self.align[c].reset(0);
        }
        self.mix.init(rate, PORTS[param::MIX as usize][0]);
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, PORTS[i][0]);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        match index {
            param::ATTACK_GAIN => self.attack_gain = value,
            param::SUSTAIN_GAIN => self.sustain_gain = value,
            param::SENSITIVITY => {
                // Geometric between the two ends, so each step of the control is as audible.
                let t = value / 100.0;
                self.reference = WIDEST_DB * libm::powf(NARROWEST_DB / WIDEST_DB, t);
            }
            param::DETECT_HPF => self.detect.set(self.rate as f64, if value > 50.0 { value as f64 } else { 0.0 }),
            param::CLIP => {
                let shape = match libm::roundf(value) as i32 {
                    1 => Some(Shape::Soft),
                    2 => Some(Shape::Hard),
                    _ => None,
                };
                if shape != self.shape {
                    self.shape = shape;
                    for c in 0..2 {
                        self.oversampler[c].reset();
                        self.clipper[c].reset();
                        if let Some(shape) = shape {
                            self.clipper[c].set(shape, 1.0);
                        }
                    }
                    let delay = self.clip_latency();
                    for a in &mut self.align {
                        a.set_delay(delay);
                    }
                }
            }
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn latency(&self) -> u32 {
        self.clip_latency() as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            let mono = 0.5 * (x[0] as f64 + x[1] as f64);
            let heard = self.detect.process([mono, mono])[0];
            let square = heard * heard;
            let d = self.fast.push_square(square) - self.slow.push_square(square);
            // From the floor, both read the same: nothing to shape.
            let d = if self.fast.level() <= FLOOR_DB { 0.0 } else { d };
            let target = if d > 0.0 {
                self.attack_gain * (d / self.reference).min(1.0)
            } else {
                self.sustain_gain * (-d / self.reference).min(1.0)
            };
            self.gain.set_target(target);
            let gain_db = self.gain.next();
            self.last_gain = gain_db;
            let factor = if gain_db == 0.0 { 1.0 } else { db_to_gain(gain_db) as f64 };

            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                let dry = self.align[c].process(x[c]) as f64;
                let shaped = x[c] as f64 * factor;
                let wet = if self.shape.is_some() {
                    let clipper = &mut self.clipper[c];
                    self.oversampler[c].process(shaped as f32, |s| clipper.process(s)) as f64
                } else {
                    shaped
                };
                io.output[c][n] = (Mix::blend(wet, dry, mix) * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::GAIN] = self.last_gain;
    }
}

jig_dsp::export_plugin!(JigTrans);
