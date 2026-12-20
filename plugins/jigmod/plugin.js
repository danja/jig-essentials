// plugins/jigmod/plugin.js
//
// What JigMod is; bin/generate.js makes the profile, src/params.rs, the
// processor and, from `meters`, the editor. design.md says what each port is
// for. Every control stays in every mode; a port that only some modes use says
// so at the start of its comment.
import { mix, output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

export default {
  name: 'jigmod',
  label: 'JigMod',
  comment: 'Movement from one LFO, in five forms: chorus (thickening), flanger (a jet-like sweep), phaser (a softer swirl), tremolo (volume pulsing) and auto-pan (side to side). Its rate can lock to the song\'s tempo.',
  transport: true,
  ports: [
    { symbol: 'mode', name: 'Mode', default: 0, minimum: 0, maximum: 4, displayPriority: 100,
      scalePoints: choices(['Chorus', 'Flanger', 'Phaser', 'Tremolo', 'Auto-pan']) },
    { symbol: 'sync', name: 'Sync', default: 0, minimum: 0, maximum: 1, displayPriority: 95,
      scalePoints: choices(['Free', 'Beat']),
      comment: 'Beat locks the LFO to the host tempo and position, so it repeats identically on every pass.' },
    { symbol: 'rate_hz', name: 'Rate', default: 0.8, minimum: 0.02, maximum: 20, unit: 'hz', logarithmic: true, displayPriority: 94,
      comment: 'Used when Sync is Free.' },
    { symbol: 'rate_beats', name: 'Length', default: 5, minimum: 0, maximum: 8, displayPriority: 93,
      scalePoints: choices(['8 bars', '4 bars', '2 bars', '1 bar', '1/2', '1/4', '1/8', '1/16', '1/32']),
      comment: 'Used when Sync is Beat: how long one cycle lasts.' },
    { symbol: 'depth', name: 'Depth', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 99,
      comment: 'How strong the movement is.' },
    { symbol: 'shape', name: 'Shape', default: 0, minimum: 0, maximum: 5, displayPriority: 80,
      scalePoints: choices(['Sine', 'Triangle', 'Square', 'Ramp up', 'Ramp down', 'Random']),
      comment: 'Of the LFO.' },
    { symbol: 'spread', name: 'Spread', default: 90, minimum: 0, maximum: 180, unit: 'degrees', displayPriority: 85,
      comment: 'How far apart in the cycle the left and right sides are, for width. Auto-pan does not use it.' },
    { symbol: 'delay', name: 'Delay', default: 7, minimum: 0.5, maximum: 30, unit: 'ms', displayPriority: 70,
      comment: 'Chorus and flanger: the centre delay. A flanger sounds best at 1 to 5 ms, a chorus at 7 to 20.' },
    { symbol: 'voices', name: 'Voices', default: 2, minimum: 1, maximum: 4, displayPriority: 65,
      comment: 'Chorus only.' },
    { symbol: 'feedback', name: 'Feedback', default: 0, minimum: -95, maximum: 95, unit: 'pc', displayPriority: 75,
      comment: 'Flanger and phaser: a more resonant, vocal sweep. Negative values sound hollower.' },
    { symbol: 'stages', name: 'Stages', default: 1, minimum: 0, maximum: 4, displayPriority: 60,
      scalePoints: choices(['2', '4', '6', '8', '12']),
      comment: 'Phaser only: each pair of stages is one notch.' },
    mix({ default: 50, displayPriority: 90, comment: 'Blend with the unprocessed signal. Chorus, flanger and phaser; tremolo and auto-pan always act in full.' }),
    output({ displayPriority: 40 })
  ],
  readings: ['position'],
  meters: [
    { label: 'LFO', reading: 'position', kind: 'text', unit: '', digits: 2 }
  ]
}
