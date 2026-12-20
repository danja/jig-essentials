// tests/plugins.test.js
//
// Checks across every built plugin, so a new one is held to the same things
// without a test file of boilerplate: its profile, processor and Rust table
// agree; its choices stay inside their ranges; the module reports the latency
// its profile states at the defaults; and at the defaults and at both ends of
// every port it renders finite sound from noise, with a ceiling on the peak.
// What a plugin does is for its own tests.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { loadProcessor, rustTable } from './support.js'

const root = resolve(import.meta.dirname, '../plugins')
const names = readdirSync(root).filter(name => existsSync(join(root, name, 'plugin.js')) && existsSync(join(root, name, `${name}.wasm`)))

async function load (name) {
  const { instance } = await WebAssembly.instantiate(readFileSync(join(root, name, `${name}.wasm`)), {})
  const e = instance.exports
  e.jig_init(48000)
  const frames = e.jig_max_frames()
  const view = ptr => new Float32Array(e.memory.buffer, ptr, frames)
  return { e, frames, input: [0, 1, 2, 3].map(c => view(e.jig_input_ptr(c))), output: [0, 1].map(c => view(e.jig_output_ptr(c))) }
}

/** Run `blocks` blocks of seeded noise (main and key) and return the peak, or NaN. */
function render (m, blocks, seed = 7) {
  let state = seed
  let peak = 0
  for (let b = 0; b < blocks; b++) {
    for (let i = 0; i < m.frames; i++) {
      for (const ch of m.input) {
        state = (Math.imul(state, 1664525) + 1013904223) >>> 0
        ch[i] = 0.25 * (state / 2 ** 31 - 1)
      }
    }
    m.e.jig_process(m.frames)
    for (const out of m.output) for (let i = 0; i < m.frames; i++) {
      if (!Number.isFinite(out[i])) return NaN
      peak = Math.max(peak, Math.abs(out[i]))
    }
  }
  return peak
}

test('there are plugins to check', () => assert.ok(names.length > 0))

for (const name of names) {
  const profile = JSON.parse(readFileSync(join(root, name, 'profile.json'), 'utf8'))
  const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)

  test(`${name}: profile, processor and Rust table agree`, async () => {
    const { name: registered, cls } = await loadProcessor(join(root, name, `${name}-processor.js`))
    assert.equal(registered, profile.registeredName)
    assert.deepEqual(ports.map(p => p.paramIndex), ports.map((_, i) => i), 'indices contiguous from zero')
    assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
      ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
    const params = readFileSync(join(root, name, 'src/params.rs'), 'utf8')
    assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), ports.map(p => [p.symbol, p.paramIndex]))
  })

  test(`${name}: choices lie inside their range and include the default`, () => {
    for (const port of ports.filter(p => p.scalePoints)) {
      const values = port.scalePoints.map(s => s.value)
      assert.ok(values.every(v => v >= port.minimum && v <= port.maximum), `${port.symbol}: a choice is out of range`)
      assert.ok(values.includes(port.default), `${port.symbol}: the default is not a choice`)
      assert.equal(new Set(values).size, values.length, `${port.symbol}: repeated choice`)
    }
  })

  test(`${name}: reports its stated latency, and renders finite sound at the defaults and at every extreme`, async () => {
    const m = await load(name)
    assert.equal(m.e.jig_latency(), profile.latencyFrames ?? profile.shape?.latencyFrames ?? 0, 'latency at the defaults')
    const base = render(m, 100)
    assert.ok(Number.isFinite(base) && base < 8, `defaults: peak ${base}`)
    for (const port of ports) {
      for (const value of [port.minimum, port.maximum]) {
        const n = await load(name)
        n.e.jig_set_param(port.paramIndex, value)
        const peak = render(n, 100)
        assert.ok(Number.isFinite(peak), `${port.symbol} at ${value}: non-finite output`)
        assert.ok(peak < 64, `${port.symbol} at ${value}: peak ${peak}`)
      }
    }
  })
}
