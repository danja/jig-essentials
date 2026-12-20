// tests/jigutil.test.js
//
// Binds JigUtil's parameters across profile.json, the processor and the
// module, and drives the built module directly. Deterministic: no audio
// device, a seeded generator for input.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, noise, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigutil')
const wasmPath = resolve(dir, 'jigutil.wasm')
const built = existsSync(wasmPath)
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))

async function load () {
  const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {})
  const e = instance.exports
  e.jig_init(48000)
  const frames = e.jig_max_frames()
  const view = ptr => new Float32Array(e.memory.buffer, ptr, frames)
  return { e, frames, input: [0, 1].map(c => view(e.jig_input_ptr(c))), output: [0, 1].map(c => view(e.jig_output_ptr(c))) }
}

test('processor registers the profile name and the same parameters in the same order', async () => {
  const { name, cls } = await loadProcessor(resolve(dir, 'jigutil-processor.js'))
  assert.equal(name, profile.registeredName)
  const descriptors = cls.parameterDescriptors
  const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
  assert.deepEqual(ports.map(p => p.paramIndex), ports.map((_, i) => i), 'indices contiguous from zero')
  assert.equal(descriptors.length, ports.length)
  ports.forEach((port, i) => {
    const d = descriptors[i]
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

test('built module is bit-transparent at defaults', { skip: !built && 'run plugins/jigutil/build.sh' }, async () => {
  const { e, frames, input, output } = await load()
  const gen = noise(7)
  for (let block = 0; block < 64; block++) {
    for (const ch of input) for (let i = 0; i < frames; i++) ch[i] = gen()
    e.jig_process(frames)
    assert.deepEqual(Array.from(output[0]), Array.from(input[0]))
    assert.deepEqual(Array.from(output[1]), Array.from(input[1]))
  }
})

test('built module delays by the set time, sample-accurately', { skip: !built && 'run plugins/jigutil/build.sh' }, async () => {
  const { e, frames, input, output } = await load()
  e.jig_set_param(8, 10)
  // jig_init is called once only (module-abi.md), so let the 10 ms crossfade
  // to the new delay finish on silence.
  for (const ch of input) ch.fill(0)
  for (let block = 0; block < 40; block++) e.jig_process(frames)
  const out = []
  input[0][0] = 1
  for (let block = 0; block < 8; block++) {
    e.jig_process(frames)
    out.push(...output[0])
    input[0].fill(0)
  }
  assert.equal(out[480], 1)
  assert.equal(out.filter(v => v !== 0).length, 1)
})
