// tests/jigfilter.test.js
//
// JigFilter's editor draws the response from ui/curves.js. These tests hold
// the curve's constants to the Rust, hold the drawn curve against the built
// module, and run the generated editor in a stub frame: the handle edits
// Cutoff and Resonance in one gesture, and the moving cutoff is drawn only
// while it moves and motion is allowed.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigfilter')
const wasmPath = resolve(dir, 'jigfilter.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigfilter/build.sh'
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
const RATE = 48000
const HOST = 'https://host.example'

test('the curve constants are the Rust ones', () => {
  for (const name of ['LADDER_K_MAX', 'SVF_Q_MIN', 'SVF_Q_SPAN']) {
    const rust = Number(lib.match(new RegExp(`pub const ${name}: f64 = (-?[\\d.]+);`))[1])
    assert.equal(curves[name], rust, name)
  }
})

test('the editor reads the readings the module writes and inlines its sources', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(r => r.name))
  assert.ok(ui.includes(curves.source.trim()), 'ui/index.html does not inline ui/curves.js')
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigfilter/build.sh')
})

test('the prototypes have the textbook shapes', () => {
  const at = (hz, s) => curves.filterGain(hz, { model: 1, type: 0, slope: 0, cutoff: 1000, resonance: 0, ...s })
  assert.ok(Math.abs(at(1000) + 3.01) < 0.01, 'one Butterworth section is 3 dB down at the cutoff')
  assert.ok(Math.abs(at(1000, { slope: 1 }) + 6.02) < 0.01, 'two are 6 dB down')
  assert.ok(Math.abs(at(1000, { type: 2 })) < 1e-9, 'the band-pass is unity at its centre')
  assert.equal(at(1000, { type: 3 }), curves.FILTER_FLOOR_DB, 'the notch is floored, not infinite')
  assert.ok(Math.abs(at(10000, { type: 1 })) < 0.01 && at(100, { type: 1 }) < -39, 'high-pass')
  const ladder = (hz, resonance) => curves.filterGain(hz, { model: 0, type: 3, slope: 0, cutoff: 1000, resonance })
  assert.ok(Math.abs(ladder(1000, 0) + 12.04) < 0.01, 'the ladder is 12 dB down at the cutoff, whatever Type says')
  assert.ok(Math.abs(ladder(1, 100) + 20 * Math.log10(1 + curves.LADDER_K_MAX)) < 0.01, 'feedback lowers the pass band')
  assert.ok(ladder(1000, 80) > 0, 'resonance peaks at the cutoff')
})

async function start () {
  const loaded = await loadProcessor(resolve(dir, 'jigfilter-processor.js'), { rate: RATE })
  const processor = new loaded.cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  return processor
}

function parametersWith (changes) {
  const values = {}
  for (const p of ports) values[p.symbol] = new Float32Array([changes[p.symbol] ?? p.default])
  return values
}

/** Steady-state gain in dB of a quiet sine through the processor. */
function measure (processor, parameters, hz) {
  const amplitude = 0.02
  const from = 24000
  let [re, im, n] = [0, 0, 0]
  for (let q = 0; q < 375; q++) {
    const input = new Float32Array(128)
    for (let i = 0; i < 128; i++) input[i] = amplitude * Math.sin(2 * Math.PI * hz * (q * 128 + i) / RATE)
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process([[input, input.slice()]], [output], parameters)
    for (let i = 0; i < 128; i++) {
      const t = q * 128 + i
      if (t < from) continue
      re += output[0][i] * Math.cos(2 * Math.PI * hz * t / RATE)
      im += output[0][i] * Math.sin(2 * Math.PI * hz * t / RATE)
      n++
    }
  }
  return 20 * Math.log10(2 * Math.hypot(re, im) / n / amplitude)
}

test('the curve the editor draws is the one the module plays', { skip }, async () => {
  const cases = [
    { model: 0, type: 0, slope: 1, cutoff: 1000, resonance: 0 },
    { model: 0, type: 0, slope: 1, cutoff: 2000, resonance: 60 },
    { model: 1, type: 0, slope: 0, cutoff: 1500, resonance: 30 },
    { model: 1, type: 1, slope: 1, cutoff: 800, resonance: 0 },
    { model: 1, type: 2, slope: 0, cutoff: 3000, resonance: 40 },
    { model: 1, type: 2, slope: 1, cutoff: 1000, resonance: 80 },
    { model: 1, type: 3, slope: 0, cutoff: 1000, resonance: 0 }
  ]
  for (const settings of cases) {
    const processor = await start()
    // 8x, so the bilinear warp is negligible below 12 kHz; no drive, LFO or envelope.
    const parameters = parametersWith({ ...settings, oversampling: 3, drive: 0, lfo_depth: 0, env_amount: 0, mix: 100 })
    for (const hz of [100, 400, 900, 1500, 3000, 6000, 12000]) {
      const drawn = curves.filterGain(hz, settings)
      if (drawn < -30) continue
      const got = measure(processor, parameters, hz)
      assert.ok(Math.abs(got - drawn) < 0.5, `${JSON.stringify(settings)} at ${hz} Hz: plays ${got.toFixed(2)}, draws ${drawn.toFixed(2)}`)
    }
  }
})

