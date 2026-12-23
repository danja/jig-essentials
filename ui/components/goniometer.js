// ui/components/goniometer.js
//
// A scatter of recent samples, left against right, turned so that mono is a
// vertical line, a wide sound fills the diamond and one out of phase lies
// flat. The picture is sized to fit, so it shows shape and not level. It is
// decoration: the sentence below it says the shape, and the view gives the
// correlation as text. Under reduced motion only the sentence is shown.
jig.components.goniometer = ({ into = jig.$('view') } = {}) => {
  const S = 200
  const PAIRS = 64
  const TRAILS = 3 // snapshots kept, so ten a second reads as a shape
  const QUIET = 1e-4 // -80 dBFS: below this there is no signal to draw
  const RELEASE = 0.9 // how much of the size is kept when the sound gets quieter
  const r = S / 2 - 14
  const c = S / 2
  // The axes: M up, S across, and L and R on the diagonals.
  const label = (text, x, y) => jig.svg('text', { x, y, 'text-anchor': 'middle' }, text)
  const d = r / 2
  const paths = Array.from({ length: TRAILS }, (_, age) => jig.svg('path', { class: `dots age${age}` }))
  const svg = jig.svg('svg', { class: 'goniometer', viewBox: `0 0 ${S} ${S}`, 'aria-hidden': 'true' },
    jig.svg('path', { class: 'gridline', fill: 'none', d: `M${c},${c - r}L${c + r},${c}L${c},${c + r}L${c - r},${c}Z` }),
    jig.svg('path', { class: 'gridline', d: `M${c},${c - r}V${c + r}M${c - d},${c - d}L${c + d},${c + d}M${c + d},${c - d}L${c - d},${c + d}` }),
    label('Mono', c, 10), label('L', c - d - 8, c - d), label('R', c + d + 8, c - d),
    ...paths.toReversed())
  const summary = jig.el('p', { class: 'hint' }, 'No signal.')
  into.append(svg, summary)
  let size = 0
  const history = []

  function words (pairs) {
    let [mid, side, left, right] = [0, 0, 0, 0]
    for (const [a, b] of pairs) {
      mid += (a + b) ** 2
      side += (a - b) ** 2
      left += a * a
      right += b * b
    }
    const width = side / (mid + side)
    const shape = width < 0.002 ? 'mono' : width < 0.15 ? 'narrow' : width < 0.4 ? 'wide'
      : width < 0.6 ? 'very wide' : 'out of phase: it will fade in mono'
    const lean = 10 * Math.log10((right + 1e-12) / (left + 1e-12))
    return `The image is ${shape}${Math.abs(lean) < 1.5 ? '' : `, leaning ${lean > 0 ? 'right' : 'left'}`}.`
  }

  function draw () {
    const pairs = Array.from({ length: PAIRS }, (_, i) => [jig.reading(`dot_l${i}`), jig.reading(`dot_r${i}`)])
      .filter(p => p.every(Number.isFinite))
    const loudest = Math.max(0, ...pairs.flat().map(Math.abs))
    svg.style.display = jig.reducedMotion() ? 'none' : ''
    if (loudest < QUIET) {
      history.length = 0
      size = 0
      for (const path of paths) path.setAttribute('d', '')
      summary.textContent = 'No signal.'
      return
    }
    size = Math.max(loudest, size * RELEASE)
    history.unshift(pairs)
    history.length = Math.min(history.length, TRAILS)
    paths.forEach((path, age) => path.setAttribute('d', (history[age] ?? []).map(([a, b]) => {
      const k = r / (2 * size)
      return `M${(c + (b - a) * k).toFixed(1)},${(c - (a + b) * k).toFixed(1)}h0`
    }).join('')))
    // Over the snapshots kept, so the words do not flicker.
    summary.textContent = words(history.flat())
  }
  jig.onReadings.push(draw)
  return { svg, summary, draw }
}
