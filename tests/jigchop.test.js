// tests/jigchop.test.js
//
// JigChop through its real processor, and its editor in a stub frame: the bar
// the editor shows must be the one the module plays, and what the editor sends
// must change the module's slices.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, openEditor, rustTable } from './support.js'

const dir = resolve(import.meta.dirname, '../plugins/jigchop')
const wasmPath = resolve(dir, 'jigchop.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigchop/build.sh'
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const READINGS = rustTable(await readFile(resolve(dir, 'src/params.rs'), 'utf8'), 'reading').map(r => r.name)
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const text = words => new TextEncoder().encode(words).buffer
// 125 BPM, so a sixteenth is 5760 frames and a bar 720 blocks.
const PER_FRAME = 125 / 60 / 48000
const BAR = 720

async function start ({ state, settings = {} } = {}) {
  const { cls, posted } = await loadProcessor(resolve(dir, 'jigchop-processor.js'))
  const node = new cls({})
  const assets = Object.fromEntries(await Promise.all(profile.assets.map(async a =>
    [a.key, new Uint8Array(await readFile(resolve(dir, a.file))).buffer])))
  node.handle({ type: 'init', module: await readFile(wasmPath), sampleRate: 48000, assets, state })
  assert.deepEqual(posted.map(m => m.type), ['ready'])
  const values = Object.fromEntries(profile.ports.map(p => [p.symbol, new Float32Array([settings[p.symbol] ?? p.default])]))
  let block = 0
  const s = {
    node, posted, values,
    /** Play so many blocks of the song. The stub's clock stands still, so each is told where it is. */
    play (blocks, playing = true) {
      let peak = 0
      for (let i = 0; i < blocks; i++) {
        node.handle({ type: 'transport', playing, frame: 0, beat: block * 128 * PER_FRAME, beatsPerFrame: PER_FRAME, timeSignature: { beatsPerBar: 4 } })
        const out = [new Float32Array(128), new Float32Array(128)]
        node.process([], [out], values)
        for (const x of out[0]) peak = Math.max(peak, Math.abs(x))
        if (playing) block++
      }
      return peak
    },
    readings: () => [...posted.filter(m => m.type === 'plugin').at(-1).payload.readings],
    read: name => s.readings()[READINGS.indexOf(name)],
    save () { node.handle({ type: 'stateRequest', token: 1 }); return posted.at(-1).state }
  }
  return s
}

/** The editor, hearing the module `s`, with what it sends handed to `s`. */
function editor (s, options) {
  const e = openEditor(ui, profile, options)
  let given = 0
  const find = test => e.all().find(test)
  return {
    ...e,
    hear: () => e.readings(...s.readings()),
    pass () {
      const all = e.sent()
      for (const m of all.slice(given)) if (m.type === 'plugin') s.node.handle(m)
      given = all.length
      s.play(40, false)
      e.readings(...s.readings())
    },
    now: () => find(n => n.attrs.class === 'now').textContent,
    news: () => find(n => n.tag === 'p' && n.attrs.class === 'hint').textContent,
    bar: () => e.all().filter(n => n.tag === 'li' && !n.hidden).map(n => n.children[0].textContent),
    code: () => find(n => n.tag === 'code').textContent,
    mark: () => find(n => n.attrs.role === 'slider'),
    key: key => find(n => n.attrs.role === 'slider').fire('keydown', { key, preventDefault () {} }),
    button: name => find(n => n.tag === 'button' && n.textContent === name),
    row: name => find(n => n.attrs.class === 'control' && n.children[0].textContent === name),
    node: name => find(n => n.attrs.class === name)
  }
}

test('the shipped break and text load, and the page is built from this view', { skip }, async () => {
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigchop/build.sh')
  assert.deepEqual(profile.assets.map(a => [a.key, a.mediaType, a.userReplaceable]), [['break', 'audio/wav', true], ['pattern', 'text/plain', true]])
  const s = await start()
  assert.equal(s.play(1, false), 0)
  assert.ok(s.play(200) > 0.1)
  assert.equal(s.read('words'), 64)
})

test('the editor shows the bar the module plays, as steps and as text it can be given back', { skip }, async () => {
  const s = await start({ settings: { backbeat: 1, density: 80, stutter: 60, reverse: 50, gaps: 30, fill: 0, groove: 0 } })
  const e = editor(s)
  s.play(BAR - 40)
  e.hear()
  const bar = e.bar()
  assert.equal(bar.length, 16)
  for (const mark of [/^\d+/, /\*\d/, /r$/, /^x$/, /^\.$/]) assert.ok(bar.some(w => mark.test(w)), `${mark} in ${bar}`)
  assert.equal(e.code().replaceAll('| ', ''), bar.join(' '))

  const t = await start({ settings: { source: 1, groove: 0 } })
  t.node.handle({ type: 'loadAsset', key: 'pattern', bytes: text(e.code()) })
  assert.deepEqual(t.posted.filter(m => m.type === 'error'), [])
  const f = editor(t)
  t.play(BAR - 40)
  f.hear()
  assert.deepEqual(f.bar(), bar)
})

test('the marker says what is sounding and what comes next', { skip }, async () => {
  const s = await start({ settings: { source: 1, groove: 0 } })
  // Half a beat between them: slice 1 rings for longer than that.
  s.node.handle({ type: 'loadAsset', key: 'pattern', bytes: text('1 . 3 . x . . . 7 . . . . . . .') })
  const e = editor(s, { reduced: true })
  s.play(40, false)
  e.hear()
  assert.equal(e.now(), 'Stopped. Start the song to hear it.')
  // To where the last reading was: they come every 38 blocks or so.
  const until = step => { while (!(s.posted.length && s.read('step') >= step && s.read('running'))) s.play(1); e.hear() }
  until(0.5)
  assert.equal(e.now(), 'Playing slice 1, kick. Next, slice 3, snare.')
  assert.equal(e.node('sounding').attrs.display, 'inline')
  assert.equal(e.node('coming').attrs.display, 'inline')
  assert.equal(e.node('playhead').attrs.display, 'none', 'nothing sweeps with reduced motion')
  until(2.2)
  assert.equal(e.now(), 'Playing slice 3, snare. Next, slice 7, snare.')
  until(4.5)
  assert.equal(e.now(), 'Silent. Next, slice 7, snare.')
  // The next bar's first, at the end of this one.
  until(14)
  assert.equal(e.now(), 'Silent. Next, slice 1, kick.')

  const moving = editor(s)
  while (s.read('step') > 1) s.play(1)
  moving.hear()
  assert.equal(moving.node('playhead').attrs.display, 'inline')
})

test('slices are moved, split, named and joined from the editor, and saved', { skip }, async () => {
  const s = await start()
  const e = editor(s)
  e.pass()
  const count = s.read('slices')
  assert.match(e.mark().attrs['aria-valuetext'], /^Slice 1, kick, starts at 0\.00/)
  e.key('ArrowUp')
  const before = s.read('slice1')
  e.key('ArrowRight')
  e.pass()
  const step = 0.005 / s.read('length')
  assert.ok(Math.abs(s.read('slice1') - before - step) < 1e-5)
  e.button('Split').fire('click')
  e.pass()
  assert.equal(s.read('slices'), count + 1)
  e.button('Next').fire('click')
  assert.match(e.mark().attrs['aria-valuetext'], /^Slice 3/)
  const kind = e.all().find(n => n.tag === 'label' && n.attrs.class === 'kind').children[0]
  kind.value = '3'
  kind.fire('change')
  e.pass()
  assert.equal(s.read('kind2'), 3)
  assert.match(e.mark().attrs['aria-valuetext'], /^Slice 3, hat/)
  assert.equal(e.row('Sensitivity').hidden, true, 'it does nothing to slices made by hand')

  const t = await start({ state: s.save() })
  t.play(40, false)
  assert.deepEqual(t.readings().slice(0, READINGS.indexOf('plan0')).map(Math.fround), s.readings().slice(0, READINGS.indexOf('plan0')).map(Math.fround))

  e.key('Delete')
  e.pass()
  assert.equal(s.read('slices'), count)
  e.key('Home')
  e.key('Delete')
  e.pass()
  assert.equal(s.read('slices'), count, 'the first has none to join')
  e.button('Slice automatically again').fire('click')
  e.pass()
  assert.equal(s.read('edited'), 0)
  assert.equal(e.row('Sensitivity').hidden, false)
})

test('a line in the picture is dragged, and a press between lines only chooses', { skip }, async () => {
  const s = await start()
  const e = editor(s)
  e.pass()
  const picture = e.node('break')
  const press = x => picture.fire('pointerdown', { pointerId: 1, pointerType: 'mouse', clientX: x * 600, preventDefault () {} })
  const at = s.read('slice4')
  press(at + 0.012)
  picture.fire('pointermove', { pointerId: 1, clientX: 400 })
  picture.fire('pointerup')
  assert.match(e.mark().attrs['aria-valuetext'], /^Slice 5/)
  assert.deepEqual(e.sent(), [])
  press(at)
  picture.fire('pointermove', { pointerId: 1, clientX: (at + 0.01) * 600 })
  picture.fire('pointerup')
  e.pass()
  assert.ok(Math.abs(s.read('slice4') - at - 0.01) < 1e-5)
})

test('a change waits for the bar and the editor says so; a bad text is named and the last one kept', { skip }, async () => {
  const s = await start({ settings: { source: 1 } })
  const e = editor(s)
  e.set('source', 1)
  s.play(200)
  s.values.source[0] = 0
  s.play(80)
  e.hear()
  assert.match(e.news(), /from the next bar/)
  s.play(BAR)
  e.hear()
  assert.doesNotMatch(e.news(), /next bar/)
  s.node.handle({ type: 'loadAsset', key: 'pattern', bytes: text('k . . oops') })
  assert.equal(s.posted.at(-1).type, 'error')
  s.play(80)
  e.hear()
  assert.match(e.news(), /^Word 4 /)
  assert.equal(s.read('words'), 64)
  assert.equal(new TextDecoder().decode(s.save().pattern).includes('oops'), false)
})

test('a style to start from sets ports that exist, within their ranges', () => {
  const e = openEditor(ui, profile)
  const select = e.all().find(n => n.tag === 'select')
  const styles = select.children.length - 1
  assert.equal(styles, 7)
  for (let i = 0; i < styles; i++) {
    const from = e.sent().length
    select.value = String(i)
    select.fire('change')
    const sets = e.sent().slice(from).filter(m => m.type === 'parameter')
    const names = view.match(/const SETS = \[(.*)\]/)[1].match(/\w+/g)
    assert.deepEqual(sets.map(m => m.symbol), names)
    const written = view.match(/const STYLES = \[([\s\S]*?)\n\]/)[1].split('\n').filter(Boolean)[i].match(/\[([-\d, ]+)\]/)[1].split(',').map(Number)
    assert.deepEqual(sets.map(m => m.value), written, 'none was clamped')
    for (const m of sets) e.set(m.symbol, m.value)
    assert.equal(select.value, String(i), 'and it is then the one shown')
  }
  e.set('density', 3)
  assert.equal(select.value, '-1')
  const hidden = () => e.all().filter(n => n.attrs.class === 'control' && n.hidden).map(n => n.children[0].textContent)
  e.set('source', 1)
  assert.ok(['Backbeat', 'Density', 'Shuffle', 'Stutter', 'Repeats after'].every(n => hidden().includes(n)))
})
