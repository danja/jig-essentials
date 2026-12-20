// plugins/jigtilt/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

fn fresh() -> Box<Instance<JigTilt>> {
    instance::<JigTilt>()
}

/// Gain in dB of a steady sine at `hz`, measured after the settings settle.
fn gain_at(s: &mut Instance<JigTilt>, hz: f32) -> f32 {
    let x = sine(0.25, hz);
    let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    db(amplitude(&y[0], 24000, hz) / 0.25)
}

/// What the tilt control means: dB per octave about the pivot, clamped.
fn line(pivot: f32, slope: f32, hz: f32) -> f32 {
    (slope * (hz / pivot).log2()).clamp(-18.0, 18.0)
}

#[test]
fn the_default_is_bit_transparent() {
    let mut s = fresh();
    let (x, z) = (noise(1), noise(2));
    let y = s.run(8192, |n| [x(n), z(n), 0.0, 0.0]);
    assert!((0..8192).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
}

#[test]
fn the_tilt_follows_its_line_about_the_pivot() {
    for (pivot, slope) in [(1000.0, 1.5), (1000.0, -1.5), (1000.0, 4.0), (300.0, -4.0), (5000.0, 3.0)] {
        let mut s = fresh();
        s.set(param::PIVOT, pivot);
        s.set(param::TILT, slope);
        // The first run lets the glide finish.
        gain_at(&mut s, 1000.0);
        for hz in [100.0, 250.0, 1000.0, 4000.0, 10000.0, 16000.0] {
            let want = line(pivot, slope, hz);
            let got = gain_at(&mut s, hz);
            // Near the clamp the line turns a corner no ladder of shelves follows.
            let tolerance = if (want.abs() - 18.0).abs() < 1.5 * slope.abs() { 3.0 } else { 0.6 };
            assert!((got - want).abs() < tolerance, "pivot {pivot} slope {slope} at {hz}: {got} for {want}");
        }
    }
}

#[test]
fn the_pivot_is_not_moved() {
    for slope in [-6.0, -2.0, 3.0, 6.0] {
        let mut s = fresh();
        s.set(param::PIVOT, 2000.0);
        s.set(param::TILT, slope);
        gain_at(&mut s, 2000.0);
        assert!(gain_at(&mut s, 2000.0).abs() < 0.05, "slope {slope}");
    }
}

#[test]
fn positive_tilt_brightens_and_negative_darkens() {
    let mut s = fresh();
    s.set(param::TILT, 2.0);
    gain_at(&mut s, 100.0);
    assert!(gain_at(&mut s, 8000.0) > 3.0 && gain_at(&mut s, 125.0) < -3.0);
    s.set(param::TILT, -2.0);
    gain_at(&mut s, 100.0);
    assert!(gain_at(&mut s, 8000.0) < -3.0 && gain_at(&mut s, 125.0) > 3.0);
}

#[test]
fn both_channels_get_the_same_curve() {
    let mut s = fresh();
    s.set(param::TILT, 3.0);
    s.set(param::LOW_CUT, 3.0);
    let x = noise(5);
    let y = s.run(8192, |n| [x(n), x(n), 0.0, 0.0]);
    assert_eq!(y[0], y[1]);
}

#[test]
fn the_cuts_cut() {
    let mut s = fresh();
    s.set(param::LOW_CUT, 5.0); // 80 Hz
    gain_at(&mut s, 1000.0);
    assert!(gain_at(&mut s, 1000.0).abs() < 0.1);
    assert!((gain_at(&mut s, 80.0) + 3.0).abs() < 0.7, "-3 dB at the corner");
    // 12 dB per octave: two octaves below 80 Hz is about 24 dB down.
    assert!(gain_at(&mut s, 20.0) < -20.0);
    s.set(param::LOW_CUT, 0.0);
    s.set(param::HIGH_CUT, 1.0); // 12 kHz
    gain_at(&mut s, 1000.0);
    assert!((gain_at(&mut s, 12000.0) + 3.0).abs() < 1.0, "-3 dB at the corner");
    assert!(gain_at(&mut s, 1000.0).abs() < 0.1);
    s.set(param::HIGH_CUT, 0.0);
    gain_at(&mut s, 1000.0);
    assert!(gain_at(&mut s, 12000.0).abs() < 0.05, "Off is off");
}

#[test]
fn a_swept_control_does_not_click() {
    // A step in the output larger than the signal could make itself is a click.
    let mut s = fresh();
    let x = sine(0.5, 1000.0);
    let mut worst: f32 = 0.0;
    let mut last = 0.0;
    for step in 0..400 {
        // A tilt and a pivot moved a little every block, across 2 seconds.
        s.set(param::TILT, -6.0 + 12.0 * (step as f32 / 400.0));
        s.set(param::PIVOT, 200.0 * 10.0f32.powf(step as f32 / 400.0));
        let base = step * 128;
        let y = s.run(128, |n| [x(base + n), x(base + n), 0.0, 0.0]);
        for &v in &y[0] {
            worst = worst.max((v - last).abs());
            last = v;
        }
    }
    // A 1 kHz sine of 0.5 moves at most 0.5 * 2 pi * 1000 / 48000 = 0.065 a
    // sample, and the tilt may add gain up to its clamp.
    assert!(worst < 0.065 * 8.0 + 0.05, "{worst}");
}

#[test]
fn the_extremes_are_stable() {
    for pivot in [20.0, 20000.0] {
        for slope in [-6.0, 6.0] {
            let mut s = fresh();
            s.set(param::PIVOT, pivot);
            s.set(param::TILT, slope);
            s.set(param::LOW_CUT, 5.0);
            s.set(param::HIGH_CUT, 1.0);
            let x = noise(9);
            let y = s.run(96000, |n| [x(n), -x(n), 0.0, 0.0]);
            assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()), "{pivot} {slope}");
            assert!(peak(&y[0]) < 50.0, "{pivot} {slope}: {}", peak(&y[0]));
            // Silence after noise comes out as silence, with no denormal tail.
            let z = s.run(48000, |_| [0.0; 4]);
            assert!(peak(&z[0][40000..]) < 1.0e-6);
        }
    }
}

