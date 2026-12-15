// plugins/jigcomp/src/lib.rs
//
// JigComp: a compressor of one to four bands, with a lower stage per band
// that expands or compresses upwards.
//
// Per sample: Mid/Side encoding if asked; the main input and the key (the
// sidechain when one is connected, otherwise the main input) are each split
// by an allpass-compensated LR4 crossover (jig-dsp Crossover), so the bands
// sum to an allpass. Each band's key is read as a level in dB, linked across
// the two channels by the link amount, turned into a gain by the band's
// static curve (GainComputer) and smoothed (GainSmoother). The dry signal for
// Mix is the same bands summed without gain, so a parallel blend is in phase
// with the compressed one.
//
// ABI: jig:Abi1, plus jig_set_sidechain_active, jig_take_readings,
// jig_readings_ptr and jig_readings_count. Parameter indices are generated
// into params.rs from ports.js; readings indices match ui/index.html (see
// tests/jigcomp.test.js).

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;

use jig_dsp::{db_to_gain, Crossover, GainComputer, GainSmoother, Lower, Smoother, StateCell};
pub use params::{param, DEFAULTS};

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const MAX_FRAMES: usize = 128;
const BANDS: usize = 4;
const SMOOTH_MS: f32 = 20.0;
/// Crossover frequencies glide over about this long, a block at a time.
const CROSSOVER_GLIDE_MS: f32 = 30.0;
/// Each crossover is kept at least this factor above the one below.
const CROSSOVER_GAP: f32 = 1.25;

/// Offsets within a band's run of ports, from ports.js's BAND order.
mod band {
    use super::param;
    pub const STRIDE: u32 = param::B2_THRESHOLD - param::B1_THRESHOLD;
    pub const THRESHOLD: u32 = 0;
    pub const RATIO: u32 = param::B1_RATIO - param::B1_THRESHOLD;
    pub const KNEE: u32 = param::B1_KNEE - param::B1_THRESHOLD;
    pub const ATTACK: u32 = param::B1_ATTACK - param::B1_THRESHOLD;
    pub const RELEASE: u32 = param::B1_RELEASE - param::B1_THRESHOLD;
    pub const MAKEUP: u32 = param::B1_MAKEUP - param::B1_THRESHOLD;
    pub const LOWER_MODE: u32 = param::B1_LOWER_MODE - param::B1_THRESHOLD;
    pub const LOWER_THRESHOLD: u32 = param::B1_LOWER_THRESHOLD - param::B1_THRESHOLD;
    pub const LOWER_RATIO: u32 = param::B1_LOWER_RATIO - param::B1_THRESHOLD;
}

/// Readings, per band then overall. Gains and levels in dB.
pub mod reading {
    /// Band k's slots start at k * PER_BAND.
    pub const PER_BAND: usize = 3;
    pub const BAND_LEAST_GAIN: usize = 0;
    pub const BAND_MOST_GAIN: usize = 1;
    pub const BAND_LEVEL: usize = 2;
    pub const INPUT_PEAK: usize = 12;
    pub const OUTPUT_PEAK: usize = 13;
    pub const SIDECHAIN: usize = 14;
    pub const COUNT: usize = 15;
}

struct State {
    input: [[f32; MAX_FRAMES]; 4],
    output: [[f32; MAX_FRAMES]; 2],
    rate: f32,
    values: [f32; param::COUNT],
    bands: usize,
    crossover_target: [f32; 3],
    crossover_now: [f32; 3],
    crossover_glide: f32,
    crossovers_dirty: bool,
    // 0 and 1: main; 2 and 3: key.
    split: [Crossover; 4],
    computer: [GainComputer; BANDS],
    smoother: [[GainSmoother; 2]; BANDS],
    makeup: [Smoother; BANDS],
    mix: Smoother,
    output_gain: Smoother,
    link: f32,
    mid_side: bool,
    sidechain: bool,
    least_gain: [f32; BANDS],
    most_gain: [f32; BANDS],
    level: [f32; BANDS],
    input_peak: f32,
    output_peak: f32,
    readings: [f32; reading::COUNT],
}

#[inline]
fn level_db(x: f64) -> f32 {
    20.0 * libm::log10f((libm::fabs(x) as f32).max(1.0e-6))
}

impl State {
    fn new() -> Self {
        Self {
            input: [[0.0; MAX_FRAMES]; 4],
            output: [[0.0; MAX_FRAMES]; 2],
            rate: 48000.0,
            values: DEFAULTS,
            bands: 1,
            crossover_target: [200.0, 1000.0, 5000.0],
            crossover_now: [200.0, 1000.0, 5000.0],
            crossover_glide: 1.0,
            crossovers_dirty: true,
            split: [Crossover::new(), Crossover::new(), Crossover::new(), Crossover::new()],
            computer: [GainComputer::unity(); BANDS],
            smoother: [[GainSmoother::new(); 2]; BANDS],
            makeup: [Smoother::new(0.0); BANDS],
            mix: Smoother::new(1.0),
            output_gain: Smoother::new(1.0),
            link: 1.0,
            mid_side: false,
            sidechain: false,
            least_gain: [0.0; BANDS],
            most_gain: [0.0; BANDS],
            level: [-120.0; BANDS],
            input_peak: 0.0,
            output_peak: 0.0,
            readings: [0.0; reading::COUNT],
        }
    }

