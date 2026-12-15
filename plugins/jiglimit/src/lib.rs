// plugins/jiglimit/src/lib.rs
//
// JigLimit: a lookahead brickwall limiter with a true-peak ceiling, an
// optional oversampled clipper before it, and dither after it.
//
// Per channel: drive, then the clipper (if on) at 1x, 2x or 4x, then the
// true-peak detector. Each channel's needed gain is ceiling / peak; stereo
// link pulls both towards the smaller. The lookahead gain path (jig-dsp
// LookaheadGain) turns that into a smooth gain that arrives before the peak,
// and the audio is delayed to meet it. A final clamp at the ceiling and
// dither complete it.
//
// Latency is the lookahead, the detector's delay, and the clipper's worst
// case (4x oversampling). A shorter clipper setting, or none, is padded to that
// worst case with a delay before it, as latency.md section 2 asks, so turning
// the clipper on or changing its oversampling while playing moves nothing.
// Only lookahead changes the latency; jig_latency reports it and the
// processor tells the host.
//
// ABI: jig:Abi1, plus jig_latency, jig_take_readings, jig_readings_ptr and
// jig_readings_count. Indices match profile.json, jiglimit-processor.js and
// ui/index.html (see tests/jiglimit.test.js).

#![cfg_attr(target_arch = "wasm32", no_std)]

use jig_dsp::truepeak::LATENCY as DETECTOR_DELAY;
use jig_dsp::{db_to_gain, Clipper, Dither, LookaheadGain, Loudness, Oversampler, Shape, Smoother, StateCell, TruePeak};

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const MAX_FRAMES: usize = 128;
const CHANNELS: usize = 2;
/// The longest lookahead in samples: 10 ms at 192 kHz fits.
const LOOKAHEAD_CAP: usize = 2048;
/// Audio delay ring: lookahead plus the detector, to the next power of two.
const DELAY_CAP: usize = 4096;
const SMOOTH_MS: f32 = 20.0;
/// The clipper's delay at its longest, 4x with ADAA, in whole samples; every
/// shorter setting is padded to this. A test holds it to the oversampler.
const CLIP_WORST: usize = 37;
/// Room for the padding, to a power of two.
const PAD_CAP: usize = 64;

pub mod param {
    pub const DRIVE: u32 = 0;
    pub const CEILING: u32 = 1;
    pub const RELEASE: u32 = 2;
    pub const LOOKAHEAD: u32 = 3;
    pub const LINK: u32 = 4;
    pub const CLIP_MODE: u32 = 5;
    pub const CLIP_LEVEL: u32 = 6;
    pub const OVERSAMPLING: u32 = 7;
    pub const DITHER: u32 = 8;
    pub const NOISE_SHAPING: u32 = 9;
    pub const COUNT: usize = 10;
}

/// Defaults, in index order; profile.json declares the same.
const DEFAULTS: [f32; param::COUNT] = [0.0, -1.0, 100.0, 2.0, 100.0, 0.0, 2.0, 1.0, 0.0, 0.0];

/// Readings: gain as linear factors, levels as linear amplitude, loudness in
/// LUFS (-inf before there is enough to measure).
pub mod reading {
    pub const GAIN_LEFT: usize = 0;
    pub const GAIN_RIGHT: usize = 1;
    pub const INPUT_PEAK: usize = 2;
    pub const OUTPUT_TRUE_PEAK: usize = 3;
    pub const MOMENTARY: usize = 4;
    pub const SHORT_TERM: usize = 5;
    pub const COUNT: usize = 6;
}

struct State {
    input: [[f32; MAX_FRAMES]; CHANNELS],
    output: [[f32; MAX_FRAMES]; CHANNELS],
    rate: f32,
    values: [f32; param::COUNT],
    drive: Smoother,
    ceiling: Smoother,
    clip_level: Smoother,
    link: f32,
    clip_shape: Option<Shape>,
    pad: [[f32; PAD_CAP]; CHANNELS],
    pad_pos: usize,
    oversampler: [Oversampler; CHANNELS],
    clipper: [Clipper; CHANNELS],
    detector: [TruePeak; CHANNELS],
    held: [f32; CHANNELS],
    limiter: [LookaheadGain<LOOKAHEAD_CAP>; CHANNELS],
    delay: [[f32; DELAY_CAP]; CHANNELS],
    delay_pos: usize,
    dither: [Dither; CHANNELS],
    // Meters.
    output_detector: [TruePeak; CHANNELS],
    loudness: Loudness,
    min_gain: [f32; CHANNELS],
    input_peak: f32,
    output_peak: f32,
    readings: [f32; reading::COUNT],
}

