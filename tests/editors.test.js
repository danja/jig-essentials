// tests/editors.test.js
//
// Collection-wide editor checks that need no browser. Every hand-written view
// is audited as source: focusable nodes must be named, parameter changes must
// go through jig.set, and a pointer drag must be bracketed by jig.begin/end.
// An axe-core pass is deliberately a manual audit (docs/common-ui.md section
// 8): it needs a browser dependency, while these rules can run on every build.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readdir, readFile } from 'node:fs/promises'
import { resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
const plugins = resolve(root, 'plugins')
const names = (await readdir(plugins, { withFileTypes: true }))
  .filter(e => e.isDirectory())
  .map(e => e.name)
  .sort()

/** Read every hand-written view; a plugin with no view.js has nothing to audit. */
async function views () {
  const found = []
  for (const name of names) {
    try {
      const source = await readFile(resolve(plugins, name, 'ui/view.js'), 'utf8')
      found.push({ name, source })
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
    }
  }
  assert.ok(found.length >= 10, 'the collection has hand-written views to audit')
  return found
}

test('every focusable node has an accessible name', async () => {
  for (const { name, source } of await views()) {
    const focusable = /tabindex:\s*0|role:\s*'(button|slider|application)'/.test(source)
    if (!focusable) continue
    assert.ok(/aria-label|aria-labelledby/.test(source), `${name}: a focusable node has no name`)
  }
})

test('views never change a parameter or post a message directly', async () => {
  for (const { name, source } of await views()) {
    assert.ok(!/postMessage\s*\(/.test(source), `${name}: a view must not post to the host itself`)
    assert.ok(!/jig\.params\[[^\]]+\]\s*=(?!=)/.test(source), `${name}: a view must not assign a parameter`)
    assert.ok(!/type:\s*'parameter'/.test(source), `${name}: a view must use jig.set`)
  }
})

test('every pointer drag is bracketed by a gesture', async () => {
  for (const { name, source } of await views()) {
    if (!/onpointerdown/.test(source)) continue
    // A view that sets no parameter, and only sends its module messages, has no gesture to open.
    if (/jig\.relay\s*\(/.test(source) && !/jig\.set\s*\(/.test(source)) continue
    assert.ok(/jig\.begin\s*\(/.test(source), `${name}: a drag opens no gesture`)
    assert.ok(/jig\.end\s*\(/.test(source), `${name}: a drag closes no gesture`)
    // A press that follows no movement, such as a tap, ends where it began.
    if (!/onpointermove/.test(source)) continue
    assert.ok(/onpointerup|onpointercancel/.test(source), `${name}: no gesture is closed on release`)
  }
})

test('every generated editor inlines the shared runtime and curves', async () => {
  const common = (await readFile(resolve(root, 'ui/common.js'), 'utf8')).trim()
  const curves = (await readFile(resolve(root, 'ui/curves.js'), 'utf8')).trim()
  let checked = 0
  for (const name of names) {
    let html
    try {
      html = await readFile(resolve(plugins, name, 'ui/index.html'), 'utf8')
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
      continue
    }
    checked++
    assert.ok(html.includes(common), `${name}: ui/index.html has an old common.js`)
    assert.ok(html.includes(curves), `${name}: ui/index.html has an old curves.js`)
  }
  assert.ok(checked > 10, 'the collection has generated editors to check')
})

test('every generated editor inlines the current components its view uses', async () => {
  const dir = resolve(root, 'ui/components')
  const files = (await readdir(dir)).filter(f => f.endsWith('.js')).sort()
  const components = new Map(await Promise.all(files.map(async f =>
    [f.slice(0, -3), (await readFile(resolve(dir, f), 'utf8')).trim()])))
  let checked = 0
  for (const name of names) {
    let view, html
    try {
      [view, html] = await Promise.all([
        readFile(resolve(plugins, name, 'ui/view.js'), 'utf8'),
        readFile(resolve(plugins, name, 'ui/index.html'), 'utf8')
      ])
    } catch (error) {
      if (error.code !== 'ENOENT') throw error
      continue
    }
    const used = new Set()
    const need = source => {
      for (const [component, code] of components) {
        if (used.has(component) || !new RegExp(`jig\\.components\\.${component}\\b`).test(source)) continue
        used.add(component)
        assert.ok(html.includes(code), `${name}: ui/index.html has an old ${component}.js`)
        need(code)
      }
    }
    need(view)
    checked += used.size
  }
  assert.ok(checked >= 6, 'the collection uses shared components')
})
