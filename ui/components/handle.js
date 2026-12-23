// ui/components/handle.js
//
// One focusable, draggable point on a graph, with the collection's keyboard map
// (docs/common-ui.md section 7) and one gesture per drag. The view supplies the
// coordinate conversion and the parameter edits, so the same component serves
// EQ bands, filter points, envelope breakpoints and waveform markers.
jig.components.handle = ({ graph, text = '', radius = 13, label: describe,
  at, move, horizontal, vertical, width, toggle, remove, active = () => true,
  onFocus = () => {}, symbols = () => [] }) => {
  const w = graph.w
  const h = graph.h
  const toGraph = event => {
    const box = graph.svg.getBoundingClientRect()
    return [(event.clientX - box.left) / box.width * w, (event.clientY - box.top) / box.height * h]
  }
  const circle = jig.svg('circle', { r: radius, stroke: '#e6e8eb', 'stroke-width': 1.5 })
  // Graphs shrink on a phone, and a finger still needs a target of 24 px or more.
  const reach = jig.svg('circle', { r: radius * 2, fill: 'transparent' })
  const textNode = text ? jig.svg('text', { 'text-anchor': 'middle', dy: 4,
    style: 'fill:#fff;font-size:12px;pointer-events:none' }, text) : null
  const node = jig.svg('g', {
    tabindex: 0, role: 'button', style: 'cursor:grab;touch-action:none',
    onfocus: () => { onFocus(); draw() },
    onpointerdown: event => {
      node.setPointerCapture(event.pointerId)
      node.focus()
      event.preventDefault()
      jig.begin(...symbols())
    },
    onpointermove: event => {
      if (!node.hasPointerCapture(event.pointerId)) return
      const [px, py] = toGraph(event)
      move?.(px, py, event)
    },
    onpointerup: () => jig.end(...symbols()),
    onpointercancel: () => jig.end(...symbols()),
    ondblclick: () => toggle?.(),
    onkeydown: event => {
      const fine = event.shiftKey ? 0.2 : 1
      const keys = {
        ArrowLeft: () => horizontal?.(-fine),
        ArrowRight: () => horizontal?.(fine),
        ArrowUp: () => vertical?.(fine),
        ArrowDown: () => vertical?.(-fine),
        PageUp: () => width?.(fine),
        PageDown: () => width?.(-fine),
        ' ': () => toggle?.(),
        Delete: () => remove?.()
      }
      if (!keys[event.key]) return
      keys[event.key]()
      event.preventDefault()
    }
  }, reach, circle, ...(textNode ? [textNode] : []))
  function draw () {
    const [px, py] = at()
    const on = active()
    node.setAttribute('transform', `translate(${px.toFixed(1)},${py.toFixed(1)})`)
    circle.setAttribute('fill', on ? '#1f5fbf' : '#20262e')
    circle.setAttribute('stroke-dasharray', on ? 'none' : '3 3')
    node.setAttribute('aria-pressed', String(on))
    node.setAttribute('aria-label', describe())
  }
  graph.append(node)
  draw()
  return { node, circle, label: textNode, draw }
}
