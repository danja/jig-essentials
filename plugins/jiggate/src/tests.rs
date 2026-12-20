// plugins/jiggate/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigGate>> {
    instance::<JigGate>()
}

fn ms(t: f32) -> usize {
    (t * 0.001 * RATE) as usize
}

/// Gain in dB of the output against a constant input, per sample.
fn trace(s: &mut Instance<JigGate>, parts: &[(usize, f32)]) -> Vec<f32> {
    let mut out = Vec::new();
    for &(frames, amp) in parts {
        let y = s.run(frames, |_| [amp, amp, 0.0, 0.0]);
        out.extend(y[0].iter().map(|&v| db(v.abs().max(1.0e-9) / amp)));
    }
    out
}

#[test]
fn range_zero_is_transparent_at_any_threshold() {
    let mut s = fresh();
    s.set(param::RANGE, 0.0);
    s.set(param::THRESHOLD, -10.0);
    let (x, z) = (noise(1), noise(2));
    let y = s.run(8192, |n| [x(n) * 0.01, z(n) * 0.01, 0.0, 0.0]);
    assert!((0..8192).all(|n| y[0][n] == x(n) * 0.01 && y[1][n] == z(n) * 0.01));
}

#[test]
fn a_burst_above_the_threshold_opens_and_one_below_closes_to_range() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -30.0);
    s.set(param::RANGE, 40.0);
    // 10 dB above: -20 dB DC.
    let open = trace(&mut s, &[(9600, 0.1)]);
    assert!(open[9599].abs() < 0.01, "{}", open[9599]);
    // Then 10 dB below the closing point.
    let t = trace(&mut s, &[(48000, 0.01)]);
    assert!((t[47999] + 40.0).abs() < 0.2, "{}", t[47999]);
    // Closed within hold plus release, to within a decade of time constants: the
    // gain is at 63% of the way at hold + release (+/- 10%).
    let at = t[ms(50.0 + 150.0)];
    assert!((at / -40.0 - 0.632).abs() < 0.12, "{at}");
}

#[test]
fn it_does_not_chatter_inside_the_hysteresis_band() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -30.0);
    s.set(param::HYSTERESIS, 10.0);
    s.set(param::HOLD, 0.0);
    s.set(param::RELEASE, 5.0);
    trace(&mut s, &[(9600, 0.1)]);
    // Alternating between 2 and 8 dB under the threshold (inside a 10 dB band): a
    // slow square wave of level that would chatter a gate with none.
    let y = s.run(48000, |n| {
        let a = if (n / 480) % 2 == 0 { 10f32.powf(-32.0 / 20.0) } else { 10f32.powf(-38.0 / 20.0) };
        [a, a, 0.0, 0.0]
    });
    // Level at the rms detector is within the band all along: it stays open.
    assert!(y[0][24000..].iter().all(|v| *v > 0.01), "the gate closed");
}

#[test]
fn lookahead_opens_before_the_burst_and_reports_its_latency() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -30.0);
    s.set(param::ATTACK, 0.01);
    s.set(param::LOOKAHEAD, 10.0);
    s.run(24000, |_| [0.0; 4]);
    assert_eq!(s.plugin.latency() as usize, ms(10.0));
    let x = sine(0.5, 1000.0);
    let y = s.run(9600, |n| if n >= 100 { [x(n - 100), x(n - 100), 0.0, 0.0] } else { [0.0; 4] });
    // The burst starts at 100 and arrives at the output 480 frames later, fully open.
    let start = 100 + ms(10.0);
    let peak = peak(&y[0][start..start + 96]);
    assert!(peak > 0.45, "{peak}");
}

#[test]
fn an_external_key_gates_the_input() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -30.0);
    s.set(param::RANGE, 40.0);
    s.plugin.set_key_connected(true);
    let shut = trace(&mut s, &[(24000, 0.5)]);
    // The loud main input is gated shut by a silent key.
    assert!(shut[23999] < -30.0, "{}", shut[23999]);
    let y = s.run(24000, |_| [0.5, 0.5, 0.5, 0.5]);
    assert!(db(y[0][23999] / 0.5).abs() < 0.1);
}

