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
