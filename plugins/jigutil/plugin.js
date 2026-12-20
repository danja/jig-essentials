// plugins/jigutil/plugin.js
//
// What JigUtil is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. Ports are listed in panel order.
export default {
  name: 'jigutil',
  label: 'JigUtil',
  comment: 'The utility for every track: gain, pan with a choice of law, stereo width down to mono, polarity per channel, channel swap, a DC filter and an alignment delay. Every control is click-free, and at default settings the plugin is bit-transparent.',
  cautions: [
    'Delay is a deliberate offset for aligning sources, not latency: the host does not compensate it.'
  ],
  ports: [
    { symbol: 'gain', name: 'Gain', default: 0, minimum: -48, maximum: 24, unit: 'db',
      comment: 'Level change in decibels, applied smoothly. 0 dB leaves the signal exactly as it was.' },
    { symbol: 'pan', name: 'Pan', default: 0, minimum: -1, maximum: 1,
      comment: 'Moves the sound left (negative) or right (positive), following the chosen pan law.' },
    { symbol: 'pan_law', name: 'Pan law', default: 0, minimum: 0, maximum: 2,
      scalePoints: [
        { label: 'Balance (0 dB centre)', value: 0 },
        { label: 'Constant power (-3 dB centre)', value: 1 },
        { label: 'Linear (-6 dB centre)', value: 2 }
      ],
      comment: 'How loud each side is at the centre. Balance keeps the centre unchanged and only turns down the far side.' },
    { symbol: 'width', name: 'Width', default: 100, minimum: 0, maximum: 200, unit: 'pc',
      comment: 'Stereo width: 0% is mono, 100% unchanged, 200% exaggerates the difference between the sides.' },
    { symbol: 'invert_left', name: 'Invert left', default: 0, minimum: 0, maximum: 1, toggled: true,
      comment: 'Flips the polarity of the left input, to fix a reversed cable or a mic facing the other way.' },
    { symbol: 'invert_right', name: 'Invert right', default: 0, minimum: 0, maximum: 1, toggled: true,
      comment: 'Flips the polarity of the right input.' },
    { symbol: 'swap', name: 'Swap', default: 0, minimum: 0, maximum: 1, toggled: true,
      comment: 'Exchanges the left and right channels.' },
    { symbol: 'dc_filter', name: 'DC filter', default: 0, minimum: 0, maximum: 1, toggled: true,
      comment: 'Removes a constant offset below 5 Hz that wastes headroom and clicks at edits.' },
    { symbol: 'delay', name: 'Delay', default: 0, minimum: 0, maximum: 50, unit: 'ms',
      comment: 'Holds both channels back, to line this track up with another. Changes crossfade rather than jump.' }
  ]
}
