// ui/components/gainHistory.js
//
// A scrolling history of gain reduction in dB, written by the module into
// readings at its snapshot rate. The curve is decoration; a text figure gives
// the deepest reduction in the window, so the history has a text equivalent.
jig.components.gainHistory = ({ bins = 24, range = 24, label = 'Gain reduction history',
  reading = i => jig.reading(`history${i}`), into = jig.$('view') }) => {
  const w = 240
  const h = 60
  const title = jig.svg('title')
  const path = jig.svg('path', { class: 'curve' })
  const svg = jig.svg('svg', { viewBox: `0 0 ${w} ${h}`, role: 'img' }, title,
    jig.svg('line', { class: 'gridline', x1: 0, y1: 0, x2: w, y2: 0 }), path)
  into.append(jig.el('h2', {}, label), svg)
  const figs = jig.components.figures(['Deepest in window'])
  function draw () {
    let d = ''
    let deepest = 0
    for (let i = 0; i < bins; i++) {
      const v = reading(i)
      const db = Number.isFinite(v) ? Math.min(0, v) : 0
      deepest = Math.min(deepest, db)
      const px = (i + 0.5) / bins * w
      const py = Math.max(0, Math.min(h, -db / range * h))
      d += `${i === 0 ? 'M' : 'L'}${px.toFixed(1)},${py.toFixed(1)}`
    }
    path.setAttribute('d', d)
    const words = Math.abs(deepest) < 0.05 ? 'none' : jig.fixed(deepest, 'dB')
    figs.show('Deepest in window', words)
    title.textContent = `${label}, oldest to newest over ${bins} snapshots: deepest ${words}`
  }
  jig.onReadings.push(draw)
  draw()
  return { svg, path, title, figures: figs, draw }
}
