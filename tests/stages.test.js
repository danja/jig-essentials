// tests/stages.test.js
//
// A port that uses a stage's symbol (output, mix, stereo_mode, link) is that
// stage's port in every plugin: same name, range, unit and steps. Only its
// comment and display priority may differ. This holds every profile in the
// collection to bin/stages.js, whether its plugin.js imports it or not.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { definitions, output } from '../bin/stages.js'

const plugins = resolve(import.meta.dirname, '../plugins')
const OWN = new Set(['comment', 'displayPriority', 'paramIndex', 'group'])
const fixed = port => Object.fromEntries(Object.entries(port).filter(([key]) => !OWN.has(key)))

for (const name of readdirSync(plugins).filter(n => existsSync(join(plugins, n, 'profile.json')))) {
  test(`${name}: stage ports are the stages' own`, () => {
    const profile = JSON.parse(readFileSync(join(plugins, name, 'profile.json'), 'utf8'))
    for (const port of profile.ports.filter(p => p.symbol in definitions)) {
      assert.deepEqual(fixed(port), fixed(definitions[port.symbol]), `${name} ${port.symbol}`)
    }
  })
}

test('a plugin can change only a stage port\'s comment and priority', () => {
  assert.equal(output({ comment: 'Last.' }).comment, 'Last.')
  assert.throws(() => output({ maximum: 12 }), /cannot override maximum/)
})
