// tests/headroom.test.js
//
// Ordinary playing stays clear of the limiter an instrument ends in. A limiter cannot be seen in a peak, since nothing passes full scale, so the same
// chord is played with Output where it starts and at -24 dB, and has to come out that far apart.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '../plugins')
const each = (symbol, count) => Array.from({ length: count }, (_, value) => ({ [symbol]: value }))
const SOUNDS = {
  jigsynth: [{}],
  jiggm: [{}],
  jigkeys: [...each('instrument', 4), { instrument: 0, bar_4: 8, bar_3: 8, bar_2: 8, bar_1_6: 8, bar_1_3: 8, bar_1: 8 }],
  jigstring: each('excitation', 3).flatMap(how => each('body', 6).map(body => ({ ...how, ...body }))),
  // Not its membranes (object 2): three drums struck at once are still pressed into the limiter.
  jigperc: [0, 1, 3].flatMap(object => each('material', 4).map(material => ({ object, ...material }))).concat({ resonator: 60 }),
  jigsampler: [{ loop: 1 }]
}

const portsOf = name => JSON.parse(readFileSync(join(root, name, 'profile.json'), 'utf8')).ports
const startsAt = name => portsOf(name).find(port => port.symbol === 'output').default

/** The peak of two seconds of a C major chord at a velocity of 100. */
async function chord (name, settings) {
  const ports = portsOf(name)
  const { instance } = await WebAssembly.instantiate(readFileSync(join(root, name, `${name}.wasm`)), {})
  const e = instance.exports
  e.jig_init(48000)
  ports.forEach((port, i) => e.jig_set_param(i, settings[port.symbol] ?? port.default))
  if (name === 'jigsampler') {
    const bytes = readFileSync(join(root, name, 'default.wav'))
    new Uint8Array(e.memory.buffer, e.jig_asset_ptr(bytes.length), bytes.length).set(bytes)
    assert.ok(e.jig_asset_loaded(bytes.length))
  }
  const frames = e.jig_max_frames()
  const output = [0, 1].map(c => new Float32Array(e.memory.buffer, e.jig_output_ptr(c), frames))
  for (const note of [60, 64, 67]) e.jig_midi(0x90, note, 100)
  let peak = 0
  for (let at = 0; at < 96000; at += frames) {
    e.jig_process(frames)
    for (const channel of output) for (const value of channel) peak = Math.max(peak, Math.abs(value))
  }
  return 20 * Math.log10(peak)
}

for (const [name, sounds] of Object.entries(SOUNDS)) {
  test(`${name} plays a chord clear of its limiter`, async () => {
    for (const settings of sounds) {
      const squashed = await chord(name, { ...settings, output: -24 }) + 24 + startsAt(name) - await chord(name, settings)
      assert.ok(squashed < 0.5, `${JSON.stringify(settings)} loses ${squashed.toFixed(1)} dB`)
    }
  })
}
