// plugins/jigsampler/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;
use jig_dsp::wav::make;

const RATE: f32 = 48000.0;

/// With Output at 0 dB, where a sample is played as it is, and settled there.
fn fresh() -> Box<Instance<JigSampler>> {
    let mut s = instance::<JigSampler>();
    s.set(param::OUTPUT, 0.0);
    s.run(48000, |_| [0.0; 4]);
    s
}

fn load(s: &mut Instance<JigSampler>, bytes: &[u8]) -> bool {
    match s.plugin.asset_buffer(bytes.len()) {
        Some(p) => {
            unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len()) };
            s.plugin.asset_loaded(bytes.len())
        }
        None => false,
    }
}

fn sine_wav(hz: f32, seconds: f32, rate: u32) -> (Vec<u8>, Vec<f32>) {
    let n = (seconds * rate as f32) as usize;
    let x: Vec<f32> = (0..n).map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin()).collect();
    (make(1, rate, true, &[x.clone()]), x)
}

fn play(s: &mut Instance<JigSampler>, note: u8, velocity: u8, frames: usize) -> Vec<f32> {
    s.plugin.midi(0x90, note, velocity);
    s.run(frames, |_| [0.0; 4])[0].clone()
}

fn silence(s: &mut Instance<JigSampler>, frames: usize) -> Vec<f32> {
    s.run(frames, |_| [0.0; 4])[0].clone()
}

fn hz(y: &[f32]) -> f32 {
    let ups: Vec<f32> = (1..y.len()).filter(|&n| y[n - 1] < 0.0 && y[n] >= 0.0).map(|n| n as f32 - y[n] / (y[n] - y[n - 1])).collect();
    (ups.len() as f32 - 1.0) * RATE / (ups[ups.len() - 1] - ups[0])
}

#[test]
fn at_the_root_the_sample_plays_back_bit_for_bit() {
    let mut s = fresh();
    let (wav, x) = sine_wav(1000.0, 0.5, 48000);
    assert!(load(&mut s, &wav));
    let y = play(&mut s, 60, 127, 20000);
    assert!((300..20000).all(|n| y[n] == x[n]), "first difference at {:?}", (300..20000).find(|&n| y[n] != x[n]));
    // Both sides are the same for a mono file.
    s.plugin.midi(0x80, 60, 0);
}

#[test]
fn an_octave_up_is_twice_the_frequency_and_a_fifth_is_a_fifth() {
    let mut s = fresh();
    let (wav, _) = sine_wav(500.0, 2.0, 48000);
    assert!(load(&mut s, &wav));
    s.set(param::ROOT, 60.0);
    let y = play(&mut s, 72, 127, 48000);
    let cents = 1200.0 * (hz(&y[2000..]) / 1000.0).log2();
    assert!(cents.abs() < 1.0, "{cents}");
    let mut s = fresh();
    assert!(load(&mut s, &wav));
    let y = play(&mut s, 67, 127, 48000);
    let want = 500.0 * 2f32.powf(7.0 / 12.0);
    assert!((1200.0 * (hz(&y[2000..]) / want).log2()).abs() < 1.0);
    // The pitch bend moves it too: up two semitones.
    let mut s = fresh();
    assert!(load(&mut s, &wav));
    s.plugin.midi(0xe0, 127, 127);
    let y = play(&mut s, 60, 127, 48000);
    assert!((1200.0 * (hz(&y[2000..]) / (500.0 * 2f32.powf(2.0 / 12.0))).log2()).abs() < 2.0);
}

#[test]
fn a_file_at_another_rate_is_resampled_to_the_host() {
    let mut s = fresh();
    let (wav, _) = sine_wav(441.0, 1.0, 44100);
    assert!(load(&mut s, &wav));
    assert!((s.plugin.zone[0].frames as i64 - 48001).abs() <= 2, "{}", s.plugin.zone[0].frames);
    let y = play(&mut s, 60, 127, 40000);
    assert!((1200.0 * (hz(&y[2000..]) / 441.0).log2()).abs() < 1.0);
}

