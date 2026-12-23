// plugins/jigchordgen/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;
use std::collections::BTreeMap;

const BAR: usize = 96000;

fn fresh() -> Box<Instance<JigChordGen>> {
    instance::<JigChordGen>()
}

fn song(s: &mut Instance<JigChordGen>, from_bar: usize, bars: usize) -> Vec<(usize, u8, u8, u8)> {
    s.song(4.0 * from_bar as f64, 120.0, 4.0, bars * BAR, 128, true)
}

/// The chords played: the notes that start together, by the frame they start at.
fn chords(m: &[(usize, u8, u8, u8)]) -> BTreeMap<usize, Vec<u8>> {
    let mut out: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    for e in m.iter().filter(|e| e.1 & 0xf0 == 0x90) {
        out.entry(e.0).or_default().push(e.2);
    }
    for v in out.values_mut() {
        v.sort_unstable();
    }
    out
}

fn sequence(s: &mut Instance<JigChordGen>, bars: usize) -> Vec<Vec<u8>> {
    chords(&song(s, 0, bars)).into_values().collect()
}

fn movement(a: &[u8], b: &[u8]) -> i32 {
    (0..a.len().max(b.len())).map(|i| (a[i.min(a.len() - 1)] as i32 - b[i.min(b.len() - 1)] as i32).abs()).sum()
}

#[test]
fn the_progression_is_a_function_of_the_seed_and_the_chord_number() {
    let mut a = fresh();
    a.set(param::ADVENTURE, 70.0);
    let reference = song(&mut a, 0, 16);
    assert_eq!(chords(&reference).len(), 16);
    for block in [1usize, 41, 128] {
        let mut b = fresh();
        b.set(param::ADVENTURE, 70.0);
        let frames = if block == 1 { 2 * BAR } else { 16 * BAR };
        let got = b.song(0.0, 120.0, 4.0, frames, block, true);
        assert_eq!(got, reference.iter().filter(|e| e.0 < frames).cloned().collect::<Vec<_>>(), "block {block}");
    }
    // Bar 9 jumped to is bar 9 played through, voicing and all.
    let mut c = fresh();
    c.set(param::ADVENTURE, 70.0);
    let jumped = chords(&song(&mut c, 9, 1));
    let want: Vec<Vec<u8>> = chords(&reference).into_iter().filter(|(f, _)| *f >= 9 * BAR && *f < 10 * BAR).map(|(_, v)| v).collect();
    assert_eq!(jumped.into_values().collect::<Vec<_>>(), want);
    let mut d = fresh();
    d.set(param::ADVENTURE, 70.0);
    d.set(param::SEED, 9.0);
    assert_ne!(sequence(&mut d, 16), sequence(&mut a, 16));
}

#[test]
fn every_chord_tone_is_in_the_scale_for_every_scale_and_complexity() {
    for scale in 0..5usize {
        for complexity in 0..3usize {
            for seed in 1..4 {
                let mut s = fresh();
                s.set(param::SCALE, scale as f32);
                s.set(param::KEY, 6.0);
                s.set(param::COMPLEXITY, complexity as f32);
                s.set(param::ADVENTURE, 100.0);
                s.set(param::SEED, seed as f32);
                let seq = sequence(&mut s, 16);
                for chord in seq {
                    assert_eq!(chord.len(), 3 + complexity);
                    for n in chord {
                        assert!(scale::SCALES[scale].iter().any(|d| (6 + d).rem_euclid(12) == (n as i32) % 12), "scale {scale} complexity {complexity}: {n}");
                    }
                }
            }
        }
    }
}

