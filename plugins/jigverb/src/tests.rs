// plugins/jigverb/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigVerb>> {
    let mut s = instance::<JigVerb>();
    s.set(param::MIX, 100.0);
    s.set(param::PREDELAY, 0.0);
    s.set(param::LOW_CUT, 20.0);
    s.set(param::HIGH_CUT, 20000.0);
    s.set(param::MODULATION, 0.0);
    s.set(param::DAMPING, 0.0);
    s.set(param::EARLY_LATE, 100.0);
    s.run(4800, |_| [0.0; 4]);
    s
}

fn impulse(s: &mut Instance<JigVerb>, frames: usize) -> [Vec<f32>; 2] {
    s.run(frames, |n| if n == 0 { [1.0, 1.0, 0.0, 0.0] } else { [0.0; 4] })
}

/// RT60 from the Schroeder backward integral: the time it takes to fall from -5 to -35 dB, doubled.
fn rt60(y: &[f32]) -> f32 {
    let mut energy = vec![0.0f64; y.len()];
    let mut sum = 0.0;
    for n in (0..y.len()).rev() {
        sum += (y[n] as f64).powi(2);
        energy[n] = sum;
    }
    let db = |n: usize| 10.0 * (energy[n] / energy[0]).log10();
    let at = |target: f64| (0..y.len()).find(|&n| db(n) < target).unwrap() as f32;
    2.0 * (at(-35.0) - at(-5.0)) / RATE
}

#[test]
fn mix_zero_is_the_input_exactly() {
    let mut s = fresh();
    s.set(param::MIX, 0.0);
    let (x, z) = (noise(1), noise(2));
    s.run(48000, |n| [x(n), z(n), 0.0, 0.0]);
    let y = s.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
    assert!((0..4096).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
}

#[test]
fn the_decay_time_is_the_setting() {
    for (decay, frames) in [(0.5, 48000), (2.0, 4 * 48000), (8.0, 10 * 48000)] {
        let mut s = fresh();
        s.set(param::DECAY, decay);
        let y = impulse(&mut s, frames);
        let t = rt60(&y[0]);
        assert!((t / decay - 1.0).abs() < 0.15, "decay {decay}: measured {t}");
    }
}

#[test]
fn damping_makes_the_highs_die_faster() {
    let tail = |damping: f32| {
        let mut s = fresh();
        s.set(param::DECAY, 3.0);
        s.set(param::DAMPING, damping);
        let x = sine(0.3, 8000.0);
        let y = s.run(4 * 48000, |n| if n < 2400 { [x(n), x(n), 0.0, 0.0] } else { [0.0; 4] });
        rms(&y[0][2 * 48000..3 * 48000])
    };
    assert!(tail(80.0) < 0.2 * tail(0.0), "{} {}", tail(80.0), tail(0.0));
}

#[test]
fn the_two_channels_are_decorrelated() {
    let mut s = fresh();
    s.set(param::DECAY, 1.5);
    let y = impulse(&mut s, 3 * 48000);
    let (mut lr, mut ll, mut rr) = (0.0f64, 0.0f64, 0.0f64);
    for n in 0..y[0].len() {
        let (l, r) = (y[0][n] as f64, y[1][n] as f64);
        lr += l * r;
        ll += l * l;
        rr += r * r;
    }
    assert!((lr / (ll * rr).sqrt()).abs() < 0.3, "{}", lr / (ll * rr).sqrt());
    // And width 0 makes it mono.
    let mut s = fresh();
    s.set(param::WIDTH, 0.0);
    s.run(48000, |_| [0.0; 4]);
    let y = impulse(&mut s, 24000);
    assert!(y[0].iter().zip(&y[1]).all(|(a, b)| (a - b).abs() < 1.0e-6));
}

#[test]
fn freeze_holds_the_tail() {
    let mut s = fresh();
    s.set(param::DECAY, 1.0);
    s.set(param::DAMPING, 40.0);
    let x = noise(3);
    s.run(24000, |n| [x(n) * 0.5, x(n) * 0.5, 0.0, 0.0]);
    s.set(param::FREEZE, 1.0);
    s.run(24000, |_| [0.0; 4]);
    let a = s.run(24000, |_| [0.0; 4]);
    let b = s.run(24000 * 8, |_| [0.0; 4]);
    let (a, b) = (rms(&a[0]), rms(&b[0][24000 * 7..]));
    assert!(a > 0.001, "{a}");
    assert!((20.0 * (b / a).log10()).abs() < 1.5, "{a} {b}");
}

#[test]
fn silence_comes_back_as_silence() {
    let mut s = fresh();
    s.set(param::DECAY, 0.5);
    s.set(param::MODULATION, 60.0);
    let x = noise(4);
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    let y = s.run(48000 * 6, |_| [0.0; 4]);
    assert!(peak(&y[0][48000 * 5..]) < 1.0e-6, "{}", peak(&y[0][48000 * 5..]));
}

#[test]
fn pre_delay_holds_back_the_reverb_and_early_reflections_come_first() {
    let first = |pre: f32, el: f32| {
        let mut s = fresh();
        s.set(param::PREDELAY, pre);
        s.set(param::EARLY_LATE, el);
        s.run(4800, |_| [0.0; 4]);
        let y = impulse(&mut s, 12000);
        (0..12000).find(|&n| y[0][n].abs() > 0.001 || y[1][n].abs() > 0.001).unwrap()
    };
    assert!(first(40.0, 100.0) > first(0.0, 100.0) + 1800);
    // Early reflections arrive before the late field's first line.
    assert!(first(0.0, 0.0) < first(0.0, 100.0));
}

#[test]
fn it_stays_bounded_and_the_block_size_does_not_matter() {
    let mut s = fresh();
    s.set(param::DECAY, 30.0);
    s.set(param::SIZE, 100.0);
    s.set(param::CHARACTER, 1.0);
    let y = s.run(48000 * 4, |n| if n % 4800 < 2400 { [0.9, -0.9, 0.0, 0.0] } else { [0.0; 4] });
    assert!(y[0].iter().all(|v| v.is_finite()) && peak(&y[0]) < 8.0, "{}", peak(&y[0]));
    let (x, z) = (noise(5), noise(6));
    let render = |chunks: &[usize]| {
        let mut s = fresh();
        s.set(param::MODULATION, 50.0);
        s.set(param::CHARACTER, 2.0);
        let (mut out, mut at) = (Vec::new(), 0);
        for &c in chunks.iter().cycle() {
            if at >= 8000 {
                break;
            }
            out.extend_from_slice(&s.run(c, |k| [x(at + k) * 0.2, z(at + k) * 0.2, 0.0, 0.0])[1]);
            at += c;
        }
        out
    };
    let (a, b) = (render(&[128]), render(&[1, 37, 100, 7]));
    let n = a.len().min(b.len());
    assert_eq!(a[..n], b[..n]);
    // Non-finite input is silence.
    let mut s = fresh();
    let y = s.run(480, |n| if n % 5 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.3, 0.3, 0.0, 0.0] });
    assert!(y[0].iter().all(|v| v.is_finite()));
}

