// plugins/jigsampler/src/lib.rs
//
// JigSampler: up to eight samples, decoded and resampled to the host's rate when they are loaded, end
// to end in one store. In Keys mode each note reads the sample whose root is nearest at a speed that moves it to the note, with an optional loop (snapped to zero
// crossings, cross-faded); in Chop mode each key from C3 plays one slice of the first sample. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::slice::{hop, Cut};
use jig_dsp::voice::{Event, Midi, Voices};
use jig_dsp::{Adsr, Io, Output, Plugin, Wav};
use params::{param, reading};

/// All the samples together, in frames: 60 s at 48 kHz.
const MAX: usize = 2_880_000;
const ZONES: usize = 8;
/// The bytes of a WAV header with no samples after it, which empties a further sample's place.
const EMPTY: usize = 44;
/// The file's own bytes, at most.
const ASSET_BYTES: usize = 12_000_000;
const V: usize = 32;
const MAX_SLICES: usize = 64;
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
    zone: usize,
}

/// One sample: where it is in the store, and its loop, in frames from its own start.
#[derive(Clone, Copy)]
struct Zone {
    at: usize,
    frames: usize,
    loop_a: usize,
    loop_b: usize,
    xfade: usize,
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
    zone: [Zone; ZONES],
    /// Which sample the host is about to load.
    loading: usize,
    asset: [u8; ASSET_BYTES],
    cut: Cut<MAX_SLICES>,
    voice: [Voice; V],
    voices: Voices<V>,
    midi: Midi,
    wave: [f32; BANDS],
    output: Output,
}

impl JigSampler {
    fn mono(&self, z: usize, i: usize) -> f32 {
        let i = self.zone[z].at + i;
        0.5 * (self.data[0][i] + self.data[1][i])
    }

