// plugins/jigloop/src/lib.rs
//
// JigLoop: a looper. The loop and what the last overdub replaced are two fixed stores of audio.
// Undo cannot copy a minute of sound in one block, so each frame carries a stamp saying which
// overdub last wrote it and which side it is showing, and is swapped when it is next played.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::plugin::Transport;
use jig_dsp::{db_to_gain, Io, Output, Plugin, Smoother, SMOOTH_MS};
use params::{param, reading, PORTS};

/// 60 s at 48 kHz.
const STORE: usize = 2_880_000;
const BARS: [f64; 6] = [0.0, 1.0, 2.0, 4.0, 8.0, 16.0];
/// The seam, a stop, a jump and the edges of an overdub.
const FADE_MS: f32 = 5.0;
/// Starting is quicker, to leave a drum its attack.
const START_MS: f32 = 1.0;
/// More than FADE_MS at any rate a browser runs at.
const BEFORE: usize = 1024;
const WAVE: usize = 128;
/// Places looked at in each part of the picture, and in each block.
const PROBES: usize = 64;
const PROBES_A_BLOCK: usize = 256;
/// The top bit of a stamp: the frame is showing what the overdub replaced.
const SHOWING_OLD: u16 = 0x8000;
const LAYERS: u16 = 0x7fff;
/// Beats by which the song may differ from where it was going before that is a jump.
const JUMP_BEATS: f64 = 1.0e-3;

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
enum State {
    Empty = 0,
    Recording,
    Playing,
    Stopped,
}

/// What waits for the song's next beat or bar.
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
enum Waiting {
    None = 0,
    Record,
    Close,
    Play,
    PlayAndOverdub,
}

/// What happens once the loop has faded out.
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
enum Then {
    None = 0,
    Stop,
    Clear,
    Jump,
}

struct JigLoop {
    rate: f32,
    main: [[f32; STORE]; 2],
    old: [[f32; STORE]; 2],
    stamp: [u16; STORE],
    /// A bit for each overdub: it has been undone.
    undone: [u8; (LAYERS as usize + 1) / 8],
    layer: u16,
    has_overdub: bool,
    state: State,
    waiting: Waiting,
    then: Then,
    len: usize,
    /// The length of a loop that was cleared, until something is recorded over it.
    cleared: usize,
    pos: usize,
    fade: usize,
    /// The last of the input before recording began, round a ring; kept while recording.
    before: [[f32; BEFORE]; 2],
    before_at: usize,
    /// The loop fades in and out by this, and an overdub by the next.
    gate: f32,
    overdub: bool,
    punch: f32,
    undo_wanted: bool,
    /// How much of the side not showing is heard, while an undo crosses over.
    other: f32,
    pressed: [bool; 4],
    last: [f32; 4],
    sync: u8,
    length: usize,
    keep: Smoother,
    level: Smoother,
    monitor: Smoother,
    output: Output,
    song: Transport,
    /// Where the song should be at the next block, if it does not jump.
    next_beat: f64,
    /// For a loop recorded to the song: the beat it began on, and how many it lasts.
    origin: f64,
    beats: f64,
    synced: bool,
    stopped_by_song: bool,
    bin: usize,
    probe: usize,
    peak: f32,
    wave: [f32; WAVE],
}

/// Keeps layers piled on layers bounded: the identity up to 2, then flattening to 3.
#[inline]
fn safe(x: f32) -> f32 {
    let a = libm::fabsf(x);
    if a <= 2.0 { x } else { libm::copysignf(2.0 + libm::tanh(a as f64 - 2.0) as f32, x) }
}

impl JigLoop {
    fn is_undone(&self, layer: u16) -> bool {
        self.undone[layer as usize / 8] & (1 << (layer % 8)) != 0
    }

    /// Show the side of a frame that its overdub's undo asks for.
    #[inline]
    fn settle(&mut self, at: usize) {
        let stamp = self.stamp[at];
        if stamp != 0 && self.is_undone(stamp & LAYERS) != (stamp & SHOWING_OLD != 0) {
            for c in 0..2 {
                core::mem::swap(&mut self.main[c][at], &mut self.old[c][at]);
            }
            self.stamp[at] ^= SHOWING_OLD;
        }
    }

    fn start_overdub(&mut self) {
        self.layer = self.layer % LAYERS + 1;
        self.undone[self.layer as usize / 8] &= !(1 << (self.layer % 8));
        self.has_overdub = true;
        self.overdub = true;
    }

