// plugins/jigvoc/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

/// Every stage off.
fn bare() -> Box<Instance<JigVoc>> {
    let mut s = instance::<JigVoc>();
    for p in [param::RUMBLE_ON, param::PLOSIVE_ON, param::GATE_ON, param::ESS_ON, param::LEVEL_ON] {
        s.set(p, 0.0);
    }
    s
}

fn tone(s: &mut Instance<JigVoc>, hz: f32, amp: f32, frames: usize) -> Vec<f32> {
    let x = sine(amp, hz);
    s.run(frames, |n| [x(n), x(n), 0.0, 0.0])[0].clone()
}

#[test]
fn every_stage_off_is_the_input_bit_for_bit() {
    let mut s = bare();
    let x = noise(1);
    let y = s.run(20000, |n| [x(n), x(n + 3), 0.0, 0.0]);
    assert!((0..20000).all(|n| y[0][n] == x(n) && y[1][n] == x(n + 3)));
    assert_eq!(s.plugin.latency(), 0);
}

#[test]
fn the_default_strip_is_transparent_on_a_quiet_sine() {
    let mut s = instance::<JigVoc>();
    let y = tone(&mut s, 1000.0, 0.1, 48000);
    let g = db(amplitude(&y, 24000, 1000.0) / 0.1);
    assert!(g.abs() < 0.01, "{g}");
}

#[test]
fn rumble_removes_what_is_below_it() {
    let mut s = bare();
    s.set(param::RUMBLE_ON, 1.0);
    s.set(param::RUMBLE_FREQ, 100.0);
    let low = tone(&mut s, 25.0, 0.3, 48000);
    let mid = tone(&mut s, 1000.0, 0.3, 24000);
    assert!(db(amplitude(&low, 24000, 25.0) / 0.3) < -20.0);
    assert!(db(amplitude(&mid, 12000, 1000.0) / 0.3).abs() < 0.2);
}

#[test]
fn the_plosive_guard_fires_on_a_thump_and_not_on_a_vowel() {
    let measure = |hz: f32, amp: f32| {
        let mut s = bare();
        s.set(param::PLOSIVE_ON, 1.0);
        let y = tone(&mut s, hz, amp, 24000);
        db(amplitude(&y, 12000, hz) / amp)
    };
    assert!(measure(60.0, 0.5) < -12.0, "{}", measure(60.0, 0.5));
    assert!(measure(200.0, 0.1) > -0.5, "{}", measure(200.0, 0.1));
}

#[test]
fn the_gate_closes_on_quiet_and_opens_on_voice() {
    let mut s = bare();
    s.set(param::GATE_ON, 1.0);
    s.set(param::GATE_THRESHOLD, -40.0);
    s.set(param::GATE_RANGE, 30.0);
    let quiet = tone(&mut s, 500.0, 0.003, 48000);
    assert!(db(amplitude(&quiet, 36000, 500.0) / 0.003) < -25.0);
    let loud = tone(&mut s, 500.0, 0.3, 24000);
    assert!(db(amplitude(&loud, 12000, 500.0) / 0.3).abs() < 0.5);
    assert!(s.read()[reading::GATE_GAIN] <= 0.0);
}

