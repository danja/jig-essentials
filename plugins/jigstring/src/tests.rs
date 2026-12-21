// plugins/jigstring/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigString>> {
    let mut s = instance::<JigString>();
    s.set(param::BODY, 0.0);
    s
}

fn play(s: &mut Instance<JigString>, note: u8, velocity: u8, frames: usize) -> Vec<f32> {
    s.plugin.midi(0x90, note, velocity);
    s.run(frames, |_| [0.0; 4])[0].clone()
}

fn peak_near(y: &[f32], from: usize, hz: f32) -> f32 {
    let seg = &y[from..from + 32768];
    let (mut best, mut at) = (0.0f32, hz);
    let mut f = hz * 0.97;
    while f < hz * 1.03 {
        let a = amplitude(seg, 0, f);
        if a > best {
            best = a;
            at = f;
        }
        f += hz * 0.0003;
    }
    at
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

fn hz_of(note: u8) -> f32 {
    440.0 * 2f32.powf((note as f32 - 69.0) / 12.0)
}

#[test]
fn a_plucked_note_is_in_tune_across_the_range_with_no_stiffness() {
    for note in [36u8, 45, 57, 69, 81, 93] {
        let mut s = fresh();
        s.set(param::STIFFNESS, 0.0);
        s.set(param::DECAY, 400.0);
        s.set(param::POSITION, 20.0);
        let y = play(&mut s, note, 100, 48000 * 2);
        let f = peak_near(&y, 4800, hz_of(note));
        assert!(cents(f, hz_of(note)).abs() < 2.0, "note {note}: {f} against {}: {} cents", hz_of(note), cents(f, hz_of(note)));
    }
}

#[test]
fn stiffness_sharpens_the_upper_partials_by_more_the_higher_they_are() {
    let mut s = fresh();
    s.set(param::STIFFNESS, 90.0);
    s.set(param::BRIGHTNESS, 100.0);
    s.set(param::DECAY, 400.0);
    s.set(param::POSITION, 12.0);
    let y = play(&mut s, 45, 127, 48000 * 2);
    let f1 = peak_near(&y, 4800, hz_of(45));
    let dev = |n: u32| cents(peak_near(&y, 4800, f1 * n as f32 * 1.01), f1 * n as f32);
    let (d2, d4, d8) = (dev(2), dev(4), dev(8));
    assert!(d2 > 0.0 && d4 > d2 && d8 > d4, "{d2} {d4} {d8} cents sharp");
    // A stiff string's n-th partial is n sqrt(1 + B n^2): sharp by about 600 B n^2 / ln 2... cents grow as n^2.
    assert!(d8 / d4 > 2.0 && d8 / d4 < 6.0, "{}", d8 / d4);
}

#[test]
fn the_pluck_position_is_a_comb_on_the_harmonics() {
    let mut s = fresh();
    s.set(param::STIFFNESS, 0.0);
    s.set(param::BRIGHTNESS, 100.0);
    s.set(param::DECAY, 400.0);
    s.set(param::POSITION, 20.0);
    let y = play(&mut s, 57, 127, 48000 * 2);
    let f = peak_near(&y, 4800, hz_of(57));
    let h = |n: f32| amplitude(&y[4800..], 0, f * n);
    for n in [5.0, 10.0] {
        let around = h(n - 1.0).min(h(n + 1.0));
        assert!(20.0 * (around / h(n)).log10() > 20.0, "harmonic {n}: {} dB down", 20.0 * (around / h(n)).log10());
    }
}

#[test]
fn a_harder_pluck_is_brighter() {
    let bright = |velocity: u8| {
        let mut s = fresh();
        let y = play(&mut s, 52, velocity, 24000);
        let k = 6;
        let hi: f64 = (k..y.len()).map(|n| ((y[n] - y[n - k]) as f64).powi(2)).sum();
        let lo: f64 = (1..y.len()).map(|n| (y[n] as f64).powi(2)).sum();
        hi / lo
    };
    assert!(bright(127) > 1.5 * bright(30), "{} {}", bright(127), bright(30));
}

#[test]
fn damping_stops_a_released_note_in_a_tenth_of_a_second() {
    let tail = |damping: f32| {
        let mut s = fresh();
        s.set(param::DAMPING, damping);
        s.set(param::DECAY, 400.0);
        let held = play(&mut s, 57, 110, 24000);
        let before = peak(&held[12000..]);
        s.plugin.midi(0x80, 57, 0);
        let y = s.run(12000, |_| [0.0; 4])[0].clone();
        (before, peak(&y[4800..5800]))
    };
    let (before, after) = tail(100.0);
    assert!(20.0 * (after / before).log10() < -60.0, "{} dB", 20.0 * (after / before).log10());
    let (before, after) = tail(0.0);
    assert!(20.0 * (after / before).log10() > -12.0, "an undamped string rings on: {} dB", 20.0 * (after / before).log10());
    // Once quiet, the voice is free.
    let mut s = fresh();
    s.set(param::DAMPING, 100.0);
    play(&mut s, 57, 110, 4800);
    s.plugin.midi(0x80, 57, 0);
    s.run(48000, |_| [0.0; 4]);
    assert_eq!(s.read()[reading::VOICES], 0.0);
}

#[test]
fn a_bowed_note_sounds_in_tune_and_stays_bounded_for_a_minute() {
    let mut s = fresh();
    s.set(param::EXCITATION, 1.0);
    s.set(param::STIFFNESS, 0.0);
    s.plugin.midi(0x90, 57, 100);
    let mut all = Vec::new();
    for _ in 0..60 {
        all.extend_from_slice(&s.run(48000, |_| [0.0; 4])[0]);
    }
    assert!(all.iter().all(|v| v.is_finite()));
    assert!(peak(&all) < 1.0 && peak(&all) > 0.05, "{}", peak(&all));
    let (early, late) = (rms(&all[48000..96000]), rms(&all[59 * 48000..]));
    assert!((20.0 * (late / early).log10()).abs() < 3.0, "{early} {late}");
    let f = peak_near(&all, 10 * 48000, hz_of(57));
    assert!(cents(f, hz_of(57)).abs() < 10.0, "{} cents", cents(f, hz_of(57)));
    // Releasing the key lifts the bow and the sound dies.
    s.plugin.midi(0x80, 57, 0);
    let y = s.run(48000, |_| [0.0; 4])[0].clone();
    assert!(peak(&y[24000..]) < 0.01 * peak(&all));
}

#[test]
fn the_bow_pressure_and_wheel_change_the_tone_and_the_hammer_sounds() {
    let tone = |pressure: f32, wheel: u8| {
        let mut s = fresh();
        s.set(param::EXCITATION, 1.0);
        s.set(param::BOW_PRESSURE, pressure);
        s.plugin.midi(0xb0, 1, wheel);
        let y = play(&mut s, 52, 100, 48000);
        y[24000..].to_vec()
    };
    assert_ne!(tone(20.0, 0), tone(80.0, 0));
    assert_eq!(tone(20.0, 127).len(), tone(80.0, 0).len());
    assert!(tone(20.0, 127) != tone(20.0, 0), "the wheel adds to the pressure");
    let mut s = fresh();
    s.set(param::EXCITATION, 2.0);
    let y = play(&mut s, 60, 100, 24000);
    assert!(peak(&y) > 0.05 && peak(&y) < 1.0 && y.iter().all(|v| v.is_finite()));
    // A harder hammer is brighter.
    let bright = |velocity: u8| {
        let mut s = fresh();
        s.set(param::EXCITATION, 2.0);
        let y = play(&mut s, 52, velocity, 24000);
        let hi: f64 = (6..y.len()).map(|n| ((y[n] - y[n - 6]) as f64).powi(2)).sum();
        hi / y.iter().map(|v| (*v as f64).powi(2)).sum::<f64>()
    };
    assert!(bright(127) > 1.5 * bright(30));
}

#[test]
fn bend_retunes_the_string_and_every_body_sounds() {
    let mut s = fresh();
    s.set(param::DECAY, 400.0);
    s.set(param::STIFFNESS, 0.0);
    s.plugin.midi(0xe0, 127, 127);
    let y = play(&mut s, 57, 100, 48000 * 2);
    let f = peak_near(&y, 9600, hz_of(59));
    assert!(cents(f, hz_of(59)).abs() < 8.0, "{} cents", cents(f, hz_of(59)));
    let mut peaks = Vec::new();
    for body in 0..6 {
        for mode in 0..3 {
            let mut s = instance::<JigString>();
            s.set(param::BODY, body as f32);
            s.set(param::EXCITATION, mode as f32);
            let y = play(&mut s, 55, 100, 48000);
            assert!(y.iter().all(|v| v.is_finite()) && peak(&y) > 0.02 && peak(&y) < 1.0, "body {body} mode {mode}: {}", peak(&y));
            if mode == 0 {
                peaks.push(y);
            }
        }
    }
    assert!(peaks.windows(2).all(|w| w[0] != w[1]), "the bodies differ");
}

#[test]
fn the_voice_limit_holds_and_extremes_stay_finite() {
    let mut s = fresh();
    s.set(param::VOICES, 3.0);
    for note in 50..58 {
        s.plugin.midi(0x90, note, 100);
    }
    s.run(4800, |_| [0.0; 4]);
    assert!(s.read()[reading::VOICES] <= 3.0);
    for mode in 0..3 {
        let mut s = instance::<JigString>();
        for i in 0..param::COUNT {
            s.set(i as u32, params::PORTS[i][2]);
        }
        s.set(param::EXCITATION, mode as f32);
        for note in 20..36 {
            s.plugin.midi(0x90, note, 127);
        }
        s.plugin.midi(0xd0, 127, 0);
        let y = s.run(96000, |_| [0.0; 4]);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) <= 1.0, "mode {mode}");
        let mut s = instance::<JigString>();
        for i in 0..param::COUNT {
            s.set(i as u32, params::PORTS[i][1]);
        }
        s.set(param::EXCITATION, mode as f32);
        s.plugin.midi(0x90, 127, 127);
        s.plugin.midi(0x90, 0, 1);
        let y = s.run(48000, |_| [0.0; 4]);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()), "mode {mode} low");
    }
}
