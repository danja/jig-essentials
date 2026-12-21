// plugins/jigkeys/plugin.js
//
// What JigKeys is; bin/generate.js makes the profile, src/params.rs and the
// processor from it. design.md says what each port is for. The drawbars are in
// the order of the console, 16' to 1'; their note offsets are in src/lib.rs.
import { output } from '../../bin/stages.js'

const choices = labels => labels.map((label, value) => ({ label, value }))

const bar = (symbol, footage, def) => ({
  symbol, name: `Drawbar ${footage}`, default: def, minimum: 0, maximum: 8, displayPriority: 90,
  comment: `Organ: the ${footage} harmonic, from 0 (off) to 8 (full) in steps of 3 dB.`
})

export default {
  name: 'jigkeys',
  label: 'JigKeys',
  kind: 'instrument',
  comment: 'Two classic keyboards in one. One is a tonewheel organ with drawbars, percussion, scanner vibrato and chorus, key click, overdrive and a rotary speaker. The other is a set of electric pianos: tine, reed and a soft felt piano. Choose Instrument, then shape it.',
  tailFrames: 480000,
  readings: ['horn_hz', 'drum_hz', 'voices'],
  ports: [
    { symbol: 'instrument', name: 'Instrument', default: 0, minimum: 0, maximum: 3, displayPriority: 100,
      scalePoints: choices(['Organ', 'Tine piano', 'Reed piano', 'Felt']) },
    bar('bar_16', "16'", 8), bar('bar_5', "5 1/3'", 8), bar('bar_8', "8'", 8), bar('bar_4', "4'", 0), bar('bar_3', "2 2/3'", 0),
    bar('bar_2', "2'", 0), bar('bar_1_6', "1 3/5'", 0), bar('bar_1_3', "1 1/3'", 0), bar('bar_1', "1'", 0),
    { symbol: 'percussion', name: 'Percussion', default: 0, minimum: 0, maximum: 2, displayPriority: 85,
      scalePoints: choices(['Off', '2nd', '3rd']), comment: 'Organ: a decaying harmonic on the first note of a legato run.' },
    { symbol: 'perc_decay', name: 'Percussion decay', default: 0, minimum: 0, maximum: 1, displayPriority: 84,
      scalePoints: choices(['Fast', 'Slow']), comment: 'Organ.' },
    { symbol: 'vibrato', name: 'Vibrato', default: 6, minimum: 0, maximum: 6, displayPriority: 83,
      scalePoints: choices(['Off', 'V1', 'V2', 'V3', 'C1', 'C2', 'C3']), comment: 'Organ: scanner vibrato (V) or chorus (C), each in three depths.' },
    { symbol: 'click', name: 'Key click', default: 30, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 82, comment: 'Organ.' },
    { symbol: 'tone', name: 'Tone', default: 50, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 81,
      comment: 'Pianos: hammer hardness and pickup brightness.' },
    { symbol: 'tremolo', name: 'Tremolo', default: 0, minimum: 0, maximum: 100, unit: 'pc', displayPriority: 80, comment: 'Pianos.' },
    { symbol: 'tremolo_rate', name: 'Tremolo rate', default: 5, minimum: 1, maximum: 10, unit: 'hz', displayPriority: 79, comment: 'Pianos.' },
    { symbol: 'drive', name: 'Drive', default: 0, minimum: 0, maximum: 24, unit: 'db', displayPriority: 78, comment: 'Amp overdrive.' },
    { symbol: 'rotary', name: 'Rotary', default: 0, minimum: 0, maximum: 2, displayPriority: 77,
      scalePoints: choices(['Off', 'Slow', 'Fast']), comment: 'A rotating speaker: horn and drum, each with its own inertia. The mod wheel switches between Slow and Fast.' },
    output({ displayPriority: 30 })
  ]
}
