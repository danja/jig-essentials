// plugins/jigchop/src/kit.rs
//
// What is known of a break: where it is cut, what each slice is, and where each
// fell in the bar. It is worked out from the loudness and colour of 2.7 ms
// hops, kept from when the file was loaded, so changing how the break is cut
// does not read the whole of it again on the audio thread.

use jig_dsp::random::below;
use jig_dsp::slice::{hop, hop_db, Cut};

pub const MAX_SLICES: usize = 40;
/// Sixteenths in the longest break, eight bars.
pub const MAX_STEPS: usize = 128;

pub const KICK: u8 = 0;
pub const SNARE: u8 = 1;
pub const GHOST: u8 = 2;
pub const HAT: u8 = 3;
pub const KINDS: u8 = 4;

/// The energy of one hop: all of it, below 130 Hz and above 5 kHz, as mean squares.
#[derive(Clone, Copy, Default)]
pub struct Hop {
    pub all: f32,
    pub low: f32,
    pub high: f32,
}

/// How much of a slice says what it is, in seconds.
const LISTEN: f64 = 0.05;
/// More of the energy than this below 130 Hz is a kick.
const KICK_LOW: f64 = 0.35;
/// More than this above 5 kHz is a hat or a cymbal.
const HAT_HIGH: f64 = 0.45;
/// A snare this far below the loudest is a ghost note, in dB.
const GHOST_DB: f64 = 4.0;
/// A slice this far below the one before it, and of its colour, is only its tail, in dB.
const TAIL_DB: f64 = 12.0;
/// The drum itself is heard from the first hop within this much of the loudest, in dB.
const ONSET_DB: f64 = 12.0;

/// Valid as zeros: no break.
pub struct Kit {
    pub cut: Cut<MAX_SLICES>,
    pub kind: [u8; MAX_SLICES],
    /// The loudness of the start of each slice, in dB.
    level: [f64; MAX_SLICES],
    /// Frames from where each slice begins to where its drum is heard. A brush or a rattle can
    /// come first, and it is the drum that has to be in time.
    pub lead: [f64; MAX_SLICES],
    /// The break's length in sixteenths; 0 without one.
    pub steps: usize,
    /// The slice that fell on each step, plus one; 0 is none.
    on: [u8; MAX_STEPS],
    /// How late each step was played, in steps.
    late: [f32; MAX_STEPS],
}

impl Kit {
    /// The slice the break itself has at `step` of it.
    pub fn at(&self, step: i64) -> Option<usize> {
        if self.steps == 0 {
            return None;
        }
        let s = self.on[step.rem_euclid(self.steps as i64) as usize];
        if s > 0 { Some(s as usize - 1) } else { None }
    }

    pub fn late(&self, step: i64) -> f64 {
        if self.steps == 0 { 0.0 } else { self.late[step.rem_euclid(self.steps as i64) as usize] as f64 }
    }

    fn count(&self, kind: u8) -> usize {
        self.kind[..self.cut.count()].iter().filter(|&&k| k == kind).count()
    }

    /// The `n`th slice of a kind, from 0, if there are so many.
    pub fn nth(&self, kind: u8, n: usize) -> Option<usize> {
        (0..self.cut.count()).filter(|&k| self.kind[k] == kind).nth(n)
    }

    /// A slice of `kind` chosen by `h`, or of the nearest kind the break has, and how much quieter to play that.
    pub fn pick(&self, kind: u8, h: u32) -> Option<(usize, f64)> {
        let others: [(u8, f64); 4] = match kind {
            KICK => [(KICK, 1.0), (SNARE, 0.8), (GHOST, 1.0), (HAT, 1.0)],
            SNARE => [(SNARE, 1.0), (GHOST, 1.0), (HAT, 1.0), (KICK, 1.0)],
            GHOST => [(GHOST, 1.0), (SNARE, 0.35), (HAT, 0.7), (KICK, 0.3)],
            _ => [(HAT, 1.0), (GHOST, 0.8), (SNARE, 0.25), (KICK, 0.25)],
        };
        for (kind, quieter) in others {
            let count = self.count(kind);
            if count > 0 {
                return self.nth(kind, below(h, count as u32) as usize).map(|k| (k, quieter));
            }
        }
        None
    }

    /// The loudness and colour of slice `k`: dB, and the shares below 130 Hz and above 5 kHz; and its lead.
    fn hear(&self, k: usize, hops: &[Hop], frames: usize, rate: f64) -> (f64, f64, f64, f64) {
        let (from, to) = (self.cut.start(k), self.cut.end(k, frames));
        let hop = hop(rate);
        let first = from / hop;
        let last = (to.min(from + (LISTEN * rate) as usize) / hop).max(first + 1).min(hops.len());
        let (mut all, mut low, mut high, mut top) = (1.0e-12, 0.0, 0.0, 0.0f64);
        let heard = &hops[first.min(last)..last];
        for h in heard {
            all += h.all as f64;
            low += h.low as f64;
            high += h.high as f64;
            top = top.max(h.all as f64);
        }
        let onset = heard.iter().position(|h| hop_db(h.all as f64) >= hop_db(top) - ONSET_DB).unwrap_or(0);
        // The cut is in the first hop, so an attack in the second is at the cut.
        let lead = if onset < 2 { 0.0 } else { ((first + onset) * hop - from) as f64 };
        // Of the whole of what was heard, since the loudest hop depends on where the hops fall.
        (hop_db(all / heard.len().max(1) as f64), low / all, high / all, lead)
    }