    fn record(&mut self, beat: f64) {
        self.state = State::Recording;
        self.pos = 0;
        self.cleared = 0;
        self.has_overdub = false;
        self.synced = self.sync > 0 && self.song.playing;
        self.origin = beat;
    }

    fn close(&mut self) {
        self.len = self.pos;
        self.pos = 0;
        // The end crosses over to what came just before the start, so the seam has no step and
        // the start, which may be a drum on the beat, is left as it was played.
        for i in 0..self.fade {
            let w = (i as f32 + 0.5) / self.fade as f32;
            let (at, from) = (self.len - self.fade + i, (self.before_at + BEFORE - self.fade + i) % BEFORE);
            for c in 0..2 {
                self.main[c][at] += (self.before[c][from] - self.main[c][at]) * w;
            }
        }
        self.gate = 1.0;
        self.state = State::Playing;
        // Whole beats, so that rounding to frames cannot add up against the song.
        self.beats = libm::round(self.len as f64 * self.song.beats_per_frame).max(1.0);
        self.bin = 0;
        self.probe = 0;
        self.peak = 0.0;
    }

    fn play(&mut self, beat: f64) {
        self.state = State::Playing;
        self.gate = 0.0;
        self.then = Then::None;
        self.pos = if self.follows() && self.song.playing { self.place(beat) } else { 0 };
    }

    fn follows(&self) -> bool {
        self.sync > 0 && self.synced
    }

    /// Where the loop is when the song is at `beat`.
    fn place(&self, beat: f64) -> usize {
        let turns = (beat - self.origin) / self.beats;
        // Rounded, so that a beat a hair before the loop's start is its start.
        libm::round((turns - libm::floor(turns)) * self.len as f64) as usize % self.len
    }

    /// The first frame of this block on a beat or bar of the song; now if there is nothing to wait for.
    fn boundary(&self) -> usize {
        if self.sync == 0 || !self.song.playing || self.song.beats_per_frame <= 0.0 {
            return 0;
        }
        let grid = if self.sync == 1 { 1.0 } else { self.song.beats_per_bar.max(1.0) };
        let next = libm::ceil(self.song.beat / grid - 1.0e-6) * grid;
        libm::ceil((next - self.song.beat) / self.song.beats_per_frame - 1.0e-3).max(0.0) as usize
    }

    fn act(&mut self, beat: f64) {
        match core::mem::replace(&mut self.waiting, Waiting::None) {
            Waiting::Record => self.record(beat),
            Waiting::Close if self.pos >= self.fade * 4 => self.close(),
            // Too short to have a seam: close when it is long enough.
            Waiting::Close => self.waiting = Waiting::Close,
            Waiting::Play => self.play(beat),
            Waiting::PlayAndOverdub => {
                self.play(beat);
                self.start_overdub();
            }
            Waiting::None => {}
        }
    }

    fn press(&mut self) {
        let [record, play, undo, clear] = core::mem::take(&mut self.pressed);
        // A second press of what is waiting calls it off.
        let ask = |now: Waiting, new: Waiting| if now == new { Waiting::None } else { new };
        if record {
            match self.state {
                State::Empty => self.waiting = ask(self.waiting, Waiting::Record),
                State::Recording => self.waiting = ask(self.waiting, Waiting::Close),
                State::Playing if self.overdub => self.overdub = false,
                State::Playing if self.then != Then::Stop && self.then != Then::Clear => self.start_overdub(),
                State::Playing => {}
                State::Stopped => self.waiting = ask(self.waiting, Waiting::PlayAndOverdub),
            }
        }
        if play {
            self.stopped_by_song = false;
            match self.state {
                State::Empty => self.waiting = Waiting::None,
                State::Recording => {
                    self.waiting = Waiting::None;
                    if self.pos >= self.fade * 4 {
                        self.close();
                        self.stop();
                    } else {
                        self.state = State::Empty;
                    }
                }
                State::Playing => self.stop(),
                State::Stopped if self.follows() && self.song.playing => self.play(self.song.beat),
                State::Stopped => self.waiting = ask(self.waiting, Waiting::Play),
            }
        }
        if undo {
            if self.state == State::Empty && self.cleared > 0 {
                self.len = core::mem::take(&mut self.cleared);
                self.state = State::Stopped;
                self.waiting = Waiting::None;
            } else if self.has_overdub && self.state != State::Recording {
                self.overdub = false;
                self.undo_wanted = true;
            }
        }
        if clear {
            self.waiting = Waiting::None;
            self.stopped_by_song = false;
            match self.state {
                State::Playing => {
                    self.overdub = false;
                    self.then = Then::Clear;
                }
                State::Recording => self.state = State::Empty,
                State::Stopped => self.empty(),
                State::Empty => {}
            }
        }
    }

