// plugins/jigtapestop/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigTapeStop>> {
    instance::<JigTapeStop>()
}

fn frequency(y: &[f32]) -> f64 {
    let crossings: Vec<usize> = (1..y.len()).filter(|&n| y[n - 1] < 0.0 && y[n] >= 0.0).collect();
    let at = |n: usize| n as f64 - 1.0 + (0.0 - y[n - 1] as f64) / (y[n] as f64 - y[n - 1] as f64);
    (crossings.len() - 1) as f64 / (at(*crossings.last().unwrap()) - at(crossings[0])) * RATE as f64
}

#[test]
fn idle_it_is_the_input_bit_for_bit() {
    let mut s = fresh();
    let x = noise(1);
    let y = s.run(10000, |n| [x(n), x(n + 5), 0.0, 0.0]);
    assert!((0..10000).all(|n| y[0][n] == x(n) && y[1][n] == x(n + 5)));
    assert_eq!(s.plugin.latency(), 0);
}

#[test]
fn the_speed_follows_the_curve_and_reaches_zero_on_time() {
    for (ms, curve) in [(800.0f32, 1.5f32), (200.0, 1.0), (1000.0, 3.0)] {
        let mut s = fresh();
        s.set(param::STOP_TIME, ms);
        s.set(param::CURVE, curve);
        s.set(param::STOP, 1.0);
        let total = (ms * 0.001 * RATE) as usize;
        let mut done = 0;
        for quarter in [0.25f32, 0.5, 0.75] {
            let to = (total as f32 * quarter) as usize / 128 * 128;
            s.run(to - done, |_| [0.3, 0.3, 0.0, 0.0]);
            done = to;
            let want = (1.0 - done as f32 / total as f32).powf(curve) * 100.0;
            let got = s.read()[reading::SPEED];
            assert!((got - want).abs() < 1.0 + 0.01 * want, "{ms} ms c{curve} at {quarter}: {got} vs {want}");
        }
        s.run(total + 256 - done, |_| [0.3, 0.3, 0.0, 0.0]);
        assert_eq!(s.read()[reading::SPEED], 0.0);
        // At a standstill it is silent, not a held sample.
        let y = s.run(2000, |_| [0.3, 0.3, 0.0, 0.0]);
        assert!(peak(&y[0]) < 1.0e-6);
    }
}

#[test]
fn half_speed_is_an_octave_down() {
    let mut s = fresh();
    s.set(param::STOP_TIME, 4000.0);
    s.set(param::CURVE, 1.0);
    s.set(param::STOP, 1.0);
    let x = sine(0.5, 1000.0);
    let y = s.run(2 * 48000 + 2400, |n| [x(n), x(n), 0.0, 0.0]);
    let hz = frequency(&y[0][2 * 48000 - 2400..2 * 48000 + 2400]);
    assert!((1200.0 * (hz / 500.0).log2()).abs() < 5.0, "{hz}");
}

#[test]
fn it_spins_up_and_rejoins_the_live_signal_exactly() {
    let mut s = fresh();
    s.set(param::STOP_TIME, 100.0);
    s.set(param::START_TIME, 200.0);
    s.set(param::STOP, 1.0);
    let x = noise(3);
    s.run(24000, |n| [x(n), x(n), 0.0, 0.0]);
    s.set(param::STOP, 0.0);
    // 200 ms to spin up, 20 ms to rejoin.
    s.run(12000, |n| [x(24000 + n), x(24000 + n), 0.0, 0.0]);
    let y = s.run(4000, |n| [x(36000 + n), x(36000 + n), 0.0, 0.0]);
    assert!((0..4000).all(|n| y[0][n] == x(36000 + n)));
    assert_eq!(s.read()[reading::SPEED], 100.0);
}