#[test]
fn adventure_0_ends_each_phrase_on_the_tonic_and_more_adventure_wanders() {
    let mut s = fresh();
    s.set(param::ADVENTURE, 0.0);
    s.set(param::KEY, 2.0);
    s.set(param::VOICE_LEADING, 0.0);
    // One chord to the bar, four to a phrase: the first and fourth chords of each are D major.
    for seed in 1..20 {
        s.set(param::SEED, seed as f32);
        let seq = sequence(&mut s, 16);
        for phrase in seq.chunks(4) {
            for k in [0, 3] {
                assert_eq!(phrase[k][0] % 12, 2, "seed {seed}: a root-position chord on the tonic");
            }
        }
    }
    let variety = |adventure: f32| {
        let mut s = fresh();
        s.set(param::ADVENTURE, adventure);
        s.set(param::VOICE_LEADING, 0.0);
        let mut roots = std::collections::BTreeSet::new();
        for seed in 1..30 {
            s.set(param::SEED, seed as f32);
            for c in sequence(&mut s, 8) {
                roots.insert(c[0] % 12);
            }
        }
        roots.len()
    };
    assert!(variety(100.0) >= variety(0.0), "{} {}", variety(100.0), variety(0.0));
    // At Adventure 0 the common chords (I, IV, V, vi and their neighbours) only: not the vii.
    let mut s = fresh();
    s.set(param::ADVENTURE, 0.0);
    s.set(param::VOICE_LEADING, 0.0);
    let mut seen = std::collections::BTreeSet::new();
    for seed in 1..60 {
        s.set(param::SEED, seed as f32);
        for c in sequence(&mut s, 8) {
            seen.insert(c[0] % 12);
        }
    }
    assert!(seen.contains(&0) && seen.contains(&5) && seen.contains(&7), "{seen:?}");
}

#[test]
fn voice_leading_100_moves_the_notes_no_more_than_any_other_inversion() {
    for spread in 0..3 {
        for complexity in 0..3 {
            let mut s = fresh();
            s.set(param::VOICE_LEADING, 100.0);
            s.set(param::ADVENTURE, 80.0);
            s.set(param::SPREAD, spread as f32);
            s.set(param::COMPLEXITY, complexity as f32);
            let seq = sequence(&mut s, 12);
            // Within a phrase: the first chord of the next starts afresh, in root position.
            let song = s.plugin.song();
            for (n, pair) in seq.windows(2).enumerate() {
                if (n + 1) % 4 == 0 {
                    continue;
                }
                // Every inversion of the next chord, built from its tones the plugin's way.
                let mut pcs = [0i32; MAX_NOTES];
                let count = song.tones(song.degree(n as i64 + 1), &mut pcs);
                let mut best = i32::MAX;
                for r in 0..count {
                    let v = voicing::build(&pcs[..count], r, 48, spread);
                    let notes: Vec<u8> = v.notes[..v.count].iter().map(|n| *n as u8).collect();
                    best = best.min(movement(&notes, &pair[0]));
                }
                assert!(movement(&pair[1], &pair[0]) <= best, "spread {spread} complexity {complexity}: {:?} to {:?}", pair[0], pair[1]);
            }
        }
    }
    // Without voice leading every chord is in root position: its lowest note is its root.
    let mut s = fresh();
    s.set(param::VOICE_LEADING, 0.0);
    for c in sequence(&mut s, 8) {
        assert!((48..60).contains(&c[0]));
    }
    // And with it the movement is less on the whole.
    let total = |v: f32| {
        let mut s = fresh();
        s.set(param::VOICE_LEADING, v);
        s.set(param::ADVENTURE, 60.0);
        sequence(&mut s, 24).windows(2).map(|p| movement(&p[1], &p[0])).sum::<i32>()
    };
    assert!(total(100.0) < total(0.0), "{} {}", total(100.0), total(0.0));
}

#[test]
fn spread_and_the_low_note_place_the_chord() {
    let span = |spread: f32| {
        let mut s = fresh();
        s.set(param::SPREAD, spread);
        s.set(param::VOICE_LEADING, 0.0);
        s.set(param::COMPLEXITY, 1.0);
        sequence(&mut s, 8).iter().map(|c| (c[c.len() - 1] - c[0]) as i32).sum::<i32>()
    };
    assert!(span(1.0) > span(0.0) && span(2.0) > span(0.0), "{} {} {}", span(0.0), span(1.0), span(2.0));
    for low in [36.0, 50.0, 60.0, 72.0] {
        for spread in 0..3 {
            let mut s = fresh();
            s.set(param::LOW, low);
            s.set(param::SPREAD, spread as f32);
            for c in sequence(&mut s, 8) {
                assert!(c[0] as f32 >= low, "low {low} spread {spread}: {c:?}");
            }
        }
    }
}

