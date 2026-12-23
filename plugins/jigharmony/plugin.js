// plugins/jigharmony/plugin.js
//
// What JigHarmony is; bin/generate.js makes the profile, src/params.rs, the
// processor and, with ui/view.js, the editor. The four voices share one set of ports
// made by `voice(n)`, named v1_ to v4_. design.md says what each is for.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

const voice = n => {
  const base = 90 - n * 10
  const first = n === 1
  return [
    { symbol: `v${n}_on`, name: `Voice ${n}`, default: first ? 1 : 0, minimum: 0, maximum: 1, displayPriority: base + 5,
      scalePoints: choices(['Off', 'On']) },
    { symbol: `v${n}_interval`, name: `Voice ${n} interval`, default: [3, -3, 5, 7][n - 1], minimum: -24, maximum: 24, displayPriority: base + 4,
      comment: 'Diatonic: a musical interval, where 3 is a third above, −3 a third below and 1 the same note. Fixed: semitones. MIDI: not used.' },
    { symbol: `v${n}_level`, name: `Voice ${n} level`, default: -6, minimum: -60, maximum: 6, unit: 'db', displayPriority: base + 3 },
    { symbol: `v${n}_pan`, name: `Voice ${n} pan`, default: [-50, 50, -25, 25][n - 1], minimum: -100, maximum: 100, unit: 'pc', displayPriority: base + 2 },
    { symbol: `v${n}_delay`, name: `Voice ${n} delay`, default: 0, minimum: 0, maximum: 100, unit: 'ms', displayPriority: base + 1,
      comment: 'Offsets the voice in time, for a looser double.' }
  ]
}

export default {
  name: 'jigharmony',
  label: 'JigHarmony',
  comment: 'Adds up to four harmony voices to a single melody line: a voice or a lead instrument. Voices can sit at fixed intervals, follow a key and scale so the harmony stays in key, or play the notes you hold on a MIDI keyboard.',
  cautions: ['It listens for one pitch at a time. Chords and noisy sounds give no harmony.'],
  midi: true,
  latencyFrames: 2047,
  ports: [
    { symbol: 'mode', name: 'Mode', default: 1, minimum: 0, maximum: 2, displayPriority: 100,
      scalePoints: choices(['Fixed', 'Diatonic', 'MIDI']),
      comment: 'How the voices choose their pitch: Fixed moves them by semitones, Diatonic by steps of the scale, MIDI to the notes you hold.' },
    { symbol: 'key', name: 'Key', default: 0, minimum: 0, maximum: 11, displayPriority: 99,
      scalePoints: choices(['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B']),
      comment: 'Diatonic mode: the tonic of the song.' },
    { symbol: 'scale', name: 'Scale', default: 0, minimum: 0, maximum: 5, displayPriority: 98,
      scalePoints: choices(['Major', 'Minor', 'Dorian', 'Mixolydian', 'Harmonic minor', 'Pentatonic']),
      comment: 'Diatonic mode.' },
    { symbol: 'formants', name: 'Formants', default: 1, minimum: 0, maximum: 1, displayPriority: 60,
      scalePoints: choices(['Off', 'On']),
      comment: 'Keeps each voice sounding like the source, instead of a smaller or larger singer.' },
    { symbol: 'humanise', name: 'Humanise', default: 20, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 55,
      comment: 'Small slow pitch drifts and timing differences between the voices, so they do not sound like copies.' },
    { symbol: 'dry_level', name: 'Dry level', default: 0, minimum: -60, maximum: 0, unit: 'db', displayPriority: 70,
      comment: 'The original voice, aligned with the harmonies. Off at −60.' },
    ...[1, 2, 3, 4].flatMap(voice),
    output({ displayPriority: 20 })
  ],
  // The editor is ui/view.js: the note heard and each voice's note on a keyboard.
  readings: ['detected', 'note_1', 'note_2', 'note_3', 'note_4']
}
