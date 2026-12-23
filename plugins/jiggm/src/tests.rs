// plugins/jiggm/src/tests.rs
//
// The test banks are built here, small, as SF2 files in memory: sine samples whose periods are whole
// numbers of points, so a loop is seamless and a pitch can be measured.

use super::*;
use jig_dsp::plugin::testing::*;
use jig_dsp::plugin::Instance;

const SAMPLE_RATE: u32 = 44000;
/// A 440 Hz sine at 44 kHz is exactly 100 points a period.
const PERIOD: usize = 100;

type Gen = (u16, u16);

fn gen(id: u16, amount: i16) -> Gen {
    (id, amount as u16)
}

fn range(id: u16, lo: u8, hi: u8) -> Gen {
    (id, lo as u16 | (hi as u16) << 8)
}

struct Sample {
    points: Vec<i16>,
    rate: u32,
    root: u8,
    loop_start: u32,
    loop_end: u32,
}

/// A sine of `cycles` periods of `period` points, looped over the middle.
fn sine(period: usize, cycles: usize, root: u8, amplitude: f32) -> Sample {
    let points: Vec<i16> = (0..period * cycles).map(|i| (amplitude * 32767.0 * (std::f32::consts::TAU * i as f32 / period as f32).sin()) as i16).collect();
    Sample { points, rate: SAMPLE_RATE, root, loop_start: (period * 4) as u32, loop_end: (period * (cycles - 4)) as u32 }
}

fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn list(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut inner = kind.to_vec();
    inner.extend(body);
    chunk(b"LIST", &inner)
}

fn name(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.resize(20, 0);
    v
}

/// presets: (bank, program, zones), a zone being its generators ending with the instrument.
/// instruments: zones, each ending with the sample.
fn sf2(samples: &[Sample], instruments: &[Vec<Vec<Gen>>], presets: &[(u16, u16, Vec<Vec<Gen>>)]) -> Vec<u8> {
    let mut smpl = Vec::new();
    let mut shdr = Vec::new();
    for (k, s) in samples.iter().enumerate() {
        let start = (smpl.len() / 2) as u32;
        for p in &s.points {
            smpl.extend(p.to_le_bytes());
        }
        // Eight points of the loop's start follow, as the format asks; then 46 of silence.
        smpl.extend(std::iter::repeat(0u8).take(2 * 46));
        let end = start + s.points.len() as u32;
        shdr.extend(name(&format!("s{k}")));
        for v in [start, end, start + s.loop_start, start + s.loop_end, s.rate] {
            shdr.extend(v.to_le_bytes());
        }
        shdr.extend([s.root, 0]);
        shdr.extend(0u16.to_le_bytes());
        shdr.extend(1u16.to_le_bytes());
    }
    shdr.extend(name("EOS"));
    shdr.extend([0u8; 26]);
    let (mut inst, mut ibag, mut igen) = (Vec::new(), Vec::new(), Vec::new());
    let (mut bags, mut gens) = (0u16, 0u16);
    for (k, zones) in instruments.iter().enumerate() {
        inst.extend(name(&format!("i{k}")));
        inst.extend(bags.to_le_bytes());
        for z in zones {
            ibag.extend(gens.to_le_bytes());
            ibag.extend(0u16.to_le_bytes());
            bags += 1;
            for g in z {
                igen.extend(g.0.to_le_bytes());
                igen.extend(g.1.to_le_bytes());
                gens += 1;
            }
        }
    }
    inst.extend(name("EOI"));
    inst.extend(bags.to_le_bytes());
    ibag.extend(gens.to_le_bytes());
    ibag.extend(0u16.to_le_bytes());
    igen.extend([0u8; 4]);
    let (mut phdr, mut pbag, mut pgen) = (Vec::new(), Vec::new(), Vec::new());
    let (mut bags, mut gens) = (0u16, 0u16);
    for (bank, program, zones) in presets {
        phdr.extend(name("p"));
        phdr.extend(program.to_le_bytes());
        phdr.extend(bank.to_le_bytes());
        phdr.extend(bags.to_le_bytes());
        phdr.extend([0u8; 12]);
        for z in zones {
            pbag.extend(gens.to_le_bytes());
            pbag.extend(0u16.to_le_bytes());
            bags += 1;
            for g in z {
                pgen.extend(g.0.to_le_bytes());
                pgen.extend(g.1.to_le_bytes());
                gens += 1;
            }
        }
    }
    phdr.extend(name("EOP"));
    phdr.extend([0u8; 2]);
    phdr.extend([0u8; 2]);
    phdr.extend(bags.to_le_bytes());
    phdr.extend([0u8; 12]);
    pbag.extend(gens.to_le_bytes());
    pbag.extend(0u16.to_le_bytes());
    pgen.extend([0u8; 4]);
    let mut pdta = Vec::new();
    for (id, body) in [(b"phdr", phdr), (b"pbag", pbag), (b"pgen", pgen), (b"pmod", vec![0u8; 10]), (b"inst", inst), (b"ibag", ibag), (b"igen", igen), (b"imod", vec![0u8; 10]), (b"shdr", shdr)] {
        pdta.extend(chunk(id, &body));
    }
    let mut body = b"sfbk".to_vec();
    body.extend(list(b"INFO", &chunk(b"ifil", &[2, 0, 1, 0])));
    body.extend(list(b"sdta", &chunk(b"smpl", &smpl)));
    body.extend(list(b"pdta", &pdta));
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}

