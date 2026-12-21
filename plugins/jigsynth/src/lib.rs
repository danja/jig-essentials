// plugins/jigsynth/src/lib.rs
//
// JigSynth: sixteen voices, each with two oscillators (each up to four unison
// copies), a sub and noise, summed into a left and a right filter (ladder or
// state variable) and shaped by an amplitude and a filter envelope. Pitch, the
// filter and the mod matrix are worked out every CHUNK frames per voice, the
// oscillators, filters and envelopes every frame. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::osc::{self, Noise, Osc};
use jig_dsp::plugin::Transport;
use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::{lfo, note_hz, Adsr, Io, Ladder, Output, Plugin, Svf};
use params::{param, reading};

const V: usize = 16;
const U: usize = 4;
/// Frames between recalculations of pitch, cutoff and the matrix.
const CHUNK: usize = 16;
/// Cycle length in beats for the sync choices after Free.
const SYNC_BEATS: [f64; 5] = [4.0, 2.0, 1.0, 0.5, 0.25];
const DEFAULT_BEATS_PER_SECOND: f64 = 2.0;
/// A voice at full velocity and full sustain peaks here, before the output stage.
const VOICE_GAIN: f64 = 0.18;
const MPE_MEMBER_BEND: f64 = 48.0;

// The destinations of the matrix.
const PITCH: usize = 0;
const OSC2_PITCH: usize = 1;
const PULSE: usize = 2;
const CUTOFF: usize = 3;
const RESONANCE: usize = 4;
const LEVEL: usize = 5;
const PAN: usize = 6;

#[derive(Clone, Copy)]
struct Voice {
    osc1: [Osc; U],
    osc2: [Osc; U],
    sub: Osc,
    noise: Noise,
    ladder: [Ladder; 2],
    svf: [Svf; 2],
    amp: Adsr,
    flt: Adsr,
    /// The pitch now, in semitones (glides toward `target`).
    pitch: f64,
    target: f64,
    velocity: f64,
    flt_level: f64,
}

#[derive(Clone, Copy)]
struct Lfo {
    shape: usize,
    rate: f64,
    sync: usize,
    free: f64,
    value: f64,
}

#[derive(Clone, Copy)]
struct Slot {
    source: usize,
    dest: usize,
    amount: f64,
}

struct JigSynth {
    rate: f64,
    p: [f32; param::COUNT],
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    lfo: [Lfo; 2],
    slot: [Slot; 4],
    transport: Transport,
    last_pitch: f64,
    has_last: bool,
    output: Output,
}

fn octaves(x: f64) -> f64 {
    libm::exp(x * core::f64::consts::LN_2)
}

fn cents(c: f64) -> f64 {
    libm::exp(c * (core::f64::consts::LN_2 / 1200.0))
}

impl JigSynth {
    fn retime(&mut self) {
        let p = &self.p;
        let ms = |i: u32| p[i as usize] as f64 * 0.001;
        for v in &mut self.voice {
            v.amp.set(self.rate, ms(param::AMP_ATTACK), ms(param::AMP_DECAY), p[param::AMP_SUSTAIN as usize] as f64 / 100.0, ms(param::AMP_RELEASE));
            v.flt.set(self.rate, ms(param::FLT_ATTACK), ms(param::FLT_DECAY), p[param::FLT_SUSTAIN as usize] as f64 / 100.0, ms(param::FLT_RELEASE));
        }
    }

    fn start(&mut self, channel: u8, note: u8, velocity: u8) {
        let limit = self.p[param::VOICES as usize] as usize;
        let (i, stolen) = self.voices.note_on(channel, note, velocity, limit);
        let glide = self.p[param::GLIDE as usize] > 0.0 && self.has_last;
        let target = note as f64;
        let v = &mut self.voice[i];
        if !stolen && v.amp.is_idle() {
            for c in 0..2 {
                v.ladder[c].reset();
                v.svf[c].reset();
            }
            for u in 0..U {
                v.osc1[u].set_phase(0.0);
                v.osc2[u].set_phase(0.0);
            }
            v.sub.set_phase(0.0);
            v.noise.seed(0x1234_5678u32.wrapping_add(i as u32 * 7919).wrapping_add(note as u32 * 104729));
            // The envelope's level starts from the idle 0 on a fresh voice.
        }
        v.target = target;
        v.pitch = if glide { self.last_pitch } else { target };
        v.velocity = velocity as f64 / 127.0;
        v.amp.gate_on();
        v.flt.gate_on();
        self.last_pitch = target;
        self.has_last = true;
    }

