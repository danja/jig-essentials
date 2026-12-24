// plugins/jigchop/ui/view.js
//
// JigChop: the break with its slices, a marker on what is sounding and on what
// comes next, and the bar being played as steps and as text. The module sends
// where the song is about ten times a second; between those the markers are
// moved here, from the bar's plan, so they keep time with the sound. Slices are
// changed by messages to the module, which checks and saves them, and are drawn
// from what it reads back.

// Mirror src/lib.rs and src/kit.rs.
const BANDS = 80
const MOST_STEPS = 32
const FIRST = 48
const [MOVE, SPLIT, JOIN, NAME, AUTOMATIC, PLAY] = [...'MSJNAP'].map(c => c.charCodeAt(0))
const [QUIET, VERY_QUIET, REVERSED] = [1024, 2048, 4096]
const KINDS = ['Kick', 'Snare', 'Ghost', 'Hat']
const COLOURS = ['#3d8bfd', '#f0b429', '#c792ea', '#4cc38a']
const WRITTEN = 1
const KEYS = 2

const { params, el, svg: draw } = jig
const read = name => Math.round(jig.reading(name)) || 0
const setText = (node, text) => { if (node.textContent !== text) node.textContent = text }

// ---- Styles to start from -------------------------------------------------

const SETS = ['source', 'backbeat', 'density', 'shuffle', 'stutter', 'gaps', 'reverse', 'fill', 'groove', 'swing', 'dynamics', 'gate', 'pitch']
const STYLES = [
  ['The break itself', [0, 0, 50, 0, 0, 0, 0, 0, 100, 0, 100, 100, 0]],
  ['Light touch', [0, 0, 50, 20, 0, 0, 0, 3, 60, 0, 100, 100, 0]],
  ['Busier, backbeat kept', [0, 1, 75, 35, 5, 0, 0, 3, 40, 20, 100, 100, 0]],
  ['Jungle', [0, 3, 70, 40, 12, 0, 0, 3, 30, 10, 90, 100, 3]],
  ['Half-time, heavy', [0, 2, 22, 20, 0, 10, 0, 0, 30, 0, 100, 100, -2]],
  ['Glitch', [0, 0, 55, 40, 60, 35, 25, 3, 0, 0, 80, 100, 0]],
  ['Tight and dry', [0, 1, 45, 20, 0, 5, 0, 3, 0, 15, 100, 35, 0]]
]
const same = (symbol, value) => Math.abs(params[symbol] - value) < 0.05
const chosenStyle = el('select', {
  onchange: () => {
    const values = STYLES[Number(chosenStyle.value)]?.[1]
    if (!values) return
    jig.begin(...SETS)
    SETS.forEach((symbol, i) => jig.set(symbol, values[i]))
    jig.end(...SETS)
  }
}, el('option', { value: -1 }, 'My own settings'), ...STYLES.map(([name], i) => el('option', { value: i }, name)))

// ---- The break ------------------------------------------------------------

