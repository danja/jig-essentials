// plugins/jigsampler/plugin.js
//
// What JigSampler is; bin/generate.js makes the profile, src/params.rs, the
// processor and the editor (ui/view.js) from it. design.md says what each port
// is for. The sample is a jig:asset the user loads; default.wav is a short
// sine the plugin ships so it plays at once.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))
const WAVE_BANDS = 128
const SLICES = 64

export default {
  name: 'jigsampler',
  label: 'JigSampler',
  kind: 'instrument',
  comment: 'Plays a recorded sound from the keyboard. In Keys mode it plays one sample across the keyboard, pitched, with clean loops for sustained sounds. In Chop mode it cuts a loop into slices, at its transients or on a grid, and puts one slice on each key, ready for re-arranging a drum break.',
  cautions: ['The sample is up to 30 seconds at 48 kHz (15 at 96 kHz), mono or stereo. A longer one is refused.'],
  tailFrames: 240000,
  asset: { key: 'sample', file: 'default.wav', mediaType: 'audio/wav', maxBytes: 12000000 },
  ports: [
    { symbol: 'mode', name: 'Mode', default: 0, minimum: 0, maximum: 1, displayPriority: 100, scalePoints: choices(['Keys', 'Chop']) },
    { symbol: 'root', name: 'Root', default: 60, minimum: 0, maximum: 127, displayPriority: 99,
      comment: 'Keys: the note that plays the sample at its original pitch (60 is middle C).' },
    { symbol: 'start', name: 'Start', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 98, comment: 'Where playback starts.' },
    { symbol: 'end', name: 'End', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 97 },
    { symbol: 'loop', name: 'Loop', default: 0, minimum: 0, maximum: 2, displayPriority: 96, scalePoints: choices(['Off', 'Forward', 'Ping-pong']),
      comment: 'Keys: hold the note by repeating a part of the sample.' },
    { symbol: 'loop_start', name: 'Loop start', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 95,
      comment: 'Snapped to a nearby zero crossing.' },
    { symbol: 'loop_end', name: 'Loop end', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 94,
      comment: 'Snapped to a nearby zero crossing.' },
    { symbol: 'loop_xfade', name: 'Crossfade', default: 20, minimum: 0, maximum: 500, unit: 'ms', displayPriority: 93,
      comment: 'Blends the end of the loop into its start so the join does not click.' },
    { symbol: 'slice_mode', name: 'Slices by', default: 0, minimum: 0, maximum: 1, displayPriority: 92, scalePoints: choices(['Transients', 'Grid']),
      comment: 'Chop: cut at the sample\'s attacks, or into equal parts.' },
    { symbol: 'slice_sensitivity', name: 'Sensitivity', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 91,
      comment: 'Chop by Transients: how many slices. More finds quieter attacks.' },
    { symbol: 'slice_grid', name: 'Grid', default: 2, minimum: 0, maximum: 3, displayPriority: 90, scalePoints: choices(['4', '8', '16', '32']),
      comment: 'Chop by Grid: how many equal slices.' },
    { symbol: 'attack', name: 'Attack', default: 1, minimum: 0, maximum: 2000, unit: 'ms', logarithmic: false, displayPriority: 89 },
    { symbol: 'release', name: 'Release', default: 50, minimum: 5, maximum: 5000, unit: 'ms', logarithmic: true, displayPriority: 88 },
    { symbol: 'velocity', name: 'Velocity', default: 75, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 87,
      comment: 'How much velocity changes the level.' },
    { symbol: 'voices', name: 'Voices', default: 16, minimum: 1, maximum: 32, displayPriority: 86,
      comment: 'Chop: 1 makes every slice cut off the last.' },
    output({ displayPriority: 30 })
  ],
  readings: [
    ...Array.from({ length: WAVE_BANDS }, (_, i) => `wave${i}`),
    ...Array.from({ length: SLICES }, (_, i) => `slice${i}`),
    'length', 'slices', 'voices', 'loop_a', 'loop_b'
  ]
}
