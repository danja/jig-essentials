// plugins/jigbassgen/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const BAR: usize = 96000;
const STEP: usize = 6000;

fn fresh() -> Box<Instance<JigBassGen>> {
    instance::<JigBassGen>()
}

fn hold(s: &mut Instance<JigBassGen>, notes: &[u8]) {
    for n in 0..128u8 {
        s.plugin.midi(0x80, n, 0);
    }
    for &n in notes {
        s.plugin.midi(0x90, n, 100);
    }
}

fn bars(s: &mut Instance<JigBassGen>, from: f64, n: usize) -> Vec<(usize, u8, u8, u8)> {
    s.song(from, 120.0, 4.0, n * BAR, 128, true)
}

fn ons(m: &[(usize, u8, u8, u8)]) -> Vec<(usize, u8)> {
    m.iter().filter(|e| e.1 & 0xf0 == 0x90).map(|e| (e.0, e.2)).collect()
}

fn pcs(m: &[(usize, u8, u8, u8)]) -> Vec<u8> {
    ons(m).iter().map(|e| e.1 % 12).collect()
}

const C: u8 = 48;
const E: u8 = 52;
const G: u8 = 55;

#[test]
fn deterministic_for_a_seed_in_any_block_size_and_after_a_jump() {
    for style in 0..6 {
        let mut a = fresh();
        a.set(param::STYLE, style as f32);
        a.set(param::DENSITY, 80.0);
        hold(&mut a, &[C, E, G]);
        let reference = bars(&mut a, 0.0, 6);
        assert!(!reference.is_empty(), "style {style}");
        for block in [1usize, 37, 100] {
            let mut b = fresh();
            b.set(param::STYLE, style as f32);
            b.set(param::DENSITY, 80.0);
            hold(&mut b, &[C, E, G]);
            let frames = if block == 1 { BAR } else { 6 * BAR };
            let got = b.song(0.0, 120.0, 4.0, frames, block, true);
            let want: Vec<_> = reference.iter().filter(|e| e.0 < frames).cloned().collect();
            assert_eq!(got, want, "style {style} block {block}");
        }
        let fresh_at = |from: f64| {
            let mut c = fresh();
            c.set(param::STYLE, style as f32);
            c.set(param::DENSITY, 80.0);
            hold(&mut c, &[C, E, G]);
            // Played through to there, and jumped to.
            ons(&c.song(from, 120.0, 4.0, BAR, 128, true))
        };
        let through: Vec<_> = ons(&reference).into_iter().filter(|e| e.0 >= 3 * BAR && e.0 < 4 * BAR).map(|e| (e.0 - 3 * BAR, e.1)).collect();
        assert_eq!(fresh_at(12.0), through, "style {style}: bar 4 by a jump");
    }
    let run = |seed: f32| {
        let mut s = fresh();
        s.set(param::STYLE, 4.0);
        s.set(param::SEED, seed);
        hold(&mut s, &[C, E, G]);
        ons(&bars(&mut s, 0.0, 4))
    };
    assert_ne!(run(1.0), run(2.0));
    assert_eq!(run(5.0), run(5.0));
}

#[test]
fn root_style_is_always_the_root_and_follows_the_key_progression() {
    let mut s = fresh();
    s.set(param::STYLE, 0.0);
    s.set(param::DENSITY, 100.0);
    s.set(param::HARMONY, 1.0);
    s.set(param::SCALE, 1.0);
    let m = bars(&mut s, 0.0, 4);
    // C minor: i, VI, iv, v are C, G#, F, G.
    let per_bar: Vec<Vec<u8>> = (0..4).map(|b| pcs(&m.iter().filter(|e| e.0 / BAR == b).cloned().collect::<Vec<_>>())).collect();
    assert_eq!(per_bar.iter().map(|v| v[0]).collect::<Vec<_>>(), [0, 8, 5, 7]);
    assert!(per_bar.iter().zip([0u8, 8, 5, 7]).all(|(v, r)| !v.is_empty() && v.iter().all(|p| *p == r)), "{per_bar:?}");
    // The notes are in the bass's octave: C1 to C2 by default.
    assert!(ons(&m).iter().all(|e| (24..36).contains(&e.1)), "{:?}", ons(&m));
    s.set(param::OCTAVE, 3.0);
    assert!(ons(&bars(&mut s, 0.0, 1)).iter().all(|e| (48..60).contains(&e.1)));
    // The key moves it.
    s.set(param::OCTAVE, 1.0);
    s.set(param::KEY, 2.0);
    assert!(pcs(&bars(&mut s, 0.0, 1)).iter().all(|p| *p == 2));
}