const H = 150
let W = 640
const regions = draw('g', { 'aria-hidden': 'true' })
const wave = draw('path', { class: 'wave', 'aria-hidden': 'true' })
const cuts = draw('g', { 'aria-hidden': 'true' })
const sounding = draw('rect', { class: 'sounding', y: H - 12, height: 12, 'aria-hidden': 'true' })
const coming = draw('rect', { class: 'coming', y: H - 12, height: 12, 'aria-hidden': 'true' })
const head = draw('line', { class: 'playhead', y1: 0, y2: H, 'aria-hidden': 'true' })
const picture = draw('svg', {
  class: 'break',
  viewBox: `0 0 ${W} ${H}`,
  role: 'group',
  'aria-label': 'The break and its slices',
  onpointerdown: event => {
    const at = pointer(event)
    // A finger needs more room than a mouse, which would then find narrow slices hard to choose.
    const near = (event.pointerType === 'mouse' ? 6 : 14) / W
    let k = slices.findIndex((s, i) => i > 0 && Math.abs(s.start - at) < near && Math.abs(s.start - at) <= Math.abs((slices[i + 1]?.start ?? 9) - at))
    dragging = k >= 0
    if (k < 0) k = slices.findIndex(s => at >= s.start && at < s.end)
    if (k < 0) return
    choose(k)
    event.preventDefault()
    picture.setPointerCapture(event.pointerId)
    mark.focus()
  },
  onpointermove: event => { if (dragging && picture.hasPointerCapture(event.pointerId)) moveTo(pointer(event)) },
  onpointerup: () => { dragging = false },
  onpointercancel: () => { dragging = false }
})
let dragging = false
/** The chosen slice's start: one focusable marker, which the keys can take to any slice. */
const mark = draw('g', {
  class: 'mark',
  role: 'slider',
  tabindex: 0,
  onkeydown: event => {
    const step = (event.shiftKey ? 0.001 : 0.005) / (jig.reading('length') || 1)
    const act = {
      ArrowLeft: () => moveTo(startOf(chosen) - step),
      ArrowRight: () => moveTo(startOf(chosen) + step),
      ArrowUp: () => choose(chosen + 1),
      ArrowDown: () => choose(chosen - 1),
      PageUp: () => choose(chosen + 1),
      PageDown: () => choose(chosen - 1),
      Home: () => choose(0),
      End: () => choose(slices.length - 1),
      Enter: () => tell(PLAY, chosen),
      Delete: join
    }[event.key]
    if (!act || event.ctrlKey || event.altKey || event.metaKey) return
    event.preventDefault()
    act()
  }
}, draw('line', { y1: 0, y2: H }), draw('path', { d: 'M-9,0h18v10l-9,9l-9,-9Z' }))
picture.append(regions, wave, cuts, coming, sounding, head, mark)

let slices = []
let chosen = 0
// Where the chosen slice was last asked to begin, until the module has had time to say: a drag steps from here.
let asked = null

function pointer (event) {
  const box = picture.getBoundingClientRect()
  return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width))
}
const startOf = k => asked?.k === k ? asked.start : slices[k]?.start ?? 0
const share = x => {
  const bytes = new Uint8Array(4)
  new DataView(bytes.buffer).setUint32(0, Math.round(Math.max(0, Math.min(1, x)) * 0xffffffff), true)
  return bytes
}
const tell = (...bytes) => jig.relay(new Uint8Array(bytes))
function choose (k) {
  if (!slices.length) return
  chosen = Math.max(0, Math.min(slices.length - 1, k))
  drawBreak()
}
function moveTo (at) {
  if (!slices[chosen]) return
  // The module keeps slices at least 10 ms apart.
  const apart = 0.0101 / (jig.reading('length') || 1)
  const start = Math.max(chosen ? slices[chosen - 1].start + apart : 0, Math.min(slices[chosen].end - apart, at))
  asked = { k: chosen, start, until: Date.now() + 400 }
  tell(MOVE, chosen, ...share(start))
  drawBreak()
}

/** The first has none before it. */
function join () {
  if (chosen === 0) return
  tell(JOIN, chosen)
  choose(chosen - 1)
}

