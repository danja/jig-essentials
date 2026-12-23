// plugins/jigmeter/src/lib.rs
//
// JigMeter: passes stereo audio through untouched and measures it.
//
// Per sample it runs the true-peak detector, the K-weighted loudness meter,
// and exponential RMS and correlation sums. Nothing is reported per sample:
// the processor asks for readings about ten times a second, which fills the
// readings array and starts the next interval's peaks. The integrated and
// range figures walk a histogram, so they are computed there and not per
// sample.
//
// Ports and readings come from plugin.js through src/params.rs;
// export_plugin! makes the jig:Abi1 exports.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
use jig_dsp::{Io, Loudness, Plugin, Scatter, TruePeak, SCATTER};
use params::{param, reading};

const CHANNELS: usize = 2;
/// Time constant of the RMS and correlation averages.
const AVERAGE_SECONDS: f64 = 0.3;

struct Meter {
    loudness: Loudness,
    true_peak: [TruePeak; CHANNELS],
    interval_peak: [f32; CHANNELS],
    true_peak_max: f32,
    sample_peak_max: f32,
    average: f64,
    squares: [f64; CHANNELS],
    product: f64,
    last_reset: f32,
    scatter: Scatter,
}

impl Meter {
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
}

// Safety: numbers throughout. Loudness is ready once set_rate has run, and
// TruePeak is rebuilt in init, since its coefficients are not zero.
unsafe impl Plugin for Meter {
    fn init(&mut self, rate: f32) {
        let rate = rate as f64;
        self.loudness.set_rate(rate);
        self.true_peak = [TruePeak::new(), TruePeak::new()];
        self.average = libm::exp(-1.0 / (AVERAGE_SECONDS * rate));
        self.scatter.init(rate as f32);
        // The first value the host sends for Reset is its default, not a press.
        self.last_reset = f32::NAN;
        self.reset();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        if index == param::RESET {
            // A trigger (contract section 5.6): the host holds the maximum for
            // one quantum, so a rise to it is a press and the fall after is
            // not. A host that drives it as a switch gets a reset on each
            // turn on. The first value the host sends is its default, not a
            // request.
            if !self.last_reset.is_nan() && value >= 0.5 && self.last_reset < 0.5 {
                self.reset();
            }
            self.last_reset = value;
        }
        // Target is for the interface only: it changes no measurement.
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let a = self.average;
        let b = 1.0 - a;
        for n in 0..frames {
            let l = io.input[0][n];
            let r = io.input[1][n];
            io.output[0][n] = l;
            io.output[1][n] = r;
            self.scatter.track(l, r);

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

    /// Fill the readings and start the next interval's peaks.
    fn read(&mut self, r: &mut [f32]) {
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
        self.scatter.write(&mut r[reading::DOT_L0..reading::DOT_L0 + 2 * SCATTER]);
    }
}

jig_dsp::export_plugin!(Meter);

#[cfg(test)]
mod tests {
    use super::*;
    use jig_dsp::plugin::testing::*;
    use jig_dsp::plugin::Instance;

    fn run(i: &mut Instance<Meter>, seconds: f32, f: impl Fn(usize) -> (f32, f32)) {
        i.run((seconds * RATE) as usize, |n| {
            let (l, r) = f(n);
            [l, r, 0.0, 0.0]
        });
    }

    fn readings(i: &mut Instance<Meter>) -> [f32; 12] {
        let mut r = [0.0; 12];
        r.copy_from_slice(&i.read()[..12]);
        r
    }

    #[test]
    fn passes_audio_untouched() {
        let mut i = instance::<Meter>();
        let (x, z) = (noise(1), noise(2));
        let y = i.run(4096, |n| [x(n), z(n), 0.0, 0.0]);
        assert!((0..4096).all(|n| y[0][n] == x(n) && y[1][n] == z(n)));
    }

    #[test]
    fn reads_an_ebu_tone() {
        let mut i = instance::<Meter>();
        let tone = sine(10f32.powf(-23.0 / 20.0), 1000.0);
        run(&mut i, 10.0, |n| (tone(n), tone(n)));
        let r = readings(&mut i);
        assert!((r[reading::INTEGRATED] + 23.0).abs() < 0.1, "{}", r[reading::INTEGRATED]);
        assert!((r[reading::SHORT_TERM] + 23.0).abs() < 0.1);
        assert!((r[reading::CORRELATION] - 1.0).abs() < 1.0e-3);
        // RMS of a sine is its peak over root two.
        let rms_db = 20.0 * r[reading::RMS_LEFT].log10();
        assert!((rms_db - (-23.0 - 3.01)).abs() < 0.05, "{rms_db}");
    }

    #[test]
    fn inverted_channels_correlate_at_minus_one() {
        let mut i = instance::<Meter>();
        let tone = sine(0.5, 440.0);
        run(&mut i, 2.0, |n| (tone(n), -tone(n)));
        assert!((readings(&mut i)[reading::CORRELATION] + 1.0).abs() < 1.0e-3);
    }

    #[test]
    fn interval_peaks_restart_and_the_maximum_holds() {
        let mut i = instance::<Meter>();
        let tone = sine(0.8, 1000.0);
        run(&mut i, 0.5, |n| (tone(n), 0.0));
        let r = readings(&mut i);
        assert!(r[reading::PEAK_LEFT] > 0.79);
        assert_eq!(r[reading::PEAK_RIGHT], 0.0);
        // The interval the tone stops in still holds the interpolator's last
        // samples of it; the one after holds only silence.
        run(&mut i, 0.5, |_| (0.0, 0.0));
        readings(&mut i);
        run(&mut i, 0.5, |_| (0.0, 0.0));
        let r = readings(&mut i);
        assert_eq!(r[reading::PEAK_LEFT], 0.0, "interval peak should restart");
        assert!(r[reading::TRUE_PEAK_MAX] > 0.79, "maximum holds");
        let sample = r[reading::SAMPLE_PEAK_MAX];
        assert!(sample > 0.79 && sample <= 0.8 && sample <= r[reading::TRUE_PEAK_MAX]);
    }

    #[test]
    fn reset_on_a_press_but_not_on_the_first_value_or_the_release() {
        let mut i = instance::<Meter>();
        let tone = sine(0.5, 1000.0);
        i.set(param::RESET, 0.0);
        run(&mut i, 5.0, |n| (tone(n), tone(n)));
        i.set(param::RESET, 0.0);
        assert!(readings(&mut i)[reading::INTEGRATED].is_finite(), "an unchanged value is not a reset");
        i.set(param::RESET, 1.0);
        let r = readings(&mut i);
        assert_eq!(r[reading::INTEGRATED], f32::NEG_INFINITY);
        assert_eq!(r[reading::TRUE_PEAK_MAX], 0.0);
        run(&mut i, 5.0, |n| (tone(n), tone(n)));
        i.set(param::RESET, 0.0);
        assert!(readings(&mut i)[reading::INTEGRATED].is_finite(), "the release after a press is not a second reset");
    }

    #[test]
    fn the_first_value_is_not_a_press() {
        let mut i = instance::<Meter>();
        let tone = sine(0.5, 1000.0);
        run(&mut i, 5.0, |n| (tone(n), tone(n)));
        i.set(param::RESET, 1.0);
        assert!(readings(&mut i)[reading::INTEGRATED].is_finite());
    }

    #[test]
    fn silence_reads_as_nothing_measured() {
        let mut i = instance::<Meter>();
        run(&mut i, 1.0, |_| (0.0, 0.0));
        let r = readings(&mut i);
        assert_eq!(r[reading::INTEGRATED], f32::NEG_INFINITY);
        assert!(r[reading::CORRELATION].is_nan());
    }
}
