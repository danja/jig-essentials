// ui/common.js
//
// What every generated editor shares; bin/generate.js puts it inline ahead of
// the plugin's own view. It does the handshake with the host (contract
// section 9, messaging.md section 2), follows parameters and readings, and
// offers small helpers. Figures are text; bars are decoration, hidden from
// assistive technology. There is no live region: ten updates a second would
// drown a screen reader.
const jig = (() => {
  let host = null
  let latest = null
  const params = Object.fromEntries(PORTS.map(p => [p.symbol, p.default]))
  const at = Object.fromEntries(READINGS.map((name, i) => [name, i]))
  const onParam = []
  const onReadings = []
  const $ = id => document.getElementById(id)

  const open = new Set()

  function send (message) { if (host) parent.postMessage(message, host) }

  /** Ask the host to change a parameter. A request, not an assignment
   * (messaging.md 2.3): params and the view change only when the host sends
   * the value back, which may be clamped, refused or overridden. */
  function set (symbol, value) {
    const port = PORTS.find(p => p.symbol === symbol)
    if (!port || !Number.isFinite(value)) return
    send({ type: 'parameter', symbol, value: Math.min(port.maximum, Math.max(port.minimum, value)) })
  }

  /** Bracket a drag, so automation records it as one gesture per parameter.
   * end() with no symbols closes every gesture still open. */
  function begin (...symbols) {
    for (const symbol of symbols) {
      if (open.has(symbol) || !(symbol in params)) continue
      open.add(symbol)
      send({ type: 'gesture', symbol, phase: 'begin' })
    }
  }
  function end (...symbols) {
    for (const symbol of symbols.length ? symbols : [...open]) {
      if (open.delete(symbol)) send({ type: 'gesture', symbol, phase: 'end' })
    }
  }

  /** Press a trigger port (contract 5.6). */
  const trigger = symbol => send({ type: 'trigger', symbol })
  /** Relay an opaque payload to this plugin's processor. */
  const relay = payload => send({ type: 'plugin', payload })

  const reading = name => latest ? latest[at[name]] : NaN
  const minus = text => String(text).replace('-', '−')
  const fixed = (x, unit, digits = 1) => Number.isFinite(x) ? minus(`${x.toFixed(digits)} ${unit}`.trim()) : '—'
  const db = amplitude => amplitude > 0 ? 20 * Math.log10(amplitude) : -Infinity
  const hz = f => f >= 1000 ? `${(f / 1000).toFixed(f >= 10000 ? 1 : 2)} kHz` : `${Math.round(f)} Hz`

  function make (node, attributes, children) {
    for (const [name, value] of Object.entries(attributes ?? {})) {
      if (name.startsWith('on')) node.addEventListener(name.slice(2), value)
      else if (value !== null && value !== undefined) node.setAttribute(name, value)
    }
    node.append(...children)
    return node
  }
  const el = (tag, attributes, ...children) => make(document.createElement(tag), attributes, children)
  const svg = (tag, attributes, ...children) =>
    make(document.createElementNS('http://www.w3.org/2000/svg', tag), attributes, children)

  /** Rows of label, bar and figure. Kinds: level (linear amplitude, figure
   * in `unit`, dBFS by default; amber above `ceiling` dB, red above `over`,
   * 0 by default, either a number or a function giving one), gain (dB at or
   * below zero, or a linear factor with `linear`, drawn from the right), and
   * text (any number). */
  function meters (list, into = $('view')) {
    const rows = list.map(m => {
      const bar = el('i', { class: m.kind === 'gain' ? 'cut' : '' })
      const value = el('span', { class: 'value' }, '—')
      const track = m.kind === 'text' ? el('span') : el('div', { class: 'track', 'aria-hidden': 'true' }, bar)
      into.append(el('div', { class: 'meter' }, el('span', { class: 'label' }, m.label), track, value))
      return { ...m, bar, value }
    })
    onReadings.push(() => {
      for (const m of rows) {
        let x = reading(m.reading)
        if (m.kind === 'level') {
          const level = db(x)
          m.bar.style.width = `${Math.max(0, Math.min(1, (level + 60) / 63)) * 100}%`
          const limit = x => typeof x === 'function' ? x() : x
          m.bar.className = level > (limit(m.over) ?? 0) ? 'over' : level > (limit(m.ceiling) ?? 0) ? 'warn' : ''
          m.value.textContent = level < -100 ? 'silent' : fixed(level, m.unit ?? 'dBFS')
        } else if (m.kind === 'gain') {
          // A gain of zero is full reduction: as far as the bar goes.
          if (m.linear) x = x > 0 ? db(x) : -(m.range ?? 24)
          m.bar.style.width = `${Math.max(0, Math.min(1, -x / (m.range ?? 24))) * 100}%`
          m.value.textContent = Math.abs(x) < 0.05 ? 'none' : fixed(x, 'dB')
        } else {
          m.value.textContent = m.words?.[Math.round(x)] ?? fixed(x, m.unit ?? '', m.digits ?? 1)
        }
      }
    })
  }

  function start () {
    const height = () => Math.ceil(document.documentElement.getBoundingClientRect().height)
    const resize = () => send({ type: 'resize', width: document.body.scrollWidth, height: height() })
    new ResizeObserver(resize).observe($('root'))
    // A drag cut short by losing the frame must not leave a gesture open.
    window.addEventListener('blur', () => end())
    window.addEventListener('message', event => {
      if (event.source !== parent) return
      const message = event.data
      if (host === null) {
        if (message?.type !== 'init') return
        host = event.origin
        for (const p of PORTS) {
          const value = Number(message.parameters?.[p.symbol] ?? NaN)
          if (Number.isFinite(value)) params[p.symbol] = value
        }
        $('waiting').hidden = true
        $('view').hidden = false
        for (const f of onParam) f(null)
        resize()
      } else if (event.origin === host && message?.type === 'parameter') {
        if (message.symbol in params && Number.isFinite(message.value)) {
          params[message.symbol] = message.value
          for (const f of onParam) f(message.symbol)
        }
      } else if (event.origin === host && message?.type === 'plugin') {
        const readings = message.payload?.readings
        if (!(readings instanceof Float32Array) || readings.length < READINGS.length) return
        latest = readings
        for (const f of onReadings) f()
      }
    })
    // The host's origin is not known yet, so ready goes to any. It carries
    // nothing, and every later message goes to the origin init came from.
    parent.postMessage({ type: 'ready' }, '*')
  }

  return { params, set, begin, end, trigger, relay, reading, onParam, onReadings, $, el, svg, meters, fixed, minus, db, hz, start }
})()
