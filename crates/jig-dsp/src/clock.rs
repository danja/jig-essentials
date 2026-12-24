// crates/jig-dsp/src/clock.rs

//! Time for the MIDI generators. The host gives each block the song position in beats at its first
//! frame and how many beats a frame is; everything a generator does at a moment is found from that,
//! never from counting blocks, so any block size, a jump, a loop and an offline render all agree.
//!
//! - `Follow` says whether the transport started, stopped or jumped since the last block.
//! - `steps` finds the frames at which a grid (sixteenths, say, with swing) falls in a block.
//! - `Notes` holds the note-offs that are owed, and sends everything in frame order.

use crate::plugin::{MidiOut, Transport};

/// The width of a frame in a rounding, in frames: an edge this near a frame boundary is on it.
const EPS: f64 = 1.0e-4;

/// What the transport did between the last block and this one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    /// Not playing, and was not.
    Idle,
    /// Playing, having been stopped.
    Start,
    /// Playing from where the last block ended.
    Continue,
    /// Playing, but not from where the last block ended: a locate or a loop.
    Jump,
    /// Stopped, having been playing.
    Stop,
}

/// Valid as zeros: not playing, nothing expected.
#[derive(Clone, Copy, Default)]
pub struct Follow {
    expected: f64,
    playing: bool,
}

impl Follow {
    pub fn check(&mut self, t: &Transport) -> Change {
        let was = self.playing;
        self.playing = t.playing;
        match (was, t.playing) {
            (false, false) => Change::Idle,
            (false, true) => Change::Start,
            (true, false) => Change::Stop,
            (true, true) => {
                // Within two frames of where it should be is the same stream.
                if libm::fabs(t.beat - self.expected) <= 2.0 * t.beats_per_frame.max(1.0e-9) {
                    Change::Continue
                } else {
                    Change::Jump
                }
            }
        }
    }

    /// Call after the block with its length: the next block should start where this one ended.
    pub fn advance(&mut self, t: &Transport, frames: usize) {
        self.expected = t.beat + frames as f64 * t.beats_per_frame;
    }
}

/// Calls `f(k, frame)` for each step `k` of a grid whose steps are `len` beats long, with odd steps
/// late by `delay` beats, whose time falls in the block of `frames` frames that starts at `beat`.
/// `k` counts from the beat 0 of the song, so it is the same whatever the block.
pub fn steps(beat: f64, beats_per_frame: f64, frames: usize, len: f64, delay: f64, mut f: impl FnMut(i64, usize)) {
    if beats_per_frame <= 0.0 || len <= 0.0 {
        return;
    }
    let end = beat + frames as f64 * beats_per_frame;
    // A step this early can still be delayed into the block.
    let mut k = libm::floor((beat - delay) / len) as i64 - 1;
    loop {
        let base = k as f64 * len;
        // Every later step is later still, since the delay is less than a step.
        if base >= end {
            break;
        }
        let time = base + if k & 1 == 1 { delay } else { 0.0 };
        // Quantise before checking membership. A step between the last
        // sample and the next block belongs to the latter, even on a loop.
        let frame = libm::ceil((time - beat) / beats_per_frame - EPS) as i64;
        if frame >= 0 && frame < frames as i64 {
            f(k, frame as usize);
        }
        k += 1;
    }
}

const PENDING: usize = 64;
const EVENTS: usize = 192;

#[derive(Clone, Copy)]
struct Owed {
    live: bool,
    channel: u8,
    note: u8,
    beat: f64,
}

#[derive(Clone, Copy)]
struct Event {
    frame: u32,
    /// Offs that fall due go before anything else at their frame; the rest keep the order they were queued in.
    order: u16,
    status: u8,
    d1: u8,
    d2: u8,
}

/// The notes a generator has started and not yet ended, and what it will send in this block.
/// Valid as zeros.
#[derive(Clone, Copy)]
pub struct Notes {
    owed: [Owed; PENDING],
    event: [Event; EVENTS],
    count: usize,
    seq: u16,
}

impl Notes {
    /// Queue a note-on at `frame`, to end at song position `off_beat`.
    pub fn on(&mut self, frame: usize, channel: u8, note: u8, velocity: u8, off_beat: f64) {
        // The same note again ends the one before it first.
        let mut slot = None;
        for (i, o) in self.owed.iter().enumerate() {
            if o.live && o.channel == channel && o.note == note {
                self.push(frame, false, 0x80 | (channel & 15), note, 0);
                slot = Some(i);
                break;
            }
        }
        if slot.is_none() {
            slot = self.owed.iter().position(|o| !o.live);
        }
        // No room: the oldest owed note is ended now.
        let i = match slot {
            Some(i) => i,
            None => {
                let o = self.owed[0];
                self.push(frame, true, 0x80 | (o.channel & 15), o.note, 0);
                0
            }
        };
        self.owed[i] = Owed { live: true, channel, note, beat: off_beat };
        self.push(frame, false, 0x90 | (channel & 15), note, velocity.max(1));
    }