const nameOf = k => `Slice ${k + 1}, ${KINDS[slices[k]?.kind]?.toLowerCase() ?? 'empty'}`
function drawBreak () {
  const width = Math.round(picture.getBoundingClientRect().width) || 640
  if (width !== W) {
    W = width
    picture.setAttribute('viewBox', `0 0 ${W} ${H}`)
  }
  let top = ''
  let bottom = ''
  for (let i = 0; i < BANDS; i++) {
    const p = Math.min(1, jig.reading(`wave${i}`) || 0) * (H / 2 - 16)
    const x = ((i + 0.5) / BANDS * W).toFixed(1)
    top += `L${x},${(H / 2 - p).toFixed(1)}`
    bottom = `L${x},${(H / 2 + p).toFixed(1)}${bottom}`
  }
  wave.setAttribute('d', `M0,${H / 2}${top}L${W},${H / 2}${bottom}Z`)
  regions.replaceChildren()
  cuts.replaceChildren()
  slices.forEach((s, k) => {
    const x = startOf(k) * W
    const wide = (slices[k + 1] ? startOf(k + 1) : 1) * W - x
    regions.append(draw('rect', { x: x.toFixed(1), y: 0, width: Math.max(0, wide).toFixed(1), height: H, fill: COLOURS[s.kind], opacity: k === chosen ? 0.4 : 0.16 }))
    cuts.append(draw('line', { x1: x.toFixed(1), x2: x.toFixed(1), y1: 0, y2: H, stroke: COLOURS[s.kind] }))
    // A number needs room, but the chosen one is always said below.
    if (wide > 18) cuts.append(draw('text', { x: (x + wide / 2).toFixed(1), y: H - 18, 'text-anchor': 'middle' }, String(k + 1)))
  })
  mark.setAttribute('display', slices.length ? 'inline' : 'none')
  mark.setAttribute('transform', `translate(${Math.max(1, startOf(chosen) * W).toFixed(1)},0)`)
  const length = jig.reading('length') || 0
  const seconds = startOf(chosen) * length
  mark.setAttribute('aria-label', 'Start of the chosen slice. Left and right move it, up and down choose another, Enter plays it, Delete joins it to the one before.')
  mark.setAttribute('aria-valuemin', 1)
  mark.setAttribute('aria-valuemax', Math.max(1, slices.length))
  mark.setAttribute('aria-valuenow', chosen + 1)
  mark.setAttribute('aria-valuetext', `${nameOf(chosen)}, starts at ${seconds.toFixed(3)} seconds`)
  setText(which, slices.length ? `${nameOf(chosen)}. Starts at ${seconds.toFixed(3)} s. Key ${jig.note(FIRST + chosen)}.` : 'No slices: load a break in the host\'s panel.')
  joining.disabled = chosen === 0
  if (slices[chosen]) kind.value = String(slices[chosen].kind)
}

// ---- The bar --------------------------------------------------------------

const cells = Array.from({ length: MOST_STEPS }, () => {
  const word = el('b', {})
  const what = el('span', {})
  return { node: el('li', {}, word, what), word, what }
})
const bar = el('ol', { class: 'bar', 'aria-label': 'This bar, a sixteenth at a time' }, ...cells.map(c => c.node))
const now = el('p', { class: 'now' })
const news = el('p', { class: 'hint' })
const asText = el('code', {})

/** A step of the plan (`read` in src/lib.rs), or null for one with nothing. */
function decode (value) {
  if (!value) return null
  if (value < 0) return { stop: true }
  return { slice: (value % 1024) >> 4, repeats: value % 16, quiet: value & QUIET ? '-' : value & VERY_QUIET ? '--' : '', reverse: Boolean(value & REVERSED) }
}
const wordFor = s => !s ? '.' : s.stop ? 'x' : `${s.slice + 1}${s.repeats > 1 ? `*${s.repeats}` : ''}${s.quiet}${s.reverse ? 'r' : ''}`

let steps = []
let hits = []
function drawBar () {
  const perBar = read('per_bar') || 16
  steps = Array.from({ length: perBar }, (_, i) => decode(read(`plan${i}`)))
  hits = steps.map((s, i) => ({ ...s, at: jig.reading(`at${i}`), i })).filter(s => s.stop || s.slice !== undefined)
  // The first of the next bar, for the moment before the module has said more.
  if (read('then')) hits.push({ slice: read('then') - 1, repeats: 1, at: jig.reading('then_at'), i: perBar })
  cells.forEach((cell, i) => {
    cell.node.hidden = i >= perBar
    if (i >= perBar) return
    const s = steps[i]
    const colour = s && !s.stop ? COLOURS[slices[s.slice]?.kind] ?? '' : ''
    setText(cell.word, wordFor(s))
    setText(cell.what, !s ? '' : s.stop ? 'Stop' : KINDS[slices[s.slice]?.kind] ?? '')
    cell.node.style.borderTopColor = colour
  })
  setText(asText, steps.map((s, i) => (i && i % 4 === 0 ? '| ' : '') + wordFor(s)).join(' '))
}

