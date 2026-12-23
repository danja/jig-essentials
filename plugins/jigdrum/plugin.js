// plugins/jigdrum/plugin.js
//
// What JigDrum is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. design.md says what each port is for. The order of the
// kits is the order of KITS in src/engine.rs; the groups are GROUPS in
// src/lib.rs.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

const group = (prefix, label, notes, first) => [
  { symbol: `${prefix}_tune`, name: `${label} tune`, default: 0, minimum: -12, maximum: 12, unit: 'semitone12TET', displayPriority: first,
    comment: `The pitch of ${notes}.` },
  { symbol: `${prefix}_decay`, name: `${label} decay`, default: 100, minimum: 10, maximum: 400, unit: 'pc', logarithmic: true, displayPriority: first - 1,
    comment: `How long ${notes} ring, as a percentage of the kit's own.` },
  { symbol: `${prefix}_tone`, name: `${label} tone`, default: 0, minimum: -100, maximum: 100, unit: 'pc', displayPriority: first - 2,
    comment: 'Darker to brighter: more or less click, snap or noise, by the drum.' },
  { symbol: `${prefix}_level`, name: `${label} level`, default: 0, minimum: -60, maximum: 6, unit: 'db', displayPriority: first - 3 }
]

export default {
  name: 'jigdrum',
  label: 'JigDrum',
  kind: 'instrument',
  comment: 'A synthesised drum kit on the General MIDI drum map: kick, snare, hi-hats, toms, cymbals and percussion. Every voice is synthesised, so each can be tuned, shortened or reshaped without loading anything.',
  // The longest cymbal at 400% decay.
  tailFrames: 480000,
  // The kit, then each group alone in the order below: kick, snare, hat, open hat, toms, cymbals, percussion.
  outputs: 8,
  // The settings of single drums, and pads pressed in the editor.
  state: true,
  messages: true,
  ports: [
    { symbol: 'kit', name: 'Kit', default: 0, minimum: 0, maximum: 4, displayPriority: 100,
      scalePoints: choices(['Acoustic', 'Electronic', '808', '909', 'Brushes']),
      comment: 'Sets every drum\'s engine and starting values.' },
    { symbol: 'room', name: 'Room', default: 15, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 98,
      comment: 'A short ambience on the whole kit.' },
    { symbol: 'drive', name: 'Drive', default: 0, minimum: 0, maximum: 24, unit: 'db', displayPriority: 97,
      comment: 'Saturation on the whole kit.' },
    ...group('kick', 'Kick', 'the kick drums (notes 35, 36)', 95),
    ...group('snare', 'Snare', 'the snares (38, 40)', 90),
    ...group('hat', 'Hat', 'the closed and pedal hi-hats (42, 44)', 85),
    ...group('open', 'Open hat', 'the open hi-hat (46)', 80),
    ...group('toms', 'Toms', 'the toms (41, 43, 45, 47, 48, 50) and the bongos, congas and timbales (60 to 66)', 75),
    ...group('cym', 'Cymbals', 'the crashes, ride and Chinese and splash cymbals (49, 51 to 53, 55, 57, 59)', 70),
    ...group('perc', 'Percussion', 'the clap, rim, cowbell, agogos, tambourine, shakers, blocks, whistles and the rest', 65),
    output({ displayPriority: 30 }),
    { symbol: 'main_mix', name: 'Main output', default: 0, minimum: 0, maximum: 1, displayPriority: 29,
      scalePoints: choices(['Whole kit', 'Room only']),
      comment: 'Outputs 2 to 8 always carry each group alone. Choose Room only when they are connected, so the drums are not heard twice.' }
  ],
  readings: ['voices', 'selected', 'drum_tune', 'drum_decay', 'drum_tone', 'drum_level', 'drum_pan',
    // One per drum, notes 35 to 81: how loud it is now, and 2 more if it has settings of its own.
    ...Array.from({ length: 47 }, (_, i) => `pad${35 + i}`)]
}
