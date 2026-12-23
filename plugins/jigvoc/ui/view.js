// plugins/jigvoc/ui/view.js
//
// JigVoc as a channel strip: one row per stage in signal order, each with its
// switch and what it is doing now, over the response of the filters (rumble,
// de-esser at its deepest, voice EQ), drawn by ui/curves.js. The handles set
// the frequencies and gains; the other settings are in the host's panel.

const STEPS = 240
const { params } = jig
const on = symbol => params[symbol] >= 0.5
const flip = symbol => jig.set(symbol, on(symbol) ? 0 : 1)

const strip = jig.el('div', { class: 'strip', role: 'group', 'aria-label': 'Stages in signal order' })
jig.$('view').append(strip)

/** What each stage says beside its switch. `depth` 0 to 1 fills its bar; a `still` stage has no reading, so no bar. */
const cut = (name, range) => () => {
  const db = jig.reading(name)
  return { text: db < -0.05 ? jig.fixed(db, 'dB') : 'waiting', depth: Number.isFinite(db) ? -db / range : 0 }
}
const EQ = [['warmth', 'W', 200], ['mud', 'M', 300], ['presence', 'P', 3200], ['air', 'A', 10000]]
const STAGES = [
  { name: 'Rumble', symbol: 'rumble_on', still: true, show: () => ({ text: `cuts below ${jig.hz(params.rumble_freq)}` }) },
  { name: 'Plosive guard', symbol: 'plosive_on', show: () => {
    const amount = jig.reading('plosive_amount')
    return { text: amount > 0.05 ? `catching, ${Math.round(amount * 100)}%` : 'waiting', depth: amount || 0 }
  } },
  { name: 'Gate', symbol: 'gate_on', show: () => {
    const db = jig.reading('gate_gain')
    return { text: db < -0.5 ? `closed, ${jig.fixed(db, 'dB')}` : 'open', depth: Number.isFinite(db) ? -db / 40 : 0 }
  } },
  { name: 'De-esser', symbol: 'ess_on', show: cut('ess_reduction', 24) },
  { name: 'Leveller', symbol: 'level_on', show: cut('level_gain', 20) },
  { name: 'Voice EQ', still: true, active: () => EQ.some(([s]) => params[s] !== 0), show: () => {
    const used = EQ.filter(([s]) => params[s] !== 0)
    return { text: used.map(([s]) => `${s} ${params[s] > 0 ? '+' : ''}${jig.fixed(params[s], 'dB')}`).join(', ') || 'flat' }
  } },
  { name: 'Saturation', still: true, active: () => params.drive > 0, show: () => ({ text: params.drive > 0 ? `drive ${Math.round(params.drive)}%` : 'clean' }) }
]
const rows = STAGES.map(stage => {
  const { name, symbol } = stage
  const state = jig.el('span', { class: 'state' })
  const head = symbol
    ? jig.el('button', { type: 'button', onclick: () => flip(symbol) }, jig.el('span', {}, name), state)
    : jig.el('span', { class: 'fixed-stage' }, name)
  const bar = jig.el('i', { class: 'cut' })
  const value = jig.el('span', { class: 'value' })
  strip.append(jig.el('div', { class: 'stage' }, head, jig.el('div', { class: stage.still ? '' : 'track', 'aria-hidden': 'true' }, stage.still ? '' : bar), value))
  return { ...stage, head, state, bar, value }
})

const listen = jig.el('button', { type: 'button', onclick: () => flip('ess_listen') }, 'Listen to the de-esser')
const listening = jig.el('span', { class: 'hint' })
jig.$('view').append(jig.el('div', { class: 'row' }, listen, listening))

const graph = jig.components.freqGraph({ label: 'Response of the filters', h: 220, range: 27 })
const { x, y, hzAt, dbAt, w, h } = graph
const essPath = jig.svg('path', { class: 'live', 'aria-hidden': 'true' })
const path = jig.svg('path', { class: 'curve', 'aria-hidden': 'true' })
graph.append(essPath, path)
const limit = (value, reach) => Math.max(-reach, Math.min(reach, value))

