// plugins/jigdrum/src/engine.rs
//
// The drums of the General MIDI map, and the one voice that plays any of them. A drum is a
// `Spec` (its kind, pitch, length, group and place on the stage); a `Voice` is made from one.
// Everything is synthesised from sines, band-limited squares and noise, with envelopes that
// are products of one multiplier per sample. A voice starts from zero state, so a given
// note and velocity always makes the same sound.

use jig_dsp::osc::{self, Noise, Osc};
use jig_dsp::Svf;

pub const GROUPS: usize = 7;
pub const KICK: usize = 0;
pub const SNARE: usize = 1;
pub const HAT: usize = 2;
pub const OPEN: usize = 3;
pub const TOMS: usize = 4;
pub const CYM: usize = 5;
pub const PERC: usize = 6;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Kick,
    Snare,
    Hat,
    Tom,
    Cymbal,
    Ride,
    Clap,
    Rim,
    Metal,
    Membrane,
    Shaker,
    Wood,
    Whistle,
}

#[derive(Clone, Copy)]
pub struct Spec {
    pub kind: Kind,
    /// Pitch, or the band's centre, in Hz.
    pub hz: f64,
    pub hz2: f64,
    /// Seconds to fall by 60 dB, in the Acoustic kit.
    pub decay: f64,
    pub group: usize,
    /// -1 (left) to 1 (right).
    pub pan: f64,
}

const fn spec(kind: Kind, hz: f64, hz2: f64, decay: f64, group: usize, pan: f64) -> Spec {
    Spec { kind, hz, hz2, decay, group, pan }
}

/// The drum on a General MIDI note (35 to 81), if there is one.
pub fn drum(note: u8) -> Option<Spec> {
    use Kind::*;
    Some(match note {
        35 => spec(Kick, 50.0, 0.0, 0.45, KICK, 0.0),
        36 => spec(Kick, 56.0, 0.0, 0.4, KICK, 0.0),
        37 => spec(Rim, 1750.0, 0.0, 0.03, PERC, -0.15),
        38 => spec(Snare, 190.0, 0.0, 0.22, SNARE, 0.0),
        39 => spec(Clap, 1200.0, 0.0, 0.3, PERC, 0.1),
        40 => spec(Snare, 215.0, 0.0, 0.2, SNARE, 0.0),
        41 => spec(Tom, 82.0, 0.0, 0.5, TOMS, -0.5),
        42 => spec(Hat, 0.0, 0.0, 0.05, HAT, 0.3),
        43 => spec(Tom, 100.0, 0.0, 0.45, TOMS, -0.35),
        44 => spec(Hat, 0.0, 0.0, 0.07, HAT, 0.3),
        45 => spec(Tom, 125.0, 0.0, 0.4, TOMS, -0.15),
        46 => spec(Hat, 0.0, 0.0, 0.5, OPEN, 0.3),
        47 => spec(Tom, 150.0, 0.0, 0.38, TOMS, 0.1),
        48 => spec(Tom, 180.0, 0.0, 0.34, TOMS, 0.3),
        49 => spec(Cymbal, 1.0, 0.0, 1.8, CYM, -0.4),
        50 => spec(Tom, 215.0, 0.0, 0.3, TOMS, 0.5),
        51 => spec(Ride, 1.0, 0.0, 1.3, CYM, 0.4),
        52 => spec(Cymbal, 0.8, 0.0, 1.1, CYM, 0.45),
        53 => spec(Ride, 1.5, 0.0, 0.6, CYM, 0.4),
        54 => spec(Shaker, 7500.0, 0.0, 0.25, PERC, 0.35),
        55 => spec(Cymbal, 1.3, 0.0, 0.7, CYM, -0.5),
        56 => spec(Metal, 540.0, 800.0, 0.16, PERC, -0.3),
        57 => spec(Cymbal, 1.1, 0.0, 1.5, CYM, 0.5),
        58 => spec(Shaker, 3500.0, 0.0, 0.7, PERC, 0.2),
        59 => spec(Ride, 1.05, 0.0, 1.1, CYM, 0.3),
        60 => spec(Membrane, 420.0, 0.0, 0.14, TOMS, 0.4),
        61 => spec(Membrane, 320.0, 0.0, 0.16, TOMS, 0.25),
        62 => spec(Membrane, 310.0, 0.0, 0.09, TOMS, -0.2),
        63 => spec(Membrane, 300.0, 0.0, 0.3, TOMS, -0.3),
        64 => spec(Membrane, 215.0, 0.0, 0.34, TOMS, -0.4),
        65 => spec(Membrane, 480.0, 0.0, 0.2, TOMS, 0.45),
        66 => spec(Membrane, 360.0, 0.0, 0.24, TOMS, 0.3),
        67 => spec(Metal, 900.0, 1350.0, 0.3, PERC, 0.4),
        68 => spec(Metal, 600.0, 900.0, 0.35, PERC, 0.3),
        69 => spec(Shaker, 6000.0, 0.0, 0.08, PERC, -0.3),
        70 => spec(Shaker, 5000.0, 0.0, 0.06, PERC, -0.4),
        71 => spec(Whistle, 2600.0, 0.0, 0.12, PERC, 0.0),
        72 => spec(Whistle, 2600.0, 0.0, 0.5, PERC, 0.0),
        73 => spec(Shaker, 3000.0, 0.0, 0.09, PERC, 0.3),
        74 => spec(Shaker, 3000.0, 0.0, 0.3, PERC, 0.3),
        75 => spec(Wood, 2500.0, 0.0, 0.07, PERC, -0.1),
        76 => spec(Wood, 1900.0, 0.0, 0.09, PERC, 0.15),
        77 => spec(Wood, 1300.0, 0.0, 0.11, PERC, -0.15),
        78 => spec(Whistle, 400.0, 0.0, 0.15, PERC, 0.0),
        79 => spec(Whistle, 300.0, 0.0, 0.3, PERC, 0.0),
        80 => spec(Metal, 3300.0, 5100.0, 0.08, PERC, 0.2),
        81 => spec(Metal, 3300.0, 5100.0, 0.9, PERC, 0.2),
        _ => return None,
    })
}

