// plugins/jigdenoise/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;
const LATENCY: usize = 2047;

fn fresh() -> Box<Instance<JigDenoise>> {
    instance::<JigDenoise>()
}

/// Noise at -40 dBFS (rms 0.01) from a seed.
fn hiss(seed: u32) -> impl Fn(usize) -> f32 {
    let x = noise(seed);
    move |n| 0.0173 * x(n)
}

fn learn(s: &mut Instance<JigDenoise>, source: impl Fn(usize) -> f32) {
    s.set(param::LEARN, 0.0);
    s.set(param::LEARN, 1.0);
    s.set(param::LEARN, 0.0);
    s.set(param::PROFILE, 0.0);
    s.run(3 * 48000, |n| [source(n), source(n), 0.0, 0.0]);
}

fn rms_of(y: &[f32]) -> f32 {
    (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).sqrt()
}

#[test]
fn reduction_zero_is_the_input_delayed_and_the_latency_is_true() {
    let mut s = fresh();
    s.set(param::REDUCTION, 0.0);
    assert_eq!(s.plugin.latency(), LATENCY as u32);
    let x = noise(1);
    let y = s.run(20000, |n| [x(n), x(n + 3), 0.0, 0.0]);
    let worst = (LATENCY + 100..20000).map(|n| (y[0][n] - x(n - LATENCY)).abs()).fold(0.0f32, f32::max);
    assert!(worst < 3.0e-5, "{worst}");
    let y = s.run(6000, |n| if n == 0 { [1.0, 1.0, 0.0, 0.0] } else { [0.0; 4] });
    let at = (0..6000).max_by(|a, b| y[0][*a].abs().total_cmp(&y[0][*b].abs())).unwrap();
    assert_eq!(at, LATENCY, "the impulse comes out at {at}");
}

#[test]
fn learned_noise_falls_by_the_reduction_and_the_sine_stays() {
    let mut s = fresh();
    s.set(param::REDUCTION, 20.0);
    s.set(param::SMOOTHING, 30.0);
    learn(&mut s, hiss(4));
    assert!(s.plugin.gains.have_profile);
    // The noise alone, a different noise from the one learned.
    let h = hiss(8);
    let y = s.run(48000, |n| [h(n), h(n), 0.0, 0.0]);
    let (before, after) = (rms_of(&(24000..48000).map(|n| h(n)).collect::<Vec<_>>()), rms_of(&y[0][24000 + LATENCY..48000]));
    let fall = 20.0 * (before / after).log10();
    assert!(fall > 18.0, "noise fell {fall} dB");
    // The same noise with a sine at -10 dBFS: the sine is kept to half a dB, the noise still falls.
    let t = sine(0.316, 1000.0);
    let y = s.run(96000, |n| [h(n) + t(n), h(n) + t(n), 0.0, 0.0]);
    let kept = db(amplitude(&y[0], 48000 + LATENCY, 1000.0) / 0.316);
    assert!(kept.abs() < 0.5, "the sine changed by {kept} dB");
    let mut rest = y[0][48000 + LATENCY..].to_vec();
    let (a, b) = (amplitude(&rest, 0, 1000.0), 0.0f32);
    let _ = b;
    // Take the sine out by fitting it, and compare what is left with the input's noise.
    let (mut c, mut sn) = (0.0f32, 0.0f32);
    for (n, v) in rest.iter().enumerate() {
        let w = 2.0 * core::f32::consts::PI * 1000.0 * (n + 48000 + LATENCY) as f32 / RATE;
        c += v * w.cos();
        sn += v * w.sin();
    }
    let count = rest.len() as f32;
    for (n, v) in rest.iter_mut().enumerate() {
        let w = 2.0 * core::f32::consts::PI * 1000.0 * (n + 48000 + LATENCY) as f32 / RATE;
        *v -= 2.0 / count * (c * w.cos() + sn * w.sin());
    }
    let left = rms_of(&rest);
    let input = rms_of(&(48000 + LATENCY..96000).map(|n| h(n)).collect::<Vec<_>>());
    assert!(a > 0.3 && 20.0 * (input / left).log10() > 12.0, "noise next to the sine fell {} dB", 20.0 * (input / left).log10());
}

#[test]
fn residual_plus_output_is_the_delayed_input() {
    let h = hiss(5);
    let t = sine(0.3, 700.0);
    let source = |n: usize| h(n) + t(n);
    let mut kept = fresh();
    let mut removed = fresh();
    for s in [&mut kept, &mut removed] {
        s.set(param::PROFILE, 1.0);
        s.set(param::REDUCTION, 25.0);
    }
    removed.set(param::RESIDUAL, 1.0);
    let a = kept.run(48000, |n| [source(n), source(n), 0.0, 0.0]);
    let b = removed.run(48000, |n| [source(n), source(n), 0.0, 0.0]);
    let (mut err, mut sig) = (0.0f64, 0.0f64);
    for n in 4000..48000 {
        err += ((a[0][n] + b[0][n]) as f64 - source(n - LATENCY) as f64).powi(2);
        sig += (source(n - LATENCY) as f64).powi(2);
    }
    assert!(10.0 * (err / sig).log10() < -90.0, "{} dB", 10.0 * (err / sig).log10());
    assert!(rms_of(&b[0][24000..]) < 0.5 * rms_of(&a[0][24000..]), "the residual is the noise, small next to the sine");
}

