// plugins/jigeq/src/lib.rs
//
// JigEQ: eight bands of up to four matched sections each (jig-dsp eq.rs).
//
// Zero-latency mode runs the sections directly. Settings glide, and the
// sections are redesigned every CHUNK samples while anything is moving, a
// band's dynamic gain included. The linear-phase modes are in linear.rs.
// The dynamic detector listens to the band's own range of the key:
// the sidechain if connected, otherwise the input.

#![cfg_attr(target_arch = "wasm32", no_std)]
#![allow(clippy::needless_range_loop)]

mod linear;
mod params;
use linear::LinearEq;
use jig_dsp::eq::{sections, Analogue, Kind, MAX_SECTIONS};
use jig_dsp::spectrum::Spectrum;
use jig_dsp::{level_db, Biquad, Io, Key, Output, Plugin, StereoFrame, CHUNK, SMOOTH_MS};
use params::{param, reading, PORTS};

const BANDS: usize = 8;
const FIRST: usize = param::B1_ON as usize;
const STRIDE: usize = (param::B2_ON - param::B1_ON) as usize;

/// A band's place in its run of ports.
mod at {
    pub const ON: usize = 0;
    pub const TYPE: usize = 1;
    pub const FREQ: usize = 2;
    pub const GAIN: usize = 3;
    pub const Q: usize = 4;
    pub const SLOPE: usize = 5;
    pub const CHANNEL: usize = 6;
    pub const DYNAMIC: usize = 7;
    pub const THRESHOLD: usize = 8;
}
const ORDERS: [usize; 6] = [1, 2, 3, 4, 6, 8];

struct Band {
    used: usize,
    filters: [[Biquad; MAX_SECTIONS]; 2],
    channels: [bool; 2],
    detector: [Biquad; 2],
    // Gliding settings: pitch in octaves, gain in dB, log2 of Q.
    pitch: f32,
    gain: f32,
    sharp: f32,
    on: f32,
    moved: f32,
    drawn: f32,
    envelope: f32,
    shape: (u8, usize),
}

struct Eq {
    rate: f32,
    values: [f32; param::COUNT],
    bands: [Band; BANDS],
    output: Output,
    linear: bool,
    frame: StereoFrame,
    key: Key,
    glide: f32,
    attack: f32,
    release: f32,
    lp: LinearEq,
    spectrum: Spectrum<4096, 2048>,
}

impl Eq {
    fn v(&self, band: usize, offset: usize) -> f32 {
        self.values[FIRST + band * STRIDE + offset]
    }

    /// Move a band's settings towards their ports and redesign it if it
    /// changed. `jump` goes straight there.
    fn update(&mut self, i: usize, jump: bool) {
        let k = if jump { 1.0 } else { self.glide };
        let target = [libm::log2f(self.v(i, at::FREQ)), self.v(i, at::GAIN), libm::log2f(self.v(i, at::Q)), self.v(i, at::ON)];
        let shape = (self.v(i, at::TYPE) as u8, ORDERS[(self.v(i, at::SLOPE) as usize).min(5)]);
        let channel = self.v(i, at::CHANNEL) as i32;
        let b = &mut self.bands[i];
        let mut changed = jump || shape != b.shape;
        if shape != b.shape {
            b.shape = shape;
            for f in b.filters.iter_mut().flatten() {
                f.reset();
            }
        }
        for (now, to) in [&mut b.pitch, &mut b.gain, &mut b.sharp, &mut b.on].into_iter().zip(target) {
            if *now != to {
                *now += (to - *now) * k;
                if (to - *now).abs() < 1.0e-3 {
                    *now = to;
                }
                changed = true;
            }
        }
        b.channels = [channel != 2, channel != 1];
        if (b.moved - b.drawn).abs() > 0.02 || (b.moved == 0.0 && b.drawn != 0.0) {
            changed = true;
        }
        if !changed {
            return;
        }
        b.drawn = b.moved;
        let kind = Kind::from_index(b.shape.0 as i32);
        let (hz, q) = (libm::exp2f(b.pitch) as f64, libm::exp2f(b.sharp) as f64);
        let hz = hz.min(0.49 * self.rate as f64);
        let mut s = [Analogue::UNITY; MAX_SECTIONS];
        // Bells and shelves switch on by growing from flat.
        b.used = sections(kind, ((b.gain + b.moved) * b.on) as f64, q, b.shape.1, &mut s);
        for n in 0..b.used {
            let design = s[n].digital(self.rate as f64, hz);
            for c in 0..2 {
                b.filters[c][n].set(design.b0, design.b1, design.b2, design.a1, design.a2);
            }
        }
        // The detector hears what the band acts on.
        let mut d = [Analogue::UNITY; MAX_SECTIONS];
        match kind {
            Kind::LowShelf => sections(Kind::HighCut, 0.0, 0.707, 2, &mut d),
            Kind::HighShelf => sections(Kind::LowCut, 0.0, 0.707, 2, &mut d),
            _ => sections(Kind::BandPass, 0.0, q, 2, &mut d),
        };
        let design = d[0].digital(self.rate as f64, hz);
        for c in 0..2 {
            b.detector[c].set(design.b0, design.b1, design.b2, design.a1, design.a2);
        }
    }

