// plugins/jigpmix/plugin.js
//
// What JigPMix is; bin/generate.js makes the profile, src/params.rs and the processor from it. A part
// that plays or drops out at random, in time with the song, with no Mix or Output: it is a gate, and
// at 100% it is bit-transparent. design.md says what each port is for.
const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigpmix',
  label: 'JigPMix',
  transport: true,
  state: true,
  comment: 'Makes a part drop in and out by chance, in time with the song: each bar, say, it plays or it does not, and the same project always plays the same way. Put one on each track and give them one Group, with a Rank each, and the tracks drop out in a fixed order: the part of the lowest rank is the one that is always there.',
  cautions: ['It follows the host transport. Choices are made at the edges of the bar (or beat) by song position, so a loop, a jump and an offline bounce all agree.'],
  ports: [
    { symbol: 'probability', name: 'Probability', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 100,
      comment: 'The chance that the part plays in each unit. At 100% it is not touched; at 0% it is silent.' },
    { symbol: 'unit', name: 'Unit', default: 1, minimum: 0, maximum: 3, displayPriority: 95, scalePoints: choices(['Beat', 'Bar', '2 bars', '4 bars']) },
    { symbol: 'hold', name: 'Hold', default: 1, minimum: 1, maximum: 8, displayPriority: 90,
      comment: 'Once a choice is made, keep it for this many units.' },
    { symbol: 'fade', name: 'Fade', default: 20, minimum: 0, maximum: 500, unit: 'ms', displayPriority: 85,
      comment: 'How long it takes to come in or go out, starting at the edge of the unit.' },
    { symbol: 'group', name: 'Group', default: 1, minimum: 1, maximum: 16, displayPriority: 80,
      comment: 'Parts in one group make the same sequence of chances.' },
    { symbol: 'rank', name: 'Rank', default: 1, minimum: 1, maximum: 16, displayPriority: 75,
      comment: 'Within a group: a part of higher rank plays only when every part of lower rank does. Rank 1 plays most often.' },
    { symbol: 'seed', name: 'Seed', default: 1, minimum: 1, maximum: 65535, displayPriority: 70 },
    { symbol: 'reroll', name: 'Reroll', default: 0, minimum: 0, maximum: 1, trigger: true, displayPriority: 65,
      comment: 'A new sequence of chances. Press it on every part of a group, or they will no longer agree. The project remembers how many times you did.' },
    { symbol: 'stopped_mute', name: 'Mute when stopped', default: 0, minimum: 0, maximum: 1, displayPriority: 60, scalePoints: choices(['Off', 'On']),
      comment: 'Off passes the sound while the transport is stopped.' }
  ],
  readings: ['playing', 'unit']
}