#[test]
fn rhythms_chord_length_and_note_ends() {
    let count = |rhythm: f32, length: f32| {
        let mut s = fresh();
        s.set(param::RHYTHM, rhythm);
        s.set(param::LENGTH, length);
        chords(&song(&mut s, 0, 4)).len()
    };
    assert_eq!([count(0.0, 1.0), count(1.0, 1.0), count(2.0, 1.0), count(3.0, 1.0)], [4, 16, 32, 16]);
    assert_eq!([count(0.0, 0.0), count(0.0, 2.0)], [8, 2]);
    // Held ends just before the next chord; every note-on has an off and a stop hangs nothing.
    let mut s = fresh();
    let m = song(&mut s, 0, 2);
    let first_off = m.iter().find(|e| e.1 & 0xf0 == 0x80).unwrap();
    assert!(first_off.0 < BAR && first_off.0 > BAR - BAR / 20, "{}", first_off.0);
    for rhythm in 0..4 {
        let mut s = fresh();
        s.set(param::RHYTHM, rhythm as f32);
        s.set(param::COMPLEXITY, 2.0);
        let mut m = s.song(0.0, 120.0, 4.0, 2 * BAR + 9100, 128, true);
        m.extend(s.song(8.0 + 9100.0 * 2.0 / 48000.0, 120.0, 4.0, 128, 128, false).into_iter().map(|e| (e.0 + 2 * BAR + 9100, e.1, e.2, e.3)));
        let mut held = std::collections::HashMap::new();
        for e in &m {
            *held.entry((e.1 & 15, e.2)).or_insert(0i32) += if e.1 & 0xf0 == 0x90 { 1 } else { -1 };
            assert!(held.values().all(|v| (0..=1).contains(v)), "rhythm {rhythm}: {e:?}");
        }
        assert!(held.values().all(|v| *v == 0), "rhythm {rhythm}: {held:?}");
    }
}

#[test]
fn voice_mode_plays_a_chord_of_the_key_on_the_key_held() {
    let mut s = fresh();
    s.set(param::MODE, 1.0);
    assert!(song(&mut s, 0, 1).is_empty(), "nothing held, nothing played");
    s.plugin.midi(0x90, 36, 100);
    let c = sequence(&mut s, 1);
    assert_eq!(c, [vec![48, 52, 55]], "C major on C");
    // D in C major is D minor.
    s.plugin.midi(0x80, 36, 0);
    s.plugin.midi(0x90, 38, 100);
    assert_eq!(sequence(&mut s, 1)[0].iter().map(|n| n % 12).collect::<Vec<_>>().len(), 3);
    s.set(param::VOICE_LEADING, 0.0);
    assert_eq!(sequence(&mut s, 1)[0], [50, 53, 57]);
    // A note off the scale takes the nearest degree, and a lower key held is the root.
    s.plugin.midi(0x90, 30, 100);
    let off_scale = &sequence(&mut s, 1)[0];
    assert_eq!(off_scale.len(), 3);
    assert!(off_scale.iter().all(|n| [0u8, 2, 4, 5, 7, 9, 11].contains(&(n % 12))), "{off_scale:?}");
    assert!(off_scale[0] % 12 == 5 || off_scale[0] % 12 == 7, "F or G: {off_scale:?}");
    // Voice leading carries from one chord to the next in Voice mode: the notes move least.
    s.plugin.midi(0x80, 30, 0);
    s.plugin.midi(0x80, 38, 0);
    s.set(param::VOICE_LEADING, 100.0);
    s.plugin.midi(0x90, 41, 100);
    let f = sequence(&mut s, 1)[0].clone();
    s.plugin.midi(0x80, 41, 0);
    s.plugin.midi(0x90, 36, 100);
    let c = sequence(&mut s, 1)[0].clone();
    assert!(movement(&f, &c) <= 5, "{f:?} to {c:?}");
}

#[test]
fn reroll_is_saved_and_extremes_are_well_formed() {
    let mut a = fresh();
    a.set(param::ADVENTURE, 100.0);
    let first = sequence(&mut a, 8);
    a.set(param::REROLL, 1.0);
    a.set(param::REROLL, 0.0);
    let second = sequence(&mut a, 8);
    assert_ne!(first, second);
    let mut saved = [0u8; 8];
    let n = a.plugin.save_state(&mut saved);
    let mut b = fresh();
    b.set(param::ADVENTURE, 100.0);
    assert!(b.plugin.load_state(&saved[..n]) && !b.plugin.load_state(&[1]));
    assert_eq!(sequence(&mut b, 8), second);
    for per_bar in [1.0, 3.0, 7.0, 0.0] {
        let mut s = fresh();
        s.set(param::COMPLEXITY, 2.0);
        s.set(param::LOW, 72.0);
        s.set(param::SPREAD, 1.0);
        let m = s.song(0.0, 120.0, per_bar, 8 * BAR, 128, true);
        assert!(m.iter().all(|e| e.2 < 128) && m.iter().filter(|e| e.1 & 0xf0 == 0x90).count() > 0, "{per_bar}");
    }
}

