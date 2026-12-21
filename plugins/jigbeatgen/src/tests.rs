// plugins/jigbeatgen/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

/// Frames in a bar at 120 BPM in 4/4.
const BAR: usize = 96000;

fn fresh() -> Box<Instance<JigBeatGen>> {
    let mut s = instance::<JigBeatGen>();
    s.set(param::FILL, 0.0);
    s.set(param::HUMANISE, 0.0);
    s
}

fn song(s: &mut Instance<JigBeatGen>, bars: usize) -> Vec<(usize, u8, u8, u8)> {
    s.song(0.0, 120.0, 4.0, bars * BAR, 128, true)
}

fn ons(m: &[(usize, u8, u8, u8)]) -> Vec<(usize, u8, u8)> {
    m.iter().filter(|e| e.1 & 0xf0 == 0x90).map(|e| (e.0, e.2, e.3)).collect()
}

#[test]
fn the_same_seed_plays_the_same_notes_in_any_block_size_and_after_a_jump() {
    let reference = {
        let mut s = fresh();
        song(&mut s, 4)
    };
    assert!(ons(&reference).len() > 30);
    for block in [1usize, 17, 64, 100, 128] {
        let mut s = fresh();
        // A block of 1 is slow; render a bar of it and compare that much.
        let frames = if block == 1 { BAR } else { 4 * BAR };
        let got = s.song(0.0, 120.0, 4.0, frames, block, true);
        let want: Vec<_> = reference.iter().filter(|e| e.0 < frames).cloned().collect();
        assert_eq!(got, want, "block {block}");
    }
    // Jumping to bar 3 plays what the song plays there.
    let mut s = fresh();
    let jumped = s.song(8.0, 120.0, 4.0, BAR, 128, true);
    let want: Vec<_> = ons(&reference).into_iter().filter(|e| e.0 >= 2 * BAR && e.0 < 3 * BAR).map(|e| (e.0 - 2 * BAR, e.1, e.2)).collect();
    assert_eq!(ons(&jumped), want);
    // A loop back to the start plays the first bar again.
    let mut s = fresh();
    s.song(0.0, 120.0, 4.0, 2 * BAR, 128, true);
    let again = s.song(0.0, 120.0, 4.0, BAR, 128, true);
    let first: Vec<_> = ons(&reference).into_iter().filter(|e| e.0 < BAR).collect();
    assert_eq!(ons(&again), first);
    // Another seed is another beat.
    let mut s = fresh();
    s.set(param::SEED, 2.0);
    s.set(param::VARIATION, 100.0);
    assert_ne!(ons(&song(&mut s, 2)), ons(&reference).into_iter().filter(|e| e.0 < 2 * BAR).collect::<Vec<_>>());
}

#[test]
fn a_sixteenth_falls_every_6000_frames_and_swing_delays_the_odd_ones() {
    let mut s = fresh();
    s.set(param::STYLE, 1.0);
    s.set(param::DENSITY, 100.0);
    let m = song(&mut s, 2);
    assert!(ons(&m).iter().all(|e| e.0 % 6000 == 0), "{:?}", ons(&m).iter().filter(|e| e.0 % 6000 != 0).collect::<Vec<_>>());
    assert!(ons(&m).iter().any(|e| (e.0 / 6000) % 2 == 1), "off-beat sixteenths play");
    let mut s = fresh();
    s.set(param::STYLE, 1.0);
    s.set(param::DENSITY, 100.0);
    s.set(param::SWING, 60.0);
    let m = song(&mut s, 2);
    // 60% of half a step: 0.3 of 6000 frames.
    for e in ons(&m) {
        let step = e.0 / 6000;
        let late = e.0 - step * 6000;
        assert_eq!(late, if step % 2 == 1 { 1800 } else { 0 }, "{e:?}");
    }
}

