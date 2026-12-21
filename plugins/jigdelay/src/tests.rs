// plugins/jigdelay/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigDelay>> {
    let mut s = instance::<JigDelay>();
    // Free, 100 ms, clean, all wet but for the dry.
    s.set(param::SYNC, 0.0);
    s.set(param::TIME_MS, 100.0);
    s.set(param::MIX, 100.0);
    s.set(param::HIGH_CUT, 20000.0);
    s.set(param::LOW_CUT, 20.0);
    s.run(48000, |_| [0.0; 4]);
    s
}

fn impulse(s: &mut Instance<JigDelay>, frames: usize) -> [Vec<f32>; 2] {
    s.run(frames, |n| if n == 0 { [1.0, 1.0, 0.0, 0.0] } else { [0.0; 4] })
}

fn peaks(y: &[f32], above: f32) -> Vec<(usize, f32)> {
    (1..y.len() - 1).filter(|&n| y[n].abs() > above && y[n].abs() >= y[n - 1].abs() && y[n].abs() >= y[n + 1].abs()).map(|n| (n, y[n])).collect()
}

#[test]
fn an_impulse_comes_back_at_the_time_and_decays_by_the_feedback() {
    let mut s = fresh();
    s.set(param::FEEDBACK, 50.0);
    s.run(4800, |_| [0.0; 4]);
    let y = impulse(&mut s, 30000);
    let p = peaks(&y[0], 0.01);
    assert_eq!(p.len(), 6, "{p:?}");
    for (k, &(at, v)) in p.iter().enumerate() {
        assert!((at as i64 - 4800 * (k as i64 + 1)).abs() <= 1, "{k}: {at}");
        // A delay of an impulse by a fractional position keeps its height to a hair.
        assert!((v - 0.5f32.powi(k as i32)).abs() < 0.02, "{k}: {v}");
    }
}

