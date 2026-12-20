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

const held = { reduction: 0, input: -Infinity, output: -Infinity }
const list = jig.el('dl')
const figure = term => {
  const value = jig.el('span', {}, '—')
  const note = jig.el('span', { class: 'note' })
  list.append(jig.el('dt', {}, term), jig.el('dd', {}, value, ' ', note))
  return { value, note }
}
const most = figure('Most reduction')
const highestIn = figure('Highest input')
const highestOut = figure('Highest output')
const momentary = figure('Momentary')
const shortTerm = figure('Short-term')

function showHeld () {
  most.value.textContent = held.reduction < 0.05 ? 'none' : jig.fixed(-held.reduction, 'dB')
  highestIn.value.textContent = jig.fixed(held.input, 'dBFS')
  highestOut.value.textContent = jig.fixed(held.output, 'dBTP')
  highestOut.note.textContent = held.output > ceiling() + 0.05
    ? `above the ${jig.minus(ceiling().toFixed(1))} dBTP ceiling` : ''
}

view.append(jig.el('h2', {}, 'Held since cleared'), list,
  jig.el('div', { class: 'row' }, jig.el('button', {
    type: 'button',
    onclick: () => {
      held.reduction = 0
      held.input = -Infinity
      held.output = -Infinity
      showHeld()
    }
  }, 'Clear held values')))

jig.onParam.push(symbol => { if (symbol === null || symbol === 'ceiling') showHeld() })
jig.onReadings.push(() => {
  const reduction = gain => gain > 0 ? -jig.db(gain) : 24
  held.reduction = Math.max(held.reduction, reduction(jig.reading('gain_left')), reduction(jig.reading('gain_right')))
  held.input = Math.max(held.input, jig.db(jig.reading('input_peak')))
  held.output = Math.max(held.output, jig.db(jig.reading('output_true_peak')))
  showHeld()
  momentary.value.textContent = jig.fixed(jig.reading('momentary'), 'LUFS')
  shortTerm.value.textContent = jig.fixed(jig.reading('short_term'), 'LUFS')
})