/// What a kit changes: multipliers on pitch and decay, and the amounts of click, sweep and noise.
#[derive(Clone, Copy)]
pub struct Kit {
    pub kick_pitch: f64,
    pub kick_decay: f64,
    pub sweep: f64,
    pub click: f64,
    pub snare_noise: f64,
    pub snare_decay: f64,
    pub hat_cut: f64,
    pub hat_decay: f64,
    pub tom_pitch: f64,
    pub tom_decay: f64,
    pub cymbal_decay: f64,
    pub softness: f64,
}

/// Acoustic, Electronic, 808, 909, Brushes.
pub const KITS: [Kit; 5] = [
    Kit { kick_pitch: 1.0, kick_decay: 1.0, sweep: 1.2, click: 0.35, snare_noise: 0.8, snare_decay: 1.0, hat_cut: 7000.0, hat_decay: 1.0, tom_pitch: 1.0, tom_decay: 1.0, cymbal_decay: 1.0, softness: 0.0 },
    Kit { kick_pitch: 0.9, kick_decay: 0.7, sweep: 3.0, click: 0.6, snare_noise: 1.0, snare_decay: 0.8, hat_cut: 8500.0, hat_decay: 0.7, tom_pitch: 0.9, tom_decay: 0.9, cymbal_decay: 0.7, softness: 0.0 },
    Kit { kick_pitch: 0.75, kick_decay: 2.2, sweep: 1.0, click: 0.05, snare_noise: 0.55, snare_decay: 1.1, hat_cut: 9000.0, hat_decay: 0.8, tom_pitch: 0.8, tom_decay: 1.8, cymbal_decay: 1.1, softness: 0.0 },
    Kit { kick_pitch: 1.1, kick_decay: 0.6, sweep: 3.5, click: 0.9, snare_noise: 1.25, snare_decay: 0.85, hat_cut: 7500.0, hat_decay: 1.0, tom_pitch: 1.1, tom_decay: 0.8, cymbal_decay: 1.3, softness: 0.0 },
    Kit { kick_pitch: 1.1, kick_decay: 0.6, sweep: 0.4, click: 0.1, snare_noise: 1.6, snare_decay: 1.8, hat_cut: 5500.0, hat_decay: 1.8, tom_pitch: 1.0, tom_decay: 0.8, cymbal_decay: 0.9, softness: 1.0 },
];

