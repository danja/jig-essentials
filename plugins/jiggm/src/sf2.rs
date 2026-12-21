// plugins/jiggm/src/sf2.rs
//
// A reader for SoundFont 2 files that stay in memory as they were loaded. `Layout::parse` finds the
// chunks (and refuses a file that is cut short or malformed); everything else reads records from the
// bytes on demand, with every index checked, so a bank that lies about its own sizes gives silence
// and not a crash. Nothing is allocated or copied. Modulators (pmod, imod) are not read: a bank's
// own envelopes, filter, pan, tuning and loops are used; its LFOs and modulation envelope are not.

const PHDR: usize = 38;
const PBAG: usize = 4;
const PGEN: usize = 4;
const INST: usize = 22;
const IBAG: usize = 4;
const IGEN: usize = 4;
const SHDR: usize = 46;

// Generator numbers used here.
const START_OFS: usize = 0;
const END_OFS: usize = 1;
const LOOP_START_OFS: usize = 2;
const LOOP_END_OFS: usize = 3;
const START_COARSE: usize = 4;
const FILTER_FC: usize = 8;
const FILTER_Q: usize = 9;
const END_COARSE: usize = 12;
const PAN: usize = 17;
const DELAY: usize = 33;
const ATTACK: usize = 34;
const HOLD: usize = 35;
const DECAY: usize = 36;
const SUSTAIN: usize = 37;
const RELEASE: usize = 38;
const KEY_HOLD: usize = 39;
const KEY_DECAY: usize = 40;
const INSTRUMENT: usize = 41;
const KEY_RANGE: usize = 43;
const VEL_RANGE: usize = 44;
const LOOP_START_COARSE: usize = 45;
const KEYNUM: usize = 46;
const ATTENUATION: usize = 48;
const LOOP_END_COARSE: usize = 50;
const COARSE_TUNE: usize = 51;
const FINE_TUNE: usize = 52;
const SAMPLE_ID: usize = 53;
const SAMPLE_MODES: usize = 54;
const SCALE_TUNING: usize = 56;
const EXCLUSIVE: usize = 57;
const ROOT_KEY: usize = 58;
const GENS: usize = 64;

/// Generators a preset may not offset: they are not amounts, or only an instrument may say them.
const PRESET_DENIED: u64 = (1 << START_OFS) | (1 << END_OFS) | (1 << LOOP_START_OFS) | (1 << LOOP_END_OFS) | (1 << START_COARSE) | (1 << END_COARSE) | (1 << LOOP_START_COARSE) | (1 << LOOP_END_COARSE) | (1 << KEYNUM) | (1 << SAMPLE_MODES) | (1 << EXCLUSIVE) | (1 << ROOT_KEY) | (1 << KEY_RANGE) | (1 << VEL_RANGE) | (1 << SAMPLE_ID) | (1 << INSTRUMENT);

fn u16_at(b: &[u8], i: usize) -> u16 {
    match (b.get(i), b.get(i + 1)) {
        (Some(a), Some(c)) => u16::from_le_bytes([*a, *c]),
        _ => 0,
    }
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u16_at(b, i) as u32 | (u16_at(b, i + 2) as u32) << 16
}

/// Where a chunk's body is: its offset and length in the file.
#[derive(Clone, Copy)]
struct Span {
    at: usize,
    len: usize,
}

#[derive(Clone, Copy)]
pub struct Layout {
    smpl: Span,
    phdr: Span,
    pbag: Span,
    pgen: Span,
    inst: Span,
    ibag: Span,
    igen: Span,
    shdr: Span,
}

/// What a note needs from one zone of a preset, with the generators resolved.
#[derive(Clone, Copy)]
pub struct Zone {
    pub start: usize,
    pub end: usize,
    pub loop_start: usize,
    pub loop_end: usize,
    pub rate: f64,
    /// The note the sample was recorded at.
    pub root: f64,
    /// Cents added to the pitch, and cents per key (100 normally).
    pub tune: f64,
    pub scale: f64,
    /// 0 no loop, 1 loop, 3 loop while the key is down.
    pub loops: u8,
    /// Pan, -1 to 1.
    pub pan: f64,
    pub gain: f64,
    pub fc: f64,
    pub q_db: f64,
    pub delay: f64,
    pub attack: f64,
    pub hold: f64,
    pub decay: f64,
    pub sustain: f64,
    pub release: f64,
    pub exclusive: u16,
    /// A key the zone fixes, or -1.
    pub key: i32,
}

