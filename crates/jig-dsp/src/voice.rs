// crates/jig-dsp/src/voice.rs

//! A voice allocator and MIDI channel state, shared by the instruments. The allocator keeps
//! which note and channel each of N voices has, whether its key is down and whether the pedal
//! holds it; it does not make sound. Valid as zeros (every voice free).

pub const FREE: u8 = 0;
/// Key down.
pub const HELD: u8 = 1;
/// Key up, pedal down.
pub const SUSTAINED: u8 = 2;
/// Key up, sounding its release.
pub const RELEASED: u8 = 3;

#[derive(Clone, Copy)]
pub struct Slot {
    pub state: u8,
    pub note: u8,
    pub channel: u8,
    pub velocity: u8,
    /// Order of starting: larger is newer.
    pub age: u32,
}

#[derive(Clone, Copy)]
pub struct Voices<const N: usize> {
    pub slot: [Slot; N],
    counter: u32,
    pedal: bool,
}

impl<const N: usize> Voices<N> {
    /// Take a voice for a note, using at most `limit` of the N. Prefers a free voice, then the
    /// oldest one that is releasing, then the oldest of all. Returns its index and whether it
    /// was taken from a sounding note.
    pub fn note_on(&mut self, channel: u8, note: u8, velocity: u8, limit: usize) -> (usize, bool) {
        let limit = limit.clamp(1, N);
        // The same note again takes its own voice, so a retrigger does not double up.
        let mut pick = None;
        for i in 0..limit {
            let s = &self.slot[i];
            if s.state != FREE && s.note == note && s.channel == channel {
                pick = Some(i);
            }
        }
        if pick.is_none() {
            pick = (0..limit).find(|&i| self.slot[i].state == FREE);
        }
        if pick.is_none() {
            pick = (0..limit).filter(|&i| self.slot[i].state == RELEASED).min_by_key(|&i| self.slot[i].age);
        }
        if pick.is_none() {
            pick = (0..limit).filter(|&i| self.slot[i].state == SUSTAINED).min_by_key(|&i| self.slot[i].age);
        }
        let i = pick.unwrap_or_else(|| (0..limit).min_by_key(|&i| self.slot[i].age).unwrap_or(0));
        let stolen = self.slot[i].state != FREE && self.slot[i].state != RELEASED;
        self.counter = self.counter.wrapping_add(1);
        self.slot[i] = Slot { state: HELD, note, channel, velocity, age: self.counter };
        (i, stolen)
    }

    /// A key up. Calls `release` for each voice that must start its release now (not the ones
    /// the pedal holds).
    pub fn note_off(&mut self, channel: u8, note: u8, mut release: impl FnMut(usize)) {
        for i in 0..N {
            let s = &mut self.slot[i];
            if s.state == HELD && s.note == note && s.channel == channel {
                if self.pedal {
                    s.state = SUSTAINED;
                } else {
                    s.state = RELEASED;
                    release(i);
                }
            }
        }
    }

    /// The pedal changed; lifting it releases the voices it held.
    pub fn pedal(&mut self, down: bool, mut release: impl FnMut(usize)) {
        self.pedal = down;
        if !down {
            for i in 0..N {
                if self.slot[i].state == SUSTAINED {
                    self.slot[i].state = RELEASED;
                    release(i);
                }
            }
        }
    }

    /// All notes off: every sounding voice releases.
    pub fn all_off(&mut self, mut release: impl FnMut(usize)) {
        self.pedal = false;
        for i in 0..N {
            if self.slot[i].state == HELD || self.slot[i].state == SUSTAINED {
                self.slot[i].state = RELEASED;
                release(i);
            }
        }
    }

    /// The voice has finished sounding.
    pub fn free(&mut self, i: usize) {
        self.slot[i].state = FREE;
    }

    pub fn active(&self) -> usize {
        self.slot.iter().filter(|s| s.state != FREE).count()
    }

    pub fn held_notes(&self) -> usize {
        self.slot.iter().filter(|s| s.state == HELD).count()
    }
}

