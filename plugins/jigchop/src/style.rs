// plugins/jigchop/src/style.rs
//
// What plays at each sixteenth of the song. Every choice is a function of the
// seed, the bar and the step and of nothing before them, so a loop, a jump and
// an offline render agree.

use crate::kit::{Kit, GHOST, HAT, KICK, SNARE};
use crate::pattern::{Pattern, What};
use jig_dsp::random::{below, chance, hash};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    pub slice: usize,
    pub repeats: u8,
    pub velocity: f64,
    pub reverse: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Rest,
    Stop,
    Hit(Hit),
}

/// `Style::backbeat`; 0 is as the break has it.
pub const TWO_AND_FOUR: usize = 1;
pub const HALF_TIME: usize = 2;
pub const JUNGLE: usize = 3;
pub const FREE: usize = 4;

/// The main snares of Jungle, bar by bar: on the beat, then pushed off it.
const PUSHED: [&[i64]; 4] = [&[4, 12], &[4, 14], &[4, 12, 15], &[3, 7, 11]];
/// How often each sixteenth of a fill is struck.
const FILLS: [[u8; 4]; 4] = [[2, 2, 3, 4], [1, 2, 4, 8], [2, 1, 3, 6], [1, 1, 4, 4]];
const STUTTERS: [u8; 6] = [2, 2, 3, 4, 6, 8];
const FILL_STEPS: i64 = 4;

/// Valid as zeros, though it plays little.
#[derive(Clone, Copy, Default)]
pub struct Style {
    pub backbeat: usize,
    /// 0 to 1, as the rest of these.
    pub density: f64,
    pub shuffle: f64,
    pub stutter: f64,
    pub gaps: f64,
    pub reverse: f64,
    /// Bars, 0 for none.
    pub fill: i64,
    /// Bars, 0 for never.
    pub repeat: i64,
    pub seed: u32,
}

impl Style {
    fn snare_here(&self, bar: i64, step: i64) -> bool {
        match self.backbeat {
            // Counted from the start of the bar, so a bar of three has one on 2.
            TWO_AND_FOUR => step % 8 == 4,
            HALF_TIME => step == 8,
            JUNGLE => PUSHED[bar.rem_euclid(4) as usize].contains(&step),
            _ => false,
        }
    }

    pub fn step(&self, kit: &Kit, bar: i64, step: i64, per_bar: i64) -> Step {
        let phrase = if self.repeat > 0 { bar.rem_euclid(self.repeat) } else { bar };
        let at = (phrase * 64 + step) as u32;
        let r = |salt: u32| chance(self.seed, at, salt);
        let h = |salt: u32| hash(self.seed, at, salt);

        if self.fill > 0 && (bar + 1).rem_euclid(self.fill) == 0 && step >= per_bar - FILL_STEPS {
            let which = FILLS[below(hash(self.seed, phrase as u32, 90), FILLS.len() as u32) as usize];
            let i = (step - (per_bar - FILL_STEPS)).max(0) as usize;
            let kind = if i < 3 && r(91) < 0.25 { GHOST } else { SNARE };
            return match kit.pick(kind, h(92)) {
                Some((slice, quieter)) => Step::Hit(Hit { slice, repeats: which[i.min(3)], velocity: quieter, reverse: false }),
                None => Step::Rest,
            };
        }

        // Where the break has a hit here, in this bar of it, and what the backbeat makes of that.
        let played = if step < 16 { kit.at(phrase * 16 + step) } else { None };
        let kind_of = |k: usize| kit.kind[k];
        let was_snare = played.is_some_and(|k| kind_of(k) == SNARE);
        let placed = matches!(self.backbeat, TWO_AND_FOUR | HALF_TIME | JUNGLE);
        let snare = if placed { self.snare_here(phrase, step) } else { was_snare };
        let anchor = self.backbeat != FREE && (snare || step == 0);
        let mut hit = if placed && snare && !was_snare {
            kit.pick(SNARE, h(1))
        } else if placed && was_snare && !snare {
            None
        } else {
            played.map(|k| (k, 1.0))
        };
        if hit.is_none() && step == 0 && self.backbeat != FREE {
            hit = kit.pick(KICK, h(2));
        }

        if let Some((k, _)) = hit {
            let weight = if anchor {
                1.0
            } else {
                let plain = match kind_of(k) { KICK => 0.7, SNARE => 0.75, GHOST => 0.4, _ => 0.35 };
                plain + 0.3 * (r(3) - 0.5)
            };
            if weight < 1.0 - 2.0 * self.density {
                hit = None;
            }
        }
        if hit.is_none() && r(4) < (2.0 * self.density - 1.0) * 0.85 {
            let x = r(5);
            // A kick on an odd sixteenth trips over what comes next.
            let kind = if x < 0.5 { GHOST } else if x < 0.75 || step % 2 == 1 { HAT } else { KICK };
            hit = kit.pick(kind, h(6)).map(|(k, v)| (k, v * (0.45 + 0.4 * r(7))));
        }
        if let Some((k, velocity)) = hit {
            if r(8) < self.shuffle {
                let x = r(9);
                let kind = if anchor || x < 0.45 { kind_of(k) } else if x < 0.7 { GHOST } else if x < 0.9 { KICK } else { HAT };
                if let Some((other, v)) = kit.pick(kind, h(10)) {
                    hit = Some((other, velocity * v));
                }
            }
        }
        if !anchor && r(11) < 0.7 * self.gaps {
            return Step::Stop;
        }
        let Some((slice, velocity)) = hit else { return Step::Rest };
        let late_in_bar = step as f64 / per_bar.max(1) as f64;
        let repeats = if r(12) < self.stutter * (0.2 + 0.8 * late_in_bar) {
            // The backbeat is kept to a flam or a short roll, so that it is still one.
            STUTTERS[below(h(13), if anchor { 3 } else { STUTTERS.len() as u32 }) as usize]
        } else {
            1
        };
        Step::Hit(Hit { slice, repeats, velocity, reverse: !anchor && r(14) < 0.8 * self.reverse })
    }
}

/// What the music is made from. It changes at a bar line, so a change of several
/// controls, or of the text, never lands in the middle of one.
#[derive(Clone, Copy)]
pub struct Score {
    pub source: usize,
    pub style: Style,
    pub pattern: Pattern,
}

/// The written pattern's step, with a kind made into a slice.
pub fn written(pattern: &Pattern, kit: &Kit, seed: u32, step: i64) -> Step {
    let Some((w, place)) = pattern.at(step) else { return Step::Rest };
    let found = match w.what {
        What::Rest => return Step::Rest,
        What::Stop => return Step::Stop,
        What::Slice(k) => ((k as usize) < kit.cut.count()).then_some((k as usize, 1.0)),
        What::Kind(kind, Some(n)) => kit.nth(kind, n as usize).map(|k| (k, 1.0)),
        What::Kind(kind, None) => kit.pick(kind, hash(seed, place, 20)),
    };
    match found {
        Some((slice, v)) => Step::Hit(Hit { slice, repeats: w.repeats, velocity: v * w.velocity as f64, reverse: w.reverse }),
        // Another break may have fewer slices.
        None => Step::Rest,
    }
}
