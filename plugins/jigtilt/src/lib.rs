// plugins/jigtilt/src/lib.rs
//
// JigTilt: a straight line of gain against log frequency about a pivot, then
// optional low and high cuts, then output gain. Both channels always get the
// same curve. design.md is the plan.
//
// Zero-latency mode runs a ladder of matched shelves (jig-dsp tilt.rs).
// Linear-phase mode takes the magnitude of the same ladder and cuts, makes a
// symmetric kernel of it and convolves (jig-dsp linear.rs). The convolver
// always hears the input, so that switching to it finds a warm history. A
// switch changes the latency, so it is made in silence: fade out, flip, fade in.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::eq::{sections, Analogue, Kind, MAX_SECTIONS};
use jig_dsp::spectrum::Spectrum;
use jig_dsp::{Biquad, Io, LinearPhase, Output, Plugin, Smoother, Tilt, BLOCK, CHUNK, SMOOTH_MS};
use params::{param, PORTS};

const KERNEL: usize = 8192;
type Linear = LinearPhase<KERNEL, { KERNEL / 2 }, { KERNEL / BLOCK }>;

const LOW_CUTS_HZ: [f64; 6] = [20.0, 20.0, 30.0, 40.0, 60.0, 80.0];
const HIGH_CUTS_HZ: [f64; 5] = [20000.0, 12000.0, 15000.0, 18000.0, 20000.0];
/// The dip when the latency changes: fast, since nothing is playing through it.
const DIP_MS: f32 = 4.0;
/// Quiet enough (-60 dB) to flip the path.
const SILENT: f32 = 1.0e-3;

/// What a linear-phase kernel is made from, taken when it starts.
struct Kernel {
    tilt: Tilt,
    low: Biquad,
    high: Biquad,
    low_used: bool,
    high_used: bool,
}

struct JigTilt {
    rate: f64,
    tilt: [Tilt; 2],
    // Pivot is smoothed in ln(Hz), so a sweep moves evenly by octaves.
    pivot: Smoother,
    slope: Smoother,
    designed: [f32; 2],
    countdown: usize,
    low: [Biquad; 2],
    high: [Biquad; 2],
    low_step: usize,
    high_step: usize,
    // A cut that is Off still runs, so turning it on finds warm filters, and
    // fades in rather than switching.
    low_on: Smoother,
    high_on: Smoother,
    output: Output,
    lp: Linear,
    kernel: Kernel,
    // Which path is playing, which is wanted, and the fade between them.
    linear: bool,
    want_linear: bool,
    leaving: bool,
    gate: Smoother,
    spectrum: Spectrum<4096, 2048>,
}

fn cut(kind: Kind, rate: f64, hz: f64) -> Biquad {
    let mut s = [Analogue::UNITY; MAX_SECTIONS];
    sections(kind, 0.0, core::f64::consts::FRAC_1_SQRT_2, 2, &mut s);
    s[0].digital(rate, hz.min(0.45 * rate))
}

impl JigTilt {
    fn redesign(&mut self) {
        let (pivot, slope) = (libm::exp(self.pivot.value() as f64), self.slope.value());
        for t in &mut self.tilt {
            t.design(self.rate, pivot, slope as f64);
        }
        self.designed = [self.pivot.value(), slope];
    }

    /// The response changed: a linear-phase kernel is made when one is playing
    /// or about to.
    fn changed(&mut self) {
        if self.linear || self.want_linear {
            self.lp.request();
        }
    }