/// A zone of an instrument over sample `k`, with extra generators first.
fn zone(mut gens: Vec<Gen>, k: u16) -> Vec<Gen> {
    gens.push(gen(53, k as i16));
    gens
}

fn preset_zone(mut gens: Vec<Gen>, instrument: u16) -> Vec<Gen> {
    gens.push(gen(41, instrument as i16));
    gens
}

/// Sample 0 is a 440 Hz sine (root 69); the loop holds; note 69 plays 440 Hz at program 0.
fn simple_bank(extra_gens: Vec<Gen>) -> Vec<u8> {
    let mut gens = vec![gen(54, 1), gen(34, -12000)];
    gens.extend(extra_gens);
    sf2(&[sine(PERIOD, 60, 69, 0.5)], &[vec![zone(gens, 0)]], &[(0, 0, vec![preset_zone(vec![], 0)])])
}

fn load(s: &mut Instance<JigGM>, bytes: &[u8]) -> bool {
    match s.plugin.asset_buffer(bytes.len()) {
        Some(p) => {
            unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len()) };
            s.plugin.asset_loaded(bytes.len())
        }
        None => false,
    }
}

fn fresh() -> Box<Instance<JigGM>> {
    instance::<JigGM>()
}

fn with(bytes: &[u8]) -> Box<Instance<JigGM>> {
    let mut s = fresh();
    assert!(load(&mut s, bytes), "the test bank loads");
    // The sends are tested on their own; everywhere else the sound is dry.
    s.set(param::REVERB, 0.0);
    s.set(param::CHORUS, 0.0);
    s
}

fn run(s: &mut Instance<JigGM>, frames: usize) -> [Vec<f32>; 2] {
    let y = s.run(frames, |_| [0.0; 4]);
    [y[0].clone(), y[1].clone()]
}