    fn lfo_position(&self, which: usize, chunk_start: usize) -> Option<f64> {
        let l = &self.lfo[which];
        if l.sync == 0 || !self.transport.playing {
            return None;
        }
        let beats = SYNC_BEATS[(l.sync - 1).min(SYNC_BEATS.len() - 1)];
        Some((self.transport.beat + chunk_start as f64 * self.transport.beats_per_frame) / beats)
    }
}

// Safety: numbers, arrays and the DSP types, all valid as zeros once init has run.
unsafe impl Plugin for JigSynth {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.midi.init();
        for v in &mut self.voice {
            v.noise.seed(1);
        }
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        self.p = [0.0; param::COUNT];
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
            param::AMP_ATTACK | param::AMP_DECAY | param::AMP_SUSTAIN | param::AMP_RELEASE | param::FLT_ATTACK | param::FLT_DECAY
            | param::FLT_SUSTAIN | param::FLT_RELEASE => self.retime(),
            param::LFO1_SHAPE => self.lfo[0].shape = value as usize,
            param::LFO1_RATE => self.lfo[0].rate = value as f64,
            param::LFO1_SYNC => self.lfo[0].sync = value as usize,
            param::LFO2_SHAPE => self.lfo[1].shape = value as usize,
            param::LFO2_RATE => self.lfo[1].rate = value as f64,
            param::LFO2_SYNC => self.lfo[1].sync = value as usize,
            param::MOD1_SOURCE => self.slot[0].source = value as usize,
            param::MOD1_DEST => self.slot[0].dest = value as usize,
            param::MOD1_AMOUNT => self.slot[0].amount = value as f64 / 100.0,
            param::MOD2_SOURCE => self.slot[1].source = value as usize,
            param::MOD2_DEST => self.slot[1].dest = value as usize,
            param::MOD2_AMOUNT => self.slot[1].amount = value as f64 / 100.0,
            param::MOD3_SOURCE => self.slot[2].source = value as usize,
            param::MOD3_DEST => self.slot[2].dest = value as usize,
            param::MOD3_AMOUNT => self.slot[2].amount = value as f64 / 100.0,
            param::MOD4_SOURCE => self.slot[3].source = value as usize,
            param::MOD4_DEST => self.slot[3].dest = value as usize,
            param::MOD4_AMOUNT => self.slot[3].amount = value as f64 / 100.0,
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        self.transport = *transport;
    }

    fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        match self.midi.handle(status, d1, d2) {
            Event::NoteOn { channel, note, velocity } => self.start(channel, note, velocity),
            Event::NoteOff { channel, note } => {
                let v = &mut self.voice;
                self.voices.note_off(channel, note, |i| {
                    v[i].amp.gate_off();
                    v[i].flt.gate_off();
                });
            }
            Event::Pedal(down) => {
                let v = &mut self.voice;
                self.voices.pedal(down, |i| {
                    v[i].amp.gate_off();
                    v[i].flt.gate_off();
                });
            }
            Event::AllNotesOff => {
                let v = &mut self.voice;
                self.voices.all_off(|i| {
                    v[i].amp.gate_off();
                    v[i].flt.gate_off();
                });
            }
            Event::State | Event::None => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let mut n = 0;
        while n < frames {
            let len = CHUNK.min(frames - n);
            let mut mix = [[0.0f64; CHUNK]; 2];
            self.advance_lfos(n, len);
            for i in 0..V {
                if self.voices.slot[i].state == jig_dsp::voice::FREE {
                    continue;
                }
                if self.voice[i].amp.is_idle() && self.voices.slot[i].state != jig_dsp::voice::HELD {
                    self.voices.free(i);
                    continue;
                }
                self.render(i, len, &mut mix);
            }
            for k in 0..len {
                let level = self.output.next() as f64;
                for c in 0..2 {
                    io.output[c][n + k] = soft_limit(mix[c][k] * level) as f32;
                }
            }
            n += len;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::VOICES] = self.voices.active() as f32;
    }
}

