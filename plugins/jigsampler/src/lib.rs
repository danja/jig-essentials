// plugins/jigsampler/src/lib.rs
//
// JigSampler: one sample, decoded and resampled to the host's rate when it is loaded. In Keys mode
// each note reads it at a speed that moves it to the note, with an optional loop (snapped to zero
// crossings, cross-faded); in Chop mode each key from C3 plays one slice of it. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
mod slices;
#[cfg(test)]
mod tests;

use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::{Adsr, Io, Output, Plugin, Wav};
use params::{param, reading};
use slices::Cut;

/// The longest sample, in frames: 30 s at 48 kHz.
const MAX: usize = 1_440_000;
/// The file's own bytes, at most.
const ASSET_BYTES: usize = 12_000_000;
const V: usize = 32;
const BANDS: usize = 128;
/// The note of the first slice.
const FIRST_SLICE: u8 = 48;
const LOOP_OFF: usize = 0;
const LOOP_PING_PONG: usize = 2;
/// How far from a loop point to look for a zero crossing, in frames.
const SNAP: usize = 2400;

#[derive(Clone, Copy)]
struct Voice {
    pos: f64,
    inc: f64,
    dir: f64,
    env: Adsr,
    gain: f64,
    /// Where a slice ends, or the sample's end.
    end: f64,
    chop: bool,
    channel: u8,
    note: u8,
}

/// Transparent below 0.8, a bend towards 1 above: a chord of loud samples does not clip.
fn soft_limit(x: f64) -> f64 {
    let a = libm::fabs(x);
    if a < 0.8 { x } else { libm::copysign(0.8 + 0.2 * libm::tanh((a - 0.8) / 0.2), x) }
}

struct JigSampler {
    rate: f64,
    p: [f32; param::COUNT],
    data: [[f32; MAX]; 2],
    frames: usize,
    asset: [u8; ASSET_BYTES],
    cut: Cut,
    loop_a: usize,
    loop_b: usize,
    xfade: usize,
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    wave: [f32; BANDS],
    output: Output,
}

impl JigSampler {
    fn mono(&self, i: usize) -> f32 {
        0.5 * (self.data[0][i] + self.data[1][i])
    }

    /// The nearest rising zero crossing to `target`, or `target` where there is none near.
    fn snap(&self, target: usize) -> usize {
        if self.frames < 2 {
            return target;
        }
        let target = target.min(self.frames - 1);
        let crossing = |i: usize| i > 0 && i < self.frames && self.mono(i - 1) < 0.0 && self.mono(i) >= 0.0;
        for d in 0..SNAP {
            if crossing(target + d) {
                return target + d;
            }
            if target >= d && crossing(target - d) {
                return target - d;
            }
        }
        target
    }

    fn play_range(&self) -> (usize, usize) {
        let f = self.frames as f64;
        let a = (self.p[param::START as usize] as f64 / 100.0 * f) as usize;
        let b = (self.p[param::END as usize] as f64 / 100.0 * f) as usize;
        (a.min(self.frames), b.max(a + 1).min(self.frames))
    }

    fn make_loop(&mut self) {
        if self.frames < 4 {
            self.loop_a = 0;
            self.loop_b = 0;
            self.xfade = 0;
            return;
        }
        let f = self.frames as f64;
        let a = self.snap((self.p[param::LOOP_START as usize] as f64 / 100.0 * f) as usize);
        let b = self.snap((self.p[param::LOOP_END as usize] as f64 / 100.0 * f) as usize);
        let (a, b) = if b > a + 8 { (a, b) } else { (a.min(self.frames - 9), (a + 8).min(self.frames - 1)) };
        self.loop_a = a;
        self.loop_b = b;
        let want = (self.p[param::LOOP_XFADE as usize] as f64 * 0.001 * self.rate) as usize;
        // The cross-fade reads before the loop start, and not more than half the loop.
        self.xfade = want.min(a).min((b - a) / 2);
    }

    fn make_slices(&mut self) {
        let (start, end) = self.play_range();
        if self.p[param::SLICE_MODE as usize] >= 0.5 {
            let n = 4usize << (self.p[param::SLICE_GRID as usize] as usize).min(3);
            self.cut.grid(start, end, n);
        } else {
            let sensitivity = self.p[param::SLICE_SENSITIVITY as usize] as f64 / 100.0;
            let (data, frames) = (&self.data, self.frames);
            self.cut.transients(start, end, sensitivity, |i| 0.5 * (data[0][i.min(frames - 1)] + data[1][i.min(frames - 1)]));
        }
    }

