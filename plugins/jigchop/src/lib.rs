// plugins/jigchop/src/lib.rs
//
// JigChop: a drum break cut into slices and played in a new order in time with
// the song. kit.rs knows the break, style.rs and pattern.rs say what plays at
// each sixteenth, and this plays it, one slice at a time, each cutting off the
// last. design.md is the manual.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod kit;
mod params;
mod pattern;
mod style;
#[cfg(test)]
mod tests;

use jig_dsp::clock::{Change, Follow};
use jig_dsp::slice::{hop, LEAST_HOP};
use jig_dsp::{Io, Output, Plugin, Svf, Transport, Wav};
use kit::{Hop, Kit, KINDS, MAX_SLICES};
use params::{param, reading, PORTS};
use style::{written, Hit, Score, Step};

/// The break, in frames: 30 s at 48 kHz.
const MAX: usize = 1_440_000;
const FILE_BYTES: usize = 12_000_000;
const TEXT_BYTES: usize = 4000;
/// A slice being played and those it has cut off, still fading.
const V: usize = 8;
const FIRST_SLICE: u8 = 48;
/// A sixteenth, in beats.
const STEP: f64 = 0.25;
const BANDS: usize = 80;
const PLAN: usize = 32;
/// The most hits in a block: 128 frames are far less than two steps.
const DUE: usize = 32;
/// A frame's width in a rounding, as in `jig_dsp::clock`: a hit this near a frame is on it.
const EPS: f64 = 1.0e-4;
const FADE_SECONDS: f64 = 0.003;
const RISE_SECONDS: f64 = 0.0003;
/// Hand-moved cuts stay this far apart.
const APART_SECONDS: f64 = 0.01;

const WRITTEN: usize = 1;
const KEYS: usize = 2;
const GRID: usize = 1;

/// Editor messages: a tag, a slice, then a place (four bytes, a share of the break) or a kind.
const MOVE: u8 = b'M';
const SPLIT: u8 = b'S';
const JOIN: u8 = b'J';
const NAME: u8 = b'N';
const AUTOMATIC: u8 = b'A';
const PLAY: u8 = b'P';
/// The version of what `save_state` writes: it, how many slices, then a place and a kind for each.
const STATE_VERSION: u8 = 1;

#[derive(Clone, Copy)]
struct Voice {
    live: bool,
    pos: f64,
    /// Frames of the break a frame of time, negative for backwards.
    speed: f64,
    end: f64,
    gain: f64,
    rise: f64,
    fall: f64,
    cut: bool,
    slice: usize,
    /// Played by the song and not a key, so it stops with it.
    song: bool,
}

/// Something that happens at a frame of this block.
#[derive(Clone, Copy)]
struct Due {
    frame: usize,
    hit: Option<Hit>,
    velocity: f64,
}

struct JigChop {
    rate: f64,
    p: [f32; param::COUNT],
    data: [[f32; MAX]; 2],
    frames: usize,
    hops: [Hop; MAX / LEAST_HOP + 1],
    file: [u8; FILE_BYTES],
    text: [u8; TEXT_BYTES],
    loading_text: bool,
    kit: Kit,
    /// The slices have been changed by hand, and the ports that cut no longer do.
    edited: bool,
    /// The score of the last bar, of this one, and as it has been set, for the next.
    before: Score,
    now: Score,
    next: Score,
    /// Something in `next` has changed and is not yet heard.
    waiting: bool,
    bar: i64,
    fault: usize,
    song: Transport,
    follow: Follow,
    voice: [Voice; V],
    wave: [f32; BANDS],
    output: Output,
}

/// A place in the break as four bytes, which mean the same at any sample rate.
fn share(at: usize, frames: usize) -> [u8; 4] {
    ((at as f64 / frames.max(1) as f64 * u32::MAX as f64) as u32).to_le_bytes()
}

fn frame_of(b: &[u8], frames: usize) -> usize {
    libm::round(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 / u32::MAX as f64 * frames as f64) as usize
}

impl JigChop {
    fn choice(&self, index: u32) -> usize {
        self.p[index as usize] as usize
    }

    fn part(&self, index: u32) -> f64 {
        self.p[index as usize] as f64 / 100.0
    }

