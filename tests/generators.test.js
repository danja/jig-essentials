// tests/generators.test.js
//
// Checks across every MIDI generator, which make no audio for the headless renderer to hear. Each is
// loaded as a module, given a playing transport, and its MIDI out is read through the ABI: it must
// play something at its defaults, send only well-formed messages inside the block, end every note it
// starts, and stay well-formed with every port at both ends of its range and with an odd transport.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '../plugins')
const generators = readdirSync(root).filter(name => {
  const profile = join(root, name, 'profile.json')
  return existsSync(profile) && existsSync(join(root, name, `${name}.wasm`)) && JSON.parse(readFileSync(profile, 'utf8')).roles.includes('trn:MidiGenerator')
})

async function load (name) {
  const { instance } = await WebAssembly.instantiate(readFileSync(join(root, name, `${name}.wasm`)), {})
  const e = instance.exports
  e.jig_init(48000)
  // A chord held on MIDI in, for those that play what they are given (it is ignored by the rest).
  for (const note of [60, 64, 67]) e.jig_midi(0x90, note, 100)
  return e
}

/** Play `seconds` of song at `bpm` from `beat0`; returns the messages as [frame in the song, status, d1, d2]. */
function play (e, { seconds = 20, bpm = 120, beat0 = 0, perBar = 4, playing = 1, block } = {}) {
  const frames = Math.min(block ?? e.jig_max_frames(), e.jig_max_frames())
  const bpf = bpm / 60 / 48000
  const sent = []
  for (let n = 0; n < seconds * 48000; n += frames) {
    e.jig_transport(playing, beat0 + n * bpf, bpf, perBar)
    e.jig_process(frames)
    const count = e.jig_midi_out_count()
    const rows = new Uint32Array(e.memory.buffer, e.jig_midi_out_ptr(), count * 2)
    for (let i = 0; i < count; i++) {
      const [frame, packed] = [rows[2 * i], rows[2 * i + 1]]
      sent.push([n + frame, packed >> 16 & 255, packed >> 8 & 255, packed & 255, frame, packed >>> 24])
    }
  }
  return sent
}

function wellFormed (sent, frames) {
  const held = new Map()
  for (const [, status, d1, d2, frame, size] of sent) {
    assert.equal(size, 3)
    assert.ok(frame < frames, `frame ${frame} is outside the block`)
    assert.ok(d1 < 128 && d2 < 128, 'data bytes are seven bits')
    const kind = status & 0xf0
    assert.ok(kind === 0x80 || kind === 0x90, `status ${status.toString(16)}`)
    const key = `${status & 15}:${d1}`
    held.set(key, (held.get(key) ?? 0) + (kind === 0x90 ? 1 : -1))
    assert.ok(held.get(key) >= 0, `a note-off for a note not on: ${key}`)
  }
  return held
}

test('there are generators to check', () => assert.ok(generators.length > 0))

for (const name of generators) {
  const profile = JSON.parse(readFileSync(join(root, name, 'profile.json'), 'utf8'))
  const ports = [...profile.ports].sort((a, b) => a.paramIndex - b.paramIndex)

  test(`${name}: plays at its defaults, in any block size, and ends every note when the transport stops`, async () => {
    const e = await load(name)
    const frames = e.jig_max_frames()
    const sent = play(e, { seconds: 30 })
    assert.ok(sent.filter(m => m[1] >> 4 === 9).length > 8, 'it plays something')
    wellFormed(sent, frames)
    // Stopped, with the keys let go (an arpeggiator runs on while keys are held): nothing is left sounding.
    for (const note of [60, 64, 67]) e.jig_midi(0x80, note, 0)
    const stop = play(e, { seconds: 1, beat0: 60, playing: 0 })
    const held = wellFormed([...sent, ...stop], frames)
    assert.ok([...held.values()].every(v => v === 0), `hanging notes: ${[...held].filter(([, v]) => v)}`)
    // The same song in other block sizes sends the same notes.
    for (const block of [1 + (frames >> 1), 37]) {
      const f = await load(name)
      const again = play(f, { seconds: 4, block })
      assert.deepEqual(again.filter(m => m[0] < 4 * 48000 && m[1] >> 4 === 9).map(m => m.slice(0, 4)), sent.filter(m => m[0] < 4 * 48000 && m[1] >> 4 === 9).map(m => m.slice(0, 4)), `block ${block}`)
    }
  })

  test(`${name}: sends well-formed MIDI at every extreme and on an odd transport`, async () => {
    for (const port of ports) {
      for (const value of [port.minimum, port.maximum]) {
        const e = await load(name)
        e.jig_set_param(port.paramIndex, value)
        const sent = play(e, { seconds: 6 })
        wellFormed(sent, e.jig_max_frames())
      }
    }
    for (const t of [{ bpm: 20 }, { bpm: 400 }, { perBar: 3 }, { perBar: 7 }, { beat0: 1234.5 }, { perBar: 0 }]) {
      const e = await load(name)
      wellFormed(play(e, { seconds: 5, ...t }), e.jig_max_frames())
    }
  })
}
