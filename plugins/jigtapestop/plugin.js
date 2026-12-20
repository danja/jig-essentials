// plugins/jigtapestop/plugin.js
//
// What JigTapeStop is; bin/generate.js makes the profile, src/params.rs, the
// processor and the generated panel. design.md says what each port is for.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigtapestop',
  label: 'JigTapeStop',
  comment: 'The sound of a tape machine or turntable losing power: pitch and speed fall together to a standstill, then spin back up and rejoin the live signal. Trigger it from a control, from a MIDI note, or when the transport stops.',
  midi: true,
  transport: true,
  ports: [
    { symbol: 'trigger_source', name: 'Trigger', default: 0, minimum: 0, maximum: 2, displayPriority: 100,
      scalePoints: choices(['Control', 'MIDI', 'Transport']),
      comment: 'What stops the tape. MIDI: any held note stops it, and releasing every note starts it again. Transport: it stops when the host stops, and starts when the host plays.' },
    { symbol: 'stop', name: 'Stop', default: 0, minimum: 0, maximum: 1, displayPriority: 99,
      scalePoints: choices(['Playing', 'Stopped']),
      comment: 'Control trigger: automate this.' },
    { symbol: 'stop_time', name: 'Stop time', default: 800, minimum: 20, maximum: 4000, unit: 'ms', logarithmic: true, displayPriority: 90,
      comment: 'Full speed to standstill.' },
    { symbol: 'start_time', name: 'Start time', default: 300, minimum: 0, maximum: 4000, unit: 'ms', displayPriority: 89,
      comment: 'Standstill to full speed. 0 cuts straight back in.' },
    { symbol: 'curve', name: 'Curve', default: 1.5, minimum: 0.5, maximum: 4, displayPriority: 80,
      comment: 'Speed follows (1 − time / stop time) to this power. Higher drops early and lingers near the end.' },
    output({ displayPriority: 20 })
  ],
  readings: ['speed'],
  meters: [
    { label: 'Tape speed', reading: 'speed', kind: 'text', unit: '%', digits: 0 }
  ]
}
