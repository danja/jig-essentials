// tests/jigsynth.test.js
//
// JigSynth's laid-out editor: its curves held to the Rust, every port on the
// page once, and the envelope, filter and native controls run in a stub frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadCurves, loadProcessor, openEditor } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigsynth')
const wasmPath = resolve(dir, 'jigsynth.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigsynth/build.sh'
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const curves = await loadCurves()
const RATE = 48000

test('the filter constants are the Rust ones, and the page is current', () => {
  const [, k, q, span] = lib.match(/\(resonance \* ([\d.]+), 0\.5 \/ \(([\d.]+) \* libm::exp\(resonance \* libm::log\(([\d.]+)\)\)\)\)/)
  assert.deepEqual([curves.SYNTH_K_MAX, curves.SYNTH_Q_MIN, curves.SYNTH_Q_SPAN], [k, q, span].map(Number))
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigsynth/build.sh')
})

/** One second of a held A3 (220 Hz) and its level at each harmonic in `list`, in dB. */
async function harmonics (changes, list) {
  const { cls } = await loadProcessor(resolve(dir, 'jigsynth-processor.js'), { rate: RATE })
  const processor = new cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([changes[p.symbol] ?? p.default])]))
  processor.port.onmessage({ data: { type: 'events', events: [{ frame: 0, bytes: [0x90, 57, 100] }] } })
  const wave = []
  for (let b = 0; b < 750; b++) {
    const output = [new Float32Array(128), new Float32Array(128)]
    processor.process([], [output], values)
    if (b >= 375) wave.push(...output[0])
  }
  return list.map(n => {
    let [re, im] = [0, 0]
    wave.forEach((v, i) => {
      re += v * Math.cos(2 * Math.PI * 220 * n * i / RATE)
      im += v * Math.sin(2 * Math.PI * 220 * n * i / RATE)
    })
    return 20 * Math.log10(Math.hypot(re, im) + 1e-12)
  })
}

test('the drawn filter is the one the module plays', { skip }, async () => {
  const plain = { osc1_wave: 0, osc2_level: 0, key_track: 0, filter_env: 0, amp_sustain: 100 }
  const list = [1, 2, 4, 6, 9, 12]
  const open = await harmonics({ ...plain, filter_model: 1, cutoff: 20000, resonance: 0 }, list)
  for (const settings of [
    { filter_model: 0, cutoff: 1500, resonance: 50 }, { filter_model: 1, cutoff: 1200, resonance: 30 },
    { filter_model: 2, cutoff: 1000, resonance: 40 }, { filter_model: 3, cutoff: 900, resonance: 20 }
  ]) {
    const played = await harmonics({ ...plain, ...settings }, list)
    list.forEach((n, i) => {
      const drawn = curves.synthFilter(220 * n, { model: settings.filter_model, ...settings })
      const got = played[i] - open[i]
      assert.ok(Math.abs(got - drawn) < 1, `${JSON.stringify(settings)} at ${220 * n} Hz: plays ${got.toFixed(2)}, draws ${drawn.toFixed(2)}`)
    })
  }
})

test('the drawn waves are in range and have the right shape', () => {
  for (let wave = 0; wave < 5; wave++) {
    for (let p = 0; p < 1; p += 0.01) assert.ok(Math.abs(curves.oscValue(wave, p, 0.3)) <= 1)
  }
  assert.equal(curves.oscValue(4, 0.29, 0.3), 1)
  assert.equal(curves.oscValue(4, 0.31, 0.3), -1)
  assert.equal(curves.oscValue(2, 0.5), 1)
})

function editor () {
  const e = openEditor(ui, profile)
  const labels = e.all().filter(n => n.tag === 'label')
  const input = label => label.children.find(n => n.tag === 'select' || n.tag === 'input')
  return {
    ...e,
    labels,
    input,
    control: name => input(labels.find(l => (input(l).attrs['aria-label'] ?? l.children[0].textContent) === name)),
    text: name => labels.find(l => (input(l).attrs['aria-label'] ?? l.children[0].textContent) === name).children.at(-1).textContent,
    handle: start => e.all().find(n => n.attrs.role === 'button' && n.attrs['aria-label'].startsWith(start))
  }
}

test('every port is on the page: as a named control, or on an envelope', () => {
  const e = editor()
  const names = e.labels.map(l => e.input(l).attrs['aria-label'] ?? l.children[0].textContent)
  assert.equal(new Set(names).size, names.length, 'no port twice, and no two with one name')
  const envelope = p => /^(amp|flt)_/.test(p.symbol)
  assert.deepEqual(names.sort(), profile.ports.filter(p => !envelope(p)).map(p => p.name).sort())
  assert.equal(e.all().filter(n => /^(Attack|Decay|Release) /.test(n.attrs['aria-label'] ?? '')).length, 6)
})

