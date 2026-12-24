// plugins/jigskream/src/lib.rs
//
// JigSkream: a scream filter (a saturated low-pass with a high-passed,
// saturated feedback path) into a talking stage (voice.rs) whose mouth moves
// in tempo (mouth.rs). Both run oversampled. Settings that make coefficients
// are read every TICK frames, counted from the start of the stream, so the
// host's block size changes nothing. design.md is the manual.
//
// The scream filter's layout and the way Scream follows Cutoff are after Cure
// Audio's Scream (MIT, copyright 2025 Cure Audio, exacoustics, Xynth Audio), by
// way of Downspout's Skream (MIT), which the talking stage is ported from.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod mouth;
mod params;
mod voice;
#[cfg(test)]
mod tests;

use core::f64::consts::{FRAC_1_SQRT_2, LN_2, PI, SQRT_2};
use jig_dsp::plugin::Transport;
use jig_dsp::shaper::Tanh;
use jig_dsp::{db_to_gain, CrossfadeDelay, Io, Mix, Oversampler, Output, Plugin, Smoother, Svf, SMOOTH_MS};
use mouth::Mouth;
use params::{param, reading, PORTS};
use voice::{Tone, Voice};

/// The oversampler's delay at 4x, in samples; shorter settings are padded to it.
const WORST: usize = 37;
const PAD: usize = 64;
/// Frames between readings of the settings that make coefficients.
const TICK: usize = 16;
/// A sample at 48 kHz, in seconds, which is what the feedback loop is built on. In Skream it takes three to go round,
/// and its antialiased saturators each average three. Both are a large part of its sound: the loop's phase at the
/// cutoff, and a loss at the top without which it howls at 10 kHz when Cutoff and Resonance are high. They are kept
/// here as times, so that neither the sample rate nor Oversampling changes them.
const STEP: f64 = 1.0 / 48000.0;
/// Two averages of three, one after the other.
const LOSS: [f64; 5] = [1.0 / 9.0, 2.0 / 9.0, 3.0 / 9.0, 2.0 / 9.0, 1.0 / 9.0];
/// Scream at 0 puts the feedback's high-pass this far below the cutoff, in octaves.
const SCREAM_OCTAVES: f64 = 131.58 / 12.0;
/// Feedback is cut once the input has been below this for a moment, so the loop cannot ring by itself.
const GATE: f64 = 1.0e-6;

/// One channel of the scream filter.
#[derive(Clone, Copy, Default)]
struct Loop {
    forward: Tanh,
    back: Tanh,
    low: Svf,
    high: Svf,
    peak: f64,
}

/// What a tick makes from the settings.
#[derive(Clone, Copy, Default)]
struct Shape {
    morph: f64,
    feedback: f64,
    track: f64,
    /// STEP, in samples at the rate the loop runs at.
    step: f64,
    peak_attack: f64,
    peak_release: f64,
}

/// Settings glided once a tick.
#[derive(Clone, Copy)]
#[repr(usize)]
enum Slow {
    /// ln(Hz).
    Cutoff,
    Scream,
    Resonance,
    Track,
    Morph,
    Throat,
    Smash,
    Size,
    Count,
}

struct JigSkream {
    rate: f32,
    factor: usize,
    slow: [Smoother; Slow::Count as usize],
    // Glided every frame, since each is a gain on the sound.
    input: Smoother,
    growl: Smoother,
    sub: Smoother,
    /// Fades the talking stage in and out around 0 Growl, where it is not run.
    engaged: Smoother,
    tick: usize,
    shape: Shape,
    tone: Tone,
    mouth: Mouth,
    transport: Transport,
    loops: [Loop; 2],
    returns: [Return; 2],
    voices: [Voice; 2],
    oversampler: [Oversampler; 2],
    pad: [CrossfadeDelay<PAD>; 2],
    dry: [CrossfadeDelay<PAD>; 2],
    mix: Mix,
    output: Output,
}

impl JigSkream {
    fn padding(&self) -> usize {
        WORST - (libm::round(self.oversampler[0].latency()) as usize).min(WORST)
    }

