// plugins/jigdrum/src/tests.rs

use super::*;
use crate::engine::{CYM, KICK, PERC, SNARE, TOMS};
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::{testing, Instance};

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigDrum>> {
    let mut s = instance::<JigDrum>();
    s.set(param::ROOM, 0.0);
    s
}

fn hit(s: &mut Instance<JigDrum>, note: u8, velocity: u8, frames: usize) -> Vec<f32> {
    s.plugin.midi(0x99, note, velocity);
    s.run(frames, |_| [0.0; 4])[0].clone()
}

fn silence(s: &mut Instance<JigDrum>, frames: usize) -> Vec<f32> {
    s.run(frames, |_| [0.0; 4])[0].clone()
}

/// Seconds until the level has fallen 40 dB from its peak and stays there.
fn t40(y: &[f32]) -> f32 {
    let top = peak(y);
    let last = (0..y.len() / 480).rev().find(|&b| peak(&y[b * 480..(b + 1) * 480]) > top * 0.01).unwrap_or(0);
    (last + 1) as f32 * 0.01
}

fn energy_above(y: &[f32], hz: f32) -> f32 {
    // A crude high-pass by differencing, repeated, whose corner is near hz.
    let k = (RATE / (hz * 2.0)).max(1.0) as usize;
    let mut e = 0.0f64;
    for n in k..y.len() {
        let d = (y[n] - y[n - k]) as f64;
        e += d * d;
    }
    e as f32
}

#[test]
fn every_drum_of_the_map_sounds_ends_and_stays_finite() {
    for note in 35..=81u8 {
        let mut s = fresh();
        let y = hit(&mut s, note, 100, 4 * 48000);
        assert!(y.iter().all(|v| v.is_finite()), "note {note}");
        assert!(peak(&y) > 0.02 && peak(&y) < 1.0, "note {note}: peak {}", peak(&y));
        assert!(peak(&y[3 * 48000..]) < 0.001, "note {note} still sounds at 3 s: {}", peak(&y[3 * 48000..]));
        assert_eq!(s.read()[reading::VOICES], 0.0, "note {note}");
    }
    // A note with no drum does nothing.
    let mut s = fresh();
    assert_eq!(peak(&hit(&mut s, 20, 127, 4800)), 0.0);
    assert_eq!(peak(&hit(&mut s, 100, 127, 4800)), 0.0);
}

#[test]
fn the_same_note_always_sounds_the_same() {
    let render = || {
        let mut s = fresh();
        let a = hit(&mut s, 38, 100, 4800);
        let b = hit(&mut s, 42, 100, 4800);
        (a, b)
    };
    assert_eq!(render(), render());
}

#[test]
fn the_kick_is_low_and_tune_moves_it_by_the_interval() {
    let tail_hz = |tune: f32| {
        let mut s = fresh();
        s.set(param::KICK_TUNE, tune);
        s.set(param::KICK_DECAY, 400.0);
        let y = hit(&mut s, 36, 127, 48000);
        // After the sweep, the fundamental.
        let seg = &y[12000..30000];
        let ups: Vec<usize> = (1..seg.len()).filter(|&n| seg[n - 1] < 0.0 && seg[n] >= 0.0).collect();
        (ups.len() - 1) as f32 * RATE / (ups[ups.len() - 1] - ups[0]) as f32
    };
    let (a, b) = (tail_hz(0.0), tail_hz(12.0));
    assert!(a > 35.0 && a < 80.0, "{a}");
    assert!((b / a - 2.0).abs() < 0.05, "{a} {b}");
}

