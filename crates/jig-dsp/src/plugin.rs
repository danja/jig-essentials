// crates/jig-dsp/src/plugin.rs

/// The most frames one `process` call is given.
pub const BLOCK: usize = 128;
/// MIDI messages one `process` call can send.
pub const MIDI_OUT: usize = 128;
/// The most a plugin can save with the project, in bytes.
pub const STATE_BYTES: usize = 8192;
pub const MAX_READINGS: usize = 256;
/// Stereo outputs a plugin can have after its main one.
pub const AUX: usize = 7;

/// Host transport at the first frame of a block.
#[derive(Clone, Copy, Default, Debug)]
pub struct Transport {
    pub playing: bool,
    pub beat: f64,
    pub beats_per_frame: f64,
    pub beats_per_bar: f64,
}

/// MIDI sent during a block: frame offsets within it, and packed bytes as
/// messaging.md section 1.4 lays them out (size, status, data1, data2).
pub struct MidiOut {
    pub count: u32,
    pub rows: [[u32; 2]; MIDI_OUT],
}

impl MidiOut {
    /// Send a three-byte message. A full queue drops it.
    pub fn send(&mut self, frame: usize, status: u8, data1: u8, data2: u8) {
        let at = self.count as usize;
        if at < MIDI_OUT {
            let packed = (3 << 24) | ((status as u32) << 16) | ((data1 as u32 & 127) << 8) | (data2 as u32 & 127);
            self.rows[at] = [frame as u32, packed];
            self.count += 1;
        }
    }
}

/// What a block reads and writes. Input channels 0 and 1 are the main input,
/// 2 and 3 the sidechain key.
pub struct Io {
    pub input: [[f32; BLOCK]; 4],
    pub output: [[f32; BLOCK]; 2],
    /// Further stereo outputs, left then right of each. A plugin with any declares `outputs`,
    /// the main one included, in plugin.js, and must write all of them every block.
    pub aux: [[f32; BLOCK]; 2 * AUX],
    pub midi: MidiOut,
    /// First sample using a new latency when a switch finishes inside process.
    /// The worklet adds the stream position of the current render segment.
    pub latency_offset: u32,
}

/// A plugin's state and what the host does to it; `export_plugin!` makes the
/// module's exports from it.
///
/// # Safety
/// State begins as zeroed memory, so that a module holds megabytes of delay
/// line without a constant image of it or a stack copy. Every field must
/// therefore be valid as all-zero bytes: numbers, bools, arrays, and enums
/// whose first variant is zero; no references or function pointers.
pub unsafe trait Plugin: 'static {
    /// Make zeroed memory ready to run at `rate`, at every port's default.
    fn init(&mut self, rate: f32);
    fn set_param(&mut self, index: u32, value: f32);
    fn process(&mut self, io: &mut Io, frames: usize);
    /// Frames of delay from input to output, at the current settings.
    fn latency(&self) -> u32 {
        0
    }
    fn set_key_connected(&mut self, _connected: bool) {}
    /// Called before each block when the plugin asks for the transport.
    fn set_transport(&mut self, _transport: &Transport) {}
    /// A MIDI message for the first frame of the next block.
    fn midi(&mut self, _status: u8, _data1: u8, _data2: u8) {}
    /// Fill the editor's readings, about ten times a second.
    fn read(&mut self, _readings: &mut [f32]) {}
    /// Which of the plugin's `assets` the next two calls are about, by its place in plugin.js.
    /// Called only for a plugin that declares more than one.
    fn asset_select(&mut self, _index: usize) {}
    /// Where the host writes a user's file, for `bytes` bytes; None refuses it.
    fn asset_buffer(&mut self, _bytes: usize) -> Option<*mut u8> {
        None
    }
    /// The file is written. False means it could not be used.
    fn asset_loaded(&mut self, _bytes: usize) -> bool {
        false
    }
    /// What the plugin keeps besides its parameters, written into `out` (STATE_BYTES long) for
    /// the host to save with the project; returns how many bytes. A plugin that has state
    /// declares `state: true` in plugin.js, and versions what it writes (contract section 8).
    fn save_state(&mut self, _out: &mut [u8]) -> usize {
        0
    }
    /// What `save_state` wrote, possibly by an earlier version. False means it could not be used.
    fn load_state(&mut self, _bytes: &[u8]) -> bool {
        false
    }
    /// A message from the plugin's own editor (messaging.md 2.4), as bytes. It arrives between
    /// blocks, never inside `process`. It is untrusted: check every byte and ignore what does
    /// not parse. A plugin that takes messages declares `messages: true` in plugin.js.
    fn message(&mut self, _bytes: &[u8]) {}
}

