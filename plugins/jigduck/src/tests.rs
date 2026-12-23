// plugins/jigduck/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;
/// 120 BPM: two beats a second.
const BPF: f64 = 2.0 / 48000.0;

fn fresh() -> Box<Instance<JigDuck>> {
    instance::<JigDuck>()
}

/// Render with a playing transport, in blocks of `block`, starting at `beat`,
/// of a constant 0.5 input. Returns gain in dB per frame.
fn gains(s: &mut Instance<JigDuck>, frames: usize, beat: f64, block: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < frames {
        let size = block.min(frames - at);
        s.plugin.set_transport(&Transport { playing: true, beat: beat + at as f64 * BPF, beats_per_frame: BPF, beats_per_bar: 4.0 });
        let y = s.run(size, |_| [0.5, 0.5, 0.0, 0.0]);
        out.extend(y[0].iter().map(|v| db(v / 0.5)));
        at += size;
    }
    out
}

fn ms(t: f32) -> usize {
    (t * 0.001 * RATE) as usize
}

#[test]
fn depth_zero_is_bit_transparent() {
    let mut s = fresh();
    s.set(param::DEPTH, 0.0);
    let (x, z) = (noise(1), noise(2));
    s.plugin.set_transport(&Transport { playing: true, beat: 0.0, beats_per_frame: BPF, beats_per_bar: 4.0 });
    let y = s.run(8192, |n| [x(n), z(n), 0.0, 0.0]);
    assert!((0..8192).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
}

#[test]
fn beat_dips_start_every_quarter_note_across_blocks_and_jumps() {
    for block in [128, 37, 1] {
        let mut s = fresh();
        let g = gains(&mut s, 24000 * 3 + 5000, 0.4, block);
        // Dips begin where the beat crosses a whole number: 0.6 beats in, then every beat.
        let starts: Vec<usize> = (1..g.len()).filter(|&n| g[n - 1] > -0.5 && g[n] <= -0.5).collect();
        let first = (0.6 / BPF) as usize;
        assert!(starts.len() >= 3, "{block}: {starts:?}");
        for (k, &at) in starts.iter().enumerate() {
            // The edge ease takes a moment to pass -0.5 dB: allow two milliseconds.
            let want = first + k * 24000;
            assert!((at as i64 - want as i64).abs() <= ms(2.0) as i64, "{block}: dip {k} at {at}, wanted {want}");
        }
    }
    // A jump of the transport: the dip is where the beat says, not where the last one was.
    let mut s = fresh();
    gains(&mut s, 5000, 0.1, 128);
    let g = gains(&mut s, 10000, 7.95, 128);
    let at = (1..g.len()).find(|&n| g[n] <= -0.5).unwrap();
    assert!((at as i64 - (0.05 / BPF) as i64).abs() <= ms(2.0) as i64, "{at}");
}

#[test]
fn the_gain_follows_the_drawn_shape() {
    for shape in 0..5 {
        for curve in [-60.0, 0.0, 80.0] {
            let mut s = fresh();
            s.set(param::SHAPE, shape as f32);
            s.set(param::CURVE, curve);
            s.set(param::LENGTH, 50.0);
            s.set(param::DEPTH, 12.0);
            let g = gains(&mut s, 24000, 0.0, 128);
            let length = 12000.0;
            let k = 4f32.powf(-curve / 100.0);
            for point in 1..20 {
                let p = point as f32 / 20.0;
                let at = (p * length) as usize;
                // The gate's edges and everything's start ease over 1.5 ms: stay clear of them.
                if at < ms(3.0) || (length as usize - at) < ms(3.0) {
                    continue;
                }
                let want = -12.0 * shape_at(shape, at as f32 / length, k);
                assert!((g[at] - want).abs() < 0.1, "shape {shape} curve {curve} at {p}: {} against {want}", g[at]);
            }
            // After the dip the volume is back.
            assert!(g[13000].abs() < 1.0e-3, "{}", g[13000]);
        }
    }
}

#[test]
fn nothing_ducks_while_stopped() {
    let mut s = fresh();
    s.plugin.set_transport(&Transport { playing: false, beat: 0.0, beats_per_frame: BPF, beats_per_bar: 4.0 });
    let y = s.run(24000, |_| [0.5, 0.5, 0.0, 0.0]);
    assert!(y[0].iter().all(|&v| v == 0.5));
}

#[test]
fn a_kick_on_the_sidechain_starts_a_dip_within_a_millisecond() {
    let mut s = fresh();
    s.set(param::TRIGGER_SOURCE, 1.0);
    s.set(param::SENSITIVITY, -24.0);
    s.plugin.set_key_connected(true);
    s.run(4800, |_| [0.5, 0.5, 0.0, 0.0]);
    let kick = sine(1.0, 60.0);
    let y = s.run(24000, |n| [0.5, 0.5, if n >= 1000 { kick(n - 1000) } else { 0.0 }, 0.0]);
    let g: Vec<f32> = y[0].iter().map(|v| db(v / 0.5)).collect();
    // The kick's first loud sample is a few frames in: a 60 Hz sine reaches -24 dB after ~0.9 ms.
    let at = (0..g.len()).find(|&n| g[n] < -1.0).unwrap();
    assert!(at >= 1000 && at < 1000 + ms(1.0) + ms(2.0), "{at}");
    // A key that stays loud does not start a second dip until it has fallen away.
    assert!(g[12000 + 2000..].iter().all(|&v| v > -0.5));
}

#[test]
fn a_note_on_starts_a_dip_at_the_start_of_the_next_block() {
    for block in [128, 37] {
        let mut s = fresh();
        s.set(param::TRIGGER_SOURCE, 2.0);
        s.run(4800, |_| [0.5, 0.5, 0.0, 0.0]);
        s.plugin.midi(0x90, 36, 100);
        let y = s.run(block, |_| [0.5, 0.5, 0.0, 0.0]);
        let g = db(y[0][block - 1] / 0.5);
        assert!(g < -3.0, "{block}: {g}");
        // Note-offs and zero-velocity notes do nothing.
        let mut t = fresh();
        t.set(param::TRIGGER_SOURCE, 2.0);
        t.plugin.midi(0x80, 36, 0);
        t.plugin.midi(0x90, 36, 0);
        assert!(t.run(block, |_| [0.5, 0.5, 0.0, 0.0])[0].iter().all(|&v| v == 0.5));
    }
}

#[test]
fn a_later_offset_delays_the_dip() {
    let mut s = fresh();
    s.set(param::TRIGGER_SOURCE, 2.0);
    s.set(param::OFFSET, 20.0);
    s.plugin.midi(0x90, 36, 100);
    let y = s.run(4800, |_| [0.5, 0.5, 0.0, 0.0]);
    let at = (0..4800).find(|&n| y[0][n] < 0.4).unwrap();
    assert!((at as i64 - ms(20.0) as i64).abs() <= ms(2.0) as i64, "{at}");
}

#[test]
fn bad_input_is_silence() {
    let mut s = fresh();
    s.plugin.set_transport(&Transport { playing: true, beat: 0.0, beats_per_frame: BPF, beats_per_bar: 4.0 });
    let y = s.run(480, |n| if n % 3 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [0.3, 0.3, 0.0, 0.0] });
    assert!(y[0].iter().all(|v| v.is_finite()));
}