#[test]
fn midi_in_chords_are_followed_and_a_change_takes_effect_at_the_next_step() {
    let mut s = fresh();
    s.set(param::STYLE, 0.0);
    s.set(param::DENSITY, 100.0);
    hold(&mut s, &[C, E, G]);
    let first = s.song(0.0, 120.0, 4.0, BAR, 128, true);
    assert!(pcs(&first).iter().all(|p| *p == 0));
    // A G chord arrives half way through the second bar: from its next step the line is on G.
    let half = s.song(4.0, 120.0, 4.0, BAR / 2 + 100, 128, true);
    hold(&mut s, &[43, 47, 50]);
    let rest = s.song(4.0 + (BAR / 2 + 100) as f64 * 2.0 / 48000.0, 120.0, 4.0, BAR / 2 - 100, 128, true);
    assert!(pcs(&half).iter().all(|p| *p == 0));
    assert!(!pcs(&rest).is_empty() && pcs(&rest).iter().all(|p| *p == 7), "{:?}", pcs(&rest));
    // With nothing held it plays the key's progression.
    let mut s = fresh();
    s.set(param::DENSITY, 100.0);
    s.set(param::STYLE, 0.0);
    assert!(!ons(&bars(&mut s, 0.0, 1)).is_empty());
    // Harmony from Key ignores what is held.
    hold(&mut s, &[43]);
    s.set(param::HARMONY, 1.0);
    assert!(pcs(&bars(&mut s, 0.0, 1)).iter().all(|p| *p == 0));
}

#[test]
fn every_note_is_in_the_chord_or_the_scale() {
    for style in 0..6 {
        for scale in 0..6 {
            let mut s = fresh();
            s.set(param::STYLE, style as f32);
            s.set(param::SCALE, scale as f32);
            s.set(param::DENSITY, 100.0);
            s.set(param::KEY, 7.0);
            s.set(param::HARMONY, 1.0);
            let m = bars(&mut s, 0.0, 8);
            let sc = SCALE_OF[scale];
            let in_scale: Vec<u8> = (0..60).map(|k| (scale::note(sc, 7, k - 20) as u8) % 12).collect();
            assert!(!ons(&m).is_empty());
            for (_, note) in ons(&m) {
                assert!(in_scale.contains(&(note % 12)), "style {style} scale {scale}: {note}");
                assert!((12..100).contains(&note), "style {style} scale {scale}: {note}");
            }
        }
    }
    // With a held chord, the chord's tones are also fine: an E major chord in C minor.
    let mut s = fresh();
    s.set(param::STYLE, 5.0);
    s.set(param::DENSITY, 100.0);
    hold(&mut s, &[40, 44, 47]);
    let p = pcs(&bars(&mut s, 0.0, 1));
    assert!(p.iter().all(|x| [4, 8, 11].contains(x)), "{p:?}");
}

#[test]
fn the_styles_have_their_shapes() {
    let mut s = fresh();
    s.set(param::STYLE, 1.0);
    s.set(param::DENSITY, 100.0);
    hold(&mut s, &[C, E, G]);
    let m = ons(&bars(&mut s, 0.0, 1));
    // Eighths, alternating the root and its octave.
    assert_eq!(m.iter().map(|e| e.0).collect::<Vec<_>>(), (0..8).map(|i| i * 2 * STEP).collect::<Vec<_>>());
    assert_eq!(m.iter().map(|e| e.1).collect::<Vec<_>>(), [24, 36, 24, 36, 24, 36, 24, 36]);
    // Arpeggio: root, third, fifth, octave.
    s.set(param::STYLE, 5.0);
    let a: Vec<u8> = ons(&bars(&mut s, 0.0, 1)).iter().map(|e| e.1).collect();
    assert_eq!(a[..4], [24, 28, 31, 36]);
    // Walking: four to the bar at density 50%, a quarter apart.
    s.set(param::STYLE, 2.0);
    s.set(param::DENSITY, 50.0);
    let w = ons(&bars(&mut s, 0.0, 2));
    let quarters: Vec<usize> = w.iter().map(|e| e.0).filter(|f| f % (4 * STEP) == 0).collect();
    assert_eq!(quarters.len(), 8, "{w:?}");
    assert_eq!(w[0].1, 24);
    // Gate sets the length; Swing puts odd steps late.
    s.set(param::STYLE, 1.0);
    s.set(param::DENSITY, 100.0);
    s.set(param::GATE, 50.0);
    let m = bars(&mut s, 0.0, 1);
    let first_off = m.iter().find(|e| e.1 & 0xf0 == 0x80).unwrap();
    assert_eq!(first_off.0, STEP / 2);
    // Density 0 is silent; more density, more notes.
    let count = |d: f32| {
        let mut s = fresh();
        s.set(param::STYLE, 3.0);
        s.set(param::DENSITY, d);
        hold(&mut s, &[C, E, G]);
        ons(&bars(&mut s, 0.0, 8)).len()
    };
    assert_eq!(count(0.0), 0);
    assert!(count(100.0) > count(50.0) && count(50.0) > count(10.0) && count(10.0) > 0, "{} {} {}", count(100.0), count(50.0), count(10.0));
}

