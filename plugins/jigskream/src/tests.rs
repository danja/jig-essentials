// plugins/jigskream/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const LATENCY: usize = WORST;

fn fresh(settings: &[(u32, f32)]) -> Box<Instance<JigSkream>> {
    let mut s = instance::<JigSkream>();
    for &(index, value) in settings {
        s.set(index, value);
    }
    // Let the settings glide in before there is any sound.
    s.run(9600, |_| [0.0; 4]);
    s
}

/// A band-limited saw, the usual thing to growl with, as a table of whole cycles.
fn saw(hz: usize, level: f32) -> impl Fn(usize) -> [f32; 4] {
    let table: Vec<f32> = (0..48000)
        .map(|n| {
            let w = 2.0 * std::f64::consts::PI * hz as f64 * n as f64 / RATE as f64;
            let sum: f64 = (1..=150).take_while(|h| h * hz < 20000).map(|h| (w * h as f64).sin() / h as f64).sum();
            level * 0.6 * sum as f32
        })
        .collect();
    move |n| [table[n % 48000], table[n % 48000], 0.0, 0.0]
}

/// The energy of the harmonics of `hz` from `lo` to `hi`, in dB.
fn band(y: &[f32], hz: f32, lo: f32, hi: f32) -> f32 {
    let mut sum = 0.0;
    let mut f = hz;
    while f < hi {
        if f >= lo {
            sum += amplitude(y, 0, f).powi(2);
        }
        f += hz;
    }
    10.0 * (sum + 1.0e-20).log10()
}

const FILTER_ONLY: (u32, f32) = (param::GROWL, 0.0);

fn held(vowel: f32) -> [(u32, f32); 3] {
    [(param::VOWEL_FROM, vowel), (param::VOWEL_TO, vowel), (param::THROAT, 0.0)]
}

#[test]
fn the_dry_path_is_the_input_late_by_the_reported_latency() {
    for oversampling in [0.0, 1.0] {
        let mut s = fresh(&[(param::OVERSAMPLING, oversampling), (param::MIX, 0.0), (param::OUTPUT, 0.0)]);
        assert_eq!(s.plugin.latency() as usize, LATENCY);
        // Exact once Mix and Output have come to rest, which takes longer than being near enough.
        s.run(24000, |_| [0.0; 4]);
        let x = noise(3);
        let y = s.run(4096, |n| [x(n), -x(n), 0.0, 0.0]);
        assert!((LATENCY..4096).all(|n| y[0][n] == x(n - LATENCY) && y[1][n] == -x(n - LATENCY)));
    }
}

#[test]
fn every_port_at_both_ends_is_finite_and_bounded() {
    assert!(stability(&mut instance::<JigSkream>(), &PORTS));
}

#[test]
fn the_hardest_settings_stay_near_full_scale() {
    for (size, throat) in [(-12.0, 0.0), (0.0, 100.0), (12.0, 100.0)] {
        let mut s = fresh(&[
            (param::INPUT, 24.0), (param::TRACK, 100.0), (param::OUTPUT, 0.0), (param::VOWEL_FROM, 100.0), (param::VOWEL_TO, 0.0),
            (param::TALK_LENGTH, 9.0), (param::TALK_SHAPE, 4.0), (param::THROAT, throat), (param::SMASH, 100.0), (param::MOUTH_SIZE, size),
        ]);
        let y = s.run(48000, saw(41, 1.5));
        assert!(peak(&y[0]) < 2.0, "{}", peak(&y[0]));
    }
}

#[test]
fn the_block_size_changes_nothing() {
    let x = saw(50, 0.25);
    for start in [0.0, 1.0] {
        let run = |block| fresh(&[(param::TALK_START, start), (param::TALK_SHAPE, 5.0)]).run_song(3.0, 131.0, 4.0, 12000, block, true, &x);
        let whole = run(128);
        for block in [1, 37] {
            let y = run(block);
            // The song's position is worked out from another block start, so it may differ in the last place.
            let worst = (0..12000).map(|n| (y[0][n] - whole[0][n]).abs()).fold(0.0, f32::max);
            assert!(worst < 1.0e-5, "blocks of {block}: {worst}");
        }
    }
}

#[test]
fn silence_stays_silent_and_a_note_dies_with_the_input() {
    let mut s = fresh(&[]);
    assert_eq!(peak(&s.run(4800, |_| [0.0; 4])[0]), 0.0);
    for smash in [0.0, 70.0, 100.0] {
        let mut s = fresh(&[(param::SMASH, smash)]);
        let x = saw(50, 0.25);
        s.run(48000, &x);
        s.run(48000, |_| [0.0; 4]);
        assert!(rms(&s.run(24000, |_| [0.0; 4])[0]) < 1.0e-5);
    }
}

