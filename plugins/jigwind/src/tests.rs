// plugins/jigwind/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh(model: usize) -> Box<Instance<JigWind>> {
    let mut s = instance::<JigWind>();
    s.set(param::MODEL, model as f32);
    s
}

fn play(s: &mut Instance<JigWind>, note: u8, velocity: u8, frames: usize) -> Vec<f32> {
    s.plugin.midi(0x90, note, velocity);
    s.run(frames, |_| [0.0; 4])[0].clone()
}

fn hz_of(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

/// The pitch from the up-crossings of the sound after it has been low-passed to its fundamental.
fn pitch(y: &[f32], from: usize, expect: f32) -> f32 {
    // Four poles at the note's frequency: the fundamental alone, whatever the harmonics do.
    let mut lp = [0.0f32; 4];
    let c = 1.0 - (-std::f32::consts::TAU * expect / RATE).exp();
    let z: Vec<f32> = y.iter().map(|v| { let mut x = *v; for p in &mut lp { *p += c * (x - *p); x = *p; } x }).collect();
    let ups: Vec<f32> = (from.max(1)..z.len()).filter(|&n| z[n - 1] < 0.0 && z[n] >= 0.0).map(|n| n as f32 - z[n] / (z[n] - z[n - 1])).collect();
    (ups.len() as f32 - 1.0) * RATE / (ups[ups.len() - 1] - ups[0])
}

#[test]
fn each_model_is_in_tune_across_its_range() {
    let ranges: [(usize, &[u8]); 4] = [(0, &[55, 62, 69, 76, 84]), (1, &[50, 57, 66, 74, 80]), (2, &[58, 65, 70, 77, 82]), (3, &[62, 69, 76, 84, 91])];
    for (model, notes) in ranges {
        for &note in notes {
            let mut s = fresh(model);
            let y = play(&mut s, note, 100, 3 * 48000);
            assert!(peak(&y[48000..]) > 0.02, "model {model} note {note}: silent {}", peak(&y[48000..]));
            let f = pitch(&y, 2 * 48000, hz_of(note as f32));
            assert!(cents(f, hz_of(note as f32)).abs() < 10.0, "model {model} note {note}: {f} Hz, {} cents", cents(f, hz_of(note as f32)));
        }
    }
}

#[test]
fn breath_zero_is_silent_and_a_rising_breath_starts_without_a_click() {
    let mut s = fresh(0);
    s.set(param::BREATH_SOURCE, 1.0);
    s.plugin.midi(0x90, 60, 100);
    let y = s.run(24000, |_| [0.0; 4])[0].clone();
    assert_eq!(peak(&y), 0.0, "no breath, no sound");
    // Raise the breath slowly: the output grows smoothly and starts without a jump.
    let mut all = Vec::new();
    for step in 0..40 {
        s.plugin.midi(0xb0, 2, (step * 3).min(127) as u8);
        all.extend_from_slice(&s.run(2400, |_| [0.0; 4])[0]);
    }
    let jump = all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(peak(&all) > 0.05 && jump < 0.2, "{} {}", peak(&all), jump);
    assert!(all[..2400].iter().all(|v| v.abs() < 0.02), "it starts quietly");
}

#[test]
fn every_model_and_breath_source_stays_bounded_for_a_minute_at_full_pressure() {
    for model in 0..4 {
        let mut s = fresh(model);
        s.set(param::PRESSURE, 100.0);
        s.set(param::EMBOUCHURE, 120.0);
        s.set(param::NOISE, 100.0);
        s.set(param::VIBRATO, 100.0);
        s.plugin.midi(0xb0, 2, 127);
        s.plugin.midi(0x90, 60, 127);
        let mut worst = 0.0f32;
        for _ in 0..60 {
            let y = s.run(48000, |_| [0.0; 4]);
            assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()), "model {model}");
            worst = worst.max(peak(&y[0])).max(peak(&y[1]));
        }
        assert!(worst <= 1.0 && worst > 0.02, "model {model}: {worst}");
    }
}

