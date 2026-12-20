// plugins/jigtrans/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigTrans>> {
    instance::<JigTrans>()
}

fn ms(t: f32) -> usize {
    (t * 0.001 * RATE) as usize
}

/// A 1 kHz sine that starts at `start`, with a decaying envelope of time constant 80 ms.
fn burst(level_db: f32, start: usize) -> impl Fn(usize) -> f32 {
    let amp = 10f32.powf(level_db / 20.0);
    move |n| {
        if n < start {
            0.0
        } else {
            let t = (n - start) as f32 / RATE;
            amp * (-t / 0.08).exp() * (2.0 * core::f32::consts::PI * 1000.0 * n as f32 / RATE).sin()
        }
    }
}

/// The gain in dB, from the RMS of output against input over a window.
fn window_gain(y: &[f32], x: &[f32], from: usize, to: usize) -> f32 {
    let e = |v: &[f32]| v[from..to].iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
    (10.0 * (e(y) / e(x)).log10()) as f32
}

fn render(s: &mut Instance<JigTrans>, level_db: f32) -> (Vec<f32>, Vec<f32>) {
    let x = burst(level_db, 4800);
    let input: Vec<f32> = (0..48000).map(&x).collect();
    let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    (input, y[0].clone())
}

#[test]
fn zero_attack_and_sustain_is_bit_transparent() {
    let mut s = fresh();
    let (x, z) = (noise(1), noise(2));
    let y = s.run(8192, |n| [x(n), z(n), 0.0, 0.0]);
    assert!((0..8192).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
}

#[test]
fn attack_lifts_the_onset_and_leaves_the_tail() {
    let mut s = fresh();
    s.set(param::ATTACK_GAIN, 6.0);
    let (x, y) = render(&mut s, -12.0);
    let onset = window_gain(&y, &x, 4800 + ms(3.0), 4800 + ms(8.0));
    assert!((onset - 6.0).abs() < 1.0, "{onset}");
    let tail = window_gain(&y, &x, 4800 + ms(300.0), 4800 + ms(400.0));
    assert!(tail.abs() < 0.5, "{tail}");
}

#[test]
fn sustain_lowers_the_tail_and_leaves_the_onset() {
    let mut s = fresh();
    s.set(param::SUSTAIN_GAIN, -12.0);
    let (x, y) = render(&mut s, -12.0);
    let onset = window_gain(&y, &x, 4800 + ms(3.0), 4800 + ms(8.0));
    assert!(onset.abs() < 1.0, "{onset}");
    let tail = window_gain(&y, &x, 4800 + ms(50.0), 4800 + ms(200.0));
    assert!(tail < -4.0, "{tail}");
}

#[test]
fn the_gain_does_not_depend_on_the_level() {
    let gains: Vec<Vec<f32>> = [-60.0, -20.0, 0.0]
        .iter()
        .map(|&level| {
            let mut s = fresh();
            s.set(param::ATTACK_GAIN, 9.0);
            s.set(param::SUSTAIN_GAIN, -9.0);
            let (x, y) = render(&mut s, level);
            (0..10).map(|k| window_gain(&y, &x, 4800 + ms(5.0 * k as f32) + 100, 4800 + ms(5.0 * k as f32 + 5.0))).collect()
        })
        .collect();
    for g in &gains[1..] {
        for (a, b) in gains[0].iter().zip(g) {
            assert!((a - b).abs() < 0.1, "{a} against {b}");
        }
    }
}

#[test]
fn the_detection_high_pass_lets_it_hear_past_the_bass() {
    // A steady 60 Hz note with a short 5 kHz click on it. Boosting the attack
    // changes the output by how much gain the click earns; with the bass in the
    // detector the click is a small change of level, with it filtered out the
    // click is the only thing the detector hears.
    let x = |n: usize| {
        let t = n as f32 / RATE;
        let click = if (24000..24000 + ms(5.0)).contains(&n) { 0.05 * (2.0 * core::f32::consts::PI * 5000.0 * t).sin() } else { 0.0 };
        0.5 * (2.0 * core::f32::consts::PI * 60.0 * t).sin() + click
    };
    let changed = |hpf: f32| {
        let (mut on, mut off) = (fresh(), fresh());
        on.set(param::ATTACK_GAIN, 12.0);
        on.set(param::DETECT_HPF, hpf);
        off.set(param::DETECT_HPF, hpf);
        let a = on.run(26000, |n| [x(n), x(n), 0.0, 0.0]);
        let b = off.run(26000, |n| [x(n), x(n), 0.0, 0.0]);
        (24000..24000 + ms(10.0)).map(|n| ((a[0][n] - b[0][n]) as f64).powi(2)).sum::<f64>().sqrt()
    };
    assert!(changed(500.0) > 2.0 * changed(50.0), "{} against {}", changed(500.0), changed(50.0));
}

#[test]
fn clip_keeps_peaks_at_zero_dbfs_and_reports_its_latency() {
    let mut s = fresh();
    s.set(param::ATTACK_GAIN, 15.0);
    s.set(param::CLIP, 2.0);
    assert!(s.plugin.latency() > 0);
    let x = sine(0.95, 440.0);
    let y = s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    // The oversampler's down-sampling filter overshoots a hard corner by about 0.1 dB.
    assert!(peak(&y[0]) <= 1.02, "{}", peak(&y[0]));
    s.set(param::CLIP, 0.0);
    assert_eq!(s.plugin.latency(), 0);
}

#[test]
fn mix_zero_is_the_input_even_with_clip_on() {
    let mut s = fresh();
    s.set(param::ATTACK_GAIN, 10.0);
    s.set(param::CLIP, 1.0);
    s.set(param::MIX, 0.0);
    s.run(48000, |_| [0.0; 4]);
    let x = noise(3);
    let delay = s.plugin.latency() as usize;
    let y = s.run(8192, |n| [x(n) * 0.5, x(n) * 0.5, 0.0, 0.0]);
    assert!((delay..8192).all(|n| y[0][n] == x(n - delay) * 0.5), "the dry path is not the delayed input");
}

#[test]
fn bad_input_is_silence_and_block_size_does_not_matter() {
    let mut s = fresh();
    s.set(param::ATTACK_GAIN, 6.0);
    s.run(480, |n| if n % 5 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.3, 0.3, 0.0, 0.0] });
    assert!(s.run(4800, |_| [0.3, 0.3, 0.0, 0.0])[0].iter().all(|v| v.is_finite()));
    let (x, z) = (noise(5), noise(6));
    let render = |chunks: &[usize]| {
        let mut s = fresh();
        s.set(param::ATTACK_GAIN, 6.0);
        s.set(param::SUSTAIN_GAIN, -6.0);
        let (mut out, mut at) = (Vec::new(), 0);
        for &c in chunks.iter().cycle() {
            if at >= 4000 {
                break;
            }
            out.extend_from_slice(&s.run(c, |k| [x(at + k) * 0.2, z(at + k) * 0.2, 0.0, 0.0])[0]);
            at += c;
        }
        out
    };
    let (a, b) = (render(&[128]), render(&[1, 37, 100, 7]));
    let n = a.len().min(b.len());
    assert_eq!(a[..n], b[..n]);
}
