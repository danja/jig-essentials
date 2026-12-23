// tests/jigverb.test.js
//
// JigVerb's editor draws decay time against frequency from ui/curves.js.
// These tests hold the curve's constants to the Rust, measure the built
// module's decay in bands against the drawn one, and run the generated
// editor in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, noise, openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigverb')
const wasmPath = resolve(dir, 'jigverb.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigverb/build.sh'
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()

test('the network constants are the Rust ones', () => {
  const list = name => lib.match(new RegExp(`pub const ${name}: \\[f64; \\w+\\] = \\[([^\\]]*)\\];`))[1].split(',').map(Number)
  assert.deepEqual(curves.VERB_BASE_MS, list('BASE_MS'))
  assert.deepEqual(curves.VERB_RATIOS, list('RATIOS'))
  assert.equal(curves.VERB_DAMP_MAX, Number(lib.match(/pub const DAMP_MAX: f64 = ([\d.]+);/)[1]))
})

test('the editor reads the readings the module writes and inlines its sources', () => {
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, rustTable(params, 'reading').map(r => r.name))
  assert.ok(ui.includes(curves.source.trim()), 'ui/index.html does not inline ui/curves.js')
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigverb/build.sh')
})

test('damping shortens the highs and leaves the lows at Decay', () => {
  const at = (hz, s) => curves.decayTime(hz, { character: 1, size: 50, decay: 2, damping: 40, rate: 48000, ...s })
  assert.equal(at(8000, { damping: 0 }), 2)
  assert.ok(Math.abs(at(20) - 2) < 0.01)
  assert.ok(at(10000) < at(4000) && at(4000) < at(1000))
  assert.ok(at(10000, { damping: 80 }) < at(10000))
  assert.ok(at(8000, { character: 0 }) < at(8000), 'shorter lines pass the damping more often')
})

/** RT60 near `hz`: a burst of noise, then the tail through two band-passes, by Schroeder's integral. */
async function measure (settings, hz, rate) {
  const { cls } = await loadProcessor(resolve(dir, 'jigverb-processor.js'), { rate })
  const processor = new cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: rate } })
  const all = { ...settings, mix: 100, modulation: 0, predelay: 0, early_late: 100, low_cut: 20, high_cut: 20000 }
  const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([all[p.symbol] ?? p.default])]))
  const w = 2 * Math.PI * hz / rate
  const alpha = Math.sin(w) / 8 // Q of 4
  const states = [[0, 0, 0, 0], [0, 0, 0, 0]]
  const band = x => states.reduce((v, s) => {
    const y = (alpha * (v - s[1]) + 2 * Math.cos(w) * s[2] - (1 - alpha) * s[3]) / (1 + alpha)
    s[1] = s[0]; s[0] = v; s[3] = s[2]; s[2] = y
    return y
  }, x)
  const random = noise(11)
  const burst = Math.round(0.5 * rate / 128)
  const energy = []
  for (let q = 0; q < burst + Math.ceil(1.5 * settings.decay * rate / 128); q++) {
    const input = Float32Array.from({ length: 128 }, () => q < burst ? 0.3 * random() : 0)
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process([[input, input]], [output], values)
    let sum = 0
    for (const v of output[0]) sum += band(v) ** 2
    if (q >= burst) energy.push(sum)
  }
  for (let q = energy.length - 2; q >= 0; q--) energy[q] += energy[q + 1]
  const when = db => energy.findIndex(e => 10 * Math.log10(e / energy[0]) < db)
  return 2 * (when(-35) - when(-5)) * 128 / rate
}

test('the drawn decay is the one the module plays, band by band', { skip }, async () => {
  const cases = [
    [{ character: 1, size: 50, decay: 2, damping: 40 }, 48000],
    [{ character: 0, size: 30, decay: 1.5, damping: 40 }, 48000],
    [{ character: 2, size: 50, decay: 3, damping: 80 }, 48000],
    [{ character: 1, size: 50, decay: 2, damping: 60 }, 96000]
  ]
  for (const [settings, rate] of cases) {
    for (const hz of [500, 1000, 4000, 10000]) {
      const drawn = curves.decayTime(hz, { ...settings, rate })
      const got = await measure(settings, hz, rate)
      assert.ok(Math.abs(got / drawn - 1) < 0.2, `${JSON.stringify(settings)} at ${hz} Hz, ${rate}: plays ${got.toFixed(2)} s, draws ${drawn.toFixed(2)} s`)
    }
  }
})

function editor () {
  const e = openEditor(ui, profile)
  const all = e.all()
  return {
    ...e,
    svg: all.find(n => n.tag === 'svg'),
    summary: all.find(n => n.tag === 'p'),
    times: () => all.filter(n => n.tag === 'dd').map(n => n.children[0].textContent),
    ys: () => [...all.find(n => n.attrs.class === 'curve').attrs.d.matchAll(/,(-?[\d.]+)/g)].map(m => Number(m[1])),
    shades: all.filter(n => n.attrs.class === 'cut-off')
  }
}

test('the generated editor draws the decay and says it in words', () => {
  const e = editor()
  const said = hz => curves.decayTime(hz, { character: 1, size: 50, decay: 2, damping: 40, rate: 48000 })
  const text = s => `${s.toFixed(s < 1 ? 2 : 1)} s`
  assert.equal(e.svg.attrs['aria-label'], 'Decay time by frequency')
  assert.equal(e.summary.textContent,
    `Hall tail: ${text(said(1000))} to fall by 60 dB at 1 kHz, ${text(said(10000))} at 10 kHz; heard above 60 Hz and below 14.0 kHz.`)
  assert.deepEqual(e.times().slice(0, 4), [125, 1000, 4000, 10000].map(hz => text(said(hz))))
  const ys = e.ys()
  assert.ok(ys.every((v, i) => i === 0 || v >= ys[i - 1]), 'the curve falls towards the highs')
  e.set('decay', 0.1)
  e.set('damping', 100)
  assert.ok(e.ys().every(v => v >= 0 && v <= 200), 'the curve stays on the graph')
})

test('cuts that are off shade nothing, Freeze holds and Shimmer is mentioned', () => {
  const e = editor()
  assert.ok(e.shades.every(s => Number(s.attrs.width) > 0))
  e.set('low_cut', 20)
  e.set('high_cut', 20000)
  assert.ok(e.shades.every(s => Number(s.attrs.width) === 0))
  assert.doesNotMatch(e.summary.textContent, /heard|Shimmer/)
  e.set('shimmer', 50)
  assert.match(e.summary.textContent, /Shimmer makes it longer than drawn\.$/)
  e.set('freeze', 1)
  assert.equal(e.summary.textContent, 'Frozen: the tail is held and takes no new input.')
  assert.ok(e.times().slice(0, 4).every(t => t === 'held'))
  assert.ok(e.ys().every(v => v === 0))
})

test('the curve follows the rate the module runs at', () => {
  const e = editor()
  const before = e.times()[3]
  e.readings(0, 96000)
  assert.notEqual(e.times()[3], before)
})