    /// Read the settings for the next TICK frames, `n` frames into the block.
    fn on_tick(&mut self, n: usize) {
        let mut v = [0.0f64; Slow::Count as usize];
        for (v, s) in v.iter_mut().zip(self.slow.iter_mut()) {
            *v = s.next() as f64;
        }
        let at = |s: Slow| v[s as usize];
        let rate = self.rate as f64;
        let fs = rate * self.factor as f64;
        let top = (0.45 * rate).min(20000.0);

        let cutoff = libm::exp(at(Slow::Cutoff));
        let low = cutoff.clamp(5.0, top);
        let high = (cutoff * libm::exp((at(Slow::Scream) - 1.0) * SCREAM_OCTAVES * LN_2)).clamp(10.0, low);
        let resonance = at(Slow::Resonance);
        let mix = |a: f64, b: f64| a + (b - a) * resonance;
        // How far up the cutoff's own range it is, which is what Morph follows.
        let place = (libm::log(cutoff / 20.0) / libm::log(1000.0)).clamp(0.0, 1.0);
        let morph = at(Slow::Morph);
        self.shape = Shape {
            morph: if morph >= 0.0 { morph * place } else { -morph * (1.0 - place) },
            feedback: db_to_gain(mix(-18.0, -6.0) as f32) as f64,
            track: at(Slow::Track),
            step: STEP * fs,
            peak_attack: libm::exp(-1.0),
            peak_release: libm::exp(-1.0 / (0.001 * fs)),
        };
        for l in &mut self.loops {
            l.low.set(libm::tan(PI * low / fs), 0.5 / mix(FRAC_1_SQRT_2, 8.0));
            l.high.set(libm::tan(PI * high / fs), 0.5 / mix(FRAC_1_SQRT_2, SQRT_2));
        }

        let position = self.mouth.advance(TICK, n, rate, &self.transport);
        if self.speaking() {
            self.tone.set(position, at(Slow::Size), at(Slow::Throat), at(Slow::Smash), fs);
        }
    }

    fn speaking(&self) -> bool {
        self.engaged.value() > 0.0 || self.engaged.target() > 0.0
    }
}

