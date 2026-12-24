// plugins/jigchop/src/tests.rs

use super::*;
use crate::kit::{GHOST, HAT, KICK, SNARE};
use crate::pattern::What;
use crate::style::{FREE, HALF_TIME, JUNGLE, TWO_AND_FOUR};
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;
use jig_dsp::wav::make;

const BREAK: &[u8] = include_bytes!("../default.wav");
const TEXT: &[u8] = include_bytes!("../default.txt");
const BPM: f64 = 135.0;
/// A bar at that tempo.
const BAR: usize = 85333;
type Chop = Box<Instance<JigChop>>;

fn load(s: &mut Chop, index: usize, bytes: &[u8]) -> bool {
    s.plugin.asset_select(index);
    match s.plugin.asset_buffer(bytes.len()) {
        Some(p) => {
            unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len()) };
            s.plugin.asset_loaded(bytes.len())
        }
        None => false,
    }
}

/// With the shipped break and text, Output at 0 dB, and whatever else is set.
fn fresh(set: &[(u32, f32)]) -> Chop {
    let mut s = instance::<JigChop>();
    s.set(param::OUTPUT, 0.0);
    for &(i, v) in set {
        s.set(i, v);
    }
    assert!(load(&mut s, 0, BREAK) && load(&mut s, 1, TEXT));
    s
}

fn play(s: &mut Chop, beat: f64, frames: usize, block: usize) -> Vec<f32> {
    s.run_song(beat, BPM, 4.0, frames, block, true, |_| [0.0; 4])[0].clone()
}

fn stopped(s: &mut Chop, frames: usize) -> Vec<f32> {
    s.run_song(0.0, BPM, 4.0, frames, 128, false, |_| [0.0; 4])[0].clone()
}

/// What the current settings have at each step of `bars` bars.
fn plan(set: &[(u32, f32)], bars: i64) -> Vec<Step> {
    let mut s = fresh(set);
    stopped(&mut s, 128);
    (0..bars * 16).map(|step| s.plugin.now.style.step(&s.plugin.kit, step.div_euclid(16), step.rem_euclid(16), 16)).collect()
}

fn hits(plan: &[Step]) -> usize {
    plan.iter().filter(|s| matches!(s, Step::Hit(_))).count()
}

fn starts(s: &mut Chop) -> Vec<f32> {
    let n = s.read()[reading::SLICES] as usize;
    s.read()[reading::SLICE0..reading::SLICE0 + n].to_vec()
}

const AS_IT_WAS: [(u32, f32); 3] = [(param::SHUFFLE, 0.0), (param::FILL, 0.0), (param::GROOVE, 100.0)];

#[test]
fn the_shipped_break_is_cut_at_its_hits_and_they_are_named() {
    let mut s = fresh(&[]);
    let r = s.read().to_vec();
    let kinds: String = (0..r[reading::SLICES] as usize).map(|k| ['k', 's', 'g', 'h'][r[reading::KIND0 + k] as usize]).collect();
    assert_eq!(kinds, "kksggksgkksggksg");
    assert!((r[reading::TEMPO] - 135.0).abs() < 0.1, "{}", r[reading::TEMPO]);
    let on: Vec<i64> = (0..32).filter(|&i| s.plugin.kit.at(i).is_some()).collect();
    assert_eq!(on, [0, 2, 4, 7, 9, 10, 12, 15, 16, 18, 20, 23, 25, 26, 28, 31]);
}

#[test]
fn hats_are_told_from_drums() {
    let hiss = noise(3);
    // White noise is mostly above 5 kHz; a 60 Hz thump is not.
    let x: Vec<f32> = (0..96000).map(|n| {
        let e = (-((n % 24000) as f32) / 2000.0).exp();
        e * if (n / 24000) % 2 == 0 { 0.8 * (std::f32::consts::TAU * 60.0 * (n % 24000) as f32 / 48000.0).sin() } else { 0.4 * hiss(n) }
    }).collect();
    let mut s = instance::<JigChop>();
    assert!(load(&mut s, 0, &make(1, 48000, true, &[x])));
    assert_eq!(s.plugin.kit.cut.count(), 4);
    assert_eq!(s.plugin.kit.kind[..4], [KICK, HAT, KICK, HAT]);
    assert_eq!(s.plugin.kit.pick(GHOST, 0).map(|p| s.plugin.kit.kind[p.0]), Some(HAT), "the nearest kind there is");
}

