// plugins/jigvoc/plugin.js
//
// What JigVoc is; bin/generate.js makes the profile, src/params.rs, the
// processor and the meters editor. Each stage has an `_on` switch that takes it
// out completely. design.md says what each port is for.
import { output } from '../../bin/stages.js'

const off_on = ['Off', 'On'].map((label, value) => ({ label, value }))
const on = (symbol, name, on, priority) => ({ symbol, name, default: on ? 1 : 0, minimum: 0, maximum: 1, scalePoints: off_on, displayPriority: priority, comment: 'Takes the stage out completely when off.' })

export default {
  name: 'jigvoc',
  label: 'JigVoc',
  comment: 'The processing almost every vocal needs, in the order it usually needs it, in one plugin: a rumble filter, plosive guard, gate, de-esser, leveller, voice EQ and saturation. Every stage has its own switch, and is exactly transparent when off. The de-esser has a listen mode, so it is useful alone too.',
  ports: [
    on('rumble_on', 'Rumble', true, 100),
    { symbol: 'rumble_freq', name: 'Rumble frequency', default: 80, minimum: 20, maximum: 300, unit: 'hz', logarithmic: true, displayPriority: 99 },
    on('plosive_on', 'Plosive guard', true, 95),
    { symbol: 'plosive_threshold', name: 'Plosive threshold', default: -20, minimum: -40, maximum: 0, unit: 'db', displayPriority: 94,
      comment: 'Below 150 Hz, how loud a "p" or "b" must be before the guard acts. Lower is more sensitive.' },
    on('gate_on', 'Gate', false, 90),
    { symbol: 'gate_threshold', name: 'Gate threshold', default: -50, minimum: -80, maximum: -20, unit: 'db', displayPriority: 89 },
    { symbol: 'gate_range', name: 'Gate range', default: 12, minimum: 0, maximum: 40, unit: 'db', displayPriority: 88, comment: 'How far the gate turns the sound down when closed.' },
    on('ess_on', 'De-esser', true, 85),
    { symbol: 'ess_freq', name: 'Ess frequency', default: 6500, minimum: 2000, maximum: 12000, unit: 'hz', logarithmic: true, displayPriority: 84 },
    { symbol: 'ess_threshold', name: 'Ess threshold', default: -30, minimum: -60, maximum: 0, unit: 'db', displayPriority: 83,
      comment: 'Lower it until the "s" sounds are tamed. Turn on Listen to hear what it catches.' },
    { symbol: 'ess_range', name: 'Ess range', default: 10, minimum: 0, maximum: 24, unit: 'db', displayPriority: 82, comment: 'The most it will turn an "s" down.' },
    { symbol: 'ess_mode', name: 'Ess mode', default: 0, minimum: 0, maximum: 1, displayPriority: 81,
      scalePoints: ['Band', 'Wide'].map((label, value) => ({ label, value })),
      comment: 'Band cuts only around the frequency; Wide lowers the whole signal.' },
    { symbol: 'ess_listen', name: 'Ess listen', default: 0, minimum: 0, maximum: 1, displayPriority: 80, scalePoints: off_on,
      comment: 'Plays what the de-esser is listening to, not the output.' },
    on('level_on', 'Leveller', false, 75),
    { symbol: 'level_threshold', name: 'Leveller threshold', default: -20, minimum: -40, maximum: 0, unit: 'db', displayPriority: 74 },
    { symbol: 'level_ratio', name: 'Leveller ratio', default: 3, minimum: 1.5, maximum: 10, logarithmic: true, displayPriority: 73 },
    { symbol: 'mud', name: 'Mud', default: 0, minimum: -12, maximum: 12, unit: 'db', displayPriority: 70, comment: 'A bell at 300 Hz.' },
    { symbol: 'warmth', name: 'Warmth', default: 0, minimum: -12, maximum: 12, unit: 'db', displayPriority: 69, comment: 'A low shelf at 200 Hz.' },
    { symbol: 'presence', name: 'Presence', default: 0, minimum: -12, maximum: 12, unit: 'db', displayPriority: 68, comment: 'A bell at 3.2 kHz.' },
    { symbol: 'air', name: 'Air', default: 0, minimum: -12, maximum: 12, unit: 'db', displayPriority: 67, comment: 'A high shelf at 10 kHz.' },
    { symbol: 'drive', name: 'Drive', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 60, comment: 'Saturation: gentle at the low end, thick at the top.' },
    output({ displayPriority: 20 })
  ],
  readings: ['ess_reduction', 'gate_gain', 'level_gain', 'output_peak'],
  meters: [
    { label: 'De-esser', reading: 'ess_reduction', kind: 'gain', range: 24 },
    { label: 'Gate', reading: 'gate_gain', kind: 'gain', range: 40 },
    { label: 'Leveller', reading: 'level_gain', kind: 'gain', range: 20 },
    { label: 'Out', reading: 'output_peak', kind: 'level', unit: 'dBFS' }
  ]
}
