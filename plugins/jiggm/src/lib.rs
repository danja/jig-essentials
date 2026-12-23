// plugins/jiggm/src/lib.rs
//
// JigGM: sixteen channels of General MIDI. A note-on looks up the channel's program in the loaded
// SoundFont (sf2.rs) and starts a sample voice for each zone that sounds; with no bank, or a bank
// without that program, it starts a simple synthesised voice instead (fallback.rs). Every voice has
// the SF2 volume envelope and a low-pass filter, and is panned and sent to the room and the chorus
// (effects.rs). design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod effects;
mod fallback;
mod programs;
mod params;
mod sf2;
#[cfg(test)]
mod tests;

use effects::{Chorus, Reverb};
use fallback::Tone;
use jig_dsp::filter::Svf;
use jig_dsp::osc::{Noise, Osc};
use jig_dsp::voice::{note_hz, Event, Midi};
use jig_dsp::{Io, Output, Plugin};
use params::{param, reading};
use sf2::{Layout, Zone};

/// Slots for voices: the largest polyphony, and some that are fading out after being stolen.
const NV: usize = 160;
const POLYPHONY: [usize; 4] = [16, 32, 64, 128];
/// The most zones one note starts.
const ZONES: usize = 8;
/// The largest bank, in bytes.
const ASSET_BYTES: usize = 24_000_000;
/// Gains and cutoffs are updated this often, in frames.
const CHUNK: usize = 32;
const DRUMS: usize = 9;
/// 100 dB as a natural log, for the envelope's falls.
const HUNDRED_DB: f64 = 11.512925;
const DEAD: f64 = 1.0e-5;

#[derive(Clone, Copy)]
struct Voice {
    live: bool,
    /// Let go fast because another note wanted its place; not counted in the polyphony.
    dying: bool,
    sampled: bool,
    channel: u8,
    note: u8,
    key_down: bool,
    sustained: bool,
    age: u32,
    zone: Zone,
    tone: Tone,
    pos: f64,
    /// The playback ratio before bend and vibrato.
    base: f64,
    freq: f64,
    seconds: f64,
    osc: [Osc; 2],
    noise: Noise,
    stage: u8,
    left: f64,
    hold_frames: f64,
    env: f64,
    attack_step: f64,
    decay_mul: f64,
    release_mul: f64,
    gain: f64,
    inc: f64,
    gl: f64,
    gr: f64,
    tl: f64,
    tr: f64,
    reverb: f64,
    chorus: f64,
    filter: Svf,
    filtered: bool,
    high: bool,
}

const DELAY: u8 = 0;
const ATTACK: u8 = 1;
const HOLD: u8 = 2;
const DECAY: u8 = 3;
const SUSTAIN: u8 = 4;
const RELEASE: u8 = 5;

struct JigGM {
    rate: f64,
    p: [f32; param::COUNT],
    asset: [u8; ASSET_BYTES],
    layout: Option<Layout>,
    asset_len: usize,
    voice: [Voice; NV],
    counter: u32,
    midi: Midi,
    program: [u8; 16],
    bank: [u8; 16],
    pan: [f64; 16],
    reverb_cc: [u8; 16],
    chorus_cc: [u8; 16],
    sustain: [bool; 16],
    vibrato: f64,
    vib_phase: f64,
    reverb: Reverb,
    chorus: Chorus,
    output: Output,
}

fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 { x } else { libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x) }
}

/// The zone a fallback voice has: its envelope and level, with no sample.
fn synth_zone(tone: &Tone, exclusive: u16) -> Zone {
    Zone {
        start: 0, end: 0, loop_start: 0, loop_end: 0, rate: 1.0, root: 60.0, tune: 0.0, scale: 100.0, loops: 0,
        pan: tone.pan, gain: 1.0, fc: 20000.0, q_db: 0.0, delay: 0.0, attack: tone.attack, hold: 0.0,
        decay: tone.decay, sustain: tone.sustain.clamp(0.0, 1.0), release: tone.release, exclusive, key: -1,
    }
}

