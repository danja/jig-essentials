// bin/essentials-docs.js
import { readFile, readdir } from 'node:fs/promises'
import { join } from 'node:path'
import { marked } from 'marked'

const escape = value => String(value).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
const markdown = text => marked.parse(text, { renderer: Object.assign(new marked.Renderer(), {
  html: token => escape(token.text)
}) })

const guides = ['building-plugins', 'common-dsp', 'common-ui']
const page = (title, body) => `<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>${escape(title)} | Jig Essentials</title>
<link rel="stylesheet" href="/jig-essentials/site.css">
<header><a href="/jig-essentials/">Jig Essentials</a><a href="/jig-essentials/#guides">Developer guides</a><a href="https://strandz.it/jiggy/">Open Jiggy</a><a href="https://strandz.it/jig-spec/">Jig specification</a></header>
<main>${body}</main></html>\n`

export async function manual (from, profile) {
  let body
  const files = await readdir(from)
  if (files.includes('design.md')) {
    const design = await readFile(join(from, 'design.md'), 'utf8')
    const sections = design.split(/^## Building notes\s*$/m)
    if (sections.length !== 2) throw Error('Check the manual boundary in ' + from)
    body = markdown(sections[0].replace(/^>.*$/gm, ''))
  } else {
    const rows = profile.ports.map(p => `<tr><th>${escape(p.name)}</th><td>${p.minimum} to ${p.maximum}</td><td>${p.defaultValue}</td><td>${p.comment ? escape(p.comment) : ''}</td></tr>`).join('')
    body = `<h1>${escape(profile.label)}</h1><p>${escape(profile.comment)}</p>
<h2>Controls</h2><table><thead><tr><th>Name</th><th>Range</th><th>Default</th><th>Description</th></tr></thead><tbody>${rows}</tbody></table>`
  }
  return page(profile.label, `${body}<h2>Load in a host</h2><p>Use this plugin IRI in Jiggy’s Load by IRI field.</p>
<code>${escape(profile.iri)}</code><p>Profile in <a href="profile.ttl">Turtle</a> or <a href="profile.jsonld">JSON-LD</a></p>`)
}

export async function documentation (source, out, entries, put) {
  const links = []
  for (const name of guides) {
    const text = await readFile(join(source, 'docs', name + '.md'), 'utf8')
    const title = text.split('\n')[0].slice(2)
    const html = markdown(text).replace(/<code>docs\/(building-plugins|common-dsp|common-ui)\.md<\/code>/g, '<a href="../$1/">$1</a>')
    await put(join(out, 'docs', name), 'index.html', page(title, html))
    links.push(`<li><a href="docs/${name}/">${escape(title)}</a></li>`)
  }
  const cards = entries.map(e => `<li><a href="${new URL(e.iri).pathname}">${escape(e.label)}</a><p>${escape(e.comment)}</p></li>`)
  await put(out, 'index.html', page('Plugin manuals', `<h1>Jig Essentials</h1>
<p>Choose a plugin for its controls, instructions and permanent address. Paste that address into a Jig host to load it.</p>
<h2>Plugin manuals</h2><ul class="library">${cards.join('\n')}</ul>
<h2 id="guides">Developer guides</h2><ul>${links.join('')}</ul><a href="LICENSE">Licence</a>`))
}
