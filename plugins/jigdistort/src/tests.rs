// plugins/jigdistort/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

fn fresh() -> Box<Instance<JigDistort>> {
    let mut s = instance::<JigDistort>();
    s.set(param::AUTO_GAIN, 0.0);
    s
}

fn render(s: &mut Instance<JigDistort>, hz: f32, amp: f32, frames: usize) -> Vec<f32> {
    let x = sine(amp, hz);
    s.run(frames, |n| [x(n), x(n), 0.0, 0.0])[0].clone()
}

#[test]
fn the_latency_is_true_and_the_clean_path_is_aligned() {
    for oversampling in [0.0, 1.0, 2.0] {
        let mut s = fresh();
        s.set(param::OVERSAMPLING, oversampling);
        s.set(param::MODE, 2.0);
        s.set(param::DRIVE, 0.0);
        s.run(9600, |_| [0.0; 4]);
        // The shaped path's impulse peaks at the reported latency.
        let y = s.run(400, |n| if n == 0 { [0.1, 0.1, 0.0, 0.0] } else { [0.0; 4] });
        let at = (0..400).max_by(|&a, &b| y[0][a].abs().total_cmp(&y[0][b].abs())).unwrap();
        assert!((at as i64 - s.plugin.latency() as i64).abs() <= 1, "oversampling {oversampling}: peak at {at}");
        // Mix 0 is the input delayed by the latency, exactly.
        let mut s = fresh();
        s.set(param::OVERSAMPLING, oversampling);
        s.set(param::MIX, 0.0);
        s.run(24000, |_| [0.0; 4]);
        let x = noise(3);
        let y = s.run(4096, |n| [x(n), x(n), 0.0, 0.0]);
        let l = s.plugin.latency() as usize;
        assert!((l..4096).all(|n| y[0][n] == x(n - l)), "oversampling {oversampling}");
    }
    // Crush has the same latency.
    let mut s = fresh();
    s.set(param::MODE, 6.0);
    s.set(param::BITS, 24.0);
    s.set(param::DRIVE, 0.0);
    s.run(9600, |_| [0.0; 4]);
    let y = s.run(400, |n| if n == 0 { [0.5, 0.5, 0.0, 0.0] } else { [0.0; 4] });
    let at = (0..400).max_by(|&a, &b| y[0][a].abs().total_cmp(&y[0][b].abs())).unwrap();
    assert!((at as i64 - 39).abs() <= 1, "{at}");
}

/// The size of the harmonic `k` of a tone at `hz`, and of everything else, by correlation over a second.
fn harmonic(y: &[f32], hz: f32, k: usize) -> f32 {
    amplitude(y, 0, hz * k as f32)
}

#[test]
fn soft_clip_at_low_level_is_clean() {
    let mut s = fresh();
    s.set(param::MODE, 2.0);
    s.set(param::DRIVE, 0.0);
    let y = render(&mut s, 1000.0, 0.01, 96000);
    let y = &y[48000..];
    let thd = (2..6).map(|k| harmonic(y, 1000.0, k).powi(2)).sum::<f32>().sqrt() / harmonic(y, 1000.0, 1);
    assert!(thd < 0.001, "{thd}");
}

#[test]
fn the_harmonics_that_fold_back_are_far_down() {
    // 3.1 kHz at 0 dBFS with 24 dB of drive. Every harmonic above Nyquist folds to a
    // multiple of 100 Hz; find where, and measure them against the fundamental.
    let hz = 3100.0;
    let worst = |oversampling: f32| {
        let mut s = fresh();
        s.set(param::MODE, 4.0);
        s.set(param::DRIVE, 24.0);
        s.set(param::OVERSAMPLING, oversampling);
        let y = render(&mut s, hz, 1.0, 96000);
        let y = &y[48000..];
        let fundamental = amplitude(y, 0, hz);
        let mut worst: f32 = 0.0;
        for k in 2..40usize {
            let f = hz as f64 * k as f64;
            if f < 24000.0 {
                continue;
            }
            // Fold about the sample rate, then about Nyquist.
            let folded = f % 48000.0;
            let alias = if folded > 24000.0 { 48000.0 - folded } else { folded };
            // Skip any that land on a real harmonic.
            if (1..8).any(|j| (alias - hz as f64 * j as f64).abs() < 50.0) {
                continue;
            }
            worst = worst.max(amplitude(y, 0, alias as f32) / fundamental);
        }
        db(worst)
    };
    let (two, four) = (worst(0.0), worst(1.0));
    assert!(worst(2.0) < -60.0);
    assert!(four < -60.0, "4x: {four} dB");
    assert!(four < two + 3.0, "4x {four} against 2x {two}");
}

#[test]
fn auto_gain_is_right_from_the_first_note() {
    // At the start and after a long rest there is no level to go by yet, and the first note used to come out at the full gain of the drive.
    let mut s = instance::<JigDistort>();
    s.set(param::MODE, 1.0);
    s.set(param::DRIVE, 18.0);
    let peak = |y: &[f32]| y.iter().fold(0.0f32, |top, v| top.max(v.abs()));
    for rest in [48000, 12 * 48000] {
        s.run(rest, |_| [0.0; 4]);
        let y = render(&mut s, 220.0, 0.15, 48000);
        let (first, settled) = (peak(&y[..4800]), peak(&y[24000..]));
        assert!(first < settled * 1.3 && first > settled * 0.7, "after {rest} frames: {first} and then {settled}");
    }
}

