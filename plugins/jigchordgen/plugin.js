// plugins/jigchordgen/plugin.js
//
// What JigChordGen is; bin/generate.js makes the profile, src/params.rs and the processor from it.
// design.md says what each port is for. MIDI in (Voice mode, and Incoming roots) and out, no audio.
const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigchordgen',
  label: 'JigChordGen',
  kind: 'generator',
  state: true,
  comment: 'Plays chords as MIDI, in time with the song. In Progression mode it writes a chord progression in a key and plays it; in Voice mode it plays a chord of the key on whatever note you hold. Chords are voiced so the notes move as little as possible from one to the next.',
  cautions: ['It plays only while the host transport plays. Every note of every chord is a note of the scale.'],
  ports: [
    { symbol: 'mode', name: 'Mode', default: 0, minimum: 0, maximum: 1, displayPriority: 100, scalePoints: choices(['Progression', 'Voice']),
      comment: 'Progression: writes the chords. Voice: plays a chord of the key on the lowest key you hold.' },
    { symbol: 'key', name: 'Key', default: 0, minimum: 0, maximum: 11, displayPriority: 95,
      scalePoints: choices(['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B']) },
    { symbol: 'scale', name: 'Scale', default: 0, minimum: 0, maximum: 4, displayPriority: 90,
      scalePoints: choices(['Major', 'Minor', 'Dorian', 'Mixolydian', 'Harmonic minor']) },
    { symbol: 'length', name: 'Chord length', default: 1, minimum: 0, maximum: 2, displayPriority: 85, scalePoints: choices(['1/2 bar', '1 bar', '2 bars']),
      comment: 'Progression: how long each chord lasts.' },
    { symbol: 'adventure', name: 'Adventure', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 80,
      comment: '0% keeps to common progressions and ends each phrase of four chords on the tonic; higher wanders further.' },
    { symbol: 'complexity', name: 'Complexity', default: 0, minimum: 0, maximum: 2, displayPriority: 75, scalePoints: choices(['Triads', 'Sevenths', 'Extended']) },
    { symbol: 'voice_leading', name: 'Voice leading', default: 70, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 70,
      comment: 'How often a chord takes the inversion that moves its notes least from the last. Otherwise it is in root position.' },
    { symbol: 'spread', name: 'Spread', default: 0, minimum: 0, maximum: 2, displayPriority: 65, scalePoints: choices(['Close', 'Open', 'Drop 2']) },
    { symbol: 'low', name: 'Low note', default: 48, minimum: 36, maximum: 72, displayPriority: 60, comment: 'The lowest note of any chord (48 is C3).' },
    { symbol: 'rhythm', name: 'Rhythm', default: 0, minimum: 0, maximum: 3, displayPriority: 55, scalePoints: choices(['Held', 'Quarters', 'Eighths', 'Stabs']) },
    { symbol: 'seed', name: 'Seed', default: 1, minimum: 1, maximum: 65535, displayPriority: 50 },
    { symbol: 'reroll', name: 'Reroll', default: 0, minimum: 0, maximum: 1, trigger: true, displayPriority: 45,
      comment: 'Picks a new progression. The project remembers how many times you did.' },
    { symbol: 'channel', name: 'Channel', default: 1, minimum: 1, maximum: 16, displayPriority: 40 },
    // Last, so the ports before it keep their indices.
    { symbol: 'roots', name: 'Incoming roots', default: 0, minimum: 0, maximum: 1, displayPriority: 98, scalePoints: choices(['Off', 'On']),
      comment: 'Progression only: a key held as a chord begins sets that chord, on the nearest degree of the scale. With nothing held, the progression plays on.' }
  ],
  readings: ['degree', 'chord']
}
