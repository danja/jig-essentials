// plugins/jigverb/ui/view.js
//
// JigVerb's decay time against frequency, drawn from Character, Size, Decay
// and Damping by ui/curves.js: how long the tail takes to fall by 60 dB. The
// shaded ends are outside the Low cut and High cut, where the reverb is
// turned down. Display only: every control is a port in the host's panel
// (contract 9.2). A table below gives the same times as text.

const STEPS = 120
// The time axis, logarithmic like the Decay port.
const LONGEST = 60
const SHORTEST = 0.05
const TIMES = [0.1, 0.3, 1, 3, 10, 30]
const BANDS = [125, 1000, 4000, 10000]
const DEFAULT_RATE = 48000

const seconds = s => `${s.toFixed(s < 1 ? 2 : 1)} s`
const graph = jig.components.freqGraph({ label: 'Decay time by frequency', h: 200, dbTicks: [] })
const { x, hzAt, w, h } = graph
const y = s => h * Math.log(LONGEST / Math.max(SHORTEST, Math.min(LONGEST, s))) / Math.log(LONGEST / SHORTEST)
const shades = [0, 1].map(() => jig.svg('rect', { class: 'cut-off', y: 0, height: h, x: 0, width: 0 }))
// Under the labels, which stay readable.
graph.append(...shades)
for (const s of TIMES) {
  graph.append(jig.svg('line', { class: 'gridline', x1: 0, x2: w, y1: y(s), y2: y(s) }),
    jig.svg('text', { x: 3, y: y(s) - 3 }, `${s} s`))
}
const path = jig.svg('path', { class: 'curve' })
graph.append(path)
const summary = jig.el('p', { class: 'hint' })
jig.$('view').append(summary)
const figures = jig.components.figures(BANDS.map(jig.hz))
jig.meters([{ label: 'Reverb level', reading: 'level', kind: 'level' }])

const label = symbol => jig.ports.find(p => p.symbol === symbol)?.scalePoints
  ?.find(s => s.value === Math.round(jig.params[symbol]))?.label ?? ''
// Damping is a filter at the module's rate; until it says, assume the usual one.
const rate = () => jig.reading('sample_rate') > 0 ? jig.reading('sample_rate') : DEFAULT_RATE
const at = hz => jig.curves.decayTime(hz, { ...jig.params, rate: rate() })

function draw () {
  const frozen = jig.params.freeze >= 0.5
  let d = ''
  for (let i = 0; i <= STEPS; i++) {
    const px = i / STEPS * w
    d += `${i === 0 ? 'M' : 'L'}${px.toFixed(1)},${(frozen ? 0 : y(at(hzAt(px)))).toFixed(1)}`
  }
  path.setAttribute('d', d)
  // A cut at the end of its range is off.
  const low = jig.params.low_cut > 20 ? x(jig.params.low_cut) : 0
  const high = jig.params.high_cut < 20000 ? x(jig.params.high_cut) : w
  shades[0].setAttribute('width', low.toFixed(1))
  shades[1].setAttribute('x', high.toFixed(1))
  shades[1].setAttribute('width', (w - high).toFixed(1))
  for (const hz of BANDS) figures.show(jig.hz(hz), frozen ? 'held' : seconds(at(hz)))
  const parts = frozen
    ? ['Frozen: the tail is held and takes no new input']
    : [`${label('character')} tail: ${seconds(at(1000))} to fall by 60 dB at 1 kHz, ${seconds(at(10000))} at 10 kHz`]
  if (!frozen && jig.params.shimmer > 0) parts.push('Shimmer makes it longer than drawn')
  if (low > 0 || high < w) {
    parts.push(`heard ${[low > 0 ? `above ${jig.hz(jig.params.low_cut)}` : '', high < w ? `below ${jig.hz(jig.params.high_cut)}` : ''].filter(Boolean).join(' and ')}`)
  }
  summary.textContent = `${parts.join('; ')}.`
}

let drawnRate = rate()
jig.onParam.push(draw)
jig.onReadings.push(() => {
  if (rate() === drawnRate) return
  drawnRate = rate()
  draw()
})
draw()
