// tests/jigbeatgen.test.js
//
// JigBeatGen's grid editor and its message path. The processor hands an
// editor's `plugin` message to the module only for a plugin that declares
// messages, and the module reads back the cells and the bar. The generated
// editor is run in a stub frame: a click sends the next state of the cell,
// the grid draws what the module reads back, the arrow keys move one Tab
// stop round it, and the current step is not marked under reduced motion.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { loadProcessor, rustTable } from './support.js'

const root = resolve(import.meta.dirname, '..')
const dir = resolve(root, 'plugins/jigbeatgen')
const wasmPath = resolve(dir, 'jigbeatgen.wasm')
const skip = !existsSync(wasmPath) && 'run plugins/jigbeatgen/build.sh'
const lib = await readFile(resolve(dir, 'src/lib.rs'), 'utf8')
const params = await readFile(resolve(dir, 'src/params.rs'), 'utf8')
const profile = JSON.parse(await readFile(resolve(dir, 'profile.json'), 'utf8'))
const ui = await readFile(resolve(dir, 'ui/index.html'), 'utf8')
const view = await readFile(resolve(dir, 'ui/view.js'), 'utf8')
const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)
const READINGS = rustTable(params, 'reading').map(r => r.name)
const RATE = 48000
const HOST = 'https://host.example'

test('the editor\'s message bytes and cell values are the module\'s', () => {
  const rustByte = name => {
    const m = lib.match(new RegExp(`const ${name}: u8 = (b'(.)'|(\\d+));`))
    return m[2] ? m[2].charCodeAt(0) : Number(m[3])
  }
  const jsNumber = name => Number(view.match(new RegExp(`const ${name} = (0x[\\da-f]+|\\d+)`))[1])
  for (const name of ['SET_CELL', 'CLEAR', 'AUTO', 'LOCK', 'FORBID']) assert.equal(jsNumber(name), rustByte(name), name)
  const read = JSON.parse(ui.match(/const READINGS = (\[[^\]]*\])/)[1])
  assert.deepEqual(read, READINGS)
  assert.ok(ui.includes(view.trim()), 'ui/index.html is stale: run plugins/jigbeatgen/build.sh')
})

test('only a plugin that declares messages passes them to its module', async () => {
  const beat = await readFile(resolve(dir, 'jigbeatgen-processor.js'), 'utf8')
  assert.match(beat, /"messages":true/)
  const arp = await readFile(resolve(root, 'plugins/jigarp/jigarp-processor.js'), 'utf8')
  assert.doesNotMatch(arp, /"messages":true/)
})

async function start () {
  const loaded = await loadProcessor(resolve(dir, 'jigbeatgen-processor.js'), { rate: RATE })
  const processor = new loaded.cls({})
  processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE } })
  const values = {}
  for (const p of ports) values[p.symbol] = new Float32Array([p.default])
  const send = payload => processor.port.onmessage({ data: { type: 'plugin', payload } })
  const readings = () => {
    processor.exports.jig_take_readings()
    return Object.fromEntries(READINGS.map((name, i) => [name, processor.readingsView[i]]))
  }
  const run = beat => {
    processor.port.onmessage({ data: { type: 'transport', playing: true, frame: 0, beat, beatsPerFrame: 2 / RATE, beatsPerBar: 4 } })
    processor.process([], [], values)
  }
  return { processor, send, readings, run, ...loaded }
}

test('the built module takes cells from the editor, saves them, and refuses junk', { skip }, async () => {
  const { send, readings, run, processor, posted } = await start()
  run(0)
  send(new Uint8Array([0x43, 1, 7, 1]))
  send(new Uint8Array([0x43, 0, 0, 2]).buffer)
  send(new Uint8Array([0x43, 9, 0, 1]))
  send('not bytes')
  send(new Uint8Array(9000))
  const r = readings()
  assert.equal(r.locks_2, 1 << 7)
  assert.equal(r.forbids_1, 1)
  assert.ok(Object.keys(r).filter(k => /^(locks|forbids)_/.test(k)).every(k => ['locks_2', 'forbids_1'].includes(k) || r[k] === 0))
  assert.equal(r.note_1, 36)
  assert.ok(bitsOf(r.hits_2).includes(7), 'the locked snare plays this bar')
  assert.ok(!bitsOf(r.hits_1).includes(0), 'the forbidden kick does not')
  // The cells go out with the state, and come back in with it.
  processor.port.onmessage({ data: { type: 'stateRequest', token: 7 } })
  const saved = posted.find(m => m.type === 'state' && m.token === 7).state.state
  assert.equal(saved.byteLength, 5 + 128)
  const again = await start()
  again.processor.port.onmessage({ data: { type: 'init', module: await readFile(wasmPath), sampleRate: RATE, state: { state: saved } } })
  again.run(0)
  assert.equal(again.readings().locks_2, 1 << 7)
  send(new Uint8Array([0x58]))
  assert.equal(readings().locks_2, 0)
})

const bitsOf = mask => Array.from({ length: 16 }, (_, i) => i).filter(i => (mask >> i) & 1)

