// plugins/jigmeter/src/lib.rs
//
// JigMeter: passes stereo audio through untouched and measures it.
//
// Per sample it runs the true-peak detector, the K-weighted loudness meter,
// and exponential RMS and correlation sums. Nothing is reported per sample:
// the processor calls jig_take_readings about ten times a second, which fills
// a small array of readings and starts the next interval's peaks. The
// integrated and range figures walk a histogram, so they are computed there
// and not per sample.
//
// ABI: jig:Abi1, plus jig_take_readings, jig_readings_ptr and
// jig_readings_count. Parameter indices match profile.json and
// jigmeter-processor.js; readings indices match ui/index.html (see
// tests/jigmeter.test.js).

#![cfg_attr(target_arch = "wasm32", no_std)]

use jig_dsp::{Loudness, StateCell, TruePeak};

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const MAX_FRAMES: usize = 128;
const CHANNELS: usize = 2;
/// Time constant of the RMS and correlation averages.
const AVERAGE_SECONDS: f64 = 0.3;

pub mod param {
    pub const RESET: u32 = 0;
    pub const TARGET: u32 = 1;
}

/// What each slot of the readings array holds. Levels are linear amplitude,
/// loudness is LUFS, range is LU; -inf means nothing measured yet, and NaN
/// correlation means silence.
pub mod reading {
    pub const PEAK_LEFT: usize = 0;
    pub const PEAK_RIGHT: usize = 1;
    pub const TRUE_PEAK_MAX: usize = 2;
    pub const MOMENTARY: usize = 3;
    pub const SHORT_TERM: usize = 4;
    pub const INTEGRATED: usize = 5;
    pub const RANGE: usize = 6;
    pub const MOMENTARY_MAX: usize = 7;
    pub const CORRELATION: usize = 8;
    pub const RMS_LEFT: usize = 9;
    pub const RMS_RIGHT: usize = 10;
    pub const SAMPLE_PEAK_MAX: usize = 11;
    pub const COUNT: usize = 12;
}

struct State {
    input: [[f32; MAX_FRAMES]; CHANNELS],
    output: [[f32; MAX_FRAMES]; CHANNELS],
    loudness: Loudness,
    true_peak: [TruePeak; CHANNELS],
    interval_peak: [f32; CHANNELS],
    true_peak_max: f32,
    sample_peak_max: f32,
    average: f64,
    squares: [f64; CHANNELS],
    product: f64,
    last_reset: f32,
    readings: [f32; reading::COUNT],
}

impl State {
    fn new() -> Self {
        Self {
            input: [[0.0; MAX_FRAMES]; CHANNELS],
            output: [[0.0; MAX_FRAMES]; CHANNELS],
            loudness: Loudness::new(),
            true_peak: [TruePeak::new(), TruePeak::new()],
            interval_peak: [0.0; CHANNELS],
            true_peak_max: 0.0,
            sample_peak_max: 0.0,
            average: 0.0,
            squares: [0.0; CHANNELS],
            product: 0.0,
            last_reset: f32::NAN,
            readings: [f32::NEG_INFINITY; reading::COUNT],
        }
    }

    fn init(&mut self, sample_rate: f32) {
        let rate = if sample_rate > 0.0 { sample_rate as f64 } else { 48000.0 };
        self.loudness.set_rate(rate);
        self.average = libm::exp(-1.0 / (AVERAGE_SECONDS * rate));
        self.reset();
    }

    fn reset(&mut self) {
        self.loudness.reset();
        for tp in self.true_peak.iter_mut() {
            tp.reset();
        }
        self.interval_peak = [0.0; CHANNELS];
        self.true_peak_max = 0.0;
        self.sample_peak_max = 0.0;
        self.squares = [0.0; CHANNELS];
        self.product = 0.0;
    }

    fn set_param(&mut self, index: u32, value: f32) {
        if index == param::RESET {
            // Any change starts the measurement again, so the generated
            // panel's switch works as a reset: flip it either way. The first
            // value the host sends is its default, not a request.
            if !self.last_reset.is_nan() && value != self.last_reset {
                self.reset();
            }
            self.last_reset = value;
        }
        // Target is for the interface only: it changes no measurement.
    }

