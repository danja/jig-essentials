// plugins/jigeq/src/lib.rs
//
// JigEQ: eight bands of up to four matched sections each (jig-dsp eq.rs).
//
// Zero-latency mode runs the sections directly. Settings glide, and the
// sections are redesigned every CHUNK samples while anything is moving, a
// band's dynamic gain included. Linear-phase mode takes the magnitude of the
// same digital sections, makes a symmetric kernel of it and convolves; the
// kernel is made a slice per block (Rebuild) so no block does it all, and
// faded in. The dynamic detector listens to the band's own range of the key:
// the sidechain if connected, otherwise the input.

#![cfg_attr(target_arch = "wasm32", no_std)]
#![allow(clippy::needless_range_loop)]

mod params;
use jig_dsp::convolve::Convolver;
use jig_dsp::eq::{sections, Analogue, Kind, MAX_SECTIONS};
use jig_dsp::fft::Fft;
use jig_dsp::spectrum::Spectrum;
use jig_dsp::{db_to_gain, Biquad, Io, Plugin, Smoother, BLOCK};
use params::{param, reading, PORTS};

const BANDS: usize = 8;
const CHUNK: usize = 32;
const FIRST: usize = param::B1_ON as usize;
const STRIDE: usize = (param::B2_ON - param::B1_ON) as usize;
const KERNEL: usize = 4096;
const BINS: usize = KERNEL / 2 + 1;
const PARTS: usize = KERNEL / BLOCK;
/// Half the symmetric kernel, and the convolver's block.
const LINEAR_LATENCY: u32 = (KERNEL / 2 + BLOCK) as u32;
/// Bins of the magnitude worked out per block while rebuilding.
const SLICE: usize = 256;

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

#[derive(PartialEq, Clone, Copy)]
#[repr(u8)]
enum Step {
    Idle = 0,
    Magnitude,
    Transform,
    Load,
}

struct Rebuild {
    step: Step,
    channel: usize,
    index: usize,
    wanted: bool,
    sections: [[Biquad; BANDS * MAX_SECTIONS]; 2],
    count: [usize; 2],
    re: [f32; KERNEL],
    im: [f32; KERNEL],
}

struct Eq {
    rate: f32,
    values: [f32; param::COUNT],
    bands: [Band; BANDS],
    output: Smoother,
    linear: bool,
    mid_side: bool,
    keyed: bool,
    glide: f32,
    attack: f32,
    release: f32,
    rebuild: Rebuild,
    kernel_fft: Fft<KERNEL, { KERNEL / 2 }>,
    block_fft: Fft<{ 2 * BLOCK }, BLOCK>,
    convolvers: [Convolver<BLOCK, { 2 * BLOCK }, { BLOCK + 1 }, PARTS>; 2],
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
        !self.linear && self.v(i, at::DYNAMIC) != 0.0 && self.v(i, at::ON) >= 0.5 && self.v(i, at::TYPE) < 2.5
    }

    /// A block's share of making a new linear-phase kernel.
    fn rebuild_step(&mut self) {
        let r = &mut self.rebuild;
        match r.step {
            Step::Idle => {
                if !r.wanted || self.convolvers[0].is_busy() {
                    return;
                }
                r.wanted = false;
                for c in 0..2 {
                    r.count[c] = 0;
                    for i in 0..BANDS {
                        let base = FIRST + i * STRIDE;
                        let v = &self.values[base..base + STRIDE];
                        let off_channel = if c == 0 { 2 } else { 1 };
                        if v[at::ON] < 0.5 || v[at::CHANNEL] as i32 == off_channel {
                            continue;
                        }
                        let mut s = [Analogue::UNITY; MAX_SECTIONS];
                        let order = ORDERS[(v[at::SLOPE] as usize).min(5)];
                        let n = sections(Kind::from_index(v[at::TYPE] as i32), v[at::GAIN] as f64, v[at::Q] as f64, order, &mut s);
                        for x in &s[..n] {
                            r.sections[c][r.count[c]] = x.digital(self.rate as f64, (v[at::FREQ] as f64).min(0.49 * self.rate as f64));
                            r.count[c] += 1;
                        }
                    }
                }
                r.channel = 0;
                r.index = 0;
                r.step = Step::Magnitude;
            }
            Step::Magnitude => {
                let end = (r.index + SLICE).min(BINS);
                for k in r.index..end {
                    let w = core::f64::consts::PI * 2.0 * k as f64 / KERNEL as f64;
                    let (c1, s1) = (libm::cos(w), libm::sin(w));
                    let (c2, s2) = (2.0 * c1 * c1 - 1.0, 2.0 * s1 * c1);
                    let mut power = 1.0;
                    for b in &r.sections[r.channel][..r.count[r.channel]] {
                        let n = (b.b0 + b.b1 * c1 + b.b2 * c2, b.b1 * s1 + b.b2 * s2);
                        let d = (1.0 + b.a1 * c1 + b.a2 * c2, b.a1 * s1 + b.a2 * s2);
                        power *= (n.0 * n.0 + n.1 * n.1) / (d.0 * d.0 + d.1 * d.1);
                    }
                    // Alternating signs centre the kernel at KERNEL / 2.
                    let m = libm::sqrt(power) as f32 * if k % 2 == 0 { 1.0 } else { -1.0 };
                    r.re[k] = m;
                    r.re[(KERNEL - k) % KERNEL] = m;
                }
                r.index = end;
                if end == BINS {
                    r.step = Step::Transform;
                }
            }
            Step::Transform => {
                r.im = [0.0; KERNEL];
                self.kernel_fft.inverse(&mut r.re, &mut r.im);
                for n in 0..KERNEL {
                    // Blackman, so the ends meet zero.
                    let w = 2.0 * core::f32::consts::PI * n as f32 / KERNEL as f32;
                    r.re[n] *= 0.42 - 0.5 * libm::cosf(w) + 0.08 * libm::cosf(2.0 * w);
                }
                r.index = 0;
                r.step = Step::Load;
            }
            Step::Load => {
                let end = (r.index + 8).min(PARTS);
                for p in r.index..end {
                    self.convolvers[r.channel].load_partition(&self.block_fft, p, &r.re[p * BLOCK..(p + 1) * BLOCK]);
                }
                r.index = end;
                if end == PARTS {
                    r.index = 0;
                    if r.channel == 0 {
                        r.channel = 1;
                        r.step = Step::Magnitude;
                    } else {
                        for c in self.convolvers.iter_mut() {
                            c.swap(PARTS);
                        }
                        r.step = Step::Idle;
                    }
                }
            }
        }
    }
}

