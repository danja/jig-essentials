// plugins/jigperc/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigPerc>> {
    instance::<JigPerc>()
}

fn strike(s: &mut Instance<JigPerc>, note: u8, velocity: u8, frames: usize) -> Vec<f32> {
    s.plugin.midi(0x90, note, velocity);
    s.run(frames, |_| [0.0; 4])[0].clone()
}

/// The frequency near `hz` (within 3%) with the most energy in `y[from..from + 32768]`, to 0.05 Hz.
fn peak_near(y: &[f32], from: usize, hz: f32) -> f32 {
    let seg = &y[from..from + 32768];
    let (mut best, mut at) = (0.0f32, hz);
    let mut f = hz * 0.97;
    while f < hz * 1.03 {
        let a = amplitude(seg, 0, f);
        if a > best {
            best = a;
            at = f;
        }
        f += hz * 0.0004;
    }
    at
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

fn energy_above(y: &[f32], hz: f32) -> f32 {
    let k = (RATE / (hz * 2.0)).max(1.0) as usize;
    (k..y.len()).map(|n| ((y[n] - y[n - k]) as f64).powi(2)).sum::<f64>() as f32
}

#[test]
fn a_bar_at_note_69_rings_at_440_hz_and_its_modes_are_the_free_bar_s() {
    let mut s = fresh();
    s.set(param::DECAY, 400.0);
    let y = strike(&mut s, 57, 100, 48000 * 2);
    let f1 = peak_near(&y, 4800, 220.0);
    assert!(cents(f1, 220.0).abs() < 2.0, "{f1}");
    let f2 = peak_near(&y, 4800, 220.0 * 2.7565);
    let f3 = peak_near(&y, 4800, 220.0 * 5.4039);
    assert!((f2 / f1 / 2.7565 - 1.0).abs() < 0.01, "{}", f2 / f1);
    assert!((f3 / f1 / 5.4039 - 1.0).abs() < 0.01, "{}", f3 / f1);
    let mut s = fresh();
    s.set(param::DECAY, 400.0);
    let y = strike(&mut s, 69, 100, 48000 * 2);
    assert!(cents(peak_near(&y, 4800, 440.0), 440.0).abs() < 2.0);
}

#[test]
fn striking_a_bar_in_the_middle_loses_its_even_modes() {
    let level = |position: f32| {
        let mut s = fresh();
        s.set(param::POSITION, position);
        s.set(param::DECAY, 400.0);
        let y = strike(&mut s, 57, 100, 48000);
        // Modes 1 and 2 (the second is 2.7565 times the first).
        (amplitude(&y[2400..], 0, 220.0), amplitude(&y[2400..], 0, 220.0 * 2.7565))
    };
    let (edge1, edge2) = level(30.0);
    let (mid1, mid2) = level(50.0);
    let drop = 20.0 * ((mid2 / mid1) / (edge2 / edge1)).log10();
    assert!(drop < -20.0, "{drop} dB");
}

#[test]
fn decay_scales_the_time_and_the_mallet_the_brightness() {
    let fall = |decay: f32| {
        let mut s = fresh();
        s.set(param::DECAY, decay);
        s.set(param::MATERIAL, 1.0);
        let y = strike(&mut s, 57, 100, 48000 * 2);
        20.0 * (amplitude(&y[48000..], 0, 220.0) / amplitude(&y[4800..], 0, 220.0)).log10()
    };
    let (a, b) = (fall(100.0), fall(200.0));
    assert!((a / b - 2.0).abs() < 0.3, "{a} dB against {b} dB over the same time");
    let bright = |mallet: f32| {
        let mut s = fresh();
        s.set(param::MALLET, mallet);
        s.set(param::OBJECT, 3.0);
        let y = strike(&mut s, 60, 100, 24000);
        energy_above(&y, 3000.0) / energy_above(&y, 100.0)
    };
    assert!(bright(3.0) > 2.0 * bright(0.0), "{} {}", bright(3.0), bright(0.0));
    assert!(bright(1.0) > bright(0.0) && bright(2.0) > bright(1.0));
}

#[test]
fn velocity_scales_the_level_and_every_strike_is_a_little_different() {
    let level = |velocity: u8| peak(&strike(&mut fresh(), 60, velocity, 9600));
    let (soft, loud) = (level(40), level(127));
    // A harder blow is also a shorter contact, so it is louder than the force alone.
    assert!(soft / loud > 0.1 && soft / loud < (40.0f32 / 127.0).powf(1.3), "{soft} {loud}");
    let mut s = fresh();
    let a = strike(&mut s, 60, 100, 4800);
    s.run(48000 * 8, |_| [0.0; 4]);
    let b = strike(&mut s, 60, 100, 4800);
    assert_ne!(a, b);
    assert!((peak(&a) / peak(&b) - 1.0).abs() < 0.15, "but only a little");
    assert_eq!(strike(&mut fresh(), 60, 100, 4800), strike(&mut fresh(), 60, 100, 4800));
}

#[test]
fn the_resonator_strengthens_the_fundamental_and_inharmonicity_moves_the_modes() {
    let fundamental = |resonator: f32| {
        let mut s = fresh();
        s.set(param::RESONATOR, resonator);
        let y = strike(&mut s, 57, 100, 48000);
        amplitude(&y[2400..], 0, 220.0) / amplitude(&y[2400..], 0, 220.0 * 2.7565)
    };
    assert!(fundamental(100.0) > 2.5 * fundamental(0.0));
    let mut s = fresh();
    s.set(param::INHARMONICITY, -100.0);
    s.set(param::DECAY, 400.0);
    let y = strike(&mut s, 57, 100, 48000 * 2);
    assert!(cents(peak_near(&y, 4800, 440.0), 440.0).abs() < 4.0, "the second mode is the octave");
    let mut s = fresh();
    s.set(param::INHARMONICITY, 100.0);
    s.set(param::DECAY, 400.0);
    let y = strike(&mut s, 57, 100, 48000 * 2);
    assert!(peak_near(&y, 4800, 220.0 * 2.7565) > 220.0 * 2.7565 * 1.01);
}

#[test]
fn every_object_and_material_sounds_and_finishes() {
    for object in 0..4 {
        for material in 0..4 {
            let mut s = fresh();
            s.set(param::OBJECT, object as f32);
            s.set(param::MATERIAL, material as f32);
            let y = strike(&mut s, 64, 110, 3 * 48000);
            assert!(y.iter().all(|v| v.is_finite()), "{object} {material}");
            assert!(peak(&y) > 0.02 && peak(&y) <= 1.0, "{object} {material}: {}", peak(&y));
            s.run(15 * 48000, |_| [0.0; 4]);
            assert_eq!(s.read()[reading::VOICES], 0.0, "{object} {material}");
        }
    }
}

#[test]
fn aftertouch_damps_and_the_voice_limit_holds() {
    let tail = |pressure: u8| {
        let mut s = fresh();
        s.set(param::MATERIAL, 1.0);
        s.plugin.midi(0xd0, pressure, 0);
        let y = strike(&mut s, 60, 100, 48000);
        peak(&y[24000..])
    };
    assert!(tail(127) < 0.3 * tail(0), "{} {}", tail(127), tail(0));
    let mut s = fresh();
    s.set(param::VOICES, 3.0);
    for note in 50..60 {
        s.plugin.midi(0x90, note, 100);
    }
    s.run(4800, |_| [0.0; 4]);
    assert!(s.read()[reading::VOICES] <= 3.0);
}

#[test]
fn extremes_stay_finite_and_bounded() {
    let mut s = fresh();
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][2]);
    }
    for note in 20..40 {
        s.plugin.midi(0x90, note, 127);
    }
    s.plugin.midi(0xd0, 127, 0);
    let y = s.run(96000, |_| [0.0; 4]);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) <= 1.0);
    let mut s = fresh();
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][1]);
    }
    s.plugin.midi(0x90, 127, 1);
    s.plugin.midi(0x90, 0, 127);
    let y = s.run(48000, |_| [0.0; 4]);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
}
