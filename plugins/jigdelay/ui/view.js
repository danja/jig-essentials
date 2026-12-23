// plugins/jigdelay/ui/view.js
//
// JigDelay's repeats in time, left above the line and right below, each as
// tall as it is loud, and a Tap button that sets the time. The module reads
// out the two times it is using, so a beat time follows the host's tempo here
// too. Everything drawn is also in the sentence and figures below it.

const W = 600
const H = 160
const MID = H / 2
const RANGE = 48 // dB from the first repeat to the line
const SPANS = [50, 100, 250, 500, 1000, 2000, 4000, 8000, 16000, 32000] // ms
const TICKS = 4
// Tapping: a longer gap starts again, as does one that is not in time with the last.
const LONGEST_GAP = 4000
const OUT_OF_TIME = 0.35
const MOST_TAPS = 8
// What the module assumes until the host gives a tempo.
const MS_A_BEAT = 500
const BEATS = [1 / 8, 1 / 6, 1 / 4, 3 / 8, 1 / 3, 1 / 2, 3 / 4, 2 / 3, 1, 3 / 2, 4 / 3, 2, 3, 4, 8]

const ms = t => t >= 1000 ? `${(t / 1000).toFixed(2)} s` : `${t < 10 ? t.toFixed(1) : Math.round(t)} ms`
const grid = Array.from({ length: TICKS }, (_, i) => {
  const text = jig.svg('text', { x: W * i / TICKS + 3, y: H - 4 })
  return { text, line: jig.svg('line', { class: 'gridline', x1: W * i / TICKS, x2: W * i / TICKS, y1: 0, y2: H }) }
})
const bars = [jig.svg('path', { class: 'echo' }), jig.svg('path', { class: 'echo right' })]
jig.$('view').append(jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, 'aria-hidden': 'true' },
  ...grid.flatMap(g => [g.line, g.text]),
  jig.svg('line', { class: 'gridline', x1: 0, x2: W, y1: MID, y2: MID }),
  jig.svg('text', { x: W - 4, y: 14, 'text-anchor': 'end' }, 'Left'),
  jig.svg('text', { x: W - 4, y: H - 4, 'text-anchor': 'end' }, 'Right'),
  ...bars))
const summary = jig.el('p', { class: 'hint' })
jig.$('view').append(summary)
const figures = jig.components.figures(['Left time', 'Right time'])

function times () {
  const read = [jig.reading('time'), jig.reading('right_time')]
  if (read.every(t => t > 0)) return read
  const p = jig.params
  const beats = i => BEATS[Math.round(i)] * MS_A_BEAT
  const left = p.sync >= 0.5 ? beats(p.time_beats) : p.time_ms
  return [left, [left * (1 + p.offset / 100), p.right_ms, beats(p.right_beats)][Math.round(p.right_mode)]]
}

let drawn = []
function draw () {
  const [left, right] = drawn = times()
  const p = jig.params
  const frozen = p.freeze >= 0.5
  const mode = Math.round(p.mode)
  const feedback = frozen ? 100 : p.feedback
  const span = SPANS.find(s => s >= 5 * Math.max(left, right)) ?? SPANS.at(-1)
  const list = jig.curves.echoes({ mode, left, right, feedback }, span)
  for (const side of [0, 1]) {
    bars[side].setAttribute('d', list.filter(e => e.side === side).map(e => {
      const height = Math.max(0, Math.min(1, 1 + jig.db(e.gain) / RANGE)) * (MID - 16)
      return `M${(e.at / span * W).toFixed(1)},${MID}V${(side ? MID + height : MID - height).toFixed(1)}`
    }).join(''))
  }
  grid.forEach((g, i) => { g.text.textContent = i === 0 ? 'played' : ms(span * i / TICKS) })
  figures.show('Left time', ms(left))
  figures.show('Right time', ms(right))
  const fade = frozen
    ? 'frozen, so what is in the delay repeats without fading'
    : p.feedback < 0.5
      ? 'one repeat each'
      : p.feedback < 99.5
        ? `each repeat ${jig.fixed(-jig.db(p.feedback / 100), 'dB')} quieter than the last`
        : p.feedback < 100.5 ? 'the repeats do not fade' : 'the repeats grow until they are held in check'
  const same = Math.abs(left - right) < 0.5
  const when = mode === 1
    ? `Ping-pong: left after ${ms(left)}, then right ${ms(right)} later, and so on`
    : `${mode === 2 ? 'Mono' : 'Stereo'}: ${same ? `a repeat every ${ms(left)}` : `repeats every ${ms(left)} ${mode === 2 ? 'and' : 'on the left,'} ${ms(right)}${mode === 2 ? '' : ' on the right'}`}`
  summary.textContent = `${when}; ${fade}.`
}

let taps = []
const tapped = jig.el('span', { class: 'hint', role: 'status' }, 'Tap in time to set the delay.')
function tap (now) {
  const gap = now - taps.at(-1)
  const mean = taps.length > 1 ? (taps.at(-1) - taps[0]) / (taps.length - 1) : gap
  if (!(gap <= LONGEST_GAP)) taps = []
  else if (Math.abs(gap - mean) > OUT_OF_TIME * mean) taps = taps.slice(-1)
  taps = [...taps, now].slice(-MOST_TAPS)
  if (taps.length < 2) {
    tapped.textContent = 'Keep tapping.'
    return
  }
  const time = (taps.at(-1) - taps[0]) / (taps.length - 1)
  jig.begin('time_ms')
  // A tapped time is a free one.
  if (jig.params.sync >= 0.5) jig.set('sync', 0)
  jig.set('time_ms', time)
  jig.end('time_ms')
  tapped.textContent = `Tapped ${ms(time)} (${Math.round(60000 / time)} a minute).`
}
jig.$('view').append(jig.el('div', { class: 'row' },
  jig.el('button', {
    type: 'button',
    // On the way down, which is when a tap is felt; a click with no pointer is a key or a screen reader.
    onpointerdown: event => tap(event.timeStamp),
    onclick: event => { if (event.detail === 0) tap(event.timeStamp) },
    // Holding Enter would tap again and again.
    onkeydown: event => { if (event.repeat) event.preventDefault() }
  }, 'Tap'), tapped))

jig.onParam.push(draw)
jig.onReadings.push(() => {
  if (times().some((t, i) => !(Math.abs(t - drawn[i]) < 0.05))) draw()
})
draw()
