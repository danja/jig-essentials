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
const LOWEST_DB = -80
const METER_RANGE_DB = 24

const p = (b, key) => jig.params[`b${b}_${key}`]

// The curve and its caps live in ui/curves.js with the other mirrored maths.
const gainAt = (b, level) => jig.curves.gainAt(b, level, p)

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
    const card = jig.el('article', { class: 'band' },
      jig.el('h2', {}, `Band ${b}`),
      jig.el('p', { class: 'range' }, `${jig.hz(bounds[b - 1])} to ${jig.hz(bounds[b])}`))
    const curve = jig.components.transferCurve({
      into: card,
      lowest: LOWEST_DB,
      gainAt: level => gainAt(b, level),
      describe: () => `Band ${b} curve: ${describe(b)}`,
      level: () => jig.reading(`b${b}_level`)
    })
    const cut = jig.el('i', { class: 'cut' })
    const lift = jig.el('i', { class: 'lift' })
    const list = jig.el('dl')
    const gain = figure(list, 'Gain')
    const level = figure(list, 'Level')
    card.append(jig.el('div', { class: 'movement', 'aria-hidden': 'true' }, cut, lift), list)
    bandsBox.append(card)
    cards.push({ b, curve, cut, lift, gain, level })
  }
}

jig.onParam.push(symbol => {
  if (symbol === null || symbol === 'bands' || symbol.startsWith('crossover_')) build()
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
  }
  const peak = x => x > 0 ? jig.fixed(jig.db(x), 'dBFS') : 'silent'
  inputPeak.textContent = peak(jig.reading('input_peak'))
  outputPeak.textContent = peak(jig.reading('output_peak'))
  keyedBy.textContent = jig.reading('sidechain') > 0.5 ? 'the sidechain input' : 'the main input'
})
