// plugins/jigglue/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigGlue>> {
    instance::<JigGlue>()
}

/// The soft-knee curve written out independently of GainComputer.
fn expected_gain(level: f32, threshold: f32, ratio: f32) -> f32 {
    let over = level - threshold;
    let slope = 1.0 / ratio - 1.0;
    if over < -3.0 {
        0.0
    } else if over > 3.0 {
        slope * over
    } else {
        slope * (over + 3.0).powi(2) / 12.0
    }
}

/// Gain in dB at each sample, from a constant (DC) input run through: the
/// ratio of output to input, which for a DC key is the gain exactly.
fn gain_trace(s: &mut Instance<JigGlue>, levels: &[(usize, f32)]) -> Vec<f32> {
    let mut trace = Vec::new();
    for &(frames, amp) in levels {
        let y = s.run(frames, |_| [amp, amp, 0.0, 0.0]);
        trace.extend(y[0].iter().map(|&v| db(v / amp)));
    }
    trace
}

fn ms(t: f32) -> usize {
    (t * 0.001 * RATE) as usize
}

#[test]
fn at_threshold_zero_it_is_transparent() {
    let mut s = fresh();
    s.set(param::THRESHOLD, 0.0);
    let x = sine(0.5, 440.0); // -6 dBFS, outside the knee
    let y = s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!(db(amplitude(&y[0], 12000, 440.0) / 0.5).abs() < 0.01);
}

#[test]
fn mix_zero_is_the_input_exactly() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -40.0);
    s.set(param::MIX, 0.0);
    s.run(48000, |_| [0.0; 4]);
    let (x, z) = (noise(1), noise(2));
    let y = s.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
    let first = (0..4096).find(|&n| y[0][n] != x(n) || y[1][n] != z(n));
    assert!(first.is_none(), "{first:?}: {:?} against {:?}", first.map(|n| y[0][n]), first.map(x));
}

#[test]
fn the_static_curve_follows_the_soft_knee() {
    for (step, ratio) in [(0.0, 2.0), (1.0, 4.0), (2.0, 10.0)] {
        for threshold in [-30.0, -12.0] {
            for level in (-60..=0).step_by(3) {
                let mut s = fresh();
                s.set(param::THRESHOLD, threshold);
                s.set(param::RATIO, step);
                s.set(param::ATTACK, 0.0);
                s.set(param::RELEASE, 1.0);
                let amp = 10f32.powf(level as f32 / 20.0);
                let x = sine(amp, 1000.0);
                let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
                let got = db(amplitude(&y[0], 24000, 1000.0) / amp);
                let want = expected_gain(level as f32, threshold, ratio);
                assert!((got - want).abs() < 0.25, "ratio {ratio}, threshold {threshold}, level {level}: {got} against {want}");
            }
        }
    }
}

#[test]
fn attack_and_release_times_are_the_settings() {
    // Compressing a DC level to a fixed depth: -20 dB threshold, 10:1, a
    // level of -6 dB is 14 over, so 12.6 dB of reduction.
    let depth = expected_gain(-6.0, -20.0, 10.0);
    for (attack_step, attack) in [(2.0, 1.0), (3.0, 3.0), (4.0, 10.0)] {
        let mut s = fresh();
        s.set(param::THRESHOLD, -20.0);
        s.set(param::RATIO, 2.0);
        s.set(param::ATTACK, attack_step);
        s.set(param::RELEASE, 1.0);
        let t = gain_trace(&mut s, &[(4800, 0.0001), (4800, 0.5)]);
        // One time constant in: 63% of the way.
        let at = t[4800 + ms(attack)];
        assert!((at / depth - 0.632).abs() < 0.07, "attack {attack} ms: {at} of {depth}");
    }
    for (release_step, release) in [(0.0, 100.0), (1.0, 300.0), (2.0, 600.0)] {
        let mut s = fresh();
        s.set(param::THRESHOLD, -20.0);
        s.set(param::RATIO, 2.0);
        s.set(param::ATTACK, 0.0);
        s.set(param::RELEASE, release_step);
        let t = gain_trace(&mut s, &[(48000, 0.5), (96000, 0.0001)]);
        let at = t[48000 + ms(release)];
        // Released to 37% of the depth.
        assert!((at / depth - 0.368).abs() < 0.07, "release {release} ms: {at} of {depth}");
    }
}

