// plugins/jigdistort/src/lib.rs
//
// JigDistort: pre cuts, drive and bias, a memoryless shaper run oversampled
// with first-order antiderivative antialiasing (ADAA), a DC blocker, tone
// (a tilt) and auto-gain. Crush works at the base rate, on purpose. Every
// path is delayed to the same latency, the worst oversampling case, so Mix
// stays aligned and changing Oversampling moves nothing. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::{db_to_gain, Biquad, Clipper, CrossfadeDelay, DcBlocker, Io, Mix, Oversampler, Output, Plugin, Shape, Smoother, Tilt, CHUNK, SMOOTH_MS};
use params::{param, reading};

/// The shaper's delay at 8x with ADAA, in samples; shorter settings are padded to it.
const WORST: usize = 39;
const PAD: usize = 64;
const TONE_PIVOT_HZ: f64 = 1000.0;
/// The most a full Tone turns the spectrum, in dB per octave.
const TONE_SLOPE: f64 = 3.0;
const AUTO_SECONDS: f64 = 0.3;
/// The average power below which there is nothing for the auto-gain to go by: -90 dB.
const HEARD: f64 = 1.0e-9;
const AUTO_LIMIT_DB: f32 = 30.0;
const ADAA_EPS: f64 = 1.0e-9;
// The curves' fixed numbers, named so ui/curves.js can be checked against them.
/// Fuzz is Tape's tanh at this many times the drive.
pub const FUZZ_GAIN: f64 = 5.0;
/// Tube's negative half is tanh at this fraction of the drive, scaled back up, so it saturates later.
pub const TUBE_SOFTEN: f64 = 0.5;
/// Full Bias moves the working point by this much, in the drive-scaled domain.
pub const BIAS_RANGE: f64 = 2.0;
/// Overdrive is the crate's soft clipper at this threshold.
pub const OVERDRIVE_THRESHOLD: f64 = 1.0;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Tape,
    Tube,
    Soft,
    Overdrive,
    Fuzz,
    Fold,
    Crush,
}

/// ln(cosh(x)) without overflow.
fn ln_cosh(x: f64) -> f64 {
    let a = libm::fabs(x);
    a + libm::log1p(libm::exp(-2.0 * a)) - core::f64::consts::LN_2
}

impl Mode {
    fn from(index: usize) -> Self {
        match index {
            1 => Mode::Tube,
            2 => Mode::Soft,
            3 => Mode::Overdrive,
            4 => Mode::Fuzz,
            5 => Mode::Fold,
            6 => Mode::Crush,
            _ => Mode::Tape,
        }
    }

    /// The curve.
    fn curve(self, x: f64) -> f64 {
        match self {
            Mode::Tape => libm::tanh(x),
            Mode::Tube => {
                if x >= 0.0 { libm::tanh(x) } else { libm::tanh(TUBE_SOFTEN * x) / TUBE_SOFTEN }
            }
            Mode::Soft => {
                let a = libm::fabs(x);
                if a <= 1.0 { 1.5 * (x - x * x * x / 3.0) } else { libm::copysign(1.0, x) }
            }
            Mode::Fuzz => libm::tanh(FUZZ_GAIN * x),
            Mode::Fold => libm::sin(core::f64::consts::FRAC_PI_2 * x),
            _ => x,
        }
    }

    /// Its antiderivative.
    fn anti(self, x: f64) -> f64 {
        match self {
            Mode::Tape => ln_cosh(x),
            Mode::Tube => {
                if x >= 0.0 { ln_cosh(x) } else { ln_cosh(TUBE_SOFTEN * x) / (TUBE_SOFTEN * TUBE_SOFTEN) }
            }
            Mode::Soft => {
                let a = libm::fabs(x);
                if a <= 1.0 { 1.5 * (0.5 * x * x - x * x * x * x / 12.0) } else { 0.625 + (a - 1.0) }
            }
            Mode::Fuzz => ln_cosh(FUZZ_GAIN * x) / FUZZ_GAIN,
            Mode::Fold => -libm::cos(core::f64::consts::FRAC_PI_2 * x) / core::f64::consts::FRAC_PI_2,
            _ => 0.5 * x * x,
        }
    }
}

#[derive(Clone, Copy)]
struct Adaa {
    x1: f64,
    f1: f64,
}

impl Adaa {
    #[inline]
    fn process(&mut self, mode: Mode, x: f64) -> f64 {
        let f = mode.anti(x);
        let dx = x - self.x1;
        let y = if libm::fabs(dx) < ADAA_EPS { mode.curve(0.5 * (x + self.x1)) } else { (f - self.f1) / dx };
        self.x1 = x;
        self.f1 = f;
        y
    }
}

