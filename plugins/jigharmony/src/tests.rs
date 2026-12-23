// plugins/jigharmony/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

/// One voice only, in its own channel: the dry voice off, humanise off.
fn solo(mode: f32) -> Box<Instance<JigHarmony>> {
    let mut s = instance::<JigHarmony>();
    s.set(param::MODE, mode);
    s.set(param::DRY_LEVEL, -60.0);
    s.set(param::HUMANISE, 0.0);
    s.set(param::V1_PAN, -100.0);
    s.set(param::V1_LEVEL, 0.0);
    s.set(param::FORMANTS, 0.0);
    s
}

fn note_hz(midi: f32) -> f32 {
    440.0 * 2.0f32.powf((midi - 69.0) / 12.0)
}

fn strongest(y: &[f32], want: f32) -> f32 {
    let from = y.len() / 2;
    (0..160)
        .map(|k| want - 8.0 + k as f32 * 0.1)
        .max_by(|a, b| amplitude(y, from, *a).total_cmp(&amplitude(y, from, *b)))
        .unwrap()
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

fn sing(s: &mut Instance<JigHarmony>, hz: f32) -> Vec<f32> {
    let x = sine(0.5, hz);
    s.run(3 * 48000, |n| [x(n), x(n), 0.0, 0.0])[0].clone()
}

#[test]
fn with_every_voice_off_it_is_the_input_delayed() {
    let mut s = instance::<JigHarmony>();
    s.set(param::V1_ON, 0.0);
    assert_eq!(s.plugin.latency(), 2047);
    s.run(24000, |_| [0.0; 4]);
    let x = noise(1);
    let y = s.run(8192, |n| [x(n), x(n + 3), 0.0, 0.0]);
    assert!((2047..8192).all(|n| y[0][n] == x(n - 2047) && y[1][n] == x(n + 3 - 2047)));
}

#[test]
fn diatonic_thirds_in_c_major_land_on_the_scale() {
    for (input, want) in [(60.0, 64.0), (62.0, 65.0), (64.0, 67.0)] {
        let mut s = solo(1.0);
        let y = sing(&mut s, note_hz(input));
        let got = strongest(&y, note_hz(want));
        assert!(cents(got, note_hz(want)).abs() < 12.0, "{input} -> {want}: {got} Hz");
    }
}

#[test]
fn the_voice_keeps_the_singers_deviation() {
    // 30 cents sharp of D is still D, so the third above is F, 30 cents sharp of F.
    let mut s = solo(1.0);
    let sharp = note_hz(62.3);
    let y = sing(&mut s, sharp);
    let want = note_hz(65.3);
    assert!(cents(strongest(&y, want), want).abs() < 12.0);
}

#[test]
fn fixed_moves_by_semitones() {
    let mut s = solo(0.0);
    s.set(param::V1_INTERVAL, 7.0);
    let y = sing(&mut s, 220.0);
    let want = 220.0 * 2.0f32.powf(7.0 / 12.0);
    assert!(cents(strongest(&y, want), want).abs() < 12.0);
}

#[test]
fn midi_mode_sings_the_held_notes() {
    let mut s = solo(2.0);
    s.plugin.midi(0x90, 67, 100); // G4 held
    let y = sing(&mut s, note_hz(60.0));
    assert!(cents(strongest(&y, note_hz(67.0)), note_hz(67.0)).abs() < 12.0);
    // Released, the voice has nothing to sing and goes quiet.
    s.plugin.midi(0x80, 67, 0);
    let y = s.run(48000, |_| [0.0; 4]);
    assert!(peak(&y[0][24000..]) < 1.0e-4);
}

#[test]
fn pan_places_a_voice_and_level_sets_it() {
    let mut s = solo(0.0);
    s.set(param::V1_INTERVAL, 5.0);
    let x = sine(0.5, 220.0);
    let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!(peak(&y[1][30000..]) < 1.0e-4 && peak(&y[0][30000..]) > 0.2);
    let mut s = solo(0.0);
    s.set(param::V1_INTERVAL, 5.0);
    s.set(param::V1_PAN, 0.0);
    s.set(param::V1_LEVEL, -12.0);
    let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    let (l, r) = (rms(&y[0][30000..]), rms(&y[1][30000..]));
    assert!((l - r).abs() < 1.0e-3);
    let louder = {
        let mut s = solo(0.0);
        s.set(param::V1_INTERVAL, 5.0);
        s.set(param::V1_PAN, 0.0);
        s.run(48000, |n| [x(n), x(n), 0.0, 0.0])
    };
    assert!((db(rms(&louder[0][30000..]) / l) - 12.0).abs() < 1.0);
}

#[test]
fn a_voice_delay_moves_it_later() {
    let onset = |delay: f32| {
        let mut s = solo(0.0);
        s.set(param::V1_INTERVAL, 5.0);
        s.set(param::V1_DELAY, delay);
        s.run(1000, |_| [0.0; 4]);
        let x = sine(0.5, 220.0);
        let y = s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
        y[0].iter().position(|v| v.abs() > 0.02).unwrap()
    };
    let d = onset(100.0) as i32 - onset(0.0) as i32;
    assert!((d - 4800).abs() < 600, "{d}");
}

#[test]
fn humanise_is_deterministic_and_moves_the_voices_apart() {
    let render = |humanise: f32| {
        let mut s = solo(0.0);
        s.set(param::V1_INTERVAL, 5.0);
        s.set(param::HUMANISE, humanise);
        let x = sine(0.5, 220.0);
        s.run(96000, |n| [x(n), x(n), 0.0, 0.0])[0].clone()
    };
    assert_eq!(render(0.0), render(0.0));
    assert_eq!(render(80.0), render(80.0));
    assert_ne!(render(0.0), render(80.0));
}

#[test]
fn noise_and_extremes_stay_finite_and_a_chord_is_not_followed() {
    let mut s = instance::<JigHarmony>();
    for v in 0..4 {
        s.set(param::V1_ON + 5 * v, 1.0);
    }
    let x = noise(6);
    let y = s.run(96000, |n| if n % 700 == 0 { [f32::NAN, 0.0, 0.0, 0.0] } else { [x(n), -x(n), 0.0, 0.0] });
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) < 20.0);
}