impl State {
    fn new() -> Self {
        Self {
            input: [[0.0; MAX_FRAMES]; CHANNELS],
            output: [[0.0; MAX_FRAMES]; CHANNELS],
            rate: 48000.0,
            values: DEFAULTS,
            drive: Smoother::new(1.0),
            ceiling: Smoother::new(1.0),
            clip_level: Smoother::new(1.0),
            link: 1.0,
            clip_shape: None,
            pad: [[0.0; PAD_CAP]; CHANNELS],
            pad_pos: 0,
            oversampler: [Oversampler::new(), Oversampler::new()],
            clipper: [Clipper::new(), Clipper::new()],
            detector: [TruePeak::new(), TruePeak::new()],
            held: [0.0; CHANNELS],
            limiter: [LookaheadGain::new(), LookaheadGain::new()],
            delay: [[0.0; DELAY_CAP]; CHANNELS],
            delay_pos: 0,
            dither: [Dither::new(), Dither::new()],
            output_detector: [TruePeak::new(), TruePeak::new()],
            loudness: Loudness::new(),
            min_gain: [1.0; CHANNELS],
            input_peak: 0.0,
            output_peak: 0.0,
            readings: [0.0; reading::COUNT],
        }
    }

    fn init(&mut self, sample_rate: f32) {
        self.rate = if sample_rate > 0.0 { sample_rate } else { 48000.0 };
        for s in [&mut self.drive, &mut self.ceiling, &mut self.clip_level] {
            s.set_time(self.rate, SMOOTH_MS);
        }
        self.loudness.set_rate(self.rate as f64);
        for l in self.limiter.iter_mut() {
            l.set_len(1);
        }
        for i in 0..param::COUNT {
            self.apply(i as u32, DEFAULTS[i]);
        }
        // Start where the defaults are, not gliding to them.
        self.drive.reset(self.drive.target());
        self.ceiling.reset(self.ceiling.target());
        self.clip_level.reset(self.clip_level.target());
    }

    fn set_param(&mut self, index: u32, value: f32) {
        if (index as usize) < param::COUNT && value.is_finite() {
            self.values[index as usize] = value;
            self.apply(index, value);
        }
    }

    fn apply(&mut self, index: u32, value: f32) {
        match index {
            param::DRIVE => self.drive.set_target(db_to_gain(value.clamp(0.0, 24.0))),
            param::CEILING => self.ceiling.set_target(db_to_gain(value.clamp(-12.0, 0.0))),
            param::RELEASE => {
                for l in self.limiter.iter_mut() {
                    l.set_release(self.rate, value.clamp(1.0, 1000.0));
                }
            }
            param::LOOKAHEAD => {
                let samples = libm::roundf(value.clamp(0.1, 10.0) * 0.001 * self.rate) as usize;
                let samples = samples.clamp(1, LOOKAHEAD_CAP);
                if samples != self.limiter[0].len() {
                    for l in self.limiter.iter_mut() {
                        l.set_len(samples);
                    }
                }
            }
            param::LINK => self.link = value.clamp(0.0, 100.0) / 100.0,
            param::CLIP_MODE => {
                let shape = match libm::roundf(value) as i32 {
                    1 => Some(Shape::Soft),
                    2 => Some(Shape::Hard),
                    _ => None,
                };
                if shape != self.clip_shape {
                    self.clip_shape = shape;
                    for c in 0..CHANNELS {
                        self.oversampler[c].reset();
                        self.clipper[c].reset();
                    }
                    self.update_clipper();
                }
            }
            param::CLIP_LEVEL => self.clip_level.set_target(db_to_gain(value.clamp(0.0, 12.0))),
            param::OVERSAMPLING => {
                let factor = match libm::roundf(value) as i32 {
                    0 => 1,
                    1 => 2,
                    _ => 4,
                };
                if factor != self.oversampler[0].factor() {
                    for c in 0..CHANNELS {
                        self.oversampler[c].set_factor(factor);
                        self.clipper[c].reset();
                    }
                }
            }
            param::DITHER | param::NOISE_SHAPING => {
                let bits = match libm::roundf(self.values[param::DITHER as usize]) as i32 {
                    1 => 24,
                    2 => 16,
                    _ => 0,
                };
                let shaping = self.values[param::NOISE_SHAPING as usize] >= 0.5;
                for d in self.dither.iter_mut() {
                    d.set(bits, shaping);
                }
            }
            _ => {}
        }
    }

    fn update_clipper(&mut self) {
        if let Some(shape) = self.clip_shape {
            let threshold = (self.ceiling.value() * self.clip_level.value()) as f64;
            for c in self.clipper.iter_mut() {
                c.set(shape, threshold);
            }
        }
    }

    /// The clipper's own delay at its current setting, in whole samples.
    fn clip_latency(&self) -> usize {
        if self.clip_shape.is_none() {
            return 0;
        }
        let os = &self.oversampler[0];
        // ADAA adds half a sample at the oversampled rate.
        libm::round(os.latency() + 0.5 / os.factor() as f64) as usize
    }

    /// Samples from input to output.
    fn latency(&self) -> u32 {
        (CLIP_WORST + DETECTOR_DELAY + self.limiter[0].delay()) as u32
    }

