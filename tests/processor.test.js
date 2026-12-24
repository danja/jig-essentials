// tests/processor.test.js
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { loadProcessor } from './support.js'

const file = (name, path) => new URL('../plugins/' + name + '/' + path, import.meta.url)
async function start (name, init = {}) {
  const { cls, posted } = await loadProcessor(file(name, name + '-processor.js'))
  const p = new cls()
  p.handle({ type: 'init', module: readFileSync(file(name, name + '.wasm')), ...init })
  assert.equal(posted.at(-1).type, 'ready')
  return { p, posted }
}

function loop (p, edge) {
  const end = 1.375
  p.handle({ type: 'transport', playing: true, frame: 0, beat: end - edge / 24000,
    beatsPerFrame: 1 / 24000, loop: { start: 0, end } })
}

for (const edge of [64, 64.25]) {
  test('JigArp plays the loop start at the first sample on or after ' + edge, async () => {
    const { p, posted } = await start('jigarp')
    loop(p, edge)
    p.handle({ type: 'events', events: [{ frame: 0, bytes: [144, 60, 100] }] })
    p.process([], [], {})
    const events = posted.find(m => m.type === 'events')
    assert.equal(events.count, 1)
    assert.equal(events.rows[0], Math.ceil(edge))
    assert.equal(events.rows[1] >> 16 & 240, 144)
  })

  test('JigDuck preserves fractional time and input across loop at ' + edge, async () => {
    const { p } = await start('jigduck')
    loop(p, edge)
    const input = Float32Array.from({ length: 128 }, (_, i) => (i + 1) / 128)
    const y = new Float32Array(128)
    p.process([[input]], [[y]], {})
    for (let i = 0; i < y.length; i++) {
      const t = i < edge ? 9000 + i - edge : i - edge
      const x = Math.min(1, t / 72)
      const db = -12 * (1 - t / 12000) ** 2 * x * x * (3 - 2 * x)
      assert.ok(Math.abs(y[i] - input[i] * 10 ** (db / 20)) < 1e-5, 'frame ' + i)
    }
  })
}

for (const [name, key] of [['jiggm', 'bank'], ['jigsampler', 'sample'], ['jigchop', 'break'], ['jigir', 'ir']]) {
  test(name + ' reports a rejected restore and saves the shipped fallback', async () => {
    const shipped = Uint8Array.from(readFileSync(file(name, key === 'bank' ? 'default.sf2' : 'default.wav'))).buffer
    const { p, posted } = await start(name, { assets: { [key]: shipped }, state: { [key]: new ArrayBuffer(4) } })
    assert.deepEqual(posted.map(m => m.type), ['error', 'ready'])
    assert.equal(posted[0].phase, 'asset')
    assert.equal(posted[0].fatal, false)
    assert.match(posted[0].message, /shipped/)
    p.handle({ type: 'stateRequest', token: 1 })
    assert.deepEqual(posted.at(-1).state[key], shipped)
  })
}

test('JigDenoise reports an incompatible profile and accepts a valid round trip', async () => {
  const { p, posted } = await start('jigdenoise')
  p.handle({ type: 'stateRequest', token: 1 })
  const { state } = posted.at(-1)
  const restored = await start('jigdenoise', { state })
  assert.deepEqual(restored.posted.map(m => m.type), ['ready'])
  const changed = await start('jigdenoise', { state, sampleRate: 44100 })
  assert.equal(changed.posted[0].phase, 'state')
  assert.equal(changed.posted[0].fatal, false)
})

test('JigGM restores its in-place bank after a bad replacement and on reopen', async () => {
  // Insert a single preset header before the terminal record in the empty bank.
  const empty = readFileSync(file('jiggm', 'default.sf2'))
  const header = empty.indexOf('phdr')
  const bank = Buffer.concat([empty.subarray(0, header + 8), Buffer.alloc(38), empty.subarray(header + 8)])
  for (const at of [4, bank.indexOf('pdta') - 4, header + 4]) bank.writeUInt32LE(bank.readUInt32LE(at) + 38, at)
  const { p, posted } = await start('jiggm', { state: { bank } })
  function presets (processor) {
    processor.exports.jig_take_readings()
    return processor.readingsView[1]
  }
  assert.equal(presets(p), 1)
  p.handle({ type: 'loadAsset', key: 'bank', bytes: new ArrayBuffer(20) })
  assert.equal(posted.at(-1).phase, 'asset')
  assert.equal(presets(p), 1)
  p.handle({ type: 'stateRequest', token: 2 })
  const { state } = posted.at(-1)
  assert.deepEqual(Buffer.from(state.bank), bank)
  assert.equal(presets((await start('jiggm', { state })).p), 1)
})

for (const [name, symbol, value, latency] of [
  ['jigpitch', 'quality', 0, 480],
  ['jigtilt', 'phase', 1, 4224],
  ['jigtune', 'formants', 1, 2047]
]) {
  test(name + ' announces a delayed latency change without further automation', async () => {
    const { p, posted } = await start(name)
    const audio = [[new Float32Array(128), new Float32Array(128)]]
    p.process(audio, audio, {})
    const changes = []
    for (let frame = 0; frame < 48000; frame += 128) {
      p.process(audio, audio, { [symbol]: [value] })
      for (const message of posted.splice(0)) {
        if (message.type !== 'latency') continue
        assert.equal(message.latencyFrames, latency)
        // The worklet stub's currentFrame is zero on every call.
        assert.ok(message.fromFrame >= 0 && message.fromFrame < 128)
        changes.push(frame + message.fromFrame)
      }
    }
    assert.equal(changes.length, 1)
    assert.ok(changes[0] > 128)
    if (name === 'jigtune') assert.equal(changes[0], 2047)
  })
}