    fn init(&mut self, sample_rate: f32) {
        self.rate = if sample_rate > 0.0 { sample_rate } else { 48000.0 };
        for s in self.makeup.iter_mut().chain([&mut self.mix, &mut self.output_gain]) {
            s.set_time(self.rate, SMOOTH_MS);
        }
        self.crossover_glide = 1.0 - libm::expf(-(MAX_FRAMES as f32) / (CROSSOVER_GLIDE_MS * 0.001 * self.rate));
        for i in 0..param::COUNT {
            self.apply(i as u32, DEFAULTS[i]);
        }
        // Start at the defaults rather than gliding to them.
        for s in self.makeup.iter_mut().chain([&mut self.mix, &mut self.output_gain]) {
            s.reset(s.target());
        }
        self.crossover_now = self.crossover_target;
        self.update_crossovers();
    }

    fn set_param(&mut self, index: u32, value: f32) {
        if (index as usize) < param::COUNT && value.is_finite() {
            self.values[index as usize] = value;
            self.apply(index, value);
        }
    }

    fn value(&self, index: u32) -> f32 {
        self.values[index as usize]
    }

    fn apply(&mut self, index: u32, value: f32) {
        match index {
            param::BANDS => {
                self.bands = (libm::roundf(value) as usize).clamp(1, BANDS);
                self.crossovers_dirty = true;
            }
            param::CROSSOVER_LOW | param::CROSSOVER_MID | param::CROSSOVER_HIGH => {
                // Each above the one below, so the tree stays in order.
                let low = self.value(param::CROSSOVER_LOW).clamp(20.0, 2000.0);
                let mid = self.value(param::CROSSOVER_MID).clamp(200.0, 8000.0).max(low * CROSSOVER_GAP);
                let high = self.value(param::CROSSOVER_HIGH).clamp(1000.0, 18000.0).max(mid * CROSSOVER_GAP);
                self.crossover_target = [low, mid, high];
                self.crossovers_dirty = true;
            }
            param::LINK => self.link = value.clamp(0.0, 100.0) / 100.0,
            param::STEREO_MODE => {
                let mid_side = value >= 0.5;
                if mid_side != self.mid_side {
                    self.mid_side = mid_side;
                    for s in self.split.iter_mut() {
                        s.reset();
                    }
                }
            }
            param::MIX => self.mix.set_target(value.clamp(0.0, 100.0) / 100.0),
            param::OUTPUT => self.output_gain.set_target(db_to_gain(value.clamp(-24.0, 24.0))),
            _ if index >= param::B1_THRESHOLD && index < param::B1_THRESHOLD + band::STRIDE * BANDS as u32 => {
                let k = ((index - param::B1_THRESHOLD) / band::STRIDE) as usize;
                self.apply_band(k);
            }
            _ => {}
        }
    }

    fn apply_band(&mut self, k: usize) {
        let base = param::B1_THRESHOLD + band::STRIDE * k as u32;
        let v = |offset: u32| self.values[(base + offset) as usize];
        self.computer[k] = GainComputer {
            threshold: v(band::THRESHOLD).clamp(-60.0, 0.0),
            ratio: v(band::RATIO).clamp(1.0, 20.0),
            knee: v(band::KNEE).clamp(0.0, 24.0),
            lower_threshold: v(band::LOWER_THRESHOLD).clamp(-80.0, 0.0),
            lower_ratio: v(band::LOWER_RATIO).clamp(1.0, 8.0),
            lower: match libm::roundf(v(band::LOWER_MODE)) as i32 {
                1 => Lower::Expand,
                2 => Lower::Upward,
                _ => Lower::Off,
            },
        };
        let (attack, release) = (v(band::ATTACK).clamp(0.1, 200.0), v(band::RELEASE).clamp(5.0, 2000.0));
        for s in self.smoother[k].iter_mut() {
            s.set_times(self.rate, attack, release);
        }
        self.makeup[k].set_target(v(band::MAKEUP).clamp(-12.0, 24.0));
    }

    /// Move the crossover frequencies a block's worth towards their targets,
    /// in log frequency, and redesign the filters when they move.
    fn update_crossovers(&mut self) {
        if !self.crossovers_dirty {
            return;
        }
        let mut settled = true;
        for j in 0..3 {
            let (now, target) = (self.crossover_now[j], self.crossover_target[j]);
            let next = now * libm::powf(target / now, self.crossover_glide);
            self.crossover_now[j] = if libm::fabsf(next / target - 1.0) < 1.0e-4 { target } else { next };
            settled &= self.crossover_now[j] == target;
        }
        let hz = [self.crossover_now[0] as f64, self.crossover_now[1] as f64, self.crossover_now[2] as f64];
        for s in self.split.iter_mut() {
            s.set(self.rate as f64, self.bands, hz);
        }
        self.crossovers_dirty = !settled;
    }