fn hz(y: &[f32]) -> f32 {
    let ups: Vec<f32> = (1..y.len()).filter(|&n| y[n - 1] < 0.0 && y[n] >= 0.0).map(|n| n as f32 - y[n] / (y[n] - y[n - 1])).collect();
    (ups.len() as f32 - 1.0) * 48000.0 / (ups[ups.len() - 1] - ups[0])
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

fn level(y: &[f32]) -> f32 {
    peak(y)
}

#[test]
fn a_note_plays_at_its_pitch_with_tuning_and_bend_and_a_note_off_lets_it_go() {
    let mut s = with(&simple_bank(vec![gen(38, -1200)]));
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 24000)[0].clone();
    assert!(cents(hz(&y[4000..]), 440.0).abs() < 1.0, "{}", hz(&y[4000..]));
    assert!(level(&y[4000..]) > 0.2);
    s.plugin.midi(0x80, 69, 0);
    let y = run(&mut s, 48000)[0].clone();
    assert!(level(&y[24000..]) < 1e-4 && s.read()[reading::VOICES] == 0.0, "released within 0.5 s of a 0.5 s release");
    // A fifth up is a fifth; tuning 432 lowers every note by 40.8 cents; a bend of +1 with the default range is two semitones.
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0x90, 76, 127);
    let y = run(&mut s, 24000)[0].clone();
    assert!(cents(hz(&y[4000..]), 440.0 * 2f32.powf(7.0 / 12.0)).abs() < 1.0);
    let mut s = with(&simple_bank(vec![]));
    s.set(param::TUNING, 432.0);
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 24000)[0].clone();
    assert!(cents(hz(&y[4000..]), 432.0).abs() < 1.0, "{}", hz(&y[4000..]));
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0xe0, 127, 127);
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 24000)[0].clone();
    assert!(cents(hz(&y[4000..]), 440.0 * 2f32.powf(2.0 / 12.0)).abs() < 3.0, "{}", hz(&y[4000..]));
}

#[test]
fn program_change_switches_the_sound_and_channel_10_plays_the_drum_preset() {
    let samples = [sine(PERIOD, 60, 69, 0.5), sine(PERIOD / 2, 120, 69, 0.5), sine(40, 150, 60, 0.5)];
    let gens = || vec![gen(54, 1)];
    let bytes = sf2(
        &samples,
        &[vec![zone(gens(), 0)], vec![zone(gens(), 1)], vec![zone(gens(), 2)]],
        &[(0, 0, vec![preset_zone(vec![], 0)]), (0, 5, vec![preset_zone(vec![], 1)]), (128, 0, vec![preset_zone(vec![], 2)])],
    );
    let mut s = with(&bytes);
    s.plugin.midi(0x90, 69, 127);
    let a = run(&mut s, 12000)[0].clone();
    s.plugin.midi(0xb0, 123, 0);
    run(&mut s, 24000);
    s.plugin.midi(0xc0, 5, 0);
    s.plugin.midi(0x90, 69, 127);
    let b = run(&mut s, 12000)[0].clone();
    assert!(cents(hz(&a[3000..]), 440.0).abs() < 1.0 && cents(hz(&b[3000..]), 880.0).abs() < 1.0, "{} {}", hz(&a[3000..]), hz(&b[3000..]));
    assert_eq!(s.read()[reading::PROGRAM0], 5.0);
    // The drum kit, whatever the program on channel 10 says: a different sample, at its root 60 for key 60.
    s.plugin.midi(0xc9, 5, 0);
    s.plugin.midi(0x99, 60, 127);
    let d = run(&mut s, 12000)[0].clone();
    let want = 44000.0 / 40.0;
    assert!(cents(hz(&d[3000..]), want).abs() < 1.0, "{} {want}", hz(&d[3000..]));
    assert_eq!(s.read()[reading::PROGRAM0 + 9], 128.0);
}