fn draw(s: &mut Instance<JigDuck>, levels: &[u8; POINTS]) {
    let mut bytes = vec![PAINT, 0];
    bytes.extend_from_slice(levels);
    s.plugin.message(&bytes);
}

#[test]
fn a_drawn_curve_is_the_gain_and_is_saved() {
    let levels: [u8; POINTS] = core::array::from_fn(|i| if i % 4 < 2 { 100 } else { 20 });
    let mut s = fresh();
    s.set(param::SHAPE, DRAWN as f32);
    s.set(param::LENGTH, 100.0);
    s.set(param::DEPTH, 20.0);
    draw(&mut s, &levels);
    s.run(4800, |_| [0.0; 4]);
    let g = gains(&mut s, 24000, 0.0, 128);
    for (i, level) in levels.iter().enumerate().take(POINTS - 1).skip(1) {
        let want = -20.0 * *level as f32 / 100.0;
        assert!((g[i * 24000 / 16] - want).abs() < 0.1, "point {i}: {} against {want}", g[i * 1500]);
    }
    let mut saved = [0u8; 64];
    let n = s.plugin.save_state(&mut saved);
    let mut b = fresh();
    b.set(param::SHAPE, DRAWN as f32);
    b.set(param::LENGTH, 100.0);
    b.set(param::DEPTH, 20.0);
    assert!(b.plugin.load_state(&saved[..n]));
    b.run(4800, |_| [0.0; 4]);
    assert_eq!(gains(&mut b, 24000, 0.0, 37), g, "the same after a reload, in another block size");
    assert_eq!(s.plugin.save_state(&mut [0u8; 4]), 0, "too small a buffer");
    assert!(!b.plugin.load_state(&[101; POINTS]) && !b.plugin.load_state(&[0; 3]));
}

#[test]
fn a_bad_message_changes_nothing_and_a_copied_shape_is_that_shape() {
    let mut s = fresh();
    s.plugin.message(&[COPY, 4]);
    let ramp = s.plugin.points;
    assert_eq!((ramp[0], ramp[8], ramp[16]), (100, 50, 0));
    for bad in [&[][..], &[PAINT], &[PAINT, 17, 0], &[PAINT, 16, 0, 0], &[PAINT, 255, 1], &[PAINT, 0, 101], &[COPY], &[COPY, 5], &[COPY, 0, 0], b"?"] {
        s.plugin.message(bad);
        assert_eq!(s.plugin.points, ramp, "{bad:?}");
    }
    s.plugin.message(&[PAINT, 16, 7]);
    assert_eq!(s.plugin.points[16], 7);
}

#[test]
fn drawing_while_it_plays_does_not_click() {
    let mut s = fresh();
    s.set(param::SHAPE, DRAWN as f32);
    s.set(param::LENGTH, 100.0);
    s.set(param::DEPTH, 60.0);
    draw(&mut s, &[0; POINTS]);
    s.run(4800, |_| [0.0; 4]);
    let quiet = gains(&mut s, 12000, 0.0, 128);
    assert!(quiet.iter().all(|g| g.abs() < 1.0e-3));
    draw(&mut s, &[100; POINTS]);
    let g = gains(&mut s, 6000, 0.5, 128);
    let step = g.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(step < 0.3, "{step} dB in one sample");
    assert!(g[5999] < -59.0);
}
