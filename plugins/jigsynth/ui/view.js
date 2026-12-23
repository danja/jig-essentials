// plugins/jigsynth/ui/view.js
//
// JigSynth in tabs that follow the signal: oscillators with their waves, the
// filter with its response, both envelopes, the LFOs, the mod matrix and the
// voices. On one page it was four times the height a host allows. Curves come
// from ui/curves.js and the shared envelope graph; the settings beside them are
// native controls, so the whole synth can be played with a keyboard.

const { params } = jig
const view = jig.$('view')
// Named in full: bin/generate.js inlines the components it finds written this way.
const controls = jig.components.controls
const adsr = jig.components.adsr
const label = symbol => jig.ports.find(p => p.symbol === symbol).scalePoints
  .find(s => s.value === Math.round(params[symbol]))?.label ?? ''

const voices = jig.el('p', { class: 'hint' }, 'No notes playing.')
view.append(voices)
jig.onReadings.push(() => {
  const n = Math.round(jig.reading('voices'))
  voices.textContent = n > 0 ? `${n} of ${Math.round(params.voices)} ${n === 1 ? 'voice' : 'voices'} sounding.` : 'No notes playing.'
})

const redraw = []
/** Two cycles of a wave, or of an LFO shape. Decoration: the select beside it names it. */
function wave (value) {
  const [w, h, STEPS] = [300, 40, 240]
  const path = jig.svg('path', { class: 'curve' })
  const picture = jig.svg('svg', { viewBox: `0 0 ${w} ${h}`, 'aria-hidden': 'true' },
    jig.svg('line', { class: 'gridline', x1: 0, x2: w, y1: h / 2, y2: h / 2 }), path)
  redraw.push(() => {
    let d = ''
    for (let i = 0; i <= STEPS; i++) d += `${i ? 'L' : 'M'}${(i / STEPS * w).toFixed(1)},${(h / 2 - value(2 * i / STEPS) * h * 0.4).toFixed(1)}`
    path.setAttribute('d', d)
  })
  return picture
}
const [oscillators, filtering, envelopes, lfos, modulation, playing] = jig.components.tabs('Sections',
  ['Oscillators', 'Filter', 'Envelopes', 'LFOs', 'Modulation', 'Voices']).panels
const pair = panel => {
  const row = jig.el('div', { class: 'pair' })
  const sides = [jig.el('div'), jig.el('div')]
  row.append(...sides)
  panel.append(row)
  return sides
}

const [one, two] = pair(oscillators)
controls('Oscillator 1', [{ symbol: 'osc1_wave', label: 'Wave' }, { symbol: 'osc1_octave', step: 1, label: 'Octave' }, { symbol: 'osc1_pw', label: 'Pulse width' }], one,
wave(p => jig.curves.oscValue(params.osc1_wave, p, params.osc1_pw / 100)))
controls('Oscillator 2', [{ symbol: 'osc2_wave', label: 'Wave' }, { symbol: 'osc2_octave', step: 1, label: 'Octave' },
  { symbol: 'osc2_detune', label: 'Detune' }, { symbol: 'osc2_level', label: 'Level' }, { symbol: 'osc2_sync', label: 'Sync to 1' }], two,
wave(p => jig.curves.oscValue(params.osc2_wave, p) * params.osc2_level / 100))
controls('Sub and noise', ['sub_level', 'noise_level'], oscillators)

const RANGE_DB = 30
const graph = jig.components.freqGraph({ label: 'Filter response', into: filtering, h: 200, range: RANGE_DB, dbTicks: [-24, -12, 0, 12, 24] })
const { x, y, hzAt, w, h } = graph
const swept = jig.svg('path', { class: 'live', 'aria-hidden': 'true' })
const response = jig.svg('path', { class: 'curve', 'aria-hidden': 'true' })
graph.append(swept, response)
const handle = jig.components.handle({
  graph,
  symbols: () => ['cutoff', 'resonance'],
  label: () => `Cutoff ${jig.hz(params.cutoff)}, resonance ${Math.round(params.resonance)}%. Left and right move the cutoff, up and down the resonance.`,
  at: () => [x(params.cutoff), h / 2 - params.resonance / 100 * h / 2],
  move: (px, py) => {
    jig.set('cutoff', hzAt(px))
    jig.set('resonance', Math.round(Math.max(0, Math.min(100, (1 - py / (h / 2)) * 100))))
  },
  horizontal: fine => jig.set('cutoff', params.cutoff * 2 ** (fine / 12)),
  vertical: fine => jig.set('resonance', params.resonance + 5 * fine)
})
const filterText = jig.el('p', { class: 'hint' })
filtering.append(filterText)
controls('Filter settings', ['filter_model', 'cutoff', 'resonance', 'drive', 'key_track', 'filter_env'], filtering)

