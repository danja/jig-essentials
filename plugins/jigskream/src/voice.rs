// plugins/jigskream/src/voice.rs
//
// The talking stage, one channel. The input's own fundamental modulates a
// short delay (FM that stays in tune), a drive that ignores level makes an
// uneven pulse holding every harmonic, five moving band-passes make a vowel of
// it, a second drive snarls, and two bands are squeezed towards one level. The
// low end is the clean input's. After Downspout's Skream (MIT).

use core::f64::consts::{FRAC_1_SQRT_2, LN_2, PI};
use jig_dsp::shaper::Tanh;
use jig_dsp::{FractionalDelay, Svf};

pub const FORMANTS: usize = 5;
/// Bass-voice formants for OO OH AH EH EE, after the table in the Csound manual.
pub const FREQUENCY: [[f64; FORMANTS]; 5] = [
    [350.0, 600.0, 2400.0, 2675.0, 2950.0],
    [400.0, 750.0, 2400.0, 2600.0, 2900.0],
    [600.0, 1040.0, 2250.0, 2450.0, 2750.0],
    [400.0, 1620.0, 2400.0, 2800.0, 3100.0],
    [250.0, 1750.0, 2600.0, 3050.0, 3340.0],
];
/// Far flatter than a singer's, whose upper formants are up to 40 dB down: the mouth has to be heard over a wall of harmonics.
const LEVEL: [[f64; FORMANTS]; 5] = [
    [1.0, 0.75, 0.06, 0.05, 0.04],
    [1.0, 0.95, 0.14, 0.12, 0.08],
    [1.0, 1.25, 0.65, 0.55, 0.35],
    [0.8, 1.55, 1.25, 0.9, 0.6],
    [0.5, 1.7, 1.7, 1.4, 1.0],
];
const Q: [f64; FORMANTS] = [5.0, 8.0, 10.0, 11.0, 11.0];

const SPLIT_HZ: f64 = 110.0;
const FUNDAMENTAL_HZ: f64 = 160.0;
const TILT_HZ: f64 = 1800.0;
/// The pulse is lifted 6 dB an octave above this, which evens out its own slope.
const EMPHASIS_HZ: f64 = 450.0;
/// The lift stops here. It would otherwise go on to the oversampled rate's own limit, and the drives after it
/// would level themselves on what nobody hears, so that Oversampling changed the balance.
const EMPHASIS_TOP_HZ: f64 = 18000.0;
const DELAY_SECONDS: f64 = 0.0013;
const FM_SECONDS: f64 = 0.0011;
/// Enough for the delay at 4x a 192 kHz rate.
const DELAY: usize = 2048;

/// What a tick makes from the settings, shared by the channels.
#[derive(Clone, Copy, Default)]
pub struct Tone {
    formant_g: [f64; FORMANTS],
    formant_gain: [f64; FORMANTS],
    split: f64,
    fundamental: f64,
    tilt: f64,
    attack: f64,
    release: f64,
    band_release: f64,
    rattle_smooth: f64,
    emphasis: f64,
    emphasis_smooth: f64,
    centre: f64,
    fm: f64,
    rattle: f64,
    smash: f64,
}

/// A formant's frequency in Hz for a mouth position from 0 to 1 and a shift in semitones.
pub fn formant(i: usize, position: f64, size: f64) -> f64 {
    let (vowel, part) = place(position);
    let (a, b) = (FREQUENCY[vowel][i], FREQUENCY[vowel + 1][i]);
    a * libm::exp(part * libm::log(b / a) + size / 12.0 * LN_2)
}

fn place(position: f64) -> (usize, f64) {
    let p = position.clamp(0.0, 1.0) * 4.0;
    let vowel = (p as usize).min(3);
    (vowel, p - vowel as f64)
}

impl Tone {
    /// `throat` and `smash` run from 0 to 1, `size` is in semitones and `fs` is the rate the stage runs at.
    pub fn set(&mut self, position: f64, size: f64, throat: f64, smash: f64, fs: f64) {
        let g = |hz: f64| libm::tan(PI * hz.clamp(10.0, 0.45 * fs) / fs);
        let smooth = |seconds: f64| libm::exp(-1.0 / (seconds * fs));
        let (vowel, part) = place(position);
        for i in 0..FORMANTS {
            self.formant_g[i] = g(formant(i, position, size));
            let level = LEVEL[vowel][i] + (LEVEL[vowel + 1][i] - LEVEL[vowel][i]) * part;
            // Alternating signs keep the dips between neighbours deep.
            self.formant_gain[i] = if i % 2 == 0 { level } else { -level };
        }
        self.split = g(SPLIT_HZ);
        self.fundamental = g(FUNDAMENTAL_HZ);
        self.tilt = g(TILT_HZ);
        self.attack = smooth(0.0015);
        self.release = smooth(0.060);
        self.band_release = smooth(0.035);
        self.rattle_smooth = smooth(0.0012);
        self.emphasis = fs / (2.0 * PI * EMPHASIS_HZ);
        self.emphasis_smooth = libm::exp(-2.0 * PI * EMPHASIS_TOP_HZ / fs);
        self.centre = DELAY_SECONDS * fs;
        self.fm = throat * throat * FM_SECONDS * fs;
        self.rattle = (throat - 0.5).max(0.0) * 1.7;
        self.smash = smash;
    }
}