impl Voice {
    fn begin(&mut self, rate: f64) {
        self.stage = DELAY;
        self.left = self.zone.delay * rate;
        self.hold_frames = self.zone.hold * rate;
        self.env = 0.0;
        self.attack_step = 1.0 / (self.zone.attack * rate).max(1.0);
        self.decay_mul = libm::exp(-HUNDRED_DB / (self.zone.decay * rate).max(1.0));
        self.release_mul = libm::exp(-HUNDRED_DB / (self.zone.release * rate).max(1.0));
        if self.left < 1.0 {
            self.stage = ATTACK;
        }
    }

    fn release(&mut self) {
        if self.stage != RELEASE {
            self.stage = RELEASE;
        }
    }

    /// Let go in 5 ms, whatever the zone's own release is.
    fn fade(&mut self, rate: f64) {
        self.dying = true;
        self.release_mul = libm::exp(-HUNDRED_DB / (0.005 * rate));
        self.stage = RELEASE;
    }

    /// One step of the volume envelope. False when it has ended.
    #[inline]
    fn step(&mut self) -> bool {
        match self.stage {
            DELAY => {
                self.left -= 1.0;
                if self.left <= 0.0 {
                    self.stage = ATTACK;
                }
            }
            ATTACK => {
                self.env += self.attack_step;
                if self.env >= 1.0 {
                    self.env = 1.0;
                    self.stage = HOLD;
                    self.left = self.hold_frames;
                }
            }
            HOLD => {
                self.left -= 1.0;
                if self.left <= 0.0 {
                    self.stage = DECAY;
                }
            }
            DECAY => {
                self.env *= self.decay_mul;
                if self.env <= self.zone.sustain {
                    self.env = self.zone.sustain;
                    self.stage = SUSTAIN;
                }
            }
            RELEASE => self.env *= self.release_mul,
            _ => {}
        }
        // A voice whose sound is all gone is over; one waiting out its delay is not.
        !(self.env < DEAD && (self.stage == RELEASE || self.stage == DECAY || self.stage == SUSTAIN))
    }
}

impl JigGM {
    fn voices_playing(&self) -> usize {
        self.voice.iter().filter(|v| v.live && !v.dying).count()
    }

    /// A slot for a new voice, letting the oldest go if the polyphony is used up.
    fn take(&mut self) -> usize {
        let limit = POLYPHONY[(self.p[param::POLYPHONY as usize] as usize).min(3)];
        let rate = self.rate;
        while self.voices_playing() >= limit {
            // A voice already releasing goes first; then the oldest.
            let pick = (0..NV).filter(|&i| self.voice[i].live && !self.voice[i].dying).min_by_key(|&i| {
                let v = &self.voice[i];
                (!(v.stage == RELEASE) as u32, v.age)
            });
            match pick {
                Some(i) => self.voice[i].fade(rate),
                None => break,
            }
        }
        if let Some(i) = (0..NV).find(|&i| !self.voice[i].live) {
            return i;
        }
        // Every slot is busy, including the fading ones: the oldest of them is cut.
        let i = (0..NV).min_by_key(|&i| self.voice[i].age).unwrap_or(0);
        self.voice[i].live = false;
        i
    }