#[test]
fn every_note_on_has_an_off_and_stopping_ends_whatever_sounds() {
    let mut s = fresh();
    s.set(param::DENSITY, 100.0);
    let mut m = song(&mut s, 4);
    // Stop in the middle of what is playing.
    let more = s.song(16.0, 120.0, 4.0, 3000, 128, true);
    m.extend(more.iter().map(|e| (e.0 + 4 * BAR, e.1, e.2, e.3)));
    let stopped = s.song(16.0 + 3000.0 / 12000.0, 120.0, 4.0, 128, 128, false);
    m.extend(stopped.iter().map(|e| (e.0 + 4 * BAR + 3000, e.1, e.2, e.3)));
    let mut held = std::collections::HashMap::new();
    for e in &m {
        match e.1 & 0xf0 {
            0x90 => *held.entry((e.1 & 15, e.2)).or_insert(0i32) += 1,
            0x80 => *held.entry((e.1 & 15, e.2)).or_insert(0i32) -= 1,
            _ => panic!("{e:?}"),
        }
        assert!(held.values().all(|v| *v >= 0 && *v <= 1), "overlapping or stray off at {e:?}");
    }
    assert!(held.values().all(|v| *v == 0), "hanging: {held:?}");
    // Nothing plays while stopped.
    let mut s = fresh();
    assert!(s.song(0.0, 120.0, 4.0, BAR, 128, false).is_empty());
}

#[test]
fn density_0_is_silent_and_100_plays_the_core_of_every_style() {
    for style in 0..7usize {
        let mut s = fresh();
        s.set(param::STYLE, style as f32);
        s.set(param::DENSITY, 0.0);
        assert!(song(&mut s, 2).is_empty(), "style {style}");
        let mut s = fresh();
        s.set(param::STYLE, style as f32);
        s.set(param::DENSITY, 100.0);
        s.set(param::VARIATION, 100.0);
        let m = ons(&song(&mut s, 3));
        for lane in 0..LANES {
            for step in 0..16 {
                if weight(style, lane, step) >= 1.0 {
                    let note = STYLES[style].notes[lane];
                    for bar in 0..3 {
                        let frame = (bar * 16 + step) * 6000;
                        assert!(m.iter().any(|e| e.0 == frame && e.1 == note), "style {style} lane {lane} step {step} bar {bar}");
                    }
                }
            }
        }
        // And the notes are on channel 10.
    }
    let mut s = fresh();
    s.set(param::DENSITY, 100.0);
    assert!(song(&mut s, 1).iter().all(|e| e.1 & 15 == 9));
    s.set(param::CHANNEL, 3.0);
    assert!(s.song(0.0, 120.0, 4.0, BAR, 128, true).iter().all(|e| e.1 & 15 == 2));
}

#[test]
fn every_pattern_is_sixteen_steps() {
    for st in STYLES.iter() {
        for l in st.lanes {
            assert_eq!(l.len(), 16);
        }
    }
}

#[test]
fn variation_changes_the_bars_and_density_the_count() {
    let bar = |s: &mut Instance<JigBeatGen>, b: usize| -> Vec<(usize, u8)> { ons(&s.song(4.0 * b as f64, 120.0, 4.0, BAR, 128, true)).into_iter().map(|e| (e.0, e.1)).collect() };
    let mut s = fresh();
    s.set(param::VARIATION, 0.0);
    let first = bar(&mut s, 0);
    assert!((1..6).all(|b| bar(&mut s, b) == first), "no variation: every bar the same");
    s.set(param::VARIATION, 100.0);
    assert!((1..6).any(|b| bar(&mut s, b) != first), "variation");
    let count = |density: f32| {
        let mut s = fresh();
        s.set(param::DENSITY, density);
        ons(&song(&mut s, 8)).len()
    };
    assert!(count(100.0) > count(50.0) && count(50.0) > count(20.0) && count(20.0) > 0, "{} {} {}", count(100.0), count(50.0), count(20.0));
}

