// plugins/jigcomp/ui/view.js
//
// JigComp's transfer curves and meters. Display only: every control is a
// port, and the host's generated panel draws those, a section per band
// (contract section 9.2: an editor is never the only way to a port). Each
// band shows its static curve, drawn from the parameters, with a dot at the
// band's live level, and how far its gain moved in the last interval.
//
// Every figure is text first. Each curve has a text equivalent in its title;
// the movement bar is decoration.

const BAND_COUNT = 4
// The band parameters the curve is drawn from.
const BAND_KEYS = ['threshold', 'ratio', 'knee', 'makeup', 'lower_mode', 'lower_threshold', 'lower_ratio']
// Mirrors jig-dsp dynamics.rs: the caps on the lower stage.
const MAX_BOOST_DB = 24
const MAX_CUT_DB = -80
const LOWEST_DB = -80
const METER_RANGE_DB = 24

const p = (b, key) => jig.params[`b${b}_${key}`]

/** The band's static curve, as jig-dsp GainComputer::gain computes it. */
function gainAt (b, level) {
  const x = Math.max(level, -120)
  const slope = 1 / Math.max(p(b, 'ratio'), 1) - 1
  const over = x - p(b, 'threshold')
  const knee = p(b, 'knee')
  const half = knee / 2
  let gain = 0
  if (knee > 0 && over > -half && over < half) gain = slope * (over + half) ** 2 / (2 * knee)
  else if (over >= half) gain = slope * over
  const under = p(b, 'lower_threshold') - x
  if (under > 0) {
    const r = Math.max(p(b, 'lower_ratio'), 1)
    const mode = Math.round(p(b, 'lower_mode'))
    if (mode === 1) gain += Math.max(-under * (r - 1), MAX_CUT_DB)
    if (mode === 2) gain += Math.min(under * (1 - 1 / r), MAX_BOOST_DB)
  }
  return gain + p(b, 'makeup')
}

function edges () {
  const n = Math.round(jig.params.bands)
  const cuts = [jig.params.crossover_low, jig.params.crossover_mid, jig.params.crossover_high].slice(0, n - 1)
  return [20, ...cuts, 20000]
}

function describe (b) {
  const parts = [p(b, 'ratio') <= 1.001
    ? 'no compression'
    : `above ${jig.fixed(p(b, 'threshold'), 'dB')}, ${p(b, 'ratio').toFixed(1)} to 1${p(b, 'knee') > 0 ? `, ${p(b, 'knee').toFixed(0)} dB knee` : ''}`]
  const mode = Math.round(p(b, 'lower_mode'))
  if (mode > 0) parts.push(`below ${jig.fixed(p(b, 'lower_threshold'), 'dB')}, ${mode === 1 ? 'expands' : 'lifts'} ${p(b, 'lower_ratio').toFixed(1)} to 1`)
  if (Math.abs(p(b, 'makeup')) > 0.05) parts.push(`makeup ${jig.fixed(p(b, 'makeup'), 'dB')}`)
  return parts.join('; ')
}

// Curve coordinates: input level across, output level up, both -80 to 0 dB.
const SIZE = 120
const toX = level => (level - LOWEST_DB) / -LOWEST_DB * SIZE
const toY = level => SIZE - Math.max(0, Math.min(SIZE, (level - LOWEST_DB) / -LOWEST_DB * SIZE))

const bandsBox = jig.el('div', { class: 'bands' })
const overall = jig.el('dl', { class: 'overall' })
const figure = (list, term) => {
  const value = jig.el('dd', {}, '—')
  list.append(jig.el('dt', {}, term), value)
  return value
}
const inputPeak = figure(overall, 'Input peak')
const outputPeak = figure(overall, 'Output peak')
const keyedBy = figure(overall, 'Keyed by')
jig.$('view').append(bandsBox, overall)

let cards = []

function build () {
  bandsBox.textContent = ''
  const bounds = edges()
  cards = []
  for (let b = 1; b <= Math.round(jig.params.bands); b++) {
    const title = jig.svg('title')
    const path = jig.svg('path', { class: 'curve' })
    const dot = jig.svg('circle', { class: 'dot', r: 3, cx: -10, cy: -10 })
    const cut = jig.el('i', { class: 'cut' })
    const lift = jig.el('i', { class: 'lift' })
    const list = jig.el('dl')
    const gain = figure(list, 'Gain')
    const level = figure(list, 'Level')
    bandsBox.append(jig.el('article', { class: 'band' },
      jig.el('h2', {}, `Band ${b}`),
      jig.el('p', { class: 'range' }, `${jig.hz(bounds[b - 1])} to ${jig.hz(bounds[b])}`),
      jig.svg('svg', { viewBox: `0 0 ${SIZE} ${SIZE}`, role: 'img' }, title,
        jig.svg('line', { class: 'axis', x1: 0, y1: SIZE, x2: SIZE, y2: SIZE }),
        jig.svg('line', { class: 'axis', x1: 0, y1: 0, x2: 0, y2: SIZE }),
        jig.svg('line', { class: 'unity', x1: 0, y1: SIZE, x2: SIZE, y2: 0 }),
        path, dot),
      jig.el('div', { class: 'movement', 'aria-hidden': 'true' }, cut, lift),
      list))
    cards.push({ b, title, path, dot, cut, lift, gain, level })
  }
  for (const card of cards) drawCurve(card)
}

function drawCurve ({ b, title, path }) {
  let d = ''
  for (let i = 0; i <= SIZE; i += 2) {
    const level = LOWEST_DB + i / SIZE * -LOWEST_DB
    d += `${i === 0 ? 'M' : 'L'}${toX(level).toFixed(1)},${toY(level + gainAt(b, level)).toFixed(1)}`
  }
  path.setAttribute('d', d)
  title.textContent = `Band ${b} curve: ${describe(b)}`
}

jig.onParam.push(symbol => {
  if (symbol === null || symbol === 'bands' || symbol.startsWith('crossover_')) return build()
  const match = /^b(\d)_/.exec(symbol)
  const card = match && cards[Number(match[1]) - 1]
  if (card) drawCurve(card)
})

jig.onReadings.push(() => {
  const share = x => `${(Math.min(1, Math.abs(x) / METER_RANGE_DB) * 50).toFixed(1)}%`
  for (const card of cards) {
    const { b } = card
    const least = jig.reading(`b${b}_least_gain`)
    const most = jig.reading(`b${b}_most_gain`)
    // The larger movement of the interval, cut or lift, is what is shown.
    const gain = Math.abs(least) >= Math.abs(most) ? least : most
    card.gain.textContent = Math.abs(gain) < 0.05 ? 'none' : jig.fixed(gain, 'dB')
    card.cut.style.width = least < 0 ? share(least) : '0%'
    card.lift.style.width = most > 0 ? share(most) : '0%'
    const level = jig.reading(`b${b}_level`)
    card.level.textContent = level <= -119 ? 'silent' : jig.fixed(level, 'dB')
    if (level > LOWEST_DB) {
      card.dot.setAttribute('cx', toX(Math.min(level, 0)).toFixed(1))
      card.dot.setAttribute('cy', toY(level + gainAt(b, level)).toFixed(1))
    } else {
      card.dot.setAttribute('cx', '-10')
    }
  }
  const peak = x => x > 0 ? jig.fixed(jig.db(x), 'dBFS') : 'silent'
  inputPeak.textContent = peak(jig.reading('input_peak'))
  outputPeak.textContent = peak(jig.reading('output_peak'))
  keyedBy.textContent = jig.reading('sidechain') > 0.5 ? 'the sidechain input' : 'the main input'
})
