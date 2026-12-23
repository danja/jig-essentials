// plugins/jigeq/src/linear.rs
//
// JigEQ's linear-phase modes. The settings as they stand become one symmetric kernel, short or
// long. A band that follows level cannot wait for a new kernel, which takes a tenth of a second,
// so each has a kernel of its own holding only the difference its whole range makes, mixed in by
// how far it has moved. The parts share one delay, so the sum is linear phase at every moment.
// Kernels are made one at a time, a slice per block (jig-dsp linear.rs).

use super::{at, BANDS, FIRST, ORDERS, STRIDE};
use crate::params::param;
use jig_dsp::eq::{sections, Analogue, Kind, MAX_SECTIONS};
use jig_dsp::{Biquad, LinearPhase, BLOCK};

const SHORT: usize = 4096;
/// Four times the resolution: 3 bins of the window's main lobe are 9 Hz at 48 kHz, not 35.
const LONG: usize = 16384;
type Short = LinearPhase<SHORT, { SHORT / 2 }, { SHORT / BLOCK }>;
type Long = LinearPhase<LONG, { LONG / 2 }, { LONG / BLOCK }>;
/// Longer than the longest latency, and a power of two.
const DELAY: usize = 16384;
/// A range smaller than this moves nothing worth a kernel, and would divide by nearly zero.
const LEAST_RANGE_DB: f32 = 0.1;
/// Passes over the overlapping bands; each makes the sum right at one centre at a time.
const SWEEPS: usize = 4;

/// The sections a kernel is made from, taken when it starts.
struct Snapshot {
    sections: [[Biquad; BANDS * MAX_SECTIONS]; 2],
    count: [usize; 2],
    /// For a moving band: it at its set gain, and at the far end of its range.
    rest: Biquad,
    full: Biquad,
    /// What the whole range is worth at the centre, less one.
    reach: f64,
}

/// Which kernel is being made.
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
enum Task {
    None = 0,
    Short,
    Long,
    Move(u8),
}

pub struct LinearEq {
    rate: f32,
    long_on: bool,
    task: Task,
    snapshot: Snapshot,
    short: Short,
    long: Long,
    moves: [Short; BANDS],
    live: [bool; BANDS],
    channels: [[bool; 2]; BANDS],
    /// `overlap[i][j]`: how much of band j's range is felt at band i's centre, 0 to 1.
    overlap: [[f64; BANDS]; BANDS],
    /// How much of each band's kernel is mixed in, and what a sample adds to that.
    amount: [f64; BANDS],
    slope: [f64; BANDS],
    key: [[f32; DELAY]; 2],
    /// The input, held so the short moving kernels line up with the long one.
    held: [[f32; DELAY]; 2],
    now: usize,
}

/// A section's gain at `w` radians a sample.
fn magnitude(b: &Biquad, w: f64) -> f64 {
    let (c1, s1) = (libm::cos(w), libm::sin(w));
    let (c2, s2) = (2.0 * c1 * c1 - 1.0, 2.0 * s1 * c1);
    let n = (b.b0 + b.b1 * c1 + b.b2 * c2, b.b1 * s1 + b.b2 * s2);
    let d = (1.0 + b.a1 * c1 + b.a2 * c2, b.a1 * s1 + b.a2 * s2);
    libm::sqrt((n.0 * n.0 + n.1 * n.1) / (d.0 * d.0 + d.1 * d.1))
}

impl Snapshot {
    /// The sections of each channel's bands as they are set.
    fn take(&mut self, values: &[f32; param::COUNT], rate: f32) {
        for c in 0..2 {
            self.count[c] = 0;
            for i in 0..BANDS {
                let v = &values[FIRST + i * STRIDE..FIRST + (i + 1) * STRIDE];
                let off_channel = if c == 0 { 2 } else { 1 };
                if v[at::ON] < 0.5 || v[at::CHANNEL] as i32 == off_channel {
                    continue;
                }
                let mut s = [Analogue::UNITY; MAX_SECTIONS];
                let order = ORDERS[(v[at::SLOPE] as usize).min(5)];
                let n = sections(Kind::from_index(v[at::TYPE] as i32), v[at::GAIN] as f64, v[at::Q] as f64, order, &mut s);
                for x in &s[..n] {
                    self.sections[c][self.count[c]] = x.digital(rate as f64, hertz(v, rate));
                    self.count[c] += 1;
                }
            }
        }
    }

