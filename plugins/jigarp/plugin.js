// plugins/jigarp/plugin.js
//
// What JigArp is; bin/generate.js makes the profile, src/params.rs and the processor from it.
// design.md says what each port is for. MIDI in and out, no audio, so no Output stage.
const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigarp',
  label: 'JigArp',
  kind: 'generator',
  comment: 'Turns held chords into rhythmic patterns of single notes, in time with the song. Hold a chord and it plays the notes in turn: up, down, in the order played, at random, or as repeated chords. Put it before an instrument.',
  cautions: ['Steps fall on the song\'s beat grid, not when the chord was pressed. While the transport is stopped it runs on its own at the last tempo, so it can be played without pressing play.'],
  ports: [
    { symbol: 'pattern', name: 'Pattern', default: 0, minimum: 0, maximum: 6, displayPriority: 100,
      scalePoints: choices(['Up', 'Down', 'Up-down', 'Down-up', 'Order played', 'Random', 'Chord']),
      comment: 'Up-down and Down-up do not repeat their end notes.' },
    { symbol: 'rate', name: 'Rate', default: 3, minimum: 0, maximum: 5, displayPriority: 95,
      scalePoints: choices(['1/4', '1/8', '1/8T', '1/16', '1/16T', '1/32']) },
    { symbol: 'octaves', name: 'Octaves', default: 1, minimum: 1, maximum: 4, displayPriority: 90,
      comment: 'Spreads the pattern over this many octaves.' },
    { symbol: 'gate', name: 'Gate', default: 75, minimum: 10, maximum: 200, unit: 'pc', displayPriority: 85,
      comment: 'Note length as a share of the step. Above 100% notes overlap.' },
    { symbol: 'swing', name: 'Swing', default: 0, minimum: 0, maximum: 75, unit: 'pc', displayPriority: 80,
      comment: 'Delays every second step. 66% is a triplet feel.' },
    { symbol: 'latch', name: 'Latch', default: 0, minimum: 0, maximum: 1, displayPriority: 75, scalePoints: choices(['Off', 'On']),
      comment: 'Keeps playing after the keys are released, until a new chord.' },
    { symbol: 'velocity', name: 'Velocity', default: 0, minimum: 0, maximum: 1, displayPriority: 70, scalePoints: choices(['As played', 'Fixed']) },
    { symbol: 'seed', name: 'Seed', default: 1, minimum: 1, maximum: 65535, displayPriority: 65, comment: 'For the Random pattern.' },
    // A 16-step cycle of play/rest switches, repeated across the pattern.
    ...Array.from({ length: 16 }, (_, i) => ({
      symbol: `rest_${i + 1}`, name: `Step ${i + 1}`, default: 0, minimum: 0, maximum: 1,
      displayPriority: 60 - i, scalePoints: choices(['Play', 'Rest']),
      comment: `Step ${i + 1} of the 16-step cycle: play a note or rest. The cycle repeats.`
    }))
  ],
  readings: ['held', 'step']
}