test('native controls send the port value, log where the port is, in a gesture', () => {
  const e = editor()
  const cutoff = e.control('Cutoff')
  assert.equal(cutoff.attrs['aria-valuetext'], '2.00 kHz')
  assert.equal(e.text('Cutoff'), '2.00 kHz')
  cutoff.fire('pointerdown')
  cutoff.value = '100'
  cutoff.fire('input')
  cutoff.fire('pointerup')
  const sent = e.sent()
  assert.deepEqual(sent.map(m => m.type), ['gesture', 'parameter', 'gesture'])
  assert.ok(Math.abs(sent[1].value - Math.sqrt(20 * 20000)) < 0.01, `${sent[1].value}`)
  const wave = e.control('Osc 1 wave')
  wave.value = '3'
  wave.fire('change')
  assert.deepEqual(e.sent().at(-1), { type: 'parameter', symbol: 'osc1_wave', value: 3 })
  assert.equal(e.control('Voices').attrs.step, '1')
  assert.equal(e.control('Voices').value, '8')
  e.set('amp_attack', 50)
  assert.match(e.handle('Attack 50').attrs['aria-label'], /^Attack 50 ms/)
})

test('envelope points move their own times', () => {
  const e = editor()
  const decay = e.handle('Decay 400 ms, sustain 70%')
  decay.fire('keydown', { key: 'ArrowUp', preventDefault () {} })
  assert.deepEqual(e.sent().at(-1), { type: 'parameter', symbol: 'amp_sustain', value: 75 })
  decay.fire('keydown', { key: 'ArrowRight', preventDefault () {} })
  assert.ok(e.sent().at(-1).symbol === 'amp_decay' && e.sent().at(-1).value > 400)
  decay.fire('pointerdown', { pointerId: 1, preventDefault () {} })
  decay.fire('pointermove', { pointerId: 1, clientX: 600, clientY: 0 })
  decay.fire('pointerup', { pointerId: 1 })
  const moved = e.sent().slice(-4).filter(m => m.type === 'parameter')
  assert.deepEqual(moved, [{ type: 'parameter', symbol: 'amp_decay', value: 10000 }, { type: 'parameter', symbol: 'amp_sustain', value: 100 }])
})

test('the sections are tabs, one shown at a time, moved between by arrow keys', () => {
  const e = editor()
  const tabs = e.all().filter(n => n.attrs.role === 'tab')
  const panels = e.all().filter(n => n.attrs.role === 'tabpanel')
  assert.deepEqual(tabs.map(t => t.textContent), ['Oscillators', 'Filter', 'Envelopes', 'LFOs', 'Modulation', 'Voices'])
  tabs.forEach((t, i) => {
    assert.equal(t.attrs['aria-controls'], panels[i].attrs.id)
    assert.equal(panels[i].attrs['aria-labelledby'], t.attrs.id)
  })
  const only = (i, how) => {
    assert.deepEqual(panels.map(p => !p.hidden), panels.map((_, n) => n === i), how)
    assert.deepEqual(tabs.map(t => t.attrs['aria-selected']), tabs.map((_, n) => String(n === i)), how)
    assert.deepEqual(tabs.map(t => t.attrs.tabindex), tabs.map((_, n) => n === i ? '0' : '-1'), how)
  }
  let focused = null
  tabs.forEach(t => { t.focus = () => { focused = t } })
  const key = (i, name) => tabs[i].fire('keydown', { key: name, preventDefault () {} })
  only(0, 'at the start')
  tabs[2].fire('click'); only(2, 'click')
  key(2, 'ArrowRight'); only(3, 'right'); assert.equal(focused, tabs[3])
  key(3, 'Home'); only(0, 'home')
  key(0, 'ArrowLeft'); only(5, 'left wraps'); assert.equal(focused, tabs[5])
  key(5, 'ArrowRight'); only(0, 'right wraps')
  key(0, 'End'); only(5, 'end')
  key(5, 'a'); only(5, 'any other key')
  // Hidden is not stopped: a change from the host reaches a panel that is not shown.
  e.set('cutoff', 440)
  assert.equal(e.text('Cutoff'), '440 Hz')
  assert.ok(e.sent().every(m => m.type !== 'parameter'), 'choosing a tab changes no setting')
})

test('the filter, the matrix and the voices are said in words', () => {
  const e = editor()
  const says = pattern => e.all().some(n => pattern.test(n.textContent))
  assert.ok(says(/^Ladder at 2\.00 kHz, resonance 20%\. The envelope takes it to 8\.00 kHz/))
  assert.ok(says(/^Nothing is routed/))
  e.set('mod2_source', 1)
  e.set('mod2_amount', -30)
  assert.ok(says(/^LFO 1 moves Cutoff by −30%\.$/))
  e.set('filter_env', 0)
  assert.ok(!says(/The envelope takes it/))
  e.readings(3)
  assert.ok(says(/^3 of 8 voices sounding\.$/))
})
