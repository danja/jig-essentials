// plugins/jigdenoise/plugin.js
//
// What JigDenoise is; bin/generate.js makes the profile, src/params.rs, the
// processor and ui/index.html from ui/view.js. design.md says what each port is
// for. The learned noise profile is the plugin's state, saved with the project.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))
const BANDS = 64

export default {
  name: 'jigdenoise',
  label: 'JigDenoise',
  comment: 'Removes steady background noise (hiss, hum, air conditioning, fan noise) from speech and music, by learning what the noise sounds like and lowering it wherever it dominates. It is not a gate: it works during the notes as well as between them.',
  cautions: ['It adds 2047 frames of latency (43 ms at 48 kHz), which the host should compensate.'],
  state: true,
  latencyFrames: 2047,
  ports: [
    { symbol: 'learn', name: 'Learn', default: 0, minimum: 0, maximum: 1, trigger: true, displayPriority: 100,
      comment: 'Press while only the noise is playing: it listens for two seconds and keeps the noise profile, which is saved with the project.' },
    { symbol: 'profile', name: 'Profile', default: 1, minimum: 0, maximum: 1, displayPriority: 95,
      scalePoints: choices(['Learned', 'Adaptive']),
      comment: 'Adaptive follows the noise floor continuously, for noise that changes.' },
    { symbol: 'reduction', name: 'Reduction', default: 12, minimum: 0, maximum: 40, unit: 'db', displayPriority: 99,
      comment: 'The most any frequency is lowered. 12 dB is a gentle start.' },
    { symbol: 'threshold', name: 'Threshold', default: 6, minimum: -10, maximum: 20, unit: 'db', displayPriority: 90,
      comment: 'How far above the noise a component must be to be kept.' },
    { symbol: 'smoothing', name: 'Smoothing', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 85,
      comment: 'Smoothing over time and frequency. More avoids watery "musical noise" but softens detail.' },
    { symbol: 'residual', name: 'Residual', default: 0, minimum: 0, maximum: 1, displayPriority: 80, scalePoints: choices(['Off', 'On']),
      comment: 'Plays what is removed instead of what is kept. If you hear the voice or instrument in it, lower Reduction or raise Smoothing.' },
    output({ displayPriority: 20 })
  ],
  readings: [
    ...Array.from({ length: BANDS }, (_, i) => `in${i}`),
    ...Array.from({ length: BANDS }, (_, i) => `noise${i}`),
    ...Array.from({ length: BANDS }, (_, i) => `gain${i}`),
    'learning'
  ]
}