#[test]
fn block_size_does_not_matter() {
    let render = |chunks: &[usize]| {
        let mut s = fresh();
        s.set(param::TILT, 2.5);
        s.set(param::PIVOT, 700.0);
        s.set(param::HIGH_CUT, 2.0);
        let x = noise(3);
        let mut out = Vec::new();
        let mut at = 0;
        for &n in chunks.iter().cycle() {
            if at >= 20000 {
                break;
            }
            let y = s.run(n, |k| [x(at + k), x(at + k), 0.0, 0.0]);
            out.extend_from_slice(&y[0]);
            at += n;
        }
        out
    };
    let (a, b) = (render(&[128]), render(&[1, 37, 100, 7]));
    let n = a.len().min(b.len());
    let worst = (0..n).map(|i| (a[i] - b[i]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1.0e-4, "{worst}");
}

#[test]
fn bad_input_is_silence_not_a_stuck_filter() {
    let mut s = fresh();
    s.set(param::TILT, 3.0);
    let x = sine(0.3, 500.0);
    let y = s.run(4800, |n| [if n == 100 { f32::NAN } else { x(n) }, x(n), 0.0, 0.0]);
    assert!(y[0].iter().all(|v| v.is_finite()));
}

#[test]
fn output_gain_is_applied_last() {
    let mut s = fresh();
    s.set(param::OUTPUT, -6.0206);
    let x = sine(0.5, 1000.0);
    let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!((db(amplitude(&y[0], 24000, 1000.0) / 0.5) + 6.0206).abs() < 0.05);
}

// ---- Linear phase ----

/// Play silence until the plugin has switched path and the fade is over.
fn settle_phase(s: &mut Instance<JigTilt>, linear: bool) {
    s.set(param::PHASE, if linear { 1.0 } else { 0.0 });
    s.run(24000, |_| [0.0; 4]);
    assert_eq!(s.plugin.latency() != 0, linear);
}

#[test]
fn the_latency_is_reported_when_the_path_changes() {
    let mut s = fresh();
    assert_eq!(s.plugin.latency(), 0);
    s.set(param::PHASE, 1.0);
    // Still the zero-latency path until the kernel is ready and the dip is over.
    s.run(24000, |_| [0.0; 4]);
    assert_eq!(s.plugin.latency(), Linear::LATENCY);
    assert_eq!(Linear::LATENCY, 4224);
    s.set(param::PHASE, 0.0);
    s.run(24000, |_| [0.0; 4]);
    assert_eq!(s.plugin.latency(), 0);
}

#[test]
fn linear_phase_is_a_symmetric_kernel_about_the_latency() {
    let mut s = fresh();
    s.set(param::TILT, 3.0);
    s.set(param::PIVOT, 800.0);
    settle_phase(&mut s, true);
    let y = s.run(12000, |n| { let v = if n == 0 { 1.0 } else { 0.0 }; [v, v, 0.0, 0.0] });
    let centre = Linear::LATENCY as usize;
    let at_centre = y[0][centre].abs();
    assert!(at_centre > 0.1, "{at_centre}");
    for d in 1..400 {
        assert!((y[0][centre + d] - y[0][centre - d]).abs() < 2.0e-4 * at_centre.max(1.0), "{d}");
    }
}

#[test]
fn linear_phase_has_the_same_magnitude_as_zero_latency() {
    for (pivot, slope) in [(1000.0, 2.0), (400.0, -3.0), (3000.0, 5.0)] {
        let mut min = fresh();
        let mut lin = fresh();
        for s in [&mut min, &mut lin] {
            s.set(param::PIVOT, pivot);
            s.set(param::TILT, slope);
            s.set(param::LOW_CUT, 3.0);
            s.set(param::HIGH_CUT, 2.0);
        }
        settle_phase(&mut lin, true);
        gain_at(&mut min, 1000.0);
        for hz in [50.0, 100.0, 300.0, 1000.0, 3000.0, 8000.0, 14000.0] {
            let (a, b) = (gain_at(&mut min, hz), gain_at(&mut lin, hz));
            let near_clamp = (a.abs() - 18.0).abs() < 1.5 * slope.abs();
            assert!((a - b).abs() < if near_clamp { 3.0 } else { 0.7 }, "pivot {pivot} slope {slope} at {hz}: {a} against {b}");
        }
    }
}

#[test]
fn linear_phase_at_default_is_the_input_delayed() {
    let mut s = fresh();
    settle_phase(&mut s, true);
    let x = noise(11);
    let y = s.run(20000, |n| [x(n), x(n), 0.0, 0.0]);
    let at = Linear::LATENCY as usize;
    let error: f32 = (at..20000).map(|n| (y[0][n] - x(n - at)).powi(2)).sum();
    let signal: f32 = (at..20000).map(|n| x(n - at).powi(2)).sum();
    assert!(10.0 * (error / signal).log10() < -60.0, "{}", 10.0 * (error / signal).log10());
}

#[test]
fn changing_the_path_does_not_click() {
    // The dip makes the change in latency silent: no step beyond the signal's own.
    let mut s = fresh();
    s.set(param::TILT, 1.0);
    let x = sine(0.5, 440.0);
    let mut worst: f32 = 0.0;
    let mut last = 0.0;
    let mut at = 0;
    for phase in [1.0, 0.0, 1.0, 0.0] {
        s.set(param::PHASE, phase);
        for _ in 0..200 {
            let y = s.run(128, |n| [x(at + n), x(at + n), 0.0, 0.0]);
            at += 128;
            for &v in &y[0] {
                worst = worst.max((v - last).abs());
                last = v;
            }
        }
    }
    // 0.5 * 2 pi * 440 / 48000 = 0.029 a sample, and the tilt adds little at 440 Hz.
    assert!(worst < 0.05, "{worst}");
}

#[test]
fn a_kernel_change_in_linear_phase_is_heard_and_does_not_click() {
    let mut s = fresh();
    settle_phase(&mut s, true);
    let x = sine(0.5, 2000.0);
    s.run(8000, |n| [x(n), x(n), 0.0, 0.0]);
    s.set(param::TILT, 4.0);
    let y = s.run(48000, |n| [x(8000 + n), x(8000 + n), 0.0, 0.0]);
    // 2 kHz is one octave above the default pivot: +4 dB once it has settled.
    assert!((db(amplitude(&y[0], 36000, 2000.0) / 0.5) - 4.0).abs() < 0.8);
    let worst = y[0].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    // 0.5 * 2 pi * 2000 / 48000 = 0.13 a sample at most.
    assert!(worst < 0.13 * 1.8, "{worst}");
}

#[test]
fn it_reads_a_spectrum_for_the_editor() {
    let mut s = fresh();
    let x = sine(0.5, 1000.0);
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    let r = s.read().to_vec();
    let loudest = (0..80).max_by(|&a, &b| r[a].total_cmp(&r[b])).unwrap();
    // Eighty log-spaced bands from 20 Hz to 20 kHz: 1 kHz is a little past 55%.
    assert!((40..50).contains(&loudest), "{loudest}");
    assert!(r[loudest] > -12.0 && r[loudest] < 0.0, "{}", r[loudest]);
}