#[test]
fn with_nothing_changed_it_plays_the_break() {
    let mut s = fresh(&AS_IT_WAS);
    stopped(&mut s, 48000);
    let y = play(&mut s, 0.0, 2 * BAR, 128);
    let wav = Wav::parse(BREAK).unwrap();
    let mut x = vec![0.0; wav.frames];
    wav.resample_into(0, 48000.0, &mut x);
    let error: Vec<f32> = y.iter().zip(&x).map(|(a, b)| a - b).collect();
    // Each cut is a crossfade, and a hit lands on a whole frame.
    assert!(rms(&error) < 0.12 * rms(&x), "{} against {}", rms(&error), rms(&x));
}

#[test]
fn blocks_jumps_and_loops_do_not_change_what_is_played() {
    let busy = [(param::STUTTER, 60.0), (param::SHUFFLE, 50.0), (param::REVERSE, 40.0), (param::GAPS, 30.0), (param::DENSITY, 80.0), (param::SWING, 30.0)];
    for source in [0.0, 1.0] {
        let mut whole = fresh(&busy);
        let mut small = fresh(&busy);
        let mut late = fresh(&busy);
        for s in [&mut whole, &mut small, &mut late] {
            s.set(param::SOURCE, source);
            stopped(s, 48000);
        }
        let a = play(&mut whole, 0.0, 2 * BAR, 128);
        let b = play(&mut small, 0.0, 2 * BAR, 37);
        assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1.0e-5));
        // From half way, once its first hit has been: beat 4 is frame 85333.33.
        play(&mut late, 40.0, 5000, 128);
        let from = 85376;
        let c = play(&mut late, from as f64 * BPM / 60.0 / 48000.0, 2 * BAR - from, 128);
        let first = 24000;
        let e: Vec<f32> = c[first..].iter().zip(&a[from + first..]).map(|(a, b)| a - b).collect();
        assert!(peak(&e) < 1.0e-5, "{}", peak(&e));
    }
}

#[test]
fn the_backbeat_goes_where_it_is_asked() {
    for shuffle in [0.0, 100.0] {
        for (backbeat, want) in [
            (TWO_AND_FOUR, [&[4, 12][..], &[4, 12], &[4, 12], &[4, 12]]),
            (HALF_TIME, [&[8], &[8], &[8], &[8]]),
            (JUNGLE, [&[4, 12], &[4, 14], &[4, 12, 15], &[3, 7, 11]]),
        ] {
            let kind = fresh(&[]).plugin.kit.kind;
            let p = plan(&[(param::BACKBEAT, backbeat as f32), (param::SHUFFLE, shuffle), (param::GAPS, 100.0), (param::FILL, 0.0), (param::REVERSE, 100.0)], 4);
            for bar in 0..4 {
                let snares: Vec<usize> = (0..16).filter(|&i| matches!(p[bar * 16 + i], Step::Hit(h) if kind[h.slice] == SNARE)).collect();
                assert_eq!(snares, want[bar], "backbeat {backbeat}, bar {bar}");
                for i in want[bar].iter().chain(&[0]) {
                    assert!(matches!(p[bar * 16 + i], Step::Hit(h) if !h.reverse), "{backbeat} {bar} {i}");
                }
            }
        }
    }
    // Free protects nothing, the first beat included.
    let free = plan(&[(param::BACKBEAT, FREE as f32), (param::GAPS, 100.0), (param::REPEAT, 4.0), (param::FILL, 0.0)], 16);
    assert!((0..16).any(|bar| free[bar * 16] == Step::Stop));
}

