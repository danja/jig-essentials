// tests/support.js
//
// Shared by the plugin tests: load a processor file into a stub
// AudioWorkletGlobalScope, read a Rust index table, and a seeded noise source.
import { readFile } from 'node:fs/promises'
import { resolve } from 'node:path'

/**
 * Evaluate a processor source with the worklet globals it expects, and return
 * what it registered plus every message its instances post.
 */
export async function loadProcessor (path, { rate = 48000 } = {}) {
  const source = await readFile(path, 'utf8')
  let registered = null
  const posted = []
  // What a real port does: the receiver gets a copy taken at the moment of
  // posting, while `sent` keeps the sender's own objects so a test can see
  // that one preallocated message is reused.
  const sent = []
  class AudioWorkletProcessor {
    constructor () {
      this.port = {
        postMessage: message => { sent.push(message); posted.push(structuredClone(message)) },
        onmessage: null
      }
    }
  }
  const scope = {
    AudioWorkletProcessor,
    registerProcessor: (name, cls) => { registered = { name, cls } },
    sampleRate: rate,
    currentFrame: 0
  }
  new Function(...Object.keys(scope), source)(...Object.values(scope))
  return { ...registered, posted, sent }
}

/** A seeded generator in [-1, 1), so a failure reproduces exactly. */
export function noise (seed) {
  let state = seed
  return () => {
    state = (state * 1103515245 + 12345) & 0x7fffffff
    return (state / 0x3fffffff) - 1
  }
}

/**
 * Evaluate ui/curves.js without a DOM. The functions are pure: a caller passes
 * `get(band, key)` for the settings, so a test can hold them against the Rust.
 * `source` is returned too, for checking that a generated editor inlined it.
 */
export async function loadCurves () {
  const source = await readFile(resolve(import.meta.dirname, '../ui/curves.js'), 'utf8')
  const curves = new Function('jig', `${source}; return curves`)(undefined)
  return { source, ...curves }
}

/**
 * `pub const NAME: <type> = N;` inside `pub mod <module> { ... }` of a Rust
 * source, in index order, names lower-cased; COUNT is left out.
 */
export function rustTable (source, module) {
  const body = source.match(new RegExp(`pub mod ${module} \\{([\\s\\S]*?)\\n\\}`))[1]
  return [...body.matchAll(/pub const (\w+): \w+ = (\d+);/g)]
    .filter(m => m[1] !== 'COUNT')
    .map(m => ({ name: m[1].toLowerCase(), index: Number(m[2]) }))
    .sort((a, b) => a.index - b.index)
}

const HOST = 'https://host.example'

function stubNode (tag) {
  return {
    tag, attrs: {}, children: [], style: {}, textContent: '', className: '',
    append (...kids) { for (const kid of kids) typeof kid === 'string' ? (this.textContent += kid) : this.children.push(kid) },
    replaceChildren (...kids) { this.children = []; this.append(...kids) },
    setAttribute (name, value) { this.attrs[name] = String(value) },
    getAttribute (name) { return this.attrs[name] },
    addEventListener (type, f) { (this.listeners ??= {})[type] = f },
    fire (type, event = {}) { this.listeners?.[type]?.(event) },
    getBoundingClientRect () { return { left: 0, top: 0, width: 600, height: 260 } },
    focus () {}, setPointerCapture () {}, hasPointerCapture () { return true },
    set hidden (v) { this._hidden = v }, get hidden () { return this._hidden }
  }
}

/**
 * Run a generated ui/index.html in a stub frame that has had its init. `all()`
 * is every node in the view, `sent()` what it asked of the host since init but
 * for resizes, `figure(term)` a figure's value and note as text.
 */
export function openEditor (html, profile, { reduced = false } = {}) {
  const listeners = {}
  const messages = []
  const parent = { postMessage: message => messages.push(message) }
  const byId = { root: stubNode('main'), waiting: stubNode('p'), view: stubNode('section') }
  const document = {
    getElementById: id => byId[id],
    createElement: stubNode,
    createElementNS: (_, tag) => stubNode(tag),
    documentElement: { style: {}, getBoundingClientRect: () => ({ height: 100 }) },
    body: { scrollWidth: 300 }
  }
  const window = { addEventListener: (type, f) => { listeners[type] = f }, matchMedia: () => ({ matches: reduced }) }
  class ResizeObserver { observe () {} }
  const script = html.match(/<script>([\s\S]*)<\/script>/)[1]
  new Function('parent', 'window', 'document', 'ResizeObserver', script)(parent, window, document, ResizeObserver)
  const fromHost = data => listeners.message({ source: parent, origin: HOST, data })
  fromHost({ type: 'init', parameters: {}, profile: { port: profile.ports } })
  const start = messages.length
  const all = () => {
    const list = []
    const walk = n => { list.push(n); n.children.forEach(walk) }
    walk(byId.view)
    return list
  }
  return {
    all,
    fromHost,
    sent: () => messages.slice(start).filter(m => m.type !== 'resize'),
    set: (symbol, value) => fromHost({ type: 'parameter', symbol, value }),
    readings: (...values) => fromHost({ type: 'plugin', payload: { readings: new Float32Array(values) } }),
    figure (term) {
      const rows = all().filter(n => n.tag === 'dt' || n.tag === 'dd')
      const dd = rows[rows.findIndex(n => n.tag === 'dt' && n.textContent === term) + 1]
      return dd.children.map(n => n.textContent)
    }
  }
}
