// plugins/jiggm/src/fallback.rs
//
// The sounds JigGM makes without a bank: one simple synthesised voice for each of the sixteen General
// MIDI families, and a drum for each key of the GM drum map. They are sketches (a sine, a saw through a
// low-pass, noise through a filter) that make the right sort of sound at the right pitch; a SoundFont
// is for realism. Each is described as the same envelope and filter numbers a bank zone has, plus
// what makes its tone, so the voice code is shared.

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

const fn t(wave: usize, ratio: f64, mix: f64, noise: f64, fc_ratio: f64, attack: f64, decay: f64, sustain: f64, release: f64, level: f64) -> Tone {
    Tone { wave, ratio, mix, noise, fixed: 0.0, drop: 1.0, high: false, fc: 0.0, fc_ratio, q: 0.7, attack, decay, sustain, release, level, pan: 0.0 }
}

use jig_dsp::osc::{PULSE, SAW, SINE, SQUARE, TRIANGLE};

/// The sixteen families, eight programs each. Decay is the time to fall 100 dB, so a pluck that
/// sounds for a second has a decay of about 3.
const FAMILIES: [Tone; 16] = [
    t(SAW, 2.0, 0.25, 0.0, 6.0, 0.002, 5.0, 0.0, 0.3, 0.30),   // piano
    t(SINE, 3.99, 0.4, 0.0, 0.0, 0.001, 3.0, 0.0, 0.5, 0.30),  // chromatic percussion
    t(SQUARE, 2.0, 0.5, 0.0, 5.0, 0.004, 0.1, 1.0, 0.05, 0.22), // organ
    t(SAW, 1.0, 0.0, 0.0, 5.0, 0.002, 3.0, 0.0, 0.2, 0.28),    // guitar
    t(SAW, 0.5, 0.5, 0.0, 3.0, 0.003, 3.0, 0.1, 0.15, 0.32),   // bass
    t(SAW, 1.004, 0.7, 0.0, 4.0, 0.15, 0.1, 1.0, 0.3, 0.20),   // strings
    t(SAW, 1.007, 0.8, 0.0, 3.0, 0.25, 0.1, 1.0, 0.4, 0.18),   // ensemble
    t(SAW, 1.003, 0.4, 0.0, 6.0, 0.06, 0.1, 0.9, 0.1, 0.24),   // brass
    t(SQUARE, 1.002, 0.3, 0.0, 4.0, 0.04, 0.1, 0.9, 0.08, 0.24), // reed
    t(SINE, 2.0, 0.12, 0.05, 0.0, 0.06, 0.1, 1.0, 0.1, 0.28),  // pipe
    t(SAW, 1.006, 0.6, 0.0, 8.0, 0.005, 0.1, 1.0, 0.1, 0.22),  // synth lead
    t(SAW, 1.01, 0.8, 0.0, 3.0, 0.4, 0.1, 1.0, 0.8, 0.18),     // synth pad
    t(TRIANGLE, 1.5, 0.5, 0.0, 4.0, 0.3, 0.1, 1.0, 0.6, 0.2),  // synth effects
    t(PULSE, 1.0, 0.0, 0.0, 5.0, 0.002, 2.0, 0.0, 0.2, 0.26), // ethnic
    t(SINE, 2.0, 0.5, 0.0, 0.0, 0.001, 1.0, 0.0, 0.1, 0.30),   // percussive
    t(SINE, 1.0, 0.0, 0.6, 0.0, 0.2, 2.0, 0.0, 0.4, 0.15),     // sound effects
];

/// The tone for a melodic program.
pub fn melodic(program: u8) -> Tone {
    let mut tone = FAMILIES[(program as usize >> 3) & 15];
    // The programs of a family differ a little: brighter or darker, and a little different in length.
    let k = (program & 7) as f64;
    tone.fc_ratio *= 0.8 + 0.07 * k;
    tone.release *= 0.8 + 0.1 * k;
    tone
}

fn drum_tone(wave: usize, fixed: f64, drop: f64, noise: f64, high: bool, fc: f64, decay: f64, level: f64) -> Tone {
    Tone { wave, ratio: 0.0, mix: 0.0, noise, fixed, drop, high, fc, fc_ratio: 0.0, q: 0.9, attack: 0.0005, decay, sustain: 0.0, release: 0.05, level, pan: 0.0 }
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