#[test]
fn density_runs_from_the_backbeat_to_a_full_bar() {
    let count: Vec<usize> = [0.0, 20.0, 35.0, 50.0, 75.0, 100.0].iter().map(|&d| hits(&plan(&[(param::DENSITY, d), (param::FILL, 0.0)], 8))).collect();
    assert!(count.windows(2).all(|w| w[0] <= w[1]), "{count:?}");
    assert_eq!(count[0], 8 * 3, "the first beat and two snares");
    assert_eq!(count[3], 8 * 8, "as many as the break has");
    assert!(count[5] > 8 * 13, "{count:?}");
}

#[test]
fn each_effect_is_absent_at_zero_and_common_at_full() {
    let count = |i: u32, v: f32, f: fn(&Step) -> bool| plan(&[(i, v), (param::FILL, 0.0), (param::REPEAT, 4.0)], 32).iter().filter(|s| f(s)).count();
    let tests: [(u32, fn(&Step) -> bool); 3] = [
        (param::STUTTER, |s| matches!(s, Step::Hit(h) if h.repeats > 1)),
        (param::GAPS, |s| *s == Step::Stop),
        (param::REVERSE, |s| matches!(s, Step::Hit(h) if h.reverse)),
    ];
    for (i, f) in tests {
        assert_eq!(count(i, 0.0, f), 0);
        assert!(count(i, 100.0, f) > 60, "{i}: {}", count(i, 100.0, f));
    }
}

#[test]
fn a_fill_ends_every_so_many_bars_and_the_phrase_comes_round() {
    let p = plan(&[(param::FILL, 2.0), (param::REPEAT, 2.0)], 8);
    let rolls = |bar: usize| (12..16).all(|i| matches!(p[bar * 16 + i], Step::Hit(_)));
    assert_eq!((0..8).filter(|&b| rolls(b)).collect::<Vec<_>>(), [1, 3, 5, 7]);
    assert_eq!(p[..64], p[64..]);
    let never = plan(&[(param::REPEAT, 4.0), (param::SHUFFLE, 60.0)], 8);
    assert_ne!(never[..64], never[64..]);
    assert_ne!(plan(&[(param::SEED, 1.0), (param::SHUFFLE, 60.0)], 4), plan(&[(param::SEED, 2.0), (param::SHUFFLE, 60.0)], 4));
}

#[test]
fn a_change_of_style_or_text_waits_for_the_bar() {
    for text in [false, true] {
        let mut same = fresh(&[(param::SOURCE, text as u8 as f32)]);
        let mut changed = fresh(&[(param::SOURCE, text as u8 as f32)]);
        let half = BAR / 2 / 128 * 128;
        let beat = half as f64 * BPM / 60.0 / 48000.0;
        for s in [&mut same, &mut changed] {
            stopped(s, 48000);
            play(s, 0.0, half, 128);
        }
        assert_eq!(changed.read()[reading::WAITING], 0.0);
        if text {
            assert!(load(&mut changed, 1, b"x"));
        } else {
            changed.set(param::BACKBEAT, HALF_TIME as f32);
            changed.set(param::DENSITY, 0.0);
        }
        assert_eq!(changed.read()[reading::WAITING], 1.0);
        let a = play(&mut same, beat, BAR, 128);
        let b = play(&mut changed, beat, BAR, 128);
        let turn = BAR - half;
        // A hit can come a little before its beat, as the drummer had it.
        assert_eq!(a[..turn - 1500], b[..turn - 1500]);
        assert_ne!(a[turn..], b[turn..]);
        assert_eq!(changed.read()[reading::WAITING], 0.0);
    }
}