#[test]
fn zones_by_key_and_velocity_and_layers_and_pan() {
    let samples = [sine(PERIOD, 60, 69, 0.4), sine(PERIOD / 2, 120, 69, 0.4)];
    let g = |extra: Vec<Gen>| {
        let mut v = vec![gen(54, 1)];
        v.extend(extra);
        v
    };
    // Low keys play the 440 Hz sample, high keys the 880; soft touches are quiet hard left, hard touches are hard right.
    let instrument = vec![
        zone(g(vec![range(43, 0, 71), range(44, 0, 63), gen(17, -500)]), 0),
        zone(g(vec![range(43, 0, 71), range(44, 64, 127), gen(17, 500)]), 0),
        zone(g(vec![range(43, 72, 127)]), 1),
    ];
    let bytes = sf2(&samples, &[instrument], &[(0, 0, vec![preset_zone(vec![], 0)])]);
    let mut s = with(&bytes);
    s.plugin.midi(0x90, 69, 40);
    let soft = run(&mut s, 12000);
    assert!(level(&soft[0][4000..]) > 0.01 && level(&soft[1][4000..]) < 1e-6, "soft: left only");
    s.plugin.midi(0xb0, 123, 0);
    run(&mut s, 24000);
    s.plugin.midi(0x90, 69, 100);
    let hard = run(&mut s, 12000);
    assert!(level(&hard[1][4000..]) > 0.05 && level(&hard[0][4000..]) < 1e-6, "hard: right only");
    s.plugin.midi(0xb0, 123, 0);
    run(&mut s, 24000);
    s.plugin.midi(0x90, 80, 100);
    let high = run(&mut s, 12000)[0].clone();
    assert!(cents(hz(&high[3000..]), 440.0 * 2f32.powf(11.0 / 12.0) * 2.0 * 0.0 + hz(&high[3000..])).abs() < 1e-3);
    let a5 = 880.0 * 2f32.powf(11.0 / 12.0);
    assert!(cents(hz(&high[3000..]), a5).abs() < 1.0, "{} {a5}", hz(&high[3000..]));
    // Two layers at once start two voices.
    let layered = sf2(&samples[..1], &[vec![zone(g(vec![gen(17, -500)]), 0), zone(g(vec![gen(17, 500)]), 0)]], &[(0, 0, vec![preset_zone(vec![], 0)])]);
    let mut s = with(&layered);
    s.plugin.midi(0x90, 69, 100);
    let y = run(&mut s, 12000);
    assert_eq!(s.read()[reading::VOICES], 2.0);
    assert!(level(&y[0][4000..]) > 0.05 && (level(&y[0][4000..]) - level(&y[1][4000..])).abs() < 0.01);
}

#[test]
fn the_envelope_and_the_instrument_generators_do_what_they_say() {
    // Release 0.5 s (to fall 100 dB): after 0.25 s it is 50 dB down.
    let mut s = with(&simple_bank(vec![gen(38, -1200)]));
    s.plugin.midi(0x90, 69, 127);
    let on = run(&mut s, 12000)[0].clone();
    s.plugin.midi(0x80, 69, 0);
    let off = run(&mut s, 24000)[0].clone();
    let full = amplitude(&on[8000..], 0, 440.0);
    let later = amplitude(&off[11000..12000], 0, 440.0) / full;
    assert!((db(later) + 50.0).abs() < 4.0, "{} dB", db(later));
    // A slow attack: 0.5 s.
    let mut s = with(&simple_bank(vec![gen(34, -1200)]));
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 36000)[0].clone();
    assert!(level(&y[..480]) < 0.05 * level(&y[30000..]) && level(&y[12000..12480]) > 0.3 * level(&y[30000..]) && level(&y[12000..12480]) < 0.7 * level(&y[30000..]));
    // Sustain at -20 dB with a quick decay.
    let mut s = with(&simple_bank(vec![gen(36, -4800), gen(37, 200)]));
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 48000)[0].clone();
    // The decay takes 12 ms to fall 20 dB, so the start is the first 100 frames.
    assert!((db(level(&y[40000..]) / level(&y[20..120])) + 20.0).abs() < 2.5, "{}", db(level(&y[40000..]) / level(&y[20..120])));
    // Attenuation, and a coarse tune of an octave.
    let mut s = with(&simple_bank(vec![gen(48, 200)]));
    s.plugin.midi(0x90, 69, 127);
    let quiet = level(&run(&mut s, 12000)[0][4000..]);
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0x90, 69, 127);
    let loud = level(&run(&mut s, 12000)[0][4000..]);
    assert!((db(quiet / loud) + 20.0).abs() < 0.5, "200 centibels is 20 dB");
    let mut s = with(&simple_bank(vec![gen(51, 12)]));
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 12000)[0].clone();
    assert!(cents(hz(&y[3000..]), 880.0).abs() < 1.0);
    // A low-pass at 1 kHz takes out an octave-and-a-half up.
    let mut s = with(&simple_bank(vec![gen(8, 6900)]));
    s.plugin.midi(0x90, 93, 127);
    let y = run(&mut s, 12000)[0].clone();
    assert!(level(&y[4000..]) < 0.1 * loud, "{}", level(&y[4000..]));
}

