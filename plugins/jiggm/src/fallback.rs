// plugins/jiggm/src/fallback.rs
//
// The sounds JigGM makes without a bank: a simple synthesised voice for each of the 128 General MIDI
// programs (programs.rs), and a drum for each key of the GM drum map. They are sketches (a sine, a saw through a
// low-pass, noise through a filter) that make the right sort of sound at the right pitch; a SoundFont
// is for realism. Each is described as the same envelope and filter numbers a bank zone has, plus
// what makes its tone, so the voice code is shared.

use crate::programs::PROGRAMS;
use jig_dsp::osc::{SINE, SQUARE, TRIANGLE};

/// How a fallback voice makes its tone.
#[derive(Clone, Copy)]
pub struct Tone {
    /// An `osc` wave for the main oscillator.
    pub wave: usize,
    /// A second oscillator at this ratio (0 for none), and its level.
    pub ratio: f64,
    pub mix: f64,
    /// Noise level; 1 with a level of 0 for the oscillator is a pure noise sound.
    pub noise: f64,
    /// A fixed frequency in Hz (0 to follow the key), and a start this many times higher that falls.
    pub fixed: f64,
    pub drop: f64,
    /// The note's frequency times this: a glockenspiel sounds above where it is written.
    pub octave: f64,
    /// The pulse wave's width.
    pub width: f64,
    /// Tremolo: how often, and how much of the level it takes away.
    pub trem_hz: f64,
    pub trem: f64,
    /// The filter is high-pass.
    pub high: bool,
    /// Cutoff relative to the note's frequency (when fc is 0), else Hz.
    pub fc: f64,
    pub fc_ratio: f64,
    pub q: f64,
    pub attack: f64,
    pub decay: f64,
    pub sustain: f64,
    pub release: f64,
    pub level: f64,
    pub pan: f64,
}

#[allow(clippy::too_many_arguments)]
pub const fn t(wave: usize, ratio: f64, mix: f64, noise: f64, fc_ratio: f64, attack: f64, decay: f64, sustain: f64, release: f64, level: f64) -> Tone {
    Tone { wave, ratio, mix, noise, fixed: 0.0, octave: 1.0, drop: 1.0, width: 0.25, trem_hz: 0.0, trem: 0.0, high: false, fc: 0.0, fc_ratio, q: 0.7, attack, decay, sustain, release, level, pan: 0.0 }
}

/// What a program has beyond the numbers they all have.
impl Tone {
    pub const fn pulse(self, width: f64) -> Tone {
        Tone { width, ..self }
    }

    pub const fn res(self, q: f64) -> Tone {
        Tone { q, ..self }
    }

    pub const fn high_pass(self, fc_ratio: f64) -> Tone {
        Tone { high: true, fc_ratio, ..self }
    }

    pub const fn octave(self, octave: f64) -> Tone {
        Tone { octave, ..self }
    }

    /// Starts `drop` times the pitch and settles, in about 40 ms.
    pub const fn bend(self, drop: f64) -> Tone {
        Tone { drop, ..self }
    }

    /// The level falls by `trem` of itself and back, `trem_hz` times a second.
    pub const fn trem(self, trem_hz: f64, trem: f64) -> Tone {
        Tone { trem_hz, trem, ..self }
    }

    pub const fn fixed(self, fixed: f64, drop: f64) -> Tone {
        Tone { fixed, drop, ..self }
    }

    pub const fn noise(self, fc: f64, high: bool) -> Tone {
        Tone { fc, high, ..self }
    }
}

/// The tone for a melodic program.
pub fn melodic(program: u8) -> Tone {
    PROGRAMS[(program & 127) as usize]
}

fn drum_tone(wave: usize, fixed: f64, drop: f64, noise: f64, high: bool, fc: f64, decay: f64, level: f64) -> Tone {
    Tone { fixed, drop, high, fc, q: 0.9, ..t(wave, 0.0, 0.0, noise, 0.0, 0.0005, decay, 0.0, 0.05, level) }
}

/// The tone for a GM drum key; any key in 27 to 87 plays something, and a key outside plays a click.
pub fn drum(key: u8) -> Tone {
    let mut d = match key {
        35 | 36 => drum_tone(SINE, 52.0, 3.2, 0.03, false, 0.0, 0.7, 0.9),
        37 => drum_tone(SQUARE, 420.0, 1.0, 0.5, true, 1500.0, 0.25, 0.4),
        38 | 40 => drum_tone(TRIANGLE, 190.0, 1.5, 0.8, true, 900.0, 0.6, 0.6),
        39 => drum_tone(SINE, 0.0, 1.0, 1.0, true, 1200.0, 0.8, 0.5),
        41 => drum_tone(SINE, 82.0, 1.8, 0.04, false, 0.0, 0.9, 0.7),
        43 => drum_tone(SINE, 100.0, 1.8, 0.04, false, 0.0, 0.8, 0.7),
        45 => drum_tone(SINE, 125.0, 1.7, 0.04, false, 0.0, 0.7, 0.7),
        47 => drum_tone(SINE, 155.0, 1.6, 0.04, false, 0.0, 0.7, 0.7),
        48 => drum_tone(SINE, 190.0, 1.5, 0.04, false, 0.0, 0.6, 0.7),
        50 => drum_tone(SINE, 230.0, 1.5, 0.04, false, 0.0, 0.6, 0.7),
        42 | 44 => drum_tone(SQUARE, 0.0, 1.0, 1.0, true, 7500.0, 0.25, 0.35),
        46 => drum_tone(SQUARE, 0.0, 1.0, 1.0, true, 7000.0, 1.6, 0.35),
        49 | 55 | 57 => drum_tone(SQUARE, 0.0, 1.0, 1.0, true, 5500.0, 5.0, 0.4),
        51 | 53 | 59 => drum_tone(SQUARE, 0.0, 1.0, 1.0, true, 6500.0, 3.0, 0.3),
        52 => drum_tone(SQUARE, 0.0, 1.0, 1.0, true, 4500.0, 4.0, 0.4),
        54 => drum_tone(SQUARE, 0.0, 1.0, 1.0, true, 8500.0, 0.9, 0.3),
        56 => drum_tone(SQUARE, 562.0, 1.0, 0.0, false, 0.0, 0.9, 0.35),
        60 | 61 => drum_tone(SINE, 1000.0 - (key as f64 - 60.0) * 250.0, 1.0, 0.0, false, 0.0, 0.5, 0.4),
        62 | 63 | 64 => drum_tone(SINE, 600.0 + (key as f64 - 62.0) * 150.0, 1.0, 0.1, false, 0.0, 0.5, 0.4),
        67 | 68 => drum_tone(SQUARE, 900.0 - (key as f64 - 67.0) * 200.0, 1.0, 0.0, false, 0.0, 0.4, 0.3),
        69 | 70 => drum_tone(SQUARE, 0.0, 1.0, 1.0, true, 6000.0, 0.4, 0.3),
        75 => drum_tone(SQUARE, 2400.0, 1.0, 0.0, false, 0.0, 0.2, 0.3),
        _ => drum_tone(SINE, 300.0 + (key as f64 % 12.0) * 70.0, 1.0, 0.2, false, 0.0, 0.3, 0.35),
    };
    // A little spread across the stage as a kit has: the hats and ride to the right, the toms down it.
    d.pan = match key {
        42 | 44 | 46 => 0.35,
        51 | 53 | 59 => 0.45,
        49 | 57 => -0.35,
        41 | 43 => -0.3,
        45 | 47 => 0.0,
        48 | 50 => 0.3,
        _ => 0.0,
    };
    d
}
