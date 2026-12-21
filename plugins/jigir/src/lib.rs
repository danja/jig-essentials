// plugins/jigir/src/lib.rs
//
// JigIR: convolution with no added latency. The first 256 samples of the
// impulse response are convolved directly; the rest by uniformly partitioned
// FFT convolution (convolve.rs), whose output lags by one block, so it is given
// the response from sample 256 on. A response is mono (both sides), stereo
// (each side its own) or true stereo (four paths, in the order L to L, L to R,
// R to L, R to R). Decay, Stretch and Pre-delay change the kernel, which is
// rebuilt a few partitions per block, off to one side, and cross-faded in.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::convolve::Convolver;
use jig_dsp::fft::Fft;
use jig_dsp::{Io, Mix, Output, Plugin, Wav};
use params::{param, reading};

const B: usize = 256;
const N: usize = 2 * B;
const S: usize = B + 1;
const P: usize = 768;
/// The longest response, in samples: what the partitions reach.
const MAX_IR: usize = B * P;
/// The built-in responses are stereo and shorter than the file may be.
const SYNTH_MAX: usize = MAX_IR;
const ASSET_BYTES: usize = 6_000_000;
const BANDS: usize = 128;
/// Partitions made per call to `process`: a few FFTs, about 0.1 ms.
const PER_CALL: usize = 16;
/// Reverb time, to -60 dB, and brightness (1 is bright), of the four built-in responses.
const BUILT_IN: [(f32, f32); 4] = [(0.35, 0.7), (0.8, 0.5), (2.2, 0.35), (1.8, 0.9)];
const SEEDS: [u64; 8] = [11, 23, 37, 41, 53, 61, 71, 83];

type Conv = Convolver<B, N, S, P>;

#[derive(Clone, Copy, PartialEq)]
struct Settings {
    /// 0 to 3 built in, 4 the file.
    source: u8,
    pre: usize,
    decay: f32,
    stretch: f32,
}

struct JigIR {
    rate: f32,
    response: usize,
    have_file: bool,
    loads: u32,
    pinned: bool,
    predelay_ms: f32,
    decay: f32,
    stretch: f32,
    built: Settings,
    working: Settings,
    building: bool,
    path: usize,
    part: usize,
    parts: usize,
    total: usize,
    synth_index: usize,
    ir_len: [usize; 2],
    ir_channels: [usize; 2],
    gain: [f32; 2],
    synth: [[f32; SYNTH_MAX]; 2],
    file: [[f32; MAX_IR]; 4],
    asset: [u8; ASSET_BYTES],
    fft: Fft<N, B>,
    conv: [Conv; 4],
    head: [[[f32; B]; 4]; 2],
    head_active: usize,
    fade_left: usize,
    ring: [[f32; B]; 2],
    pos: usize,
    mix: Mix,
    output: Output,
    envelope: [f32; BANDS],
    length: f32,
    channels: f32,
}

