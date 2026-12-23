// plugins/jigbeatgen/plugin.js
//
// What JigBeatGen is; bin/generate.js makes the profile, src/params.rs and the processor from it.
// design.md says what each port is for. It makes MIDI only, so it has no Output stage.
const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigbeatgen',
  label: 'JigBeatGen',
  kind: 'generator',
  state: true,
  comment: 'Writes drum patterns as MIDI, in time with the song, for any drum instrument. Choose a style and how busy it should be, and it plays a pattern that varies from bar to bar. The variations are seeded, so the same project always plays the same beat.',
  cautions: ['It plays only while the host transport plays, and it writes General MIDI drum notes.'],
  ports: [
    { symbol: 'style', name: 'Style', default: 0, minimum: 0, maximum: 6, displayPriority: 100,
      scalePoints: choices(['Rock', 'Funk', 'House', 'Techno', 'Hip-hop', 'Breakbeat', 'Latin']) },
    { symbol: 'density', name: 'Density', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 95,
      comment: 'How many hits. At 0 it is silent; from 50% the style\'s core pattern always plays.' },
    { symbol: 'variation', name: 'Variation', default: 25, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 90,
      comment: 'How much each bar differs from the pattern.' },
    { symbol: 'fill', name: 'Fill', default: 2, minimum: 0, maximum: 3, displayPriority: 85,
      scalePoints: choices(['Off', 'Every 4 bars', 'Every 8 bars', 'Every 16 bars']),
      comment: 'A drum fill in the last beat of the last bar of each phrase, and a crash after it.' },
    { symbol: 'swing', name: 'Swing', default: 0, minimum: 0, maximum: 75, unit: 'pc', displayPriority: 80,
      comment: 'Delays the off-beat sixteenths. 66% is a triplet feel.' },
    { symbol: 'humanise', name: 'Humanise', default: 10, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 75,
      comment: 'Varies how hard each hit is.' },
    { symbol: 'seed', name: 'Seed', default: 1, minimum: 1, maximum: 65535, displayPriority: 70,
      comment: 'The pattern\'s identity: the same seed plays the same beat.' },
    { symbol: 'reroll', name: 'Reroll', default: 0, minimum: 0, maximum: 1, trigger: true, displayPriority: 65,
      comment: 'Picks a new pattern. The project remembers how many times you did.' },
    { symbol: 'channel', name: 'Channel', default: 10, minimum: 1, maximum: 16, displayPriority: 60,
      comment: 'The MIDI channel it writes on. General MIDI drums are on 10.' }
  ],
  // The grid editor (ui/view.js) sends cells to the module as messages; the module saves them
  // in its state and reads back the current bar's hits and the cells, one 16-bit mask a lane.
  messages: true,
  readings: ['bar', 'step',
    ...Array.from({ length: 8 }, (_, i) => `hits_${i + 1}`),
    ...Array.from({ length: 8 }, (_, i) => `locks_${i + 1}`),
    ...Array.from({ length: 8 }, (_, i) => `forbids_${i + 1}`),
    ...Array.from({ length: 8 }, (_, i) => `note_${i + 1}`)]
}