    fn apply(&mut self, index: u32, value: f32) {
        match index {
            param::PIVOT => {
                self.pivot.set_target(libm::log(value as f64) as f32);
                self.changed();
            }
            param::TILT => {
                self.slope.set_target(value);
                self.changed();
            }
            param::LOW_CUT => {
                self.low_step = value as usize;
                self.low_on.set_target(if self.low_step == 0 { 0.0 } else { 1.0 });
                let b = cut(Kind::LowCut, self.rate, LOW_CUTS_HZ[self.low_step.min(5)]);
                for f in &mut self.low {
                    f.set(b.b0, b.b1, b.b2, b.a1, b.a2);
                }
                self.changed();
            }
            param::HIGH_CUT => {
                self.high_step = value as usize;
                self.high_on.set_target(if self.high_step == 0 { 0.0 } else { 1.0 });
                let b = cut(Kind::HighCut, self.rate, HIGH_CUTS_HZ[self.high_step.min(4)]);
                for f in &mut self.high {
                    f.set(b.b0, b.b1, b.b2, b.a1, b.a2);
                }
                self.changed();
            }
            param::PHASE => {
                self.want_linear = value >= 0.5;
                if self.want_linear {
                    self.lp.request();
                }
            }
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    /// A block's share of making a linear-phase kernel.
    fn rebuild_step(&mut self) {
        if self.lp.begin() {
            self.take_snapshot();
            return;
        }
        let k = &self.kernel;
        self.lp.step(|_, w| {
            let (c1, s1) = (libm::cos(w), libm::sin(w));
            let (c2, s2) = (2.0 * c1 * c1 - 1.0, 2.0 * s1 * c1);
            let mut power = k.tilt.power(c1, s1, c2, s2);
            if k.low_used {
                power *= k.low.power(c1, s1, c2, s2);
            }
            if k.high_used {
                power *= k.high.power(c1, s1, c2, s2);
            }
            libm::sqrt(power)
        });
    }

    /// The settings as they are heading, not as they glide.
    fn take_snapshot(&mut self) {
        let (pivot, slope) = (libm::exp(self.pivot.target() as f64), self.slope.target() as f64);
        self.kernel.tilt.design(self.rate, pivot, slope);
        self.kernel.low_used = self.low_step != 0;
        self.kernel.high_used = self.high_step != 0;
        self.kernel.low = cut(Kind::LowCut, self.rate, LOW_CUTS_HZ[self.low_step.min(5)]);
        self.kernel.high = cut(Kind::HighCut, self.rate, HIGH_CUTS_HZ[self.high_step.min(4)]);
    }

    /// Fade out, flip to the wanted path once quiet, and fade back in.
    fn switch(&mut self, gate: f32) {
        if self.want_linear == self.linear {
            if self.leaving {
                // Changed its mind part way: come back where it was.
                self.leaving = false;
                self.gate.set_target(1.0);
            }
        } else if !self.leaving {
            // Leaving for linear waits for its kernel, so it starts in tune.
            if !self.want_linear || self.lp.is_settled() {
                self.leaving = true;
                self.gate.set_target(0.0);
            }
        } else if gate < SILENT {
            self.linear = self.want_linear;
            self.leaving = false;
            if !self.linear {
                // The ladder was idle; start it from silence at the target.
                for t in &mut self.tilt {
                    t.reset();
                }
                for f in self.low.iter_mut().chain(&mut self.high) {
                    f.reset();
                }
                self.pivot.reset(self.pivot.target());
                self.slope.reset(self.slope.target());
                self.redesign();
            }
            self.gate.set_target(1.0);
        }
    }
}

// Safety: a zeroed Tilt or Biquad outputs silence, not the input, so init
// rebuilds every filter; the linear-phase block is valid as zeros after init;
// everything else is numbers and bools.
unsafe impl Plugin for JigTilt {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.tilt = [Tilt::new(), Tilt::new()];
        self.kernel = Kernel { tilt: Tilt::new(), low: Biquad::identity(), high: Biquad::identity(), low_used: false, high_used: false };
        self.low = [Biquad::identity(); 2];
        self.high = [Biquad::identity(); 2];
        for s in [&mut self.pivot, &mut self.slope, &mut self.low_on, &mut self.high_on] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.gate.set_time(rate, DIP_MS);
        self.gate.reset(1.0);
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.apply(i as u32, PORTS[i][0]);
        }
        // Start at the defaults rather than gliding to them.
        for s in [&mut self.pivot, &mut self.slope, &mut self.low_on, &mut self.high_on] {
            s.reset(s.target());
        }
        self.redesign();
        self.countdown = CHUNK;
        self.lp.init();
        self.spectrum.init(rate);
        // Linear phase starts ready, so choosing it needs no wait for a first kernel.
        self.lp.request();
        while !self.lp.is_settled() {
            self.rebuild_step();
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i < param::COUNT {
            let value = value.clamp(PORTS[i][1], PORTS[i][2]);
            // Choices are read by truncation, so a value a hair under a step
            // must not fall to the one below.
            let choice = matches!(index, param::LOW_CUT | param::HIGH_CUT | param::PHASE);
            self.apply(index, if choice { libm::roundf(value) } else { value });
        }
    }

    fn latency(&self) -> u32 {
        if self.linear { Linear::LATENCY } else { 0 }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.rebuild_step();
        for n in 0..frames {
            let gate = self.gate.next();
            let was_linear = self.linear;
            self.switch(gate);
            if self.linear != was_linear {
                io.latency_offset = n as u32;
            }
            if !self.linear {
                self.pivot.next();
                self.slope.next();
                // Redesigning is the expensive part, so it happens once a chunk,
                // and only while a setting is still moving.
                self.countdown -= 1;
                if self.countdown == 0 {
                    self.countdown = CHUNK;
                    if self.designed != [self.pivot.value(), self.slope.value()] {
                        self.redesign();
                    }
                }
            }
            let (low_on, high_on) = (self.low_on.next(), self.high_on.next());
            let gain = self.output.next();
            let mut mono = 0.0;
            for c in 0..2 {
                let x = io.input[c][n] as f64;
                let x = if x.is_finite() { x } else { 0.0 };
                // Always fed, so the history is there when linear phase starts.
                let linear = self.lp.process(c, x as f32) as f64;
                let mut y = if self.linear {
                    linear
                } else {
                    let mut y = self.tilt[c].process(x);
                    let l = self.low[c].process(y);
                    if low_on != 0.0 {
                        y += (l - y) * low_on as f64;
                    }
                    let h = self.high[c].process(y);
                    if high_on != 0.0 {
                        y += (h - y) * high_on as f64;
                    }
                    y
                };
                if gate != 1.0 {
                    y *= gate as f64;
                }
                io.output[c][n] = y as f32 * gain;
                mono += io.output[c][n];
            }
            self.spectrum.push(0.5 * mono);
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        self.spectrum.read(4096, &mut r[..80]);
    }
}

jig_dsp::export_plugin!(JigTilt);
