// plugins/jigtrans/plugin.js
//
// What JigTrans is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for.
import { mix, output } from '../../bin/stages.js'

export default {
  name: 'jigtrans',
  label: 'JigTrans',
  comment: 'A transient shaper that makes the start of each note louder or softer, and the body after it louder or softer, however loud the playing is. It has no threshold: it compares a fast and a slow reading of the level, so quiet and loud hits are treated alike.',
  cautions: ['Turning Clip on or off changes the latency. Set it before playing rather than during.'],
  latencyFrames: 0,
  ports: [
    { symbol: 'attack_gain', name: 'Attack', default: 0, minimum: -15, maximum: 15, unit: 'db', displayPriority: 100,
      comment: 'Gain while a note is starting. Up for punch, down to soften hits.' },
    { symbol: 'sustain_gain', name: 'Sustain', default: 0, minimum: -24, maximum: 24, unit: 'db', displayPriority: 95,
      comment: 'Gain while a note is ringing. Down shortens the ring and the room; up brings them out.' },
    { symbol: 'sensitivity', name: 'Sensitivity', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'How small a change in level counts as a transient or a decay. Higher reaches the full Attack and Sustain gain more readily.' },
    { symbol: 'detect_hpf', name: 'Detection high-pass', default: 50, minimum: 50, maximum: 500, unit: 'hz', logarithmic: true, displayPriority: 70,
      comment: 'Filters what the detector hears, not the audio, so low notes do not make it react to everything. At 50 Hz it is off.' },
    { symbol: 'clip', name: 'Clip', default: 0, minimum: 0, maximum: 2, displayPriority: 60,
      scalePoints: [{ label: 'Off', value: 0 }, { label: 'Soft', value: 1 }, { label: 'Hard', value: 2 }],
      comment: 'An oversampled clipper at 0 dBFS, for when Attack pushes peaks over. It adds latency.' },
    mix({ displayPriority: 50, comment: 'Blend with the unprocessed signal.' }),
    output({ displayPriority: 40 })
  ],
  readings: ['gain'],
  meters: [
    { label: 'Gain', reading: 'gain', kind: 'text', unit: 'dB', digits: 1 }
  ]
}
