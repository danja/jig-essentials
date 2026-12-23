// bin/build-site.js
import { mkdir, readdir, readFile, writeFile, copyFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import jsonld from 'jsonld'
import { guide, home, manual, outline } from './essentials-docs.js'
import { shapeValidatorFromFile } from '../../jig-spec/src/validate/files.js'
import { pluginDirs } from '../../jiggy/src/catalogue/PluginDirectories.js'
import { listing } from '../../jiggy/src/catalogue/PluginDirectory.js'
import { parseText } from '../../jig-spec/src/rdf/parse.js'
import { readProfile } from '../../jig-spec/src/rdf/ProfileReader.js'
import { verifyIntegrity, digestOf } from '../../jiggy/src/host/Integrity.js'

const source = resolve('.')
const out = resolve(process.argv[2] ?? 'dist/jig-essentials')
await mkdir(out, { recursive: true })
if ((await readdir(out)).length) throw Error('Choose an empty release directory')
const validator = await shapeValidatorFromFile(resolve('../jig-spec/vocabs/shapes.ttl'))
const entries = []
const profiles = []
// The specification's own look, taken from its source so the two sites cannot
// drift apart.
const BRAND = ['favicon.ico', 'favicon.svg', 'apple-touch-icon.png', 'jig-logo-dark.svg', 'jig-social-card.png']
async function put (dir, file, bytes) {
  await mkdir(dir, { recursive: true })
  await readdir(dir)
  await writeFile(join(dir, file), bytes)
}
for (const name of await pluginDirs(join(source, 'plugins'))) {
  const from = join(source, 'plugins', name)
  const to = join(out, 'plugins', name)
  const text = await readFile(join(from, 'profile.ttl'), 'utf8')
  const iri = 'https://strandz.it/jig-essentials/plugins/' + name + '/'
  const dataset = await parseText(text, iri)
  const report = await validator.validate(dataset)
  if (!report.conforms) throw Error(name + ': ' + report.violations[0].message)
  const profile = readProfile(dataset)
  if (profile.iri !== iri) throw Error('Unexpected plugin identity ' + profile.iri)
  for (const resource of [profile.processor, profile.module, profile.ui, profile.skin, ...profile.assets]) {
    if (!resource) continue
    const path = resource.location.slice(profile.iri.length)
    if (!resource.location.startsWith(profile.iri) || !/^(ui\/)?[\w-]+\.[\w-]+$/.test(path)) throw Error(resource.location)
    const bytes = await readFile(join(from, path))
    await verifyIntegrity(bytes, resource.integrity)
    const parts = path.split('/')
    const file = parts.pop()
    await put(join(to, ...parts), file, bytes)
  }
  await put(to, 'profile.ttl', text)
  await put(to, 'profile.jsonld', JSON.stringify(await jsonld.fromRDF([...dataset])))
  profiles.push(profile)
  entries.push({ ...listing(profile, iri), digest: await digestOf(new TextEncoder().encode(text)) })
}
if (!entries.length) throw Error('No Essentials profiles found')
await put(out, 'index.json', JSON.stringify(entries, null, 2) + '\n')
const site = await outline(source, profiles)
for (const { members } of site.groups) {
  for (const { name, picture } of members) {
    await put(join(out, 'plugins', name), 'index.html', manual(site, name))
    if (picture) await put(join(out, 'images'), name + '.png', await readFile(join(source, 'docs/images/plugins', name + '.png')))
  }
}
for (const page of site.guides) await put(join(out, 'docs', page.name), 'index.html', guide(site, page))
await put(out, 'index.html', home(site))
await copyFile(resolve('../jig-spec/bin/docs-site.css'), join(out, 'docs.css'))
await copyFile('bin/essentials.css', join(out, 'site.css'))
await copyFile('bin/site.js', join(out, 'site.js'))
for (const file of BRAND) await copyFile(resolve('../jig-spec/docs/images/jigdaw-brand', file), join(out, file))
await copyFile(join(source, 'LICENSE'), join(out, 'LICENSE'))
console.log(entries.length, 'Essentials profiles built in', out)
