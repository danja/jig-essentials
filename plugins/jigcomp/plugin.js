// plugins/jigcomp/plugin.js
//
// What JigComp is; bin/generate.js makes the profile, src/params.rs, the
// processor and, with ui/view.js and ui/view.css, the editor from it. Every
// band has the same run of ports in the same order, which src/lib.rs counts
// on. Readings are three per band (gains and level in dB), then the overall
// ones, in the order src/lib.rs writes them.
import { link, mix, output, stereoMode } from '../../bin/stages.js'

const BAND_COUNT = 4

const GLOBAL = [
  { symbol: 'bands', name: 'Bands', default: 1, minimum: 1, maximum: 4, displayPriority: 100,
    scalePoints: [1, 2, 3, 4].map(n => ({ label: n === 1 ? '1 (single band)' : String(n), value: n })),
    comment: 'How many bands to split into. One is an ordinary full-range compressor.' },
  { symbol: 'crossover_low', name: 'Crossover low', default: 200, minimum: 20, maximum: 2000, unit: 'hz', logarithmic: true, displayPriority: 60,
    comment: 'Between band 1 and band 2.' },
  { symbol: 'crossover_mid', name: 'Crossover mid', default: 1000, minimum: 200, maximum: 8000, unit: 'hz', logarithmic: true, displayPriority: 59,
    comment: 'Between band 2 and band 3. Kept above the low crossover.' },
  { symbol: 'crossover_high', name: 'Crossover high', default: 5000, minimum: 1000, maximum: 18000, unit: 'hz', logarithmic: true, displayPriority: 58,
    comment: 'Between band 3 and band 4. Kept above the mid crossover.' },
  link({ displayPriority: 50, comment: 'At 100% both channels (or Mid and Side) take the same gain; at 0% each is compressed alone.' }),
  stereoMode({ displayPriority: 45, comment: 'Mid/Side compresses the centre and the sides separately.' }),
  mix({ displayPriority: 40, comment: 'Blend with the uncompressed signal, for parallel compression.' }),
  output({ displayPriority: 90 })
]

const BAND = [
  { key: 'threshold', name: 'Threshold', default: -18, minimum: -60, maximum: 0, unit: 'db', priority: 30,
    comment: 'Level above which the band is compressed.' },
  { key: 'ratio', name: 'Ratio', default: 4, minimum: 1, maximum: 20, logarithmic: true, priority: 29,
    comment: 'How much a level over the threshold is reduced: 4 means 4 dB over becomes 1 dB over. 1 turns compression off.' },
  { key: 'knee', name: 'Knee', default: 6, minimum: 0, maximum: 24, unit: 'db', priority: 28,
    comment: 'Width of the gradual bend around the threshold. 0 is a hard knee.' },
  { key: 'attack', name: 'Attack', default: 10, minimum: 0.1, maximum: 200, unit: 'ms', logarithmic: true, priority: 27,
    comment: 'How fast the gain falls when the level rises.' },
  { key: 'release', name: 'Release', default: 150, minimum: 5, maximum: 2000, unit: 'ms', logarithmic: true, priority: 26,
    comment: 'How fast the gain recovers when the level falls.' },
  { key: 'makeup', name: 'Makeup', default: 0, minimum: -12, maximum: 24, unit: 'db', priority: 25,
    comment: 'Gain added to the band after compression.' },
  { key: 'lower_mode', name: 'Below', default: 0, minimum: 0, maximum: 2, priority: 24,
    scalePoints: [{ label: 'Off', value: 0 }, { label: 'Expand', value: 1 }, { label: 'Upward compress', value: 2 }],
    comment: 'What happens below the lower threshold: expanding makes quiet parts quieter, upward compression lifts them.' },
  { key: 'lower_threshold', name: 'Lower threshold', default: -50, minimum: -80, maximum: 0, unit: 'db', priority: 23,
    comment: 'Level below which the lower stage acts.' },
  { key: 'lower_ratio', name: 'Lower ratio', default: 2, minimum: 1, maximum: 8, logarithmic: true, priority: 22,
    comment: 'Strength of the lower stage. Lifts are capped at 24 dB and cuts at 80 dB.' }
]


const bands = Array.from({ length: BAND_COUNT }, (_, i) => i + 1)

export default {
  name: 'jigcomp',
  label: 'JigComp',
  comment: 'A compressor of one to four bands, split by crossovers that sum flat. Each band compresses above its threshold and, below a second one, can expand or lift quiet passages. Keyed by its own input or a sidechain, in Left/Right or Mid/Side.',
  sidechain: true,
  ports: [
    ...GLOBAL,
    ...bands.flatMap(b => BAND.map(({ key, priority, ...rest }) => ({
      ...rest, symbol: `b${b}_${key}`, name: `Band ${b} ${rest.name.toLowerCase()}`, group: `Band ${b}`,
      displayPriority: priority - (b - 1) * 5
    }))),
    { symbol: 'lookahead', name: 'Lookahead', default: 0, minimum: 0, maximum: 10, unit: 'ms',
      comment: 'Delay the audio so the detector can start reducing gain before a transient arrives.' },
    ...[
      ['key_hpf', 'Key high-pass', ['Off', '60 Hz', '120 Hz', '240 Hz', '480 Hz'], 'Reduce the influence of bass on the detector.'],
      ['key_lpf', 'Key low-pass', ['Off', '8 kHz', '4 kHz', '2 kHz', '1 kHz'], 'Reduce the influence of treble on the detector.']
    ].map(([symbol, name, labels, comment]) => ({
      symbol, name, default: 0, minimum: 0, maximum: labels.length - 1, comment,
      scalePoints: labels.map((label, value) => ({ label, value }))
    }))
  ],
  readings: [
    ...bands.flatMap(b => [`b${b}_least_gain`, `b${b}_most_gain`, `b${b}_level`]),
    'input_peak', 'output_peak', 'sidechain'
  ]
}
