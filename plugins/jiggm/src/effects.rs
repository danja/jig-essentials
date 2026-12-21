// plugins/jiggm/src/effects.rs
//
// The two sends of General MIDI: a reverb (a Schroeder room: eight damped combs and four all-passes a
// side) and a chorus (two swinging delays). Both take a mono send and return stereo. Everything is
// sized for 192 kHz, so nothing depends on the host's rate except the lengths in use.

use jig_dsp::FractionalDelay;

const COMBS: usize = 8;
const COMB_MAX: usize = 4096;
const ALLPASS: usize = 4;
const ALLPASS_MAX: usize = 1536;
/// Freeverb's lengths at 44.1 kHz, and the right side's offset.
const COMB_LEN: [f64; COMBS] = [1116.0, 1188.0, 1277.0, 1356.0, 1422.0, 1491.0, 1557.0, 1617.0];
const ALLPASS_LEN: [f64; ALLPASS] = [556.0, 441.0, 341.0, 225.0];
const SPREAD: f64 = 23.0;

#[derive(Clone, Copy)]
struct Comb {
    line: [f32; COMB_MAX],
    at: usize,
    len: usize,
    low: f32,
}

#[derive(Clone, Copy)]
struct Allpass {
    line: [f32; ALLPASS_MAX],
    at: usize,
    len: usize,
}

#[derive(Clone, Copy)]
pub struct Reverb {
    comb: [[Comb; COMBS]; 2],
    allpass: [[Allpass; ALLPASS]; 2],
    feedback: f32,
    damp: f32,
}

impl Reverb {
    pub fn init(&mut self, rate: f64) {
        let scale = rate / 44100.0;
        for side in 0..2 {
            let extra = if side == 1 { SPREAD } else { 0.0 };
            for (i, c) in self.comb[side].iter_mut().enumerate() {
                c.len = (((COMB_LEN[i] + extra) * scale) as usize).clamp(8, COMB_MAX - 1);
                c.line = [0.0; COMB_MAX];
                c.at = 0;
                c.low = 0.0;
            }
            for (i, a) in self.allpass[side].iter_mut().enumerate() {
                a.len = (((ALLPASS_LEN[i] + extra) * scale) as usize).clamp(8, ALLPASS_MAX - 1);
                a.line = [0.0; ALLPASS_MAX];
                a.at = 0;
            }
        }
        // A medium room: about 1.8 s to fall 60 dB.
        self.feedback = 0.86;
        self.damp = 0.25;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> [f32; 2] {
        let mut out = [0.0f32; 2];
        let input = x * 0.015;
        for side in 0..2 {
            let mut sum = 0.0;
            for c in &mut self.comb[side] {
                let y = c.line[c.at];
                c.low = y * (1.0 - self.damp) + c.low * self.damp;
                c.line[c.at] = input + c.low * self.feedback;
                c.at += 1;
                if c.at >= c.len {
                    c.at = 0;
                }
                sum += y;
            }
            for a in &mut self.allpass[side] {
                let buffered = a.line[a.at];
                let y = buffered - sum;
                a.line[a.at] = sum + buffered * 0.5;
                a.at += 1;
                if a.at >= a.len {
                    a.at = 0;
                }
                sum = y;
            }
            out[side] = sum;
        }
        out
    }
}

pub struct Chorus {
    line: [FractionalDelay<4096>; 2],
    phase: f64,
    rate: f64,
}

impl Chorus {
    pub fn init(&mut self, rate: f64) {
        self.rate = rate;
        self.phase = 0.0;
        self.line[0].reset();
        self.line[1].reset();
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> [f32; 2] {
        self.phase += 0.7 / self.rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let mut out = [0.0f32; 2];
        for side in 0..2 {
            let p = self.phase + side as f64 * 0.5;
            let s = libm::sin(core::f64::consts::TAU * p);
            // 12 ms swinging by 3.5 ms: a chorus, not a flange.
            let delay = (self.rate * (0.012 + 0.0035 * s)) as f32;
            self.line[side].push(x);
            out[side] = self.line[side].read(delay);
        }
        out
    }
}
