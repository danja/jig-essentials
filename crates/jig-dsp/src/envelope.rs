// crates/jig-dsp/src/envelope.rs

//! An ADSR envelope. Attack is a line; decay and release fall exponentially, and their times
//! are the time to fall by 60 dB (a factor of 1000), so a time means the same whatever the
//! levels. Valid as zeros (idle, at 0).

const IDLE: u8 = 0;
const ATTACK: u8 = 1;
const DECAY: u8 = 2;
const SUSTAIN: u8 = 3;
const RELEASE: u8 = 4;
/// Where an exponential fall is called finished: -60 dB.
const DONE: f64 = 0.001;

#[derive(Clone, Copy)]
pub struct Adsr {
    stage: u8,
    level: f64,
    rise: f64,
    decay: f64,
    sustain: f64,
    release: f64,
}

/// The per-sample multiplier of a fall that takes `seconds` to drop by 60 dB.
fn fall(rate: f64, seconds: f64) -> f64 {
    libm::exp(libm::log(DONE) / (seconds.max(0.0005) * rate))
}

impl Adsr {
    /// Times in seconds; `sustain` is a level, 0 to 1.
    pub fn set(&mut self, rate: f64, attack: f64, decay: f64, sustain: f64, release: f64) {
        self.rise = 1.0 / (attack.max(0.0005) * rate);
        self.decay = fall(rate, decay);
        self.sustain = sustain.clamp(0.0, 1.0);
        self.release = fall(rate, release);
    }

    /// Start a note. The level is not reset, so a stolen voice does not click.
    pub fn gate_on(&mut self) {
        self.stage = ATTACK;
    }

    pub fn gate_off(&mut self) {
        if self.stage != IDLE {
            self.stage = RELEASE;
        }
    }

    pub fn kill(&mut self) {
        self.stage = IDLE;
        self.level = 0.0;
    }

    pub fn is_idle(&self) -> bool {
        self.stage == IDLE
    }

    pub fn is_released(&self) -> bool {
        self.stage == RELEASE
    }

    pub fn level(&self) -> f64 {
        self.level
    }

    #[inline]
    pub fn next(&mut self) -> f64 {
        match self.stage {
            ATTACK => {
                self.level += self.rise;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = DECAY;
                }
            }
            DECAY => {
                // Falls toward the sustain level, as far as it is from 1 in 1000ths of the way.
                self.level = self.sustain + (self.level - self.sustain) * self.decay;
                if self.level - self.sustain < DONE * (1.0 - self.sustain).max(0.01) {
                    self.level = self.sustain;
                    self.stage = SUSTAIN;
                }
            }
            SUSTAIN => self.level = self.sustain,
            RELEASE => {
                self.level *= self.release;
                if self.level < DONE * 0.1 {
                    self.level = 0.0;
                    self.stage = IDLE;
                }
            }
            _ => {}
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(a: f64, d: f64, s: f64, r: f64) -> Adsr {
        let mut e = Adsr { stage: 0, level: 0.0, rise: 0.0, decay: 0.0, sustain: 0.0, release: 0.0 };
        e.set(48000.0, a, d, s, r);
        e
    }

    #[test]
    fn attack_is_a_line_of_the_set_time() {
        let mut e = make(0.1, 0.2, 0.5, 0.3);
        e.gate_on();
        let n = (0..48000).position(|_| e.next() >= 1.0).unwrap();
        assert!((n as f64 - 4800.0).abs() < 5.0, "{n}");
    }

    #[test]
    fn decay_and_release_times_are_to_minus_sixty_decibels() {
        let mut e = make(0.001, 0.2, 0.0, 0.3);
        e.gate_on();
        while e.stage != DECAY {
            e.next();
        }
        let n = (0..48000).position(|_| e.next() <= 0.001).unwrap();
        assert!((n as f64 / 48000.0 - 0.2).abs() < 0.01, "{n}");
        let mut e = make(0.001, 0.2, 1.0, 0.3);
        e.gate_on();
        for _ in 0..4000 {
            e.next();
        }
        assert_eq!(e.next(), 1.0);
        e.gate_off();
        let n = (0..48000).position(|_| e.next() <= 0.001).unwrap();
        assert!((n as f64 / 48000.0 - 0.3).abs() < 0.015, "{n}");
        while !e.is_idle() {
            e.next();
        }
        assert_eq!(e.level(), 0.0);
    }

    #[test]
    fn sustain_holds_and_a_retrigger_continues_from_where_it_was() {
        let mut e = make(0.01, 0.05, 0.4, 0.5);
        e.gate_on();
        for _ in 0..48000 {
            e.next();
        }
        assert_eq!(e.level(), 0.4);
        e.gate_off();
        for _ in 0..2000 {
            e.next();
        }
        let before = e.level();
        e.gate_on();
        let after = e.next();
        assert!((after - before).abs() < 0.005, "{before} {after}: no jump on a steal");
    }
}