    /// A single message, to be sent in order with the notes.
    pub fn message(&mut self, frame: usize, status: u8, d1: u8, d2: u8) {
        self.push(frame, false, status, d1, d2);
    }

    fn push(&mut self, frame: usize, early: bool, status: u8, d1: u8, d2: u8) {
        if self.count < EVENTS {
            self.seq = self.seq.wrapping_add(1).max(1);
            let order = if early { 0 } else { self.seq };
            self.event[self.count] = Event { frame: frame as u32, order, status, d1, d2 };
            self.count += 1;
        }
    }

    /// End every owed note at `frame`, for a stop or a jump.
    pub fn end_all(&mut self, frame: usize) {
        for i in 0..PENDING {
            if self.owed[i].live {
                let o = self.owed[i];
                self.owed[i].live = false;
                self.push(frame, true, 0x80 | (o.channel & 15), o.note, 0);
            }
        }
    }

    /// Any notes owed.
    pub fn sounding(&self) -> usize {
        self.owed.iter().filter(|o| o.live).count()
    }

    /// Queue the note-offs that fall in the block, then send everything in frame order.
    pub fn send(&mut self, beat: f64, beats_per_frame: f64, frames: usize, out: &mut MidiOut) {
        let end = beat + frames as f64 * beats_per_frame;
        for i in 0..PENDING {
            let o = self.owed[i];
            if o.live && o.beat < end - EPS * beats_per_frame {
                let frame = if beats_per_frame > 0.0 { libm::ceil((o.beat - beat) / beats_per_frame - EPS).max(0.0) as usize } else { 0 };
                if frame >= frames {
                    continue;
                }
                self.owed[i].live = false;
                self.push(frame, true, 0x80 | (o.channel & 15), o.note, 0);
            }
        }
        // Insertion sort: there are few, and it keeps the order of equals.
        for i in 1..self.count {
            let e = self.event[i];
            let mut j = i;
            while j > 0 && (self.event[j - 1].frame, self.event[j - 1].order) > (e.frame, e.order) {
                self.event[j] = self.event[j - 1];
                j -= 1;
            }
            self.event[j] = e;
        }
        for e in &self.event[..self.count] {
            out.send(e.frame as usize, e.status, e.d1, e.d2);
        }
        self.count = 0;
    }
}

/// What every generator does around its own notes: keep the transport, end held notes on a stop or a
/// jump, send what was queued and note where the block ended. Valid as zeros.
#[derive(Clone, Copy)]
pub struct Driver {
    follow: Follow,
    pub transport: Transport,
    pub notes: Notes,
}

impl Driver {
    pub fn set_transport(&mut self, t: &Transport) {
        self.transport = *t;
    }

    /// Call first in `process`. Ends every held note when the transport stops or jumps.
    pub fn begin(&mut self) -> Change {
        let change = self.follow.check(&self.transport);
        if matches!(change, Change::Stop | Change::Jump) {
            self.notes.end_all(0);
        }
        change
    }

    /// True if there is a song to follow: playing, with a tempo.
    pub fn running(&self) -> bool {
        self.transport.playing && self.transport.beats_per_frame > 0.0
    }

    /// The beats in a bar, at least 1.
    pub fn beats_per_bar(&self) -> f64 {
        if self.transport.beats_per_bar >= 1.0 { self.transport.beats_per_bar } else { 4.0 }
    }

