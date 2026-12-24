// bin/site-groups.js
//
// How the published site groups the plugins, in page order. Only the grouping
// is kept by hand: names, summaries and pictures come from each plugin. One
// left out of every list still appears, under "More plugins", and
// tests/site.test.js fails until it is given a place.
export const GROUPS = [
  {
    id: 'tone',
    title: 'EQ, Filters & Tone',
    blurb: 'Change the balance or character of a sound: EQ, tilt, filters, saturation and bass weight.',
    members: ['jigeq', 'jigtilt', 'jigfilter', 'jigdistort', 'jigskream', 'jigbass']
  },
  {
    id: 'dynamics',
    title: 'Dynamics & Repair',
    blurb: 'Control level over time: compression, limiting, gating, ducking, transients and noise.',
    members: ['jigcomp', 'jigglue', 'jiglimit', 'jiggate', 'jigduck', 'jigtrans', 'jigdenoise']
  },
  {
    id: 'space',
    title: 'Delay, Reverb & Movement',
    blurb: 'Put a sound somewhere, repeat it, widen it or keep it moving.',
    members: ['jigdelay', 'jigloop', 'jigverb', 'jigir', 'jigmod', 'jigstereo', 'jigtapestop']
  },
  {
    id: 'pitch',
    title: 'Vocals & Pitch',
    blurb: 'Treat a voice, tune it, shift it or build harmonies on it.',
    members: ['jigvoc', 'jigtune', 'jigharmony', 'jigpitch']
  },
  {
    id: 'instruments',
    title: 'Instruments',
    blurb: 'Play these from MIDI: synths, drums, samples and models of real instruments.',
    members: ['jigsynth', 'jigkeys', 'jigstring', 'jigwind', 'jigperc', 'jigdrum', 'jigchop', 'jigsampler', 'jiggm']
  },
  {
    id: 'generators',
    title: 'Generators & Arrangement',
    blurb: 'Write beats, basslines, chords and melodies as MIDI, or bring parts in and out by chance.',
    members: ['jigbeatgen', 'jigbassgen', 'jigchordgen', 'jigmelgen', 'jigarp', 'jigpmix']
  },
  {
    id: 'meters',
    title: 'Meters & Utilities',
    blurb: 'See what you are hearing, tune up and set gain, pan and polarity.',
    members: ['jigmeter', 'jigspect', 'jigtuner', 'jigutil']
  }
]

const MORE = { id: 'more', title: 'More plugins', blurb: 'Not yet placed in a group.' }

/** The groups that have any of `names`, each with its members in order. */
export function grouped (names) {
  const placed = new Set(GROUPS.flatMap(g => g.members))
  return [...GROUPS, { ...MORE, members: names.filter(name => !placed.has(name)) }]
    .map(g => ({ ...g, members: g.members.filter(name => names.includes(name)) }))
    .filter(g => g.members.length)
}
