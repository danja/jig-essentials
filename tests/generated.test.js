// tests/generated.test.js
//
// Every plugin with a plugin.js has its profile.json, src/params.rs,
// processor and editor generated from it by bin/generate.js. Regenerate each
// in memory and compare with what is on disk, so a hand edit to a generated
// file, or a plugin.js change without a build, fails here.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { generate } from '../bin/generate.js'
import { parseText } from '../../jig-spec/src/rdf/parse.js'
import { readProfile } from '../../jig-spec/src/rdf/ProfileReader.js'
import { verifyIntegrity } from '../../jiggy/src/host/Integrity.js'

const plugins = resolve(import.meta.dirname, '../plugins')
const described = readdirSync(plugins).filter(name => existsSync(join(plugins, name, 'plugin.js')))

for (const name of described) {
  const dir = join(plugins, name)

  test(`${name}: generated files are current`, async () => {
    const files = await generate(dir)
    for (const [path, content] of Object.entries(files)) {
      const onDisk = join(dir, path)
      assert.ok(existsSync(onDisk), `${name}/${path} missing: run plugins/${name}/build.sh`)
      assert.ok(readFileSync(onDisk, 'utf8') === content, `${name}/${path} is stale: run plugins/${name}/build.sh`)
    }
  })

  test(`${name}: profile digests match the built files`, async () => {
    const template = JSON.parse(readFileSync(join(dir, 'profile.json'), 'utf8'))
    const ttl = readFileSync(join(dir, 'profile.ttl'), 'utf8')
    const dataset = await parseText(ttl, template.iri)
    const profile = readProfile(dataset)
    for (const resource of [profile.processor, profile.module, profile.ui, profile.skin, ...profile.assets]) {
      if (!resource) continue
      const path = resource.location.slice(profile.iri.length)
      assert.ok(resource.location.startsWith(profile.iri), `${name}: unexpected resource ${resource.location}`)
      await verifyIntegrity(readFileSync(join(dir, path)), resource.integrity)
    }
  })
}