#[derive(Clone, Copy)]
struct Gens {
    v: [i32; GENS],
    set: u64,
}

impl Gens {
    fn empty() -> Gens {
        Gens { v: [0; GENS], set: 0 }
    }

    fn put(&mut self, id: usize, amount: i32) {
        if id < GENS {
            self.v[id] = amount;
            self.set |= 1 << id;
        }
    }

    /// The zone says it, or else the global zone does.
    fn over(self, local: Gens) -> Gens {
        let mut out = self;
        for id in 0..GENS {
            if local.set >> id & 1 == 1 {
                out.v[id] = local.v[id];
                out.set |= 1 << id;
            }
        }
        out
    }

    fn range(&self, id: usize, value: u8) -> bool {
        if self.set >> id & 1 == 0 {
            return true;
        }
        let (lo, hi) = ((self.v[id] & 255) as u8, (self.v[id] >> 8 & 255) as u8);
        value >= lo && value <= hi
    }
}

/// An instrument generator's value when no zone says.
fn default(id: usize) -> i32 {
    match id {
        FILTER_FC => 13500,
        DELAY | ATTACK | HOLD | DECAY | RELEASE => -12000,
        SCALE_TUNING => 100,
        ROOT_KEY | KEYNUM => -1,
        _ => 0,
    }
}

fn seconds(timecents: f64) -> f64 {
    libm::exp(timecents * (core::f64::consts::LN_2 / 1200.0))
}

/// The body of a RIFF chunk, or None if the file ends first.
fn span(bytes: &[u8], at: usize, size: usize) -> Option<Span> {
    let end = at.checked_add(size)?;
    if end > bytes.len() {
        return None;
    }
    Some(Span { at, len: size })
}

impl Layout {
    /// None for anything that is not a complete SF2 (version 2) file with all its tables.
    pub fn parse(bytes: &[u8]) -> Option<Layout> {
        if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"sfbk" {
            return None;
        }
        let mut found: [Option<Span>; 8] = [None; 8];
        let mut at = 12;
        while at + 8 <= bytes.len() {
            let id = &bytes[at..at + 4];
            let size = u32_at(bytes, at + 4) as usize;
            let body = at + 8;
            if id == b"LIST" {
                let kind = bytes.get(body..body + 4)?;
                if kind == b"sdta" || kind == b"pdta" {
                    let mut sub = body + 4;
                    let end = body.checked_add(size)?.min(bytes.len());
                    while sub + 8 <= end {
                        let sid = &bytes[sub..sub + 4];
                        let ssize = u32_at(bytes, sub + 4) as usize;
                        let which = match sid {
                            b"smpl" => Some(0),
                            b"phdr" => Some(1),
                            b"pbag" => Some(2),
                            b"pgen" => Some(3),
                            b"inst" => Some(4),
                            b"ibag" => Some(5),
                            b"igen" => Some(6),
                            b"shdr" => Some(7),
                            _ => None,
                        };
                        let s = span(bytes, sub + 8, ssize)?;
                        if let Some(k) = which {
                            found[k] = Some(s);
                        }
                        sub = sub.checked_add(8 + ssize + (ssize & 1))?;
                    }
                }
            }
            at = body.checked_add(size + (size & 1))?;
        }
        let l = Layout { smpl: found[0]?, phdr: found[1]?, pbag: found[2]?, pgen: found[3]?, inst: found[4]?, ibag: found[5]?, igen: found[6]?, shdr: found[7]? };
        let sized = |s: Span, n: usize| s.len % n == 0 && s.len >= n;
        if !(sized(l.phdr, PHDR) && sized(l.pbag, PBAG) && sized(l.pgen, PGEN) && sized(l.inst, INST) && sized(l.ibag, IBAG) && sized(l.igen, IGEN) && sized(l.shdr, SHDR)) {
            return None;
        }
        // The sample data is 16 bit words.
        if l.smpl.len % 2 != 0 {
            return None;
        }
        Some(l)
    }

