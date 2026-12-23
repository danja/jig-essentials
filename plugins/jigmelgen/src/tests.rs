// plugins/jigmelgen/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const BAR: usize = 96000;
const STEP: usize = 6000;

fn fresh() -> Box<Instance<JigMelGen>> {
    instance::<JigMelGen>()
}

fn bars(s: &mut Instance<JigMelGen>, from_bar: usize, n: usize) -> Vec<(usize, u8, u8, u8)> {
    s.song(4.0 * from_bar as f64, 120.0, 4.0, n * BAR, 128, true)
}

fn ons(m: &[(usize, u8, u8, u8)]) -> Vec<(usize, u8)> {
    m.iter().filter(|e| e.1 & 0xf0 == 0x90).map(|e| (e.0, e.2)).collect()
}

#[test]
fn deterministic_in_any_block_size_after_a_jump_and_by_seed() {
    let mut a = fresh();
    a.set(param::DENSITY, 80.0);
    let reference = bars(&mut a, 0, 8);
    assert!(ons(&reference).len() > 20);
    for block in [1usize, 29, 100] {
        let mut b = fresh();
        b.set(param::DENSITY, 80.0);
        let frames = if block == 1 { BAR } else { 8 * BAR };
        let got = b.song(0.0, 120.0, 4.0, frames, block, true);
        assert_eq!(got, reference.iter().filter(|e| e.0 < frames).cloned().collect::<Vec<_>>(), "block {block}");
    }
    let mut c = fresh();
    c.set(param::DENSITY, 80.0);
    let jumped = ons(&bars(&mut c, 5, 1));
    let want: Vec<_> = ons(&reference).into_iter().filter(|e| e.0 >= 5 * BAR && e.0 < 6 * BAR).map(|e| (e.0 - 5 * BAR, e.1)).collect();
    assert_eq!(jumped, want);
    let mut d = fresh();
    d.set(param::DENSITY, 80.0);
    d.set(param::SEED, 2.0);
    assert_ne!(ons(&bars(&mut d, 0, 8)), ons(&reference));
}

#[test]
fn every_note_is_in_the_scale_and_the_range() {
    for scale in 0..7usize {
        for (seed, (low, high)) in [(1.0, (60.0, 84.0)), (2.0, (36.0, 48.0)), (3.0, (72.0, 96.0)), (4.0, (55.0, 59.0))] {
            let mut s = fresh();
            s.set(param::SCALE, scale as f32);
            s.set(param::KEY, 3.0);
            s.set(param::SEED, seed);
            s.set(param::LOW, low);
            s.set(param::HIGH, high);
            s.set(param::DENSITY, 100.0);
            s.set(param::LEAP, 80.0);
            let m = ons(&bars(&mut s, 0, 16));
            assert!(m.len() > 30);
            let sc = SCALE_OF[scale];
            for (_, note) in m {
                let in_scale = scale::SCALES[sc].iter().any(|d| (3 + d).rem_euclid(12) == (note as i32) % 12);
                assert!(in_scale, "scale {scale} range {low}-{high}: {note}");
                assert!(note as f32 >= low - 0.0 && note as f32 <= high, "scale {scale} range {low}-{high}: {note}");
            }
        }
    }
}

#[test]
fn the_last_note_of_each_phrase_is_the_tonic_third_or_fifth() {
    for scale in 0..7usize {
        for phrase in 0..4usize {
            let mut s = fresh();
            s.set(param::SCALE, scale as f32);
            s.set(param::PHRASE, phrase as f32);
            s.set(param::KEY, 9.0);
            s.set(param::DENSITY, 70.0);
            let m = bars(&mut s, 0, 16);
            let len = PHRASE_BARS[phrase] as usize;
            for p in 0..16 / len {
                // The last note-on in the phrase's last bar.
                let end = (p + 1) * len * BAR;
                let last = ons(&m).into_iter().filter(|e| e.0 < end && e.0 >= end - BAR).last();
                let (_, note) = last.expect("a note in the last bar");
                let interval = (note as i32 - 9).rem_euclid(12);
                assert!([0, 3, 4, 7].contains(&interval), "scale {scale} phrase {phrase}: {note}");
            }
        }
    }
}

