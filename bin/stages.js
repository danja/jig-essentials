// bin/stages.js
//
// The ports of the shared stages (jig-dsp stage.rs, docs/common-dsp.md
// section 5), declared once. A plugin.js spreads them into its ports:
//
//   import { output, mix } from '../../bin/stages.js'
//   ports: [..., mix({ comment: 'Blend with the dry signal.' }), output()]
//
// Only the comment, the display priority and the default can be changed per plugin: what a
// port is called, its range, unit and steps are the stage's, so the same
// control reads the same in every plugin. tests/stages.test.js holds every
// profile in the collection to these, whether it imports them or not.

const DEFINITIONS = {
  output: {
    symbol: 'output', name: 'Output', default: 0, minimum: -24, maximum: 24, unit: 'db',
    comment: 'Gain after everything else.'
  },
  mix: {
    symbol: 'mix', name: 'Mix', default: 100, minimum: 0, maximum: 100, unit: 'pc',
    comment: 'Blend with the unprocessed signal. 100% is fully processed.'
  },
  stereo_mode: {
    symbol: 'stereo_mode', name: 'Stereo mode', default: 0, minimum: 0, maximum: 1,
    scalePoints: [{ label: 'Left/Right', value: 0 }, { label: 'Mid/Side', value: 1 }],
    comment: 'Mid/Side works on the centre and the sides separately.'
  },
  link: {
    symbol: 'link', name: 'Stereo link', default: 100, minimum: 0, maximum: 100, unit: 'pc',
    comment: 'At 100% both channels take the same gain; at 0% each is treated alone.'
  }
}

// The starting value is the plugin's: a delay or reverb starts mostly dry.
const OVERRIDABLE = new Set(['comment', 'displayPriority', 'default'])

function stage (key) {
  return (overrides = {}) => {
    for (const name of Object.keys(overrides)) {
      if (!OVERRIDABLE.has(name)) throw new Error(`stages.js: ${key} cannot override ${name}`)
    }
    return { ...structuredClone(DEFINITIONS[key]), ...overrides }
  }
}

export const output = stage('output')
export const mix = stage('mix')
export const stereoMode = stage('stereo_mode')
export const link = stage('link')

/** Every stage port, by symbol, for checking profiles against. */
export const definitions = structuredClone(DEFINITIONS)

/**
 * The readings of a goniometer: jig_dsp::scatter's pairs, left then right.
 * Spread them last in `readings`; Rust writes them from `reading::DOT_L0` and
 * the `goniometer` component draws them.
 */
export const dots = Array.from({ length: 64 }, (_, i) => [`dot_l${i}`, `dot_r${i}`]).flat()
