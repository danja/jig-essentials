// tests/jigloop.test.js
//
// JigLoop's buttons through the real processor, as a host presses them, and its
// editor in a stub frame, whose words must follow the module's state.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigloop')
const wasmPath = resolve(dir, 'jigloop.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigloop/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const READINGS = rustTable(await readFile(resolve(dir, 'src/params.rs'), 'utf8'), 'reading').map(r => r.name)

test('a phrase recorded with the buttons repeats, and the readings say so', { skip }, async () => {
  const { cls, posted } = await loadProcessor(resolve(dir, 'jigloop-processor.js'))
  const node = new cls({})
  node.handle({ type: 'init', module: await readFile(wasmPath), sampleRate: 48000 })
  assert.ok(posted.some(m => m.type === 'ready'), JSON.stringify(posted[0]))
  let at = 0
  const signal = n => 0.4 * Math.sin(2 * Math.PI * 375 * n / 48000)
  /** Blocks of 128, the first with `press` held for one quantum, as contract 5.6 has it. */
  function run (blocks, loud, press) {
    const wave = []
    for (let b = 0; b < blocks; b++) {
      const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([p.symbol === press && b === 0 ? 1 : p.default])]))
      const input = Float32Array.from({ length: 128 }, () => loud ? signal(at++) : 0)
      const out = [new Float32Array(128), new Float32Array(128)]
      node.process([[input, input]], [out], values)
      wave.push(...out[0])
    }
    return wave
  }
  const last = () => Object.fromEntries(READINGS.map((n, i) => [n, posted.filter(m => m.type === 'plugin').at(-1).payload.readings[i]]))
  run(10, false)
  run(100, true, 'record')
  const looped = run(200, false, 'record')
  assert.ok(looped.every((y, n) => n % 12800 >= 12800 - 240 || Math.abs(y - signal(n)) < 0.01), 'silence in, the phrase out')
  assert.equal(last().state, 2)
  assert.ok(Math.abs(last().length - 12800 / 48000) < 1e-6)
  const stopped = run(100, false, 'play')
  assert.ok(stopped.slice(300).every(y => y === 0))
  assert.equal(last().state, 3)
})

function editor (changes = {}, params = {}) {
  const e = openEditor(ui, profile)
  for (const [symbol, value] of Object.entries(params)) e.set(symbol, value)
  const show = c => e.readings(...READINGS.map(n => c[n] ?? 0))
  show(changes)
  return {
    ...e,
    show,
    buttons: () => e.all().filter(n => n.tag === 'button' && !n.hidden).map(n => n.textContent),
    says: () => e.all().find(n => n.attrs.role === 'status').textContent
  }
}

test('the buttons say what they will do, and only those with something to do are shown', () => {
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigloop/build.sh')
  const e = editor()
  assert.deepEqual([e.buttons(), e.says()], [['Record'], 'Empty.'])
  const cases = [
    [{ state: 1 }, ['Close the loop', 'Stop', 'Clear'], 'Recording.'],
    [{ state: 2, length: 2 }, ['Overdub', 'Stop', 'Clear'], 'Playing.'],
    [{ state: 2, overdub: 1, undo: 1 }, ['Stop overdubbing', 'Stop', 'Undo overdub', 'Clear'], 'Overdubbing.'],
    [{ state: 3, undo: 2 }, ['Play and overdub', 'Play', 'Bring overdub back', 'Clear'], 'Stopped.'],
    [{ state: 0, undo: 3 }, ['Record', 'Undo clear'], 'Empty.']
  ]
  for (const [readings, buttons, says] of cases) {
    e.show(readings)
    assert.deepEqual([e.buttons(), e.says()], [buttons, says])
  }
  const bar = editor({ waiting: 1 }, { sync: 2 })
  assert.deepEqual([bar.buttons(), bar.says()], [['Do not wait'], 'Waiting for the next bar to record.'])
})

test('pressing a button is a trigger, not a value', () => {
  const e = editor({ state: 2, undo: 1 })
  for (const n of e.all().filter(n => n.tag === 'button')) n.fire('click')
  assert.deepEqual(e.sent(), ['record', 'play', 'undo', 'clear'].map(symbol => ({ type: 'trigger', symbol })))
})