    fn take_move(&mut self, values: &[f32; param::COUNT], rate: f32, i: usize) {
        self.take(values, rate);
        let v = &values[FIRST + i * STRIDE..FIRST + (i + 1) * STRIDE];
        let design = |gain: f32| {
            let mut s = [Analogue::UNITY; MAX_SECTIONS];
            sections(Kind::from_index(v[at::TYPE] as i32), gain as f64, v[at::Q] as f64, 2, &mut s);
            s[0].digital(rate as f64, hertz(v, rate))
        };
        self.rest = design(v[at::GAIN]);
        self.full = design(v[at::GAIN] + v[at::DYNAMIC]);
        self.reach = libm::pow(10.0, v[at::DYNAMIC] as f64 / 20.0) - 1.0;
    }

    fn response(&self, channel: usize, w: f64) -> f64 {
        self.sections[channel][..self.count[channel]].iter().map(|b| magnitude(b, w)).product()
    }

    /// The moving band's own part: 1 where its whole range is felt, 0 where none is.
    fn part(&self, w: f64) -> f64 {
        (magnitude(&self.full, w) / magnitude(&self.rest, w).max(1.0e-9) - 1.0) / self.reach
    }
}

fn hertz(v: &[f32], rate: f32) -> f64 {
    (v[at::FREQ] as f64).min(0.49 * rate as f64)
}

/// Where a band's whole gain is felt: its frequency, or for a shelf two octaves past it.
fn centre(v: &[f32], rate: f32) -> f64 {
    let hz = hertz(v, rate) * match Kind::from_index(v[at::TYPE] as i32) {
        Kind::LowShelf => 0.25,
        Kind::HighShelf => 4.0,
        _ => 1.0,
    };
    2.0 * core::f64::consts::PI * hz.min(0.45 * rate as f64) / rate as f64
}

/// Bells and shelves that are on and have a range to move in.
pub fn moves(values: &[f32; param::COUNT], i: usize) -> bool {
    let v = &values[FIRST + i * STRIDE..FIRST + (i + 1) * STRIDE];
    v[at::ON] >= 0.5 && v[at::TYPE] < 2.5 && v[at::DYNAMIC].abs() >= LEAST_RANGE_DB
}

impl LinearEq {
    pub fn init(&mut self, rate: f32, values: &[f32; param::COUNT]) {
        self.rate = rate;
        self.short.init();
        self.long.init();
        for m in &mut self.moves {
            m.init();
        }
        self.request();
        while !(self.short.is_settled() && self.long.is_settled()) {
            self.make(values);
        }
    }

    pub fn latency(&self) -> u32 {
        if self.long_on { Long::LATENCY } else { Short::LATENCY }
    }

    /// The settings have changed: every kernel is out of date.
    pub fn request(&mut self) {
        self.short.request();
        self.long.request();
        for m in &mut self.moves {
            m.request();
        }
    }

    /// Switch in, short or long, without what was last heard.
    pub fn start(&mut self, long: bool) {
        self.long_on = long;
        self.short.clear();
        self.long.clear();
        for (m, live) in self.moves.iter_mut().zip(&mut self.live) {
            m.clear();
            *live = false;
        }
        self.key = [[0.0; DELAY]; 2];
        self.held = [[0.0; DELAY]; 2];
        self.amount = [0.0; BANDS];
        self.slope = [0.0; BANDS];
    }

    /// A block's share of making kernels: what is playing first, then the bands that move.
    pub fn make(&mut self, values: &[f32; param::COUNT]) {
        if self.task == Task::None {
            let order = if self.long_on { [Task::Long, Task::Short] } else { [Task::Short, Task::Long] };
            // The one not playing has no block to cross-fade in, so its fade is dropped.
            if self.long_on { self.short.finish() } else { self.long.finish() }
            let ready = self.start_making(order[0])
                || (0..BANDS).any(|i| moves(values, i) && {
                    if !self.live[i] {
                        self.moves[i].finish();
                    }
                    self.start_making(Task::Move(i as u8))
                })
                || self.start_making(order[1]);
            if ready {
                match self.task {
                    Task::Move(i) => self.begin_move(values, i as usize),
                    _ => self.snapshot.take(values, self.rate),
                }
            }
            return;
        }
        let s = &self.snapshot;
        let done = match self.task {
            Task::Short => self.short.step(|c, w| s.response(c, w)),
            Task::Long => self.long.step(|c, w| s.response(c, w)),
            Task::Move(i) => self.moves[i as usize].step(|c, w| s.response(c, w) * s.part(w)),
            Task::None => true,
        };
        if done {
            self.task = Task::None;
        }
    }