    /// Read the sample at a fractional frame by cubic Hermite interpolation. Exact at whole frames.
    #[inline]
    fn interp(&self, pos: f64) -> [f64; 2] {
        let i = pos as usize;
        let f = pos - i as f64;
        let last = self.frames.saturating_sub(1);
        let at = |c: usize, k: isize| self.data[c][((i as isize + k).clamp(0, last as isize)) as usize] as f64;
        let mut out = [0.0; 2];
        for c in 0..2 {
            let (y0, y1, y2, y3) = (at(c, -1), at(c, 0), at(c, 1), at(c, 2));
            let c1 = 0.5 * (y2 - y0);
            let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
            let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
            out[c] = ((c3 * f + c2) * f + c1) * f + y1;
        }
        out
    }

    fn summarise(&mut self) {
        for b in 0..BANDS {
            let (lo, hi) = (b * self.frames / BANDS, (b + 1) * self.frames / BANDS);
            let mut peak = 0.0f32;
            // At most 256 samples of each band are looked at: enough for a picture.
            let step = ((hi - lo) / 256).max(1);
            let mut i = lo;
            while i < hi {
                peak = peak.max(self.mono(i).abs());
                i += step;
            }
            self.wave[b] = peak;
        }
    }

    fn start(&mut self, channel: u8, note: u8, velocity: u8) {
        if self.frames == 0 {
            return;
        }
        let chop = self.p[param::MODE as usize] >= 0.5;
        let limit = self.p[param::VOICES as usize] as usize;
        let (start, end) = self.play_range();
        let (from, to, inc);
        if chop {
            let k = (note as usize).wrapping_sub(FIRST_SLICE as usize);
            if note < FIRST_SLICE || k >= self.cut.count() {
                return;
            }
            from = self.cut.start(k) as f64;
            to = self.cut.end(k, end) as f64;
            inc = 1.0;
        } else {
            from = start as f64;
            to = end as f64;
            inc = libm::exp((note as f64 - self.p[param::ROOT as usize] as f64) * (core::f64::consts::LN_2 / 12.0));
        }
        let (i, _) = self.voices.note_on(channel, note, velocity, limit);
        let amount = self.p[param::VELOCITY as usize] as f64 / 100.0;
        let rate = self.rate;
        let attack = (self.p[param::ATTACK as usize] as f64 * 0.001).max(0.0001);
        let release = self.p[param::RELEASE as usize] as f64 * 0.001;
        let v = &mut self.voice[i];
        v.pos = from;
        v.inc = inc;
        v.dir = 1.0;
        v.end = to;
        v.chop = chop;
        v.channel = channel;
        v.note = note;
        v.gain = 1.0 - amount + amount * velocity as f64 / 127.0;
        v.env.set(rate, attack, 0.1, 1.0, release);
        v.env.kill();
        v.env.gate_on();
    }
}

