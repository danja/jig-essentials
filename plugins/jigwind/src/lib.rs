// plugins/jigwind/src/lib.rs
//
// JigWind: one waveguide for each note, closed by a nonlinearity (a reed table, a lip resonator or
// an air jet) and driven by the breath, after the models in Cook and Scavone's STK. Each loop is
// tuned from its filters' phase delays, and then trimmed by a small loop that measures the pitch it
// actually makes (the nonlinearity pulls it) and corrects the delay. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::osc::Noise;
use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::waveguide::{Line, Loss};
use jig_dsp::{note_hz, Io, Output, Plugin};
use params::{param, reading};

const V: usize = 8;
const LINE: usize = 4096;
const JET: usize = 1024;
const CHUNK: usize = 32;

const CLARINET: usize = 0;
const SAXOPHONE: usize = 1;
const TRUMPET: usize = 2;
const FLUTE: usize = 3;

/// The breath's smoothing: it rises in 25 ms and falls in 50.
const RISE_MS: f64 = 25.0;
const FALL_MS: f64 = 50.0;

#[derive(Clone, Copy)]
struct Voice {
    model: usize,
    bore: Line<LINE>,
    jet: Line<JET>,
    loss: Loss,
    lip_phase: f64,
    lip_inc: f64,
    noise: Noise,
    note: f64,
    channel: u8,
    /// The breath as it is, and as it is asked for.
    breath: f64,
    target: f64,
    held: bool,
    dc_in: f64,
    dc: f64,
    bell: f64,
    /// The pitch-trim loop: the detector's low-pass, the last up-crossing and the trim itself.
    detect: f64,
    detect2: f64,
    last_sample: f64,
    since: f64,
    prev_frac: f64,
    have_cross: bool,
    trim: f64,
    tuned: f64,
    quiet: u32,
    vib_phase: f64,
    pan: f64,
}

struct JigWind {
    rate: f64,
    p: [f32; param::COUNT],
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    output: Output,
}

fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 {
        x
    } else {
        libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x)
    }
}

impl JigWind {
    /// Tune voice `i` to `pitch` (a note number, fractional) with the trim it has.
    fn tune(&mut self, i: usize, pitch: f64) {
        let f0 = note_hz(pitch).clamp(self.rate / 1800.0, self.rate * 0.2);
        let w = core::f64::consts::TAU * f0 / self.rate;
        let period = self.rate / f0;
        let tone = self.p[param::TONE as usize] as f64 / 100.0;
        let emb = self.p[param::EMBOUCHURE as usize] as f64 / 100.0;
        let v = &mut self.voice[i];
        // The bore's loss: a low-pass whose strength follows the Tone, a gain just under 1.
        v.loss.set(0.25 + 0.7 * tone, 0.995);
        let filter = v.loss.delay_at(w);
        let scale = 1.0 + v.trim;
        match v.model {
            CLARINET | SAXOPHONE => v.bore.tune((period * 0.5 * scale - filter).max(2.0), w),
            TRUMPET => {
                // One period round the bore, so every harmonic of the note is one of its resonances. The
                // lip is driven at the note's frequency (below), so the pitch is the note's exactly.
                v.bore.tune((period * scale - filter - 1.0).max(2.0), w);
                v.lip_inc = f0 * emb / self.rate;
            }
            _ => {
                let total = period * 1.5 * scale - filter - 2.0;
                v.jet.tune((total * 0.32).max(2.0), w);
                v.bore.tune((total * 0.68).max(2.0), w);
            }
        }
        v.tuned = pitch;
    }

    fn start(&mut self, channel: u8, note: u8, velocity: u8) {
        let limit = self.p[param::VOICES as usize] as usize;
        let sounding = self.voices.active() > 0;
        let (i, _) = self.voices.note_on(channel, note, velocity, limit);
        let model = (self.p[param::MODEL as usize] as usize).min(3);
        let legato = limit == 1 && sounding && self.voice[i].held && self.voice[i].model == model;
        {
            let v = &mut self.voice[i];
            if !legato {
                v.bore.clear();
                v.jet.clear();
                v.loss.reset();
                v.breath = 0.0;
                v.dc = 0.0;
                v.dc_in = 0.0;
                v.bell = 0.0;
                v.detect = 0.0;
                v.detect2 = 0.0;
                v.last_sample = 0.0;
                v.have_cross = false;
                v.since = 0.0;
                v.prev_frac = 0.0;
                v.trim = 0.0;
                v.quiet = 0;
                v.noise.seed(0x7357_0001u32.wrapping_add(note as u32 * 7919).wrapping_add(i as u32 * 104729));
            }
            v.model = model;
            v.note = note as f64;
            v.channel = channel;
            v.held = true;
            v.target = 0.4 + 0.6 * velocity as f64 / 127.0;
            v.pan = ((note as f64 - 66.0) / 60.0).clamp(-0.3, 0.3);
        }
        self.tune(i, note as f64);
    }
}

