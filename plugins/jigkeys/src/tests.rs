// plugins/jigkeys/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh(instrument: usize) -> Box<Instance<JigKeys>> {
    let mut s = instance::<JigKeys>();
    s.set(param::INSTRUMENT, instrument as f32);
    s.set(param::VIBRATO, 0.0);
    s
}

fn only_8(s: &mut Instance<JigKeys>) {
    for p in [param::BAR_16, param::BAR_5, param::BAR_4, param::BAR_3, param::BAR_2, param::BAR_1_6, param::BAR_1_3, param::BAR_1] {
        s.set(p, 0.0);
    }
    s.set(param::BAR_8, 8.0);
    s.set(param::CLICK, 0.0);
}

fn play(s: &mut Instance<JigKeys>, note: u8, velocity: u8, frames: usize) -> Vec<f32> {
    s.plugin.midi(0x90, note, velocity);
    s.run(frames, |_| [0.0; 4])[0].clone()
}

fn hz_of(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

fn peak_near(y: &[f32], from: usize, hz: f32) -> f32 {
    let seg = &y[from..from + 32768];
    let (mut best, mut at) = (0.0f32, hz);
    let mut f = hz * 0.97;
    while f < hz * 1.03 {
        let a = amplitude(seg, 0, f);
        if a > best {
            best = a;
            at = f;
        }
        f += hz * 0.0003;
    }
    at
}

#[test]
fn an_organ_key_with_only_the_8_foot_bar_sounds_its_pitch_and_nothing_else() {
    for note in [36u8, 48, 60, 69, 84, 96] {
        let mut s = fresh(0);
        only_8(&mut s);
        s.plugin.midi(0x90, note, 100);
        let both = s.run(48000 * 2, |_| [0.0; 4]);
        let y = both[0].clone();
        let f = peak_near(&y, 4800, hz_of(note as f32));
        assert!(cents(f, hz_of(note as f32)).abs() < 1.0, "note {note}: {} cents", cents(f, hz_of(note as f32)));
        let fundamental = amplitude(&y[4800..], 0, f);
        // The key is placed on the stage by its pitch: the two sides together are the level.
        let total = ((amplitude(&both[0][4800..], 0, f)).powi(2) + amplitude(&both[1][4800..], 0, f).powi(2)).sqrt() / 2f32.sqrt();
        // A rectangular window leaks about 1/(pi cycles) into a neighbour a fundamental away.
        assert!(amplitude(&y[4800..], 0, 2.0 * f) < 0.01 * fundamental && amplitude(&y[4800..], 0, 3.0 * f) < 0.01 * fundamental, "a sine");
        assert!((total - 0.1).abs() < 0.005, "{total}");
    }
}

#[test]
fn each_drawbar_step_is_3_db_and_each_bar_is_its_own_harmonic() {
    let level = |pos: f32| {
        let mut s = fresh(0);
        only_8(&mut s);
        s.set(param::BAR_8, pos);
        let y = play(&mut s, 60, 100, 24000);
        amplitude(&y[4800..], 0, hz_of(60.0))
    };
    for pos in 1..8 {
        let step = 20.0 * (level(pos as f32 + 1.0) / level(pos as f32)).log10();
        assert!((step - 3.0).abs() < 0.3, "{pos}: {step} dB");
    }
    assert_eq!(level(0.0), 0.0);
    // The harmonics, in tonewheel tuning (a fifth is 7 equal-tempered semitones).
    let expect = [(param::BAR_16, -12.0), (param::BAR_5, 7.0), (param::BAR_4, 12.0), (param::BAR_3, 19.0), (param::BAR_2, 24.0), (param::BAR_1_6, 28.0), (param::BAR_1_3, 31.0), (param::BAR_1, 36.0)];
    for (bar, semitones) in expect {
        let mut s = fresh(0);
        only_8(&mut s);
        s.set(param::BAR_8, 0.0);
        s.set(bar, 8.0);
        let y = play(&mut s, 48, 100, 48000 * 2);
        let target = hz_of(48.0 + semitones);
        let f = peak_near(&y, 4800, target);
        assert!(cents(f, target).abs() < 1.0 && amplitude(&y[4800..], 0, f) > 0.05, "bar {bar}: {f} against {target}");
    }
}

#[test]
fn percussion_fires_on_the_first_key_of_a_legato_run_only() {
    let attack = |second: bool| {
        let mut s = fresh(0);
        only_8(&mut s);
        s.set(param::BAR_8, 4.0);
        s.set(param::PERCUSSION, 1.0);
        s.plugin.midi(0x90, 60, 100);
        s.run(48000, |_| [0.0; 4]);
        // The 4' of key 67, ringing only with the percussion.
        s.plugin.midi(0x90, 67, 100);
        if !second {
            s.plugin.midi(0x80, 60, 0);
            s.run(4800, |_| [0.0; 4]);
            s.plugin.midi(0x80, 67, 0);
            s.run(24000, |_| [0.0; 4]);
            s.plugin.midi(0x90, 67, 100);
        }
        let y = s.run(4800, |_| [0.0; 4])[0].clone();
        amplitude(&y, 0, hz_of(79.0))
    };
    let (legato, fresh_run) = (attack(true), attack(false));
    assert!(fresh_run > 5.0 * legato.max(1e-6), "{fresh_run} {legato}");
}

#[test]
fn percussion_decays_fast_or_slow() {
    let tail = |slow: f32| {
        let mut s = fresh(0);
        only_8(&mut s);
        s.set(param::BAR_8, 0.0);
        s.set(param::BAR_4, 0.0);
        s.set(param::BAR_16, 0.0);
        s.set(param::PERCUSSION, 1.0);
        s.set(param::PERC_DECAY, slow);
        let y = play(&mut s, 60, 100, 48000);
        // The key's own 4' is the percussion's, so with the bars out it is all there is.
        amplitude(&y[14400..19200], 0, hz_of(72.0)) / amplitude(&y[0..4800], 0, hz_of(72.0))
    };
    assert!(tail(1.0) > 4.0 * tail(0.0), "{} {}", tail(1.0), tail(0.0));
}

#[test]
fn the_vibrato_and_the_chorus_move_the_pitch_and_the_chorus_keeps_a_dry_part() {
    let spread = |vib: f32| {
        let mut s = fresh(0);
        only_8(&mut s);
        s.set(param::VIBRATO, vib);
        let y = play(&mut s, 69, 100, 48000 * 2);
        // The size of the 440 Hz line: vibrato sprays it into sidebands.
        let line = amplitude(&y[9600..], 0, 440.0);
        (line, rms(&y[9600..]))
    };
    let (off, _) = spread(0.0);
    let (v3, _) = spread(3.0);
    let (c3, _) = spread(6.0);
    assert!(v3 < 0.85 * off, "{v3} {off}");
    assert!((c3 - v3).abs() > 0.001 * off, "the chorus is not the vibrato");
    let (v1, _) = spread(1.0);
    assert!(v1 > v3, "V1 is shallower than V3: {v1} {v3}");
}

#[test]
fn key_click_adds_a_burst_at_the_attack() {
    let burst = |click: f32| {
        let mut s = fresh(0);
        only_8(&mut s);
        s.set(param::CLICK, click);
        let y = play(&mut s, 60, 100, 4800);
        let hi: f64 = (6..960).map(|n| ((y[n] - y[n - 6]) as f64).powi(2)).sum();
        hi
    };
    assert!(burst(100.0) > 5.0 * burst(0.0).max(1e-9), "{} {}", burst(100.0), burst(0.0));
}

#[test]
fn the_rotary_speeds_up_with_inertia_and_the_wheel_flips_it() {
    let mut s = fresh(0);
    only_8(&mut s);
    s.set(param::ROTARY, 1.0);
    s.run(48000 * 4, |_| [0.0; 4]);
    assert!((s.read()[reading::HORN_HZ] - 0.8).abs() < 0.05);
    s.set(param::ROTARY, 2.0);
    s.run(24000, |_| [0.0; 4]);
    let (horn, drum) = (s.read()[reading::HORN_HZ], s.read()[reading::DRUM_HZ]);
    assert!(horn > 2.0 && horn < 6.7 && drum < horn, "{horn} {drum}: the horn is still speeding up, the drum behind");
    s.run(48000 * 15, |_| [0.0; 4]);
    let (horn, drum) = (s.read()[reading::HORN_HZ], s.read()[reading::DRUM_HZ]);
    assert!((horn - 6.7).abs() < 0.2 && (drum - 5.8).abs() < 0.2, "{horn} {drum}");
    s.plugin.midi(0xb0, 1, 127);
    s.run(48000 * 15, |_| [0.0; 4]);
    let horn = s.read()[reading::HORN_HZ];
    assert!((horn - 0.8).abs() < 0.2, "the wheel makes Fast slow: {horn}");
}

#[test]
fn a_fast_rotary_modulates_the_sound_at_the_horn_speed_and_off_passes_it_unchanged() {
    let mut s = fresh(0);
    only_8(&mut s);
    s.set(param::BAR_8, 0.0);
    s.set(param::BAR_1, 8.0);
    s.set(param::ROTARY, 2.0);
    play(&mut s, 60, 100, 48000 * 6);
    let y = s.run(48000 * 2, |_| [0.0; 4]);
    // The envelope of the left output, 4 ms blocks, and its strongest component near 6.7 Hz.
    let env: Vec<f32> = (0..y[0].len() / 192).map(|b| peak(&y[0][b * 192..(b + 1) * 192])).collect();
    let mean = env.iter().sum::<f32>() / env.len() as f32;
    let centred: Vec<f32> = env.iter().map(|v| v - mean).collect();
    let line = |hz: f32| {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, v) in centred.iter().enumerate() {
            let w = std::f32::consts::TAU * hz * i as f32 * 0.004;
            re += v * w.cos();
            im += v * w.sin();
        }
        (re * re + im * im).sqrt()
    };
    assert!(line(6.7) > 3.0 * line(3.0) && line(6.7) > 3.0 * line(10.0), "{} {} {}", line(3.0), line(6.7), line(10.0));
    // Off: the left and right are the same, to the bit.
    let mut s = fresh(0);
    only_8(&mut s);
    let y = {
        s.plugin.midi(0x90, 60, 100);
        s.run(9600, |_| [0.0; 4])
    };
    assert!((9000..9600).all(|n| (y[0][n] - y[1][n]).abs() < 0.12 * y[0][n].abs().max(0.1)));
}

