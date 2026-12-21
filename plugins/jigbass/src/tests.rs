// plugins/jigbass/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

fn fresh() -> Box<Instance<JigBass>> {
    instance::<JigBass>()
}

fn tone(s: &mut Instance<JigBass>, hz: f32, amp: f32, frames: usize) -> Vec<f32> {
    let x = sine(amp, hz);
    s.run(frames, |n| [x(n), x(n), 0.0, 0.0])[0].clone()
}

#[test]
fn with_everything_off_it_is_flat_and_delayed() {
    assert_eq!(fresh().plugin.latency(), 37);
    for hz in [30.0, 100.0, 1000.0, 9000.0] {
        let mut s = fresh();
        let y = tone(&mut s, hz, 0.3, 96000);
        let g = db(amplitude(&y, 48000, hz) / 0.3);
        assert!(g.abs() < 0.02, "{hz}: {g}");
    }
}

#[test]
fn character_chooses_odd_or_even_harmonics() {
    let harmonics = |character: f32| {
        let mut s = fresh();
        s.set(param::FREQUENCY, 100.0);
        s.set(param::HARMONICS, 100.0);
        s.set(param::DRIVE, 24.0);
        s.set(param::CHARACTER, character);
        let y = tone(&mut s, 100.0, 0.9, 96000);
        [200.0, 300.0, 400.0].map(|hz| amplitude(&y, 48000, hz))
    };
    let even = harmonics(100.0);
    assert!(even[0] > 0.02 && even[1] < 0.2 * even[0] && even[2] > 0.5 * even[1], "{even:?}");
    let odd = harmonics(-100.0);
    assert!(odd[1] > 0.02 && odd[0] < 0.2 * odd[1] && odd[2] < 0.2 * odd[1], "{odd:?}");
}

#[test]
fn harmonics_zero_adds_nothing_and_the_level_scales() {
    let level = |h: f32| {
        let mut s = fresh();
        s.set(param::HARMONICS, h);
        s.set(param::DRIVE, 18.0);
        let y = tone(&mut s, 100.0, 0.5, 96000);
        amplitude(&y, 48000, 300.0) + amplitude(&y, 48000, 200.0)
    };
    assert!(level(0.0) < 1.0e-4);
    assert!(level(100.0) > 0.01);
    assert!((db(level(50.0) / level(100.0)) + 6.0).abs() < 1.0);
}

#[test]
fn sub_adds_an_octave_below() {
    let mut s = fresh();
    s.set(param::SUB, 100.0);
    let y = tone(&mut s, 100.0, 0.5, 96000);
    assert!(amplitude(&y, 48000, 50.0) > 0.05, "{}", amplitude(&y, 48000, 50.0));
    let mut s = fresh();
    let y = tone(&mut s, 100.0, 0.5, 96000);
    assert!(amplitude(&y, 48000, 50.0) < 1.0e-3);
}

#[test]
fn mono_below_takes_the_side_out_of_the_bass_only() {
    let mut s = fresh();
    s.set(param::MONO_BELOW, 120.0);
    let x = sine(0.4, 60.0);
    let y = s.run(96000, |n| [x(n), -x(n), 0.0, 0.0]);
    let side: Vec<f32> = (0..96000).map(|n| 0.5 * (y[0][n] - y[1][n])).collect();
    assert!(db(amplitude(&side, 48000, 60.0) / 0.4) < -30.0);
    let mut s = fresh();
    s.set(param::MONO_BELOW, 120.0);
    let x = sine(0.4, 1000.0);
    let y = s.run(96000, |n| [x(n), -x(n), 0.0, 0.0]);
    let side: Vec<f32> = (0..96000).map(|n| 0.5 * (y[0][n] - y[1][n])).collect();
    assert!(db(amplitude(&side, 48000, 1000.0) / 0.4).abs() < 0.3);
}

#[test]
fn the_shaper_does_not_alias() {
    // 97 Hz does not divide the sample rate, so aliased lines fall between its harmonics.
    let mut s = fresh();
    s.set(param::HARMONICS, 100.0);
    s.set(param::DRIVE, 24.0);
    s.set(param::CHARACTER, 0.0);
    let hz = 97.0f64;
    let x = sine(0.9, hz as f32);
    let periods = 100.0;
    let len = (periods * 48000.0 / hz).round() as usize;
    let y = s.run(48000 + len, |n| [x(n), x(n), 0.0, 0.0])[0][48000..].to_vec();
    // Take out every harmonic (projecting at its exact frequency), and what is left is aliasing and error.
    let mut residual = y.clone();
    let mut harmonic_energy = 0.0f64;
    for k in 1..=240 {
        let f = hz * k as f64;
        if f > 23000.0 {
            break;
        }
        let w = 2.0 * std::f64::consts::PI * f / 48000.0;
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for (n, v) in y.iter().enumerate() {
            a += *v as f64 * (w * n as f64).cos();
            b += *v as f64 * (w * n as f64).sin();
        }
        a *= 2.0 / len as f64;
        b *= 2.0 / len as f64;
        harmonic_energy += 0.5 * (a * a + b * b);
        for (n, r) in residual.iter_mut().enumerate() {
            *r -= (a * (w * n as f64).cos() + b * (w * n as f64).sin()) as f32;
        }
    }
    let rest = residual.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / len as f64;
    let ratio = 10.0 * (rest / harmonic_energy).log10();
    assert!(ratio < -70.0, "{ratio} dB");
}

#[test]
fn mix_zero_is_the_aligned_original_and_extremes_stay_finite() {
    let mut s = fresh();
    s.set(param::HARMONICS, 100.0);
    s.set(param::SUB, 100.0);
    s.set(param::MIX, 0.0);
    s.run(48000, |_| [0.0; 4]);
    let x = noise(4);
    let y = s.run(4800, |n| [x(n), x(n + 1), 0.0, 0.0]);
    assert!((37..4800).all(|n| y[0][n] == x(n - 37) && y[1][n] == x(n + 1 - 37)));
    let mut s = fresh();
    for (p, v) in [(param::HARMONICS, 100.0), (param::SUB, 100.0), (param::DRIVE, 24.0), (param::MONO_BELOW, 300.0), (param::FREQUENCY, 250.0)] {
        s.set(p, v);
    }
    let y = s.run(48000, |n| if n % 600 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [x(n), -x(n), 0.0, 0.0] });
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) < 10.0);
}
