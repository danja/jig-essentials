// plugins/jigduck/src/lib.rs
//
// JigDuck: a dip in volume of a chosen shape, started by the host's beat, a
// sidechain onset or a MIDI note. The gain is a pure function of how far into
// the dip a sample is, so it is the same in any block size and after any
// jump of the transport. Beat dips are located by the transport's beat at
// each sample (block start plus frame times beats per frame), never by
// counting blocks. design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::plugin::Transport;
use jig_dsp::{db_to_gain, level_db, Io, Key, Mix, Output, Plugin, StereoFrame};
use params::{param, reading};

/// Each dip eases in and out over this long, so its edges do not click.
const EDGE_MS: f32 = 1.5;
/// Beats in each division: 1/1 to 1/16.
const DIVISIONS: [f64; 5] = [4.0, 2.0, 1.0, 0.5, 0.25];
/// With no transport, 120 BPM.
const DEFAULT_BEATS_PER_SECOND: f64 = 2.0;
/// How long the key level takes to fall away.
const KEY_RELEASE_MS: f32 = 50.0;
/// A sidechain re-arms once the key has fallen this far under the sensitivity.
const REARM_DB: f32 = 6.0;

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Beat,
    Sidechain,
    Midi,
}

struct JigDuck {
    rate: f32,
    source_index: usize,
    division: usize,
    sensitivity: f32,
    shape: usize,
    depth: f32,
    length: f32,
    curve: f32,
    offset_ms: f32,
    transport: Transport,
    transport_seen: bool,
    // Sidechain and MIDI: frames since the trigger (negative while an offset
    // delays it), and the dip's length in frames when it started.
    since: i64,
    dip_frames: i64,
    armed: bool,
    midi_pending: bool,
    key: Key,
    key_envelope: f32,
    key_decay: f32,
    frame: StereoFrame,
    mix: Mix,
    output: Output,
    last_gain: f32,
    elapsed: f64,
}

/// How deep the dip is, 0 to 1, a fraction `p` of the way through it.
fn shape_at(shape: usize, p: f32, k: f32) -> f32 {
    let q = libm::powf(p.clamp(0.0, 1.0), k);
    match shape {
        0 => (1.0 - q) * (1.0 - q),
        1 => {
            let r = 1.0 - q;
            r * r * r * r
        }
        2 => {
            let s = libm::sinf(core::f32::consts::PI * q);
            s * s
        }
        3 => 1.0,
        _ => 1.0 - q,
    }
}

/// 0 to 1 over `x` in 0 to 1, with no step in slope at either end.
fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl JigDuck {
    fn source(&self) -> Source {
        match self.source_index {
            1 => Source::Sidechain,
            2 => Source::Midi,
            _ => Source::Beat,
        }
    }

    fn beat_frames(&self) -> f64 {
        if self.transport.beats_per_frame > 0.0 {
            1.0 / self.transport.beats_per_frame
        } else {
            self.rate as f64 / DEFAULT_BEATS_PER_SECOND
        }
    }

    fn start(&mut self) {
        let delay = libm::round(self.offset_ms.max(0.0) as f64 * 0.001 * self.rate as f64) as i64;
        self.since = -delay;
        self.dip_frames = ((self.length as f64 / 100.0) * self.beat_frames()).max(1.0) as i64;
    }

    /// The dip's depth, 0 to 1, given the time since it started and its length, in frames.
    fn envelope(&self, at: f64, length: f64) -> f32 {
        if at < 0.0 || at >= length {
            return 0.0;
        }
        let edge = (EDGE_MS * 0.001 * self.rate) as f64;
        let k = libm::powf(4.0, -self.curve / 100.0);
        let e = shape_at(self.shape, (at / length) as f32, k);
        e * smoothstep((at / edge) as f32) * smoothstep(((length - at) / edge) as f32)
    }

    fn dip(&mut self, n: usize) -> f32 {
        match self.source() {
            Source::Beat => {
                if !self.transport.playing || self.transport.beats_per_frame <= 0.0 {
                    self.elapsed = -1.0;
                    return 0.0;
                }
                let bpf = self.transport.beats_per_frame;
                let pos = self.transport.beat + n as f64 * bpf - self.offset_ms as f64 * 0.001 * self.rate as f64 * bpf;
                let division = DIVISIONS[self.division.min(4)];
                let cycle = pos - libm::floor(pos / division) * division;
                self.elapsed = cycle / bpf;
                self.envelope(self.elapsed, (self.length as f64 / 100.0) / bpf)
            }
            _ => {
                self.elapsed = if self.since < self.dip_frames { self.since as f64 } else { -1.0 };
                self.envelope(self.elapsed, self.dip_frames as f64)
            }
        }
    }
}

