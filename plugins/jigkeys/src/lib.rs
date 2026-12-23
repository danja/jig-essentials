// plugins/jigkeys/src/lib.rs
//
// JigKeys: a tonewheel organ and three electric pianos, through an amp and a rotary speaker. The
// organ's tonewheels turn all the time (128 phases, one for each note of the equal-tempered scale,
// as the real ones are); a key only adds nine of them, at the drawbars' levels. A piano voice is a
// small modal bank struck by a pulse, then a pickup's nonlinearity. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
mod rotary;
#[cfg(test)]
mod tests;

use jig_dsp::osc::Noise;
use jig_dsp::shaper::{Clipper, Shape};
use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::{note_hz, Adsr, FractionalDelay, Io, Modal, Output, Plugin};
use params::{param, reading};
use rotary::Rotary;

const V: usize = 16;
const TABLE: usize = 2048;
const WHEELS: usize = 128;
const ORGAN: usize = 0;

/// Each drawbar's pitch, in semitones above the key: 16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1'.
const OFFSETS: [i32; 9] = [-12, 7, 0, 12, 19, 24, 28, 31, 36];
const BARS: [u32; 9] = [param::BAR_16, param::BAR_5, param::BAR_8, param::BAR_4, param::BAR_3, param::BAR_2, param::BAR_1_6, param::BAR_1_3, param::BAR_1];
/// The scanner's deviation of delay in seconds for V1 to V3 (and C1 to C3), and its speed.
const SCANNER: [f64; 3] = [0.00015, 0.0003, 0.0005];
const SCANNER_HZ: f64 = 6.9;
/// The highest tonewheel's frequency: a partial above it folds down an octave.
const TOP_WHEEL_HZ: f64 = 8000.0;

/// Piano models: mode ratios, gains, and seconds to fall 60 dB at middle C (the first), then fixed.
struct Piano {
    ratio: [f64; 4],
    gain: [f64; 4],
    t60: [f64; 4],
    /// How the first's time falls with pitch (an exponent on 262 Hz over f).
    pitch_law: f64,
    /// The amount of pickup bend.
    bark: f64,
}

const PIANOS: [Piano; 3] = [
    Piano { ratio: [1.0, 6.27, 17.55, 34.4], gain: [0.5, 0.35, 0.12, 0.06], t60: [6.0, 0.5, 0.15, 0.06], pitch_law: 0.4, bark: 0.5 },
    Piano { ratio: [1.0, 5.95, 16.0, 31.0], gain: [0.5, 0.25, 0.1, 0.05], t60: [4.0, 0.25, 0.09, 0.04], pitch_law: 0.35, bark: 1.0 },
    Piano { ratio: [1.0, 2.002, 3.006, 4.012], gain: [0.5, 0.3, 0.18, 0.1], t60: [5.0, 3.0, 2.0, 1.2], pitch_law: 0.5, bark: 0.0 },
];

#[derive(Clone, Copy)]
struct Voice {
    note: u8,
    env: Adsr,
    modal: Modal<4>,
    /// The strike (pianos): its position, length, and size.
    at: u32,
    length: u32,
    force: f64,
    bark: f64,
    click: f64,
    noise: Noise,
    prev_noise: f64,
    dc_in: f64,
    dc: f64,
    pan: f64,
    released: bool,
}

struct JigKeys {
    rate: f64,
    p: [f32; param::COUNT],
    table: [f32; TABLE + 1],
    wheel_phase: [f64; WHEELS],
    wheel_inc: [f64; WHEELS],
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    bar_gain: [f64; 9],
    perc: f64,
    perc_k: f64,
    scanner: FractionalDelay<1024>,
    scanner_phase: f64,
    tremolo_phase: f64,
    clip: [Clipper; 2],
    rotary: Rotary,
    output: Output,
}

/// 6.5 dB down, so that a chord played at a velocity of 100 stays clear of the limiter: the reed piano and the full organ are the loudest.
const HEADROOM: f64 = 0.4732;

fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 {
        x
    } else {
        libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x)
    }
}

impl JigKeys {
    fn instrument(&self) -> usize {
        (self.p[param::INSTRUMENT as usize] as usize).min(3)
    }

    /// The sine of a phase 0 to 1, by the table with linear interpolation.
    #[inline]
    fn sine(&self, phase: f64) -> f64 {
        let x = phase * TABLE as f64;
        let i = x as usize;
        let f = (x - i as f64) as f32;
        (self.table[i] + (self.table[i + 1] - self.table[i]) * f) as f64
    }

    /// The tonewheel for a note: one an octave down while it is above the top wheel, and not below 0.
    fn wheel(note: i32) -> usize {
        let mut n = note.clamp(-60, 400);
        while n < 0 {
            n += 12;
        }
        while n > 0 && note_hz(n as f64) > TOP_WHEEL_HZ {
            n -= 12;
        }
        n.clamp(0, WHEELS as i32 - 1) as usize
    }

