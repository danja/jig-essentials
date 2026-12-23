// plugins/jigduck/ui/view.js
//
// One dip's gain over time, with a playhead. With Shape on Drawn, the curve is
// drawn here: by dragging across the graph, or on its points with the arrow
// keys. The points are the module's (it saves them), so they go to it as
// messages and are drawn from what it reads back.

// Mirror src/lib.rs.
const DRAWN = 5
const POINTS = 17
const PAINT = 0x50
const COPY = 0x53
// The graph inside its svg.
const LEFT = 56
const TOP = 12
const WIDE = 412
const TALL = 128

const drawing = () => Math.round(jig.params.shape) === DRAWN
const point = i => jig.reading(`point_${i}`)
const bend = () => 4 ** (-jig.params.curve / 100)

// Mirrors JigDuck::envelope, including the 1.5 ms fades at both edges.
function gainAt (ms, duration, { shape, curve, depth }) {
  if (ms < 0 || ms >= duration) return 0
  const q = (ms / duration) ** (4 ** (-curve / 100))
  const r = 1 - q
  const drawn = () => {
    const i = Math.min(POINTS - 2, Math.floor(q * (POINTS - 1)))
    return (point(i) + (point(i + 1) - point(i)) * (q * (POINTS - 1) - i)) / 100
  }
  const dip = Math.round(shape) === DRAWN ? drawn() : [r ** 2, r ** 4, Math.sin(Math.PI * q) ** 2, 1, r][Math.round(shape)]
  const fade = x => x >= 1 ? 1 : x * x * (3 - 2 * x)
  return -depth * dip * fade(ms / 1.5) * fade((duration - ms) / 1.5)
}

const graph = jig.svg('svg', {
  viewBox: '0 0 480 166',
  role: 'group',
  'aria-label': 'Dip curve',
  onpointerdown: event => {
    if (!drawing()) return
    graph.setPointerCapture(event.pointerId)
    event.preventDefault()
    last = null
    paint(event)
    handles[last.i].focus()
  },
  onpointermove: event => { if (drawing() && last && graph.hasPointerCapture(event.pointerId)) paint(event) },
  onpointerup: () => { last = null },
  onpointercancel: () => { last = null }
})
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

// What was last asked for, until the module reads it back: a held key steps from here.
const asked = {}
function send (first, levels) {
  levels.forEach((level, i) => { asked[first + i] = level })
  jig.relay(new Uint8Array([PAINT, first, ...levels]))
}

const range = () => Math.max(4, Math.ceil(jig.params.depth / 4) * 4)
let last = null
/** Set the point under the pointer, and any it passed since the last move. */
function paint (event) {
  const box = graph.getBoundingClientRect()
  const across = ((event.clientX - box.left) / box.width * 480 - LEFT) / WIDE
  const down = ((event.clientY - box.top) / box.height * 166 - TOP) / TALL
  const limit = (x, most) => Math.min(most, Math.max(0, Math.round(x)))
  const i = limit(Math.max(0, across) ** bend() * (POINTS - 1), POINTS - 1)
  const level = limit(100 * down * range() / (jig.params.depth || range()), 100)
  const from = last ?? { i, level }
  const [low, high] = [Math.min(from.i, i), Math.max(from.i, i)]
  send(low, Array.from({ length: high - low + 1 }, (_, n) =>
    from.i === i ? level : Math.round(from.level + (level - from.level) * (low + n - from.i) / (i - from.i))))
  last = { i, level }
}

function focus (i) {
  const to = Math.min(POINTS - 1, Math.max(0, i))
  handles.forEach((handle, n) => handle.setAttribute('tabindex', n === to ? '0' : '-1'))
  handles[to].focus()
}
const handles = Array.from({ length: POINTS }, (_, i) => jig.svg('circle', {
  class: 'point',
  r: 5,
  role: 'slider',
  tabindex: i === 0 ? '0' : '-1',
  'aria-orientation': 'vertical',
  'aria-label': `Point ${i + 1} of ${POINTS}`,
  onkeydown: event => {
    const step = event.shiftKey ? 1 : 5
    const now = asked[i] ?? point(i)
    // Up is louder, so a shallower dip.
    const level = { ArrowUp: now - step, ArrowDown: now + step, PageUp: now - 20, PageDown: now + 20, Home: 0, End: 100 }[event.key]
    const to = { ArrowLeft: i - 1, ArrowRight: i + 1 }[event.key]
    if (level === undefined && to === undefined) return
    event.preventDefault()
    if (to !== undefined) focus(to)
    else send(i, [Math.min(100, Math.max(0, level))])
  }
}))
graph.append(...handles)
const hint = jig.el('p', { class: 'hint' })
const starts = jig.el('div', { class: 'row', role: 'group', 'aria-label': 'Start the drawing from a shape' },
  jig.el('span', { class: 'hint' }, 'Start from'),
  ...['Pump', 'Sharp', 'Smooth', 'Gate', 'Ramp'].map((name, shape) =>
    jig.el('button', { type: 'button', onclick: () => jig.relay(new Uint8Array([COPY, shape])) }, name)))