#[test]
fn decay_scales_the_length_and_level_and_velocity_scale_the_loudness() {
    let length = |decay: f32| {
        let mut s = fresh();
        s.set(param::TOMS_DECAY, decay);
        t40(&hit(&mut s, 45, 100, 3 * 48000))
    };
    let (short, normal, long) = (length(50.0), length(100.0), length(200.0));
    assert!(short < 0.7 * normal && long > 1.5 * normal, "{short} {normal} {long}");
    let level = |gain: f32, velocity: u8| {
        let mut s = fresh();
        s.set(param::SNARE_LEVEL, gain);
        peak(&hit(&mut s, 38, velocity, 9600))
    };
    assert!((20.0 * (level(-12.0, 100) / level(0.0, 100)).log10() + 12.0).abs() < 0.5);
    assert!(level(0.0, 40) < 0.6 * level(0.0, 127) && level(0.0, 40) > 0.1 * level(0.0, 127));
}

#[test]
fn tone_brightens_and_the_closed_hat_is_bright() {
    let bright = |tone: f32| {
        let mut s = fresh();
        s.set(param::SNARE_TONE, tone);
        let y = hit(&mut s, 38, 110, 9600);
        energy_above(&y, 4000.0) / energy_above(&y, 100.0).max(1e-12)
    };
    assert!(bright(100.0) > 1.15 * bright(-100.0), "{} {}", bright(100.0), bright(-100.0));
    let mut s = fresh();
    let hat = hit(&mut s, 42, 110, 4800);
    assert!(energy_above(&hat, 5000.0) > 0.5 * energy_above(&hat, 100.0), "a hat is mostly high");
    let mut s = fresh();
    let kick = hit(&mut s, 36, 110, 9600);
    assert!(energy_above(&kick, 5000.0) < 0.05 * energy_above(&kick, 30.0), "a kick is mostly low");
}

#[test]
fn the_closed_hat_chokes_the_open_hat() {
    let tail = |choke: bool| {
        let mut s = fresh();
        s.plugin.midi(0x99, 46, 110);
        s.run(2400, |_| [0.0; 4]);
        if choke {
            s.plugin.midi(0x99, 42, 1);
        }
        let y = silence(&mut s, 24000);
        peak(&y[6000..])
    };
    assert!(tail(true) < 0.01 * tail(false), "{} {}", tail(true), tail(false));
    // A kick does not choke it.
    let mut s = fresh();
    s.plugin.midi(0x99, 46, 110);
    s.run(2400, |_| [0.0; 4]);
    s.plugin.midi(0x99, 36, 1);
    assert!(peak(&silence(&mut s, 24000)[6000..]) > 0.003);
}

#[test]
fn note_off_does_not_cut_a_drum_and_many_at_once_are_fine() {
    let mut s = fresh();
    s.plugin.midi(0x99, 49, 110);
    s.run(2400, |_| [0.0; 4]);
    s.plugin.midi(0x89, 49, 0);
    assert!(peak(&silence(&mut s, 24000)) > 0.05, "a cymbal rings through its note-off");
    let mut s = fresh();
    for note in 35..=81u8 {
        s.plugin.midi(0x99, note, 127);
    }
    let y = s.run(48000, |_| [0.0; 4]);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) <= 1.0, "{}", peak(&y[0]));
    silence(&mut s, 5 * 48000);
    assert_eq!(s.read()[reading::VOICES], 0.0);
}

#[test]
fn the_kits_differ_and_the_808_kick_rings_longer() {
    let kicks: Vec<Vec<f32>> = (0..5)
        .map(|kit| {
            let mut s = fresh();
            s.set(param::KIT, kit as f32);
            hit(&mut s, 36, 110, 2 * 48000)
        })
        .collect();
    for a in 0..5 {
        assert!(kicks[a].iter().all(|v| v.is_finite()) && peak(&kicks[a]) > 0.05);
        for b in a + 1..5 {
            assert_ne!(kicks[a], kicks[b], "kits {a} and {b} sound the same");
        }
    }
    assert!(t40(&kicks[2]) > 1.8 * t40(&kicks[3]), "{} {}", t40(&kicks[2]), t40(&kicks[3]));
}