/// splitmix64 to a number in [-1, 1].
fn random(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

impl JigIR {
    fn wanted(&self) -> Settings {
        let file = self.have_file && (self.response == 4 || self.pinned);
        Settings {
            source: if file { 4 } else { self.response.min(3) as u8 },
            pre: (self.predelay_ms * 0.001 * self.rate) as usize,
            decay: self.decay,
            stretch: self.stretch,
        }
    }

    /// Which buffer set a source is read from: 0 the synthesised, 1 the file.
    fn which(source: u8) -> usize {
        (source == 4) as usize
    }

    fn channel(&self, source: u8, c: usize) -> &[f32] {
        if source == 4 { &self.file[c][..] } else { &self.synth[c][..] }
    }

    /// The source channel feeding path q (0 L to L, 1 L to R, 2 R to L, 3 R to R), if any.
    fn feed(&self, source: u8, q: usize) -> Option<usize> {
        match (self.ir_channels[Self::which(source)], q) {
            (1, 0 | 3) => Some(0),
            (2, 0) => Some(0),
            (2, 3) => Some(1),
            (4, q) => Some(q),
            _ => None,
        }
    }

    fn synthesise(&mut self, index: usize) {
        let (reverb, bright) = BUILT_IN[index];
        let len = ((reverb * self.rate) as usize).clamp(B, SYNTH_MAX);
        for c in 0..2 {
            let mut state = SEEDS[index * 2 + c];
            let mut y = 0.0f32;
            for i in 0..len {
                let t = i as f32 / self.rate;
                let envelope = libm::expf(-6.9078 * t / reverb) * (t / 0.004).min(1.0);
                // Darker as it decays: a one-pole low-pass that closes.
                let a = (bright * libm::expf(-t / reverb)).max(0.06);
                y += (random(&mut state) - y) * a;
                let v = y * envelope;
                self.synth[c][i] = v;
            }
            self.synth[c][len..].fill(0.0);
        }
        self.ir_len[0] = len;
        self.ir_channels[0] = 2;
        self.synth_index = index;
        self.normalise(0);
    }

    /// Set the gain that gives the response unit energy at its louder output.
    fn normalise(&mut self, which: usize) {
        let source = if which == 1 { 4 } else { 0 };
        let mut e = [0.0f64; 2];
        for q in 0..4 {
            if let Some(c) = self.feed(source, q) {
                let sum: f64 = self.channel(source, c)[..self.ir_len[which]].iter().map(|v| (*v as f64) * (*v as f64)).sum();
                // Paths 0 and 2 end at the left output, 1 and 3 at the right.
                e[q & 1] += sum;
            }
        }
        let loudest = e[0].max(e[1]);
        self.gain[which] = if loudest > 0.0 { (1.0 / libm::sqrt(loudest)) as f32 } else { 1.0 };
    }

    /// Length of the response as the settings make it, in samples, from the start of the pre-delay.
    fn derived(&self, s: &Settings) -> (usize, usize) {
        let base = self.ir_len[Self::which(s.source)];
        let body = ((base as f64 * s.stretch as f64 / 100.0) as usize).max(1);
        let total = (s.pre + body).min(MAX_IR);
        (body, total)
    }

    /// The kernel of path q at sample t.
    fn kernel(&self, s: &Settings, q: usize, t: usize) -> f32 {
        let Some(c) = self.feed(s.source, q) else { return 0.0 };
        if t < s.pre {
            return 0.0;
        }
        let which = Self::which(s.source);
        let u = t - s.pre;
        let (body, _) = self.derived(s);
        let edge = body as f32 * s.decay / 100.0;
        let mut fade = 1.0;
        if s.decay < 100.0 {
            if u as f32 >= edge {
                return 0.0;
            }
            let half = 0.5 * edge;
            if u as f32 > half {
                let x = (u as f32 - half) / half;
                let c = libm::cosf(0.5 * core::f32::consts::PI * x);
                fade = c * c;
            }
        }
        let ir = &self.channel(s.source, c)[..self.ir_len[which]];
        let position = u as f64 * 100.0 / s.stretch as f64;
        let n = position as usize;
        if n >= ir.len() {
            return 0.0;
        }
        let f = (position - n as f64) as f32;
        let v = if f == 0.0 {
            ir[n]
        } else {
            let at = |k: isize| ir[(n as isize + k).clamp(0, ir.len() as isize - 1) as usize];
            let (a, b, c, d) = (at(-1), at(0), at(1), at(2));
            b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
        };
        // A longer response has more energy; keep the loudness of the one it was made from.
        v * fade * self.gain[which] * libm::sqrtf(100.0 / s.stretch)
    }

    fn begin(&mut self) {
        let s = self.wanted();
        if s.source == 4 {
            // The file's decoded response is already in `file`.
        } else if self.synth_index != s.source as usize {
            self.synthesise(s.source as usize);
        }
        self.working = s;
        let (_, total) = self.derived(&s);
        self.total = total;
        self.parts = if total > B { (total - B).div_ceil(B) } else { 0 };
        let spare = 1 - self.head_active;
        for q in 0..4 {
            for i in 0..B {
                self.head[spare][q][i] = self.kernel(&s, q, i);
            }
        }
        self.path = 0;
        self.part = 0;
        self.building = true;
        self.measure();
    }

    /// The envelope for the editor: the loudest kernel sample in each 1/128 of its length.
    fn measure(&mut self) {
        let s = self.working;
        for band in 0..BANDS {
            let from = self.total * band / BANDS;
            let to = (self.total * (band + 1) / BANDS).max(from + 1);
            let step = ((to - from) / 32).max(1);
            let mut most = 0.0f32;
            let mut t = from;
            while t < to {
                for q in 0..4 {
                    most = most.max(libm::fabsf(self.kernel(&s, q, t)));
                }
                t += step;
            }
            self.envelope[band] = if most > 1.0e-6 { 20.0 * libm::log10f(most) } else { -120.0 };
        }
        self.length = self.total as f32 / self.rate;
        self.channels = self.ir_channels[Self::which(s.source)] as f32;
    }

    /// Make up to `budget` partitions of the kernel that is not playing.
    fn advance(&mut self, budget: usize) {
        let s = self.working;
        for _ in 0..budget {
            if self.path >= 4 {
                break;
            }
            if self.part < self.parts {
                let mut samples = [0.0f32; B];
                for (i, v) in samples.iter_mut().enumerate() {
                    *v = self.kernel(&s, self.path, B + self.part * B + i);
                }
                let q = self.path;
                self.conv[q].load_partition(&self.fft, self.part, &samples);
                self.part += 1;
            }
            if self.part >= self.parts {
                self.path += 1;
                self.part = 0;
            }
        }
        if self.path >= 4 {
            for q in 0..4 {
                let used = if self.feed(s.source, q).is_some() { self.parts } else { 0 };
                self.conv[q].swap(used);
            }
            self.head_active = 1 - self.head_active;
            self.fade_left = B;
            self.built = s;
            self.building = false;
        }
    }

    fn service(&mut self) {
        if self.building {
            self.advance(PER_CALL);
        } else if self.wanted() != self.built && !self.conv[0].is_busy() {
            self.begin();
            self.advance(PER_CALL);
        }
    }

    fn head_sum(&self, set: usize, q: usize, input: usize) -> f32 {
        let k = &self.head[set][q];
        let ring = &self.ring[input];
        let mut sum = 0.0f32;
        for j in 0..=self.pos {
            sum += k[j] * ring[self.pos - j];
        }
        for j in self.pos + 1..B {
            sum += k[j] * ring[self.pos + B - j];
        }
        sum
    }
}

// Safety: numbers, bools and arrays, zero at the start; the convolvers and the FFT are valid as
// zeros once the FFT is initialised, and init builds the first kernel.
unsafe impl Plugin for JigIR {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.fft.init();
        self.response = 2;
        self.decay = 100.0;
        self.stretch = 100.0;
        self.synth_index = usize::MAX;
        self.mix.init(rate, params::PORTS[param::MIX as usize][0]);
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
        // The first kernel is made now, so the plugin sounds from the first block.
        self.begin();
        while self.building {
            self.advance(PER_CALL);
        }
        self.fade_left = 0;
        // Run one block of silence through, so the cross-fade into the first kernel is over
        // before the first sound arrives.
        for _ in 0..B {
            for q in 0..4 {
                self.conv[q].process(&self.fft, 0.0);
            }
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::RESPONSE => {
                self.response = libm::roundf(value) as usize;
                self.pinned = false;
            }
            param::PREDELAY => self.predelay_ms = value,
            param::DECAY => self.decay = value,
            param::STRETCH => self.stretch = value,
            param::MIX => self.mix.set(value),
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn asset_buffer(&mut self, bytes: usize) -> Option<*mut u8> {
        if bytes == 0 || bytes > ASSET_BYTES { None } else { Some(self.asset.as_mut_ptr()) }
    }

    fn asset_loaded(&mut self, bytes: usize) -> bool {
        let Some(wav) = Wav::parse(&self.asset[..bytes.min(ASSET_BYTES)]) else { return false };
        if wav.channels == 3 {
            return false;
        }
        let frames = (wav.frames as f64 * self.rate as f64 / wav.rate as f64) as usize;
        if frames == 0 || frames > MAX_IR {
            return false;
        }
        // Decode into the file's buffers only once the file has proved usable: a failure
        // leaves the response that was playing.
        let audible = (0..wav.frames).any(|f| (0..wav.channels).any(|c| wav.sample(f, c) != 0.0));
        if !audible {
            return false;
        }
        let mut len = 0;
        for c in 0..wav.channels {
            len = wav.resample_into(c, self.rate, &mut self.file[c][..]);
            self.file[c][len..].fill(0.0);
        }
        self.ir_len[1] = len;
        self.ir_channels[1] = wav.channels;
        self.normalise(1);
        self.have_file = true;
        self.loads += 1;
        // The first file is the one that ships; only a later one is chosen for the user.
        if self.loads > 1 {
            self.pinned = true;
        }
        true
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        self.service();
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            self.pos = (self.pos + 1) % B;
            self.ring[0][self.pos] = x[0];
            self.ring[1][self.pos] = x[1];
            let mut path = [0.0f32; 4];
            for q in 0..4 {
                let input = q / 2;
                let tail = self.conv[q].process(&self.fft, x[input]);
                let now = self.head_sum(self.head_active, q, input);
                let head = if self.fade_left > 0 {
                    let t = 1.0 - self.fade_left as f32 / B as f32;
                    now * t + self.head_sum(1 - self.head_active, q, input) * (1.0 - t)
                } else {
                    now
                };
                path[q] = head + tail;
            }
            if self.fade_left > 0 {
                self.fade_left -= 1;
            }
            // L to L plus R to L; L to R plus R to R.
            let wet = [path[0] + path[2], path[1] + path[3]];
            let (mix, level) = (self.mix.next(), self.output.next() as f64);
            for c in 0..2 {
                io.output[c][n] = (Mix::blend(wet[c] as f64, x[c] as f64, mix) * level) as f32;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::ENV0..reading::ENV0 + BANDS].copy_from_slice(&self.envelope);
        r[reading::LENGTH] = self.length;
        r[reading::CHANNELS] = self.channels;
        r[reading::SOURCE] = if self.built.source == 4 { 1.0 } else { 0.0 };
    }
}

jig_dsp::export_plugin!(JigIR);