#[test]
fn auto_gain_holds_the_level_across_the_drive_range() {
    for mode in 0..6 {
        for drive in [0.0, 12.0, 24.0, 48.0] {
            let mut s = instance::<JigDistort>();
            s.set(param::MODE, mode as f32);
            s.set(param::DRIVE, drive);
            let x = noise(9);
            let y = s.run(6 * 48000, |n| [0.1 * x(n), 0.1 * x(n + 777), 0.0, 0.0]);
            let level = rms(&y[0][4 * 48000..]);
            let input = 0.1 * rms(&(0..48000).map(|n| x(n)).collect::<Vec<_>>());
            assert!((db(level / input)).abs() < 1.5, "mode {mode}, drive {drive}: {} dB", db(level / input));
        }
    }
}

#[test]
fn bias_makes_even_harmonics_and_the_dc_is_removed() {
    let mut s = fresh();
    s.set(param::MODE, 0.0);
    s.set(param::DRIVE, 12.0);
    let plain = render(&mut s, 1000.0, 0.5, 96000);
    let mut s = fresh();
    s.set(param::MODE, 0.0);
    s.set(param::DRIVE, 12.0);
    s.set(param::BIAS, 60.0);
    let biased = render(&mut s, 1000.0, 0.5, 96000);
    let (p, b) = (harmonic(&plain[48000..], 1000.0, 2), harmonic(&biased[48000..], 1000.0, 2));
    assert!(p < 0.001 && b > 0.01, "{p} {b}");
    let mean = biased[48000..].iter().sum::<f32>() / 48000.0;
    assert!(mean.abs() < 0.002, "{mean}");
}

#[test]
fn crush_quantises_and_holds() {
    let mut s = fresh();
    s.set(param::MODE, 6.0);
    s.set(param::DRIVE, 0.0);
    s.set(param::BITS, 3.0);
    s.set(param::DOWNSAMPLE, 4.0);
    let x = sine(0.9, 440.0);
    let y = s.run(4800, |n| [x(n), x(n), 0.0, 0.0])[0].clone();
    let steps: std::collections::BTreeSet<i32> = y[200..].iter().map(|v| (v * 4.0 * 1000.0).round() as i32).collect();
    // 3 bits: levels at multiples of 1/4, from -1 to 1.
    assert!(steps.len() <= 9 && steps.len() >= 4, "{steps:?}");
    // Held four at a time.
    let changes = y[200..].windows(2).filter(|w| w[0] != w[1]).count();
    assert!(changes < (4600 / 4) + 2, "{changes}");
}

#[test]
fn fold_wraps_over_and_the_tone_tilts() {
    let mut s = fresh();
    s.set(param::MODE, 5.0);
    s.set(param::DRIVE, 12.0);
    let y = render(&mut s, 300.0, 0.5, 24000);
    assert!(peak(&y) <= 1.05);
    let bright = |tone: f32| {
        let mut s = fresh();
        s.set(param::MODE, 0.0);
        s.set(param::DRIVE, 0.0);
        s.set(param::TONE, tone);
        s.run(48000, |_| [0.0; 4]);
        let hi = render(&mut s, 8000.0, 0.01, 48000);
        let lo = render(&mut s, 125.0, 0.01, 48000);
        db(amplitude(&hi, 24000, 8000.0) / amplitude(&lo, 24000, 125.0))
    };
    assert!(bright(100.0) > bright(0.0) + 12.0 && bright(-100.0) < bright(0.0) - 12.0, "{} {} {}", bright(-100.0), bright(0.0), bright(100.0));
}

#[test]
fn bad_input_extremes_and_block_sizes() {
    for mode in 0..7 {
        let mut s = instance::<JigDistort>();
        s.set(param::MODE, mode as f32);
        s.set(param::DRIVE, 48.0);
        let y = s.run(4800, |n| if n % 7 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.9, -0.9, 0.0, 0.0] });
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()), "mode {mode}");
        assert!(peak(&y[0]) < 100.0, "mode {mode}: {}", peak(&y[0]));
    }
    let (x, z) = (noise(5), noise(6));
    let render = |chunks: &[usize]| {
        let mut s = fresh();
        s.set(param::MODE, 1.0);
        s.set(param::BIAS, 30.0);
        s.set(param::TONE, 50.0);
        let (mut out, mut at) = (Vec::new(), 0);
        for &c in chunks.iter().cycle() {
            if at >= 6000 {
                break;
            }
            out.extend_from_slice(&s.run(c, |k| [x(at + k) * 0.3, z(at + k) * 0.3, 0.0, 0.0])[0]);
            at += c;
        }
        out
    };
    let (a, b) = (render(&[128]), render(&[1, 37, 100, 7]));
    let n = a.len().min(b.len());
    assert_eq!(a[..n], b[..n]);
}

#[test]
fn the_input_peak_is_read_and_cleared() {
    let mut s = fresh();
    render(&mut s, 440.0, 0.5, 4800);
    let r = s.read();
    assert!((r[reading::INPUT_PEAK] - 0.5).abs() < 0.01, "{}", r[reading::INPUT_PEAK]);
    s.run(4800, |_| [0.0; 4]);
    assert_eq!(s.read()[reading::INPUT_PEAK], 0.0);
    // After the pre cuts: a low cut at 1 kHz takes most of a 50 Hz tone out.
    s.set(param::PRE_LOW_CUT, 1000.0);
    render(&mut s, 50.0, 0.5, 9600);
    s.read();
    render(&mut s, 50.0, 0.5, 4800);
    assert!(s.read()[reading::INPUT_PEAK] < 0.01);
}
