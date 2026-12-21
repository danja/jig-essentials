// plugins/jigir/plugin.js
//
// What JigIR is; bin/generate.js makes the profile, src/params.rs, the
// processor and ui/index.html from ui/view.js. design.md says what each port
// is for. The impulse response is a jig:asset the user replaces: `default.wav`
// is a short synthetic plate that ships with it.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))
const BANDS = 128

export default {
  name: 'jigir',
  label: 'JigIR',
  comment: 'Plays a sound through a recorded space or device: a real hall, a guitar cabinet, a vintage plate, or any sound used creatively as an impulse response. Load a WAV file of the impulse response, then shape it. Four built-in responses need no file.',
  cautions: ['An impulse response can be up to about 4 seconds at 48 kHz; a longer one is refused.'],
  asset: { key: 'ir', file: 'default.wav', mediaType: 'audio/wav', maxBytes: 6000000 },
  ports: [
    { symbol: 'response', name: 'Response', default: 2, minimum: 0, maximum: 4, displayPriority: 100,
      scalePoints: choices(['Small room', 'Medium room', 'Hall', 'Plate', 'Loaded file']),
      comment: 'The built-in responses need no file. Loading a file selects it.' },
    { symbol: 'predelay', name: 'Pre-delay', default: 0, minimum: 0, maximum: 250, unit: 'ms', displayPriority: 90 },
    { symbol: 'decay', name: 'Decay', default: 100, minimum: 10, maximum: 100, unit: 'pc', displayPriority: 85,
      comment: 'Fades the response\'s tail out earlier.' },
    { symbol: 'stretch', name: 'Stretch', default: 100, minimum: 50, maximum: 200, unit: 'pc', displayPriority: 80,
      comment: 'Resamples the response: longer and lower, or shorter and higher.' },
    mix({ default: 100, displayPriority: 70, comment: 'Blend with the dry sound. On a send, leave it at 100%.' }),
    output({ displayPriority: 20 })
  ],
  readings: [
    ...Array.from({ length: BANDS }, (_, i) => `env${i}`),
    'length', 'channels', 'source'
  ]
}