#[test]
fn start_time_zero_cuts_straight_back_in() {
    let mut s = fresh();
    s.set(param::STOP_TIME, 100.0);
    s.set(param::START_TIME, 0.0);
    s.set(param::STOP, 1.0);
    let x = noise(2);
    s.run(12000, |n| [x(n), x(n), 0.0, 0.0]);
    s.set(param::STOP, 0.0);
    s.run(512, |n| [x(12000 + n), x(12000 + n), 0.0, 0.0]);
    let y = s.run(1000, |n| [x(12512 + n), x(12512 + n), 0.0, 0.0]);
    assert!((0..1000).all(|n| y[0][n] == x(12512 + n)));
}

#[test]
fn midi_and_transport_triggers() {
    let mut s = fresh();
    s.set(param::TRIGGER_SOURCE, 1.0);
    s.set(param::STOP_TIME, 100.0);
    s.run(1280, |_| [0.2, 0.2, 0.0, 0.0]);
    s.plugin.midi(0x90, 60, 100);
    s.plugin.midi(0x90, 64, 100);
    s.run(7680, |_| [0.2, 0.2, 0.0, 0.0]);
    assert_eq!(s.read()[reading::SPEED], 0.0);
    s.plugin.midi(0x80, 60, 0);
    s.run(1280, |_| [0.2, 0.2, 0.0, 0.0]);
    assert_eq!(s.read()[reading::SPEED], 0.0, "one note is still held");
    s.plugin.midi(0x80, 64, 0);
    s.run(48000, |_| [0.2, 0.2, 0.0, 0.0]);
    assert_eq!(s.read()[reading::SPEED], 100.0);

    // Transport: the same slowdown from the same frame, in any block size.
    let render = |block: usize| {
        let mut s = fresh();
        s.set(param::TRIGGER_SOURCE, 2.0);
        s.set(param::STOP_TIME, 400.0);
        s.plugin.set_transport(&Transport { playing: true, beat: 0.0, beats_per_frame: 0.0, beats_per_bar: 4.0 });
        let x = sine(0.4, 330.0);
        let mut out = Vec::new();
        let mut at = 0;
        while at < 19200 {
            if at == 3840 {
                s.plugin.set_transport(&Transport { playing: false, beat: 0.0, beats_per_frame: 0.0, beats_per_bar: 4.0 });
            }
            let size = block.min(19200 - at).min(if at < 3840 { 3840 - at } else { usize::MAX });
            out.extend_from_slice(&s.run(size, |k| [x(at + k), x(at + k), 0.0, 0.0])[0]);
            at += size;
        }
        out
    };
    assert_eq!(render(128), render(64));
    let y = render(128);
    assert!(y[3840..].iter().zip((3840..).map(|n| (0.4 * (2.0 * core::f32::consts::PI * 330.0 * n as f32 / RATE).sin()))).any(|(a, b)| (a - b).abs() > 0.01));
}

#[test]
fn changing_your_mind_is_smooth_and_extremes_are_finite() {
    let mut s = fresh();
    s.set(param::STOP_TIME, 400.0);
    s.set(param::START_TIME, 400.0);
    let x = sine(0.5, 220.0);
    let mut worst = 0.0f32;
    let mut last = 0.0f32;
    for round in 0..12 {
        s.set(param::STOP, (round % 2) as f32);
        let y = s.run(5000, |n| [x(round * 5000 + n), x(round * 5000 + n), 0.0, 0.0]);
        for v in &y[0] {
            worst = worst.max((v - last).abs());
            last = *v;
        }
    }
    assert!(worst < 0.1, "a step of {worst}");
    for (stop, curve, st) in [(1.0, 4.0, 20.0), (1.0, 0.5, 4000.0)] {
        let mut s = fresh();
        s.set(param::STOP, stop);
        s.set(param::CURVE, curve);
        s.set(param::STOP_TIME, st);
        let y = s.run(48000, |n| if n % 300 == 0 { [f32::NAN, 1.0, 0.0, 0.0] } else { [0.5, -0.5, 0.0, 0.0] });
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
    }
}
