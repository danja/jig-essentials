// tests/jigtune.test.js
//
// JigTune's editor draws the pitch heard and the pitch it is moved to, from
// the module's readings. These tests hold its scales to the Rust and run the
// generated editor in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { openEditor, rustTable } from './support.js'

const root = resolve(import.meta.dirname, '..')
const dir = resolve(root, 'plugins/jigtune')
const [lib, params, ui, view, scales] = await Promise.all(
  [`${dir}/src/lib.rs`, `${dir}/src/params.rs`, `${dir}/ui/index.html`, `${dir}/ui/view.js`, `${root}/crates/jig-dsp/src/scale.rs`].map(f => readFile(f, 'utf8')))
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))

const part = (e, name) => e.all().find(n => n.attrs.class === name).attrs.d
const bands = e => e.all().filter(n => n.attrs.class?.startsWith('row-band'))
const hzOf = midi => 440 * 2 ** ((midi - 69) / 12)

test('the editor reads the readings the module writes and is current', () => {
  assert.deepEqual(JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1]), rustTable(params, 'reading').map(r => r.name))
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigtune/build.sh')
})

test('the scales shaded are the ones the module pulls to', () => {
  const lists = text => [...text.matchAll(/\[([\d, ]+)\]/g)].map(m => m[1].split(',').map(Number))
  const rust = lists(scales.match(/pub const SCALES[^=]*=([\s\S]*?)\n\];/)[1])
  const order = lib.match(/const SCALE_OF: \[usize; 8\] = \[([^\]]*)\]/)[1].split(',').map(Number)
  assert.deepEqual(lists(view.match(/const SCALES = \[([\s\S]*?)\n\]/)[1]), order.map(i => rust[i]))
})

test('the trace follows the pitch, breaks in silence, and the figures say it in words', () => {
  const e = openEditor(ui, profile)
  e.readings(hzOf(68.6), 40, 69)
  e.readings(hzOf(68.6), 40, 69)
  assert.deepEqual(e.figure('Pitch heard'), ['A4', `${hzOf(68.6).toFixed(1)} Hz, −40 cents`])
  assert.deepEqual(e.figure('Target'), ['A4', ''])
  assert.equal(e.figure('Correction')[0], '40 cents')
  const y = d => Number(d.match(/,([\d.]+)/)[1])
  const [heard, moved] = [y(part(e, 'heard')), y(part(e, 'curve'))]
  assert.ok(Math.abs(heard - moved - 0.4 * 200 / 14) < 0.11, 'moved up by 0.4 of a row')
  // A silence breaks the line, and a note far away moves the grid to it.
  e.readings(0, 0, -1)
  assert.deepEqual(e.figure('Pitch heard'), ['—', 'no clear pitch'])
  e.readings(hzOf(40), 0, -1)
  assert.deepEqual(e.figure('Target'), ['—', 'no key is held'])
  assert.equal(part(e, 'heard').match(/M/g).length, 2)
  const names = e.all().filter(n => n.tag === 'text').map(n => n.textContent)
  assert.ok(names.includes('E2') && !names.includes('A4'))
  // It holds ten seconds and stays inside the drawing.
  for (let i = 0; i < 150; i++) e.readings(hzOf(40 + 5 * Math.sin(i / 9)), 0, 40)
  const xs = [...part(e, 'heard').matchAll(/[ML]([\d.]+),([\d.]+)/g)].map(m => m.slice(1).map(Number))
  assert.equal(xs.length, 100)
  assert.ok(xs.slice(-1)[0][0] <= 600 && xs.every(([x, y]) => x >= 40 && y >= -20 && y <= 220))
})

test('the scale is shaded for a scale target and not for held notes', () => {
  const e = openEditor(ui, profile)
  const shaded = () => bands(e).filter(n => n.attrs.class === 'row-band in').length
  assert.equal(shaded(), 8, 'two octaves less ten rows of C major from D4')
  e.set('scale', 0)
  assert.equal(shaded(), 14)
  e.set('target', 1)
  assert.equal(shaded(), 0)
})

test('under reduced motion the trace does not scroll', () => {
  const e = openEditor(ui, profile, { reduced: true })
  for (let i = 0; i < 5; i++) e.readings(hzOf(69), 0, 69)
  assert.match(part(e, 'heard'), /^M40,[\d.]+H600$/)
})
