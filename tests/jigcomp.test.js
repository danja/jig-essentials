// tests/jigcomp.test.js
//
// JigComp's ports are written once, in plugins/jigcomp/ports.js, and copied
// by it into profile.json, src/params.rs and the processor. These tests check
// every copy is current, that the editor reads the readings the module
// writes and mirrors its constants, and then drive the built module through
// the real processor, with and without a key connected.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, rustTable } from './support.js'
import { ports, BAND_COUNT } from '../plugins/jigcomp/ports.js'

const dir = resolve(import.meta.dirname, '../plugins/jigcomp')
const wasmPath = resolve(dir, 'jigcomp.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigcomp/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const dynamics = await readFile(resolve(import.meta.dirname, '../crates/jig-dsp/src/dynamics.rs'), 'utf8')
const RATE = 48000

test('profile, Rust table and processor are the ports ports.js writes', async () => {
  const list = ports()
  assert.deepEqual(profile.ports, list, 'profile.json: run node plugins/jigcomp/ports.js')
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), list.map(p => [p.symbol, p.paramIndex]))
  const defaults = JSON.parse(params.match(/pub const DEFAULTS: \[f32; param::COUNT\] = (\[[^\]]*\]);/)[1])
  assert.deepEqual(defaults, list.map(p => p.default))
  const { name, cls } = await loadProcessor(resolve(dir, 'jigcomp-processor.js'))
  assert.equal(name, profile.registeredName)
  assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
    list.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
})

test('every band has the same ports, in the same order, in its own group', () => {
  const list = ports()
  const keys = b => list.filter(p => p.group === `Band ${b}`).map(p => p.symbol.replace(`b${b}_`, ''))
  for (let b = 2; b <= BAND_COUNT; b++) assert.deepEqual(keys(b), keys(1))
  // The module finds band k's ports at B1_THRESHOLD + k * stride.
  const stride = list.findIndex(p => p.symbol === 'b2_threshold') - list.findIndex(p => p.symbol === 'b1_threshold')
  assert.equal(stride, keys(1).length)
})

test('the editor reads the readings the module writes', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[\s\S]*?\])/)[1].replace(/'/g, '"'))
  const consts = Object.fromEntries([...lib.match(/pub mod reading \{([\s\S]*?)\n\}/)[1]
    .matchAll(/pub const (\w+): usize = (\d+);/g)].map(m => [m[1], Number(m[2])]))
  assert.equal(read.length, consts.COUNT)
  for (let b = 1; b <= BAND_COUNT; b++) {
    const at = (b - 1) * consts.PER_BAND
    assert.equal(read[at + consts.BAND_LEAST_GAIN], `b${b}_least_gain`)
    assert.equal(read[at + consts.BAND_MOST_GAIN], `b${b}_most_gain`)
    assert.equal(read[at + consts.BAND_LEVEL], `b${b}_level`)
  }
  assert.equal(read[consts.INPUT_PEAK], 'input_peak')
  assert.equal(read[consts.OUTPUT_PEAK], 'output_peak')
  assert.equal(read[consts.SIDECHAIN], 'sidechain')
})

test('the editor draws with the parameters and caps the module uses', () => {
  const keys = JSON.parse(ui.match(/const BAND_KEYS = (\[[^\]]*\])/)[1].replace(/'/g, '"'))
  const symbols = new Set(ports().map(p => p.symbol))
  for (let b = 1; b <= BAND_COUNT; b++) {
    for (const key of keys) assert.ok(symbols.has(`b${b}_${key}`), `b${b}_${key}`)
  }
  for (const name of ['MAX_BOOST_DB', 'MAX_CUT_DB']) {
    const rust = Number(dynamics.match(new RegExp(`pub const ${name}: f32 = (-?[\\d.]+);`))[1])
    const js = Number(ui.match(new RegExp(`const ${name} = (-?[\\d.]+)`))[1])
    assert.equal(js, rust, name)
  }
})

async function start () {
  const loaded = await loadProcessor(resolve(dir, 'jigcomp-processor.js'), { rate: RATE })
  const processor = new loaded.cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  return { processor, ...loaded }
}

function parametersWith (changes = {}) {
  const values = {}
  for (const p of ports()) values[p.symbol] = new Float32Array([changes[p.symbol] ?? p.default])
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
