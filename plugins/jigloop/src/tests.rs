// plugins/jigloop/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

type Looper = Instance<JigLoop>;

fn press(i: &mut Looper, button: u32) {
    i.set(button, 1.0);
    i.set(button, 0.0);
}

fn go(i: &mut Looper, frames: usize, f: impl Fn(usize) -> f32) -> Vec<f32> {
    i.run(frames, |n| [f(n), -f(n), 0.0, 0.0])[0].clone()
}

/// 24000 frames of `f` recorded, closed and playing from its start, with the input not heard.
fn looped(f: impl Fn(usize) -> f32) -> Box<Looper> {
    looped_after(|_| 0.0, f)
}

/// The same, with `before` played until recording starts.
fn looped_after(before: impl Fn(usize) -> f32, f: impl Fn(usize) -> f32) -> Box<Looper> {
    let mut i = instance::<JigLoop>();
    i.set(param::MONITOR, 0.0);
    go(&mut i, 9600, before);
    press(&mut i, param::RECORD);
    go(&mut i, 24000, f);
    press(&mut i, param::RECORD);
    i
}

fn same(a: &[f32], b: &[f32], within: f32) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= within)
}

fn step(y: &[f32]) -> f32 {
    y.windows(2).fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

fn state(i: &mut Looper) -> State {
    i.read();
    i.plugin.state
}

#[test]
fn with_no_loop_and_while_recording_the_input_passes_bit_for_bit() {
    let mut i = instance::<JigLoop>();
    let x = noise(1);
    for _ in 0..2 {
        assert_eq!(go(&mut i, 4096, &x), (0..4096).map(&x).collect::<Vec<_>>());
        press(&mut i, param::RECORD);
    }
}

#[test]
fn a_loop_repeats_what_was_recorded_exactly_past_its_seam() {
    let x = noise(2);
    let mut i = looped(&x);
    let y = go(&mut i, 72000, |_| 0.0);
    for pass in 0..3 {
        assert!((0..24000 - 240).all(|n| y[pass * 24000 + n] == x(n)), "pass {pass}");
    }
    assert!((i.read()[reading::LENGTH] - 0.5).abs() < 1.0e-6);
}

#[test]
fn the_seam_has_no_click_even_where_the_wave_does_not_fit() {
    // 101.3 Hz has no whole number of cycles in the loop.
    let x = sine(0.5, 101.3);
    let mut i = looped_after(&x, |n| x(9600 + n));
    let y = go(&mut i, 60000, |_| 0.0);
    let own = step(&(0..2000).map(&x).collect::<Vec<_>>());
    assert!(step(&y[1..]) < 2.0 * own, "{} against {own}", step(&y));
}

#[test]
fn a_drum_on_the_first_frame_keeps_its_attack() {
    let mut i = looped(|n| if n < 48 { 1.0 } else { 0.0 });
    let y = go(&mut i, 48000, |_| 0.0);
    assert!([0, 24000].iter().all(|at| y[*at..at + 48].iter().all(|v| *v == 1.0)));
}

#[test]
fn overdubs_add_undo_takes_the_whole_of_the_last_away_and_again_brings_it_back() {
    let (a, b, c) = (sine(0.3, 440.0), sine(0.2, 1000.0), sine(0.1, 3000.0));
    let mut i = looped(&a);
    go(&mut i, 24000, |_| 0.0);
    let level = |y: &[f32]| [440.0, 1000.0, 3000.0].map(|hz| amplitude(y, 0, hz));
    let near = |got: [f32; 3], want: [f32; 3]| assert!(same(&got, &want, 0.006), "{got:?} for {want:?}");
    // The first overdub is a pass; the second goes round more than once, and is still one overdub.
    press(&mut i, param::RECORD);
    go(&mut i, 24000, &b);
    press(&mut i, param::RECORD);
    go(&mut i, 24000, |_| 0.0);
    near(level(&go(&mut i, 24000, |_| 0.0)), [0.3, 0.2, 0.0]);
    press(&mut i, param::RECORD);
    go(&mut i, 48000, &c);
    press(&mut i, param::RECORD);
    go(&mut i, 24000, |_| 0.0);
    near(level(&go(&mut i, 24000, |_| 0.0)), [0.3, 0.2, 0.2]);
    let kept = go(&mut i, 24000, |_| 0.0);
    press(&mut i, param::UNDO);
    assert_eq!(i.read()[reading::UNDO], 1.0);
    go(&mut i, 480, |_| 0.0);
    near(level(&go(&mut i, 24000, |_| 0.0)), [0.3, 0.2, 0.0]);
    assert_eq!(i.read()[reading::UNDO], 2.0);
    // Pressed twice in the middle of a pass, half of the loop has been swapped and half has not.
    press(&mut i, param::UNDO);
    go(&mut i, 9000, |_| 0.0);
    press(&mut i, param::UNDO);
    go(&mut i, 3000, |_| 0.0);
    press(&mut i, param::UNDO);
    go(&mut i, 24000 - 12480, |_| 0.0);
    assert!(same(&go(&mut i, 24000, |_| 0.0), &kept, 1.0e-6));
}

#[test]
fn undo_during_an_overdub_ends_it_and_nothing_clicks() {
    let x = sine(0.3, 200.0);
    let mut i = looped(&x);
    let own = step(&go(&mut i, 24000, |_| 0.0));
    press(&mut i, param::RECORD);
    let mut y = go(&mut i, 30000, |_| 0.25);
    press(&mut i, param::UNDO);
    y.extend(go(&mut i, 50000, |_| 0.0));
    assert!(step(&y) < own + 0.01, "{} against {own}", step(&y));
    assert_eq!(i.read()[reading::OVERDUB], 0.0);
    assert!((240..20000).all(|n| (y[78000 - 24000 + n] - y[78000 - 48000 + 24000 + n]).abs() < 1.0e-6));
    assert!(rms(&y[56000..80000]) < 0.215, "the constant is gone");
}

#[test]
fn keep_fades_older_layers_a_pass_at_a_time() {
    let mut i = looped(sine(0.4, 440.0));
    i.set(param::KEEP, 50.0);
    go(&mut i, 24000, |_| 0.0);
    press(&mut i, param::RECORD);
    let y = go(&mut i, 72000, |_| 0.0);
    for (pass, want) in [(0, 0.4), (1, 0.2), (2, 0.1)] {
        let got = amplitude(&y[pass * 24000 + 480..(pass + 1) * 24000], 0, 440.0);
        assert!((got - want).abs() < 0.01, "pass {pass}: {got}");
    }
}

#[test]
fn stopping_is_smooth_playing_starts_at_the_top_and_clear_can_be_taken_back() {
    let x = sine(0.5, 300.0);
    let mut i = looped(&x);
    let mut y = go(&mut i, 30000, |_| 0.0);
    press(&mut i, param::PLAY);
    y.extend(go(&mut i, 4800, |_| 0.0));
    assert!(step(&y) < 0.03, "{}", step(&y));
    assert_eq!(peak(&y[31000..]), 0.0);
    assert_eq!(state(&mut i), State::Stopped);
    press(&mut i, param::PLAY);
    let y = go(&mut i, 4800, |_| 0.0);
    assert!((300..4800).all(|n| y[n] == x(n)));
    press(&mut i, param::CLEAR);
    go(&mut i, 4800, |_| 0.0);
    assert_eq!((state(&mut i), i.read()[reading::UNDO], i.read()[reading::LENGTH]), (State::Empty, 3.0, 0.0));
    press(&mut i, param::UNDO);
    go(&mut i, 128, |_| 0.0);
    press(&mut i, param::PLAY);
    let y = go(&mut i, 4800, |_| 0.0);
    assert!((300..4800).all(|n| y[n] == x(n)));
}

#[test]
fn stop_while_recording_closes_the_loop_with_its_seam() {
    let mut i = instance::<JigLoop>();
    i.set(param::MONITOR, 0.0);
    go(&mut i, 9600, |_| 0.5);
    press(&mut i, param::RECORD);
    go(&mut i, 24000, |_| 0.5);
    press(&mut i, param::PLAY);
    go(&mut i, 4800, |_| 0.5);
    assert_eq!(state(&mut i), State::Stopped);
    press(&mut i, param::PLAY);
    let y = go(&mut i, 48000, |_| 0.0);
    assert!(y[100..].iter().all(|v| (v - 0.5).abs() < 1.0e-6));
}

/// Run at 120 BPM in 4/4 from `beat`, where a bar is 96000 frames.
fn song(i: &mut Looper, beat: f64, frames: usize, block: usize, playing: bool, f: impl Fn(usize) -> f32) -> Vec<f32> {
    i.run_song(beat, 120.0, 4.0, frames, block, playing, |n| [f(n), f(n), 0.0, 0.0])[0].clone()
}

#[test]
fn with_sync_a_loop_is_whole_bars_of_the_song_in_any_block_size() {
    for block in [128, 37] {
        let mut i = instance::<JigLoop>();
        i.set(param::MONITOR, 0.0);
        i.set(param::SYNC, 2.0);
        let x = noise(5);
        // Pressed in the middle of bar 1 and of bar 2: recorded from bar 2 to bar 3.
        song(&mut i, 0.0, 48000, block, true, |_| 0.0);
        press(&mut i, param::RECORD);
        song(&mut i, 2.0, 96000, block, true, &x);
        assert_eq!(state(&mut i), State::Recording);
        press(&mut i, param::RECORD);
        assert_eq!(i.read()[reading::WAITING], 0.0);
        let y = song(&mut i, 6.0, 48000 + 96000, block, true, |n| x(96000 + n));
        assert_eq!(i.plugin.len, 96000, "block {block}");
        assert!((0..96000 - 240).all(|n| y[48000 + n] == x(48000 + n)));
    }
}

#[test]
fn a_length_closes_the_loop_by_itself() {
    for (choice, frames) in [(1.0, 96000), (2.0, 192000)] {
        let mut i = instance::<JigLoop>();
        i.set(param::LENGTH, choice);
        press(&mut i, param::RECORD);
        song(&mut i, 0.0, frames + 128, 100, false, |_| 0.1);
        assert_eq!((state(&mut i), i.plugin.len), (State::Playing, frames));
    }
    let mut i = instance::<JigLoop>();
    press(&mut i, param::RECORD);
    go(&mut i, STORE + 128, |_| 0.1);
    assert_eq!((state(&mut i), i.plugin.len), (State::Playing, STORE), "and so does a full store");
}

#[test]
fn a_synced_loop_stops_starts_and_jumps_with_the_song() {
    let x = sine(0.5, 97.0);
    let mut i = instance::<JigLoop>();
    i.set(param::MONITOR, 0.0);
    i.set(param::SYNC, 2.0);
    i.set(param::LENGTH, 1.0);
    press(&mut i, param::RECORD);
    song(&mut i, 0.0, 96000, 128, true, &x);
    let mut y = song(&mut i, 4.0, 48000, 128, true, |n| x(96000 + n));
    // To the last beat of a later bar: 72000 frames into the loop.
    y.extend(song(&mut i, 11.0, 12000, 128, true, |_| 0.0));
    assert!((1000..12000).all(|n| (y[48000 + n] - x(72000 + n)).abs() < 1.0e-6));
    y.extend(song(&mut i, 11.5, 24000, 128, false, |_| 0.0));
    assert_eq!(peak(&y[61000..]), 0.0);
    y.extend(song(&mut i, 9.0, 24000, 128, true, |_| 0.0));
    assert!((1000..24000).all(|n| (y[84000 + n] - x(24000 + n)).abs() < 1.0e-6));
    // Starting takes 1 ms, from what may not be a zero.
    assert!(step(&y[1..]) < 0.03, "{}", step(&y));
}

#[test]
fn a_second_press_calls_off_what_is_waiting() {
    let mut i = instance::<JigLoop>();
    i.set(param::SYNC, 2.0);
    song(&mut i, 0.0, 1000, 128, true, |_| 0.0);
    for want in [1.0, 0.0] {
        press(&mut i, param::RECORD);
        song(&mut i, 0.1, 1280, 128, true, |_| 0.0);
        assert_eq!(i.read()[reading::WAITING], want);
    }
}

#[test]
fn the_picture_is_the_loop_and_follows_undo() {
    let mut i = looped(|n| if n < 12000 { 0.5 } else { 0.0 });
    let halves = |i: &mut Looper| {
        go(i, 24000, |_| 0.0);
        let r = i.read();
        [r[reading::WAVE0 + 20], r[reading::WAVE0 + 100]]
    };
    assert_eq!(halves(&mut i), [0.5, 0.0]);
    press(&mut i, param::RECORD);
    go(&mut i, 24000, |_| 0.25);
    press(&mut i, param::RECORD);
    assert_eq!(halves(&mut i), [0.75, 0.25]);
    press(&mut i, param::UNDO);
    assert_eq!(halves(&mut i), [0.5, 0.0]);
}

#[test]
fn every_button_at_once_and_endless_overdubs_stay_finite_and_bounded() {
    let mut i = instance::<JigLoop>();
    assert!(stability(&mut i, &PORTS));
    let mut i = looped(|_| 0.0);
    press(&mut i, param::RECORD);
    let y = go(&mut i, 24000 * 20, |n| if n % 5000 == 3 { f32::NAN } else { 1.0 });
    assert!(peak(&y) <= 3.0);
    // Presses in every order, at awkward moments.
    let mut i = instance::<JigLoop>();
    let pick = noise(9);
    for n in 0..3000 {
        i.set(param::SYNC, (n / 500 % 3) as f32);
        press(&mut i, ((pick(n) * 0.5 + 0.5) * 3.99) as u32);
        let y = song(&mut i, n as f64 * 0.013, 1 + n * 37 % 700, 128, n % 7 > 1, |k| 0.3 * pick(k));
        assert!(y.iter().all(|v| v.abs() <= 4.0), "{n}");
    }
}
