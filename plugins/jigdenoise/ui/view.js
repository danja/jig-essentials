// plugins/jigdenoise/ui/view.js
//
// The input's spectrum as a shape, the noise it is being compared with as a
// line under it, and the reduction shaded between the input and what is left
// of it. Pointing at the graph, or moving along it with the arrow keys, reads
// the figures out as text; so does the learning progress.
const W = 640
const H = 280
const BANDS = 64
const TOP = 0
const RANGE = 90
const hzOf = band => 20 * 1000 ** ((band + 0.5) / BANDS)
const xOf = band => (band + 0.5) / BANDS * W
const yOf = db => H * Math.min(1, Math.max(0, (TOP - db) / RANGE))
let band = 32

const grid = jig.svg('g', { 'aria-hidden': 'true' })
for (const hz of [50, 100, 200, 500, 1000, 2000, 5000, 10000]) {
  const x = W * Math.log10(hz / 20) / 3
  grid.append(jig.svg('line', { class: 'gridline', x1: x, x2: x, y1: 0, y2: H }),
    jig.svg('text', { x: x + 3, y: H - 4 }, hz >= 1000 ? `${hz / 1000}k` : String(hz)))
}
for (let db = 0; db > -RANGE; db -= 20) {
  grid.append(jig.svg('line', { class: 'gridline', x1: 0, x2: W, y1: yOf(db), y2: yOf(db) }),
    jig.svg('text', { x: 3, y: yOf(db) + 12 }, jig.minus(`${db}`)))
}
const input = jig.svg('path', { fill: '#33465f', 'aria-hidden': 'true' })
const shade = jig.svg('path', { fill: '#7a4f1f', opacity: 0.8, 'aria-hidden': 'true' })
const noise = jig.svg('path', { fill: 'none', stroke: '#e0a458', 'stroke-width': 1.5, 'aria-hidden': 'true' })
const cursor = jig.svg('line', { y1: 0, y2: H, stroke: '#e6e8eb', 'stroke-width': 1, 'aria-hidden': 'true' })
const detail = jig.el('p', { id: 'detail' })
const progress = jig.el('p', { id: 'progress', class: 'hint' })
const move = to => { band = Math.min(BANDS - 1, Math.max(0, to)); draw() }
const graph = jig.svg('svg', {
  viewBox: `0 0 ${W} ${H}`, tabindex: 0, role: 'application', 'aria-roledescription': 'spectrum',
  'aria-label': 'Spectrum with the noise profile and the reduction. Left and right arrows move along the frequencies.',
  style: 'touch-action:none',
  onpointermove: event => { const box = graph.getBoundingClientRect(); move(Math.floor((event.clientX - box.left) / box.width * BANDS)) },
  onkeydown: event => {
    const steps = { ArrowLeft: -1, ArrowRight: 1, PageDown: -8, PageUp: 8 }
    if (event.key === 'Home') move(0)
    else if (event.key === 'End') move(BANDS - 1)
    else if (event.key in steps) move(band + steps[event.key])
    else return
    event.preventDefault()
  }
}, grid, input, shade, noise, cursor)
jig.$('view').append(graph, detail, progress)

const level = (name, i) => {
  const v = jig.reading(`${name}${i}`)
  return Number.isFinite(v) ? v : -Infinity
}

function draw () {
  let shape = `M0,${H}`
  let line = ''
  let top = ''
  let bottom = ''
  for (let i = 0; i < BANDS; i++) {
    const heard = level('in', i)
    const gain = level('gain', i)
    shape += `L${xOf(i).toFixed(1)},${yOf(heard).toFixed(1)}`
    line += `${i ? 'L' : 'M'}${xOf(i).toFixed(1)},${yOf(level('noise', i)).toFixed(1)}`
    top += `${i ? 'L' : 'M'}${xOf(i).toFixed(1)},${yOf(heard).toFixed(1)}`
    bottom = `L${xOf(i).toFixed(1)},${yOf(heard + gain).toFixed(1)}${bottom}`
  }
  input.setAttribute('d', `${shape}L${W},${H}Z`)
  noise.setAttribute('d', line)
  shade.setAttribute('d', `${top}${bottom}Z`)
  cursor.setAttribute('x1', xOf(band).toFixed(1))
  cursor.setAttribute('x2', xOf(band).toFixed(1))
  detail.textContent = `${jig.hz(hzOf(band))}: signal ${jig.fixed(level('in', band), 'dB')}, noise ${jig.fixed(level('noise', band), 'dB')}, reduction ${jig.fixed(-level('gain', band), 'dB')}`
  const learning = jig.reading('learning')
  progress.textContent = learning > 0 ? `Learning the noise: ${Math.round(learning * 100)} percent` : ''
}

jig.onParam.push(draw)
jig.onReadings.push(draw)
