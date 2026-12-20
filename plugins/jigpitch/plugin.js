// plugins/jigpitch/plugin.js
//
// What JigPitch is; bin/generate.js makes the profile, src/params.rs, the
// processor and the generated panel. design.md says what each port is for.
import { mix, output } from '../../bin/stages.js'

export default {
  name: 'jigpitch',
  label: 'JigPitch',
  comment: 'Moves the pitch of a sound up or down without changing its length. Quality mode is for mixing, and keeps a voice sounding like the same person; Live mode is for playing or singing through it, with about 10 ms of delay.',
  cautions: ['Live mode shifts by a moving delay, so it colours sound that is not a single clear pitch. Use Quality for mixing.'],
  latencyFrames: 2047,
  ports: [
    { symbol: 'semitones', name: 'Semitones', default: 0, minimum: -24, maximum: 24, unit: 'semitone', displayPriority: 100, comment: 'Whole semitones. 12 is an octave.' },
    { symbol: 'cents', name: 'Cents', default: 0, minimum: -100, maximum: 100, unit: 'cent', displayPriority: 99, comment: 'A hundredth of a semitone, to fine-tune.' },
    { symbol: 'quality', name: 'Mode', default: 1, minimum: 0, maximum: 1, displayPriority: 90,
      scalePoints: [{ label: 'Live', value: 0 }, { label: 'Quality', value: 1 }],
      comment: 'Live: about 10 ms of delay. Quality: about 43 ms, smoother. Changing it dips the sound briefly, since the delay changes.' },
    { symbol: 'formants', name: 'Formants', default: 1, minimum: 0, maximum: 1, displayPriority: 80,
      scalePoints: [{ label: 'Off', value: 0 }, { label: 'On', value: 1 }],
      comment: 'Quality mode only: keeps the spectral envelope where it was, so a voice stays the same size.' },
    { symbol: 'formant_shift', name: 'Formant shift', default: 0, minimum: -12, maximum: 12, unit: 'semitone', displayPriority: 70,
      comment: 'Quality mode with Formants on: moves the formants independently of the pitch.' },
    mix({ displayPriority: 60, comment: 'Blend with the unshifted signal. The unshifted path is aligned.' }),
    output({ displayPriority: 30 })
  ]
}