/// Transparent below 0.8, then bends toward 1 so a dense chord cannot clip.
fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 {
        x
    } else {
        libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x)
    }
}

impl JigSynth {
    fn advance_lfos(&mut self, start: usize, len: usize) {
        for w in 0..2 {
            let step = self.lfo[w].rate * len as f64 / self.rate;
            let position = match self.lfo_position(w, start) {
                Some(p) => p,
                None => {
                    self.lfo[w].free += if self.lfo[w].sync > 0 { DEFAULT_BEATS_PER_SECOND / SYNC_BEATS[self.lfo[w].sync - 1] * len as f64 / self.rate } else { step };
                    self.lfo[w].free
                }
            };
            let (phase, cycle) = lfo::at(position);
            self.lfo[w].value = lfo::value(self.lfo[w].shape, phase, cycle);
        }
    }

    /// One voice's `len` frames, added into `mix`.
    fn render(&mut self, i: usize, len: usize, mix: &mut [[f64; CHUNK]; 2]) {
        let p = self.p;
        let slot = self.voices.slot[i];
        let channel = self.midi.channel[(slot.channel & 15) as usize];
        let master = self.midi.channel[0];
        let mpe = p[param::MPE as usize] >= 0.5;
        let v = &mut self.voice[i];

        // Mod sources, then what the matrix makes of them.
        let flt_env = v.flt_level;
        let source = |s: usize| -> f64 {
            match s {
                1 => self.lfo[0].value,
                2 => self.lfo[1].value,
                3 => flt_env,
                4 => v.velocity,
                5 => channel.modwheel as f64,
                6 => channel.pressure as f64,
                7 => channel.slide as f64,
                _ => 0.0,
            }
        };
        let mut m = [0.0f64; 7];
        for s in &self.slot {
            if s.source > 0 && s.amount != 0.0 {
                m[s.dest.min(6)] += s.amount * source(s.source);
            }
        }

        // Glide, bend, then the pitch the oscillators run at.
        let glide_ms = p[param::GLIDE as usize] as f64;
        if glide_ms > 0.0 {
            // A quarter of the time as the time constant: 98% of the way there in the glide time.
            let coeff = 1.0 - libm::exp(-(len as f64) / (glide_ms * 0.00025 * self.rate));
            v.pitch += (v.target - v.pitch) * coeff;
        } else {
            v.pitch = v.target;
        }
        let range = p[param::BEND_RANGE as usize] as f64;
        let bend = if mpe && slot.channel != 0 {
            channel.bend as f64 * MPE_MEMBER_BEND + master.bend as f64 * range
        } else if channel.bend_range > 0.0 {
            channel.bend as f64 * channel.bend_range as f64
        } else {
            channel.bend as f64 * range
        };
        let pitch = v.pitch + bend + m[PITCH] * 12.0;
        let base1 = note_hz(pitch + 12.0 * p[param::OSC1_OCTAVE as usize] as f64) / self.rate;
        let detune2 = p[param::OSC2_DETUNE as usize] as f64 + m[OSC2_PITCH] * 1200.0;
        let base2 = note_hz(pitch + 12.0 * p[param::OSC2_OCTAVE as usize] as f64) * cents(detune2) / self.rate;
        let sub_inc = base1 * 0.5;

        let unison = p[param::UNISON as usize] as usize;
        let spread = p[param::UNISON_DETUNE as usize] as f64;
        let mut inc1 = [0.0f64; U];
        let mut inc2 = [0.0f64; U];
        let mut pan = [0.0f64; U];
        for u in 0..unison {
            let at = if unison > 1 { (u as f64 - (unison - 1) as f64 / 2.0) / ((unison - 1) as f64 / 2.0) } else { 0.0 };
            inc1[u] = base1 * cents(at * spread);
            inc2[u] = base2 * cents(at * spread);
            pan[u] = (at * 0.8 + m[PAN]).clamp(-1.0, 1.0);
        }
        // Equal power, and the unison copies add as uncorrelated sources.
        let mut left = [0.0f64; U];
        let mut right = [0.0f64; U];
        let norm = 1.0 / libm::sqrt(unison as f64);
        for u in 0..unison {
            let angle = (pan[u] + 1.0) * core::f64::consts::FRAC_PI_4;
            left[u] = libm::cos(angle) * core::f64::consts::SQRT_2 * norm;
            right[u] = libm::sin(angle) * core::f64::consts::SQRT_2 * norm;
        }

        let width1 = (p[param::OSC1_PW as usize] as f64 / 100.0 + m[PULSE] * 0.45).clamp(0.05, 0.95);
        let wave1 = p[param::OSC1_WAVE as usize] as usize;
        let wave2 = p[param::OSC2_WAVE as usize] as usize;
        let level2 = p[param::OSC2_LEVEL as usize] as f64 / 100.0;
        let sub = p[param::SUB_LEVEL as usize] as f64 / 100.0;
        let noise = p[param::NOISE_LEVEL as usize] as f64 / 100.0;
        let sync = p[param::OSC2_SYNC as usize] >= 0.5;

        // The filter.
        let model = p[param::FILTER_MODEL as usize] as usize;
        let key = p[param::KEY_TRACK as usize] as f64 / 100.0 * (pitch - 60.0) / 12.0;
        let reach = (p[param::FILTER_ENV as usize] as f64 * flt_env + m[CUTOFF] * 4.0 + key).clamp(-12.0, 12.0);
        let cutoff = (p[param::CUTOFF as usize] as f64 * octaves(reach)).clamp(20.0, (self.rate * 0.45).min(20000.0));
        let g = libm::tan(core::f64::consts::PI * cutoff / self.rate);
        let resonance = (p[param::RESONANCE as usize] as f64 / 100.0 + m[RESONANCE] * 0.5).clamp(0.0, 1.0);
        let drive_db = p[param::DRIVE as usize] as f64;
        let drive = if drive_db < 0.1 { 0.0 } else { libm::pow(10.0, drive_db / 20.0) };
        let (k, damping) = (resonance * 4.2, 0.5 / (0.7 * libm::exp(resonance * libm::log(28.0))));
        for c in 0..2 {
            v.ladder[c].set(g, k);
            v.svf[c].set(g, damping);
        }

        let level = (v.velocity * (1.0 + m[LEVEL]).max(0.0)) * channel_gain(&channel, &master) * VOICE_GAIN;
        for t in 0..len {
            let (mut sl, mut sr) = (0.0f64, 0.0f64);
            for u in 0..unison {
                let before = v.osc1[u].phase();
                let a = v.osc1[u].next(wave1, inc1[u], width1);
                if sync && v.osc1[u].phase() < before {
                    v.osc2[u].set_phase(0.0);
                }
                let b = v.osc2[u].next(wave2, inc2[u], 0.5) * level2;
                sl += (a + b) * left[u];
                sr += (a + b) * right[u];
            }
            let extra = if sub > 0.0 { v.sub.next(osc::SQUARE, sub_inc, 0.5) * sub } else { 0.0 } + if noise > 0.0 { v.noise.next() * noise } else { 0.0 };
            sl += extra;
            sr += extra;
            let gain = v.amp.next() * level;
            v.flt_level = v.flt.next();
            let filtered = [sl, sr].map(|x| x);
            let mut out = [0.0; 2];
            for c in 0..2 {
                out[c] = match model {
                    0 => v.ladder[c].process(filtered[c], drive),
                    1 => v.svf[c].process(if drive > 0.0 { libm::tanh(drive * filtered[c]) / drive } else { filtered[c] }).low,
                    2 => v.svf[c].process(if drive > 0.0 { libm::tanh(drive * filtered[c]) / drive } else { filtered[c] }).band * damping * 2.0,
                    _ => v.svf[c].process(if drive > 0.0 { libm::tanh(drive * filtered[c]) / drive } else { filtered[c] }).high,
                };
                mix[c][t] += out[c] * gain;
            }
        }
    }
}

/// CC 7 and CC 11 of the voice's channel.
fn channel_gain(c: &jig_dsp::voice::Channel, _master: &jig_dsp::voice::Channel) -> f64 {
    c.volume as f64 * c.expression as f64
}

jig_dsp::export_plugin!(JigSynth);
