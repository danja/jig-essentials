// plugins/jigcomp/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::instance;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<Comp>> {
    instance::<Comp>()
}

/// Settings that leave every band at unity.
fn unity(s: &mut Instance<Comp>) {
    for k in 0..BANDS as u32 {
        s.set(param::B1_RATIO + band::STRIDE * k, 1.0);
        s.set(param::B1_LOWER_MODE + band::STRIDE * k, 0.0);
    }
}

/// Run a stereo signal (and optionally a key) through; both output channels.
fn run(s: &mut Instance<Comp>, frames: usize, f: impl Fn(usize) -> [f32; 4]) -> [Vec<f32>; 2] {
    s.run(frames, f)
}

fn sine(amp: f32, hz: f32) -> impl Fn(usize) -> f32 {
    move |n| amp * (2.0 * core::f32::consts::PI * hz * n as f32 / RATE).sin()
}

/// Amplitude of `hz` over the last half of `y`, by correlation.
fn amplitude(y: &[f32], hz: f32) -> f32 {
    let tail = &y[y.len() / 2..];
    let (mut s, mut c) = (0.0f64, 0.0f64);
    let start = y.len() / 2;
    for (i, &v) in tail.iter().enumerate() {
        let w = 2.0 * core::f64::consts::PI * hz as f64 * (start + i) as f64 / RATE as f64;
        s += v as f64 * w.sin();
        c += v as f64 * w.cos();
    }
    (2.0 * (s * s + c * c).sqrt() / tail.len() as f64) as f32
}

fn db(x: f32) -> f32 {
    20.0 * x.log10()
}

#[test]
fn one_band_at_unity_is_bit_transparent() {
    let mut s = fresh();
    unity(&mut s);
    let (a, b) = (sine(0.9, 440.0), sine(0.3, 97.0));
    let out = run(&mut s, 9600, |n| [a(n), b(n), 0.0, 0.0]);
    for n in 0..9600 {
        assert_eq!(out[0][n], a(n));
        assert_eq!(out[1][n], b(n));
    }
}

#[test]
fn every_band_count_at_unity_is_flat() {
    for bands in 2..=4 {
        let mut s = fresh();
        unity(&mut s);
        s.set(param::BANDS, bands as f32);
        for hz in [50.0, 200.0, 1000.0, 5000.0, 15000.0] {
            let tone = sine(0.5, hz);
            let out = run(&mut s, 48000, |n| [tone(n), tone(n), 0.0, 0.0]);
            let a = amplitude(&out[0], hz);
            assert!(db(a / 0.5).abs() < 0.02, "{bands} bands at {hz} Hz: {} dB", db(a / 0.5));
        }
    }
}

#[test]
fn a_steady_tone_follows_the_static_curve() {
    // Threshold -20, 4:1, hard knee: a sine with peaks at -8 dB is 12 over
    // and comes out 3 over, at -17 dB.
    let mut s = fresh();
    s.set(param::B1_THRESHOLD, -20.0);
    s.set(param::B1_RATIO, 4.0);
    s.set(param::B1_KNEE, 0.0);
    let tone = sine(db_to_gain(-8.0), 1000.0);
    let out = run(&mut s, 48000, |n| [tone(n), tone(n), 0.0, 0.0]);
    let level = db(amplitude(&out[0], 1000.0));
    assert!((level + 17.0).abs() < 0.3, "{level}");
}

#[test]
fn makeup_output_and_mix() {
    let mut s = fresh();
    s.set(param::B1_THRESHOLD, -20.0);
    s.set(param::B1_RATIO, 4.0);
    s.set(param::B1_KNEE, 0.0);
    s.set(param::B1_MAKEUP, 5.0);
    s.set(param::OUTPUT, -2.0);
    let tone = sine(db_to_gain(-8.0), 1000.0);
    let out = run(&mut s, 48000, |n| [tone(n), tone(n), 0.0, 0.0]);
    let level = db(amplitude(&out[0], 1000.0));
    assert!((level - (-17.0 + 5.0 - 2.0)).abs() < 0.3, "{level}");

    // Half mix: the sum of -8 dB dry and -14 dB wet amplitudes, halved.
    let mut s = fresh();
    s.set(param::B1_THRESHOLD, -20.0);
    s.set(param::B1_KNEE, 0.0);
    s.set(param::MIX, 50.0);
    let out = run(&mut s, 48000, |n| [tone(n), tone(n), 0.0, 0.0]);
    let expected = 0.5 * (db_to_gain(-8.0) + db_to_gain(-17.0));
    let a = amplitude(&out[0], 1000.0);
    assert!(db(a / expected).abs() < 0.3, "{} vs {}", db(a), db(expected));
}

