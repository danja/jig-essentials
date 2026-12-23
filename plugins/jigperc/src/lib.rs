// plugins/jigperc/src/lib.rs
//
// JigPerc: modal synthesis. A note-on starts a voice whose modal bank (16 modes) takes its
// frequencies from the Object, its decays from the Material and its mode gains from where it
// is struck; the strike is a short raised-cosine pulse whose width is the mallet's hardness.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::{note_hz, Io, Modal, Output, Plugin};
use params::{param, reading};

const V: usize = 16;
const MODES: usize = 16;
const CHUNK: usize = 32;

/// Mode frequencies over the fundamental, 16 for each object. The bar is the free-free beam
/// (exact for the first six, then the (n + 1/2)^2 law); the plate is a free circular plate; the
/// membrane is the ideal circular drum (Bessel zeros over the first); the bell is a church bell's
/// partials from the hum, the prime on 1.
const OBJECTS: [[f64; MODES]; 4] = [
    [1.0, 2.7565, 5.4039, 8.9330, 13.3443, 18.6379, 24.8138, 31.8719, 39.8123, 48.6350, 58.3400, 68.9250, 80.3950, 92.7500, 105.9900, 120.1100],
    [1.0, 1.73, 2.33, 3.12, 3.91, 4.30, 5.61, 6.28, 7.35, 8.53, 9.40, 10.62, 11.47, 12.85, 13.90, 15.30],
    [1.0, 1.5933, 2.1355, 2.2954, 2.6531, 2.9173, 3.1555, 3.5001, 3.5984, 3.6475, 4.0604, 4.1544, 4.2304, 4.6011, 4.6495, 4.9020],
    [1.0, 2.0, 2.4, 3.0, 4.0, 5.02, 5.33, 6.0, 7.0, 8.05, 9.0, 10.1, 11.0, 12.2, 13.4, 14.7],
];

/// Per material: the fundamental's time to fall 60 dB at 440 Hz (s), how much faster the highs
/// die (the decay of mode k is the first's over 1 + a (ratio - 1)^b), and b.
const MATERIALS: [[f64; 3]; 4] = [[0.9, 0.45, 0.9], [6.0, 0.06, 0.8], [3.5, 0.12, 0.8], [0.45, 0.5, 0.9]];

/// Pulse widths in seconds for the four mallets, at full velocity.
const MALLET_MS: [f64; 4] = [3.5, 1.4, 0.6, 0.2];

#[derive(Clone, Copy)]
struct Voice {
    modal: Modal<MODES>,
    /// Samples into the strike, and its length.
    at: u32,
    length: u32,
    force: f64,
    pan: f64,
    channel: u8,
    level: f64,
    age: u32,
    damp: f64,
}

struct JigPerc {
    rate: f64,
    p: [f32; param::COUNT],
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    strikes: u32,
    output: Output,
}

/// 8 dB down, so that a chord played at a velocity of 100 stays clear of the limiter: plates and bells are the loudest.
const HEADROOM: f64 = 0.3981;

fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 {
        x
    } else {
        libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x)
    }
}

