// bin/essentials-docs.js
//
// The pages of the published site: the catalogue, a manual per plugin, and the
// developer guides. It looks like the Jig specification's site because it uses
// that site's stylesheet, logo and class names (bin/build-site.js copies them);
// bin/essentials.css adds only what the specification's pages do not have.
import { readFile, readdir } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { grouped } from './site-groups.js'
import { escape, markdown, table } from './site-markdown.js'

const SITE = 'https://strandz.it/jig-essentials/'
const REPO = 'https://github.com/danja/jig-essentials'
const GUIDES = [
  { name: 'building-plugins', about: 'Make a plugin, from an empty folder to a published profile.' },
  { name: 'common-dsp', about: 'The shared Rust blocks and stages, and what each one is for.' },
  { name: 'common-ui', about: 'The shared editor runtime, its components and its accessibility rules.' }
]

const KINDS = [['MidiGenerator', 'MIDI generator'], ['Instrument', 'Instrument'], ['AudioEffect', 'Audio effect']]
const kindOf = roles => KINDS.find(([role]) => roles.some(r => r.endsWith(role)))?.[1] ?? 'Plugin'
const nameOf = iri => iri.split('/').at(-2)
const firstSentence = text => text.split(/(?<=\.)\s/)[0]

/** What every page needs to know about the whole site: plugins in groups, and guides. */
export async function outline (source, profiles) {
  const byName = new Map()
  for (const profile of profiles) {
    const name = nameOf(profile.iri)
    const dir = join(source, 'plugins', name)
    const design = (await readdir(dir)).includes('design.md') ? await readFile(join(dir, 'design.md'), 'utf8') : null
    byName.set(name, {
      name, profile, design, kind: kindOf(profile.roles),
      // A design opens "# JigEQ: Eight-band Parametric EQ"; the part after the name says what it is.
      role: design?.match(/^# [^:\n]+: (.+)$/m)?.[1] ?? null,
      picture: existsSync(join(source, 'docs/images/plugins', `${name}.png`))
    })
  }
  const groups = grouped([...byName.keys()]).map(g => ({ ...g, members: g.members.map(name => byName.get(name)) }))
  const guides = []
  for (const guide of GUIDES) {
    const text = await readFile(join(source, 'docs', `${guide.name}.md`), 'utf8')
    guides.push({ ...guide, text, title: text.split('\n')[0].slice(2) })
  }
  return { groups, guides }
}

function menu ({ groups, guides }, root, current) {
  const link = (href, label) => `<a href="${root}${href}"${href === current ? ' aria-current="page"' : ''}>${escape(label)}</a>`
  const section = (title, links) => `<div class="nav-group"><h2>${escape(title)}</h2>\n${links.join('\n')}</div>`
  return [
    section('Collection', [link('index.html', 'All plugins')]),
    ...groups.map(g => section(g.title, g.members.map(p => link(`plugins/${p.name}/`, p.profile.label)))),
    section('Developer guides', guides.map(g => link(`docs/${g.name}/`, g.title))),
    section('Elsewhere', [
      '<a href="https://strandz.it/jiggy/">Open Jiggy</a>',
      '<a href="https://strandz.it/jig-spec/">Jig specification</a>'
    ])
  ].join('\n')
}

/** `path` is the page's own address below the site's root, '' for the home page. */
function page (site, { path, title, description, body, from }) {
  const root = path ? '../../' : ''
  const home = !path
  const heading = home ? 'Jig Essentials' : `${title} : Jig Essentials`
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(heading)}</title>
<meta name="description" content="${escape(description)}">
<meta name="theme-color" content="#10183A">
<link rel="icon" href="${root}favicon.ico" sizes="any">
<link rel="icon" href="${root}favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="${root}apple-touch-icon.png">
<meta property="og:title" content="${escape(heading)}">
<meta property="og:description" content="${escape(description)}">
<meta property="og:image" content="${SITE}jig-social-card.png">
<meta property="og:url" content="${SITE}${path}">
<meta name="twitter:card" content="summary_large_image">
<link rel="stylesheet" href="${root}docs.css">
<link rel="stylesheet" href="${root}site.css">
<script src="${root}site.js" defer></script>
</head>
<body>
<a class="skip" href="#content">Skip to content</a>
<div class="shell${home ? ' catalogue' : ''}">
<header class="sidebar">
<a class="brand" href="${root}index.html"${home ? ' aria-current="page"' : ''}><img src="${root}jig-logo-dark.svg" alt="Jig" width="336" height="200"></a>
<p class="tagline">Jig Essentials</p>
<details class="menu">
<summary>Menu</summary>
<nav aria-label="Site">
${menu(site, root, path || 'index.html')}
</nav>
</details>
<script>if (matchMedia('(min-width: 901px)').matches) document.querySelector('.menu').open = true</script>
<a class="github" href="${REPO}">Source on GitHub &#8599;</a>
</header>
<main id="content" tabindex="-1">
<article>
${body}
</article>
<footer><p>${from ? `Generated from <a href="${REPO}/blob/main/${from}">${escape(from)}</a>. ` : ''}<a href="${root}LICENSE">MIT licence</a>.</p></footer>
</main>
</div>
</body>
</html>
`
}

function controls (profile) {
  const range = p => p.scalePoints?.length ? p.scalePoints.map(s => s.label).join(', ') : `${p.minimum} to ${p.maximum}`
  return `<h2>Controls</h2>\n${table(['Name', 'Range', 'Default', 'Description'],
    profile.ports.map(p => [p.name, range(p), p.defaultValue, p.comment ?? ''].map(escape)))}`
}

export function manual (site, name) {
  const group = site.groups.find(g => g.members.some(p => p.name === name))
  const { profile, design, role, kind, picture } = group.members.find(p => p.name === name)
  const { iri, label, comment } = profile
  let body = controls(profile)
  if (design) {
    const sections = design.split(/^## Building notes\s*$/m)
    if (sections.length !== 2) throw Error('Check the manual boundary in ' + name)
    // The heading is drawn above, the status line is for builders, and the rule only divides the two halves.
    body = markdown(sections[0].replace(/^# .*$/m, '').replace(/^>.*$/gm, '').replace(/\n---\s*$/, '\n'))
  }
  return page(site, {
    path: `plugins/${name}/`,
    title: label,
    description: comment,
    from: `plugins/${name}/${design ? 'design.md' : 'plugin.js'}`,
    body: `<p class="kicker"><a href="../../index.html#${group.id}">${escape(group.title)}</a> · ${kind}</p>
<h1>${escape(label)}${role ? ` <span>${escape(role)}</span>` : ''}</h1>
<p class="lede">${escape(comment)}</p>
${picture ? `<img class="shot" src="../../images/${name}.png" alt="${escape(label)}'s interface" width="640">` : ''}
<section class="load" aria-labelledby="load">
<h2 id="load">Load it</h2>
<p>Copy this address into the <strong>Load by IRI</strong> field of a Jig host such as <a href="https://strandz.it/jiggy/">Jiggy</a>.</p>
<p class="address"><code id="iri">${escape(iri)}</code> <button type="button" data-copy="iri" hidden>Copy address</button></p>
<p>Profile: <a href="profile.ttl">Turtle</a> or <a href="profile.jsonld">JSON-LD</a>. Code: <a href="${REPO}/tree/main/plugins/${name}">source</a>.</p>
</section>
${body}`
  })
}

export function guide (site, { name, title, text }) {
  const html = markdown(text)
    .replace(/<code>docs\/(building-plugins|common-dsp|common-ui)\.md<\/code>/g, '<a href="../$1/">$1</a>')
    .replaceAll('<code>docs/plugins.md</code>', `<a href="${REPO}/blob/main/docs/plugins.md">docs/plugins.md</a>`)
  const { about } = GUIDES.find(g => g.name === name)
  return page(site, { path: `docs/${name}/`, title, description: about, body: html, from: `docs/${name}.md` })
}

export function home (site) {
  const all = site.groups.flatMap(group => group.members.map(plugin => ({ ...plugin, group })))
  const words = p => escape([p.profile.label, p.kind, p.role, p.profile.comment, p.group.title].join(' ').toLowerCase())
  // One link per card, on the name, stretched over the card by the stylesheet:
  // a screen reader hears a short name and not the whole card.
  const card = p => `<li class="card" data-search="${words(p)}">
${p.picture ? `<img src="images/${p.name}.png" alt="" loading="lazy" width="640" height="431">` : ''}
<div><p class="kicker">${p.kind}</p>
<h3><a href="plugins/${p.name}/">${escape(p.profile.label)}</a></h3>
<p class="summary">${escape(firstSentence(p.profile.comment))}</p></div></li>`
  const section = g => `<section id="${g.id}" data-group aria-labelledby="${g.id}-title">
<h2 id="${g.id}-title">${escape(g.title)} <span class="count">${g.members.length}</span></h2>
<p>${escape(g.blurb)}</p>
<ul class="cards">
${g.members.map(p => card({ ...p, group: g })).join('\n')}
</ul></section>`
  const index = all.toSorted((a, b) => a.profile.label.localeCompare(b.profile.label)).map(p =>
    `<li data-search="${words(p)}"><a href="plugins/${p.name}/">${escape(p.profile.label)}</a> <span>${escape(p.role ?? p.kind)}</span></li>`)
  return page(site, {
    path: '',
    title: 'Plugins',
    description: `${all.length} audio plugins that run in the browser and load by their address.`,
    body: `<h1>Jig Essentials</h1>
<p class="lede">${all.length} audio plugins that run in the browser. Each has a permanent address: paste it into a Jig host such as <a href="https://strandz.it/jiggy/">Jiggy</a> to load the plugin. They are written in the <a href="https://strandz.it/jig-spec/">Jig plugin format</a>.</p>
<form class="finder" role="search" hidden>
<label for="find">Find a plugin</label>
<input id="find" type="search" autocomplete="off" placeholder="reverb, drums, vocal">
<p id="found" role="status"></p>
</form>
<nav class="chips" aria-label="Plugin groups">
${site.groups.map(g => `<a href="#${g.id}">${escape(g.title)}</a>`).join('\n')}
<a href="#all">A to Z</a>
<a href="#guides">Developer guides</a>
</nav>
${site.groups.map(section).join('\n')}
<section id="all" data-group aria-labelledby="all-title"><h2 id="all-title">All plugins, A to Z</h2>
<ul class="index">
${index.join('\n')}
</ul></section>
<section id="guides" aria-labelledby="guides-title"><h2 id="guides-title">Developer guides</h2>
<ul class="guides">
${site.guides.map(g => `<li><a href="docs/${g.name}/">${escape(g.title)}</a> <span>${escape(g.about)}</span></li>`).join('\n')}
<li><a href="https://strandz.it/jig-spec/">Jig specification</a> <span>The format these plugins are written in.</span></li>
</ul></section>`
  })
}