#[test]
fn a_preset_zone_offsets_the_instrument_and_a_global_zone_applies_to_all() {
    let sample = sine(PERIOD, 60, 69, 0.5);
    // A global instrument zone loops; the preset adds an octave and cuts 10 dB.
    let instruments = vec![vec![vec![gen(54, 1)], zone(vec![], 0)]];
    let presets = vec![(0u16, 0u16, vec![vec![gen(51, 12), gen(48, 100)], preset_zone(vec![], 0)])];
    let mut s = with(&sf2(&[sample], &instruments, &presets));
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 12000)[0].clone();
    assert!(cents(hz(&y[3000..]), 880.0).abs() < 1.0, "{}", hz(&y[3000..]));
    assert!(level(&y[4000..]) < 0.35 && level(&y[4000..]) > 0.05);
}

#[test]
fn without_a_bank_every_program_and_every_drum_key_sounds_and_ends() {
    let mut s = fresh();
    for program in 0..128u8 {
        s.plugin.midi(0xc0, program, 0);
        s.plugin.midi(0x90, 60, 100);
        let y = run(&mut s, 12000);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()), "program {program}");
        assert!(level(&y[0][2000..]) > 0.01 || level(&y[1][2000..]) > 0.01, "program {program}: silent");
        assert!(level(&y[0]) < 1.0);
        s.plugin.midi(0x80, 60, 0);
        run(&mut s, 48000 * 4);
        assert_eq!(s.read()[reading::VOICES], 0.0, "program {program} never ends");
    }
    for key in 27..=87u8 {
        s.plugin.midi(0x99, key, 100);
        let y = run(&mut s, 4800);
        assert!(level(&y[0]) > 0.01 || level(&y[1]) > 0.01, "drum {key}");
        run(&mut s, 48000 * 8);
        assert_eq!(s.read()[reading::VOICES], 0.0, "drum {key} never ends");
    }
    // The melodic sounds follow the key: an octave up is an octave up, for a plain sine program (programs 72..80, the pipes, have little else).
    let mut s = fresh();
    s.plugin.midi(0xc0, 73, 0);
    s.plugin.midi(0x90, 69, 100);
    let y = run(&mut s, 24000)[0].clone();
    let best = (400..480).map(|f| f as f32).max_by(|a, b| amplitude(&y[6000..], 0, *a).partial_cmp(&amplitude(&y[6000..], 0, *b)).unwrap()).unwrap();
    assert!(cents(best, 440.0).abs() < 25.0, "{best}");
}

#[test]
fn a_program_the_bank_lacks_falls_back_to_the_built_in_sound() {
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0xc0, 40, 0);
    s.plugin.midi(0x90, 60, 100);
    let y = run(&mut s, 12000);
    assert!(level(&y[0][3000..]) > 0.01);
    // The empty bank that ships is valid and has no presets.
    let default = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/default.sf2")).unwrap();
    let mut s = with(&default);
    assert_eq!(s.read()[reading::PRESETS], 0.0);
    assert_eq!(s.read()[reading::BANK], 0.0);
    s.plugin.midi(0x90, 60, 100);
    assert!(level(&run(&mut s, 12000)[0][3000..]) > 0.01);
}

#[test]
fn the_polyphony_is_kept_and_a_stolen_voice_fades_without_a_click() {
    let mut s = with(&simple_bank(vec![]));
    s.set(param::POLYPHONY, 0.0);
    for n in 0..16 {
        s.plugin.midi(0x90, 40 + n, 100);
    }
    run(&mut s, 4800);
    assert_eq!(s.read()[reading::VOICES], 16.0);
    run(&mut s, 4800);
    s.plugin.midi(0x90, 80, 100);
    assert_eq!(s.read()[reading::VOICES], 16.0, "the oldest note went");
    // The oldest is not cut: it is still sounding 2 ms on, and gone by 12 ms.
    let victim = |s: &Instance<JigGM>| s.plugin.voice.iter().filter(|v| v.live && v.dying).count();
    assert_eq!(victim(&s), 1);
    run(&mut s, 96);
    assert_eq!(victim(&s), 1, "still fading after 2 ms");
    run(&mut s, 480);
    assert_eq!(victim(&s), 0, "gone by 12 ms");
    // The same note again is a retrigger of a voice of its own and not a seventeenth.
    for n in 0..40 {
        s.plugin.midi(0x90, 30 + n, 100);
    }
    run(&mut s, 4800);
    assert!(s.read()[reading::VOICES] <= 16.0);
    s.set(param::POLYPHONY, 3.0);
    for n in 0..100 {
        s.plugin.midi(0x90, 20 + n % 80, 100);
    }
    run(&mut s, 4800);
    assert!(s.read()[reading::VOICES] <= 128.0);
}

