// plugins/jigverb/plugin.js
//
// What JigVerb is; bin/generate.js makes the profile, src/params.rs, the
// processor and, with ui/view.js, the editor. design.md says what each port is
// for.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigverb',
  label: 'JigVerb',
  comment: 'Puts a sound in a space: a small room, a hall, a plate, or something that never existed. It is algorithmic, so every part can be shaped and nothing needs loading. It suits sends and the master bus alike.',
  tailFrames: 1440000,
  ports: [
    { symbol: 'character', name: 'Character', default: 1, minimum: 0, maximum: 2, displayPriority: 100,
      scalePoints: choices(['Room', 'Hall', 'Plate']),
      comment: 'Sets the delays, the diffusion and the early reflections.' },
    { symbol: 'size', name: 'Size', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 95,
      comment: 'Scales the space.' },
    { symbol: 'decay', name: 'Decay', default: 2, minimum: 0.1, maximum: 30, unit: 's', logarithmic: true, displayPriority: 96,
      comment: 'How long the tail lasts (the time to fall by 60 dB at middle frequencies).' },
    { symbol: 'damping', name: 'Damping', default: 40, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 90,
      comment: 'How much faster the highs die. More is darker and more natural.' },
    { symbol: 'predelay', name: 'Pre-delay', default: 15, minimum: 0, maximum: 250, unit: 'ms', displayPriority: 85,
      comment: 'A gap before the reverb starts, to keep the dry sound clear of it.' },
    { symbol: 'early_late', name: 'Early / late', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'The balance of the early reflections (low) and the tail (high).' },
    { symbol: 'modulation', name: 'Modulation', default: 20, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 70,
      comment: 'Movement in the tail, which stops it ringing metallically.' },
    { symbol: 'width', name: 'Width', default: 100, minimum: 0, maximum: 150, unit: 'pc', displayPriority: 60,
      comment: 'Stereo width of the reverb only.' },
    { symbol: 'low_cut', name: 'Low cut', default: 60, minimum: 20, maximum: 500, unit: 'hz', logarithmic: true, displayPriority: 55,
      comment: 'On the reverb only. At 20 Hz it is off.' },
    { symbol: 'high_cut', name: 'High cut', default: 14000, minimum: 1000, maximum: 20000, unit: 'hz', logarithmic: true, displayPriority: 54,
      comment: 'On the reverb only. At 20 kHz it is off.' },
    { symbol: 'freeze', name: 'Freeze', default: 0, minimum: 0, maximum: 1, toggled: true, displayPriority: 50,
      comment: 'Holds the tail indefinitely and takes no new input.' },
    mix({ default: 25, displayPriority: 92, comment: 'Blend of the reverb with the dry signal. Use 100% on a send.' }),
    output({ displayPriority: 40 }),
    // Last, so the ports before it keep their indices.
    { symbol: 'shimmer', name: 'Shimmer', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 75,
      comment: 'Feeds the tail back in an octave higher, again and again, for a rising glow. 0 is off.' }
  ],
  // The editor is ui/view.js: decay time against frequency, which Damping makes depend on the rate.
  readings: ['level', 'sample_rate']
}