    fn start_making(&mut self, task: Task) -> bool {
        let begun = match task {
            Task::Short => self.short.begin(),
            Task::Long => self.long.begin(),
            Task::Move(i) => self.moves[i as usize].begin(),
            Task::None => false,
        };
        if begun {
            self.task = task;
        }
        begun
    }

    fn begin_move(&mut self, values: &[f32; param::COUNT], i: usize) {
        self.snapshot.take_move(values, self.rate, i);
        for k in 0..BANDS {
            let v = &values[FIRST + k * STRIDE..FIRST + (k + 1) * STRIDE];
            self.overlap[k][i] = self.snapshot.part(centre(v, self.rate));
        }
    }

    /// Before each chunk of `frames`: which bands move, on which channels, and by how many dB now.
    pub fn follow(&mut self, moving: [bool; BANDS], channels: [[bool; 2]; BANDS], db: [f32; BANDS], frames: usize) {
        self.channels = channels;
        let gain = db.map(|x| libm::pow(10.0, x as f64 / 20.0) - 1.0);
        // The parts add where the bands should multiply. Where two overlap that is not the same, so
        // each amount is set to make the sum right at its own band's centre.
        let shares = |i: usize, j: usize| self.channels[i].iter().zip(&self.channels[j]).any(|(a, b)| *a && *b);
        let mut target = gain;
        let mut wanted = [0.0; BANDS];
        for i in (0..BANDS).filter(|&i| moving[i]) {
            let mut product = 1.0;
            for j in (0..BANDS).filter(|&j| moving[j] && (j == i || shares(i, j))) {
                product *= 1.0 + gain[j] * if i == j { 1.0 } else { self.overlap[i][j] };
            }
            wanted[i] = product - 1.0;
        }
        for _ in 0..SWEEPS {
            for i in (0..BANDS).filter(|&i| moving[i]) {
                let others: f64 = (0..BANDS).filter(|&j| j != i && moving[j] && shares(i, j)).map(|j| target[j] * self.overlap[i][j]).sum();
                target[i] = wanted[i] - others;
            }
        }
        for i in 0..BANDS {
            if moving[i] && !self.live[i] {
                self.moves[i].clear();
                self.amount[i] = 0.0;
            }
            self.live[i] = moving[i];
            self.slope[i] = if moving[i] { (target[i] - self.amount[i]) / frames as f64 } else { 0.0 };
        }
    }

    /// The key as it was when what is coming out now went in, so a band moves with its sound.
    #[inline]
    pub fn key(&mut self, key: [f64; 2]) -> [f64; 2] {
        let back = (self.now + DELAY - self.latency() as usize) % DELAY;
        core::array::from_fn(|c| {
            self.key[c][self.now] = key[c] as f32;
            self.key[c][back] as f64
        })
    }

    #[inline]
    pub fn process(&mut self, x: [f64; 2]) -> [f64; 2] {
        let wait = (self.latency() - Short::LATENCY) as usize;
        let back = (self.now + DELAY - wait) % DELAY;
        for i in 0..BANDS {
            self.amount[i] += self.slope[i];
        }
        let y = core::array::from_fn(|c| {
            self.held[c][self.now] = x[c] as f32;
            let mut y = if self.long_on { self.long.process(c, x[c] as f32) } else { self.short.process(c, x[c] as f32) } as f64;
            for i in 0..BANDS {
                if self.live[i] {
                    let part = self.moves[i].process(c, self.held[c][back]) as f64;
                    if self.channels[i][c] {
                        y += self.amount[i] * part;
                    }
                }
            }
            y
        });
        self.now = (self.now + 1) % DELAY;
        y
    }
}