    /// The number of presets, not counting the terminal record.
    pub fn presets(&self) -> usize {
        self.phdr.len / PHDR - 1
    }

    fn preset_field(&self, bytes: &[u8], p: usize, off: usize) -> u16 {
        u16_at(bytes, self.phdr.at + p * PHDR + off)
    }

    /// The first preset with this bank and program.
    pub fn find(&self, bytes: &[u8], bank: u16, program: u16) -> Option<usize> {
        (0..self.presets()).find(|&p| self.preset_field(bytes, p, 20) == program && self.preset_field(bytes, p, 22) == bank)
    }

    /// Where a sample's i-th point is, as -1 to 1.
    #[inline]
    pub fn sample(&self, bytes: &[u8], i: usize) -> f32 {
        if i >= self.smpl.len / 2 {
            return 0.0;
        }
        let at = self.smpl.at + 2 * i;
        (u16_at(bytes, at) as i16) as f32 * (1.0 / 32768.0)
    }

    pub fn points(&self) -> usize {
        self.smpl.len / 2
    }

    /// The generators of bag `b` of a table: `bag` and `gen` are the table's spans, `size` its generator record size.
    fn read_gens(&self, bytes: &[u8], bag: Span, gen: Span, b: usize) -> Gens {
        let bags = bag.len / 4;
        let mut g = Gens::empty();
        if b + 1 >= bags {
            return g;
        }
        let first = u16_at(bytes, bag.at + b * 4) as usize;
        let last = u16_at(bytes, bag.at + (b + 1) * 4) as usize;
        let gens = gen.len / 4;
        for k in first..last.min(gens) {
            let id = u16_at(bytes, gen.at + k * 4) as usize;
            let raw = u16_at(bytes, gen.at + k * 4 + 2);
            // Ranges are two bytes; everything else is a signed amount.
            let amount = if id == KEY_RANGE || id == VEL_RANGE || id == INSTRUMENT || id == SAMPLE_ID { raw as i32 } else { (raw as i16) as i32 };
            g.put(id, amount);
            // The last generator of a zone is the instrument or the sample; nothing after it counts.
            if id == INSTRUMENT || id == SAMPLE_ID {
                break;
            }
        }
        g
    }

    /// Fill `out` with the zones of a preset that sound for this key and velocity. Returns how many.
    pub fn zones(&self, bytes: &[u8], preset: usize, key: u8, vel: u8, out: &mut [Zone]) -> usize {
        let mut count = 0;
        if preset >= self.presets() {
            return 0;
        }
        let pb0 = self.preset_field(bytes, preset, 24) as usize;
        let pb1 = self.preset_field(bytes, preset + 1, 24) as usize;
        let mut pglobal = Gens::empty();
        for pb in pb0..pb1.min(self.pbag.len / 4) {
            let pz = self.read_gens(bytes, self.pbag, self.pgen, pb);
            if pz.set >> INSTRUMENT & 1 == 0 {
                if pb == pb0 {
                    pglobal = pz;
                }
                continue;
            }
            let pgens = pglobal.over(pz);
            if !pz_in_range(&pglobal, &pz, key, vel) {
                continue;
            }
            let inst = pz.v[INSTRUMENT] as usize;
            if inst + 1 >= self.inst.len / INST {
                continue;
            }
            let ib0 = u16_at(bytes, self.inst.at + inst * INST + 20) as usize;
            let ib1 = u16_at(bytes, self.inst.at + (inst + 1) * INST + 20) as usize;
            let mut iglobal = Gens::empty();
            for ib in ib0..ib1.min(self.ibag.len / 4) {
                let iz = self.read_gens(bytes, self.ibag, self.igen, ib);
                if iz.set >> SAMPLE_ID & 1 == 0 {
                    if ib == ib0 {
                        iglobal = iz;
                    }
                    continue;
                }
                if !pz_in_range(&iglobal, &iz, key, vel) {
                    continue;
                }
                if count >= out.len() {
                    return count;
                }
                if let Some(z) = self.zone(bytes, iglobal.over(iz), pgens, key) {
                    out[count] = z;
                    count += 1;
                }
            }
        }
        count
    }