#[test]
fn a_loop_holds_the_note_without_a_step_at_the_join() {
    let natural = 2.0 * std::f32::consts::PI * 441.7 / RATE * 0.5;
    for (looping, xfade) in [(1.0, 0.0), (1.0, 20.0), (2.0, 0.0)] {
        let mut s = fresh();
        let (wav, _) = sine_wav(441.7, 1.0, 48000);
        assert!(load(&mut s, &wav));
        s.set(param::LOOP, looping);
        s.set(param::LOOP_START, 30.0);
        s.set(param::LOOP_END, 70.123);
        s.set(param::LOOP_XFADE, xfade);
        let y = play(&mut s, 60, 127, 48000 * 4);
        assert!(peak(&y[48000 * 3..]) > 0.4, "it keeps sounding: loop {looping} xfade {xfade}");
        let step = y[2000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(step < 1.35 * natural, "loop {looping} xfade {xfade}: step {step} against {natural}");
    }
    // Without the loop the note ends with the sample.
    let mut s = fresh();
    let (wav, _) = sine_wav(441.7, 1.0, 48000);
    assert!(load(&mut s, &wav));
    let y = play(&mut s, 60, 127, 48000 * 2);
    assert!(peak(&y[50000..]) == 0.0 && s.read()[reading::VOICES] == 0.0);
}

#[test]
fn the_loop_points_are_zero_crossings() {
    let mut s = fresh();
    let (wav, x) = sine_wav(441.7, 1.0, 48000);
    assert!(load(&mut s, &wav));
    s.set(param::LOOP_START, 30.0);
    s.set(param::LOOP_END, 70.0);
    let (a, b) = (s.plugin.zone[0].loop_a, s.plugin.zone[0].loop_b);
    assert!(x[a - 1] < 0.0 && x[a] >= 0.0 && x[b - 1] < 0.0 && x[b] >= 0.0, "{a} {b}");
    assert!((a as i64 - 14400).abs() < 60 && (b as i64 - 33600).abs() < 60);
}

fn click_track(positions: &[usize], frames: usize) -> Vec<u8> {
    let mut x = vec![0.0f32; frames];
    for &p in positions {
        for k in 0..64 {
            x[p + k] = 0.9 * (-(k as f32) / 12.0).exp() * if k % 2 == 0 { 1.0 } else { -0.6 };
        }
    }
    make(1, 48000, true, &[x])
}

#[test]
fn chop_finds_each_click_of_a_click_track_within_a_millisecond() {
    let clicks: Vec<usize> = (0..8).map(|k| 4800 + k * 12000).collect();
    let mut s = fresh();
    assert!(load(&mut s, &click_track(&clicks, 12000 * 8 + 9600)));
    s.set(param::MODE, 1.0);
    s.set(param::ATTACK, 0.0);
    assert_eq!(s.plugin.cut.count(), 8);
    for (k, &c) in clicks.iter().enumerate() {
        let at = s.plugin.cut.start(k);
        assert!((at as i64 - c as i64).abs() < 48, "slice {k} at {at}, click at {c}");
    }
    // Each key from C3 plays its slice: the click is at the start, and the one before is not there.
    let y = play(&mut s, 48 + 3, 127, 12000);
    assert!(y[..60].iter().any(|v| v.abs() > 0.3) && peak(&y[3000..11000]) < 0.001);
    // Less sensitivity finds fewer.
    let mut quiet = clicks.iter().map(|_| 0).collect::<Vec<_>>();
    quiet.clear();
    let mut t = fresh();
    let mut x = vec![0.0f32; 12000 * 8 + 9600];
    for (k, &c) in clicks.iter().enumerate() {
        let a = if k % 2 == 0 { 0.9 } else { 0.1 };
        for j in 0..64 {
            x[c + j] = a * (-(j as f32) / 12.0).exp();
        }
    }
    assert!(load(&mut t, &make(1, 48000, true, &[x])));
    t.set(param::MODE, 1.0);
    t.set(param::SLICE_SENSITIVITY, 0.0);
    let few = t.plugin.cut.count();
    t.set(param::SLICE_SENSITIVITY, 100.0);
    let many = t.plugin.cut.count();
    assert!(few <= many && few >= 4 && many == 8, "{few} {many}");
}

#[test]
fn chop_by_grid_cuts_into_equal_parts_and_a_slice_plays_its_own_part() {
    let mut s = fresh();
    let (wav, x) = sine_wav(300.0, 1.0, 48000);
    assert!(load(&mut s, &wav));
    s.set(param::MODE, 1.0);
    s.set(param::SLICE_MODE, 1.0);
    s.set(param::SLICE_GRID, 1.0);
    assert_eq!(s.plugin.cut.count(), 8);
    assert_eq!(s.plugin.cut.start(2), 12000);
    let y = play(&mut s, 50, 127, 6000);
    assert!((200..5000).all(|n| y[n] == x[12000 + n]));
    assert!(peak(&y[5990..]) < 0.02 && peak(&y[5800..5850]) > 0.3, "the slice ends with a fade");
    s.set(param::SLICE_GRID, 3.0);
    assert_eq!(s.plugin.cut.count(), 32);
    // A key with no slice is silent.
    assert_eq!(peak(&play(&mut s, 100, 127, 4800)), 0.0);
    assert_eq!(peak(&play(&mut s, 20, 127, 4800)), 0.0);
}

#[test]
fn voices_1_cuts_the_last_slice_and_a_slice_ignores_its_note_off() {
    let mut s = fresh();
    let (wav, _) = sine_wav(300.0, 1.0, 48000);
    assert!(load(&mut s, &wav));
    s.set(param::MODE, 1.0);
    s.set(param::SLICE_MODE, 1.0);
    s.set(param::SLICE_GRID, 0.0);
    s.set(param::VOICES, 1.0);
    s.plugin.midi(0x90, 48, 127);
    s.run(1200, |_| [0.0; 4]);
    s.plugin.midi(0x90, 49, 127);
    s.run(1200, |_| [0.0; 4]);
    assert_eq!(s.read()[reading::VOICES], 1.0);
    let mut s = fresh();
    assert!(load(&mut s, &wav));
    s.set(param::MODE, 1.0);
    s.set(param::SLICE_MODE, 1.0);
    s.set(param::SLICE_GRID, 0.0);
    s.plugin.midi(0x90, 48, 127);
    s.run(2400, |_| [0.0; 4]);
    s.plugin.midi(0x80, 48, 0);
    let y = s.run(4800, |_| [0.0; 4])[0].clone();
    assert!(peak(&y) > 0.3, "it plays on");
    s.run(48000, |_| [0.0; 4]);
    assert_eq!(s.read()[reading::VOICES], 0.0);
}

#[test]
fn start_end_velocity_attack_and_release_do_what_they_say() {
    let mut s = fresh();
    let (wav, x) = sine_wav(1000.0, 1.0, 48000);
    assert!(load(&mut s, &wav));
    s.set(param::START, 25.0);
    s.set(param::END, 50.0);
    let y = play(&mut s, 60, 127, 24000);
    assert!(y[1000] == x[12000 + 1000] && peak(&y[12100..]) == 0.0);
    let level = |velocity: u8, amount: f32| {
        let mut s = fresh();
        assert!(load(&mut s, &wav));
        s.set(param::VELOCITY, amount);
        peak(&play(&mut s, 60, velocity, 9600))
    };
    assert!((level(64, 100.0) / level(127, 100.0) - 64.0 / 127.0).abs() < 0.01);
    assert!((level(1, 0.0) - level(127, 0.0)).abs() < 1e-6);
    let mut s = fresh();
    assert!(load(&mut s, &wav));
    s.set(param::ATTACK, 100.0);
    let y = play(&mut s, 60, 127, 9600);
    assert!(peak(&y[..480]) < 0.12 && peak(&y[4800..]) > 0.45, "{} {}", peak(&y[..480]), peak(&y[4800..]));
    s.set(param::LOOP, 1.0);
    let mut s = fresh();
    assert!(load(&mut s, &wav));
    s.set(param::LOOP, 1.0);
    s.set(param::RELEASE, 200.0);
    play(&mut s, 60, 127, 4800);
    s.plugin.midi(0x80, 60, 0);
    let y = silence(&mut s, 24000);
    assert!(peak(&y[..480]) > 0.3 && peak(&y[12000..]) < 0.001 && peak(&y[7200..8000]) < 0.2 * peak(&y[..480]), "released over 200 ms");
}

#[test]
fn a_file_that_cannot_be_used_is_refused_and_the_old_sample_keeps_playing() {
    let mut s = fresh();
    let (wav, x) = sine_wav(1000.0, 0.5, 48000);
    assert!(load(&mut s, &wav));
    assert!(!load(&mut s, b"this is not a wav file and never will be, however long it is"));
    assert!(!load(&mut s, &make(3, 48000, true, &[vec![0.1; 100], vec![0.1; 100], vec![0.1; 100]])));
    assert!(!load(&mut s, &make(1, 48000, true, &[vec![]])));
    assert!(!load(&mut s, &make(1, 48000, true, &[vec![0.1; MAX + 100]])), "too long");
    assert_eq!(s.plugin.zone[0].frames, x.len());
    let y = play(&mut s, 60, 127, 5000);
    assert!(y[300..5000].iter().zip(&x[300..5000]).all(|(a, b)| a == b));
    // A stereo file keeps its sides.
    let (l, r) = (vec![0.5f32; 2000], vec![-0.25f32; 2000]);
    assert!(load(&mut s, &make(2, 48000, true, &[l, r])));
    s.plugin.midi(0x90, 60, 127);
    let both = s.run(1500, |_| [0.0; 4]);
    assert!((both[0][1000] - 0.5).abs() < 1e-6 && (both[1][1000] + 0.25).abs() < 1e-6);
}

#[test]
fn readings_describe_the_sample_and_extremes_stay_finite() {
    let mut s = fresh();
    let clicks: Vec<usize> = (0..4).map(|k| 4800 + k * 12000).collect();
    assert!(load(&mut s, &click_track(&clicks, 12000 * 4 + 4800)));
    s.set(param::MODE, 1.0);
    let r = s.read().to_vec();
    assert!((r[reading::LENGTH] - 1.1).abs() < 0.01 && r[reading::SLICES] == 4.0);
    assert!(r[reading::SLICE0] > 0.0 && r[reading::SLICE0 + 4] == -1.0);
    assert!(r[reading::WAVE0..reading::WAVE0 + 128].iter().any(|v| *v > 0.5));
    let mut s = instance::<JigSampler>();
    let (wav, _) = sine_wav(220.0, 2.0, 48000);
    assert!(load(&mut s, &wav));
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][2]);
    }
    s.set(param::MODE, 0.0);
    for note in 0..40 {
        s.plugin.midi(0x90, note, 127);
    }
    let y = s.run(96000, |_| [0.0; 4]);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
    let mut s = instance::<JigSampler>();
    assert!(load(&mut s, &wav));
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][1]);
    }
    s.plugin.midi(0x90, 127, 127);
    s.plugin.midi(0x90, 0, 1);
    let y = s.run(48000, |_| [0.0; 4]);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
}