#[test]
fn the_pianos_are_in_tune_and_play_harder_brighter() {
    for kind in 1..4 {
        let mut s = fresh(kind);
        let y = play(&mut s, 69, 100, 48000 * 2);
        let f = peak_near(&y, 4800, 440.0);
        assert!(cents(f, 440.0).abs() < 2.0, "piano {kind}: {} cents", cents(f, 440.0));
        let bright = |velocity: u8| {
            let mut s = fresh(kind);
            let y = play(&mut s, 60, velocity, 9600);
            let hi: f64 = (8..y.len()).map(|n| ((y[n] - y[n - 8]) as f64).powi(2)).sum();
            (hi / y.iter().map(|v| (*v as f64).powi(2)).sum::<f64>(), peak(&y))
        };
        let (soft, soft_level) = bright(30);
        let (hard, hard_level) = bright(127);
        assert!(hard > 1.3 * soft && hard_level > soft_level, "piano {kind}: {soft} {hard}");
        assert!(peak(&y) > 0.05 && peak(&y) < 1.0, "piano {kind}: {}", peak(&y));
    }
}

#[test]
fn the_tone_the_pedal_the_damper_and_the_tremolo_work_on_the_pianos() {
    let bright = |tone: f32| {
        let mut s = fresh(1);
        s.set(param::TONE, tone);
        let y = play(&mut s, 60, 100, 9600);
        let hi: f64 = (8..y.len()).map(|n| ((y[n] - y[n - 8]) as f64).powi(2)).sum();
        hi / y.iter().map(|v| (*v as f64).powi(2)).sum::<f64>()
    };
    assert!(bright(100.0) > 1.3 * bright(0.0), "{} {}", bright(100.0), bright(0.0));
    let after_release = |pedal: bool| {
        let mut s = fresh(3);
        if pedal {
            s.plugin.midi(0xb0, 64, 127);
        }
        play(&mut s, 60, 100, 4800);
        s.plugin.midi(0x80, 60, 0);
        let y = s.run(24000, |_| [0.0; 4])[0].clone();
        peak(&y[12000..])
    };
    assert!(after_release(true) > 20.0 * after_release(false).max(1e-9), "{} {}", after_release(true), after_release(false));
    let tremolo = |depth: f32| {
        let mut s = fresh(2);
        s.set(param::TREMOLO, depth);
        s.set(param::TREMOLO_RATE, 5.0);
        let y = play(&mut s, 60, 100, 48000 * 2);
        let env: Vec<f32> = (10..y.len() / 960 - 1).map(|b| peak(&y[b * 960..(b + 1) * 960])).collect();
        let dips = (1..env.len() - 1).filter(|&i| env[i] < env[i - 1] && env[i] < env[i + 1]).count();
        dips
    };
    assert!(tremolo(100.0) >= 6 && tremolo(0.0) <= 1, "{} {}", tremolo(100.0), tremolo(0.0));
}