    fn preset_for(&self, channel: usize) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        let bytes = &self.asset[..self.asset_len];
        let program = self.program[channel] as u16;
        if channel == DRUMS {
            return layout.find(bytes, 128, program).or_else(|| layout.find(bytes, 128, 0));
        }
        layout.find(bytes, self.bank[channel] as u16, program).or_else(|| layout.find(bytes, 0, program))
    }

    fn note_on(&mut self, channel: u8, note: u8, velocity: u8) {
        let ch = (channel & 15) as usize;
        let tuning = self.p[param::TUNING as usize] as f64 / 440.0;
        let mut zones = [self.zero_zone(); ZONES];
        let mut count = 0;
        if let (Some(layout), Some(preset)) = (self.layout.as_ref(), self.preset_for(ch)) {
            count = layout.zones(&self.asset[..self.asset_len], preset, note, velocity, &mut zones);
        }
        let vel_gain = (velocity as f64 / 127.0) * (velocity as f64 / 127.0);
        self.counter = self.counter.wrapping_add(1);
        let rate = self.rate;
        let drum = ch == DRUMS;
        if count == 0 {
            let tone = if drum { fallback::drum(note) } else { fallback::melodic(self.program[ch]) };
            // The hats cut each other off, as they do on a kit.
            let exclusive = if drum && matches!(note, 42 | 44 | 46) { 1 } else { 0 };
            let zone = synth_zone(&tone, exclusive);
            self.start_voice(ch, note, vel_gain, zone, Some(tone), tuning, rate);
            return;
        }
        for z in zones.iter().take(count) {
            self.start_voice(ch, note, vel_gain, *z, None, tuning, rate);
        }
    }

    fn zero_zone(&self) -> Zone {
        synth_zone(&fallback::melodic(0), 0)
    }

    #[allow(clippy::too_many_arguments)]
    fn start_voice(&mut self, ch: usize, note: u8, vel_gain: f64, zone: Zone, tone: Option<Tone>, tuning: f64, rate: f64) {
        if zone.exclusive != 0 {
            for v in self.voice.iter_mut() {
                if v.live && !v.dying && v.channel as usize == ch && v.zone.exclusive == zone.exclusive {
                    v.fade(rate);
                }
            }
        }
        let i = self.take();
        let counter = self.counter;
        let v = &mut self.voice[i];
        *v = Voice { live: true, dying: false, sampled: tone.is_none(), channel: ch as u8, note, key_down: true, sustained: false, age: counter, zone,
            tone: tone.unwrap_or_else(|| fallback::melodic(0)), ..*v };
        v.pos = zone.start as f64;
        let key = if zone.key >= 0 { zone.key as f64 } else { note as f64 };
        let cents = (key - zone.root) * zone.scale + zone.tune;
        v.base = libm::exp(cents * (core::f64::consts::LN_2 / 1200.0)) * zone.rate / rate * tuning;
        v.freq = note_hz(note as f64) * tuning;
        v.seconds = 0.0;
        v.gain = vel_gain * zone.gain * if tone.is_some() { v.tone.level } else { 0.55 };
        v.osc[0].set_phase(0.0);
        v.osc[1].set_phase(0.0);
        v.noise.seed(0x2545_f491u32.wrapping_mul(counter | 1).wrapping_add(note as u32));
        v.filter.reset();
        v.high = tone.map(|t| t.high).unwrap_or(false);
        v.filtered = match tone {
            Some(t) => t.fc > 0.0 || t.fc_ratio > 0.0,
            None => zone.fc < 19000.0,
        };
        v.begin(rate);
        self.set_filter(i);
        self.refresh(i, true);
    }

    fn set_filter(&mut self, i: usize) {
        let rate = self.rate;
        let v = &mut self.voice[i];
        if !v.filtered {
            return;
        }
        let fc = if v.sampled { v.zone.fc } else if v.tone.fc > 0.0 { v.tone.fc } else { v.freq * v.tone.octave * v.tone.fc_ratio };
        let fc = fc.clamp(20.0, 0.45 * rate);
        let q = if v.sampled { libm::pow(10.0, v.zone.q_db / 20.0) * 0.7071 } else { v.tone.q };
        v.filter.set(libm::tan(core::f64::consts::PI * fc / rate), 1.0 / (2.0 * q));
    }

    /// Bring a voice's pitch, gains and sends up to date with its channel. `jump` skips the glide.
    fn refresh(&mut self, i: usize, jump: bool) {
        let rate = self.rate;
        let tuning = self.p[param::TUNING as usize] as f64 / 440.0;
        let reverb_port = self.p[param::REVERB as usize] as f64 / 30.0;
        let chorus_port = self.p[param::CHORUS as usize] as f64 / 30.0;
        let vibrato = self.vibrato;
        let v = &mut self.voice[i];
        let ch = (v.channel & 15) as usize;
        let c = self.midi.channel[ch];
        let range = if c.bend_range > 0.0 { c.bend_range as f64 } else { 2.0 };
        let bend = c.bend as f64 * range + c.modwheel as f64 * 0.5 * vibrato;
        let factor = libm::exp(bend * (core::f64::consts::LN_2 / 12.0));
        v.inc = v.base * factor;
        v.freq = note_hz(v.note as f64) * tuning * factor;
        let volume = c.volume as f64 * c.expression as f64;
        let level = v.gain * volume * volume;
        let pan = (v.zone.pan + self.pan[ch]).clamp(-1.0, 1.0);
        let angle = (pan + 1.0) * core::f64::consts::FRAC_PI_4;
        v.tl = level * libm::cos(angle) * core::f64::consts::SQRT_2;
        v.tr = level * libm::sin(angle) * core::f64::consts::SQRT_2;
        v.reverb = self.reverb_cc[ch] as f64 / 127.0 * reverb_port * 0.25;
        v.chorus = self.chorus_cc[ch] as f64 / 127.0 * chorus_port * 0.25;
        if jump {
            v.gl = v.tl;
            v.gr = v.tr;
        }
        let _ = rate;
    }

    fn release_note(&mut self, channel: u8, note: u8) {
        let ch = (channel & 15) as usize;
        let sustain = self.sustain[ch];
        for v in self.voice.iter_mut() {
            if v.live && !v.dying && v.channel as usize == ch && v.note == note && v.key_down {
                v.key_down = false;
                // A drum plays out whatever the key does, unless the bank loops it.
                if ch == DRUMS && v.zone.loops == 0 {
                    continue;
                }
                if sustain {
                    v.sustained = true;
                } else {
                    v.release();
                }
            }
        }
    }

    fn pedal(&mut self, channel: usize, down: bool) {
        self.sustain[channel] = down;
        if !down {
            for v in self.voice.iter_mut() {
                if v.live && v.channel as usize == channel && v.sustained {
                    v.sustained = false;
                    v.release();
                }
            }
        }
    }

    fn reset_channel(&mut self, ch: usize) {
        self.pan[ch] = 0.0;
        self.sustain[ch] = false;
        self.reverb_cc[ch] = 40;
        self.chorus_cc[ch] = 0;
    }

    fn kill_all(&mut self) {
        for v in self.voice.iter_mut() {
            v.live = false;
        }
    }
}