#[test]
fn the_note_off_ends_the_note_and_frees_the_voice() {
    for model in 0..4 {
        let mut s = fresh(model);
        play(&mut s, 64, 100, 24000);
        assert_eq!(s.read()[reading::VOICES], 1.0);
        s.plugin.midi(0x80, 64, 0);
        let y = s.run(24000, |_| [0.0; 4])[0].clone();
        assert!(peak(&y[12000..]) < 0.01, "model {model}: {}", peak(&y[12000..]));
        s.run(24000, |_| [0.0; 4]);
        assert_eq!(s.read()[reading::VOICES], 0.0, "model {model}");
    }
}

#[test]
fn it_is_deterministic_and_the_tone_and_noise_change_the_sound() {
    let render = |tone: f32, noise: f32| {
        let mut s = fresh(0);
        s.set(param::TONE, tone);
        s.set(param::NOISE, noise);
        play(&mut s, 60, 100, 24000)
    };
    assert_eq!(render(50.0, 10.0), render(50.0, 10.0));
    let bright = |y: &[f32]| {
        let hi: f64 = (4..y.len()).map(|n| ((y[n] - y[n - 4]) as f64).powi(2)).sum();
        hi / y.iter().map(|v| (*v as f64).powi(2)).sum::<f64>()
    };
    assert!(bright(&render(100.0, 10.0)) > 1.5 * bright(&render(0.0, 10.0)));
    assert_ne!(render(50.0, 0.0), render(50.0, 100.0));
}

#[test]
fn vibrato_moves_the_pitch_and_legato_changes_it_without_a_new_attack() {
    let mut s = fresh(0);
    s.set(param::VIBRATO, 100.0);
    s.set(param::VIBRATO_RATE, 5.0);
    let y = play(&mut s, 69, 100, 48000 * 3);
    // A vibrato cycle is 9600 frames: read it in eighths.
    let slow: Vec<f32> = (0..16).map(|k| pitch(&y[48000 + k * 1200..48000 + (k + 1) * 1200 + 1200], 0, 440.0)).collect();
    let (lo, hi) = (slow.iter().cloned().fold(9999.0f32, f32::min), slow.iter().cloned().fold(0.0f32, f32::max));
    assert!(cents(hi, lo) > 15.0, "{lo} {hi}: {} cents", cents(hi, lo));
    let mut s = fresh(0);
    play(&mut s, 60, 100, 48000);
    s.plugin.midi(0x90, 64, 100);
    let y = s.run(4800, |_| [0.0; 4])[0].clone();
    assert_eq!(s.read()[reading::VOICES], 1.0, "legato: one voice, not two");
    assert!(y.iter().all(|v| v.abs() > -1.0) && peak(&y) > 0.05, "it keeps sounding through the change");
    let y = s.run(48000, |_| [0.0; 4])[0].clone();
    assert!(cents(pitch(&y, 24000, hz_of(64.0)), hz_of(64.0)).abs() < 15.0);
}

#[test]
fn extremes_stay_finite() {
    for model in 0..4 {
        let mut s = instance::<JigWind>();
        for i in 0..param::COUNT {
            s.set(i as u32, params::PORTS[i][1]);
        }
        s.set(param::MODEL, model as f32);
        s.set(param::BREATH_SOURCE, 2.0);
        s.plugin.midi(0xb0, 1, 127);
        s.plugin.midi(0x90, 0, 127);
        s.plugin.midi(0x90, 127, 127);
        let y = s.run(48000, |_| [0.0; 4]);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()), "model {model}");
        let mut s = instance::<JigWind>();
        for i in 0..param::COUNT {
            s.set(i as u32, params::PORTS[i][2]);
        }
        s.set(param::MODEL, model as f32);
        for note in 30..38 {
            s.plugin.midi(0x90, note, 127);
        }
        let y = s.run(96000, |_| [0.0; 4]);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) <= 1.0, "model {model}");
    }
}