#[test]
fn repetition_brings_motifs_back() {
    let rhythm = |m: &[(usize, u8, u8, u8)], bar: usize| -> Vec<usize> { ons(m).iter().filter(|e| e.0 / BAR == bar).map(|e| e.0 % BAR).collect() };
    let mut s = fresh();
    s.set(param::PHRASE, 2.0);
    s.set(param::REPETITION, 100.0);
    s.set(param::DENSITY, 60.0);
    let m = bars(&mut s, 0, 8);
    for p in 0..2 {
        let first = rhythm(&m, p * 4);
        assert!(!first.is_empty());
        assert!((1..4).all(|b| rhythm(&m, p * 4 + b) == first), "phrase {p}");
    }
    s.set(param::REPETITION, 0.0);
    let m = bars(&mut s, 0, 8);
    assert!((1..4).any(|b| rhythm(&m, b) != rhythm(&m, 0)), "no repetition");
    // The first half of a two-bar phrase and its second share rhythm at 100%.
    let mut s = fresh();
    s.set(param::PHRASE, 1.0);
    s.set(param::REPETITION, 100.0);
    let m = bars(&mut s, 0, 6);
    assert_eq!(rhythm(&m, 0), rhythm(&m, 1));
}

#[test]
fn strong_beats_favour_the_held_chord_and_leap_makes_bigger_jumps() {
    let mut s = fresh();
    s.set(param::HARMONY, 1.0);
    s.set(param::DENSITY, 100.0);
    s.set(param::LOW, 48.0);
    s.set(param::HIGH, 84.0);
    for n in [48u8, 52, 55] {
        s.plugin.midi(0x90, n, 100);
    }
    let m = ons(&bars(&mut s, 0, 8));
    let strong: Vec<_> = m.iter().filter(|e| (e.0 % BAR) % (4 * STEP) == 0).collect();
    assert!(strong.len() >= 16);
    assert!(strong.iter().all(|e| [0, 4, 7].contains(&(e.1 % 12))), "{:?}", strong.iter().map(|e| e.1 % 12).collect::<Vec<_>>());
    let jump = |leap: f32| {
        let mut s = fresh();
        s.set(param::LEAP, leap);
        s.set(param::DENSITY, 100.0);
        s.set(param::SEED, 3.0);
        let m = ons(&bars(&mut s, 0, 16));
        let total: i32 = m.windows(2).map(|w| (w[1].1 as i32 - w[0].1 as i32).abs()).sum();
        total as f64 / (m.len() - 1) as f64
    };
    assert!(jump(100.0) > 1.5 * jump(0.0), "{} {}", jump(100.0), jump(0.0));
}

#[test]
fn density_pairs_stop_and_reroll() {
    let count = |d: f32| {
        let mut s = fresh();
        s.set(param::DENSITY, d);
        ons(&bars(&mut s, 0, 8)).len()
    };
    assert_eq!(count(0.0), 0);
    assert!(count(100.0) > count(50.0) && count(50.0) > count(15.0) && count(15.0) > 0);
    let mut s = fresh();
    s.set(param::DENSITY, 100.0);
    let mut m = s.song(0.0, 120.0, 4.0, 3 * BAR + 3100, 128, true);
    m.extend(s.song(12.0 + 3100.0 * 2.0 / 48000.0, 120.0, 4.0, 128, 128, false).into_iter().map(|e| (e.0 + 3 * BAR + 3100, e.1, e.2, e.3)));
    let mut held = std::collections::HashMap::new();
    for e in &m {
        *held.entry((e.1 & 15, e.2)).or_insert(0i32) += if e.1 & 0xf0 == 0x90 { 1 } else { -1 };
        assert!(held.values().all(|v| (0..=1).contains(v)), "{e:?}");
    }
    assert!(held.values().all(|v| *v == 0), "{held:?}");
    let mut a = fresh();
    let first = ons(&bars(&mut a, 0, 4));
    a.set(param::REROLL, 1.0);
    a.set(param::REROLL, 0.0);
    let second = ons(&bars(&mut a, 0, 4));
    assert_ne!(first, second);
    let mut saved = [0u8; 8];
    let n = a.plugin.save_state(&mut saved);
    let mut b = fresh();
    assert!(b.plugin.load_state(&saved[..n]));
    assert_eq!(ons(&bars(&mut b, 0, 4)), second);
    // The notes last up to the next note, a little short of it.
    let mut s = fresh();
    s.set(param::DENSITY, 100.0);
    let m = bars(&mut s, 0, 1);
    let first_off = m.iter().find(|e| e.1 & 0xf0 == 0x80).unwrap();
    let first_on = m.iter().find(|e| e.1 & 0xf0 == 0x90).unwrap();
    assert!(first_off.0 > first_on.0 && first_off.0 <= first_on.0 + 4 * STEP);
    // Odd bar lengths and a note range backwards still play inside the range.
    for per_bar in [1.0, 3.0, 5.0, 8.0] {
        let mut s = fresh();
        s.set(param::LOW, 80.0);
        s.set(param::HIGH, 60.0);
        s.set(param::DENSITY, 100.0);
        let m = s.song(0.0, 120.0, per_bar, 8 * BAR, 128, true);
        assert!(ons(&m).iter().all(|e| (60..=80).contains(&e.1)), "{per_bar}");
    }
}