#[test]
fn a_fill_rolls_in_the_last_beat_of_the_last_bar_and_a_crash_follows() {
    let mut s = instance::<JigBeatGen>();
    s.set(param::FILL, 1.0);
    s.set(param::DENSITY, 100.0);
    s.set(param::HUMANISE, 0.0);
    let m = ons(&song(&mut s, 9));
    // Bar 4 (index 3) is the fill: the hats are gone from its last beat; the roll is on the snare and toms.
    let fill: Vec<_> = m.iter().filter(|e| e.0 >= 3 * BAR + 12 * 6000 && e.0 < 4 * BAR).collect();
    assert!(!fill.is_empty() && fill.iter().all(|e| matches!(e.1, 36 | 38 | 50 | 47 | 45)), "{fill:?}");
    assert!(fill.iter().filter(|e| e.1 != 36).count() >= 3);
    assert!(m.iter().any(|e| e.0 == 4 * BAR && e.1 == CRASH));
    assert!(!m.iter().any(|e| e.1 == CRASH && e.0 != 4 * BAR && e.0 != 8 * BAR), "only after a fill");
    // Off: none.
    let mut s = fresh();
    s.set(param::DENSITY, 100.0);
    assert!(!ons(&song(&mut s, 5)).iter().any(|e| e.1 == CRASH));
}

#[test]
fn humanise_varies_velocity_and_reroll_changes_the_beat_and_is_remembered() {
    let vels = |h: f32| {
        let mut s = fresh();
        s.set(param::HUMANISE, h);
        s.set(param::DENSITY, 100.0);
        let m = ons(&song(&mut s, 8));
        // The core kick, on the first beat of each bar: the same strength every time unless humanised.
        let kicks: Vec<u8> = m.iter().filter(|e| e.1 == 36 && e.0 % BAR == 0).map(|e| e.2).collect();
        (kicks.iter().max().unwrap() - kicks.iter().min().unwrap(), kicks.len())
    };
    assert_eq!(vels(0.0).0, 0);
    assert!(vels(100.0).0 >= 10, "{:?}", vels(100.0));
    assert_eq!(vels(0.0).1, 8);
    let mut a = fresh();
    a.set(param::VARIATION, 100.0);
    let first = song(&mut a, 2);
    a.set(param::REROLL, 1.0);
    a.set(param::REROLL, 0.0);
    let second = a.song(0.0, 120.0, 4.0, 2 * BAR, 128, true);
    assert_ne!(ons(&first), ons(&second), "a new pattern");
    let mut saved = [0u8; 8];
    let n = a.plugin.save_state(&mut saved);
    let mut b = fresh();
    b.set(param::VARIATION, 100.0);
    assert!(b.plugin.load_state(&saved[..n]));
    assert_eq!(ons(&b.song(0.0, 120.0, 4.0, 2 * BAR, 128, true)), ons(&second), "the reroll is saved");
    assert!(!b.plugin.load_state(&[1, 2]));
}

#[test]
fn odd_time_signatures_and_extremes_never_hang_a_note_or_panic() {
    for per_bar in [1.0, 3.0, 5.0, 7.0, 0.0] {
        let mut s = fresh();
        s.set(param::DENSITY, 100.0);
        s.set(param::FILL, 1.0);
        let mut m = s.song(0.0, 120.0, per_bar, 8 * BAR, 128, true);
        m.extend(s.song(100.0, 120.0, per_bar, 128, 128, false).into_iter().map(|e| (e.0 + 8 * BAR, e.1, e.2, e.3)));
        let on = m.iter().filter(|e| e.1 & 0xf0 == 0x90).count();
        let off = m.iter().filter(|e| e.1 & 0xf0 == 0x80).count();
        assert_eq!(on, off, "{per_bar}: {on} {off}");
        assert!(on > 0);
    }
    for bpm in [1.0, 20.0, 300.0, 960.0] {
        let mut s = fresh();
        s.set(param::DENSITY, 100.0);
        let m = s.song(0.0, bpm, 4.0, 96000, 128, true);
        assert!(m.iter().all(|e| e.2 < 128 && e.3 < 128));
    }
}