const handles = [
  jig.components.handle({
    graph, text: 'R', symbols: () => ['rumble_freq'],
    label: () => `Rumble filter ${on('rumble_on') ? '' : 'off, '}${jig.hz(params.rumble_freq)}. Left and right move it, Space switches it.`,
    at: () => [x(params.rumble_freq), y(-3)],
    active: () => on('rumble_on'),
    move: px => jig.set('rumble_freq', hzAt(px)),
    horizontal: fine => jig.set('rumble_freq', params.rumble_freq * 2 ** (fine / 12)),
    toggle: () => flip('rumble_on')
  }),
  jig.components.handle({
    graph, text: 'S', symbols: () => ['ess_freq', 'ess_range'],
    label: () => `De-esser ${on('ess_on') ? '' : 'off, '}${jig.hz(params.ess_freq)}, up to ${jig.fixed(params.ess_range, 'dB')} of cut. Left and right move the frequency, up and down the cut, Space switches it.`,
    at: () => [x(params.ess_freq), y(-params.ess_range)],
    active: () => on('ess_on'),
    move: (px, py) => {
      jig.set('ess_freq', hzAt(px))
      jig.set('ess_range', Math.max(0, -dbAt(py)))
    },
    horizontal: fine => jig.set('ess_freq', params.ess_freq * 2 ** (fine / 12)),
    vertical: fine => jig.set('ess_range', params.ess_range - 0.5 * fine),
    toggle: () => flip('ess_on')
  }),
  ...EQ.map(([symbol, text, hz]) => jig.components.handle({
    graph, text, symbols: () => [symbol],
    label: () => `${symbol[0].toUpperCase()}${symbol.slice(1)} at ${jig.hz(hz)}, ${jig.fixed(params[symbol], 'dB')}. Up and down change it, Space makes it flat.`,
    at: () => [x(hz), y(params[symbol])],
    active: () => params[symbol] !== 0,
    move: (px, py) => jig.set(symbol, Math.round(limit(dbAt(py), 12) * 10) / 10),
    vertical: fine => jig.set(symbol, params[symbol] + 0.5 * fine),
    toggle: () => jig.set(symbol, 0)
  }))
]
jig.$('view').append(jig.el('p', { class: 'hint' }, 'Drag a point, or focus it and use the arrow keys. The dashed line is the most the de-esser will take.'))
jig.meters([{ label: 'Out', reading: 'output_peak', kind: 'level' }])

function drawPath (node, settings) {
  let d = ''
  for (let i = 0; i <= STEPS; i++) {
    const px = i / STEPS * w
    d += `${i ? 'L' : 'M'}${px.toFixed(1)},${Math.max(0, Math.min(h, y(jig.curves.voiceGain(hzAt(px), settings)))).toFixed(1)}`
  }
  node.setAttribute('d', d)
}

function drawStages () {
  for (const r of rows) {
    const active = r.symbol ? on(r.symbol) : r.active()
    const { text, depth = 0 } = r.show()
    if (r.symbol) {
      r.head.setAttribute('aria-pressed', String(active))
      r.state.textContent = active ? 'On' : 'Off'
      r.value.textContent = active ? text : 'passing through'
    } else r.value.textContent = text
    r.bar.style.width = `${active ? Math.max(0, Math.min(1, depth)) * 100 : 0}%`
  }
}

function draw () {
  drawPath(path, { ...params, ess_range: 0 })
  if (on('ess_on') && params.ess_range > 0) drawPath(essPath, params)
  else essPath.setAttribute('d', '')
  const heard = on('ess_listen')
  listen.setAttribute('aria-pressed', String(heard))
  listening.textContent = heard
    ? on('ess_on') ? 'Playing only what the de-esser hears. Turn this off before you mix down.' : 'Turn the de-esser on to hear it.'
    : ''
  for (const handle of handles) handle.draw()
  drawStages()
}
jig.onParam.push(draw)
jig.onReadings.push(drawStages)
draw()