    fn slice(&mut self) {
        if !self.edited {
            let grid = (self.choice(param::SLICE_MODE) == GRID).then_some(4usize << self.choice(param::GRID).min(3));
            let sensitivity = self.part(param::SENSITIVITY);
            let (data, last) = (&self.data, self.frames.saturating_sub(1));
            let hops = &self.hops[..self.frames.div_ceil(hop(self.rate))];
            self.kit.slice(grid, sensitivity, hops, self.frames, self.rate, |i| 0.5 * (data[0][i.min(last)] + data[1][i.min(last)]));
        }
        self.place();
    }

    fn place(&mut self) {
        let steps = match self.choice(param::LENGTH) {
            0 => None,
            n => Some(4usize << n.min(5)),
        };
        self.kit.place(steps, self.frames, self.rate);
    }

    fn name(&mut self, only: Option<usize>) {
        self.kit.name(only, &self.hops[..self.frames.div_ceil(hop(self.rate))], self.frames, self.rate);
    }

    /// The loudness and colour of each hop, and the picture.
    fn listen(&mut self) {
        let mut low = Svf::default();
        let mut high = Svf::default();
        let g = |hz: f64| libm::tan(core::f64::consts::PI * hz / self.rate);
        low.set(g(130.0), core::f64::consts::FRAC_1_SQRT_2);
        high.set(g(5000.0f64.min(0.4 * self.rate)), core::f64::consts::FRAC_1_SQRT_2);
        self.wave = [0.0; BANDS];
        let long = hop(self.rate);
        for h in 0..self.frames.div_ceil(long) {
            let (from, to) = (h * long, ((h + 1) * long).min(self.frames));
            let mut sum = [0.0f64; 3];
            for i in from..to {
                let x = 0.5 * (self.data[0][i] + self.data[1][i]) as f64;
                let (l, u) = (low.process(x).low, high.process(x).high);
                sum[0] += x * x;
                sum[1] += l * l;
                sum[2] += u * u;
                let band = i * BANDS / self.frames;
                self.wave[band] = self.wave[band].max(libm::fabs(x) as f32);
            }
            let n = (to - from) as f64;
            self.hops[h] = Hop { all: (sum[0] / n) as f32, low: (sum[1] / n) as f32, high: (sum[2] / n) as f32 };
        }
    }

    fn per_bar(&self) -> i64 {
        ((self.song.beats_per_bar / STEP + 0.5) as i64).clamp(1, PLAN as i64)
    }

    fn step(&self, step: i64) -> Step {
        let per_bar = self.per_bar();
        let bar = step.div_euclid(per_bar);
        let score = if bar > self.bar { &self.next } else if bar < self.bar { &self.before } else { &self.now };
        match score.source {
            WRITTEN => written(&score.pattern, &self.kit, score.style.seed, step),
            KEYS => Step::Rest,
            _ => score.style.step(&self.kit, bar, step.rem_euclid(per_bar), per_bar),
        }
    }

    /// Which bar this is, and the score for it.
    fn turn(&mut self) {
        let bar = (libm::floor(self.song.beat / STEP + EPS) as i64).div_euclid(self.per_bar());
        match self.follow.check(&self.song) {
            Change::Continue if bar == self.bar => return,
            Change::Idle if bar == self.bar && !self.waiting => return,
            Change::Continue => self.before = self.now,
            Change::Stop => {
                self.hush(true);
                self.before = self.next;
            }
            _ => self.before = self.next,
        }
        self.now = self.next;
        self.bar = bar;
        self.waiting = false;
    }

    /// When a slice begins for its drum to be heard at `at`: in steps, as that is.
    fn begins(&self, at: f64, hit: &Hit) -> f64 {
        // Backwards, the drum is at the end, and it is the swell into it that starts in time.
        if hit.reverse || self.song.beats_per_frame <= 0.0 {
            return at;
        }
        at - (self.kit.lead[hit.slice] / self.speed() * self.song.beats_per_frame / STEP).min(0.4)
    }

    /// Frames of the break to one of time.
    fn speed(&self) -> f64 {
        libm::exp(self.p[param::PITCH as usize] as f64 * (core::f64::consts::LN_2 / 12.0))
    }

