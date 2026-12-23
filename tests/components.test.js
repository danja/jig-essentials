// tests/components.test.js
//
// The shared editor components in ui/components/, driven against a stub frame
// and DOM: every component registers its own handlers, keeps text accessible,
// and edits parameters only through jig.set with bracketed gestures.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readdir, readFile } from 'node:fs/promises'
import { resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
const common = await readFile(resolve(root, 'ui/common.js'), 'utf8')
const curves = await readFile(resolve(root, 'ui/curves.js'), 'utf8')
const names = (await readdir(resolve(root, 'ui/components'))).filter(f => f.endsWith('.js')).sort()
const sources = await Promise.all(names.map(f => readFile(resolve(root, 'ui/components', f), 'utf8')))
const HOST = 'https://host.example'

function node (tag) {
  return {
    tag, attrs: {}, children: [], style: {}, textContent: '', value: '',
    parentNode: null,
    append (...kids) {
      for (const kid of kids) {
        if (typeof kid === 'string') { this.textContent += kid; continue }
        kid.parentNode = this
        this.children.push(kid)
      }
    },
    setAttribute (name, value) { this.attrs[name] = String(value) },
    getAttribute (name) { return this.attrs[name] },
    addEventListener (type, f) { (this.listeners ??= {})[type] = f },
    fire (type, event = {}) { this.listeners?.[type]?.(event) },
    getBoundingClientRect () { return { left: 0, top: 0, width: 600, height: 260 } },
    focus () {}, setPointerCapture () {}, hasPointerCapture () { return true },
    set hidden (v) { this._hidden = v }, get hidden () { return this._hidden }
  }
}

function frame (readingsList = [], profilePorts = []) {
  const sent = []
  const listeners = {}
  const parent = { postMessage: (message, origin) => sent.push({ message, origin }) }
  const byId = { root: node('main'), waiting: node('p'), view: node('section') }
  const document = {
    getElementById: id => byId[id],
    createElement: tag => node(tag),
    createElementNS: (_, tag) => node(tag),
    documentElement: { style: {}, getBoundingClientRect: () => ({ height: 100 }) },
    body: { scrollWidth: 300 }
  }
  const window = { addEventListener: (type, f) => { listeners[type] = f }, matchMedia: () => null }
  class ResizeObserver { observe () {} }
  const jig = new Function('PORTS', 'READINGS', 'parent', 'window', 'document', 'ResizeObserver',
    `${common}\n${curves}\n${sources.join('\n')}\nreturn jig`)(
    [{ symbol: 'freq', default: 1000, minimum: 20, maximum: 20000 },
      { symbol: 'gain', default: 0, minimum: -20, maximum: 20 }],
    readingsList, parent, window, document, ResizeObserver)
  jig.start()
  listeners.message({ source: parent, origin: HOST,
    data: { type: 'init', parameters: {}, profile: { port: profilePorts } } })
  const after = sent.length
  const fromHost = data => listeners.message({ source: parent, origin: HOST, data })
  return {
    jig, view: byId.view, fromHost,
    readings: values => { const a = new Float32Array(readingsList.length); values.forEach((v, i) => { a[i] = v }); fromHost({ type: 'plugin', payload: { readings: a } }) },
    sent: () => sent.slice(after).map(s => (assert.equal(s.origin, HOST), s.message))
  }
}

test('figures renders a text value and note for each term', () => {
  const { jig, view } = frame()
  const figs = jig.components.figures(['Integrated', 'Correlation'])
  assert.equal(figs.list.tag, 'dl')
  assert.equal(view.children.includes(figs.list), true)
  figs.show('Integrated', '−23.0 LUFS', 'on target (−23)')
  figs.show('Correlation', '0.80')
  assert.equal(figs.rows.Integrated.value.textContent, '−23.0 LUFS')
  assert.equal(figs.rows.Integrated.note.textContent, 'on target (−23)')
  assert.equal(figs.rows.Correlation.note.textContent, '')
  figs.show('Nonesuch', 'ignored')
})

test('held folds readings into state and clears it without a port', () => {
  const { jig, view, readings, sent } = frame(['peak', 'momentary'])
  const held = jig.components.held({
    terms: ['Most', 'Momentary'],
    reset: () => ({ peak: -Infinity, reduction: 0 }),
    sample: state => { state.peak = Math.max(state.peak, jig.reading('peak')) },
    show: (state, rows) => {
      rows.Most.value.textContent = Number.isFinite(state.peak) ? state.peak.toFixed(1) : '—'
      rows.Momentary.value.textContent = jig.fixed(jig.reading('momentary'), 'LUFS')
    }
  })
  assert.equal(held.state.peak, -Infinity)
  assert.equal(held.figures.rows.Momentary.value.textContent, '—')
  const button = view.children.find(n => n.tag === 'div' && n.children[0]?.tag === 'button').children[0]
  assert.equal(button.textContent, 'Clear held values')
  readings([0.5, -18])
  assert.equal(held.state.peak, 0.5)
  assert.equal(held.figures.rows.Most.value.textContent, '0.5')
  readings([0.25, -16])
  assert.equal(held.state.peak, 0.5, 'holds the maximum')
  button.fire('click')
  assert.equal(held.state.peak, -Infinity, 'cleared')
  assert.equal(held.figures.rows.Most.value.textContent, '—')
  assert.equal(sent().length, 0, 'clearing held values needs no port')
})

test('freqGraph maps the 20 Hz to 20 kHz log axis and dB axis', () => {
  const { jig, view } = frame()
  const graph = jig.components.freqGraph()
  assert.equal(graph.svg.attrs['aria-label'], 'Frequency response')
  assert.equal(view.children.includes(graph.svg), true)
  assert.ok(Math.abs(graph.x(20)) < 1e-9)
  assert.ok(Math.abs(graph.x(20000) - graph.w) < 1e-9)
  assert.ok(Math.abs(graph.hzAt(graph.x(1000)) - 1000) < 1e-6)
  assert.equal(graph.y(0), graph.h / 2)
  assert.ok(Math.abs(graph.dbAt(graph.y(9)) - 9) < 1e-9)
  const labels = graph.svg.children.filter(n => n.tag === 'text').map(n => n.textContent)
  assert.deepEqual(labels, ['50', '100', '200', '500', '1k', '2k', '5k', '10k', '−18', '−9', '0', '9', '18'])
})

test('spectrumLayer fills under the live spectrum and survives missing readings', () => {
  const { jig, readings } = frame([...Array(80)].map((_, i) => `spectrum${i}`))
  const graph = jig.components.freqGraph()
  const layer = jig.components.spectrumLayer(graph)
  assert.equal(layer.path.attrs['aria-hidden'], 'true')
  assert.ok(layer.path.attrs.d.startsWith('M0,260'))
  const values = Array.from({ length: 80 }, () => -60)
  values[40] = -6
  readings(values)
  const points = [...layer.path.attrs.d.matchAll(/L([\d.]+),([\d.]+)/g)].map(m => Number(m[2])).slice(0, 80)
  assert.equal(points.length, 80)
  assert.ok(Math.abs(points[40] - 260 * 6 / 90) < 0.2, 'the -6 dB bin rises above the -60 dB floor')
})

test('handle brackets drags, follows the keyboard map and names itself', () => {
  const { jig, sent } = frame()
  const graph = jig.components.freqGraph()
  const seen = []
  const handle = jig.components.handle({
    graph, text: '1',
    label: () => 'Band 1, bell, on: 1.00 kHz',
    symbols: () => ['freq', 'gain'],
    at: () => [100, 130],
    move: (px, py) => seen.push(['move', Math.round(px), Math.round(py)]),
    horizontal: f => seen.push(['h', f]),
    vertical: f => seen.push(['v', f]),
    width: f => seen.push(['w', f]),
    toggle: () => seen.push(['toggle']),
    remove: () => seen.push(['remove'])
  })
  assert.equal(handle.node.attrs.role, 'button')
  assert.equal(handle.node.attrs.tabindex, '0')
  assert.equal(handle.node.attrs['aria-label'], 'Band 1, bell, on: 1.00 kHz')
  assert.equal(handle.node.attrs['aria-pressed'], 'true')
  handle.node.fire('pointerdown', { pointerId: 1, clientX: 0, clientY: 0, preventDefault () {} })
  handle.node.fire('pointermove', { pointerId: 1, clientX: 300, clientY: 65 })
  handle.node.fire('pointerup', { pointerId: 1 })
  assert.deepEqual(seen, [['move', 300, 65]])
  assert.deepEqual(sent(), [
    { type: 'gesture', symbol: 'freq', phase: 'begin' },
    { type: 'gesture', symbol: 'gain', phase: 'begin' },
    { type: 'gesture', symbol: 'freq', phase: 'end' },
    { type: 'gesture', symbol: 'gain', phase: 'end' }
  ])

  for (const [key, shift, expected] of [
    ['ArrowLeft', false, ['h', -1]], ['ArrowRight', true, ['h', 0.2]],
    ['ArrowUp', false, ['v', 1]], ['ArrowDown', true, ['v', -0.2]],
    ['PageUp', false, ['w', 1]], ['PageDown', false, ['w', -1]],
    [' ', false, ['toggle']], ['Delete', false, ['remove']]
  ]) {
    seen.length = 0
    handle.node.fire('keydown', { key, shiftKey: shift, preventDefault () {} })
    assert.deepEqual(seen, [expected], key)
  }
})

test('transferCurve draws the gain curve, its text equivalent and the live dot', () => {
  const { jig, readings } = frame(['level'])
  const curve = jig.components.transferCurve({
    gainAt: level => level > -20 ? (level + 20) * 0.5 : 0,
    describe: () => 'Above −20 dB, 2 to 1',
    level: () => jig.reading('level')
  })
  assert.equal(curve.svg.attrs.role, 'img')
  assert.equal(curve.title.textContent, 'Above −20 dB, 2 to 1')
  assert.ok(curve.path.attrs.d.startsWith('M0.0,'))
  assert.equal(curve.dot.attrs.cx, '-10', 'no level yet')
  readings([-10])
  assert.ok(Number(curve.dot.attrs.cx) > 0, 'dot follows the live level')
  assert.ok(Number(curve.dot.attrs.cy) >= 0 && Number(curve.dot.attrs.cy) <= 120)
})

test('gainHistory draws the snapshots oldest to newest and names the deepest', () => {
  const names = ['reduction', 'input_peak', 'output_peak', ...Array.from({ length: 24 }, (_, i) => `history${i}`)]
  const { jig, view, readings } = frame(names)
  const history = jig.components.gainHistory({
    bins: 24, range: 20, reading: i => jig.reading(`history${i}`)
  })
  assert.equal(view.children.some(n => n.tag === 'h2' && n.textContent === 'Gain reduction history'), true)
  assert.equal(history.title.textContent, 'Gain reduction history, oldest to newest over 24 snapshots: deepest none')
  const values = Array.from({ length: 24 }, (_, i) => i === 20 ? -8 : 0)
  readings([-8, 0.5, 0.5, ...values])
  const points = [...history.path.attrs.d.matchAll(/[ML]([\d.]+),([\d.]+)/g)].map(m => Number(m[2]))
  assert.equal(points.length, 24)
  assert.ok(Math.abs(points[20] - 24) < 0.01, 'an 8 dB cut rises above the zero line')
  assert.match(history.title.textContent, /deepest −8\.0 dB/)
  assert.equal(history.figures.rows['Deepest in window'].value.textContent, '−8.0 dB')
})

test('stepGrid toggles steps through jig.set and lists the resting steps', () => {
  // `jig.set` only sends for a port the profile declares, and only the first
  // init is heard, so the rest_1..4 ports go in that init, as JigArp's do.
  const { jig, sent, fromHost } = frame([], Array.from({ length: 4 }, (_, i) => ({
    symbol: `rest_${i + 1}`, name: `Step ${i + 1}`, default: 0, minimum: 0, maximum: 1 })))
  const rests = [false, true, false, false]
  const grid = jig.components.stepGrid({
    count: 4, label: 'Step rests',
    symbol: i => `rest_${i + 1}`,
    state: i => rests[i],
    set: (i, on) => { rests[i] = on; jig.set(`rest_${i + 1}`, on ? 1 : 0) }
  })
  assert.equal(grid.box.attrs['aria-label'], 'Step rests')
  assert.equal(grid.buttons.length, 4)
  assert.equal(grid.buttons[0].textContent, '1 Play')
  assert.equal(grid.buttons[1].textContent, '2 Rest')
  assert.equal(grid.buttons[1].attrs['aria-pressed'], 'true')
  assert.equal(grid.summary.textContent, 'Resting on step 2.', 'singular')
  // The view redraws only on the host's echo (messaging.md 2.3), so the test
  // plays the host and sends each request back.
  const press = i => {
    grid.buttons[i].fire('click')
    fromHost(sent().at(-1))
  }
  press(0)
  assert.deepEqual(sent(), [{ type: 'parameter', symbol: 'rest_1', value: 1 }])
  assert.equal(grid.summary.textContent, 'Resting on steps 1, 2.')
  press(1)
  assert.equal(grid.summary.textContent, 'Resting on step 1.', 'singular')
  press(0)
  assert.equal(grid.summary.textContent, 'No rests: every step plays.')
})
