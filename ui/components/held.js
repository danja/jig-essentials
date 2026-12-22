// ui/components/held.js
//
// Held maxima with a Clear button, kept in the editor so no port is needed.
// The view supplies `reset()` for the initial state, `sample(state)` to fold
// the latest readings into it, and `show(state, figures)` to format it: what is
// held, and how it is worded, belongs to the plugin.
jig.components.held = ({ heading = 'Held since cleared', terms, reset, sample, show,
  into = jig.$('view') }) => {
  into.append(jig.el('h2', {}, heading))
  const state = reset()
  const figs = jig.components.figures(terms, into)
  const refresh = () => show(state, figs.rows)
  into.append(jig.el('div', { class: 'row' }, jig.el('button', {
    type: 'button',
    onclick: () => {
      Object.assign(state, reset())
      refresh()
    }
  }, 'Clear held values')))
  jig.onReadings.push(() => {
    sample(state)
    refresh()
  })
  refresh()
  return { state, figures: figs, refresh }
}
