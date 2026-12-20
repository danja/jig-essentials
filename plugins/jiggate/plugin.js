// plugins/jiggate/plugin.js
//
// What JigGate is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for. Readings: the key's level and the gain, both as the plugin writes them.
import { output } from '../../bin/stages.js'

export default {
  name: 'jiggate',
  label: 'JigGate',
  comment: 'A gate and expander that silences or lowers what lies between the notes: spill, hum and room tails. One detector serves both channels, a key filter keeps bass and cymbals from opening it, and a sidechain lets one track open another.',
  cautions: ['Lookahead adds the same number of milliseconds of latency. Set it before playing rather than during.'],
  sidechain: true,
  latencyFrames: 0,
  ports: [
    { symbol: 'mode', name: 'Mode', default: 0, minimum: 0, maximum: 2, displayPriority: 100,
      scalePoints: [{ label: 'Gate', value: 0 }, { label: 'Expander 2:1', value: 1 }, { label: 'Expander 4:1', value: 2 }],
      comment: 'A gate closes fully by Range. An expander lowers what is below the threshold by its ratio, down to Range.' },
    { symbol: 'threshold', name: 'Threshold', default: -40, minimum: -80, maximum: 0, unit: 'db', displayPriority: 95,
      comment: 'Opens above this level.' },
    { symbol: 'hysteresis', name: 'Hysteresis', default: 6, minimum: 0, maximum: 20, unit: 'db', displayPriority: 70,
      comment: 'A gate closes only below the threshold minus this, so a decaying note does not chatter. Gate mode only.' },
    { symbol: 'range', name: 'Range', default: 60, minimum: 0, maximum: 80, unit: 'db', displayPriority: 90,
      comment: 'The most it lowers the signal. 0 dB leaves it as it was; 10 to 20 dB is a natural-sounding gate.' },
    { symbol: 'attack', name: 'Attack', default: 1, minimum: 0.01, maximum: 100, unit: 'ms', logarithmic: true, displayPriority: 85,
      comment: 'How fast it opens.' },
    { symbol: 'hold', name: 'Hold', default: 50, minimum: 0, maximum: 500, unit: 'ms', displayPriority: 75,
      comment: 'How long a gate stays open after the level falls below its closing point. Gate mode only.' },
    { symbol: 'release', name: 'Release', default: 150, minimum: 5, maximum: 2000, unit: 'ms', logarithmic: true, displayPriority: 80,
      comment: 'How fast it closes.' },
    { symbol: 'lookahead', name: 'Lookahead', default: 0, minimum: 0, maximum: 10, unit: 'ms', displayPriority: 60,
      comment: 'Opens before the note arrives, so its first transient is not cut. Adds the same latency.' },
    { symbol: 'key_hpf', name: 'Key high-pass', default: 20, minimum: 20, maximum: 2000, unit: 'hz', logarithmic: true, displayPriority: 65,
      comment: 'Filters what the gate listens to, not what you hear. At 20 Hz it is off.' },
    { symbol: 'key_lpf', name: 'Key low-pass', default: 20000, minimum: 1000, maximum: 20000, unit: 'hz', logarithmic: true, displayPriority: 64,
      comment: 'At 20 kHz it is off.' },
    { symbol: 'key_listen', name: 'Key listen', default: 0, minimum: 0, maximum: 1, toggled: true, displayPriority: 55,
      comment: 'Plays the filtered key instead of the output, to set the filters by ear.' },
    output({ displayPriority: 50 })
  ],
  readings: ['key_level', 'reduction'],
  meters: [
    { label: 'Key', reading: 'key_level', kind: 'level', unit: 'dBFS' },
    { label: 'Reduction', reading: 'reduction', kind: 'gain', range: 60 }
  ]
}