/// The six square waves of a metallic voice, in Hz (the 808's).
const METAL: [f64; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];
const TAU: f64 = core::f64::consts::TAU;

/// The multiplier per sample for a fall of 60 dB in `seconds`.
fn fall(rate: f64, seconds: f64) -> f64 {
    libm::exp(-6.907755 / (seconds.max(0.001) * rate))
}

fn semitones(x: f64) -> f64 {
    libm::exp(x * (core::f64::consts::LN_2 / 12.0))
}

#[derive(Clone, Copy)]
pub struct Voice {
    pub kind: Kind,
    pub active: bool,
    /// Samples since the start.
    age: u32,
    amp: f64,
    amp_k: f64,
    aux: f64,
    aux_k: f64,
    sweep: f64,
    sweep_k: f64,
    click: f64,
    click_k: f64,
    hz: f64,
    hz2: f64,
    phase: [f64; 2],
    osc: [Osc; 6],
    inc: [f64; 6],
    band: Svf,
    high: Svf,
    noise: Noise,
    body: f64,
    noise_gain: f64,
    gain: f64,
    pub pan: f64,
    /// Set by a choke: the amplitude falls fast, whatever the drum was doing.
    choke_k: f64,
    pub group: usize,
    pub note: u8,
}

impl Voice {
    /// How loud the drum is now, about 0 to 1, for a picture.
    pub fn loudness(&self) -> f32 {
        if self.active { (self.amp * self.gain * 2.0).min(1.0) as f32 } else { 0.0 }
    }

    pub fn choke(&mut self, rate: f64) {
        self.choke_k = fall(rate, 0.012);
    }