    fn is_dynamic(&self, i: usize) -> bool {
        if self.linear {
            return linear::moves(&self.values, i);
        }
        self.v(i, at::DYNAMIC) != 0.0 && self.v(i, at::ON) >= 0.5 && self.v(i, at::TYPE) < 2.5
    }
}

// Safety: numbers, bools, tuples of them, and the linear-phase block, valid as zeros after init.
unsafe impl Plugin for Eq {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        for i in 0..param::COUNT {
            self.values[i] = PORTS[i][0];
        }
        self.glide = 1.0 - libm::expf(-(CHUNK as f32) / (SMOOTH_MS * 0.001 * rate));
        self.output.init(rate, PORTS[param::OUTPUT as usize][0]);
        self.set_param(param::ATTACK, PORTS[param::ATTACK as usize][0]);
        self.set_param(param::RELEASE, PORTS[param::RELEASE as usize][0]);
        for i in 0..BANDS {
            self.update(i, true);
        }
        self.lp.init(rate, &self.values);
        self.spectrum.init(rate);
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(PORTS[i][1], PORTS[i][2]);
        let before = core::mem::replace(&mut self.values[i], value);
        let coefficient = |ms: f32| 1.0 - libm::expf(-1.0 / (ms * 0.001 * self.rate));
        match index {
            param::PHASE => {
                let linear = value >= 0.5;
                if linear && before != value {
                    self.lp.start(value >= 1.5);
                }
                self.linear = linear;
            }
            param::STEREO_MODE => {
                self.frame.set(value);
            }
            param::OUTPUT => self.output.set(value),
            param::ATTACK => self.attack = coefficient(value),
            param::RELEASE => self.release = coefficient(value),
            // Whole-numbered ports are read by truncation everywhere else.
            _ if i >= FIRST => {
                let offset = (i - FIRST) % STRIDE;
                if matches!(offset, at::ON | at::TYPE | at::SLOPE | at::CHANNEL) {
                    self.values[i] = libm::roundf(value);
                }
                // The threshold moves a band but is not in any kernel.
                if before != self.values[i] && offset != at::THRESHOLD {
                    self.lp.request();
                }
            }
            _ => {}
        }
    }

    fn set_key_connected(&mut self, connected: bool) {
        self.key.set_connected(connected);
    }

    fn latency(&self) -> u32 {
        if self.linear { self.lp.latency() } else { 0 }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.lp.make(&self.values);
        let mut start = 0;
        while start < frames {
            let end = (start + CHUNK).min(frames);
            for i in 0..BANDS {
                self.update(i, false);
            }
            let dynamic: [bool; BANDS] = core::array::from_fn(|i| self.is_dynamic(i));
            if self.linear {
                self.lp.follow(dynamic, core::array::from_fn(|i| self.bands[i].channels), core::array::from_fn(|i| self.bands[i].moved), end - start);
            }
            for n in start..end {
                let mut x = self.frame.encode([io.input[0][n] as f64, io.input[1][n] as f64]);
                let mut key = self.key.select(io, n, &self.frame, x);
                if self.linear {
                    key = self.lp.key(key);
                    x = self.lp.process(x);
                }
                for (i, b) in self.bands.iter_mut().enumerate() {
                    if dynamic[i] {
                        let mut level = 0.0f64;
                        for c in 0..2 {
                            if b.channels[c] {
                                level = level.max(libm::fabs(b.detector[c].process(key[c])));
                            }
                        }
                        let level = level as f32;
                        let k = if level > b.envelope { self.attack } else { self.release };
                        b.envelope += (level - b.envelope) * k;
                    }
                    // The kernels have done the filtering.
                    if self.linear || b.on == 0.0 {
                        continue;
                    }
                    for c in 0..2 {
                        if b.channels[c] {
                            let mut y = x[c];
                            for f in &mut b.filters[c][..b.used] {
                                y = f.process(y);
                            }
                            // Cuts and the rest have no gain to grow
                            // from, so they fade in and out.
                            x[c] = if b.shape.0 < 3 || b.on == 1.0 { y } else { x[c] + (y - x[c]) * b.on as f64 };
                        }
                    }
                }
                let x = self.frame.decode(x);
                let gain = self.output.next();
                for c in 0..2 {
                    io.output[c][n] = x[c] as f32 * gain;
                }
                self.spectrum.push(0.5 * (io.output[0][n] + io.output[1][n]));
            }
            for i in 0..BANDS {
                let base = FIRST + i * STRIDE;
                let (range, threshold) = (self.values[base + at::DYNAMIC], self.values[base + at::THRESHOLD]);
                let b = &mut self.bands[i];
                if dynamic[i] {
                    let over = level_db(b.envelope) - threshold;
                    let moved = (0.5 * over).clamp(0.0, range.abs());
                    b.moved = if range < 0.0 { -moved } else { moved };
                } else {
                    b.moved = 0.0;
                    b.envelope = 0.0;
                }
            }
            start = end;
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        for i in 0..BANDS {
            r[reading::MOVE1 + i] = self.bands[i].moved;
        }
        self.spectrum.read(4096, &mut r[reading::SPECTRUM0..reading::SPECTRUM0 + 80]);
    }
}