#[test]
fn the_room_adds_a_tail_and_drive_adds_weight_without_going_over() {
    let tail = |room: f32| {
        let mut s = fresh();
        s.set(param::ROOM, room);
        peak(&hit(&mut s, 38, 110, 48000)[14400..])
    };
    assert!(tail(100.0) > 20.0 * tail(0.0), "{} {}", tail(100.0), tail(0.0));
    let loud = |drive: f32| {
        let mut s = fresh();
        s.set(param::DRIVE, drive);
        rms(&hit(&mut s, 36, 127, 9600))
    };
    assert!(loud(24.0) > loud(0.0), "{} {}", loud(24.0), loud(0.0));
    let mut s = fresh();
    s.set(param::DRIVE, 24.0);
    for note in 35..=81u8 {
        s.plugin.midi(0x99, note, 127);
    }
    assert!(peak(&s.run(9600, |_| [0.0; 4])[0]) <= 1.0);
}

#[test]
fn the_drums_are_placed_on_a_stage() {
    let mut s = fresh();
    let y = {
        s.plugin.midi(0x99, 49, 110);
        s.run(9600, |_| [0.0; 4])
    };
    // The crash is on the left, the ride on the right.
    assert!(rms(&y[0]) > 1.5 * rms(&y[1]));
    let mut s = fresh();
    s.plugin.midi(0x99, 51, 110);
    let y = s.run(9600, |_| [0.0; 4]);
    assert!(rms(&y[1]) > 1.2 * rms(&y[0]));
    let mut s = fresh();
    s.plugin.midi(0x99, 36, 110);
    let y = s.run(9600, |_| [0.0; 4]);
    assert!((rms(&y[0]) / rms(&y[1]) - 1.0).abs() < 0.001, "the kick is centred");
}

#[test]
fn extremes_stay_finite() {
    let mut s = instance::<JigDrum>();
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][2]);
    }
    for note in 35..=81u8 {
        s.plugin.midi(0x99, note, 127);
    }
    let y = s.run(96000, |_| [0.0; 4]);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) <= 1.0);
    let mut s = instance::<JigDrum>();
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][1]);
    }
    for note in 35..=81u8 {
        s.plugin.midi(0x99, note, 1);
    }
    let y = s.run(48000, |_| [0.0; 4]);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
}

fn say(s: &mut Instance<JigDrum>, bytes: &[u8]) {
    s.plugin.message(bytes);
}

#[test]
fn a_pad_plays_its_drum_as_a_note_does_and_frees_its_voice() {
    let mut a = fresh();
    say(&mut a, &[PLAY, 38, 100]);
    let mut b = fresh();
    assert_eq!(silence(&mut a, 48000 * 3), hit(&mut b, 38, 100, 48000 * 3));
    assert_eq!(a.read()[reading::VOICES], 0.0);
    // What is not a drum, a velocity of nothing, and nonsense do nothing.
    for bytes in [&[PLAY, 34, 100][..], &[PLAY, 82, 100], &[PLAY, 38, 0], &[PLAY, 38, 200], &[], &[9, 9], &[SET, 38, 5, 1], &[SET, 200, 0, 1]] {
        say(&mut a, bytes);
    }
    assert_eq!(peak(&silence(&mut a, 4800)), 0.0);
    assert_eq!(a.plugin.drum, [[0; SETTINGS]; DRUMS]);
}

