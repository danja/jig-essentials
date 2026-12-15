// plugins/jigcomp/ports.js
//
// JigComp's ports, written once. `node plugins/jigcomp/ports.js` (build.sh
// runs it) writes them into profile.json, into src/params.rs, and into the
// marked block of jigcomp-processor.js: a processor must be one file, which
// the profile's digest covers, so it cannot import this. The four places
// that name a parameter therefore cannot drift apart, and
// tests/jigcomp.test.js checks the generated copies are current.

export const GLOBAL = [
  { symbol: 'bands', name: 'Bands', default: 1, minimum: 1, maximum: 4, displayPriority: 100,
    scalePoints: [1, 2, 3, 4].map(n => ({ label: n === 1 ? '1 (single band)' : String(n), value: n })),
    comment: 'How many bands to split into. One is an ordinary full-range compressor.' },
  { symbol: 'crossover_low', name: 'Crossover low', default: 200, minimum: 20, maximum: 2000, unit: 'hz', logarithmic: true, displayPriority: 60,
    comment: 'Between band 1 and band 2.' },
  { symbol: 'crossover_mid', name: 'Crossover mid', default: 1000, minimum: 200, maximum: 8000, unit: 'hz', logarithmic: true, displayPriority: 59,
    comment: 'Between band 2 and band 3. Kept above the low crossover.' },
  { symbol: 'crossover_high', name: 'Crossover high', default: 5000, minimum: 1000, maximum: 18000, unit: 'hz', logarithmic: true, displayPriority: 58,
    comment: 'Between band 3 and band 4. Kept above the mid crossover.' },
  { symbol: 'link', name: 'Stereo link', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 50,
    comment: 'At 100% both channels (or Mid and Side) take the same gain; at 0% each is compressed alone.' },
  { symbol: 'stereo_mode', name: 'Stereo mode', default: 0, minimum: 0, maximum: 1, displayPriority: 45,
    scalePoints: [{ label: 'Left/Right', value: 0 }, { label: 'Mid/Side', value: 1 }],
    comment: 'Mid/Side compresses the centre and the sides separately.' },
  { symbol: 'mix', name: 'Mix', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 40,
    comment: 'Blend with the uncompressed signal, for parallel compression.' },
  { symbol: 'output', name: 'Output', default: 0, minimum: -24, maximum: 24, unit: 'db', displayPriority: 90,
    comment: 'Gain after everything else.' }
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

export const BAND_COUNT = 4

/** Every port, in parameter-index order. */
export function ports () {
  const list = GLOBAL.map(p => ({ ...p }))
  for (let b = 1; b <= BAND_COUNT; b++) {
    for (const { key, priority, ...rest } of BAND) {
      list.push({ ...rest, symbol: `b${b}_${key}`, name: `Band ${b} ${rest.name.toLowerCase()}`, group: `Band ${b}`,
        displayPriority: priority - (b - 1) * 5 })
    }
  }
  return list.map((p, i) => ({ ...p, paramIndex: i }))
}

// Run directly: write profile.json's ports, src/params.rs and the processor's block.
if (import.meta.url === `file://${process.argv[1]}`) {
  const { readFileSync, writeFileSync } = await import('node:fs')
  const { dirname, join } = await import('node:path')
  const here = dirname(process.argv[1])
  const profilePath = join(here, 'profile.json')
  const profile = JSON.parse(readFileSync(profilePath, 'utf8'))
  profile.ports = ports()
  writeFileSync(profilePath, JSON.stringify(profile, null, 2) + '\n')
  const list = ports()
  const rust = [
    '// plugins/jigcomp/src/params.rs',
    '//',
    '// Generated by `node plugins/jigcomp/ports.js` from ports.js. Do not edit.',
    '',
    'pub mod param {',
    ...list.map(p => `    pub const ${p.symbol.toUpperCase()}: u32 = ${p.paramIndex};`),
    `    pub const COUNT: usize = ${list.length};`,
    '}',
    '',
    `pub const DEFAULTS: [f32; param::COUNT] = [${list.map(p => Number.isInteger(p.default) ? `${p.default}.0` : String(p.default)).join(', ')}];`,
    ''
  ].join('\n')
  writeFileSync(join(here, 'src/params.rs'), rust)

  const processorPath = join(here, 'jigcomp-processor.js')
  const processor = readFileSync(processorPath, 'utf8')
  const begin = '// BEGIN PARAMS generated by ports.js\n'
  const end = '// END PARAMS\n'
  const at = processor.indexOf(begin)
  const after = processor.indexOf(end)
  if (at < 0 || after < at) throw new Error('jigcomp-processor.js has no PARAMS block')
  const block = 'const PARAMS = [\n' + list.map(p =>
    `  { name: '${p.symbol}', defaultValue: ${p.default}, minValue: ${p.minimum}, maxValue: ${p.maximum} }`).join(',\n') + '\n]\n'
  writeFileSync(processorPath, processor.slice(0, at + begin.length) + block + processor.slice(after))
  console.log(`wrote ${list.length} ports to profile.json, src/params.rs and jigcomp-processor.js`)
}
