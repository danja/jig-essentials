// plugins/jigspect/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigSpect>> {
    let mut s = instance::<JigSpect>();
    s.set(param::AVERAGING, 0.0);
    s.set(param::SLOPE, 0.0);
    s
}

fn band_of(hz: f32) -> usize {
    (BANDS as f32 * (hz / LOW_HZ).ln() / (HIGH_HZ / LOW_HZ).ln()) as usize
}

fn bands(s: &mut Instance<JigSpect>) -> (Vec<f32>, Vec<f32>) {
    let r = s.read();
    (r[reading::MAIN0..reading::MAIN0 + BANDS].to_vec(), r[reading::KEY0..reading::KEY0 + BANDS].to_vec())
}

fn loudest(v: &[f32]) -> (usize, f32) {
    v.iter().copied().enumerate().fold((0, f32::MIN), |a, (i, x)| if x > a.1 { (i, x) } else { a })
}

#[test]
fn the_sound_passes_through_untouched() {
    let mut s = fresh();
    s.plugin.set_key_connected(true);
    let (x, k) = (noise(1), noise(2));
    let y = s.run(20000, |n| [x(n), x(n + 4), k(n), k(n + 1)]);
    assert!((0..20000).all(|n| y[0][n] == x(n) && y[1][n] == x(n + 4)));
    assert_eq!(s.plugin.latency(), 0);
}

#[test]
fn a_full_scale_sine_reads_zero_in_its_band_at_every_resolution() {
    for (step, size) in SIZES.iter().enumerate() {
        for target in [100.0f32, 1000.0, 9000.0] {
            // On the centre of a bin, where a Hann window loses nothing.
            let hz = (target * *size as f32 / RATE).round() * RATE / *size as f32;
            let mut s = fresh();
            s.set(param::RESOLUTION, step as f32);
            let x = sine(1.0, hz);
            s.run(20000, |n| [x(n), x(n), 0.0, 0.0]);
            let (main, _) = bands(&mut s);
            let (at, level) = loudest(&main);
            assert!(level.abs() < 0.5, "{size} {hz}: {level}");
            assert!((at as i32 - band_of(hz) as i32).abs() <= 1, "{size} {hz}: band {at}, expected {}", band_of(hz));
        }
    }
}

#[test]
fn slope_tilts_about_one_kilohertz() {
    let mut s = fresh();
    s.set(param::SLOPE, 3.0);
    let (a, b) = (sine(1.0, 1000.0 * 8192.0 / 8192.0), sine(1.0, 8000.0));
    s.run(20000, |n| [a(n) + b(n), a(n) + b(n), 0.0, 0.0]);
    let (main, _) = bands(&mut s);
    let (at_1k, at_8k) = (main[band_of(1000.0)], main[band_of(8000.0)]);
    // Each sine is half the amplitude of the sum's peak: both read −6 dB before the tilt.
    assert!((at_8k - at_1k - 9.0).abs() < 1.0, "{at_1k} {at_8k}");
}

#[test]
fn the_overlay_is_the_sidechain_and_empty_without_one() {
    let x = sine(0.5, 1000.0);
    let mut s = fresh();
    s.run(20000, |n| [x(n), x(n), x(n), x(n)]);
    let (_, key) = bands(&mut s);
    assert!(key.iter().all(|v| *v <= FLOOR_DB), "no sidechain, no overlay");
    let mut s = fresh();
    s.plugin.set_key_connected(true);
    s.run(20000, |n| [0.0, 0.0, x(n), x(n)]);
    let (main, key) = bands(&mut s);
    assert!(main.iter().all(|v| *v <= FLOOR_DB), "the main trace is the main input only");
    assert!((loudest(&key).1 + 6.0).abs() < 1.0);
}

#[test]
fn channel_chooses_what_is_measured() {
    let x = sine(0.5, 1000.0);
    let level = |channel: f32, l: f32, r: f32| {
        let mut s = fresh();
        s.set(param::CHANNEL, channel);
        s.run(20000, |n| [l * x(n), r * x(n), 0.0, 0.0]);
        loudest(&bands(&mut s).0).1
    };
    assert!(level(1.0, 1.0, 0.0) > -8.0 && level(1.0, 0.0, 1.0) <= FLOOR_DB);
    assert!(level(2.0, 0.0, 1.0) > -8.0 && level(2.0, 1.0, 0.0) <= FLOOR_DB);
    assert!(level(3.0, 1.0, 1.0) > -8.0 && level(3.0, 1.0, -1.0) <= FLOOR_DB);
    assert!(level(4.0, 1.0, -1.0) > -8.0 && level(4.0, 1.0, 1.0) <= FLOOR_DB);
}

#[test]
fn averaging_smooths_over_readings() {
    let x = sine(0.5, 1000.0);
    let drop = |averaging: f32| {
        let mut s = fresh();
        s.set(param::AVERAGING, averaging);
        s.run(20000, |n| [x(n), x(n), 0.0, 0.0]);
        let first = loudest(&bands(&mut s).0).1;
        s.run(20000, |_| [0.0; 4]);
        first - loudest(&bands(&mut s).0).1
    };
    // One reading after the sound stops, a smoothed trace has fallen only part of the way.
    assert!(drop(0.0) > 60.0);
    assert!(drop(90.0) < 0.5 * drop(0.0) && drop(90.0) > 5.0, "{}", drop(90.0));
}

#[test]
fn extremes_stay_finite() {
    let mut s = instance::<JigSpect>();
    s.plugin.set_key_connected(true);
    s.set(param::RESOLUTION, 3.0);
    let x = noise(3);
    s.run(40000, |n| if n % 500 == 0 { [f32::NAN, f32::INFINITY, f32::NAN, 0.0] } else { [x(n), x(n + 1), x(n + 2), x(n + 3)] });
    let (main, key) = bands(&mut s);
    assert!(main.iter().chain(&key).all(|v| v.is_finite()));
}
