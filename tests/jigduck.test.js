// tests/jigduck.test.js
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import spec from '../plugins/jigduck/plugin.js'

const file = name => readFileSync(new URL('../plugins/jigduck/' + name, import.meta.url))

test('JigDuck curve and playhead agree with the rendered gain through all five shapes', async () => {
  const { instance } = await WebAssembly.instantiate(file('jigduck.wasm'))
  const e = instance.exports
  e.jig_init(48000)
  const floats = (ptr, count) => new Float32Array(e.memory.buffer, ptr, count)
  const readings = floats(e.jig_readings_ptr(), spec.readings.length)
  const output = floats(e.jig_output_ptr(0), e.jig_max_frames())
  floats(e.jig_input_ptr(0), e.jig_max_frames()).fill(1)
  const params = Object.fromEntries(spec.ports.map(p => [p.symbol, p.default]))
  function set (symbol, value) {
    const index = spec.ports.findIndex(p => p.symbol === symbol)
    assert.ok(index >= 0)
    params[symbol] = value
    e.jig_set_param(index, value)
  }
  const reading = name => {
    assert.ok(spec.readings.includes(name))
    return readings[spec.readings.indexOf(name)]
  }
  const node = () => ({ append () {}, setAttribute (key, value) { this[key] = value } })
  const jig = { params, reading, svg: node, el: node, $: node, fixed: String,
    onParam: [], onReadings: [], meters: rows => rows.forEach(row => reading(row.reading)) }
  const { gainAt, cursor, path } = new Function('jig', 'PORTS',
    file('ui/view.js') + '\nreturn { gainAt, cursor, path }')(jig, spec.ports)
  function render (frames) {
    e.jig_process(frames)
    e.jig_take_readings()
    jig.onReadings.forEach(f => f())
  }
  set('trigger_source', 2)
  set('length', 5)
  set('depth', 48)
  for (let shape = 0; shape < 5; shape++) {
    set('shape', shape)
    for (const curve of [-100, 0, 100]) {
      set('curve', curve)
      e.jig_midi(144, 60, 100)
      for (let n = 0; n < 1200; n += 48) {
        render(48)
        assert.equal(reading('duration_ms'), 25)
        assert.ok(Math.abs(cursor.x1 - (56 + 412 * (n + 47) / 1200)) < 0.001)
        for (let i = 0; i < 48; i++) {
          const actual = 20 * Math.log10(output[i])
          assert.ok(Math.abs(actual - gainAt((n + i) / 48, 25, params)) < 0.1)
        }
      }
      assert.doesNotMatch(path.d, /NaN|Infinity/)
      render(1)
      assert.equal(cursor.display, 'none')
    }
  }
  set('trigger_source', 0)
  set('division', 4)
  set('length', 100)
  set('offset', 10)
  e.jig_transport(1, 17.125, 1 / 24000, 4)
  render(1)
  assert.equal(reading('span_ms'), 125)
  assert.equal(reading('duration_ms'), 500)
  assert.equal(reading('elapsed_ms'), 52.5)
  e.jig_transport(0, 0, 0, 4)
  render(1)
  assert.equal(cursor.display, 'none')
})
