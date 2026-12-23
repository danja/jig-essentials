// plugins/jigstring/src/lib.rs
//
// JigString: a digital waveguide for each note. A plucked or hammered string is one loop (a
// delay line, a loss filter and a dispersion chain) excited by a burst; a bowed string is the
// bow's friction at a point between two delay lines (after Smith, as in STK's Bowed). The loop's
// delay is tuned to the note exactly, from the phase delay of every piece in it. All the voices
// share one modal body. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::osc::Noise;
use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::waveguide::{Dispersion, Line, Loss};
use jig_dsp::{note_hz, Io, Modal, Output, Plugin};
use params::{param, reading};

const V: usize = 16;
const LINE: usize = 2048;
const COMB: usize = 1024;
const SECTIONS: usize = 4;
const BODY_MODES: usize = 8;
const CHUNK: usize = 32;

const PLUCK: usize = 0;
const BOW: usize = 1;
const HAMMER: usize = 2;

/// (Hz, seconds to fall 60 dB, peak gain at resonance) of eight body modes.
const BODIES: [[(f64, f64, f64); BODY_MODES]; 5] = [
    [(98.0, 0.25, 0.9), (200.0, 0.15, 1.0), (290.0, 0.1, 0.6), (400.0, 0.08, 0.5), (520.0, 0.06, 0.4), (700.0, 0.05, 0.3), (1100.0, 0.04, 0.25), (1500.0, 0.03, 0.2)],
    [(275.0, 0.12, 1.0), (460.0, 0.1, 0.8), (560.0, 0.08, 0.6), (700.0, 0.06, 0.6), (1000.0, 0.05, 0.5), (1500.0, 0.04, 0.5), (2300.0, 0.03, 0.4), (3000.0, 0.03, 0.4)],
    [(105.0, 0.2, 1.0), (190.0, 0.14, 0.9), (250.0, 0.1, 0.6), (330.0, 0.08, 0.6), (450.0, 0.06, 0.5), (650.0, 0.05, 0.4), (900.0, 0.04, 0.3), (1300.0, 0.03, 0.3)],
    [(130.0, 0.3, 0.8), (250.0, 0.25, 0.9), (400.0, 0.2, 0.7), (700.0, 0.12, 0.5), (1100.0, 0.1, 0.4), (1800.0, 0.08, 0.3), (2500.0, 0.06, 0.25), (3300.0, 0.05, 0.2)],
    [(180.0, 0.12, 0.9), (330.0, 0.1, 1.0), (520.0, 0.08, 0.8), (760.0, 0.06, 0.6), (1100.0, 0.05, 0.5), (1700.0, 0.04, 0.4), (2600.0, 0.03, 0.3), (3900.0, 0.03, 0.25)],
];

#[derive(Clone, Copy)]
struct Voice {
    mode: usize,
    /// The loop (pluck, hammer) or the bridge side (bow).
    line: Line<LINE>,
    neck: Line<LINE>,
    comb: Line<COMB>,
    loss: Loss,
    disp: Dispersion<SECTIONS>,
    noise: Noise,
    /// The note, its pitch with bend, and the bend the tuning was made for.
    note: f64,
    tuned_bend: f64,
    channel: u8,
    /// Excitation: samples played and its length, the one-pole filter state, its coefficient and force.
    at: u32,
    length: u32,
    lp: f64,
    lp_c: f64,
    force: f64,
    prev_pulse: f64,
    /// The loop's gain at f0 while held and when released, as a multiplier per trip round the loop.
    held: f64,
    released: bool,
    /// Bow: velocity now and its target, and the pressure.
    bow_v: f64,
    bow_max: f64,
    level: f64,
    pan: f64,
    dc: f64,
    dc_in: f64,
    quiet: u32,
}

struct JigString {
    rate: f64,
    p: [f32; param::COUNT],
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    body: Modal<BODY_MODES>,
    body_kind: usize,
    output: Output,
}

/// 8 dB down, so that a chord played at a velocity of 100 stays clear of the limiter: a pluck with no body are the loudest.
const HEADROOM: f64 = 0.3981;

fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 {
        x
    } else {
        libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x)
    }
}

impl JigString {
    fn build_body(&mut self) {
        let kind = (self.p[param::BODY as usize] as usize).min(5);
        self.body_kind = kind;
        self.body.clear(BODY_MODES);
        if kind == 0 {
            return;
        }
        for (i, (hz, t60, gain)) in BODIES[kind - 1].iter().enumerate() {
            // A resonance's peak is gain / (2 (1 - r)): ask for the peak.
            let pole = 6.907755 / (t60 * self.rate);
            self.body.set(i, self.rate, *hz, *t60, gain * 2.0 * pole * 0.5);
        }
    }

    /// The seconds a string takes to fall 60 dB while held.
    fn t60(&self, f0: f64) -> f64 {
        4.0 * self.p[param::DECAY as usize] as f64 / 100.0 * libm::pow(220.0 / f0, 0.3).clamp(0.3, 3.0)
    }

