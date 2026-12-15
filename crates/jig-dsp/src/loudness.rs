// crates/jig-dsp/src/loudness.rs

use crate::kweight::KWeighting;

/// Loudness to ITU-R BS.1770-4 and EBU R128 / Tech 3341 and 3342, for a stereo
/// signal: momentary (400 ms), short-term (3 s), gated integrated, and loudness
/// range.
///
/// Fixed memory for any length of programme. The signal is measured in 100 ms
/// sub-blocks; a ring of the last 30 gives momentary and short-term, and each
/// gated measurement goes into a histogram of 0.1 LU bins from -70 to +10 LUFS
/// rather than a list that would grow. A bin keeps the exact sum of its
/// blocks' energies, so only the gating decision is quantised, to 0.1 LU.
pub struct Loudness {
    weighting: [KWeighting; 2],
    sub_len: u32,
    sub_pos: u32,
    sub_sum: f64,
    ring: [f64; RING],
    ring_pos: usize,
    ring_filled: usize,
    momentary: f64,
    short_term: f64,
    momentary_max: f64,
    blocks: [u32; BINS],
    block_energy: [f64; BINS],
    short_terms: [u32; BINS],
}

/// Sub-blocks in the short-term window: 3 s of 100 ms.
const RING: usize = 30;
const MOMENTARY_SUBS: usize = 4;
const FLOOR_LUFS: f64 = -70.0;
const BIN_LU: f64 = 0.1;
const BINS: usize = 800;

/// LUFS of a mean-square energy (channel weights of 1 already summed in).
#[inline]
pub fn lufs(energy: f64) -> f64 {
    if energy <= 0.0 {
        f64::NEG_INFINITY
    } else {
        -0.691 + 10.0 * libm::log10(energy)
    }
}

#[inline]
fn energy_of(lufs: f64) -> f64 {
    libm::pow(10.0, (lufs + 0.691) / 10.0)
}

fn bin_of(lufs: f64) -> Option<usize> {
    if !(lufs >= FLOOR_LUFS) {
        return None;
    }
    let i = ((lufs - FLOOR_LUFS) / BIN_LU) as usize;
    Some(i.min(BINS - 1))
}

#[inline]
fn bin_centre(i: usize) -> f64 {
    FLOOR_LUFS + (i as f64 + 0.5) * BIN_LU
}

impl Loudness {
    pub const fn new() -> Self {
        Self {
            weighting: [KWeighting::new(), KWeighting::new()],
            sub_len: 4800,
            sub_pos: 0,
            sub_sum: 0.0,
            ring: [0.0; RING],
            ring_pos: 0,
            ring_filled: 0,
            momentary: 0.0,
            short_term: 0.0,
            momentary_max: 0.0,
            blocks: [0; BINS],
            block_energy: [0.0; BINS],
            short_terms: [0; BINS],
        }
    }

    pub fn set_rate(&mut self, sample_rate: f64) {
        for w in self.weighting.iter_mut() {
            w.set_rate(sample_rate);
        }
        self.sub_len = libm::round(sample_rate / 10.0).max(1.0) as u32;
        self.reset();
    }

    /// Start the measurement again: integrated, range and maximum included.
    pub fn reset(&mut self) {
        for w in self.weighting.iter_mut() {
            w.reset();
        }
        self.sub_pos = 0;
        self.sub_sum = 0.0;
        self.ring = [0.0; RING];
        self.ring_pos = 0;
        self.ring_filled = 0;
        self.momentary = 0.0;
        self.short_term = 0.0;
        self.momentary_max = 0.0;
        self.blocks = [0; BINS];
        self.block_energy = [0.0; BINS];
        self.short_terms = [0; BINS];
    }

    #[inline]
    pub fn process(&mut self, left: f32, right: f32) {
        let l = self.weighting[0].process(left as f64);
        let r = self.weighting[1].process(right as f64);
        self.sub_sum += l * l + r * r;
        self.sub_pos += 1;
        if self.sub_pos >= self.sub_len {
            self.close_sub_block();
        }
    }

    fn close_sub_block(&mut self) {
        self.ring[self.ring_pos] = self.sub_sum / self.sub_len as f64;
        self.ring_pos = (self.ring_pos + 1) % RING;
        self.ring_filled = (self.ring_filled + 1).min(RING);
        self.sub_pos = 0;
        self.sub_sum = 0.0;

        // A 400 ms block every 100 ms is the 75% overlap gating asks for.
        if self.ring_filled >= MOMENTARY_SUBS {
            self.momentary = self.mean_of_last(MOMENTARY_SUBS);
            self.momentary_max = self.momentary_max.max(self.momentary);
            if let Some(i) = bin_of(lufs(self.momentary)) {
                self.blocks[i] += 1;
                self.block_energy[i] += self.momentary;
            }
        }
        // Short-term at 10 Hz, as Tech 3342 asks of the range measurement.
        if self.ring_filled >= RING {
            self.short_term = self.mean_of_last(RING);
            if let Some(i) = bin_of(lufs(self.short_term)) {
                self.short_terms[i] += 1;
            }
        }
    }

    fn mean_of_last(&self, n: usize) -> f64 {
        let mut sum = 0.0;
        for k in 1..=n {
            sum += self.ring[(self.ring_pos + RING - k) % RING];
        }
        sum / n as f64
    }

    /// Momentary loudness, LUFS; -inf before 400 ms have passed.
    pub fn momentary(&self) -> f64 {
        if self.ring_filled >= MOMENTARY_SUBS { lufs(self.momentary) } else { f64::NEG_INFINITY }
    }

    /// Short-term loudness, LUFS; -inf before 3 s have passed.
    pub fn short_term(&self) -> f64 {
        if self.ring_filled >= RING { lufs(self.short_term) } else { f64::NEG_INFINITY }
    }

