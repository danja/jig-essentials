// tests/jigglue.test.js
//
// Binds JigGlue's parameters across profile.json, the processor and the
// module, holds the stepped tables in src/lib.rs to the labels in plugin.js,
// and drives the built module directly. Deterministic: no audio device.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigglue')
const wasmPath = resolve(dir, 'jigglue.wasm')
const built = existsSync(wasmPath)
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const index = Object.fromEntries(profile.ports.map(p => [p.symbol, p.paramIndex]))
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)

async function load () {
  const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {})
  const e = instance.exports
  e.jig_init(48000)
  const frames = e.jig_max_frames()
  const view = ptr => new Float32Array(e.memory.buffer, ptr, frames)
  return { e, frames, input: [0, 1].map(c => view(e.jig_input_ptr(c))), output: [0, 1].map(c => view(e.jig_output_ptr(c))) }
}

/** Gain in dB of a 1 kHz sine of amplitude `amp`, once it has settled. */
function gainOf (m, amp) {
  const { e, frames, input, output } = m
  let [phase, sIn, sOut] = [0, 0, 0]
  for (let block = 0; block < 600; block++) {
    for (let i = 0; i < frames; i++) {
      input[0][i] = input[1][i] = amp * Math.sin(phase)
      phase += 2 * Math.PI * 1000 / 48000
    }
    e.jig_process(frames)
    if (block >= 300) for (let i = 0; i < frames; i++) { sIn += input[0][i] ** 2; sOut += output[0][i] ** 2 }
  }
  return 10 * Math.log10(sOut / sIn)
}

test('processor registers the profile name and the same parameters in the same order', async () => {
  const { name, cls } = await loadProcessor(resolve(dir, 'jigglue-processor.js'))
  assert.equal(name, profile.registeredName)
  assert.deepEqual(ports.map(p => p.paramIndex), ports.map((_, i) => i), 'indices contiguous from zero')
  assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
    ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), ports.map(p => [p.symbol, p.paramIndex]))
})

test('the stepped tables in the module are the labels on the ports', () => {
  const table = name => JSON.parse(lib.match(new RegExp(`const ${name}: \\[f(?:32|64); \\d+\\] = (\\[[^\\]]*\\])`))[1])
  const labels = symbol => profile.ports.find(p => p.symbol === symbol).scalePoints.map(s => s.label)
  assert.deepEqual(table('RATIOS').map(r => `${r}:1`), labels('ratio'))
  assert.deepEqual(table('ATTACKS_MS').map(t => `${t} ms`), labels('attack'))
  assert.deepEqual(table('KEY_HIGH_PASS_HZ').map(h => h ? `${h} Hz` : 'Off'), labels('key_hpf'))
  const releases = labels('release')
  assert.deepEqual(table('RELEASES_MS').slice(0, 4).map(t => `${t / 1000} s`), releases.slice(0, 4))
  assert.equal(releases[4], 'Auto')
  for (const port of profile.ports.filter(p => p.scalePoints)) {
    assert.deepEqual(port.scalePoints.map(s => s.value), Array.from({ length: port.maximum - port.minimum + 1 }, (_, i) => port.minimum + i), port.symbol)
  }
})

test('the editor reads the readings the module writes', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(p => p.name))
})

test('built module compresses above the threshold and leaves what is below it', { skip: !built && 'run plugins/jigglue/build.sh' }, async () => {
  const set = async amp => {
    const m = await load()
    m.e.jig_set_param(index.threshold, -20)
    m.e.jig_set_param(index.ratio, 1)
    return gainOf(m, amp)
  }
  // -40 dB is well under the knee; -8 dB is 12 over at 4:1, which is 9 dB of reduction.
  assert.ok(Math.abs(await set(0.01)) < 0.01)
  const loud = await set(10 ** (-8 / 20))
  assert.ok(Math.abs(loud + 9) < 0.5, `${loud}`)
})

test('built module reports no latency', { skip: !built && 'run plugins/jigglue/build.sh' }, async () => {
  assert.equal((await load()).e.jig_latency(), 0)
})
