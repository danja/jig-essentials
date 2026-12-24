// plugins/jigskream/ui/view.js
//
// JigSkream: a preset to start from, a picture of one movement of the mouth
// with a handle for the vowel at each end, and the settings in tabs. The
// movement comes from ui/curves.js. Choosing a preset sets the ports as a
// person would, so it can be undone, changed and saved like any other setting.

const { params } = jig
const view = jig.$('view')

const SETS = ['growl', 'vowel_from', 'vowel_to', 'talk_length', 'talk_shape', 'talk_start', 'throat', 'smash', 'mouth_size', 'sub',
  'input', 'cutoff', 'scream', 'resonance', 'track', 'morph', 'mix', 'output']
// Skream's, in its order: the growls, then the scream filter with Growl at 0. Values in the order of SETS.
const PRESETS = [
  ['Classic Growl', [100, 0, 100, 6, 0, 0, 45, 70, 0, 80, 0, 7100, 46.5, 100, 0, 0, 100, -6]],
  ['Yoi Yoi', [100, 25, 100, 7, 1, 0, 30, 80, 0, 80, 0, 7100, 46.5, 100, 0, 0, 100, -6]],
  ['Talking Bass', [100, 8, 72, 3, 3, 0, 25, 60, 0, 85, 0, 5020, 40, 80, 0, 0, 100, -6]],
  ['Monster Throat', [100, 70, 10, 3, 1, 0, 95, 80, -6, 80, 3, 5020, 46.5, 100, 0, 0, 100, -6]],
  ['Robot Vowels', [100, 0, 100, 8, 5, 1, 15, 90, 0, 70, 0, 10000, 46.5, 80, 0, 0, 100, -6]],
  ['Chainsaw', [100, 70, 100, 9, 4, 1, 75, 100, 4, 70, 6, 14200, 60, 100, 0, 0, 100, -7]],
  ['Wobbly Bass', [85, 0, 50, 3, 0, 1, 20, 45, -2, 95, 0, 2520, 40, 80, 0, 0, 100, -6]],
  ['Gremlin Scream', [100, 100, 40, 6, 3, 0, 60, 90, 9, 60, 3, 10000, 70, 100, 0, 0, 100, -7]],
  ['Scream Filter', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, 0, 7100, 46.5, 100, 0, 0, 100, -6]],
  ['Scream Lead', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, 6, 1450, 82, 82, 0, 0, 100, -9]],
  ['Metallic Edge', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, 0, 10000, 88, 72, 0, 0, 100, -7]],
  ['Nasal Filter', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, -6, 448, 22, 100, 20, 0, 100, -10]],
  ['Tight Bite', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, 10, 3810, 50, 42, 0, 0, 100, -12]],
  ['Squelch', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, 0, 13200, 86, 65, 0, 0, 100, -6]],
  ['Subtle Saturation', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, -8, 4370, 5, 32, 0, 0, 72, -3]],
  ['Feedback Drone', [0, 0, 100, 6, 0, 0, 45, 70, 0, 80, -3, 551, 44, 100, 35, 0, 100, -14]]
]
const near = (symbol, value) => {
  const p = jig.ports.find(p => p.symbol === symbol)
  return p.logarithmic ? Math.abs(params[symbol] / value - 1) < 0.002 : Math.abs(params[symbol] - value) < (p.maximum - p.minimum) * 0.001
}
const preset = jig.el('select', {
  onchange: () => {
    const [, values] = PRESETS[Number(preset.value)] ?? []
    if (!values) return
    jig.begin(...SETS)
    SETS.forEach((symbol, i) => jig.set(symbol, values[i]))
    jig.end(...SETS)
  }
}, jig.el('option', { value: -1 }, 'My own settings'), ...PRESETS.map(([name], i) => jig.el('option', { value: i }, name)))
view.append(jig.el('label', { class: 'control' }, jig.el('span', { class: 'label' }, 'Preset'), preset))

const VOWELS = ['OO', 'OH', 'AH', 'EH', 'EE']
const [w, h, STEPS] = [360, 150, 180]
const [LEFT, RIGHT, TOP, BOTTOM] = [64, w - 26, 18, h - 18]
const y = vowel => BOTTOM - vowel / 100 * (BOTTOM - TOP)
const path = jig.svg('path', { class: 'curve', 'aria-hidden': 'true' })
const range = jig.svg('rect', { x: LEFT, width: RIGHT - LEFT, fill: '#3d8bfd', opacity: 0.25, 'aria-hidden': 'true' })
const live = jig.svg('line', { class: 'live', x1: LEFT, x2: RIGHT, y1: -10, y2: -10, 'aria-hidden': 'true' })
const svg = jig.svg('svg', { viewBox: `0 0 ${w} ${h}`, role: 'group', 'aria-label': 'One movement of the mouth' },
  ...VOWELS.flatMap((name, i) => [
    jig.svg('line', { class: 'gridline', x1: 30, x2: w, y1: y(i * 25), y2: y(i * 25) }),
    jig.svg('text', { x: 6, y: y(i * 25) + 4 }, name)
  ]), range, path, live)
