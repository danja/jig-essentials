// plugins/jigpitch/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh(quality: f32) -> Box<Instance<JigPitch>> {
    let mut s = instance::<JigPitch>();
    s.set(param::QUALITY, quality);
    s.run(48000, |_| [0.0; 4]);
    s
}

/// The strongest frequency near `want`, in a search of ±`span` Hz, from the second half of `y`.
fn strongest(y: &[f32], want: f32, span: f32) -> f32 {
    let from = y.len() / 2;
    let steps = (2.0 * span / 0.1) as usize;
    (0..steps)
        .map(|k| want - span + k as f32 * 0.1)
        .max_by(|a, b| amplitude(y, from, *a).total_cmp(&amplitude(y, from, *b)))
        .unwrap()
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

#[test]
fn at_zero_it_is_the_input_delayed_by_the_reported_latency() {
    for quality in [0.0, 1.0] {
        let mut s = fresh(quality);
        let latency = s.plugin.latency() as usize;
        assert_eq!(latency, if quality == 1.0 { 2047 } else { 480 });
        let x = noise(5);
        let y = s.run(12000, |n| [x(n), x(n + 7), 0.0, 0.0]);
        let (mut e, mut sig) = (0.0f64, 0.0f64);
        for n in 6000..12000 {
            e += ((y[0][n] - x(n - latency)) as f64).powi(2);
            sig += (x(n - latency) as f64).powi(2);
        }
        assert!(10.0 * (e / sig).log10() < -80.0, "quality {quality}: {} dB", 10.0 * (e / sig).log10());
    }
}

#[test]
fn a_sine_shifted_seven_semitones_is_at_the_right_pitch() {
    // 200 Hz keeps Live's two taps in step (see shift.rs); Quality has no such need.
    for (quality, hz) in [(0.0, 200.0f32), (1.0, 220.0)] {
        let mut s = fresh(quality);
        s.set(param::SEMITONES, 7.0);
        s.set(param::FORMANTS, 0.0);
        let x = sine(0.5, hz);
        let y = s.run(96000, |n| [x(n), x(n), 0.0, 0.0]);
        let want = hz * 2.0f32.powf(7.0 / 12.0);
        let got = strongest(&y[0], want, 6.0);
        assert!(cents(got, want).abs() < 8.0, "quality {quality}: {got} vs {want}");
    }
}

#[test]
fn cents_fine_tune() {
    let mut s = fresh(1.0);
    s.set(param::CENTS, 50.0);
    s.set(param::FORMANTS, 0.0);
    let x = sine(0.5, 440.0);
    let y = s.run(96000, |n| [x(n), x(n), 0.0, 0.0]);
    let want = 440.0 * 2.0f32.powf(0.5 / 12.0);
    let got = strongest(&y[0], want, 6.0);
    assert!(cents(got, want).abs() < 6.0, "{got} vs {want}");
}

#[test]
fn the_two_channels_are_processed_identically() {
    for quality in [0.0, 1.0] {
        let mut s = fresh(quality);
        s.set(param::SEMITONES, -5.0);
        let x = noise(9);
        let y = s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
        assert_eq!(y[0], y[1], "quality {quality}");
    }
}

#[test]
fn formants_hold_the_spectral_envelope_when_the_pitch_moves() {
    // A harmonic tone whose harmonics follow one resonance near 1.2 kHz. With Formants on,
    // shifting +12 leaves that resonance where it was; with them off it goes up an octave.
    let f0 = 150.0f32;
    let source = |n: usize| {
        let t = n as f32 / RATE;
        (1..=40).map(|h| {
            let f = h as f32 * f0;
            let a = 1.0 / (1.0 + ((f - 1200.0) / 300.0).powi(2));
            a * (2.0 * core::f32::consts::PI * f * t).sin()
        }).sum::<f32>() * 0.1
    };
    let centroid = |formants: f32| {
        let mut s = fresh(1.0);
        s.set(param::SEMITONES, 12.0);
        s.set(param::FORMANTS, formants);
        let y = s.run(48000 * 2, |n| [source(n), source(n), 0.0, 0.0]);
        // The loudest harmonic of the shifted tone, which sits at the resonance.
        let h0 = 2.0 * f0;
        let (mut best, mut at) = (0.0, 0.0);
        for h in 1..=20 {
            let f = h as f32 * h0;
            let a = amplitude(&y[0], 48000, f);
            if a > best { best = a; at = f; }
        }
        at
    };
    let on = centroid(1.0);
    let off = centroid(0.0);
    assert!((on - 1200.0).abs() < 400.0, "formants on: {on}");
    assert!(off > 1700.0, "formants off: {off}");
}

#[test]
fn mix_zero_is_the_aligned_dry_signal_in_both_modes() {
    for quality in [0.0, 1.0] {
        let mut s = fresh(quality);
        s.set(param::SEMITONES, 5.0);
        s.set(param::MIX, 0.0);
        s.run(48000, |_| [0.0; 4]);
        let latency = s.plugin.latency() as usize;
        let x = noise(2);
        let y = s.run(6000, |n| [x(n), x(n), 0.0, 0.0]);
        assert!((latency..6000).all(|n| y[0][n] == x(n - latency)), "quality {quality}");
    }
}

#[test]
fn switching_mode_reports_the_new_latency_and_stays_finite() {
    let mut s = fresh(1.0);
    assert_eq!(s.plugin.latency(), 2047);
    s.set(param::QUALITY, 0.0);
    let x = sine(0.5, 300.0);
    let y = s.run(12000, |n| [x(n), x(n), 0.0, 0.0]);
    assert_eq!(s.plugin.latency(), 480);
    assert!(y[0].iter().all(|v| v.is_finite() && v.abs() < 1.5));
    s.set(param::QUALITY, 1.0);
    let y = s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    assert_eq!(s.plugin.latency(), 2047);
    assert!(y[0].iter().all(|v| v.is_finite() && v.abs() < 1.5));
}

#[test]
fn extremes_and_bad_input_stay_finite() {
    for quality in [0.0, 1.0] {
        for st in [-24.0, 24.0] {
            let mut s = fresh(quality);
            s.set(param::SEMITONES, st);
            s.set(param::FORMANT_SHIFT, 12.0);
            let x = noise(4);
            let y = s.run(24000, |n| if n % 500 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [x(n), -x(n), 0.0, 0.0] });
            assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) < 20.0, "q{quality} {st}: {}", peak(&y[0]));
        }
    }
}