// Safety: numbers, bools and structures valid as zeros. The oversamplers and
// delays are rebuilt in init.
unsafe impl Plugin for JigSkream {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.oversampler = [Oversampler::new(), Oversampler::new()];
        for s in &mut self.slow {
            s.set_time(rate / TICK as f32, SMOOTH_MS);
        }
        for s in [&mut self.input, &mut self.growl, &mut self.sub, &mut self.engaged] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.mix.init(rate, PORTS[param::MIX as usize][0]);
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        self.mouth.init();
        for i in 0..param::COUNT {
            self.set_param(i as u32, PORTS[i][0]);
        }
        for s in self.slow.iter_mut().chain([&mut self.input, &mut self.growl, &mut self.sub, &mut self.engaged]) {
            s.reset(s.target());
        }
        let padding = self.padding();
        for c in 0..2 {
            self.pad[c].set_fade((0.005 * rate) as usize);
            self.pad[c].reset(padding);
            self.dry[c].set_fade((0.005 * rate) as usize);
            self.dry[c].reset(WORST);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        let choice = libm::roundf(value) as usize;
        let part = value / 100.0;
        let mut slow = |s: Slow, v: f32| self.slow[s as usize].set_target(v);
        match index {
            param::GROWL => {
                self.growl.set_target(part);
                self.engaged.set_target(if value > 0.0 { 1.0 } else { 0.0 });
            }
            param::VOWEL_FROM => self.mouth.from = part as f64,
            param::VOWEL_TO => self.mouth.to = part as f64,
            param::TALK_LENGTH => self.mouth.length = choice,
            param::TALK_SHAPE => self.mouth.shape = choice,
            param::TALK_START => self.mouth.on_song = value >= 0.5,
            param::THROAT => slow(Slow::Throat, part),
            param::SMASH => slow(Slow::Smash, part),
            param::MOUTH_SIZE => slow(Slow::Size, value),
            param::SUB => self.sub.set_target(part),
            param::INPUT => self.input.set_target(db_to_gain(value)),
            param::CUTOFF => slow(Slow::Cutoff, libm::log(value as f64) as f32),
            param::SCREAM => slow(Slow::Scream, part),
            param::RESONANCE => slow(Slow::Resonance, part),
            param::TRACK => slow(Slow::Track, part),
            param::MORPH => slow(Slow::Morph, part),
            param::OVERSAMPLING => {
                let factor = if choice == 0 { 2 } else { 4 };
                if factor != self.factor {
                    self.factor = factor;
                    for c in 0..2 {
                        self.oversampler[c].set_factor(factor);
                        self.loops[c] = Loop::default();
                        self.returns[c].reset();
                        self.voices[c].reset();
                    }
                    let padding = self.padding();
                    for p in &mut self.pad {
                        p.set_delay(padding);
                    }
                    self.tick = 0;
                }
            }
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        self.transport = *transport;
    }

    fn midi(&mut self, status: u8, _data1: u8, data2: u8) {
        if status & 0xf0 == 0x90 && data2 > 0 {
            self.mouth.note = true;
        }
    }

    fn latency(&self) -> u32 {
        WORST as u32
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        for n in 0..frames {
            if self.tick == 0 {
                self.on_tick(n);
            }
            self.tick = (self.tick + 1) % TICK;

            let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
            let x = [clean(io.input[0][n]), clean(io.input[1][n])];
            self.mouth.hear(libm::fabsf(x[0]).max(libm::fabsf(x[1])) as f64);

            let gain = self.input.next() as f64;
            let was_speaking = self.speaking();
            let engaged = self.engaged.next() as f64;
            let (growl, sub) = (self.growl.next() as f64, self.sub.next() as f64);
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            let (shape, tone) = (self.shape, &self.tone);
            for c in 0..2 {
                let padded = self.pad[c].process(x[c]);
                let (l, back, voice) = (&mut self.loops[c], &mut self.returns[c], &mut self.voices[c]);
                let wet = self.oversampler[c].process(padded, |dry| {
                    let y = l.process(dry * gain, back, &shape);
                    if was_speaking { y + (voice.process(y, dry, growl, sub, tone) - y) * engaged } else { y }
                });
                let dry = self.dry[c].process(x[c]);
                io.output[c][n] = (Mix::blend(wet as f64, dry as f64, mix) * level) as f32;
            }
            if was_speaking && !self.speaking() {
                // Faded right out: start afresh next time, not from an old note.
                for v in &mut self.voices {
                    v.reset();
                }
            }
        }
        for l in &mut self.loops {
            l.flush();
        }
        for v in &mut self.voices {
            v.flush();
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::MOUTH] = 100.0 * self.mouth.position() as f32;
    }
}

impl Loop {
    #[inline]
    fn process(&mut self, x: f64, returned: &mut Return, shape: &Shape) -> f64 {
        let back = returned.read(shape.step);
        let o = self.low.process(self.forward.process(x + back));
        let y = o.low + (o.high - o.low) * shape.morph;

        let fed = self.back.process(self.high.process(y * shape.feedback + shape.track * x).high);
        let loud = libm::fabs(x);
        let k = if loud > self.peak { shape.peak_attack } else { shape.peak_release };
        self.peak = loud + (self.peak - loud) * k;
        returned.push(fed * (self.peak / GATE).min(1.0));
        y
    }

    fn flush(&mut self) {
        self.low.flush();
        self.high.flush();
        if self.peak < 1.0e-12 {
            self.peak = 0.0;
        }
    }
}

/// The way back round the loop. Valid as zeros.
struct Return {
    line: [f64; Return::SIZE],
    write: usize,
}

impl Return {
    /// At 4x a 192 kHz rate the last tap is 79 samples back.
    const SIZE: usize = 128;

    fn reset(&mut self) {
        self.line = [0.0; Self::SIZE];
    }

    #[inline]
    fn push(&mut self, x: f64) {
        self.write = (self.write + 1) % Self::SIZE;
        self.line[self.write] = x;
    }

    /// Three steps ago on the whole, with the loss. Read before the sample is pushed, which is a sample of the delay,
    /// and the two saturators take half a sample each.
    #[inline]
    fn read(&self, step: f64) -> f64 {
        let mut sum = 0.0;
        for (i, weight) in LOSS.iter().enumerate() {
            let ago = (3.0 * step - 2.0 + (i as f64 - 2.0) * step).clamp(0.0, (Self::SIZE - 2) as f64);
            let whole = ago as usize;
            let part = ago - whole as f64;
            let at = |k: usize| self.line[(self.write + Self::SIZE - k) % Self::SIZE];
            sum += weight * (at(whole) + (at(whole + 1) - at(whole)) * part);
        }
        sum
    }
}

jig_dsp::export_plugin!(JigSkream);