function node (tag) {
  return {
    tag, attrs: {}, children: [], style: {}, textContent: '', className: '',
    append (...kids) { for (const kid of kids) typeof kid === 'string' ? (this.textContent += kid) : this.children.push(kid) },
    setAttribute (name, value) { this.attrs[name] = String(value) },
    getAttribute (name) { return this.attrs[name] },
    addEventListener (type, f) { (this.listeners ??= {})[type] = f },
    fire (type, event = {}) { this.listeners?.[type]?.(event) },
    getBoundingClientRect () { return { left: 0, top: 0, width: 600, height: 260 } },
    focus () {}, setPointerCapture () {}, hasPointerCapture () { return true },
    set hidden (v) { this._hidden = v }, get hidden () { return this._hidden }
  }
}

function editor ({ reduced = false } = {}) {
  const listeners = {}
  const sent = []
  const parent = { postMessage: message => sent.push(message) }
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
  const after = sent.length
  const svg = byId.view.children.find(n => n.tag === 'svg')
  const all = []
  const walk = n => { all.push(n); n.children.forEach(walk) }
  walk(byId.view)
  return {
    svg, fromHost,
    sent: () => sent.slice(after).filter(m => m.type !== 'resize'),
    handle: all.find(n => n.attrs.role === 'button'),
    summary: all.find(n => n.tag === 'p' && n.attrs['aria-live']),
    curve: svg.children.find(n => n.attrs.class === 'curve'),
    live: svg.children.find(n => n.tag === 'path' && n.attrs.class === 'live'),
    set: (symbol, value) => fromHost({ type: 'parameter', symbol, value }),
    reading: cutoff => fromHost({ type: 'plugin', payload: { readings: new Float32Array([cutoff]) } })
  }
}

test('the generated editor draws the response and says it in words', () => {
  const e = editor()
  assert.equal(e.svg.attrs['aria-label'], 'Filter response')
  assert.equal(e.curve.attrs['aria-hidden'], 'true')
  assert.equal(e.summary.textContent, 'Ladder low-pass, 24 dB/oct at 1.00 kHz, resonance 20%; −9.9 dB at the cutoff.')
  assert.match(e.handle.attrs['aria-label'], /^Cutoff 1\.00 kHz, resonance 20%\./)
  // On the 20 Hz to 20 kHz log axis 1 kHz is log10(50) / 3 of the way across;
  // 20% resonance is a fifth of the way from the 0 dB line to the top.
  assert.equal(e.handle.attrs.transform, `translate(${(600 * Math.log10(50) / 3).toFixed(1)},104.0)`)
  e.set('model', 1)
  e.set('type', 2)
  e.set('resonance', 80)
  assert.match(e.summary.textContent, /^SVF band-pass, 24 dB\/oct at 1\.00 kHz, resonance 80%; 0\.0 dB at the cutoff\.$/)
  e.set('type', 0)
  assert.match(e.summary.textContent, /peaking at \d+\.\d dB near/)
  // The curve's points stay on the graph however deep the stop band goes.
  const ys = [...e.curve.attrs.d.matchAll(/,([\d.]+)/g)].map(m => Number(m[1]))
  assert.ok(ys.every(v => v >= 0 && v <= 260))
})

test('the handle edits Cutoff and Resonance in one gesture, and by keyboard', () => {
  const e = editor()
  e.handle.fire('pointerdown', { pointerId: 1, preventDefault () {} })
  e.handle.fire('pointermove', { pointerId: 1, clientX: 400, clientY: 65 })
  e.handle.fire('pointerup', { pointerId: 1 })
  const sent = e.sent()
  assert.deepEqual(sent.map(m => m.type), ['gesture', 'gesture', 'parameter', 'parameter', 'gesture', 'gesture'])
  assert.deepEqual(sent.filter(m => m.type === 'gesture').map(m => m.symbol), ['cutoff', 'resonance', 'cutoff', 'resonance'])
  const cutoff = sent.find(m => m.symbol === 'cutoff' && m.type === 'parameter').value
  assert.ok(Math.abs(cutoff - 20 * 10 ** 2) < 1, `${cutoff}`)
  assert.equal(sent.find(m => m.symbol === 'resonance' && m.type === 'parameter').value, 50)
  const keys = editor()
  keys.handle.fire('keydown', { key: 'ArrowUp', preventDefault () {} })
  keys.handle.fire('keydown', { key: 'ArrowRight', shiftKey: true, preventDefault () {} })
  const k = keys.sent()
  assert.deepEqual(k.map(m => [m.symbol, Number(m.value.toFixed(3))]),
    [['resonance', 25], ['cutoff', Number((1000 * 2 ** (0.2 / 12)).toFixed(3))]])
})

test('the moving cutoff is drawn while it moves, and not under reduced motion', () => {
  const e = editor()
  assert.equal(e.live.attrs.d, '')
  e.reading(2000)
  assert.ok(e.live.attrs.d.startsWith('M0.0,'), 'a dashed curve at the cutoff now')
  e.reading(1000)
  assert.equal(e.live.attrs.d, '', 'gone when the cutoff is back where it is set')
  const still = editor({ reduced: true })
  still.reading(2000)
  assert.equal(still.live.attrs.d, '')
})