#[test]
fn auto_release_follows_how_long_it_has_compressed() {
    let depth = expected_gain(-6.0, -20.0, 2.0);
    let mut transient = fresh();
    let mut sustained = fresh();
    for s in [&mut transient, &mut sustained] {
        s.set(param::THRESHOLD, -20.0);
        s.set(param::ATTACK, 2.0);
        s.set(param::RELEASE, 4.0);
    }
    let a = gain_trace(&mut transient, &[(ms(10.0), 0.5), (48000, 0.0001)]);
    let b = gain_trace(&mut sustained, &[(96000, 0.5), (96000, 0.0001)]);
    assert!(depth < -5.0);
    let recovered = |t: &[f32], from: usize| (from..t.len()).find(|&n| t[n] > -1.0).map(|n| n - from);
    let fast = recovered(&a, ms(10.0)).unwrap();
    let slow = recovered(&b, 96000).unwrap();
    assert!(fast < ms(100.0), "a transient took {fast} samples");
    assert!(slow > ms(400.0), "sustained compression took {slow} samples");
}

#[test]
fn the_channels_are_linked() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -20.0);
    s.set(param::ATTACK, 0.0);
    // Left loud and right quiet: both come out by the same factor.
    let y = s.run(9600, |_| [0.5, 0.001, 0.0, 0.0]);
    let (l, r) = (db(y[0][9599] / 0.5), db(y[1][9599] / 0.001));
    assert!(l < -3.0 && (l - r).abs() < 1.0e-4, "{l} and {r}");
}

#[test]
fn the_key_high_pass_stops_bass_driving_it() {
    let reduction = |step: f32| {
        let mut s = fresh();
        s.set(param::THRESHOLD, -30.0);
        s.set(param::RATIO, 2.0);
        s.set(param::KEY_HPF, step);
        let x = sine(0.5, 40.0);
        let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
        -db(amplitude(&y[0], 24000, 40.0) / 0.5)
    };
    let (off, filtered) = (reduction(0.0), reduction(4.0));
    assert!(off > 3.0, "{off}");
    assert!(off - filtered >= 12.0, "{off} against {filtered}");
}

#[test]
fn a_connected_key_drives_it_in_place_of_the_input() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -20.0);
    s.set(param::ATTACK, 0.0);
    let quiet = s.run(9600, |_| [0.01, 0.01, 0.5, 0.5]);
    assert_eq!(quiet[0][9599], 0.01, "no key connected: the main input drives");
    s.plugin.set_key_connected(true);
    let ducked = s.run(9600, |_| [0.01, 0.01, 0.5, 0.5]);
    assert!(db(ducked[0][9599] / 0.01) < -3.0);
}

#[test]
fn makeup_is_added_after_compression() {
    let mut s = fresh();
    s.set(param::THRESHOLD, 0.0);
    s.set(param::MAKEUP, 6.0);
    let x = sine(0.1, 440.0);
    let y = s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!((db(amplitude(&y[0], 12000, 440.0) / 0.1) - 6.0).abs() < 0.05);
}

#[test]
fn a_changed_release_does_not_click() {
    // Switching between Auto and a stepped release glides, not jumps.
    let mut s = fresh();
    s.set(param::THRESHOLD, -30.0);
    let x = sine(0.5, 220.0);
    let mut worst: f32 = 0.0;
    let mut last = 0.0;
    let mut at = 0;
    for step in [0.0, 4.0, 1.0, 4.0] {
        s.set(param::RELEASE, step);
        for _ in 0..100 {
            let y = s.run(128, |n| [x(at + n), x(at + n), 0.0, 0.0]);
            at += 128;
            for &v in &y[0] {
                worst = worst.max((v - last).abs());
                last = v;
            }
        }
    }
    // A 220 Hz sine of 0.5 moves 0.0144 a sample at its fastest.
    assert!(worst < 0.0144 * 1.3, "{worst}");
}

