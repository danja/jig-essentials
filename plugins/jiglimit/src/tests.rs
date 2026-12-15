// plugins/jiglimit/src/tests.rs

use super::*;

const RATE: f32 = 48000.0;

fn fresh() -> Box<State> {
    let mut s = Box::new(State::new());
    s.init(RATE);
    s
}

/// Run `seconds` of a stereo signal through, returning both output channels.
fn run(s: &mut State, frames: usize, f: impl Fn(usize) -> (f32, f32)) -> [Vec<f32>; 2] {
    let mut out = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
    let mut n = 0;
    while n < frames {
        let block = MAX_FRAMES.min(frames - n);
        for k in 0..block {
            let (l, r) = f(n + k);
            s.input[0][k] = l;
            s.input[1][k] = r;
        }
        s.process(block);
        for c in 0..CHANNELS {
            out[c].extend_from_slice(&s.output[c][..block]);
        }
        n += block;
    }
    out
}

fn noise(seed: u32) -> impl Fn(usize) -> f32 {
    move |n| {
        let mut x = seed ^ (n as u32).wrapping_mul(2654435761);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn sine(amp: f32, hz: f32) -> impl Fn(usize) -> f32 {
    move |n| amp * (2.0 * core::f32::consts::PI * hz * n as f32 / RATE).sin()
}

/// True peak of `y` from sample `from` on. The meter runs over all of `y`: a
/// meter started part way through sees a step from silence, and its own
/// ringing on that step reads as a peak that is not in the signal.
fn true_peak_db(y: &[f32], from: usize) -> f32 {
    let mut tp = TruePeak::new();
    let mut peak = 0.0f32;
    for (n, &v) in y.iter().enumerate() {
        let p = tp.process(v);
        if n >= from {
            peak = peak.max(p);
        }
    }
    20.0 * peak.log10()
}

#[test]
fn below_the_ceiling_it_is_a_pure_delay_of_the_reported_latency() {
    let mut s = fresh();
    s.set_param(param::CEILING, 0.0);
    let latency = s.latency() as usize;
    assert_eq!(latency, (0.002 * RATE) as usize - 1 + DETECTOR_DELAY + CLIP_WORST);
    let tone = sine(0.5, 440.0);
    let out = run(&mut s, 4800, |n| (tone(n), -tone(n)));
    for n in latency..4800 {
        assert_eq!(out[0][n], tone(n - latency), "bit-exact at {n}");
        assert_eq!(out[1][n], -tone(n - latency));
    }
    assert!(out[0][..latency].iter().all(|&v| v == 0.0));
}

#[test]
fn loud_noise_stays_under_the_ceiling() {
    for (ceiling, drive, lookahead, release) in [(-1.0, 12.0, 2.0, 100.0), (-6.0, 24.0, 1.0, 5.0), (0.0, 6.0, 10.0, 1000.0)] {
        let mut s = fresh();
        s.set_param(param::CEILING, ceiling);
        s.set_param(param::DRIVE, drive);
        s.set_param(param::LOOKAHEAD, lookahead);
        s.set_param(param::RELEASE, release);
        let (a, b) = (noise(1), noise(2));
        let out = run(&mut s, 48000, |n| (a(n) * 0.7, b(n) * 0.7));
        let ceiling_gain = db_to_gain(ceiling);
        for c in 0..CHANNELS {
            // Sample peaks are held exactly by the final clamp, once the
            // ceiling has glided from the default: a one-pole of 20 ms needs
            // about 13 time constants to come within 1e-6 of a 5 dB step.
            assert!(out[c][24000..].iter().all(|v| v.abs() <= ceiling_gain), "{ceiling} sample peak");
            // True peak: the detector here and the meter measuring it are the
            // same design, so this checks the gain path, not the detector.
            let tp = true_peak_db(&out[c], 24000);
            assert!(tp <= ceiling + 0.05, "ceiling {ceiling}, drive {drive}: true peak {tp}");
        }
    }
}

#[test]
fn a_full_scale_tone_at_a_quarter_rate_is_held_by_its_true_peak() {
    // Every sample at -3 dB, the waveform at 0 dB: a sample-peak limiter
    // with a -1 dB ceiling does nothing; a true-peak one must reduce it.
    let mut s = fresh();
    s.set_param(param::CEILING, -1.0);
    let out = run(&mut s, 48000, |n| {
        let v = (core::f32::consts::FRAC_PI_2 * n as f32 + core::f32::consts::FRAC_PI_4).sin();
        (v, v)
    });
    let tp = true_peak_db(&out[0], 4800);
    assert!(tp <= -1.0 + 0.05 && tp > -1.5, "{tp}");
}

#[test]
fn link_shares_the_reduction_and_unlinked_leaves_the_quiet_channel() {
    for (link, quiet_untouched) in [(0.0, true), (100.0, false)] {
        let mut s = fresh();
        s.set_param(param::LINK, link);
        let (loud, quiet) = (sine(1.0, 200.0), sine(0.1, 300.0));
        let latency = s.latency() as usize;
        let out = run(&mut s, 9600, |n| (2.0 * loud(n), quiet(n)));
        let untouched = (latency..9600).all(|n| out[1][n] == quiet(n - latency));
        assert_eq!(untouched, quiet_untouched, "link {link}");
    }
}

#[test]
fn clipper_and_oversampling_report_their_latency_and_stay_under_the_ceiling() {
    for mode in [1.0, 2.0] {
        for os in [0.0, 1.0, 2.0] {
            let mut s = fresh();
            s.set_param(param::CLIP_MODE, mode);
            s.set_param(param::OVERSAMPLING, os);
            s.set_param(param::DRIVE, 18.0);
            let latency = s.latency() as usize;
            // A quiet click locates the delay: below the clipper's knee it is linear.
            let impulse = |n: usize| if n == 1000 { 0.01 } else { 0.0 };
            let out = run(&mut s, 3000, |n| (impulse(n), impulse(n)));
            let at = (0..3000).max_by(|&a, &b| out[0][a].abs().total_cmp(&out[0][b].abs())).unwrap();
            assert!((at as i64 - (1000 + latency) as i64).abs() <= 1, "mode {mode} os {os}: at {at}, latency {latency}");

            let (a, b) = (noise(3), noise(4));
            let out = run(&mut s, 24000, |n| (a(n), b(n)));
            let tp = true_peak_db(&out[0], 4800);
            assert!(tp <= -1.0 + 0.05, "mode {mode} os {os}: {tp}");
        }
    }
}

#[test]
fn only_lookahead_moves_the_latency() {
    let mut s = fresh();
    let base = s.latency();
    for (index, value) in [(param::DRIVE, 12.0), (param::CEILING, -3.0), (param::OVERSAMPLING, 2.0),
        (param::CLIP_MODE, 1.0), (param::OVERSAMPLING, 0.0), (param::CLIP_MODE, 2.0), (param::DITHER, 2.0)] {
        s.set_param(index, value);
        assert_eq!(s.latency(), base, "param {index} = {value}");
    }
    s.set_param(param::LOOKAHEAD, 10.0);
    assert_eq!(s.latency() as usize, 479 + DETECTOR_DELAY + CLIP_WORST);
}

#[test]
fn the_padding_covers_the_slowest_clipper() {
    let mut s = fresh();
    let mut worst = 0;
    for mode in [1.0, 2.0] {
        for os in [0.0, 1.0, 2.0] {
            s.set_param(param::CLIP_MODE, mode);
            s.set_param(param::OVERSAMPLING, os);
            worst = worst.max(s.clip_latency());
        }
    }
    assert_eq!(worst, CLIP_WORST);
    assert!(CLIP_WORST < PAD_CAP);
}

#[test]
fn dither_lands_on_the_grid() {
    let mut s = fresh();
    s.set_param(param::DITHER, 2.0);
    s.set_param(param::NOISE_SHAPING, 1.0);
    let tone = sine(0.3, 1000.0);
    let out = run(&mut s, 4800, |n| (tone(n), tone(n)));
    for v in &out[0] {
        let q = *v as f64 * 32768.0;
        assert_eq!(q, q.round());
    }
}

#[test]
fn silence_and_extremes_stay_finite() {
    let mut s = fresh();
    s.set_param(param::DRIVE, 24.0);
    s.set_param(param::CEILING, -12.0);
    s.set_param(param::RELEASE, 1.0);
    s.set_param(param::LOOKAHEAD, 1.0);
    s.set_param(param::CLIP_MODE, 2.0);
    s.set_param(param::OVERSAMPLING, 2.0);
    let square = |n: usize| if (n / 7) % 2 == 0 { 1.0 } else { -1.0 };
    let out = run(&mut s, 48000, |n| if n < 24000 { (square(n), -square(n)) } else { (0.0, 0.0) });
    for c in 0..CHANNELS {
        assert!(out[c].iter().all(|v| v.is_finite()));
        assert!(out[c][16000..].iter().all(|v| v.abs() <= db_to_gain(-12.0) * (1.0 + 1.0e-5)));
        assert!(out[c][47000..].iter().all(|&v| v.abs() < 1.0e-6), "silence after silence");
    }
}

#[test]
fn readings_report_the_reduction() {
    let mut s = fresh();
    s.set_param(param::DRIVE, 12.0);
    let tone = sine(0.5, 1000.0);
    run(&mut s, 48000, |n| (tone(n), tone(n)));
    s.take_readings();
    let r = s.readings;
    // 0.5 driven by 12 dB is about +6 dB; held to -1 dB is about 7 dB of reduction.
    let gr = 20.0 * r[reading::GAIN_LEFT].log10();
    assert!((gr + 7.0).abs() < 0.5, "{gr}");
    assert!((r[reading::INPUT_PEAK] - 0.5).abs() < 0.01);
    assert!(20.0 * r[reading::OUTPUT_TRUE_PEAK].log10() <= -0.8);
    assert!(r[reading::SHORT_TERM].is_infinite(), "short-term needs 3 s");
    assert!(r[reading::MOMENTARY] > -10.0);
}