/// Skream's antialiasing kept its loop from howling at 10 kHz at these settings; here it is LOSS.
#[test]
fn a_bright_resonant_loop_does_not_howl() {
    for oversampling in [0.0, 1.0] {
        for (cutoff, scream, resonance) in [(10000.0, 46.5, 80.0), (14200.0, 60.0, 100.0), (10000.0, 70.0, 100.0), (13200.0, 86.0, 65.0)] {
            let mut s = fresh(&[FILTER_ONLY, (param::CUTOFF, cutoff), (param::SCREAM, scream), (param::RESONANCE, resonance), (param::OVERSAMPLING, oversampling)]);
            let x = saw(50, 0.25);
            s.run(48000, &x);
            let y = s.run(4800, &x);
            // What is there but not on a harmonic of 50 Hz. A howl was as loud as full scale.
            let odd = (0..600).map(|k| amplitude(&y[0], 0, 9010.0 + 20.0 * k as f32)).fold(0.0, f32::max);
            assert!(db(odd) < -60.0, "{cutoff} Hz: {}", db(odd));
        }
    }
}

#[test]
fn the_filter_is_a_low_pass_that_morph_turns_over() {
    let flat = [FILTER_ONLY, (param::RESONANCE, 0.0), (param::OUTPUT, 0.0), (param::INPUT, -12.0)];
    let at = |cutoff: f32, morph: f32, hz: f32| {
        let mut s = fresh(&flat);
        s.set(param::CUTOFF, cutoff);
        s.set(param::MORPH, morph);
        s.run(9600, |_| [0.0; 4]);
        response(&mut s, hz)
    };
    assert!(at(2500.0, 0.0, 8000.0) < at(2500.0, 0.0, 100.0) - 15.0, "a low-pass");
    assert!(at(2500.0, 100.0, 8000.0) > at(2500.0, 100.0, 100.0), "above 0 it is mostly a high-pass at a high cutoff");
    assert!(at(28.0, 100.0, 8000.0) < at(28.0, 100.0, 20.0) - 15.0, "and still a low-pass at a low one");
    assert!(at(80.0, -100.0, 40.0) < at(80.0, 0.0, 40.0) - 10.0, "below 0, a high-pass at a low cutoff");
}

#[test]
fn each_vowel_stands_on_its_formants() {
    let x = saw(50, 0.25);
    let lead = |vowel: f32, a: (f32, f32), b: (f32, f32)| {
        let mut s = fresh(&held(vowel));
        s.run(24000, &x);
        let y = s.run(9600, &x);
        band(&y[0], 50.0, a.0, a.1) - band(&y[0], 50.0, b.0, b.1)
    };
    assert!(lead(100.0, (1550.0, 1950.0), (700.0, 1200.0)) > 6.0, "EE");
    assert!(lead(50.0, (550.0, 1150.0), (1400.0, 2000.0)) > 6.0, "AH");
    assert!(lead(0.0, (300.0, 650.0), (1400.0, 2000.0)) > 9.0, "OO");
    for i in 0..voice::FORMANTS {
        assert!((voice::formant(i, 1.0, -12.0) * 2.0 - voice::formant(i, 1.0, 0.0)).abs() < 1.0e-6);
        assert!((voice::formant(i, 0.5, 0.0) - voice::FREQUENCY[2][i]).abs() < 1.0e-6);
    }
}

#[test]
fn the_mouth_moves_the_tone_and_the_filter_alone_does_not() {
    let x = saw(50, 0.25);
    let swing = |settings: &[(u32, f32)]| {
        let mut s = fresh(settings);
        s.run(48000, &x);
        let y = s.run(24000, &x);
        let tone: Vec<f32> = y[0].chunks_exact(960).map(|y| band(y, 50.0, 1400.0, 3500.0) - band(y, 50.0, 300.0, 1200.0)).collect();
        tone.iter().fold(f32::MIN, |a, &b| a.max(b)) - tone.iter().fold(f32::MAX, |a, &b| a.min(b))
    };
    assert!(swing(&[]) > 10.0, "{}", swing(&[]));
    assert!(swing(&[FILTER_ONLY]) < 0.5);
}

#[test]
fn on_the_song_the_mouth_is_where_the_beat_says() {
    let x = saw(55, 0.25);
    // A ramp from 0 to 100 over each movement, read a little after `beat`.
    let mouth = |length: f32, beat: f64| {
        let mut s = fresh(&[(param::TALK_START, 1.0), (param::TALK_SHAPE, 1.0), (param::TALK_LENGTH, length)]);
        s.run_song(beat - 0.1, 120.0, 4.0, 2400, 128, true, &x);
        s.read()[reading::MOUTH]
    };
    assert!((mouth(3.0, 8.25) - 25.0).abs() < 3.0);
    assert!((mouth(3.0, 8.75) - 75.0).abs() < 3.0);
    assert!((mouth(1.0, 8.75) - 37.5).abs() < 3.0, "half as far on in a half note");
    assert!((mouth(0.0, 10.0) - 50.0).abs() < 3.0);
    assert!(mouth::BEATS.windows(2).all(|w| w[1] < w[0]));
}