jig_dsp::export_plugin!(Eq);

#[cfg(test)]
mod tests {
    use super::*;
    use jig_dsp::plugin::testing::*;

    fn set(i: &mut jig_dsp::plugin::Instance<Eq>, band: usize, offset: usize, value: f32) {
        i.set((FIRST + band * STRIDE + offset) as u32, value);
    }

    #[test]
    fn untouched_it_is_bit_transparent() {
        let mut i = instance::<Eq>();
        let x = noise(1);
        let y = i.run(4800, |n| [x(n), -x(n), 0.0, 0.0]);
        assert!((0..4800).all(|n| y[0][n] == x(n) && y[1][n] == -x(n)));
    }

    #[test]
    fn bands_do_what_they_say_in_both_phase_modes() {
        for phase in [0.0, 1.0] {
            let mut i = instance::<Eq>();
            i.set(param::PHASE, phase);
            set(&mut i, 2, at::ON, 1.0);
            set(&mut i, 2, at::FREQ, 1000.0);
            set(&mut i, 2, at::GAIN, 9.0);
            set(&mut i, 2, at::Q, 2.0);
            set(&mut i, 7, at::ON, 1.0);
            set(&mut i, 7, at::FREQ, 5000.0);
            set(&mut i, 7, at::SLOPE, 3.0);
            for (hz, expected) in [(100.0, 0.0), (1000.0, 9.0), (5000.0, -2.85), (10000.0, -24.1)] {
                let got = response(&mut i, hz);
                assert!((got - expected).abs() < 0.5, "phase {phase}, {hz} Hz: {got}");
            }
        }
    }