#[test]
fn a_dry_mix_is_the_input_and_zero_feedback_is_a_single_echo() {
    let mut s = fresh();
    s.set(param::MIX, 0.0);
    s.set(param::FEEDBACK, 0.0);
    s.run(48000, |_| [0.0; 4]);
    let (x, z) = (noise(1), noise(2));
    let y = s.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
    assert!((0..4096).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
    let mut s = fresh();
    s.set(param::FEEDBACK, 0.0);
    s.run(4800, |_| [0.0; 4]);
    let y = impulse(&mut s, 20000);
    assert_eq!(peaks(&y[0], 0.01).len(), 1);
}

#[test]
fn ping_pong_alternates_the_sides() {
    let mut s = fresh();
    s.set(param::MODE, 1.0);
    s.set(param::FEEDBACK, 60.0);
    s.run(4800, |_| [0.0; 4]);
    let y = impulse(&mut s, 30000);
    let (l, r) = (peaks(&y[0], 0.01), peaks(&y[1], 0.01));
    // First on the left at 100 ms, then the right at 200 ms, then the left at 300 ms.
    assert!((l[0].0 as i64 - 4800).abs() <= 1 && (r[0].0 as i64 - 9600).abs() <= 1, "{l:?} {r:?}");
    assert!(l.len() >= 2 && (l[1].0 as i64 - 14400).abs() <= 1);
    assert!(y[1][4800].abs() < 1.0e-6);
}

#[test]
fn the_right_offset_moves_the_right_echo() {
    let mut s = fresh();
    s.set(param::OFFSET, 50.0);
    s.set(param::FEEDBACK, 0.0);
    s.run(24000, |_| [0.0; 4]);
    let y = impulse(&mut s, 20000);
    assert!((peaks(&y[0], 0.1)[0].0 as i64 - 4800).abs() <= 1);
    assert!((peaks(&y[1], 0.1)[0].0 as i64 - 7200).abs() <= 1);
}

#[test]
fn beat_time_follows_the_host_tempo() {
    let mut s = instance::<JigDelay>();
    s.set(param::MIX, 100.0);
    s.set(param::FEEDBACK, 0.0);
    // 1/4 note at 90 BPM: 0.6667 s = 32000 frames.
    s.plugin.set_transport(&Transport { playing: true, beat: 0.0, beats_per_frame: 1.5 / RATE as f64, beats_per_bar: 4.0 });
    s.run(100000, |_| [0.0; 4]);
    let y = impulse(&mut s, 40000);
    assert!((peaks(&y[0], 0.1)[0].0 as i64 - 32000).abs() <= 2, "{:?}", peaks(&y[0], 0.1));
}

#[test]
fn a_time_change_glides_and_does_not_click() {
    let mut s = fresh();
    s.set(param::FEEDBACK, 0.0);
    let x = sine(0.5, 220.0);
    let mut last = 0.0;
    let mut worst: f32 = 0.0;
    let mut at = 0;
    for ms in [100.0, 250.0, 60.0, 100.0] {
        s.set(param::TIME_MS, ms);
        for _ in 0..100 {
            let y = s.run(128, |n| [x(at + n), x(at + n), 0.0, 0.0]);
            at += 128;
            for &v in &y[0] {
                worst = worst.max((v - last).abs());
                last = v;
            }
        }
    }
    // 0.5 * 2 pi * 220 / 48000 = 0.0144 a sample; a glide up to a third of that adds pitch.
    assert!(worst < 0.035, "{worst}");
}

#[test]
fn the_feedback_filters_darken_each_repeat() {
    let level = |cut: f32| {
        let mut s = fresh();
        s.set(param::FEEDBACK, 80.0);
        s.set(param::HIGH_CUT, cut);
        s.run(4800, |_| [0.0; 4]);
        let x = sine(0.3, 8000.0);
        let y = s.run(48000, |n| if n < 4800 { [x(n), x(n), 0.0, 0.0] } else { [0.0; 4] });
        rms(&y[0][4800 * 4..4800 * 5])
    };
    assert!(level(2000.0) < 0.2 * level(20000.0), "{} {}", level(2000.0), level(20000.0));
}

#[test]
fn over_100_percent_feedback_stays_bounded_with_drive() {
    let mut s = fresh();
    s.set(param::FEEDBACK, 110.0);
    s.set(param::DRIVE, 12.0);
    let x = sine(0.5, 330.0);
    let y = s.run(240000, |n| if n < 2000 { [x(n), x(n), 0.0, 0.0] } else { [0.0; 4] });
    assert!(y[0].iter().all(|v| v.is_finite()) && peak(&y[0]) < 4.0, "{}", peak(&y[0]));
    assert!(peak(&y[0][200000..]) > 0.05, "it should keep ringing");
}

#[test]
fn freeze_holds_what_is_in_the_line_and_takes_no_new_input() {
    let mut s = fresh();
    s.set(param::FEEDBACK, 30.0);
    let x = sine(0.4, 500.0);
    s.run(4800, |n| [x(n), x(n), 0.0, 0.0]);
    s.set(param::FREEZE, 1.0);
    let held = s.run(96000, |n| [0.5 * (n as f32 * 0.37).sin(), 0.0, 0.0, 0.0]);
    let (a, b) = (rms(&held[0][20000..30000]), rms(&held[0][80000..90000]));
    assert!(a > 0.05 && (a - b).abs() < 0.2 * a, "{a} {b}");
    // And the loud new input did not get in: the frozen loop is the 500 Hz sine's.
    assert!(amplitude(&held[0], 60000, 500.0) > 0.3 * 1.0);
}

#[test]
fn the_duck_lowers_the_repeats_while_the_input_is_loud() {
    let ring = |duck: f32| {
        let mut s = fresh();
        s.set(param::FEEDBACK, 0.0);
        s.set(param::DUCK, duck);
        let x = sine(0.5, 400.0);
        let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
        amplitude(&y[0], 24000, 400.0)
    };
    assert!(ring(18.0) < 0.2 * ring(0.0), "{} {}", ring(18.0), ring(0.0));
}

#[test]
fn wow_and_flutter_move_the_pitch_and_zero_does_not() {
    let wobble = |wow: f32, flutter: f32| {
        let mut s = fresh();
        s.set(param::FEEDBACK, 0.0);
        s.set(param::WOW, wow);
        s.set(param::FLUTTER, flutter);
        let x = sine(0.5, 1000.0);
        let y = s.run(96000, |n| [x(n), x(n), 0.0, 0.0]);
        // The echo is a pure sine only if its time holds still: compare it to the 1 kHz sine.
        let tail = &y[0][48000..];
        let a = amplitude(tail, 0, 1000.0);
        (a, rms(tail) * 2f32.sqrt())
    };
    let (still, total) = wobble(0.0, 0.0);
    assert!((still - total).abs() < 0.005 * total);
    let (moved, total) = wobble(100.0, 100.0);
    assert!(moved < 0.9 * total, "{moved} {total}");
}

#[test]
fn bad_input_is_silence_and_block_size_does_not_matter() {
    let mut s = fresh();
    s.set(param::FEEDBACK, 90.0);
    s.run(480, |n| if n % 5 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.3, 0.3, 0.0, 0.0] });
    assert!(s.run(48000, |_| [0.0; 4])[0].iter().all(|v| v.is_finite()));
    let (x, z) = (noise(5), noise(6));
    let render = |chunks: &[usize]| {
        let mut s = fresh();
        s.set(param::FEEDBACK, 70.0);
        s.set(param::WOW, 40.0);
        s.set(param::DRIVE, 6.0);
        s.set(param::MODE, 1.0);
        let (mut out, mut at) = (Vec::new(), 0);
        for &c in chunks.iter().cycle() {
            if at >= 12000 {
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

#[test]
fn right_time_can_follow_its_own_clock() {
    let mut s = fresh();
    s.set(param::FEEDBACK, 0.0);
    s.set(param::OFFSET, 50.0);
    s.set(param::RIGHT_MODE, 1.0);
    s.set(param::RIGHT_MS, 25.0);
    s.run(24000, |_| [0.0; 4]);
    let y = impulse(&mut s, 10000);
    assert_eq!(peaks(&y[0], 0.1), vec![(4800, 1.0)]);
    assert_eq!(peaks(&y[1], 0.1), vec![(1200, 1.0)]);
    s.set(param::RIGHT_MODE, 2.0);
    s.set(param::RIGHT_BEATS, 5.0);
    s.plugin.set_transport(&Transport { playing: true, beat: 0.0, beats_per_frame: 1.5 / RATE as f64, beats_per_bar: 4.0 });
    s.run(48000, |_| [0.0; 4]);
    let y = impulse(&mut s, 18000);
    assert_eq!(peaks(&y[0], 0.1), vec![(4800, 1.0)]);
    assert_eq!(peaks(&y[1], 0.1), vec![(16000, 1.0)]);
    assert!((s.read()[reading::RIGHT_TIME] - 1000.0 / 3.0).abs() < 0.01);
}

#[test]
fn drive_reduces_folded_harmonics_without_moving_the_repeats() {
    let mut base = 0.0;
    for setting in 0..=3 {
        let mut s = fresh();
        s.set(param::OVERSAMPLING, setting as f32);
        s.set(param::DRIVE, 9.0);
        s.run(12000, |_| [0.0; 4]);
        let y = impulse(&mut s, 12000);
        for at in [4800, 9600] {
            let peak_at = (at - 64..=at + 64).max_by(|&a, &b| y[0][a].abs().total_cmp(&y[0][b].abs())).unwrap();
            assert_eq!(peak_at, at);
        }
        let x = sine(0.7, 10000.0);
        let y = s.run(14400, |n| if n < 4800 { [0.0, x(n), 0.0, 0.0] } else { [0.0; 4] });
        // The second echo has passed through Drive once. A 30 kHz third
        // harmonic folds to 18 kHz when processing at the base rate.
        let echo = &y[1][10080..13920];
        let fundamental = amplitude(echo, 0, 10000.0);
        assert!(fundamental > 0.2);
        let folded = amplitude(echo, 0, 18000.0) / fundamental;
        if setting == 0 {
            base = folded;
            assert!(base > 0.05);
        } else {
            assert!(folded < base * 0.1, "setting {setting}: {folded} vs {base}");
        }
    }
}
