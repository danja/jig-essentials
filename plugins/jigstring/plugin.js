// plugins/jigstring/plugin.js
//
// What JigString is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. design.md says what each port is for. The body orders are
// those of BODIES in src/lib.rs.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigstring',
  label: 'JigString',
  kind: 'instrument',
  comment: 'Strings made from physics: plucked (guitar, harp, koto), bowed (violin, cello) and hammered (dulcimer, piano-like), each through a resonating body. Modelled strings respond to how they are played: a harder pluck is brighter, and a slower bow is softer.',
  tailFrames: 480000,
  ports: [
    { symbol: 'excitation', name: 'Excitation', default: 0, minimum: 0, maximum: 2, displayPriority: 100,
      scalePoints: choices(['Pluck', 'Bow', 'Hammer']) },
    { symbol: 'body', name: 'Body', default: 1, minimum: 0, maximum: 5, displayPriority: 99,
      scalePoints: choices(['None', 'Guitar', 'Violin', 'Cello', 'Harp', 'Box']), comment: 'The resonator the string drives.' },
    { symbol: 'position', name: 'Position', default: 15, minimum: 2, maximum: 50, unit: 'pc', displayPriority: 98,
      comment: 'Where the string is plucked, bowed or struck, from the bridge: nearer the bridge is thinner and brighter.' },
    { symbol: 'brightness', name: 'Brightness', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 97,
      comment: 'How slowly the highs decay.' },
    { symbol: 'decay', name: 'Decay', default: 100, minimum: 10, maximum: 400, unit: 'pc', logarithmic: true, displayPriority: 96 },
    { symbol: 'stiffness', name: 'Stiffness', default: 10, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 95,
      comment: 'Inharmonicity, as in piano strings: the upper partials go sharp.' },
    { symbol: 'bow_pressure', name: 'Bow pressure', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 94,
      comment: 'For Bow. The mod wheel and channel pressure add to it.' },
    { symbol: 'damping', name: 'Damping', default: 30, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 93,
      comment: 'How fast a released note stops: 100% is under a tenth of a second.' },
    { symbol: 'voices', name: 'Voices', default: 8, minimum: 1, maximum: 16, displayPriority: 92 },
    output({ displayPriority: 30 })
  ],
  readings: ['voices']
}
