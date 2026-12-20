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

const plugins = resolve(import.meta.dirname, '../plugins')
const described = readdirSync(plugins).filter(name => existsSync(join(plugins, name, 'plugin.js')))

for (const name of described) {
  test(`${name}: generated files are current`, async () => {
    const files = await generate(join(plugins, name))
    for (const [path, content] of Object.entries(files)) {
      const onDisk = join(plugins, name, path)
      assert.ok(existsSync(onDisk), `${name}/${path} missing: run plugins/${name}/build.sh`)
      assert.ok(readFileSync(onDisk, 'utf8') === content, `${name}/${path} is stale: run plugins/${name}/build.sh`)
    }
  })
}