    #[test]
    fn linear_phase_is_a_symmetric_kernel_at_the_stated_latency() {
        let mut i = instance::<Eq>();
        i.set(param::PHASE, 1.0);
        assert_eq!(i.plugin.latency(), 2176);
        set(&mut i, 1, at::ON, 1.0);
        set(&mut i, 1, at::GAIN, 12.0);
        i.run(9600, |_| [0.0; 4]);
        let y = i.run(6000, |n| [if n == 10 { 1.0 } else { 0.0 }; 4]);
        let centre = 10 + 2176;
        for k in 1..2000 {
            assert!((y[0][centre - k] - y[0][centre + k]).abs() < 1.0e-4, "{k}");
        }
        assert!(y[0][centre] > 0.9);
    }

    #[test]
    fn the_long_kernel_plays_a_low_cut_the_short_one_cannot() {
        // Against the same cut in the zero-latency mode, which follows the drawn curve.
        for slope in [1.0, 3.0] {
            let cut = |phase: f32, hz: f32| {
                let mut i = instance::<Eq>();
                i.set(param::PHASE, phase);
                set(&mut i, 0, at::ON, 1.0);
                set(&mut i, 0, at::TYPE, 3.0);
                set(&mut i, 0, at::FREQ, 30.0);
                set(&mut i, 0, at::SLOPE, slope);
                response(&mut i, hz)
            };
            for hz in [20.0, 25.0, 30.0, 40.0, 60.0, 200.0] {
                let (want, got) = (cut(0.0, hz), cut(2.0, hz));
                assert!((got - want).abs() < 1.2, "slope {slope}, {hz} Hz: {got} for {want}");
            }
            if slope == 3.0 {
                assert!(cut(1.0, 20.0) - cut(0.0, 20.0) > 3.0, "the short kernel's is gentler");
            }
        }
        let mut i = instance::<Eq>();
        i.set(param::PHASE, 2.0);
        assert_eq!(i.plugin.latency(), 8320);
    }

    /// Band `band` moving by all of its range, on a tone well over its threshold.
    fn dynamic(i: &mut jig_dsp::plugin::Instance<Eq>, band: usize, kind: f32, hz: f32, range: f32) {
        set(i, band, at::ON, 1.0);
        set(i, band, at::TYPE, kind);
        set(i, band, at::FREQ, hz);
        set(i, band, at::Q, 1.0);
        set(i, band, at::DYNAMIC, range);
        set(i, band, at::THRESHOLD, -60.0);
    }

    #[test]
    fn dynamic_bands_move_as_far_in_linear_phase() {
        for (kind, range) in [(0.0, -9.0), (0.0, 6.0), (1.0, -9.0), (2.0, 6.0)] {
            for hz in [300.0, 1000.0, 3000.0] {
                let got = [0.0, 1.0, 2.0].map(|phase| {
                    let mut i = instance::<Eq>();
                    i.set(param::PHASE, phase);
                    dynamic(&mut i, 3, kind, 1000.0, range);
                    // A little gain of the band's own, and another band that does not move.
                    set(&mut i, 3, at::GAIN, 3.0);
                    set(&mut i, 5, at::ON, 1.0);
                    set(&mut i, 5, at::FREQ, 3000.0);
                    set(&mut i, 5, at::GAIN, -4.0);
                    response(&mut i, hz)
                });
                assert!((got[1] - got[0]).abs() < 0.7 && (got[2] - got[0]).abs() < 0.7, "type {kind}, range {range}, {hz} Hz: {got:?}");
            }
        }
    }