    /// Start `spec` at `rate`, with the group's tune (semitones), decay (a factor), tone (-1 to 1) and level
    /// (a gain), the note's velocity (0 to 1) and the kit.
    #[allow(clippy::too_many_arguments)]
    pub fn start(&mut self, rate: f64, note: u8, s: &Spec, kit: &Kit, tune: f64, decay: f64, tone: f64, level: f64, velocity: f64) {
        *self = Voice { active: true, note, kind: s.kind, group: s.group, pan: s.pan, choke_k: 1.0, ..*self };
        self.age = 0;
        self.noise.seed(0x9e37_79b9 ^ (note as u32).wrapping_mul(2_654_435_761));
        for p in &mut self.phase {
            *p = 0.0;
        }
        self.phase[1] = 0.0;
        let pitch = semitones(tune);
        // The velocity curve: a quarter of the way is about a third of the level.
        self.gain = level * (0.15 + 0.85 * velocity * libm::sqrt(velocity));
        self.noise_gain = 1.0;
        self.body = 1.0;
        self.sweep = 0.0;
        self.sweep_k = 1.0;
        self.click = 0.0;
        self.click_k = 1.0;
        self.aux = 1.0;
        self.aux_k = 1.0;
        let fl = |hz: f64| hz.clamp(20.0, rate * 0.45);
        let set_band = |v: &mut Voice, hz: f64, q: f64| v.band.set(libm::tan(core::f64::consts::PI * fl(hz) / rate), 0.5 / q);
        let set_high = |v: &mut Voice, hz: f64| v.high.set(libm::tan(core::f64::consts::PI * fl(hz) / rate), 0.707);
        self.band.reset();
        self.high.reset();
        let dec = |seconds: f64| fall(rate, seconds * decay);
        match s.kind {
            Kind::Kick => {
                self.hz = s.hz * kit.kick_pitch * pitch;
                self.amp_k = dec(s.decay * kit.kick_decay);
                self.sweep = kit.sweep * (1.0 + 0.5 * tone);
                self.sweep_k = fall(rate, 0.1);
                self.click = kit.click * (1.0 + tone).max(0.0);
                self.click_k = fall(rate, 0.006);
                set_high(self, 2500.0);
            }
            Kind::Snare => {
                self.hz = s.hz * pitch;
                self.hz2 = self.hz * 1.76;
                self.amp_k = dec(s.decay * kit.snare_decay);
                self.aux_k = dec(s.decay * 0.4);
                self.noise_gain = kit.snare_noise * (1.0 + 0.6 * tone);
                self.body = (1.0 - 0.5 * kit.softness) * (1.0 - 0.3 * tone);
                self.sweep = 0.15;
                self.sweep_k = fall(rate, 0.04);
                set_high(self, 1400.0 * (1.0 + 0.5 * tone));
                set_band(self, 5000.0, 0.5);
            }
            Kind::Hat | Kind::Cymbal | Kind::Ride => {
                let scale = if s.kind == Kind::Hat { 1.0 } else { s.hz } * pitch;
                for k in 0..6 {
                    self.osc[k].set_phase(k as f64 * 0.137);
                    self.inc[k] = METAL[k] * scale / rate * if s.kind == Kind::Hat { 1.0 } else { 0.62 };
                }
                let seconds = s.decay * if s.kind == Kind::Hat { kit.hat_decay } else { kit.cymbal_decay };
                self.amp_k = dec(seconds);
                self.noise_gain = match s.kind {
                    Kind::Hat => 0.25,
                    Kind::Cymbal => 0.4,
                    _ => 0.08,
                } * (1.0 + 0.5 * tone);
                let cut = if s.kind == Kind::Hat { kit.hat_cut } else { 4500.0 } * (1.0 + 0.5 * tone);
                set_high(self, cut);
                set_band(self, if s.kind == Kind::Ride { 5500.0 * scale } else { 9000.0 }, 0.6);
                self.body = if s.kind == Kind::Ride { 0.7 } else { 1.0 };
                // A bell ping for the ride: a sine through the start, shorter than the wash.
                self.hz = 3200.0 * scale;
                self.aux_k = dec(seconds * 0.5);
                self.aux = if s.kind == Kind::Ride { 0.5 } else { 0.0 };
            }
            Kind::Tom | Kind::Membrane => {
                let base = s.hz * pitch * if s.kind == Kind::Tom { kit.tom_pitch } else { 1.0 };
                self.hz = base;
                self.hz2 = base * 1.59;
                self.amp_k = dec(s.decay * if s.kind == Kind::Tom { kit.tom_decay } else { 1.0 });
                self.aux_k = dec(s.decay * 0.4);
                self.sweep = if s.kind == Kind::Tom { 0.35 } else { 0.12 } * (1.0 + 0.5 * tone);
                self.sweep_k = fall(rate, 0.12);
                self.click = 0.25 * (1.0 + tone).max(0.0);
                self.click_k = fall(rate, 0.008);
                self.body = 0.3;
                set_high(self, 1800.0);
            }
            Kind::Clap => {
                self.amp_k = dec(s.decay);
                self.click = 1.0;
                self.click_k = fall(rate, 0.02);
                set_band(self, s.hz * pitch * (1.0 + 0.5 * tone), 1.6);
            }
            Kind::Rim => {
                self.hz = s.hz * pitch;
                self.hz2 = self.hz * 1.4;
                self.amp_k = dec(s.decay);
                self.click = 0.7;
                self.click_k = fall(rate, 0.01);
                set_band(self, 5000.0, 1.0);
            }
            Kind::Metal => {
                self.hz = s.hz * pitch;
                self.hz2 = s.hz2 * pitch;
                self.inc[0] = self.hz / rate;
                self.inc[1] = self.hz2 / rate;
                self.osc[0].set_phase(0.0);
                self.osc[1].set_phase(0.0);
                self.amp_k = dec(s.decay);
                self.click = 0.3;
                self.click_k = fall(rate, 0.01);
                set_band(self, (self.hz + self.hz2) * 0.5 * 1.6, 1.2);
            }
            Kind::Shaker => {
                self.amp_k = dec(s.decay);
                set_band(self, s.hz * pitch * (1.0 + 0.4 * tone), 0.9);
            }
            Kind::Wood => {
                self.hz = s.hz * pitch;
                self.amp_k = dec(s.decay);
                self.sweep = 0.05;
                self.sweep_k = fall(rate, 0.02);
                self.click = 0.4 * (1.0 + tone).max(0.0);
                self.click_k = fall(rate, 0.004);
                set_high(self, 3000.0);
            }
            Kind::Whistle => {
                self.hz = s.hz * pitch;
                self.amp_k = dec(s.decay);
                self.sweep = -0.06;
                self.sweep_k = fall(rate, s.decay * decay);
                self.noise_gain = 0.04 * (1.0 + tone).max(0.0);
                set_band(self, self.hz, 4.0);
            }
        }
        self.amp = 1.0;
    }

