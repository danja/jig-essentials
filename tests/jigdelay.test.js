// tests/jigdelay.test.js
//
// JigDelay's editor draws its repeats from ui/curves.js and sets the time by
// tapping. These tests hold the drawn repeats against the built module's
// impulse response, and run the generated editor in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigdelay')
const wasmPath = resolve(dir, 'jigdelay.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigdelay/build.sh'
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()
const RATE = 48000

test('the editor reads the readings the module writes and inlines its sources', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(r => r.name))
  assert.ok(ui.includes(curves.source.trim()), 'ui/index.html does not inline ui/curves.js')
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigdelay/build.sh')
})

test('the beat times are the Rust ones', () => {
  const list = text => text.split(',').map(t => t.split('/').map(Number).reduce((a, b) => a / b))
  assert.deepEqual(list(view.match(/const BEATS = \[([^\]]*)\]/)[1]), list(lib.match(/const BEATS: \[f64; 15\] = \[([^\]]*)\]/)[1]))
})

test('the drawn repeats are the ones the module plays', { skip }, async () => {
  const cases = [
    { mode: 0, left: 100, right: 150, feedback: 50 },
    { mode: 1, left: 100, right: 150, feedback: 70 },
    { mode: 2, left: 100, right: 130, feedback: 60 },
    { mode: 2, left: 100, right: 100, feedback: 60 }
  ]
  for (const c of cases) {
    const { cls } = await loadProcessor(resolve(dir, 'jigdelay-processor.js'), { rate: RATE })
    const processor = new cls({})
    processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
    const set = { mode: c.mode, sync: 0, time_ms: c.left, right_mode: 1, right_ms: c.right, feedback: c.feedback, low_cut: 20, high_cut: 20000, mix: 100 }
    const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([set[p.symbol] ?? p.default])]))
    const heard = [[], []]
    const settle = RATE // the times glide from the default, a half-sample per sample
    for (let n = 0; n < settle + 0.6 * RATE; n += 128) {
      const from = Math.ceil(settle / 128) * 128
      const input = new Float32Array(128)
      if (n === from) input[0] = 1
      const output = [new Float32Array(128), new Float32Array(128)]
      processor.process([[input, input]], [output], values)
      if (n < from) continue
      for (const side of [0, 1]) {
        output[side].forEach((v, i) => { if (Math.abs(v) > 0.004) heard[side].push({ at: (n - from + i) / RATE * 1000, gain: v }) })
      }
    }
    for (const side of [0, 1]) {
      const drawn = curves.echoes(c, 590).filter(e => e.side === side)
      assert.ok(drawn.length >= 2)
      const got = heard[side].filter(e => e.at <= 590)
      assert.equal(got.length, drawn.length, JSON.stringify({ c, side, got, drawn }))
      drawn.forEach((e, i) => {
        assert.ok(Math.abs(got[i].at - e.at) < 0.05, `${JSON.stringify(c)}: at ${got[i].at}, drawn ${e.at}`)
        assert.ok(Math.abs(got[i].gain - e.gain) < 0.01, `${JSON.stringify(c)}: ${got[i].gain}, drawn ${e.gain}`)
      })
    }
  }
})

function editor () {
  const e = openEditor(ui, profile)
  const all = e.all()
  return {
    ...e,
    button: all.find(n => n.tag === 'button'),
    status: all.find(n => n.attrs.role === 'status'),
    summary: all.find(n => n.tag === 'p'),
    bars: all.filter(n => n.tag === 'path').map(n => n.attrs)
  }
}

test('the generated editor draws the repeats and says them in words', () => {
  const e = editor()
  // The defaults: a quarter note, at 120 until the module says.
  assert.equal(e.summary.textContent, `Stereo: a repeat every 500 ms; each repeat ${(-20 * Math.log10(0.35)).toFixed(1)} dB quieter than the last.`)
  e.readings(600, 900)
  assert.equal(e.summary.textContent.split(';')[0], 'Stereo: repeats every 600 ms on the left, 900 ms on the right')
  e.set('mode', 1)
  assert.match(e.summary.textContent, /^Ping-pong: left after 600 ms, then right 900 ms later, and so on;/)
  e.set('feedback', 105)
  assert.match(e.summary.textContent, /grow until they are held in check/)
  const ys = e.bars.flatMap(b => [...b.d.matchAll(/V([\d.]+)/g)].map(m => Number(m[1])))
  assert.ok(ys.length > 3 && ys.every(y => y >= 0 && y <= 160))
  e.set('freeze', 1)
  assert.match(e.summary.textContent, /frozen/)
})

test('tapping sets a free time, by pointer or key, and starts again after a pause or a change', () => {
  const e = editor()
  const times = () => e.sent().filter(m => m.symbol === 'time_ms' && m.type === 'parameter').map(m => Math.round(m.value))
  e.button.fire('pointerdown', { timeStamp: 1000 })
  e.button.fire('click', { detail: 1, timeStamp: 1080 })
  assert.deepEqual(e.sent(), [], 'one tap says nothing, and its click is not a second')
  e.button.fire('pointerdown', { timeStamp: 1500 })
  assert.deepEqual(e.sent().map(m => [m.type, m.symbol, m.phase ?? m.value]),
    [['gesture', 'time_ms', 'begin'], ['parameter', 'sync', 0], ['parameter', 'time_ms', 500], ['gesture', 'time_ms', 'end']])
  e.set('sync', 0)
  e.button.fire('click', { detail: 0, timeStamp: 2020 })
  assert.deepEqual(times(), [500, 510], 'a key taps too, and the taps are averaged')
  assert.equal(e.status.textContent, 'Tapped 510 ms (118 a minute).')
  e.button.fire('pointerdown', { timeStamp: 2320 })
  assert.equal(times().at(-1), 300, 'a new tempo is taken from its first gap')
  e.button.fire('pointerdown', { timeStamp: 20000 })
  assert.equal(times().length, 3, 'a long pause starts again')
  let stopped = false
  e.button.fire('keydown', { repeat: true, preventDefault () { stopped = true } })
  assert.ok(stopped, 'a held key does not tap again')
})
