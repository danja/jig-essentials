// plugins/jigfilter/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigFilter>> {
    instance::<JigFilter>()
}

#[test]
fn the_latency_is_constant_and_the_dry_path_is_aligned() {
    for oversampling in [0.0, 1.0, 2.0, 3.0] {
        let mut s = fresh();
        s.set(param::OVERSAMPLING, oversampling);
        s.set(param::MIX, 0.0);
        assert_eq!(s.plugin.latency(), 39);
        s.run(24000, |_| [0.0; 4]);
        let x = noise(3);
        let y = s.run(4096, |n| [x(n), x(n), 0.0, 0.0]);
        assert!((39..4096).all(|n| y[0][n] == x(n - 39)), "oversampling {oversampling}");
    }
}

#[test]
fn the_ladder_is_12_db_down_at_the_cutoff_with_no_resonance() {
    let mut s = fresh();
    s.set(param::RESONANCE, 0.0);
    s.set(param::CUTOFF, 1000.0);
    s.run(48000, |_| [0.0; 4]);
    let g = response(&mut s, 1000.0);
    assert!((g + 12.0).abs() < 1.0, "{g}");
    assert!(response(&mut s, 100.0).abs() < 0.5);
}

#[test]
fn the_ladder_rings_at_the_cutoff_with_full_resonance() {
    let mut s = fresh();
    s.set(param::RESONANCE, 100.0);
    s.set(param::CUTOFF, 1500.0);
    s.run(4800, |_| [0.0; 4]);
    let y = s.run(96000, |n| if n < 20 { [0.5, 0.5, 0.0, 0.0] } else { [0.0; 4] });
    let tail = &y[0][48000..];
    assert!(peak(tail) > 0.02, "it did not ring: {}", peak(tail));
    let crossings = tail.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    let hz = crossings as f32 / (tail.len() as f32 / RATE);
    assert!((hz / 1500.0 - 1.0).abs() < 0.03, "{hz}");
}

#[test]
fn the_svf_has_four_types_and_two_slopes() {
    let types = |kind: f32, slope: f32| {
        let mut s = fresh();
        s.set(param::MODEL, 1.0);
        s.set(param::TYPE, kind);
        s.set(param::SLOPE, slope);
        s.set(param::RESONANCE, 0.0);
        s.set(param::CUTOFF, 1000.0);
        s.run(24000, |_| [0.0; 4]);
        [response(&mut s, 125.0), response(&mut s, 1000.0), response(&mut s, 8000.0)]
    };
    let low = types(0.0, 0.0);
    assert!(low[0].abs() < 0.5 && (low[1] + 3.0).abs() < 1.0 && low[2] < -30.0, "{low:?}");
    let high = types(1.0, 0.0);
    assert!(high[2].abs() < 1.0 && high[0] < -30.0, "{high:?}");
    let band = types(2.0, 0.0);
    assert!(band[1] > band[0] + 10.0 && band[1] > band[2] + 10.0, "{band:?}");
    let notch = types(3.0, 0.0);
    assert!(notch[1] < -20.0 && notch[0].abs() < 1.0 && notch[2].abs() < 1.0, "{notch:?}");
    // 24 dB/oct is twice the 12 dB/oct slope's attenuation.
    let steep = types(0.0, 1.0);
    assert!(steep[2] < 1.7 * low[2], "{} {}", steep[2], low[2]);
}

#[test]
fn the_band_pass_is_unity_at_the_cutoff_at_both_slopes() {
    // Each section is scaled by its own Q; dividing the Butterworth section by the
    // resonant one's Q once left the 24 dB/oct band 25 dB down at 80%.
    for slope in [0.0, 1.0] {
        for resonance in [0.0, 50.0, 80.0] {
            let mut s = fresh();
            s.set(param::MODEL, 1.0);
            s.set(param::TYPE, 2.0);
            s.set(param::SLOPE, slope);
            s.set(param::RESONANCE, resonance);
            s.set(param::CUTOFF, 1000.0);
            s.run(24000, |_| [0.0; 4]);
            let centre = response(&mut s, 1000.0);
            assert!(centre.abs() < 0.5, "slope {slope}, resonance {resonance}: {centre} dB");
        }
    }
}

