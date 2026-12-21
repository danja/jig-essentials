// tests/jigcomp.test.js
//
// JigComp's ports and readings are written once, in plugins/jigcomp/plugin.js,
// and generated into profile.json, src/params.rs, the processor and the
// editor (tests/generated.test.js checks those are current). These tests
// check the editor reads what the module writes and mirrors its constants,
// then drive the built module through the real processor, with and without a
// key connected.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigcomp')
const wasmPath = resolve(dir, 'jigcomp.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigcomp/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const dynamics = await readFile(resolve(import.meta.dirname, '../crates/jig-dsp/src/dynamics.rs'), 'utf8')
const RATE = 48000
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
const BAND_COUNT = Number(view.match(/const BAND_COUNT = (\d+)/)[1])

test('profile, Rust table and processor carry the same ports', async () => {
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), ports.map(p => [p.symbol, p.paramIndex]))
  const { name, cls } = await loadProcessor(resolve(dir, 'jigcomp-processor.js'))
  assert.equal(name, profile.registeredName)
  assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
    ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
})

test('every band has the same ports, in the same order, in its own group', () => {
  const keys = b => ports.filter(p => p.group === `Band ${b}`).map(p => p.symbol.replace(`b${b}_`, ''))
  assert.ok(keys(BAND_COUNT).length > 0, 'the editor and the profile agree on the band count')
  assert.equal(keys(BAND_COUNT + 1).length, 0)
  for (let b = 2; b <= BAND_COUNT; b++) assert.deepEqual(keys(b), keys(1))
  // The module finds band k's ports at B1_THRESHOLD + k * stride.
  const stride = ports.findIndex(p => p.symbol === 'b2_threshold') - ports.findIndex(p => p.symbol === 'b1_threshold')
  assert.equal(stride, keys(1).length)
})

test('the editor reads the readings the module writes', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(r => r.name))
  for (let b = 1; b <= BAND_COUNT; b++) {
    for (const key of ['least_gain', 'most_gain', 'level']) assert.ok(read.includes(`b${b}_${key}`))
  }
  for (const name of ['input_peak', 'output_peak', 'sidechain']) assert.ok(read.includes(name))
})

test('the editor draws with the parameters and caps the module uses', async () => {
  const keys = JSON.parse(view.match(/const BAND_KEYS = (\[[^\]]*\])/)[1].replace(/'/g, '"'))
  const symbols = new Set(ports.map(p => p.symbol))
  for (let b = 1; b <= BAND_COUNT; b++) {
    for (const key of keys) assert.ok(symbols.has(`b${b}_${key}`), `b${b}_${key}`)
  }
  const { source, MAX_BOOST_DB, MAX_CUT_DB } = await loadCurves()
  for (const [name, js] of [['MAX_BOOST_DB', MAX_BOOST_DB], ['MAX_CUT_DB', MAX_CUT_DB]]) {
    const rust = Number(dynamics.match(new RegExp(`pub const ${name}: f32 = (-?[\\d.]+);`))[1])
    assert.equal(js, rust, name)
  }
  assert.ok(ui.includes(source.trim()), 'ui/index.html does not inline ui/curves.js')
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigcomp/build.sh')
})

async function start () {
  const loaded = await loadProcessor(resolve(dir, 'jigcomp-processor.js'), { rate: RATE })
  const processor = new loaded.cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  return { processor, ...loaded }
}

function parametersWith (changes = {}) {
  const values = {}
  for (const p of ports) values[p.symbol] = new Float32Array([changes[p.symbol] ?? p.default])
  return values
}

/** Render quanta; `key` null leaves the sidechain input disconnected. */
function render (processor, parameters, quanta, main, key) {
  const out = []
  for (let q = 0; q < quanta; q++) {
    const fill = f => {
      const channel = new Float32Array(128)
      for (let i = 0; i < 128; i++) channel[i] = f(q * 128 + i)
      return [channel, channel.slice()]
    }
    const inputs = [fill(main), key ? fill(key) : []]
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process(inputs, [output], parameters)
    out.push(...output[0])
  }
  return out
}

const peakOf = (samples, from) => samples.slice(from).reduce((m, v) => Math.max(m, Math.abs(v)), 0)

test('the real processor keys from the sidechain only when one is connected', { skip }, async () => {
  const { processor, posted, sent } = await start()
  assert.equal(posted.find(m => m.type === 'ready')?.type, 'ready')
  const parameters = parametersWith({ b1_threshold: -20, b1_ratio: 10 })
  const main = n => 0.05 * Math.sin(2 * Math.PI * 440 * n / RATE)
  const key = n => 0.9 * Math.sin(2 * Math.PI * 100 * n / RATE)

  const alone = render(processor, parameters, 188, main, null)
  assert.ok(Math.abs(peakOf(alone, 12000) - 0.05) < 0.002, 'quiet main, no key: untouched')
  const keyed = render(processor, parameters, 188, main, key)
  assert.ok(peakOf(keyed, 12000) < 0.01, `keyed: ${peakOf(keyed, 12000)}`)

  const snapshots = sent.filter(m => m.type === 'plugin')
  assert.ok(snapshots.length >= 9)
  for (const s of snapshots) assert.equal(s, snapshots[0], 'one snapshot object, reused')
  const last = posted.filter(m => m.type === 'plugin').at(-1).payload.readings
  assert.equal(last[14], 1, 'reports the sidechain as the key')
  assert.ok(last[0] < -15, `band 1 reduction reported: ${last[0]}`)
})

test('lookahead reports the new latency when the delay crossfade ends', { skip }, async () => {
  const { processor, posted } = await start()
  assert.equal(posted.find(m => m.type === 'ready')?.latencyFrames, 0)
  render(processor, parametersWith(), 1, () => 0, null)
  const lookahead = parametersWith({ lookahead: 10, b1_ratio: 1 })
  render(processor, lookahead, 1, () => 0, null)
  assert.equal(posted.filter(m => m.type === 'latency').length, 0)
  render(processor, lookahead, 1, () => 0, null)
  // The stub's currentFrame is zero on every call. The fade has 240 samples.
  assert.deepEqual(posted.filter(m => m.type === 'latency'),
    [{ type: 'latency', latencyFrames: 480, fromFrame: 112 }])
  const impulse = n => Number(n === 0)
  const delayed = render(processor, lookahead, 5, impulse, null)
  assert.equal(delayed.findIndex(value => value !== 0), 480)
  assert.equal(delayed[480], 1)

  render(processor, parametersWith(), 2, () => 0, null)
  assert.equal(posted.filter(m => m.type === 'latency').at(-1)?.latencyFrames, 0)
})
