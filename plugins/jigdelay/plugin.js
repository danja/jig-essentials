// plugins/jigdelay/plugin.js
//
// What JigDelay is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for. The beat times are listed in src/lib.rs (BEATS), in this order.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

const times = choices(['1/32', '1/16 triplet', '1/16', '1/16 dotted', '1/8 triplet', '1/8', '1/8 dotted', '1/4 triplet', '1/4', '1/4 dotted', '1/2 triplet', '1/2', '1/2 dotted', '1/1', '2/1'])

export default {
  name: 'jigdelay',
  label: 'JigDelay',
  comment: 'Echoes, from a tight slapback to long, filtered, wandering repeats. Clean by default; turn up the feedback filters, drive and wobble and it becomes a tape or analogue delay. Times follow the song\'s tempo or are set freely, and changing them never clicks.',
  transport: true,
  tailFrames: 480000,
  ports: [
    { symbol: 'mode', name: 'Mode', default: 0, minimum: 0, maximum: 2, displayPriority: 100,
      scalePoints: choices(['Stereo', 'Ping-pong', 'Mono']),
      comment: 'Ping-pong alternates the repeats between the sides.' },
    { symbol: 'sync', name: 'Sync', default: 1, minimum: 0, maximum: 1, displayPriority: 95,
      scalePoints: choices(['Free', 'Beat']),
      comment: 'Beat takes its time from the host tempo; Free from Time (ms).' },
    { symbol: 'time_beats', name: 'Time', default: 8, minimum: 0, maximum: 14, displayPriority: 94,
      scalePoints: times,
      comment: 'The delay time when Sync is on Beat.' },
    { symbol: 'time_ms', name: 'Time (ms)', default: 375, minimum: 1, maximum: 4000, unit: 'ms', logarithmic: true, displayPriority: 93,
      comment: 'The delay time when Sync is on Free.' },
    { symbol: 'offset', name: 'Right offset', default: 0, minimum: -50, maximum: 50, unit: 'pc', displayPriority: 70,
      comment: 'In Offset mode, makes the right time longer or shorter than the left.' },
    { symbol: 'feedback', name: 'Feedback', default: 35, minimum: 0, maximum: 110, unit: 'pc', displayPriority: 90,
      comment: 'How many repeats: 30% is a few, 80% is many. Above 100% they grow, held in check by Drive.' },
    { symbol: 'low_cut', name: 'Low cut', default: 80, minimum: 20, maximum: 2000, unit: 'hz', logarithmic: true, displayPriority: 60,
      comment: 'In the feedback path, so each repeat is thinner than the last. At 20 Hz it is off.' },
    { symbol: 'high_cut', name: 'High cut', default: 12000, minimum: 1000, maximum: 20000, unit: 'hz', logarithmic: true, displayPriority: 65,
      comment: 'In the feedback path, so each repeat is darker than the last. At 20 kHz it is off.' },
    { symbol: 'drive', name: 'Drive', default: 0, minimum: 0, maximum: 24, unit: 'db', displayPriority: 55,
      comment: 'Saturation in the feedback path. Zero is clean.' },
    { symbol: 'wow', name: 'Wow', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 50,
      comment: 'Slow pitch wander of the repeats.' },
    { symbol: 'flutter', name: 'Flutter', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 49,
      comment: 'Fast pitch wander.' },
    { symbol: 'duck', name: 'Duck', default: 0, minimum: 0, maximum: 24, unit: 'db', displayPriority: 45,
      comment: 'Lowers the repeats while the input is loud, so they come up in the gaps.' },
    { symbol: 'freeze', name: 'Freeze', default: 0, minimum: 0, maximum: 1, toggled: true, displayPriority: 40,
      comment: 'Holds what is in the delay and takes no new input.' },
    mix({ default: 30, displayPriority: 85, comment: 'Blend of the repeats with the dry signal. Use 20 to 30% on an insert, 100% on a send.' }),
    output({ displayPriority: 30 }),
    { symbol: 'right_mode', name: 'Right timing', default: 0, minimum: 0, maximum: 2, displayPriority: 89,
      scalePoints: choices(['Offset', 'Free', 'Beat']),
      comment: 'Follow the left time with an offset, or set the right channel independently.' },
    { symbol: 'right_ms', name: 'Right time (ms)', default: 375, minimum: 1, maximum: 4000, unit: 'ms', logarithmic: true, displayPriority: 87,
      comment: 'Right timing set to Free.' },
    { symbol: 'right_beats', name: 'Right time', default: 8, minimum: 0, maximum: 14, displayPriority: 88,
      scalePoints: times, comment: 'Right timing set to Beat.' },
    { symbol: 'oversampling', name: 'Oversampling', default: 2, minimum: 0, maximum: 3, displayPriority: 54,
      scalePoints: choices(['Off', '2x', '4x', '8x']),
      comment: 'Reduces aliasing from Drive. Very short delays revert to base rate to preserve timing.' }
  ],
  readings: ['time', 'right_time'],
  meters: [
    { label: 'Left time', reading: 'time', kind: 'text', unit: 'ms', digits: 0 },
    { label: 'Right time', reading: 'right_time', kind: 'text', unit: 'ms', digits: 0 }
  ]
}