// Safety: numbers, bools, tuples of them, and Step, whose first variant is 0.
unsafe impl Plugin for Eq {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        for i in 0..param::COUNT {
            self.values[i] = PORTS[i][0];
        }
        self.glide = 1.0 - libm::expf(-(CHUNK as f32) / (0.02 * rate));
        self.output = Smoother::new(1.0);
        self.output.set_time(rate, 20.0);
        self.set_param(param::ATTACK, PORTS[param::ATTACK as usize][0]);
        self.set_param(param::RELEASE, PORTS[param::RELEASE as usize][0]);
        for i in 0..BANDS {
            self.update(i, true);
        }
        self.kernel_fft.init();
        self.block_fft.init();
        self.spectrum.init(rate);
        self.rebuild.wanted = true;
        while self.rebuild.wanted || self.rebuild.step != Step::Idle {
            self.rebuild_step();
        }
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
                if linear && !self.linear {
                    for c in self.convolvers.iter_mut() {
                        c.clear();
                    }
                }
                self.linear = linear;
            }
            param::STEREO_MODE => self.mid_side = value >= 0.5,
            param::OUTPUT => self.output.set_target(db_to_gain(value)),
            param::ATTACK => self.attack = coefficient(value),
            param::RELEASE => self.release = coefficient(value),
            // Whole-numbered ports are read by truncation everywhere else.
            _ if i >= FIRST => {
                let offset = (i - FIRST) % STRIDE;
                if matches!(offset, at::ON | at::TYPE | at::SLOPE | at::CHANNEL) {
                    self.values[i] = libm::roundf(value);
                }
                if before != self.values[i] {
                    self.rebuild.wanted = true;
                }
            }
            _ => {}
        }
    }

    fn set_key_connected(&mut self, connected: bool) {
        self.keyed = connected;
    }

    fn latency(&self) -> u32 {
        if self.linear { LINEAR_LATENCY } else { 0 }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.rebuild_step();
        let mut start = 0;
        while start < frames {
            let end = (start + CHUNK).min(frames);
            for i in 0..BANDS {
                self.update(i, false);
            }
            let dynamic: [bool; BANDS] = core::array::from_fn(|i| self.is_dynamic(i));
            for n in start..end {
                let mut x = [io.input[0][n] as f64, io.input[1][n] as f64];
                if self.mid_side {
                    x = [(x[0] + x[1]) * 0.5, (x[0] - x[1]) * 0.5];
                }
                if self.linear {
                    for c in 0..2 {
                        x[c] = self.convolvers[c].process(&self.block_fft, x[c] as f32) as f64;
                    }
                } else {
                    let mut key = x;
                    if self.keyed {
                        key = [io.input[2][n] as f64, io.input[3][n] as f64];
                        if self.mid_side {
                            key = [(key[0] + key[1]) * 0.5, (key[0] - key[1]) * 0.5];
                        }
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
                        if b.on == 0.0 {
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
                }
                if self.mid_side {
                    x = [x[0] + x[1], x[0] - x[1]];
                }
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
                    let over = 20.0 * libm::log10f(b.envelope.max(1.0e-6)) - threshold;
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

    fn response(i: &mut jig_dsp::plugin::Instance<Eq>, hz: f32) -> f32 {
        let x = sine(0.25, hz);
        let y = i.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
        db(amplitude(&y[0], 24000, hz) / 0.25)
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
