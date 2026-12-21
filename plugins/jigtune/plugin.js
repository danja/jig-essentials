// plugins/jigtune/plugin.js
//
// What JigTune is; bin/generate.js makes the profile, src/params.rs, the
// processor and the meters editor. design.md says what each port is for.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigtune',
  label: 'JigTune',
  comment: 'Tunes a single voice or instrument to the nearest note of a key and scale, or to the notes you hold on a keyboard. It ranges from transparent correction to the hard-tuned effect. The pitch it hears is also sent out as MIDI, to drive other plugins.',
  cautions: ['It listens for one pitch at a time. Chords, and sound with no clear pitch, pass through unchanged.', 'Choose Formants before playback. Switching changes latency and briefly blends the two engines.'],
  midi: true,
  midiOut: true,
  latencyFrames: 480,
  ports: [
    { symbol: 'target', name: 'Target', default: 0, minimum: 0, maximum: 1, displayPriority: 100,
      scalePoints: choices(['Scale', 'MIDI']),
      comment: 'Where notes are pulled to: the key and scale below, or the notes you hold on a keyboard.' },
    { symbol: 'key', name: 'Key', default: 0, minimum: 0, maximum: 11, displayPriority: 99,
      scalePoints: choices(['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B']),
      comment: 'Scale target.' },
    { symbol: 'scale', name: 'Scale', default: 1, minimum: 0, maximum: 7, displayPriority: 98,
      scalePoints: choices(['Chromatic', 'Major', 'Minor', 'Dorian', 'Mixolydian', 'Harmonic minor', 'Pentatonic', 'Blues']),
      comment: 'Scale target.' },
    { symbol: 'speed', name: 'Speed', default: 40, minimum: 0, maximum: 400, unit: 'ms', displayPriority: 95,
      comment: 'How fast a note is pulled to pitch. 0 is instant, for the hard-tuned effect.' },
    { symbol: 'humanise', name: 'Humanise', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 90,
      comment: 'Lets a held note keep some of its natural movement, such as vibrato, while its centre is pulled to pitch.' },
    { symbol: 'amount', name: 'Amount', default: 100, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 85,
      comment: 'How far towards the target each note is pulled.' },
    { symbol: 'tracking', name: 'Tracking', default: 1, minimum: 0, maximum: 2, displayPriority: 70,
      scalePoints: choices(['Low voice', 'High voice', 'Instrument']),
      comment: 'Sets the range of pitches it listens for.' },
    mix({ displayPriority: 60, comment: 'Blend with the original. The original is aligned.' }),
    output({ displayPriority: 20 }),
    { symbol: 'formants', name: 'Formants', default: 0, minimum: 0, maximum: 1, displayPriority: 75,
      scalePoints: choices(['Live', 'Preserve']),
      comment: 'Preserve holds the spectral envelope during correction, at 2047 frames of latency. Live uses a shorter delay.' }
  ],
  readings: ['detected', 'correction'],
  meters: [
    { label: 'Pitch heard', reading: 'detected', kind: 'text', unit: 'Hz', digits: 1 },
    { label: 'Correction', reading: 'correction', kind: 'text', unit: 'cents', digits: 0 }
  ]
}
