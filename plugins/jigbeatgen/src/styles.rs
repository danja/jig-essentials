// plugins/jigbeatgen/src/styles.rs
//
// The seven styles, as eight lanes of sixteen steps. A character is how likely its hit is: `X` is a
// core hit (it plays whenever the density allows any), a digit 1 to 9 a hit that plays that many
// tenths as often as the core, `.` none. The notes are General MIDI drums.

pub const LANES: usize = 8;
pub const STEPS: usize = 16;

/// Hit strength by lane at the loudest.
pub const VELOCITY: [u8; LANES] = [112, 108, 84, 92, 100, 96, 84, 90];

pub struct Style {
    pub notes: [u8; LANES],
    pub lanes: [&'static [u8; STEPS]; LANES],
}

const NONE: &[u8; STEPS] = b"................";

pub const STYLES: [Style; 7] = [
    // Rock
    Style {
        notes: [36, 38, 42, 46, 39, 47, 51, 56],
        lanes: [b"X..2..3.X.3.2...", b"....X.......X...", b"X.X.X.X.X.X.X.X.", b"..............3.", NONE, NONE, NONE, NONE],
    },
    // Funk
    Style {
        notes: [36, 38, 42, 46, 39, 47, 51, 56],
        lanes: [b"X..3..2.3.X..2..", b"....X..2.2..X.3.", b"X4X4X4X4X4X4X4X4", b"......3.......3.", NONE, NONE, NONE, b"..2...2...2...2."],
    },
    // House
    Style {
        notes: [36, 38, 42, 46, 39, 47, 51, 56],
        lanes: [b"X...X...X...X...", NONE, b"X.3.X.3.X.3.X.3.", b"..X...X...X...X.", b"....X.......X...", NONE, NONE, b"...2..3....2..3."],
    },
    // Techno
    Style {
        notes: [36, 38, 42, 46, 39, 47, 51, 56],
        lanes: [b"X...X...X...X...", NONE, b"..3...3...3...3.", b"..X...X...X...X.", b"....X.......X...", NONE, b"X.5.X.5.X.5.X.5.", b"..2..3...2..3..."],
    },
    // Hip-hop
    Style {
        notes: [36, 38, 42, 46, 39, 47, 51, 56],
        lanes: [b"X.....3..X3.....", b"....X.......X...", b"X.X.X.X.X.X.X.X.", b"..............3.", b"....3.......3...", NONE, NONE, b"..2....2......3."],
    },
    // Breakbeat
    Style {
        notes: [36, 38, 42, 46, 39, 47, 51, 56],
        lanes: [b"X.....X...X..3..", b"....X..3.3..X..3", b"X.XXX.XXX.XXX.XX", b"......3.......3.", NONE, NONE, NONE, NONE],
    },
    // Latin: kick, a side stick on the 3-2 son clave, hats, congas, shaker and cowbell
    Style {
        notes: [36, 37, 42, 46, 39, 64, 70, 56],
        lanes: [b"X..3..X...X..3..", b"X..X..X...X.X...", b"X.X.X.X.X.X.X.X.", NONE, NONE, b"..X...3...X...3.", b"X3X3X3X3X3X3X3X3", b"X..X..X..X..X..."],
    },
];

/// How likely a step's hit is, from 0 (none) to 1 (core).
pub fn weight(style: usize, lane: usize, step: usize) -> f64 {
    match STYLES[style.min(STYLES.len() - 1)].lanes[lane][step % STEPS] {
        b'X' => 1.0,
        c @ b'1'..=b'9' => (c - b'0') as f64 / 10.0,
        _ => 0.0,
    }
}
