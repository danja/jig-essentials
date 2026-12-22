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
// Ports and readings come from plugin.js through src/params.rs;
// export_plugin! makes the jig:Abi1 exports.

#![cfg_attr(target_arch = "wasm32", no_std)]

use jig_dsp::truepeak::LATENCY as DETECTOR_DELAY;
mod params;
use jig_dsp::{db_to_gain, gain_to_db, Clipper, Dither, Io, Link, LookaheadGain, Loudness, Oversampler, Peak, Plugin, Shape, Smoother, TruePeak, SMOOTH_MS};
use params::{param, reading, PORTS};

const CHANNELS: usize = 2;
/// The longest lookahead in samples: 10 ms at 192 kHz fits.
const LOOKAHEAD_CAP: usize = 2048;
/// Audio delay ring: lookahead plus the detector, to the next power of two.
const DELAY_CAP: usize = 4096;
/// The clipper's delay at its longest, 4x with ADAA, in whole samples; every
/// shorter setting is padded to this. A test holds it to the oversampler.
const CLIP_WORST: usize = 37;
/// Room for the padding, to a power of two.
const PAD_CAP: usize = 64;
/// Snapshots of gain reduction kept for the editor, oldest first.
const HISTORY: usize = 24;

struct Limit {
    rate: f32,
    values: [f32; param::COUNT],
    drive: Smoother,
    ceiling: Smoother,
    clip_level: Smoother,
    link: Link,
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
    history: [f32; HISTORY],
    input_peak: Peak,
    output_peak: Peak,
}

impl Limit {
    fn apply(&mut self, index: u32, value: f32) {
        match index {
            param::DRIVE => self.drive.set_target(db_to_gain(value.clamp(0.0, 24.0))),
            param::CEILING => self.ceiling.set_target(db_to_gain(value.clamp(-12.0, 0.0))),
            param::RELEASE => {
                for l in self.limiter.iter_mut() {
                    l.set_release(self.rate, value.clamp(1.0, 1000.0));
                }
            }
            param::AUTO_RELEASE => {
                for l in self.limiter.iter_mut() {
                    l.set_auto_release(self.rate, value >= 0.5);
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
            param::LINK => self.link.set(value),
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

}

// Safety: numbers, bools, Smoothers, and the blocks below. Option<Shape>,
// Oversampler, TruePeak, Clipper and Dither are not valid as zeros (a zero
// Option<Shape> is Some, the filters' taps and the dither's seed are not
// zero), so init rebuilds them before anything runs.
unsafe impl Plugin for Limit {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.clip_shape = None;
        self.oversampler = [Oversampler::new(), Oversampler::new()];
        self.clipper = [Clipper::new(), Clipper::new()];
        self.detector = [TruePeak::new(), TruePeak::new()];
        self.output_detector = [TruePeak::new(), TruePeak::new()];
        self.dither = [Dither::new(), Dither::new()];
        self.min_gain = [1.0; CHANNELS];
        for s in [&mut self.drive, &mut self.ceiling, &mut self.clip_level] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.loudness.set_rate(rate as f64);
        for l in self.limiter.iter_mut() {
            l.set_len(1);
        }
        for i in 0..param::COUNT {
            self.values[i] = PORTS[i][0];
            self.apply(i as u32, PORTS[i][0]);
        }
        // Start where the defaults are, not gliding to them.
        self.drive.reset(self.drive.target());
        self.ceiling.reset(self.ceiling.target());
        self.clip_level.reset(self.clip_level.target());
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i < param::COUNT {
            let value = value.clamp(PORTS[i][1], PORTS[i][2]);
            self.values[i] = value;
            self.apply(index, value);
        }
    }

    /// Samples from input to output.
    fn latency(&self) -> u32 {
        (CLIP_WORST + DETECTOR_DELAY + self.limiter[0].delay()) as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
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
                let input = io.input[c][n];
                self.input_peak.track(input);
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
                let blended = self.link.apply(need[c], linked);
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
                self.output_peak.track(tp);
                io.output[c][n] = self.dither[c].process(x[c]);
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::GAIN_LEFT] = self.min_gain[0];
        r[reading::GAIN_RIGHT] = self.min_gain[1];
        r[reading::INPUT_PEAK] = self.input_peak.take();
        r[reading::OUTPUT_TRUE_PEAK] = self.output_peak.take();
        r[reading::MOMENTARY] = self.loudness.momentary() as f32;
        r[reading::SHORT_TERM] = self.loudness.short_term() as f32;
        for i in 1..HISTORY {
            self.history[i - 1] = self.history[i];
        }
        self.history[HISTORY - 1] = gain_to_db(self.min_gain[0].min(self.min_gain[1])).min(0.0);
        let start = reading::SHORT_TERM + 1;
        if r.len() >= start + HISTORY {
            r[start..start + HISTORY].copy_from_slice(&self.history);
        }
        self.min_gain = [1.0; CHANNELS];
    }
}

jig_dsp::export_plugin!(Limit);

#[cfg(test)]
mod tests;
