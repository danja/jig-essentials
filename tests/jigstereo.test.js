// tests/jigstereo.test.js
//
// JigStereo's editor, and with it the shared goniometer: the sample pairs are
// taken from what the built module plays, and the generated page draws and
// describes them in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import { dots } from '../bin/stages.js'
import { loadProcessor, noise, openEditor, rustTable } from './support.js'

const root = resolve(import.meta.dirname, '..')
const load = async name => {
  const dir = resolve(root, 'plugins', name)
  const [params, ui, view] = await Promise.all(['src/params.rs', 'ui/index.html', 'ui/view.js'].map(f => readFile(resolve(dir, f), 'utf8')))
  return { dir, params, ui, view, profile: JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8')) }
}
const stereo = await load('jigstereo')
const wasm = resolve(stereo.dir, 'jigstereo.wasm')
const skip = !existsSync(wasm) && 'run plugins/jigstereo/build.sh'

test('the editors read the readings the modules write, ending with the pairs', async () => {
  const rust = await readFile(resolve(root, 'crates/jig-dsp/src/scatter.rs'), 'utf8')
  assert.equal(dots.length, 2 * Number(rust.match(/pub const SCATTER: usize = (\d+);/)[1]))
  for (const { params, ui, view } of [stereo, await load('jigmeter')]) {
    const names = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
    assert.deepEqual(names, rustTable(params, 'reading').map(r => r.name))
    assert.deepEqual(names.slice(-dots.length), dots)
    assert.ok(ui.includes(view.trim()), 'ui/index.html is stale')
  }
})

/** The last snapshot after a second of two unlike noises. */
async function play (settings, right) {
  const { cls, posted } = await loadProcessor(resolve(stereo.dir, 'jigstereo-processor.js'))
  const processor = new cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasm), sampleRate: 48000 } })
  const values = Object.fromEntries(stereo.profile.ports.map(p => [p.symbol, new Float32Array([settings[p.symbol] ?? p.default])]))
  const [a, b] = [noise(1), noise(2)]
  for (let q = 0; q < 375; q++) {
    const l = Float32Array.from({ length: 128 }, () => 0.5 * a())
    const r = Float32Array.from(l, x => right?.(x) ?? 0.5 * b())
    processor.process([[l, r]], [[new Float32Array(128), new Float32Array(128)]], values)
  }
  return posted.filter(m => m.payload?.readings).at(-1).payload.readings
}

function editor (options) {
  const e = openEditor(stereo.ui, stereo.profile, options)
  const find = f => e.all().find(f)
  return {
    ...e,
    svg: find(n => n.attrs.class === 'goniometer'),
    summary: find(n => n.tag === 'p'),
    points: (age = 0) => [...find(n => n.attrs.class === `dots age${age}`).attrs.d.matchAll(/M([\d.]+),([\d.]+)h0/g)].map(m => [Number(m[1]), Number(m[2])])
  }
}

test('the picture is of what the module plays', { skip }, async () => {
  const cases = [
    [{ width: 0 }, undefined, /^The image is mono\.$/, p => Math.abs(p[0] - 100) < 0.06],
    [{}, undefined, /^The image is very wide\.$/, p => Math.abs(p[0] - 100) + Math.abs(p[1] - 100) <= 86.2],
    [{}, x => -x, /out of phase: it will fade in mono/, p => Math.abs(p[1] - 100) < 0.06],
    [{}, () => 0, /leaning left\.$/, p => Math.abs((p[0] - 100) - (p[1] - 100)) < 0.11]
  ]
  for (const [settings, right, said, where] of cases) {
    const readings = await play(settings, right)
    const e = editor()
    e.readings(...readings)
    assert.match(e.summary.textContent, said)
    assert.equal(e.points().length, 64)
    assert.ok(e.points().every(where), `${said}: ${e.points().find(p => !where(p))}`)
  }
})

test('the figures say what the correlation and balance mean', () => {
  const e = editor()
  const pairs = Array(128).fill(0.1)
  e.readings(1, 0, ...pairs)
  assert.deepEqual(e.figure('Correlation'), ['1.00', 'close to mono'])
  assert.deepEqual(e.figure('Balance'), ['even', ''])
  e.readings(-0.5, -3, ...pairs)
  assert.deepEqual(e.figure('Correlation'), ['−0.50', 'out of phase: mono will cancel'])
  assert.deepEqual(e.figure('Balance'), ['3.0 dB', 'left is louder'])
})

test('the picture keeps three snapshots, clears in silence and is hidden under reduced motion', () => {
  const e = editor()
  for (let i = 0; i < 5; i++) e.readings(1, 0, ...Array(128).fill(0.1))
  assert.equal(e.points(2).length, 64)
  e.readings(0, 0, ...Array(128).fill(0))
  assert.equal(e.points().length + e.points(2).length, 0)
  assert.equal(e.summary.textContent, 'No signal.')
  const still = editor({ reduced: true })
  still.readings(1, 0, ...Array(128).fill(0.1))
  assert.equal(still.svg.style.display, 'none')
  assert.equal(still.summary.textContent, 'The image is mono.')
})
