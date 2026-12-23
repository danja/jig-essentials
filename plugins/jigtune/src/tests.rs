// plugins/jigtune/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh(scale: f32) -> Box<Instance<JigTune>> {
    let mut s = instance::<JigTune>();
    s.set(param::SCALE, scale);
    s.set(param::SPEED, 0.0);
    s
}

fn frequency(y: &[f32]) -> f64 {
    let crossings: Vec<usize> = (1..y.len()).filter(|&n| y[n - 1] < 0.0 && y[n] >= 0.0).collect();
    let at = |n: usize| n as f64 - 1.0 + (0.0 - y[n - 1] as f64) / (y[n] as f64 - y[n - 1] as f64);
    (crossings.len() - 1) as f64 / (at(*crossings.last().unwrap()) - at(crossings[0])) * RATE as f64
}

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

fn hz_of(midi: f32) -> f32 {
    440.0 * 2.0f32.powf((midi - 69.0) / 12.0)
}

#[test]
fn with_no_correction_or_no_pitch_it_is_the_input_delayed() {
    let x = noise(3);
    for amount in [0.0, 100.0] {
        let mut s = fresh(0.0);
        s.set(param::AMOUNT, amount);
        assert_eq!(s.plugin.latency(), 480);
        let y = s.run(24000, |n| [x(n), x(n + 9), 0.0, 0.0]);
        assert!((600..24000).all(|n| y[0][n] == x(n - 480) && y[1][n] == x(n + 9 - 480)), "amount {amount}");
    }
    // A pure tone at amount 0 is the same: nothing is shifted.
    let mut s = fresh(0.0);
    s.set(param::AMOUNT, 0.0);
    let t = sine(0.4, 215.0);
    let y = s.run(48000, |n| [t(n), t(n), 0.0, 0.0]);
    assert!((2000..48000).all(|n| (y[0][n] - t(n - 480)).abs() < 1.0e-5));
}

#[test]
fn a_flat_note_comes_out_on_the_note_within_three_cents() {
    for (flat, sharp) in [(-40.0, false), (35.0, true)] {
        let mut s = fresh(0.0); // chromatic
        let hz = 220.0 * 2.0f32.powf(flat / 1200.0);
        let x = sine(0.5, hz);
        let y = s.run(2 * 48000, |n| [x(n), x(n), 0.0, 0.0]);
        let got = frequency(&y[0][60000..96000]);
        assert!(cents(got, 220.0).abs() < 3.0, "{flat} cents {sharp}: {got}");
    }
}

#[test]
fn a_scale_pulls_to_its_own_notes() {
    // A♯ 233.08 in C major goes to A or B, whichever is nearer: 20 cents above A♯ is nearer B.
    let mut s = fresh(1.0); // major
    let hz = hz_of(70.2);
    let x = sine(0.5, hz);
    let y = s.run(2 * 48000, |n| [x(n), x(n), 0.0, 0.0]);
    let got = frequency(&y[0][60000..96000]);
    assert!(cents(got, hz_of(71.0) as f64).abs() < 4.0, "{got}");
}

#[test]
fn speed_sets_how_fast_the_correction_arrives() {
    let mut s = fresh(0.0);
    s.set(param::SPEED, 200.0);
    let hz = 220.0 * 2.0f32.powf(-40.0 / 1200.0);
    let x = sine(0.5, hz);
    // It takes about 70 ms to hear a pitch; then the correction runs from nothing.
    let mut trace = Vec::new();
    for k in 0..120 {
        s.run(480, |n| [x(k * 480 + n), x(k * 480 + n), 0.0, 0.0]);
        trace.push(s.read()[reading::CORRECTION]);
    }
    let start = trace.iter().position(|c| c.abs() > 0.5).unwrap();
    // 200 ms is 20 trace steps of 10 ms; the first step already holds a little.
    let after_t = trace[start + 20];
    assert!((0.52 * 40.0..0.75 * 40.0).contains(&after_t), "{after_t} (start {start})");
    assert!(trace[119] > 36.0);
}

#[test]
fn a_glide_across_a_semitone_comes_out_as_steps() {
    let mut s = fresh(0.0);
    // A smooth glide up a semitone over three seconds, rendered by phase.
    let mut phase = 0.0f64;
    let mut x = Vec::new();
    for n in 0..4 * 48000 {
        let t = n as f64 / RATE as f64;
        let hz = 220.0 * (233.08f64 / 220.0).powf((t / 3.0).min(1.0));
        phase += 2.0 * std::f64::consts::PI * hz / RATE as f64;
        x.push((0.5 * phase.sin()) as f32);
    }
    let y = s.run(4 * 48000, |n| [x[n], x[n], 0.0, 0.0]);
    let early = frequency(&y[0][30000..40000]);
    let late = frequency(&y[0][150000..170000]);
    assert!(cents(early, 220.0).abs() < 5.0, "{early}");
    assert!(cents(late, 233.08).abs() < 5.0, "{late}");
}

#[test]
fn held_midi_notes_are_the_target() {
    let mut s = fresh(0.0);
    s.set(param::TARGET, 1.0);
    s.plugin.midi(0x90, 62, 100); // D4
    let hz = hz_of(60.2);
    let x = sine(0.5, hz);
    let y = s.run(2 * 48000, |n| [x(n), x(n), 0.0, 0.0]);
    let got = frequency(&y[0][60000..96000]);
    assert!(cents(got, hz_of(62.0) as f64).abs() < 4.0, "{got}");
    // With none held there is nothing to pull to.
    s.plugin.midi(0x80, 62, 0);
    let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!(cents(frequency(&y[0][24000..48000]), hz as f64).abs() < 3.0);
}