#[test]
fn bands_compress_only_their_own_range() {
    // Band 2 of 2 (above 1 kHz) compresses hard; band 1 is at unity. A loud
    // 100 Hz tone passes untouched, a loud 5 kHz tone is reduced.
    let mut s = fresh();
    unity(&mut s);
    s.set(param::BANDS, 2.0);
    s.set(param::CROSSOVER_LOW, 1000.0);
    s.set(param::B2_RATIO, 10.0);
    s.set(param::B2_THRESHOLD, -30.0);
    let (low, high) = (sine(0.5, 100.0), sine(0.5, 5000.0));
    let out = run(&mut s, 48000, |n| [low(n) + high(n), low(n) + high(n), 0.0, 0.0]);
    assert!(db(amplitude(&out[0], 100.0) / 0.5).abs() < 0.2);
    assert!(db(amplitude(&out[0], 5000.0) / 0.5) < -15.0);
}

#[test]
fn link_spreads_the_gain_and_no_link_keeps_channels_apart() {
    for (link, right_untouched) in [(0.0, true), (100.0, false)] {
        let mut s = fresh();
        s.set(param::B1_THRESHOLD, -20.0);
        s.set(param::B1_KNEE, 0.0);
        s.set(param::LINK, link);
        let (loud, quiet) = (sine(0.8, 300.0), sine(0.05, 300.0));
        let out = run(&mut s, 48000, |n| [loud(n), quiet(n), 0.0, 0.0]);
        let right = db(amplitude(&out[1], 300.0) / 0.05);
        assert_eq!(right.abs() < 0.05, right_untouched, "link {link}: right moved {right} dB");
    }
}

#[test]
fn a_connected_key_drives_the_gain() {
    // The main input is quiet, the key is loud: keyed, the main is reduced.
    let mut s = fresh();
    // The main input peaks at -26 dB, under the threshold; the key is far over.
    s.set(param::B1_THRESHOLD, -20.0);
    s.set(param::B1_RATIO, 10.0);
    let (main, key) = (sine(0.05, 440.0), sine(0.9, 100.0));
    let unkeyed = run(&mut s, 24000, |n| [main(n), main(n), key(n), key(n)]);
    assert!(db(amplitude(&unkeyed[0], 440.0) / 0.05).abs() < 0.05, "no key connected: the main keys itself");
    s.plugin.set_key_connected(true);
    let keyed = run(&mut s, 24000, |n| [main(n), main(n), key(n), key(n)]);
    assert!(db(amplitude(&keyed[0], 440.0) / 0.05) < -15.0);
}

#[test]
fn lookahead_delays_both_mix_paths_and_catches_the_start_of_a_burst() {
    let start = 16000;
    for (lookahead, delay) in [(0.0, 0), (5.0, 240), (10.0, 480)] {
        let render = |mix| {
            let mut s = fresh();
            s.set(param::LOOKAHEAD, lookahead);
            s.set(param::MIX, mix);
            s.set(param::B1_ATTACK, 1.0);
            assert_eq!(s.plugin.latency(), delay as u32);
            let [left, _] = run(&mut s, start + 1400, |n| {
                let x = if (start..start + 240).contains(&n) { 0.8 } else { 0.0 };
                [x, x, 0.0, 0.0]
            });
            left
        };
        let first = start + delay;
        let dry = render(0.0);
        let wet = render(100.0);
        let half = render(50.0);
        for path in [&dry, &wet, &half] {
            assert!(path[..first].iter().all(|&x| x == 0.0));
            assert!(path[first] > 0.0);
        }
        assert_eq!(dry[first], 0.8);
        assert!((half[first] - (dry[first] + wet[first]) * 0.5).abs() < 1e-6);
        if delay == 0 {
            assert!(wet[first] > 0.7);
        } else {
            assert!(wet[first] < 0.3);
        }
    }
}

#[test]
fn key_filters_reject_bass_and_treble_on_either_key_source() {
    for external in [false, true] {
        for (port, hz) in [(param::KEY_HPF, 30.0), (param::KEY_LPF, 16000.0)] {
            let mut s = fresh();
            s.plugin.set_key_connected(external);
            s.set(param::B1_THRESHOLD, -20.0);
            s.set(param::B1_KNEE, 0.0);
            let main = sine(if external { 0.05 } else { 0.8 }, if external { 440.0 } else { hz });
            let key = sine(0.8, hz);
            let signal = |n| [main(n), main(n), key(n), key(n)];
            let unfiltered = run(&mut s, 48000, signal);
            s.set(port, 4.0);
            let filtered = run(&mut s, 96000, signal);
            let main_hz = if external { 440.0 } else { hz };
            let main_level = if external { 0.05 } else { 0.8 };
            assert!(db(amplitude(&unfiltered[0], main_hz) / main_level) < -10.0);
            assert!(db(amplitude(&filtered[0], main_hz) / main_level).abs() < 0.15);
        }
    }
}