#[test]
fn a_text_is_read_or_refused_whole() {
    let mut chop = instance::<JigChop>();
    let p = &mut chop.plugin.next.pattern;
    assert_eq!(p.read(b"# a line of words that are not a pattern\n1 k s2*3- | . x g--r*2 # and here\r\n12r\n"), Ok(()));
    let got: Vec<_> = (0..p.count() as i64).map(|i| { let w = p.at(i).unwrap().0; (w.what, w.repeats, w.velocity, w.reverse) }).collect();
    assert_eq!(got, [
        (What::Slice(0), 1, 1.0, false), (What::Kind(KICK, None), 1, 1.0, false), (What::Kind(SNARE, Some(1)), 3, 0.5, false),
        (What::Rest, 1, 1.0, false), (What::Stop, 1, 1.0, false), (What::Kind(GHOST, None), 2, 0.25, true), (What::Slice(11), 1, 1.0, true),
    ]);
    assert_eq!(p.at(-1), p.at(6), "it goes round");
    for (text, word) in [("1 2 y", 3), ("0", 1), ("k0", 1), ("1*0", 1), ("1*9", 1), ("1*", 1), ("1 . 1---", 3), ("1rr", 1), ("..", 1), ("99999999999999999999", 1), ("1 \u{1F941}", 2), ("256", 1)] {
        assert_eq!(p.read(text.as_bytes()), Err(word), "{text}");
        assert_eq!(p.count(), 7, "what it had is kept");
    }
    assert_eq!(p.read("1 ".repeat(513).as_bytes()), Err(513));
    assert_eq!(p.read(b""), Ok(()));
    assert!(p.at(0).is_none());
}