#[test]
fn the_profile_is_saved_and_restored_and_bad_state_is_refused() {
    let mut a = fresh();
    learn(&mut a, hiss(2));
    let mut bytes = vec![0u8; 8192];
    let len = a.plugin.save_state(&mut bytes);
    assert_eq!(len, 12 + 4 * 1025);
    let mut b = fresh();
    assert!(b.plugin.load_state(&bytes[..len]));
    assert!(b.plugin.gains.have_profile);
    assert_eq!(a.plugin.gains.profile, b.plugin.gains.profile);
    b.set(param::PROFILE, 0.0);
    a.set(param::SMOOTHING, 0.0);
    b.set(param::SMOOTHING, 0.0);
    // Restored, it removes the noise as the one that learned it does.
    let h = hiss(6);
    let (ya, yb) = (a.run(48000, |n| [h(n), h(n), 0.0, 0.0]), b.run(48000, |n| [h(n), h(n), 0.0, 0.0]));
    assert!(rms_of(&yb[0][24000..]) < 0.3 * 0.01, "{}", rms_of(&yb[0][24000..]));
    let _ = ya;
    let mut bad = bytes[..len].to_vec();
    bad[0] = 2;
    assert!(!fresh().plugin.load_state(&bad), "a version it does not know");
    let mut other_rate = bytes[..len].to_vec();
    other_rate[4] = 0x44;
    assert!(!fresh().plugin.load_state(&other_rate), "another sample rate");
    assert!(!fresh().plugin.load_state(&bytes[..len - 4]), "cut short");
    assert!(!fresh().plugin.load_state(&[]));
    let mut nan = bytes[..len].to_vec();
    nan[16..20].copy_from_slice(&f32::NAN.to_le_bytes());
    nan[12..16].copy_from_slice(&42.0f32.to_le_bytes());
    let before = b.plugin.gains.profile;
    assert!(!b.plugin.load_state(&nan));
    assert_eq!(b.plugin.gains.profile, before);
}

#[test]
fn learned_with_nothing_learned_passes_the_sound() {
    let mut s = fresh();
    s.set(param::PROFILE, 0.0);
    let x = noise(3);
    let y = s.run(20000, |n| [x(n), x(n), 0.0, 0.0]);
    let worst = (LATENCY + 100..20000).map(|n| (y[0][n] - x(n - LATENCY)).abs()).fold(0.0f32, f32::max);
    assert!(worst < 3.0e-5, "{worst}");
}

#[test]
fn adaptive_follows_the_noise_and_leaves_bursts_of_sound() {
    let mut s = fresh();
    s.set(param::REDUCTION, 20.0);
    s.set(param::PROFILE, 1.0);
    let h = hiss(9);
    let t = sine(0.3, 1500.0);
    // A tone for a third of each second, over steady noise.
    let source = |n: usize| h(n) + if n % 48000 < 16000 { t(n) } else { 0.0 };
    let y = s.run(8 * 48000, |n| [source(n), source(n), 0.0, 0.0]);
    // Late on, in the gaps, the noise has fallen.
    let late = 7 * 48000 + 24000..8 * 48000 - 2000;
    let fall = 20.0 * (rms_of(&late.clone().map(|n| h(n - LATENCY)).collect::<Vec<_>>()) / rms_of(&y[0][late])).log10();
    assert!(fall > 10.0, "{fall} dB");
    // And the tone is there, to within a dB.
    let burst = &y[0][7 * 48000 + LATENCY + 2000..7 * 48000 + LATENCY + 14000];
    assert!(db(amplitude(burst, 0, 1500.0) / 0.3).abs() < 1.5, "{}", db(amplitude(burst, 0, 1500.0) / 0.3));
}

#[test]
fn learning_is_reported_and_silence_and_full_scale_noise_stay_finite() {
    let mut s = fresh();
    s.set(param::LEARN, 0.0);
    s.set(param::LEARN, 1.0);
    s.run(24000, |_| [0.0; 4]);
    let progress = s.read()[reading::LEARNING];
    assert!(progress > 0.2 && progress < 0.8, "{progress}");
    s.run(96000, |_| [0.0; 4]);
    assert_eq!(s.read()[reading::LEARNING], 0.0);
    let x = noise(7);
    let y = s.run(48000, |n| if n % 700 == 0 { [f32::NAN, 0.0, 0.0, 0.0] } else { [x(n), -x(n), 0.0, 0.0] });
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) < 4.0);
    assert!(s.read().iter().take(193).all(|v| v.is_finite()));
}
