// plugins/jigsampler/ui/view.js
//
// The first sample as a waveform of 128 peaks, with points for the play range
// and the loop (Keys) or the slice marks (Chop); which notes each sample
// plays; and the settings. The files are chosen in the host's panel.
const W = 640
const H = 160
const BANDS = 128
const SLICES = 64
const ZONES = 8
const FIRST = 48
const { params } = jig
const view = jig.$('view')
const controls = jig.components.controls
const chop = () => params.mode >= 0.5
const looping = () => !chop() && params.loop >= 0.5

const wave = jig.svg('path', { fill: '#33465f', 'aria-hidden': 'true' })
const range = jig.svg('rect', { y: 0, height: H, fill: '#4f79b8', opacity: 0.18, 'aria-hidden': 'true' })
const marks = jig.svg('g', { 'aria-hidden': 'true' })
const svg = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, role: 'group', 'aria-label': 'First sample' }, range, wave, marks)
const detail = jig.el('p')
view.append(svg, detail)

const seconds = share => {
  const length = jig.reading('length')
  return length > 0 ? `, ${(share / 100 * length).toFixed(3)} seconds` : ''
}
/** A point at a port that is a percentage of the sample. Loop points sit low, so the two pairs do not cover each other. */
const point = (symbol, text, name, y) => jig.components.handle({
  graph: { svg, w: W, h: H, append: (...nodes) => svg.append(...nodes) },
  text,
  symbols: () => [symbol],
  label: () => `${name} ${params[symbol].toFixed(1)}%${seconds(params[symbol])}. Left and right move it.`,
  // Whole at either end, where half of it would be outside the picture.
  at: () => [Math.max(15, Math.min(W - 15, params[symbol] / 100 * W)), y],
  move: px => jig.set(symbol, Math.max(0, Math.min(100, px / W * 100))),
  horizontal: fine => jig.set(symbol, params[symbol] + fine * 0.5)
})
const points = [point('start', 'S', 'Start', 18), point('end', 'E', 'End', 18)]
const loops = [point('loop_start', 'A', 'Loop start', H - 18), point('loop_end', 'B', 'Loop end', H - 18)]
view.append(jig.el('p', { class: 'hint' }, 'S and E are where playing starts and ends; A and B are the loop. Drag them, or focus one and use the arrow keys.'))

view.append(jig.el('h2', {}, 'Samples'))
const map = jig.el('ul', { class: 'zones' })
const none = jig.el('p', { class: 'hint' }, 'Load up to eight in the host\'s panel: sample, sample2 and so on. Each plays the notes nearest its root.')
view.append(map, none)

/** The loaded samples a key can reach, as in nearest() in src/lib.rs: of two as near, the higher root. */
function zones () {
  const loaded = []
  for (let z = 1; z <= ZONES; z++) {
    const root = Math.round(params[z === 1 ? 'root' : `root${z}`])
    const length = jig.reading(z === 1 ? 'length' : `length${z}`)
    if (length > 0) loaded.push({ z, root, length, low: null, high: null })
  }
  for (let note = 0; note < 128; note++) {
    let best = null
    for (const zone of loaded) {
      if (zone.root < 0) continue
      const [far, least] = [zone, best].map(b => b ? Math.abs(note - b.root) : Infinity)
      if (far < least || (far === least && zone.root > best.root)) best = zone
    }
    if (best) { best.low ??= note; best.high = note }
  }
  return loaded
}

const rootRows = controls('Roots', ['root', ...Array.from({ length: ZONES - 1 }, (_, i) => `root${i + 2}`)].map(symbol => ({ symbol, step: 1 })))
controls('Playing', ['mode', 'loop', 'loop_xfade', 'attack', 'release', 'velocity', { symbol: 'voices', step: 1 }, 'output'])
controls('Slices, in Chop', ['slice_mode', 'slice_sensitivity', 'slice_grid'])

function draw () {
  let top = `M0,${H / 2}`
  let bottom = ''
  for (let i = 0; i < BANDS; i++) {
    const p = Math.min(1, jig.reading(`wave${i}`) || 0)
    const x = (i + 0.5) / BANDS * W
    top += `L${x.toFixed(1)},${(H / 2 - p * H / 2).toFixed(1)}`
    bottom = `L${x.toFixed(1)},${(H / 2 + p * H / 2).toFixed(1)}${bottom}`
  }
  wave.setAttribute('d', `${top}L${W},${H / 2}${bottom}Z`)
  const [a, b] = [params.start / 100, params.end / 100]
  range.setAttribute('x', (a * W).toFixed(1))
  range.setAttribute('width', (Math.max(0, b - a) * W).toFixed(1))
  marks.replaceChildren()
  const line = x => marks.append(jig.svg('line', { class: 'gridline', x1: x, x2: x, y1: 0, y2: H }))
  const length = jig.reading('length')
  const count = Math.round(jig.reading('slices')) || 0
  let text = 'No sample yet'
  if (length > 0) {
    text = `${length.toFixed(2)} seconds`
    if (chop()) {
      for (let k = 0; k < Math.min(count, SLICES); k++) {
        const x = jig.reading(`slice${k}`) * W
        line(x)
        marks.append(jig.svg('text', { x: x + 2, y: H - 4 }, jig.note(FIRST + k)))
      }
      text += `, ${count} slices from ${jig.note(FIRST)}${count ? ` to ${jig.note(FIRST + count - 1)}` : ''}`
    } else if (looping()) {
      const [la, lb] = [jig.reading('loop_a'), jig.reading('loop_b')]
      line(la * W)
      line(lb * W)
      text += `, looping from ${(la * length).toFixed(3)} to ${(lb * length).toFixed(3)} seconds`
    }
    const voices = Math.round(jig.reading('voices'))
    text += `, ${voices} ${voices === 1 ? 'voice' : 'voices'} playing`
  }
  detail.textContent = text
  for (const h of loops) h.node.setAttribute('display', looping() ? 'inline' : 'none')
  for (const h of [...points, ...loops]) h.draw()
  drawZones()
}

let said = null
function drawZones () {
  const list = zones()
  const lines = list.map(({ z, root, length, low, high }) => {
    const where = chop() ? (z === 1 ? 'sliced' : 'not used in Chop')
      : low === null ? 'left out' : `plays ${jig.note(low)} to ${jig.note(high)}, recorded at ${jig.note(root)}`
    return `Sample ${z}: ${where} (${length.toFixed(2)} s)`
  })
  const text = lines.join('\n')
  if (text === said) return
  said = text
  map.replaceChildren(...lines.map(line => jig.el('li', {}, line)))
  // A root with no sample has nothing to do, so only the loaded ones are here; all are in the host's panel.
  rootRows.rows.forEach((row, i) => { row.row.hidden = !list.some(l => l.z === i + 1) })
}

jig.onParam.push(draw)
jig.onReadings.push(draw)
draw()
