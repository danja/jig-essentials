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

const dir = resolve(import.meta.dirname, '../plugins/jigutil')
const wasmPath = resolve(dir, 'jigutil.wasm')
const built = existsSync(wasmPath)
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))

/** Load the processor source with a stub worklet scope and capture its descriptors. */
async function processorDescriptors () {
  const source = await readFile(resolve(dir, 'jigutil-processor.js'), 'utf8')
  let registered = null
  const scope = {
    AudioWorkletProcessor: class { constructor () { this.port = { postMessage () {} } } },
    registerProcessor: (name, cls) => { registered = { name, cls } },
    sampleRate: 48000
  }
  new Function(...Object.keys(scope), source)(...Object.values(scope))
  return registered
}

function noise (seed) {
  let state = seed
  return () => {
    state = (state * 1103515245 + 12345) & 0x7fffffff
    return (state / 0x3fffffff) - 1
  }
}

async function load () {
  const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {})
  const e = instance.exports
  e.jig_init(48000)
  const frames = e.jig_max_frames()
  const view = ptr => new Float32Array(e.memory.buffer, ptr, frames)
  return { e, frames, input: [0, 1].map(c => view(e.jig_input_ptr(c))), output: [0, 1].map(c => view(e.jig_output_ptr(c))) }
}

test('processor registers the profile name and the same parameters in the same order', async () => {
  const { name, cls } = await processorDescriptors()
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

test('module indices match the Rust param table', { skip: !built && 'run plugins/jigutil/build.sh' }, async () => {
  const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
  for (const port of profile.ports) {
    const match = lib.match(new RegExp(`pub const ${port.symbol.toUpperCase()}: u32 = (\\d+);`))
    assert.ok(match, `src/lib.rs has no param::${port.symbol.toUpperCase()}`)
    assert.equal(Number(match[1]), port.paramIndex, port.symbol)
  }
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
  e.jig_init(48000) // apply without a crossfade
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
