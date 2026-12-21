// plugins/jigpmix/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

/// A bar at 120 BPM in 4/4.
const BAR: usize = 96000;

fn fresh() -> Box<Instance<JigPMix>> {
    instance::<JigPMix>()
}

fn dc(_: usize) -> [f32; 4] {
    [1.0, 0.5, 0.0, 0.0]
}

fn play(s: &mut Instance<JigPMix>, from_beat: f64, bars: usize, block: usize) -> Vec<f32> {
    s.run_song(from_beat, 120.0, 4.0, bars * BAR, block, true, dc)[0].clone()
}

/// Whether each bar is playing: the level in its middle.
fn bars_playing(y: &[f32]) -> Vec<bool> {
    (0..y.len() / BAR).map(|b| y[b * BAR + BAR / 2] > 0.5).collect()
}

#[test]
fn probability_100_is_bit_transparent_and_0_is_silent_after_the_fade() {
    let mut s = fresh();
    s.set(param::PROBABILITY, 100.0);
    let noise = noise(3);
    for playing in [true, false] {
        let out = s.run_song(0.0, 120.0, 4.0, 4 * BAR, 100, playing, |n| [noise(n), -noise(n + 9), 0.0, 0.0]);
        assert!((0..4 * BAR).all(|n| out[0][n] == noise(n) && out[1][n] == -noise(n + 9)), "playing {playing}");
    }
    let mut s = fresh();
    s.set(param::PROBABILITY, 0.0);
    let y = play(&mut s, 0.0, 3, 128);
    // Down in 20 ms (960 frames) from the first frame, and then exactly silent.
    assert_eq!(y[0], 1.0 - 1.0 / 960.0);
    assert!(y[1500..].iter().all(|v| *v == 0.0));
}

#[test]
fn decisions_depend_on_the_unit_only_in_any_block_size_and_after_a_jump() {
    let mut a = fresh();
    let reference = play(&mut a, 0.0, 24, 128);
    let pattern = bars_playing(&reference);
    assert!(pattern.iter().any(|p| *p) && pattern.iter().any(|p| !*p), "{pattern:?}");
    for block in [1usize, 33, 128] {
        let mut b = fresh();
        let frames = if block == 1 { 3 * BAR } else { 24 * BAR };
        let y = b.run_song(0.0, 120.0, 4.0, frames, block, true, dc)[0].clone();
        assert_eq!(y[..], reference[..frames], "block {block}");
    }
    let mut c = fresh();
    let jumped = play(&mut c, 4.0 * 13.0, 4, 128);
    assert_eq!(bars_playing(&jumped), pattern[13..17]);
    // A loop back to the start plays the first bars again.
    let mut d = fresh();
    play(&mut d, 0.0, 6, 128);
    assert_eq!(bars_playing(&play(&mut d, 0.0, 6, 128)), pattern[..6]);
    let mut e = fresh();
    e.set(param::SEED, 2.0);
    assert_ne!(bars_playing(&play(&mut e, 0.0, 24, 128)), pattern);
}

#[test]
fn the_share_of_units_that_play_is_the_probability() {
    for (p, tolerance) in [(10.0, 0.03), (30.0, 0.04), (50.0, 0.04), (80.0, 0.04)] {
        let mut s = fresh();
        s.set(param::PROBABILITY, p);
        let n = 4000;
        let plays = (0..n).filter(|u| s.plugin.plays(*u)).count() as f64 / n as f64;
        assert!((plays - p as f64 / 100.0).abs() < tolerance, "{p}%: {plays}");
    }
}

#[test]
fn parts_in_a_group_drop_out_in_rank_order() {
    let mut a = fresh();
    a.set(param::RANK, 1.0);
    let mut b = fresh();
    b.set(param::RANK, 2.0);
    let mut c = fresh();
    c.set(param::RANK, 3.0);
    let mut other = fresh();
    other.set(param::RANK, 1.0);
    other.set(param::GROUP, 2.0);
    let (mut na, mut nb, mut nc, mut differs) = (0, 0, 0, false);
    for u in 0..2000 {
        let (x, y, z) = (a.plugin.plays(u), b.plugin.plays(u), c.plugin.plays(u));
        assert!(!y || x, "rank 2 plays without rank 1 at {u}");
        assert!(!z || y, "rank 3 plays without rank 2 at {u}");
        na += x as u32;
        nb += y as u32;
        nc += z as u32;
        differs |= other.plugin.plays(u) != x;
    }
    assert!(na > nb && nb > nc && nc > 0, "{na} {nb} {nc}");
    assert!(differs, "another group has its own chances");
    // 100% plays them all, 0% none.
    for p in [&mut a, &mut b, &mut c] {
        p.set(param::PROBABILITY, 100.0);
        assert!((0..50).all(|u| p.plugin.plays(u)));
    }
}

