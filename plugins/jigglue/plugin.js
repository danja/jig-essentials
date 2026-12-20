// plugins/jigglue/plugin.js
//
// What JigGlue is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for. The stepped controls are choices: their values are indices, and
// src/lib.rs maps each index to its time or ratio (RATIOS, ATTACKS_MS,
// RELEASES_MS, KEY_HIGH_PASS_HZ), which tests/jigglue.test.js holds to the
// labels here.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigglue',
  label: 'JigGlue',
  comment: 'A bus compressor to make the parts of a mix sit together. Stereo-linked and VCA-style, so the image never moves, with stepped attack, release and ratio, an auto release that follows the music, and a key high-pass so bass does not pump the mix.',
  sidechain: true,
  ports: [
    { symbol: 'threshold', name: 'Threshold', default: -10, minimum: -40, maximum: 0, unit: 'db', displayPriority: 100,
      comment: 'Level above which it compresses. Lower it until the meter shows 1 to 3 dB of reduction on the loudest parts.' },
    { symbol: 'ratio', name: 'Ratio', default: 0, minimum: 0, maximum: 2, displayPriority: 95,
      scalePoints: choices(['2:1', '4:1', '10:1']),
      comment: 'How much a level over the threshold is reduced.' },
    { symbol: 'attack', name: 'Attack', default: 4, minimum: 0, maximum: 5, displayPriority: 90,
      scalePoints: choices(['0.1 ms', '0.3 ms', '1 ms', '3 ms', '10 ms', '30 ms']),
      comment: 'How fast the gain falls when the level rises. Longer lets transients through first, for a punchier bus.' },
    { symbol: 'release', name: 'Release', default: 4, minimum: 0, maximum: 4, displayPriority: 85,
      scalePoints: choices(['0.1 s', '0.3 s', '0.6 s', '1.2 s', 'Auto']),
      comment: 'How fast the gain recovers. Auto is quick after a transient and slow under sustained compression.' },
    { symbol: 'key_hpf', name: 'Key high-pass', default: 0, minimum: 0, maximum: 4, displayPriority: 60,
      scalePoints: choices(['Off', '60 Hz', '90 Hz', '120 Hz', '150 Hz']),
      comment: 'Filters what the compressor listens to, not what you hear, so bass does not pump the mix.' },
    { symbol: 'makeup', name: 'Makeup', default: 0, minimum: 0, maximum: 20, unit: 'db', displayPriority: 80,
      comment: 'Gain added after compression. Match the level with the plugin bypassed.' },
    mix({ displayPriority: 50, comment: 'Blend with the uncompressed signal, for parallel compression.' }),
    output({ displayPriority: 40 })
  ],
  readings: ['reduction', 'input_peak', 'output_peak'],
  meters: [
    { label: 'Reduction', reading: 'reduction', kind: 'gain', range: 20 },
    { label: 'In', reading: 'input_peak', kind: 'level', unit: 'dBFS' },
    { label: 'Out', reading: 'output_peak', kind: 'level', unit: 'dBFS' }
  ]
}
