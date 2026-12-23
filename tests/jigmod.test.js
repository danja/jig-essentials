// tests/jigmod.test.js
//
// JigMod's editor draws its LFO from ui/curves.js. These tests hold the
// shapes to jig_dsp::lfo, check the phase reading against the built module,
// and run the generated editor in a stub frame: both sides, the playheads,
// Random, Auto-pan and reduced motion.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, rustTable } from './support.js'

const root = resolve(import.meta.dirname, '..')
const dir = resolve(root, 'plugins/jigmod')
const wasmPath = resolve(dir, 'jigmod.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigmod/build.sh'
const lfo = await readFile(resolve(root, 'crates/jig-dsp/src/lfo.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
const RATE = 48000
const HOST = 'https://host.example'

test('the shapes are jig_dsp::lfo\'s, in its order and the ports\' order', () => {
  const rust = [...lfo.matchAll(/pub const (\w+): usize = (\d+);/g)].map(m => [Number(m[2]), m[1].toLowerCase().replace('_', ' ')])
  for (const [i, name] of rust) assert.equal(curves.LFO_SHAPES[i], name)
  const labels = profile.ports.find(p => p.symbol === 'shape').scalePoints.map(s => s.label.toLowerCase())
  assert.deepEqual(labels, curves.LFO_SHAPES)
  // The fixed points lfo.rs's own test holds.
  const v = curves.lfoValue
  assert.equal(v(0, 0.25), 1)
  assert.equal(v(1, 0), -1)
  assert.equal(v(1, 0.5), 1)
  assert.equal(v(1, 0.25), 0)
  assert.equal(v(2, 0.1), 1)
  assert.equal(v(2, 0.9), -1)
  assert.equal(v(3, 0), -1)
  assert.equal(v(4, 0), 1)
  assert.equal(v(3, 1.25), v(3, 0.25), 'the phase wraps')
  assert.ok(Number.isNaN(v(5, 0.3)), 'Random is not drawn from a phase')
})

test('the editor reads the readings the module writes and inlines its sources', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(r => r.name))
  assert.deepEqual(read, ['position', 'phase'])
  assert.ok(ui.includes(curves.source.trim()), 'ui/index.html does not inline ui/curves.js')
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigmod/build.sh')
})

test('the module\'s value is the drawn shape at the phase it reports', { skip }, async () => {
  for (const shape of [0, 1, 3, 4]) {
    const loaded = await loadProcessor(resolve(dir, 'jigmod-processor.js'), { rate: RATE })
    const processor = new loaded.cls({})
    processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
    const values = {}
    for (const p of ports) values[p.symbol] = new Float32Array([p.symbol === 'shape' ? shape : p.symbol === 'rate_hz' ? 3.1 : p.default])
    let checked = 0
    for (let q = 0; q < 400; q++) {
      processor.process([[new Float32Array(128), new Float32Array(128)]], [[new Float32Array(128), new Float32Array(128)]], values)
      const message = loaded.posted.filter(m => m.type === 'plugin' || m.readings || m.payload?.readings).at(-1)
      const readings = message?.payload?.readings ?? message?.readings
      if (!readings) continue
      const [value, phase] = readings
      assert.ok(Math.abs(value - curves.lfoValue(shape, phase)) < 1e-3, `shape ${shape}: ${value} at ${phase}`)
      checked++
    }
    assert.ok(checked > 3, `shape ${shape}: only ${checked} readings`)
  }
})

function node (tag) {
  return {
    tag, attrs: {}, children: [], style: {}, textContent: '', className: '',
    append (...kids) { for (const kid of kids) typeof kid === 'string' ? (this.textContent += kid) : this.children.push(kid) },
    setAttribute (name, value) { this.attrs[name] = String(value) },
    getAttribute (name) { return this.attrs[name] },
    addEventListener () {},
    set hidden (v) { this._hidden = v }, get hidden () { return this._hidden }
  }
}

function editor ({ reduced = false } = {}) {
  const listeners = {}
  const parent = { postMessage () {} }
  const byId = { root: node('main'), waiting: node('p'), view: node('section') }
  const document = {
    getElementById: id => byId[id],
    createElement: tag => node(tag),
    createElementNS: (_, tag) => node(tag),
    documentElement: { style: {}, getBoundingClientRect: () => ({ height: 100 }) },
    body: { scrollWidth: 300 }
  }
  const window = { addEventListener: (type, f) => { listeners[type] = f }, matchMedia: () => ({ matches: reduced }) }
  class ResizeObserver { observe () {} }
  const script = ui.match(/<script>([\s\S]*)<\/script>/)[1]
  new Function('parent', 'window', 'document', 'ResizeObserver', script)(parent, window, document, ResizeObserver)
  const fromHost = data => listeners.message({ source: parent, origin: HOST, data })
  fromHost({ type: 'init', parameters: {}, profile: { port: profile.ports } })
  const svg = byId.view.children.find(n => n.tag === 'svg')
  const dl = byId.view.children.find(n => n.tag === 'dl')
  return {
    svg,
    summary: byId.view.children.find(n => n.tag === 'p'),
    left: svg.children.find(n => n.attrs.class === 'curve'),
    right: svg.children.find(n => n.attrs.class === 'right'),
    heads: svg.children.filter(n => n.tag === 'circle'),
    figure: i => dl.children[i * 2 + 1].children[0].textContent,
    set: (symbol, value) => fromHost({ type: 'parameter', symbol, value }),
    reading: (value, phase) => fromHost({ type: 'plugin', payload: { readings: new Float32Array([value, phase]) } })
  }
}

test('the generated editor draws both sides and says what the LFO does', () => {
  const e = editor()
  assert.equal(e.svg.attrs['aria-hidden'], 'true', 'the sentence and figures carry it')
  assert.equal(e.summary.textContent,
    'Sine LFO at 0.80 Hz, moving the delay of each voice by 50%; the right side runs 90° ahead of the left (solid line left, dashed right).')
  // The left starts at zero going up; the right, a quarter ahead, starts at the top.
  assert.ok(e.left.attrs.d.startsWith('M10.0,80.0'))
  assert.ok(e.right.attrs.d.startsWith('M10.0,10.0'))
  e.set('sync', 1)
  e.set('rate_beats', 3)
  assert.match(e.summary.textContent, /^Sine LFO at one cycle every 1 bar, locked to the beat, moving the delay of each voice by 50%;/)
  e.set('mode', 4)
  assert.equal(e.right.attrs.d, '', 'Auto-pan does not use Spread')
  assert.doesNotMatch(e.summary.textContent, /right side/)
})

test('the playheads follow the readings, and stop under reduced motion', () => {
  const e = editor()
  assert.equal(e.figure(0), '—')
  e.reading(1, 0.25)
  assert.equal(e.figure(0), '25% through')
  assert.equal(e.figure(1), '1.00')
  assert.deepEqual([e.heads[0].attrs.cx, e.heads[0].attrs.cy], ['125.0', '10.0'])
  // The right is a quarter ahead: at a half, the sine's zero.
  assert.deepEqual([e.heads[1].attrs.cx, e.heads[1].attrs.cy], ['240.0', '80.0'])
  const still = editor({ reduced: true })
  still.reading(1, 0.25)
  assert.equal(still.heads[0].attrs.cx, '-10')
  assert.equal(still.figure(0), '25% through', 'the text still says where it is')
})

test('Random draws the level it holds and says so', () => {
  const e = editor()
  e.set('shape', 5)
  assert.equal(e.left.attrs.d, '')
  assert.equal(e.right.attrs.d, '')
  assert.match(e.summary.textContent, /a new random level each cycle/)
  e.reading(-0.5, 0.6)
  // 80 is the centre line and 70 the swing from it to full scale.
  const y = (80 + 0.5 * 70).toFixed(1)
  assert.equal(e.left.attrs.d, `M10,${y}L470,${y}`)
  assert.equal(e.figure(1), '−0.50')
})