    fn process(&mut self, frames: usize) {
        let frames = frames.min(MAX_FRAMES);
        let a = self.average;
        let b = 1.0 - a;
        for n in 0..frames {
            let l = self.input[0][n];
            let r = self.input[1][n];
            self.output[0][n] = l;
            self.output[1][n] = r;

            self.loudness.process(l, r);
            let tl = self.true_peak[0].process(l);
            let tr = self.true_peak[1].process(r);
            self.interval_peak[0] = self.interval_peak[0].max(tl);
            self.interval_peak[1] = self.interval_peak[1].max(tr);
            self.sample_peak_max = self.sample_peak_max.max(libm::fabsf(l)).max(libm::fabsf(r));

            let (l, r) = (l as f64, r as f64);
            self.squares[0] = a * self.squares[0] + b * l * l;
            self.squares[1] = a * self.squares[1] + b * r * r;
            self.product = a * self.product + b * l * r;
        }
        // Flush denormals in the averages' tails after silence.
        for s in self.squares.iter_mut() {
            if *s < 1.0e-30 {
                *s = 0.0;
            }
        }
        if libm::fabs(self.product) < 1.0e-30 {
            self.product = 0.0;
        }
    }

    fn take_readings(&mut self) {
        let r = &mut self.readings;
        r[reading::PEAK_LEFT] = self.interval_peak[0];
        r[reading::PEAK_RIGHT] = self.interval_peak[1];
        self.true_peak_max = self.true_peak_max.max(self.interval_peak[0]).max(self.interval_peak[1]);
        r[reading::TRUE_PEAK_MAX] = self.true_peak_max;
        self.interval_peak = [0.0; CHANNELS];

        r[reading::MOMENTARY] = self.loudness.momentary() as f32;
        r[reading::SHORT_TERM] = self.loudness.short_term() as f32;
        r[reading::INTEGRATED] = self.loudness.integrated() as f32;
        r[reading::RANGE] = self.loudness.range() as f32;
        r[reading::MOMENTARY_MAX] = self.loudness.momentary_max() as f32;

        let power = self.squares[0] * self.squares[1];
        r[reading::CORRELATION] = if power > 1.0e-20 { (self.product / libm::sqrt(power)) as f32 } else { f32::NAN };
        r[reading::RMS_LEFT] = libm::sqrt(self.squares[0]) as f32;
        r[reading::RMS_RIGHT] = libm::sqrt(self.squares[1]) as f32;
        r[reading::SAMPLE_PEAK_MAX] = self.sample_peak_max;
    }
}

static STATE: StateCell<State> = StateCell::new();

fn state() -> &'static mut State {
    // Built on first use, which is jig_init, before the processor reports
    // ready: TruePeak computes its coefficients here, never on the audio path.
    // Safety: each exported function takes this once, on the module's only
    // thread.
    unsafe { STATE.get(State::new) }
}

#[no_mangle]
pub extern "C" fn jig_init(sample_rate: f32) {
    state().init(sample_rate);
}

#[no_mangle]
pub extern "C" fn jig_max_frames() -> u32 {
    MAX_FRAMES as u32
}

