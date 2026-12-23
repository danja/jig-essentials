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
import { GROUPS } from '../bin/site-groups.js'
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
    assert.ok(home.includes(`href="plugins/${name}/"`), name + ' is not in the catalogue')
    const html = readFileSync(join(dir, 'index.html'), 'utf8')
    assert.ok(html.includes(iri))
    assert.ok(!html.includes('Building notes'))
    assert.ok(!existsSync(join(dir, 'src')))
    if (existsSync(join('plugins', name, 'design.md'))) assert.ok(html.includes('Quick start'))
  }
  // Every plugin is in exactly one group, and no group names one that is gone.
  assert.deepEqual(GROUPS.flatMap(g => g.members).sort(), dirs, 'place it in bin/site-groups.js')

  const pages = readdirSync(out, { recursive: true }).filter(f => f.endsWith('index.html') && !f.includes('/ui/'))
  assert.equal(pages.length, dirs.length + 4)
  for (const file of pages) {
    const html = readFileSync(join(out, file), 'utf8')
    // Links are relative, so the site works at either address and from a folder.
    for (const [, target] of html.matchAll(/(?:href|src)="(?!https:)([^"]*)"/g)) {
      const [path, id] = target.split('#')
      const at = path ? join(out, file, '..', path) : join(out, file)
      assert.ok(existsSync(at), `${file} links to ${target}`)
      if (id) {
        const page = readFileSync(at.endsWith('.html') ? at : join(at, 'index.html'), 'utf8')
        assert.ok(page.includes(`id="${id}"`), `${file} links to ${target}`)
      }
    }
    // A stacked row on a phone names each value from this.
    for (const [cell] of html.matchAll(/<td\b[^>]*>/g)) assert.match(cell, /role="cell" data-label="/, file)
  }

  // nosniff is on, so a type nginx does not know is a file the browser refuses.
  const nginx = readFileSync('deploy/jig-essentials.conf', 'utf8').match(/types \{([^}]*)\}/)[1]
  for (const file of readdirSync(out)) {
    const type = file.match(/\.(\w+)$/)?.[1]
    if (type) assert.match(nginx, new RegExp(`\\b${type}\\b`), file)
  }
})