    /// One sample, mono, before level and pan.
    pub fn next(&mut self, rate: f64) -> f64 {
        let n = self.noise.next();
        let age = self.age as f64 / rate;
        self.age = self.age.saturating_add(1);
        let amp = self.amp;
        let y = match self.kind {
            Kind::Kick => {
                let f = self.hz * (1.0 + self.sweep);
                self.phase[0] += f / rate;
                libm::sin(TAU * self.phase[0]) * amp + self.high.process(n).high * self.click * 0.5
            }
            Kind::Snare => {
                let f = self.hz * (1.0 + self.sweep);
                self.phase[0] += f / rate;
                self.phase[1] += f * 1.76 / rate;
                let body = (libm::sin(TAU * self.phase[0]) + 0.5 * libm::sin(TAU * self.phase[1])) * self.aux * 0.6 * self.body;
                let hiss = self.band.process(self.high.process(n).high).low * 2.0;
                body + hiss * amp * self.noise_gain * 0.7
            }
            Kind::Hat | Kind::Cymbal | Kind::Ride => {
                let mut sum = 0.0;
                for k in 0..6 {
                    sum += self.osc[k].next(osc::SQUARE, self.inc[k], 0.5);
                }
                let metal = self.high.process(sum * 0.3 + n * self.noise_gain).high;
                let wash = if self.kind == Kind::Ride { self.band.process(metal).band * 1.2 } else { metal };
                // Cymbals swell in for a moment, so a crash is not a click.
                let attack = if self.kind == Kind::Hat { 1.0 } else { (age / 0.004).min(1.0) };
                self.phase[0] += self.hz / rate;
                let ping = libm::sin(TAU * self.phase[0]) * self.aux * 0.25;
                wash * amp * attack * self.body * 0.7 + ping
            }
            Kind::Tom | Kind::Membrane => {
                let f = self.hz * (1.0 + self.sweep);
                self.phase[0] += f / rate;
                self.phase[1] += f * 1.59 / rate;
                libm::sin(TAU * self.phase[0]) * amp + libm::sin(TAU * self.phase[1]) * self.aux * self.body * 0.5 + self.high.process(n).high * self.click * 0.4
            }
            Kind::Clap => {
                // Three quick bursts, then a tail.
                let burst = if age < 0.03 { libm::exp(-((age % 0.01) / 0.0025)) } else { 0.0 };
                let tail = amp * if age >= 0.03 { 1.0 } else { 0.0 };
                self.band.process(n).band * 2.2 * (burst * 0.8 + tail)
            }
            Kind::Rim => {
                self.phase[0] += self.hz / rate;
                self.phase[1] += self.hz2 / rate;
                (libm::sin(TAU * self.phase[0]) + 0.6 * libm::sin(TAU * self.phase[1])) * amp * 0.5 + self.band.process(n).band * self.click
            }
            Kind::Metal => {
                let sq = self.osc[0].next(osc::SQUARE, self.inc[0], 0.5) + self.osc[1].next(osc::SQUARE, self.inc[1], 0.5);
                self.band.process(sq * 0.5).band * 1.6 * amp + self.band.process(n).band * self.click * 0.3
            }
            Kind::Shaker => {
                let attack = (age / 0.004).min(1.0);
                self.band.process(n).band * 1.6 * amp * attack
            }
            Kind::Wood => {
                self.phase[0] += self.hz * (1.0 + self.sweep) / rate;
                libm::sin(TAU * self.phase[0]) * amp + self.high.process(n).high * self.click * 0.3
            }
            Kind::Whistle => {
                self.phase[0] += self.hz * (1.0 + self.sweep) / rate;
                (libm::sin(TAU * self.phase[0]) * 0.6 + self.band.process(n).band * self.noise_gain) * amp * (age / 0.01).min(1.0)
            }
        };
        self.amp *= self.amp_k * self.choke_k;
        self.aux *= self.aux_k * self.choke_k;
        self.sweep *= self.sweep_k;
        self.click *= self.click_k;
        if self.amp < 0.0001 {
            self.active = false;
        }
        y * self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_general_midi_drum_has_a_spec_and_nothing_else_does() {
        for note in 0..=127u8 {
            assert_eq!(drum(note).is_some(), (35..=81).contains(&note), "note {note}");
        }
    }
}
