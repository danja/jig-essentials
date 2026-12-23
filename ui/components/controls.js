// ui/components/controls.js
//
// A titled group of native controls for ports: a select where the port names
// its values, a slider otherwise, each with its value as text. For a layout
// that puts settings beside the graph they shape; the browser's own controls
// bring the keyboard and names with them. An entry is a symbol, or
// { symbol, step } where only whole steps make sense, or with `label` where the
// group's title already says part of the port's name. `pictures` go between the
// title and the controls.
jig.components.controls = (title, entries, into = jig.$('view'), ...pictures) => {
  const POSITIONS = 200
  const group = jig.el('div', { class: 'controls', role: 'group', 'aria-label': title })
  into.append(jig.el('h2', {}, title), ...pictures, group)
  const port = symbol => jig.ports.find(p => p.symbol === symbol)

  function text (p, x) {
    if (p.unit === 'hz') return x < 20 ? `${x.toFixed(2)} Hz` : jig.hz(x)
    if (p.unit === 'ms') return x >= 1000 ? `${(x / 1000).toFixed(2)} s` : `${x.toFixed(x < 10 ? 1 : 0)} ms`
    if (p.unit === 'pc') return jig.minus(`${Math.round(x)}%`)
    if (p.unit === 'db') return jig.fixed(x, 'dB')
    if (p.unit === 'oct') return jig.fixed(x, 'oct')
    if (p.unit === 'cent') return jig.minus(`${Math.round(x)} cents`)
    if (p.unit === 'semitone12TET') return jig.minus(`${Math.round(x * 10) / 10} st`)
    return jig.minus(String(Math.round(x * 100) / 100))
  }
  const rows = entries.map(entry => {
    const { symbol, step, label } = typeof entry === 'string' ? { symbol: entry } : entry
    const p = port(symbol)
    if (!p) throw Error(`controls: no port ${symbol}`)
    const name = jig.el('span', { class: 'label' }, label ?? p.name ?? symbol)
    // Short labels lose what the group's title gives, so say both to a screen reader.
    const named = label ? { 'aria-label': p.name ?? symbol } : {}
    if (p.scalePoints?.length) {
      const input = jig.el('select', { ...named, onchange: () => jig.set(symbol, Number(input.value)) },
        ...p.scalePoints.map(s => jig.el('option', { value: s.value }, s.label)))
      const row = jig.el('label', { class: 'control' }, name, input)
      group.append(row)
      return { symbol, row, input, draw () { input.value = String(Math.round(jig.params[symbol])) } }
    }
    const log = p.logarithmic && p.minimum > 0
    const toPosition = x => step
      ? x
      : POSITIONS * (log ? Math.log(x / p.minimum) / Math.log(p.maximum / p.minimum) : (x - p.minimum) / (p.maximum - p.minimum))
    const fromPosition = at => step
      ? at
      : log ? p.minimum * (p.maximum / p.minimum) ** (at / POSITIONS) : p.minimum + at / POSITIONS * (p.maximum - p.minimum)
    const value = jig.el('span', { class: 'value', 'aria-hidden': 'true' })
    const close = () => jig.end(symbol)
    const input = jig.el('input', {
      ...named, type: 'range', min: step ? p.minimum : 0, max: step ? p.maximum : POSITIONS, step: step ?? 1,
      oninput: () => jig.set(symbol, fromPosition(Number(input.value))),
      onpointerdown: () => jig.begin(symbol), onpointerup: close, onpointercancel: close
    })
    const row = jig.el('label', { class: 'control' }, name, input, value)
    group.append(row)
    return {
      symbol, row, input, value,
      draw () {
        const now = text(p, jig.params[symbol])
        input.value = String(toPosition(jig.params[symbol]))
        input.setAttribute('aria-valuetext', now)
        value.textContent = now
      }
    }
  })
  const draw = changed => { for (const r of rows) if (!changed || r.symbol === changed) r.draw() }
  jig.onParam.push(draw)
  draw()
  return { group, rows, draw }
}
