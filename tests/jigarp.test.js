// tests/jigarp.test.js
//
// Binds JigArp's lists to each other: the profile's ports, the processor's
// descriptors, the Rust parameter table and its defaults; the Rust readings
// and the slots the editor reads. Then drives the built module offline with
// held notes to check the 16-step play/rest cycle.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigarp')
const wasmPath = resolve(dir, 'jigarp.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigarp/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
const RATE = 48000
const STEP = 6000 // a sixteenth at 120 BPM

test('processor, profile and module agree on the parameters and their defaults', async () => {
  const { name, cls } = await loadProcessor(resolve(dir, 'jigarp-processor.js'))
  assert.equal(name, profile.registeredName)
  assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
    ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), ports.map(p => [p.symbol, p.paramIndex]))
  const defaults = [...params.match(/pub const PORTS[^=]*= \[([\s\S]*?)\n\];/)[1].matchAll(/\[(-?[\d.]+),/g)].map(m => Number(m[1]))
  assert.deepEqual(defaults, ports.map(p => p.default))
})

test('every scale point is a value the module acts on', () => {
  for (const port of ports.filter(p => p.scalePoints)) {
    for (const point of port.scalePoints) {
      assert.ok(Number.isInteger(point.value), `${port.symbol} ${point.label}`)
      assert.ok(point.value >= port.minimum && point.value <= port.maximum, `${port.symbol} ${point.label}`)
    }
  }
})

test('the editor reads the readings in the order the module writes them', () => {
  const written = rustTable(params, 'reading')
  assert.deepEqual(written.map(r => r.index), written.map((_, i) => i), 'contiguous from zero')
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, written.map(r => r.name))
  for (const name of [...view.matchAll(/reading(?:: |\()'(\w+)'/g)].map(m => m[1])) {
    assert.ok(read.includes(name), `the editor reads ${name}, which the module does not write`)
  }
})

async function start () {
  const loaded = await loadProcessor(resolve(dir, 'jigarp-processor.js'), { rate: RATE })
  const processor = new loaded.cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  return { processor, ...loaded }
}

function parametersWith (changes = {}) {
  const values = {}
  for (const p of ports) values[p.symbol] = new Float32Array([changes[p.symbol] ?? p.default])
  return values
}

test('the built module skips rests in a repeating sixteen-step cycle', { skip }, async () => {
  const { processor, posted } = await start()
  const params = parametersWith({ rest_2: 1, rest_3: 1, rest_16: 1 })
  processor.port.onmessage({ data: { type: 'events', events: [
    { frame: 0, bytes: [0x90, 60, 100] },
    { frame: 0, bytes: [0x90, 64, 100] },
    { frame: 0, bytes: [0x90, 67, 100] }
  ] } })
  const beatsPerFrame = 2 / RATE
  // The worklet stub's currentFrame is zero on every call, so the row frames
  // are block offsets that must be placed on the stream by the caller.
  const ons = []
  for (let frame = 0; frame < 32 * STEP; frame += 128) {
    processor.port.onmessage({ data: { type: 'transport', playing: true,
      frame: 0, beat: frame * beatsPerFrame, beatsPerFrame, beatsPerBar: 4 } })
    processor.process([], [], params)
    for (const m of posted.filter(m => m.type === 'events')) {
      for (let i = 0; i < m.count; i++) {
        const b = m.rows[i * 2 + 1]
        if ((b >> 16 & 0xf0) === 0x90) ons.push([frame + m.rows[i * 2], b >> 8 & 0x7f])
      }
      m.count = 0
    }
  }
  const steps = [...new Set(ons.map(([frame]) => Math.round(frame / STEP)))].sort((a, b) => a - b)
  const expected = Array.from({ length: 32 }, (_, i) => i).filter(k => ![1, 2, 15].includes(k % 16))
  assert.deepEqual(steps, expected)
  // A rest never consumes a note of the underlying pattern.
  const notes = new Map(ons.map(([frame, note]) => [Math.round(frame / STEP), note]))
  assert.deepEqual([...notes].sort((a, b) => a[0] - b[0]).map(([k, n]) => n),
    expected.map(k => [60, 64, 67][k % 3]))
  assert.equal(processor.exports.jig_take_readings(), undefined)
  assert.equal(processor.readingsView[1], 31)
})

test('the editor draws the rest switches with a step grid component', () => {
  assert.match(view, /jig\.components\.stepGrid\(/)
  assert.match(ui, /jig\.components\.stepGrid/)
  assert.equal(ports.filter(p => /^rest_\d+$/.test(p.symbol)).length, 16)
})
