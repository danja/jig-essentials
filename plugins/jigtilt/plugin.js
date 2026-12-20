// plugins/jigtilt/plugin.js
//
// What JigTilt is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. design.md says what each port is for.
import { output } from '../../bin/stages.js'

export default {
  name: 'jigtilt',
  label: 'JigTilt',
  comment: 'One-knob tonal balance for the master bus: a straight line of gain against frequency that turns about a pivot, so whatever it adds on one side it takes from the other. Optional low and high cuts tidy the extremes.',
  cautions: [
    'Linear phase adds 4224 frames of latency (88 ms at 48 kHz). Switching to it takes a moment while the filter is built, and the sound dips briefly as the latency changes.'
  ],
  ports: [
    { symbol: 'pivot', name: 'Pivot', default: 1000, minimum: 20, maximum: 20000, unit: 'hz', logarithmic: true,
      comment: 'The frequency the tilt turns about. Its level never changes.' },
    { symbol: 'tilt', name: 'Tilt (dB/oct)', default: 0, minimum: -6, maximum: 6,
      comment: 'Decibels of change for every octave away from the pivot. Positive brightens, negative darkens, and 0 leaves the sound exactly as it was. The line is held within 18 dB at either end.' },
    { symbol: 'low_cut', name: 'Low cut', default: 0, minimum: 0, maximum: 5,
      scalePoints: [{ label: 'Off', value: 0 }, { label: '20 Hz', value: 1 }, { label: '30 Hz', value: 2 },
        { label: '40 Hz', value: 3 }, { label: '60 Hz', value: 4 }, { label: '80 Hz', value: 5 }],
      comment: 'A 12 dB per octave high-pass that clears rumble below the tilt.' },
    { symbol: 'high_cut', name: 'High cut', default: 0, minimum: 0, maximum: 4,
      scalePoints: [{ label: 'Off', value: 0 }, { label: '12 kHz', value: 1 }, { label: '15 kHz', value: 2 },
        { label: '18 kHz', value: 3 }, { label: '20 kHz', value: 4 }],
      comment: 'A 12 dB per octave low-pass that softens the top above the tilt.' },
    { symbol: 'phase', name: 'Phase', default: 0, minimum: 0, maximum: 1,
      scalePoints: [{ label: 'Zero latency', value: 0 }, { label: 'Linear', value: 1 }],
      comment: 'Zero latency suits most work. Linear phase tilts without smearing transients or shifting the timing of the bands against each other, at the cost of latency.' },
    output()
  ],
  readings: Array.from({ length: 80 }, (_, i) => `spectrum${i}`)
}