#[test]
fn a_drum_has_settings_of_its_own_over_its_groups() {
    let loud = |s: &mut Instance<JigDrum>, note| rms(&hit(s, note, 100, 24000));
    let mut s = fresh();
    let (before, other) = (loud(&mut s, 41), loud(&mut fresh(), 50));
    let mut s = fresh();
    say(&mut s, &[SET, 41, LEVEL as u8, -24i8 as u8]);
    assert!((testing::db(loud(&mut s, 41) / before) + 12.0).abs() < 0.3, "24 half-decibels down");
    assert!((loud(&mut s, 50) / other - 1.0).abs() < 0.02, "another tom is left alone");
    // Decay: 32 steps is double. Pan: a kick moved hard left is on the left only.
    let mut s = fresh();
    let short = t40(&hit(&mut s, 45, 100, 96000));
    say(&mut s, &[SET, 45, DECAY as u8, 32]);
    let long = t40(&hit(&mut s, 45, 100, 96000));
    assert!((1.7..2.3).contains(&(long / short)), "{short} {long}");
    say(&mut s, &[SET, 36, PAN as u8, -100i8 as u8]);
    s.plugin.midi(0x99, 36, 100);
    let y = s.run(9600, |_| [0.0; 4]);
    assert!(peak(&y[0]) > 0.1 && peak(&y[1]) < 0.001 + peak(&y[0]) * 0.2);
    // Values past a range stop at it, and Reset puts all five back.
    say(&mut s, &[SET, 45, LEVEL as u8, 127]);
    assert_eq!(s.plugin.drum[10][LEVEL], 12);
    say(&mut s, &[RESET, 45]);
    assert_eq!(s.plugin.drum[10], [0; SETTINGS]);
}

#[test]
fn drum_settings_are_saved_and_a_bad_file_is_refused() {
    let mut s = fresh();
    say(&mut s, &[SET, 81, TUNE as u8, -8i8 as u8]);
    say(&mut s, &[SET, 35, PAN as u8, 40]);
    let mut bytes = [0u8; jig_dsp::plugin::STATE_BYTES];
    let n = s.plugin.save_state(&mut bytes);
    let mut t = fresh();
    assert!(t.plugin.load_state(&bytes[..n]));
    assert_eq!(t.plugin.drum, s.plugin.drum);
    assert!(!t.plugin.load_state(&bytes[..n - 1]) && !t.plugin.load_state(&[]));
    bytes[0] = 9;
    assert!(!t.plugin.load_state(&bytes[..n]), "a later version");
    assert_eq!(s.plugin.save_state(&mut [0u8; 8]), 0);
}

#[test]
fn each_group_leaves_alone_on_its_own_output() {
    let notes = [(36, KICK), (38, SNARE), (42, HAT), (46, OPEN), (45, TOMS), (49, CYM), (56, PERC)];
    for (note, group) in notes {
        let mut s = fresh();
        s.plugin.midi(0x99, note, 100);
        s.run(128, |_| [0.0; 4]);
        for g in 0..GROUPS {
            for c in 0..2 {
                let y = &s.io.aux[g * 2 + c];
                if g == group {
                    assert_eq!(y, &s.io.output[c], "note {note}: with no room or drive the main output is the same");
                    assert!(peak(y) > 0.0);
                } else {
                    assert_eq!(peak(y), 0.0, "note {note} on output {}", g + 2);
                }
            }
        }
        // Room only: with the room off, the main output is silent and the group's is not.
        s.set(param::MAIN_MIX, 1.0);
        s.run(128, |_| [0.0; 4]);
        assert_eq!(peak(&s.io.output[0]), 0.0);
        assert!(peak(&s.io.aux[group * 2]) > 0.0);
    }
}

#[test]
fn the_readings_show_the_pads_and_the_chosen_drum() {
    let mut s = fresh();
    assert_eq!(s.read()[reading::SELECTED], 38.0);
    say(&mut s, &[SELECT, 46]);
    say(&mut s, &[SET, 46, TONE as u8, 30]);
    say(&mut s, &[PLAY, 46, 127]);
    silence(&mut s, 480);
    let r = s.read();
    assert_eq!((r[reading::SELECTED], r[reading::DRUM_TONE]), (46.0, 30.0));
    let pad = r[reading::PAD35 + 11];
    assert!(pad > 2.0 && pad <= 3.0, "sounding and with settings of its own: {pad}");
    assert_eq!(r[reading::PAD35], 0.0);
    silence(&mut s, 48000 * 2);
    assert_eq!(s.read()[reading::PAD35 + 11], 2.0);
}
