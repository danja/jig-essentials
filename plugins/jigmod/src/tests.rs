// plugins/jigmod/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh(mode: f32) -> Box<Instance<JigMod>> {
    let mut s = instance::<JigMod>();
    s.set(param::MODE, mode);
    s
}

fn gain_at(s: &mut Instance<JigMod>, hz: f32) -> f32 {
    let x = sine(0.1, hz);
    let y = s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    db(amplitude(&y[0], 12000, hz) / 0.1)
}

#[test]
fn mix_zero_and_zero_depth_are_bit_transparent() {
    let (x, z) = (noise(1), noise(2));
    for mode in 0..3 {
        let mut s = fresh(mode as f32);
        s.set(param::MIX, 0.0);
        s.run(48000, |_| [0.0; 4]);
        let y = s.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
        assert!((0..4096).all(|n| y[0][n] == x(n) && y[1][n] == z(n)), "mode {mode}");
    }
    for mode in [3.0, 4.0] {
        let mut s = fresh(mode);
        s.set(param::DEPTH, 0.0);
        s.run(48000, |_| [0.0; 4]);
        let y = s.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
        assert!((0..4096).all(|n| y[0][n] == x(n) && y[1][n] == z(n)), "mode {mode}");
    }
}

#[test]
fn the_flangers_notches_are_where_the_delay_puts_them() {
    // 1 ms with no sweep: dry plus delayed, so notches at 500, 1500, 2500 Hz.
    let mut s = fresh(1.0);
    s.set(param::DEPTH, 0.0);
    s.set(param::DELAY, 1.0);
    s.run(24000, |_| [0.0; 4]);
    for notch in [500.0, 1500.0, 2500.0] {
        let g = gain_at(&mut s, notch);
        assert!(g < -20.0, "{notch}: {g}");
    }
    // Between them the dry and the delayed add: at a 50% mix, the original level.
    for peak in [1000.0, 2000.0] {
        assert!(gain_at(&mut s, peak).abs() < 0.3, "{peak}");
    }
}

#[test]
fn n_stages_give_n_over_two_notches() {
    for (step, stages) in [(0.0, 2usize), (1.0, 4), (2.0, 6), (4.0, 12)] {
        let mut s = fresh(2.0);
        s.set(param::DEPTH, 0.0);
        s.set(param::STAGES, step);
        s.run(24000, |_| [0.0; 4]);
        let freqs: Vec<f32> = (0..60).map(|k| 40.0 * 1.12f32.powi(k)).filter(|&f| f < 20000.0).collect();
        let response: Vec<f32> = freqs.iter().map(|&f| gain_at(&mut s, f)).collect();
        let notches = (1..response.len() - 1).filter(|&k| response[k] < response[k - 1] && response[k] < response[k + 1] && response[k] < -6.0).count();
        assert_eq!(notches, stages / 2, "{stages} stages: {response:?}");
    }
}

#[test]
fn tremolo_reaches_silence_at_the_trough_and_auto_pan_swings() {
    let mut s = fresh(3.0);
    s.set(param::DEPTH, 100.0);
    s.set(param::RATE_HZ, 2.0);
    s.set(param::SPREAD, 0.0);
    let y = s.run(48000, |_| [0.5, 0.5, 0.0, 0.0]);
    let (lo, hi) = (peak(&[y[0].iter().cloned().fold(f32::MAX, f32::min).abs()]), y[0].iter().cloned().fold(0.0f32, f32::max));
    assert!(lo < 0.001 && hi > 0.499, "{lo} {hi}");
    let mut s = fresh(4.0);
    s.set(param::DEPTH, 100.0);
    s.set(param::RATE_HZ, 2.0);
    let y = s.run(48000, |_| [0.5, 0.5, 0.0, 0.0]);
    // Fully left at one extreme of the sweep: the right is silent while the left is full.
    assert!(y[1].iter().any(|&v| v.abs() < 0.001) && y[0].iter().any(|&v| v.abs() < 0.001));
    assert!(y[0].iter().all(|&v| v <= 0.5 + 1e-6));
}