pub struct Instance<P> {
    pub io: Io,
    pub readings: [f32; MAX_READINGS],
    pub state: [u8; STATE_BYTES],
    pub plugin: P,
}

/// A static of zero memory holding the one instance of a module.
pub struct InstanceCell<P>(core::cell::UnsafeCell<core::mem::MaybeUninit<Instance<P>>>);

// A worklet calls into its module from one thread only.
unsafe impl<P> Sync for InstanceCell<P> {}

impl<P: Plugin> InstanceCell<P> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self(core::cell::UnsafeCell::new(core::mem::MaybeUninit::zeroed()))
    }

    /// # Safety
    /// No other reference from this cell may be live.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn get(&self) -> &mut Instance<P> {
        (*self.0.get()).assume_init_mut()
    }
}

/// An initialised plugin on the heap, for tests.
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    extern crate std;
    use super::*;
    use std::{boxed::Box, vec::Vec};

    pub const RATE: f32 = 48000.0;

    pub fn instance<P: Plugin>() -> Box<Instance<P>> {
        // Safety: Plugin promises that zeroed memory is valid.
        let mut i: Box<Instance<P>> = unsafe {
            let layout = std::alloc::Layout::new::<Instance<P>>();
            Box::from_raw(std::alloc::alloc_zeroed(layout) as *mut Instance<P>)
        };
        i.plugin.init(RATE);
        i
    }

    impl<P: Plugin> Instance<P> {
        pub fn set(&mut self, index: u32, value: f32) {
            self.plugin.set_param(index, value);
        }

        /// Render `frames` of a four-channel signal; both output channels.
        pub fn run(&mut self, frames: usize, f: impl Fn(usize) -> [f32; 4]) -> [Vec<f32>; 2] {
            self.run_midi(frames, f).0
        }

        /// As `run`, and the MIDI sent as (frame since the start of this call, status, data 1, data 2).
        pub fn run_midi(&mut self, frames: usize, f: impl Fn(usize) -> [f32; 4]) -> ([Vec<f32>; 2], Vec<(usize, u8, u8, u8)>) {
            let mut sent = Vec::new();
            let mut out = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
            let mut n = 0;
            while n < frames {
                let block = BLOCK.min(frames - n);
                for k in 0..block {
                    let v = f(n + k);
                    for c in 0..4 {
                        self.io.input[c][k] = v[c];
                    }
                }
                self.io.midi.count = 0;
                self.plugin.process(&mut self.io, block);
                for c in 0..2 {
                    out[c].extend_from_slice(&self.io.output[c][..block]);
                }
                for row in &self.io.midi.rows[..self.io.midi.count as usize] {
                    sent.push((n + row[0] as usize, (row[1] >> 16) as u8, (row[1] >> 8) as u8 & 127, row[1] as u8 & 127));
                }
                n += block;
            }
            (out, sent)
        }

        pub fn read(&mut self) -> &[f32] {
            self.plugin.read(&mut self.readings);
            &self.readings
        }

        /// As `run`, with the transport set before each block of `block` frames: the song is at `beat0` at the
        /// first frame, at `bpm`.
        pub fn run_song(&mut self, beat0: f64, bpm: f64, beats_per_bar: f64, frames: usize, block: usize, playing: bool, f: impl Fn(usize) -> [f32; 4]) -> [Vec<f32>; 2] {
            let bpf = bpm / 60.0 / RATE as f64;
            let mut out = [Vec::with_capacity(frames), Vec::with_capacity(frames)];
            let mut n = 0;
            while n < frames {
                let size = block.clamp(1, BLOCK).min(frames - n);
                for k in 0..size {
                    let v = f(n + k);
                    for c in 0..4 {
                        self.io.input[c][k] = v[c];
                    }
                }
                self.plugin.set_transport(&Transport { playing, beat: beat0 + n as f64 * bpf, beats_per_frame: bpf, beats_per_bar });
                self.io.midi.count = 0;
                self.plugin.process(&mut self.io, size);
                for c in 0..2 {
                    out[c].extend_from_slice(&self.io.output[c][..size]);
                }
                n += size;
            }
            out
        }

        /// Run a generator for `frames` of a song at `bpm` that is at `beat0` at the first frame, in blocks of `block`
        /// (at most BLOCK), telling the plugin the transport before each. Returns the MIDI sent, as `run_midi` does.
        pub fn song(&mut self, beat0: f64, bpm: f64, beats_per_bar: f64, frames: usize, block: usize, playing: bool) -> Vec<(usize, u8, u8, u8)> {
            let bpf = bpm / 60.0 / RATE as f64;
            let mut sent = Vec::new();
            let mut n = 0;
            while n < frames {
                let size = block.clamp(1, BLOCK).min(frames - n);
                self.plugin.set_transport(&Transport { playing, beat: beat0 + n as f64 * bpf, beats_per_frame: bpf, beats_per_bar });
                self.io.midi.count = 0;
                self.plugin.process(&mut self.io, size);
                for row in &self.io.midi.rows[..self.io.midi.count as usize] {
                    sent.push((n + row[0] as usize, (row[1] >> 16) as u8, (row[1] >> 8) as u8 & 127, row[1] as u8 & 127));
                }
                n += size;
            }
            sent
        }
    }

    pub fn sine(amp: f32, hz: f32) -> impl Fn(usize) -> f32 {
        move |n| amp * ((2.0 * std::f64::consts::PI * hz as f64 * n as f64 / RATE as f64).sin() as f32)
    }

    /// Repeatable white noise in [-1, 1].
    pub fn noise(seed: u32) -> impl Fn(usize) -> f32 {
        move |n| {
            let mut x = (n as u32 + 1).wrapping_mul(2654435761) ^ seed.wrapping_mul(0x9e37_79b9);
            x ^= x >> 16;
            x = x.wrapping_mul(0x85eb_ca6b);
            x ^= x >> 13;
            x = x.wrapping_mul(0xc2b2_ae35);
            x ^= x >> 16;
            (x as f64 / 2147483648.0 - 1.0) as f32
        }
    }

    /// Amplitude of `hz` in `y` from sample `from` on, by correlation.
    pub fn amplitude(y: &[f32], from: usize, hz: f32) -> f32 {
        let (mut s, mut c) = (0.0f64, 0.0f64);
        for (n, &v) in y.iter().enumerate().skip(from) {
            let w = 2.0 * std::f64::consts::PI * hz as f64 * n as f64 / RATE as f64;
            s += v as f64 * w.sin();
            c += v as f64 * w.cos();
        }
        (2.0 * (s * s + c * c).sqrt() / (y.len() - from) as f64) as f32
    }

    pub fn db(x: f32) -> f32 {
        20.0 * x.log10()
    }

    pub fn rms(y: &[f32]) -> f32 {
        (y.iter().map(|v| (v * v) as f64).sum::<f64>() / y.len() as f64).sqrt() as f32
    }

    pub fn peak(y: &[f32]) -> f32 {
        y.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    /// Worst difference from a delayed noise input at the defaults.
    ///
    /// A transparent plugin with latency must line up after `latency()` frames;
    /// 0 means bit-identical, which is what a default pass-through promises.
    pub fn null_error<P: Plugin>(i: &mut Instance<P>, frames: usize) -> f32 {
        let latency = i.plugin.latency() as usize;
        i.run(BLOCK * 8, |_| [0.0; 4]);
        let x = noise(1);
        let y = i.run(latency + frames, |n| [x(n), x(n), 0.0, 0.0]);
        let mut worst: f32 = 0.0;
        for channel in &y[..2] {
            for n in 0..frames {
                worst = worst.max((channel[n + latency] - x(n)).abs());
            }
        }
        worst
    }

    /// Whether the defaults pass noise within `tolerance` after their latency.
    pub fn null_test<P: Plugin>(i: &mut Instance<P>, tolerance: f32) -> bool {
        null_error(i, 8192) <= tolerance
    }

    /// Whether silence and full-scale noise stay finite and bounded at every
    /// port's minimum and maximum. `ports` is the generated `PORTS` table:
    /// `[default, min, max]` for each port, in parameter order.
    ///
    /// The bound is deliberately generous. A resonant filter may ring well
    /// above 0 dBFS; what matters here is that it does not diverge.
    pub fn stability<P: Plugin>(i: &mut Instance<P>, ports: &[[f32; 3]]) -> bool {
        const BOUND: f32 = 1.0e6;
        for (index, port) in ports.iter().enumerate() {
            for value in [port[1], port[2]] {
                // In place: a debug build moves an instance over the stack, and a looper's is 50 MB.
                // Safety: Plugin promises that zeroed memory is valid.
                unsafe { core::ptr::write_bytes(i as *mut Instance<P>, 0, 1) };
                i.plugin.init(RATE);
                i.set(index as u32, value);
                let x = noise(index as u32 + 7);
                let quiet = i.run(BLOCK * 4, |_| [0.0; 4]);
                let loud = i.run(BLOCK * 16, |n| [x(n), -x(n), x(n), x(n)]);
                for y in quiet.iter().chain(loud.iter()) {
                    if !y.iter().all(|v| v.is_finite()) || peak(y) > BOUND {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Steady-state gain in dB of a sine at `hz`, measured after the settling
    /// half of a two-second render.
    pub fn response<P: Plugin>(i: &mut Instance<P>, hz: f32) -> f32 {
        let x = sine(0.25, hz);
        i.run(24000, |_| [0.0; 4]);
        let y = i.run(48000, |n| [x(n), x(n), 0.0, 0.0]);
        db(amplitude(&y[0], 24000, hz) / 0.25)
    }

    /// Harmonic distortion, as the RMS of harmonics 2–6 over the fundamental.
    pub fn thd<P: Plugin>(i: &mut Instance<P>, hz: f32, level: f32) -> f32 {
        let x = sine(level, hz);
        i.run(24000, |_| [0.0; 4]);
        let y = i.run(96000, |n| [x(n), x(n), 0.0, 0.0]);
        let tail = &y[0][48000..];
        let fundamental = amplitude(tail, 0, hz);
        if fundamental <= 1.0e-9 {
            return f32::INFINITY;
        }
        let harmonics = (2..=6)
            .map(|k| amplitude(tail, 0, hz * k as f32).powi(2))
            .sum::<f32>()
            .sqrt();
        harmonics / fundamental
    }

    /// Non-harmonic energy for a 100-period tone, in dB relative to its
    /// harmonics. Aliasing and other artefacts are what is left after every
    /// exact harmonic has been projected out.
    pub fn aliasing<P: Plugin>(i: &mut Instance<P>, hz: f32) -> f32 {
        let hz64 = hz as f64;
        let len = ((100.0 * RATE as f64 / hz64).round() as usize).max(16).min(96000);
        let x = sine(0.9, hz);
        let warm = RATE as usize;
        let rendered = i.run(warm + len, |n| [x(n), x(n), 0.0, 0.0]);
        let y = &rendered[0][warm..];
        let mut residual = y.to_vec();
        let mut harmonic_energy = 0.0f64;
        for k in 1.. {
            let f = hz64 * k as f64;
            if f > 23000.0 {
                break;
            }
            let w = 2.0 * std::f64::consts::PI * f / RATE as f64;
            let (mut a, mut b) = (0.0f64, 0.0f64);
            for (n, &v) in y.iter().enumerate() {
                let phase = w * n as f64;
                a += v as f64 * phase.cos();
                b += v as f64 * phase.sin();
            }
            a *= 2.0 / len as f64;
            b *= 2.0 / len as f64;
            harmonic_energy += 0.5 * (a * a + b * b);
            for (n, r) in residual.iter_mut().enumerate() {
                let phase = w * n as f64;
                *r -= (a * phase.cos() + b * phase.sin()) as f32;
            }
        }
        if harmonic_energy <= 0.0 {
            return f32::INFINITY;
        }
        let rest = residual.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / len as f64;
        10.0 * (rest / harmonic_energy).log10() as f32
    }

    /// Whether the loudest 64-frame window of the impulse response is centred
    /// on the latency the plugin reports. Callers pass the same value they
    /// expect from `latency()`, so a wrong report fails as well as a wrong
    /// signal path.
    pub fn latency_is<P: Plugin>(i: &mut Instance<P>, frames: u32) -> bool {
        if i.plugin.latency() != frames {
            return false;
        }
        let latency = frames as usize;
        const WINDOW: usize = 64;
        i.run(BLOCK * 8, |_| [0.0; 4]);
        let y = i.run(4096 + latency, |n| [if n == 0 { 1.0 } else { 0.0 }; 4]);
        if y[0].len() < latency + WINDOW * 2 {
            return false;
        }
        let mut best = (0usize, 0.0f32);
        for start in 0..=latency + WINDOW * 2 {
            let p = peak(&y[0][start..start + WINDOW]);
            if p > best.1 {
                best = (start, p);
            }
        }
        best.1 > 1.0e-4 && (best.0 + WINDOW / 2).abs_diff(latency) <= WINDOW
    }
}

#[cfg(test)]
mod helper_tests {
    use super::testing::*;
    use super::*;

    /// A known delay: every helper has an answer that can be written down.
    struct Delay {
        line: [f32; 256],
        at: usize,
        delay: usize,
    }

    unsafe impl Plugin for Delay {
        fn init(&mut self, _rate: f32) {
            *self = Self { line: [0.0; 256], at: 0, delay: 32 };
        }

        fn set_param(&mut self, index: u32, value: f32) {
            if index == 0 && value.is_finite() {
                self.delay = (value as usize).min(255);
            }
        }

        fn process(&mut self, io: &mut Io, frames: usize) {
            for k in 0..frames {
                self.line[self.at] = io.input[0][k];
                let read = (self.at + 256 - self.delay % 256) % 256;
                let y = self.line[read];
                io.output[0][k] = y;
                io.output[1][k] = y;
                self.at = (self.at + 1) % 256;
            }
        }

        fn latency(&self) -> u32 {
            self.delay as u32
        }
    }

    #[test]
    fn the_helpers_measure_a_known_delay() {
        let ports = [[32.0, 0.0, 64.0]];
        assert!(null_test(&mut instance::<Delay>(), 0.0));
        assert!(stability(&mut instance::<Delay>(), &ports));
        assert!(response(&mut instance::<Delay>(), 1000.0).abs() < 0.01);
        assert!(thd(&mut instance::<Delay>(), 1000.0, 0.5) < 0.001);
        assert!(aliasing(&mut instance::<Delay>(), 10000.0) < -60.0);
        assert!(latency_is(&mut instance::<Delay>(), 32));
        assert!(!latency_is(&mut instance::<Delay>(), 33));
    }
}

/// The jig:Abi1 exports of a module whose state is `$plugin`, with the extra
/// calls bin/processor-template.js uses. Every export takes the one instance
/// once, on the module's only thread, which is what makes `get` sound.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ty) => {
        #[cfg(target_arch = "wasm32")]
        #[panic_handler]
        fn panic(_: &core::panic::PanicInfo) -> ! {
            core::arch::wasm32::unreachable()
        }

        #[cfg(target_arch = "wasm32")]
        mod abi {
            use super::*;
            use $crate::plugin::{InstanceCell, Plugin, Transport, BLOCK};

            static INSTANCE: InstanceCell<$plugin> = InstanceCell::new();

            fn it() -> &'static mut $crate::plugin::Instance<$plugin> {
                unsafe { INSTANCE.get() }
            }

            #[no_mangle]
            extern "C" fn jig_init(rate: f32) {
                $crate::smooth::set_starting(true);
                it().plugin.init(if rate > 0.0 { rate } else { 48000.0 });
            }
            #[no_mangle]
            extern "C" fn jig_max_frames() -> u32 {
                BLOCK as u32
            }
            #[no_mangle]
            extern "C" fn jig_input_ptr(channel: u32) -> *mut f32 {
                it().io.input[(channel as usize).min(3)].as_mut_ptr()
            }
            #[no_mangle]
            extern "C" fn jig_output_ptr(channel: u32) -> *mut f32 {
                let io = &mut it().io;
                match channel as usize {
                    main @ 0..=1 => io.output[main].as_mut_ptr(),
                    c => io.aux[(c - 2).min(2 * $crate::plugin::AUX - 1)].as_mut_ptr(),
                }
            }
            #[no_mangle]
            extern "C" fn jig_set_param(index: u32, value: f32) {
                if value.is_finite() {
                    it().plugin.set_param(index, value);
                }
            }
            #[no_mangle]
            extern "C" fn jig_process(frames: u32) {
                $crate::smooth::set_starting(false);
                let i = it();
                i.io.midi.count = 0;
                i.io.latency_offset = 0;
                i.plugin.process(&mut i.io, (frames as usize).min(BLOCK));
            }
            #[no_mangle]
            extern "C" fn jig_latency() -> u32 {
                it().plugin.latency()
            }
            #[no_mangle]
            extern "C" fn jig_latency_offset() -> u32 {
                it().io.latency_offset
            }
            #[no_mangle]
            extern "C" fn jig_set_sidechain_active(active: u32) {
                it().plugin.set_key_connected(active != 0);
            }
            #[no_mangle]
            extern "C" fn jig_transport(playing: u32, beat: f64, beats_per_frame: f64, beats_per_bar: f64) {
                it().plugin.set_transport(&Transport { playing: playing != 0, beat, beats_per_frame, beats_per_bar });
            }
            #[no_mangle]
            extern "C" fn jig_midi(status: u32, data1: u32, data2: u32) {
                it().plugin.midi(status as u8, data1 as u8 & 127, data2 as u8 & 127);
            }
            #[no_mangle]
            extern "C" fn jig_midi_out_count() -> u32 {
                it().io.midi.count
            }
            #[no_mangle]
            extern "C" fn jig_midi_out_ptr() -> *const u32 {
                it().io.midi.rows.as_ptr() as *const u32
            }
            #[no_mangle]
            extern "C" fn jig_take_readings() {
                let i = it();
                i.plugin.read(&mut i.readings);
            }
            #[no_mangle]
            extern "C" fn jig_readings_ptr() -> *const f32 {
                it().readings.as_ptr()
            }
            #[no_mangle]
            extern "C" fn jig_asset_select(index: u32) {
                it().plugin.asset_select(index as usize);
            }
            #[no_mangle]
            extern "C" fn jig_asset_ptr(bytes: u32) -> *mut u8 {
                it().plugin.asset_buffer(bytes as usize).unwrap_or(core::ptr::null_mut())
            }
            #[no_mangle]
            extern "C" fn jig_asset_loaded(bytes: u32) -> u32 {
                it().plugin.asset_loaded(bytes as usize) as u32
            }
            #[no_mangle]
            extern "C" fn jig_state_ptr() -> *mut u8 {
                it().state.as_mut_ptr()
            }
            #[no_mangle]
            extern "C" fn jig_state_save() -> u32 {
                let i = it();
                i.plugin.save_state(&mut i.state).min($crate::plugin::STATE_BYTES) as u32
            }
            #[no_mangle]
            extern "C" fn jig_state_load(bytes: u32) -> u32 {
                let i = it();
                i.plugin.load_state(&i.state[..(bytes as usize).min($crate::plugin::STATE_BYTES)]) as u32
            }
            // An editor's message is written where state is, which is free between blocks.
            #[no_mangle]
            extern "C" fn jig_message(bytes: u32) {
                let i = it();
                i.plugin.message(&i.state[..(bytes as usize).min($crate::plugin::STATE_BYTES)]);
            }
        }
    };
}
