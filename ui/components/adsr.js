// ui/components/adsr.js
//
// An ADSR envelope with three handles: the peak moves Attack, the knee moves
// Decay and Sustain, the end moves Release. The shape is jig_dsp::Adsr's: a
// line up, then exponential falls. Each stage's width is its time on the
// port's own log scale, since a 5 ms attack and a 10 s release share no linear
// axis. `symbols` names the four ports; times in ms, sustain in percent.
jig.components.adsr = ({ title, symbols, into = jig.$('view'), w = 600, h = 150 }) => {
  const { attack, decay, sustain, release } = symbols
  const POINTS = 24
  const FALL = 0.001
  const [TOP, BOTTOM] = [16, h - 16]
  const HOLD = w * 0.12
  const SPAN = (w - HOLD - 32) / 3
  const port = symbol => jig.ports.find(p => p.symbol === symbol)
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v))
  const width = symbol => {
    const p = port(symbol)
    return SPAN * Math.log(jig.params[symbol] / p.minimum) / Math.log(p.maximum / p.minimum)
  }
  const timeAt = (symbol, px) => {
    const p = port(symbol)
    return p.minimum * (p.maximum / p.minimum) ** clamp(px / SPAN, 0, 1)
  }
  const y = level => BOTTOM - level * (BOTTOM - TOP)
  const levelAt = py => clamp((BOTTOM - py) / (BOTTOM - TOP), 0, 1)
  const time = ms => ms >= 1000 ? `${(ms / 1000).toFixed(2)} s` : `${ms.toFixed(ms < 10 ? 1 : 0)} ms`
  const places = () => {
    const a = 16 + width(attack)
    const d = a + width(decay)
    return { a, d, s: d + HOLD, r: d + HOLD + width(release) }
  }

  const path = jig.svg('path', { class: 'curve', 'aria-hidden': 'true' })
  const svg = jig.svg('svg', { viewBox: `0 0 ${w} ${h}`, role: 'group', 'aria-label': title },
    ...[0, 0.5, 1].map(l => jig.svg('line', { class: 'gridline', x1: 0, x2: w, y1: y(l), y2: y(l) })), path)
  const summary = jig.el('p', { class: 'hint' })
  into.append(jig.el('h2', {}, title), svg, summary)
  const graph = { svg, w, h, append: (...nodes) => svg.append(...nodes) }

  const nudge = (symbol, fine) => {
    const p = port(symbol)
    jig.set(symbol, jig.params[symbol] * (p.maximum / p.minimum) ** (fine / 50))
  }
  // A drag keeps the handle's own start, so moving one point does not drag the earlier stages.
  const handles = [
    jig.components.handle({
      graph, text: 'A', symbols: () => [attack],
      label: () => `Attack ${time(jig.params[attack])}. Left and right change it.`,
      at: () => [places().a, y(1)],
      move: px => jig.set(attack, timeAt(attack, px - 16)),
      horizontal: fine => nudge(attack, fine)
    }),
    jig.components.handle({
      graph, text: 'D', symbols: () => [decay, sustain],
      label: () => `Decay ${time(jig.params[decay])}, sustain ${Math.round(jig.params[sustain])}%. Left and right change the decay, up and down the sustain.`,
      at: () => { const p = places(); return [p.d, y(jig.params[sustain] / 100)] },
      move: (px, py) => {
        jig.set(decay, timeAt(decay, px - places().a))
        jig.set(sustain, Math.round(levelAt(py) * 100))
      },
      horizontal: fine => nudge(decay, fine),
      vertical: fine => jig.set(sustain, jig.params[sustain] + 5 * fine)
    }),
    jig.components.handle({
      graph, text: 'R', symbols: () => [release],
      label: () => `Release ${time(jig.params[release])}. Left and right change it.`,
      at: () => [places().r, y(0)],
      move: px => jig.set(release, timeAt(release, px - places().s)),
      horizontal: fine => nudge(release, fine)
    })
  ]

  function draw () {
    const p = places()
    const hold = jig.params[sustain] / 100
    const points = [[16, 0], [p.a, 1]]
    for (let i = 1; i <= POINTS; i++) points.push([p.a + (p.d - p.a) * i / POINTS, hold + (1 - hold) * FALL ** (i / POINTS)])
    points.push([p.s, hold])
    for (let i = 1; i <= POINTS; i++) points.push([p.s + (p.r - p.s) * i / POINTS, hold * FALL ** (i / POINTS)])
    path.setAttribute('d', points.map(([px, l], i) => `${i ? 'L' : 'M'}${px.toFixed(1)},${y(l).toFixed(1)}`).join(''))
    summary.textContent = `Attack ${time(jig.params[attack])}, decay ${time(jig.params[decay])}, sustain ${Math.round(jig.params[sustain])}%, release ${time(jig.params[release])}.`
    for (const handle of handles) handle.draw()
  }
  jig.onParam.push(changed => { if (changed === null || Object.values(symbols).includes(changed)) draw() })
  draw()
  return { svg, handles, summary, draw }
}