/// Valid as zeros.
pub struct Voice {
    split: [Svf; 4],
    sub: [Svf; 2],
    fundamental: [Svf; 2],
    formants: [Svf; FORMANTS],
    tilt: Svf,
    delay: FractionalDelay<DELAY>,
    level: f64,
    fundamental_level: f64,
    bank_level: f64,
    body_level: f64,
    edge_level: f64,
    rattle: f64,
    last_pulse: f64,
    slope: f64,
    high_half: bool,
    flip: bool,
    drive: Tanh,
    snarl: Tanh,
}

#[inline]
fn follow(level: &mut f64, x: f64, attack: f64, release: f64) {
    let a = libm::fabs(x);
    *level = a + (*level - a) * if a > *level { attack } else { release };
}

/// Two Butterworth sections, a fourth-order Linkwitz-Riley half.
#[inline]
fn low(f: &mut [Svf], g: f64, x: f64) -> f64 {
    f[0].set(g, FRAC_1_SQRT_2);
    f[1].set(g, FRAC_1_SQRT_2);
    let y = f[0].process(x).low;
    f[1].process(y).low
}

#[inline]
fn high(f: &mut [Svf], g: f64, x: f64) -> f64 {
    f[0].set(g, FRAC_1_SQRT_2);
    f[1].set(g, FRAC_1_SQRT_2);
    let y = f[0].process(x).high;
    f[1].process(y).high
}

impl Voice {
    pub fn reset(&mut self) {
        // In place: a debug build would put the delay on the stack to assign it.
        // Safety: every field is valid as zeros.
        unsafe { core::ptr::write_bytes(self as *mut Self, 0, 1) };
    }

    /// `x` is the scream filter's output and `dry` the input before it; `amount` and `sub` run from 0 to 1.
    #[inline]
    pub fn process(&mut self, x: f64, dry: f64, amount: f64, sub: f64, t: &Tone) -> f64 {
        let (first, second) = self.split.split_at_mut(2);
        let below = low(first, t.split, x);
        let above = high(second, t.split, x);
        let clean = low(&mut self.sub, t.split, dry);

        let wave = low(&mut self.fundamental, t.fundamental, dry);
        follow(&mut self.fundamental_level, wave, t.attack, t.release);
        let wave = (wave / (self.fundamental_level + 1.0e-4)).clamp(-1.0, 1.0);
        // Turned over once a cycle, so what it gates is an octave down.
        if !self.high_half && wave > 0.3 {
            self.high_half = true;
            self.flip = !self.flip;
        } else if self.high_half && wave < -0.3 {
            self.high_half = false;
        }
        let gate = if self.flip { 1.0 } else { 0.0 };
        self.rattle = gate + (self.rattle - gate) * t.rattle_smooth;

        // Some of the low end keeps a pure sine growling.
        self.delay.push((x * 0.35 + above) as f32);
        let voiced = self.delay.read((t.centre + t.fm * wave) as f32) as f64;

        follow(&mut self.level, voiced, t.attack, t.release);
        let steady = voiced / (self.level + 1.0e-3);
        let pulse = self.drive.process((6.0 + 16.0 * amount) * (steady - 0.3)) * (1.0 - t.rattle * self.rattle);

        let slope = t.emphasis * (pulse - self.last_pulse);
        self.last_pulse = pulse;
        self.slope = slope + (self.slope - slope) * t.emphasis_smooth;
        let bright = pulse + self.slope;

        // A little breath between the formants.
        let mut bank = 0.035 * bright;
        for (i, f) in self.formants.iter_mut().enumerate() {
            f.set(t.formant_g[i], 0.5 / Q[i]);
            bank += t.formant_gain[i] / Q[i] * f.process(bright).band;
        }

        follow(&mut self.bank_level, bank, t.attack, t.release);
        let snarl = self.snarl.process((1.5 + 2.5 * amount) * bank / (self.bank_level + 0.02));

        self.tilt.set(t.tilt, FRAC_1_SQRT_2);
        let body = self.tilt.process(snarl).low;
        let edge = snarl - body;
        follow(&mut self.body_level, body, t.attack, t.band_release);
        follow(&mut self.edge_level, edge, t.attack, t.band_release);
        let pull = |to: f64, level: f64| libm::exp(0.75 * t.smash * libm::log(to / level.max(0.03)));
        let squeezed = body * pull(0.55, self.body_level) + edge * pull(0.60, self.edge_level);

        // The input's own level comes back, less of it the harder the squeeze; silence stays silent.
        let level = self.level.min(1.0);
        let open = level / (level + 0.004);
        let dynamics = libm::exp(0.8 * (1.0 - t.smash) * libm::log(level + 1.0e-6));
        let voice = 0.8 * libm::tanh(squeezed) * dynamics * open * open;

        below + (clean * sub * 1.25 - below) * amount + above + (voice - above) * amount
    }

    pub fn flush(&mut self) {
        for f in self.split.iter_mut().chain(&mut self.sub).chain(&mut self.fundamental).chain(&mut self.formants).chain([&mut self.tilt]) {
            f.flush();
        }
        for v in [&mut self.level, &mut self.fundamental_level, &mut self.bank_level, &mut self.body_level, &mut self.edge_level, &mut self.rattle, &mut self.slope] {
            if libm::fabs(*v) < 1.0e-12 {
                *v = 0.0;
            }
        }
    }
}