    fn zone(&self, bytes: &[u8], i: Gens, p: Gens, key: u8) -> Option<Zone> {
        let sample = i.v[SAMPLE_ID] as usize;
        // The last record is the terminal one, not a sample.
        if sample + 1 >= self.shdr.len / SHDR {
            return None;
        }
        let h = self.shdr.at + sample * SHDR;
        // A generator's value: the instrument's (or its default) plus the preset's offset where one is allowed.
        let g = |id: usize| -> i32 {
            let base = if i.set >> id & 1 == 1 { i.v[id] } else { default(id) };
            let offset = if p.set >> id & 1 == 1 && PRESET_DENIED >> id & 1 == 0 { p.v[id] } else { 0 };
            base + offset
        };
        let limit = self.points();
        let at = |header: usize, ofs: usize, coarse: usize| -> usize {
            let v = u32_at(bytes, h + header) as i64 + g(ofs) as i64 + 32768 * g(coarse) as i64;
            v.clamp(0, limit as i64) as usize
        };
        let start = at(20, START_OFS, START_COARSE);
        let end = at(24, END_OFS, END_COARSE);
        if end <= start + 1 {
            return None;
        }
        let loop_start = at(28, LOOP_START_OFS, LOOP_START_COARSE).clamp(start, end);
        let loop_end = at(32, LOOP_END_OFS, LOOP_END_COARSE).clamp(start, end);
        let rate = u32_at(bytes, h + 36) as f64;
        if rate < 1.0 {
            return None;
        }
        let header_root = bytes.get(h + 40).copied().unwrap_or(60);
        let correction = bytes.get(h + 41).copied().unwrap_or(0) as i8;
        let root = if g(ROOT_KEY) >= 0 && g(ROOT_KEY) < 128 { g(ROOT_KEY) as f64 } else if header_root < 128 { header_root as f64 } else { 60.0 };
        let loops = match g(SAMPLE_MODES) & 3 {
            1 => 1,
            3 => 3,
            _ => 0,
        };
        let fixed = if g(KEYNUM) >= 0 && g(KEYNUM) < 128 { g(KEYNUM) } else { -1 };
        let k = if fixed >= 0 { fixed as f64 } else { key as f64 };
        // Higher keys have a shorter hold and decay, by the amounts the zone says.
        let tc = |id: usize, scale_id: usize| -> f64 { (g(id) as f64 + if scale_id > 0 { (60.0 - k) * g(scale_id) as f64 } else { 0.0 }).clamp(-12000.0, 8000.0) };
        let sustain_cb = (g(SUSTAIN) as f64).clamp(0.0, 1440.0);
        Some(Zone {
            start,
            end,
            loop_start,
            loop_end: if loop_end > loop_start + 1 { loop_end } else { end },
            rate,
            root,
            tune: 100.0 * g(COARSE_TUNE) as f64 + g(FINE_TUNE) as f64 + correction as f64,
            scale: g(SCALE_TUNING) as f64,
            loops: if loop_end > loop_start + 1 { loops } else { 0 },
            pan: (g(PAN) as f64 / 500.0).clamp(-1.0, 1.0),
            gain: libm::pow(10.0, -(g(ATTENUATION) as f64).clamp(0.0, 1440.0) / 200.0),
            fc: 8.176 * seconds(g(FILTER_FC) as f64),
            q_db: (g(FILTER_Q) as f64 / 10.0).clamp(0.0, 96.0),
            delay: seconds(tc(DELAY, 0)),
            attack: seconds(tc(ATTACK, 0)),
            hold: seconds(tc(HOLD, KEY_HOLD)),
            decay: seconds(tc(DECAY, KEY_DECAY)),
            sustain: libm::pow(10.0, -sustain_cb / 200.0),
            release: seconds(tc(RELEASE, 0)),
            exclusive: g(EXCLUSIVE).clamp(0, 65535) as u16,
            key: fixed,
        })
    }
}

/// A zone (against its global one) allows this key and velocity.
fn pz_in_range(global: &Gens, zone: &Gens, key: u8, vel: u8) -> bool {
    let both = global.over(*zone);
    both.range(KEY_RANGE, key) && both.range(VEL_RANGE, vel)
}
