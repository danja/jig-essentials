// crates/jig-dsp/src/chord.rs

//! Chords for the generators: the one held on MIDI in, or one of a key's progression. A chord is a
//! root pitch class and the semitones above it of each of its tones, the root first.

use crate::scale;

pub const TONES: usize = 12;
/// The chords of a key's progression, as scale degrees: I, vi, IV, V (taken modulo the scale's length).
pub const PROGRESSION: [i32; 4] = [0, 5, 3, 4];

#[derive(Clone, Copy)]
pub struct Chord {
    /// The pitch class of the root, 0 to 11.
    pub root: i32,
    pub tones: [i32; TONES],
    pub count: usize,
}

impl Chord {
    /// The chord of the keys held (one bit each, by MIDI note): its root is the lowest key and its
    /// tones the pitch classes held. None if nothing is held. A single key gets its fifth.
    pub fn from_held(held: u128) -> Option<Chord> {
        if held == 0 {
            return None;
        }
        let root = (held.trailing_zeros() as i32).rem_euclid(12);
        let mut mask = 0u16;
        for n in 0..128 {
            if held >> n & 1 == 1 {
                mask |= 1 << (n % 12);
            }
        }
        let mut c = Chord { root, tones: [0; TONES], count: 0 };
        for interval in 0..12 {
            if mask >> ((root + interval) % 12) & 1 == 1 {
                c.tones[c.count] = interval;
                c.count += 1;
            }
        }
        Some(c.with_fifth())
    }

    /// The triad on scale degree `degree` (0 is the tonic) of a scale on tonic `key`.
    pub fn from_scale(scale_index: usize, key: i32, degree: i32) -> Chord {
        let root = scale::note(scale_index, key, degree);
        let mut c = Chord { root: root.rem_euclid(12), tones: [0; TONES], count: 0 };
        for k in [0, 2, 4] {
            let t = (scale::note(scale_index, key, degree + k) - root).rem_euclid(12);
            if !c.tones[..c.count].contains(&t) {
                c.tones[c.count] = t;
                c.count += 1;
            }
        }
        c.tones[..c.count].sort_unstable();
        c.with_fifth()
    }

    /// Chord `bar` of the key's progression (one chord to the bar).
    pub fn progression(scale_index: usize, key: i32, bar: i64) -> Chord {
        let len = scale::SCALES[scale_index.min(scale::SCALES.len() - 1)].len() as i32;
        Chord::from_scale(scale_index, key, PROGRESSION[bar.rem_euclid(4) as usize] % len)
    }

    fn with_fifth(mut self) -> Chord {
        if self.count < 2 {
            self.tones[1] = 7;
            self.count = 2;
        }
        self
    }

    /// Whether a note (any octave) is one of the chord's tones.
    pub fn has(&self, note: i32) -> bool {
        let interval = (note - self.root).rem_euclid(12);
        self.tones[..self.count].contains(&interval)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_chord_is_read_from_its_lowest_key_and_its_pitch_classes() {
        let held = (1u128 << 48) | (1 << 52) | (1 << 55) | (1 << 67);
        let c = Chord::from_held(held).unwrap();
        assert_eq!((c.root, &c.tones[..c.count]), (0, &[0, 4, 7][..]));
        assert!(c.has(60) && c.has(64) && !c.has(62));
        // An inversion: the lowest key is the root, as the generators take it.
        let c = Chord::from_held((1u128 << 52) | (1 << 55) | (1 << 60)).unwrap();
        assert_eq!((c.root, &c.tones[..c.count]), (4, &[0, 3, 8][..]));
        assert!(Chord::from_held(0).is_none());
        assert_eq!(&Chord::from_held(1 << 40).unwrap().tones[..2], &[0, 7]);
    }

    #[test]
    fn the_progression_of_c_major_is_one_six_four_five() {
        let roots: Vec<i32> = (0..8).map(|b| Chord::progression(0, 0, b).root).collect();
        assert_eq!(roots, [0, 9, 5, 7, 0, 9, 5, 7]);
        let vi = Chord::progression(0, 0, 1);
        assert_eq!(&vi.tones[..vi.count], &[0, 3, 7], "A minor");
        let minor: Vec<i32> = (0..4).map(|b| Chord::progression(1, 0, b).root).collect();
        assert_eq!(minor, [0, 8, 5, 7]);
        // A small scale still has chords.
        assert!((0..4).all(|b| Chord::progression(5, 2, b).count >= 2));
    }
}