// Safety: numbers, arrays and the DSP types, all valid as zeros once init has run.
unsafe impl Plugin for JigGM {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.midi.init();
        self.layout = None;
        self.asset_len = 0;
        self.kill_all();
        for ch in 0..16 {
            self.program[ch] = 0;
            self.bank[ch] = 0;
            self.reset_channel(ch);
        }
        self.reverb.init(self.rate);
        self.chorus.init(self.rate);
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
        let ch = (status & 15) as usize;
        let event = self.midi.handle(status, d1, d2);
        match (status & 0xf0, event) {
            (_, Event::NoteOn { channel, note, velocity }) => self.note_on(channel, note, velocity),
            (_, Event::NoteOff { channel, note }) => self.release_note(channel, note),
            (0xc0, _) => self.program[ch] = d1 & 127,
            (0xb0, _) => match d1 {
                0 => self.bank[ch] = d2,
                10 => self.pan[ch] = ((d2 as f64 - 64.0) / 63.0).clamp(-1.0, 1.0),
                64 => self.pedal(ch, d2 >= 64),
                91 => self.reverb_cc[ch] = d2,
                93 => self.chorus_cc[ch] = d2,
                // All sound off: gone at once, in the shortest fade.
                120 => {
                    let rate = self.rate;
                    for v in self.voice.iter_mut() {
                        if v.live && v.channel as usize == ch {
                            v.fade(rate);
                        }
                    }
                }
                123 => {
                    for v in self.voice.iter_mut() {
                        if v.live && !v.dying && v.channel as usize == ch {
                            v.key_down = false;
                            if v.zone.loops != 0 || ch != DRUMS {
                                v.release();
                            }
                        }
                    }
                }
                121 => self.reset_channel(ch),
                _ => {}
            },
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let rate = self.rate;
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(CHUNK);
            // The mod wheel's vibrato: 5 Hz, up to half a semitone each way.
            self.vib_phase = (self.vib_phase + 5.0 * CHUNK as f64 / rate) % 1.0;
            self.vibrato = libm::sin(core::f64::consts::TAU * self.vib_phase);
            for i in 0..NV {
                if self.voice[i].live {
                    self.refresh(i, false);
                }
            }
            for k in 0..n {
                let (mut l, mut r, mut send_r, mut send_c) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
                let bytes = &self.asset[..self.asset_len];
                for v in self.voice.iter_mut() {
                    if !v.live {
                        continue;
                    }
                    if !v.step() {
                        v.live = false;
                        continue;
                    }
                    let mut x = if v.sampled {
                        match self.layout.as_ref() {
                            Some(layout) => sample_voice(layout, bytes, v),
                            None => {
                                v.live = false;
                                continue;
                            }
                        }
                    } else {
                        synth_voice(v, rate)
                    };
                                    if v.filtered {
                        let f = v.filter.process(x);
                        x = if v.high { f.high } else { f.low };
                    }
                    if !v.live {
                        continue;
                    }
                    v.gl += (v.tl - v.gl) * 0.01;
                    v.gr += (v.tr - v.gr) * 0.01;
                    let y = x * v.env;
                    l += y * v.gl;
                    r += y * v.gr;
                    let mono = y * 0.5 * (v.gl + v.gr);
                    send_r += mono * v.reverb;
                    send_c += mono * v.chorus;
                }
                let room = self.reverb.process(send_r as f32);
                let wide = self.chorus.process(send_c as f32);
                let level = self.output.next() as f64;
                let at = done + k;
                io.output[0][at] = soft_limit((l + 3.0 * room[0] as f64 + wide[0] as f64) * level) as f32;
                io.output[1][at] = soft_limit((r + 3.0 * room[1] as f64 + wide[1] as f64) * level) as f32;
            }
            done += n;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::VOICES] = self.voices_playing() as f32;
        r[reading::PRESETS] = self.layout.as_ref().map(|l| l.presets()).unwrap_or(0) as f32;
        r[reading::BANK] = (self.layout.as_ref().map(|l| l.presets()).unwrap_or(0) > 0) as u8 as f32;
        for ch in 0..16 {
            r[reading::PROGRAM0 + ch] = if ch == DRUMS { 128.0 } else { self.program[ch] as f32 };
        }
    }

    fn asset_buffer(&mut self, bytes: usize) -> Option<*mut u8> {
        if bytes == 0 || bytes > ASSET_BYTES {
            return None;
        }
        // The bank is read in place, so the bytes are about to change under any voice using it.
        self.kill_all();
        self.layout = None;
        self.asset_len = 0;
        Some(self.asset.as_mut_ptr())
    }

    fn asset_loaded(&mut self, bytes: usize) -> bool {
        match Layout::parse(&self.asset[..bytes.min(ASSET_BYTES)]) {
            Some(layout) => {
                self.layout = Some(layout);
                self.asset_len = bytes;
                true
            }
            None => false,
        }
    }
}

