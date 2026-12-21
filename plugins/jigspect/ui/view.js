// plugins/jigspect/ui/view.js
//
// The spectrum as a filled shape, the sidechain as a line over it, and the
// highest each band has reached as a dotted line. The controls are the panel's;
// this only draws. Pointing at the graph, or moving along it with the arrow
// keys, reads the frequency, the nearest note and the level out as text.
const W = 640
const H = 280
const BANDS = 128
const RANGES = [60, 90, 120]
const NOTES = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B']
const hzOf = band => 20 * 1000 ** ((band + 0.5) / BANDS)
const xOf = band => (band + 0.5) / BANDS * W
const range = () => RANGES[Math.round(jig.params.range)] ?? 90
const yOf = db => H * Math.min(1, Math.max(0, -db / range()))
const noteOf = hz => {
  const midi = Math.round(69 + 12 * Math.log2(hz / 440))
  return `${NOTES[((midi % 12) + 12) % 12]}${Math.floor(midi / 12) - 1}`
}

const peaks = new Float32Array(BANDS).fill(-Infinity)
let band = 64
let heard = false

const grid = jig.svg('g', { 'aria-hidden': 'true' })
const fill = jig.svg('path', { fill: '#33465f', 'aria-hidden': 'true' })
const overlay = jig.svg('path', { fill: 'none', stroke: '#e0a458', 'stroke-width': 1.5, 'aria-hidden': 'true' })
const hold = jig.svg('path', { fill: 'none', stroke: '#9fb6d6', 'stroke-width': 1, 'stroke-dasharray': '2 3', 'aria-hidden': 'true' })
const cursor = jig.svg('line', { y1: 0, y2: H, stroke: '#e6e8eb', 'stroke-width': 1, 'aria-hidden': 'true' })
const detail = jig.el('p', { id: 'detail' })
const move = to => { band = Math.min(BANDS - 1, Math.max(0, to)); draw() }
const graph = jig.svg('svg', {
  viewBox: `0 0 ${W} ${H}`, tabindex: 0, role: 'application', 'aria-roledescription': 'spectrum',
  'aria-label': 'Spectrum. Left and right arrows move along the frequencies; Home and End go to the ends.',
  style: 'touch-action:none',
  onpointermove: event => {
    const box = graph.getBoundingClientRect()
    move(Math.floor((event.clientX - box.left) / box.width * BANDS))
  },
  onkeydown: event => {
    const steps = { ArrowLeft: -1, ArrowRight: 1, PageDown: -8, PageUp: 8 }
    if (event.key === 'Home') move(0)
    else if (event.key === 'End') move(BANDS - 1)
    else if (event.key in steps) move(band + steps[event.key])
    else return
    event.preventDefault()
  }
}, grid, fill, hold, overlay, cursor)
jig.$('view').append(graph, detail, jig.el('button', {
  type: 'button', onclick: () => { peaks.fill(-Infinity); draw() }
}, 'Clear peaks'))

function drawGrid () {
  grid.replaceChildren()
  for (const hz of [50, 100, 200, 500, 1000, 2000, 5000, 10000]) {
    const x = W * Math.log10(hz / 20) / 3
    grid.append(jig.svg('line', { class: 'gridline', x1: x, x2: x, y1: 0, y2: H }),
      jig.svg('text', { x: x + 3, y: H - 4 }, hz >= 1000 ? `${hz / 1000}k` : String(hz)))
  }
  for (let db = 0; db > -range(); db -= 20) {
    grid.append(jig.svg('line', { class: 'gridline', x1: 0, x2: W, y1: yOf(db), y2: yOf(db) }),
      jig.svg('text', { x: 3, y: yOf(db) + 12 }, jig.minus(`${db}`)))
  }
}

const level = (name, i) => {
  const v = jig.reading(`${name}${i}`)
  return Number.isFinite(v) ? v : -Infinity
}

function draw () {
  drawGrid()
  let main = `M0,${H}`
  let key = ''
  let top = ''
  let any = false
  for (let i = 0; i < BANDS; i++) {
    const m = level('main', i)
    const k = level('key', i)
    peaks[i] = Math.max(peaks[i], m)
    main += `L${xOf(i).toFixed(1)},${yOf(m).toFixed(1)}`
    if (k > -119) { key += `${key ? 'L' : 'M'}${xOf(i).toFixed(1)},${yOf(k).toFixed(1)}`; any = true }
    top += `${i ? 'L' : 'M'}${xOf(i).toFixed(1)},${yOf(peaks[i]).toFixed(1)}`
  }
  fill.setAttribute('d', `${main}L${W},${H}Z`)
  overlay.setAttribute('d', key)
  hold.setAttribute('d', jig.params.peak_hold >= 0.5 ? top : '')
  cursor.setAttribute('x1', xOf(band).toFixed(1))
  cursor.setAttribute('x2', xOf(band).toFixed(1))
  const hz = hzOf(band)
  const parts = [`${jig.hz(hz)}, ${noteOf(hz)}`, `signal ${jig.fixed(level('main', band), 'dB')}`]
  if (any) parts.push(`sidechain ${jig.fixed(level('key', band), 'dB')}`)
  if (jig.params.peak_hold >= 0.5) parts.push(`peak ${jig.fixed(peaks[band], 'dB')}`)
  detail.textContent = parts.join(', ')
  heard = true
}

jig.onParam.push(() => { if (heard) draw() })
jig.onReadings.push(draw)
