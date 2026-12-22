// ui/components/freqGraph.js
//
// The shared 20 Hz to 20 kHz log frequency axis and dB axis, with grid and
// labels. A view appends its own layers (spectrum, response curve, handles) to
// `graph.svg` in the order they should be painted.
jig.components.freqGraph = ({ w = 600, h = 260, range = 27, label = 'Frequency response',
  hzTicks = [50, 100, 200, 500, 1000, 2000, 5000, 10000],
  dbTicks = [-18, -9, 0, 9, 18], into = jig.$('view') } = {}) => {
  const x = hz => w * Math.log10(hz / 20) / 3
  const hzAt = px => 20 * 10 ** (3 * px / w)
  const y = db => h / 2 - db / range * h / 2
  const dbAt = py => (h / 2 - py) / (h / 2) * range
  const grid = []
  for (const hz of hzTicks) {
    grid.push(jig.svg('line', { class: 'gridline', x1: x(hz), x2: x(hz), y1: 0, y2: h }))
    grid.push(jig.svg('text', { x: x(hz) + 3, y: h - 4 }, hz >= 1000 ? `${hz / 1000}k` : String(hz)))
  }
  for (const db of dbTicks) {
    grid.push(jig.svg('line', { class: 'gridline', x1: 0, x2: w, y1: y(db), y2: y(db) }))
    grid.push(jig.svg('text', { x: 3, y: y(db) - 3 }, jig.minus(String(db))))
  }
  const svg = jig.svg('svg', { viewBox: `0 0 ${w} ${h}`, role: 'group', 'aria-label': label }, ...grid)
  into.append(svg)
  return { svg, w, h, range, x, hzAt, y, dbAt, append: (...children) => svg.append(...children) }
}
