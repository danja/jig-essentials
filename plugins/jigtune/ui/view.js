// plugins/jigtune/ui/view.js
//
// The pitch JigTune hears (thin) and the pitch it is moved to (thick), over
// the last ten seconds, on a grid of notes with the scale's own shaded. The
// newest values are given as text below. Display only: every control is a
// port in the host's panel.

const W = 600
const H = 200
const POINTS = 100 // ten a second
const ROWS = 14 // semitones shown
const EDGE = 1.5 // how near an end the pitch may come before the grid moves
const LABELS = 40 // px kept for the note names
// Each Scale choice in semitones above the key. Mirrors SCALE_OF and jig_dsp::scale.
const SCALES = [
  [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
  [0, 2, 4, 5, 7, 9, 11],
  [0, 2, 3, 5, 7, 8, 10],
  [0, 2, 3, 5, 7, 9, 10],
  [0, 2, 4, 5, 7, 9, 10],
  [0, 2, 3, 5, 7, 8, 11],
  [0, 2, 4, 7, 9],
  [0, 3, 5, 6, 7, 10]
]

const row = H / ROWS
const rows = Array.from({ length: ROWS }, (_, i) => ({
  band: jig.svg('rect', { x: 0, y: (H - (i + 1) * row).toFixed(1), width: W, height: row.toFixed(1) }),
  text: jig.svg('text', { x: 3, y: (H - (i + 0.5) * row + 4).toFixed(1) })
}))
const heardPath = jig.svg('path', { class: 'heard' })
const movedPath = jig.svg('path', { class: 'curve' })
jig.$('view').append(jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, 'aria-hidden': 'true' },
  ...rows.map(r => r.band), ...rows.map(r => r.text), heardPath, movedPath),
jig.el('p', { class: 'hint' }, 'Thin: the pitch heard. Thick: where it is moved to. Lighter rows are notes of the scale.'))
const figures = jig.components.figures(['Pitch heard', 'Target', 'Correction'])

const trace = []
let lowest = 62 // the grid's bottom note

const x = i => LABELS + (W - LABELS) * (i + 1 + POINTS - trace.length) / POINTS
// A note is the middle of its row.
const y = midi => H - (midi - lowest + 0.5) * row

function grid () {
  const byScale = jig.params.target < 0.5
  const scale = SCALES[Math.round(jig.params.scale)] ?? []
  rows.forEach(({ band, text }, i) => {
    const note = lowest + i
    const inScale = byScale && scale.includes((((note - jig.params.key) % 12) + 12) % 12)
    band.setAttribute('class', inScale ? 'row-band in' : 'row-band')
    text.textContent = jig.note(note)
  })
}

/** Lines through the points, broken where nothing was heard. Under reduced motion, a level line at the newest. */
function line (value) {
  if (jig.reducedMotion()) {
    const last = trace.at(-1)
    return last ? `M${LABELS},${y(value(last)).toFixed(1)}H${W}` : ''
  }
  let d = ''
  trace.forEach((p, i) => {
    if (p) d += `${trace[i - 1] ? 'L' : 'M'}${x(i).toFixed(1)},${y(value(p)).toFixed(1)}${trace[i - 1] || trace[i + 1] ? '' : 'h1'}`
  })
  return d
}

function draw () {
  heardPath.setAttribute('d', line(p => p.heard))
  movedPath.setAttribute('d', line(p => p.moved))
}

jig.onReadings.push(() => {
  const hz = jig.reading('detected')
  const correction = jig.reading('correction')
  const target = jig.reading('target')
  const heard = 69 + 12 * Math.log2(hz / 440)
  trace.push(hz > 0 ? { heard, moved: heard + correction / 100 } : null)
  if (trace.length > POINTS) trace.shift()
  if (hz > 0) {
    if (heard < lowest + EDGE - 0.5 || heard > lowest + ROWS - 0.5 - EDGE) {
      lowest = Math.round(heard - ROWS / 2)
      grid()
    }
    const off = Math.round((heard - Math.round(heard)) * 100)
    figures.show('Pitch heard', jig.note(Math.round(heard)), `${hz.toFixed(1)} Hz, ${jig.minus(off > 0 ? `+${off}` : String(off))} cents`)
  } else figures.show('Pitch heard', '—', 'no clear pitch')
  figures.show('Target', target >= 0 ? jig.note(Math.round(target)) : '—',
    target < 0 && hz > 0 ? 'no key is held' : '')
  figures.show('Correction', Math.abs(correction) < 0.5 ? 'none' : jig.fixed(correction, 'cents', 0))
  draw()
})
jig.onParam.push(grid)
jig.onReducedMotion(draw)
grid()
