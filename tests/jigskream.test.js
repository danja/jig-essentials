// tests/jigskream.test.js
//
// JigSkream's editor: the movement it draws is the one the module makes, its
// presets are playable, differ, and stay below full scale, and it is worked
// here in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, openEditor } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigskream')
const wasmPath = resolve(dir, 'jigskream.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigskream/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()
const RATE = 48000
const FRAMES = 128

const SETS = new Function(`return ${view.match(/const SETS = (\[[\s\S]*?\])\n/)[1]}`)()
const PRESETS = new Function(`return ${view.match(/const PRESETS = (\[[\s\S]*?\n\])/)[1]}`)()
const port = symbol => profile.ports.find(p => p.symbol === symbol)

/** The module with `settings`, fed `input(frame)` while the song plays from beat 0 at 120 BPM. */
async function play (settings, input, blocks, each = () => {}) {
  const { instance } = await WebAssembly.instantiate(await readFile(wasmPath), {})
  const e = instance.exports
  e.jig_init(RATE)
  profile.ports.forEach((p, i) => e.jig_set_param(i, settings[p.symbol] ?? p.default))
  const view = (pointer, n = FRAMES) => new Float32Array(e.memory.buffer, pointer, n)
  const inputs = [0, 1].map(c => view(e.jig_input_ptr(c)))
  const output = view(e.jig_output_ptr(0))
  const all = new Float32Array(blocks * FRAMES)
  for (let b = 0; b < blocks; b++) {
    for (let i = 0; i < FRAMES; i++) inputs[0][i] = inputs[1][i] = input(b * FRAMES + i)
    e.jig_transport(1, b * FRAMES / RATE * 2, 2 / RATE, 4)
    e.jig_process(FRAMES)
    all.set(output, b * FRAMES)
    each((b + 1) * FRAMES, () => { e.jig_take_readings(); return view(e.jig_readings_ptr(), 1)[0] })
  }
  return all
}

const saw = Float32Array.from({ length: 960 }, (_, i) => {
  let sum = 0
  for (let h = 1; h <= 150; h++) sum += Math.sin(2 * Math.PI * h * i / 960) / h
  return 0.15 * sum
})
const bass = n => saw[n % 960]

test('the page is current', () => {
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigskream/build.sh')
})

test('the movement drawn is the one the module makes', { skip }, async () => {
  for (const shape of [0, 1, 2, 3, 4]) {
    // Two beats a second and four beats to a movement: two seconds.
    const settings = { talk_shape: shape, talk_length: 0, talk_start: 1, vowel_from: 20, vowel_to: 90 }
    let compared = 0
    await play(settings, bass, 1125, (frame, mouth) => {
      const phase = frame / RATE / 2 % 1
      // Leave out the few milliseconds the mouth takes to follow a jump.
      if ([0, 0.5].some(at => phase >= at && phase < at + 0.03) || phase > 0.99) return
      compared++
      const drawn = 20 + 70 * curves.talkValue(shape, phase)
      assert.ok(Math.abs(mouth() - drawn) < 1.5, `shape ${shape} at ${phase.toFixed(3)}: plays ${mouth()}, draws ${drawn}`)
    })
    assert.ok(compared > 900)
  }
})

test('every preset is whole, in range, heard, below full scale and unlike the others', { skip }, async () => {
  assert.deepEqual([...SETS].sort(), profile.ports.map(p => p.symbol).filter(s => s !== 'oversampling').sort())
  assert.equal(PRESETS.length, 16)
  const levels = []
  const played = []
  for (const [name, values] of PRESETS) {
    assert.equal(values.length, SETS.length, name)
    SETS.forEach((symbol, i) => assert.ok(values[i] >= port(symbol).minimum && values[i] <= port(symbol).maximum, `${name}: ${symbol}`))
    const out = await play(Object.fromEntries(SETS.map((symbol, i) => [symbol, values[i]])), bass, 375)
    const late = out.subarray(RATE / 2)
    const rms = Math.sqrt(late.reduce((sum, v) => sum + v * v, 0) / late.length)
    assert.ok(20 * Math.log10(rms) > -30, `${name} is at ${20 * Math.log10(rms)} dB`)
    assert.ok(out.every(v => Math.abs(v) < 0.9), `${name} peaks past 0.9`)
    levels.push(rms)
    played.push(late)
  }
  for (let a = 0; a < played.length; a++) {
    for (let b = 0; b < a; b++) {
      const apart = Math.sqrt(played[a].reduce((sum, v, i) => sum + (v - played[b][i]) ** 2, 0) / played[a].length)
      // Metallic Edge and Subtle Saturation are the closest, as they are in Skream: both leave a plain bass nearly alone.
      assert.ok(apart > 0.05 * Math.min(levels[a], levels[b]), `${PRESETS[a][0]} and ${PRESETS[b][0]} are nearly one sound`)
    }
  }
})

function editor (options) {
  const e = openEditor(ui, profile, options)
  const find = f => e.all().find(f)
  return {
    ...e,
    preset: find(n => n.tag === 'select'),
    curve: () => find(n => n.attrs.class === 'curve').attrs.d,
    band: () => Number(find(n => n.tag === 'rect').attrs.height),
    live: () => Number(find(n => n.attrs.class === 'live').attrs.y1),
    handle: start => find(n => n.attrs.role === 'button' && n.attrs['aria-label']?.startsWith(start)),
    hints: () => e.all().filter(n => n.className === 'hint' || n.attrs.class === 'hint').map(n => n.textContent)
  }
}

test('a preset sets every port but Oversampling, in one gesture, and is named while it holds', () => {
  const e = editor()
  assert.equal(e.preset.value, '0', 'it starts as the first')
  e.preset.value = '3'
  e.preset.fire('change')
  const sent = e.sent()
  assert.deepEqual(sent.filter(m => m.type === 'parameter').map(m => [m.symbol, m.value]), SETS.map((s, i) => [s, PRESETS[3][1][i]]))
  const phases = sent.filter(m => m.type === 'gesture')
  assert.equal(phases.filter(m => m.phase === 'begin').length, SETS.length)
  assert.equal(phases.filter(m => m.phase === 'end').length, SETS.length)
  PRESETS[3][1].forEach((value, i) => e.set(SETS[i], value))
  assert.equal(e.preset.value, '3')
  e.set('oversampling', 1)
  assert.equal(e.preset.value, '3', 'Oversampling is a matter of quality, not of the sound')
  e.set('throat', 20)
  assert.equal(e.preset.value, '-1')
})

test('the picture and its sentence follow the settings', () => {
  const e = editor()
  assert.match(e.hints()[0], /^Moves from OO to EE and back, every 1\/8, starting again with each note\.$/)
  const before = e.curve()
  e.set('talk_shape', 3)
  assert.notEqual(e.curve(), before)
  assert.match(e.hints()[0], /^Snaps from OO to EE/)
  e.set('vowel_from', 12)
  assert.match(e.hints()[0], /^Snaps from OO-OH to EE/)
  e.set('talk_start', 1)
  assert.match(e.hints()[0], /in step with the song\.$/)
  assert.equal(e.band(), 0)
  e.set('talk_shape', 5)
  assert.equal(e.curve(), '', 'Random has no curve')
  assert.ok(e.band() > 50, 'and shows where it may land')
  e.set('growl', 0)
  assert.match(e.hints()[0], /scream filter alone/)
})

test('each end of the movement is a handle with keys, and the mouth is drawn where it is', () => {
  const e = editor()
  assert.match(e.handle('Vowel from').attrs['aria-label'], /^Vowel from OO, 0\./)
  const to = e.handle('Vowel to')
  assert.match(to.attrs['aria-label'], /^Vowel to EE, 100\./)
  to.fire('keydown', { key: 'ArrowDown', preventDefault () {}, stopPropagation () {} })
  assert.ok(e.sent().some(m => m.type === 'parameter' && m.symbol === 'vowel_to' && m.value === 95))
  e.readings(50)
  const middle = e.live()
  e.readings(100)
  assert.ok(middle > e.live() && e.live() > 0, 'EE is at the top')
  assert.ok(e.all().some(n => n.textContent === 'EE'))
  const still = editor({ reduced: true })
  still.readings(50)
  assert.ok(still.live() < 0, 'not drawn when the system asks for less motion')
  assert.ok(still.all().some(n => n.className === 'value' || n.attrs.class === 'value'), 'but still said')
})
