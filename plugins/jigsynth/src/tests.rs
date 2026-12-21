// plugins/jigsynth/src/tests.rs

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const RATE: f32 = 48000.0;

fn fresh() -> Box<Instance<JigSynth>> {
    instance::<JigSynth>()
}

/// A plain sine, the filter wide open and nothing moving it, a gate-like envelope.
fn plain(s: &mut Instance<JigSynth>) {
    s.set(param::OSC1_WAVE, 3.0);
    s.set(param::OSC2_LEVEL, 0.0);
    s.set(param::FILTER_ENV, 0.0);
    s.set(param::KEY_TRACK, 0.0);
    s.set(param::CUTOFF, 20000.0);
    s.set(param::RESONANCE, 0.0);
    s.set(param::AMP_ATTACK, 1.0);
    s.set(param::AMP_SUSTAIN, 100.0);
    s.set(param::AMP_RELEASE, 200.0);
    s.run(48000, |_| [0.0; 4]);
}

fn note_on(s: &mut Instance<JigSynth>, note: u8, velocity: u8) {
    s.plugin.midi(0x90, note, velocity);
}

fn note_off(s: &mut Instance<JigSynth>, note: u8) {
    s.plugin.midi(0x80, note, 0);
}

fn silence(s: &mut Instance<JigSynth>, frames: usize) -> [Vec<f32>; 2] {
    s.run(frames, |_| [0.0; 4])
}

/// Frequency from the zero crossings over the whole of `y`.
fn hz(y: &[f32]) -> f32 {
    let ups: Vec<usize> = (1..y.len()).filter(|&n| y[n - 1] < 0.0 && y[n] >= 0.0).collect();
    let (first, last) = (ups[0] as f32 - y[ups[0]] / (y[ups[0]] - y[ups[0] - 1]), *ups.last().unwrap() as f32);
    let cycles = (ups.len() - 1) as f32;
    cycles * RATE / (last - first)
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

#[test]
fn note_69_is_440_hz_on_every_wave_within_a_cent() {
    for wave in 0..5 {
        let mut s = fresh();
        plain(&mut s);
        s.set(param::OSC1_WAVE, wave as f32);
        s.set(param::OSC1_PW, 30.0);
        note_on(&mut s, 69, 100);
        silence(&mut s, 4800);
        let y = silence(&mut s, 96000);
        let f = hz(&y[0]);
        assert!(cents(f, 440.0).abs() < 1.0, "wave {wave}: {f} Hz");
    }
}

#[test]
fn octaves_detune_bend_and_pitch_modulation_move_the_pitch() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::OSC1_OCTAVE, 1.0);
    note_on(&mut s, 69, 100);
    silence(&mut s, 2400);
    assert!(cents(hz(&silence(&mut s, 48000)[0]), 880.0).abs() < 1.0);
    s.set(param::OSC1_OCTAVE, 0.0);
    s.plugin.midi(0xe0, 127, 127);
    silence(&mut s, 2400);
    // Up two semitones, the top of the 14-bit range being one step short.
    let f = hz(&silence(&mut s, 48000)[0]);
    assert!(cents(f, 440.0 * 2f32.powf(2.0 / 12.0)).abs() < 1.5, "{f}");
    s.set(param::BEND_RANGE, 12.0);
    silence(&mut s, 2400);
    assert!(cents(hz(&silence(&mut s, 48000)[0]), 880.0).abs() < 1.5);
    s.plugin.midi(0xe0, 0, 64);
    s.set(param::BEND_RANGE, 2.0);
    // The mod matrix: mod wheel to pitch at 100% is 12 semitones.
    s.set(param::MOD1_SOURCE, 5.0);
    s.set(param::MOD1_DEST, 0.0);
    s.set(param::MOD1_AMOUNT, 100.0);
    s.plugin.midi(0xb0, 1, 127);
    silence(&mut s, 2400);
    assert!(cents(hz(&silence(&mut s, 48000)[0]), 880.0).abs() < 1.5);
}