struct JigDistort {
    rate: f32,
    mode: Mode,
    drive: Smoother,
    bias: Smoother,
    tone: Smoother,
    tone_designed: f32,
    tone_countdown: usize,
    bits: f64,
    hold: usize,
    held: [f64; 2],
    held_count: usize,
    auto: bool,
    oversampling: usize,
    low: [Biquad; 2],
    high: [Biquad; 2],
    low_on: bool,
    high_on: bool,
    low_hz: f32,
    high_hz: f32,
    oversampler: [Oversampler; 2],
    adaa: [Adaa; 2],
    clipper: [Clipper; 2],
    dc: [DcBlocker; 2],
    tilt: [Tilt; 2],
    // Padding of the shaped path up to WORST, and the whole-latency delay of the others.
    pad: [CrossfadeDelay<PAD>; 2],
    align: [CrossfadeDelay<PAD>; 2],
    dry_line: [CrossfadeDelay<PAD>; 2],
    average: f64,
    power_in: f64,
    power_out: f64,
    auto_gain: f32,
    /// Whether the auto-gain has a sound to go by. Not at the start, nor after a rest of a few seconds.
    hearing: bool,
    // The largest input after the pre cuts since the last read, for the editor's marker.
    peak: f32,
    mix: Mix,
    output: Output,
}

impl JigDistort {
    fn shaper_latency(&self) -> usize {
        let os = &self.oversampler[0];
        libm::round(os.latency() + 0.5 / os.factor() as f64) as usize
    }

    fn cuts(&mut self) {
        self.low_on = self.low_hz > 20.0;
        self.high_on = self.high_hz < 20000.0;
        for c in 0..2 {
            self.low[c].set_highpass(self.rate as f64, self.low_hz as f64, core::f64::consts::FRAC_1_SQRT_2);
            self.high[c].set_lowpass(self.rate as f64, (self.high_hz as f64).min(0.45 * self.rate as f64), core::f64::consts::FRAC_1_SQRT_2);
        }
    }

    fn pad(&mut self) {
        let delay = WORST - self.shaper_latency().min(WORST);
        for p in &mut self.pad {
            p.set_delay(delay);
        }
    }

    fn retilt(&mut self) {
        let slope = self.tone.value() as f64 * TONE_SLOPE;
        for t in &mut self.tilt {
            t.design(self.rate as f64, TONE_PIVOT_HZ, slope);
        }
        self.tone_designed = self.tone.value();
    }
}