/// What a MIDI message means to an instrument.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    None,
    NoteOn { channel: u8, note: u8, velocity: u8 },
    NoteOff { channel: u8, note: u8 },
    Pedal(bool),
    AllNotesOff,
    /// A controller or bend changed state held in the `Channel`; nothing else to do.
    State,
}

/// The state of one MIDI channel.
#[derive(Clone, Copy)]
pub struct Channel {
    /// Pitch bend, -1 to 1.
    pub bend: f32,
    /// CC 1.
    pub modwheel: f32,
    /// Channel pressure, 0 to 1.
    pub pressure: f32,
    /// CC 74, 0 to 1 (MPE "slide"). 0.5 at rest in MPE; here 0 to 1 as sent.
    pub slide: f32,
    /// CC 7, 0 to 1 (zero data means full: a channel never heard from plays at full volume).
    pub volume: f32,
    /// CC 2 (breath controller), 0 to 1.
    pub breath: f32,
    /// CC 11, 0 to 1.
    pub expression: f32,
    /// Held pitch-bend range in semitones, from RPN 0 (0 means the instrument's own).
    pub bend_range: f32,
    rpn: [u8; 2],
}

impl Channel {
    pub fn init(&mut self) {
        *self = Channel { bend: 0.0, modwheel: 0.0, pressure: 0.0, slide: 0.0, volume: 1.0, breath: 0.0, expression: 1.0, bend_range: 0.0, rpn: [127, 127] };
    }
}

/// Sixteen channels and the parsing of what arrives. Valid as zeros once `init` has run.
#[derive(Clone, Copy)]
pub struct Midi {
    pub channel: [Channel; 16],
    data_entry: [u8; 16],
}

impl Midi {
    pub fn init(&mut self) {
        for c in &mut self.channel {
            c.init();
        }
        self.data_entry = [0; 16];
    }

    pub fn handle(&mut self, status: u8, d1: u8, d2: u8) -> Event {
        let ch = status & 15;
        let c = &mut self.channel[ch as usize];
        match status & 0xf0 {
            0x90 if d2 > 0 => Event::NoteOn { channel: ch, note: d1, velocity: d2 },
            0x90 | 0x80 => Event::NoteOff { channel: ch, note: d1 },
            0xe0 => {
                c.bend = (((d2 as i32) << 7 | d1 as i32) - 8192) as f32 / 8192.0;
                Event::State
            }
            0xd0 => {
                c.pressure = d1 as f32 / 127.0;
                Event::State
            }
            0xb0 => match d1 {
                1 => {
                    c.modwheel = d2 as f32 / 127.0;
                    Event::State
                }
                2 => {
                    c.breath = d2 as f32 / 127.0;
                    Event::State
                }
                7 => {
                    c.volume = d2 as f32 / 127.0;
                    Event::State
                }
                11 => {
                    c.expression = d2 as f32 / 127.0;
                    Event::State
                }
                74 => {
                    c.slide = d2 as f32 / 127.0;
                    Event::State
                }
                64 => Event::Pedal(d2 >= 64),
                // RPN selection, then data entry: the bend range is RPN 0, 0.
                101 => {
                    c.rpn[0] = d2;
                    Event::State
                }
                100 => {
                    c.rpn[1] = d2;
                    Event::State
                }
                6 => {
                    if c.rpn == [0, 0] {
                        c.bend_range = d2 as f32 + self.data_entry[ch as usize] as f32 / 100.0;
                    }
                    Event::State
                }
                38 => {
                    self.data_entry[ch as usize] = d2;
                    Event::State
                }
                120 | 123 => Event::AllNotesOff,
                121 => {
                    let range = c.bend_range;
                    c.init();
                    c.bend_range = range;
                    Event::State
                }
                _ => Event::None,
            },
            _ => Event::None,
        }
    }
}

