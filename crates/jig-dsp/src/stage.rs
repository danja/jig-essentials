// crates/jig-dsp/src/stage.rs

//! Stages: the plugin-level pieces several plugins repeat, each the DSP side
//! of a port that `bin/stages.js` declares once (docs/common-dsp.md section
//! 5). Each is valid as zeroed memory once `init` has run, and none decides
//! where in a plugin's chain it sits: a stage hands back a value or a frame,
//! and the plugin applies it where its signal flow needs it.

use crate::plugin::Io;
use crate::{db_to_gain, Biquad, Smoother, SMOOTH_MS};

/// Output gain, the `output` port in dB, smoothed. 0 dB is exactly 1.0.
#[derive(Clone, Copy)]
pub struct Output {
    gain: Smoother,
}

impl Output {
    /// Ready at `db`, with no glide to it.
    pub fn init(&mut self, rate: f32, db: f32) {
        self.gain.set_time(rate, SMOOTH_MS);
        self.gain.reset(db_to_gain(db));
    }

    pub fn set(&mut self, db: f32) {
        self.gain.set_target(db_to_gain(db));
    }

    /// The gain for this sample.
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.gain.next()
    }
}

/// Dry/wet blend, the `mix` port in percent, smoothed. The dry signal must be
/// aligned with the wet one in time and phase; that is the plugin's to give.
#[derive(Clone, Copy)]
pub struct Mix {
    amount: Smoother,
}

impl Mix {
    pub fn init(&mut self, rate: f32, percent: f32) {
        self.amount.set_time(rate, SMOOTH_MS);
        self.amount.reset(percent / 100.0);
    }

    pub fn set(&mut self, percent: f32) {
        self.amount.set_target(percent / 100.0);
    }

    /// The proportion of wet signal for this sample, 0 to 1.
    #[inline]
    pub fn next(&mut self) -> f64 {
        self.amount.next() as f64
    }

    /// wet * amount + dry * (1 - amount): exactly the wet signal at one.
    #[inline]
    pub fn blend(wet: f64, dry: f64, amount: f64) -> f64 {
        wet * amount + dry * (1.0 - amount)
    }
}

/// Left/Right or Mid/Side, the `stereo_mode` port. One encoding throughout
/// the collection: M = (L + R) / 2, S = (L - R) / 2, and back L = M + S,
/// R = M - S. The round trip is exact to within a rounding of each sum (and
/// exact outright for values a power of two apart), and a pure side signal
/// has no mid.
#[derive(Clone, Copy)]
pub struct StereoFrame {
    mid_side: bool,
}

impl StereoFrame {
    /// Whether the frame changed, so a plugin can reset filters that would
    /// otherwise carry state across it.
    pub fn set(&mut self, value: f32) -> bool {
        let mid_side = value >= 0.5;
        let changed = mid_side != self.mid_side;
        self.mid_side = mid_side;
        changed
    }

    pub fn is_mid_side(&self) -> bool {
        self.mid_side
    }

    /// Into the plugin's frame: Left/Right unchanged, or Mid/Side.
    #[inline]
    pub fn encode(&self, x: [f64; 2]) -> [f64; 2] {
        if self.mid_side {
            [(x[0] + x[1]) * 0.5, (x[0] - x[1]) * 0.5]
        } else {
            x
        }
    }

    /// Back to Left/Right.
    #[inline]
    pub fn decode(&self, x: [f64; 2]) -> [f64; 2] {
        if self.mid_side {
            [x[0] + x[1], x[0] - x[1]]
        } else {
            x
        }
    }
}

/// The key for detection: the sidechain input (channels 2 and 3) when one is
/// connected, otherwise the main input. No port: the host says whether a key
/// is connected.
#[derive(Clone, Copy)]
pub struct Key {
    connected: bool,
}

impl Key {
    /// Whether it changed, so a plugin can reset a key filter.
    pub fn set_connected(&mut self, connected: bool) -> bool {
        let changed = connected != self.connected;
        self.connected = connected;
        changed
    }

    pub fn is_connected(&self) -> bool {
        self.connected
    }

    /// The key at frame `n`, in the same frame as `main`, which is the main
    /// input already encoded by `frame`.
    #[inline]
    pub fn select(&self, io: &Io, n: usize, frame: &StereoFrame, main: [f64; 2]) -> [f64; 2] {
        if self.connected {
            frame.encode([io.input[2][n] as f64, io.input[3][n] as f64])
        } else {
            main
        }
    }
}

/// A high-pass on the key only, so low notes do not drive the gain. A
/// 12 dB/oct Butterworth; zero Hz is off, which passes the key untouched.
/// Coefficients change without clearing state, so a stepped control is quiet.
#[derive(Clone, Copy)]
pub struct KeyHighPass {
    filter: [Biquad; 2],
    on: bool,
}

impl KeyHighPass {
    pub fn init(&mut self) {
        self.filter = [Biquad::identity(); 2];
        self.on = false;
    }

    pub fn set(&mut self, rate: f64, hz: f64) {
        self.on = hz > 0.0;
        if self.on {
            for f in &mut self.filter {
                f.set_highpass(rate, hz.min(0.45 * rate), core::f64::consts::FRAC_1_SQRT_2);
            }
        } else {
            for f in &mut self.filter {
                f.reset();
            }
        }
    }

    /// For when the key changes source: the old input's history is wrong.
    pub fn reset(&mut self) {
        for f in &mut self.filter {
            f.reset();
        }
    }