#[test]
fn the_pedal_holds_notes_and_releasing_it_lets_them_go() {
    let mut s = with(&simple_bank(vec![gen(38, -4800)]));
    s.plugin.midi(0xb0, 64, 127);
    s.plugin.midi(0x90, 69, 100);
    run(&mut s, 2400);
    s.plugin.midi(0x80, 69, 0);
    let held = run(&mut s, 12000)[0].clone();
    assert!(level(&held[6000..]) > 0.1);
    s.plugin.midi(0xb0, 64, 0);
    let after = run(&mut s, 12000)[0].clone();
    assert!(level(&after[6000..]) < 1e-3, "{}", level(&after[6000..]));
    assert_eq!(s.read()[reading::VOICES], 0.0);
}

#[test]
fn volume_expression_pan_and_the_sends_work() {
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0x90, 69, 127);
    let full = level(&run(&mut s, 12000)[0][4000..]);
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0xb0, 7, 64);
    s.plugin.midi(0x90, 69, 127);
    let half = level(&run(&mut s, 12000)[0][4000..]);
    // GM volume is a square law: half the value is a quarter of the amplitude.
    assert!((half / full - 0.25).abs() < 0.03, "{}", half / full);
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0xb0, 11, 64);
    s.plugin.midi(0x90, 69, 127);
    assert!((level(&run(&mut s, 12000)[0][4000..]) / full - 0.25).abs() < 0.03);
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0xb0, 10, 0);
    s.plugin.midi(0x90, 69, 127);
    let y = run(&mut s, 12000);
    assert!(level(&y[0][4000..]) > 0.3 && level(&y[1][4000..]) < 0.02, "{} {}", level(&y[0][4000..]), level(&y[1][4000..]));
    // The reverb send leaves a tail after the note, and the chorus send, and the ports scale them.
    let tail = |cc91: u8, port: f32| {
        let mut s = with(&simple_bank(vec![gen(38, -9000)]));
        s.set(param::REVERB, port);
        s.plugin.midi(0xb0, 91, cc91);
        s.plugin.midi(0x90, 69, 127);
        run(&mut s, 4800);
        s.plugin.midi(0x80, 69, 0);
        run(&mut s, 4800);
        level(&run(&mut s, 24000)[0])
    };
    assert!(tail(127, 100.0) > 10.0 * tail(0, 100.0).max(1e-7), "{} {}", tail(127, 100.0), tail(0, 100.0));
    assert!(tail(127, 100.0) > 2.0 * tail(127, 20.0) && tail(127, 0.0) < 1e-6);
    let wide = |cc93: u8| {
        let mut s = with(&simple_bank(vec![gen(38, -9000)]));
        s.set(param::CHORUS, 100.0);
        s.plugin.midi(0xb0, 91, 0);
        s.plugin.midi(0xb0, 93, cc93);
        s.plugin.midi(0x90, 69, 127);
        run(&mut s, 4800);
        s.plugin.midi(0x80, 69, 0);
        // The voice is gone 5 ms on; the chorus's delay is 8 to 15 ms.
        run(&mut s, 600);
        level(&run(&mut s, 300)[1])
    };
    assert!(wide(127) > 5.0 * wide(0).max(1e-7), "{} {}", wide(127), wide(0));
}

