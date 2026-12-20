// plugins/jigtilt/ui/view.js
//
// The response over a live spectrum, with two handles on it: Pivot, which
// slides along the 0 dB line, and Tilt, two octaves from the pivot on the
// curve itself, which moves up and down. Both work from the keyboard. The
// text below says everything the graph shows.
const W = 600
const H = 260
const RANGE = 27
const SAMPLE_POINTS = 150
const CLAMP_DB = 18
const LOW_CUTS_HZ = [20, 20, 30, 40, 60, 80]
const HIGH_CUTS_HZ = [20000, 12000, 15000, 18000, 20000]
const LATENCY_FRAMES = 4224
const x = hz => W * Math.log10(hz / 20) / 3
const hzAt = px => 20 * 10 ** (3 * px / W)
const y = db => H / 2 - db / RANGE * H / 2
const dbAt = py => (H / 2 - py) / (H / 2) * RANGE

/** The response in dB at `hz` for settings `p`: the tilt line held within
 * its clamp, the two cuts as the second-order Butterworths they are, and the
 * output gain. The module follows it to within half a dB, except at the
 * corner where the line meets its clamp. */
function response (hz, p) {
  let db = Math.max(-CLAMP_DB, Math.min(CLAMP_DB, p.tilt * Math.log2(hz / p.pivot)))
  if (p.low_cut > 0) db -= 10 * Math.log10(1 + (LOW_CUTS_HZ[p.low_cut] / hz) ** 4)
  if (p.high_cut > 0) db -= 10 * Math.log10(1 + (hz / HIGH_CUTS_HZ[p.high_cut]) ** 4)
  return db + p.output
}

const settings = () => ({
  pivot: jig.params.pivot,
  tilt: jig.params.tilt,
  low_cut: Math.round(jig.params.low_cut),
  high_cut: Math.round(jig.params.high_cut),
  output: jig.params.output
})
/** Where the Tilt handle sits: two octaves out on whichever side has room. */
const tiltSide = pivot => (pivot * 4 <= 16000 ? 1 : -1)
let tilting = false

const grid = []
for (const hz of [50, 100, 200, 500, 1000, 2000, 5000, 10000]) {
  grid.push(jig.svg('line', { class: 'gridline', x1: x(hz), x2: x(hz), y1: 0, y2: H }))
  grid.push(jig.svg('text', { x: x(hz) + 3, y: H - 4 }, hz >= 1000 ? `${hz / 1000}k` : String(hz)))
}
for (const db of [-18, -9, 0, 9, 18]) {
  grid.push(jig.svg('line', { class: 'gridline', x1: 0, x2: W, y1: y(db), y2: y(db) }))
  grid.push(jig.svg('text', { x: 3, y: y(db) - 3 }, jig.minus(String(db))))
}
const spectrum = jig.svg('path', { fill: '#33465f', 'aria-hidden': 'true' })
const curve = jig.svg('path', { class: 'curve' })

function handle (label, name, moves) {
  const circle = jig.svg('circle', { r: 13, fill: '#1f5fbf', stroke: '#e6e8eb', 'stroke-width': 1.5 })
  const text = jig.svg('text', { 'text-anchor': 'middle', dy: 4, style: 'fill:#fff;font-size:12px;pointer-events:none' }, label)
  const node = jig.svg('g', {
    tabindex: 0, role: 'slider', style: 'cursor:grab;touch-action:none',
    onpointerdown: event => {
      node.setPointerCapture(event.pointerId)
      node.focus()
      event.preventDefault()
      jig.begin('pivot', 'tilt')
    },
    onpointermove: event => {
      if (!node.hasPointerCapture(event.pointerId)) return
      const box = graph.getBoundingClientRect()
      moves.drag((event.clientX - box.left) / box.width * W, (event.clientY - box.top) / box.height * H)
    },
    onpointerup: () => jig.end('pivot', 'tilt'),
    onpointercancel: () => jig.end('pivot', 'tilt'),
    onkeydown: event => {
      const fine = event.shiftKey ? 0.2 : 1
      const act = moves.keys[event.key]
      if (!act) return
      act(fine)
      event.preventDefault()
    }
  }, circle, text)
  node.setAttribute('aria-label', name)
  return node
}