#[test]
fn it_is_silent_until_a_sample_is_loaded() {
    let mut s = fresh();
    assert_eq!(peak(&play(&mut s, 60, 127, 4800)), 0.0);
}

fn load_into(s: &mut Instance<JigSampler>, z: usize, bytes: &[u8]) -> bool {
    s.plugin.asset_select(z);
    load(s, bytes)
}

fn cents(y: &[f32], want: f32) -> f32 {
    1200.0 * (hz(&y[2000..]) / want).log2()
}

#[test]
fn each_sample_plays_the_notes_nearest_its_root() {
    let mut s = fresh();
    // Three samples a long way apart in pitch, so which one is playing is plain.
    for (z, hz) in [(0, 300.0), (1, 1000.0), (2, 3000.0)] {
        assert!(load_into(&mut s, z, &sine_wav(hz, 0.5, 48000).0));
    }
    s.set(param::ROOT, 60.0);
    s.set(param::ROOT2, 72.0);
    s.set(param::ROOT3, 48.0);
    let up = |semitones: f32| 2f32.powf(semitones / 12.0);
    for (note, want) in [(60, 300.0), (65, 300.0 * up(5.0)), (67, 1000.0 * up(-5.0)), (90, 1000.0 * up(18.0)), (52, 3000.0 * up(4.0)), (30, 3000.0 * up(-18.0))] {
        let y = play(&mut s, note, 127, 8000);
        assert!(cents(&y, want).abs() < 5.0, "note {note}: {} Hz", hz(&y[2000..]));
        s.plugin.midi(0x80, note, 0);
        silence(&mut s, 24000);
    }
    // Between two as near, the higher; and a root of -1 leaves its sample out.
    let y = play(&mut s, 66, 127, 8000);
    assert!(cents(&y, 1000.0 * up(-6.0)).abs() < 5.0);
    silence(&mut s, 48000);
    s.set(param::ROOT2, -1.0);
    let y = play(&mut s, 72, 127, 8000);
    assert!(cents(&y, 600.0).abs() < 5.0);
}

