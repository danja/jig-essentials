// tests/jigvoc.test.js
//
// JigVoc's strip: its constants and curve held to the Rust and the built
// module, and the generated editor run in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigvoc')
const wasmPath = resolve(dir, 'jigvoc.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigvoc/build.sh'
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()
const RATE = 48000

test('the band constants are the Rust ones', () => {
  for (const [symbol, [, hz, q]] of Object.entries(curves.VOICE_BANDS)) {
    const [, rustHz, rustQ] = lib.match(new RegExp(`const ${symbol.toUpperCase()}: \\(f64, f64\\) = \\(([\\d.]+), ([\\d.]+)\\)`))
    assert.deepEqual([hz, q], [Number(rustHz), Number(rustQ)], symbol)
  }
  assert.equal(curves.VOICE_ESS_Q, Number(lib.match(/const ESS_Q: f64 = ([\d.]+);/)[1]))
})

test('the editor reads the readings the module writes and inlines its view', () => {
  assert.deepEqual(JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1]), rustTable(params, 'reading').map(r => r.name))
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigvoc/build.sh')
})

/** Gain in dB of a steady sine, and the last readings. */
async function measure (changes, hz, amplitude) {
  const { cls, posted } = await loadProcessor(resolve(dir, 'jigvoc-processor.js'), { rate: RATE })
  const processor = new cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([changes[p.symbol] ?? p.default])]))
  let [re, im, n] = [0, 0, 0]
  for (let q = 0; q < 375; q++) {
    const input = Float32Array.from({ length: 128 }, (_, i) => amplitude * Math.sin(2 * Math.PI * hz * (q * 128 + i) / RATE))
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process([[input, input.slice()]], [output], values)
    for (let i = 0; i < 128 && q >= 187; i++, n++) {
      const w = 2 * Math.PI * hz * (q * 128 + i) / RATE
      re += output[0][i] * Math.cos(w)
      im += output[0][i] * Math.sin(w)
    }
  }
  return { db: 20 * Math.log10(2 * Math.hypot(re, im) / n / amplitude), readings: posted.filter(m => m.type === 'plugin').at(-1).payload.readings }
}

test('the drawn response is the one the module plays', { skip }, async () => {
  const quiet = { plosive_on: 0, ess_on: 0 }
  // Everything over the threshold by more than Range, so the de-esser is at its deepest.
  const deep = { plosive_on: 0, rumble_on: 0, ess_on: 1, ess_threshold: -60, ess_freq: 4000, ess_range: 12 }
  const cases = [
    [{ ...quiet, rumble_freq: 120 }, 0.05, [40, 80, 120, 500, 5000]],
    [{ ...quiet, rumble_on: 0, mud: -6, warmth: 4, presence: 5, air: -3 }, 0.05, [60, 200, 300, 1000, 3200, 8000]],
    [deep, 0.5, [2500, 4000, 6000]],
    [{ ...deep, ess_mode: 1 }, 0.5, [3000, 4000]]
  ]
  for (const [changes, amplitude, frequencies] of cases) {
    const settings = Object.fromEntries(profile.ports.map(p => [p.symbol, changes[p.symbol] ?? p.default]))
    for (const hz of frequencies) {
      const drawn = curves.voiceGain(hz, settings)
      const { db } = await measure(changes, hz, amplitude)
      assert.ok(Math.abs(db - drawn) < 0.6, `${JSON.stringify(changes)} at ${hz} Hz: plays ${db.toFixed(2)}, draws ${drawn.toFixed(2)}`)
    }
  }
})

test('the plosive guard reports when it acts', { skip }, async () => {
  const at = rustTable(params, 'reading').find(r => r.name === 'plosive_amount').index
  assert.ok((await measure({ rumble_on: 0 }, 60, 0.5)).readings[at] > 0.95)
  assert.equal((await measure({ rumble_on: 0 }, 1000, 0.1)).readings[at], 0)
})

function editor () {
  const e = openEditor(ui, profile)
  const all = e.all()
  const stages = all.filter(n => n.attrs.class === 'stage')
  return {
    ...e,
    /** A stage's switch and what it says. */
    stage: name => {
      const row = stages.find(s => (s.children[0].children[0]?.textContent ?? s.children[0].textContent) === name)
      return { button: row.children[0], says: () => row.children[2].textContent, bar: row.children[1].children[0] }
    },
    order: stages.map(s => s.children[0].children[0]?.textContent ?? s.children[0].textContent),
    handle: start => all.find(n => n.attrs.role === 'button' && n.attrs['aria-label'].startsWith(start)),
    listen: all.find(n => n.tag === 'button' && n.textContent === 'Listen to the de-esser')
  }
}

test('the stages are in signal order, switch, and say what they are doing', () => {
  const e = editor()
  assert.deepEqual(e.order, ['Rumble', 'Plosive guard', 'Gate', 'De-esser', 'Leveller', 'Voice EQ', 'Saturation'])
  assert.equal(e.stage('Rumble').button.attrs['aria-pressed'], 'true')
  assert.equal(e.stage('Rumble').says(), 'cuts below 80 Hz')
  assert.equal(e.stage('Gate').says(), 'passing through', 'off by default')
  e.stage('Gate').button.fire('click')
  assert.deepEqual(e.sent().at(-1), { type: 'parameter', symbol: 'gate_on', value: 1 })
  e.set('gate_on', 1)
  e.readings(-6, -12, 0, 0.5, 0.8)
  assert.equal(e.stage('Gate').says(), 'closed, −12.0 dB')
  assert.equal(e.stage('De-esser').says(), '−6.0 dB')
  assert.equal(e.stage('De-esser').bar.style.width, '25%')
  assert.equal(e.stage('Plosive guard').says(), 'catching, 80%')
  assert.equal(e.stage('Leveller').says(), 'passing through')
  e.set('presence', 3)
  assert.equal(e.stage('Voice EQ').says(), 'presence +3.0 dB')
})

test('handles edit in one gesture, and by keyboard', () => {
  const e = editor()
  const ess = e.handle('De-esser')
  ess.fire('pointerdown', { pointerId: 1, preventDefault () {} })
  ess.fire('pointermove', { pointerId: 1, clientX: 400, clientY: 195 })
  ess.fire('pointerup', { pointerId: 1 })
  const sent = e.sent()
  assert.deepEqual(sent.map(m => m.type), ['gesture', 'gesture', 'parameter', 'parameter', 'gesture', 'gesture'])
  assert.ok(Math.abs(sent[2].value - 2000) < 1)
  assert.ok(sent[3].value > 0 && sent[3].value <= 24)
  const key = (name, press) => { e.handle(name).fire('keydown', { key: press, preventDefault () {} }); return e.sent().at(-1) }
  assert.deepEqual(key('Presence', 'ArrowUp'), { type: 'parameter', symbol: 'presence', value: 0.5 })
  assert.deepEqual(key('Rumble', ' '), { type: 'parameter', symbol: 'rumble_on', value: 0 })
})

test('Listen says that the output is not the voice', () => {
  const e = editor()
  e.listen.fire('click')
  assert.deepEqual(e.sent().at(-1), { type: 'parameter', symbol: 'ess_listen', value: 1 })
  e.set('ess_listen', 1)
  assert.equal(e.listen.attrs['aria-pressed'], 'true')
  assert.ok(e.all().some(n => /^Playing only what the de-esser hears/.test(n.textContent)))
})
