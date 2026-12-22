// plugins/jiglimit/ui/view.js
//
// JigLimit's meters: gain reduction per channel, input and output levels,
// and the most of each since the person last cleared them. Meters only:
// every control is a port, and the host's generated panel draws those
// (contract section 9.2: an editor is never the only way to a port). The
// held values are kept here, not in the module, so Clear needs no port.

const view = jig.$('view')
const ceiling = () => jig.params.ceiling

view.append(jig.el('h2', {}, 'Gain reduction'))
jig.meters([
  { label: 'Left', reading: 'gain_left', kind: 'gain', linear: true },
  { label: 'Right', reading: 'gain_right', kind: 'gain', linear: true }
])
view.append(jig.el('h2', {}, 'Levels'))
// Input is red past full scale; output past the ceiling it should hold.
jig.meters([
  { label: 'In', reading: 'input_peak', kind: 'level', unit: 'dBFS' },
  { label: 'Out', reading: 'output_true_peak', kind: 'level', unit: 'dBTP', over: () => ceiling() + 0.05 }
])

const held = jig.components.held({
  terms: ['Most reduction', 'Highest input', 'Highest output', 'Momentary', 'Short-term'],
  reset: () => ({ reduction: 0, input: -Infinity, output: -Infinity }),
  sample: state => {
    const reduction = gain => gain > 0 ? -jig.db(gain) : 24
    state.reduction = Math.max(state.reduction, reduction(jig.reading('gain_left')), reduction(jig.reading('gain_right')))
    state.input = Math.max(state.input, jig.db(jig.reading('input_peak')))
    state.output = Math.max(state.output, jig.db(jig.reading('output_true_peak')))
  },
  show: (state, rows) => {
    rows['Most reduction'].value.textContent = state.reduction < 0.05 ? 'none' : jig.fixed(-state.reduction, 'dB')
    rows['Highest input'].value.textContent = jig.fixed(state.input, 'dBFS')
    rows['Highest output'].value.textContent = jig.fixed(state.output, 'dBTP')
    rows['Highest output'].note.textContent = state.output > ceiling() + 0.05
      ? `above the ${jig.minus(ceiling().toFixed(1))} dBTP ceiling` : ''
    rows['Momentary'].value.textContent = jig.fixed(jig.reading('momentary'), 'LUFS')
    rows['Short-term'].value.textContent = jig.fixed(jig.reading('short_term'), 'LUFS')
  }
})

jig.components.gainHistory({
  bins: 24,
  range: 24,
  label: 'Gain reduction history',
  reading: i => jig.reading(`history${i}`)
})

jig.onParam.push(symbol => { if (symbol === null || symbol === 'ceiling') held.refresh() })
