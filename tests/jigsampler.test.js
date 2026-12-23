// tests/jigsampler.test.js
//
// JigSampler's several files through the real processor, and its editor in a
// stub frame, which must agree with the module about which sample a note plays.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigsampler')
const wasmPath = resolve(dir, 'jigsampler.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigsampler/build.sh'
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const READINGS = rustTable(params, 'reading').map(r => r.name)
const RATE = 48000

/** A 16-bit mono WAV of `seconds` of a sine. */
function wav (hz, seconds) {
  const n = Math.round(seconds * RATE)
  const view = new DataView(new ArrayBuffer(44 + n * 2))
  const text = (at, s) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)))
  text(0, 'RIFF'); view.setUint32(4, 36 + n * 2, true); text(8, 'WAVEfmt ')
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true)
  view.setUint32(24, RATE, true); view.setUint32(28, RATE * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true)
  text(36, 'data'); view.setUint32(40, n * 2, true)
  for (let i = 0; i < n; i++) view.setInt16(44 + i * 2, 16000 * Math.sin(2 * Math.PI * hz * i / RATE), true)
  return view.buffer
}

async function start (state) {
  const { cls, posted } = await loadProcessor(resolve(dir, 'jigsampler-processor.js'))
  const node = new cls({})
  const assets = Object.fromEntries(await Promise.all(profile.assets.map(async a => {
    const bytes = await readFile(resolve(dir, a.file))
    return [a.key, new Uint8Array(bytes).buffer]
  })))
  node.handle({ type: 'init', module: await readFile(wasmPath), sampleRate: RATE, assets, state })
  const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([p.default])]))
  return {
    node, posted, values,
    /** The pitch of a quarter-second of a note. */
    pitch (note) {
      node.handle({ type: 'events', events: [{ frame: 0, bytes: [0x90, note, 127] }] })
      const wave = []
      for (let b = 0; b < 94; b++) {
        const out = [new Float32Array(128), new Float32Array(128)]
        node.process([], [out], values)
        wave.push(...out[0])
      }
      node.handle({ type: 'events', events: [{ frame: 0, bytes: [0x80, note, 0] }] })
      for (let b = 0; b < 200; b++) node.process([], [[new Float32Array(128)]], values)
      const ups = []
      for (let i = 1000; i < wave.length; i++) if (wave[i - 1] < 0 && wave[i] >= 0) ups.push(i - wave[i] / (wave[i] - wave[i - 1]))
      return (ups.length - 1) * RATE / (ups.at(-1) - ups[0])
    },
    readings: () => [...posted.filter(m => m.type === 'plugin').at(-1).payload.readings]
  }
}

test('eight files are declared, and only the first ships with sound', async () => {
  assert.deepEqual(profile.assets.map(a => a.key), ['sample', ...[2, 3, 4, 5, 6, 7, 8].map(n => `sample${n}`)])
  assert.ok(profile.assets.every(a => a.userReplaceable))
  assert.equal((await readFile(resolve(dir, 'none.wav'))).length, 44)
})

test('further samples play around their roots, are saved, and come back', { skip }, async () => {
  const s = await start()
  assert.ok(!s.posted.some(m => m.type === 'error'), JSON.stringify(s.posted[0]))
  s.node.handle({ type: 'loadAsset', key: 'sample', bytes: wav(400, 0.5) })
  s.node.handle({ type: 'loadAsset', key: 'sample2', bytes: wav(2000, 0.5) })
  const near = (got, want) => assert.ok(Math.abs(got / want - 1) < 0.003, `${got} against ${want}`)
  near(s.pitch(60), 400)
  near(s.pitch(72), 2000)
  near(s.pitch(84), 4000)
  s.node.handle({ type: 'loadAsset', key: 'sample3', bytes: new ArrayBuffer(60) })
  assert.equal(s.posted.filter(m => m.type === 'error').length, 1, 'a bad file is refused')
  s.node.handle({ type: 'loadAsset', key: 'nonesuch', bytes: wav(400, 0.1) })
  assert.equal(s.posted.filter(m => m.type === 'error').length, 2)
  near(s.pitch(72), 2000)
  s.node.handle({ type: 'stateRequest', token: 1 })
  const again = await start(s.posted.find(m => m.type === 'state').state)
  assert.ok(!again.posted.some(m => m.type === 'error'))
  near(again.pitch(60), 400)
  near(again.pitch(72), 2000)
})

const readings = (changes = {}) => READINGS.map(n => changes[n] ?? 0)
function editor (changes) {
  const e = openEditor(ui, profile)
  e.readings(...readings(changes))
  return {
    ...e,
    zones: () => e.all().filter(n => n.tag === 'li').map(n => n.textContent),
    handle: start => e.all().find(n => n.attrs.role === 'button' && n.attrs['aria-label'].startsWith(start)),
    roots: () => e.all().filter(n => n.attrs.class === 'control' && n.hidden === false).map(n => n.children[0].textContent)
  }
}

test('the page says which notes each sample plays, as the module does', { skip }, async () => {
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigsampler/build.sh')
  const e = editor({ length: 1, length2: 0.5, length3: 0.25 })
  // Roots 60, 72 and 48: the ties at 66 and 54 go to the higher.
  assert.deepEqual(e.zones(), [
    'Sample 1: plays F♯3 to F4, recorded at C4 (1.00 s)', 'Sample 2: plays F♯4 to G9, recorded at C5 (0.50 s)',
    'Sample 3: plays C-1 to F3, recorded at C3 (0.25 s)'].map(s => s))
  assert.deepEqual(e.roots(), ['Root', 'Root 2', 'Root 3'])
  const s = await start()
  s.node.handle({ type: 'loadAsset', key: 'sample', bytes: wav(400, 0.5) })
  s.node.handle({ type: 'loadAsset', key: 'sample2', bytes: wav(2000, 0.5) })
  assert.ok(Math.abs(s.pitch(65) / (400 * 2 ** (5 / 12)) - 1) < 0.003, 'F4 is the first')
  assert.ok(Math.abs(s.pitch(66) / (2000 * 2 ** (-6 / 12)) - 1) < 0.003, 'F sharp 4 the second')
  e.set('root2', -1)
  assert.match(e.zones()[1], /^Sample 2: left out/)
  e.set('mode', 1)
  assert.match(e.zones()[0], /sliced/)
})

test('the points move their ports, and the loop\'s show only with a loop', () => {
  const e = editor({ length: 2 })
  const loop = e.handle('Loop start')
  assert.equal(loop.attrs.display, 'none')
  e.set('loop', 1)
  assert.equal(loop.attrs.display, 'inline')
  assert.match(loop.attrs['aria-label'], /^Loop start 50\.0%, 1\.000 seconds/)
  loop.fire('pointerdown', { pointerId: 1, preventDefault () {} })
  loop.fire('pointermove', { pointerId: 1, clientX: 150, clientY: 0 })
  loop.fire('pointerup', { pointerId: 1 })
  assert.deepEqual(e.sent(), [{ type: 'gesture', symbol: 'loop_start', phase: 'begin' },
    { type: 'parameter', symbol: 'loop_start', value: 25 }, { type: 'gesture', symbol: 'loop_start', phase: 'end' }])
  e.handle('End').fire('keydown', { key: 'ArrowLeft', preventDefault () {} })
  assert.deepEqual(e.sent().at(-1), { type: 'parameter', symbol: 'end', value: 99.5 })
})