    #[test]
    fn overlapping_dynamic_bands_multiply_and_do_not_cancel() {
        let got = [0.0, 1.0].map(|phase| {
            let mut i = instance::<Eq>();
            i.set(param::PHASE, phase);
            for band in 2..4 {
                dynamic(&mut i, band, 0.0, 1000.0, -9.0);
            }
            dynamic(&mut i, 4, 0.0, 1400.0, -6.0);
            response(&mut i, 1000.0)
        });
        assert!(got[0] < -20.0 && (got[1] - got[0]).abs() < 1.0, "{got:?}");
    }

    #[test]
    fn in_linear_phase_a_band_moves_with_its_sound_and_the_rest_is_a_delay() {
        for (phase, latency) in [(1.0, 2176), (2.0, 8320)] {
            let mut i = instance::<Eq>();
            i.set(param::PHASE, phase);
            dynamic(&mut i, 3, 0.0, 1000.0, -12.0);
            set(&mut i, 3, at::THRESHOLD, -30.0);
            i.run(48000, |_| [0.0; 4]);
            // Quiet, then loud from 12000: the cut comes after the loud part does, not a latency before.
            let x = sine(1.0, 1000.0);
            let y = i.run(48000, |n| [x(n) * if n < 12000 { 0.01 } else { 0.5 }; 4]);
            let start = 12000 + latency;
            // Clear of the kernel's own reach either side of the step.
            assert!((peak(&y[0][start - 4000..start - 2100]) / 0.01 - 1.0).abs() < 0.02, "phase {phase}");
            assert!(peak(&y[0][start..start + 480]) > 0.3, "phase {phase}: the first of it is before the attack");
            let late = db(peak(&y[0][start + 20000..start + 24000]) / 0.5);
            assert!((-12.5..-8.0).contains(&late), "phase {phase}: {late}");
        }
        // With nothing loud in the band, the moving part adds nothing.
        let mut i = instance::<Eq>();
        i.set(param::PHASE, 1.0);
        dynamic(&mut i, 3, 0.0, 1000.0, -12.0);
        set(&mut i, 3, at::THRESHOLD, 0.0);
        i.run(48000, |_| [0.0; 4]);
        let x = noise(3);
        let y = i.run(12000, |n| [0.1 * x(n); 4]);
        assert!((0..9000).all(|n| (y[0][n + 2176] - 0.1 * x(n)).abs() < 1.0e-5));
    }

    #[test]
    fn a_side_band_leaves_the_middle_alone() {
        let mut i = instance::<Eq>();
        i.set(param::STEREO_MODE, 1.0);
        set(&mut i, 3, at::ON, 1.0);
        set(&mut i, 3, at::FREQ, 1000.0);
        set(&mut i, 3, at::GAIN, 12.0);
        set(&mut i, 3, at::CHANNEL, 2.0);
        let x = sine(0.2, 1000.0);
        let y = i.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
        assert!(db(amplitude(&y[0], 24000, 1000.0) / 0.2).abs() < 0.01);
        let y = i.run(48000, |n| [x(n), -x(n), 0.0, 0.0]);
        assert!((db(amplitude(&y[0], 24000, 1000.0) / 0.2) - 12.0).abs() < 0.1);
    }

    #[test]
    fn a_dynamic_band_moves_only_when_its_range_is_loud() {
        let mut i = instance::<Eq>();
        set(&mut i, 4, at::ON, 1.0);
        set(&mut i, 4, at::DYNAMIC, -12.0);
        set(&mut i, 4, at::THRESHOLD, -30.0);
        set(&mut i, 4, at::Q, 2.0);
        assert!((response(&mut i, 2000.0) + 8.0).abs() < 2.5, "loud in the band");
        assert!(response(&mut i, 100.0).abs() < 0.2, "loud elsewhere");
        // A quiet input moves when a key is loud in the band.
        let (x, key) = (sine(0.003, 2000.0), sine(0.9, 2000.0));
        i.plugin.set_key_connected(true);
        let y = i.run(48000, |n| [x(n), x(n), key(n), key(n)]);
        assert!(db(amplitude(&y[0], 24000, 2000.0) / 0.003) < -8.0);
    }
}
