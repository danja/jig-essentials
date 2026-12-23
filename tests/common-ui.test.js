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

function frame (profile, tall = { beside: 100, without: 100 }) {
  const sent = []
  const listeners = {}
  const parent = { postMessage: (message, origin) => sent.push({ message, origin }) }
  const element = () => ({ hidden: false, append () {}, addEventListener () {}, setAttribute () {} })
  const media = { matches: false, addEventListener: (type, f) => { media.listener = f } }
  const window = { addEventListener: (type, f) => { listeners[type] = f }, matchMedia: () => media }
  const root = { style: {}, getBoundingClientRect: () => ({ height: root.style.overflowY === 'hidden' ? tall.without : tall.beside }) }
  const document = {
    getElementById: element,
    documentElement: root,
    body: { scrollWidth: 300 }
  }
  class ResizeObserver { observe () {} }
  // The runtime splices its ports when init arrives, so each frame needs its
  // own table; sharing the module-level one leaks a profile between tests.
  const ports = PORTS.map(p => ({ ...p }))
  const jig = new Function('PORTS', 'READINGS', 'parent', 'window', 'document', 'ResizeObserver',
    `${source}; return jig`)(ports, [], parent, window, document, ResizeObserver)
  jig.start()
  const fromHost = data => listeners.message({ source: parent, origin: HOST, data })
  fromHost({ type: 'init', parameters: { gain: 3 }, profile })
  const after = sent.length
  return { jig, fromHost, listeners, media, ports, root, resizes: () => sent.map(s => s.message).filter(m => m.type === 'resize'),
    sent: () => sent.slice(after).map(s => (assert.equal(s.origin, HOST), s.message)) }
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

test('the height asked for is enough with a scrollbar and without, and scrolling is given back', () => {
  // A graph is shorter beside a scrollbar, and wrapped text is taller.
  for (const tall of [{ beside: 100, without: 110 }, { beside: 110, without: 100 }]) {
    const { resizes, root } = frame(undefined, tall)
    assert.deepEqual(resizes(), [{ type: 'resize', width: 300, height: 110 }])
    assert.equal(root.style.overflowY, '', 'a host may refuse the height, and then the frame has to scroll')
  }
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

test('init profile replaces the inlined ports in place', () => {
  const profile = { port: [
    { symbol: 'gain', name: 'Gain', minimum: -12, maximum: 12, default: 0 },
    { symbol: 'freq', name: 'Frequency', minimum: 100, maximum: 1000, default: 200,
      scalePoint: [{ label: 'Low', value: 100 }] }
  ] }
  const { jig, ports, sent } = frame(profile)
  assert.equal(ports, jig.ports, 'views and the runtime share one table')
  assert.equal(ports[0].maximum, 12)
  assert.equal(ports[1].scalePoints[0].label, 'Low')
  jig.set('gain', 20)
  assert.deepEqual(sent(), [{ type: 'parameter', symbol: 'gain', value: 12 }])
})

test('reduced motion is readable and announced', () => {
  const { jig, media } = frame()
  const seen = []
  jig.onReducedMotion(value => seen.push(value))
  assert.equal(jig.reducedMotion(), false)
  media.matches = true
  media.listener({ matches: true })
  assert.equal(jig.reducedMotion(), true)
  assert.deepEqual(seen, [true])
})