    /// The highest momentary loudness since reset, LUFS.
    pub fn momentary_max(&self) -> f64 {
        lufs(self.momentary_max)
    }

    /// Gated integrated loudness, LUFS: blocks above -70 LUFS, then those
    /// above 10 LU below their mean.
    pub fn integrated(&self) -> f64 {
        let (mut count, mut energy) = (0u64, 0.0);
        for i in 0..BINS {
            count += self.blocks[i] as u64;
            energy += self.block_energy[i];
        }
        if count == 0 {
            return f64::NEG_INFINITY;
        }
        let gate = lufs(energy / count as f64) - 10.0;
        let (mut count, mut energy) = (0u64, 0.0);
        for i in 0..BINS {
            if bin_centre(i) > gate {
                count += self.blocks[i] as u64;
                energy += self.block_energy[i];
            }
        }
        if count == 0 { f64::NEG_INFINITY } else { lufs(energy / count as f64) }
    }

    /// Loudness range, LU (Tech 3342): short-term values above -70 LUFS and
    /// above 20 LU below their mean, from the 10th to the 95th percentile.
    pub fn range(&self) -> f64 {
        let (mut count, mut energy) = (0u64, 0.0);
        for i in 0..BINS {
            count += self.short_terms[i] as u64;
            energy += self.short_terms[i] as f64 * energy_of(bin_centre(i));
        }
        if count == 0 {
            return 0.0;
        }
        let gate = lufs(energy / count as f64) - 20.0;
        let mut gated = 0u64;
        for i in 0..BINS {
            if bin_centre(i) > gate {
                gated += self.short_terms[i] as u64;
            }
        }
        if gated == 0 {
            return 0.0;
        }
        let low = self.percentile(gate, gated, 0.10);
        let high = self.percentile(gate, gated, 0.95);
        high - low
    }

    /// The gated short-term value at a fraction of the way through, by rank.
    fn percentile(&self, gate: f64, gated: u64, fraction: f64) -> f64 {
        let rank = ((gated as f64 - 1.0) * fraction) as u64;
        let mut seen = 0u64;
        for i in 0..BINS {
            if bin_centre(i) <= gate {
                continue;
            }
            seen += self.short_terms[i] as u64;
            if seen > rank {
                return bin_centre(i);
            }
        }
        bin_centre(BINS - 1)
    }
}

impl Default for Loudness {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48000.0;

    /// A 1 kHz sine at `dbfs` peak in both channels for `seconds`, as the EBU
    /// test signals are specified.
    fn tone(meter: &mut Loudness, dbfs: f64, seconds: f64, phase: &mut f64) {
        let amp = libm::pow(10.0, dbfs / 20.0);
        let step = 2.0 * core::f64::consts::PI * 1000.0 / RATE;
        for _ in 0..(seconds * RATE) as usize {
            let x = (amp * libm::sin(*phase)) as f32;
            *phase += step;
            meter.process(x, x);
        }
    }

    fn meter() -> Box<Loudness> {
        let mut m = Box::new(Loudness::new());
        m.set_rate(RATE);
        m
    }

    #[test]
    fn tech3341_case1_steady_tone_reads_minus_23() {
        let mut m = meter();
        let mut phase = 0.0;
        tone(&mut m, -23.0, 20.0, &mut phase);
        for (name, value) in [("momentary", m.momentary()), ("short-term", m.short_term()), ("integrated", m.integrated())] {
            assert!((value + 23.0).abs() <= 0.1, "{name} {value}");
        }
    }

    #[test]
    fn tech3341_case2_reads_minus_33() {
        let mut m = meter();
        let mut phase = 0.0;
        tone(&mut m, -33.0, 20.0, &mut phase);
        assert!((m.integrated() + 33.0).abs() <= 0.1, "{}", m.integrated());
    }

    #[test]
    fn tech3341_case3_relative_gate() {
        let mut m = meter();
        let mut phase = 0.0;
        tone(&mut m, -36.0, 10.0, &mut phase);
        tone(&mut m, -23.0, 60.0, &mut phase);
        tone(&mut m, -36.0, 10.0, &mut phase);
        assert!((m.integrated() + 23.0).abs() <= 0.1, "{}", m.integrated());
    }

    #[test]
    fn tech3341_case4_absolute_and_relative_gates() {
        let mut m = meter();
        let mut phase = 0.0;
        for (db, s) in [(-72.0, 10.0), (-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0), (-72.0, 10.0)] {
            tone(&mut m, db, s, &mut phase);
        }
        assert!((m.integrated() + 23.0).abs() <= 0.1, "{}", m.integrated());
    }

    #[test]
    fn tech3342_loudness_range() {
        // Cases 1 and 2: 20 s at one level then 20 s at another.
        for (a, b, expected) in [(-20.0, -30.0, 10.0), (-20.0, -15.0, 5.0)] {
            let mut m = meter();
            let mut phase = 0.0;
            tone(&mut m, a, 20.0, &mut phase);
            tone(&mut m, b, 20.0, &mut phase);
            let lra = m.range();
            assert!((lra - expected).abs() <= 1.0, "{a}/{b}: {lra}");
        }
    }

    #[test]
    fn silence_and_reset() {
        let mut m = meter();
        let mut phase = 0.0;
        assert_eq!(m.integrated(), f64::NEG_INFINITY);
        tone(&mut m, -20.0, 5.0, &mut phase);
        assert!(m.integrated() > -21.0);
        m.reset();
        assert_eq!(m.integrated(), f64::NEG_INFINITY);
        assert_eq!(m.momentary(), f64::NEG_INFINITY);
    }
}