    /// The sample whose root is nearest `note`, if any is loaded. Of two as near, the higher:
    /// a sound moved down keeps its attack better than one moved up.
    fn nearest(&self, note: u8) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        for z in 0..ZONES {
            let root = if z == 0 { self.p[param::ROOT as usize] } else { self.p[param::ROOT2 as usize + z - 1] } as f64;
            if self.zone[z].frames == 0 || root < 0.0 {
                continue;
            }
            let far = |root: f64| libm::fabs(note as f64 - root);
            if best.map_or(true, |(_, b)| far(root) < far(b) || (far(root) == far(b) && root > b)) {
                best = Some((z, root));
            }
        }
        best
    }

    /// The nearest rising zero crossing to `target`, or `target` where there is none near.
    fn snap(&self, z: usize, target: usize) -> usize {
        let frames = self.zone[z].frames;
        if frames < 2 {
            return target;
        }
        let target = target.min(frames - 1);
        let crossing = |i: usize| i > 0 && i < frames && self.mono(z, i - 1) < 0.0 && self.mono(z, i) >= 0.0;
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

    fn play_range(&self, z: usize) -> (usize, usize) {
        let frames = self.zone[z].frames;
        let f = frames as f64;
        let a = (self.p[param::START as usize] as f64 / 100.0 * f) as usize;
        let b = (self.p[param::END as usize] as f64 / 100.0 * f) as usize;
        (a.min(frames), b.max(a + 1).min(frames))
    }

    /// The loop ports are fractions of a sample, so each sample has a loop of its own from them.
    fn make_loops(&mut self) {
        for z in 0..ZONES {
            let frames = self.zone[z].frames;
            let (mut a, mut b, mut xfade) = (0, 0, 0);
            if frames >= 4 {
                let f = frames as f64;
                a = self.snap(z, (self.p[param::LOOP_START as usize] as f64 / 100.0 * f) as usize);
                b = self.snap(z, (self.p[param::LOOP_END as usize] as f64 / 100.0 * f) as usize);
                if b <= a + 8 {
                    a = a.min(frames.saturating_sub(9));
                    b = (a + 8).min(frames - 1);
                }
                let want = (self.p[param::LOOP_XFADE as usize] as f64 * 0.001 * self.rate) as usize;
                // The cross-fade reads before the loop start, and not more than half the loop.
                xfade = want.min(a).min((b - a) / 2);
            }
            self.zone[z] = Zone { loop_a: a, loop_b: b, xfade, ..self.zone[z] };
        }
    }

    fn stop(&mut self) {
        self.voices.all_off(|_| {});
        for i in 0..V {
            self.voices.free(i);
            self.voice[i].env.kill();
        }
    }

    /// Take sample `z` out of the store and leave room for `frames` in its place. The samples stay in
    /// order and end to end, so the free space is always one piece at the end.
    fn make_room(&mut self, z: usize, frames: usize) -> usize {
        let Zone { at, frames: old, .. } = self.zone[z];
        let used: usize = self.zone.iter().map(|z| z.frames).sum();
        for side in &mut self.data {
            side.copy_within(at + old..used, at + frames);
        }
        self.zone[z].frames = frames;
        let mut at = 0;
        for zone in &mut self.zone {
            zone.at = at;
            at += zone.frames;
        }
        self.zone[z].at
    }

    fn make_slices(&mut self) {
        let (start, end) = self.play_range(0);
        if self.p[param::SLICE_MODE as usize] >= 0.5 {
            let n = 4usize << (self.p[param::SLICE_GRID as usize] as usize).min(3);
            self.cut.grid(start, end, n);
        } else {
            let sensitivity = self.p[param::SLICE_SENSITIVITY as usize] as f64 / 100.0;
            // The first sample is always first in the store.
            let (data, frames) = (&self.data, self.zone[0].frames);
            self.cut.transients(start, end, sensitivity, hop(self.rate), |i| 0.5 * (data[0][i.min(frames - 1)] + data[1][i.min(frames - 1)]));
        }
    }

    /// Read the sample at a fractional frame by cubic Hermite interpolation. Exact at whole frames.
    #[inline]
    fn interp(&self, z: usize, pos: f64) -> [f64; 2] {
        let Zone { at: base, frames, .. } = self.zone[z];
        let i = pos as usize;
        let f = pos - i as f64;
        let last = frames.saturating_sub(1);
        let at = |c: usize, k: isize| self.data[c][base + (i as isize + k).clamp(0, last as isize) as usize] as f64;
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
            let frames = self.zone[0].frames;
            let (lo, hi) = (b * frames / BANDS, (b + 1) * frames / BANDS);
            let mut peak = 0.0f32;
            // At most 256 samples of each band are looked at: enough for a picture.
            let step = ((hi - lo) / 256).max(1);
            let mut i = lo;
            while i < hi {
                peak = peak.max(self.mono(0, i).abs());
                i += step;
            }
            self.wave[b] = peak;
        }
    }

    fn start(&mut self, channel: u8, note: u8, velocity: u8) {
        let chop = self.p[param::MODE as usize] >= 0.5;
        let limit = self.p[param::VOICES as usize] as usize;
        let (from, to, inc);
        let mut zone = 0;
        if chop {
            let k = (note as usize).wrapping_sub(FIRST_SLICE as usize);
            if note < FIRST_SLICE || k >= self.cut.count() || self.zone[0].frames == 0 {
                return;
            }
            from = self.cut.start(k) as f64;
            to = self.cut.end(k, self.play_range(0).1) as f64;
            inc = 1.0;
        } else {
            let Some((z, root)) = self.nearest(note) else { return };
            zone = z;
            let (start, end) = self.play_range(z);
            from = start as f64;
            to = end as f64;
            inc = libm::exp((note as f64 - root) * (core::f64::consts::LN_2 / 12.0));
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
        v.zone = zone;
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
        self.zone = [Zone { at: 0, frames: 0, loop_a: 0, loop_b: 0, xfade: 0 }; ZONES];
        self.loading = 0;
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
            param::LOOP_START | param::LOOP_END | param::LOOP_XFADE => self.make_loops(),
            param::START | param::END | param::SLICE_MODE | param::SLICE_SENSITIVITY | param::SLICE_GRID => {
                if index == param::START || index == param::END {
                    self.make_loops();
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
                let zone = self.zone[v.zone];
                let (la, lb, xf) = (zone.loop_a as f64, zone.loop_b as f64, zone.xfade as f64);
                let span = lb - la;
                let loop_here = !v.chop && looping != LOOP_OFF && lb > la;
                let mut sample = self.interp(v.zone, v.pos);
                if loop_here && looping != LOOP_PING_PONG && xf > 0.0 && v.pos >= lb - xf {
                    // Blend into what lies before the loop's start, which is where the loop comes round to.
                    let t = (v.pos - (lb - xf)) / xf;
                    let other = self.interp(v.zone, v.pos - span);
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
        let first = self.zone[0];
        let f = first.frames.max(1) as f32;
        for k in 0..MAX_SLICES {
            r[reading::SLICE0 + k] = if k < self.cut.count() { self.cut.start(k) as f32 / f } else { -1.0 };
        }
        r[reading::LENGTH] = first.frames as f32 / self.rate as f32;
        for z in 1..ZONES {
            r[reading::LENGTH2 + z - 1] = self.zone[z].frames as f32 / self.rate as f32;
        }
        r[reading::SLICES] = self.cut.count() as f32;
        r[reading::VOICES] = self.voices.active() as f32;
        r[reading::LOOP_A] = first.loop_a as f32 / f;
        r[reading::LOOP_B] = first.loop_b as f32 / f;
    }

    fn asset_buffer(&mut self, bytes: usize) -> Option<*mut u8> {
        if bytes == 0 || bytes > ASSET_BYTES { None } else { Some(self.asset.as_mut_ptr()) }
    }

    fn asset_select(&mut self, index: usize) {
        self.loading = index.min(ZONES - 1);
    }

    fn asset_loaded(&mut self, bytes: usize) -> bool {
        let z = self.loading;
        let bytes = bytes.min(ASSET_BYTES);
        if z > 0 && bytes == EMPTY && self.asset[..4] == *b"RIFF" && self.asset[EMPTY - 4..EMPTY] == [0; 4] {
            self.stop();
            self.make_room(z, 0);
            return true;
        }
        let Some(wav) = Wav::parse(&self.asset[..bytes]) else { return false };
        if wav.channels > 2 || wav.frames == 0 {
            return false;
        }
        let (channels, rate) = (wav.channels, wav.rate as f64);
        // What resample_into will write.
        let frames = ((wav.frames as f64 / (rate / self.rate as f32 as f64)) as usize).max(1);
        let others: usize = self.zone.iter().enumerate().filter(|(i, _)| *i != z).map(|(_, zone)| zone.frames).sum();
        if others + frames > MAX {
            return false;
        }
        // Nothing is refused from here, so the old sample is not touched until it is replaced whole.
        self.stop();
        let at = self.make_room(z, frames);
        // Parsed again: the first borrow of the file ended when the store moved.
        let Some(wav) = Wav::parse(&self.asset[..bytes]) else { return false };
        wav.resample_into(0, self.rate as f32, &mut self.data[0][at..at + frames]);
        if channels == 2 {
            wav.resample_into(1, self.rate as f32, &mut self.data[1][at..at + frames]);
        } else {
            let (a, b) = self.data.split_at_mut(1);
            b[0][at..at + frames].copy_from_slice(&a[0][at..at + frames]);
        }
        self.make_loops();
        if z == 0 {
            self.summarise();
            self.make_slices();
        }
        true
    }
}

jig_dsp::export_plugin!(JigSampler);
