// tests/jigdrum.test.js
//
// JigDrum's pads in a stub frame, its messages and saved settings through the
// real processor, and its eight outputs.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigdrum')
const wasmPath = resolve(dir, 'jigdrum.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigdrum/build.sh'
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const engine = await readFile(resolve(dir, 'src/engine.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const READINGS = rustTable(params, 'reading').map(r => r.name)
const HOST = { preventDefault () {} }

/** Readings with every drum quiet and Snare chosen, but for `changes`. */
const readings = (changes = {}) => READINGS.map(n => changes[n] ?? (n === 'selected' ? 38 : 0))

function editor () {
  const e = openEditor(ui, profile)
  e.readings(...readings())
  const pads = e.all().filter(n => n.attrs.class === 'pad')
  return {
    ...e, pads,
    pad: name => pads.find(p => p.attrs['aria-label'].startsWith(`${name},`)),
    slider: name => e.all().find(n => n.attrs['aria-label'] === `This drum's ${name}`),
    button: text => e.all().find(n => n.tag === 'button' && n.textContent === text),
    shown: () => e.all().filter(n => n.tag === 'div' && n.hidden === false).map(n => n.children[0].textContent),
    says: pattern => e.all().some(n => pattern.test(n.textContent)),
    bytes: () => e.sent().filter(m => m.type === 'plugin').map(m => [...m.payload])
  }
}
const code = c => c.charCodeAt(0)

test('there is a named pad for every drum, in the group whose ports shape it', () => {
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigdrum/build.sh')
  const e = editor()
  const notes = e.pads.map(p => Number(p.attrs['aria-label'].match(/note (\d+)/)[1])).sort((a, b) => a - b)
  assert.deepEqual(notes, Array.from({ length: 47 }, (_, i) => 35 + i))
  const inRust = Object.fromEntries([...engine.matchAll(/^\s+(\d+) => spec\(\w+,.*?, ([A-Z]+), -?[\d.]+\)/gm)].map(m => [m[1], m[2]]))
  assert.equal(Object.keys(inRust).length, 47)
  const titles = { KICK: 'kicks', SNARE: 'snares', HAT: 'closed hats', OPEN: 'open hat', TOMS: 'toms', CYM: 'cymbals', PERC: 'percussion' }
  for (const note of notes) {
    e.readings(...readings({ selected: note }))
    assert.deepEqual(e.shown(), [`All of the ${titles[inRust[note]]}`], `note ${note}`)
  }
})

test('a pad plays once however it is pressed', () => {
  const press = [[code('S'), 46], [code('P'), 46, 100]]
  const mouse = editor()
  mouse.pad('Open hat').fire('pointerdown', { pointerType: 'mouse', button: 0 })
  assert.deepEqual(mouse.bytes(), press, 'at once, on the press')
  mouse.pad('Open hat').fire('click')
  assert.deepEqual(mouse.bytes(), press, 'and not again on the click it makes')
  const finger = editor()
  finger.pad('Open hat').fire('pointerdown', { pointerType: 'touch', button: 0 })
  assert.deepEqual(finger.bytes(), [], 'which may be a scroll')
  finger.pad('Open hat').fire('click')
  assert.deepEqual(finger.bytes(), press)
  const keyboard = editor()
  keyboard.pad('Open hat').fire('click')
  assert.deepEqual(keyboard.bytes(), press)
})

test('the chosen drum is shaped, said in words and marked', () => {
  const e = editor()
  assert.ok(e.says(/^Shape snare, note 38$/))
  e.slider('tune').value = '-8'
  e.slider('tune').fire('input')
  assert.deepEqual(e.bytes().at(-1), [code('V'), 38, 0, 248])
  assert.equal(e.slider('tune').attrs['aria-valuetext'], '−2.00 st')
  e.readings(...readings({ selected: 46, drum_decay: 32, drum_pan: -40, pad46: 2.5 }))
  assert.ok(e.says(/^Shape open hat, note 46$/))
  assert.equal(e.slider('decay').attrs['aria-valuetext'], '200%')
  assert.equal(e.slider('pan').attrs['aria-valuetext'], '40% left')
  assert.equal(e.pad('Open hat').attrs['aria-pressed'], 'true')
  assert.match(e.pad('Open hat').attrs['aria-label'], /has its own settings$/)
  assert.equal(e.pad('Snare').attrs['aria-pressed'], 'false')
  e.button('Put it back').fire('click')
  assert.deepEqual(e.bytes().at(-1), [code('R'), 46])
})

test('a held slider is not pulled back by older readings', () => {
  const e = editor()
  const level = e.slider('level')
  level.fire('pointerdown', HOST)
  level.value = '-20'
  level.fire('input')
  e.readings(...readings({ drum_level: -4 }))
  assert.equal(level.value, '-20')
  level.fire('pointerup', HOST)
  e.readings(...readings({ drum_level: -20 }))
  assert.equal(level.attrs['aria-valuetext'], '−10.0 dB')
})

async function start (state) {
  const { cls, posted } = await loadProcessor(resolve(dir, 'jigdrum-processor.js'))
  const node = new cls({})
  node.handle({ type: 'init', module: await readFile(wasmPath), sampleRate: 48000, state })
  const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([p.symbol === 'room' ? 0 : p.default])]))
  const block = (count = 8) => {
    const outputs = Array.from({ length: count }, () => [new Float32Array(128), new Float32Array(128)])
    node.process([], outputs, values)
    return outputs.map(o => Math.max(...o.map(c => Math.max(...c.map(Math.abs)))))
  }
  return { node, posted, block }
}

test('the processor plays a pad, on the main output and its group\'s own', { skip }, async () => {
  assert.equal(profile.shape.audioOutputs, 8)
  const { node, posted, block } = await start()
  assert.ok(block().every(p => p === 0))
  node.handle({ type: 'plugin', payload: Uint8Array.of(code('P'), 36, 100) })
  const peaks = block()
  assert.ok(peaks[0] > 0.01 && peaks[1] === peaks[0], 'main, and the kicks on output 2')
  assert.ok(peaks.slice(2).every(p => p === 0))
  assert.ok((await start()).block(1).length === 1, 'a host that connects one output is served')
  assert.ok(!posted.some(m => m.type === 'error'))
})

test('a drum\'s settings are saved and come back', { skip }, async () => {
  const { node, posted } = await start()
  node.handle({ type: 'plugin', payload: Uint8Array.of(code('V'), 50, 3, 256 - 12) })
  node.handle({ type: 'stateRequest', token: 1 })
  const { state } = posted.find(m => m.type === 'state')
  assert.equal(new Int8Array(state.state)[1 + 15 * 5 + 3], -12)
  const again = await start(state)
  assert.ok(!again.posted.some(m => m.type === 'error'))
  again.node.handle({ type: 'stateRequest', token: 2 })
  assert.deepEqual(new Uint8Array(again.posted.find(m => m.type === 'state').state.state), new Uint8Array(state.state))
})