/// Frequency of a (possibly fractional) MIDI note, A4 = note 69 = 440 Hz.
pub fn note_hz(note: f64) -> f64 {
    440.0 * libm::exp((note - 69.0) * (core::f64::consts::LN_2 / 12.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make<const N: usize>() -> Voices<N> {
        Voices { slot: [Slot { state: FREE, note: 0, channel: 0, velocity: 0, age: 0 }; N], counter: 0, pedal: false }
    }

    #[test]
    fn free_voices_first_then_the_oldest_releasing_then_the_oldest() {
        let mut v = make::<3>();
        assert_eq!(v.note_on(0, 60, 100, 3), (0, false));
        assert_eq!(v.note_on(0, 62, 100, 3), (1, false));
        assert_eq!(v.note_on(0, 64, 100, 3), (2, false));
        // All taken: the oldest, 60, is stolen.
        assert_eq!(v.note_on(0, 65, 100, 3), (0, true));
        // A releasing one is taken before a held one, even if newer.
        v.note_off(0, 64, |_| {});
        assert_eq!(v.note_on(0, 67, 100, 3), (2, false));
    }

    #[test]
    fn the_limit_holds_and_a_repeated_note_keeps_its_voice() {
        let mut v = make::<8>();
        for n in 0..5 {
            v.note_on(0, 60 + n, 90, 2);
        }
        assert!(v.active() <= 2);
        let mut v = make::<8>();
        let (a, _) = v.note_on(0, 60, 90, 8);
        let (b, _) = v.note_on(0, 60, 90, 8);
        assert_eq!(a, b);
        // The same note on another channel is another voice.
        let (c, _) = v.note_on(1, 60, 90, 8);
        assert_ne!(a, c);
    }

    #[test]
    fn the_pedal_holds_released_keys_until_it_lifts() {
        let mut v = make::<4>();
        v.note_on(0, 60, 90, 4);
        v.note_on(0, 64, 90, 4);
        v.pedal(true, |_| {});
        let mut released = 0;
        v.note_off(0, 60, |_| released += 1);
        assert_eq!(released, 0);
        assert_eq!(v.slot[0].state, SUSTAINED);
        v.pedal(false, |_| released += 1);
        assert_eq!(released, 1);
        assert_eq!(v.slot[0].state, RELEASED);
        assert_eq!(v.slot[1].state, HELD);
        v.all_off(|_| released += 1);
        assert_eq!(released, 2);
        v.free(0);
        v.free(1);
        assert_eq!(v.active(), 0);
    }

    #[test]
    fn midi_messages_are_parsed() {
        let mut m = Midi { channel: [Channel { bend: 0.0, modwheel: 0.0, pressure: 0.0, slide: 0.0, volume: 0.0, breath: 0.0, expression: 0.0, bend_range: 0.0, rpn: [0; 2] }; 16], data_entry: [0; 16] };
        m.init();
        assert_eq!(m.handle(0x93, 60, 100), Event::NoteOn { channel: 3, note: 60, velocity: 100 });
        assert_eq!(m.handle(0x93, 60, 0), Event::NoteOff { channel: 3, note: 60 });
        assert_eq!(m.handle(0x83, 60, 0), Event::NoteOff { channel: 3, note: 60 });
        m.handle(0xe0, 0, 0);
        assert_eq!(m.channel[0].bend, -1.0);
        m.handle(0xe0, 0, 64);
        assert_eq!(m.channel[0].bend, 0.0);
        m.handle(0xb1, 1, 127);
        assert_eq!(m.channel[1].modwheel, 1.0);
        assert_eq!(m.handle(0xb0, 64, 127), Event::Pedal(true));
        assert_eq!(m.handle(0xb0, 64, 0), Event::Pedal(false));
        assert_eq!(m.handle(0xb0, 123, 0), Event::AllNotesOff);
        // RPN 0,0 sets the bend range.
        m.handle(0xb0, 101, 0);
        m.handle(0xb0, 100, 0);
        m.handle(0xb0, 6, 12);
        assert_eq!(m.channel[0].bend_range, 12.0);
        m.handle(0xb0, 121, 0);
        assert_eq!(m.channel[0].bend, 0.0);
        assert_eq!(m.channel[0].bend_range, 12.0);
        assert!((note_hz(69.0) - 440.0).abs() < 1e-9 && (note_hz(81.0) - 880.0).abs() < 1e-9);
    }
}
