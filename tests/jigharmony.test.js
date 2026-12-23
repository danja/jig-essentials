// tests/jigharmony.test.js
//
// JigHarmony's editor shows the note heard and each voice's note on the shared
// keyboard and as text. These tests run the generated editor in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigharmony')
const [params, ui, view] = await Promise.all(['src/params.rs', 'ui/index.html', 'ui/view.js'].map(f => readFile(resolve(dir, f), 'utf8')))
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))

/** The marks on the keyboard, as { mark, x, y }. */
const marks = e => e.all().filter(n => n.attrs.class?.startsWith('mark') && n.attrs.class !== 'mark off').map(n => {
  const [x, y] = n.attrs.transform.match(/-?[\d.]+/g).map(Number)
  return { mark: n.children[1].textContent, x, y }
})

test('the editor reads the readings the module writes and is current', () => {
  assert.deepEqual(JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1]), rustTable(params, 'reading').map(r => r.name))
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigharmony/build.sh')
})

test('the notes are on the keyboard and in words', () => {
  const e = openEditor(ui, profile)
  assert.deepEqual(e.figure('Heard'), ['—', 'nothing yet'])
  assert.deepEqual(e.figure('Voice 1'), ['—', 'waiting for a note'])
  assert.deepEqual(e.figure('Voice 2'), ['—', 'off'])
  assert.deepEqual(marks(e), [])
  e.set('v2_on', 1)
  // D4, 30 cents sharp, with a third above and a third below that carry the 30 cents.
  e.readings(440 * 2 ** ((62.3 - 69) / 12), 65.3, 59.3, -1, -1)
  assert.deepEqual(e.figure('Heard'), ['D4', '302.3 Hz, +30 cents'].map(t => t.replace('302.3', (440 * 2 ** ((62.3 - 69) / 12)).toFixed(1))))
  assert.deepEqual(e.figure('Voice 1'), ['F4', '+30 cents'])
  assert.deepEqual(e.figure('Voice 2'), ['B3', '+30 cents'])
  const [heard, first, second] = marks(e)
  assert.deepEqual([heard.mark, first.mark, second.mark], ['H', '1', '2'])
  assert.ok(second.x < heard.x && heard.x < first.x, 'in order along the keys')
  // Two on one key are stacked, not hidden.
  e.readings(440 * 2 ** ((62 - 69) / 12), 62, 59, -1, -1)
  const same = marks(e)
  assert.equal(same[0].x, same[1].x)
  assert.ok(same[0].y - same[1].y >= 16)
})

test('a voice with nothing to sing says why, and its mark goes', () => {
  const e = openEditor(ui, profile)
  e.readings(440, 72, -1, -1, -1)
  assert.equal(marks(e).length, 2)
  e.set('v1_on', 0)
  assert.equal(marks(e).length, 1)
  assert.deepEqual(e.figure('Voice 1'), ['—', 'off'])
  e.set('v1_on', 1)
  e.set('mode', 2)
  e.readings(440, -1, -1, -1, -1)
  assert.deepEqual(e.figure('Voice 1'), ['—', 'no key held for it'])
  e.set('v1_level', -60)
  assert.deepEqual(e.figure('Voice 1'), ['—', 'level is off'])
  // A note past the end of the keyboard is still said in words.
  e.set('v1_level', 0)
  e.readings(440, 103, -1, -1, -1)
  assert.equal(marks(e).length, 1)
  assert.equal(e.figure('Voice 1')[0], 'G7')
})
