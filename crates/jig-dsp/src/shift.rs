// crates/jig-dsp/src/shift.rs

//! Pitch shifting, two ways. `LiveShifter` reads two taps of a delay line
//! that sweep at a different rate from the writing, cross-faded by a
//! sine-squared window: about 10 ms of latency, no formant control. The
//! `PhaseVocoder` works on an STFT (stft.rs): it moves each bin's energy to
//! the bin of the shifted frequency with phases that carry on from frame to
//! frame, and can take the spectral envelope (from the cepstrum) off first and
//! put it back, moved or not, so a voice keeps its character. Both are valid
//! as zeros once `init` has run.

use crate::delay::FractionalDelay;
use crate::fft::Fft;
use crate::stft::Stft;

/// The sweep window of `LiveShifter`, in milliseconds.
pub const LIVE_WINDOW_MS: f32 = 20.0;

pub struct LiveShifter<const N: usize> {
    line: FractionalDelay<N>,
    phase: f64,
    window: f64,
    wanted: f64,
}

/// How fast the window may change, in samples per sample: quick enough to follow a
/// voice's vibrato, slow enough that the pitch it adds while moving is a few cents.
const WINDOW_SLEW: f64 = 0.005;

impl<const N: usize> LiveShifter<N> {
    pub fn init(&mut self, rate: f32) {
        self.init_window(rate, LIVE_WINDOW_MS);
    }

    /// As `init`, with a sweep window of `ms`: longer splices less often and delays more.
    pub fn init_window(&mut self, rate: f32, ms: f32) {
        self.window = ((ms * 0.001 * rate) as f64).clamp(64.0, FractionalDelay::<N>::max_delay() as f64);
        self.wanted = self.window;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.line.reset();
        self.phase = 0.5;
    }

    /// Ask for another window, in samples. When it is twice a whole number of periods of
    /// the sound, the two taps are in step and nothing combs: JigTune does this.
    pub fn set_window(&mut self, samples: f64) {
        self.wanted = samples.clamp(64.0, FractionalDelay::<N>::max_delay() as f64);
    }

    /// Samples from input to output when the ratio is 1.
    pub fn latency(&self) -> usize {
        (0.5 * self.window) as usize
    }

    /// Shift by `ratio` (2 is an octave up). At 1 the output is the input delayed by `latency`.
    #[inline]
    pub fn process(&mut self, x: f32, ratio: f64) -> f32 {
        self.line.push(x);
        self.window += (self.wanted - self.window).clamp(-WINDOW_SLEW, WINDOW_SLEW);
        if libm::fabs(ratio - 1.0) < 1.0e-9 {
            // Settle back to the one-tap position, so that leaving ratio 1 is smooth.
            self.phase += (0.5 - self.phase) * 0.001;
            if libm::fabs(self.phase - 0.5) < 1.0e-6 {
                self.phase = 0.5;
                return self.line.read(self.latency() as f32);
            }
        } else {
            self.phase += (1.0 - ratio) / self.window;
            self.phase -= libm::floor(self.phase);
        }
        let other = if self.phase >= 0.5 { self.phase - 0.5 } else { self.phase + 0.5 };
        let (a, b) = (libm::sin(core::f64::consts::PI * self.phase), libm::sin(core::f64::consts::PI * other));
        let (ga, gb) = (a * a, b * b);
        let max = FractionalDelay::<N>::max_delay() as f64;
        (ga * self.line.read((self.phase * self.window).clamp(1.0, max) as f32) as f64 + gb * self.line.read((other * self.window).clamp(1.0, max) as f32) as f64) as f32
    }
}

const TWO_PI: f64 = 2.0 * core::f64::consts::PI;
const OVERSAMPLE: f64 = 4.0;

struct Bins<const B: usize> {
    last_phase: [f64; B],
    sum_phase: [f64; B],
    magnitude: [f64; B],
    freq: [f64; B],
    out_magnitude: [f64; B],
    out_freq: [f64; B],
    envelope: [f64; B],
}

pub struct PhaseVocoder<const N: usize, const H: usize, const B: usize> {
    stft: Stft<N, H>,
    cepstrum: Fft<N, H>,
    bins: Bins<B>,
    re: [f32; N],
    im: [f32; N],
}

impl<const N: usize, const H: usize, const B: usize> PhaseVocoder<N, H, B> {
    pub const LATENCY: usize = Stft::<N, H>::LATENCY;