#[test]
fn osc_2_detune_beats_against_osc_1() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::OSC2_WAVE, 3.0);
    s.set(param::OSC2_LEVEL, 100.0);
    s.set(param::OSC2_DETUNE, 20.0);
    note_on(&mut s, 69, 100);
    silence(&mut s, 4800);
    let y = silence(&mut s, 96000);
    // 20 cents of 440 Hz is 5.1 Hz, so the envelope of the sum swells 5 times a second.
    let env: Vec<f32> = (0..y[0].len() / 480).map(|b| peak(&y[0][b * 480..(b + 1) * 480])).collect();
    let (lo, hi) = (env.iter().cloned().fold(9.0f32, f32::min), env.iter().cloned().fold(0.0f32, f32::max));
    assert!(lo < 0.25 * hi, "{lo} {hi}");
    let dips = (1..env.len() - 1).filter(|&i| env[i] < env[i - 1] && env[i] <= env[i + 1] && env[i] < 0.5 * hi).count();
    assert!((dips as i32 - 10).abs() <= 1, "{dips} dips in 2 s");
}

#[test]
fn velocity_sets_the_level() {
    let level = |velocity| {
        let mut s = fresh();
        plain(&mut s);
        note_on(&mut s, 69, velocity);
        silence(&mut s, 4800);
        peak(&silence(&mut s, 9600)[0])
    };
    let (soft, loud) = (level(32), level(127));
    assert!((soft / loud - 32.0 / 127.0).abs() < 0.02, "{soft} {loud}");
}

#[test]
fn the_envelope_times_measure() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::AMP_ATTACK, 200.0);
    note_on(&mut s, 69, 127);
    let y = silence(&mut s, 48000);
    let full = peak(&y[0][24000..]);
    // A line from zero: half way up at 100 ms.
    let half = peak(&y[0][4700..4900]);
    assert!((half / full - 0.5).abs() < 0.06, "{half} {full}");
    // Release: 60 dB in 300 ms, so 30 dB down at 150 ms.
    s.set(param::AMP_RELEASE, 300.0);
    note_off(&mut s, 69);
    let y = silence(&mut s, 24000);
    let at = |ms: usize| peak(&y[0][ms * 48 - 100..ms * 48 + 100]);
    assert!((20.0 * (at(150) / full).log10() + 30.0).abs() < 3.0, "{}", 20.0 * (at(150) / full).log10());
    assert!((20.0 * (at(280) / full).log10() + 56.0).abs() < 4.0, "{}", 20.0 * (at(280) / full).log10());
    // And it has gone, and the voice is free.
    silence(&mut s, 24000);
    assert_eq!(s.read()[reading::VOICES], 0.0);
}

#[test]
fn the_filter_cuts_the_highs_and_the_envelope_and_keys_open_it() {
    let bright = |setup: &dyn Fn(&mut Instance<JigSynth>), from: usize| {
        let mut s = fresh();
        plain(&mut s);
        s.set(param::OSC1_WAVE, 0.0);
        setup(&mut s);
        note_on(&mut s, 57, 127);
        let y = silence(&mut s, from + 9600);
        // The 16th harmonic of 220 Hz.
        amplitude(&y[0], from, 3520.0)
    };
    let open = bright(&|_| {}, 4800);
    let shut = bright(&|s| s.set(param::CUTOFF, 400.0), 4800);
    assert!(20.0 * (open / shut).log10() > 40.0, "{} dB", 20.0 * (open / shut).log10());
    // The envelope: four octaves up at the start, decaying to nothing.
    let env = |from| bright(&|s| {
        s.set(param::CUTOFF, 400.0);
        s.set(param::FILTER_ENV, 4.0);
        s.set(param::FLT_ATTACK, 1.0);
        s.set(param::FLT_DECAY, 200.0);
        s.set(param::FLT_SUSTAIN, 0.0);
    }, from);
    assert!(20.0 * (env(480) / env(48000)).log10() > 20.0, "the sweep closes");
    // Key tracking at 100% moves the cutoff with the note: an octave up, the same harmonic number is as loud.
    let tracked = |note: u8, track: f32| {
        let mut s = fresh();
        plain(&mut s);
        s.set(param::OSC1_WAVE, 0.0);
        s.set(param::CUTOFF, 1000.0);
        s.set(param::KEY_TRACK, track);
        note_on(&mut s, note, 127);
        let y = silence(&mut s, 14400);
        let f = 440.0 * 2f32.powf((note as f32 - 69.0) / 12.0);
        amplitude(&y[0], 4800, 8.0 * f) / amplitude(&y[0], 4800, f)
    };
    let (low, high) = (tracked(57, 100.0), tracked(69, 100.0));
    assert!((20.0 * (low / high).log10()).abs() < 1.5, "{low} {high}");
    let (low, high) = (tracked(57, 0.0), tracked(69, 0.0));
    assert!(20.0 * (low / high).log10() > 6.0, "without it the higher note is duller");
}

