// tests/jigeq.test.js
//
// JigEQ's ports are written once, in plugins/jigeq/plugin.js, and generated
// into profile.json, src/params.rs, the processor and the editor. These tests
// check the copies agree, then drive the built module through the real
// processor: the curve the editor draws must be the one the module plays,
// and a change of phase mode must be reported as a change of latency.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigeq')
const wasmPath = resolve(dir, 'jigeq.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigeq/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const RATE = 48000
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)

test('profile, Rust table, processor and editor carry the same ports', async () => {
  assert.deepEqual(ports.map(p => p.paramIndex), ports.map((_, i) => i), 'indices contiguous from zero')
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), ports.map(p => [p.symbol, p.paramIndex]))
  const { name, cls } = await loadProcessor(resolve(dir, 'jigeq-processor.js'))
  assert.equal(name, profile.registeredName)
  assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
    ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
  const editor = JSON.parse(ui.match(/const PORTS = (\[.*\])\n/)[1])
  assert.deepEqual(editor.map(p => [p.symbol, p.default, p.minimum, p.maximum]),
    ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
})

test('the editor reads the readings the module writes, and mirrors its slopes', async () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(p => p.name))
  const { source } = await loadCurves()
  const orders = s => s.match(/ORDERS(?:: \[usize; \d+\])? = (\[[^\]]*\])/)[1]
  assert.deepEqual(JSON.parse(orders(source)), JSON.parse(orders(lib)))
  assert.ok(ui.includes(source.trim()), 'ui/index.html does not inline ui/curves.js')
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigeq/build.sh')
})

/** The shared bandGain, evaluated against a settings object. */
async function editorCurve (settings) {
  const { bandGain } = await loadCurves()
  return (band, hz) => bandGain(band, hz, (_, key) => settings[key])
}

async function start () {
  const loaded = await loadProcessor(resolve(dir, 'jigeq-processor.js'), { rate: RATE })
  const processor = new loaded.cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  return { processor, ...loaded }
}

function parametersWith (changes) {
  const values = {}
  for (const p of ports) values[p.symbol] = new Float32Array([changes[p.symbol] ?? p.default])
  return values
}

/** Steady-state gain in dB of a sine through the processor, read by
 * correlation over whole cycles after the settings have glided in. */
function measure (processor, parameters, hz) {
  const quanta = 375 // one second
  const from = 24000
  let [re, im, n] = [0, 0, 0]
  for (let q = 0; q < quanta; q++) {
    const input = new Float32Array(128)
    for (let i = 0; i < 128; i++) input[i] = 0.25 * Math.sin(2 * Math.PI * hz * (q * 128 + i) / RATE)
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process([[input, input.slice()], []], [output], parameters)
    for (let i = 0; i < 128; i++) {
      const t = q * 128 + i
      if (t < from) continue
      re += output[0][i] * Math.cos(2 * Math.PI * hz * t / RATE)
      im += output[0][i] * Math.sin(2 * Math.PI * hz * t / RATE)
      n++
    }
  }
  return 20 * Math.log10(2 * Math.hypot(re, im) / n / 0.25)
}

const SETTINGS = [
  { type: 0, freq: 1000, gain: 9, q: 2, slope: 1 },
  { type: 0, freq: 8000, gain: -12, q: 0.7, slope: 1 },
  { type: 1, freq: 150, gain: 6, q: 0.71, slope: 1 },
  { type: 2, freq: 6000, gain: -8, q: 0.71, slope: 1 },
  { type: 3, freq: 120, gain: 0, q: 0.71, slope: 2 },
  { type: 4, freq: 5000, gain: 0, q: 1.2, slope: 3 },
  { type: 6, freq: 2000, gain: 0, q: 1, slope: 1 }
]

test('the curve the editor draws is the one the module plays', { skip }, async () => {
  for (const settings of SETTINGS) {
    const { processor } = await start()
    const changes = { b3_on: 1 }
    for (const [key, v] of Object.entries(settings)) changes[`b3_${key}`] = v
    const parameters = parametersWith(changes)
    const drawn = await editorCurve(settings)
    for (const hz of [60, 200, 700, 1500, 3000, 6000, 12000]) {
      const expected = drawn(3, hz)
      if (expected < -30) continue
      const got = measure(processor, parameters, hz)
      // The matched design keeps within 1 dB of the analogue (eq.rs tests).
      assert.ok(Math.abs(got - expected) < 1, `${JSON.stringify(settings)} at ${hz} Hz: plays ${got.toFixed(2)}, draws ${expected.toFixed(2)}`)
    }
  }
})

test('switching to linear phase reports its latency, and back', { skip }, async () => {
  const { processor, posted } = await start()
  assert.equal(posted.find(m => m.type === 'ready').latencyFrames, 0)
  const run = parameters => processor.process([[new Float32Array(128), new Float32Array(128)], []],
    [[new Float32Array(128), new Float32Array(128)]], parameters)
  run(parametersWith({ phase: 1 }))
  assert.equal(posted.filter(m => m.type === 'latency').at(-1)?.latencyFrames, 2176)
  run(parametersWith({ phase: 2 }))
  assert.equal(posted.filter(m => m.type === 'latency').at(-1)?.latencyFrames, 8320)
  run(parametersWith({ phase: 0 }))
  assert.equal(posted.filter(m => m.type === 'latency').at(-1)?.latencyFrames, 0)
})