// Safety: numbers, arrays and the waveguide pieces, all valid as zeros once init has run.
unsafe impl Plugin for JigWind {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.midi.init();
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.p[i] = params::PORTS[i][0];
        }
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = if value.is_finite() { value.clamp(params::PORTS[i][1], params::PORTS[i][2]) } else { params::PORTS[i][0] };
        self.p[i] = value;
        if index == param::OUTPUT {
            self.output.set(value);
        }
    }

    fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        match self.midi.handle(status, d1, d2) {
            Event::NoteOn { channel, note, velocity } => self.start(channel, note, velocity),
            Event::NoteOff { channel, note } => {
                let mut released = [false; V];
                self.voices.note_off(channel, note, |i| released[i] = true);
                for i in 0..V {
                    if released[i] {
                        self.voice[i].held = false;
                    }
                }
            }
            Event::Pedal(down) => {
                let mut released = [false; V];
                self.voices.pedal(down, |i| released[i] = true);
                for i in 0..V {
                    if released[i] {
                        self.voice[i].held = false;
                    }
                }
            }
            Event::AllNotesOff => {
                let mut released = [false; V];
                self.voices.all_off(|i| released[i] = true);
                for i in 0..V {
                    if released[i] {
                        self.voice[i].held = false;
                    }
                }
            }
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let mut n = 0;
        let rise = 1.0 - libm::exp(-1.0 / (RISE_MS * 0.001 * self.rate));
        let fall = 1.0 - libm::exp(-1.0 / (FALL_MS * 0.001 * self.rate));
        while n < frames {
            let len = CHUNK.min(frames - n);
            let mut mix = [[0.0f64; CHUNK]; 2];
            let vibrato = self.p[param::VIBRATO as usize] as f64 / 100.0;
            let vib_rate = self.p[param::VIBRATO_RATE as usize] as f64;
            for i in 0..V {
                if self.voices.slot[i].state == jig_dsp::voice::FREE {
                    continue;
                }
                let channel = self.midi.channel[(self.voice[i].channel & 15) as usize];
                // The breath asked for, from its source while the key is down.
                let source = match self.p[param::BREATH_SOURCE as usize] as usize {
                    0 => self.voice[i].target,
                    1 => channel.breath as f64,
                    2 => channel.modwheel as f64,
                    _ => channel.pressure as f64,
                };
                let wanted = if self.voice[i].held { source } else { 0.0 };
                self.voice[i].vib_phase += vib_rate * len as f64 / self.rate;
                if self.voice[i].vib_phase >= 1.0 {
                    self.voice[i].vib_phase -= 1.0;
                }
                let bend = channel.bend as f64 * if channel.bend_range > 0.0 { channel.bend_range as f64 } else { 2.0 };
                let pitch = self.voice[i].note + bend + 0.4 * vibrato * libm::sin(core::f64::consts::TAU * self.voice[i].vib_phase);
                if libm::fabs(pitch - self.voice[i].tuned) > 0.0005 {
                    self.tune(i, pitch);
                }
                self.render(i, len, wanted, rise, fall, &mut mix);
            }
            for t in 0..len {
                let level = self.output.next() as f64;
                for c in 0..2 {
                    io.output[c][n + t] = soft_limit(mix[c][t] * level) as f32;
                }
            }
            n += len;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::VOICES] = self.voices.active() as f32;
    }
}

