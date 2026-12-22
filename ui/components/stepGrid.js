// ui/components/stepGrid.js
//
// A repeating row of play/rest steps. Each step is a native button whose visible
// text and accessible name both say its state; a sentence below lists the
// resting steps so the pattern has a text equivalent.
jig.components.stepGrid = ({ count = 16, label = 'Step rests',
  symbol = i => `rest_${i + 1}`,
  state = i => jig.params[symbol(i)] >= 0.5,
  set = (i, on) => jig.set(symbol(i), on ? 1 : 0),
  words = on => on ? 'Rest' : 'Play',
  into = jig.$('view') }) => {
  const box = jig.el('div', { class: 'step-grid', role: 'group', 'aria-label': label })
  const summary = jig.el('p', { class: 'hint' })
  into.append(jig.el('h2', {}, label), box, summary)
  const buttons = Array.from({ length: count }, (_, i) => {
    const button = jig.el('button', { type: 'button', onclick: () => set(i, !state(i)) })
    box.append(button)
    return button
  })
  function draw () {
    const rests = []
    for (let i = 0; i < count; i++) {
      const on = state(i)
      if (on) rests.push(i + 1)
      buttons[i].textContent = `${i + 1} ${words(on)}`
      buttons[i].setAttribute('aria-label', `Step ${i + 1}: ${words(on).toLowerCase()}`)
      buttons[i].setAttribute('aria-pressed', on ? 'true' : 'false')
    }
    summary.textContent = rests.length
      ? `Resting on ${rests.length === 1 ? 'step' : 'steps'} ${rests.join(', ')}.`
      : 'No rests: every step plays.'
    return rests
  }
  jig.onParam.push(changed => {
    if (changed === null || Array.from({ length: count }, (_, i) => symbol(i)).includes(changed)) draw()
  })
  draw()
  return { box, buttons, summary, draw }
}
