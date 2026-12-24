// crates/jig-dsp/src/lib.rs
//
// Real-time building blocks shared by the jig-essentials plugins.
//
// no_std and allocation-free: every type here is a fixed-size value, so a
// plugin holding them in a static has nothing that could allocate on the audio
// thread. Tests run on the host target with std.

#![cfg_attr(not(test), no_std)]
// Filters and transforms index several arrays by one counter throughout.
#![allow(clippy::needless_range_loop)]

pub mod biquad;
pub mod chord;
pub mod clock;
pub mod convolve;
pub mod crossover;
pub mod dc;
pub mod detector;
pub mod delay;
pub mod dither;
pub mod dynamics;
pub mod envelope;
pub mod eq;
pub mod fft;
pub mod filter;
pub mod gain;
pub mod kweight;
pub mod lfo;
pub mod linear;
pub mod lookahead;
pub mod loudness;
pub mod modal;
pub mod oversample;
pub mod osc;
pub mod pitch;
pub mod random;
pub mod scale;
pub mod scatter;
pub mod shaper;
pub mod shift;
pub mod slice;
pub mod plugin;
pub mod smooth;
pub mod spectrum;
pub mod stft;
pub mod stage;
pub mod tilt;
pub mod wav;
pub mod truepeak;
pub mod waveguide;
pub mod voice;

pub use biquad::Biquad;
pub use crossover::Crossover;
pub use dc::DcBlocker;
pub use delay::{CrossfadeDelay, FractionalDelay};
pub use detector::Rms;
pub use dither::Dither;
pub use dynamics::{level_db, AutoRelease, GainComputer, GainSmoother, GateState, Lower};
pub use envelope::Adsr;
pub use filter::{Ladder, Svf, SvfOut};
pub use gain::{db_to_gain, gain_to_db};
pub use kweight::KWeighting;
pub use linear::LinearPhase;
pub use lookahead::LookaheadGain;
pub use loudness::{lufs, Loudness};
pub use modal::Modal;
pub use oversample::Oversampler;
pub use osc::{Noise, Osc};
pub use scatter::{Scatter, SCATTER};
pub use shaper::{Clipper, Shape};
pub use pitch::{Refiner, Yin};
pub use shift::{LiveShifter, PhaseVocoder, LIVE_WINDOW_MS};
pub use plugin::{Io, Plugin, Transport, BLOCK};
pub use smooth::{Smoother, CHUNK, SMOOTH_MS};
pub use stft::Stft;
pub use stage::{Key, KeyFilter, KeyHighPass, Link, Mix, Output, Peak, StereoFrame};
pub use wav::Wav;
pub use tilt::Tilt;
pub use truepeak::TruePeak;
pub use voice::{note_hz, Channel, Event, Midi, Voices};
