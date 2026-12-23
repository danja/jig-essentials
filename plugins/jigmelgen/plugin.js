// plugins/jigmelgen/plugin.js
//
// What JigMelGen is; bin/generate.js makes the profile, src/params.rs and the processor from it.
// design.md says what each port is for. MIDI in (optional chord) and out, no audio.
const choices = labels => labels.map((label, value) => ({ label, value }))
const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B']

export default {
  name: 'jigmelgen',
  label: 'JigMelGen',
  kind: 'generator',
  state: true,
  comment: 'Writes a melody as MIDI, in a key and scale, in phrases that come back and answer themselves: a short motif of rhythm and contour, repeated and varied, with strong beats on chord tones and a cadence at the end of each phrase. The same seed always plays the same melody.',
  cautions: ['It plays only while the host transport plays.'],
  ports: [
    { symbol: 'key', name: 'Key', default: 0, minimum: 0, maximum: 11, displayPriority: 100, scalePoints: choices(NOTES) },
    { symbol: 'scale', name: 'Scale', default: 0, minimum: 0, maximum: 6, displayPriority: 95,
      scalePoints: choices(['Major', 'Minor', 'Dorian', 'Mixolydian', 'Pentatonic', 'Blues', 'Harmonic minor']) },
    { symbol: 'harmony', name: 'Harmony from', default: 0, minimum: 0, maximum: 1, displayPriority: 90, scalePoints: choices(['Key', 'MIDI in']),
      comment: 'MIDI in: strong beats favour the tones of the chord held on MIDI in. Key (and MIDI in with nothing held): those of a four-chord progression of the key.' },
    { symbol: 'low', name: 'Low note', default: 60, minimum: 24, maximum: 96, displayPriority: 85, comment: 'The lowest note it plays (60 is middle C).' },
    { symbol: 'high', name: 'High note', default: 84, minimum: 24, maximum: 96, displayPriority: 80, comment: 'The highest note it plays.' },
    { symbol: 'density', name: 'Density', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 75, comment: 'How many notes. At 0 it is silent.' },
    { symbol: 'repetition', name: 'Repetition', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 70,
      comment: 'How often a motif comes back. At 100% every bar of a phrase has the same rhythm.' },
    { symbol: 'leap', name: 'Leap', default: 30, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 65, comment: 'How often the line jumps rather than steps.' },
    { symbol: 'phrase', name: 'Phrase', default: 2, minimum: 0, maximum: 3, displayPriority: 60, scalePoints: choices(['1 bar', '2 bars', '4 bars', '8 bars']) },
    { symbol: 'seed', name: 'Seed', default: 1, minimum: 1, maximum: 65535, displayPriority: 55 },
    { symbol: 'reroll', name: 'Reroll', default: 0, minimum: 0, maximum: 1, trigger: true, displayPriority: 50,
      comment: 'Picks a new melody. The project remembers how many times you did.' },
    { symbol: 'channel', name: 'Channel', default: 1, minimum: 1, maximum: 16, displayPriority: 45 },
    // Last, so the ports before them keep their indices.
    { symbol: 'contour', name: 'Contour', default: 0, minimum: 0, maximum: 5, displayPriority: 63,
      scalePoints: choices(['Free', 'Rising', 'Falling', 'Arch', 'Valley', 'Wave']),
      comment: 'The shape each phrase follows. Free: it wanders about the middle of the range.' },
    { symbol: 'answer', name: 'Call and answer', default: 0, minimum: 0, maximum: 1, toggled: true, displayPriority: 58,
      comment: 'Phrases come in pairs: the first ends open, on the second or fifth of the scale, and the next repeats it and ends on the tonic.' }
  ],
  readings: ['phrase', 'bar']
}
