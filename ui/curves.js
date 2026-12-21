// ui/curves.js
//
// The curves an editor draws from its parameters. Both mirror maths that also
// lives in Rust: bandGain follows eq.rs's analogue prototype (which the digital
// bands are matched to), and gainAt follows dynamics.rs's GainComputer. Keeping
// one copy here lets one test hold each against the module, rather than two
// plugin tests carrying drifting copies.
//
// Curves are pure: a caller supplies `get(band, key)` for the settings, so a
// test can evaluate them without a host or a DOM.
const curves = (() => {
  // Slope index -> filter order, in 6 dB/octave steps. Mirrors jigeq/src/lib.rs.
  const ORDERS = [1, 2, 3, 4, 6, 8]
  // Caps on the lower stage. Mirrors jig_dsp::dynamics.
  const MAX_BOOST_DB = 24
  const MAX_CUT_DB = -80

  /** A band's gain in dB at `hz`. `get(band, key)` reads the band's settings. */
  function bandGain (band, hz, get, extra = 0) {
    const value = key => get(band, key)
    const w = hz / value('freq')
    const q = value('q')
    const a = 10 ** ((value('gain') + extra) / 40)
    const root = Math.sqrt(a)
    const power = (n, d) => {
      const at = c => (c[0] - c[2] * w * w) ** 2 + (c[1] * w) ** 2
      return 10 * Math.log10(Math.max(at(n) / at(d), 1e-12))
    }
    const type = Math.round(value('type'))
    if (type === 0) return power([1, a / q, 1], [1, 1 / (a * q), 1])
    if (type === 1) return power([a * a, a * root / q, a], [1, root / q, a])
    if (type === 2) return power([a, a * root / q, a * a], [a, root / q, 1])
    if (type === 5) return power([1, 0, 1], [1, 1 / q, 1])
    if (type === 6) return power([0, 1 / q, 0], [1, 1 / q, 1])
    const order = ORDERS[Math.round(value('slope'))]
    const low = type === 3
    let sum = 0
    for (let k = 0; k < Math.floor(order / 2); k++) {
      const damping = 2 * Math.sin(Math.PI * (2 * k + 1) / (2 * order)) * (k === 0 ? Math.SQRT1_2 / q : 1)
      sum += power(low ? [0, 0, 1] : [1, 0, 0], [1, damping, 1])
    }
    if (order % 2 === 1) sum += power(low ? [0, 1, 0] : [1, 0, 0], [1, 1, 0])
    return sum
  }

  /** A compressor band's static curve. `get(band, key)` reads its settings. */
  function gainAt (band, level, get) {
    const p = key => get(band, key)
    const x = Math.max(level, -120)
    const slope = 1 / Math.max(p('ratio'), 1) - 1
    const over = x - p('threshold')
    const knee = p('knee')
    const half = knee / 2
    let gain = 0
    if (knee > 0 && over > -half && over < half) gain = slope * (over + half) ** 2 / (2 * knee)
    else if (over >= half) gain = slope * over
    const under = p('lower_threshold') - x
    if (under > 0) {
      const r = Math.max(p('lower_ratio'), 1)
      const mode = Math.round(p('lower_mode'))
      if (mode === 1) gain += Math.max(-under * (r - 1), MAX_CUT_DB)
      if (mode === 2) gain += Math.min(under * (1 - 1 / r), MAX_BOOST_DB)
    }
    return gain + p('makeup')
  }

  return { ORDERS, MAX_BOOST_DB, MAX_CUT_DB, bandGain, gainAt }
})()

// common.js defines `jig` before this file is inlined; a Node test supplies a
// stub. Either way the functions are reachable where a view needs them.
if (typeof jig !== 'undefined') jig.curves = curves
