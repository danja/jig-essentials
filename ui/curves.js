// ui/curves.js
//
// The curves an editor draws from its parameters. Both mirror maths that also
// lives in Rust: bandGain follows eq.rs's analogue prototype (which the digital
// bands are matched to), gainAt follows dynamics.rs's GainComputer, and shaper
// follows JigDistort's Mode::curve and shaper.rs's soft Clipper, and
// filterGain follows JigFilter's SVF and ladder prototypes. Keeping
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
  // JigDistort's curve constants. Mirror plugins/jigdistort/src/lib.rs.
  const FUZZ_GAIN = 5
  const TUBE_SOFTEN = 0.5
  const BIAS_RANGE = 2
  const OVERDRIVE_THRESHOLD = 1
  // JigFilter's resonance mapping. Mirrors plugins/jigfilter/src/lib.rs.
  const LADDER_K_MAX = 4.4
  const SVF_Q_MIN = 0.70710678
  const SVF_Q_SPAN = 40
  // The deepest a filter curve is drawn, so a notch or the far stop band stays finite.
  const FILTER_FLOOR_DB = -120
  // Mode index -> name, in JigDistort's scale-point order.
  const SHAPER_MODES = ['tape', 'tube', 'soft', 'overdrive', 'fuzz', 'fold', 'crush']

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

  /** JigDistort's memoryless curve for a mode, at a drive-scaled, biased sample. */
  function shape (mode, x) {
    switch (SHAPER_MODES[mode]) {
      case 'tape': return Math.tanh(x)
      case 'tube': return x >= 0 ? Math.tanh(x) : Math.tanh(TUBE_SOFTEN * x) / TUBE_SOFTEN
      case 'soft': return Math.abs(x) <= 1 ? 1.5 * (x - x ** 3 / 3) : Math.sign(x)
      case 'overdrive': {
        const w = OVERDRIVE_THRESHOLD / 2
        const a = Math.abs(x)
        return Math.sign(x) * (a <= w ? a : w + w * Math.tanh((a - w) / w))
      }
      case 'fuzz': return Math.tanh(FUZZ_GAIN * x)
      case 'fold': return Math.sin(Math.PI / 2 * x)
      default: return x
    }
  }

  /**
   * JigDistort's static curve: the shaper's output for an input sample `x`
   * (after the pre cuts), at a linear `drive`, `bias` from -1 to 1 and
   * `bits` for Crush. The bias offset at silence is taken out, as the DC
   * blocker does. Leaves out ADAA, oversampling, tone and auto-gain, which
   * change the sound over time and not the curve's shape.
   */
  function shaper (x, { mode, drive, bias = 0, bits = 8 }) {
    const m = Math.round(mode)
    if (SHAPER_MODES[m] === 'crush') {
      const steps = 2 ** (Math.round(bits) - 1)
      return Math.round(Math.max(-1, Math.min(1, x * drive)) * steps) / steps
    }
    const offset = bias * BIAS_RANGE
    return shape(m, x * drive + offset) - shape(m, offset)
  }

  /**
   * JigFilter's gain in dB at `hz`: the analogue prototype of the SVF or the
   * ladder, which the zero-delay-feedback filters are bilinear-matched to.
   * Drive, which saturates, is left out. `model` 0 is the ladder; `type` is
   * Low-pass, High-pass, Band-pass, Notch; `slope` 1 is two SVF sections;
   * `resonance` is 0 to 100.
   */
  function filterGain (hz, { model, type, slope, cutoff, resonance }) {
    const w = hz / cutoff
    const amount = Math.max(0, Math.min(100, resonance)) / 100
    // Complex numbers as [re, im].
    const mul = ([a, b], [c, d]) => [a * c - b * d, a * d + b * c]
    const div = ([a, b], [c, d]) => { const m = c * c + d * d; return [(a * c + b * d) / m, (b * c - a * d) / m] }
    let h
    if (Math.round(model) === 0) {
      // Four one-pole sections, G = 1 / (1 + s), with feedback k: G^4 / (1 + k G^4).
      const k = LADDER_K_MAX * amount
      let g4 = [1, 0]
      for (let i = 0; i < 4; i++) g4 = div(g4, [1, w])
      h = div(g4, [1 + k * g4[0], k * g4[1]])
    } else {
      const q = SVF_Q_MIN * SVF_Q_SPAN ** amount
      const kind = Math.round(type)
      h = [1, 0]
      // The second section, in a 24 dB/oct slope, is a Butterworth. Each band
      // output is divided by its own section's Q, 1 / (2r), so it peaks at unity.
      const dampings = Math.round(slope) >= 1 ? [0.5 / q, Math.SQRT1_2] : [0.5 / q]
      for (const r of dampings) {
        const d = [1 - w * w, 2 * r * w]
        const top = kind === 1 ? [-w * w, 0] : kind === 2 ? [0, 2 * r * w] : kind === 3 ? [1 - w * w, 0] : [1, 0]
        h = mul(h, div(top, d))
      }
    }
    const power = h[0] * h[0] + h[1] * h[1]
    return Math.max(10 * Math.log10(power), FILTER_FLOOR_DB)
  }

  return {
    ORDERS, MAX_BOOST_DB, MAX_CUT_DB, FUZZ_GAIN, TUBE_SOFTEN, BIAS_RANGE, OVERDRIVE_THRESHOLD,
    SHAPER_MODES, LADDER_K_MAX, SVF_Q_MIN, SVF_Q_SPAN, FILTER_FLOOR_DB, bandGain, gainAt, shaper, filterGain
  }
})()

// common.js defines `jig` before this file is inlined; a Node test supplies a
// stub. Either way the functions are reachable where a view needs them.
if (typeof jig !== 'undefined') jig.curves = curves