function node (tag) {
  return {
    tag, attrs: {}, children: [], style: {}, textContent: '', className: '',
    append (...kids) { for (const kid of kids) typeof kid === 'string' ? (this.textContent += kid) : this.children.push(kid) },
    setAttribute (name, value) { this.attrs[name] = String(value) },
    getAttribute (name) { return this.attrs[name] },
    addEventListener (type, f) { (this.listeners ??= {})[type] = f },
    fire (type, event = {}) { this.listeners?.[type]?.(event) },
    focus () { focusedNode = this },
    set hidden (v) { this._hidden = v }, get hidden () { return this._hidden }
  }
}
let focusedNode = null

function editor ({ reduced = false } = {}) {
  const listeners = {}
  const sent = []
  const parent = { postMessage: message => sent.push(message) }
  const byId = { root: node('main'), waiting: node('p'), view: node('section') }
  const document = {
    getElementById: id => byId[id],
    createElement: tag => node(tag),
    createElementNS: (_, tag) => node(tag),
    documentElement: { style: {}, getBoundingClientRect: () => ({ height: 100 }) },
    body: { scrollWidth: 300 }
  }
  const window = { addEventListener: (type, f) => { listeners[type] = f }, matchMedia: () => ({ matches: reduced }) }
  class ResizeObserver { observe () {} }
  const script = ui.match(/<script>([\s\S]*)<\/script>/)[1]
  new Function('parent', 'window', 'document', 'ResizeObserver', script)(parent, window, document, ResizeObserver)
  const fromHost = data => listeners.message({ source: parent, origin: HOST, data })
  fromHost({ type: 'init', parameters: {}, profile: { port: profile.ports } })
  const grid = byId.view.children[0]
  const after = sent.length
  return {
    grid,
    lanes: grid.children,
    cell: (lane, step) => grid.children[lane].children[step + 1],
    where: byId.view.children[1],
    clear: byId.view.children.find(n => n.tag === 'button'),
    relayed: () => sent.slice(after).filter(m => m.type === 'plugin').map(m => [...m.payload]),
    reading: values => {
      const a = new Float32Array(READINGS.length)
      for (const [k, v] of Object.entries(values)) a[READINGS.indexOf(k)] = v
      fromHost({ type: 'plugin', payload: { readings: a } })
    }
  }
}

const ROCK = { note_1: 36, note_2: 38, note_3: 42, note_4: 46, note_5: 39, note_6: 47, note_7: 51, note_8: 56 }

test('the grid draws the module\'s bar and cells, and names every cell', () => {
  const e = editor()
  assert.equal(e.grid.attrs.role, 'group')
  assert.equal(e.lanes.length, 8)
  e.reading({ ...ROCK, bar: 4, step: 2, hits_1: 0b1000, locks_2: 1 << 7, forbids_1: 1 })
  assert.equal(e.lanes[0].children[0].textContent, 'Kick')
  assert.equal(e.lanes[2].children[0].textContent, 'Closed hat')
  assert.equal(e.cell(0, 0).attrs['aria-label'], 'Kick, step 1: forbidden, silent this bar')
  assert.equal(e.cell(0, 3).attrs['aria-label'], 'Kick, step 4: pattern, plays this bar')
  assert.equal(e.cell(1, 7).attrs['aria-label'], 'Snare, step 8: locked on, silent this bar')
  assert.equal(e.cell(1, 7).textContent, '+')
  assert.equal(e.cell(0, 0).textContent, '×')
  assert.match(e.cell(0, 3).className, /\bhit\b/)
  assert.match(e.cell(4, 2).className, /\bnow\b/)
  assert.equal(e.where.textContent, 'Bar 5, step 3.')
})

test('a click sends the next state of the cell, and the grid waits for the module', () => {
  const e = editor()
  e.reading({ ...ROCK, locks_2: 1 << 7, forbids_1: 1 })
  e.cell(3, 5).fire('click')
  e.cell(1, 7).fire('click')
  e.cell(0, 0).fire('click')
  e.clear.fire('click')
  assert.deepEqual(e.relayed(), [[0x43, 3, 5, 1], [0x43, 1, 7, 2], [0x43, 0, 0, 0], [0x58]])
  assert.equal(e.cell(3, 5).textContent, '', 'nothing is drawn until the module reads it back')
})

test('the grid is one Tab stop, walked with the arrow keys', () => {
  const e = editor()
  const stops = () => e.lanes.flatMap(l => l.children.slice(1)).filter(b => b.attrs.tabindex === '0')
  assert.deepEqual(stops(), [e.cell(0, 0)])
  const key = (lane, step, k) => e.cell(lane, step).fire('keydown', { key: k, preventDefault () {} })
  key(0, 0, 'ArrowRight')
  assert.equal(focusedNode, e.cell(0, 1))
  key(0, 1, 'ArrowUp')
  assert.equal(focusedNode, e.cell(7, 1), 'up from the top wraps to the bottom lane')
  key(7, 1, 'End')
  assert.equal(focusedNode, e.cell(7, 15))
  assert.deepEqual(stops(), [e.cell(7, 15)])
})

test('the current step is not marked under reduced motion', () => {
  const e = editor({ reduced: true })
  e.reading({ ...ROCK, bar: 0, step: 2 })
  assert.doesNotMatch(e.cell(0, 2).className, /\bnow\b/)
  assert.equal(e.where.textContent, 'Bar 1, step 3.', 'the text still says where it is')
})