    fn set_sidechain(&mut self, active: bool) {
        if active != self.sidechain {
            self.sidechain = active;
            self.split[2].reset();
            self.split[3].reset();
        }
    }

    fn process(&mut self, frames: usize) {
        let frames = frames.min(MAX_FRAMES);
        self.update_crossovers();
        let bands = self.bands;
        for n in 0..frames {
            let mut main = [self.input[0][n] as f64, self.input[1][n] as f64];
            let mut key = if self.sidechain { [self.input[2][n] as f64, self.input[3][n] as f64] } else { main };
            self.input_peak = self.input_peak.max(libm::fabsf(self.input[0][n])).max(libm::fabsf(self.input[1][n]));
            if self.mid_side {
                main = [(main[0] + main[1]) * 0.5, (main[0] - main[1]) * 0.5];
                key = [(key[0] + key[1]) * 0.5, (key[0] - key[1]) * 0.5];
            }

            let band_main = [self.split[0].process(main[0]), self.split[1].process(main[1])];
            let band_key = if self.sidechain {
                [self.split[2].process(key[0]), self.split[3].process(key[1])]
            } else {
                band_main
            };

            let mix = self.mix.next() as f64;
            let mut wet = [0.0f64; 2];
            let mut dry = [0.0f64; 2];
            for k in 0..bands {
                let levels = [level_db(band_key[0][k]), level_db(band_key[1][k])];
                let linked = levels[0].max(levels[1]);
                self.level[k] = self.level[k].max(linked);
                let makeup = self.makeup[k].next();
                for c in 0..2 {
                    let detected = levels[c] + (linked - levels[c]) * self.link;
                    let gain_db = self.smoother[k][c].process(self.computer[k].gain_parts(detected)) + makeup;
                    self.least_gain[k] = self.least_gain[k].min(gain_db);
                    self.most_gain[k] = self.most_gain[k].max(gain_db);
                    let x = band_main[c][k];
                    wet[c] += x * db_to_gain(gain_db) as f64;
                    dry[c] += x;
                }
            }

            let gain = self.output_gain.next() as f64;
            // wet * mix + dry * (1 - mix): exactly wet at a mix of one.
            let mut y = [(wet[0] * mix + dry[0] * (1.0 - mix)) * gain, (wet[1] * mix + dry[1] * (1.0 - mix)) * gain];
            if self.mid_side {
                y = [y[0] + y[1], y[0] - y[1]];
            }
            for c in 0..2 {
                let v = y[c] as f32;
                self.output_peak = self.output_peak.max(libm::fabsf(v));
                self.output[c][n] = v;
            }
        }
    }

    fn take_readings(&mut self) {
        for k in 0..BANDS {
            let at = k * reading::PER_BAND;
            self.readings[at + reading::BAND_LEAST_GAIN] = self.least_gain[k];
            self.readings[at + reading::BAND_MOST_GAIN] = self.most_gain[k];
            self.readings[at + reading::BAND_LEVEL] = self.level[k];
            // Start the next interval from where the gain is now.
            let now = 0.5 * (self.smoother[k][0].value() + self.smoother[k][1].value()) + self.makeup[k].value();
            self.least_gain[k] = now;
            self.most_gain[k] = now;
            self.level[k] = -120.0;
        }
        self.readings[reading::INPUT_PEAK] = self.input_peak;
        self.readings[reading::OUTPUT_PEAK] = self.output_peak;
        self.readings[reading::SIDECHAIN] = if self.sidechain { 1.0 } else { 0.0 };
        self.input_peak = 0.0;
        self.output_peak = 0.0;
    }
}

static STATE: StateCell<State> = StateCell::new();

fn state() -> &'static mut State {
    // Built on first use, which is jig_init, before the processor reports
    // ready. Safety: each exported function takes this once, on the module's
    // only thread.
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
    state().input[(channel as usize).min(3)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_output_ptr(channel: u32) -> *mut f32 {
    state().output[(channel as usize).min(1)].as_mut_ptr()
}

#[no_mangle]
pub extern "C" fn jig_set_param(index: u32, value: f32) {
    state().set_param(index, value);
}

/// 1 when a key is connected to the sidechain input; 0 keys from the main input.
#[no_mangle]
pub extern "C" fn jig_set_sidechain_active(active: u32) {
    state().set_sidechain(active != 0);
}

#[no_mangle]
pub extern "C" fn jig_process(frames: u32) {
    state().process(frames as usize);
}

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
mod tests;
