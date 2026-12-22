// plugins/jigarp/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const C: u8 = 60;
const E: u8 = 64;
const G: u8 = 67;
/// A sixteenth at 120 BPM.
const STEP: usize = 6000;

fn chord(s: &mut Instance<JigArp>) {
    for n in [C, E, G] {
        s.plugin.midi(0x90, n, 100);
    }
}

fn fresh() -> Box<Instance<JigArp>> {
    let mut s = instance::<JigArp>();
    chord(&mut s);
    s
}

fn play(s: &mut Instance<JigArp>, frames: usize) -> Vec<(usize, u8, u8, u8)> {
    s.song(0.0, 120.0, 4.0, frames, 128, true)
}

fn ons(m: &[(usize, u8, u8, u8)]) -> Vec<(usize, u8)> {
    m.iter().filter(|e| e.1 & 0xf0 == 0x90).map(|e| (e.0, e.2)).collect()
}

fn notes(m: &[(usize, u8, u8, u8)]) -> Vec<u8> {
    ons(m).into_iter().map(|e| e.1).collect()
}

#[test]
fn up_plays_c_e_g_every_sixteenth_exactly_in_any_block_size() {
    for block in [1usize, 31, 64, 128] {
        let mut s = fresh();
        let frames = if block == 1 { 12 * STEP } else { 30 * STEP };
        let m = s.song(0.0, 120.0, 4.0, frames, block, true);
        let on = ons(&m);
        assert_eq!(on.len(), frames / STEP, "block {block}");
        for (i, (frame, note)) in on.iter().enumerate() {
            assert_eq!((*frame, *note), (i * STEP, [C, E, G][i % 3]), "block {block}");
        }
    }
}

#[test]
fn the_patterns_order_the_notes() {
    let run = |pattern: f32, octaves: f32| {
        let mut s = fresh();
        s.set(param::PATTERN, pattern);
        s.set(param::OCTAVES, octaves);
        notes(&play(&mut s, 12 * STEP))
    };
    assert_eq!(run(0.0, 1.0), [C, E, G, C, E, G, C, E, G, C, E, G]);
    assert_eq!(run(1.0, 1.0), [G, E, C, G, E, C, G, E, C, G, E, C]);
    assert_eq!(run(2.0, 1.0), [C, E, G, E, C, E, G, E, C, E, G, E], "up-down: no repeated ends");
    assert_eq!(run(3.0, 1.0), [G, E, C, E, G, E, C, E, G, E, C, E]);
    assert_eq!(run(0.0, 2.0)[..7], [C, E, G, C + 12, E + 12, G + 12, C]);
    assert_eq!(run(2.0, 2.0)[..11], [C, E, G, C + 12, E + 12, G + 12, E + 12, C + 12, G, E, C]);
    // Chord: all three on every step, an octave higher on each of the octaves in turn.
    let mut s = fresh();
    s.set(param::PATTERN, 6.0);
    s.set(param::OCTAVES, 2.0);
    let m = ons(&play(&mut s, 4 * STEP));
    assert_eq!(m.iter().map(|e| (e.0 / STEP, e.1)).collect::<Vec<_>>(), [(0, C), (0, E), (0, G), (1, C + 12), (1, E + 12), (1, G + 12), (2, C), (2, E), (2, G), (3, C + 12), (3, E + 12), (3, G + 12)]);
    // Order played: G first, then C, then E.
    let mut s = instance::<JigArp>();
    s.set(param::PATTERN, 4.0);
    for n in [G, C, E] {
        s.plugin.midi(0x90, n, 100);
    }
    assert_eq!(notes(&play(&mut s, 6 * STEP)), [G, C, E, G, C, E]);
}

#[test]
fn random_is_a_function_of_the_seed_and_the_step() {
    let run = |seed: f32, from: f64| {
        let mut s = fresh();
        s.set(param::PATTERN, 5.0);
        s.set(param::SEED, seed);
        notes(&s.song(from, 120.0, 4.0, 64 * STEP, 128, true))
    };
    assert_eq!(run(7.0, 0.0), run(7.0, 0.0));
    assert_ne!(run(7.0, 0.0), run(8.0, 0.0));
    let all = run(7.0, 0.0);
    assert!([C, E, G].iter().all(|n| all.contains(n)) && all.iter().all(|n| [C, E, G].contains(n)));
    // Starting 8 steps in plays the same notes as playing through to there.
    assert_eq!(run(7.0, 2.0)[..56], all[8..64]);
}

