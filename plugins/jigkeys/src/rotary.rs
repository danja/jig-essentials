// plugins/jigkeys/src/rotary.rs
//
// A rotating speaker: the sound is split at 800 Hz into a horn and a drum, each turning at its
// own speed with its own inertia. For each of two microphones (a quarter turn apart) a turning
// source moves toward and away (a Doppler shift, from a delay that swings) and faces and turns
// away (an amplitude swing).

use jig_dsp::{Crossover, FractionalDelay};

/// Hertz of the horn and the drum, slow and fast; and the seconds each takes to get most of the way.
const HORN: [f64; 2] = [0.8, 6.7];
const DRUM: [f64; 2] = [0.67, 5.8];
const HORN_INERTIA: f64 = 0.7;
const DRUM_INERTIA: f64 = 2.5;
const SPLIT: f64 = 800.0;
/// The most the delay swings, in seconds, and how deep the amplitude swing is.
const HORN_SWING: f64 = 0.00035;
const DRUM_SWING: f64 = 0.0004;
const HORN_AM: f64 = 0.45;
const DRUM_AM: f64 = 0.3;

pub struct Rotary {
    rate: f64,
    split: Crossover,
    horn: FractionalDelay<1024>,
    drum: FractionalDelay<1024>,
    horn_hz: f64,
    drum_hz: f64,
    horn_phase: f64,
    drum_phase: f64,
    horn_k: f64,
    drum_k: f64,
    /// 0 for dry, 1 for through the speaker; moves in 30 ms so switching it does not click.
    wet: f64,
    wet_k: f64,
}

impl Rotary {
    pub fn init(&mut self, rate: f64) {
        self.rate = rate;
        self.split.set(rate, 2, [SPLIT, 0.0, 0.0]);
        self.split.reset();
        self.horn.reset();
        self.drum.reset();
        self.horn_k = 1.0 - libm::exp(-1.0 / (HORN_INERTIA * rate));
        self.drum_k = 1.0 - libm::exp(-1.0 / (DRUM_INERTIA * rate));
        self.wet_k = 1.0 - libm::exp(-1.0 / (0.03 * rate));
        self.horn_hz = HORN[0];
        self.drum_hz = DRUM[0];
        self.horn_phase = 0.0;
        self.drum_phase = 0.25;
    }

    /// `mode` 0 is off, 1 slow, 2 fast.
    pub fn set_mode(&mut self, mode: usize) -> (f64, f64) {
        match mode {
            2 => (HORN[1], DRUM[1]),
            _ => (HORN[0], DRUM[0]),
        }
    }

    pub fn horn_hz(&self) -> f64 {
        self.horn_hz
    }

    pub fn drum_hz(&self) -> f64 {
        self.drum_hz
    }

    #[inline]
    pub fn process(&mut self, x: [f64; 2], mode: usize) -> [f64; 2] {
        let (horn_target, drum_target) = self.set_mode(mode);
        self.horn_hz += (horn_target - self.horn_hz) * self.horn_k;
        self.drum_hz += (drum_target - self.drum_hz) * self.drum_k;
        self.horn_phase += self.horn_hz / self.rate;
        self.drum_phase += self.drum_hz / self.rate;
        if self.horn_phase >= 1.0 {
            self.horn_phase -= 1.0;
        }
        if self.drum_phase >= 1.0 {
            self.drum_phase -= 1.0;
        }
        self.wet += ((if mode == 0 { 0.0 } else { 1.0 }) - self.wet) * self.wet_k;
        let mono = 0.5 * (x[0] + x[1]);
        let bands = self.split.process(mono);
        // The crossover's bands add to the input (an all-pass sum); the drum is the low one.
        self.drum.push(bands[0] as f32);
        self.horn.push(bands[1] as f32);
        let mut out = [0.0; 2];
        for (m, o) in out.iter_mut().enumerate() {
            let quarter = if m == 0 { 0.0 } else { 0.25 };
            let tap = |hz_phase: f64, swing: f64, am: f64, line: &FractionalDelay<1024>| {
                let a = core::f64::consts::TAU * (hz_phase + quarter);
                let delay = (swing * self.rate * (1.0 + libm::sin(a)) + 2.0) as f32;
                line.read(delay) as f64 * (1.0 - am + am * libm::cos(a)) * 0.9
            };
            *o = tap(self.horn_phase, HORN_SWING, HORN_AM, &self.horn) + tap(self.drum_phase, DRUM_SWING, DRUM_AM, &self.drum);
        }
        [x[0] + (out[0] - x[0]) * self.wet, x[1] + (out[1] - x[1]) * self.wet]
    }
}
