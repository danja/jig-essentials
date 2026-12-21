// plugins/jigsynth/plugin.js
//
// What JigSynth is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. The panel is the host's generated one. design.md says what
// each port is for. The LFO sync lengths (SYNC_BEATS), the mod sources and the
// mod destinations are in src/lib.rs, in the orders listed here.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))
const WAVES = choices(['Saw', 'Square', 'Triangle', 'Sine', 'Pulse'])
const SHAPES = choices(['Sine', 'Triangle', 'Square', 'Ramp up', 'Ramp down', 'Random'])
const SYNC = choices(['Free', '1 bar', '1/2', '1/4', '1/8', '1/16'])
const SOURCES = choices(['None', 'LFO 1', 'LFO 2', 'Filter envelope', 'Velocity', 'Mod wheel', 'Pressure', 'Slide'])
const DESTINATIONS = choices(['Pitch', 'Osc 2 pitch', 'Pulse width', 'Cutoff', 'Resonance', 'Level', 'Pan'])

const time = (symbol, name, def, min, max, comment) => ({
  symbol, name, default: def, minimum: min, maximum: max, unit: 'ms', logarithmic: true, comment
})
const percent = (symbol, name, def, comment) => ({ symbol, name, default: def, minimum: 0, maximum: 100, unit: 'pc', comment })

const lfo = n => [
  { symbol: `lfo${n}_shape`, name: `LFO ${n} shape`, default: n === 1 ? 0 : 1, minimum: 0, maximum: 5, scalePoints: SHAPES },
  { symbol: `lfo${n}_rate`, name: `LFO ${n} rate`, default: n === 1 ? 5 : 0.5, minimum: 0.05, maximum: 20, unit: 'hz', logarithmic: true,
    comment: 'Used when Sync is Free.' },
  { symbol: `lfo${n}_sync`, name: `LFO ${n} sync`, default: 0, minimum: 0, maximum: 5, scalePoints: SYNC,
    comment: 'Lock the LFO to the host tempo, one cycle in the length chosen, when the transport is playing.' }
]

const slot = n => [
  { symbol: `mod${n}_source`, name: `Mod ${n} source`, default: 0, minimum: 0, maximum: 7, scalePoints: SOURCES },
  { symbol: `mod${n}_dest`, name: `Mod ${n} destination`, default: 3, minimum: 0, maximum: 6, scalePoints: DESTINATIONS },
  { symbol: `mod${n}_amount`, name: `Mod ${n} amount`, default: 0, minimum: -100, maximum: 100, unit: 'pc',
    comment: 'At 100%: 12 semitones of pitch, 4 octaves of cutoff, the whole range of the rest.' }
]

export default {
  name: 'jigsynth',
  label: 'JigSynth',
  kind: 'instrument',
  transport: true,
  comment: 'A polyphonic synthesiser in the classic subtractive layout: two oscillators, a sub and noise, into a resonant filter, shaped by envelopes and LFOs. It covers basses, leads, pads, plucks and keys, and takes MPE.',
  tailFrames: 480000,
  ports: [
    { symbol: 'osc1_wave', name: 'Osc 1 wave', default: 0, minimum: 0, maximum: 4, scalePoints: WAVES, displayPriority: 100 },
    { symbol: 'osc1_octave', name: 'Osc 1 octave', default: 0, minimum: -2, maximum: 2, displayPriority: 99 },
    { symbol: 'osc1_pw', name: 'Osc 1 pulse width', default: 50, minimum: 5, maximum: 95, unit: 'pc', displayPriority: 98,
      comment: 'For the Pulse wave only.' },
    { symbol: 'osc2_wave', name: 'Osc 2 wave', default: 0, minimum: 0, maximum: 4, scalePoints: WAVES, displayPriority: 97 },
    { symbol: 'osc2_octave', name: 'Osc 2 octave', default: 0, minimum: -2, maximum: 2, displayPriority: 96 },
    { symbol: 'osc2_detune', name: 'Osc 2 detune', default: 7, minimum: -100, maximum: 100, unit: 'cent', displayPriority: 95 },
    percent('osc2_level', 'Osc 2 level', 50, 'How much of oscillator 2 is mixed in.'),
    { symbol: 'osc2_sync', name: 'Osc 2 sync', default: 0, minimum: 0, maximum: 1, scalePoints: choices(['Off', 'On']),
      comment: 'Restarts oscillator 2 each cycle of oscillator 1: the tearing lead sound when 2 is higher.' },
    percent('sub_level', 'Sub level', 0, 'A square wave an octave below oscillator 1.'),
    percent('noise_level', 'Noise level', 0, 'White noise.'),
    { symbol: 'filter_model', name: 'Filter model', default: 0, minimum: 0, maximum: 3,
      scalePoints: choices(['Ladder', 'SVF low-pass', 'SVF band-pass', 'SVF high-pass']), displayPriority: 94 },
    { symbol: 'cutoff', name: 'Cutoff', default: 2000, minimum: 20, maximum: 20000, unit: 'hz', logarithmic: true, displayPriority: 93 },
    percent('resonance', 'Resonance', 20, 'A peak at the cutoff. The ladder rings by itself near the top.'),
    { symbol: 'drive', name: 'Drive', default: 0, minimum: 0, maximum: 24, unit: 'db', comment: 'Into the filter\'s saturation.' },
    percent('key_track', 'Key tracking', 50, 'How much the cutoff follows the note: 100% moves it an octave for an octave.'),
    { symbol: 'filter_env', name: 'Filter envelope', default: 2, minimum: -4, maximum: 4, unit: 'oct', displayPriority: 92,
      comment: 'How far the filter envelope moves the cutoff, in octaves.' },
    time('amp_attack', 'Amp attack', 5, 1, 5000),
    time('amp_decay', 'Amp decay', 400, 1, 10000, 'The time to fall by 60 dB.'),
    percent('amp_sustain', 'Amp sustain', 70),
    time('amp_release', 'Amp release', 300, 1, 10000, 'The time to fall by 60 dB.'),
    time('flt_attack', 'Filter attack', 5, 1, 5000),
    time('flt_decay', 'Filter decay', 300, 1, 10000),
    percent('flt_sustain', 'Filter sustain', 30),
    time('flt_release', 'Filter release', 300, 1, 10000),
    ...lfo(1), ...lfo(2),
    ...slot(1), ...slot(2), ...slot(3), ...slot(4),
    { symbol: 'voices', name: 'Voices', default: 8, minimum: 1, maximum: 16, displayPriority: 91,
      comment: 'The most notes at once. The next note takes the oldest.' },
    { symbol: 'unison', name: 'Unison', default: 1, minimum: 1, maximum: 4, comment: 'Detuned copies of each note, spread across the stereo field.' },
    { symbol: 'unison_detune', name: 'Unison detune', default: 15, minimum: 0, maximum: 100, unit: 'cent' },
    { symbol: 'glide', name: 'Glide', default: 0, minimum: 0, maximum: 2000, unit: 'ms', comment: 'About the time a note takes to slide from the last note.' },
    { symbol: 'bend_range', name: 'Bend range', default: 2, minimum: 1, maximum: 48, unit: 'semitone12TET' },
    { symbol: 'mpe', name: 'MPE', default: 0, minimum: 0, maximum: 1, scalePoints: choices(['Off', 'On']),
      comment: 'On: each note takes its own pitch bend (±48 semitones), pressure and slide from its channel, and channel 1 bends all.' },
    output({ displayPriority: 30 })
  ],
  readings: ['voices']
}
