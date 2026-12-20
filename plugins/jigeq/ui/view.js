// plugins/jigeq/ui/view.js
//
// The response over a live spectrum. Each band is a button on the graph:
// drag it, or with the keyboard use the arrows for frequency and gain, Page
// Up and Page Down for Q, and Space to switch it on or off. The figures below
// say everything the graph shows about the chosen band.
const W = 600
const H = 260
const RANGE = 27
const SAMPLE_POINTS = 150
const KINDS = PORTS.find(p => p.symbol === 'b1_type').scalePoints.map(p => p.label)
const ORDERS = [1, 2, 3, 4, 6, 8]
const x = hz => W * Math.log10(hz / 20) / 3
const hzAt = px => 20 * 10 ** (3 * px / W)
const y = db => H / 2 - db / RANGE * H / 2
const value = (band, key) => jig.params[`b${band}_${key}`]
let chosen = 1
let switching = false

/** A band's gain in dB at `hz`: the analogue curves of jig-dsp eq.rs, which
 * the digital ones are matched to. */
function bandGain (band, hz, extra = 0) {
  const w = hz / value(band, 'freq')
  const q = value(band, 'q')
  const a = 10 ** ((value(band, 'gain') + extra) / 40)
  const root = Math.sqrt(a)
  const power = (n, d) => {
    const at = c => (c[0] - c[2] * w * w) ** 2 + (c[1] * w) ** 2
    return 10 * Math.log10(Math.max(at(n) / at(d), 1e-12))
  }
  const type = Math.round(value(band, 'type'))
  if (type === 0) return power([1, a / q, 1], [1, 1 / (a * q), 1])
  if (type === 1) return power([a * a, a * root / q, a], [1, root / q, a])
  if (type === 2) return power([a, a * root / q, a * a], [a, root / q, 1])
  if (type === 5) return power([1, 0, 1], [1, 1 / q, 1])
  if (type === 6) return power([0, 1 / q, 0], [1, 1 / q, 1])
  const order = ORDERS[Math.round(value(band, 'slope'))]
  const low = type === 3
  let sum = 0
  for (let k = 0; k < Math.floor(order / 2); k++) {
    const damping = 2 * Math.sin(Math.PI * (2 * k + 1) / (2 * order)) * (k === 0 ? Math.SQRT1_2 / q : 1)
    sum += power(low ? [0, 0, 1] : [1, 0, 0], [1, damping, 1])
  }
  if (order % 2 === 1) sum += power(low ? [0, 1, 0] : [1, 0, 0], [1, 1, 0])
  return sum
}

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
const nodes = Array.from({ length: 8 }, (_, i) => {
  const band = i + 1
  const circle = jig.svg('circle', { r: 13, stroke: '#e6e8eb', 'stroke-width': 1.5 })
  const label = jig.svg('text', { 'text-anchor': 'middle', dy: 4, style: 'fill:#fff;font-size:12px;pointer-events:none' }, String(band))
  const node = jig.svg('g', {
    tabindex: 0, role: 'button', style: 'cursor:grab;touch-action:none',
    onfocus: () => { chosen = band; draw() },
    onpointerdown: event => {
      node.setPointerCapture(event.pointerId)
      node.focus()
      event.preventDefault()
      switching = false
      jig.begin(`b${band}_freq`, `b${band}_gain`)
    },
    onpointermove: event => {
      if (!node.hasPointerCapture(event.pointerId)) return
      const box = graph.getBoundingClientRect()
      jig.set(`b${band}_freq`, hzAt((event.clientX - box.left) / box.width * W))
      if (value(band, 'type') < 2.5) jig.set(`b${band}_gain`, Math.round((H / 2 - (event.clientY - box.top) / box.height * H) / (H / 2) * RANGE * 10) / 10)
      // Once per drag: the value only changes when the host echoes it.
      if (!switching && value(band, 'on') < 0.5) {
        switching = true
        jig.set(`b${band}_on`, 1)
      }
    },
    onpointerup: () => jig.end(`b${band}_freq`, `b${band}_gain`),
    onpointercancel: () => jig.end(`b${band}_freq`, `b${band}_gain`),
    ondblclick: () => jig.set(`b${band}_on`, value(band, 'on') < 0.5 ? 1 : 0),
    onkeydown: event => {
      const fine = event.shiftKey ? 0.2 : 1
      const keys = {
        ArrowLeft: () => jig.set(`b${band}_freq`, value(band, 'freq') * 2 ** (-fine / 12)),
        ArrowRight: () => jig.set(`b${band}_freq`, value(band, 'freq') * 2 ** (fine / 12)),
        ArrowUp: () => jig.set(`b${band}_gain`, value(band, 'gain') + 0.5 * fine),
        ArrowDown: () => jig.set(`b${band}_gain`, value(band, 'gain') - 0.5 * fine),
        PageUp: () => jig.set(`b${band}_q`, value(band, 'q') * 1.1),
        PageDown: () => jig.set(`b${band}_q`, value(band, 'q') / 1.1),
        ' ': () => jig.set(`b${band}_on`, value(band, 'on') < 0.5 ? 1 : 0)
      }
      if (!keys[event.key]) return
      keys[event.key]()
      event.preventDefault()
    }
  }, circle, label)
  return { band, node, circle }
})
const graph = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, role: 'group', 'aria-label': 'Frequency response' },
  spectrum, ...grid, curve, ...nodes.map(n => n.node))
