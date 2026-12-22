// ui/components/transferCurve.js
//
// Input dB against output dB, with the unity line and a dot at the live level.
// The SVG's title describes the curve in words; the dot and line are decoration.
jig.components.transferCurve = ({ size = 120, lowest = -80, gainAt, describe,
  level = () => NaN, into = jig.$('view'), redrawOnParam = true }) => {
  const toX = db => (db - lowest) / -lowest * size
  const toY = db => size - Math.max(0, Math.min(size, (db - lowest) / -lowest * size))
  const title = jig.svg('title')
  const path = jig.svg('path', { class: 'curve' })
  const dot = jig.svg('circle', { class: 'dot', r: 3, cx: -10, cy: -10 })
  const svg = jig.svg('svg', { viewBox: `0 0 ${size} ${size}`, role: 'img' }, title,
    jig.svg('line', { class: 'axis', x1: 0, y1: size, x2: size, y2: size }),
    jig.svg('line', { class: 'axis', x1: 0, y1: 0, x2: 0, y2: size }),
    jig.svg('line', { class: 'unity', x1: 0, y1: size, x2: size, y2: 0 }),
    path, dot)
  into.append(svg)
  function draw () {
    let d = ''
    for (let i = 0; i <= size; i += 2) {
      const db = lowest + i / size * -lowest
      d += `${i === 0 ? 'M' : 'L'}${toX(db).toFixed(1)},${toY(db + gainAt(db)).toFixed(1)}`
    }
    path.setAttribute('d', d)
    title.textContent = describe()
  }
  function drawDot () {
    const db = level()
    if (Number.isFinite(db) && db > lowest) {
      dot.setAttribute('cx', toX(Math.min(db, 0)).toFixed(1))
      dot.setAttribute('cy', toY(db + gainAt(db)).toFixed(1))
    } else {
      dot.setAttribute('cx', '-10')
    }
  }
  if (redrawOnParam) jig.onParam.push(draw)
  jig.onReadings.push(drawDot)
  draw()
  return { svg, path, dot, title, draw, drawDot, toX, toY }
}
