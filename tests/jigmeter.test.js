// tests/jigmeter.test.js
//
// Binds JigMeter's lists to each other: the profile's ports, the processor's
// descriptors and the Rust parameter table; the Rust readings and the slots
// the editor reads; the profile's targets and the editor's. Then drives the
// built module and the real processor, offline.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigmeter')
const wasmPath = resolve(dir, 'jigmeter.wasm')
const built = existsSync(wasmPath)
const skip = !built && 'run plugins/jigmeter/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')

const tone = (dbfs, hz = 1000, rate = 48000) => n => 10 ** (dbfs / 20) * Math.sin(2 * Math.PI * hz * n / rate)

test('processor, profile and module agree on the parameters', async () => {
  const { name, cls } = await loadProcessor(resolve(dir, 'jigmeter-processor.js'))
  assert.equal(name, profile.registeredName)
  const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
  assert.deepEqual(cls.parameterDescriptors.map(d => [d.name, d.defaultValue, d.minValue, d.maxValue]),
    ports.map(p => [p.symbol, p.default, p.minimum, p.maximum]))
  assert.deepEqual(rustTable(params, 'param').map(p => [p.name, p.index]), ports.map(p => [p.symbol, p.paramIndex]))
})

test('the editor reads the readings in the order the module writes them', () => {
  const written = rustTable(params, 'reading')
  assert.deepEqual(written.map(r => r.index), written.map((_, i) => i), 'contiguous from zero')
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, written.map(r => r.name))
  for (const name of [...view.matchAll(/reading: '(\w+)'|(?<![\w.])r\('(\w+)'\)/g)].map(m => m[1] ?? m[2])) {
    assert.ok(read.includes(name), `the editor reads ${name}, which the module does not write`)
  }
})

test('the editor offers the profile\'s targets', () => {
  const block = view.match(/const TARGETS = \[([\s\S]*?)\n\]/)[1]
  const offered = [...block.matchAll(/value: (\d+), lufs: (-?\d+), label: '([^']+)'/g)]
    .map(m => ({ value: Number(m[1]), lufs: Number(m[2]), label: m[3] }))
  const declared = profile.ports.find(p => p.symbol === 'target').scalePoints
  assert.deepEqual(offered.map(t => [t.value, t.label]), declared.map(s => [s.value, s.label]))
  // The number in each label is the number the editor measures against.
  for (const t of offered) assert.ok(t.label.startsWith(`${t.lufs} LUFS`), t.label)
})

test('the real processor passes audio through and posts one reused snapshot about ten times a second', { skip }, async () => {
  const rate = 48000
  const { cls, posted, sent } = await loadProcessor(resolve(dir, 'jigmeter-processor.js'), { rate })
  const processor = new cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: rate } })
  assert.equal(posted.at(-1).type, 'ready')

  const source = tone(-23)
  const parameters = { reset: new Float32Array([0]), target: new Float32Array([2]) }
  const seconds = 6
  let n = 0
  for (let block = 0; block < seconds * rate / 128; block++) {
    const input = [new Float32Array(128), new Float32Array(128)]
    for (let i = 0; i < 128; i++) input[0][i] = input[1][i] = source(n + i)
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process([input], [output], parameters)
    assert.deepEqual(output, input)
    n += 128
  }

  const snapshots = posted.filter(m => m.type === 'plugin')
  assert.ok(Math.abs(snapshots.length - seconds * 10) <= 1, `${snapshots.length} snapshots`)
  const sentSnapshots = sent.filter(m => m.type === 'plugin')
  for (const s of sentSnapshots) assert.equal(s, sentSnapshots[0], 'one snapshot object, reused')

  const last = snapshots.at(-1).payload
  const integrated = last.readings[5]
  assert.ok(Math.abs(integrated + 23) < 0.1, `integrated ${integrated}`)
  // Earlier snapshots kept their own values: each is a copy, not the live object.
  assert.ok(snapshots[0].payload.readings[5] !== integrated || snapshots.length === 1)
})
