// plugins/jigskream/src/mouth.rs
//
// Where the mouth is: one movement from From to To and back, in tempo, that
// either starts again with each note or is read from the song's position. Both
// channels share it.

use jig_dsp::plugin::Transport;
use jig_dsp::random;

/// One movement in beats (quarter notes), in the order of the Talk length choices.
pub const BEATS: [f64; 10] = [4.0, 2.0, 1.5, 1.0, 0.75, 2.0 / 3.0, 0.5, 1.0 / 3.0, 0.25, 0.125];
const DEFAULT_BEATS_PER_SECOND: f64 = 2.0;
/// A jump in the movement is a fast consonant and not a click.
const GLIDE_SECONDS: f64 = 0.004;
/// Quieter than this is no note.
const FLOOR: f64 = 0.003;
/// A note is a rise of this much over the recent level, at most this often.
const RISE: f64 = 1.8;
const REST_SECONDS: f64 = 0.08;

/// How far from From (0) to To (1) a movement is at `phase`, 0 to 1. ui/curves.js draws it (`talkValue`).
pub fn travel(shape: usize, phase: f64, cycle: i64) -> f64 {
    match shape {
        0 => 0.5 - 0.5 * libm::cos(2.0 * core::f64::consts::PI * phase),
        1 => phase,
        2 => 1.0 - phase,
        3 => {
            if phase < 0.15 {
                phase / 0.15
            } else {
                let left = 1.0 - (phase - 0.15) / 0.85;
                left * left
            }
        }
        4 => {
            if phase < 0.5 { 1.0 } else { 0.0 }
        }
        _ => random::chance(0x5c7ea3, cycle as u32, 0),
    }
}

/// Valid as zeros.
pub struct Mouth {
    pub from: f64,
    pub to: f64,
    pub length: usize,
    pub shape: usize,
    pub on_song: bool,
    /// A MIDI note has arrived since the last tick.
    pub note: bool,
    phase: f64,
    cycle: i64,
    position: f64,
    started: bool,
    /// The loudest input since the last tick, and that followed fast and slowly.
    loudest: f64,
    fast: f64,
    slow: f64,
    since_note: f64,
}

impl Mouth {
    pub fn init(&mut self) {
        self.since_note = REST_SECONDS;
    }

    #[inline]
    pub fn hear(&mut self, level: f64) {
        if level > self.loudest {
            self.loudest = level;
        }
    }

    pub fn position(&self) -> f64 {
        self.position
    }

    /// Move on `frames`, to the frame `n` of the block that `transport` is for.
    pub fn advance(&mut self, frames: usize, n: usize, rate: f64, transport: &Transport) -> f64 {
        let seconds = frames as f64 / rate;
        let decay = |time: f64| libm::exp(-seconds / time);

        self.fast = self.loudest.max(self.fast * decay(0.030));
        self.loudest = 0.0;
        self.since_note += seconds;
        let heard = self.fast > FLOOR && self.fast > RISE * self.slow && self.since_note > REST_SECONDS;
        if heard {
            self.since_note = 0.0;
        }
        self.slow += (self.fast - self.slow) * (1.0 - decay(0.040));

        let period = BEATS[self.length.min(BEATS.len() - 1)];
        if self.on_song && transport.playing {
            let at = (transport.beat + n as f64 * transport.beats_per_frame) / period;
            let whole = libm::floor(at);
            self.cycle = whole as i64;
            self.phase = at - whole;
        } else if !self.on_song && (heard || self.note) {
            self.phase = 0.0;
            self.cycle = self.cycle.wrapping_add(1);
        } else {
            let beats_per_second = if transport.beats_per_frame > 0.0 { transport.beats_per_frame * rate } else { DEFAULT_BEATS_PER_SECOND };
            self.phase += seconds * beats_per_second / period;
            if self.phase >= 1.0 {
                let whole = libm::floor(self.phase);
                self.phase -= whole;
                self.cycle = self.cycle.wrapping_add(1);
            }
        }
        self.note = false;

        let target = self.from + (self.to - self.from) * travel(self.shape, self.phase, self.cycle);
        self.position = if self.started { target + (self.position - target) * decay(GLIDE_SECONDS) } else { target };
        self.started = true;
        self.position
    }
}
