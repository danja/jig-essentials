// plugins/jigchordgen/src/voicing.rs
//
// Placing a chord's notes on the keyboard: an inversion stacked up from the Low note, spread out as
// the Spread says, and the distance between two voicings.

pub const MAX_NOTES: usize = 6;
/// Spread 0 is close, which needs no case of its own.
pub const OPEN: usize = 1;
pub const DROP_2: usize = 2;

/// The notes of a voicing, lowest first.
#[derive(Clone, Copy)]
pub struct Voicing {
    pub notes: [i32; MAX_NOTES],
    pub count: usize,
}

impl Voicing {
    /// How far the notes move from `prev`, summed, matching them from the bottom up. If the counts
    /// differ the extra notes are matched to the nearest note of the other chord.
    pub fn movement(&self, prev: &Voicing) -> u32 {
        let mut total = 0;
        for i in 0..self.count.max(prev.count) {
            let (a, b) = (self.notes[i.min(self.count - 1)], prev.notes[i.min(prev.count - 1)]);
            total += (a - b).unsigned_abs();
        }
        total
    }
}

/// The note of pitch class `pc` at or above `from`.
pub fn nearest(pc: i32, from: i32) -> i32 {
    from + (pc - from).rem_euclid(12)
}

/// Chord tones `pcs` (root first) with tone `inversion` in the bass, as low as `low` allows.
pub fn build(pcs: &[i32], inversion: usize, low: i32, spread: usize) -> Voicing {
    let n = pcs.len().min(MAX_NOTES);
    let mut v = Voicing { notes: [0; MAX_NOTES], count: n };
    v.notes[0] = nearest(pcs[inversion % n], low);
    for k in 1..n {
        let pc = pcs[(inversion + k) % n];
        let above = v.notes[k - 1];
        let note = nearest(pc, above);
        // The same pitch class again would double the note; the next octave up is the chord's next tone.
        v.notes[k] = if note == above { note + 12 } else { note };
    }
    match spread {
        OPEN => {
            // The second and fourth notes up an octave: the chord opens out.
            for k in [1, 3] {
                if k < n {
                    v.notes[k] += 12;
                }
            }
        }
        DROP_2 => {
            if n >= 3 {
                v.notes[n - 2] -= 12;
            }
        }
        _ => {}
    }
    v.notes[..n].sort_unstable();
    // Nothing goes below the Low note: lift the whole chord an octave if a dropped note did.
    if v.notes[0] < low {
        for note in &mut v.notes[..n] {
            *note += 12;
        }
    }
    v
}