    #[inline]
    pub fn process(&mut self, x: [f64; 2]) -> [f64; 2] {
        if self.on { [self.filter[0].process(x[0]), self.filter[1].process(x[1])] } else { x }
    }
}

/// The key filter: a high-pass and a low-pass, each 12 dB/oct, on the key
/// only, so a gate or compressor can listen to part of the spectrum. A corner
/// at the end of its port's range is Off, which passes the key untouched.
#[derive(Clone, Copy)]
pub struct KeyFilter {
    high: KeyHighPass,
    low: [Biquad; 2],
    low_on: bool,
}

impl KeyFilter {
    pub fn init(&mut self) {
        self.high.init();
        self.low = [Biquad::identity(); 2];
        self.low_on = false;
    }

    /// Zero (or less) for either corner is Off for the high-pass; for the
    /// low-pass a corner at or above `top` is Off.
    pub fn set(&mut self, rate: f64, high_hz: f64, low_hz: f64, top: f64) {
        self.high.set(rate, high_hz);
        self.low_on = low_hz < top;
        if self.low_on {
            for f in &mut self.low {
                f.set_lowpass(rate, low_hz.min(0.45 * rate), core::f64::consts::FRAC_1_SQRT_2);
            }
        } else {
            for f in &mut self.low {
                f.reset();
            }
        }
    }

    pub fn reset(&mut self) {
        self.high.reset();
        for f in &mut self.low {
            f.reset();
        }
    }

    #[inline]
    pub fn process(&mut self, x: [f64; 2]) -> [f64; 2] {
        let x = self.high.process(x);
        if self.low_on { [self.low[0].process(x[0]), self.low[1].process(x[1])] } else { x }
    }
}

/// Stereo link, the `link` port in percent: how far each channel moves from
/// its own detector value towards the shared one. Which value is shared (the
/// louder level, the deeper gain) is the plugin's to say.
#[derive(Clone, Copy)]
pub struct Link {
    amount: f32,
}

impl Link {
    pub fn set(&mut self, percent: f32) {
        self.amount = percent / 100.0;
    }

    #[inline]
    pub fn apply(&self, own: f32, shared: f32) -> f32 {
        own + (shared - own) * self.amount
    }
}

/// The largest magnitude since it was last taken, for a peak reading.
#[derive(Clone, Copy)]
pub struct Peak {
    value: f32,
}

impl Peak {
    #[inline]
    pub fn track(&mut self, x: f32) {
        self.value = self.value.max(libm::fabsf(x));
    }

    /// The peak of the interval, starting the next one.
    pub fn take(&mut self) -> f32 {
        core::mem::replace(&mut self.value, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeroed<T>() -> T {
        // Safety: every stage is numbers and bools, valid as zeros.
        unsafe { core::mem::zeroed() }
    }

    #[test]
    fn output_starts_where_it_is_told_and_unity_is_exact() {
        let mut o: Output = zeroed();
        o.init(48000.0, 0.0);
        assert_eq!(o.next(), 1.0);
        o.init(48000.0, -6.0206);
        assert!((o.next() - 0.5).abs() < 1.0e-5);
    }

    #[test]
    fn mix_at_full_is_exactly_wet() {
        let mut m: Mix = zeroed();
        m.init(48000.0, 100.0);
        let a = m.next();
        assert_eq!(Mix::blend(0.3, -0.7, a), 0.3);
        assert_eq!(Mix::blend(0.3, -0.7, 0.0), -0.7);
    }

    #[test]
    fn mid_side_round_trips_and_reports_a_change() {
        let mut f: StereoFrame = zeroed();
        assert_eq!(f.encode([0.25, -0.5]), [0.25, -0.5]);
        assert!(f.set(1.0));
        assert!(!f.set(1.0));
        let x = [0.3, -0.1];
        let y = f.decode(f.encode(x));
        assert!((y[0] - x[0]).abs() < 1.0e-16 && (y[1] - x[1]).abs() < 1.0e-16, "{y:?}");
        assert_eq!(f.decode(f.encode([0.25, -0.5])), [0.25, -0.5]);
        // A pure side signal has no mid.
        assert_eq!(f.encode([0.4, -0.4])[0], 0.0);
    }

    #[test]
    fn the_key_is_the_main_input_until_one_is_connected() {
        let mut io: Io = zeroed();
        io.input[2][0] = 0.5;
        io.input[3][0] = 0.5;
        let (mut k, frame): (Key, StereoFrame) = (zeroed(), zeroed());
        assert_eq!(k.select(&io, 0, &frame, [0.1, 0.2]), [0.1, 0.2]);
        assert!(k.set_connected(true));
        assert_eq!(k.select(&io, 0, &frame, [0.1, 0.2]), [0.5, 0.5]);
    }

    #[test]
    fn link_moves_towards_the_shared_value() {
        let mut l: Link = zeroed();
        assert_eq!(l.apply(-3.0, -9.0), -3.0);
        l.set(100.0);
        assert_eq!(l.apply(-3.0, -9.0), -9.0);
        l.set(50.0);
        assert_eq!(l.apply(-3.0, -9.0), -6.0);
    }

    #[test]
    fn peak_holds_until_taken() {
        let mut p: Peak = zeroed();
        p.track(-0.7);
        p.track(0.2);
        assert_eq!(p.take(), 0.7);
        assert_eq!(p.take(), 0.0);
    }
}
