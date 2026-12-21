// crates/jig-dsp/src/wav.rs

//! Reading a WAV file that sits in memory: PCM 16, 24 and 32 bit and float 32
//! and 64 bit, one to four channels, with the plain and the extensible header.
//! Nothing is copied; `sample` reads from the bytes. A file that is cut short
//! is read as far as it goes. Anything it does not understand is refused, not
//! guessed at.

pub struct Wav<'a> {
    pub channels: usize,
    pub rate: u32,
    pub frames: usize,
    bytes: &'a [u8],
    data: usize,
    width: usize,
    float: bool,
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

impl<'a> Wav<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Wav<'a>> {
        if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
            return None;
        }
        let mut at = 12;
        let mut format: Option<(u16, usize, u32, usize)> = None;
        while at + 8 <= bytes.len() {
            let id = &bytes[at..at + 4];
            let size = u32_at(bytes, at + 4)? as usize;
            let body = at + 8;
            if id == b"fmt " {
                if size < 16 {
                    return None;
                }
                let mut tag = u16_at(bytes, body)?;
                if tag == 0xFFFE {
                    // Extensible: the real format is the first two bytes of the sub-format.
                    if size < 40 {
                        return None;
                    }
                    tag = u16_at(bytes, body + 24)?;
                }
                format = Some((tag, u16_at(bytes, body + 2)? as usize, u32_at(bytes, body + 4)?, u16_at(bytes, body + 14)? as usize));
            } else if id == b"data" {
                let (tag, channels, rate, bits) = format?;
                let float = match (tag, bits) {
                    (1, 16 | 24 | 32) => false,
                    (3, 32 | 64) => true,
                    _ => return None,
                };
                if !(1..=4).contains(&channels) || rate == 0 {
                    return None;
                }
                let width = bits / 8;
                let available = bytes.len().saturating_sub(body).min(size);
                let frames = available / (width * channels);
                if frames == 0 {
                    return None;
                }
                return Some(Wav { channels, rate, frames, bytes, data: body, width, float });
            }
            // Chunks are padded to an even size.
            at = body.checked_add(size)?.checked_add(size & 1)?;
        }
        None
    }

    /// Sample `frame` of `channel`, from -1 to 1 (beyond that for a float file that goes there).
    pub fn sample(&self, frame: usize, channel: usize) -> f32 {
        if frame >= self.frames || channel >= self.channels {
            return 0.0;
        }
        let at = self.data + (frame * self.channels + channel) * self.width;
        let b = &self.bytes[at..at + self.width];
        match (self.float, self.width) {
            (false, 2) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            (false, 3) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8388608.0,
            (false, _) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2147483648.0,
            (true, 4) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            _ => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
        }
    }

    /// `channel` at `rate`, written into `out` from the start; returns how many samples,
    /// at most `out.len()`. The same rate is a copy; another is cubic interpolation.
    pub fn resample_into(&self, channel: usize, rate: f32, out: &mut [f32]) -> usize {
        let step = self.rate as f64 / rate as f64;
        let wanted = ((self.frames as f64 / step) as usize).max(1).min(out.len());
        for (i, o) in out[..wanted].iter_mut().enumerate() {
            let position = i as f64 * step;
            let n = position as usize;
            let t = (position - n as f64) as f32;
            *o = if t == 0.0 {
                self.sample(n, channel)
            } else {
                let at = |k: isize| self.sample((n as isize + k).max(0) as usize, channel);
                let (a, b, c, d) = (at(-1), at(0), at(1), at(2));
                // Catmull-Rom.
                b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
            };
        }
        wanted
    }
}

#[cfg(any(test, feature = "testing"))]
extern crate std;

