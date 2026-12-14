// crates/jig-dsp/src/gain.rs

/// Decibels to linear gain. 0 dB is exactly 1.0, which bit-transparency at
/// default settings depends on.
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    if db == 0.0 {
        return 1.0;
    }
    libm::powf(10.0, db / 20.0)
}

/// Linear gain to decibels, floored so silence is a finite number.
#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * libm::log10f(libm::fabsf(gain).max(1.0e-12))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_is_exact() {
        assert_eq!(db_to_gain(0.0), 1.0);
    }

    #[test]
    fn round_trips() {
        for db in [-48.0f32, -6.0, 3.0, 24.0] {
            assert!((gain_to_db(db_to_gain(db)) - db).abs() < 1.0e-4);
        }
        assert!((db_to_gain(-6.0206) - 0.5).abs() < 1.0e-5);
    }
}
