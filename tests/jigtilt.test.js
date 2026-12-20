// tests/jigtilt.test.js
//
// Binds JigTilt's parameters across profile.json, the processor and the
// module, and drives the built module directly. Deterministic: no audio
// device, a seeded generator for input.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, noise, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigtilt')
const wasmPath = resolve(dir, 'jigtilt.wasm')
const built = existsSync(wasmPath)
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const index = Object.fromEntries(profile.ports.map(p => [p.symbol, p.paramIndex]))

async function load () {
  const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {})
  const e = instance.exports
  e.jig_init(48000)
  const frames = e.jig_max_frames()
  const view = ptr => new Float32Array(e.memory.buffer, ptr, frames)
  return { e, frames, input: [0, 1].map(c => view(e.jig_input_ptr(c))), output: [0, 1].map(c => view(e.jig_output_ptr(c))) }
}

/** Gain in dB of a sine at `hz` through the module, once its glide has settled. */
function gainAt (m, hz) {
  const { e, frames, input, output } = m
  let phase = 0
  let sIn = 0
  let sOut = 0
  for (let block = 0; block < 300; block++) {
    for (let i = 0; i < frames; i++) {
      input[0][i] = input[1][i] = 0.25 * Math.sin(phase)
      phase += 2 * Math.PI * hz / 48000
    }
    e.jig_process(frames)
    if (block >= 150) {
      for (let i = 0; i < frames; i++) { sIn += input[0][i] ** 2; sOut += output[0][i] ** 2 }
    }
  }
  return 10 * Math.log10(sOut / sIn)
}

test('processor registers the profile name and the same parameters in the same order', async () => {
  const { name, cls } = await loadProcessor(resolve(dir, 'jigtilt-processor.js'))
  assert.equal(name, profile.registeredName)
  const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
  assert.deepEqual(ports.map(p => p.paramIndex), ports.map((_, i) => i), 'indices contiguous from zero')
  assert.equal(cls.parameterDescriptors.length, ports.length)
  ports.forEach((port, i) => {
    const d = cls.parameterDescriptors[i]
    assert.equal(d.name, port.symbol)
    assert.equal(d.defaultValue, port.default, `${port.symbol} default`)
    assert.equal(d.minValue, port.minimum, `${port.symbol} minimum`)
    assert.equal(d.maxValue, port.maximum, `${port.symbol} maximum`)
  })
})

test('module indices match the Rust param table', async () => {
  const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]),
    profile.ports.map(p => [p.symbol, p.paramIndex]))
})

test('every choice port names every position it allows', () => {
  for (const port of profile.ports.filter(p => p.scalePoints)) {
    assert.deepEqual(port.scalePoints.map(s => s.value), Array.from({ length: port.maximum - port.minimum + 1 }, (_, i) => port.minimum + i), port.symbol)
  }
})

test('built module is bit-transparent at defaults', { skip: !built && 'run plugins/jigtilt/build.sh' }, async () => {
  const { e, frames, input, output } = await load()
  const gen = noise(7)
  for (let block = 0; block < 64; block++) {
    for (const ch of input) for (let i = 0; i < frames; i++) ch[i] = gen()
    e.jig_process(frames)
    assert.deepEqual(Array.from(output[0]), Array.from(input[0]))
    assert.deepEqual(Array.from(output[1]), Array.from(input[1]))
  }
})

test('built module tilts about its pivot and makes sound', { skip: !built && 'run plugins/jigtilt/build.sh' }, async () => {
  const m = await load()
  m.e.jig_set_param(index.pivot, 1000)
  m.e.jig_set_param(index.tilt, 2)
  const at = hz => gainAt(m, hz)
  assert.ok(Math.abs(at(1000)) < 0.1, 'the pivot stays put')
  assert.ok(Math.abs(at(4000) - 4) < 0.6, `two octaves up is +4 dB, got ${at(4000)}`)
  assert.ok(Math.abs(at(250) + 4) < 0.6, `two octaves down is -4 dB, got ${at(250)}`)
})

test('the editor reads the readings the module writes, and mirrors its cuts', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(p => p.name))
  const table = (source, name) => JSON.parse(source.match(new RegExp(`${name}(?:: \\[f64; \\d+\\])? = (\\[[^\\]]*\\])`))[1])
  for (const name of ['LOW_CUTS_HZ', 'HIGH_CUTS_HZ']) assert.deepEqual(table(view, name), table(lib, name), name)
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigtilt/build.sh')
  assert.equal(Number(view.match(/LATENCY_FRAMES = (\d+)/)[1]), 4224)
})

/** The editor's own response(), evaluated against a settings object. */
function editorCurve () {
  const source = view.match(/function response [\s\S]*?\n}\n/)[0]
  const tables = name => JSON.parse(view.match(new RegExp(`${name} = (\\[[^\\]]*\\])`))[1])
  const make = new Function('LOW_CUTS_HZ', 'HIGH_CUTS_HZ', 'CLAMP_DB', `${source}; return response`)
  return make(tables('LOW_CUTS_HZ'), tables('HIGH_CUTS_HZ'), 18)
}

test('the curve the editor draws is the one the module plays', { skip: !built && 'run plugins/jigtilt/build.sh' }, async () => {
  const response = editorCurve()
  for (const settings of [
    { pivot: 1000, tilt: 2, low_cut: 0, high_cut: 0, output: 0 },
    { pivot: 400, tilt: -3, low_cut: 3, high_cut: 2, output: 0 },
    { pivot: 3000, tilt: 1, low_cut: 5, high_cut: 1, output: -3 }
  ]) {
    const m = await load()
    for (const [symbol, value] of Object.entries(settings)) m.e.jig_set_param(index[symbol], value)
    gainAt(m, 1000)
    for (const hz of [80, 250, 1000, 4000, 9000]) {
      const drawn = response(hz, settings)
      assert.ok(Math.abs(gainAt(m, hz) - drawn) < 0.7, `${JSON.stringify(settings)} at ${hz}: module ${gainAt(m, hz)}, drawn ${drawn}`)
    }
  }
})

test('built module reports its latency when linear phase is chosen', { skip: !built && 'run plugins/jigtilt/build.sh' }, async () => {
  const { e, frames, input } = await load()
  assert.equal(e.jig_latency(), 0)
  e.jig_set_param(index.phase, 1)
  for (const ch of input) ch.fill(0)
  for (let block = 0; block < 200; block++) e.jig_process(frames)
  assert.equal(e.jig_latency(), 4224)
  assert.equal(profile.shape.latencyFrames, 0, 'the profile states the default, which is zero latency')
  e.jig_set_param(index.phase, 0)
  for (let block = 0; block < 200; block++) e.jig_process(frames)
  assert.equal(e.jig_latency(), 0)
})