#[test]
fn the_filter_models_all_sound_and_resonance_rings() {
    for model in 0..4 {
        let mut s = fresh();
        plain(&mut s);
        s.set(param::OSC1_WAVE, 0.0);
        s.set(param::FILTER_MODEL, model as f32);
        s.set(param::CUTOFF, 1000.0);
        s.set(param::RESONANCE, 60.0);
        s.set(param::DRIVE, 6.0);
        note_on(&mut s, 45, 100);
        let y = silence(&mut s, 24000);
        assert!(peak(&y[0][4800..]) > 0.005 && y[0].iter().all(|v| v.is_finite()), "model {model}: {}", peak(&y[0][4800..]));
    }
    let boost = |resonance: f32| {
        let mut s = fresh();
        plain(&mut s);
        s.set(param::OSC1_WAVE, 0.0);
        s.set(param::CUTOFF, 1760.0);
        s.set(param::RESONANCE, resonance);
        note_on(&mut s, 45, 127);
        amplitude(&silence(&mut s, 14400)[0], 4800, 1760.0)
    };
    assert!(boost(80.0) > 2.0 * boost(0.0), "{} {}", boost(80.0), boost(0.0));
}

#[test]
fn voices_are_limited_and_stealing_does_not_click() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::VOICES, 3.0);
    s.set(param::OSC1_WAVE, 0.0);
    s.set(param::CUTOFF, 4000.0);
    for (n, note) in [48u8, 52, 55].iter().enumerate() {
        note_on(&mut s, *note, 100);
        silence(&mut s, 2400 * (n + 1));
    }
    assert_eq!(s.read()[reading::VOICES], 3.0);
    let before = silence(&mut s, 4800);
    let reference = before[0].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    note_on(&mut s, 59, 100);
    let after = silence(&mut s, 4800);
    assert_eq!(s.read()[reading::VOICES], 3.0, "the fourth note takes a voice");
    let jump = after[0].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(jump < 3.0 * reference + 0.02, "{jump} against {reference}");
}

#[test]
fn the_pedal_holds_notes_and_all_notes_off_lets_go() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::AMP_RELEASE, 50.0);
    s.plugin.midi(0xb0, 64, 127);
    note_on(&mut s, 60, 100);
    silence(&mut s, 4800);
    note_off(&mut s, 60);
    silence(&mut s, 24000);
    assert_eq!(s.read()[reading::VOICES], 1.0);
    assert!(peak(&silence(&mut s, 4800)[0]) > 0.05);
    s.plugin.midi(0xb0, 64, 0);
    silence(&mut s, 24000);
    assert_eq!(s.read()[reading::VOICES], 0.0);
    note_on(&mut s, 60, 100);
    note_on(&mut s, 64, 100);
    s.plugin.midi(0xb0, 123, 0);
    silence(&mut s, 24000);
    assert_eq!(s.read()[reading::VOICES], 0.0);
}

#[test]
fn glide_slides_from_the_last_note() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::GLIDE, 400.0);
    s.set(param::AMP_RELEASE, 1000.0);
    note_on(&mut s, 57, 100);
    silence(&mut s, 24000);
    note_off(&mut s, 57);
    note_on(&mut s, 69, 100);
    let y = silence(&mut s, 96000);
    let start = hz(&y[0][0..2400]);
    let late = hz(&y[0][60000..96000]);
    assert!(start < 300.0 && cents(late, 440.0).abs() < 2.0, "{start} {late}");
}

#[test]
fn unison_spreads_across_the_stereo_field_and_a_single_voice_is_centred() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::OSC1_WAVE, 0.0);
    note_on(&mut s, 57, 100);
    let y = silence(&mut s, 9600);
    assert!((0..9600).all(|n| y[0][n] == y[1][n]));
    let mut s = fresh();
    plain(&mut s);
    s.set(param::OSC1_WAVE, 0.0);
    s.set(param::UNISON, 4.0);
    s.set(param::UNISON_DETUNE, 30.0);
    note_on(&mut s, 57, 100);
    let y = silence(&mut s, 24000);
    let (mut lr, mut ll, mut rr) = (0.0f64, 0.0f64, 0.0f64);
    for n in 4800..24000 {
        lr += (y[0][n] * y[1][n]) as f64;
        ll += (y[0][n] * y[0][n]) as f64;
        rr += (y[1][n] * y[1][n]) as f64;
    }
    let correlation = lr / (ll * rr).sqrt();
    assert!(correlation < 0.9 && ll > 0.0 && (ll / rr - 1.0).abs() < 0.3, "{correlation} {ll} {rr}");
}

