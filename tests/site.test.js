// tests/site.test.js
import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, readdirSync, existsSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { execFileSync } from 'node:child_process'
import jsonld from 'jsonld'
import { publishedEntries } from '../../jiggy/src/catalogue/Essentials.js'
import { verifyIntegrity } from '../../jiggy/src/host/Integrity.js'
import { parseText } from '../../jig-spec/src/rdf/parse.js'

test('every release entry has a manual and equivalent profiles at the published IRI', async () => {
  const out = mkdtempSync(join(tmpdir(), 'jig-site-'))
  execFileSync(process.execPath, ['bin/build-site.js', out])
  const entries = await publishedEntries(async () => new Response(readFileSync(join(out, 'index.json'))))
  const dirs = readdirSync('plugins').filter(name => existsSync(join('plugins', name, 'profile.ttl')))
  assert.deepEqual(entries.map(row => row.iri.split('/').at(-2)).sort(), dirs.sort())
  const home = readFileSync(join(out, 'index.html'), 'utf8')
  for (const { iri, digest } of entries) {
    const name = iri.split('/').at(-2)
    const dir = join(out, 'plugins', name)
    const ttl = readFileSync(join(dir, 'profile.ttl'))
    await verifyIntegrity(ttl, digest)
    const dataset = await parseText(ttl.toString(), iri)
    const quads = await jsonld.toRDF(JSON.parse(readFileSync(join(dir, 'profile.jsonld'))))
    assert.equal(dataset.size, quads.length)
    for (const q of quads) assert.ok(dataset.has(q), name)
    assert.ok(home.includes(new URL(iri).pathname))
    const html = readFileSync(join(dir, 'index.html'), 'utf8')
    assert.ok(html.includes(iri))
    assert.ok(!html.includes('Building notes'))
    assert.ok(!existsSync(join(dir, 'src')))
    if (existsSync(join('plugins', name, 'design.md'))) assert.ok(html.includes('Quick start'))
  }
})