    /// Call last: sends the queued notes and the note-offs now due, then notes where this block ended.
    pub fn finish(&mut self, frames: usize, out: &mut MidiOut) {
        let t = self.transport;
        self.notes.send(t.beat, t.beats_per_frame, frames, out);
        self.follow.advance(&t, frames);
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn collect(beat: f64, bpf: f64, frames: usize, len: f64, delay: f64) -> Vec<(i64, usize)> {
        let mut v = Vec::new();
        steps(beat, bpf, frames, len, delay, |k, f| v.push((k, f)));
        v
    }

    /// Every step of a grid over a stretch of song, found block by block.
    fn all(block: usize, total: usize, delay: f64) -> Vec<(i64, usize)> {
        let bpf = 2.0 / 48000.0;
        let mut out = Vec::new();
        let mut at = 0;
        while at < total {
            let n = block.min(total - at);
            for (k, f) in collect(at as f64 * bpf, bpf, n, 0.25, delay) {
                out.push((k, at + f));
            }
            at += n;
        }
        out
    }

    #[test]
    fn a_sixteenth_at_120_bpm_is_6000_frames_in_any_block_size() {
        for block in [1, 7, 64, 128, 441, 6000, 6001, 20000] {
            let s = all(block, 60000, 0.0);
            assert_eq!(s.len(), 10, "block {block}: {s:?}");
            for (i, (k, f)) in s.iter().enumerate() {
                assert_eq!((*k, *f), (i as i64, i * 6000), "block {block}");
            }
        }
    }

    #[test]
    fn swing_delays_the_odd_steps_by_the_same_in_any_block_size() {
        let reference = all(128, 60000, 0.05);
        assert_eq!(reference.len(), 10);
        assert_eq!(reference[1].1, 6000 + 1200);
        assert_eq!(reference[2].1, 12000);
        for block in [1, 33, 500, 6000, 7777] {
            assert_eq!(all(block, 60000, 0.05), reference, "block {block}");
        }
    }

    #[test]
    fn a_start_part_way_in_finds_the_next_step() {
        let bpf = 2.0 / 48000.0;
        let s = collect(0.3, bpf, 6000, 0.25, 0.0);
        assert_eq!(s, std::vec![(2, 4800)], "0.5 beats is 4800 frames after 0.3 beats");
        let s = collect(0.25, bpf, 128, 0.25, 0.0);
        assert_eq!(s, std::vec![(1, 0)], "an edge exactly at the start is in this block");
        assert!(collect(0.25 + bpf, bpf, 128, 0.25, 0.0).is_empty());
    }

    #[test]
    fn fractional_events_belong_to_the_first_sample_after_the_edge() {
        let bpf = 1.0 / 24000.0;
        let beat = 0.25 - 127.5 * bpf;
        assert!(collect(beat, bpf, 128, 0.25, 0.0).is_empty());
        assert_eq!(collect(beat + 128.0 * bpf, bpf, 128, 0.25, 0.0), std::vec![(1, 0)]);
        assert_eq!(collect(beat, bpf, 256, 0.25, 0.0), std::vec![(1, 128)]);
        let mut notes: Notes = unsafe { core::mem::zeroed() };
        let mut out: MidiOut = unsafe { core::mem::zeroed() };
        notes.on(0, 0, 60, 100, 0.25);
        notes.send(beat, bpf, 128, &mut out);
        assert_eq!(out.count, 1);
        out.count = 0;
        notes.send(beat + 128.0 * bpf, bpf, 128, &mut out);
        assert_eq!(out.count, 1);
        assert_eq!(out.rows[0][0], 0);
        assert_eq!(notes.sounding(), 0);
    }

    #[test]
    fn follow_sees_starts_stops_and_jumps() {
        let t = |playing, beat| Transport { playing, beat, beats_per_frame: 2.0 / 48000.0, beats_per_bar: 4.0 };
        let mut f = Follow { expected: 0.0, playing: false };
        assert_eq!(f.check(&t(false, 0.0)), Change::Idle);
        assert_eq!(f.check(&t(true, 0.0)), Change::Start);
        f.advance(&t(true, 0.0), 128);
        assert_eq!(f.check(&t(true, 128.0 * 2.0 / 48000.0)), Change::Continue);
        f.advance(&t(true, 128.0 * 2.0 / 48000.0), 128);
        assert_eq!(f.check(&t(true, 0.0)), Change::Jump, "a loop");
        f.advance(&t(true, 0.0), 128);
        assert_eq!(f.check(&t(false, 1.0)), Change::Stop);
        assert_eq!(f.check(&t(false, 1.0)), Change::Idle);
    }

    #[test]
    fn notes_end_where_they_were_told_in_frame_order() {
        let mut n: Notes = unsafe { core::mem::zeroed() };
        let mut out: MidiOut = unsafe { core::mem::zeroed() };
        let bpf = 2.0 / 48000.0;
        n.on(10, 0, 60, 100, 200.0 * bpf);
        n.on(50, 1, 64, 100, 5000.0 * bpf);
        n.send(0.0, bpf, 128, &mut out);
        let sent: Vec<(u32, u32)> = out.rows[..out.count as usize].iter().map(|r| (r[0], r[1])).collect();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0], (10, (3 << 24) | (0x90 << 16) | (60 << 8) | 100));
        assert_eq!(n.sounding(), 2);
        out.count = 0;
        n.send(128.0 * bpf, bpf, 128, &mut out);
        let sent: Vec<(u32, u32)> = out.rows[..out.count as usize].iter().map(|r| (r[0], r[1])).collect();
        assert_eq!(sent, std::vec![(72, (3 << 24) | (0x80 << 16) | (60 << 8))], "ends at frame 200 of the song, which is 72 into this block");
        out.count = 0;
        n.end_all(5);
        n.send(256.0 * bpf, bpf, 128, &mut out);
        assert_eq!(out.count, 1);
        assert_eq!(n.sounding(), 0);
        // Retriggering a note that is sounding ends it first, in the same frame.
        out.count = 0;
        n.on(20, 0, 60, 100, 99999.0);
        n.on(20, 0, 60, 100, 99999.0);
        n.send(0.0, bpf, 128, &mut out);
        let status: Vec<u32> = out.rows[..out.count as usize].iter().map(|r| r[1] >> 16 & 255).collect();
        assert_eq!(status, std::vec![0x90, 0x80, 0x90]);
    }
}