#[no_mangle]
pub extern "C" fn jig_input_ptr(channel: u32) -> *mut f32 {
    state().input[(channel as usize).min(CHANNELS - 1)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_output_ptr(channel: u32) -> *mut f32 {
    state().output[(channel as usize).min(CHANNELS - 1)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_set_param(index: u32, value: f32) {
    state().set_param(index, value);
}

#[no_mangle]
pub extern "C" fn jig_process(frames: u32) {
    state().process(frames as usize);
}

/// Fill the readings array and start the next interval's peaks.
#[no_mangle]
pub extern "C" fn jig_take_readings() {
    state().take_readings();
}

#[no_mangle]
pub extern "C" fn jig_readings_ptr() -> *const f32 {
    state().readings.as_ptr()
}

#[no_mangle]
pub extern "C" fn jig_readings_count() -> u32 {
    reading::COUNT as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Box<State> {
        let mut s = Box::new(State::new());
        s.init(48000.0);
        s
    }

    fn run(s: &mut State, seconds: f32, f: impl Fn(usize) -> (f32, f32)) {
        let total = (seconds * 48000.0) as usize;
        let mut n = 0;
        while n < total {
            let frames = MAX_FRAMES.min(total - n);
            for k in 0..frames {
                let (l, r) = f(n + k);
                s.input[0][k] = l;
                s.input[1][k] = r;
            }
            s.process(frames);
            n += frames;
        }
    }

    fn sine(amp: f32, hz: f32) -> impl Fn(usize) -> f32 {
        move |n| amp * (2.0 * core::f32::consts::PI * hz * n as f32 / 48000.0).sin()
    }

    #[test]
    fn passes_audio_untouched() {
        let mut s = fresh();
        for k in 0..MAX_FRAMES {
            s.input[0][k] = k as f32 * 0.001;
            s.input[1][k] = -(k as f32) * 0.002;
        }
        s.process(MAX_FRAMES);
        assert_eq!(s.output[0], s.input[0]);
        assert_eq!(s.output[1], s.input[1]);
    }

    #[test]
    fn reads_an_ebu_tone() {
        let mut s = fresh();
        let tone = sine(10f32.powf(-23.0 / 20.0), 1000.0);
        run(&mut s, 10.0, |n| (tone(n), tone(n)));
        s.take_readings();
        let r = s.readings;
        assert!((r[reading::INTEGRATED] + 23.0).abs() < 0.1, "{}", r[reading::INTEGRATED]);
        assert!((r[reading::SHORT_TERM] + 23.0).abs() < 0.1);
        assert!((r[reading::CORRELATION] - 1.0).abs() < 1.0e-3);
        // RMS of a sine is its peak over root two.
        let rms_db = 20.0 * r[reading::RMS_LEFT].log10();
        assert!((rms_db - (-23.0 - 3.01)).abs() < 0.05, "{rms_db}");
    }

    #[test]
    fn inverted_channels_correlate_at_minus_one() {
        let mut s = fresh();
        let tone = sine(0.5, 440.0);
        run(&mut s, 2.0, |n| (tone(n), -tone(n)));
        s.take_readings();
        assert!((s.readings[reading::CORRELATION] + 1.0).abs() < 1.0e-3);
    }

    #[test]
    fn interval_peaks_restart_and_the_maximum_holds() {
        let mut s = fresh();
        let tone = sine(0.8, 1000.0);
        run(&mut s, 0.5, |n| (tone(n), 0.0));
        s.take_readings();
        assert!(s.readings[reading::PEAK_LEFT] > 0.79);
        assert_eq!(s.readings[reading::PEAK_RIGHT], 0.0);
        // The interval the tone stops in still holds the interpolator's last
        // samples of it; the one after holds only silence.
        run(&mut s, 0.5, |_| (0.0, 0.0));
        s.take_readings();
        run(&mut s, 0.5, |_| (0.0, 0.0));
        s.take_readings();
        assert_eq!(s.readings[reading::PEAK_LEFT], 0.0, "interval peak should restart");
        assert!(s.readings[reading::TRUE_PEAK_MAX] > 0.79, "maximum holds");
        let sample = s.readings[reading::SAMPLE_PEAK_MAX];
        assert!(sample > 0.79 && sample <= 0.8 && sample <= s.readings[reading::TRUE_PEAK_MAX]);
    }

    #[test]
    fn reset_on_change_but_not_on_the_first_value() {
        let mut s = fresh();
        let tone = sine(0.5, 1000.0);
        s.set_param(param::RESET, 0.0);
        run(&mut s, 5.0, |n| (tone(n), tone(n)));
        s.set_param(param::RESET, 0.0);
        s.take_readings();
        assert!(s.readings[reading::INTEGRATED].is_finite(), "an unchanged value is not a reset");
        s.set_param(param::RESET, 1.0);
        s.take_readings();
        assert_eq!(s.readings[reading::INTEGRATED], f32::NEG_INFINITY);
        assert_eq!(s.readings[reading::TRUE_PEAK_MAX], 0.0);
    }

    #[test]
    fn silence_reads_as_nothing_measured() {
        let mut s = fresh();
        run(&mut s, 1.0, |_| (0.0, 0.0));
        s.take_readings();
        assert_eq!(s.readings[reading::INTEGRATED], f32::NEG_INFINITY);
        assert!(s.readings[reading::CORRELATION].is_nan());
    }
}