/// A 16-bit or float WAV, for tests.
#[cfg(any(test, feature = "testing"))]
pub fn make(channels: usize, rate: u32, float: bool, frames: &[std::vec::Vec<f32>]) -> std::vec::Vec<u8> {
    use std::vec::Vec;
    let n = frames[0].len();
    let width = if float { 4 } else { 2 };
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + n * channels * width) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&(if float { 3u16 } else { 1u16 }).to_le_bytes());
    out.extend_from_slice(&(channels as u16).to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * (channels * width) as u32).to_le_bytes());
    out.extend_from_slice(&((channels * width) as u16).to_le_bytes());
    out.extend_from_slice(&((width * 8) as u16).to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((n * channels * width) as u32).to_le_bytes());
    for i in 0..n {
        for c in 0..channels {
            let v = frames[c][i];
            if float {
                out.extend_from_slice(&v.to_le_bytes());
            } else {
                out.extend_from_slice(&((v * 32767.0).round() as i16).to_le_bytes());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    #[test]
    fn it_reads_what_make_writes() {
        let left: Vec<f32> = (0..100).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let right: Vec<f32> = (0..100).map(|i| (i as f32 * 0.03).cos() * 0.25).collect();
        for float in [false, true] {
            let bytes = make(2, 44100, float, &[left.clone(), right.clone()]);
            let wav = Wav::parse(&bytes).unwrap();
            assert_eq!((wav.channels, wav.rate, wav.frames), (2, 44100, 100));
            let tolerance = if float { 0.0 } else { 1.0 / 32768.0 };
            assert!((0..100).all(|i| (wav.sample(i, 0) - left[i]).abs() <= tolerance && (wav.sample(i, 1) - right[i]).abs() <= tolerance));
        }
    }

    #[test]
    fn it_reads_24_bit_and_skips_other_chunks() {
        let mut bytes = make(1, 48000, false, &[vec![0.0; 4]]);
        // Rewrite as 24-bit: header says 24, samples are 3 bytes.
        bytes.truncate(36);
        bytes[34] = 24;
        bytes[32] = 3;
        bytes.extend_from_slice(b"LIST\x03\x00\x00\x00abc\x00"); // an odd chunk, padded
        bytes.extend_from_slice(b"data\x06\x00\x00\x00");
        bytes.extend_from_slice(&[0x00, 0x00, 0x40, 0x00, 0x00, 0xC0]); // +0.5, -0.5
        let wav = Wav::parse(&bytes).unwrap();
        assert_eq!(wav.frames, 2);
        assert_eq!((wav.sample(0, 0), wav.sample(1, 0)), (0.5, -0.5));
    }

    #[test]
    fn it_refuses_what_it_does_not_understand() {
        assert!(Wav::parse(b"not a wav file at all, really").is_none());
        assert!(Wav::parse(&[]).is_none());
        let good = make(1, 48000, false, &[vec![0.1; 10]]);
        let mut eight_bit = good.clone();
        eight_bit[34] = 8;
        assert!(Wav::parse(&eight_bit).is_none());
        let mut five = make(1, 48000, false, &[vec![0.1; 10]]);
        five[22] = 5;
        assert!(Wav::parse(&five).is_none());
        // Cut short: read as far as it goes.
        let cut = &good[..good.len() - 7];
        assert_eq!(Wav::parse(cut).unwrap().frames, 6);
        // A chunk that claims more than the file holds does not loop or panic.
        let mut huge = good.clone();
        huge[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(Wav::parse(&huge).unwrap().frames, 10);
    }

    #[test]
    fn resampling_keeps_a_sine_where_it_was() {
        let sine: Vec<f32> = (0..4410).map(|i| (2.0 * core::f32::consts::PI * 441.0 * i as f32 / 44100.0).sin()).collect();
        let bytes = make(1, 44100, true, &[sine]);
        let wav = Wav::parse(&bytes).unwrap();
        let mut out = vec![0.0f32; 10000];
        let n = wav.resample_into(0, 48000.0, &mut out);
        assert!((n as i32 - 4800).abs() <= 1);
        let worst = (10..n - 10).map(|i| (out[i] - (2.0 * core::f32::consts::PI * 441.0 * i as f32 / 48000.0).sin()).abs()).fold(0.0f32, f32::max);
        assert!(worst < 2.0e-3, "{worst}");
        let mut same = vec![0.0f32; 5000];
        assert_eq!(wav.resample_into(0, 44100.0, &mut same), 4410);
        assert!((0..4410).all(|i| same[i] == wav.sample(i, 0)));
    }
}
