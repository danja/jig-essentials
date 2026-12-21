// tests/jigspect.test.js
//
// The editor's frequency axis and the module's bands must agree: a sine at the
// centre the editor labels for a band must be the loudest at that band in the
// built module's readings. Deterministic: no audio device.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'

const dir = resolve(import.meta.dirname, '../plugins/jigspect')
const wasmPath = resolve(dir, 'jigspect.wasm')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')

test('the editor takes its band count and centres from the same formula as the module', () => {
  assert.match(view, /const BANDS = 128/)
  assert.match(view, /const hzOf = band => 20 \* 1000 \*\* \(\(band \+ 0\.5\) \/ BANDS\)/)
})

test('a sine at the editor\'s centre for a band is loudest in that band', { skip: !existsSync(wasmPath) }, async () => {
  const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {})
  const e = instance.exports
  e.jig_init(48000)
  const frames = e.jig_max_frames()
  const input = [0, 1].map(c => new Float32Array(e.memory.buffer, e.jig_input_ptr(c), frames))
  const hzOf = band => 20 * 1000 ** ((band + 0.5) / 128)
  for (const band of [20, 40, 64, 90, 110]) {
    let phase = 0
    for (let block = 0; block < 200; block++) {
      for (let i = 0; i < frames; i++) {
        input[0][i] = input[1][i] = 0.5 * Math.sin(phase)
        phase += 2 * Math.PI * hzOf(band) / 48000
      }
      e.jig_process(frames)
    }
    e.jig_take_readings()
    const readings = new Float32Array(e.memory.buffer, e.jig_readings_ptr(), 256).slice(0, 128)
    const loudest = readings.indexOf(Math.max(...readings))
    assert.ok(Math.abs(loudest - band) <= 1, `band ${band}: loudest ${loudest}`)
  }
})