// ---- What is sounding -----------------------------------------------------

let heardAt = 0
const songStep = () => jig.reading('step') + (jig.reducedMotion() ? 0 : jig.reading('step_rate') * Math.min(0.25, (Date.now() - heardAt) / 1000))

/** The slice sounding at a step of this bar, how far through the break it is, and the one that comes next. */
function playing (step) {
  let current = null
  let next = null
  for (const hit of hits) {
    if (hit.at <= step) current = hit
    else if (!hit.stop) { next = hit; break }
  }
  if (!current || current.stop) return { hit: null, next }
  const s = slices[current.slice]
  const rate = jig.reading('step_rate')
  const length = jig.reading('length')
  if (!s || !rate || !length) return { hit: null, next }
  // Repeats share the time up to the next step.
  const room = (jig.reading(`at${current.i + 1}`) || current.at + 1) - current.at
  const apart = Math.max(0.05, room) / current.repeats
  const since = step - current.at - apart * Math.min(current.repeats - 1, Math.floor((step - current.at) / apart))
  const gone = since / rate * 2 ** (params.pitch / 12) / length
  const long = (s.end - s.start) * params.gate / 100
  if (gone > long) return { hit: null, next }
  return { hit: current, next, at: current.reverse ? s.start + long - gone : s.start + gone }
}
function strip (node, k) {
  const s = slices[k]
  node.setAttribute('display', s ? 'inline' : 'none')
  if (!s) return
  node.setAttribute('x', (s.start * W).toFixed(1))
  node.setAttribute('width', Math.max(2, (s.end - s.start) * W).toFixed(1))
}

let cell = -1
function drawNow () {
  const running = read('running') === 1
  const step = songStep()
  let { hit, next, at } = running ? playing(step) : {}
  if (!running && read('playing')) {
    hit = { slice: read('playing') - 1 }
    at = jig.reading('position') + (jig.reducedMotion() ? 0 : jig.reading('speed') * Math.min(0.25, (Date.now() - heardAt) / 1000))
  }
  strip(sounding, hit ? hit.slice : -1)
  strip(coming, next ? next.slice : -1)
  // Reduced motion keeps the strips and the words, and drops the line that sweeps.
  head.setAttribute('display', hit && !jig.reducedMotion() ? 'inline' : 'none')
  if (hit) head.setAttribute('transform', `translate(${(Math.max(0, Math.min(1, at)) * W).toFixed(1)},0)`)
  const here = running ? Math.max(0, Math.min(steps.length - 1, Math.floor(step))) : -1
  if (here !== cell) {
    cells[cell]?.node.setAttribute('class', '')
    cells[here]?.node.setAttribute('class', 'here')
    cell = here
  }
  const say = k => nameOf(k).replace(/^S/, 's')
  setText(now, hit
    ? `Playing ${say(hit.slice)}.${next ? ` Next, ${say(next.slice)}.` : ''}`
    : running ? `Silent.${next ? ` Next, ${say(next.slice)}.` : ''}` : params.source === KEYS ? 'Waiting for keys.' : 'Stopped. Start the song to hear it.')
}
let frame = 0
function animate () {
  frame = 0
  drawNow()
  if ((read('running') || read('playing')) && !jig.reducedMotion()) frame = window.requestAnimationFrame?.(animate) ?? 0
}

// ---- Controls -------------------------------------------------------------

const which = el('p', {})
const button = (text, act) => el('button', { type: 'button', onclick: act }, text)
const joining = button('Join to previous', join)
const kind = el('select', { onchange: () => tell(NAME, chosen, Number(kind.value)) }, ...KINDS.map((name, i) => el('option', { value: i }, name)))
const automatic = button('Slice automatically again', () => { asked = null; tell(AUTOMATIC) })
const byHand = el('p', { class: 'hint' }, 'You have changed these slices by hand, so they stay as they are.')