#[test]
fn the_pitch_heard_goes_out_as_midi() {
    let mut s = fresh(0.0);
    let a = sine(0.5, 220.0);
    let b = sine(0.5, 233.08);
    let (_, sent) = s.run_midi(48000, |n| [a(n), a(n), 0.0, 0.0]);
    let ons: Vec<_> = sent.iter().filter(|e| e.1 == 0x90).collect();
    assert_eq!(ons.len(), 1, "{sent:?}");
    assert_eq!(ons[0].2, 57);
    let (_, sent) = s.run_midi(24000, |n| [b(n), b(n), 0.0, 0.0]);
    assert_eq!(sent.iter().map(|e| (e.1, e.2)).collect::<Vec<_>>(), vec![(0x80, 57), (0x90, 58)], "{sent:?}");
    let (_, sent) = s.run_midi(24000, |_| [0.0; 4]);
    assert_eq!(sent.iter().map(|e| (e.1, e.2)).collect::<Vec<_>>(), vec![(0x80, 58)], "{sent:?}");
    // Noise is not a note.
    let x = noise(5);
    let (_, sent) = s.run_midi(48000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!(sent.is_empty(), "{sent:?}");
}

#[test]
fn mix_zero_is_the_aligned_original_and_extremes_stay_finite() {
    let mut s = fresh(0.0);
    s.set(param::MIX, 0.0);
    let t = sine(0.4, 205.0);
    s.run(48000, |n| [t(n), t(n), 0.0, 0.0]);
    let y = s.run(4800, |n| [t(48000 + n), t(48000 + n), 0.0, 0.0]);
    assert!((0..4800).all(|n| y[0][n] == t(48000 + n - 480)));
    let mut s = fresh(0.0);
    s.set(param::TRACKING, 2.0);
    s.set(param::HUMANISE, 100.0);
    let x = noise(2);
    let y = s.run(48000, |n| if n % 700 == 0 { [f32::NAN, 0.0, 0.0, 0.0] } else { [t(n) + 0.2 * x(n), 0.1 * x(n), 0.0, 0.0] });
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) < 5.0);
}

#[test]
fn preserve_keeps_the_resonance_while_following_a_midi_target() {
    // A D3 with a resonance at its eighth harmonic. Correct it to D4.
    let f0 = hz_of(50.0);
    let at = |mode: f32| {
        let mut s = fresh(0.0);
        s.set(param::FORMANTS, mode);
        s.set(param::TARGET, 1.0);
        s.plugin.midi(0x90, 62, 100);
        let y = s.run(72000, |n| {
            let phase = core::f64::consts::TAU * f0 as f64 * n as f64 / RATE as f64;
            let x = (1..=28).map(|k| {
                let h = k as f64;
                (phase * h).sin() / (1.0 + ((h - 8.0) / 2.0).powi(2))
            }).sum::<f64>() as f32 * 0.1;
            [x, x, 0.0, 0.0]
        });
        assert!((s.read()[reading::CORRECTION] - 1200.0).abs() < 5.0);
        assert!(peak(&y[0]) > 0.01 && y[0] == y[1]);
        (1..=12).max_by(|a, b| {
            let level = |k: &i32| amplitude(&y[0], 24000, *k as f32 * 2.0 * f0);
            level(a).total_cmp(&level(b))
        }).unwrap()
    };
    assert!((3..=5).contains(&at(1.0)));
    assert!((7..=9).contains(&at(0.0)));
}

#[test]
fn preserve_reports_and_aligns_both_delays() {
    let mut s = fresh(0.0);
    let x = noise(3);
    s.set(param::MIX, 0.0);
    for (mode, delay) in [(1.0, 2047), (0.0, 480), (1.0, 2047)] {
        s.set(param::FORMANTS, mode);
        let y = s.run(18000, |n| [x(n), x(n + 11), 0.0, 0.0]);
        assert_eq!(s.plugin.latency() as usize, delay);
        assert!((12000..18000).all(|n| y[0][n] == x(n - delay) && y[1][n] == x(n + 11 - delay)));
    }
}

#[test]
fn the_readings_say_the_note_heard_and_the_note_it_is_pulled_to() {
    let read = |s: &mut Instance<JigTune>| {
        let mut r = [0.0f32; 3];
        s.plugin.read(&mut r);
        r
    };
    let mut s = fresh(1.0);
    assert_eq!(read(&mut s)[reading::TARGET], -1.0);
    let x = sine(0.5, hz_of(70.2));
    s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    let r = read(&mut s);
    assert_eq!(r[reading::TARGET], 71.0);
    assert!((r[reading::CORRECTION] - 80.0).abs() < 5.0, "{}", r[reading::CORRECTION]);
    // To held notes with none held there is nowhere to go; and silence has no note.
    s.set(param::TARGET, 1.0);
    s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    let r = read(&mut s);
    assert!(r[reading::TARGET] == -1.0 && r[reading::DETECTED] > 0.0);
    s.run(48000, |_| [0.0; 4]);
    assert_eq!(read(&mut s)[reading::DETECTED], 0.0);
}
