// plugins/jigir/ui/view.js
//
// The response as its loudness over time: each of 128 slices of its length is
// a bar as tall as the loudest sample in it, in dB, so the decay can be seen.
// Its source, channels and length are text below. The file itself is chosen
// with the host's file chooser, which is where its name is shown.
const W = 640
const H = 200
const BANDS = 128
const FLOOR = -90
const MARKS = [0, -20, -40, -60, -80]
const y = db => H * Math.min(1, Math.max(0, db / FLOOR))
const CHANNELS = { 1: 'mono', 2: 'stereo', 4: 'true stereo' }

const grid = jig.svg('g', { 'aria-hidden': 'true' })
for (const db of MARKS) {
  grid.append(jig.svg('line', { class: 'gridline', x1: 0, x2: W, y1: y(db), y2: y(db) }),
    jig.svg('text', { x: 3, y: y(db) + 12 }, jig.minus(`${db}`)))
}
const bars = jig.svg('path', { fill: '#33465f', 'aria-hidden': 'true' })
const graph = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-labelledby': 'detail' }, grid, bars)
const detail = jig.el('p', { id: 'detail' })
jig.$('view').append(graph, detail)

function draw () {
  let d = `M0,${H}`
  for (let i = 0; i < BANDS; i++) {
    const level = jig.reading(`env${i}`)
    const top = Number.isFinite(level) ? y(level) : H
    const [x0, x1] = [i / BANDS * W, (i + 1) / BANDS * W]
    d += `L${x0.toFixed(1)},${top.toFixed(1)}L${x1.toFixed(1)},${top.toFixed(1)}`
  }
  bars.setAttribute('d', `${d}L${W},${H}Z`)
  const length = jig.reading('length')
  const channels = CHANNELS[jig.reading('channels')] ?? '—'
  const source = jig.reading('source') >= 0.5 ? 'Loaded file' : ['Small room', 'Medium room', 'Hall', 'Plate'][Math.min(3, Math.round(jig.params.response))]
  detail.textContent = Number.isFinite(length) && length > 0 ? `${source}, ${channels}, ${length.toFixed(2)} seconds, loudest sample ${jig.fixed(Math.max(...Array.from({ length: BANDS }, (_, i) => jig.reading(`env${i}`))), 'dB')}` : 'No response yet'
}

jig.onParam.push(draw)
jig.onReadings.push(draw)
