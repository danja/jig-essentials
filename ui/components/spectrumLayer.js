// ui/components/spectrumLayer.js
//
// A live spectrum filled under a frequency graph. `reading(i)` returns dB for
// bin i; by default it reads the `spectrum<i>` readings of the shared display
// spectrum. The path is decoration, hidden from assistive technology.
jig.components.spectrumLayer = (graph, { bins = 80, floor = -90,
  reading = i => jig.reading(`spectrum${i}`), fill = '#33465f' } = {}) => {
  const path = jig.svg('path', { fill, 'aria-hidden': 'true' })
  graph.append(path)
  const draw = () => {
    let d = `M0,${graph.h}`
    for (let i = 0; i < bins; i++) {
      const level = reading(i)
      const db = Number.isFinite(level) ? Math.max(floor, level) : floor
      d += `L${((i + 0.5) / bins * graph.w).toFixed(1)},${(graph.h * -db / -floor).toFixed(1)}`
    }
    path.setAttribute('d', `${d}L${graph.w},${graph.h}Z`)
  }
  jig.onReadings.push(draw)
  draw()
  return { path, draw }
}