#[test]
fn mid_side_compresses_the_centre_alone() {
    // Loud in the middle, quiet at the sides; with link off in M/S, only the
    // middle is reduced, so the side component keeps its level.
    let mut s = fresh();
    s.set(param::STEREO_MODE, 1.0);
    s.set(param::LINK, 0.0);
    s.set(param::B1_THRESHOLD, -20.0);
    let (mid, side) = (sine(0.8, 200.0), sine(0.02, 3000.0));
    let out = run(&mut s, 48000, |n| [mid(n) + side(n), mid(n) - side(n), 0.0, 0.0]);
    let side_out: Vec<f32> = out[0].iter().zip(&out[1]).map(|(l, r)| (l - r) * 0.5).collect();
    let mid_out: Vec<f32> = out[0].iter().zip(&out[1]).map(|(l, r)| (l + r) * 0.5).collect();
    assert!(db(amplitude(&side_out, 3000.0) / 0.02).abs() < 0.1);
    assert!(db(amplitude(&mid_out, 200.0) / 0.8) < -5.0);
}

#[test]
fn the_lower_stage_lifts_or_lowers_quiet_signals() {
    for (mode, expected) in [(1.0, -40.0 - 20.0), (2.0, -40.0 + 10.0)] {
        // -40 dB peaks, 20 under a -20 lower threshold, at 2:1.
        let mut s = fresh();
        unity(&mut s);
        s.set(param::B1_LOWER_MODE, mode);
        s.set(param::B1_LOWER_THRESHOLD, -20.0);
        s.set(param::B1_LOWER_RATIO, 2.0);
        let tone = sine(db_to_gain(-40.0), 1000.0);
        let out = run(&mut s, 48000, |n| [tone(n), tone(n), 0.0, 0.0]);
        let level = db(amplitude(&out[0], 1000.0));
        assert!((level - expected).abs() < 0.5, "mode {mode}: {level}");
    }
}

#[test]
fn silence_and_extremes_stay_finite() {
    let mut s = fresh();
    s.set(param::BANDS, 4.0);
    for k in 0..BANDS as u32 {
        s.set(param::B1_RATIO + band::STRIDE * k, 20.0);
        s.set(param::B1_ATTACK + band::STRIDE * k, 0.1);
        s.set(param::B1_RELEASE + band::STRIDE * k, 5.0);
        s.set(param::B1_MAKEUP + band::STRIDE * k, 24.0);
        s.set(param::B1_LOWER_MODE + band::STRIDE * k, 2.0);
        s.set(param::B1_LOWER_RATIO + band::STRIDE * k, 8.0);
    }
    s.set(param::CROSSOVER_LOW, 2000.0);
    s.set(param::CROSSOVER_MID, 200.0);
    let square = |n: usize| if (n / 40) % 2 == 0 { 1.0 } else { -1.0 };
    let out = run(&mut s, 96000, |n| if n < 48000 { [square(n); 4] } else { [0.0; 4] });
    for c in 0..2 {
        assert!(out[c].iter().all(|v| v.is_finite() && v.abs() < 100.0));
        assert!(out[c][95000..].iter().all(|&v| v == 0.0), "silence after silence");
    }
}

#[test]
fn readings_report_each_band() {
    let mut s = fresh();
    s.set(param::B1_THRESHOLD, -20.0);
    s.set(param::B1_KNEE, 0.0);
    let tone = sine(db_to_gain(-8.0), 1000.0);
    run(&mut s, 24000, |n| [tone(n), tone(n), 0.0, 0.0]);
    let r = s.read().to_vec();
    assert!((r[reading::B1_LEAST_GAIN] + 9.0).abs() < 0.3, "{}", r[reading::B1_LEAST_GAIN]);
    assert!((r[reading::B1_LEVEL] + 8.0).abs() < 0.1, "{}", r[reading::B1_LEVEL]);
    assert_eq!(r[reading::SIDECHAIN], 0.0);
    assert!((db(r[reading::INPUT_PEAK]) + 8.0).abs() < 0.1);
}
