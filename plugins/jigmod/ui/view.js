// plugins/jigmod/ui/view.js
//
// JigMod's LFO: one cycle of its shape, the right side's copy offset by
// Spread, and a playhead on each at the phase the module reads out. Display
// only: every control is a port in the host's panel (contract 9.2). A
// sentence gives the shape, rate and spread in words, and the figures below
// give the cycle position and value as text, so nothing is carried by the
// moving dots alone.

const W = 480
const H = 160
const PAD = 10
const STEPS = 240
// What the LFO moves, mode by mode, for the sentence.
const MOVES = ['the delay of each voice', 'the delay', 'the notches', 'the volume', 'the pan']
const AUTO_PAN = 4

const toX = phase => PAD + phase * (W - 2 * PAD)
const toY = v => H / 2 - v * (H / 2 - PAD)
const label = (symbol, value) => jig.ports.find(p => p.symbol === symbol)?.scalePoints?.find(s => s.value === Math.round(value))?.label

const left = jig.svg('path', { class: 'curve' })
const right = jig.svg('path', { class: 'right' })
const heads = [jig.svg('circle', { class: 'dot', r: 4, cx: -10, cy: -10 }), jig.svg('circle', { class: 'dot right-dot', r: 4, cx: -10, cy: -10 })]
const svg = jig.svg('svg', { class: 'lfo', viewBox: `0 0 ${W} ${H}`, 'aria-hidden': 'true' },
  jig.svg('line', { class: 'gridline', x1: PAD, x2: W - PAD, y1: H / 2, y2: H / 2 }),
  jig.svg('line', { class: 'gridline', x1: toX(0.5), x2: toX(0.5), y1: PAD, y2: H - PAD }),
  right, left, ...heads)
const summary = jig.el('p', { class: 'hint' })
jig.$('view').append(svg, summary)
const figures = jig.components.figures(['Cycle', 'Value'])

const random = () => jig.curves.LFO_SHAPES[Math.round(jig.params.shape)] === 'random'
const spread = () => jig.params.spread / 360
// Auto-pan does not use Spread, and at 0 the two sides are the same curve.
const twoSides = () => Math.round(jig.params.mode) !== AUTO_PAN && jig.params.spread >= 0.5 && !random()

function trace (offset) {
  let d = ''
  for (let i = 0; i <= STEPS; i++) {
    const phase = i / STEPS
    d += `${i === 0 ? 'M' : 'L'}${toX(phase).toFixed(1)},${toY(jig.curves.lfoValue(jig.params.shape, phase + offset)).toFixed(1)}`
  }
  return d
}

function rate () {
  return jig.params.sync >= 0.5 ? `one cycle every ${label('rate_beats', jig.params.rate_beats)}, locked to the beat` : `${jig.params.rate_hz.toFixed(2)} Hz`
}

function describe () {
  const shape = label('shape', jig.params.shape) ?? 'LFO'
  const parts = [`${shape} LFO at ${rate()}, moving ${MOVES[Math.round(jig.params.mode)] ?? 'the effect'} by ${Math.round(jig.params.depth)}%`]
  if (random()) parts.push('a new random level each cycle, drawn as the level it holds now')
  else if (twoSides()) parts.push(`the right side runs ${Math.round(jig.params.spread)}° ahead of the left (solid line left, dashed right)`)
  return `${parts.join('; ')}.`
}

function draw () {
  if (random()) {
    left.setAttribute('d', '')
  } else {
    left.setAttribute('d', trace(0))
  }
  right.setAttribute('d', twoSides() ? trace(spread()) : '')
  summary.textContent = describe()
  drawHeads()
}

function drawHeads () {
  const phase = jig.reading('phase')
  const value = jig.reading('position')
  const known = Number.isFinite(phase) && Number.isFinite(value)
  figures.show('Cycle', known ? `${Math.round(phase * 100)}% through` : '—')
  figures.show('Value', known ? jig.minus(value.toFixed(2)) : '—')
  if (random()) {
    // The level held this cycle is all there is to draw.
    left.setAttribute('d', known ? `M${toX(0)},${toY(value).toFixed(1)}L${toX(1)},${toY(value).toFixed(1)}` : '')
  }
  const show = known && !jig.reducedMotion()
  heads[0].setAttribute('cx', show ? toX(phase).toFixed(1) : '-10')
  heads[0].setAttribute('cy', show ? toY(value).toFixed(1) : '-10')
  const both = show && twoSides()
  const ahead = phase + spread()
  heads[1].setAttribute('cx', both ? toX(ahead - Math.floor(ahead)).toFixed(1) : '-10')
  heads[1].setAttribute('cy', both ? toY(jig.curves.lfoValue(jig.params.shape, ahead)).toFixed(1) : '-10')
}

jig.onParam.push(draw)
jig.onReadings.push(drawHeads)
jig.onReducedMotion(drawHeads)
draw()