#[test]
fn a_note_starts_the_movement_again() {
    let x = saw(55, 0.25);
    let slow = [(param::TALK_SHAPE, 1.0), (param::TALK_LENGTH, 0.0)];
    let mut s = fresh(&slow);
    s.run(36000, &x);
    assert!(s.read()[reading::MOUTH] > 35.0);
    s.run(12000, |_| [0.0; 4]);
    s.run(2400, &x);
    assert!(s.read()[reading::MOUTH] < 5.0, "after a rest: {}", s.read()[reading::MOUTH]);

    s.run(24000, &x);
    assert!(s.read()[reading::MOUTH] > 20.0, "a held note does not");
    s.plugin.midi(0x90, 40, 0);
    s.run(1200, &x);
    assert!(s.read()[reading::MOUTH] > 20.0, "nor does the end of a MIDI note");
    s.plugin.midi(0x90, 40, 100);
    s.run(1200, &x);
    assert!(s.read()[reading::MOUTH] < 5.0, "a MIDI note does");
}

#[test]
fn throat_past_half_rattles_an_octave_down() {
    let x = saw(80, 0.25);
    let between = |throat: f32| {
        let mut s = fresh(&[(param::VOWEL_FROM, 50.0), (param::VOWEL_TO, 50.0), (param::THROAT, throat)]);
        s.run(48000, &x);
        let y = s.run(24000, &x);
        let odd: f32 = (5..15).map(|k| amplitude(&y[0], 0, 40.0 + 80.0 * k as f32).powi(2)).sum();
        10.0 * odd.log10() - band(&y[0], 80.0, 400.0, 1200.0)
    };
    assert!(between(50.0) < -25.0, "{}", between(50.0));
    assert!(between(100.0) > -10.0, "{}", between(100.0));
}

#[test]
fn smash_lifts_quiet_playing() {
    let level = |loud: f32| {
        let x = saw(50, loud);
        let mut s = fresh(&[(param::SMASH, 100.0), (param::SUB, 0.0)]);
        s.run(24000, &x);
        db(rms(&s.run(24000, &x)[0]))
    };
    // 24 dB apart going in.
    assert!(level(0.25) - level(0.25 / 16.0) < 9.0);
}

#[test]
fn every_control_is_heard() {
    let x = saw(50, 0.25);
    let play = |settings: &[(u32, f32)]| {
        let mut s = fresh(settings);
        s.run(9600, &x);
        let [left, _] = s.run(24000, &x);
        left
    };
    let base = play(&[]);
    for (index, value) in [
        (param::GROWL, 40.0), (param::VOWEL_FROM, 60.0), (param::VOWEL_TO, 40.0), (param::TALK_LENGTH, 3.0), (param::TALK_SHAPE, 1.0),
        (param::TALK_SHAPE, 2.0), (param::TALK_SHAPE, 3.0), (param::TALK_SHAPE, 4.0), (param::TALK_SHAPE, 5.0), (param::THROAT, 100.0),
        (param::SMASH, 0.0), (param::MOUTH_SIZE, -6.0), (param::SUB, 0.0), (param::INPUT, 12.0), (param::CUTOFF, 500.0), (param::SCREAM, 80.0),
        (param::RESONANCE, 20.0), (param::TRACK, 100.0), (param::MORPH, 100.0), (param::MIX, 50.0), (param::OUTPUT, 0.0),
    ] {
        let y = play(&[(index, value)]);
        let change: Vec<f32> = y.iter().zip(&base).map(|(a, b)| a - b).collect();
        assert!(rms(&change) > 0.05 * rms(&base), "port {index} at {value}: {}", rms(&change) / rms(&base));
    }
}

#[test]
fn growl_fades_in_and_out_without_a_step() {
    let x = |n: usize| { let v = 0.25 * (2.0 * std::f32::consts::PI * 50.0 * n as f32 / RATE).sin(); [v, v, 0.0, 0.0] };
    // Low and plain, so that the largest step in the sound itself is known and small.
    let calm = [(param::CUTOFF, 400.0), (param::RESONANCE, 0.0), FILTER_ONLY, (param::SMASH, 0.0)];
    let step = |y: &[f32]| y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let mut s = fresh(&calm);
    s.run(4800, x);
    let off = step(&s.run(4800, x)[0]);
    s.set(param::GROWL, 1.0);
    // The first fifth of a millisecond, before the fade has let any of the stage through.
    let start = step(&s.run(10, x)[0]);
    assert!(start < 1.5 * off + 1.0e-4, "{start} {off}");
    s.run(9600, x);
    s.set(param::GROWL, 0.0);
    s.run(48000, x);
    assert!(!s.plugin.speaking(), "the stage is not run at 0");
    assert!((step(&s.run(4800, x)[0]) - off).abs() < 1.0e-5);
}
