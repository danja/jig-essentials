// plugins/jigpitch/src/lib.rs
//
// JigPitch: Live mode is a two-tap sweeping delay (shift.rs, LiveShifter);
// Quality mode is an STFT phase vocoder with a cepstral envelope, so the
// formants can stay put or move on their own (PhaseVocoder). The two modes
// have different latencies, so a switch is made in silence: fade out, flip,
// fade in. Both channels run the same engine with the same numbers, so the
// image holds. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{CrossfadeDelay, Io, LiveShifter, Mix, Output, PhaseVocoder, Plugin, Smoother, SMOOTH_MS};
use params::param;

type Vocoder = PhaseVocoder<2048, 1024, 1025>;
const QUALITY_LATENCY: usize = Vocoder::LATENCY;
/// The dip when the mode changes: quick, since the sound is on its way out.
const DIP_MS: f32 = 5.0;

struct JigPitch {
    rate: f32,
    quality: bool,
    wanted: bool,
    formants: bool,
    semitones: f32,
    cents: f32,
    lifter: usize,
    pitch: Smoother,
    formant_shift: Smoother,
    gate: Smoother,
    live: [LiveShifter<8192>; 2],
    vocoder: [Vocoder; 2],
    dry: [CrossfadeDelay<4096>; 2],
    mix: Mix,
    output: Output,
}

impl JigPitch {
    fn latency_of(&self, quality: bool) -> usize {
        if quality { QUALITY_LATENCY } else { self.live[0].latency() }
    }

    /// Flip to the wanted mode. The sound has faded to nothing, so a click cannot be heard.
    fn flip(&mut self) {
        self.quality = self.wanted;
        let latency = self.latency_of(self.quality);
        for c in 0..2 {
            self.live[c].reset();
            self.vocoder[c].reset();
            self.dry[c].reset(latency);
        }
    }
}

fn ratio(semitones: f64) -> f64 {
    libm::exp(semitones * core::f64::consts::LN_2 / 12.0)
}

// Safety: numbers, Smoothers, bools and the shifters, which are valid as zeros once init has run.
unsafe impl Plugin for JigPitch {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.quality = true;
        self.wanted = true;
        self.formants = true;
        self.lifter = ((rate / 1000.0) as usize).clamp(8, 200);
        self.pitch.set_time(rate, SMOOTH_MS);
        self.formant_shift.set_time(rate, SMOOTH_MS);
        self.gate.set_time(rate, DIP_MS);
        for c in 0..2 {
            self.live[c].init(rate);
            self.vocoder[c].init();
            self.dry[c].set_fade((0.005 * rate) as usize);
        }
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        self.pitch.reset(self.pitch.target());
        self.formant_shift.reset(self.formant_shift.target());
        self.gate.reset(1.0);
        self.flip();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::SEMITONES => {
                self.semitones = libm::roundf(value);
                self.pitch.set_target(self.semitones + self.cents / 100.0);
            }
            param::CENTS => {
                self.cents = value;
                self.pitch.set_target(self.semitones + self.cents / 100.0);
            }
            param::QUALITY => {
                self.wanted = value >= 0.5;
                if self.wanted != self.quality {
                    self.gate.set_target(0.0);
                } else {
                    self.gate.set_target(1.0);
                }
            }
            param::FORMANTS => self.formants = value >= 0.5,
            param::FORMANT_SHIFT => self.formant_shift.set_target(value),
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn latency(&self) -> u32 {
        self.latency_of(self.quality) as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            if self.wanted != self.quality && self.gate.value() < 1.0e-3 {
                self.flip();
                io.latency_offset = n as u32;
                self.gate.set_target(1.0);
            }
            let (st, fs) = (self.pitch.next() as f64, self.formant_shift.next() as f64);
            let gate = self.gate.next();
            let r = ratio(st);
            let fr = if self.formants { ratio(fs) } else { 1.0 };
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                let x = io.input[c][n];
                let x = if x.is_finite() { x } else { 0.0 };
                let wet = if self.quality { self.vocoder[c].process(x, r, self.formants, fr, self.lifter) } else { self.live[c].process(x, r) };
                let dry = self.dry[c].process(x);
                io.output[c][n] = (Mix::blend(wet as f64, dry as f64, mix) * level * gate as f64) as f32;
            }
        }
    }

}

jig_dsp::export_plugin!(JigPitch);