    /// When a step is played, in steps from the start of the song: on time, or as late or early as the drummer and Swing make it.
    fn onset(&self, step: i64) -> f64 {
        let late = self.kit.late(step) * self.part(param::GROOVE) + if step & 1 == 1 { self.part(param::SWING) } else { 0.0 };
        step as f64 + late.clamp(-0.5, 0.9)
    }

    /// What of step `step` falls in this block, added to `due`.
    fn gather(&self, step: i64, frames: usize, due: &mut [Due; DUE], count: &mut usize) {
        let per_frame = self.song.beats_per_frame / STEP;
        let here = self.song.beat / STEP;
        let from = self.onset(step);
        let mut add = |at: f64, hit: Option<Hit>, velocity: f64| {
            let frame = libm::ceil((at - here) / per_frame - EPS);
            if frame >= 0.0 && frame < frames as f64 && *count < DUE {
                due[*count] = Due { frame: frame as usize, hit, velocity };
                *count += 1;
            }
        };
        match self.step(step) {
            Step::Rest => {}
            Step::Stop => add(from, None, 0.0),
            Step::Hit(hit) => {
                let n = hit.repeats.max(1);
                // Up to where the next step begins, whenever that is, so the last does not come after it.
                let apart = (self.onset(step + 1) - from) / n as f64;
                for i in 0..n {
                    // Repeats grow into the last, which is what makes a roll of them.
                    let swell = if n > 1 { 0.6 + 0.4 * (i + 1) as f64 / n as f64 } else { 1.0 };
                    add(self.begins(from + i as f64 * apart, &hit), Some(hit), hit.velocity * swell);
                }
            }
        }
    }

    fn hush(&mut self, song_only: bool) {
        for v in &mut self.voice {
            v.cut |= v.song || !song_only;
        }
    }

    fn start(&mut self, slice: usize, velocity: f64, reverse: bool, song: bool) {
        if slice >= self.kit.cut.count() || self.frames == 0 {
            return;
        }
        self.hush(false);
        // A free place, or the one that has faded furthest.
        let mut i = 0;
        for k in 0..V {
            if !self.voice[k].live {
                i = k;
                break;
            }
            if self.voice[k].fall < self.voice[i].fall {
                i = k;
            }
        }
        let (from, to) = (self.kit.cut.start(slice) as f64, self.kit.cut.end(slice, self.frames) as f64);
        let long = (to - from) * self.part(param::GATE);
        let speed = self.speed();
        let amount = self.part(param::DYNAMICS);
        self.voice[i] = Voice {
            live: true,
            // Backwards keeps the attack, which is then where it ends.
            pos: if reverse { from + long - 1.0 } else { from },
            speed: if reverse { -speed } else { speed },
            end: if reverse { from } else { from + long },
            gain: 1.0 - amount * (1.0 - velocity.clamp(0.0, 1.0)),
            rise: 0.0,
            fall: 1.0,
            cut: false,
            slice,
            song,
        };
    }

    /// The break at a fractional frame, by cubic Hermite interpolation. Exact at whole frames.
    #[inline]
    fn sample(&self, pos: f64) -> [f64; 2] {
        let i = pos as usize;
        let f = pos - i as f64;
        let last = self.frames - 1;
        let mut out = [0.0; 2];
        for (o, data) in out.iter_mut().zip(&self.data) {
            let y1 = data[i.min(last)] as f64;
            *o = if f == 0.0 {
                y1
            } else {
                let (y0, y2, y3) = (data[i.saturating_sub(1)] as f64, data[(i + 1).min(last)] as f64, data[(i + 2).min(last)] as f64);
                let c1 = 0.5 * (y2 - y0);
                let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
                let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
                ((c3 * f + c2) * f + c1) * f + y1
            };
        }
        out
    }