// Safety: numbers, Smoothers, Mode (first variant zero). Everything with a
// design (filters, oversamplers, delays, tilt) is rebuilt in init.
unsafe impl Plugin for JigDistort {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.mode = Mode::Tape;
        self.low = [Biquad::identity(); 2];
        self.high = [Biquad::identity(); 2];
        self.oversampler = [Oversampler::new(), Oversampler::new()];
        self.clipper = [Clipper::new(), Clipper::new()];
        for c in 0..2 {
            self.clipper[c].set(Shape::Soft, OVERDRIVE_THRESHOLD);
            self.dc[c].set_cutoff(rate, 10.0);
            self.tilt[c] = Tilt::new();
            self.pad[c].set_fade((0.005 * rate) as usize);
            self.align[c].set_fade((0.005 * rate) as usize);
            self.dry_line[c].set_fade((0.005 * rate) as usize);
            self.align[c].reset(WORST);
            self.dry_line[c].reset(WORST);
            self.pad[c].reset(0);
        }
        for s in [&mut self.drive, &mut self.bias, &mut self.tone] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.average = libm::exp(-1.0 / (AUTO_SECONDS * rate as f64));
        self.power_in = 0.0;
        self.power_out = 0.0;
        self.hearing = false;
        self.auto_gain = 1.0;
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        self.hold = 1;
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        for s in [&mut self.drive, &mut self.bias, &mut self.tone] {
            s.reset(s.target());
        }
        self.retilt();
        self.tone_countdown = CHUNK;
        let padding = WORST - self.shaper_latency().min(WORST);
        for p in &mut self.pad {
            p.reset(padding);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::MODE => self.mode = Mode::from(libm::roundf(value) as usize),
            param::DRIVE => self.drive.set_target(db_to_gain(value)),
            param::BIAS => self.bias.set_target(value / 100.0),
            param::PRE_LOW_CUT => {
                self.low_hz = value;
                self.cuts();
            }
            param::PRE_HIGH_CUT => {
                self.high_hz = value;
                self.cuts();
            }
            param::TONE => self.tone.set_target(value / 100.0),
            param::BITS => self.bits = libm::pow(2.0, libm::round(value as f64) - 1.0),
            param::DOWNSAMPLE => self.hold = libm::roundf(value) as usize,
            param::AUTO_GAIN => self.auto = value >= 0.5,
            param::OVERSAMPLING => {
                let factor = [2, 4, 8][libm::roundf(value) as usize];
                if factor != self.oversampling {
                    self.oversampling = factor;
                    for c in 0..2 {
                        self.oversampler[c].set_factor(factor);
                        self.adaa[c] = Adaa { x1: 0.0, f1: 0.0 };
                        self.clipper[c].reset();
                    }
                    self.pad();
                }
            }
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn latency(&self) -> u32 {
        WORST as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            let (drive, bias) = (self.drive.next() as f64, self.bias.next() as f64);
            self.tone.next();
            self.tone_countdown -= 1;
            if self.tone_countdown == 0 {
                self.tone_countdown = CHUNK;
                if self.tone_designed != self.tone.value() {
                    self.retilt();
                }
            }

            let mut wet = [0.0f64; 2];
            for c in 0..2 {
                let mut v = x[c] as f64;
                if self.low_on {
                    v = self.low[c].process(v);
                }
                if self.high_on {
                    v = self.high[c].process(v);
                }
                self.peak = self.peak.max(libm::fabs(v) as f32);
                let shaped = if self.mode == Mode::Crush {
                    // At the base rate: hold every `hold` samples, then round to the grid.
                    if self.held_count == 0 {
                        let level = (v * drive).clamp(-1.0, 1.0);
                        self.held[c] = libm::round(level * self.bits) / self.bits;
                    }
                    self.held[c]
                } else {
                    // Bias moves the working point; the DC blocker takes it back out.
                    let padded = self.pad[c].process((v * drive) as f32) as f64;
                    let mode = self.mode;
                    let adaa = &mut self.adaa[c];
                    let clipper = &mut self.clipper[c];
                    let y = self.oversampler[c].process(padded as f32, |s| {
                        let s = s + bias * BIAS_RANGE;
                        if mode == Mode::Overdrive { clipper.process(s) } else { adaa.process(mode, s) }
                    });
                    y as f64
                };
                let shaped = if self.mode == Mode::Crush { shaped } else { self.dc[c].process(shaped as f32) as f64 };
                // The tone, then a delay so Crush has the shaped paths' latency too.
                let toned = self.tilt[c].process(shaped);
                wet[c] = if self.mode == Mode::Crush { self.align[c].process(toned as f32) as f64 } else { toned };
            }
            if self.mode == Mode::Crush {
                self.held_count = (self.held_count + 1) % self.hold.max(1);
            }

            // The auto-gain follows the clean and the shaped level over about 0.3 s.
            let a = self.average;
            // Compare like with like: the clean level as it is when the shaped path emerges.
            let dry = [self.align_dry(0, x[0]), self.align_dry(1, x[1])];
            let pin = 0.5 * (dry[0] * dry[0] + dry[1] * dry[1]);
            let pout = 0.5 * (wet[0] * wet[0] + wet[1] * wet[1]);
            self.power_in = pin + (self.power_in - pin) * a;
            self.power_out = pout + (self.power_out - pout) * a;
            let want = if self.auto { libm::sqrt((self.power_in + 1.0e-12) / (self.power_out + 1.0e-12)) as f32 } else { 1.0 };
            let limit = db_to_gain(AUTO_LIMIT_DB);
            let want = want.clamp(1.0 / limit, limit);
            // A first note takes its gain at once: gliding there would let it out at the full gain of the drive. In a rest the gain stays as it was.
            let heard = self.power_in > HEARD;
            if heard && !self.hearing {
                self.auto_gain = want;
            } else if heard || !self.auto {
                self.auto_gain += (want - self.auto_gain) * 0.002;
            }
            self.hearing = heard;

            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                let y = Mix::blend(wet[c] * self.auto_gain as f64, dry[c], mix) * level;
                io.output[c][n] = y as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::GAIN] = 20.0 * libm::log10f(self.auto_gain.max(1.0e-6));
        r[reading::INPUT_PEAK] = self.peak;
        self.peak = 0.0;
    }
}

impl JigDistort {
    /// The clean signal, delayed by the plugin's latency.
    fn align_dry(&mut self, c: usize, x: f32) -> f64 {
        self.dry_line[c].process(x) as f64
    }
}

jig_dsp::export_plugin!(JigDistort);
