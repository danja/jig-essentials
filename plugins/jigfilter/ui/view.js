// plugins/jigfilter/ui/view.js
//
// JigFilter's response curve, drawn from Model, Type, Slope, Cutoff and
// Resonance by ui/curves.js, with one handle: across for Cutoff, up for
// Resonance. While the envelope or LFO moves the cutoff, a dashed curve
// follows where it is now. Every control is also in the host's panel
// (contract 9.2); the curve has a sentence beside it as its text equivalent.

const RANGE_DB = 30
const STEPS = 240
const graph = jig.components.freqGraph({ label: 'Filter response', range: RANGE_DB, dbTicks: [-24, -12, 0, 12, 24] })
const { x, y, hzAt, h } = graph
const clampY = py => Math.max(0, Math.min(h, py))

const settings = (cutoff = jig.params.cutoff) => ({
  model: jig.params.model, type: jig.params.type, slope: jig.params.slope, cutoff, resonance: jig.params.resonance
})
const label = (symbol, value) => jig.ports.find(p => p.symbol === symbol)?.scalePoints?.find(s => s.value === Math.round(value))?.label

const live = jig.svg('path', { class: 'live', 'aria-hidden': 'true' })
const path = jig.svg('path', { class: 'curve', 'aria-hidden': 'true' })
const marker = jig.svg('line', { class: 'live', y1: 0, y2: h, x1: -10, x2: -10, 'aria-hidden': 'true' })
graph.append(live, marker, path)

function curve (cutoff) {
  const s = settings(cutoff)
  let d = ''
  for (let i = 0; i <= STEPS; i++) {
    const px = i / STEPS * graph.w
    d += `${i === 0 ? 'M' : 'L'}${px.toFixed(1)},${clampY(y(jig.curves.filterGain(hzAt(px), s))).toFixed(1)}`
  }
  return d
}

// Resonance 0 sits on the 0 dB line and 100% at the top.
const resonanceY = r => h / 2 - r / 100 * h / 2
const resonanceAt = py => Math.round(Math.max(0, Math.min(100, (h / 2 - py) / (h / 2) * 100)))

function name () {
  if (Math.round(jig.params.model) === 0) return 'Ladder low-pass, 24 dB/oct'
  return `SVF ${(label('type', jig.params.type) ?? '').toLowerCase()}, ${label('slope', jig.params.slope) ?? ''}`
}

const handle = jig.components.handle({
  graph,
  label: () => `Cutoff ${jig.hz(jig.params.cutoff)}, resonance ${Math.round(jig.params.resonance)}%. Left and right move the cutoff, up and down the resonance.`,
  at: () => [x(jig.params.cutoff), resonanceY(jig.params.resonance)],
  symbols: () => ['cutoff', 'resonance'],
  move: (px, py) => {
    jig.set('cutoff', hzAt(px))
    jig.set('resonance', resonanceAt(py))
  },
  horizontal: fine => jig.set('cutoff', jig.params.cutoff * 2 ** (fine / 12)),
  vertical: fine => jig.set('resonance', jig.params.resonance + 5 * fine)
})

const summary = jig.el('p', { class: 'hint', 'aria-live': 'polite' })
jig.$('view').append(summary)
jig.meters([{ label: 'Cutoff now', reading: 'cutoff', kind: 'text', unit: 'Hz', digits: 0 }])

/** The response in words: what it is, its gain at the cutoff and its peak. */
function describe () {
  const s = settings()
  let peak = { db: -Infinity, hz: 0 }
  for (let i = 0; i <= STEPS; i++) {
    const hz = hzAt(i / STEPS * graph.w)
    const db = jig.curves.filterGain(hz, s)
    if (db > peak.db) peak = { db, hz }
  }
  const atCutoff = jig.curves.filterGain(jig.params.cutoff, s)
  const parts = [`${name()} at ${jig.hz(jig.params.cutoff)}, resonance ${Math.round(jig.params.resonance)}%`,
    `${jig.fixed(atCutoff, 'dB')} at the cutoff`]
  if (peak.db > 0.5) parts.push(`peaking at ${jig.fixed(peak.db, 'dB')} near ${jig.hz(peak.hz)}`)
  return `${parts.join('; ')}.`
}

function draw () {
  path.setAttribute('d', curve(jig.params.cutoff))
  summary.textContent = describe()
  handle.draw()
  drawLive()
}

// Hidden when the cutoff is where it is set, and under reduced motion,
// where the Cutoff now figure carries the same information without movement.
function drawLive () {
  const now = jig.reading('cutoff')
  const moving = now > 0 && Math.abs(Math.log2(now / jig.params.cutoff)) > 1 / 48 && !jig.reducedMotion()
  live.setAttribute('d', moving ? curve(now) : '')
  const at = moving ? x(now).toFixed(1) : '-10'
  marker.setAttribute('x1', at)
  marker.setAttribute('x2', at)
}

jig.onParam.push(draw)
jig.onReadings.push(drawLive)
jig.onReducedMotion(drawLive)
draw()