#[test]
fn a_contour_is_the_shape_of_the_phrase() {
    // The mean pitch of each quarter of a four-bar phrase, over many phrases.
    let quarters = |shape: f32| -> Vec<f64> {
        let mut s = fresh();
        s.set(param::PHRASE, 2.0);
        s.set(param::DENSITY, 80.0);
        s.set(param::LOW, 48.0);
        s.set(param::HIGH, 84.0);
        s.set(param::CONTOUR, shape);
        let m = ons(&bars(&mut s, 0, 64));
        assert!(m.iter().all(|e| (48..=84).contains(&e.1)));
        (0..4)
            .map(|q| {
                let notes: Vec<f64> = m.iter().filter(|e| e.0 / BAR % 4 == q).map(|e| e.1 as f64).collect();
                notes.iter().sum::<f64>() / notes.len() as f64
            })
            .collect()
    };
    let gap = 3.0;
    let up = quarters(1.0);
    assert!(up.windows(2).all(|w| w[1] > w[0] + gap), "rising {up:?}");
    let down = quarters(2.0);
    assert!(down.windows(2).all(|w| w[1] < w[0] - gap), "falling {down:?}");
    let arch = quarters(3.0);
    assert!(arch[1].min(arch[2]) > arch[0].max(arch[3]) + gap, "arch {arch:?}");
    let valley = quarters(4.0);
    assert!(valley[1].max(valley[2]) < valley[0].min(valley[3]) - gap, "valley {valley:?}");
    let wave = quarters(5.0);
    assert!(wave[0].min(wave[1]) > wave[2].max(wave[3]) + gap, "wave {wave:?}");
    let free = quarters(0.0);
    let spread = free.iter().cloned().fold(f64::MIN, f64::max) - free.iter().cloned().fold(f64::MAX, f64::min);
    assert!(spread < up[3] - up[0] - gap, "free {free:?}");
}

#[test]
fn an_answer_repeats_its_call_and_closes_it() {
    for scale in 0..7usize {
        for (phrase, contour) in [(0.0, 0.0), (1.0, 3.0), (2.0, 0.0), (3.0, 5.0)] {
            let mut s = fresh();
            // Harmony from a held chord, so both phrases have the same one under them.
            s.set(param::HARMONY, 1.0);
            for n in [50u8, 57, 62] {
                s.plugin.midi(0x90, n, 100);
            }
            s.set(param::KEY, 2.0);
            s.set(param::SCALE, scale as f32);
            s.set(param::PHRASE, phrase);
            s.set(param::CONTOUR, contour);
            s.set(param::DENSITY, 70.0);
            s.set(param::ANSWER, 1.0);
            let len = PHRASE_BARS[phrase as usize] as usize;
            let m = ons(&bars(&mut s, 0, 4 * len));
            let part = |p: usize| -> Vec<(usize, u8)> { m.iter().filter(|e| e.0 / (len * BAR) == p).map(|e| (e.0 - p * len * BAR, e.1)).collect() };
            for pair in 0..2 {
                let (call, answer) = (part(2 * pair), part(2 * pair + 1));
                let n = call.len();
                assert_eq!(call[..n - 1], answer[..n - 1], "scale {scale}, phrase {phrase}");
                assert_eq!(call[n - 1].0, answer[n - 1].0);
                let interval = |e: (usize, u8)| (e.1 as i32 - 2).rem_euclid(12);
                assert!([2, 7].contains(&interval(call[n - 1])), "scale {scale}: the call ends on {}", call[n - 1].1);
                assert_eq!(interval(answer[n - 1]), 0, "scale {scale}: the answer ends on {}", answer[n - 1].1);
            }
            assert_ne!(part(0), part(2), "the next pair is new");
        }
    }
    // A range with neither ending in it still plays inside itself.
    let mut s = fresh();
    s.set(param::ANSWER, 1.0);
    s.set(param::LOW, 64.0);
    s.set(param::HIGH, 65.0);
    let m = ons(&bars(&mut s, 0, 8));
    assert!(!m.is_empty() && m.iter().all(|e| (64..=65).contains(&e.1)));
}
