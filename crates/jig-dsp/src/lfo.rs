// crates/jig-dsp/src/lfo.rs

//! Low-frequency oscillator shapes as functions of phase, so that a plugin can
//! lock one to the transport's beat (phase from the position) or run it free
//! (phase accumulated), and get the same value either way.

/// The shapes, in the order of the ports that choose them.
pub const SINE: usize = 0;
pub const TRIANGLE: usize = 1;
pub const SQUARE: usize = 2;
pub const RAMP_UP: usize = 3;
pub const RAMP_DOWN: usize = 4;
pub const RANDOM: usize = 5;

/// A value from -1 to 1 for `phase` (0 to 1) of cycle number `cycle`. The
/// random shape holds one value for the cycle, the same for the same cycle.
pub fn value(shape: usize, phase: f64, cycle: u64) -> f64 {
    match shape {
        SINE => libm::sin(2.0 * core::f64::consts::PI * phase),
        TRIANGLE => 4.0 * (0.5 - libm::fabs(phase - 0.5)) - 1.0,
        SQUARE => if phase < 0.5 { 1.0 } else { -1.0 },
        RAMP_UP => 2.0 * phase - 1.0,
        RAMP_DOWN => 1.0 - 2.0 * phase,
        _ => {
            // A hash of the cycle: splitmix64.
            let mut z = cycle.wrapping_add(0x9e3779b97f4a7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            z ^= z >> 31;
            (z >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        }
    }
}

/// Phase and cycle number for a position measured in cycles (`position` may be
/// any real; it wraps).
pub fn at(position: f64) -> (f64, u64) {
    let cycle = libm::floor(position);
    (position - cycle, cycle as i64 as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shapes_run_from_minus_one_to_one() {
        for shape in 0..6 {
            let (lo, hi) = (0..1000).map(|n| value(shape, n as f64 / 1000.0, 3)).fold((9.0f64, -9.0f64), |(l, h), v| (l.min(v), h.max(v)));
            assert!(lo >= -1.0 - 1e-12 && hi <= 1.0 + 1e-12, "shape {shape}: {lo} {hi}");
        }
        assert_eq!(value(SINE, 0.25, 0), 1.0);
        assert_eq!(value(TRIANGLE, 0.0, 0), -1.0);
        assert_eq!(value(TRIANGLE, 0.5, 0), 1.0);
        assert_eq!(value(TRIANGLE, 0.25, 0), 0.0);
        assert_eq!(value(SQUARE, 0.1, 0), 1.0);
        assert_eq!(value(SQUARE, 0.9, 0), -1.0);
        assert_eq!(value(RAMP_UP, 0.0, 0), -1.0);
        assert_eq!(value(RAMP_DOWN, 0.0, 0), 1.0);
    }

    #[test]
    fn random_holds_for_a_cycle_and_differs_between_them() {
        assert_eq!(value(RANDOM, 0.1, 7), value(RANDOM, 0.9, 7));
        assert_ne!(value(RANDOM, 0.1, 7), value(RANDOM, 0.1, 8));
    }

    #[test]
    fn a_position_splits_into_phase_and_cycle() {
        assert_eq!(at(2.25), (0.25, 2));
        let (p, c) = at(-0.25);
        assert!((p - 0.75).abs() < 1e-12 && c == (-1i64) as u64);
    }
}