    /// Set the loop for pitch `pitch` (a note number, fractional with bend).
    fn tune(&mut self, i: usize, pitch: f64) {
        let f0 = note_hz(pitch).clamp(self.rate / (LINE as f64 - 8.0) * 1.2, self.rate * 0.2);
        let w = core::f64::consts::TAU * f0 / self.rate;
        let period = self.rate / f0;
        let bright = 0.15 + 0.85 * self.p[param::BRIGHTNESS as usize] as f64 / 100.0;
        let stiff = self.p[param::STIFFNESS as usize] as f64 / 100.0;
        let position = (self.p[param::POSITION as usize] as f64 / 100.0).clamp(0.02, 0.5);
        let t60 = self.t60(f0);
        let release = self.release_gain(f0);
        let v = &mut self.voice[i];
        // The all-pass coefficient: nothing below a few percent, then steeply, because the delay it takes
        // from the upper partials grows very fast as it nears -1.
        v.disp.set(if stiff > 0.0 { -(0.5 + 0.42 * stiff) } else { 0.0 });
        // The loss gain that makes the fundamental fall 60 dB in t60, whatever the low-pass costs it.
        v.loss.set(bright, 1.0);
        let at_f0 = v.loss.gain_at(w);
        let per_trip = libm::exp(-6.907755 / (f0 * t60));
        v.held = (per_trip / at_f0).min(0.99999);
        let g = if v.released { v.held.min(release) } else { v.held };
        v.loss.set(bright, g);
        let others = v.loss.delay_at(w) + v.disp.delay_at(w);
        let total = (period - others).max(4.0);
        if v.mode == BOW {
            v.line.tune((total * position).max(2.0), w);
            v.neck.tune((total * (1.0 - position)).max(2.0), w);
        } else {
            v.line.tune(total, w);
            v.comb.tune((total * position).max(1.0), w);
        }
        v.tuned_bend = pitch;
    }

    /// The gain per trip round a loop of pitch `f0` that stops it in the Damping time.
    fn release_gain(&self, f0: f64) -> f64 {
        let damping = self.p[param::DAMPING as usize] as f64 / 100.0;
        // 5 s at 0 to 0.08 s at 100.
        let t60 = 5.0 * libm::pow(0.016, damping);
        libm::exp(-6.907755 / (f0 * t60))
    }

    fn start(&mut self, channel: u8, note: u8, velocity: u8) {
        let limit = self.p[param::VOICES as usize] as usize;
        let (i, _) = self.voices.note_on(channel, note, velocity, limit);
        let mode = (self.p[param::EXCITATION as usize] as usize).min(2);
        {
            let v = &mut self.voice[i];
            v.mode = mode;
            v.line.clear();
            v.neck.clear();
            v.comb.clear();
            v.loss.reset();
            v.disp.reset();
            v.noise.seed(0x51ab_1e5u32.wrapping_add(note as u32 * 7919).wrapping_add(i as u32 * 104729));
            v.note = note as f64;
            v.channel = channel;
            v.released = false;
            v.lp = 0.0;
            v.prev_pulse = 0.0;
            v.dc = 0.0;
            v.dc_in = 0.0;
            v.quiet = 0;
            v.at = 0;
            v.pan = ((note as f64 - 60.0) / 48.0).clamp(-0.5, 0.5);
        }
        let vel = velocity as f64 / 127.0;
        self.tune(i, note as f64);
        let rate = self.rate;
        let period = rate / note_hz(note as f64);
        let v = &mut self.voice[i];
        v.force = libm::pow(vel, 1.2);
        v.level = 1.0;
        v.bow_v = 0.0;
        v.bow_max = 0.03 + 0.2 * vel;
        match mode {
            PLUCK => {
                v.length = (period as u32).clamp(32, 1500);
                v.lp_c = 0.12 + 0.85 * vel * vel;
            }
            HAMMER => {
                // A soft blow is a long contact: from 0.2 ms to 3 ms.
                v.length = ((0.003 - 0.0028 * vel) * rate) as u32 + 2;
                v.lp_c = 1.0;
            }
            _ => v.length = 0,
        }
    }
}

