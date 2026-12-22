// plugins/jigdistort/ui/view.js
//
// JigDistort's transfer curve: input sample against shaper output, drawn
// from Mode, Drive, Bias and Bits, with the live input peak marked on it.
// Display only: every control is a port in the host's panel (contract 9.2).
//
// The curve is scaled to fill the height, because auto-gain, not the curve,
// sets the output level; what the plot shows is the shape. Its text
// equivalent is the SVG's title, and the meters below carry the numbers.

const SIZE = 240
const HALF = SIZE / 2
const MODE_WORDS = [
  'smooth, symmetrical saturation',
  'saturation that is softer on the negative half',
  'a gentle cubic clip that flattens past full drive',
  'linear to half scale, then a soft knee',
  'hard, nearly square clipping',
  'a fold that turns peaks back on themselves',
  'steps of bit reduction'
]

const params = () => ({
  mode: Math.round(jig.params.mode),
  drive: 10 ** (jig.params.drive / 20),
  bias: jig.params.bias / 100,
  bits: jig.params.bits
})

const toX = x => HALF + Math.max(-1, Math.min(1, x)) * HALF
const toY = y => HALF - Math.max(-1, Math.min(1, y)) * HALF

const title = jig.svg('title')
const path = jig.svg('path', { class: 'curve' })
const marks = [1, -1].map(() => jig.svg('line', { class: 'peak', y1: 0, y2: SIZE, x1: -10, x2: -10 }))
const dot = jig.svg('circle', { class: 'dot', r: 4, cx: -10, cy: -10 })
const svg = jig.svg('svg', { class: 'shaper', viewBox: `0 0 ${SIZE} ${SIZE}`, role: 'img' }, title,
  jig.svg('line', { class: 'axis', x1: 0, y1: HALF, x2: SIZE, y2: HALF }),
  jig.svg('line', { class: 'axis', x1: HALF, y1: 0, x2: HALF, y2: SIZE }),
  jig.svg('line', { class: 'unity', x1: 0, y1: SIZE, x2: SIZE, y2: 0 }),
  ...marks, path, dot)
jig.$('view').append(svg)
jig.meters([
  { label: 'Input peak', reading: 'input_peak', kind: 'level' },
  { label: 'Auto-gain', reading: 'gain', kind: 'text', unit: 'dB', digits: 1 }
])

// The scale that makes the curve fill the height, from the last draw.
let scale = 1

function describe () {
  const p = params()
  const label = jig.ports.find(port => port.symbol === 'mode')?.scalePoints?.find(s => s.value === p.mode)?.label
  const parts = [`${label ?? `Mode ${p.mode}`} curve, ${MODE_WORDS[p.mode] ?? 'a curve'}`,
    `drive ${jig.fixed(jig.params.drive, 'dB')}`]
  if (p.mode === 6) parts.push(`${Math.round(p.bits)} bits`)
  else if (Math.abs(jig.params.bias) >= 0.5) parts.push(`bias ${jig.fixed(jig.params.bias, '%', 0)}, so the halves differ`)
  const peak = jig.reading('input_peak')
  if (peak > 0) parts.push(`input peaking at ${jig.fixed(jig.db(peak), 'dBFS')}`)
  return parts.join('; ')
}

function draw () {
  const p = params()
  const at = i => jig.curves.shaper(i / HALF - 1, p)
  let most = 1e-9
  for (let i = 0; i <= SIZE; i++) most = Math.max(most, Math.abs(at(i)))
  scale = 1 / most
  let d = ''
  for (let i = 0; i <= SIZE; i++) d += `${i === 0 ? 'M' : 'L'}${i},${toY(at(i) * scale).toFixed(1)}`
  path.setAttribute('d', d)
  title.textContent = describe()
  drawPeak()
}

function drawPeak () {
  const peak = jig.reading('input_peak')
  if (!(peak > 0)) {
    for (const m of marks) m.setAttribute('x1', '-10'), m.setAttribute('x2', '-10')
    dot.setAttribute('cx', '-10')
    return
  }
  const x = Math.min(peak, 1)
  marks.forEach((m, k) => {
    const at = toX(k === 0 ? x : -x).toFixed(1)
    m.setAttribute('x1', at)
    m.setAttribute('x2', at)
  })
  dot.setAttribute('cx', toX(x).toFixed(1))
  dot.setAttribute('cy', toY(jig.curves.shaper(x, params()) * scale).toFixed(1))
}

jig.onParam.push(draw)
jig.onReadings.push(() => {
  drawPeak()
  title.textContent = describe()
})
draw()