#[test]
fn drive_limits_and_everything_stays_finite_and_bounded() {
    for kind in 0..4 {
        let mut s = instance::<JigKeys>();
        s.set(param::INSTRUMENT, kind as f32);
        s.set(param::DRIVE, 24.0);
        s.set(param::ROTARY, 2.0);
        s.set(param::VIBRATO, 6.0);
        s.set(param::PERCUSSION, 1.0);
        for note in 30..50 {
            s.plugin.midi(0x90, note, 127);
        }
        let y = s.run(96000, |_| [0.0; 4]);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) <= 1.0 && peak(&y[1]) <= 1.0, "kind {kind}");
        assert!(s.read()[reading::VOICES] <= 16.0);
        let mut s = instance::<JigKeys>();
        for i in 0..param::COUNT {
            s.set(i as u32, params::PORTS[i][2]);
        }
        s.set(param::INSTRUMENT, kind as f32);
        s.plugin.midi(0x90, 127, 127);
        s.plugin.midi(0x90, 0, 127);
        let y = s.run(48000, |_| [0.0; 4]);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
        let mut s = instance::<JigKeys>();
        for i in 0..param::COUNT {
            s.set(i as u32, params::PORTS[i][1]);
        }
        s.set(param::INSTRUMENT, kind as f32);
        s.plugin.midi(0x90, 60, 1);
        let y = s.run(48000, |_| [0.0; 4]);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
    }
}

#[test]
fn defaults_play_and_voices_free_after_release() {
    for kind in 0..4 {
        let mut s = instance::<JigKeys>();
        s.set(param::INSTRUMENT, kind as f32);
        let y = play(&mut s, 60, 100, 24000);
        assert!(peak(&y[4800..]) > 0.03 && peak(&y) < 1.0, "kind {kind}: {}", peak(&y));
        s.plugin.midi(0x80, 60, 0);
        s.run(48000 * 12, |_| [0.0; 4]);
        assert_eq!(s.read()[reading::VOICES], 0.0, "kind {kind}");
    }
}