#[test]
fn every_note_on_has_an_off_and_stopping_hangs_nothing_and_reroll_is_saved() {
    for style in 0..6 {
        let mut s = fresh();
        s.set(param::STYLE, style as f32);
        s.set(param::DENSITY, 100.0);
        hold(&mut s, &[C, E, G]);
        let mut m = s.song(0.0, 120.0, 4.0, 3 * BAR + 3100, 128, true);
        m.extend(s.song(12.0 + 3100.0 * 2.0 / 48000.0, 120.0, 4.0, 128, 128, false).into_iter().map(|e| (e.0 + 3 * BAR + 3100, e.1, e.2, e.3)));
        let mut held = std::collections::HashMap::new();
        for e in &m {
            *held.entry((e.1 & 15, e.2)).or_insert(0i32) += if e.1 & 0xf0 == 0x90 { 1 } else { -1 };
            assert!(held.values().all(|v| (0..=1).contains(v)), "style {style}: {e:?}");
        }
        assert!(held.values().all(|v| *v == 0), "style {style}: {held:?}");
    }
    let mut a = fresh();
    a.set(param::STYLE, 4.0);
    hold(&mut a, &[C, E, G]);
    let first = ons(&bars(&mut a, 0.0, 4));
    a.set(param::REROLL, 1.0);
    a.set(param::REROLL, 0.0);
    let second = ons(&bars(&mut a, 0.0, 4));
    assert_ne!(first, second);
    let mut saved = [0u8; 8];
    let n = a.plugin.save_state(&mut saved);
    let mut b = fresh();
    b.set(param::STYLE, 4.0);
    hold(&mut b, &[C, E, G]);
    assert!(b.plugin.load_state(&saved[..n]) && !b.plugin.load_state(&[]));
    assert_eq!(ons(&bars(&mut b, 0.0, 4)), second);
    // The channel is the port's.
    b.set(param::CHANNEL, 5.0);
    assert!(bars(&mut b, 0.0, 1).iter().all(|e| e.1 & 15 == 4));
}

#[test]
fn walking_approaches_the_next_bars_root() {
    for (key, scale) in [(0.0, 0.0), (7.0, 1.0), (2.0, 2.0), (9.0, 4.0)] {
        for seed in [1.0, 5.0, 9.0] {
            let mut s = fresh();
            s.set(param::STYLE, 2.0);
            s.set(param::HARMONY, 1.0);
            s.set(param::KEY, key);
            s.set(param::SCALE, scale);
            s.set(param::SEED, seed);
            s.set(param::DENSITY, 50.0);
            let m = ons(&bars(&mut s, 0.0, 9));
            let at = |frame: usize| m.iter().find(|e| e.0 == frame).map(|e| e.1);
            let sc = SCALE_OF[scale as usize];
            for bar in 0..8 {
                let approach = at(bar * BAR + 12 * STEP).expect("the fourth beat plays");
                let next = at((bar + 1) * BAR).expect("the next bar starts on its root");
                // A scale step below the root that follows: one or two semitones, for these scales.
                let gap = next as i32 - approach as i32;
                assert!((1..=3).contains(&gap), "key {key} scale {scale} seed {seed} bar {bar}: {approach} to {next}");
                assert_eq!(approach as i32 + scale::shift(sc, key as i32, approach as f32, 1), next as i32, "bar {bar}");
            }
        }
    }
    // The progression changes chord every bar, so this differs from leading to its own root.
    let mut s = fresh();
    s.set(param::STYLE, 2.0);
    s.set(param::HARMONY, 1.0);
    s.set(param::KEY, 0.0);
    s.set(param::SCALE, 0.0);
    s.set(param::DENSITY, 50.0);
    let m = ons(&bars(&mut s, 0.0, 2));
    // C major, bar 0 is C and bar 1 is A minor: the approach is G, below A, not B below C.
    assert_eq!(m.iter().find(|e| e.0 == 12 * STEP).map(|e| e.1), Some(31));
    // From MIDI in the next chord is not known, so it leads to the held root: B below C in C major.
    let mut h = fresh();
    h.set(param::STYLE, 2.0);
    h.set(param::SCALE, 0.0);
    h.set(param::DENSITY, 50.0);
    hold(&mut h, &[C, E, G]);
    let m = ons(&bars(&mut h, 0.0, 1));
    assert_eq!(m.iter().find(|e| e.0 == 12 * STEP).map(|e| e.1), Some(23));
}
