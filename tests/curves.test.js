// tests/curves.test.js
//
// The curves an editor draws live in one shared file, ui/curves.js. This test
// holds its constants to the Rust they mirror and checks the maths directly,
// so a view cannot quietly drift from the module while its plugin test is
// skipped for want of a built wasm.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { loadCurves } from './support.js'

const root = resolve(import.meta.dirname, '..')
const curves = await loadCurves()
const eq = await readFile(resolve(root, 'plugins/jigeq/src/lib.rs'), 'utf8')
const dynamics = await readFile(resolve(root, 'crates/jig-dsp/src/dynamics.rs'), 'utf8')

const number = (source, name, type = 'f32') =>
  Number(source.match(new RegExp(`pub const ${name}: ${type} = (-?[\\d.]+);`))[1])

test('the shared constants are the Rust ones', () => {
  const orders = eq.match(/const ORDERS: \[usize; \d+\] = (\[[^\]]*\])/)[1]
  assert.deepEqual(curves.ORDERS, JSON.parse(orders))
  assert.equal(curves.MAX_BOOST_DB, number(dynamics, 'MAX_BOOST_DB'))
  assert.equal(curves.MAX_CUT_DB, number(dynamics, 'MAX_CUT_DB'))
})

test('the shared curves need no host', () => {
  // loadCurves evaluates the file with `jig` undefined; a pure curve works.
  const bell = { type: 0, freq: 1000, q: 0.71, gain: 9, slope: 1 }
  const get = (_, key) => bell[key]
  assert.ok(Math.abs(curves.bandGain(1, 1000, get) - 9) < 1e-9, 'a bell is at its gain at the centre')
  bell.gain = 0
  for (const hz of [20, 200, 1000, 5000, 20000]) {
    assert.ok(Math.abs(curves.bandGain(1, hz, get)) < 1e-9, `${hz} Hz is flat`)
  }
})

test('every EQ kind stays finite over the audio range', () => {
  for (let type = 0; type <= 6; type++) {
    for (const slope of [0, 2, 5]) {
      const settings = { type, slope, freq: 1000, q: 1, gain: type === 0 ? -12 : 0 }
      const get = (_, key) => settings[key]
      for (const hz of [20, 100, 1000, 10000, 20000]) {
        const gain = curves.bandGain(1, hz, get)
        assert.ok(Number.isFinite(gain), `type ${type} slope ${slope} at ${hz} Hz`)
      }
    }
  }
})

test('the compressor curve applies ratio, knee, lower stage and caps', () => {
  const settings = {
    threshold: -20, ratio: 4, knee: 0, makeup: 0,
    lower_mode: 0, lower_threshold: -120, lower_ratio: 2
  }
  const get = (_, key) => settings[key]
  assert.ok(Math.abs(curves.gainAt(1, 0, get) + 15) < 1e-9, '4:1 above -20 dB gives -15 dB at 0')
  assert.ok(Math.abs(curves.gainAt(1, -40, get)) < 1e-9, 'untouched below threshold')
  settings.lower_threshold = -30
  settings.lower_mode = 2
  settings.lower_ratio = 4
  assert.ok(Math.abs(curves.gainAt(1, -60, get) - 22.5) < 1e-9, 'a lift below the threshold follows its ratio')
  settings.lower_threshold = 0
  settings.lower_mode = 1
  settings.lower_ratio = 10
  assert.ok(Math.abs(curves.gainAt(1, -60, get) - curves.MAX_CUT_DB) < 1e-9, 'expansion cuts no further than the cap')
  settings.lower_mode = 2
  assert.ok(Math.abs(curves.gainAt(1, -60, get) - curves.MAX_BOOST_DB) < 1e-9, 'the lift stops at its cap')
  settings.knee = 12
  settings.lower_mode = 0
  settings.lower_threshold = -120
  for (const level of [-60, -30, -20, -10, 0]) {
    assert.ok(Number.isFinite(curves.gainAt(1, level, get)), `kneed level ${level}`)
  }
})
