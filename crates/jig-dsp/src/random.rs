// crates/jig-dsp/src/random.rs

//! A random number that depends on where you are, not on what came before. `hash(seed, a, b)` mixes
//! three numbers (a seed, then say a bar and a step) into one; the same three always give the same
//! result, so a generator that plays bar 12 gets the same notes whether it got there by playing,
//! by looping, by jumping or by an offline render.

/// Mix three numbers into 32 well-spread bits (the murmur3 finalizer over a running combination).
pub fn hash(seed: u32, a: u32, b: u32) -> u32 {
    let mut h = seed.wrapping_mul(0x9e37_79b1) ^ 0x85eb_ca6b;
    for x in [a, b] {
        h ^= x.wrapping_mul(0xcc9e_2d51);
        h = h.rotate_left(15).wrapping_mul(0x1b87_3593);
        h ^= h >> 13;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 16;
    }
    h
}

/// A hash as a number in [0, 1).
pub fn unit(h: u32) -> f64 {
    h as f64 * (1.0 / 4_294_967_296.0)
}

/// `unit(hash(..))`.
pub fn chance(seed: u32, a: u32, b: u32) -> f64 {
    unit(hash(seed, a, b))
}

/// A whole number in 0..n (n above 0) from a hash.
pub fn below(h: u32, n: u32) -> u32 {
    ((h as u64 * n.max(1) as u64) >> 32) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_a_function_of_its_inputs() {
        assert_eq!(hash(1, 2, 3), hash(1, 2, 3));
        assert_ne!(hash(1, 2, 3), hash(1, 3, 2));
        assert_ne!(hash(1, 2, 3), hash(2, 2, 3));
        assert_ne!(hash(0, 0, 0), hash(0, 0, 1));
    }

    #[test]
    fn it_is_uniform_and_neighbours_are_unrelated() {
        let mut bins = [0u32; 16];
        let n = 160_000u32;
        for i in 0..n {
            bins[(chance(7, i / 16, i % 16) * 16.0) as usize] += 1;
        }
        for b in bins {
            assert!((b as f64 / (n as f64 / 16.0) - 1.0).abs() < 0.03, "{bins:?}");
        }
        // Consecutive values are not correlated.
        let (mut sum, mut sq) = (0.0, 0.0);
        let mut prev = chance(7, 0, 0);
        for i in 1..n {
            let x = chance(7, 0, i);
            sum += (x - 0.5) * (prev - 0.5);
            sq += (x - 0.5) * (x - 0.5);
            prev = x;
        }
        assert!((sum / sq).abs() < 0.01, "{}", sum / sq);
        assert!((0..1000).all(|i| below(hash(3, i, 0), 7) < 7));
        assert!(chance(0, 0, 0) < 1.0);
    }
}
