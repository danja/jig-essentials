// plugins/jigharmony/ui/view.js
//
// The note JigHarmony hears and the note each voice sings, on a keyboard and
// as text. Display only: every control is a port in the host's panel.
const VOICES = [1, 2, 3, 4]
const HEARD = 'Heard'
const voice = v => `Voice ${v}`

const midiOf = hz => 69 + 12 * Math.log2(hz / 440)
const cents = midi => {
  const off = Math.round((midi - Math.round(midi)) * 100)
  return off === 0 ? 'in tune' : `${jig.minus(off > 0 ? `+${off}` : String(off))} cents`
}

const keyboard = jig.components.keyboard()
jig.$('view').append(jig.el('p', { class: 'hint' }, 'H marks the note heard, and 1 to 4 the voices.'))
const figures = jig.components.figures([HEARD, ...VOICES.map(voice)])

function silent (v) {
  if (jig.params[`v${v}_on`] < 0.5) return 'off'
  if (jig.params[`v${v}_level`] <= -59.9) return 'level is off'
  if (!(jig.reading('detected') > 0)) return 'waiting for a note'
  return Math.round(jig.params.mode) === 2 ? 'no key held for it' : 'silent'
}

function draw () {
  const hz = jig.reading('detected')
  const marks = []
  if (hz > 0) {
    const midi = midiOf(hz)
    marks.push({ note: Math.round(midi), mark: 'H', kind: 'heard' })
    figures.show(HEARD, jig.note(Math.round(midi)), `${hz.toFixed(1)} Hz, ${cents(midi)}`)
  } else figures.show(HEARD, '—', 'nothing yet')
  for (const v of VOICES) {
    const midi = jig.reading(`note_${v}`)
    // The readings lag a switch by a moment, so ask the port as well.
    if (midi >= 0 && jig.params[`v${v}_on`] >= 0.5) {
      marks.push({ note: Math.round(midi), mark: String(v) })
      figures.show(voice(v), jig.note(Math.round(midi)), cents(midi))
    } else figures.show(voice(v), '—', silent(v))
  }
  keyboard.show(marks)
}
jig.onReadings.push(draw)
jig.onParam.push(draw)
draw()
