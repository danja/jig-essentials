// plugins/jigeq/plugin.js
//
// What JigEQ is; bin/generate.js makes the rest from it. Every band has the
// same run of ports in the same order, which src/lib.rs counts on.
const BANDS = [
  { type: 3, freq: 30, slope: 12 }, { type: 1, freq: 100 }, { type: 0, freq: 250 }, { type: 0, freq: 700 },
  { type: 0, freq: 2000 }, { type: 0, freq: 5000 }, { type: 2, freq: 10000 }, { type: 4, freq: 18000, slope: 12 }
]
const points = labels => labels.map((label, value) => ({ label, value }))

const band = ({ type, freq }, i) => [
  { key: 'on', name: 'On', default: 0, minimum: 0, maximum: 1, toggled: true },
  { key: 'type', name: 'Type', default: type, minimum: 0, maximum: 6,
    scalePoints: points(['Bell', 'Low shelf', 'High shelf', 'Low cut', 'High cut', 'Notch', 'Band pass']) },
  { key: 'freq', name: 'Frequency', default: freq, minimum: 20, maximum: 20000, unit: 'hz', logarithmic: true },
  { key: 'gain', name: 'Gain', default: 0, minimum: -24, maximum: 24, unit: 'db',
    comment: 'For the bell and the shelves.' },
  { key: 'q', name: 'Q', default: 0.71, minimum: 0.1, maximum: 30, logarithmic: true,
    comment: 'Higher is narrower. On a cut, above 0.71 adds a peak at the corner.' },
  { key: 'slope', name: 'Cut slope', default: 1, minimum: 0, maximum: 5,
    scalePoints: points(['6 dB/oct', '12 dB/oct', '18 dB/oct', '24 dB/oct', '36 dB/oct', '48 dB/oct']) },
  { key: 'channel', name: 'Channel', default: 0, minimum: 0, maximum: 2,
    scalePoints: points(['Both', 'Left or Mid', 'Right or Side']) },
  { key: 'dynamic', name: 'Dynamic range', default: 0, minimum: -24, maximum: 24, unit: 'db',
    comment: 'How far the gain may move when this band is loud: below zero turns it down, above zero up. 0 is off. For the bell and the shelves.' },
  { key: 'threshold', name: 'Dynamic threshold', default: -30, minimum: -70, maximum: 0, unit: 'db',
    comment: 'Level in the band above which the gain moves, 1 dB for every 2 dB over.' }
].map(({ key, name, ...rest }) => ({
  ...rest, symbol: `b${i + 1}_${key}`, name: `Band ${i + 1} ${name.toLowerCase()}`, group: `Band ${i + 1}`
}))

export default {
  name: 'jigeq',
  label: 'JigEQ',
  comment: 'Eight-band parametric equaliser for tracks and buses. Its curves keep their shape to the top of the range, any band can act on one side or on Mid or Side alone, bells and shelves can respond to level, and a linear-phase mode changes tone without changing timing.',
  cautions: [
    'Linear phase adds 2176 frames of latency. Set it before playing rather than during.',
    'In linear phase the dynamic ranges have no effect, and low cuts below about 40 Hz are gentler than drawn.'
  ],
  sidechain: true,
  ports: [
    { symbol: 'phase', name: 'Phase', default: 0, minimum: 0, maximum: 1,
      scalePoints: points(['Zero latency', 'Linear']),
      comment: 'Zero latency suits most work. Linear keeps parallel tracks in step, at the cost of latency.' },
    { symbol: 'stereo_mode', name: 'Stereo mode', default: 0, minimum: 0, maximum: 1,
      scalePoints: points(['Left/Right', 'Mid/Side']), comment: 'What a band\'s Channel setting chooses between.' },
    { symbol: 'output', name: 'Output', default: 0, minimum: -24, maximum: 24, unit: 'db' },
    { symbol: 'attack', name: 'Dynamic attack', default: 10, minimum: 0.5, maximum: 200, unit: 'ms', logarithmic: true },
    { symbol: 'release', name: 'Dynamic release', default: 150, minimum: 10, maximum: 2000, unit: 'ms', logarithmic: true },
    ...BANDS.flatMap(band)
  ],
  readings: [
    ...BANDS.map((_, i) => `move${i + 1}`),
    ...Array.from({ length: 80 }, (_, i) => `spectrum${i}`)
  ]
}