impl JigWind {
    fn render(&mut self, i: usize, len: usize, wanted: f64, rise: f64, fall: f64, mix: &mut [[f64; CHUNK]; 2]) {
        let pressure = 0.3 + 0.9 * self.p[param::PRESSURE as usize] as f64 / 100.0;
        let noise_amount = 0.2 * self.p[param::NOISE as usize] as f64 / 100.0;
        let emb = self.p[param::EMBOUCHURE as usize] as f64 / 100.0;
        let tone = self.p[param::TONE as usize] as f64 / 100.0;
        let rate = self.rate;
        let f0 = note_hz(self.voice[i].tuned).clamp(rate / 1800.0, rate * 0.2);
        let target_period = rate / f0;
        let bell_c = 1.0 - libm::exp(-core::f64::consts::TAU * (f0 * (2.0 + 10.0 * tone * tone)).min(rate * 0.45) / rate);
        let detect_c = 1.0 - libm::exp(-core::f64::consts::TAU * f0.min(rate * 0.45) / rate);
        let v = &mut self.voice[i];
        let angle = (v.pan + 1.0) * core::f64::consts::FRAC_PI_4;
        let (l, r) = (libm::cos(angle) * core::f64::consts::SQRT_2, libm::sin(angle) * core::f64::consts::SQRT_2);
        let mut loud = 0.0f64;
        let mut crossed = false;
        for t in 0..len {
            v.breath += (wanted - v.breath) * if wanted > v.breath { rise } else { fall };
            let b = v.breath * pressure * if v.model == FLUTE { 1.6 } else { 1.0 };
            let breath = b + b * noise_amount * v.noise.next();
            let out = match v.model {
                CLARINET | SAXOPHONE => {
                    let y = v.bore.read();
                    let filtered = v.loss.process(y);
                    let pd = -0.95 * filtered - breath;
                    // The reed table: a line with a negative slope, clipped. The saxophone's reed is
                    // stiffer and sits more open.
                    let (offset, slope) = if v.model == CLARINET { (0.7, -0.3) } else { (0.6, -0.4) };
                    let r = (offset + slope * emb * pd).clamp(-1.0, 1.0);
                    v.bore.write(breath + pd * r);
                    y
                }
                TRUMPET => {
                    let y = v.bore.read();
                    let bore_pressure = 0.85 * v.loss.process(y);
                    let mouth = 0.5 * breath;
                    // The lip opens and shuts at the note's frequency; harder breath holds it open longer.
                    v.lip_phase += v.lip_inc;
                    if v.lip_phase >= 1.0 {
                        v.lip_phase -= 1.0;
                    }
                    let push = (breath * 1.4).min(1.0);
                    let open = (0.5 + 0.5 * libm::sin(core::f64::consts::TAU * v.lip_phase) - (1.0 - push) * 0.95).max(0.0);
                    let mixed = open * mouth + (1.0 - open) * bore_pressure;
                    // A DC blocker in the loop: the lip lets a steady pressure through.
                    let blocked = mixed - v.dc_in + 0.995 * v.dc;
                    v.dc_in = mixed;
                    v.dc = blocked;
                    v.bore.write(blocked);
                    y * 0.8
                }
                // The flute.
                _ => {
                    let y = v.bore.read();
                    let filtered = v.loss.process(y);
                    let blocked = filtered - v.dc_in + 0.995 * v.dc;
                    v.dc_in = filtered;
                    v.dc = blocked;
                    let drive = breath - 0.5 * blocked;
                    let jet = v.jet.read();
                    v.jet.write(drive);
                    // The jet only pushes the air when there is a breath behind it.
                    let shaped = (jet * (jet * jet - 1.0)).clamp(-1.0, 1.0) * (2.0 * breath).clamp(0.0, 1.0);
                    v.bore.write(shaped + 0.5 * blocked);
                    0.6 * y
                }
            };
            // A bell: a low-pass whose corner follows Tone.
            v.bell += bell_c * (out - v.bell);
            let sound = if v.model == TRUMPET { out } else { v.bell };
            let sound = if sound.is_finite() { sound } else { 0.0 };
            loud = loud.max(libm::fabs(sound));
            mix[0][t] += sound * l;
            mix[1][t] += sound * r;

            // The pitch trim: time an up-crossing of the low-passed sound against the period wanted.
            v.detect2 += detect_c * (sound - v.detect2);
            v.detect += detect_c * (v.detect2 - v.detect);
            v.since += 1.0;
            if v.last_sample < 0.0 && v.detect >= 0.0 && loud > 1.0e-3 && v.model != TRUMPET {
                // Where in the sample before this one the line crossed zero, from 0 to 1.
                let frac = -v.last_sample / (v.detect - v.last_sample);
                let measured = v.since + frac - v.prev_frac;
                v.prev_frac = frac;
                if v.have_cross && measured > 0.75 * target_period && measured < 1.25 * target_period {
                    // Not on a bar of the signal's own noise: only a settled note is trimmed.
                    let error = (measured - target_period) / target_period;
                    v.trim = (v.trim - 0.5 * error).clamp(-0.3, 0.3);
                    crossed = true;
                }
                v.have_cross = true;
                v.since = 0.0;
            }
            v.last_sample = v.detect;
        }
        if crossed {
            let pitch = v.tuned;
            self.tune(i, pitch);
        }
        let v = &mut self.voice[i];
        if !v.held && v.breath < 1.0e-4 && loud < 1.0e-5 {
            v.quiet += len as u32;
            if v.quiet > (0.1 * rate) as u32 {
                self.voices.free(i);
            }
        } else {
            v.quiet = 0;
        }
    }
}

jig_dsp::export_plugin!(JigWind);