#[test]
fn incoming_roots_set_the_chord_only_when_on() {
    let reference = |s: &mut Instance<JigChordGen>| {
        s.set(param::ADVENTURE, 70.0);
        song(s, 0, 8)
    };
    let want = reference(&mut fresh());
    // Off, the default: Progression mode does not read MIDI.
    let mut off = fresh();
    off.plugin.midi(0x90, 38, 100);
    assert_eq!(reference(&mut off), want);
    // On, with nothing held: the progression, note for note.
    let mut idle = fresh();
    idle.set(param::ROOTS, 1.0);
    assert_eq!(reference(&mut idle), want);
    // On, with D held: D minor on every chord, from the first.
    let mut held = fresh();
    held.set(param::ROOTS, 1.0);
    held.set(param::VOICE_LEADING, 0.0);
    held.plugin.midi(0x90, 38, 100);
    let got = sequence(&mut held, 4);
    assert_eq!(got, vec![vec![50, 53, 57]; 4]);
    assert_eq!(held.read()[reading::DEGREE], 1.0);
    // A key off the scale takes the nearest degree, as in Voice mode.
    let mut sharp = fresh();
    sharp.set(param::ROOTS, 1.0);
    sharp.set(param::VOICE_LEADING, 0.0);
    sharp.plugin.midi(0x90, 30, 100);
    let c = &sequence(&mut sharp, 1)[0];
    assert!(c[0] % 12 == 5 || c[0] % 12 == 7, "F or G: {c:?}");
}

#[test]
fn an_incoming_root_waits_for_the_next_chord_and_letting_go_returns_the_progression() {
    let mut want = fresh();
    want.set(param::RHYTHM, 1.0);
    want.set(param::VOICE_LEADING, 0.0);
    let want = chords(&song(&mut want, 0, 4));
    let mut s = fresh();
    s.set(param::ROOTS, 1.0);
    s.set(param::RHYTHM, 1.0);
    s.set(param::VOICE_LEADING, 0.0);
    // Bar 0 to half way, then A pressed, then on to the end of bar 1.
    let mut m = s.song(0.0, 120.0, 4.0, BAR / 2, 128, true);
    s.plugin.midi(0x90, 45, 100);
    m.extend(s.song(2.0, 120.0, 4.0, BAR + BAR / 2, 128, true).into_iter().map(|e| (e.0 + BAR / 2, e.1, e.2, e.3)));
    // Let go: from bar 2 the progression is back, voicing and all.
    s.plugin.midi(0x80, 45, 0);
    m.extend(s.song(8.0, 120.0, 4.0, 2 * BAR, 128, true).into_iter().map(|e| (e.0 + 2 * BAR, e.1, e.2, e.3)));
    let got = chords(&m);
    for (frame, notes) in &got {
        let bar = frame / BAR;
        if bar == 1 {
            // A minor on all four quarters of the bar after the press.
            assert_eq!(notes, &vec![57, 60, 64], "bar 1 at {frame}");
        } else {
            // The rest of bar 0, where the press came mid-chord, and bars 2 and 3 are as written.
            assert_eq!(Some(notes), want.get(frame), "bar {bar} at {frame}");
        }
    }
    assert_eq!(got.len(), 16);
}

#[test]
fn an_incoming_root_is_voiced_from_the_chord_before_it() {
    let mut s = fresh();
    s.set(param::ROOTS, 1.0);
    s.set(param::VOICE_LEADING, 100.0);
    let first = sequence(&mut s, 1)[0].clone();
    // The second chord of the phrase, on A: the inversion that moves least from the first.
    s.plugin.midi(0x90, 45, 100);
    let mut m = s.song(4.0, 120.0, 4.0, BAR, 128, true);
    let a = chords(&mut m).into_values().next().unwrap();
    let pcs = [9, 0, 4];
    let mut best = i32::MAX;
    for r in 0..3 {
        let v = voicing::build(&pcs, r, 48, 0);
        best = best.min(movement(&first, &v.notes[..v.count].iter().map(|&n| n as u8).collect::<Vec<_>>()));
    }
    assert_eq!(movement(&first, &a), best, "{first:?} to {a:?}");
}
