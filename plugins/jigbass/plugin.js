// plugins/jigbass/plugin.js
//
// What JigBass is; bin/generate.js makes the profile, src/params.rs, the
// processor and the generated panel. design.md says what each port is for.
import { mix, output } from '../../bin/stages.js'

export default {
  name: 'jigbass',
  label: 'JigBass',
  comment: 'Makes bass heard on small speakers that cannot reproduce it. It adds harmonics of the low notes, which the ear reads as the missing fundamental. It can also add a sub-octave for weight on big systems, and make everything below a chosen frequency mono.',
  latencyFrames: 37,
  ports: [
    { symbol: 'frequency', name: 'Frequency', default: 100, minimum: 40, maximum: 250, unit: 'hz', logarithmic: true, displayPriority: 100,
      comment: 'The band the harmonics are made from: 80 to 120 Hz for most music.' },
    { symbol: 'harmonics', name: 'Harmonics', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 99,
      comment: 'Level of the added harmonics. Raise it until the bass is clear on small speakers.' },
    { symbol: 'character', name: 'Character', default: 50, minimum: -100, maximum: 100, unit: 'pc', displayPriority: 98,
      comment: 'Odd harmonics (−100%) are edgier; even harmonics (+100%) are warmer.' },
    { symbol: 'drive', name: 'Drive', default: 6, minimum: 0, maximum: 24, unit: 'db', displayPriority: 90,
      comment: 'How hard the harmonic generator is driven.' },
    { symbol: 'sub', name: 'Sub', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 85,
      comment: 'An octave below the lowest note, for weight on a full-range system.' },
    { symbol: 'mono_below', name: 'Mono below', default: 20, minimum: 20, maximum: 300, unit: 'hz', logarithmic: true, displayPriority: 80,
      comment: 'Makes everything below this frequency mono. Off at 20 Hz.' },
    mix({ displayPriority: 60, comment: 'Blend with the original. The original is aligned.' }),
    output({ displayPriority: 20 })
  ]
}
