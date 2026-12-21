// plugins/jigbassgen/plugin.js
//
// What JigBassGen is; bin/generate.js makes the profile, src/params.rs and the processor from it.
// design.md says what each port is for. MIDI in (the chords) and out, no audio.
const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigbassgen',
  label: 'JigBassGen',
  kind: 'generator',
  state: true,
  comment: 'Writes a bassline as MIDI that follows the chords: held on MIDI in, or a progression in the key you choose. Pick a style and how busy it should be; every note is a root, a chord tone or a note of the scale, and the same seed always plays the same line.',
  cautions: ['It plays only while the host transport plays. With Harmony from MIDI in, a chord change takes effect from the next step.'],
  ports: [
    { symbol: 'style', name: 'Style', default: 0, minimum: 0, maximum: 5, displayPriority: 100,
      scalePoints: choices(['Root', 'Octaves', 'Walking', 'Funk', 'Acid', 'Arpeggio']) },
    { symbol: 'harmony', name: 'Harmony from', default: 0, minimum: 0, maximum: 1, displayPriority: 95, scalePoints: choices(['MIDI in', 'Key']),
      comment: 'MIDI in: the chord held on MIDI in (the lowest key is the root). With none held, or with Key, it plays a four-chord progression of the key.' },
    { symbol: 'key', name: 'Key', default: 0, minimum: 0, maximum: 11, displayPriority: 90,
      scalePoints: choices(['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B']) },
    { symbol: 'scale', name: 'Scale', default: 1, minimum: 0, maximum: 5, displayPriority: 85,
      scalePoints: choices(['Major', 'Minor', 'Dorian', 'Mixolydian', 'Pentatonic', 'Blues']) },
    { symbol: 'density', name: 'Density', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: 'How many of the style\'s notes play. At 0 it is silent.' },
    { symbol: 'octave', name: 'Octave', default: 1, minimum: 0, maximum: 3, displayPriority: 75,
      comment: 'The octave of the roots: 1 puts them between C1 and C2.' },
    { symbol: 'gate', name: 'Gate', default: 80, minimum: 10, maximum: 100, unit: 'pc', displayPriority: 70, comment: 'Note length as a share of the step.' },
    { symbol: 'swing', name: 'Swing', default: 0, minimum: 0, maximum: 75, unit: 'pc', displayPriority: 65 },
    { symbol: 'seed', name: 'Seed', default: 1, minimum: 1, maximum: 65535, displayPriority: 60 },
    { symbol: 'reroll', name: 'Reroll', default: 0, minimum: 0, maximum: 1, trigger: true, displayPriority: 55,
      comment: 'Picks a new line. The project remembers how many times you did.' },
    { symbol: 'channel', name: 'Channel', default: 2, minimum: 1, maximum: 16, displayPriority: 50 }
  ],
  readings: ['root', 'bar']
}
