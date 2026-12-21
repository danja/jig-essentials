// plugins/jigtuner/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigTuner>> {
    instance::<JigTuner>()
}

fn hz_of(midi: i32) -> f32 {
    440.0 * 2.0f32.powf((midi as f32 - 69.0) / 12.0)
}

fn listen(s: &mut Instance<JigTuner>, x: impl Fn(usize) -> f32, frames: usize) -> [f32; 4] {
    s.run(frames, |n| [x(n), x(n), 0.0, 0.0]);
    let r = s.read();
    [r[reading::NOTE], r[reading::CENTS], r[reading::HZ], r[reading::CONFIDENCE]]
}

#[test]
fn it_is_bit_transparent_and_mute_silences_it() {
    let mut s = fresh();
    let x = noise(1);
    let y = s.run(8000, |n| [x(n), x(n + 2), 0.0, 0.0]);
    assert!((0..8000).all(|n| y[0][n] == x(n) && y[1][n] == x(n + 2)));
    assert_eq!(s.plugin.latency(), 0);
    s.set(param::MUTE, 1.0);
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    let y = s.run(4000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!(peak(&y[0]) == 0.0 && peak(&y[1]) == 0.0);
    s.set(param::MUTE, 0.0);
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    let y = s.run(500, |n| [x(n), x(n), 0.0, 0.0]);
    assert!((0..500).all(|n| y[0][n] == x(n)));
}

#[test]
fn every_note_from_e1_to_c7_reads_right_to_half_a_cent() {
    // A semitone-spaced set across the range, and a few cents off true on purpose.
    for (midi, off) in (28..=96).step_by(4).zip([0.0f32, 7.0, -12.0, 23.0, -31.0].iter().cycle()) {
        let hz = hz_of(midi) * 2.0f32.powf(off / 1200.0);
        let mut s = fresh();
        let x = sine(0.5, hz);
        let [note, cents, got, confidence] = listen(&mut s, &x, 24000);
        assert_eq!(note as i32, midi, "{hz} Hz: note {note}");
        assert!((cents - off).abs() < 0.5, "{hz} Hz (note {midi}): {cents} cents, wanted {off} ({got} Hz)");
        assert!(confidence > 0.9);
    }
}

#[test]
fn a_sawtooth_reads_its_fundamental() {
    for hz in [82.41f32, 196.0, 329.63] {
        let mut s = fresh();
        let saw = move |n: usize| ((n as f32 * hz / RATE) % 1.0 * 2.0 - 1.0) * 0.4;
        let [_, _, got, _] = listen(&mut s, saw, 24000);
        assert!((1200.0 * (got / hz).log2()).abs() < 3.0, "{hz}: {got}");
    }
}

#[test]
fn the_reference_moves_the_notes() {
    let mut s = fresh();
    s.set(param::REFERENCE, 432.0);
    let x = sine(0.5, 432.0);
    let [note, cents, _, _] = listen(&mut s, x, 24000);
    assert_eq!(note, 69.0);
    assert!(cents.abs() < 0.5, "{cents}");
}

#[test]
fn low_range_reaches_the_lowest_notes() {
    let mut s = fresh();
    s.set(param::RANGE, 0.0);
    let x = sine(0.5, 25.0);
    let [note, cents, got, _] = listen(&mut s, x, 48000);
    assert!((got - 25.0).abs() < 0.2, "{got} ({note} {cents})");
}

#[test]
fn silence_and_noise_have_no_note_and_a_note_is_held_a_moment_then_cleared() {
    let mut s = fresh();
    let [note, _, hz, _] = listen(&mut s, |_| 0.0, 24000);
    assert_eq!((note, hz), (-1.0, 0.0));
    let x = noise(4);
    let [note, _, _, confidence] = listen(&mut s, |n| 0.5 * x(n), 48000);
    assert_eq!(note, -1.0, "noise read as a note");
    assert!(confidence < 0.85);
    let mut s = fresh();
    let t = sine(0.5, 220.0);
    listen(&mut s, &t, 24000);
    let held = s.run(4800, |_| [0.0; 4]);
    let _ = held;
    assert_eq!(s.read()[reading::NOTE], 57.0, "held for a moment");
    s.run(24000, |_| [0.0; 4]);
    assert_eq!(s.read()[reading::NOTE], -1.0);
}

#[test]
fn extremes_stay_finite() {
    let mut s = fresh();
    s.set(param::RANGE, 0.0);
    let x = noise(6);
    let t = sine(0.9, 3000.0);
    s.run(48000, |n| if n % 500 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [t(n) + 0.5 * x(n), t(n), 0.0, 0.0] });
    let r = s.read();
    assert!(r.iter().take(4).all(|v| v.is_finite()));
}