#[test]
fn hold_keeps_a_choice_and_unit_sets_the_length() {
    let mut s = fresh();
    s.set(param::HOLD, 4.0);
    let y = play(&mut s, 0.0, 16, 128);
    let p = bars_playing(&y);
    for group in p.chunks(4) {
        assert!(group.iter().all(|v| *v == group[0]), "{p:?}");
    }
    // A two-bar unit changes only at every second bar, a beat unit four times a bar.
    let mut s = fresh();
    s.set(param::UNIT, 2.0);
    let p = bars_playing(&play(&mut s, 0.0, 16, 128));
    assert!(p.chunks(2).all(|g| g[0] == g[1]), "{p:?}");
    let mut s = fresh();
    s.set(param::UNIT, 0.0);
    let y = play(&mut s, 0.0, 2, 128);
    let beats: Vec<bool> = (0..8).map(|b| y[b * 24000 + 12000] > 0.5).collect();
    assert!(beats.iter().any(|v| *v) && beats.iter().any(|v| !*v), "{beats:?}");
    // Bars of other lengths: 3/4 changes every 72000 frames.
    let mut s = fresh();
    s.set(param::FADE, 0.0);
    let y = s.run_song(0.0, 120.0, 3.0, 16 * 72000, 128, true, dc)[0].clone();
    let changes: Vec<usize> = (1..y.len()).filter(|&n| y[n] != y[n - 1]).collect();
    assert!(!changes.is_empty() && changes.iter().all(|c| c % 72000 == 0), "{:?}", &changes[..changes.len().min(5)]);
}

#[test]
fn fades_start_at_the_edge_and_take_the_fade_time() {
    let mut s = fresh();
    s.set(param::FADE, 100.0);
    let y = play(&mut s, 0.0, 24, 128);
    let level = |n: usize| y[n] as f64;
    // Find an edge where it goes down and one where it comes up.
    let down = (1..24).find(|&b| level(b * BAR - 1) > 0.999 && level(b * BAR + BAR / 2) < 0.001).expect("a fall");
    let up = (1..24).find(|&b| level(b * BAR - 1) < 0.001 && level(b * BAR + BAR / 2) > 0.999).expect("a rise");
    for (bar, falling) in [(down, true), (up, false)] {
        let start = bar * BAR;
        // Nothing moves before the edge; it moves from the edge; and it has finished 100 ms (4800 frames) on.
        assert_eq!(level(start - 1), if falling { 1.0 } else { 0.0 });
        assert!((level(start) - if falling { 1.0 - 1.0 / 4800.0 } else { 1.0 / 4800.0 }).abs() < 1e-6, "{}", level(start));
        assert!((level(start + 2400) - 0.5).abs() < 0.001);
        assert_eq!(level(start + 4800), if falling { 0.0 } else { 1.0 });
    }
}

#[test]
fn while_stopped_it_passes_or_mutes_and_a_reroll_is_saved() {
    let mut s = fresh();
    let y = s.run_song(0.0, 120.0, 4.0, 4800, 128, false, dc)[0].clone();
    assert!(y.iter().all(|v| *v == 1.0), "off: passes");
    s.set(param::STOPPED_MUTE, 1.0);
    let y = s.run_song(0.0, 120.0, 4.0, 4800, 128, false, dc)[0].clone();
    assert!(y[2000..].iter().all(|v| *v == 0.0), "on: silent");
    // Playing again picks up the song's chances.
    let y = s.run_song(0.0, 120.0, 4.0, 2 * BAR, 128, true, dc)[0].clone();
    assert!(y.iter().any(|v| *v > 0.9) || y.iter().all(|v| *v < 0.01));
    let mut a = fresh();
    let first: Vec<bool> = (0..32).map(|u| a.plugin.plays(u)).collect();
    a.set(param::REROLL, 1.0);
    a.set(param::REROLL, 0.0);
    let second: Vec<bool> = (0..32).map(|u| a.plugin.plays(u)).collect();
    assert_ne!(first, second);
    let mut saved = [0u8; 8];
    let n = a.plugin.save_state(&mut saved);
    let mut b = fresh();
    assert!(b.plugin.load_state(&saved[..n]) && !b.plugin.load_state(&[]));
    assert_eq!((0..32).map(|u| b.plugin.plays(u)).collect::<Vec<_>>(), second);
}

#[test]
fn full_probability_still_tracks_the_unit_after_a_jump() {
    let mut s = fresh();
    s.set(param::PROBABILITY, 100.0);
    for bar in [15, 2, 0] {
        s.run_song(4.0 * bar as f64, 120.0, 4.0, 37, 37, true, dc);
        assert_eq!(s.read()[reading::UNIT], bar as f32);
    }
}

#[test]
fn extremes_are_finite() {
    for i in 0..param::COUNT {
        for v in [PORTS[i][1], PORTS[i][2]] {
            let mut s = fresh();
            s.set(i as u32, v);
            for (bpm, bar) in [(20.0, 4.0), (400.0, 7.0), (120.0, 0.0)] {
                let y = s.run_song(0.0, bpm, bar, 48000, 128, true, |n| [noise(1)(n), 1.0, 0.0, 0.0]);
                assert!(y[0].iter().chain(&y[1]).all(|x| x.is_finite() && x.abs() <= 1.0), "{i} {v}");
            }
        }
    }
    // Negative positions and enormous ones.
    let mut s = fresh();
    let y = s.run_song(-10.0, 120.0, 4.0, 4800, 128, true, dc)[0].clone();
    assert!(y.iter().all(|x| x.is_finite()));
    let y = s.run_song(1.0e9, 120.0, 4.0, 4800, 128, true, dc)[0].clone();
    assert!(y.iter().all(|x| x.is_finite()));
}