    fn stop(&mut self) {
        self.overdub = false;
        self.then = Then::Stop;
    }

    fn empty(&mut self) {
        self.state = State::Empty;
        self.cleared = core::mem::take(&mut self.len);
        self.wave = [0.0; WAVE];
    }

    /// Stop, start and jump with the song, if the loop was recorded to it.
    fn follow(&mut self, was_playing: bool) {
        if !self.follows() {
            return;
        }
        let jumped = was_playing && self.song.playing && libm::fabs(self.song.beat - self.next_beat) > JUMP_BEATS;
        if self.state == State::Playing && was_playing && !self.song.playing && self.then == Then::None {
            self.stop();
            self.stopped_by_song = true;
        } else if self.stopped_by_song && self.song.playing {
            self.stopped_by_song = false;
            if self.state == State::Stopped {
                self.play(self.song.beat);
            } else {
                self.then = Then::Jump;
            }
        } else if jumped && self.state == State::Playing && self.then == Then::None {
            self.then = Then::Jump;
        }
    }

    /// The loop at `at` for the picture, as it will sound, without changing it.
    fn look(&self, at: usize) -> f32 {
        let stamp = self.stamp[at];
        let pending = stamp != 0 && self.is_undone(stamp & LAYERS) != (stamp & SHOWING_OLD != 0);
        let side = if pending { &self.old } else { &self.main };
        libm::fabsf(side[0][at]).max(libm::fabsf(side[1][at]))
    }

    /// A block's share of the picture. It goes round for ever, so an overdub shows as it is made.
    fn draw(&mut self) {
        if !matches!(self.state, State::Playing | State::Stopped) || self.len == 0 {
            return;
        }
        for _ in 0..PROBES_A_BLOCK {
            let at = (self.bin * PROBES + self.probe) as u64 * self.len as u64 / (WAVE * PROBES) as u64;
            self.peak = self.peak.max(self.look(at as usize));
            self.probe += 1;
            if self.probe == PROBES {
                self.wave[self.bin] = self.peak;
                self.peak = 0.0;
                self.probe = 0;
                self.bin = (self.bin + 1) % WAVE;
            }
        }
    }

    /// One frame of the loop, written to if there is an overdub.
    #[inline]
    fn turn(&mut self, x: [f32; 2], beat: f64) -> [f32; 2] {
        let step = 1.0 / self.fade as f32;
        let at = self.pos;
        self.settle(at);
        self.punch = if self.overdub { (self.punch + step).min(1.0) } else { (self.punch - step).max(0.0) };
        if self.undo_wanted && self.punch == 0.0 {
            self.undo_wanted = false;
            self.undone[self.layer as usize / 8] ^= 1 << (self.layer % 8);
            self.settle(at);
            self.other = 1.0;
        }
        let mut y = [self.main[0][at], self.main[1][at]];
        if self.other > 0.0 {
            if self.stamp[at] & LAYERS == self.layer {
                for c in 0..2 {
                    y[c] += (self.old[c][at] - y[c]) * self.other;
                }
            }
            self.other = (self.other - step).max(0.0);
        }
        let keep = self.keep.next();
        // By the gate too, so a stop or a jump leaves no step in what is recorded.
        let write = self.punch * self.gate;
        if self.punch > 0.0 {
            if self.stamp[at] & LAYERS != self.layer {
                self.stamp[at] = self.layer;
                for c in 0..2 {
                    self.old[c][at] = self.main[c][at];
                }
            }
            for c in 0..2 {
                self.main[c][at] = safe(self.main[c][at] * (1.0 - (1.0 - keep) * write) + x[c] * write);
            }
        }
        for v in &mut y {
            *v *= self.gate;
        }
        self.pos = (at + 1) % self.len;
        if self.then == Then::None {
            self.gate = (self.gate + 1.0 / (START_MS * 0.001 * self.rate)).min(1.0);
        } else {
            self.gate = (self.gate - step).max(0.0);
            if self.gate == 0.0 {
                match core::mem::replace(&mut self.then, Then::None) {
                    Then::Stop => {
                        self.state = State::Stopped;
                        self.pos = 0;
                        self.punch = 0.0;
                    }
                    Then::Clear => {
                        self.punch = 0.0;
                        self.empty();
                    }
                    _ => self.pos = (self.place(beat) + 1) % self.len,
                }
            }
        }
        y
    }
}

