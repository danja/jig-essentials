// crates/jig-dsp/src/lib.rs
//
// Real-time building blocks shared by the jig-essentials plugins.
//
// no_std and allocation-free: every type here is a fixed-size value, so a
// plugin holding them in a static has nothing that could allocate on the audio
// thread. Tests run on the host target with std.

#![cfg_attr(not(test), no_std)]

pub mod dc;
pub mod delay;
pub mod gain;
pub mod smooth;

pub use dc::DcBlocker;
pub use delay::CrossfadeDelay;
pub use gain::{db_to_gain, gain_to_db};
pub use smooth::Smoother;