#[test]
fn the_de_esser_cuts_an_ess_by_its_range_and_leaves_the_body_alone() {
    let mut s = bare();
    s.set(param::ESS_ON, 1.0);
    s.set(param::ESS_FREQ, 7000.0);
    s.set(param::ESS_THRESHOLD, -40.0);
    s.set(param::ESS_RANGE, 10.0);
    // A burst at 0.3 is about 31 dB over the threshold: the range is the limit.
    let y = tone(&mut s, 7000.0, 0.3, 24000);
    let cut = db(amplitude(&y, 12000, 7000.0) / 0.3);
    assert!((cut + 10.0).abs() < 1.0, "{cut}");
    let body = tone(&mut s, 1000.0, 0.3, 24000);
    assert!(db(amplitude(&body, 12000, 1000.0) / 0.3).abs() < 0.3);
    // Wide lowers the whole signal, so a body tone riding with the ess goes down too.
    let mut w = bare();
    w.set(param::ESS_ON, 1.0);
    w.set(param::ESS_MODE, 1.0);
    w.set(param::ESS_FREQ, 7000.0);
    w.set(param::ESS_THRESHOLD, -40.0);
    w.set(param::ESS_RANGE, 10.0);
    let x = |n: usize| 0.2 * (2.0 * core::f32::consts::PI * 7000.0 * n as f32 / RATE).sin() + 0.2 * (2.0 * core::f32::consts::PI * 1000.0 * n as f32 / RATE).sin();
    let y = w.run(24000, |n| [x(n), x(n), 0.0, 0.0])[0].clone();
    assert!(db(amplitude(&y, 12000, 1000.0) / 0.2) < -6.0);
}

#[test]
fn listen_plays_the_detector_band() {
    let mut s = bare();
    s.set(param::ESS_ON, 1.0);
    s.set(param::ESS_LISTEN, 1.0);
    s.set(param::ESS_FREQ, 7000.0);
    let hi = tone(&mut s, 7000.0, 0.3, 24000);
    let lo = tone(&mut s, 200.0, 0.3, 24000);
    assert!(db(amplitude(&hi, 12000, 7000.0) / 0.3) > -1.0);
    assert!(db(amplitude(&lo, 12000, 200.0) / 0.3) < -20.0);
}

#[test]
fn the_leveller_brings_loud_down_towards_quiet() {
    let mut s = bare();
    s.set(param::LEVEL_ON, 1.0);
    s.set(param::LEVEL_THRESHOLD, -30.0);
    s.set(param::LEVEL_RATIO, 4.0);
    let loud = tone(&mut s, 500.0, 0.5, 48000);
    let g = db(amplitude(&loud, 24000, 500.0) / 0.5);
    // 6 dB over... -6 dBFS is 24 dB over; at 4:1 the output is 18 dB lower than the excess.
    assert!(g < -12.0 && g > -22.0, "{g}");
    assert!(s.read()[reading::LEVEL_GAIN] < -10.0);
}

#[test]
fn each_eq_control_matches_its_curve() {
    for (symbol, hz, want) in [(param::MUD, 300.0, 6.0), (param::WARMTH, 50.0, 6.0), (param::PRESENCE, 3200.0, 6.0), (param::AIR, 18000.0, 6.0)] {
        let mut s = bare();
        s.set(symbol, 6.0);
        let y = tone(&mut s, hz, 0.1, 24000);
        let got = db(amplitude(&y, 12000, hz) / 0.1);
        assert!((got - want).abs() < 0.6, "{symbol}: {got}");
    }
}

#[test]
fn drive_adds_harmonics_and_rounds_the_peaks() {
    let mut s = bare();
    s.set(param::DRIVE, 100.0);
    let y = tone(&mut s, 440.0, 0.7, 48000);
    assert!(amplitude(&y, 24000, 1320.0) > 0.01);
    assert!(peak(&y) < 0.7);
    // Small signals are left alone.
    let mut s = bare();
    s.set(param::DRIVE, 100.0);
    let y = tone(&mut s, 440.0, 0.01, 24000);
    assert!(db(amplitude(&y, 12000, 440.0) / 0.01).abs() < 0.2);
}

#[test]
fn extremes_stay_finite() {
    let mut s = instance::<JigVoc>();
    for p in [param::GATE_ON, param::LEVEL_ON] {
        s.set(p, 1.0);
    }
    s.set(param::DRIVE, 100.0);
    s.set(param::MUD, 12.0);
    s.set(param::AIR, 12.0);
    s.set(param::ESS_RANGE, 24.0);
    let x = noise(8);
    let y = s.run(48000, |n| if n % 1000 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [x(n), -x(n), 0.0, 0.0] });
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) < 10.0);
}