const detail = jig.el('p', { id: 'detail' })
const type = jig.el('select', { id: 'type', onchange: () => jig.set(`b${chosen}_type`, Number(type.value)) },
  ...KINDS.map((label, i) => jig.el('option', { value: i }, label)))
const toggle = jig.el('button', { type: 'button', onclick: () => jig.set(`b${chosen}_on`, value(chosen, 'on') < 0.5 ? 1 : 0) })
jig.$('view').append(graph, detail,
  jig.el('div', { class: 'row' }, jig.el('label', { for: 'type' }, 'Type'), type, toggle),
  jig.el('p', { class: 'hint' }, 'Drag a band, or focus it and use the arrow keys; Page Up and Page Down change Q, Space switches it on or off.'))

function draw () {
  const on = nodes.filter(n => value(n.band, 'on') >= 0.5)
  const move = band => jig.reading(`move${band}`) || 0
  let d = ''
  for (let i = 0; i <= SAMPLE_POINTS; i++) {
    const px = i / SAMPLE_POINTS * W
    let total = jig.params.output
    for (const n of on) total += bandGain(n.band, hzAt(px), move(n.band))
    d += `${i === 0 ? 'M' : 'L'}${px.toFixed(1)},${Math.max(-5, Math.min(H + 5, y(total))).toFixed(1)}`
  }
  curve.setAttribute('d', d)
  for (const { band, node, circle } of nodes) {
    const active = value(band, 'on') >= 0.5
    const kind = Math.round(value(band, 'type'))
    const gain = kind < 3 ? value(band, 'gain') : 0
    node.setAttribute('transform', `translate(${x(value(band, 'freq')).toFixed(1)},${y(gain).toFixed(1)})`)
    circle.setAttribute('fill', active ? '#1f5fbf' : '#20262e')
    circle.setAttribute('stroke-dasharray', active ? 'none' : '3 3')
    node.setAttribute('aria-pressed', String(active))
    node.setAttribute('aria-label', describe(band))
  }
  detail.textContent = describe(chosen)
  type.value = String(Math.round(value(chosen, 'type')))
  toggle.textContent = value(chosen, 'on') < 0.5 ? `Turn band ${chosen} on` : `Turn band ${chosen} off`
}

function describe (band) {
  const kind = Math.round(value(band, 'type'))
  const parts = [`Band ${band}, ${KINDS[kind].toLowerCase()}, ${value(band, 'on') < 0.5 ? 'off' : 'on'}: ${jig.hz(value(band, 'freq'))}`]
  if (kind < 3) parts.push(jig.fixed(value(band, 'gain'), 'dB'))
  parts.push(`Q ${value(band, 'q').toFixed(2)}`)
  const move = jig.reading(`move${band}`)
  if (Math.abs(move) > 0.05) parts.push(`moving ${jig.fixed(move, 'dB')}`)
  return parts.join(', ')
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