#[test]
fn bad_input_is_silence_not_a_stuck_gain() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -20.0);
    s.run(480, |n| if n % 7 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.3, 0.3, 0.0, 0.0] });
    let y = s.run(48000, |_| [0.001, 0.001, 0.0, 0.0]);
    assert!(y[0].iter().all(|v| v.is_finite()));
    assert!(db(y[0][47999] / 0.001).abs() < 0.1);
}

#[test]
fn block_size_does_not_matter() {
    let (x, z) = (noise(5), noise(6));
    let mut whole = fresh();
    whole.set(param::THRESHOLD, -24.0);
    let a = whole.run(2000, |n| [x(n), z(n), 0.0, 0.0]);
    let mut parts = fresh();
    parts.set(param::THRESHOLD, -24.0);
    let mut b: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
    let mut at = 0;
    for size in [1, 37, 100, 7, 128, 1000, 727] {
        let y = parts.run(size, |n| [x(at + n), z(at + n), 0.0, 0.0]);
        at += size;
        b[0].extend(y[0].iter());
        b[1].extend(y[1].iter());
    }
    let worst = (0..2000).map(|i| (a[0][i] - b[0][i]).abs().max((a[1][i] - b[1][i]).abs())).fold(0.0f32, f32::max);
    let first = (0..2000).find(|&i| a[0][i] != b[0][i]);
    assert_eq!(a[0], b[0], "worst {worst}, first difference at {first:?}");
}

#[test]
fn it_reports_reduction_and_levels_for_the_meters() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -20.0);
    let x = sine(0.5, 440.0);
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    let r = s.read().to_vec();
    assert!(r[reading::REDUCTION] < -3.0 && r[reading::REDUCTION] > -12.0, "{}", r[reading::REDUCTION]);
    assert!((r[reading::INPUT_PEAK] - 0.5).abs() < 0.01);
    assert!(r[reading::OUTPUT_PEAK] < r[reading::INPUT_PEAK]);
}

#[test]
fn the_history_holds_the_last_snapshots_oldest_first() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -30.0);
    s.set(param::ATTACK, 0.0);
    s.set(param::RELEASE, 1.0);
    let quiet = 0.0001;
    let loud = 0.5;
    // Twenty quiet snapshots, five loud, three quiet: the 24-slot window holds
    // the last sixteen quiet snapshots and all eight around the loud passage.
    let mut reductions = Vec::new();
    for (count, amp) in [(20, quiet), (5, loud), (3, quiet)] {
        for _ in 0..count {
            s.run(4800, |_| [amp, amp, 0.0, 0.0]);
            reductions.push(s.read()[reading::REDUCTION]);
        }
    }
    let r = s.readings;
    let start = reading::OUTPUT_PEAK + 1;
    assert_eq!(reductions.len(), 28);
    let history = &r[start..start + HISTORY];
    assert!(history[..16].iter().all(|&v| v == 0.0), "earlier quiet snapshots: {history:?}");
    // The first quiet interval inherits the gain at the end of the loud one.
    assert!(history[16..22].iter().all(|&v| v < -3.0), "loud snapshots: {history:?}");
    assert!(history[22] > history[21] && history[23] > history[22], "recovery: {history:?}");
    assert_eq!(history[0], reductions[4], "oldest kept is the fifth snapshot");
    assert_eq!(history[16], reductions[20], "first loud snapshot");
    assert_eq!(history[20], reductions[24], "last loud snapshot");
    assert_eq!(history[HISTORY - 1], reductions[27], "newest is the last snapshot");
}
