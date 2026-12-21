// plugins/jigperc/plugin.js
//
// What JigPerc is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. design.md says what each port is for. The object and
// material orders are those of OBJECTS and MATERIALS in src/lib.rs.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigperc',
  label: 'JigPerc',
  kind: 'instrument',
  comment: 'Struck instruments made from physics rather than recordings: marimba, vibraphone, glass, bells, gongs, steel plates and drums. Choose a material and a shape, then where and how hard it is struck. Because it is modelled, every note is slightly different, as a real one is.',
  tailFrames: 480000,
  ports: [
    { symbol: 'object', name: 'Object', default: 0, minimum: 0, maximum: 3, displayPriority: 100,
      scalePoints: choices(['Bar', 'Plate', 'Membrane', 'Bell']), comment: 'Sets the pattern of modes.' },
    { symbol: 'material', name: 'Material', default: 0, minimum: 0, maximum: 3, displayPriority: 99,
      scalePoints: choices(['Wood', 'Metal', 'Glass', 'Skin']), comment: 'Sets damping, and how fast the highs die.' },
    { symbol: 'decay', name: 'Decay', default: 100, minimum: 10, maximum: 400, unit: 'pc', logarithmic: true, displayPriority: 98,
      comment: 'How long it rings, against what the material gives.' },
    { symbol: 'position', name: 'Position', default: 30, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 97,
      comment: 'Where it is struck: nearer the edge is brighter, the centre rounder. At 50% a bar loses its even modes.' },
    { symbol: 'mallet', name: 'Mallet', default: 1, minimum: 0, maximum: 3, displayPriority: 96,
      scalePoints: choices(['Soft', 'Medium', 'Hard', 'Stick']), comment: 'The hardness of the strike: soft is warm, a stick is bright.' },
    { symbol: 'resonator', name: 'Resonator', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 95,
      comment: 'A tube under each bar, as on a marimba: it strengthens and lengthens the fundamental.' },
    { symbol: 'inharmonicity', name: 'Inharmonicity', default: 0, minimum: -100, maximum: 100, unit: 'pc', displayPriority: 94,
      comment: 'Moves the upper modes away from their ideal places: below zero toward a harmonic series, above it further out.' },
    { symbol: 'voices', name: 'Voices', default: 8, minimum: 1, maximum: 16, displayPriority: 93 },
    output({ displayPriority: 30 })
  ],
  readings: ['voices']
}