#[test]
fn every_note_on_has_an_off_gate_sets_the_length_and_a_stop_hangs_nothing() {
    let mut s = fresh();
    s.set(param::GATE, 50.0);
    let m = play(&mut s, 12 * STEP);
    for (i, e) in m.iter().filter(|e| e.1 & 0xf0 == 0x80).enumerate() {
        assert_eq!(e.0, i * STEP + STEP / 2, "50% of a step");
    }
    // Releasing every key stops it at the next step, and nothing is left on.
    let mut s = fresh();
    let mut m = play(&mut s, 3 * STEP + 100);
    for n in [C, E, G] {
        s.plugin.midi(0x80, n, 0);
    }
    m.extend(s.song(3.0 * 0.25 + 100.0 * 2.0 / 48000.0, 120.0, 4.0, 6 * STEP, 128, true).into_iter().map(|e| (e.0 + 3 * STEP + 100, e.1, e.2, e.3)));
    assert_eq!(ons(&m).len(), 4);
    assert_eq!(m.iter().filter(|e| e.1 & 0xf0 == 0x80).count(), 4);
    // Gate over 100% overlaps: the same note again ends the one before it first.
    let mut s = instance::<JigArp>();
    s.plugin.midi(0x90, C, 100);
    s.set(param::GATE, 200.0);
    let m = play(&mut s, 4 * STEP);
    let status: Vec<u8> = m.iter().take(4).map(|e| e.1 >> 4).collect();
    assert_eq!(status, [9, 8, 9, 8], "{m:?}");
}

#[test]
fn latch_holds_until_a_new_chord_and_turning_it_off_lets_go() {
    let mut s = fresh();
    s.set(param::LATCH, 1.0);
    for n in [C, E, G] {
        s.plugin.midi(0x80, n, 0);
    }
    assert_eq!(notes(&play(&mut s, 3 * STEP)), [C, E, G], "still playing with the keys up");
    // A new chord replaces it.
    s.plugin.midi(0x90, 62, 100);
    s.plugin.midi(0x90, 65, 100);
    assert_eq!(notes(&s.song(0.0, 120.0, 4.0, 4 * STEP, 128, true)), [62, 65, 62, 65]);
    // Another key while one is still down adds to the chord.
    s.plugin.midi(0x90, 69, 100);
    assert_eq!(notes(&s.song(0.0, 120.0, 4.0, 3 * STEP, 128, true)), [62, 65, 69]);
    // Off: only the keys that are down remain.
    s.plugin.midi(0x80, 62, 0);
    s.set(param::LATCH, 0.0);
    assert_eq!(s.read()[reading::HELD], 2.0);
    assert_eq!(notes(&s.song(0.0, 120.0, 4.0, 3 * STEP, 128, true)), [65, 69, 65]);
}

#[test]
fn rests_skip_steps_in_a_repeating_sixteen_step_cycle() {
    let mut s = fresh();
    // Rest on steps 2, 3 and 16 (1-based).
    s.set(param::REST_2, 1.0);
    s.set(param::REST_3, 1.0);
    s.set(param::REST_16, 1.0);
    let on = ons(&play(&mut s, 32 * STEP));
    let at: Vec<usize> = on.iter().map(|(frame, _)| frame / STEP).collect();
    let expected: Vec<usize> = (0..32).filter(|k| ![1, 2, 15].contains(&(k % 16))).collect();
    assert_eq!(at, expected);
    // Resting does not consume a note of the underlying pattern.
    assert_eq!(on.iter().map(|e| e.1).collect::<Vec<_>>(),
        expected.iter().map(|k| [C, E, G][k % 3]).collect::<Vec<_>>());
    // The step reading still walks through the rests.
    assert_eq!(s.read()[reading::STEP], 31.0);
    // A rest silences the whole chord on that step.
    let mut s = fresh();
    s.set(param::PATTERN, 6.0);
    s.set(param::REST_2, 1.0);
    let m = ons(&play(&mut s, 4 * STEP));
    assert_eq!(m.iter().map(|e| e.0 / STEP).collect::<Vec<_>>(), [0, 0, 0, 2, 2, 2, 3, 3, 3]);
}

