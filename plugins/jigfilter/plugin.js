// plugins/jigfilter/plugin.js
//
// What JigFilter is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for. The LFO's beat lengths are in src/lib.rs (LFO_BEATS), in this order.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigfilter',
  label: 'JigFilter',
  comment: 'A resonant filter for movement and character: the sweeping low-pass of a synth, an auto-wah, a rhythmic gate of a filter. It has two models, a warm driven ladder and a clean state variable filter. Its cutoff can be moved by an LFO locked to the tempo, or by the input\'s own level.',
  transport: true,
  latencyFrames: 39,
  ports: [
    { symbol: 'model', name: 'Model', default: 0, minimum: 0, maximum: 1, displayPriority: 100,
      scalePoints: choices(['Ladder', 'SVF']),
      comment: 'The ladder is a low-pass only: warm and saturating. The state variable filter is clean, with four types.' },
    { symbol: 'type', name: 'Type', default: 0, minimum: 0, maximum: 3, displayPriority: 95,
      scalePoints: choices(['Low-pass', 'High-pass', 'Band-pass', 'Notch']),
      comment: 'State variable filter only.' },
    { symbol: 'slope', name: 'Slope', default: 1, minimum: 0, maximum: 1, displayPriority: 90,
      scalePoints: choices(['12 dB/oct', '24 dB/oct']),
      comment: 'State variable filter only: one section or two.' },
    { symbol: 'cutoff', name: 'Cutoff', default: 1000, minimum: 20, maximum: 20000, unit: 'hz', logarithmic: true, displayPriority: 99,
      comment: 'Where the filter acts.' },
    { symbol: 'resonance', name: 'Resonance', default: 20, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 98,
      comment: 'A peak at the cutoff. The ladder rings by itself from about 90%.' },
    { symbol: 'drive', name: 'Drive', default: 0, minimum: 0, maximum: 24, unit: 'db', displayPriority: 85,
      comment: 'Into the filter\'s saturation.' },
    { symbol: 'env_amount', name: 'Envelope', default: 0, minimum: -4, maximum: 4, unit: 'oct', displayPriority: 80,
      comment: 'How far the input\'s level moves the cutoff, in octaves: louder playing opens the filter when positive.' },
    { symbol: 'env_attack', name: 'Envelope attack', default: 5, minimum: 0.1, maximum: 100, unit: 'ms', logarithmic: true, displayPriority: 70 },
    { symbol: 'env_release', name: 'Envelope release', default: 150, minimum: 10, maximum: 2000, unit: 'ms', logarithmic: true, displayPriority: 69 },
    { symbol: 'lfo_depth', name: 'LFO depth', default: 0, minimum: 0, maximum: 4, unit: 'oct', displayPriority: 75,
      comment: 'How far the LFO moves the cutoff, in octaves each way.' },
    { symbol: 'sync', name: 'Sync', default: 0, minimum: 0, maximum: 1, displayPriority: 74,
      scalePoints: choices(['Free', 'Beat']),
      comment: 'Beat locks the LFO to the host tempo and position.' },
    { symbol: 'rate_hz', name: 'LFO rate', default: 1, minimum: 0.02, maximum: 20, unit: 'hz', logarithmic: true, displayPriority: 73,
      comment: 'Used when Sync is Free.' },
    { symbol: 'rate_beats', name: 'LFO length', default: 5, minimum: 0, maximum: 8, displayPriority: 72,
      scalePoints: choices(['8 bars', '4 bars', '2 bars', '1 bar', '1/2', '1/4', '1/8', '1/16', '1/32']),
      comment: 'Used when Sync is Beat: how long one cycle lasts. A bar is four quarter notes.' },
    { symbol: 'lfo_shape', name: 'LFO shape', default: 0, minimum: 0, maximum: 5, displayPriority: 71,
      scalePoints: choices(['Sine', 'Triangle', 'Square', 'Ramp up', 'Ramp down', 'Random']) },
    { symbol: 'oversampling', name: 'Oversampling', default: 2, minimum: 0, maximum: 3, displayPriority: 40,
      scalePoints: choices(['1x', '2x', '4x', '8x']),
      comment: 'Runs the filter at a higher rate, so the saturation and a high cutoff stay clean.' },
    mix({ displayPriority: 50, comment: 'Blend with the unfiltered signal. The unfiltered path is aligned.' }),
    output({ displayPriority: 30 })
  ],
  readings: ['cutoff'],
  meters: [
    { label: 'Cutoff now', reading: 'cutoff', kind: 'text', unit: 'Hz', digits: 0 }
  ]
}
