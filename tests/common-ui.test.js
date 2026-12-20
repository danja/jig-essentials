// tests/common-ui.test.js
//
// The editor runtime every generated jig:ui shares (ui/common.js), run
// against a stub frame and host: it must render from what the host sends
// back rather than from what it asked for (messaging.md 2.3), and bracket
// drags with gestures.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'

const source = await readFile(resolve(import.meta.dirname, '../ui/common.js'), 'utf8')
const HOST = 'https://host.example'
const PORTS = [
  { symbol: 'gain', default: 0, minimum: -24, maximum: 24 },
  { symbol: 'freq', default: 1000, minimum: 20, maximum: 20000 }
]

function frame () {
  const sent = []
  const listeners = {}
  const parent = { postMessage: (message, origin) => sent.push({ message, origin }) }
  const element = () => ({ hidden: false, append () {}, addEventListener () {}, setAttribute () {} })
  const window = { addEventListener: (type, f) => { listeners[type] = f } }
  const document = {
    getElementById: element,
    documentElement: { getBoundingClientRect: () => ({ height: 100 }) },
    body: { scrollWidth: 300 }
  }
  class ResizeObserver { observe () {} }
  const jig = new Function('PORTS', 'READINGS', 'parent', 'window', 'document', 'ResizeObserver',
    `${source}; return jig`)(PORTS, [], parent, window, document, ResizeObserver)
  jig.start()
  const fromHost = data => listeners.message({ source: parent, origin: HOST, data })
  fromHost({ type: 'init', parameters: { gain: 3 } })
  const after = sent.length
  return { jig, fromHost, listeners, sent: () => sent.slice(after).map(s => (assert.equal(s.origin, HOST), s.message)) }
}

test('set asks the host and changes nothing until the host answers', () => {
  const { jig, fromHost, sent } = frame()
  const seen = []
  jig.onParam.push(symbol => seen.push(symbol))
  jig.set('gain', 30)
  assert.deepEqual(sent(), [{ type: 'parameter', symbol: 'gain', value: 24 }], 'clamped to the port')
  assert.equal(jig.params.gain, 3, 'no optimistic change')
  assert.deepEqual(seen, [], 'no redraw from a request')
  fromHost({ type: 'parameter', symbol: 'gain', value: 12 })
  assert.equal(jig.params.gain, 12, 'the host\'s value, not the one asked for')
  assert.deepEqual(seen, ['gain'])
})

test('set ignores unknown ports and non-numbers', () => {
  const { jig, sent } = frame()
  jig.set('nonesuch', 1)
  jig.set('gain', NaN)
  assert.deepEqual(sent(), [])
})

test('a drag is one gesture per parameter, closed once', () => {
  const { jig, sent } = frame()
  jig.begin('freq', 'gain')
  jig.begin('freq')
  jig.set('freq', 500)
  jig.set('freq', 600)
  jig.end('freq', 'gain')
  jig.end('freq')
  assert.deepEqual(sent(), [
    { type: 'gesture', symbol: 'freq', phase: 'begin' },
    { type: 'gesture', symbol: 'gain', phase: 'begin' },
    { type: 'parameter', symbol: 'freq', value: 500 },
    { type: 'parameter', symbol: 'freq', value: 600 },
    { type: 'gesture', symbol: 'freq', phase: 'end' },
    { type: 'gesture', symbol: 'gain', phase: 'end' }
  ])
})

test('losing focus closes every open gesture', () => {
  const { jig, listeners, sent } = frame()
  jig.begin('gain')
  listeners.blur()
  listeners.blur()
  assert.deepEqual(sent(), [
    { type: 'gesture', symbol: 'gain', phase: 'begin' },
    { type: 'gesture', symbol: 'gain', phase: 'end' }
  ])
})

test('trigger and relay send their own message types', () => {
  const { jig, sent } = frame()
  jig.trigger('reset')
  jig.relay({ learn: true })
  assert.deepEqual(sent(), [{ type: 'trigger', symbol: 'reset' }, { type: 'plugin', payload: { learn: true } }])
})