// Safety: numbers, bools, Transport (plain numbers), Key, Mix and Output.
unsafe impl Plugin for JigDuck {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.elapsed = -1.0;
        self.since = i64::MAX / 2;
        self.armed = true;
        self.key_decay = libm::expf(-1.0 / (KEY_RELEASE_MS * 0.001 * rate));
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::TRIGGER_SOURCE => self.source_index = libm::roundf(value) as usize,
            param::DIVISION => self.division = libm::roundf(value) as usize,
            param::SENSITIVITY => self.sensitivity = value,
            param::SHAPE => self.shape = libm::roundf(value) as usize,
            param::DEPTH => self.depth = value,
            param::LENGTH => self.length = value,
            param::CURVE => self.curve = value,
            param::OFFSET => self.offset_ms = value,
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_key_connected(&mut self, active: bool) {
        self.key.set_connected(active);
    }

    fn set_transport(&mut self, transport: &Transport) {
        self.transport = *transport;
        self.transport_seen = true;
    }

    fn midi(&mut self, status: u8, _data1: u8, data2: u8) {
        if status & 0xf0 == 0x90 && data2 > 0 {
            self.midi_pending = true;
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        // A note-on belongs to the first frame of this block.
        let midi_start = self.midi_pending;
        self.midi_pending = false;
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            let main = [x[0] as f64, x[1] as f64];
            match self.source() {
                Source::Sidechain => {
                    let key = self.key.select(io, n, &self.frame, main);
                    // A peak that falls away over 50 ms, so the troughs of a low
                    // note do not look like the key stopping.
                    let peak = libm::fabs(key[0]).max(libm::fabs(key[1])) as f32;
                    self.key_envelope = peak.max(self.key_envelope * self.key_decay);
                    let level = level_db(self.key_envelope);
                    if level >= self.sensitivity && self.armed {
                        self.armed = false;
                        self.start();
                    } else if level < self.sensitivity - REARM_DB {
                        self.armed = true;
                    }
                }
                Source::Midi => {
                    if n == 0 && midi_start {
                        self.start();
                    }
                }
                Source::Beat => {}
            }
            let dip = self.dip(n);
            if self.source() != Source::Beat && self.since < self.dip_frames {
                self.since += 1;
            }
            let gain_db = -self.depth * dip;
            self.last_gain = gain_db;
            let gain = if gain_db == 0.0 { 1.0 } else { db_to_gain(gain_db) as f64 };
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                io.output[c][n] = (Mix::blend(main[c] * gain, main[c], mix) * level) as f32;
            }
        }
        // Beat dips follow the transport by position: the next block's start is
        // given again by the host, but if it does not call, carry on.
        if self.transport.playing {
            self.transport.beat += frames as f64 * self.transport.beats_per_frame;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::GAIN] = self.last_gain;
        let ms = 1000.0 / self.rate as f64;
        let beat = self.beat_frames();
        let length = beat * self.length as f64 / 100.0;
        // A triggered dip keeps its original duration through tempo and length changes.
        let (duration, span) = if self.source() == Source::Beat {
            (length, beat * DIVISIONS[self.division.min(4)])
        } else {
            let duration = if self.elapsed >= 0.0 || self.since < self.dip_frames {
                self.dip_frames as f64
            } else {
                libm::floor(length).max(1.0)
            };
            (duration, duration)
        };
        r[reading::DURATION_MS] = (duration * ms) as f32;
        r[reading::SPAN_MS] = (span * ms) as f32;
        r[reading::ELAPSED_MS] = (self.elapsed * ms) as f32;
    }
}

jig_dsp::export_plugin!(JigDuck);
