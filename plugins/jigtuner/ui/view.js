// plugins/jigtuner/ui/view.js
//
// The note, how far off it is and the pitch in Hz, as text first: the needle
// and the strobe are decoration over the same figures. In tune (within 5
// cents) is a tick and the words "In tune" as well as a colour. A polite live
// region says the note when it changes, and not on every reading.
const NOTES = ['C', 'C♯', 'D', 'E♭', 'E', 'F', 'F♯', 'G', 'A♭', 'A', 'B♭', 'B']
const IN_TUNE_CENTS = 5
const W = 320
const H = 150
const name = midi => `${NOTES[((midi % 12) + 12) % 12]}${Math.floor(midi / 12) - 1}`

const big = jig.el('p', { id: 'note', style: 'font-size:4rem;margin:0;text-align:center' }, '—')
const offset = jig.el('p', { id: 'offset', style: 'text-align:center;margin:0' }, 'No note')
const hz = jig.el('p', { id: 'hz', class: 'hint', style: 'text-align:center' })
const status = jig.el('p', { role: 'status', 'aria-live': 'polite', class: 'sr-only', style: 'position:absolute;left:-9999px' })

const needle = jig.svg('line', { x1: W / 2, y1: H - 10, x2: W / 2, y2: 20, stroke: '#e6e8eb', 'stroke-width': 3, 'stroke-linecap': 'round' })
const ticks = jig.svg('g', { 'aria-hidden': 'true' })
for (let c = -50; c <= 50; c += 10) {
  const a = (c / 50) * Math.PI / 3
  const [x, y] = [W / 2 + Math.sin(a) * (H - 30), H - 10 - Math.cos(a) * (H - 30)]
  ticks.append(jig.svg('line', { x1: W / 2 + Math.sin(a) * (H - 38), y1: H - 10 - Math.cos(a) * (H - 38), x2: x, y2: y, stroke: c === 0 ? '#7ad07a' : '#6b7480', 'stroke-width': c === 0 ? 3 : 1 }))
}
const stripes = Array.from({ length: 2 }, (_, row) => {
  const g = jig.svg('g', { 'aria-hidden': 'true' })
  for (let i = -1; i < 17; i++) g.append(jig.svg('rect', { x: i * 20, y: 20 + row * 40, width: 10, height: 30, fill: row ? '#6b7480' : '#9fb6d6' }))
  return g
})
const needleView = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, 'aria-hidden': 'true' }, ticks, needle)
const strobeView = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, 'aria-hidden': 'true' }, ...stripes)
jig.$('view').append(big, offset, hz, needleView, strobeView, status)

let phase = 0
let last = -2

function draw () {
  const note = jig.reading('note')
  const cents = jig.reading('cents')
  const heard = note >= 0
  const strobe = jig.params.display >= 0.5
  needleView.style.display = strobe ? 'none' : ''
  strobeView.style.display = strobe ? '' : 'none'
  if (!heard) {
    big.textContent = '—'
    offset.textContent = 'No note'
    hz.textContent = ''
    needle.setAttribute('transform', '')
    if (last !== -1) status.textContent = 'No note'
    last = -1
    return
  }
  const inTune = Math.abs(cents) < IN_TUNE_CENTS
  big.textContent = name(note)
  big.style.color = inTune ? '#7ad07a' : ''
  offset.textContent = inTune ? `✓ In tune, ${jig.fixed(cents, 'cents', 0)}` : `${cents > 0 ? 'Sharp' : 'Flat'}, ${jig.fixed(Math.abs(cents), 'cents', 0)}`
  hz.textContent = jig.fixed(jig.reading('hz'), 'Hz', 1)
  needle.setAttribute('transform', `rotate(${(Math.max(-50, Math.min(50, cents)) / 50 * 60).toFixed(1)} ${W / 2} ${H - 10})`)
  // The strobe: the pattern turns by an amount that grows with the offset, and stands still in tune.
  phase = (phase + cents * 0.4) % 20
  stripes[0].setAttribute('transform', `translate(${phase.toFixed(1)},0)`)
  stripes[1].setAttribute('transform', `translate(${(phase * 0.5).toFixed(1)},0)`)
  if (note !== last) status.textContent = name(note)
  last = note
}

jig.onParam.push(draw)
jig.onReadings.push(draw)
