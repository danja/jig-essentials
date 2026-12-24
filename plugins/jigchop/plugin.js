// plugins/jigchop/plugin.js
//
// What JigChop is; bin/generate.js makes the profile, src/params.rs, the
// processor and the editor (ui/view.js) from it. design.md says what each port
// is for. The comments here are what an agent working in a host is told about
// each control, so each says what it does to the music. default.wav is a drum
// break under CC0 (design.md, Credits) and default.txt the pattern it starts with.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))
const many = (name, count) => Array.from({ length: count }, (_, i) => `${name}${i}`)
// Mirrored in src/lib.rs, which fills the readings.
const WAVE_BANDS = 80
const SLICES = 40
const STEPS = 32

export default {
  name: 'jigchop',
  label: 'JigChop',
  kind: 'instrument',
  comment: 'Cuts a drum break into slices, hears which are kicks, snares, ghost notes and hats, and plays them in a new order, in time with the song. Set the style of the chopping with controls such as Backbeat, Density, Shuffle and Stutter, or write a pattern as text. A change of style or pattern is heard from the next bar. Every choice comes from the seed and the place in the song, so it is the same each time. Slices can also be played from C3 upwards by MIDI.',
  cautions: ['A break is up to 30 seconds at 48 kHz (15 at 96 kHz), mono or stereo, and a file up to 12 MB. A file that does not fit is refused.'],
  transport: true,
  // The slices as moved or named by hand; the editor sends each change as a message.
  state: true,
  messages: true,
  tailFrames: 48000,
  assets: [
    { key: 'break', file: 'default.wav', mediaType: 'audio/wav', maxBytes: 12000000 },
    { key: 'pattern', file: 'default.txt', mediaType: 'text/plain', maxBytes: 4000 }
  ],
  ports: [
    { symbol: 'source', name: 'Plays', default: 0, minimum: 0, maximum: 2, displayPriority: 100, scalePoints: choices(['Style', 'Written', 'Keys only']),
      comment: 'What orders the slices while the song plays. Style makes patterns from the controls below; Written plays the pattern text; Keys only waits for MIDI, from C3 for the first slice.' },
    { symbol: 'backbeat', name: 'Backbeat', default: 0, minimum: 0, maximum: 4, displayPriority: 99,
      scalePoints: choices(['As played', 'On 2 and 4', 'Half-time', 'Jungle', 'Free']),
      comment: 'Style: where the main snares go. They, and the first beat of the bar, are then safe from Shuffle, Gaps and Reverse. Half-time has one, on beat 3; Jungle pushes them off the beat over four bars; Free protects nothing.' },
    { symbol: 'density', name: 'Density', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 98,
      comment: 'Style: how busy. 50% has the hits of the break itself. Below that the least important go first, down to the backbeat; above it ghost notes, hats and kicks fill the empty steps.' },
    { symbol: 'shuffle', name: 'Shuffle', default: 20, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 97,
      comment: 'Style: how often a hit is swapped for another slice.' },
    { symbol: 'stutter', name: 'Stutter', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 96,
      comment: 'Style: how often a slice is repeated fast within its step. It happens more towards the end of each bar.' },
    { symbol: 'gaps', name: 'Gaps', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 95,
      comment: 'Style: how often a step is cut to silence.' },
    { symbol: 'reverse', name: 'Reverse', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 94,
      comment: 'Style: how often a slice is played backwards.' },
    { symbol: 'fill', name: 'Fill every', default: 3, minimum: 0, maximum: 4, displayPriority: 93, scalePoints: choices(['Off', '1 bar', '2 bars', '4 bars', '8 bars']),
      comment: 'Style: a snare roll on the last beat of every so many bars.' },
    { symbol: 'repeat', name: 'Repeats after', default: 2, minimum: 0, maximum: 4, displayPriority: 92, scalePoints: choices(['1 bar', '2 bars', '4 bars', '8 bars', 'Never']),
      comment: 'Style: the length of the phrase, after which the same choices come round again.' },
    { symbol: 'seed', name: 'Seed', default: 1, minimum: 0, maximum: 9999, displayPriority: 91,
      comment: 'Another number gives another pattern in the same style. The same number always gives the same one.' },
    { symbol: 'groove', name: 'Groove', default: 60, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 85,
      comment: 'How much of the drummer\'s own timing is kept. At 0 every hit is on the grid.' },
    { symbol: 'swing', name: 'Swing', default: 0, minimum: 0, maximum: 60, unit: 'pc', displayPriority: 84,
      comment: 'Delays every second sixteenth, by up to this much of one. It adds to Groove.' },
    { symbol: 'dynamics', name: 'Dynamics', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 83,
      comment: 'How much quieter the quiet hits are. At 0 every slice plays at the level it was recorded.' },
    { symbol: 'gate', name: 'Slice length', default: 100, minimum: 5, maximum: 100, unit: 'pc', displayPriority: 82,
      comment: 'How much of each slice is played. Shorter is tighter and drier.' },
    { symbol: 'pitch', name: 'Pitch', default: 0, minimum: -12, maximum: 12, unit: 'semitone12TET', displayPriority: 81,
      comment: 'Speeds slices up or down like a record. A few semitones up is classic jungle.' },
    { symbol: 'slice_mode', name: 'Slices by', default: 0, minimum: 0, maximum: 1, displayPriority: 70, scalePoints: choices(['Transients', 'Grid']),
      comment: 'Cut at the break\'s hits, or into equal parts. Slices changed by hand stay as they are until they are set back to automatic.' },
    { symbol: 'sensitivity', name: 'Sensitivity', default: 65, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 69,
      comment: 'Transients: more finds quieter hits.' },
    { symbol: 'grid', name: 'Grid', default: 2, minimum: 0, maximum: 3, displayPriority: 68, scalePoints: choices(['4', '8', '16', '32']),
      comment: 'Grid: how many equal slices.' },
    { symbol: 'length', name: 'Break length', default: 0, minimum: 0, maximum: 5, displayPriority: 67, scalePoints: choices(['Auto', '2 beats', '1 bar', '2 bars', '4 bars', '8 bars']),
      comment: 'How long the recording is in music, which says where its hits fall. Auto takes the length that makes it 80 to 160 BPM.' },
    // A break is often recorded right up to full scale, and is not the only thing in a mix.
    output({ displayPriority: 30, default: -6 })
  ],
  readings: [
    ...many('wave', WAVE_BANDS), ...many('slice', SLICES), ...many('kind', SLICES), ...many('plan', STEPS), ...many('at', STEPS),
    'slices', 'length', 'tempo', 'edited', 'fault', 'words', 'waiting', 'then', 'then_at', 'running', 'per_bar', 'step', 'step_rate', 'playing', 'position', 'speed'
  ]
}
