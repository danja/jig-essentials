// ui/curves.js
//
// The curves an editor draws from its parameters. Both mirror maths that also
// lives in Rust: bandGain follows eq.rs's analogue prototype (which the digital
// bands are matched to), gainAt follows dynamics.rs's GainComputer, and shaper
// follows JigDistort's Mode::curve and shaper.rs's soft Clipper, and
// filterGain follows JigFilter's SVF and ladder prototypes, and lfoValue
// follows jig_dsp::lfo, decayTime JigVerb's network, and
// echoes JigDelay's routing. Keeping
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
  // JigVerb's network. Mirrors plugins/jigverb/src/lib.rs.
  const VERB_BASE_MS = [12, 38, 20]
  const VERB_RATIOS = [1, 1.17, 1.31, 1.47, 1.63, 1.79, 1.93, 2.11]
  const VERB_DAMP_MAX = 0.8
  // JigVoc's voice EQ, [type, Hz, Q] with bandGain's types. Mirrors plugins/jigvoc/src/lib.rs.
  const VOICE_BANDS = { mud: [0, 300, 1], warmth: [1, 200, 0.707], presence: [0, 3200, 1], air: [2, 10000, 0.707] }
  const VOICE_ESS_Q = 1.5
  // JigSynth's resonance mapping. Mirrors plugins/jigsynth/src/lib.rs.
  const SYNTH_K_MAX = 4.2
  const SYNTH_Q_MIN = 0.7
  const SYNTH_Q_SPAN = 28
  // Wave index -> name, in jig_dsp::osc's order.
  const OSC_WAVES = ['saw', 'square', 'triangle', 'sine', 'pulse']
  // Shape index -> name, in jig_dsp::lfo's order (the Shape ports' order too).
  const LFO_SHAPES = ['sine', 'triangle', 'square', 'ramp up', 'ramp down', 'random']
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

  // Filter prototypes at w = hz / cutoff. Complex numbers as [re, im].
  const mul = ([a, b], [c, d]) => [a * c - b * d, a * d + b * c]
  const div = ([a, b], [c, d]) => { const m = c * c + d * d; return [(a * c + b * d) / m, (b * c - a * d) / m] }
  const ladder = (w, k) => {
    let g4 = [1, 0]
    for (let i = 0; i < 4; i++) g4 = div(g4, [1, w])
    return div(g4, [1 + k * g4[0], k * g4[1]])
  }
  // kind: 0 low-pass, 1 high-pass, 2 band-pass (unity at its centre), 3 notch; r is the damping.
  const svf = (w, r, kind) =>
    div(kind === 1 ? [-w * w, 0] : kind === 2 ? [0, 2 * r * w] : kind === 3 ? [1 - w * w, 0] : [1, 0], [1 - w * w, 2 * r * w])
  const filterDb = ([re, im]) => Math.max(10 * Math.log10(re * re + im * im), FILTER_FLOOR_DB)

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
    let h
    if (Math.round(model) === 0) {
      // Four one-pole sections, G = 1 / (1 + s), with feedback k: G^4 / (1 + k G^4).
      const k = LADDER_K_MAX * amount
      h = ladder(w, k)
    } else {
      const q = SVF_Q_MIN * SVF_Q_SPAN ** amount
      const kind = Math.round(type)
      h = [1, 0]
      // The second section, in a 24 dB/oct slope, is a Butterworth. Each band
      // output is divided by its own section's Q, 1 / (2r), so it peaks at unity.
      const dampings = Math.round(slope) >= 1 ? [0.5 / q, Math.SQRT1_2] : [0.5 / q]
      for (const r of dampings) {
        h = mul(h, svf(w, r, kind))
      }
    }
    return filterDb(h)
  }

  /**
   * JigSynth's filter in dB at `hz`, by the same prototypes with its own
   * mapping: `model` is Ladder, or SVF low-pass, band-pass, high-pass.
   */
  function synthFilter (hz, { model, cutoff, resonance }) {
    const w = hz / cutoff
    const amount = Math.max(0, Math.min(100, resonance)) / 100
    const m = Math.round(model)
    if (m === 0) return filterDb(ladder(w, SYNTH_K_MAX * amount))
    return filterDb(svf(w, 0.5 / (SYNTH_Q_MIN * SYNTH_Q_SPAN ** amount), [0, 2, 1][m - 1]))
  }

  /** An oscillator's ideal value at `phase`, -1 to 1; `width` is the pulse's high fraction. */
  function oscValue (wave, phase, width = 0.5) {
    const p = phase - Math.floor(phase)
    switch (OSC_WAVES[Math.round(wave)]) {
      case 'saw': return 2 * p - 1
      case 'square': return p < 0.5 ? 1 : -1
      // The integral of the square, which is why it starts at the bottom.
      case 'triangle': return 1 - 4 * Math.abs(p - 0.5)
      case 'sine': return Math.sin(2 * Math.PI * p)
      default: return p < width ? 1 : -1
    }
  }

  /**
   * JigVoc's filters in dB at `hz`, by its port symbols: rumble, voice EQ, and
   * the de-esser taking its full Range (set `ess_range` to 0 to leave it out).
   */
  function voiceGain (hz, s) {
    let sum = s.rumble_on >= 0.5 ? bandGain(0, hz, (_, key) => ({ type: 3, slope: 1, freq: s.rumble_freq, q: Math.SQRT1_2, gain: 0 })[key]) : 0
    for (const [symbol, [type, freq, q]] of Object.entries(VOICE_BANDS)) {
      if (s[symbol] !== 0) sum += bandGain(0, hz, (_, key) => ({ type, freq, q, gain: s[symbol] })[key])
    }
    if (s.ess_on >= 0.5 && s.ess_range > 0) {
      const g = 10 ** (-s.ess_range / 20)
      if (s.ess_mode >= 0.5) sum -= s.ess_range
      else {
        // x - (1 - g) * band-pass(x): the band's own fraction g is what is left at the centre.
        const w = hz / s.ess_freq
        const across = (w / VOICE_ESS_Q) ** 2
        const reach = (1 - w * w) ** 2
        sum += 10 * Math.log10((reach + g * g * across) / (reach + across))
      }
    }
    return sum
  }

  /**
   * An LFO shape's value, -1 to 1, at `phase` (any real; it wraps). Random is
   * a hash of the cycle number, which an editor does not know, so it gives
   * NaN and the view draws the held value it reads instead.
   */
  function lfoValue (shape, phase) {
    const p = phase - Math.floor(phase)
    switch (LFO_SHAPES[Math.round(shape)]) {
      case 'sine': return Math.sin(2 * Math.PI * p)
      case 'triangle': return 4 * (0.5 - Math.abs(p - 0.5)) - 1
      case 'square': return p < 0.5 ? 1 : -1
      case 'ramp up': return 2 * p - 1
      case 'ramp down': return 1 - 2 * p
      default: return NaN
    }
  }

  /**
   * JigVerb's decay time in seconds at `hz`: how long the tail takes to fall by
   * 60 dB. Each line loses 60 dB in `decay` seconds, and its one-pole damping
   * loses more at each pass, which the mixing shares over the lines: so the
   * extra loss each second is the filter's, over the mean line. `rate` is the
   * sample rate the filter runs at. Shimmer, which lengthens it, is left out.
   */
  function decayTime (hz, { character, size, decay, damping, rate }) {
    const a = VERB_DAMP_MAX * damping / 100
    const mean = VERB_RATIOS.reduce((sum, r) => sum + r, 0) / VERB_RATIOS.length
    const pass = VERB_BASE_MS[Math.round(character)] * 0.001 * (0.5 + size / 100) * mean
    const w = 2 * Math.PI * hz / rate
    const lost = -10 * Math.log10((1 - a) ** 2 / (1 + a * a - 2 * a * Math.cos(w)))
    return 60 / (60 / decay + lost / pass)
  }

  /**
   * When JigDelay's repeats of one impulse come back: a list of { side, at, gain },
   * side 0 left and 1 right, `at` in ms and gain linear, until `until` ms or
   * `floor` (linear). Mirrors the routing in plugins/jigdelay/src/lib.rs. The
   * cuts, Drive, Duck and wander, which change each repeat, are left out.
   */
  function echoes ({ mode, left, right, feedback }, until, floor = 10 ** (-48 / 20), most = 300) {
    const fb = feedback / 100
    const list = []
    const run = (sides, scale, step) => {
      let [at, gain] = [step(0), scale]
      for (let n = 1; n <= most && at <= until && gain >= floor; n++) {
        for (const side of sides(n - 1)) list.push({ side, at, gain })
        at += step(n)
        gain *= fb
      }
    }
    if (mode === 1) run(n => [n % 2], 1, n => n % 2 ? right : left)
    else if (mode === 2) for (const time of [left, right]) run(() => [0, 1], 0.5, () => time)
    else [left, right].forEach((time, side) => run(() => [side], 1, () => time))
    // Mono's two lines land together when their times agree: one repeat, at full level.
    const merged = []
    for (const e of list.sort((a, b) => a.side - b.side || a.at - b.at)) {
      const last = merged.at(-1)
      if (last && last.side === e.side && Math.abs(last.at - e.at) < 0.05) last.gain += e.gain
      else merged.push(e)
    }
    return merged
  }

  /**
   * How far JigSkream's mouth has gone from From (0) to To (1) at `phase`, 0 to 1,
   * of a movement: its Sine, Open, Close, Snap and Gate shapes, 0 to 4. Random,
   * 5, has no curve: it holds a new place each time.
   */
  function talkValue (shape, phase) {
    if (shape === 1) return phase
    if (shape === 2) return 1 - phase
    if (shape === 3) return phase < 0.15 ? phase / 0.15 : (1 - (phase - 0.15) / 0.85) ** 2
    if (shape === 4) return phase < 0.5 ? 1 : 0
    return 0.5 - 0.5 * Math.cos(2 * Math.PI * phase)
  }

  return {
    echoes, talkValue,
    VOICE_BANDS, VOICE_ESS_Q, voiceGain, SYNTH_K_MAX, SYNTH_Q_MIN, SYNTH_Q_SPAN, synthFilter, OSC_WAVES, oscValue,
    VERB_BASE_MS, VERB_RATIOS, VERB_DAMP_MAX, decayTime,
    LFO_SHAPES, lfoValue,
    ORDERS, MAX_BOOST_DB, MAX_CUT_DB, FUZZ_GAIN, TUBE_SOFTEN, BIAS_RANGE, OVERDRIVE_THRESHOLD,
    SHAPER_MODES, LADDER_K_MAX, SVF_Q_MIN, SVF_Q_SPAN, FILTER_FLOOR_DB, bandGain, gainAt, shaper, filterGain
  }
})()

// common.js defines `jig` before this file is inlined; a Node test supplies a
// stub. Either way the functions are reachable where a view needs them.
if (typeof jig !== 'undefined') jig.curves = curves
