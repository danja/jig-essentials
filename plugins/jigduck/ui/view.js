// plugins/jigduck/ui/view.js

// Mirrors JigDuck::envelope, including the 1.5 ms fades at both edges.
function gainAt (ms, duration, { shape, curve, depth }) {
  if (ms < 0 || ms >= duration) return 0
  const q = (ms / duration) ** (4 ** (-curve / 100))
  const r = 1 - q
  const dip = [r ** 2, r ** 4, Math.sin(Math.PI * q) ** 2, 1, r][Math.round(shape)]
  const fade = x => x >= 1 ? 1 : x * x * (3 - 2 * x)
  return -depth * dip * fade(ms / 1.5) * fade((duration - ms) / 1.5)
}

const graph = jig.svg('svg', { viewBox: '0 0 480 166', 'aria-hidden': 'true' })
const path = jig.svg('path', { class: 'curve' })
const cursor = jig.svg('line', { y1: 12, y2: 140, stroke: 'var(--cut)', display: 'none' })
const summary = jig.el('p', { class: 'hint' })
const position = jig.el('span')
const labels = []
for (let i = 0; i <= 4; i++) {
  const y = 12 + i * 32
  const x = 56 + i * 103
  labels.push(jig.svg('text', { x: 48, y: y + 4, 'text-anchor': 'end' }))
  graph.append(labels[i], jig.svg('line', { class: 'gridline', x1: 56, x2: 468, y1: y, y2: y }),
    jig.svg('line', { class: 'gridline', x1: x, x2: x, y1: 12, y2: 140 }))
}
const end = jig.svg('text', { x: 468, y: 157, 'text-anchor': 'end' })
graph.append(path, cursor, jig.svg('text', { x: 56, y: 157 }, 'Dip start'), end)
jig.$('view').append(graph, summary, position)
jig.meters([{ label: 'Gain', reading: 'gain', kind: 'gain', range: 60 }])

let previous
function draw () {
  const duration = jig.reading('duration_ms')
  const span = jig.reading('span_ms')
  if (!(span > 0 && duration > 0)) return
  const { shape, depth, curve } = jig.params
  const key = [duration, span, shape, depth, curve].join(',')
  if (key === previous) return
  previous = key
  const range = Math.max(4, Math.ceil(depth / 4) * 4)
  labels.forEach((label, i) => { label.textContent = (-range * i / 4) + ' dB' })
  end.textContent = jig.fixed(span, 'ms')
  // Sample the active part densely even when a short dip occupies very little of a bar.
  const active = Math.min(span, duration)
  const points = []
  for (let i = 0; i <= 824; i++) {
    const ms = active * i / 824
    points.push((56 + 412 * ms / span).toFixed(2) + ',' +
      (12 - 128 * gainAt(ms, duration, jig.params) / range).toFixed(2))
  }
  if (span > duration) points.push('468,12')
  path.setAttribute('d', 'M' + points.join(' L'))
  const name = PORTS.find(p => p.symbol === 'shape').scalePoints[Math.round(shape)].label
  summary.textContent = name + ' · Depth ' + jig.fixed(depth, 'dB') + ' · Curve ' + jig.fixed(curve, '%') +
    ' · Length ' + jig.fixed(duration, 'ms') + (span < duration ? ' · Restarts after ' + end.textContent : '')
}

jig.onParam.push(draw)
jig.onReadings.push(() => {
  draw()
  const ms = jig.reading('elapsed_ms')
  const span = jig.reading('span_ms')
  const visible = ms >= 0 && span > 0
  cursor.setAttribute('display', visible ? 'inline' : 'none')
  if (visible) {
    const x = 56 + 412 * ms / span
    cursor.setAttribute('x1', x)
    cursor.setAttribute('x2', x)
  }
  position.textContent = visible ? jig.fixed(ms, 'ms') + ' of ' + jig.fixed(span, 'ms') : 'Waiting for trigger'
})