const pivotNode = handle('P', 'Pivot', {
  drag: px => jig.set('pivot', hzAt(px)),
  keys: {
    ArrowLeft: f => jig.set('pivot', jig.params.pivot * 2 ** (-f / 12)),
    ArrowRight: f => jig.set('pivot', jig.params.pivot * 2 ** (f / 12)),
    ArrowDown: f => jig.set('pivot', jig.params.pivot * 2 ** (-f / 12)),
    ArrowUp: f => jig.set('pivot', jig.params.pivot * 2 ** (f / 12))
  }
})
const tiltNode = handle('T', 'Tilt', {
  // Two octaves out, so the handle's height in dB is twice the slope.
  drag: (px, py) => jig.set('tilt', Math.round(tiltSide(jig.params.pivot) * dbAt(py) / 2 * 20) / 20),
  keys: {
    ArrowUp: f => jig.set('tilt', jig.params.tilt + 0.1 * f),
    ArrowDown: f => jig.set('tilt', jig.params.tilt - 0.1 * f),
    PageUp: () => jig.set('tilt', jig.params.tilt + 0.5),
    PageDown: () => jig.set('tilt', jig.params.tilt - 0.5),
    Home: () => jig.set('tilt', 0)
  }
})
const graph = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, role: 'group', 'aria-label': 'Frequency response' },
  spectrum, ...grid, curve, pivotNode, tiltNode)
const detail = jig.el('p', { id: 'detail' })
jig.$('view').append(graph, detail,
  jig.el('p', { class: 'hint' }, 'Drag P along the line to move the pivot, and T up or down to tilt. With the keyboard, P takes the arrow keys, and T takes Up and Down, Page Up and Page Down, and Home for flat. Hold Shift to go finer.'))

function describe (p) {
  const at = hz => jig.fixed(response(hz, { ...p, output: 0 }), 'dB')
  const parts = [`Pivot ${jig.hz(p.pivot)}`, `tilt ${jig.fixed(p.tilt, 'dB')} per octave`]
  parts.push(`${at(100)} at 100 Hz, ${at(10000)} at 10 kHz`)
  if (p.low_cut > 0) parts.push(`low cut ${LOW_CUTS_HZ[p.low_cut]} Hz`)
  if (p.high_cut > 0) parts.push(`high cut ${jig.hz(HIGH_CUTS_HZ[p.high_cut])}`)
  if (jig.params.phase >= 0.5) parts.push(`linear phase, ${LATENCY_FRAMES} frames of latency`)
  return parts.join('; ')
}

function draw () {
  const p = settings()
  let d = ''
  for (let i = 0; i <= SAMPLE_POINTS; i++) {
    const px = i / SAMPLE_POINTS * W
    d += `${i === 0 ? 'M' : 'L'}${px.toFixed(1)},${Math.max(-5, Math.min(H + 5, y(response(hzAt(px), p)))).toFixed(1)}`
  }
  curve.setAttribute('d', d)
  const side = tiltSide(p.pivot)
  const pivotAt = response(p.pivot, { ...p, tilt: 0 })
  pivotNode.setAttribute('transform', `translate(${x(p.pivot).toFixed(1)},${y(pivotAt).toFixed(1)})`)
  const tiltHz = p.pivot * 4 ** side
  tiltNode.setAttribute('transform', `translate(${x(tiltHz).toFixed(1)},${y(response(tiltHz, p)).toFixed(1)})`)
  for (const [node, now, low, high, text] of [
    [pivotNode, p.pivot, 20, 20000, jig.hz(p.pivot)],
    [tiltNode, p.tilt, -6, 6, `${jig.fixed(p.tilt, 'dB')} per octave`]
  ]) {
    node.setAttribute('aria-valuenow', String(now))
    node.setAttribute('aria-valuemin', String(low))
    node.setAttribute('aria-valuemax', String(high))
    node.setAttribute('aria-valuetext', text)
  }
  detail.textContent = describe(p)
}

jig.onParam.push(draw)
jig.onReadings.push(() => {
  let d = `M0,${H}`
  for (let i = 0; i < 80; i++) {
    const level = Math.max(-90, jig.reading(`spectrum${i}`))
    d += `L${((i + 0.5) / 80 * W).toFixed(1)},${(H * -level / 90).toFixed(1)}`
  }
  spectrum.setAttribute('d', `${d}L${W},${H}Z`)
  draw()
})
