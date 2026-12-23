// plugins/jigbassgen/src/styles.rs
//
// The six styles: for each of sixteen steps, how likely a note is (1 is a core note, which plays at
// any density from 50%), whether it is accented, and a function that says what the note is.

/// What a note is, relative to the chord.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Root,
    Octave,
    Third,
    Fifth,
    /// A chord tone chosen at random.
    Chord,
    /// This many steps up the scale from the root.
    Up(u8),
    Down(u8),
    /// A scale step below the next bar's root, leading to it.
    Approach,
    /// Any of a few useful scale notes, at random.
    Any,
}

#[derive(Clone, Copy)]
pub struct Slot {
    pub weight: f64,
    pub accent: bool,
}

pub struct Style {
    pub steps: [Slot; 16],
    pub role: fn(&Slot, usize, u32) -> Role,
    /// Some notes run on into the next.
    pub slides: bool,
}

const fn s(weight: f64, accent: bool) -> Slot {
    Slot { weight, accent }
}

const OFF: Slot = s(0.0, false);
const X: Slot = s(1.0, false);
const XA: Slot = s(1.0, true);

fn root(_: &Slot, _: usize, _: u32) -> Role {
    Role::Root
}

fn octaves(_: &Slot, step: usize, _: u32) -> Role {
    if step / 2 % 2 == 0 { Role::Root } else { Role::Octave }
}

fn walking(slot: &Slot, step: usize, pick: u32) -> Role {
    if slot.weight < 1.0 {
        // The off-beat passing notes.
        return if pick & 1 == 0 { Role::Up(1) } else { Role::Down(1) };
    }
    match step / 4 % 4 {
        0 => Role::Root,
        1 => Role::Chord,
        2 => Role::Fifth,
        _ => Role::Approach,
    }
}

fn funk(_: &Slot, _: usize, pick: u32) -> Role {
    match pick % 8 {
        0..=2 => Role::Root,
        3 | 4 => Role::Fifth,
        5 => Role::Octave,
        6 => Role::Down(2),
        _ => Role::Chord,
    }
}

fn acid(_: &Slot, step: usize, pick: u32) -> Role {
    if step == 0 {
        return Role::Root;
    }
    match pick % 9 {
        0..=2 => Role::Root,
        3 => Role::Up(1),
        4 => Role::Up(2),
        5 => Role::Fifth,
        6 => Role::Octave,
        7 => Role::Any,
        _ => Role::Down(1),
    }
}

fn arpeggio(_: &Slot, step: usize, _: u32) -> Role {
    match step / 2 % 4 {
        0 => Role::Root,
        1 => Role::Third,
        2 => Role::Fifth,
        _ => Role::Octave,
    }
}

pub const STYLES: [Style; 6] = [
    // Root: the first beat, and the third beat less surely; more with density
    Style { steps: [XA, OFF, OFF, OFF, s(0.3, false), OFF, OFF, OFF, s(0.6, false), OFF, OFF, OFF, s(0.3, false), OFF, OFF, OFF], role: root, slides: false },
    // Octaves: eighths, alternating the root and its octave
    Style { steps: [XA, OFF, X, OFF, X, OFF, X, OFF, XA, OFF, X, OFF, X, OFF, X, OFF], role: octaves, slides: false },
    // Walking: four to the bar, with passing notes between at higher density
    Style { steps: [XA, OFF, s(0.3, false), OFF, X, OFF, s(0.3, false), OFF, X, OFF, s(0.3, false), OFF, X, OFF, s(0.3, false), OFF], role: walking, slides: false },
    // Funk: syncopated
    Style { steps: [XA, OFF, OFF, s(0.3, false), OFF, OFF, s(0.2, false), OFF, s(0.3, false), OFF, XA, OFF, OFF, s(0.2, false), OFF, OFF], role: funk, slides: false },
    // Acid: sixteenths, a few accents, slides
    Style { steps: [XA, s(0.3, false), s(0.5, false), s(0.4, false), s(0.7, true), s(0.3, false), s(0.5, false), s(0.4, false), s(0.8, false), s(0.3, false), s(0.5, true), s(0.4, false), s(0.7, false), s(0.3, false), s(0.5, false), s(0.4, true)], role: acid, slides: true },
    // Arpeggio: eighths up the chord
    Style { steps: [XA, OFF, X, OFF, X, OFF, X, OFF, X, OFF, X, OFF, X, OFF, X, OFF], role: arpeggio, slides: false },
];
