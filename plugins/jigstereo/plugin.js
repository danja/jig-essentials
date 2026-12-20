// plugins/jigstereo/plugin.js
//
// What JigStereo is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigstereo',
  label: 'JigStereo',
  comment: 'Shapes the stereo image of a track or mix: widen or narrow it, make the bass mono so it translates to clubs and phones, balance and rotate it, and give a mono source width it never had. A correlation meter warns when the result will lose too much in mono.',
  ports: [
    { symbol: 'width', name: 'Width', default: 100, minimum: 0, maximum: 200, unit: 'pc', displayPriority: 100,
      comment: 'The level of what differs between the sides: 0% is mono, 100% is as recorded.' },
    { symbol: 'bass_mono', name: 'Bass mono', default: 20, minimum: 20, maximum: 300, unit: 'hz', logarithmic: true, displayPriority: 95,
      comment: 'Everything below this is made mono. At 20 Hz it is off.' },
    { symbol: 'balance', name: 'Balance', default: 0, minimum: -100, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'Turns one side down, never the other up.' },
    { symbol: 'rotation', name: 'Rotation', default: 0, minimum: -45, maximum: 45, unit: 'degrees', displayPriority: 75,
      comment: 'Turns the image without changing its width. At 45° a centred sound is wholly in one channel.' },
    { symbol: 'spread', name: 'Spread', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 90,
      comment: 'Gives a mono source width. In Allpass mode the mono sum stays what it was.' },
    { symbol: 'spread_mode', name: 'Spread mode', default: 0, minimum: 0, maximum: 1, displayPriority: 70,
      scalePoints: choices(['Allpass', 'Haas']),
      comment: 'Haas delays the right side by up to 20 ms. It is wider, but not safe in mono.' },
    output({ displayPriority: 40 })
  ],
  readings: ['correlation', 'balance'],
  meters: [
    { label: 'Correlation', reading: 'correlation', kind: 'text', unit: '', digits: 2 },
    { label: 'Balance (R−L)', reading: 'balance', kind: 'text', unit: 'dB', digits: 1 }
  ]
}
