// plugins/jigtapestop/src/lib.rs
//
// JigTapeStop: the input is always being recorded into a buffer. When the
// tape stops, a read head that was at the live position slows down along a
// curve and the output is what it reads. One number, `w`, runs the whole
// thing: the speed is w^curve; stopping lowers w to 0 over the stop time, and
// starting raises it to 1 over the start time, from wherever it is, so a
// change of mind at any moment is smooth. At w = 1 the head is cross-faded
// back to the live signal. Idle, the output is the input itself, bit for bit.
// design.md is the plan.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod params;
#[cfg(test)]
mod tests;

use jig_dsp::plugin::Transport;
use jig_dsp::{FractionalDelay, Io, Output, Plugin};
use params::{param, reading};

/// 262144 samples: 5.4 s at 48 kHz, which holds the lag of the longest stop.
type Line = FractionalDelay<262144>;
/// The speed below which the sound is faded to nothing, so a standstill is silent, not a held sample.
const FADE_BELOW: f64 = 0.05;
/// The cross-fade back to the live signal, and the shorter one when Start time is 0.
const REJOIN_MS: f32 = 20.0;
const CUT_MS: f32 = 3.0;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    Moving,
    Rejoining,
}

struct JigTapeStop {
    rate: f32,
    state: State,
    trigger: usize,
    control: bool,
    held: usize,
    playing_host: bool,
    stop_frames: f64,
    start_frames: f64,
    curve: f64,
    /// 1 at full speed, 0 at a standstill.
    w: f64,
    /// How far behind the live signal the head is, in samples.
    lag: f64,
    rejoin: usize,
    rejoin_len: usize,
    /// How loud the head was when the cross-fade began: 0 if the tape had stopped.
    head_fade: f32,
    line: [Line; 2],
    output: Output,
    shown: f32,
}

impl JigTapeStop {
    fn want_stopped(&self) -> bool {
        match self.trigger {
            1 => self.held > 0,
            2 => !self.playing_host,
            _ => self.control,
        }
    }

    fn begin_rejoin(&mut self, ms: f32) {
        self.state = State::Rejoining;
        self.rejoin = 0;
        self.rejoin_len = ((ms * 0.001 * self.rate) as usize).max(1);
    }

    fn speed(&self) -> f64 {
        libm::pow(self.w.clamp(0.0, 1.0), self.curve)
    }
}

// Safety: numbers, bools and lines, all valid as zeros; State starts at Idle.
unsafe impl Plugin for JigTapeStop {
    fn init(&mut self, rate: f32) {
        self.rate = rate;
        self.state = State::Idle;
        self.w = 1.0;
        self.playing_host = true;
        self.output.init(rate, params::PORTS[param::OUTPUT as usize][0]);
        for i in 0..param::COUNT {
            self.set_param(i as u32, params::PORTS[i][0]);
        }
    }

    fn set_param(&mut self, index: u32, value: f32) {
        let i = index as usize;
        if i >= param::COUNT {
            return;
        }
        let value = value.clamp(params::PORTS[i][1], params::PORTS[i][2]);
        match index {
            param::TRIGGER_SOURCE => self.trigger = libm::roundf(value) as usize,
            param::STOP => self.control = value >= 0.5,
            param::STOP_TIME => self.stop_frames = (value as f64 * 0.001 * self.rate as f64).max(1.0),
            param::START_TIME => self.start_frames = value as f64 * 0.001 * self.rate as f64,
            param::CURVE => self.curve = value as f64,
            param::OUTPUT => self.output.set(value),
            _ => {}
        }
    }

    fn set_transport(&mut self, transport: &Transport) {
        self.playing_host = transport.playing;
    }

    fn midi(&mut self, status: u8, _data1: u8, data2: u8) {
        match status & 0xf0 {
            0x90 if data2 > 0 => self.held += 1,
            0x90 | 0x80 => self.held = self.held.saturating_sub(1),
            0xb0 if _data1 == 123 || _data1 == 120 => self.held = 0,
            _ => {}
        }
    }

    fn process(&mut self, io: &mut Io, frames: usize) {
        let max = Line::max_delay() as f64;
        for n in 0..frames {
            let x = [io.input[0][n], io.input[1][n]];
            let x = [if x[0].is_finite() { x[0] } else { 0.0 }, if x[1].is_finite() { x[1] } else { 0.0 }];
            for c in 0..2 {
                self.line[c].push(x[c]);
            }
            let stop = self.want_stopped();
            let level = self.output.next();

            if self.state == State::Idle && stop {
                self.state = State::Moving;
                self.lag = 1.0;
                self.w = 1.0;
            }
            if self.state == State::Rejoining && stop {
                // Changed our mind during the cross-fade: the head is still where it was.
                self.state = State::Moving;
                self.w = 1.0;
            }

            if self.state == State::Moving && !stop && self.start_frames < 1.0 {
                // No spin-up: straight to the cross-fade, from the head as it is.
                self.begin_rejoin(CUT_MS);
            }
            let mut y = x;
            match self.state {
                State::Idle => {}
                State::Moving => {
                    if stop {
                        self.w = (self.w - 1.0 / self.stop_frames).max(0.0);
                    } else if self.start_frames < 1.0 {
                        self.w = 1.0;
                    } else {
                        self.w = (self.w + 1.0 / self.start_frames).min(1.0);
                    }
                    let speed = self.speed();
                    self.lag = (self.lag + 1.0 - speed).min(max);
                    let fade = (speed / FADE_BELOW).min(1.0) as f32;
                    self.head_fade = fade;
                    for c in 0..2 {
                        y[c] = self.line[c].read(self.lag as f32) * fade;
                    }
                    if !stop && self.w >= 1.0 {
                        self.begin_rejoin(REJOIN_MS);
                    }
                }
                State::Rejoining => {
                    let theta = self.rejoin as f64 / self.rejoin_len as f64 * core::f64::consts::FRAC_PI_2;
                    let (head, live) = (libm::cos(theta) as f32, libm::sin(theta) as f32);
                    for c in 0..2 {
                        y[c] = self.line[c].read(self.lag as f32) * self.head_fade * head + x[c] * live;
                    }
                    self.rejoin += 1;
                    if self.rejoin >= self.rejoin_len {
                        self.state = State::Idle;
                    }
                }
            }
            self.shown = if self.state == State::Idle { 100.0 } else { 100.0 * self.speed() as f32 };
            for c in 0..2 {
                io.output[c][n] = y[c] * level;
            }
        }
    }

    fn read(&mut self, r: &mut [f32]) {
        r[reading::SPEED] = self.shown;
    }
}

jig_dsp::export_plugin!(JigTapeStop);
