// plugins/jigeq/ui/view.js
//
// The response over a live spectrum. Each band is a button on the graph:
// drag it, or with the keyboard use the arrows for frequency and gain, Page
// Up and Page Down for Q, and Space to switch it on or off. The figures below
// say everything the graph shows about the chosen band.
const SAMPLE_POINTS = 150
const KINDS = PORTS.find(p => p.symbol === 'b1_type').scalePoints.map(p => p.label)
const graph = jig.components.freqGraph({ label: 'Frequency response' })
const { w: W, h: H, range: RANGE, x, hzAt, y } = graph
const value = (band, key) => jig.params[`b${band}_${key}`]
let chosen = 1
let switching = false

// The curve itself lives in ui/curves.js with the other mirrored maths.
const bandGain = (band, hz, extra = 0) => jig.curves.bandGain(band, hz, value, extra)

jig.components.spectrumLayer(graph)
const curve = jig.svg('path', { class: 'curve' })
graph.append(curve)
const nodes = Array.from({ length: 8 }, (_, i) => {
  const band = i + 1
  const symbols = () => [`b${band}_freq`, `b${band}_gain`]
  const handle = jig.components.handle({
    graph,
    text: String(band),
    label: () => describe(band),
    active: () => value(band, 'on') >= 0.5,
    onFocus: () => { chosen = band; draw() },
    symbols,
    at: () => [x(value(band, 'freq')), y(value(band, 'type') < 3 ? value(band, 'gain') : 0)],
    move: (px, py) => {
      jig.set(`b${band}_freq`, hzAt(px))
      if (value(band, 'type') < 2.5) jig.set(`b${band}_gain`, Math.round(graph.dbAt(py) * 10) / 10)
      // Once per drag: the value only changes when the host echoes it.
      if (!switching && value(band, 'on') < 0.5) {
        switching = true
        jig.set(`b${band}_on`, 1)
      }
    },
    horizontal: fine => jig.set(`b${band}_freq`, value(band, 'freq') * 2 ** (fine / 12)),
    vertical: fine => jig.set(`b${band}_gain`, value(band, 'gain') + 0.5 * fine),
    width: fine => jig.set(`b${band}_q`, value(band, 'q') * (fine > 0 ? 1.1 : 1 / 1.1)),
    toggle: () => jig.set(`b${band}_on`, value(band, 'on') < 0.5 ? 1 : 0)
  })
  return { band, handle }
})
const detail = jig.el('p', { id: 'detail' })
const type = jig.el('select', { id: 'type', onchange: () => jig.set(`b${chosen}_type`, Number(type.value)) },
  ...KINDS.map((label, i) => jig.el('option', { value: i }, label)))
const toggle = jig.el('button', { type: 'button', onclick: () => jig.set(`b${chosen}_on`, value(chosen, 'on') < 0.5 ? 1 : 0) })
jig.$('view').append(detail,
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
  for (const { handle } of nodes) handle.draw()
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
jig.onReadings.push(draw)