    fn set_bars(&mut self) {
        for (i, port) in BARS.iter().enumerate() {
            let pos = self.p[*port as usize] as f64;
            // Eight steps of 3 dB; zero is off.
            self.bar_gain[i] = if pos < 0.5 { 0.0 } else { libm::pow(10.0, -3.0 * (8.0 - pos) / 20.0) };
        }
    }

    fn set_percussion(&mut self) {
        let slow = self.p[param::PERC_DECAY as usize] >= 0.5;
        // 60 dB in 0.25 s, or in 0.8 s.
        self.perc_k = libm::exp(-6.907755 / ((if slow { 0.8 } else { 0.25 }) * self.rate));
    }

    fn start(&mut self, channel: u8, note: u8, velocity: u8) {
        let first = self.voices.held_notes() == 0;
        let (i, _) = self.voices.note_on(channel, note, velocity, V);
        let kind = self.instrument();
        let tone = self.p[param::TONE as usize] as f64 / 100.0;
        let vel = velocity as f64 / 127.0;
        let rate = self.rate;
        let click = self.p[param::CLICK as usize] as f64 / 100.0;
        let perc_on = self.p[param::PERCUSSION as usize] >= 0.5;
        if kind == ORGAN && first && perc_on {
            self.perc = 1.0;
        }
        let v = &mut self.voice[i];
        v.note = note;
        v.released = false;
        v.pan = ((note as f64 - 60.0) / 60.0).clamp(-0.4, 0.4);
        v.dc = 0.0;
        v.dc_in = 0.0;
        v.noise.seed(0x0123_4567u32.wrapping_add(note as u32 * 7919).wrapping_add(i as u32 * 104729));
        if kind == ORGAN {
            v.env.set(rate, 0.003, 0.1, 1.0, 0.015);
            v.env.gate_on();
            v.click = click;
            v.at = 0;
            v.length = 0;
        } else {
            let model = &PIANOS[kind - 1];
            let f0 = note_hz(note as f64);
            let law = libm::pow(262.0 / f0, model.pitch_law).clamp(0.2, 4.0);
            v.modal.clear(4);
            for k in 0..4 {
                let hz = f0 * model.ratio[k];
                // The harder you strike or the higher the tone, the more of the upper modes.
                let upper = if k == 0 { 1.0 } else { vel * vel * (0.15 + 1.4 * tone) };
                let t = if k == 0 { model.t60[0] * law } else { model.t60[k] * (0.6 + 0.4 * law) };
                v.modal.set(k, rate, hz, t, model.gain[k] * upper);
            }
            // A soft hammer is a long contact.
            v.length = ((0.0025 * (1.2 - tone) * (1.3 - 0.8 * vel) * rate) as u32).max(3);
            v.at = 0;
            v.force = 0.5 + 0.5 * vel;
            v.bark = model.bark * (0.2 + 0.8 * vel);
            v.env.kill();
            v.click = 0.0;
        }
    }

    fn release(&mut self, i: usize) {
        let kind = self.instrument();
        let v = &mut self.voice[i];
        v.released = true;
        if kind == ORGAN {
            v.env.gate_off();
        } else {
            // The damper falls on the strings.
            v.modal.damp(14.0);
        }
    }
}

