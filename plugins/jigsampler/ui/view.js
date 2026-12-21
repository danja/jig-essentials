// plugins/jigsampler/ui/view.js
//
// The sample as a waveform of 128 peaks, with the play range shaded, the loop (Keys) or the slice
// marks (Chop) over it, and the same facts as text. The parameters are the host's panel; this is
// the picture, so there is nothing here to operate.
const W = 640
const H = 160
const BANDS = 128
const SLICES = 64
const NOTE = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B']
const FIRST = 48
const name = n => `${NOTE[n % 12]}${Math.floor(n / 12) - 1}`

const wave = jig.svg('path', { fill: '#33465f', 'aria-hidden': 'true' })
const range = jig.svg('rect', { y: 0, height: H, fill: '#4f79b8', opacity: 0.18, 'aria-hidden': 'true' })
const marks = jig.svg('g', { 'aria-hidden': 'true' })
const graph = jig.svg('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-labelledby': 'detail' }, range, wave, marks)
const detail = jig.el('p', { id: 'detail' })
jig.$('view').append(graph, detail)

function draw () {
  let top = `M0,${H / 2}`
  let bottom = ''
  for (let i = 0; i < BANDS; i++) {
    const p = Math.min(1, jig.reading(`wave${i}`) || 0)
    const x = (i + 0.5) / BANDS * W
    top += `L${x.toFixed(1)},${(H / 2 - p * H / 2).toFixed(1)}`
    bottom = `L${x.toFixed(1)},${(H / 2 + p * H / 2).toFixed(1)}${bottom}`
  }
  wave.setAttribute('d', `${top}L${W},${H / 2}${bottom}Z`)
  const [a, b] = [jig.params.start / 100, jig.params.end / 100]
  range.setAttribute('x', (a * W).toFixed(1))
  range.setAttribute('width', (Math.max(0, b - a) * W).toFixed(1))
  marks.replaceChildren()
  const length = jig.reading('length')
  const chop = jig.params.mode >= 0.5
  const count = Math.round(jig.reading('slices')) || 0
  let text = 'No sample yet'
  if (Number.isFinite(length) && length > 0) {
    text = `${length.toFixed(2)} seconds`
    if (chop) {
      for (let k = 0; k < Math.min(count, SLICES); k++) {
        const x = jig.reading(`slice${k}`) * W
        marks.append(jig.svg('line', { class: 'gridline', x1: x, x2: x, y1: 0, y2: H }), jig.svg('text', { x: x + 2, y: 12 }, name(FIRST + k)))
      }
      text += `, ${count} slices from ${name(FIRST)}${count ? ` to ${name(FIRST + count - 1)}` : ''}`
    } else if (jig.params.loop >= 0.5) {
      const [la, lb] = [jig.reading('loop_a'), jig.reading('loop_b')]
      marks.append(jig.svg('line', { class: 'gridline', x1: la * W, x2: la * W, y1: 0, y2: H }), jig.svg('line', { class: 'gridline', x1: lb * W, x2: lb * W, y1: 0, y2: H }))
      text += `, looping from ${(la * length).toFixed(3)} to ${(lb * length).toFixed(3)} seconds`
    }
    text += `, ${Math.round(jig.reading('voices'))} voices playing`
  }
  detail.textContent = text
}

jig.onParam.push(draw)
jig.onReadings.push(draw)
