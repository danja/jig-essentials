// tests/jiglimit.test.js
//
// Binds JigLimit's lists to each other: the profile's ports, the processor's
// descriptors, the Rust parameter table and its defaults; the Rust readings
// and the slots the editor reads. Then drives the built module through the
// real processor, offline: latency reported at ready and on change, and the
// ceiling held.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, noise, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jiglimit')
const wasmPath = resolve(dir, 'jiglimit.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jiglimit/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
const RATE = 48000

test('processor, profile and module agree on the parameters and their defaults', async () => {
  const { name, cls } = await loadProcessor(resolve(dir, 'jiglimit-processor.js'))
  assert.equal(name, profile.registeredName)
  assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
    ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), ports.map(p => [p.symbol, p.paramIndex]))
  const defaults = [...params.match(/pub const PORTS[^=]*= \[([\s\S]*?)\n\];/)[1].matchAll(/\[(-?[\d.]+),/g)].map(m => Number(m[1]))
  assert.deepEqual(defaults, ports.map(p => p.default))
})

test('every scale point is a value the module acts on', () => {
  // Stepped ports are read by rounding in the module: their values must be
  // the whole numbers it matches, or the lookahead's milliseconds.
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

/** Instantiate the real processor on the built module. */
async function start () {
  const loaded = await loadProcessor(resolve(dir, 'jiglimit-processor.js'), { rate: RATE })
  const processor = new loaded.cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  return { processor, ...loaded }
}

function parametersWith (changes = {}) {
  const values = {}
  for (const p of ports) values[p.symbol] = new Float32Array([changes[p.symbol] ?? p.default])
  return values
}

function render (processor, parameters, quanta, source) {
  const out = [[], []]
  for (let q = 0; q < quanta; q++) {
    const input = [new Float32Array(128), new Float32Array(128)]
    for (let i = 0; i < 128; i++) {
      const [l, r] = source(q * 128 + i)
      input[0][i] = l
      input[1][i] = r
    }
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process([input], [output], parameters)
    out[0].push(...output[0])
    out[1].push(...output[1])
  }
  return out
}

test('ready reports the latency the profile declares, and only lookahead changes it', { skip }, async () => {
  const { processor, posted } = await start()
  const ready = posted.find(m => m.type === 'ready')
  assert.equal(ready.latencyFrames, profile.shape.latencyFrames)

  const silence = () => [0, 0]
  render(processor, parametersWith(), 2, silence)
  render(processor, parametersWith({ clip_mode: 2, oversampling: 2 }), 2, silence)
  render(processor, parametersWith({ clip_mode: 1, oversampling: 0 }), 2, silence)
  assert.equal(posted.filter(m => m.type === 'latency').length, 0, 'the clipper moves no latency')

  render(processor, parametersWith({ lookahead: 10 }), 2, silence)
  const changes = posted.filter(m => m.type === 'latency')
  assert.equal(changes.length, 1)
  assert.equal(changes[0].latencyFrames, 480 - 1 + 8 + 37)
  assert.equal(typeof changes[0].fromFrame, 'number')
})

test('loud noise through the real processor stays under the ceiling, delayed by the reported latency', { skip }, async () => {
  const { processor, posted, sent } = await start()
  const latency = posted.find(m => m.type === 'ready').latencyFrames
  const [a, b] = [noise(5), noise(6)]
  const ceiling = 10 ** (-1 / 20)

  // Quiet first: a pure delay, sample for sample.
  const quiet = n => [0.1 * Math.sin(n / 10), -0.1 * Math.sin(n / 10)]
  const first = render(processor, parametersWith(), 40, quiet)
  for (let n = latency; n < first[0].length; n++) {
    assert.equal(first[0][n], Math.fround(quiet(n - latency)[0]), `delay at ${n}`)
  }

  const loud = render(processor, parametersWith({ drive: 12 }), 375, () => [a(), b()])
  // Past the drive's 20 ms glide and the start of the noise.
  for (const channel of loud) {
    for (let n = 4800; n < channel.length; n++) assert.ok(Math.abs(channel[n]) <= ceiling, `${n}: ${channel[n]}`)
  }

  const snapshots = sent.filter(m => m.type === 'plugin')
  assert.ok(snapshots.length >= 9, `${snapshots.length} snapshots`)
  for (const s of snapshots) assert.equal(s, snapshots[0], 'one snapshot object, reused')
  const last = posted.filter(m => m.type === 'plugin').at(-1).payload.readings
  assert.ok(last[0] < 0.7, `gain reduction reported: ${last[0]}`)
})

test('auto release recovers more slowly after sustained limiting', { skip }, async () => {
  const recovery = async auto => {
    const { processor, posted } = await start()
    const params = parametersWith({ drive: 12, ceiling: -1, lookahead: 1, release: 100, auto_release: auto })
    const quiet = () => [0.001, 0.001]
    const loud = () => [0.5, 0.5]
    render(processor, params, 400, quiet)
    render(processor, params, 400, loud)
    const snapshots = () => posted.filter(m => m.type === 'plugin')
    const before = snapshots().length
    for (let chunk = 1; chunk <= 40; chunk++) {
      render(processor, params, 38, quiet)
      if (snapshots().length > before + chunk - 2 && snapshots().at(-1).payload.readings[0] > 0.9) return chunk
    }
    return 41
  }
  const fixed = await recovery(0)
  const auto = await recovery(1)
  assert.ok(auto > fixed * 1.4, `fixed recovered in ${fixed} snapshots, auto in ${auto}`)
})

test('the built module and the editor agree on the gain-reduction history', { skip }, async () => {
  const { processor, posted } = await start()
  const params = parametersWith({ drive: 12, ceiling: -1 })
  const quiet = () => [0.001, 0.001]
  const loud = () => [0.5, 0.5]
  for (let i = 0; i < 20; i++) render(processor, params, 38, quiet)
  for (let i = 0; i < 5; i++) render(processor, params, 38, loud)
  for (let i = 0; i < 3; i++) render(processor, params, 38, quiet)
  const readings = posted.filter(m => m.type === 'plugin').at(-1).payload.readings
  const history = readings.slice(6)
  assert.equal(history.length, 24)
  assert.ok(history.slice(0, 16).every(v => v === 0), `earlier quiet snapshots: ${history}`)
  assert.ok(history.slice(16, 22).every(v => v < -1), `loud snapshots: ${history}`)
  assert.ok(history[23] > history[22], 'recovery at the end')
  assert.match(view, /jig\.components\.gainHistory\(/)
  assert.equal(JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1]).length, 30)
})
