// tests/start.test.js
//
// A plugin sounds as it is set from its first sample. A session being rendered hands a plugin its settings before the first block and may play a
// note on the first beat, so a glide there from the defaults is heard: at Output -24 dB the first note used to come out near full level.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '../plugins')
const plugins = readdirSync(root).filter(name => existsSync(join(root, name, `${name}.wasm`)))
  .map(name => ({ name, ...JSON.parse(readFileSync(join(root, name, 'profile.json'), 'utf8')) }))
const withPort = symbol => plugins.filter(p => p.ports.some(port => port.symbol === symbol))
const BLOCKS = 40

/** The left output of the first blocks, with `settings` made before any of them, given quiet noise and a soft note. */
async function start ({ name, ports, roles }, settings) {
  const { instance } = await WebAssembly.instantiate(readFileSync(join(root, name, `${name}.wasm`)), {})
  const e = instance.exports
  e.jig_init(48000)
  const frames = e.jig_max_frames()
  const view = ptr => new Float32Array(e.memory.buffer, ptr, frames)
  const input = [0, 1].map(c => view(e.jig_input_ptr(c)))
  const output = view(e.jig_output_ptr(0))
  // As the processor does it: every default, then what the session says.
  ports.forEach((port, i) => e.jig_set_param(i, port.default))
  for (const [symbol, value] of Object.entries(settings)) e.jig_set_param(ports.findIndex(p => p.symbol === symbol), value)
  if (roles.includes('trn:Instrument')) e.jig_midi(0x90, 60, 20)
  let state = 7
  const heard = []
  const given = []
  for (let block = 0; block < BLOCKS; block++) {
    for (let i = 0; i < frames; i++) {
      state = (state * 1103515245 + 12345) & 0x7fffffff
      input[0][i] = input[1][i] = ((state / 0x3fffffff) - 1) * 0.05
    }
    given.push(...input[0])
    e.jig_transport(1, block * frames / 24000, 1 / 24000, 4)
    e.jig_process(frames)
    heard.push(...output)
  }
  return { heard, given, latency: e.jig_latency() }
}

const peak = samples => samples.reduce((top, value) => Math.max(top, Math.abs(value)), 0)

for (const plugin of withPort('output')) {
  test(`${plugin.name} starts at its Output level`, async () => {
    const { heard } = await start(plugin, { output: 0 })
    const { heard: quiet } = await start(plugin, { output: -24 })
    assert.ok(heard.every(Number.isFinite))
    const loud = peak(heard)
    // Silent until it is given a sample, so it has no level to compare.
    if (['jigsampler', 'jigchop'].includes(plugin.name)) return
    assert.ok(loud > 1e-4, 'nothing was heard')
    const gain = 10 ** (-24 / 20)
    const worst = peak(quiet.map((value, i) => value - heard[i] * gain))
    assert.ok(worst < loud * gain * 0.01, `off by ${(worst / (loud * gain)).toFixed(2)} of its level`)
  })
}

// With none of the effect in the mix, what is left is the input.
for (const plugin of withPort('mix')) {
  test(`${plugin.name} starts at its Mix`, async () => {
    // Output is a level of its own, and not every plugin starts it at 0 dB.
    const level = plugin.ports.some(port => port.symbol === 'output') ? { output: 0 } : {}
    const { heard, given, latency } = await start(plugin, { mix: 0, ...level })
    const worst = peak(heard.slice(latency).map((value, i) => value - given[i]))
    assert.ok(worst < 0.05 * 0.01, `differs from the input by ${worst.toFixed(4)}, with ${latency} frames of latency`)
  })
}
