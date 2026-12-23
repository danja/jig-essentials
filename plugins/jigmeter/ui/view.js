// plugins/jigmeter/ui/view.js
//
// JigMeter's editor: true peak per channel as bars, and every measurement as
// a figure, with a note on how it stands against the chosen target. Every
// figure is text; the bars are decoration. Held maxima are the module's own
// (Reset restarts them), so there is nothing to clear here.

// The profile's Target scale points, with the loudness each one names;
// tests/jigmeter.test.js holds the two to each other.
const TARGETS = [
  { value: 0, lufs: -14, label: '-14 LUFS (streaming)' },
  { value: 1, lufs: -16, label: '-16 LUFS (podcast)' },
  { value: 2, lufs: -23, label: '-23 LUFS (EBU R128)' },
  { value: 3, lufs: -24, label: '-24 LUFS (ATSC A/85)' }
]
// Streaming services ask for true peaks at or below -1 dBTP.
const PEAK_CEILING_DB = -1

const view = jig.$('view')
view.append(jig.el('h2', {}, 'True peak'))
jig.meters([
  { label: 'Left', reading: 'peak_left', kind: 'level', unit: 'dBTP', ceiling: PEAK_CEILING_DB },
  { label: 'Right', reading: 'peak_right', kind: 'level', unit: 'dBTP', ceiling: PEAK_CEILING_DB }
])

const figs = jig.components.figures([
  'Integrated', 'Short-term', 'Momentary', 'Momentary max', 'Loudness range',
  'True peak max', 'Sample peak max', 'RMS left / right', 'Correlation'
])

const target = jig.el('select', { id: 'target', onchange: () => jig.set('target', Number(target.value)) },
  ...TARGETS.map(t => jig.el('option', { value: t.value }, t.label)))
view.append(jig.el('h2', {}, 'Loudness'), figs.list,
  jig.el('div', { class: 'row' },
    jig.el('label', { for: 'target' }, 'Target'), target,
    jig.el('button', { type: 'button', onclick: () => jig.trigger('reset') }, 'Reset')))

view.append(jig.el('h2', {}, 'Stereo image'))
jig.components.goniometer()

jig.onParam.push(() => { target.value = String(Math.round(jig.params.target)) })

jig.onReadings.push(() => {
  const r = jig.reading
  const lufs = x => jig.fixed(x, 'LUFS')
  const goal = TARGETS[Math.round(jig.params.target)] ?? TARGETS[0]
  const level = r('integrated')
  figs.show('Integrated', lufs(level))
  if (Number.isFinite(level)) {
    const off = level - goal.lufs
    figs.show('Integrated', lufs(level), Math.abs(off) < 0.05
      ? `on target (${jig.minus(String(goal.lufs))})`
      : `${Math.abs(off).toFixed(1)} LU ${off > 0 ? 'above' : 'below'} ${jig.minus(String(goal.lufs))}`)
  } else {
    figs.show('Integrated', '—')
  }
  figs.show('Short-term', lufs(r('short_term')))
  figs.show('Momentary', lufs(r('momentary')))
  figs.show('Momentary max', lufs(r('momentary_max')))
  figs.show('Loudness range', Number.isFinite(level) ? jig.fixed(r('range'), 'LU') : '—')

  const peak = jig.db(r('true_peak_max'))
  figs.show('True peak max', jig.fixed(peak, 'dBTP'), peak > 0 ? 'over full scale'
    : peak > PEAK_CEILING_DB ? `above ${jig.minus(String(PEAK_CEILING_DB))} dBTP` : '')
  figs.show('Sample peak max', jig.fixed(jig.db(r('sample_peak_max')), 'dBFS'))
  figs.show('RMS left / right', `${jig.fixed(jig.db(r('rms_left')), 'dB')} / ${jig.fixed(jig.db(r('rms_right')), 'dB')}`)

  const c = r('correlation')
  figs.show('Correlation', Number.isFinite(c) ? jig.minus(c.toFixed(2)) : '—', !Number.isFinite(c) ? 'no signal'
    : c < 0 ? 'out of phase: mono will cancel'
      : c > 0.95 ? 'close to mono' : '')
})