#[test]
fn an_expander_lowers_by_its_ratio_down_to_range() {
    for (mode, ratio) in [(1.0, 2.0), (2.0, 4.0)] {
        let mut s = fresh();
        s.set(param::MODE, mode);
        s.set(param::THRESHOLD, -30.0);
        s.set(param::RANGE, 60.0);
        // RMS 20 dB under: DC at -50 dB. Gain = -(20 * (ratio - 1)).
        let t = trace(&mut s, &[(48000, 10f32.powf(-50.0 / 20.0))]);
        let want = -20.0 * (ratio - 1.0);
        assert!((t[47999] - want).abs() < 0.3, "ratio {ratio}: {} against {want}", t[47999]);
    }
    let mut s = fresh();
    s.set(param::MODE, 2.0);
    s.set(param::THRESHOLD, -30.0);
    s.set(param::RANGE, 10.0);
    let t = trace(&mut s, &[(48000, 10f32.powf(-60.0 / 20.0))]);
    assert!((t[47999] + 10.0).abs() < 0.3, "{}", t[47999]);
}

#[test]
fn key_listen_plays_the_filtered_key() {
    let mut s = fresh();
    s.set(param::KEY_HPF, 2000.0);
    s.set(param::KEY_LISTEN, 1.0);
    let (lo, hi) = (sine(0.5, 100.0), sine(0.5, 8000.0));
    let low = s.run(48000, |n| [lo(n), lo(n), 0.0, 0.0]);
    let high = s.run(48000, |n| [hi(n), hi(n), 0.0, 0.0]);
    assert!(amplitude(&low[0], 24000, 100.0) < 0.5 * 0.01, "{}", amplitude(&low[0], 24000, 100.0));
    assert!(amplitude(&high[0], 24000, 8000.0) > 0.45);
}

#[test]
fn the_key_filter_stops_bass_opening_the_gate() {
    let opened = |hpf: f32| {
        let mut s = fresh();
        s.set(param::THRESHOLD, -30.0);
        s.set(param::KEY_HPF, hpf);
        let x = sine(0.2, 50.0);
        let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
        amplitude(&y[0], 24000, 50.0) / 0.2
    };
    assert!(opened(20.0) > 0.9);
    assert!(opened(2000.0) < 0.1);
}

#[test]
fn bad_input_is_silence_and_block_size_does_not_matter() {
    let mut s = fresh();
    s.run(480, |n| if n % 5 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.3, 0.3, 0.0, 0.0] });
    let y = s.run(4800, |_| [0.3, 0.3, 0.0, 0.0]);
    assert!(y[0].iter().all(|v| v.is_finite()));
    let (x, z) = (noise(5), noise(6));
    let render = |chunks: &[usize]| {
        let mut s = fresh();
        s.set(param::THRESHOLD, -20.0);
        let mut out = Vec::new();
        let mut at = 0;
        for &c in chunks.iter().cycle() {
            if at >= 4000 {
                break;
            }
            let y = s.run(c, |k| [x(at + k) * 0.2, z(at + k) * 0.2, 0.0, 0.0]);
            out.extend_from_slice(&y[0]);
            at += c;
        }
        out
    };
    let (a, b) = (render(&[128]), render(&[1, 37, 100, 7]));
    let n = a.len().min(b.len());
    assert_eq!(a[..n], b[..n]);
}

#[test]
fn it_reports_the_key_and_the_reduction() {
    let mut s = fresh();
    s.set(param::THRESHOLD, -20.0);
    let x = sine(0.01, 1000.0);
    s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
    let r = s.read().to_vec();
    assert!((r[reading::KEY_LEVEL] - 0.01).abs() < 0.001);
    assert!(r[reading::REDUCTION] < -30.0);
}