// Safety: numbers, arrays and the waveguide pieces, all valid as zeros once init has run.
unsafe impl Plugin for JigString {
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
        match index {
            param::OUTPUT => self.output.set(value),
            param::BODY => self.build_body(),
            _ => {}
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
                        self.release(i);
                    }
                }
            }
            Event::Pedal(down) => {
                let mut released = [false; V];
                self.voices.pedal(down, |i| released[i] = true);
                for i in 0..V {
                    if released[i] {
                        self.release(i);
                    }
                }
            }
            Event::AllNotesOff => {
                let mut released = [false; V];
                self.voices.all_off(|i| released[i] = true);
                for i in 0..V {
                    if released[i] {
                        self.release(i);
                    }
                }
            }
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let mut n = 0;
        while n < frames {
            let len = CHUNK.min(frames - n);
            let mut mix = [[0.0f64; CHUNK]; 2];
            let range = self.p[param::VOICES as usize];
            let _ = range;
            for i in 0..V {
                if self.voices.slot[i].state == jig_dsp::voice::FREE {
                    continue;
                }
                // Pitch bend and bow pressure are read once a chunk.
                let channel = self.midi.channel[(self.voice[i].channel & 15) as usize];
                let pitch = self.voice[i].note + channel.bend as f64 * if channel.bend_range > 0.0 { channel.bend_range as f64 } else { 2.0 };
                if libm::fabs(pitch - self.voice[i].tuned_bend) > 0.001 {
                    self.tune(i, pitch);
                }
                let pressure = (self.p[param::BOW_PRESSURE as usize] as f64 / 100.0 + 0.5 * channel.modwheel as f64 + 0.5 * channel.pressure as f64).clamp(0.0, 1.0);
                self.render(i, len, pressure, &mut mix);
            }
            for t in 0..len {
                let level = self.output.next() as f64 * HEADROOM;
                let dry = 0.5 * (mix[0][t] + mix[1][t]);
                let body = if self.body_kind == 0 { 0.0 } else { self.body.process(dry) };
                for c in 0..2 {
                    let y = mix[c][t] * if self.body_kind == 0 { 1.0 } else { 0.55 } + body * 1.2;
                    io.output[c][n + t] = soft_limit(y * level) as f32;
                }
            }
            n += len;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::VOICES] = self.voices.active() as f32;
    }
}

impl JigString {
    fn release(&mut self, i: usize) {
        let v = &mut self.voice[i];
        v.released = true;
        let pitch = v.note + 0.0;
        // Retune with the release's loss in the loop.
        let bend = v.tuned_bend;
        let _ = pitch;
        self.tune(i, bend);
    }

    fn render(&mut self, i: usize, len: usize, pressure: f64, mix: &mut [[f64; CHUNK]; 2]) {
        let rate = self.rate;
        let slope = 5.0 - 4.0 * pressure;
        let v = &mut self.voice[i];
        let angle = (v.pan + 1.0) * core::f64::consts::FRAC_PI_4;
        let (l, r) = (libm::cos(angle) * core::f64::consts::SQRT_2, libm::sin(angle) * core::f64::consts::SQRT_2);
        let mut loud = 0.0f64;
        for t in 0..len {
            let y = if v.mode == BOW {
                // The bow rises to speed over 60 ms and lifts in 30 ms.
                let target = if v.released { 0.0 } else { v.bow_max };
                let rate_of_change = v.bow_max / ((if v.released { 0.03 } else { 0.06 }) * rate);
                if v.bow_v < target {
                    v.bow_v = (v.bow_v + rate_of_change).min(target);
                } else {
                    v.bow_v = (v.bow_v - rate_of_change).max(target);
                }
                let bridge_out = v.line.read();
                let neck_out = v.neck.read();
                let bridge_reflection = -v.loss.process(v.disp.process(bridge_out));
                let nut_reflection = -neck_out;
                let string_v = bridge_reflection + nut_reflection;
                let dv = v.bow_v - string_v;
                let s = libm::fabs(dv * slope) + 0.75;
                let s2 = s * s;
                let friction = (1.0 / (s2 * s2)).min(1.0);
                let new_v = dv * friction;
                v.neck.write(bridge_reflection + new_v);
                v.line.write(nut_reflection + new_v);
                bridge_out * 0.6
            } else {
                // The excitation, then through the position comb.
                let x = if v.at < v.length {
                    let phase = (v.at as f64 + 0.5) / v.length as f64;
                    v.at += 1;
                    if v.mode == PLUCK {
                        let n = v.noise.next();
                        v.lp += v.lp_c * (n - v.lp);
                        v.lp * libm::sin(core::f64::consts::PI * phase) * 1.2 * v.force
                    } else {
                        let pulse = 0.5 * (1.0 - libm::cos(core::f64::consts::TAU * phase));
                        let d = (pulse - v.prev_pulse) * v.length as f64 * 0.12;
                        v.prev_pulse = pulse;
                        d * v.force
                    }
                } else {
                    0.0
                };
                let shaped = x - v.comb.tick(x);
                let fed = v.line.read();
                let filtered = v.loss.process(v.disp.process(fed));
                let s = shaped + filtered;
                v.line.write(s);
                s
            };
            // The output has no DC.
            let out = y - v.dc_in + 0.995 * v.dc;
            v.dc_in = y;
            v.dc = out;
            loud = loud.max(libm::fabs(out));
            mix[0][t] += out * l * v.level;
            mix[1][t] += out * r * v.level;
        }
        // A released string that has gone quiet frees its voice.
        if v.released && loud < 1.0e-6 {
            v.quiet += len as u32;
            if v.quiet > (0.2 * rate) as u32 {
                self.voices.free(i);
            }
        } else {
            v.quiet = 0;
        }
    }
}

jig_dsp::export_plugin!(JigString);
