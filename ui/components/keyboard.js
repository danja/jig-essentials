// ui/components/keyboard.js
//
// A piano keyboard that shows notes, each with a short mark, so which is which
// is not left to colour. Display only, and decoration: the view says the same
// notes as text. Notes outside its range are not drawn.
jig.components.keyboard = ({ low = 36, high = 96, into = jig.$('view') } = {}) => {
  const W = 600
  const H = 90
  const BLACK = new Set([1, 3, 6, 8, 10])
  const black = note => BLACK.has(note % 12)
  const all = Array.from({ length: high - low + 1 }, (_, i) => low + i)
  const width = W / all.filter(n => !black(n)).length
  const keys = {}
  let at = 0
  for (const note of all) {
    if (black(note)) keys[note] = { x: at, y: H - 44 }
    else {
      keys[note] = { x: at + width / 2, y: H - 14 }
      at += width
    }
  }
  const key = note => jig.svg('rect', black(note)
    ? { class: 'key black', x: (keys[note].x - width * 0.3).toFixed(1), y: 0, width: (width * 0.6).toFixed(1), height: H * 0.6 }
    : { class: 'key', x: (keys[note].x - width / 2).toFixed(1), y: 0, width: width.toFixed(1), height: H })
  const marks = jig.svg('g')
  let live = []
  const svg = jig.svg('svg', { class: 'keyboard', viewBox: `0 0 ${W} ${H}`, 'aria-hidden': 'true' },
    // The black keys lie over the white ones.
    ...all.filter(n => !black(n)).map(key), ...all.filter(black).map(key),
    ...all.filter(n => n % 12 === 0).map(n => jig.svg('text', { class: 'octave', x: keys[n].x.toFixed(1), y: H - 2, 'text-anchor': 'middle' }, jig.note(n))),
    marks)
  into.append(svg)
  // Marks are made once and moved, not made again ten times a second.
  const spare = i => (live[i] ??= (() => {
    const text = jig.svg('text', { 'text-anchor': 'middle', y: 4 })
    const g = jig.svg('g', {}, jig.svg('circle', { r: 8 }), text)
    marks.append(g)
    return { g, text }
  })())
  return {
    svg,
    /** Show [{ note, mark, kind }]: `kind` is a class, `mark` a character or two. */
    show (list) {
      const inside = list.filter(m => keys[m.note])
      const stacked = {}
      inside.forEach((m, i) => {
        const { g, text } = spare(i)
        const up = stacked[m.note] = (stacked[m.note] ?? -1) + 1
        g.setAttribute('class', `mark ${m.kind ?? ''}`.trim())
        g.setAttribute('transform', `translate(${keys[m.note].x.toFixed(1)},${(keys[m.note].y - 6 - up * 17).toFixed(1)})`)
        text.textContent = m.mark
      })
      for (let i = inside.length; i < live.length; i++) live[i].g.setAttribute('class', 'mark off')
    }
  }
}
