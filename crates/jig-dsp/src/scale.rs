// crates/jig-dsp/src/scale.rs

//! Keys and scales. A scale is a list of semitone offsets from its tonic;
//! "unrolled" index k runs through them and on into the next octave, so a
//! note a number of steps away is just k plus that number.

/// Major, natural minor, Dorian, Mixolydian, harmonic minor, major pentatonic, chromatic, blues.
pub const SCALES: [&[i32]; 8] = [
    &[0, 2, 4, 5, 7, 9, 11],
    &[0, 2, 3, 5, 7, 8, 10],
    &[0, 2, 3, 5, 7, 9, 10],
    &[0, 2, 4, 5, 7, 9, 10],
    &[0, 2, 3, 5, 7, 8, 11],
    &[0, 2, 4, 7, 9],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    &[0, 3, 5, 6, 7, 10],
];

fn degrees(scale: usize) -> &'static [i32] {
    SCALES[scale.min(SCALES.len() - 1)]
}

/// The MIDI note at unrolled index `k` of the scale on tonic pitch class `key` (0 = C).
pub fn note(scale: usize, key: i32, k: i32) -> i32 {
    let d = degrees(scale);
    let n = d.len() as i32;
    12 * k.div_euclid(n) + key + d[k.rem_euclid(n) as usize]
}

/// The unrolled index of the scale note nearest `midi` (which may be fractional).
pub fn nearest(scale: usize, key: i32, midi: f32) -> i32 {
    let n = degrees(scale).len() as i32;
    let around = (libm::floorf((midi - key as f32) / 12.0) as i32) * n;
    let mut best = (f32::MAX, around);
    for k in around - n..=around + 2 * n {
        let distance = (note(scale, key, k) as f32 - midi).abs();
        if distance < best.0 {
            best = (distance, k);
        }
    }
    best.1
}

/// How many semitones to move a sound at `midi` so that it lands `steps` scale steps from
/// the scale note nearest it. The sound's own deviation from that note comes along.
pub fn shift(scale: usize, key: i32, midi: f32, steps: i32) -> i32 {
    let k = nearest(scale, key, midi);
    note(scale, key, k + steps) - note(scale, key, k)
}

/// A musical interval as steps: 1 is a unison, 3 a third above, −3 a third below.
pub fn steps_of(interval: i32) -> i32 {
    match interval {
        0 | 1 | -1 => 0,
        n if n > 0 => n - 1,
        n => n + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_third_above_in_c_major() {
        let s = steps_of(3);
        assert_eq!(s, 2);
        assert_eq!(shift(0, 0, 60.0, s), 4); // C -> E
        assert_eq!(shift(0, 0, 62.0, s), 3); // D -> F
        assert_eq!(shift(0, 0, 64.0, s), 3); // E -> G
        assert_eq!(shift(0, 0, 71.0, s), 3); // B -> D
        assert_eq!(shift(0, 0, 60.4, s), 4); // a little sharp is still C
    }

    #[test]
    fn a_third_below_and_other_keys() {
        assert_eq!(steps_of(-3), -2);
        assert_eq!(shift(0, 0, 64.0, steps_of(-3)), -4); // E -> C
        assert_eq!(shift(0, 0, 65.0, steps_of(-3)), -3); // F -> D
        // A minor: A -> C is a minor third up.
        assert_eq!(shift(1, 9, 69.0, steps_of(3)), 3);
        // G major: F sharp is the seventh, so a third above is A.
        assert_eq!(shift(0, 7, 66.0, steps_of(3)), 3);
        assert_eq!(note(5, 0, 5), 12); // pentatonic: an octave is five steps
    }

    #[test]
    fn it_reaches_into_other_octaves() {
        assert_eq!(note(0, 0, -1), -1);
        assert_eq!(note(0, 0, nearest(0, 0, 36.2)), 36);
        // Half way between two scale notes goes to the lower.
        assert_eq!(note(0, 0, nearest(0, 0, 37.0)), 36);
        assert_eq!(note(0, 0, nearest(0, 0, -3.0)), -3);
    }
}