    fn process(&mut self, frames: usize) {
        let frames = frames.min(MAX_FRAMES);
        let audio_delay = self.limiter[0].delay() + DETECTOR_DELAY;
        let pad = CLIP_WORST - self.clip_latency();
        for n in 0..frames {
            let settling = !(self.ceiling.is_settled() && self.clip_level.is_settled());
            let drive = self.drive.next();
            let ceiling = self.ceiling.next();
            self.clip_level.next();
            if settling {
                self.update_clipper();
            }

            let mut need = [1.0f32; CHANNELS];
            let mut x = [0.0f32; CHANNELS];
            for c in 0..CHANNELS {
                let input = self.input[c][n];
                self.input_peak = self.input_peak.max(libm::fabsf(input));
                // Pad the clipper's delay up to its worst case.
                self.pad[c][self.pad_pos] = input * drive;
                let mut v = self.pad[c][(self.pad_pos + PAD_CAP - pad) % PAD_CAP];
                if self.clip_shape.is_some() {
                    let clipper = &mut self.clipper[c];
                    v = self.oversampler[c].process(v, |s| clipper.process(s));
                }
                x[c] = v;
                // The detector's output at n covers the waveform from
                // n - DETECTOR_DELAY to the sample after; holding the larger
                // of two neighbours covers both sides of that sample.
                let tp = self.detector[c].process(v);
                let peak = tp.max(self.held[c]);
                self.held[c] = tp;
                need[c] = if peak > ceiling { ceiling / peak } else { 1.0 };
            }

            let linked = need[0].min(need[1]);
            let pos = self.delay_pos;
            let read = (pos + DELAY_CAP - audio_delay) % DELAY_CAP;
            for c in 0..CHANNELS {
                let blended = need[c] + (linked - need[c]) * self.link;
                let gain = self.limiter[c].process(blended);
                self.min_gain[c] = self.min_gain[c].min(gain);

                // The sample DETECTOR_DELAY behind the detector is the one
                // whose need was fed limiter.delay() samples ago.
                self.delay[c][pos] = x[c];
                let delayed = self.delay[c][read];
                let y = (delayed * gain).clamp(-ceiling, ceiling);
                x[c] = y;
            }
            self.delay_pos = (pos + 1) % DELAY_CAP;
            self.pad_pos = (self.pad_pos + 1) % PAD_CAP;

            self.loudness.process(x[0], x[1]);
            for c in 0..CHANNELS {
                let tp = self.output_detector[c].process(x[c]);
                self.output_peak = self.output_peak.max(tp);
                self.output[c][n] = self.dither[c].process(x[c]);
            }
        }
    }

    fn take_readings(&mut self) {
        let r = &mut self.readings;
        r[reading::GAIN_LEFT] = self.min_gain[0];
        r[reading::GAIN_RIGHT] = self.min_gain[1];
        r[reading::INPUT_PEAK] = self.input_peak;
        r[reading::OUTPUT_TRUE_PEAK] = self.output_peak;
        r[reading::MOMENTARY] = self.loudness.momentary() as f32;
        r[reading::SHORT_TERM] = self.loudness.short_term() as f32;
        self.min_gain = [1.0; CHANNELS];
        self.input_peak = 0.0;
        self.output_peak = 0.0;
    }
}

static STATE: StateCell<State> = StateCell::new();

fn state() -> &'static mut State {
    // Built on first use, which is jig_init, before the processor reports
    // ready: filter design happens here, never on the audio path.
    // Safety: each exported function takes this once, on the module's only
    // thread.
    unsafe { STATE.get(State::new) }
}

#[no_mangle]
pub extern "C" fn jig_init(sample_rate: f32) {
    state().init(sample_rate);
}

#[no_mangle]
pub extern "C" fn jig_max_frames() -> u32 {
    MAX_FRAMES as u32
}

#[no_mangle]
pub extern "C" fn jig_input_ptr(channel: u32) -> *mut f32 {
    state().input[(channel as usize).min(CHANNELS - 1)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_output_ptr(channel: u32) -> *mut f32 {
    state().output[(channel as usize).min(CHANNELS - 1)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_set_param(index: u32, value: f32) {
    state().set_param(index, value);
}

#[no_mangle]
pub extern "C" fn jig_process(frames: u32) {
    state().process(frames as usize);
}

/// Current latency in frames, for the processor to report when it changes.
#[no_mangle]
pub extern "C" fn jig_latency() -> u32 {
    state().latency()
}

#[no_mangle]
pub extern "C" fn jig_take_readings() {
    state().take_readings();
}

#[no_mangle]
pub extern "C" fn jig_readings_ptr() -> *const f32 {
    state().readings.as_ptr()
}

#[no_mangle]
pub extern "C" fn jig_readings_count() -> u32 {
    reading::COUNT as u32
}

#[cfg(test)]
mod tests;
