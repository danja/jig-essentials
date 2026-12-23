// bin/screenshots.js
//
// Photograph every plugin for the published site, into docs/images/plugins/.
// Run by hand after an interface changes; the site build only copies the files.
//
//   CHROME=/path/to/chrome node bin/screenshots.js [name...]
//
// A plugin with an editor is shown in it, fed the readings its own module makes
// of a seeded test sound, so meters and curves show what they would in use. One
// with no editor, or only meters, is shown in the panel Jiggy generates, drawn by
// Jiggy's own code.
import { createServer } from 'node:http'
import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, readFile, readdir } from 'node:fs/promises'
import { extname, join, resolve } from 'node:path'
import { promisify } from 'node:util'
import { loadProcessor, noise } from '../tests/support.js'
import { parseText } from '../../jig-spec/src/rdf/parse.js'
import { readProfile } from '../../jig-spec/src/rdf/ProfileReader.js'
import { SETTINGS } from './screenshot-settings.js'

const root = resolve(import.meta.dirname, '..')
const jiggy = resolve(root, '../jiggy')
const out = join(root, 'docs/images/plugins')
const chrome = process.env.CHROME ?? 'google-chrome'
const WIDTH = 640
// The crop on a card is about this shape, and a long panel adds nothing below it.
const MAX_HEIGHT = 720
const RATE = 48000
const BLOCK = 128
const SECONDS = 9
// JigTune's trace holds the longest history of any editor.
const KEEP = 100
const SETTLE_MS = 1200
const hz = note => 440 * 2 ** ((note - 69) / 12)

/** A generator of [left, right] samples: a kick, hats and a wide chord, or one sung line. */
function sound (kind) {
  const random = noise(7)
  const phase = new Float64Array(8)
  const saw = (i, f) => { phase[i] = (phase[i] + f / RATE) % 1; return phase[i] * 2 - 1 }
  const TUNE = [60, 64, 67, 65, 64, 62]
  let low = 0
  return frame => {
    const t = frame / RATE
    const beat = t * 2 % 1
    if (kind === 'voice') {
      const note = TUNE[Math.floor(t * 1.5) % TUNE.length] + 0.3 * Math.sin(2 * Math.PI * 5 * t) + 0.18
      low += 0.12 * (saw(0, hz(note)) - low)
      return [low * 0.5, low * 0.5]
    }
    const kick = Math.sin(2 * Math.PI * (50 * beat - 12 * Math.exp(-beat * 18))) * Math.exp(-beat * 5) * 0.5
    const hat = random() * Math.exp(-((t * 4 + 0.5) % 1) * 9) * 0.12
    const [a, b, c, d] = [45, 57, 60.04, 63.96].map((n, i) => saw(i, hz(n)) * 0.07)
    return [kick + a + b + c + hat, kick + a + b + d - hat * 0.6]
  }
}

/** Run the plugin's own processor on the sound and return its last readings. */
async function readings (name, profile, { params = {}, sound: kind = 'mix' }) {
  const dir = join(root, 'plugins', name)
  const { cls, posted } = await loadProcessor(join(dir, `${name}-processor.js`), { rate: RATE })
  // The worklet's clock is a global there; the loader hands over a fixed one, so
  // the position goes in through the transport message instead.
  const node = new cls({})
  const module = await readFile(join(dir, `${name}.wasm`))
  const assets = {}
  for (const { iri, location } of profile.assets ?? []) assets[iri.split('#')[1]] = new Uint8Array(await readFile(join(dir, location.split('/').pop()))).buffer
  node.handle({ type: 'init', module, sampleRate: RATE, assets })
  const fatal = posted.find(m => m.type === 'error')
  if (fatal) throw Error(`${name}: ${fatal.message}`)
  const values = Object.fromEntries(profile.ports.map(p => [p.symbol, [params[p.symbol] ?? p.defaultValue]]))
  if (kind === 'chord') node.handle({ type: 'events', events: [48, 60, 64, 67, 71].map(n => ({ frame: 0, bytes: [0x90, n, 100] })) })
  const next = sound(kind)
  const make = () => [new Float32Array(BLOCK), new Float32Array(BLOCK)]
  const [input, output] = [make(), make()]
  for (let at = 0; at < SECONDS * RATE; at += BLOCK) {
    for (let i = 0; i < BLOCK; i++) [input[0][i], input[1][i]] = next(at + i)
    node.handle({ type: 'transport', playing: true, frame: 0, beat: at * 2 / RATE, beatsPerFrame: 2 / RATE, timeSignature: { beatsPerBar: 4 } })
    node.process([input], [output], values)
  }
  return posted.filter(m => m.type === 'plugin').slice(-KEEP).map(m => [...m.payload.readings])
}

// Jiggy keeps its colours and control styles in its page rather than in panel.css.
const jiggyStyle = (await readFile(join(jiggy, 'web/index.html'), 'utf8')).match(/<style>([\s\S]*?)<\/style>/)[1]
const embed = value => JSON.stringify(value).replaceAll('<', '\\u003c')