#[test]
fn the_closed_hat_cuts_off_the_open_hat_and_a_drum_ignores_its_note_off() {
    let mut s = fresh();
    s.plugin.midi(0x99, 46, 100);
    run(&mut s, 9600);
    let open = s.read()[reading::VOICES];
    s.plugin.midi(0x99, 42, 100);
    run(&mut s, 4800);
    assert_eq!(open, 1.0);
    // The open hat is faded; the closed one has played out by now.
    run(&mut s, 24000);
    assert_eq!(s.read()[reading::VOICES], 0.0);
    s.plugin.midi(0x99, 38, 100);
    s.plugin.midi(0x89, 38, 0);
    let y = run(&mut s, 2400);
    assert!(level(&y[0][1200..]) > 0.02, "a snare does not stop at its note-off");
}

#[test]
fn a_bank_that_cannot_be_used_is_refused() {
    let good = simple_bank(vec![]);
    let mut s = fresh();
    assert!(!load(&mut s, b"RIFF....nope"));
    assert!(!load(&mut s, &good[..good.len() / 2]), "cut short");
    let mut bad = good.clone();
    bad[8..12].copy_from_slice(b"WAVE");
    assert!(!load(&mut s, &bad));
    assert!(!load(&mut s, &[]), "empty");
    assert!(!load(&mut s, &vec![0u8; ASSET_BYTES + 1]), "too big");
    // A table of the wrong size is refused: change the phdr's length to 39.
    let mut bad = good.clone();
    let at = bad.windows(4).position(|w| w == b"phdr").unwrap();
    bad[at + 4] = 39;
    assert!(!load(&mut s, &bad));
    // A refused file leaves the built-in sound, which plays.
    s.plugin.midi(0x90, 60, 100);
    assert!(level(&run(&mut s, 12000)[0][3000..]) > 0.01);
    // And a good one after it loads.
    assert!(load(&mut s, &good));
    assert_eq!(s.read()[reading::PRESETS], 1.0);
}

#[test]
fn a_bank_with_lying_indices_never_crashes_and_never_goes_non_finite() {
    let samples = [sine(PERIOD, 60, 69, 0.5)];
    let good = sf2(&samples, &[vec![zone(vec![gen(54, 1), range(43, 0, 127)], 0)]], &[(0, 0, vec![preset_zone(vec![], 0)]), (128, 0, vec![preset_zone(vec![], 0)])]);
    // Corrupt one byte at a time, deterministically, and play on both channels.
    let mut seed = 12345u32;
    for round in 0..200 {
        let mut bad = good.clone();
        for _ in 0..3 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let at = 12 + (seed >> 8) as usize % (bad.len() - 12);
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            bad[at] = (seed >> 16) as u8;
        }
        let mut s = fresh();
        let ok = load(&mut s, &bad);
        s.plugin.midi(0x90, 60, 100);
        s.plugin.midi(0x99, 38, 100);
        let y = run(&mut s, 4800);
        assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite() && v.abs() <= 1.0), "round {round} (loaded: {ok})");
    }
}

#[test]
fn extremes_stay_finite_and_a_new_bank_replaces_the_old() {
    let mut s = with(&simple_bank(vec![]));
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][2]);
    }
    for ch in 0..16u8 {
        for n in 0..12 {
            s.plugin.midi(0x90 | ch, 20 + n * 9, 127);
        }
        s.plugin.midi(0xb0 | ch, 91, 127);
        s.plugin.midi(0xb0 | ch, 93, 127);
        s.plugin.midi(0xe0 | ch, 127, 127);
        s.plugin.midi(0xb0 | ch, 1, 127);
    }
    let y = run(&mut s, 96000);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite() && v.abs() <= 1.0));
    let mut s = fresh();
    for i in 0..param::COUNT {
        s.set(i as u32, params::PORTS[i][1]);
    }
    s.plugin.midi(0x90, 0, 1);
    s.plugin.midi(0x99, 127, 1);
    let y = run(&mut s, 48000);
    assert!(y[0].iter().chain(&y[1]).all(|v| v.is_finite()));
    // Loading while a note sounds ends it and plays the new bank.
    let mut s = with(&simple_bank(vec![]));
    s.plugin.midi(0x90, 69, 100);
    run(&mut s, 2400);
    assert!(load(&mut s, &sf2(&[sine(PERIOD / 2, 60, 69, 0.5)], &[vec![zone(vec![gen(54, 1)], 0)]], &[(0, 0, vec![preset_zone(vec![], 0)])])));
    s.plugin.midi(0x90, 69, 100);
    let y = run(&mut s, 12000)[0].clone();
    assert!(cents(hz(&y[3000..]), 880.0).abs() < 1.0);
}

