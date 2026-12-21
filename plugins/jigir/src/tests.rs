// plugins/jigir/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;
use jig_dsp::wav::make;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigIR>> {
    instance::<JigIR>()
}

fn load(s: &mut Instance<JigIR>, bytes: &[u8]) -> bool {
    match s.plugin.asset_buffer(bytes.len()) {
        Some(p) => {
            unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len()) };
            s.plugin.asset_loaded(bytes.len())
        }
        None => false,
    }
}

/// Run silence until the kernel that was asked for is the one playing.
fn settle(s: &mut Instance<JigIR>) {
    for _ in 0..4000 {
        if !s.plugin.building && s.plugin.wanted() == s.plugin.built && s.plugin.fade_left == 0 && !s.plugin.conv[0].is_busy() {
            break;
        }
        s.run(128, |_| [0.0; 4]);
    }
    s.run(1024, |_| [0.0; 4]);
}

fn impulse_response(s: &mut Instance<JigIR>, from: usize, frames: usize, left: f32, right: f32) -> [Vec<f32>; 2] {
    s.run(frames, |n| if n == from { [left, right, 0.0, 0.0] } else { [0.0; 4] })
}

fn use_file(s: &mut Instance<JigIR>, wav: &[u8]) {
    assert!(load(s, wav));
    s.set(param::RESPONSE, 4.0);
    settle(s);
}

fn delta_wav(at: usize, length: usize) -> Vec<u8> {
    let mut v = vec![0.0f32; length];
    v[at] = 1.0;
    make(1, 48000, true, &[v])
}

fn energy(y: &[f32]) -> f32 {
    y.iter().map(|v| v * v).sum()
}

#[test]
fn a_unit_impulse_is_the_input_bit_for_bit_with_no_latency() {
    let mut s = fresh();
    use_file(&mut s, &delta_wav(0, 64));
    assert_eq!(s.plugin.latency(), 0);
    let x = noise(1);
    let y = s.run(6000, |n| [x(n), x(n + 5), 0.0, 0.0]);
    assert!((0..6000).all(|n| y[0][n] == x(n) && y[1][n] == x(n + 5)));
}

#[test]
fn it_equals_direct_convolution() {
    let mut s = fresh();
    let r = noise(9);
    let raw: Vec<f32> = (0..6000).map(|n| r(n) * (-(n as f32) / 2000.0).exp()).collect();
    let scale = 1.0 / raw.iter().map(|v| (*v as f64).powi(2)).sum::<f64>().sqrt() as f32;
    let ir: Vec<f32> = raw.iter().map(|v| v * scale).collect();
    use_file(&mut s, &make(1, 48000, true, &[ir.clone()]));
    let x = noise(2);
    let frames = 12000;
    let y = s.run(frames, |n| [x(n), 0.0, 0.0, 0.0]);
    let (mut err, mut sig) = (0.0f64, 0.0f64);
    for n in 0..frames {
        let mut sum = 0.0f64;
        for k in 0..ir.len().min(n + 1) {
            sum += ir[k] as f64 * x(n - k) as f64;
        }
        err += (y[0][n] as f64 - sum).powi(2);
        sig += sum * sum;
    }
    assert!(10.0 * (err / sig).log10() < -100.0, "{} dB", 10.0 * (err / sig).log10());
}

#[test]
fn true_stereo_applies_all_four_paths() {
    let mut s = fresh();
    // Each output has unit energy, so the loudness normalisation leaves the gains alone.
    let mut paths = vec![vec![0.0f32; 1500]; 4];
    paths[0][10] = 0.6; // L to L
    paths[1][700] = 0.8; // L to R
    paths[2][300] = 0.8; // R to L
    paths[3][1200] = 0.6; // R to R
    use_file(&mut s, &make(4, 48000, true, &paths));
    let y = impulse_response(&mut s, 0, 3000, 1.0, 0.0);
    assert!((y[0][10] - 0.6).abs() < 1.0e-5 && (y[1][700] - 0.8).abs() < 1.0e-5, "{} {}", y[0][10], y[1][700]);
    assert!(peak(&y[0][11..]) < 1.0e-5 && peak(&y[1][..700]) < 1.0e-5);
    settle(&mut s);
    let y = impulse_response(&mut s, 0, 3000, 0.0, 1.0);
    assert!((y[0][300] - 0.8).abs() < 1.0e-5 && (y[1][1200] - 0.6).abs() < 1.0e-5);
}