/// The next sample of a bank voice, read at its own rate with 4-point Hermite interpolation.
#[inline]
fn sample_voice(layout: &Layout, bytes: &[u8], v: &mut Voice) -> f64 {
    let z = &v.zone;
    let looping = z.loops == 1 || (z.loops == 3 && v.key_down && v.stage != RELEASE);
    if looping && v.pos >= z.loop_end as f64 {
        v.pos -= (z.loop_end - z.loop_start) as f64;
    }
    if v.pos >= (z.end - 1) as f64 {
        v.live = false;
        return 0.0;
    }
    let i = v.pos as usize;
    let f = v.pos - i as f64;
    let at = |k: isize| layout.sample(bytes, (i as isize + k).max(0) as usize) as f64;
    let (y0, y1, y2, y3) = (at(-1), at(0), at(1), at(2));
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    v.pos += v.inc;
    ((c3 * f + c2) * f + c1) * f + y1
}

/// The next sample of a fallback voice.
#[inline]
fn synth_voice(v: &mut Voice, rate: f64) -> f64 {
    let t = &v.tone;
    v.seconds += 1.0 / rate;
    let mut freq = if t.fixed > 0.0 { t.fixed } else { v.freq * t.octave };
    if t.drop != 1.0 {
        freq *= 1.0 + (t.drop - 1.0) * libm::exp(-v.seconds * 25.0);
    }
    let inc = (freq / rate).min(0.45);
    let width = if t.wave == jig_dsp::osc::PULSE { t.width } else { 0.5 };
    let mut x = if t.noise < 1.0 { v.osc[0].next(t.wave, inc, width) } else { 0.0 };
    if t.ratio > 0.0 {
        x += t.mix * v.osc[1].next(t.wave, (inc * t.ratio).min(0.45), width);
    }
    x += t.noise * v.noise.next();
    if t.trem > 0.0 {
        // From full level, so the start of a note is not lost.
        x *= 1.0 - t.trem * 0.5 * (1.0 - libm::cos(2.0 * core::f64::consts::PI * t.trem_hz * v.seconds));
    }
    x
}

jig_dsp::export_plugin!(JigGM);