/** A page that plays the host to an editor, or draws the host's own panel. */
function stage (name, profile, params, frames) {
  // Chrome takes the picture at the load event. This image holds that back until
  // the messages between frame and page have settled.
  const head = '<!doctype html><meta charset="utf-8"><title>0</title><img src="/settle" alt="" hidden>'
  if (!frames) {
    return `${head}<style>${jiggyStyle}</style><link rel="stylesheet" href="/jiggy/web/panel.css">
<style>body{margin:0;padding:12px;background:var(--panel)}#at{display:flow-root}.panel h3{margin-top:0}.panel{margin:0;padding:0;border:0;max-width:none}.control-help:empty{display:none}</style><div id="at"></div><script type="module">
import { createPanel } from '/jiggy/src/ui/Panel.js'
const built = createPanel(document, ${embed(profile)}, () => {}, () => {}, { onTrigger () {} })
document.getElementById('at').append(built.element ?? built)
document.title = Math.ceil(document.getElementById('at').getBoundingClientRect().height + 28)
</script>`
  }
  const ports = profile.ports.map(p => ({ ...p, default: p.defaultValue }))
  const start = Object.fromEntries(ports.map(p => [p.symbol, params[p.symbol] ?? p.default]))
  return `${head}<style>body{margin:0}iframe{display:block;border:0;width:100%;height:600px}</style>
<iframe id="f" src="/plugins/${name}/ui/index.html"></iframe><script>
const f = document.getElementById('f')
addEventListener('message', ({ data }) => {
  const send = m => f.contentWindow.postMessage(m, '*')
  if (data.type === 'resize') { f.style.height = data.height + 'px'; document.title = Math.ceil(data.height) }
  if (data.type !== 'ready') return
  send({ type: 'init', parameters: ${embed(start)}, profile: { port: ${embed(ports)} } })
  for (const readings of ${embed(frames)}) send({ type: 'plugin', payload: { readings: new Float32Array(readings) } })
})
</script>`
}

const TYPES = { '.js': 'text/javascript', '.css': 'text/css', '.html': 'text/html; charset=utf-8' }
const pages = new Map()
const server = createServer(async (request, response) => {
  const path = new URL(request.url, 'http://localhost').pathname
  try {
    if (path === '/settle') await new Promise(done => setTimeout(done, SETTLE_MS))
    if (pages.has(path)) return response.writeHead(200, { 'content-type': TYPES['.html'] }).end(pages.get(path))
    const [base, rest] = path.startsWith('/jiggy/') ? [jiggy, path.slice(6)] : [root, path]
    const bytes = await readFile(join(base, rest))
    response.writeHead(200, { 'content-type': TYPES[extname(path)] ?? 'application/octet-stream' }).end(bytes)
  } catch { response.writeHead(404).end() }
})
await new Promise(done => server.listen(0, '127.0.0.1', done))

const shoot = (path, height, ...flags) => promisify(execFile)(chrome, [
  '--headless', '--no-sandbox', '--disable-gpu', '--hide-scrollbars', '--force-device-scale-factor=1.5',
  `--window-size=${WIDTH},${height}`, ...flags, `http://127.0.0.1:${server.address().port}${path}`
], { maxBuffer: 1 << 26 })

try {
  await mkdir(out, { recursive: true })
  const names = process.argv.length > 2 ? process.argv.slice(2) : (await readdir(join(root, 'plugins'))).sort()
  for (const name of names) {
    const dir = join(root, 'plugins', name)
    if (!existsSync(join(dir, 'profile.ttl'))) continue
    const iri = `https://strandz.it/jig-essentials/plugins/${name}/`
    const profile = readProfile(await parseText(await readFile(join(dir, 'profile.ttl'), 'utf8'), iri))
    const setting = SETTINGS[name] ?? {}
    for (const symbol of Object.keys(setting.params ?? {})) {
      if (!profile.ports.some(p => p.symbol === symbol)) throw Error(`${name} has no control ${symbol}`)
    }
    // A view of meters alone is a strip or two; the panel shows more of the plugin.
    const frames = existsSync(join(dir, 'ui/view.js')) ? await readings(name, profile, setting) : null
    pages.set(`/stage/${name}`, stage(name, profile, setting.params ?? {}, frames))
    // Twice: the first says how tall the interface is, the second is that size.
    const { stdout } = await shoot(`/stage/${name}`, 600, '--dump-dom')
    const height = Number(stdout.match(/<title>(\d+)<\/title>/)?.[1])
    if (!height) throw Error(`${name}: the interface did not draw`)
    await shoot(`/stage/${name}`, Math.min(height, MAX_HEIGHT), `--screenshot=${join(out, `${name}.png`)}`)
    console.log(name, `${WIDTH}x${Math.min(height, MAX_HEIGHT)}`, frames ? `${frames.length} readings` : 'panel')
  }
} finally { server.close() }