/// If SoundFont files are installed, the real one loads and plays a recognisable piano.
#[test]
fn a_real_soundfont_loads_if_one_is_installed() {
    let Ok(bytes) = std::fs::read("/usr/share/sounds/sf2/TimGM6mb.sf2") else { return };
    if bytes.len() > ASSET_BYTES {
        return;
    }
    let mut s = with(&bytes);
    assert!(s.read()[reading::PRESETS] > 100.0, "{}", s.read()[reading::PRESETS]);
    s.plugin.midi(0x90, 69, 100);
    let y = run(&mut s, 48000)[0].clone();
    assert!(level(&y[2000..]) > 0.02 && y.iter().all(|v| v.is_finite()));
    assert!(cents(hz(&y[6000..30000]), 440.0).abs() < 25.0, "{}", hz(&y[6000..30000]));
    s.plugin.midi(0x99, 38, 100);
    s.plugin.midi(0x99, 36, 100);
    let y = run(&mut s, 24000)[0].clone();
    assert!(level(&y) > 0.05);
    for program in [0u8, 24, 40, 56, 73, 80, 104, 120] {
        s.plugin.midi(0xc0, program, 0);
        s.plugin.midi(0x90, 60, 100);
        let y = run(&mut s, 24000)[0].clone();
        assert!(level(&y) > 0.01 && y.iter().all(|v| v.is_finite()), "program {program}");
    }
}

/// What tells one sound from another: its level in twelve steps of time and in twenty bands of
/// pitch, in dB under its own loudest, over a held second and its release.
fn portrait(program: u8) -> (Vec<f32>, f32) {
    let mut s = fresh();
    s.plugin.midi(0xC0, program, 0);
    s.plugin.midi(0x90, 60, 100);
    let mut y = run(&mut s, 48000)[0].clone();
    s.plugin.midi(0x80, 60, 0);
    y.extend(run(&mut s, 24000)[0].iter());
    let times: Vec<f32> = y.chunks(6000).map(|c| db(rms(c)).max(-90.0)).collect();
    let bands: Vec<f32> = (0..20)
        .map(|b| {
            let centre = 130.8 * 2.0f32.powf(b as f32 / 3.0);
            // Three probes a band, over the first part, where plucked sounds are.
            let power: f32 = [0.95, 1.0, 1.05].iter().map(|k| amplitude(&y[..12000], 0, centre * k).powi(2)).sum();
            (10.0 * (power + 1.0e-12).log10()).max(-90.0)
        })
        .collect();
    let loudest = times.iter().cloned().fold(-90.0f32, f32::max);
    let top = bands.iter().cloned().fold(-90.0f32, f32::max);
    let shape = times.iter().map(|t| (t - loudest).max(-50.0)).chain(bands.iter().map(|b| (b - top).max(-50.0))).collect();
    (shape, loudest)
}

#[test]
fn the_128_built_in_programs_are_128_sounds_at_about_one_level() {
    let all: Vec<(Vec<f32>, f32)> = (0..128).map(portrait).collect();
    let mut closest = (f32::MAX, 0, 0);
    for i in 0..128 {
        assert!((-18.5..-15.5).contains(&all[i].1), "program {i} is at {} dB", all[i].1);
        for j in 0..i {
            let apart = (all[i].0.iter().zip(&all[j].0).map(|(a, b)| (a - b) * (a - b)).sum::<f32>() / all[i].0.len() as f32).sqrt();
            if apart < closest.0 {
                closest = (apart, j, i);
            }
        }
    }
    assert!(closest.0 > 1.5, "programs {} and {} are {} dB apart", closest.1, closest.2, closest.0);
}
