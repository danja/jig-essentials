// tests/release.test.js
//
// A plugin taken out of a session lets its WebAssembly memory go (messaging.md 1.2: `dispose` means release everything).
// Chrome gives a page about 125 memories of any size, so a processor that keeps its module uses one up for good.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { loadProcessor } from './support.js'

const folder = new URL('../plugins/', import.meta.url)
const names = readdirSync(folder).filter(name => existsSync(new URL(`${name}/${name}-processor.js`, folder)))

/** The paths under `value` that reach `memory`, by the exports, the memory or a view of its buffer. */
function holding (value, memory, path = 'processor', seen = new Set()) {
  if (value === null || typeof value !== 'object' || seen.has(value)) return []
  seen.add(value)
  if (value === memory || (ArrayBuffer.isView(value) ? value.buffer : value) === memory.buffer) return [path]
  if (ArrayBuffer.isView(value)) return []
  return Reflect.ownKeys(value).flatMap(key => holding(value[key], memory, `${path}.${String(key)}`, seen))
}

test('there are plugins to look at', () => assert.ok(names.length > 30))

for (const name of names) {
  test(name + ' keeps nothing of its module once disposed, and is silent', async () => {
    const { cls } = await loadProcessor(new URL(`${name}/${name}-processor.js`, folder))
    const p = new cls()
    p.handle({ type: 'init', module: readFileSync(new URL(`${name}/${name}.wasm`, folder)) })
    const { memory } = p.exports
    assert.notDeepEqual(holding(p, memory), [], 'it holds its module while it is loaded')
    p.handle({ type: 'dispose' })
    assert.deepEqual(holding(p, memory), [])
    const out = [new Float32Array(128).fill(1), new Float32Array(128).fill(1)]
    p.process([], [out], {})
    assert.ok(out.every(channel => channel.every(x => x === 0)))
  })
}