/// A repeatable pseudo-random number 0 to 1 from a counter and a salt.
fn jitter(n: u32, salt: u32) -> f64 {
    let mut z = (n as u64) << 32 | salt as u64;
    z = z.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

impl JigPerc {
    /// The mode frequencies and gains for the settings, for a fundamental `f0`.
    fn modes(&self, f0: f64, strike: u32, out: &mut [(f64, f64, f64); MODES]) {
        let p = &self.p;
        let object = (p[param::OBJECT as usize] as usize).min(3);
        let material = MATERIALS[(p[param::MATERIAL as usize] as usize).min(3)];
        let decay = p[param::DECAY as usize] as f64 / 100.0;
        let position = (p[param::POSITION as usize] as f64 / 100.0).clamp(0.03, 0.97);
        let resonator = p[param::RESONATOR as usize] as f64 / 100.0;
        let inh = p[param::INHARMONICITY as usize] as f64 / 100.0;
        // Lower notes ring longer, as a longer bar does.
        let t0 = material[0] * decay * libm::pow(440.0 / f0.max(30.0), 0.5).clamp(0.3, 3.0);
        for k in 0..MODES {
            let ideal = OBJECTS[object][k];
            let harmonic = (k + 1) as f64;
            let ratio = if inh < 0.0 { ideal + (-inh) * (harmonic - ideal) } else { ideal * (1.0 + inh * 0.04 * k as f64) };
            // Each strike is a little different: the pitch of the upper modes and their levels.
            let wobble = 1.0 + 0.0008 * (jitter(strike, k as u32) - 0.5) * k as f64;
            let t60 = t0 / (1.0 + material[1] * libm::pow((ratio - 1.0).max(0.0), material[2]));
            // Where it is struck: a mode with a node there is not excited. The membrane and plate use
            // the same sine law for their mode number as a stand-in for their shapes.
            let n = match object {
                0 => (k + 1) as f64,
                3 => (k + 1) as f64 * 0.5 + 0.5,
                _ => (k + 1) as f64,
            };
            let shape = libm::fabs(libm::sin(core::f64::consts::PI * n * position));
            let mut gain = (0.02 + shape) / (1.0 + 0.1 * k as f64) * (0.9 + 0.2 * jitter(strike, 100 + k as u32));
            let mut t = t60;
            if k == 0 {
                gain *= 1.0 + 2.0 * resonator;
                t *= 1.0 + resonator;
            }
            out[k] = (f0 * ratio * wobble, t, gain * 0.5);
        }
        let _ = reading::VOICES;
    }

    fn start(&mut self, channel: u8, note: u8, velocity: u8) {
        let limit = self.p[param::VOICES as usize] as usize;
        let (i, _) = self.voices.note_on(channel, note, velocity, limit);
        self.strikes = self.strikes.wrapping_add(1);
        let mut modes = [(0.0, 0.0, 0.0); MODES];
        let f0 = note_hz(note as f64);
        self.modes(f0, self.strikes, &mut modes);
        let v = &mut self.voice[i];
        v.modal.clear(MODES);
        for (k, (hz, t60, gain)) in modes.iter().enumerate() {
            v.modal.set(k, self.rate, *hz, *t60, *gain);
        }
        let vel = velocity as f64 / 127.0;
        let mallet = MALLET_MS[(self.p[param::MALLET as usize] as usize).min(3)];
        // A harder blow is a shorter contact.
        v.length = ((mallet * (1.4 - 0.8 * vel) * 0.001 * self.rate) as u32).max(2);
        v.at = 0;
        v.force = libm::pow(vel, 1.3);
        v.pan = ((note as f64 - 60.0) / 40.0).clamp(-0.5, 0.5);
        v.channel = channel;
        v.level = 1.0;
        v.age = 0;
        v.damp = 1.0;
    }
}

// Safety: numbers, arrays and the modal banks, all valid as zeros once init has run.
unsafe impl Plugin for JigPerc {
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
            // A struck bar rings on through its note-off.
            Event::NoteOff { channel, note } => self.voices.note_off(channel, note, |_| {}),
            Event::AllNotesOff => {
                for v in &mut self.voice {
                    v.damp = 20.0;
                }
            }
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let mut n = 0;
        while n < frames {
            let len = CHUNK.min(frames - n);
            // Aftertouch damps the notes on its channel.
            for i in 0..V {
                if self.voices.slot[i].state != jig_dsp::voice::FREE {
                    let pressure = self.midi.channel[(self.voice[i].channel & 15) as usize].pressure as f64;
                    let damp = (1.0 + 9.0 * pressure).max(if self.voice[i].damp > 1.5 { self.voice[i].damp } else { 1.0 });
                    if libm::fabs(damp - self.voice[i].damp) > 0.01 {
                        self.voice[i].damp = damp;
                        self.voice[i].modal.damp(damp);
                    }
                }
            }
            let mut mix = [[0.0f64; CHUNK]; 2];
            for i in 0..V {
                if self.voices.slot[i].state == jig_dsp::voice::FREE {
                    continue;
                }
                let v = &mut self.voice[i];
                let angle = (v.pan + 1.0) * core::f64::consts::FRAC_PI_4;
                let (l, r) = (libm::cos(angle) * core::f64::consts::SQRT_2, libm::sin(angle) * core::f64::consts::SQRT_2);
                let mut quiet = true;
                for t in 0..len {
                    let x = if v.at < v.length {
                        let phase = (v.at as f64 + 0.5) / v.length as f64;
                        v.at += 1;
                        (1.0 - libm::cos(core::f64::consts::TAU * phase)) / v.length as f64 * v.force
                    } else {
                        0.0
                    };
                    let y = v.modal.process(x);
                    if libm::fabs(y) > 1.0e-7 {
                        quiet = false;
                    }
                    mix[0][t] += y * l;
                    mix[1][t] += y * r;
                }
                v.age = v.age.saturating_add(len as u32);
                if quiet && v.at >= v.length && v.modal.is_silent() {
                    self.voices.free(i);
                }
            }
            for t in 0..len {
                let level = self.output.next() as f64 * HEADROOM;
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

jig_dsp::export_plugin!(JigPerc);
