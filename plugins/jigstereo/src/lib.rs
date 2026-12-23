// plugins/jigstereo/src/lib.rs
//
// JigStereo: the stereo image. In order: spread (an allpass chain on the mid,
// added to the side, or a Haas delay on the right), mid/side, width, bass
// mono (the side is high-passed by a Linkwitz-Riley split, and the mid goes
// through the same split summed, so both have the same phase), rotation and
// balance. With nothing changed the signal takes a direct path, so the
// default is bit-transparent. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{Biquad, Crossover, CrossfadeDelay, Io, Output, Plugin, Scatter, Smoother, SCATTER, SMOOTH_MS};
use params::{param, reading};

const HAAS_MAX_MS: f32 = 20.0;
/// Room for 20 ms at 96 kHz.
const HAAS: usize = 2048;
const AVERAGE_SECONDS: f64 = 0.3;
/// Allpass corners for decorrelation, and their Q. Spaced to give the phase
/// a different turn in each octave or so.
const ALLPASS_HZ: [f64; 6] = [90.0, 250.0, 700.0, 1800.0, 4500.0, 9500.0];
const ALLPASS_Q: f64 = 0.6;

struct JigStereo {
    rate: f32,
    width: Smoother,
    spread: Smoother,
    haas: bool,
    balance: Smoother,
    rotation: Smoother,
    bass_blend: Smoother,
    bass_hz: f32,
    split: [Crossover; 2],
    chain: [Biquad; 6],
    delay: CrossfadeDelay<HAAS>,
    output: Output,
    average: f64,
    squares: [f64; 2],
    product: f64,
    scatter: Scatter,
}

impl JigStereo {
    fn set_bass(&mut self, hz: f32) {
        self.bass_hz = hz;
        self.bass_blend.set_target(if hz > 20.0 { 1.0 } else { 0.0 });
        for s in &mut self.split {
            s.set(self.rate as f64, 2, [hz.max(20.0) as f64, 1000.0, 2000.0]);
        }
    }
}

// Safety: numbers and Smoothers; the crossovers, allpasses and delay need
// init, which rebuilds them.
unsafe impl Plugin for JigStereo {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        for s in [&mut self.width, &mut self.spread, &mut self.balance, &mut self.rotation, &mut self.bass_blend] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.split = [Crossover::new(), Crossover::new()];
        for (f, hz) in self.chain.iter_mut().zip(ALLPASS_HZ) {
            f.set_allpass(rate as f64, hz.min(0.45 * rate as f64), ALLPASS_Q);
        }
        self.delay.set_fade((0.005 * rate) as usize);
        self.delay.reset(0);
        self.average = libm::exp(-1.0 / (AVERAGE_SECONDS * rate as f64));
        self.scatter.init(rate);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        for s in [&mut self.width, &mut self.spread, &mut self.balance, &mut self.rotation, &mut self.bass_blend] {
            s.reset(s.target());
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::WIDTH => self.width.set_target(value / 100.0),
            param::BASS_MONO => self.set_bass(value),
            param::BALANCE => self.balance.set_target(value / 100.0),
            param::ROTATION => self.rotation.set_target(value * core::f32::consts::PI / 180.0),
            param::SPREAD => {
                self.spread.set_target(value / 100.0);
                self.delay.set_delay(libm::roundf(value / 100.0 * HAAS_MAX_MS * 0.001 * self.rate) as usize);
            }
            param::SPREAD_MODE => {
                self.haas = value >= 0.5;
                self.set_param(param::SPREAD, self.spread.target() * 100.0);
            }
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let (l, r) = (io.input[0][n], io.input[1][n]);
            let (l, r) = (if l.is_finite() { l } else { 0.0 }, if r.is_finite() { r } else { 0.0 });
            let (width, spread, blend) = (self.width.next(), self.spread.next(), self.bass_blend.next());
            let (balance, rotation, level) = (self.balance.next(), self.rotation.next(), self.output.next());

            let mut l = l as f64;
            let mut r = r as f64;
            if self.haas {
                // Haas: only the right is delayed, and the delay's own amount is the control.
                r = self.delay.process(r as f32) as f64;
            }
            let spreading = !self.haas && spread > 0.0;
            if width != 1.0 || blend != 0.0 || spreading {
                let mid = 0.5 * (l + r);
                let mut side = 0.5 * (l - r);
                if spreading {
                    let mut a = mid;
                    for f in &mut self.chain {
                        a = f.process(a);
                    }
                    side += spread as f64 * a;
                }
                side *= width as f64;
                let mut mid_out = mid;
                if blend != 0.0 || self.bass_hz > 20.0 {
                    let m = self.split[0].process(mid);
                    let s = self.split[1].process(side);
                    let mid_split = m[0] + m[1];
                    mid_out = mid + (mid_split - mid) * blend as f64;
                    side += (s[1] - side) * blend as f64;
                }
                l = mid_out + side;
                r = mid_out - side;
            }
            if rotation != 0.0 {
                let (s, c) = (libm::sin(rotation as f64), libm::cos(rotation as f64));
                (l, r) = (c * l - s * r, s * l + c * r);
            }
            if balance != 0.0 {
                l *= (1.0 - balance).min(1.0) as f64;
                r *= (1.0 + balance).min(1.0) as f64;
            }
            let (l, r) = (l as f32 * level, r as f32 * level);
            io.output[0][n] = l;
            io.output[1][n] = r;
            self.scatter.track(l, r);

            let (l, r) = (l as f64, r as f64);
            let a = self.average;
            self.squares[0] = l * l + (self.squares[0] - l * l) * a;
            self.squares[1] = r * r + (self.squares[1] - r * r) * a;
            self.product = l * r + (self.product - l * r) * a;
        }
    }

    fn read(&mut self, out: &mut [f32]) {
        self.scatter.write(&mut out[reading::DOT_L0..reading::DOT_L0 + 2 * SCATTER]);
        let d = libm::sqrt(self.squares[0] * self.squares[1]);
        out[reading::CORRELATION] = if d > 1.0e-18 { (self.product / d).clamp(-1.0, 1.0) as f32 } else { 0.0 };
        out[reading::BALANCE] = if self.squares[0] > 1.0e-18 && self.squares[1] > 1.0e-18 {
            (10.0 * libm::log10(self.squares[1] / self.squares[0])) as f32
        } else {
            0.0
        };
    }
}

jig_dsp::export_plugin!(JigStereo);