// Safety: numbers, arrays and the DSP types, all valid as zeros once init has run.
unsafe impl Plugin for JigSampler {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.midi.init();
        self.cut.clear();
        self.frames = 0;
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
            param::LOOP_START | param::LOOP_END | param::LOOP_XFADE => self.make_loop(),
            param::START | param::END | param::SLICE_MODE | param::SLICE_SENSITIVITY | param::SLICE_GRID => {
                if index == param::START || index == param::END {
                    self.make_loop();
                }
                self.make_slices();
            }
            _ => {}
        }
    }

    fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        match self.midi.handle(status, d1, d2) {
            Event::NoteOn { channel, note, velocity } => self.start(channel, note, velocity),
            Event::NoteOff { channel, note } => {
                let chop = self.p[param::MODE as usize] >= 0.5;
                let mut released = [false; V];
                self.voices.note_off(channel, note, |i| released[i] = true);
                // A slice plays to its end; a held key's sample is let go.
                for i in 0..V {
                    if released[i] && !chop {
                        self.voice[i].env.gate_off();
                    }
                }
            }
            Event::Pedal(down) => {
                let mut released = [false; V];
                self.voices.pedal(down, |i| released[i] = true);
                for i in 0..V {
                    if released[i] {
                        self.voice[i].env.gate_off();
                    }
                }
            }
            Event::AllNotesOff => {
                let mut released = [false; V];
                self.voices.all_off(|i| released[i] = true);
                for i in 0..V {
                    if released[i] {
                        self.voice[i].env.gate_off();
                    }
                }
            }
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let looping = self.p[param::LOOP as usize] as usize;
        let (la, lb, xf) = (self.loop_a as f64, self.loop_b as f64, self.xfade as f64);
        let span = lb - la;
        let fade_tail = 0.002 * self.rate;
        for n in 0..frames {
            let level = self.output.next() as f64;
            let mut sum = [0.0f64; 2];
            for i in 0..V {
                if self.voices.slot[i].state == jig_dsp::voice::FREE {
                    continue;
                }
                let channel = self.midi.channel[(self.voice[i].channel & 15) as usize];
                let range = if channel.bend_range > 0.0 { channel.bend_range as f64 } else { 2.0 };
                let env = self.voice[i].env.next();
                let v = self.voice[i];
                let loop_here = !v.chop && looping != LOOP_OFF && self.loop_b > self.loop_a;
                let mut sample = self.interp(v.pos);
                if loop_here && looping != LOOP_PING_PONG && xf > 0.0 && v.pos >= lb - xf {
                    // Blend into what lies before the loop's start, which is where the loop comes round to.
                    let t = (v.pos - (lb - xf)) / xf;
                    let other = self.interp(v.pos - span);
                    for c in 0..2 {
                        sample[c] = sample[c] * (1.0 - t) + other[c] * t;
                    }
                }
                // A slice, or a sample, ends in a short fade; a loop has no end.
                let tail = if loop_here { 1.0 } else { ((v.end - v.pos) / fade_tail).clamp(0.0, 1.0) };
                let g = env * v.gain * tail;
                sum[0] += sample[0] * g;
                sum[1] += sample[1] * g;

                let bend = if v.chop { 1.0 } else { libm::exp(channel.bend as f64 * range * (core::f64::consts::LN_2 / 12.0)) };
                let vm = &mut self.voice[i];
                vm.pos += v.inc * bend * v.dir;
                let mut finished = vm.env.is_idle();
                if loop_here {
                    if looping == LOOP_PING_PONG {
                        if vm.pos >= lb {
                            vm.pos = 2.0 * lb - vm.pos;
                            vm.dir = -1.0;
                        } else if vm.pos <= la && vm.dir < 0.0 {
                            vm.pos = 2.0 * la - vm.pos;
                            vm.dir = 1.0;
                        }
                    } else if vm.pos >= lb {
                        vm.pos -= span;
                    }
                } else if vm.pos >= v.end {
                    finished = true;
                }
                if finished {
                    self.voices.free(i);
                }
            }
            io.output[0][n] = soft_limit(sum[0] * level) as f32;
            io.output[1][n] = soft_limit(sum[1] * level) as f32;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        for b in 0..BANDS {
            r[reading::WAVE0 + b] = self.wave[b];
        }
        let f = self.frames.max(1) as f32;
        for k in 0..slices::MAX_SLICES {
            r[reading::SLICE0 + k] = if k < self.cut.count() { self.cut.start(k) as f32 / f } else { -1.0 };
        }
        r[reading::LENGTH] = self.frames as f32 / self.rate as f32;
        r[reading::SLICES] = self.cut.count() as f32;
        r[reading::VOICES] = self.voices.active() as f32;
        r[reading::LOOP_A] = self.loop_a as f32 / f;
        r[reading::LOOP_B] = self.loop_b as f32 / f;
    }

    fn asset_buffer(&mut self, bytes: usize) -> Option<*mut u8> {
        if bytes == 0 || bytes > ASSET_BYTES { None } else { Some(self.asset.as_mut_ptr()) }
    }

    fn asset_loaded(&mut self, bytes: usize) -> bool {
        let Some(wav) = Wav::parse(&self.asset[..bytes.min(ASSET_BYTES)]) else { return false };
        if wav.channels > 2 || wav.frames == 0 {
            return false;
        }
        let frames = libm::ceil(wav.frames as f64 * self.rate / wav.rate as f64) as usize + 1;
        if frames > MAX {
            return false;
        }
        // Nothing is refused from here, so the old sample is not touched until it is replaced whole.
        let mut released = [false; V];
        self.voices.all_off(|i| released[i] = true);
        for i in 0..V {
            self.voices.free(i);
            self.voice[i].env.kill();
        }
        let n = wav.resample_into(0, self.rate as f32, &mut self.data[0][..frames]);
        if wav.channels == 2 {
            wav.resample_into(1, self.rate as f32, &mut self.data[1][..frames]);
        } else {
            let (a, b) = self.data.split_at_mut(1);
            b[0][..n].copy_from_slice(&a[0][..n]);
        }
        self.frames = n;
        self.summarise();
        self.make_loop();
        self.make_slices();
        true
    }
}

jig_dsp::export_plugin!(JigSampler);
