// plugins/jigduck/plugin.js
//
// What JigDuck is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigduck',
  label: 'JigDuck',
  comment: 'Dips the volume of a track in time with the music: the pumping bass or pad of dance music, without the side effects of a compressor. The shape of each dip is set directly, so it is the same on every beat. It can be started by the host\'s beat, by a sidechain such as a kick, or by MIDI notes.',
  sidechain: true,
  midi: true,
  transport: true,
  ports: [
    { symbol: 'trigger_source', name: 'Trigger', default: 0, minimum: 0, maximum: 2, displayPriority: 100,
      scalePoints: choices(['Beat', 'Sidechain', 'MIDI']),
      comment: 'What starts each dip. Beat needs nothing connected, and dips only while the host plays.' },
    { symbol: 'division', name: 'Division', default: 2, minimum: 0, maximum: 4, displayPriority: 90,
      scalePoints: choices(['1/1', '1/2', '1/4', '1/8', '1/16']),
      comment: 'Beat trigger: how often. 1/4 is every beat.' },
    { symbol: 'sensitivity', name: 'Sensitivity', default: -24, minimum: -60, maximum: 0, unit: 'db', displayPriority: 85,
      comment: 'Sidechain trigger: the key level that starts a dip.' },
    { symbol: 'shape', name: 'Shape', default: 0, minimum: 0, maximum: 4, displayPriority: 95,
      scalePoints: choices(['Pump', 'Sharp', 'Smooth', 'Gate', 'Ramp']),
      comment: 'The curve of the dip and its recovery.' },
    { symbol: 'depth', name: 'Depth', default: 12, minimum: 0, maximum: 60, unit: 'db', displayPriority: 94,
      comment: 'How far the volume dips.' },
    { symbol: 'length', name: 'Length', default: 50, minimum: 5, maximum: 100, unit: 'pc', displayPriority: 92,
      comment: 'How long the dip lasts, as a percentage of a beat. Sidechain and MIDI triggers use the host tempo for this, or 120 BPM without one.' },
    { symbol: 'curve', name: 'Curve', default: 0, minimum: -100, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'Bends the recovery: above zero it is faster at first, below zero it comes back later.' },
    { symbol: 'offset', name: 'Offset', default: 0, minimum: -50, maximum: 50, unit: 'ms', displayPriority: 70,
      comment: 'Moves the dip earlier (below zero, Beat trigger only) or later than its trigger.' },
    mix({ displayPriority: 50, comment: 'Blend with the unducked signal.' }),
    output({ displayPriority: 40 })
  ],
  readings: ['gain'],
  meters: [
    { label: 'Gain', reading: 'gain', kind: 'gain', range: 24 }
  ]
}
