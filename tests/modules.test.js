// tests/modules.test.js
//
// Every built module, checked as a file. A plugin's state is zero memory
// until init builds it; when a static's initial value is not all zeros, the
// whole of it is written into the module's data section, zeros included, and
// the module grows by the size of its buffers (JigLimit went to 175 KB this
// way; the Plugin trait in crates/jig-dsp/src/plugin.rs explains). Nothing here should need more
// than a few kilobytes of initialised data.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync, readdirSync } from 'node:fs'
import { join, resolve } from 'node:path'

const plugins = resolve(import.meta.dirname, '../plugins')
const MAX_DATA_BYTES = 4096
// JigGM's 128 built-in programs are a real table: 128 rows of about 150 bytes. A baked-in buffer would still be far over.
const ALLOWED = { 'jiggm/jiggm.wasm': 20480 }

const modules = readdirSync(plugins, { withFileTypes: true })
  .filter(entry => entry.isDirectory())
  .flatMap(entry => readdirSync(join(plugins, entry.name))
    .filter(name => name.endsWith('.wasm'))
    .map(name => join(plugins, entry.name, name)))

/** Byte length of each section, by id, from the module's own framing. */
function sections (bytes) {
  const sizes = new Map()
  let i = 8
  const leb = () => {
    let result = 0
    let shift = 0
    for (;;) {
      const byte = bytes[i++]
      result += (byte & 0x7f) * 2 ** shift
      shift += 7
      if (byte < 0x80) return result
    }
  }
  while (i < bytes.length) {
    const id = bytes[i++]
    const size = leb()
    sizes.set(id, (sizes.get(id) ?? 0) + size)
    i += size
  }
  return sizes
}

test('there are modules to check', () => {
  assert.ok(modules.length > 0, 'run npm run build')
})

for (const path of modules) {
  test(`${path.slice(plugins.length + 1)} carries no large initialised data`, () => {
    const data = sections(readFileSync(path)).get(11) ?? 0
    assert.ok(data <= (ALLOWED[path.slice(plugins.length + 1)] ?? MAX_DATA_BYTES), `${data} bytes of data`)
  })
}