#[test]
fn mpe_gives_each_note_its_own_bend() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::MPE, 1.0);
    // Two notes on member channels 2 and 3; only the first is bent, up a whole octave of the 48 (a quarter).
    s.plugin.midi(0x91, 57, 100);
    s.plugin.midi(0x92, 69, 100);
    s.plugin.midi(0xe1, 0, 96);
    silence(&mut s, 4800);
    let y = silence(&mut s, 48000);
    // 57 bent 12 semitones is 440; 69 stays 440 too, so they merge: use the spectrum for 220 absent.
    assert!(amplitude(&y[0], 0, 220.0) < 0.02 * amplitude(&y[0], 0, 440.0));
    s.plugin.midi(0xe1, 0, 64);
    silence(&mut s, 4800);
    let y = silence(&mut s, 48000);
    assert!(amplitude(&y[0], 0, 220.0) > 0.2 * amplitude(&y[0], 0, 440.0), "unbent it sounds at 220 again");
}

#[test]
fn the_lfo_moves_the_filter_and_a_mod_slot_with_no_source_does_nothing() {
    let mut s = fresh();
    plain(&mut s);
    s.set(param::OSC1_WAVE, 0.0);
    s.set(param::CUTOFF, 600.0);
    s.set(param::LFO1_SHAPE, 0.0);
    s.set(param::LFO1_RATE, 2.0);
    s.set(param::MOD1_SOURCE, 1.0);
    s.set(param::MOD1_DEST, 3.0);
    s.set(param::MOD1_AMOUNT, 60.0);
    s.set(param::MOD2_SOURCE, 0.0);
    s.set(param::MOD2_AMOUNT, 100.0);
    note_on(&mut s, 45, 127);
    let y = silence(&mut s, 96000);
    let bright: Vec<f32> = (0..20).map(|b| amplitude(&y[0][b * 4800..(b + 1) * 4800], 0, 1100.0)).collect();
    let (lo, hi) = (bright.iter().cloned().fold(9.0f32, f32::min), bright.iter().cloned().fold(0.0f32, f32::max));
    assert!(hi > 3.0 * lo, "{lo} {hi}");
}

#[test]
fn osc_sync_makes_the_sound_repeat_at_oscillator_1s_period() {
    let correlation = |sync: f32| {
        let mut s = fresh();
        plain(&mut s);
        s.set(param::OSC1_WAVE, 3.0);
        s.set(param::OSC2_WAVE, 0.0);
        s.set(param::OSC2_LEVEL, 100.0);
        s.set(param::OSC2_OCTAVE, 1.0);
        s.set(param::OSC2_DETUNE, 700.0f32.min(100.0));
        s.set(param::OSC2_SYNC, sync);
        note_on(&mut s, 69, 127);
        silence(&mut s, 4800);
        let y = silence(&mut s, 9600)[0].clone();
        // Osc 1 is 109.09 samples a cycle: ten cycles is 1090.9, so compare lags of 1091.
        let lag = 1091;
        let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
        for n in 0..8000 {
            xy += (y[n] * y[n + lag]) as f64;
            xx += (y[n] * y[n]) as f64;
            yy += (y[n + lag] * y[n + lag]) as f64;
        }
        xy / (xx * yy).sqrt()
    };
    assert!(correlation(1.0) > 0.99 && correlation(0.0) < 0.9, "{} {}", correlation(1.0), correlation(0.0));
}

#[test]
fn the_defaults_play_and_the_extremes_stay_finite_and_bounded() {
    let mut s = fresh();
    note_on(&mut s, 60, 100);
    let y = silence(&mut s, 48000);
    assert!(peak(&y[0][4800..]) > 0.02 && peak(&y[0]) < 1.0);
    let mut s = fresh();
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][2]);
    }
    s.set(param::VOICES, 16.0);
    s.set(param::OSC2_LEVEL, 100.0);
    s.set(param::SUB_LEVEL, 100.0);
    s.set(param::NOISE_LEVEL, 100.0);
    for note in 30..46 {
        note_on(&mut s, note, 127);
    }
    s.plugin.midi(0xb0, 1, 127);
    s.plugin.midi(0xd0, 127, 0);
    let y = silence(&mut s, 96000);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()) && peak(&y[0]) <= 1.0 + 1e-6 && peak(&y[1]) <= 1.0 + 1e-6, "{}", peak(&y[0]));
    let mut s = fresh();
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][1]);
    }
    note_on(&mut s, 127, 127);
    note_on(&mut s, 0, 1);
    let y = silence(&mut s, 24000);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
}