#[test]
fn stereo_files_keep_the_sides_apart_and_mono_feeds_both() {
    let mut s = fresh();
    let (mut l, mut r) = (vec![0.0f32; 400], vec![0.0f32; 400]);
    l[5] = 1.0;
    r[300] = 1.0;
    use_file(&mut s, &make(2, 48000, true, &[l, r]));
    let y = impulse_response(&mut s, 0, 1000, 1.0, 1.0);
    assert!(y[0][5] > 0.99 && y[1][300] > 0.99 && y[0][300].abs() < 1.0e-5 && y[1][5].abs() < 1.0e-5);
    let mut s = fresh();
    use_file(&mut s, &delta_wav(40, 100));
    let y = impulse_response(&mut s, 0, 200, 1.0, 0.0);
    assert!(y[0][40] > 0.99 && y[1][40].abs() < 1.0e-5, "a mono response has no cross path");
}

#[test]
fn a_file_that_cannot_be_used_is_refused_and_the_response_keeps_playing() {
    let mut s = fresh();
    let before = impulse_response(&mut s, 0, 20000, 1.0, 1.0);
    assert!(energy(&before[0]) > 0.1);
    s.run(3 * 48000, |_| [0.0; 4]); // let the tail ring out
    assert!(!load(&mut s, b"this is not a wav file, nor anything like one at all"));
    assert!(!load(&mut s, &make(1, 48000, true, &[vec![0.0; 100]])), "a silent response is refused");
    assert!(!load(&mut s, &make(1, 48000, true, &[vec![0.1; MAX_IR + 5]])), "too long");
    assert!(!s.plugin.have_file);
    settle(&mut s);
    let after = impulse_response(&mut s, 0, 20000, 1.0, 1.0);
    // The same response, to the rounding of the FFT.
    let worst = (0..20000).map(|n| (before[0][n] - after[0][n]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1.0e-5, "{worst}");
    // And a good file after a bad one works.
    use_file(&mut s, &delta_wav(3, 20));
    let y = impulse_response(&mut s, 0, 100, 1.0, 0.0);
    assert!(y[0][3] > 0.99);
}

#[test]
fn the_built_in_responses_sound_and_are_normalised() {
    let mut tails = Vec::new();
    for (index, name) in ["small room", "medium room", "hall", "plate"].iter().enumerate() {
        let mut s = fresh();
        s.set(param::RESPONSE, index as f32);
        settle(&mut s);
        let y = impulse_response(&mut s, 0, 3 * 48000, 1.0, 0.0);
        let e = energy(&y[0]);
        // The left side carries one channel of a unit-energy pair: at most 1, and not tiny.
        assert!(e > 0.3 && e < 1.05, "{name}: {e}");
        tails.push(energy(&y[0][24000..]) / e);
    }
    // Half a second in, a small room has gone and a hall has not (their decays are 0.35 s and 2.2 s).
    assert!(tails[0] < 1.0e-4 && tails[2] > 0.01 && tails[3] > 0.01, "{tails:?}");
}

#[test]
fn decay_stretch_and_predelay_shape_the_tail() {
    let tail = |decay: f32, stretch: f32| {
        let mut s = fresh();
        s.set(param::DECAY, decay);
        s.set(param::STRETCH, stretch);
        settle(&mut s);
        let y = impulse_response(&mut s, 0, 4 * 48000, 1.0, 0.0);
        let e = energy(&y[0]);
        (energy(&y[0][48000..]) / e, y[0].iter().rposition(|v| v.abs() > 1.0e-3).unwrap())
    };
    let (full, _) = tail(100.0, 100.0);
    let (short, _) = tail(30.0, 100.0);
    assert!(short < 0.1 * full, "{short} {full}");
    let (_, end_half) = tail(100.0, 50.0);
    let (_, end_full) = tail(100.0, 100.0);
    let (_, end_double) = tail(100.0, 200.0);
    assert!(end_half < end_full && end_full < end_double, "{end_half} {end_full} {end_double}");
    let mut s = fresh();
    s.set(param::PREDELAY, 100.0);
    use_file(&mut s, &delta_wav(0, 64));
    s.set(param::PREDELAY, 100.0);
    settle(&mut s);
    let y = impulse_response(&mut s, 0, 6000, 1.0, 0.0);
    assert!(y[0][4800] > 0.99 && peak(&y[0][..4800]) < 1.0e-6);
}

#[test]
fn mix_zero_is_dry_and_extremes_stay_finite() {
    let mut s = fresh();
    s.set(param::MIX, 0.0);
    s.run(24000, |_| [0.0; 4]);
    let x = noise(3);
    let y = s.run(4000, |n| [x(n), x(n), 0.0, 0.0]);
    assert!((0..4000).all(|n| y[0][n] == x(n)));
    let mut s = fresh();
    s.set(param::STRETCH, 200.0);
    s.set(param::DECAY, 10.0);
    s.set(param::PREDELAY, 250.0);
    let y = s.run(60000, |n| if n % 400 == 0 { [f32::NAN, f32::INFINITY, 0.0, 0.0] } else { [x(n), -x(n), 0.0, 0.0] });
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
}
