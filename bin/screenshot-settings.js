// bin/screenshot-settings.js
//
// What each picture shows: settings that give the display something to draw,
// and which test sound to play. A plugin not named here gets its defaults and
// the full mix, so a new one needs no entry.

// A picture of a flat line says nothing about a plugin, so these move it away
// from its transparent defaults. Symbols are checked against the profile.
export const SETTINGS = {
  jigarp: { params: { rest_4: 1, rest_7: 1, rest_12: 1 }, sound: 'chord' },
  jigbeatgen: { params: { style: 1, density: 70 } },
  jigchop: { params: { backbeat: 1, density: 70, stutter: 25 } },
  jigcomp: { params: { bands: 3, b1_threshold: -30, b2_threshold: -34, b3_threshold: -40, b3_ratio: 2 } },
  jigdelay: { params: { mode: 1, feedback: 60 } },
  jigdistort: { params: { mode: 5, drive: 18 } },
  jigduck: { params: { depth: 24 } },
  jigeq: {
    params: {
      b1_on: 1, b1_freq: 40, b2_on: 1, b2_gain: 4, b3_on: 1, b3_gain: -5, b3_freq: 320, b3_q: 1.4,
      b5_on: 1, b5_gain: 3, b5_freq: 3200, b7_on: 1, b7_gain: 5
    }
  },
  jigfilter: { params: { cutoff: 900, resonance: 55, lfo_depth: 1.5, sync: 1 } },
  jigglue: { params: { threshold: -24, makeup: 3 } },
  jigharmony: { params: { v2_on: 1, v3_on: 1 }, sound: 'voice' },
  jigir: { params: { response: 1 } },
  jiglimit: { params: { drive: 9, clip_mode: 1 } },
  jigloop: { params: { record: 1, length: 2 } },
  jigmod: { params: { mode: 2, depth: 80, feedback: 50 } },
  jigsampler: { params: { loop: 1 }, sound: 'chord' },
  // Its Talking Bass preset.
  jigskream: {
    params: {
      vowel_from: 8, vowel_to: 72, talk_length: 3, talk_shape: 3, throat: 25, smash: 60, sub: 85,
      cutoff: 5020, scream: 40, resonance: 80
    }
  },
  jigspect: { params: { averaging: 70 } },
  jigstereo: { params: { width: 140, bass_mono: 120 } },
  jigtilt: { params: { tilt: 3, low_cut: 2 } },
  jigtrans: { params: { attack_gain: 8, sustain_gain: -8 } },
  jigtune: { params: { speed: 15 }, sound: 'voice' },
  jigtuner: { sound: 'voice' },
  jigverb: { params: { decay: 4, size: 70, shimmer: 25 } },
  jigvoc: { params: { gate_on: 1, level_on: 1 }, sound: 'voice' }
}