#[test]
fn flanger_and_phaser_feedback_stays_bounded() {
    for mode in [1.0, 2.0] {
        for feedback in [95.0, -95.0] {
            let mut s = fresh(mode);
            s.set(param::FEEDBACK, feedback);
            s.set(param::DELAY, 2.0);
            let x = noise(4);
            let y = s.run(10 * 48000, |n| [0.3 * x(n), 0.3 * x(n + 99), 0.0, 0.0]);
            assert!(y[0].iter().all(|v| v.is_finite()) && peak(&y[0]) < 40.0, "mode {mode} fb {feedback}: {}", peak(&y[0]));
        }
    }
}

#[test]
fn a_synced_lfo_is_the_same_in_any_block_size_and_after_a_jump() {
    let bpf = 2.0 / RATE as f64;
    let render = |start: f64, jump: Option<f64>, block: usize| {
        let mut s = fresh(3.0);
        s.set(param::SYNC, 1.0);
        s.set(param::DEPTH, 100.0);
        s.set(param::RATE_BEATS, 5.0);
        let (mut out, mut at, mut beat) = (Vec::new(), 0, start);
        while at < 48000 {
            if at == 24064 {
                if let Some(j) = jump {
                    beat = j;
                }
            }
            s.plugin.set_transport(&Transport { playing: true, beat, beats_per_frame: bpf, beats_per_bar: 4.0 });
            let size = block.min(48000 - at);
            out.extend_from_slice(&s.run(size, |_| [0.5, 0.5, 0.0, 0.0])[0]);
            at += size;
            beat += size as f64 * bpf;
        }
        out
    };
    let (a, b) = (render(0.2, None, 128), render(0.2, None, 64));
    assert!((0..48000).all(|n| (a[n] - b[n]).abs() < 1.0e-5));
    let jumped = render(0.0, Some(17.37), 128);
    let arrived = render(17.37 - 24064.0 * bpf, None, 128);
    assert!((24064..48000).all(|n| (jumped[n] - arrived[n]).abs() < 1.0e-5));
    // At 120 BPM a 1/4 LFO has its trough every beat: 24000 frames.
    let troughs: Vec<usize> = (1..a.len() - 1).filter(|&n| a[n] < a[n - 1] && a[n] <= a[n + 1]).collect();
    assert!(troughs.len() >= 1);
}

#[test]
fn chorus_voices_and_spread_widen_and_everything_stays_clean() {
    let mut s = fresh(0.0);
    // With two voices 180 degrees swaps them between the sides, so use 90.
    s.set(param::SPREAD, 90.0);
    s.set(param::DEPTH, 80.0);
    let x = sine(0.3, 440.0);
    let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    let diff: f32 = (24000..48000).map(|n| (y[0][n] - y[1][n]).powi(2)).sum::<f32>();
    assert!(diff > 1.0, "{diff}");
    for mode in 0..5 {
        let mut s = fresh(mode as f32);
        s.set(param::FEEDBACK, 90.0);
        let y = s.run(4800, |n| if n % 5 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.4, -0.4, 0.0, 0.0] });
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()), "mode {mode}");
    }
}

#[test]
fn the_phase_reading_follows_the_beat() {
    let bpf = 2.0 / RATE as f64;
    let mut s = fresh(3.0);
    s.set(param::SYNC, 1.0);
    s.set(param::RATE_BEATS, 5.0);
    s.set(param::SHAPE, 3.0);
    // A 1/4 LFO, a beat long: 1.25 beats in, the last sample is a quarter of the way through.
    s.plugin.set_transport(&Transport { playing: true, beat: 1.25 - 127.0 * bpf, beats_per_frame: bpf, beats_per_bar: 4.0 });
    s.run(128, |_| [0.0; 4]);
    let r = s.read();
    assert!((r[reading::PHASE] - 0.25).abs() < 1.0e-4, "{}", r[reading::PHASE]);
    // A ramp up at a quarter of its cycle is half way from -1 to 0.
    assert!((r[reading::POSITION] + 0.5).abs() < 1.0e-3, "{}", r[reading::POSITION]);
}