const view = jig.$('view')
view.append(picture, now, bar, news)
const { panels: [style, tricks, timing, cutting] } = jig.components.tabs('Settings', ['Style', 'Tricks', 'Timing', 'Slices'])
style.append(el('label', { class: 'control' }, el('span', { class: 'label' }, 'Start from'), chosenStyle))
const styleRows = jig.components.controls('Style', ['source', 'backbeat', 'density', 'shuffle', { symbol: 'seed', step: 1 }], style)
style.append(el('div', { class: 'row' },
  button('Another pattern', () => jig.set('seed', 1 + Math.floor(Math.random() * 9999))),
  el('p', { class: 'text' }, 'This bar as text: ', asText)))
const trickRows = jig.components.controls('Tricks', ['stutter', 'gaps', 'reverse', 'fill', 'repeat'], tricks)
const noTricks = el('p', { class: 'hint' }, 'These belong to the Style source. In a written pattern, *3 repeats, x stops and r reverses.')
tricks.append(noTricks)
jig.components.controls('Timing', ['groove', 'swing', 'dynamics', 'gate'], timing)
jig.components.controls('Sound', [{ symbol: 'pitch', step: 1 }, 'output'], timing)
cutting.append(which, el('div', { class: 'row' },
  button('Previous', () => choose(chosen - 1)),
  button('Next', () => choose(chosen + 1)),
  button('Play', () => tell(PLAY, chosen)),
  button('Split', () => {
    const s = slices[chosen]
    if (s) tell(SPLIT, chosen, ...share((s.start + s.end) / 2))
  }),
  joining,
  el('label', { class: 'kind' }, 'It is a ', kind)),
el('p', { class: 'hint' }, 'Drag a line in the picture to move where a slice begins, also while it plays.'))
const cutRows = jig.components.controls('Slicing', ['slice_mode', 'sensitivity', 'grid', 'length'], cutting)
cutting.append(byHand, automatic)

const STYLE_ONLY = ['backbeat', 'density', 'shuffle', 'stutter', 'gaps', 'reverse', 'fill', 'repeat']
function onParam () {
  chosenStyle.value = String(STYLES.findIndex(([, values]) => SETS.every((symbol, i) => same(symbol, values[i]))))
  for (const row of [...styleRows.rows, ...trickRows.rows]) row.row.hidden = STYLE_ONLY.includes(row.symbol) && params.source > 0
  noTricks.hidden = params.source === 0
  drawCutting()
  drawNews()
}
/** Only the settings that do something now: none of these cut a break that was cut by hand. */
function drawCutting () {
  const edited = Boolean(read('edited'))
  const grid = params.slice_mode >= 0.5
  const use = { slice_mode: !edited, sensitivity: !edited && !grid, grid: !edited && grid, length: true }
  for (const row of cutRows.rows) row.row.hidden = !use[row.symbol]
  byHand.hidden = automatic.hidden = !edited
}
function drawNews () {
  const [fault, words] = [read('fault'), read('words')]
  const lines = []
  if (fault) lines.push(`Word ${fault} of the pattern text is not one JigChop knows, so the text before it is still in use.`)
  else if (Math.round(params.source) === WRITTEN) lines.push(words ? `The pattern text has ${words} steps. Change it in the host's panel.` : 'The pattern text is empty. Write one in the host\'s panel.')
  if (read('waiting') && read('running')) lines.push('The change will be heard from the next bar.')
  setText(news, lines.join(' '))
}

function onReadings () {
  heardAt = Date.now()
  const count = read('slices')
  if (asked && asked.until < Date.now() && !dragging) asked = null
  const starts = Array.from({ length: count }, (_, k) => jig.reading(`slice${k}`))
  slices = starts.map((start, k) => ({ start, end: starts[k + 1] ?? 1, kind: Math.max(0, read(`kind${k}`)) }))
  chosen = Math.max(0, Math.min(count - 1, chosen))
  drawBreak()
  drawBar()
  drawNews()
  drawCutting()
  if (!frame) animate()
}
jig.onParam.push(onParam)
jig.onReadings.push(onReadings)
jig.onReducedMotion(() => { if (!frame) animate() })
onParam()
drawBreak()
drawNow()
