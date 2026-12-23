// tests/jigdistort.test.js
//
// JigDistort's editor draws the module's static curve from ui/curves.js.
// These tests hold the curve's constants and mode order to the Rust, check
// the curve's shape mode by mode, and run the generated editor in a stub
// frame to see it draw, describe itself in words and mark the input peak.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { loadCurves, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigdistort')
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()
const HOST = 'https://host.example'

const near = (a, b, tolerance = 1e-9) => Math.abs(a - b) <= tolerance

test('the curve constants and mode order are the Rust ones', () => {
  for (const name of ['FUZZ_GAIN', 'TUBE_SOFTEN', 'BIAS_RANGE', 'OVERDRIVE_THRESHOLD']) {
    const rust = Number(lib.match(new RegExp(`pub const ${name}: f64 = (-?[\\d.]+);`))[1])
    assert.equal(curves[name], rust, name)
  }
  const mode = profile.ports.find(p => p.symbol === 'mode')
  const labels = mode.scalePoints.map(s => s.label.toLowerCase().replace(' clip', ''))
  assert.deepEqual(labels, curves.SHAPER_MODES)
  // Mode::from maps the same indices to the same variants.
  const variants = [...lib.matchAll(/(\d) => Mode::(\w+),/g)].map(m => [Number(m[1]), m[2].toLowerCase()])
  for (const [i, v] of variants) assert.equal(curves.SHAPER_MODES[i], v)
})

test('the editor reads the readings the module writes', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(r => r.name))
  assert.deepEqual(read, ['gain', 'input_peak'])
  assert.ok(ui.includes(curves.source.trim()), 'ui/index.html does not inline ui/curves.js')
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigdistort/build.sh')
})

test('each mode has the shape the module gives it', () => {
  const at = (mode, x, more = {}) => curves.shaper(x, { mode, drive: 1, ...more })
  // Small signals pass nearly unchanged in the tanh modes and Overdrive.
  for (const mode of [0, 1, 3]) assert.ok(near(at(mode, 0.01), 0.01, 1e-5), `mode ${mode}`)
  // Symmetry: every mode but Tube is odd at zero bias.
  for (const mode of [0, 2, 3, 4, 5]) {
    for (const x of [0.2, 0.7, 1]) assert.ok(near(at(mode, -x), -at(mode, x)), `mode ${mode} at ${x}`)
  }
  assert.ok(Math.abs(at(1, -1)) > Math.abs(at(1, 1)), 'Tube saturates later on the negative half')
  assert.ok(near(at(2, 1), 1) && near(at(2, 1, { drive: 4 }), 1), 'Soft clip is flat past 1')
  assert.ok(near(at(3, 0.5), 0.5), 'Overdrive is linear to half its threshold')
  assert.ok(at(4, 0.5) > 0.98, 'Fuzz is nearly square')
  assert.ok(at(5, 1, { drive: 1.5 }) < at(5, 1), 'Fold turns back past full scale')
  // Crush steps to its grid and clamps.
  assert.equal(at(6, 0.3, { bits: 2 }), 0.5)
  assert.equal(at(6, 0.2, { bits: 2 }), 0)
  assert.equal(at(6, 0.9, { drive: 4, bits: 8 }), 1)
  // Bias makes the halves differ, and the curve still passes through zero.
  for (let mode = 0; mode < 6; mode++) {
    assert.ok(near(at(mode, 0, { bias: 0.5 }), 0), `mode ${mode} is centred`)
    if (mode !== 1 && mode !== 5) assert.ok(!near(at(mode, 0.8, { bias: 0.5 }), -at(mode, -0.8, { bias: 0.5 }), 1e-3), `mode ${mode} is asymmetric`)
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

function editor () {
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
  const window = { addEventListener: (type, f) => { listeners[type] = f }, matchMedia: () => null }
  class ResizeObserver { observe () {} }
  const script = ui.match(/<script>([\s\S]*)<\/script>/)[1]
  new Function('parent', 'window', 'document', 'ResizeObserver', script)(parent, window, document, ResizeObserver)
  const fromHost = data => listeners.message({ source: parent, origin: HOST, data })
  fromHost({ type: 'init', parameters: {}, profile: { port: profile.ports } })
  const svg = byId.view.children.find(n => n.tag === 'svg')
  const find = cls => svg.children.filter(n => n.attrs.class === cls)
  return {
    svg, fromHost,
    title: svg.children.find(n => n.tag === 'title'),
    path: find('curve')[0],
    dot: find('dot')[0],
    marks: find('peak'),
    set: (symbol, value) => fromHost({ type: 'parameter', symbol, value }),
    readings: (gain, peak) => fromHost({ type: 'plugin', payload: { readings: new Float32Array([gain, peak]) } })
  }
}

test('the generated editor draws the curve and says what it is', () => {
  const e = editor()
  assert.equal(e.svg.attrs.role, 'img')
  assert.match(e.title.textContent, /^Tape curve, smooth, symmetrical saturation; drive 6\.0 dB$/)
  const points = e.path.attrs.d.split(/[ML]/).filter(Boolean).map(p => p.split(',').map(Number))
  assert.equal(points.length, 241)
  // Filled to the height, through the centre, and rising.
  assert.equal(points[0][1], 240)
  assert.equal(points[240][1], 0)
  assert.equal(points[120][1], 120)
  assert.ok(points.every((p, i) => i === 0 || p[1] <= points[i - 1][1]))
  e.set('mode', 6)
  e.set('bits', 3)
  assert.match(e.title.textContent, /^Crush curve, steps of bit reduction; drive 6\.0 dB; 3 bits$/)
  const levels = new Set(e.path.attrs.d.split(/[ML]/).filter(Boolean).map(p => p.split(',')[1]))
  assert.equal(levels.size, 9, 'eight steps of 3 bits, clamped at both ends, give nine levels')
  e.set('mode', 1)
  e.set('bias', 40)
  assert.match(e.title.textContent, /bias 40 %, so the halves differ/)
})

test('the input peak is marked on the curve and named in words', () => {
  const e = editor()
  assert.equal(e.dot.attrs.cx, '-10', 'nothing is marked before a reading')
  e.readings(-1.5, 0.5)
  assert.equal(e.dot.attrs.cx, '180.0')
  assert.deepEqual(e.marks.map(m => m.attrs.x1), ['180.0', '60.0'])
  const expected = 120 - 120 * Math.tanh(0.5 * 10 ** 0.3) / Math.tanh(10 ** 0.3)
  assert.ok(near(Number(e.dot.attrs.cy), expected, 0.06), e.dot.attrs.cy)
  assert.match(e.title.textContent, /input peaking at −6\.0 dBFS$/)
  e.readings(0, 2)
  assert.equal(e.dot.attrs.cx, '240.0', 'a peak over full scale sits at the edge')
  e.readings(0, 0)
  assert.equal(e.dot.attrs.cx, '-10')
})
