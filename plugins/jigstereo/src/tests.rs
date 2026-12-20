// plugins/jigstereo/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigStereo>> {
    instance::<JigStereo>()
}

/// A sine in each channel; both outputs.
fn through(s: &mut Instance<JigStereo>, hz: f32, left: f32, right: f32, phase: f32) -> [Vec<f32>; 2] {
    let w = 2.0 * core::f32::consts::PI * hz / RATE;
    s.run(48000, |n| [left * (w * n as f32).sin(), right * (w * n as f32 + phase).sin(), 0.0, 0.0])
}

#[test]
fn defaults_are_bit_transparent() {
    let mut s = fresh();
    let (x, z) = (noise(1), noise(2));
    let y = s.run(8192, |n| [x(n), z(n), 0.0, 0.0]);
    assert!((0..8192).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
}

#[test]
fn width_zero_is_mono_exactly() {
    let mut s = fresh();
    s.set(param::WIDTH, 0.0);
    let (x, z) = (noise(1), noise(2));
    // The width glides over 20 ms and settles exactly a little after.
    s.run(48000, |n| [x(n), z(n), 0.0, 0.0]);
    let y = s.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
    assert!((0..4096).all(|n| y[0][n] == y[1][n]));
    // And it is the mid: (L + R) / 2.
    assert!((y[0][100] - 0.5 * (x(100) + z(100))).abs() < 1.0e-6);
}

#[test]
fn wider_than_100_widens() {
    let mut s = fresh();
    s.set(param::WIDTH, 200.0);
    let y = through(&mut s, 1000.0, 1.0, 0.5, 0.0);
    // L = M + 2S: mid 0.75, side 0.25: left 0.75 + 0.5 = 1.25, right 0.25.
    assert!((amplitude(&y[0], 24000, 1000.0) - 1.25).abs() < 0.01);
    assert!((amplitude(&y[1], 24000, 1000.0) - 0.25).abs() < 0.01);
}

#[test]
fn bass_mono_removes_the_low_side_and_keeps_the_high() {
    let mut s = fresh();
    s.set(param::BASS_MONO, 120.0);
    // An out-of-phase pair is all side.
    let low = through(&mut s, 60.0, 0.5, 0.5, core::f32::consts::PI);
    let side_low = (amplitude(&low[0], 24000, 60.0) - amplitude(&low[1], 24000, 60.0)).abs();
    assert!(db(amplitude(&low[0], 24000, 60.0) / 0.5) < -24.0, "{side_low} {}", amplitude(&low[0], 24000, 60.0));
    let mut s = fresh();
    s.set(param::BASS_MONO, 120.0);
    let high = through(&mut s, 1000.0, 0.5, 0.5, core::f32::consts::PI);
    assert!(db(amplitude(&high[0], 24000, 1000.0) / 0.5).abs() < 0.5);
    // A centred bass is left alone.
    let mut s = fresh();
    s.set(param::BASS_MONO, 120.0);
    let centre = through(&mut s, 60.0, 0.5, 0.5, 0.0);
    assert!(db(amplitude(&centre[0], 24000, 60.0) / 0.5).abs() < 0.5);
}

#[test]
fn spread_keeps_the_mono_sum_of_a_mono_input() {
    for hz in [50.0, 200.0, 1000.0, 5000.0, 15000.0] {
        let mut s = fresh();
        s.set(param::SPREAD, 100.0);
        let y = through(&mut s, hz, 0.5, 0.5, 0.0);
        let sum: Vec<f32> = (0..y[0].len()).map(|n| 0.5 * (y[0][n] + y[1][n])).collect();
        assert!(db(amplitude(&sum, 24000, hz) / 0.5).abs() < 0.1, "{hz}");
        // And it is no longer mono: the sides differ.
        let side: Vec<f32> = (0..y[0].len()).map(|n| 0.5 * (y[0][n] - y[1][n])).collect();
        assert!(amplitude(&side, 24000, hz) > 0.1, "{hz}: {}", amplitude(&side, 24000, hz));
    }
}

#[test]
fn haas_delays_the_right_channel() {
    let mut s = fresh();
    s.set(param::SPREAD_MODE, 1.0);
    s.set(param::SPREAD, 50.0);
    s.run(4800, |_| [0.0; 4]);
    let y = s.run(4800, |n| if n == 100 { [1.0, 1.0, 0.0, 0.0] } else { [0.0; 4] });
    assert_eq!(y[0][100], 1.0);
    let at = (0..4800).find(|&n| y[1][n].abs() > 0.5).unwrap();
    assert_eq!(at, 100 + (0.5 * 20.0 * 0.001 * RATE) as usize);
}

#[test]
fn rotation_moves_a_centred_source_into_one_channel() {
    let mut s = fresh();
    s.set(param::ROTATION, 45.0);
    let y = through(&mut s, 1000.0, 0.5, 0.5, 0.0);
    assert!(amplitude(&y[0], 24000, 1000.0) < 0.001);
    assert!((amplitude(&y[1], 24000, 1000.0) - 0.5 * 2f32.sqrt()).abs() < 0.001);
}

#[test]
fn balance_turns_one_side_down_only() {
    let mut s = fresh();
    s.set(param::BALANCE, 50.0);
    s.run(4800, |_| [0.0; 4]);
    let y = through(&mut s, 1000.0, 0.5, 0.5, 0.0);
    assert!((amplitude(&y[0], 24000, 1000.0) - 0.25).abs() < 0.001);
    assert!((amplitude(&y[1], 24000, 1000.0) - 0.5).abs() < 0.001);
}

#[test]
fn the_correlation_reads_plus_one_for_mono_and_minus_one_for_inverted() {
    let mut s = fresh();
    through(&mut s, 440.0, 0.5, 0.5, 0.0);
    assert!((s.read()[reading::CORRELATION] - 1.0).abs() < 0.001);
    let mut s = fresh();
    through(&mut s, 440.0, 0.5, 0.5, core::f32::consts::PI);
    assert!((s.read()[reading::CORRELATION] + 1.0).abs() < 0.001);
    let mut s = fresh();
    s.run(4800, |_| [0.0; 4]);
    assert_eq!(s.read()[reading::CORRELATION], 0.0);
    let mut s = fresh();
    s.set(param::BALANCE, 50.0);
    through(&mut s, 440.0, 0.5, 0.5, 0.0);
    assert!((s.read()[reading::BALANCE] - 6.0).abs() < 0.1);
}

#[test]
fn bad_input_and_block_sizes() {
    let mut s = fresh();
    s.set(param::SPREAD, 60.0);
    s.set(param::WIDTH, 150.0);
    let y = s.run(480, |n| if n % 5 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.3, 0.3, 0.0, 0.0] });
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
    let (x, z) = (noise(5), noise(6));
    let render = |chunks: &[usize]| {
        let mut s = fresh();
        s.set(param::SPREAD, 60.0);
        s.set(param::BASS_MONO, 100.0);
        s.set(param::ROTATION, 10.0);
        let (mut out, mut at) = (Vec::new(), 0);
        for &c in chunks.iter().cycle() {
            if at >= 4000 {
                break;
            }
            out.extend_from_slice(&s.run(c, |k| [x(at + k) * 0.2, z(at + k) * 0.2, 0.0, 0.0])[1]);
            at += c;
        }
        out
    };
    let (a, b) = (render(&[128]), render(&[1, 37, 100, 7]));
    let n = a.len().min(b.len());
    assert_eq!(a[..n], b[..n]);
}
