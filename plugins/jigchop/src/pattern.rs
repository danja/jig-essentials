// plugins/jigchop/src/pattern.rs
//
// The written pattern: one word a sixteenth. design.md has the grammar. A text
// with anything in it that is not understood is refused whole, and says which
// word, since a pattern that plays most of what was written is harder to put right.

use crate::kit::{GHOST, HAT, KICK, SNARE};

/// 32 bars.
pub const MAX_WORDS: usize = 512;
pub const MAX_REPEATS: u8 = 8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// The last slice runs on.
    Rest,
    Stop,
    /// By number, from 0.
    Slice(u8),
    /// Any slice of a kind, or its nth, from 0.
    Kind(u8, Option<u8>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Word {
    pub what: What,
    pub repeats: u8,
    pub velocity: f32,
    pub reverse: bool,
}

/// Valid as zeros: no words, so silence.
#[derive(Clone, Copy)]
pub struct Pattern {
    words: [Word; MAX_WORDS],
    count: usize,
}

fn number(b: &[u8], at: &mut usize) -> Option<u32> {
    let from = *at;
    let mut n = 0u32;
    while let Some(d) = b.get(*at).filter(|c| c.is_ascii_digit()) {
        n = n * 10 + (d - b'0') as u32;
        *at += 1;
        if *at - from > 3 {
            return None;
        }
    }
    if *at > from { Some(n) } else { None }
}

/// `7`, `k`, `s2`, with `*3`, `-`, `--` and `r` after it in any order, each once; or `.` or `x` alone.
fn word(b: &[u8]) -> Option<Word> {
    let plain = |what| Word { what, repeats: 1, velocity: 1.0, reverse: false };
    match b {
        b"." => return Some(plain(What::Rest)),
        b"x" | b"X" => return Some(plain(What::Stop)),
        _ => {}
    }
    let mut at = 0;
    let first = b.first()?;
    let what = if first.is_ascii_digit() {
        let n = number(b, &mut at)?;
        if n == 0 || n > 255 {
            return None;
        }
        What::Slice(n as u8 - 1)
    } else {
        let kind = match first.to_ascii_lowercase() {
            b'k' => KICK,
            b's' => SNARE,
            b'g' => GHOST,
            b'h' => HAT,
            _ => return None,
        };
        at = 1;
        let nth = if b.get(1).is_some_and(|c| c.is_ascii_digit()) {
            let n = number(b, &mut at)?;
            if n == 0 || n > 255 {
                return None;
            }
            Some(n as u8 - 1)
        } else {
            None
        };
        What::Kind(kind, nth)
    };
    let mut w = plain(what);
    let (mut repeated, mut quiet) = (false, false);
    while at < b.len() {
        match b[at] {
            b'*' if !repeated => {
                at += 1;
                let n = number(b, &mut at)?;
                if n == 0 || n > MAX_REPEATS as u32 {
                    return None;
                }
                w.repeats = n as u8;
                repeated = true;
            }
            b'-' if !quiet => {
                at += 1;
                w.velocity = 0.5;
                if b.get(at) == Some(&b'-') {
                    at += 1;
                    w.velocity = 0.25;
                }
                quiet = true;
            }
            b'r' | b'R' if !w.reverse => {
                at += 1;
                w.reverse = true;
            }
            _ => return None,
        }
    }
    Some(w)
}

/// The words of a text: apart from spaces, bar lines and what follows a `#` on a line.
fn words(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split(|&c| c == b'\n' || c == b'\r')
        .filter_map(|line| line.split(|&c| c == b'#').next())
        .flat_map(|line| line.split(|&c| c == b' ' || c == b'\t' || c == b'|' || c == b','))
        .filter(|w| !w.is_empty())
}

impl Pattern {
    pub fn clear(&mut self) {
        self.count = 0;
    }

    /// Take a text. Where it cannot be, the pattern stays as it was and the number of the first bad word, from 1, comes back.
    pub fn read(&mut self, text: &[u8]) -> Result<(), usize> {
        let mut count = 0;
        for w in words(text) {
            count += 1;
            if count > MAX_WORDS || word(w).is_none() {
                return Err(count);
            }
        }
        for (slot, w) in self.words.iter_mut().zip(words(text).filter_map(word)) {
            *slot = w;
        }
        self.count = count;
        Ok(())
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// The word at a step of the song, and its place in the pattern.
    pub fn at(&self, step: i64) -> Option<(Word, u32)> {
        if self.count == 0 {
            return None;
        }
        let i = step.rem_euclid(self.count as i64) as usize;
        Some((self.words[i], i as u32))
    }
}