    fn load_break(&mut self, bytes: usize) -> bool {
        let Some(wav) = Wav::parse(&self.file[..bytes.min(FILE_BYTES)]) else { return false };
        // What resample_into will write.
        let frames = ((wav.frames as f64 / (wav.rate as f64 / self.rate)) as usize).max(1);
        if wav.channels > 2 || frames > MAX {
            return false;
        }
        wav.resample_into(0, self.rate as f32, &mut self.data[0][..frames]);
        if wav.channels == 2 {
            wav.resample_into(1, self.rate as f32, &mut self.data[1][..frames]);
        } else {
            let (left, right) = self.data.split_at_mut(1);
            right[0][..frames].copy_from_slice(&left[0][..frames]);
        }
        for side in &mut self.data {
            for x in &mut side[..frames] {
                // A float file can hold anything.
                *x = if x.is_finite() { x.clamp(-4.0, 4.0) } else { 0.0 };
            }
        }
        self.frames = frames;
        for v in &mut self.voice {
            v.live = false;
        }
        // Cuts made by hand were for the break before.
        self.edited = false;
        self.listen();
        self.slice();
        true
    }
}

// Safety: numbers, bools, and arrays and structures of them, all valid as zeros. The words of a
// pattern are an enum of bytes, for which zeros are a word too, and none past `count` is read.
unsafe impl Plugin for JigChop {
    fn init(&mut self, rate: f32) {
        self.rate = rate as f64;
        self.frames = 0;
        self.edited = false;
        self.fault = 0;
        self.follow = Follow::default();
        self.song = Transport { playing: false, beat: 0.0, beats_per_frame: 0.0, beats_per_bar: 4.0 };
        self.bar = 0;
        self.next.pattern.clear();
        for v in &mut self.voice {
            v.live = false;
        }
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.p[i] = PORTS[i][0];
        }
        for i in 0..param::COUNT {
            self.set_param(i as u32, PORTS[i][0]);
        }
        self.now = self.next;
        self.before = self.next;
        self.waiting = false;
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT || !value.is_finite() {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        let whole = libm::roundf(value);
        self.p[i] = match index {
            param::SOURCE | param::BACKBEAT | param::FILL | param::REPEAT | param::SEED | param::SLICE_MODE | param::GRID | param::LENGTH => whole,
            _ => value,
        };
        let part = value as f64 / 100.0;
        let style = &mut self.next.style;
        self.waiting |= index <= param::SEED;
        match index {
            param::SOURCE => self.next.source = whole as usize,
            param::BACKBEAT => style.backbeat = whole as usize,
            param::DENSITY => style.density = part,
            param::SHUFFLE => style.shuffle = part,
            param::STUTTER => style.stutter = part,
            param::GAPS => style.gaps = part,
            param::REVERSE => style.reverse = part,
            param::FILL => style.fill = [0, 1, 2, 4, 8][whole as usize],
            param::REPEAT => style.repeat = [1, 2, 4, 8, 0][whole as usize],
            param::SEED => style.seed = whole as u32,
            param::SLICE_MODE | param::SENSITIVITY | param::GRID => self.slice(),
            param::LENGTH => self.place(),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        self.song = *transport;
        if self.song.beats_per_bar < STEP {
            self.song.beats_per_bar = 4.0;
        }
    }

    fn midi(&mut self, status: u8, note: u8, velocity: u8) {
        match status & 0xf0 {
            // A slice plays to its end whatever the key does.
            0x90 if velocity > 0 && note >= FIRST_SLICE => self.start((note - FIRST_SLICE) as usize, velocity as f64 / 127.0, false, false),
            0xb0 if note == 120 || note == 123 => self.hush(false),
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let playing = self.song.playing && self.song.beats_per_frame > 0.0;
        self.turn();
        let mut due = [Due { frame: 0, hit: None, velocity: 0.0 }; DUE];
        let mut count = 0;
        if playing && self.frames > 0 {
            let from = self.song.beat / STEP;
            let to = from + frames as f64 * self.song.beats_per_frame / STEP;
            // A step can begin nearly one late, and its repeats run on to where the next begins.
            for step in libm::floor(from) as i64 - 2..=libm::floor(to) as i64 + 1 {
                self.gather(step, frames, &mut due, &mut count);
            }
        }
        self.follow.advance(&self.song, frames);
        let rise = 1.0 / (RISE_SECONDS * self.rate);
        let fall = 1.0 / (FADE_SECONDS * self.rate);
        for n in 0..frames {
            for k in 0..count {
                if due[k].frame == n {
                    match due[k].hit {
                        Some(hit) => self.start(hit.slice, due[k].velocity, hit.reverse, true),
                        None => self.hush(false),
                    }
                }
            }
            let level = self.output.next() as f64;
            let mut sum = [0.0f64; 2];
            for i in 0..V {
                let v = self.voice[i];
                if !v.live {
                    continue;
                }
                let x = self.sample(v.pos);
                // Both ends of a slice are cuts in the sound, so each has a short fade.
                let left = libm::fabs((v.end - v.pos) / v.speed) * fall;
                let g = v.gain * v.rise.min(1.0) * v.fall * left.min(1.0);
                sum[0] += x[0] * g;
                sum[1] += x[1] * g;
                let v = &mut self.voice[i];
                v.rise += rise;
                v.pos += v.speed;
                if v.cut {
                    v.fall -= fall;
                }
                if v.fall <= 0.0 || (v.speed > 0.0 && v.pos >= v.end) || (v.speed < 0.0 && v.pos <= v.end) {
                    v.live = false;
                }
            }
            io.output[0][n] = (sum[0] * level) as f32;
            io.output[1][n] = (sum[1] * level) as f32;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        let whole = self.frames.max(1) as f32;
        let slices = self.kit.cut.count();
        r[reading::WAVE0..reading::WAVE0 + BANDS].copy_from_slice(&self.wave);
        for k in 0..MAX_SLICES {
            r[reading::SLICE0 + k] = if k < slices { self.kit.cut.start(k) as f32 / whole } else { -1.0 };
            r[reading::KIND0 + k] = if k < slices { self.kit.kind[k] as f32 } else { -1.0 };
        }
        let running = self.song.playing && self.now.source != KEYS;
        let per_bar = self.per_bar();
        let now = self.song.beat / STEP;
        // Stopped, it is the bar the song would start with.
        let bar = self.bar;
        for s in 0..PLAN {
            let step = bar * per_bar + s as i64;
            let used = (s as i64) < per_bar && self.frames > 0;
            // Nothing is 0, a stop -1, and a hit 16 for each slice and its repeats, with 1024 for quiet,
            // 2048 for very quiet and 4096 for backwards: what the text has a mark for.
            let what = self.step(step);
            r[reading::PLAN0 + s] = match what {
                Step::Hit(h) if used => {
                    let quiet = if h.velocity <= 0.35 { 2048 } else if h.velocity <= 0.7 { 1024 } else { 0 };
                    (h.slice * 16 + h.repeats as usize + quiet + if h.reverse { 4096 } else { 0 }) as f32
                }
                Step::Stop if used => -1.0,
                _ => 0.0,
            };
            let at = match what {
                Step::Hit(h) => self.begins(self.onset(step), &h),
                _ => self.onset(step),
            };
            r[reading::AT0 + s] = (at - (bar * per_bar) as f64) as f32;
        }
        r[reading::SLICES] = slices as f32;
        r[reading::LENGTH] = self.frames as f32 / self.rate as f32;
        r[reading::TEMPO] = if self.frames > 0 { self.kit.steps as f32 * 15.0 * self.rate as f32 / whole } else { 0.0 };
        r[reading::EDITED] = self.edited as u8 as f32;
        r[reading::FAULT] = self.fault as f32;
        r[reading::WORDS] = self.next.pattern.count() as f32;
        r[reading::WAITING] = self.waiting as u8 as f32;
        // The editor marks what is to come, which at the end of a bar is in the next one.
        let coming = (per_bar..2 * per_bar).find_map(|s| match self.step(bar * per_bar + s) {
            Step::Hit(h) => Some((h.slice, self.begins(self.onset(bar * per_bar + s), &h) - (bar * per_bar) as f64)),
            _ => None,
        });
        r[reading::THEN] = coming.map_or(0.0, |c| c.0 as f32 + 1.0);
        r[reading::THEN_AT] = coming.map_or(0.0, |c| c.1 as f32);
        r[reading::RUNNING] = running as u8 as f32;
        r[reading::PER_BAR] = per_bar as f32;
        r[reading::STEP] = (now - (bar * per_bar) as f64) as f32;
        r[reading::STEP_RATE] = if self.song.playing { (self.song.beats_per_frame / STEP * self.rate) as f32 } else { 0.0 };
        let sounding = self.voice.iter().find(|v| v.live && !v.cut);
        r[reading::PLAYING] = sounding.map_or(0.0, |v| v.slice as f32 + 1.0);
        r[reading::POSITION] = sounding.map_or(-1.0, |v| v.pos as f32 / whole);
        r[reading::SPEED] = sounding.map_or(0.0, |v| (v.speed * self.rate) as f32 / whole);
    }

    fn asset_select(&mut self, index: usize) {
        self.loading_text = index == 1;
    }

    fn asset_buffer(&mut self, bytes: usize) -> Option<*mut u8> {
        if self.loading_text {
            // An empty text is a pattern of nothing.
            (bytes <= TEXT_BYTES).then(|| self.text.as_mut_ptr())
        } else {
            (bytes > 0 && bytes <= FILE_BYTES).then(|| self.file.as_mut_ptr())
        }
    }

    fn asset_loaded(&mut self, bytes: usize) -> bool {
        if !self.loading_text {
            return self.load_break(bytes);
        }
        match self.next.pattern.read(&self.text[..bytes.min(TEXT_BYTES)]) {
            Ok(()) => {
                self.fault = 0;
                self.waiting = true;
                true
            }
            Err(word) => {
                self.fault = word;
                false
            }
        }
    }

    fn save_state(&mut self, out: &mut [u8]) -> usize {
        out[0] = STATE_VERSION;
        out[1] = if self.edited { self.kit.cut.count() as u8 } else { 0 };
        for k in 0..out[1] as usize {
            out[2 + k * 5..6 + k * 5].copy_from_slice(&share(self.kit.cut.start(k), self.frames));
            out[6 + k * 5] = self.kit.kind[k];
        }
        2 + out[1] as usize * 5
    }

    fn load_state(&mut self, bytes: &[u8]) -> bool {
        let &[STATE_VERSION, count, ref rows @ ..] = bytes else { return false };
        let count = count as usize;
        if count > MAX_SLICES || rows.len() != count * 5 || rows.chunks_exact(5).any(|r| r[4] >= KINDS) {
            return false;
        }
        self.edited = count > 0;
        if count > 0 {
            self.kit.cut.clear();
            for row in rows.chunks_exact(5) {
                if let Some(k) = self.kit.cut.insert(frame_of(row, self.frames).min(self.frames.saturating_sub(1))) {
                    self.kit.kind[k] = row[4];
                }
            }
            // Loudness and place come from the break; what each is, from the person.
            self.name(Some(MAX_SLICES));
        }
        self.slice();
        true
    }

    fn message(&mut self, bytes: &[u8]) {
        let (tag, k) = match *bytes {
            [AUTOMATIC] => {
                self.edited = false;
                self.slice();
                return;
            }
            [tag, k, ..] if (k as usize) < self.kit.cut.count() => (tag, k as usize),
            _ => return,
        };
        let apart = (APART_SECONDS * self.rate) as usize;
        match (tag, &bytes[2..]) {
            (PLAY, []) => return self.start(k, 1.0, false, false),
            (MOVE, place @ [_, _, _, _]) => self.kit.cut.move_start(k, frame_of(place, self.frames), apart, self.frames),
            (SPLIT, place @ [_, _, _, _]) => {
                let at = frame_of(place, self.frames);
                let (from, to) = (self.kit.cut.start(k), self.kit.cut.end(k, self.frames));
                if at < from + apart || at + apart > to || self.kit.cut.count() == MAX_SLICES {
                    return;
                }
                self.kit.cut.insert(at);
                self.kit.kind.copy_within(k + 1..MAX_SLICES - 1, k + 2);
                self.edited = true;
                self.name(Some(k + 1));
            }
            (JOIN, []) if self.kit.cut.count() > 1 => {
                self.kit.cut.remove(k);
                self.kit.kind.copy_within(k + 1.., k);
            }
            (NAME, &[kind]) if kind < KINDS => self.kit.kind[k] = kind,
            _ => return,
        }
        self.edited = true;
        self.name(Some(MAX_SLICES));
        self.place();
    }
}

jig_dsp::export_plugin!(JigChop);