    pub fn init(&mut self) {
        assert!(B == H + 1);
        self.stft.init();
        self.cepstrum.init();
        self.reset();
    }

    pub fn reset(&mut self) {
        self.stft.reset();
        self.bins.last_phase.fill(0.0);
        self.bins.sum_phase.fill(0.0);
    }

    /// One sample through, shifted by `ratio`; with `formants` the spectral envelope stays
    /// where it was, scaled by `formant_ratio` (1 leaves it alone). `lifter` is how many
    /// cepstral coefficients make the envelope: more follows it more closely.
    #[inline]
    pub fn process(&mut self, x: f32, ratio: f64, formants: bool, formant_ratio: f64, lifter: usize) -> f32 {
        let (cepstrum, bins, re_scratch, im_scratch) = (&self.cepstrum, &mut self.bins, &mut self.re, &mut self.im);
        self.stft.process(x, |re, im| frame::<N, H, B>(re, im, cepstrum, bins, re_scratch, im_scratch, ratio, formants, formant_ratio, lifter))
    }
}

fn frame<const N: usize, const H: usize, const B: usize>(
    re: &mut [f32; N],
    im: &mut [f32; N],
    cepstrum: &Fft<N, H>,
    bins: &mut Bins<B>,
    cre: &mut [f32; N],
    cim: &mut [f32; N],
    ratio: f64,
    formants: bool,
    formant_ratio: f64,
    lifter: usize,
) {
    let expected = TWO_PI / OVERSAMPLE;
    // Analysis: each bin's magnitude and its true frequency, in bins.
    for k in 0..B {
        let (r, i) = (re[k] as f64, im[k] as f64);
        let magnitude = libm::sqrt(r * r + i * i);
        let phase = libm::atan2(i, r);
        let mut delta = phase - bins.last_phase[k] - k as f64 * expected;
        bins.last_phase[k] = phase;
        delta -= TWO_PI * libm::round(delta / TWO_PI);
        bins.magnitude[k] = magnitude;
        bins.freq[k] = k as f64 + delta * OVERSAMPLE / TWO_PI;
    }

    // Nothing to shift: leave the spectrum alone, so the output is the input delayed, and
    // keep the synthesis phase on the real one so that leaving this state makes no click.
    if ratio == 1.0 && formant_ratio == 1.0 {
        bins.sum_phase[..B].copy_from_slice(&bins.last_phase[..B]);
        return;
    }

    // The envelope, from the cepstrum of the log magnitude.
    if formants {
        for k in 0..N {
            let m = bins.magnitude[if k < B { k } else { N - k }];
            cre[k] = libm::log(m + 1.0e-9) as f32;
            cim[k] = 0.0;
        }
        cepstrum.inverse(cre, cim);
        for n in 0..N {
            // Keep the first `lifter` quefrencies and their mirror.
            let keep = n < lifter || n > N - lifter;
            if !keep {
                cre[n] = 0.0;
            }
            cim[n] = 0.0;
        }
        cepstrum.forward(cre, cim);
        for k in 0..B {
            bins.envelope[k] = libm::exp(cre[k] as f64);
        }
    }

    // Shift: each bin's energy goes to the bin of its shifted frequency.
    bins.out_magnitude.fill(0.0);
    bins.out_freq.fill(0.0);
    for k in 0..B {
        let j = libm::round(k as f64 * ratio) as usize;
        if j < B {
            let m = if formants { bins.magnitude[k] / (bins.envelope[k] + 1.0e-12) } else { bins.magnitude[k] };
            bins.out_magnitude[j] += m;
            bins.out_freq[j] = bins.freq[k] * ratio;
        }
    }

    // Synthesis: carry each bin's phase on at its own frequency.
    for k in 0..B {
        let mut magnitude = bins.out_magnitude[k];
        if formants {
            // The envelope at the frequency this bin now stands for.
            let source = k as f64 / formant_ratio;
            let lo = libm::floor(source) as usize;
            let frac = source - lo as f64;
            let e = if lo + 1 < B { bins.envelope[lo] * (1.0 - frac) + bins.envelope[lo + 1] * frac } else if lo < B { bins.envelope[lo] } else { 0.0 };
            magnitude *= e;
        }
        let deviation = (bins.out_freq[k] - k as f64) * TWO_PI / OVERSAMPLE + k as f64 * expected;
        bins.sum_phase[k] += deviation;
        bins.sum_phase[k] -= TWO_PI * libm::floor(bins.sum_phase[k] / TWO_PI);
        re[k] = (magnitude * libm::cos(bins.sum_phase[k])) as f32;
        im[k] = (magnitude * libm::sin(bins.sum_phase[k])) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48000.0;

    fn zeroed<T>() -> Box<T> {
        // SAFETY: both types are valid as zeros, once init has run.
        unsafe { Box::new(core::mem::zeroed()) }
    }

    /// The frequency of a sine-like signal by the span of its rising zero crossings.
    fn frequency(y: &[f32]) -> f64 {
        let crossings: Vec<usize> = (1..y.len()).filter(|&n| y[n - 1] < 0.0 && y[n] >= 0.0).collect();
        // Interpolate each crossing, then use the first and the last.
        let at = |n: usize| n as f64 - 1.0 + (0.0 - y[n - 1] as f64) / (y[n] as f64 - y[n - 1] as f64);
        let (a, b) = (at(crossings[0]), at(*crossings.last().unwrap()));
        (crossings.len() - 1) as f64 / (b - a) * RATE
    }

    fn cents(a: f64, b: f64) -> f64 {
        1200.0 * libm::log2(a / b)
    }

    #[test]
    fn the_live_shifter_is_a_delay_at_ratio_one_and_shifts_a_sine_exactly() {
        let mut s: Box<LiveShifter<8192>> = zeroed();
        s.init(RATE as f32);
        let x = |n: usize| libm::sin(2.0 * core::f64::consts::PI * 200.0 * n as f64 / RATE) as f32;
        let y: Vec<f32> = (0..4000).map(|n| s.process(x(n), 1.0)).collect();
        let l = s.latency();
        assert!((l + 10..4000).all(|n| (y[n] - x(n - l)).abs() < 1.0e-4));
        // 200 Hz is two whole cycles in the half window between the two taps, so they stay
        // in step while they cross-fade. Any other pitch has the two taps partly cancel as
        // they change places: the comb of a delay-line shifter, and why JigPitch's Live mode
        // is for playing through, not for mixing.
        let ratio = libm::pow(2.0, 7.0 / 12.0);
        let y: Vec<f32> = (0..96000).map(|n| s.process(x(n), ratio)).collect();
        let hz = frequency(&y[48000..]);
        assert!(cents(hz, 200.0 * ratio).abs() < 2.0, "{hz}");
    }

    #[test]
    fn the_phase_vocoder_shifts_a_sine_to_within_a_few_cents() {
        for semitones in [7.0, -5.0, 12.0] {
            let mut s: Box<PhaseVocoder<2048, 1024, 1025>> = zeroed();
            s.init();
            let ratio = libm::pow(2.0, semitones / 12.0);
            let x = |n: usize| (0.5 * libm::sin(2.0 * core::f64::consts::PI * 220.0 * n as f64 / RATE)) as f32;
            let y: Vec<f32> = (0..96000).map(|n| s.process(x(n), ratio, false, 1.0, 40)).collect();
            let hz = frequency(&y[48000..]);
            assert!(cents(hz, 220.0 * ratio).abs() < 8.0, "{semitones}: {hz}");
        }
    }

    #[test]
    fn at_ratio_one_the_vocoder_is_the_input_delayed() {
        let mut s: Box<PhaseVocoder<2048, 1024, 1025>> = zeroed();
        s.init();
        let x = |n: usize| {
            let t = n as f64 / RATE;
            (0.3 * libm::sin(2.0 * core::f64::consts::PI * 220.0 * t) + 0.2 * libm::sin(2.0 * core::f64::consts::PI * 1370.0 * t)) as f32
        };
        let y: Vec<f32> = (0..30000).map(|n| s.process(x(n), 1.0, false, 1.0, 40)).collect();
        let l = PhaseVocoder::<2048, 1024, 1025>::LATENCY;
        let (mut e, mut sig) = (0.0f64, 0.0f64);
        for n in 12000..30000 {
            e += ((y[n] - x(n - l)) as f64).powi(2);
            sig += (x(n - l) as f64).powi(2);
        }
        assert!(10.0 * libm::log10(e / sig) < -90.0, "{} dB", 10.0 * libm::log10(e / sig));
    }
}