#[test]
fn rate_swing_and_velocity() {
    let first = |rate: f32| {
        let mut s = fresh();
        s.set(param::RATE, rate);
        ons(&play(&mut s, 2 * 48000)).iter().map(|e| e.0).collect::<Vec<_>>()
    };
    assert_eq!(first(0.0)[..3], [0, 24000, 48000], "quarters");
    assert_eq!(first(1.0)[..3], [0, 12000, 24000]);
    assert_eq!(first(2.0)[..3], [0, 8000, 16000], "triplets");
    assert_eq!(first(5.0)[..3], [0, 3000, 6000]);
    let mut s = fresh();
    s.set(param::SWING, 60.0);
    let times: Vec<usize> = ons(&play(&mut s, 6 * STEP)).iter().map(|e| e.0).collect();
    assert_eq!(times, [0, STEP + 1800, 2 * STEP, 3 * STEP + 1800, 4 * STEP, 5 * STEP + 1800]);
    let vels = |fixed: f32| {
        let mut s = instance::<JigArp>();
        s.set(param::VELOCITY, fixed);
        s.plugin.midi(0x90, C, 40);
        s.plugin.midi(0x90, E, 90);
        play(&mut s, 2 * STEP).iter().filter(|e| e.1 & 0xf0 == 0x90).map(|e| e.3).collect::<Vec<_>>()
    };
    assert_eq!(vels(0.0), [40, 90]);
    assert_eq!(vels(1.0), [100, 100]);
}

#[test]
fn it_runs_on_its_own_while_stopped_and_carries_on_through_a_start() {
    let mut s = fresh();
    let m = s.song(0.0, 120.0, 4.0, 5 * STEP, 128, false);
    assert_eq!(ons(&m).iter().map(|e| e.0).collect::<Vec<_>>(), [0, STEP, 2 * STEP, 3 * STEP, 4 * STEP]);
    // Pressing play: the song's position takes over and the notes still all end.
    let started = s.song(0.0, 90.0, 4.0, 4 * STEP, 128, true);
    assert!(!ons(&started).is_empty());
    let mut s = fresh();
    let mut m = s.song(0.0, 120.0, 4.0, 3 * STEP + 7, 128, false);
    m.extend(s.song(1000.0, 120.0, 4.0, 3 * STEP, 128, true).into_iter().map(|e| (e.0 + 3 * STEP + 7, e.1, e.2, e.3)));
    let mut stop = s.song(1000.0, 120.0, 4.0, 128, 128, false);
    m.append(&mut stop);
    assert!(m.iter().filter(|e| e.1 & 0xf0 == 0x90).count() >= 5);
    let tempo = {
        // The free clock uses the last tempo the host gave: 60 BPM.
        let mut s = fresh();
        s.song(0.0, 60.0, 4.0, 1000, 128, true);
        ons(&s.song(0.0, 60.0, 4.0, 3 * 2 * STEP, 128, false)).iter().map(|e| e.0).collect::<Vec<_>>()
    };
    assert!(tempo.windows(2).all(|w| w[1] - w[0] == 2 * STEP), "{tempo:?}");
}

#[test]
fn other_messages_pass_through_and_extremes_stay_well_formed() {
    let mut s = fresh();
    s.plugin.midi(0xb0, 64, 127);
    s.plugin.midi(0xe0, 1, 2);
    let m = play(&mut s, 128);
    assert!(m.contains(&(0, 0xb0, 64, 127)) && m.contains(&(0, 0xe0, 1, 2)));
    for i in 0..param::COUNT {
        for v in [PORTS[i][1], PORTS[i][2]] {
            let mut s = fresh();
            s.set(i as u32, v);
            for n in 20..40 {
                s.plugin.midi(0x90, n, 127);
            }
            let m = play(&mut s, 40 * STEP);
            assert!(m.iter().all(|e| e.2 < 128 && e.3 < 128));
            let on = m.iter().filter(|e| e.1 & 0xf0 == 0x90).count();
            let off = m.iter().filter(|e| e.1 & 0xf0 == 0x80).count();
            assert!(on >= off && on - off <= 24, "{i} {v}: {on} {off}");
        }
    }
    // Only sixteen keys are held; a seventeenth is ignored.
    let mut s = instance::<JigArp>();
    for n in 40..60 {
        s.plugin.midi(0x90, n, 100);
    }
    assert_eq!(s.read()[reading::HELD], 16.0);
}