// Safety: numbers, bools, arrays of them, and enums whose first variant is zero.
unsafe impl Plugin for JigLoop {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.fade = ((FADE_MS * 0.001 * rate) as usize).clamp(1, BEFORE);
        self.last = [f32::NAN; 4];
        self.song = Transport { playing: false, beat: 0.0, beats_per_frame: 2.0 / rate as f64, beats_per_bar: 4.0 };
        for s in [&mut self.keep, &mut self.level, &mut self.monitor] {
            s.set_time(rate, SMOOTH_MS);
        }
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, PORTS[i][0]);
        }
        for s in [&mut self.keep, &mut self.level, &mut self.monitor] {
            s.reset(s.target());
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        match index {
            param::RECORD | param::PLAY | param::UNDO | param::CLEAR => {
                // A rise is a press, and the first value is the default.
                let b = (index - param::RECORD) as usize;
                if value >= 0.5 && self.last[b] < 0.5 {
                    self.pressed[b] = true;
                }
                self.last[b] = value;
            }
            param::SYNC => self.sync = libm::roundf(value) as u8,
            param::LENGTH => self.length = libm::roundf(value) as usize,
            param::KEEP => self.keep.set_target(value / 100.0),
            param::LOOP_LEVEL => self.level.set_target(if value <= -60.0 { 0.0 } else { db_to_gain(value) }),
            param::MONITOR => self.monitor.set_target(if value >= 0.5 { 1.0 } else { 0.0 }),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        let was_playing = self.song.playing;
        self.song = *transport;
        if transport.beats_per_frame <= 0.0 {
            self.song.beats_per_frame = 2.0 / self.rate as f64;
            self.song.playing = false;
        }
        self.follow(was_playing);
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.press();
        self.draw();
        let act_at = if self.waiting == Waiting::None { usize::MAX } else { self.boundary() };
        let bars = BARS[self.length.min(5)];
        let whole = libm::round(bars * self.song.beats_per_bar.max(1.0) / self.song.beats_per_frame);
        let limit = if bars > 0.0 { (whole as usize).clamp(self.fade * 4, STORE) } else { STORE };
        for n in 0..frames {
            let x: [f32; 2] = core::array::from_fn(|c| if io.input[c][n].is_finite() { io.input[c][n] } else { 0.0 });
            let beat = self.song.beat + n as f64 * self.song.beats_per_frame;
            if n >= act_at && self.waiting != Waiting::None {
                self.act(beat);
            }
            if self.state == State::Recording && self.pos >= limit {
                self.waiting = Waiting::None;
                self.close();
            }
            let mut y = [0.0; 2];
            match self.state {
                State::Recording => {
                    for c in 0..2 {
                        self.main[c][self.pos] = x[c];
                    }
                    self.stamp[self.pos] = 0;
                    self.pos += 1;
                }
                State::Playing => y = self.turn(x, beat),
                State::Stopped if self.undo_wanted => {
                    self.undo_wanted = false;
                    self.undone[self.layer as usize / 8] ^= 1 << (self.layer % 8);
                }
                _ => {}
            }
            if self.state != State::Recording {
                for c in 0..2 {
                    self.before[c][self.before_at] = x[c];
                }
                self.before_at = (self.before_at + 1) % BEFORE;
            }
            let (monitor, level, gain) = (self.monitor.next(), self.level.next(), self.output.next());
            for c in 0..2 {
                io.output[c][n] = (x[c] * monitor + y[c] * level) * gain;
            }
        }
        self.next_beat = self.song.beat + frames as f64 * self.song.beats_per_frame;
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::STATE] = self.state as u8 as f32;
        r[reading::WAITING] = self.waiting as u8 as f32;
        r[reading::OVERDUB] = self.overdub as u8 as f32;
        let recording = self.state == State::Recording;
        r[reading::LENGTH] = if recording { self.pos } else { self.len } as f32 / self.rate;
        r[reading::POSITION] = if recording || self.len == 0 { 0.0 } else { self.pos as f32 / self.len as f32 };
        r[reading::UNDO] = match self.state {
            State::Empty if self.cleared > 0 => 3.0,
            State::Playing | State::Stopped if self.has_overdub => 1.0 + self.is_undone(self.layer) as u8 as f32,
            _ => 0.0,
        };
        r[reading::WAVE0..reading::WAVE0 + WAVE].copy_from_slice(&self.wave);
    }
}

jig_dsp::export_plugin!(JigLoop);