#[test]
fn samples_are_replaced_and_removed_without_harm_to_the_others() {
    let mut s = fresh();
    let waves: Vec<_> = [(300.0, 0.4), (500.0, 0.3), (700.0, 0.2), (900.0, 0.1)].iter().map(|(hz, t)| sine_wav(*hz, *t, 48000)).collect();
    // Out of order, then one longer, one shorter and one gone.
    for z in [2, 0, 3, 1] {
        assert!(load_into(&mut s, z, &waves[z].0));
    }
    let check = |s: &Instance<JigSampler>, z: usize, x: &[f32]| {
        let zone = s.plugin.zone[z];
        assert_eq!(&s.plugin.data[0][zone.at..zone.at + zone.frames], x, "sample {z}");
        assert_eq!(&s.plugin.data[1][zone.at..zone.at + zone.frames], x, "sample {z}, right");
    };
    for z in 0..4 {
        check(&s, z, &waves[z].1);
    }
    let (long, short) = (sine_wav(440.0, 1.0, 48000), sine_wav(440.0, 0.05, 48000));
    assert!(load_into(&mut s, 1, &long.0));
    assert!(load_into(&mut s, 0, &short.0));
    check(&s, 0, &short.1);
    check(&s, 1, &long.1);
    check(&s, 2, &waves[2].1);
    check(&s, 3, &waves[3].1);
    let none = make(1, 48000, false, &[vec![]]);
    let none = &none[..EMPTY.min(none.len())];
    assert!(load_into(&mut s, 1, none));
    assert_eq!(s.plugin.zone[1].frames, 0);
    check(&s, 2, &waves[2].1);
    check(&s, 3, &waves[3].1);
    assert_eq!(s.read()[reading::LENGTH2], 0.0);
    assert!((s.read()[reading::LENGTH2 + 1] - 0.2).abs() < 0.001);
    assert!(!load_into(&mut s, 0, none), "the first sample is replaced, not removed");
}

