// tests/jigduck.test.js
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import spec from '../plugins/jigduck/plugin.js'
import { openEditor } from './support.js'

const file = name => readFileSync(new URL('../plugins/jigduck/' + name, import.meta.url))

test('JigDuck curve and playhead agree with the rendered gain through every shape', async () => {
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
    minus: String, onParam: [], onReadings: [], meters: rows => rows.forEach(row => reading(row.reading)) }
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
  // A jagged curve for the drawn shape, sent as the editor sends it.
  const drawn = Array.from({ length: 17 }, (_, i) => i * 37 % 101)
  const message = Uint8Array.from([0x50, 0, ...drawn])
  new Uint8Array(e.memory.buffer, e.jig_state_ptr(), message.length).set(message)
  e.jig_message(message.length)
  render(4800)
  for (let shape = 0; shape < 6; shape++) {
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

function editor () {
  const e = openEditor(file('ui/index.html').toString(), JSON.parse(file('profile.json')))
  const all = e.all()
  const levels = Array.from({ length: 17 }, (_, i) => 100 - 5 * i)
  // Half a second long in a span of one, so that the drawing has to widen the dip to the graph.
  const read = (...points) => e.readings(0, 500, 1000, -1, ...points)
  read(...levels)
  return {
    ...e,
    read,
    levels,
    graph: all.find(n => n.attrs['aria-label'] === 'Dip curve'),
    points: all.filter(n => n.attrs.role === 'slider'),
    buttons: all.filter(n => n.tag === 'button'),
    starts: all.find(n => n.attrs['aria-label'] === 'Start the drawing from a shape'),
    relayed: () => e.sent().filter(m => m.type === 'plugin').map(m => [...m.payload])
  }
}

test('the message bytes and the number of points are the module\'s', () => {
  const [lib, view] = [file('src/lib.rs').toString(), file('ui/view.js').toString()]
  for (const name of ['PAINT', 'COPY']) {
    const letter = lib.match(new RegExp(`const ${name}: u8 = b'(.)'`))[1]
    assert.equal(Number(view.match(new RegExp(`const ${name} = (0x\\w+)`))[1]), letter.charCodeAt(0))
  }
  for (const name of ['POINTS', 'DRAWN']) {
    assert.equal(view.match(new RegExp(`const ${name} = (\\d+)`))[1], lib.match(new RegExp(`const ${name}: usize = (\\d+);`))[1])
  }
  assert.equal(spec.readings.filter(r => r.startsWith('point_')).length, 17)
})

test('the drawing tools are there only for the drawn shape', () => {
  const e = editor()
  assert.ok(e.starts.hidden && e.points.every(p => p.attrs.display === 'none'))
  e.graph.fire('pointerdown', { pointerId: 1, clientX: 300, clientY: 100, preventDefault () {} })
  assert.deepEqual(e.relayed(), [], 'the other shapes are not drawn on')
  e.set('shape', 5)
  assert.ok(!e.starts.hidden && e.points.every(p => p.attrs.display === 'inline'))
  assert.equal(e.points[8].attrs.cx, (56 + 412 / 2).toFixed(1), 'the dip fills the graph')
  assert.equal(e.points[8].attrs['aria-valuetext'], '−7.2 dB at 250 ms')
  assert.equal(e.points[8].attrs['aria-valuemin'], '-12')
})

test('dragging paints every point it passes, and keys set one', () => {
  const e = editor()
  e.set('shape', 5)
  // The stub's graph is 600 by 260 for 480 by 166.
  const at = (i, level) => ({ pointerId: 1, clientX: (56 + 412 * i / 16) * 600 / 480, clientY: (12 + 128 * level / 100) * 260 / 166, preventDefault () {} })
  e.graph.fire('pointerdown', at(4, 100))
  e.graph.fire('pointermove', at(8, 20))
  e.graph.fire('pointermove', at(7, 0))
  e.graph.fire('pointerup', {})
  e.graph.fire('pointermove', at(1, 50))
  assert.deepEqual(e.relayed(), [[0x50, 4, 100], [0x50, 4, 100, 80, 60, 40, 20], [0x50, 7, 0, 20]])
  const k = editor()
  k.set('shape', 5)
  const press = (i, key, shiftKey = false) => k.points[i].fire('keydown', { key, shiftKey, preventDefault () {} })
  press(2, 'ArrowUp')
  press(2, 'ArrowUp')
  press(2, 'ArrowDown', true)
  press(2, 'End')
  press(0, 'ArrowDown')
  assert.deepEqual(k.relayed(), [[0x50, 2, 85], [0x50, 2, 80], [0x50, 2, 81], [0x50, 2, 100], [0x50, 0, 100]], 'a held key goes on from what was asked')
  press(2, 'ArrowRight')
  assert.deepEqual([k.points[2].attrs.tabindex, k.points[3].attrs.tabindex], ['-1', '0'])
  k.buttons[3].fire('click')
  assert.deepEqual(k.relayed().at(-1), [0x53, 3])
})

test('Curve moves the points it bends', () => {
  const e = editor()
  e.set('shape', 5)
  e.set('curve', 100)
  assert.equal(e.points[8].attrs.cx, (56 + 412 * 0.5 ** 4).toFixed(1))
  e.graph.fire('pointerdown', { pointerId: 1, clientX: (56 + 412 / 16) * 600 / 480, clientY: 12 * 260 / 166, preventDefault () {} })
  assert.deepEqual(e.relayed(), [[0x50, 8, 0]])
})