#[test]
fn the_envelope_opens_the_filter_for_louder_playing() {
    let level = |amp: f32| {
        let mut s = fresh();
        s.set(param::RESONANCE, 0.0);
        s.set(param::CUTOFF, 300.0);
        s.set(param::ENV_AMOUNT, 3.0);
        let x = sine(amp, 2000.0);
        let y = s.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
        amplitude(&y[0], 24000, 2000.0) / amp
    };
    assert!(level(0.9) > 4.0 * level(0.02), "{} {}", level(0.9), level(0.02));
}

#[test]
fn a_synced_lfo_is_locked_to_the_beat_across_blocks_and_jumps() {
    let bpf = 2.0 / RATE as f64;
    let render = |start: f64, jump: Option<f64>, block: usize| {
        let mut s = fresh();
        s.set(param::SYNC, 1.0);
        s.set(param::LFO_DEPTH, 2.0);
        // A sine: a square's edge can land a sample either side of the same position.
        s.set(param::LFO_SHAPE, 0.0);
        s.set(param::RESONANCE, 0.0);
        s.set(param::CUTOFF, 800.0);
        s.set(param::OVERSAMPLING, 0.0);
        let x = noise(8);
        let mut out = Vec::new();
        let mut at = 0;
        let mut beat = start;
        while at < 24000 {
            if at == 12032 {
                if let Some(j) = jump {
                    beat = j;
                }
            }
            s.plugin.set_transport(&Transport { playing: true, beat, beats_per_frame: bpf, beats_per_bar: 4.0 });
            let size = block.min(24000 - at);
            out.extend_from_slice(&s.run(size, |k| [x(at + k) * 0.3, x(at + k) * 0.3, 0.0, 0.0])[0]);
            at += size;
            beat += size as f64 * bpf;
        }
        out
    };
    // Block size: the same.
    assert_eq!(render(0.0, None, 128), render(0.0, None, 128));
    let (a, b) = (render(0.3, None, 128), render(0.3, None, 64));
    let worst = (0..24000).map(|n| (a[n] - b[n]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1.0e-4, "block size changed the sound by {worst}");
    // A jump: after it, the sound is where the beat says, the same as arriving there.
    let jumped = render(0.0, Some(37.1), 128);
    let arrived = render(37.1 - 12032.0 * bpf, None, 128);
    let worst = (13500..24000).map(|n| (jumped[n] - arrived[n]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1.0e-3, "{worst}");
}

#[test]
fn drive_is_clean_at_zero_and_saturates_above() {
    let distortion = |drive: f32| {
        let mut s = fresh();
        s.set(param::RESONANCE, 0.0);
        s.set(param::CUTOFF, 8000.0);
        s.set(param::DRIVE, drive);
        thd(&mut s, 500.0, 0.5)
    };
    let clean = distortion(0.0);
    let dirty = distortion(18.0);
    assert!(clean < 0.002, "{clean}");
    assert!(dirty > 0.01, "{dirty}");
}

#[test]
fn audio_rate_sweeps_and_extremes_stay_bounded() {
    for (model, resonance, cutoff, ty) in [(0.0, 100.0, 20.0, 0.0), (0.0, 100.0, 20000.0, 0.0), (1.0, 100.0, 20000.0, 2.0), (1.0, 100.0, 20.0, 3.0)] {
        let mut s = fresh();
        s.set(param::MODEL, model);
        s.set(param::TYPE, ty);
        s.set(param::RESONANCE, resonance);
        s.set(param::CUTOFF, cutoff);
        s.set(param::LFO_DEPTH, 4.0);
        s.set(param::RATE_HZ, 20.0);
        s.set(param::ENV_AMOUNT, 4.0);
        s.set(param::DRIVE, 24.0);
        let y = s.run(48000, |n| if n % 3000 < 2000 { [0.9, -0.9, 0.0, 0.0] } else { [f32::NAN, 0.2, 0.0, 0.0] });
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) < 30.0, "{model} {cutoff}: {}", peak(&y[0]));
    }
}