#[test]
fn the_readings_say_what_each_voice_sings() {
    let mut s = instance::<JigHarmony>();
    s.set(param::MODE, 1.0);
    s.set(param::V1_ON + 5, 1.0);
    s.set(param::V1_ON + 10, 1.0);
    s.set(param::V1_LEVEL + 10, -60.0);
    let read = |s: &mut Instance<JigHarmony>| {
        let mut r = [0.0f32; 5];
        s.plugin.read(&mut r);
        r
    };
    s.run(128, |_| [0.0; 4]);
    assert_eq!(read(&mut s)[reading::NOTE_1..], [-1.0; 4], "nothing heard yet");
    // D4 in C major: a third above is F, a third below is B; voice 3 is turned down and 4 is off.
    let x = sine(0.5, 293.66);
    s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    let r = read(&mut s);
    assert!((r[reading::NOTE_1] - 65.0).abs() < 0.1 && (r[reading::NOTE_2] - 59.0).abs() < 0.1, "{r:?}");
    assert_eq!(r[reading::NOTE_3..], [-1.0; 2]);
    // By MIDI, the first voice has the one key held and the second has none.
    s.set(param::MODE, 2.0);
    s.plugin.midi(0x90, 67, 100);
    s.run(4800, |n| [x(n), x(n), 0.0, 0.0]);
    let r = read(&mut s);
    assert!((r[reading::NOTE_1] - 67.0).abs() < 1.0e-3 && r[reading::NOTE_2] == -1.0, "{r:?}");
}