    /// Cut the break and say what each piece is. `sample` reads it as mono.
    pub fn slice(&mut self, grid: Option<usize>, sensitivity: f64, hops: &[Hop], frames: usize, rate: f64, sample: impl Fn(usize) -> f32) {
        match grid {
            Some(n) => self.cut.grid(0, frames, if frames == 0 { 0 } else { n }),
            None => self.cut.transients_from(0, frames, sensitivity, hop(rate), |h| hops.get(h).map_or(-120.0, |h| hop_db(h.all as f64)), sample),
        }
        self.name(None, hops, frames, rate);
        if grid.is_none() {
            // The ring of a kick can look like another attack. Played as a slice of its own it is a thud.
            let mut k = 1;
            while k < self.cut.count() {
                let drum = |kind: u8| if kind == GHOST { SNARE } else { kind };
                if self.level[k] < self.level[k - 1] - TAIL_DB && drum(self.kind[k]) == drum(self.kind[k - 1]) {
                    self.cut.remove(k);
                    self.level.copy_within(k + 1.., k);
                    self.lead.copy_within(k + 1.., k);
                    self.kind.copy_within(k + 1.., k);
                } else {
                    k += 1;
                }
            }
        }
    }

    /// Say what the slices are, all of them or only one.
    pub fn name(&mut self, only: Option<usize>, hops: &[Hop], frames: usize, rate: f64) {
        let count = self.cut.count();
        let mut colour = [(0.0, 0.0); MAX_SLICES];
        for k in 0..count {
            let (level, low, high, lead) = self.hear(k, hops, frames, rate);
            self.level[k] = level;
            self.lead[k] = lead;
            colour[k] = (low, high);
        }
        let is_snare = |k: usize| colour[k].0 < KICK_LOW && colour[k].1 < HAT_HIGH;
        let loudest = (0..count).filter(|&k| is_snare(k)).map(|k| self.level[k]).fold(-120.0, f64::max);
        for k in 0..count {
            if only.map_or(true, |o| o == k) {
                self.kind[k] = if colour[k].0 >= KICK_LOW {
                    KICK
                } else if colour[k].1 >= HAT_HIGH {
                    HAT
                } else if self.level[k] < loudest - GHOST_DB {
                    GHOST
                } else {
                    SNARE
                };
            }
        }
    }

    /// Find which step of the bar each slice fell on. `steps` is the break's length in sixteenths, or None to work it out.
    pub fn place(&mut self, steps: Option<usize>, frames: usize, rate: f64) {
        self.on = [0; MAX_STEPS];
        self.late = [0.0; MAX_STEPS];
        self.steps = if frames == 0 { 0 } else { steps.unwrap_or_else(|| guess(frames as f64 / rate)) };
        if self.steps == 0 {
            return;
        }
        let step = frames as f64 / self.steps as f64;
        let mut heard = [false; MAX_STEPS];
        for k in 0..self.cut.count() {
            let at = (self.cut.start(k) as f64 + self.lead[k]) / step;
            let s = libm::round(at) as usize;
            // A hit just before the end belongs to the next time round, early.
            let (i, late) = (s % self.steps, at - s as f64);
            let louder = match self.on[i] {
                0 => true,
                other => self.level[k] > self.level[other as usize - 1],
            };
            if louder {
                self.on[i] = k as u8 + 1;
                self.late[i] = late as f32;
                heard[i] = true;
            }
        }
        // Steps with no hit take the usual lateness of their kind: the first, second, third or fourth of a beat.
        for part in 0..4 {
            let of_part = || (part..self.steps).step_by(4);
            let hits = of_part().filter(|&i| heard[i]).count().max(1);
            let mean = of_part().filter(|&i| heard[i]).map(|i| self.late[i]).sum::<f32>() / hits as f32;
            for i in (part..self.steps).step_by(4) {
                if !heard[i] {
                    self.late[i] = mean;
                }
            }
        }
    }
}

/// The length in sixteenths, a half bar to eight bars, that makes `seconds` nearest to 80 to 160 BPM.
fn guess(seconds: f64) -> usize {
    let mut steps = 8;
    while steps < MAX_STEPS && steps as f64 * 15.0 / seconds < 80.0 {
        steps *= 2;
    }
    steps
}