starts.hidden = true
jig.$('view').append(graph, summary, hint, starts, position)

/** Everything that is there only while drawing. */
function tools (duration) {
  const on = drawing()
  graph.setAttribute('class', on ? 'drawing' : '')
  starts.hidden = !on
  hint.textContent = on
    ? 'Drag across the graph to draw. Or on a point: up and down arrows set it (Shift for less), left and right move between points.'
    : 'Set Shape to Drawn to draw your own.'
  handles.forEach((handle, i) => {
    handle.setAttribute('display', on ? 'inline' : 'none')
    if (!on) return
    const gain = -jig.params.depth * point(i) / 100
    const through = (i / (POINTS - 1)) ** (1 / bend())
    handle.setAttribute('cx', (LEFT + WIDE * through).toFixed(1))
    handle.setAttribute('cy', (TOP - TALL * gain / range()).toFixed(1))
    handle.setAttribute('aria-valuemin', String(-jig.params.depth))
    handle.setAttribute('aria-valuemax', '0')
    handle.setAttribute('aria-valuenow', gain.toFixed(1))
    handle.setAttribute('aria-valuetext', `${jig.fixed(gain, 'dB')} at ${jig.fixed(duration * through, 'ms', 0)}`)
  })
}

jig.meters([{ label: 'Gain', reading: 'gain', kind: 'gain', range: 60 }])

// A drawing fills the graph with the dip, so its points are far enough apart to draw.
const shown = () => jig.reading(drawing() ? 'duration_ms' : 'span_ms')

let previous
function draw () {
  const duration = jig.reading('duration_ms')
  const span = shown()
  if (!(span > 0 && duration > 0)) return
  const { shape, depth, curve } = jig.params
  const key = [duration, span, shape, depth, curve, ...handles.map((_, i) => point(i))].join(',')
  if (key === previous) return
  previous = key
  const most = range()
  labels.forEach((label, i) => { label.textContent = jig.minus(`${-most * i / 4} dB`) })
  end.textContent = jig.fixed(span, 'ms')
  // Sample the active part densely even when a short dip occupies very little of a bar.
  const active = Math.min(span, duration)
  const points = []
  for (let i = 0; i <= 824; i++) {
    const ms = active * i / 824
    points.push((56 + 412 * ms / span).toFixed(2) + ',' +
      (12 - 128 * gainAt(ms, duration, jig.params) / most).toFixed(2))
  }
  if (span > duration) points.push('468,12')
  path.setAttribute('d', 'M' + points.join(' L'))
  const name = PORTS.find(p => p.symbol === 'shape').scalePoints[Math.round(shape)].label
  summary.textContent = name + ' · Depth ' + jig.fixed(depth, 'dB') + ' · Curve ' + jig.fixed(curve, '%') +
    ' · Length ' + jig.fixed(duration, 'ms') + (span < duration ? ' · Restarts after ' + end.textContent : '')
  tools(duration)
}

jig.onParam.push(draw)
jig.onReadings.push(() => {
  for (const i of Object.keys(asked)) if (point(i) === asked[i]) delete asked[i]
  draw()
  const ms = jig.reading('elapsed_ms')
  const span = shown()
  const visible = ms >= 0 && span > 0 && ms <= span
  cursor.setAttribute('display', visible ? 'inline' : 'none')
  if (visible) {
    const x = 56 + 412 * ms / span
    cursor.setAttribute('x1', x)
    cursor.setAttribute('x2', x)
  }
  position.textContent = visible ? jig.fixed(ms, 'ms') + ' of ' + jig.fixed(span, 'ms') : 'Waiting for trigger'
})