view.append(svg)
const graph = { svg, w, h, append: (...nodes) => svg.append(...nodes) }

/** A place on the scale of vowels, in words. */
function vowel (value) {
  const at = value / 25
  const nearest = Math.round(at)
  if (Math.abs(at - nearest) < 0.15) return VOWELS[nearest]
  return `${VOWELS[Math.floor(at)]}-${VOWELS[Math.ceil(at)]}`
}
const end = (symbol, text, name, px) => jig.components.handle({
  graph,
  text,
  symbols: () => [symbol],
  label: () => `${name} ${vowel(params[symbol])}, ${Math.round(params[symbol])}. Up and down change it.`,
  at: () => [px, y(params[symbol])],
  move: (_, py) => jig.set(symbol, Math.round((BOTTOM - py) / (BOTTOM - TOP) * 100)),
  vertical: fine => jig.set(symbol, params[symbol] + 5 * fine)
})
const from = end('vowel_from', 'F', 'Vowel from', LEFT - 16)
const to = end('vowel_to', 'T', 'Vowel to', RIGHT + 10)
const says = jig.el('p', { class: 'hint' })
const now = jig.el('span', { class: 'value' })
view.append(says)

const [talking, filter, out] = jig.components.tabs('Settings', ['Growl', 'Scream filter', 'Output']).panels
jig.components.controls('Talking', ['growl', { symbol: 'talk_length', label: 'Length' }, { symbol: 'talk_shape', label: 'Shape' },
  { symbol: 'talk_start', label: 'Starts' }, 'throat', 'smash', 'mouth_size', 'sub'], talking)
jig.components.controls('Scream filter', ['input', 'cutoff', 'scream', 'resonance', 'track', 'morph'], filter)
jig.components.controls('Output', ['mix', 'output', 'oversampling'], out)
view.append(jig.el('p', { class: 'hint' }, 'Mouth now: ', now))

const choice = symbol => jig.ports.find(p => p.symbol === symbol).scalePoints.find(s => s.value === Math.round(params[symbol]))?.label ?? ''

function describe () {
  if (params.growl <= 0) return 'Growl is at 0, so the mouth is not heard: this is the scream filter alone.'
  const [a, b] = [vowel(params.vowel_from), vowel(params.vowel_to)]
  const [travels, length] = [Math.round(params.talk_shape), choice('talk_length')]
  const moves = [
    `Moves from ${a} to ${b} and back`, `Moves from ${a} to ${b}, then jumps back`, `Moves from ${b} to ${a}, then jumps back`,
    `Snaps from ${a} to ${b} and eases back`, `Holds ${b}, then ${a}`, `Picks a new vowel between ${a} and ${b}`
  ][travels]
  return `${moves}, every ${length}${params.talk_start >= 0.5 ? ', in step with the song' : ', starting again with each note'}.`
}

function draw () {
  const match = PRESETS.findIndex(([, values]) => SETS.every((symbol, i) => near(symbol, values[i])))
  preset.value = String(match)
  const [a, b, shape] = [params.vowel_from, params.vowel_to, Math.round(params.talk_shape)]
  let d = ''
  if (shape < 5) {
    for (let i = 0; i <= STEPS; i++) {
      const value = jig.curves.talkValue(shape, i / STEPS)
      d += `${i ? 'L' : 'M'}${(LEFT + i / STEPS * (RIGHT - LEFT)).toFixed(1)},${y(a + (b - a) * value).toFixed(1)}`
    }
  }
  path.setAttribute('d', d)
  // Random has no curve, so what is drawn is where it may land.
  range.setAttribute('y', y(Math.max(a, b)).toFixed(1))
  range.setAttribute('height', shape < 5 ? '0' : Math.max(2, Math.abs(a - b) / 100 * (BOTTOM - TOP)).toFixed(1))
  says.textContent = describe()
  from.draw()
  to.draw()
  drawLive()
}

// Hidden under reduced motion, where the words below say the same.
function drawLive () {
  const mouth = jig.reading('mouth')
  const known = Number.isFinite(mouth) && params.growl > 0
  const at = known && !jig.reducedMotion() ? y(mouth).toFixed(1) : '-10'
  live.setAttribute('y1', at)
  live.setAttribute('y2', at)
  now.textContent = known ? vowel(mouth) : 'not in use'
}

jig.onParam.push(draw)
jig.onReadings.push(drawLive)
jig.onReducedMotion(drawLive)
draw()