// Safety: numbers, arrays and the DSP types, all valid as zeros once init has run.
unsafe impl Plugin for JigKeys {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.midi.init();
        for i in 0..=TABLE {
            self.table[i] = libm::sin(core::f64::consts::TAU * i as f64 / TABLE as f64) as f32;
        }
        for n in 0..WHEELS {
            self.wheel_inc[n] = note_hz(n as f64) / self.rate;
            // The wheels start in a fixed, spread phase: the same sound every time.
            self.wheel_phase[n] = (n as f64 * 0.618_033_988_75) % 1.0;
        }
        self.rotary.init(self.rate);
        for c in &mut self.clip {
            c.set(Shape::Soft, 1.0);
        }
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
            param::PERC_DECAY => self.set_percussion(),
            x if BARS.contains(&x) => self.set_bars(),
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
                // The pedal is for the pianos: an organ's key is the whole of its sustain.
                let on = self.instrument() != ORGAN && down;
                self.voices.pedal(on, |i| released[i] = true);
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
        let kind = self.instrument();
        let vib = self.p[param::VIBRATO as usize] as usize;
        let tremolo = self.p[param::TREMOLO as usize] as f64 / 100.0;
        let tremolo_rate = self.p[param::TREMOLO_RATE as usize] as f64;
        let drive = libm::pow(10.0, self.p[param::DRIVE as usize] as f64 / 20.0);
        let makeup = 1.0 / libm::sqrt(drive);
        let wheel_up = self.midi.channel[0].modwheel >= 0.5;
        let rotary_mode = match self.p[param::ROTARY as usize] as usize {
            0 => 0,
            m => {
                // The mod wheel flips Slow and Fast.
                if wheel_up { 3 - m } else { m }
            }
        };
        let perc_wheel = match self.p[param::PERCUSSION as usize] as usize {
            1 => 3usize,
            _ => 7,
        };
        let click_scale = 0.35;
        for n in 0..frames {
            for w in 0..WHEELS {
                self.wheel_phase[w] += self.wheel_inc[w];
                if self.wheel_phase[w] >= 1.0 {
                    self.wheel_phase[w] -= 1.0;
                }
            }
            self.perc *= self.perc_k;
            let mut sum = [0.0f64; 2];
            for i in 0..V {
                if self.voices.slot[i].state == jig_dsp::voice::FREE {
                    continue;
                }
                let note = self.voice[i].note as i32;
                let y = if kind == ORGAN {
                    let env = self.voice[i].env.next();
                    if self.voice[i].env.is_idle() && self.voice[i].released {
                        self.voices.free(i);
                        continue;
                    }
                    let mut s = 0.0;
                    for b in 0..9 {
                        if self.bar_gain[b] > 0.0 {
                            s += self.bar_gain[b] * self.sine(self.wheel_phase[Self::wheel(note + OFFSETS[b])]);
                        }
                    }
                    if self.perc > 1.0e-4 {
                        let offset = OFFSETS[perc_wheel];
                        s += 1.4 * self.perc * self.sine(self.wheel_phase[Self::wheel(note + offset)]);
                    }
                    let v = &mut self.voice[i];
                    let raw = v.noise.next();
                    let burst = (raw - v.prev_noise) * v.click * click_scale;
                    v.prev_noise = raw;
                    v.click *= 0.995;
                    (s * 0.1 + burst * 0.6) * env
                } else {
                    let v = &mut self.voice[i];
                    let x = if v.at < v.length {
                        let phase = (v.at as f64 + 0.5) / v.length as f64;
                        v.at += 1;
                        (1.0 - libm::cos(core::f64::consts::TAU * phase)) / v.length as f64 * v.force
                    } else {
                        0.0
                    };
                    let m = v.modal.process(x);
                    // The pickup: an asymmetric curve whose 2nd harmonic grows with the blow; its DC is taken out.
                    let bent = m + v.bark * 2.0 * m * m;
                    let out = bent - v.dc_in + 0.995 * v.dc;
                    v.dc_in = bent;
                    v.dc = out;
                    if v.released && v.modal.is_silent() {
                        self.voices.free(i);
                        continue;
                    }
                    out * 0.9
                };
                let angle = (self.voice[i].pan + 1.0) * core::f64::consts::FRAC_PI_4;
                sum[0] += y * libm::cos(angle) * core::f64::consts::SQRT_2;
                sum[1] += y * libm::sin(angle) * core::f64::consts::SQRT_2;
            }
            let mut x = sum;
            if kind == ORGAN && vib > 0 {
                // The scanner: a delay that swings; the vibrato (V) is all of it, the chorus (C) half.
                self.scanner_phase += SCANNER_HZ / self.rate;
                if self.scanner_phase >= 1.0 {
                    self.scanner_phase -= 1.0;
                }
                let depth = SCANNER[(vib - 1) % 3];
                let delay = (self.rate * depth * (1.0 + libm::sin(core::f64::consts::TAU * self.scanner_phase)) + 2.0) as f32;
                let mono = 0.5 * (x[0] + x[1]);
                self.scanner.push(mono as f32);
                let wet = self.scanner.read(delay) as f64;
                let blend = if vib >= 4 { 0.5 } else { 1.0 };
                for c in 0..2 {
                    x[c] = x[c] * (1.0 - blend) + wet * blend;
                }
            } else if kind != ORGAN && tremolo > 0.0 {
                self.tremolo_phase += tremolo_rate / self.rate;
                if self.tremolo_phase >= 1.0 {
                    self.tremolo_phase -= 1.0;
                }
                let gain = 1.0 - tremolo * 0.5 * (1.0 + libm::sin(core::f64::consts::TAU * self.tremolo_phase));
                x = [x[0] * gain, x[1] * gain];
            }
            if drive > 1.001 {
                for c in 0..2 {
                    x[c] = self.clip[c].process(x[c] * drive) * makeup;
                }
            }
            let x = self.rotary.process(x, rotary_mode);
            let level = self.output.next() as f64 * HEADROOM;
            for c in 0..2 {
                io.output[c][n] = soft_limit(x[c] * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::HORN_HZ] = self.rotary.horn_hz() as f32;
        r[reading::DRUM_HZ] = self.rotary.drum_hz() as f32;
        r[reading::VOICES] = self.voices.active() as f32;
    }
}

jig_dsp::export_plugin!(JigKeys);
