// plugins/jigdistort/plugin.js
//
// What JigDistort is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigdistort',
  label: 'JigDistort',
  comment: 'Adds harmonics, from the gentle warmth of tape to fuzz, wavefolding and bit reduction. Auto-gain keeps the level steady as Drive rises, so you hear the character change and not the loudness. It is anti-aliased throughout, so even extreme settings stay clean at the top.',
  cautions: ['Changing Oversampling changes how the delay is made, not the latency, which is fixed. Crush is deliberately not anti-aliased.'],
  latencyFrames: 39,
  ports: [
    { symbol: 'mode', name: 'Mode', default: 0, minimum: 0, maximum: 6, displayPriority: 100,
      scalePoints: choices(['Tape', 'Tube', 'Soft clip', 'Overdrive', 'Fuzz', 'Fold', 'Crush']),
      comment: 'Tape and Tube are subtle; Fuzz, Fold and Crush are not.' },
    { symbol: 'drive', name: 'Drive', default: 6, minimum: 0, maximum: 48, unit: 'db', displayPriority: 95,
      comment: 'Gain into the shaper.' },
    { symbol: 'bias', name: 'Bias', default: 0, minimum: -100, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'Asymmetry, which adds even harmonics.' },
    { symbol: 'pre_low_cut', name: 'Pre low cut', default: 20, minimum: 20, maximum: 1000, unit: 'hz', logarithmic: true, displayPriority: 70,
      comment: 'Before the shaper, so less mud is distorted. At 20 Hz it is off.' },
    { symbol: 'pre_high_cut', name: 'Pre high cut', default: 20000, minimum: 1000, maximum: 20000, unit: 'hz', logarithmic: true, displayPriority: 69,
      comment: 'Before the shaper. At 20 kHz it is off.' },
    { symbol: 'tone', name: 'Tone', default: 0, minimum: -100, maximum: 100, unit: 'pc', displayPriority: 85,
      comment: 'A tilt after the shaper: below zero darker, above brighter.' },
    { symbol: 'bits', name: 'Bits', default: 8, minimum: 1, maximum: 24, displayPriority: 60,
      comment: 'Crush mode only.' },
    { symbol: 'downsample', name: 'Rate', default: 1, minimum: 1, maximum: 64, displayPriority: 59,
      comment: 'Crush mode only: holds each sample for this many.' },
    { symbol: 'auto_gain', name: 'Auto-gain', default: 1, minimum: 0, maximum: 1, toggled: true, displayPriority: 75,
      comment: 'Matches the output to the input level as Drive changes.' },
    { symbol: 'oversampling', name: 'Oversampling', default: 1, minimum: 0, maximum: 2, displayPriority: 40,
      scalePoints: choices(['2x', '4x', '8x']),
      comment: 'Runs the shaper at a higher rate so its harmonics do not fold back as aliasing.' },
    mix({ displayPriority: 50, comment: 'Blend with the clean signal, for parallel distortion. The clean path is aligned.' }),
    output({ displayPriority: 30 })
  ],
  // The editor is ui/view.js: the transfer curve, with the input peak marked on it.
  readings: ['gain', 'input_peak']
}