function curve (cutoff) {
  let d = ''
  for (let i = 0; i <= 240; i++) {
    const px = i / 240 * w
    const db = jig.curves.synthFilter(hzAt(px), { model: params.filter_model, cutoff, resonance: params.resonance })
    d += `${i ? 'L' : 'M'}${px.toFixed(1)},${Math.max(0, Math.min(h, y(db))).toFixed(1)}`
  }
  return d
}
redraw.push(() => {
  // Where the envelope takes the cutoff at its peak, for middle C, which key tracking leaves alone.
  const peak = Math.max(20, Math.min(20000, params.cutoff * 2 ** params.filter_env))
  const moves = Math.abs(params.filter_env) > 0.02
  response.setAttribute('d', curve(params.cutoff))
  swept.setAttribute('d', moves ? curve(peak) : '')
  filterText.textContent = `${label('filter_model')} at ${jig.hz(params.cutoff)}, resonance ${Math.round(params.resonance)}%.${moves
    ? ` The envelope takes it to ${jig.hz(peak)} at its peak (dashed).` : ''}`
  handle.draw()
})

const [amp, filter] = pair(envelopes)
const envelope = (prefix, title, into) => adsr({
  title, into, w: 360, h: 140, symbols: { attack: `${prefix}_attack`, decay: `${prefix}_decay`, sustain: `${prefix}_sustain`, release: `${prefix}_release` }
})
envelope('amp', 'Amp envelope', amp)
envelope('flt', 'Filter envelope', filter)
envelopes.append(jig.el('p', { class: 'hint' }, 'Drag the points, or focus one and use the arrow keys. Widths follow the times on a log scale.'))

pair(lfos).forEach((side, i) => {
  const n = i + 1
  // Random is held values nobody can predict, so it draws as a flat line and the select says Random.
  controls(`LFO ${n}`, [{ symbol: `lfo${n}_shape`, label: 'Shape' }, { symbol: `lfo${n}_rate`, label: 'Rate' }, { symbol: `lfo${n}_sync`, label: 'Sync' }], side,
  wave(p => jig.curves.lfoValue(params[`lfo${n}_shape`], p) || 0))
})

const routes = jig.el('p', { class: 'hint routes' })
modulation.append(routes)
const matrix = jig.el('div', { class: 'pair slots' })
modulation.append(matrix)
for (const n of [1, 2, 3, 4]) {
  const side = jig.el('div')
  matrix.append(side)
  controls(`Slot ${n}`, [{ symbol: `mod${n}_source`, label: 'From' }, { symbol: `mod${n}_dest`, label: 'To' }, { symbol: `mod${n}_amount`, label: 'Amount' }], side)
}
redraw.push(() => {
  const used = [1, 2, 3, 4].filter(n => params[`mod${n}_source`] >= 0.5 && params[`mod${n}_amount`] !== 0)
  routes.textContent = used.length
    ? `${used.map(n => `${label(`mod${n}_source`)} moves ${label(`mod${n}_dest`)} by ${jig.minus(`${Math.round(params[`mod${n}_amount`])}%`)}`).join('; ')}.`
    : 'Nothing is routed. Choose a source and an amount in any slot.'
})
controls('Voices and output', [{ symbol: 'voices', step: 1 }, { symbol: 'unison', step: 1 }, 'unison_detune', 'glide',
  { symbol: 'bend_range', step: 1 }, 'mpe', 'output'], playing)

const draw = () => { for (const f of redraw) f() }
jig.onParam.push(draw)
draw()