#[test]
fn a_sample_that_does_not_fit_with_the_others_is_refused() {
    let mut s = fresh();
    let half = make(1, 48000, true, &[vec![0.25; MAX / 2]]);
    assert!(load_into(&mut s, 0, &half) && load_into(&mut s, 1, &half));
    let (small, x) = sine_wav(440.0, 0.1, 48000);
    assert!(!load_into(&mut s, 2, &small), "the store is full");
    assert_eq!(s.plugin.zone[1].frames, MAX / 2);
    assert!(load_into(&mut s, 1, &small), "but a shorter one can take a long one's place");
    assert!(load_into(&mut s, 2, &small));
    assert_eq!(s.plugin.zone[2].frames, x.len());
}

#[test]
fn every_sample_loops_on_its_own_crossings() {
    let mut s = fresh();
    s.set(param::LOOP, 1.0);
    s.set(param::RELEASE, 5.0);
    assert!(load_into(&mut s, 0, &sine_wav(300.0, 0.5, 48000).0));
    assert!(load_into(&mut s, 1, &sine_wav(1000.0, 0.21, 48000).0));
    let y = play(&mut s, 72, 127, 48000);
    assert!(peak(&y[40000..]) > 0.4, "still sounding long after the sample's end");
    assert!((hz(&y[2000..]) - 1000.0).abs() < 3.0);
    let step = |y: &[f32]| y.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!(step(&y[2000..]) < 1.35 * step(&y[2000..5000]), "no click at the join");
}