#[test]
fn a_written_pattern_is_played_as_written() {
    let mut s = fresh(&[(param::SOURCE, 1.0), (param::GROOVE, 0.0)]);
    assert!(load(&mut s, 1, b"1 . 3*2 x 40 . . ."));
    stopped(&mut s, 48000);
    assert_eq!(s.read()[reading::PLAN0..reading::PLAN0 + 8], [1.0, 0.0, 34.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    let y = play(&mut s, 0.0, BAR / 2, 128);
    let step = BAR / 16;
    // Stopped at the fourth step, and there is no slice 40.
    assert!(rms(&y[2 * step..3 * step]) > 0.02);
    assert!(peak(&y[3 * step + 200..]) == 0.0);
    // Refused: it plays on, and says which word.
    assert!(!load(&mut s, 1, b"1 . oops"));
    assert_eq!((s.read()[reading::FAULT], s.read()[reading::WORDS]), (3.0, 8.0));
    assert!(peak(&play(&mut s, 0.0, 9600, 128)) > 0.1);
}

#[test]
fn keys_play_slices_and_the_song_stops_with_the_transport() {
    let mut s = fresh(&[(param::SOURCE, 2.0)]);
    stopped(&mut s, 48000);
    assert_eq!(peak(&play(&mut s, 0.0, BAR, 128)), 0.0, "keys only");
    s.plugin.midi(0x90, FIRST_SLICE + 2, 127);
    assert!(peak(&stopped(&mut s, 4800)) > 0.3);
    assert_eq!(s.read()[reading::PLAYING], 3.0);
    s.plugin.midi(0xb0, 120, 0);
    assert_eq!(peak(&stopped(&mut s, 4800)[400..]), 0.0);
    for note in [FIRST_SLICE - 1, 127] {
        s.plugin.midi(0x90, note, 127);
        assert_eq!(peak(&stopped(&mut s, 480)), 0.0, "{note}");
    }
    let mut s = fresh(&[]);
    stopped(&mut s, 48000);
    assert!(peak(&play(&mut s, 0.0, 2000, 128)) > 0.1);
    assert_eq!(peak(&stopped(&mut s, 4800)[400..]), 0.0);
}

fn at_share(tag: u8, k: u8, share: f64) -> Vec<u8> {
    let mut m = vec![tag, k];
    m.extend(((share * u32::MAX as f64) as u32).to_le_bytes());
    m
}

#[test]
fn slices_changed_by_hand_are_kept_and_saved() {
    let mut s = fresh(&[]);
    let first = starts(&mut s);
    s.plugin.message(&at_share(MOVE, 2, 0.13));
    assert!((starts(&mut s)[2] - 0.13).abs() < 1.0e-5);
    s.plugin.message(&at_share(SPLIT, 2, 0.17));
    s.plugin.message(&[NAME, 3, HAT]);
    s.plugin.message(&[JOIN, 5]);
    let now = starts(&mut s);
    assert_eq!(now.len(), first.len());
    assert!((now[3] - 0.17).abs() < 1.0e-5);
    // By hand, so the automatic settings leave them.
    s.set(param::SENSITIVITY, 0.0);
    s.set(param::SLICE_MODE, 1.0);
    assert_eq!(starts(&mut s), now);
    assert_eq!(s.read()[reading::KIND0 + 3], HAT as f32);

    let mut bytes = [0u8; 8192];
    let n = s.plugin.save_state(&mut bytes);
    let mut t = fresh(&[]);
    assert!(t.plugin.load_state(&bytes[..n]));
    assert!(starts(&mut t).iter().zip(&now).all(|(a, b)| (a - b).abs() < 1.0e-5));
    assert_eq!(t.plugin.kit.kind[..16], s.plugin.kit.kind[..16]);
    assert_eq!(t.read()[reading::EDITED], 1.0);

    t.plugin.message(&[AUTOMATIC]);
    assert_eq!(starts(&mut t), first);
    let n = t.plugin.save_state(&mut bytes);
    assert_eq!(n, 2);
    // Another break has its own hits.
    assert!(load(&mut s, 0, BREAK));
    assert_eq!(s.read()[reading::EDITED], 0.0);
}

#[test]
fn bad_messages_and_state_are_refused() {
    let mut s = fresh(&[]);
    let first = starts(&mut s);
    let mut long = at_share(MOVE, 1, 0.1);
    long.push(0);
    for m in [&[][..], &[MOVE], &[MOVE, 1], &[MOVE, 1, 0, 0], &long, &[JOIN], &[JOIN, 99], &[NAME, 1, 4], &[NAME, 1], &[255, 1], &[AUTOMATIC, 1]] {
        s.plugin.message(m);
        assert_eq!(starts(&mut s), first, "{m:?}");
    }
    // A cut on top of another is not made, and a move stops at its neighbour.
    s.plugin.message(&at_share(SPLIT, 1, first[1] as f64));
    assert_eq!(starts(&mut s), first);
    s.plugin.message(&at_share(MOVE, 1, 1.0));
    assert!(starts(&mut s)[1] < first[2]);
    let row = [0, 0, 0, 0, 9];
    for b in [&[][..], &[0, 0], &[1], &[1, 1], &[1, 41], &[2, 0], &[1, 1, row[0], row[1], row[2], row[3], row[4]], &[1, 0, 0]] {
        assert!(!s.plugin.load_state(b), "{b:?}");
    }
    // Forty cuts in one place are one.
    let mut b = vec![1, 40];
    b.extend([0, 0, 0, 128, 0].repeat(40));
    assert!(s.plugin.load_state(&b));
    assert_eq!(starts(&mut s).len(), 1);
    s.plugin.message(&[JOIN, 0]);
    assert_eq!(starts(&mut s).len(), 1, "there is always one");
    play(&mut s, 0.0, 4800, 128);
}

#[test]
fn bad_files_are_refused_and_the_break_kept() {
    let mut s = fresh(&[]);
    let first = starts(&mut s);
    let long = make(1, 8000, true, &[vec![0.1; 8000 * 31]]);
    for bytes in [&b"RIFF"[..], &BREAK[..30], &long] {
        assert!(!load(&mut s, 0, bytes));
        assert_eq!(starts(&mut s), first);
    }
    assert!(!load(&mut s, 0, &vec![0; FILE_BYTES + 1]));
    assert!(!load(&mut s, 1, &vec![b' '; TEXT_BYTES + 1]));
    // Silence, one sample, and numbers that are not.
    for x in [vec![0.0; 48000], vec![0.5], vec![f32::NAN; 4800]] {
        assert!(load(&mut s, 0, &make(1, 48000, true, &[x])));
        for grid in [0.0, 1.0] {
            s.set(param::SLICE_MODE, grid);
            assert!(play(&mut s, 0.0, 48000, 128).iter().all(|y| y.is_finite() && y.abs() < 1.0));
        }
    }
}

#[test]
fn it_is_the_same_at_other_rates() {
    let a = fresh(&[]);
    for rate in [44100.0, 96000.0] {
        let mut b = instance::<JigChop>();
        b.plugin.init(rate);
        assert!(load(&mut b, 0, BREAK));
        assert_eq!(b.plugin.kit.kind[..16], a.plugin.kit.kind[..16], "{rate}");
        // Where each drum is heard: the cut can be at a rattle before it, or not.
        let heard = |s: &Chop| -> Vec<f64> { (0..16).map(|k| (s.plugin.kit.cut.start(k) as f64 + s.plugin.kit.lead[k]) / s.plugin.frames as f64).collect() };
        let (a, b) = (heard(&a), heard(&b));
        assert!(a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 0.003), "{rate}: {a:?} {b:?}");
    }
}

#[test]
fn it_is_silent_until_there_is_a_break_and_stays_bounded() {
    let mut s = instance::<JigChop>();
    s.plugin.midi(0x90, FIRST_SLICE, 127);
    assert_eq!(peak(&play(&mut s, 0.0, 48000, 128)), 0.0);
    assert!(s.read().iter().all(|r| r.is_finite()));
    s.plugin.message(&at_share(SPLIT, 0, 0.5));
    assert!(stability(&mut s, &PORTS));
    for (i, port) in PORTS.iter().enumerate() {
        for value in [port[1], port[2]] {
            let mut s = fresh(&[(i as u32, value)]);
            if i as u32 == param::PITCH {
                s.set(param::REVERSE, 100.0);
            }
            let top = peak(&play(&mut s, 0.0, BAR, 128));
            assert!(top < 1.5 || i as u32 == param::OUTPUT, "port {i} at {value}: {top}");
            assert!(s.read().iter().all(|r| r.is_finite()));
        }
    }
}

#[test]
fn with_no_groove_every_drum_is_heard_on_the_grid() {
    // Hits played well off the beat, each after a rattle 30 ms before it.
    let step = 5333.333;
    let hit = [0.3, 4.2, 7.8, 12.25];
    let x: Vec<f32> = (0..85333).map(|n| {
        let sign = if n % 40 < 20 { 1.0 } else { -1.0 };
        let near = |lead: f64, long: usize| hit.iter().any(|h| { let a = (h * step - lead) as usize; n >= a && n < a + long });
        sign * if near(0.0, 3000) { 0.7 } else if near(1440.0, 1440) { 0.05 * (1.0 - (n % 128) as f32 / 256.0) } else { 0.0 }
    }).collect();
    for (groove, late) in [(0.0, [0.0; 4]), (100.0, [0.3, 0.2, -0.2, 0.25])] {
        let mut s = instance::<JigChop>();
        for (i, v) in [(param::GROOVE, groove), (param::SHUFFLE, 0.0), (param::FILL, 0.0), (param::LENGTH, 2.0), (param::OUTPUT, 0.0)] {
            s.set(i, v);
        }
        assert!(load(&mut s, 0, &make(1, 48000, true, &[x.clone()])));
        stopped(&mut s, 48000);
        let y = play(&mut s, 0.0, BAR, 128);
        for (on, late) in [0.0, 4.0, 8.0, 12.0].iter().zip(late) {
            let want = ((on + late) * step) as usize;
            let from = want.saturating_sub(1000);
            let at = from + y[from..].iter().position(|v| v.abs() > 0.3).unwrap();
            assert!(at.abs_diff(want) < 200, "groove {groove}, step {on}: {at} for {want}");
        }
    }
}