/// What is left in the tail at `hz`, from a second to two seconds after a burst at 440 Hz.
fn after_a_burst(shimmer: f32, hz: f32) -> f32 {
    let mut s = fresh();
    s.set(param::DECAY, 4.0);
    s.set(param::SHIMMER, shimmer);
    s.run(9600, |_| [0.0; 4]);
    let x = sine(0.3, 440.0);
    let y = s.run(3 * 48000, |n| if n < 48000 { [x(n), x(n), 0.0, 0.0] } else { [0.0; 4] });
    // The shifter's splices spread a tone, so look at the band about it.
    (-20..=20).map(|k| amplitude(&y[0][2 * 48000..], 0, hz + k as f32 * 2.0).powi(2)).sum::<f32>().sqrt()
}

#[test]
fn shimmer_adds_the_octaves_above() {
    for octave in [880.0, 1760.0] {
        let (off, on) = (after_a_burst(0.0, octave), after_a_burst(100.0, octave));
        assert!(db(on / off) > 20.0, "{octave} Hz: {off} without, {on} with");
    }
}

#[test]
fn shimmer_stays_bounded_and_a_frozen_tail_does_not_take_it() {
    // The first is the smallest space with the longest decay, whose loop has the least to spare:
    // unfiltered, 16 kHz folded onto itself there and ran away within ten seconds.
    for (character, size) in [(0.0, 0.0), (1.0, 100.0), (2.0, 30.0)] {
        let mut s = fresh();
        s.set(param::CHARACTER, character);
        s.set(param::SIZE, size);
        s.set(param::DECAY, 30.0);
        s.set(param::SHIMMER, 100.0);
        let x = noise(7);
        let y = s.run(16 * 48000, |n| [0.5 * x(n), 0.5 * x(n), 0.0, 0.0]);
        let level = rms(&y[0][15 * 48000..]);
        assert!(level < 2.0, "character {character}: {level}");
        // And it dies when the input stops. Each octave feeds the next, so the loss starts slowly
        // and gathers pace; a loop that fed itself would not.
        let y = s.run(24 * 48000, |_| [0.0; 4]);
        let second = |n: usize| rms(&y[0][(n - 1) * 48000..n * 48000]);
        let (early, late) = (db(second(12) / second(4)), db(second(24) / second(16)));
        assert!(late < -8.0 && early < 0.0, "character {character}: {early} dB then {late} dB in eight seconds");
    }
    let mut s = fresh();
    s.set(param::SHIMMER, 100.0);
    let x = noise(3);
    s.run(48000, |n| [x(n) * 0.5, x(n) * 0.5, 0.0, 0.0]);
    s.set(param::FREEZE, 1.0);
    s.run(24000, |_| [0.0; 4]);
    let a = s.run(24000, |_| [0.0; 4]);
    let b = s.run(24000 * 8, |_| [0.0; 4]);
    assert!(db(rms(&b[0][24000 * 7..]) / rms(&a[0])).abs() < 1.5);
}

#[test]
fn shimmer_dies_away_and_leaves_nothing_behind_when_turned_off() {
    let mut s = fresh();
    s.set(param::DECAY, 0.5);
    s.set(param::SHIMMER, 100.0);
    let x = noise(4);
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    let y = s.run(48000 * 12, |_| [0.0; 4]);
    assert!(peak(&y[0][48000 * 11..]) < 1.0e-6, "{}", peak(&y[0][48000 * 11..]));
    // Off while sounding, silence, then on again: nothing old comes out.
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    s.set(param::SHIMMER, 0.0);
    s.run(48000 * 6, |_| [0.0; 4]);
    s.set(param::SHIMMER, 100.0);
    let y = s.run(48000, |_| [0.0; 4]);
    assert!(peak(&y[0]) < 1.0e-5, "{}", peak(&y[0]));
}
